use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::path::Path;

use bbe_core::{Mat3, Mat4, Quat, Vec3};

const GLB_MAGIC: u32 = 0x4654_6C67;
const GLB_VERSION: u32 = 2;
const GLB_CHUNK_JSON: u32 = 0x4E4F_534A;
const GLB_CHUNK_BIN: u32 = 0x004E_4942;

const COMPONENT_BYTE: u32 = 5120;
const COMPONENT_UNSIGNED_BYTE: u32 = 5121;
const COMPONENT_SHORT: u32 = 5122;
const COMPONENT_UNSIGNED_SHORT: u32 = 5123;
const COMPONENT_UNSIGNED_INT: u32 = 5125;
const COMPONENT_FLOAT: u32 = 5126;

const FBX_BINARY_MAGIC: &[u8; 21] = b"Kaydara FBX Binary  \0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedTexture {
    pub name: String,
    pub bytes: Vec<u8>,
    pub extension: String,
    pub content_hash: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportedLightKind {
    Point,
    Spot,
    Directional,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedLight {
    pub name: String,
    pub kind: ImportedLightKind,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub inner_cone_deg: f32,
    pub outer_cone_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureTransform {
    pub offset: [f32; 2],
    pub rotation: f32,
    pub scale: [f32; 2],
    pub tex_coord: Option<usize>,
}

impl Default for TextureTransform {
    fn default() -> Self {
        Self {
            offset: [0.0, 0.0],
            rotation: 0.0,
            scale: [1.0, 1.0],
            tex_coord: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ImportedWrapMode {
    #[default]
    Repeat,
    ClampToEdge,
    MirroredRepeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ImportedFilterMode {
    #[default]
    Linear,
    Nearest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub opacity: f32,
    pub alpha_mode: u8,
    pub alpha_cutoff: f32,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
    pub double_sided: bool,
    pub normal_scale: f32,
    pub unlit: bool,
    pub albedo_tex_index: Option<usize>,
    pub normal_tex_index: Option<usize>,
    pub orm_tex_index: Option<usize>,
    pub metallic_tex_index: Option<usize>,
    pub roughness_tex_index: Option<usize>,
    pub occlusion_tex_index: Option<usize>,
    pub emissive_tex_index: Option<usize>,
    pub albedo_rel_path: Option<String>,
    pub normal_rel_path: Option<String>,
    pub orm_rel_path: Option<String>,
    pub metallic_rel_path: Option<String>,
    pub roughness_rel_path: Option<String>,
    pub occlusion_rel_path: Option<String>,
    pub emissive_rel_path: Option<String>,
    pub occlusion_strength: f32,
    pub has_packed_ao: bool,
    pub uv_transform: Option<TextureTransform>,
    pub uv_tex_coord: usize,
    pub wrap_u: ImportedWrapMode,
    pub wrap_v: ImportedWrapMode,
    pub filter: ImportedFilterMode,
    pub custom_properties: BTreeMap<String, String>,
}

impl Default for ImportedMaterial {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            opacity: 1.0,
            alpha_mode: 0,
            alpha_cutoff: 0.5,
            metallic: 0.0,
            roughness: 1.0,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            double_sided: false,
            normal_scale: 1.0,
            unlit: false,
            albedo_tex_index: None,
            normal_tex_index: None,
            orm_tex_index: None,
            metallic_tex_index: None,
            roughness_tex_index: None,
            occlusion_tex_index: None,
            emissive_tex_index: None,
            albedo_rel_path: None,
            normal_rel_path: None,
            orm_rel_path: None,
            metallic_rel_path: None,
            roughness_rel_path: None,
            occlusion_rel_path: None,
            emissive_rel_path: None,
            occlusion_strength: 1.0,
            has_packed_ao: false,
            uv_transform: None,
            uv_tex_coord: 0,
            wrap_u: ImportedWrapMode::Repeat,
            wrap_v: ImportedWrapMode::Repeat,
            filter: ImportedFilterMode::Linear,
            custom_properties: BTreeMap::new(),
        }
    }
}

impl ImportedMesh {
    /// Welds bit-identical vertices across all populated vertex attributes and remaps `indices`.
    /// Eliminates unindexed face-corner bloat (such as `ufbx` 3-verts-per-triangle output)
    /// without altering triangle winding, hard-edge normals, UV seams, or skinning weights.
    pub fn deduplicate_and_reindex(&mut self) {
        let vcount = self.positions.len();
        if vcount == 0
            || self.indices.is_empty()
            || self.indices.iter().any(|&i| i as usize >= vcount)
        {
            return;
        }
        let has_normals = self.normals.len() == vcount;
        let has_uvs = self.uvs.len() == vcount;
        let has_colors = self.colors.len() == vcount;
        let has_skin = self.skin_joints.len() == vcount && self.skin_weights.len() == vcount;
        let has_bind_pos = self.bind_positions.len() == vcount;
        let has_bind_nrm = self.bind_normals.len() == vcount;

        #[inline]
        fn f32_bits(v: f32) -> u32 {
            if v == 0.0 { 0.0_f32.to_bits() } else { v.to_bits() }
        }

        #[derive(Hash, PartialEq, Eq)]
        struct VertKey {
            pos: [u32; 3],
            nrm: [u32; 3],
            uv: [u32; 2],
            col: [u32; 3],
            joints: [u16; 4],
            weights: [u8; 4],
            bind_pos: [u32; 3],
            bind_nrm: [u32; 3],
        }

        let mut map: std::collections::HashMap<VertKey, u32> =
            std::collections::HashMap::with_capacity(vcount);
        let mut new_positions = Vec::with_capacity(vcount);
        let mut new_normals = if has_normals { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_uvs = if has_uvs { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_colors = if has_colors { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_skin_joints = if has_skin { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_skin_weights = if has_skin { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_bind_pos = if has_bind_pos { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_bind_nrm = if has_bind_nrm { Vec::with_capacity(vcount) } else { Vec::new() };
        let mut new_indices = Vec::with_capacity(self.indices.len());

        for &raw_idx in &self.indices {
            let idx = raw_idx as usize;
            let p = self.positions[idx];
            let n = if has_normals { self.normals[idx] } else { [0.0; 3] };
            let uv = if has_uvs { self.uvs[idx] } else { [0.0; 2] };
            let c = if has_colors { self.colors[idx] } else { [0.0; 3] };
            let j = if has_skin { self.skin_joints[idx] } else { [0; 4] };
            let w = if has_skin { self.skin_weights[idx] } else { [0; 4] };
            let bp = if has_bind_pos { self.bind_positions[idx] } else { [0.0; 3] };
            let bn = if has_bind_nrm { self.bind_normals[idx] } else { [0.0; 3] };

            let key = VertKey {
                pos: [f32_bits(p[0]), f32_bits(p[1]), f32_bits(p[2])],
                nrm: [f32_bits(n[0]), f32_bits(n[1]), f32_bits(n[2])],
                uv: [f32_bits(uv[0]), f32_bits(uv[1])],
                col: [f32_bits(c[0]), f32_bits(c[1]), f32_bits(c[2])],
                joints: j,
                weights: w,
                bind_pos: [f32_bits(bp[0]), f32_bits(bp[1]), f32_bits(bp[2])],
                bind_nrm: [f32_bits(bn[0]), f32_bits(bn[1]), f32_bits(bn[2])],
            };

            let out_idx = *map.entry(key).or_insert_with(|| {
                let next = new_positions.len() as u32;
                new_positions.push(p);
                if has_normals { new_normals.push(n); }
                if has_uvs { new_uvs.push(uv); }
                if has_colors { new_colors.push(c); }
                if has_skin {
                    new_skin_joints.push(j);
                    new_skin_weights.push(w);
                }
                if has_bind_pos { new_bind_pos.push(bp); }
                if has_bind_nrm { new_bind_nrm.push(bn); }
                next
            });
            new_indices.push(out_idx);
        }

        if new_positions.len() < vcount {
            self.positions = new_positions;
            if has_normals { self.normals = new_normals; }
            if has_uvs { self.uvs = new_uvs; }
            if has_colors { self.colors = new_colors; }
            if has_skin {
                self.skin_joints = new_skin_joints;
                self.skin_weights = new_skin_weights;
            }
            if has_bind_pos { self.bind_positions = new_bind_pos; }
            if has_bind_nrm { self.bind_normals = new_bind_nrm; }
            self.indices = new_indices;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedSubMesh {
    pub name: String,
    pub mesh: ImportedMesh,
    pub material_index: Option<usize>,
    pub pivot_offset: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedBone {
    pub name: String,
    pub node_index: usize,
    pub parent_bone: Option<usize>,
    pub translation: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub raw_local_translation: [f32; 3],
    pub raw_local_rotation_deg: [f32; 3],
    pub raw_local_scale: [f32; 3],
    pub parent_prefix_matrix: [f32; 16],
    pub rest_local_matrix: [f32; 16],
    pub length: f32,
    pub inverse_bind_matrix: [f32; 16],
}

impl Default for ImportedBone {
    fn default() -> Self {
        Self {
            name: String::new(),
            node_index: 0,
            parent_bone: None,
            translation: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            raw_local_translation: [0.0; 3],
            raw_local_rotation_deg: [0.0; 3],
            raw_local_scale: [1.0; 3],
            parent_prefix_matrix: Mat4::IDENTITY.to_cols_array(),
            rest_local_matrix: Mat4::IDENTITY.to_cols_array(),
            length: 0.0,
            inverse_bind_matrix: [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedSkeleton {
    pub name: String,
    pub bones: Vec<ImportedBone>,
    pub parent_source_node: Option<usize>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum ImportedAnimInterpolation {
    #[default]
    Linear,
    Step,
    CubicSpline,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ImportedAnimChannel {
    pub target_node: usize,
    pub target_name: String,
    pub property: String,
    pub interpolation: ImportedAnimInterpolation,
    pub keyframe_count: usize,
    pub duration_secs: f32,
    pub times: Vec<f32>,
    pub values: Vec<[f32; 3]>,
    pub rotations: Vec<[f32; 4]>,
    pub in_tangents: Vec<[f32; 4]>,
    pub out_tangents: Vec<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedAnimationClip {
    pub name: String,
    pub duration_secs: f32,
    pub channels: Vec<ImportedAnimChannel>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedSceneNode {
    pub name: String,
    pub parent: Option<usize>,
    pub parent_bone: Option<(usize, usize)>,
    pub translation: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub submesh_indices: Vec<usize>,
    pub light_index: Option<usize>,
    pub skin_index: Option<usize>,
    pub source_node_index: Option<usize>,
    pub custom_properties: BTreeMap<String, String>,
}

impl Default for ImportedSceneNode {
    fn default() -> Self {
        Self {
            name: String::new(),
            parent: None,
            parent_bone: None,
            translation: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            submesh_indices: Vec::new(),
            light_index: None,
            skin_index: None,
            source_node_index: None,
            custom_properties: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedScene {
    pub root_name: String,
    pub nodes: Vec<ImportedSceneNode>,
    pub submeshes: Vec<ImportedSubMesh>,
    pub materials: Vec<ImportedMaterial>,
    pub textures: Vec<ExtractedTexture>,
    pub lights: Vec<ImportedLight>,
    pub skeletons: Vec<ImportedSkeleton>,
    pub animations: Vec<ImportedAnimationClip>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub root_scale: f32,
    pub root_offset: [f32; 3],
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ImportedMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub material: Option<ImportedMaterial>,
    pub embedded_textures: Vec<ExtractedTexture>,
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[u8; 4]>,
    pub bind_positions: Vec<[f32; 3]>,
    pub bind_normals: Vec<[f32; 3]>,
}

impl ImportedMesh {
    pub fn normalize_for_editor(&mut self) {
        if self.uvs.len() != self.positions.len() {
            self.uvs.resize(self.positions.len(), [0.0, 0.0]);
        }
        if self.positions.is_empty() {
            self.bounds_min = [0.0; 3];
            self.bounds_max = [0.0; 3];
            return;
        }
        let (min_b, max_b) = compute_bounds(&self.positions);
        let extent_x = max_b[0] - min_b[0];
        let extent_y = max_b[1] - min_b[1];
        let extent_z = max_b[2] - min_b[2];
        let max_extent = extent_x.max(extent_y).max(extent_z);
        let scale = if max_extent > 10.0 {
            2.0 / max_extent
        } else {
            1.0
        };
        let center_x = (min_b[0] + max_b[0]) * 0.5;
        let center_z = (min_b[2] + max_b[2]) * 0.5;
        let base_y = min_b[1];
        for pos in &mut self.positions {
            pos[0] = (pos[0] - center_x) * scale;
            pos[1] = (pos[1] - base_y) * scale;
            pos[2] = (pos[2] - center_z) * scale;
        }
        let (new_min, new_max) = compute_bounds(&self.positions);
        self.bounds_min = new_min;
        self.bounds_max = new_max;
    }
}

pub fn is_supported_model_extension(ext: &str) -> bool {
    let trimmed = ext.trim().trim_start_matches('.');
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "obj" | "glb" | "gltf" | "fbx" | "stl" | "ply" | "dae" | "off" | "blend"
    )
}

pub fn load_obj_str(src: &str) -> Result<ImportedMesh, String> {
    load_obj_str_with_base(src, None)
}

pub fn load_obj_file(path: &Path) -> Result<ImportedMesh, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read OBJ file: {e}"))?;
    load_obj_str_with_base(&src, path.parent())
}

pub fn load_obj_str_with_base(src: &str, base_dir: Option<&Path>) -> Result<ImportedMesh, String> {
    let est_verts = (src.len() / 64).clamp(32, crate::import_guard::MAX_VERTICES);
    let mut raw_positions: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut raw_normals: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut raw_uvs: Vec<[f32; 2]> = Vec::with_capacity(est_verts);

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(est_verts);
    let mut explicit_normal: Vec<bool> = Vec::with_capacity(est_verts);
    let mut indices: Vec<u32> = Vec::with_capacity(est_verts.saturating_mul(3));
    let mut dedup: HashMap<(usize, Option<usize>, Option<usize>), u32> =
        HashMap::with_capacity(est_verts);
    let mut face_verts: Vec<u32> = Vec::with_capacity(8);

    let mut mtl_libs: Vec<String> = Vec::new();
    let mut active_usemtl: Option<String> = None;

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        match tag {
            "mtllib" => {
                let rest = line[tag.len()..].trim();
                if !rest.is_empty() {
                    mtl_libs.push(rest.to_string());
                }
            }
            "usemtl" => {
                if active_usemtl.is_none() {
                    let rest = line[tag.len()..].trim();
                    if !rest.is_empty() {
                        active_usemtl = Some(rest.to_string());
                    }
                }
            }
            "v" => {
                let x = parse_f32_token(parts.next(), line_idx + 1, "v.x")?;
                let y = parse_f32_token(parts.next(), line_idx + 1, "v.y")?;
                let z = parse_f32_token(parts.next(), line_idx + 1, "v.z")?;
                raw_positions.push([x, y, z]);
            }
            "vn" => {
                let x = parse_f32_token(parts.next(), line_idx + 1, "vn.x")?;
                let y = parse_f32_token(parts.next(), line_idx + 1, "vn.y")?;
                let z = parse_f32_token(parts.next(), line_idx + 1, "vn.z")?;
                raw_normals.push(normalize3([x, y, z]));
            }
            "vt" => {
                let u = parse_f32_token(parts.next(), line_idx + 1, "vt.u")?;
                let v = parse_f32_token(parts.next(), line_idx + 1, "vt.v")?;
                raw_uvs.push([u, 1.0 - v]);
            }
            "f" => {
                face_verts.clear();
                for token in parts {
                    let (v_opt, vt_opt, vn_opt) = parse_obj_face_vertex(token, line_idx + 1)?;
                    let v_raw = v_opt.ok_or_else(|| {
                        format!("line {}: face vertex missing position index", line_idx + 1)
                    })?;
                    let v_idx = resolve_obj_index(v_raw, raw_positions.len(), line_idx + 1, "v")?;
                    let vt_idx = match vt_opt {
                        Some(raw) => {
                            Some(resolve_obj_index(raw, raw_uvs.len(), line_idx + 1, "vt")?)
                        }
                        None => None,
                    };
                    let vn_idx = match vn_opt {
                        Some(raw) => Some(resolve_obj_index(
                            raw,
                            raw_normals.len(),
                            line_idx + 1,
                            "vn",
                        )?),
                        None => None,
                    };
                    let key = (v_idx, vt_idx, vn_idx);
                    let out_idx = if let Some(&existing) = dedup.get(&key) {
                        existing
                    } else {
                        crate::import_guard::checked_alloc_count(
                            positions.len() + 1,
                            std::mem::size_of::<[f32; 3]>(),
                            crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
                            "OBJ vertices",
                        )?;
                        let next_idx = u32::try_from(positions.len())
                            .map_err(|_| "mesh exceeds u32 vertex limit".to_string())?;
                        positions.push(raw_positions[v_idx]);
                        uvs.push(vt_idx.map(|i| raw_uvs[i]).unwrap_or([0.0, 0.0]));
                        if let Some(ni) = vn_idx {
                            normals.push(raw_normals[ni]);
                            explicit_normal.push(true);
                        } else {
                            normals.push([0.0, 0.0, 0.0]);
                            explicit_normal.push(false);
                        }
                        dedup.insert(key, next_idx);
                        next_idx
                    };
                    face_verts.push(out_idx);
                }
                if face_verts.len() < 3 {
                    return Err(format!(
                        "line {}: face requires at least 3 vertices",
                        line_idx + 1
                    ));
                }
                let new_indices = indices.len().saturating_add((face_verts.len() - 2).saturating_mul(3));
                crate::import_guard::checked_alloc_count(
                    new_indices,
                    std::mem::size_of::<u32>(),
                    crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
                    "OBJ indices",
                )?;
                for k in 1..face_verts.len() - 1 {
                    indices.push(face_verts[0]);
                    indices.push(face_verts[k]);
                    indices.push(face_verts[k + 1]);
                }
            }
            _ => {}
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("OBJ contains no geometry".to_string());
    }

    if explicit_normal.iter().any(|&has| !has) {
        let computed = compute_smooth_normals(&positions, &indices);
        for (i, has) in explicit_normal.iter().enumerate() {
            if !*has {
                normals[i] = computed[i];
            }
        }
    }

    let (material, embedded_textures) = resolve_obj_material(
        base_dir,
        &mtl_libs,
        active_usemtl.as_deref(),
    );

    let (bounds_min, bounds_max) = compute_bounds(&positions);
    Ok(ImportedMesh {
        positions,
        normals,
        uvs,
        colors: Vec::new(),
        indices,
        bounds_min,
        bounds_max,
        material,
        embedded_textures,
        ..Default::default()
    })
}

fn resolve_obj_material(
    base_dir: Option<&Path>,
    mtl_libs: &[String],
    usemtl: Option<&str>,
) -> (Option<ImportedMaterial>, Vec<ExtractedTexture>) {
    let Some(dir) = base_dir else {
        return (None, Vec::new());
    };
    let mut materials: HashMap<String, (ImportedMaterial, std::path::PathBuf)> = HashMap::new();
    let mut first_name: Option<String> = None;

    for lib in mtl_libs {
        let normalized = lib.replace('\\', "/");
        let mtl_path = if let Some(candidate) =
            crate::import_guard::safe_resolve_companion_path(dir, lib).filter(|p| p.is_file())
        {
            candidate
        } else if !normalized.contains("..") {
            let Some(file_name) = Path::new(&normalized).file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(fallback) =
                crate::import_guard::safe_resolve_companion_path(dir, file_name)
                    .filter(|p| p.is_file())
            else {
                continue;
            };
            fallback
        } else {
            continue;
        };
        if let Ok(mtl_src) = std::fs::read_to_string(&mtl_path) {
            let this_mtl_dir = mtl_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| dir.to_path_buf());
            let (parsed, first) = parse_mtl_str(&mtl_src);
            if first_name.is_none() {
                first_name = first;
            }
            for (k, v) in parsed {
                materials.entry(k).or_insert((v, this_mtl_dir.clone()));
            }
        }
    }

    let selected_key = usemtl
        .filter(|name| materials.contains_key(*name))
        .map(str::to_string)
        .or(first_name);

    let Some((mut mat, mat_dir)) = selected_key.and_then(|k| materials.remove(&k)) else {
        return (None, Vec::new());
    };

    let mut embedded_textures = Vec::new();
    let mut path_to_idx: HashMap<String, usize> = HashMap::new();
    let mut hash_map: HashMap<u64, Vec<usize>> = HashMap::new();
    resolve_material_external_textures(
        &mat_dir,
        &mut mat,
        &mut embedded_textures,
        &mut path_to_idx,
        &mut hash_map,
    );

    (Some(mat), embedded_textures)
}

fn resolve_material_external_textures(
    mtl_dir: &Path,
    mat: &mut ImportedMaterial,
    embedded_textures: &mut Vec<ExtractedTexture>,
    path_to_idx: &mut HashMap<String, usize>,
    hash_map: &mut HashMap<u64, Vec<usize>>,
) {
    if let Some(rel) = mat.albedo_rel_path.clone() {
        if let Some(idx) = load_external_texture_if_exists(
            mtl_dir,
            &rel,
            embedded_textures,
            path_to_idx,
            hash_map,
        ) {
            mat.albedo_tex_index = Some(idx);
        }
    }
    if let Some(rel) = mat.normal_rel_path.clone() {
        if let Some(idx) = load_external_texture_if_exists(
            mtl_dir,
            &rel,
            embedded_textures,
            path_to_idx,
            hash_map,
        ) {
            mat.normal_tex_index = Some(idx);
        }
    }
    if let Some(rel) = mat.orm_rel_path.clone() {
        if let Some(idx) = load_external_texture_if_exists(
            mtl_dir,
            &rel,
            embedded_textures,
            path_to_idx,
            hash_map,
        ) {
            mat.orm_tex_index = Some(idx);
        }
    }
    if let Some(rel) = mat.occlusion_rel_path.clone() {
        if let Some(idx) = load_external_texture_if_exists(
            mtl_dir,
            &rel,
            embedded_textures,
            path_to_idx,
            hash_map,
        ) {
            mat.occlusion_tex_index = Some(idx);
        }
    }
    if let Some(rel) = mat.emissive_rel_path.clone() {
        if let Some(idx) = load_external_texture_if_exists(
            mtl_dir,
            &rel,
            embedded_textures,
            path_to_idx,
            hash_map,
        ) {
            mat.emissive_tex_index = Some(idx);
        }
    }
}

fn push_dedup_texture(
    textures: &mut Vec<ExtractedTexture>,
    hash_map: &mut HashMap<u64, Vec<usize>>,
    name: String,
    bytes: Vec<u8>,
    extension: String,
) -> usize {
    let content_hash = crate::fnv1a_64(&bytes);
    if let Some(candidates) = hash_map.get(&content_hash) {
        for &idx in candidates {
            if textures[idx].bytes == bytes {
                return idx;
            }
        }
    }
    let idx = textures.len();
    textures.push(ExtractedTexture {
        name,
        bytes,
        extension,
        content_hash,
    });
    hash_map.entry(content_hash).or_default().push(idx);
    idx
}

fn load_external_texture_if_exists(
    base_dir: &Path,
    rel_path: &str,
    embedded_textures: &mut Vec<ExtractedTexture>,
    path_to_idx: &mut HashMap<String, usize>,
    hash_map: &mut HashMap<u64, Vec<usize>>,
) -> Option<usize> {
    let normalized = rel_path.replace('\\', "/");
    let cache_key = format!("{}::{}", base_dir.display(), normalized);
    if let Some(&existing) = path_to_idx.get(&cache_key) {
        return Some(existing);
    }
    let target = if let Some(full) =
        crate::import_guard::safe_resolve_companion_path(base_dir, rel_path)
            .filter(|p| p.is_file())
    {
        full
    } else if !normalized.contains("..") {
        let fname = Path::new(&normalized).file_name()?.to_str()?;
        crate::import_guard::safe_resolve_companion_path(base_dir, fname)
            .filter(|p| p.is_file())?
    } else {
        return None;
    };
    let bytes = std::fs::read(&target).ok()?;
    let ext = detect_image_extension(&bytes, None, Some(&normalized));
    let name = Path::new(&normalized)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(sanitize_texture_name)
        .unwrap_or_else(|| format!("tex_{}", embedded_textures.len()));
    let idx = push_dedup_texture(embedded_textures, hash_map, name, bytes, ext);
    path_to_idx.insert(cache_key, idx);
    Some(idx)
}

fn parse_mtl_str(src: &str) -> (HashMap<String, ImportedMaterial>, Option<String>) {
    let mut materials: HashMap<String, ImportedMaterial> = HashMap::new();
    let mut first_name: Option<String> = None;
    let mut current_name: Option<String> = None;
    let mut current_mat = ImportedMaterial::default();
    let mut explicit_pr = false;

    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        let rest = line[tag.len()..].trim();
        match tag {
            "newmtl" => {
                if let Some(prev_name) = current_name.take() {
                    materials.insert(prev_name, std::mem::take(&mut current_mat));
                }
                if !rest.is_empty() {
                    if first_name.is_none() {
                        first_name = Some(rest.to_string());
                    }
                    current_name = Some(rest.to_string());
                    current_mat = ImportedMaterial {
                        name: rest.to_string(),
                        ..ImportedMaterial::default()
                    };
                    explicit_pr = false;
                }
            }
            "Kd" => {
                if let (Some(r), Some(g), Some(b)) = (
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    current_mat.base_color[0] = r.clamp(0.0, 1.0);
                    current_mat.base_color[1] = g.clamp(0.0, 1.0);
                    current_mat.base_color[2] = b.clamp(0.0, 1.0);
                }
            }
            "d" => {
                if let Some(a) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    let clamped = a.clamp(0.0, 1.0);
                    current_mat.base_color[3] = clamped;
                    current_mat.opacity = clamped;
                    if clamped < 0.999 {
                        current_mat.alpha_mode = 2;
                    }
                }
            }
            "Tr" => {
                if let Some(t) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    let clamped = (1.0 - t).clamp(0.0, 1.0);
                    current_mat.base_color[3] = clamped;
                    current_mat.opacity = clamped;
                    if clamped < 0.999 {
                        current_mat.alpha_mode = 2;
                    }
                }
            }
            "Ke" => {
                if let (Some(r), Some(g), Some(b)) = (
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                    parts.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    current_mat.emissive = [r.max(0.0), g.max(0.0), b.max(0.0)];
                }
            }
            "Pr" => {
                if let Some(r) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    current_mat.roughness = r.clamp(0.0, 1.0);
                    explicit_pr = true;
                }
            }
            "Ns" => {
                if !explicit_pr {
                    if let Some(ns) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                        current_mat.roughness =
                            (2.0 / (ns.max(0.0) + 2.0)).sqrt().clamp(0.04, 1.0);
                    }
                }
            }
            "Pm" => {
                if let Some(m) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    current_mat.metallic = m.clamp(0.0, 1.0);
                }
            }
            "map_Kd" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.albedo_rel_path = Some(p);
                }
            }
            "map_Ke" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.emissive_rel_path = Some(p);
                }
            }
            "map_Bump" | "map_bump" | "bump" | "norm" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.normal_rel_path = Some(p);
                }
            }
            "map_Pm" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.metallic_rel_path = Some(p);
                }
            }
            "map_Pr" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.roughness_rel_path = Some(p);
                }
            }
            "map_Ns" => {
                if current_mat.roughness_rel_path.is_none() {
                    if let Some(p) = extract_mtl_map_path(rest) {
                        current_mat.roughness_rel_path = Some(p);
                    }
                }
            }
            "map_ao" | "map_AO" => {
                if let Some(p) = extract_mtl_map_path(rest) {
                    current_mat.occlusion_rel_path = Some(p);
                }
            }
            _ => {}
        }
    }

    if let Some(last_name) = current_name {
        materials.insert(last_name, current_mat);
    }

    (materials, first_name)
}

fn extract_mtl_map_path(rest: &str) -> Option<String> {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        if tok.starts_with('-') {
            let skip = match tok {
                "-bm" | "-boost" | "-texres" | "-imfchan" | "-clamp" | "-blendu" | "-blendv" => 2,
                "-mm" => 3,
                "-o" | "-s" | "-t" => {
                    let mut k = 1usize;
                    while i + k < tokens.len() && k <= 3 && tokens[i + k].parse::<f32>().is_ok() {
                        k += 1;
                    }
                    k
                }
                _ => 2,
            };
            i += skip;
        } else {
            let joined = tokens[i..].join(" ").replace('\\', "/");
            if !joined.is_empty() {
                return Some(joined);
            }
            return None;
        }
    }
    None
}

fn parse_glb_to_json_and_buffers(bytes: &[u8]) -> Result<(JsonValue, Vec<Vec<u8>>), String> {
    if bytes.len() < 12 {
        return Err("GLB buffer too short for header".to_string());
    }
    let magic = read_u32_le(bytes, 0)?;
    if magic != GLB_MAGIC {
        return Err(format!("invalid GLB magic: 0x{magic:08x}"));
    }
    let version = read_u32_le(bytes, 4)?;
    if version != GLB_VERSION {
        return Err(format!("unsupported GLB version: {version}"));
    }
    let declared_len = read_u32_le(bytes, 8)? as usize;
    if declared_len < 12 || declared_len > bytes.len() {
        return Err("GLB declared length out of bounds".to_string());
    }

    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;
    let mut cursor = 12usize;

    while cursor + 8 <= declared_len {
        let chunk_len = read_u32_le(bytes, cursor)? as usize;
        let chunk_type = read_u32_le(bytes, cursor + 4)?;
        let data_start = cursor + 8;
        let data_end = data_start
            .checked_add(chunk_len)
            .ok_or_else(|| "GLB chunk length overflow".to_string())?;
        if data_end > declared_len {
            return Err("GLB chunk exceeds declared file length".to_string());
        }
        match chunk_type {
            GLB_CHUNK_JSON => {
                if json_chunk.is_none() {
                    json_chunk = Some(&bytes[data_start..data_end]);
                }
            }
            GLB_CHUNK_BIN => {
                if bin_chunk.is_none() {
                    bin_chunk = Some(&bytes[data_start..data_end]);
                }
            }
            _ => {}
        }
        cursor = data_end;
    }

    let json_bytes = json_chunk.ok_or_else(|| "GLB missing JSON chunk".to_string())?;
    let json_str = std::str::from_utf8(json_bytes)
        .map_err(|_| "GLB JSON chunk is not valid UTF-8".to_string())?;
    let root = parse_json(json_str)?;

    let mut buffers = Vec::new();
    if let Some(bin) = bin_chunk {
        buffers.push(bin.to_vec());
    } else {
        buffers.push(Vec::new());
    }
    if let Some(buf_defs) = root.get_array("buffers") {
        for (idx, buf_def) in buf_defs.iter().enumerate() {
            if idx == 0 {
                if buffers[0].is_empty() {
                    if let Some(uri) = buf_def.get_str("uri") {
                        if uri.starts_with("data:") {
                            buffers[0] = decode_data_uri(uri)?;
                        }
                    }
                }
            } else if let Some(uri) = buf_def.get_str("uri") {
                if uri.starts_with("data:") {
                    buffers.push(decode_data_uri(uri)?);
                } else {
                    buffers.push(Vec::new());
                }
            } else {
                buffers.push(Vec::new());
            }
        }
    }

    Ok((root, buffers))
}

fn parse_gltf_to_json_and_buffers(
    src: &str,
    base_dir: Option<&Path>,
) -> Result<(JsonValue, Vec<Vec<u8>>), String> {
    let root = parse_json(src)?;
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    if let Some(buf_defs) = root.get_array("buffers") {
        for buf_def in buf_defs {
            if let Some(uri) = buf_def.get_str("uri") {
                if uri.starts_with("data:") {
                    buffers.push(decode_data_uri(uri)?);
                } else {
                    let dir = base_dir.ok_or_else(|| {
                        format!("glTF external buffer '{uri}' requires base_dir")
                    })?;
                    let decoded_rel = percent_decode(uri);
                    let bin_path =
                        crate::import_guard::safe_resolve_companion_path(dir, &decoded_rel)
                            .ok_or_else(|| {
                                format!("glTF external buffer path '{uri}' escapes model directory")
                            })?;
                    let data = std::fs::read(&bin_path)
                        .map_err(|e| format!("failed to read glTF buffer '{uri}': {e}"))?;
                    buffers.push(data);
                }
            } else {
                buffers.push(Vec::new());
            }
        }
    }
    Ok((root, buffers))
}

pub fn load_glb_bytes(bytes: &[u8]) -> Result<ImportedMesh, String> {
    let (root, buffers) = parse_glb_to_json_and_buffers(bytes)?;
    load_gltf_document(&root, &buffers, None)
}

pub fn load_glb_scene_bytes(bytes: &[u8], root_name: &str) -> Result<ImportedScene, String> {
    match crate::gltf_backend::load_glb_scene_bytes_v2(bytes, root_name, &mut |_, _| {}) {
        Ok(scene) => Ok(scene),
        Err(ref e) if e == "FALLBACK_LEGACY" => {
            let (root, buffers) = parse_glb_to_json_and_buffers(bytes)?;
            load_gltf_scene_document(&root, &buffers, None, root_name, &mut |_, _| {})
        }
        Err(e) => Err(e),
    }
}

pub fn load_gltf_str(src: &str, base_dir: Option<&Path>) -> Result<ImportedMesh, String> {
    let (root, buffers) = parse_gltf_to_json_and_buffers(src, base_dir)?;
    load_gltf_document(&root, &buffers, base_dir)
}

pub fn load_gltf_scene_str(
    src: &str,
    base_dir: Option<&Path>,
    root_name: &str,
) -> Result<ImportedScene, String> {
    match crate::gltf_backend::load_gltf_scene_str_v2(src, base_dir, root_name, &mut |_, _| {}) {
        Ok(scene) => Ok(scene),
        Err(ref e) if e == "FALLBACK_LEGACY" => {
            let (root, buffers) = parse_gltf_to_json_and_buffers(src, base_dir)?;
            load_gltf_scene_document(&root, &buffers, base_dir, root_name, &mut |_, _| {})
        }
        Err(e) => Err(e),
    }
}

pub fn load_gltf_file(path: &Path) -> Result<ImportedMesh, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read glTF file: {e}"))?;
    load_gltf_str(&src, path.parent())
}

pub fn load_fbx_bytes(bytes: &[u8]) -> Result<ImportedMesh, String> {
    let nodes = if bytes.starts_with(FBX_BINARY_MAGIC) {
        parse_fbx_binary(bytes)?
    } else {
        let src = std::str::from_utf8(bytes)
            .map_err(|_| "FBX file is neither binary FBX nor valid UTF-8 ASCII FBX".to_string())?;
        parse_fbx_ascii(src)?
    };
    build_mesh_from_fbx_nodes(&nodes)
}

pub fn load_model_file(path: &Path) -> Result<ImportedMesh, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| "model file path has no extension".to_string())?;

    let mut mesh = match ext.as_str() {
        "obj" => load_obj_file(path)?,
        "glb" => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read GLB file: {e}"))?;
            load_glb_bytes(&bytes)?
        }
        "gltf" => load_gltf_file(path)?,
        "fbx" => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read FBX file: {e}"))?;
            load_fbx_bytes(&bytes)?
        }
        "stl" => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read STL file: {e}"))?;
            load_stl_bytes(&bytes)?
        }
        "ply" => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read PLY file: {e}"))?;
            load_ply_bytes(&bytes)?
        }
        "dae" => {
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read DAE file: {e}"))?;
            load_dae_str(&src)?
        }
        "off" => {
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read OFF file: {e}"))?;
            load_off_str(&src)?
        }
        "blend" => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read BLEND file: {e}"))?;
            load_blend_bytes(&bytes)?
        }
        other => {
            return Err(format!("unsupported 3D model extension: .{other}"));
        }
    };

    mesh.normalize_for_editor();
    Ok(mesh)
}

pub fn load_model_scene(path: &Path) -> Result<ImportedScene, String> {
    load_model_scene_with_progress(path, |_, _| {})
}

pub fn load_model_scene_with_progress<F: FnMut(f32, &str)>(
    path: &Path,
    mut on_progress: F,
) -> Result<ImportedScene, String> {
    on_progress(0.05, "Inspecting model file");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| "model file path has no extension".to_string())?;
    let root_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Model")
        .to_string();

    let scene = match ext.as_str() {
        "glb" => {
            on_progress(0.15, "Reading GLB file");
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read GLB file: {e}"))?;
            on_progress(0.30, "Parsing GLB document");
            match crate::gltf_backend::load_glb_scene_bytes_v2(&bytes, &root_name, &mut on_progress) {
                Ok(scene) => scene,
                Err(ref e) if e == "FALLBACK_LEGACY" => {
                    let (root, buffers) = parse_glb_to_json_and_buffers(&bytes)?;
                    load_gltf_scene_document(&root, &buffers, path.parent(), &root_name, &mut on_progress)?
                }
                Err(e) => return Err(e),
            }
        }
        "gltf" => {
            on_progress(0.15, "Reading glTF file");
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read glTF file: {e}"))?;
            on_progress(0.30, "Parsing glTF document");
            match crate::gltf_backend::load_gltf_scene_str_v2(&src, path.parent(), &root_name, &mut on_progress) {
                Ok(scene) => scene,
                Err(ref e) if e == "FALLBACK_LEGACY" => {
                    let (root, buffers) = parse_gltf_to_json_and_buffers(&src, path.parent())?;
                    load_gltf_scene_document(&root, &buffers, path.parent(), &root_name, &mut on_progress)?
                }
                Err(e) => return Err(e),
            }
        }
        "obj" => {
            on_progress(0.15, "Reading OBJ file");
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read OBJ file: {e}"))?;
            on_progress(0.35, "Parsing OBJ groups and materials");
            load_obj_scene_str_with_base(&src, path.parent(), &root_name)?
        }
        "fbx" => {
            on_progress(0.20, "Reading FBX file");
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read FBX file: {e}"))?;
            on_progress(0.50, "Parsing FBX scene");
            match crate::ufbx_backend::load_fbx_scene_bytes_v2(&bytes, path.parent(), &root_name) {

                Ok(mut fbx_scene) => {
                    if fbx_scene.root_name.is_empty() || fbx_scene.root_name == "Model" {
                        fbx_scene.root_name = root_name;
                    }
                    fbx_scene
                }
                Err(scene_err) => match load_fbx_bytes(&bytes) {
                    Ok(mesh) => wrap_single_mesh_as_scene(root_name, mesh),
                    Err(_) => return Err(scene_err),
                },
            }
        }
        "stl" => {
            on_progress(0.20, "Reading STL file");
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read STL file: {e}"))?;
            on_progress(0.50, "Parsing STL geometry");
            wrap_single_mesh_as_scene(root_name, load_stl_bytes(&bytes)?)
        }
        "ply" => {
            on_progress(0.20, "Reading PLY file");
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read PLY file: {e}"))?;
            on_progress(0.50, "Parsing PLY geometry");
            wrap_single_mesh_as_scene(root_name, load_ply_bytes(&bytes)?)
        }
        "dae" => {
            on_progress(0.20, "Reading DAE file");
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read DAE file: {e}"))?;
            on_progress(0.50, "Parsing COLLADA geometry");
            wrap_single_mesh_as_scene(root_name, load_dae_str(&src)?)
        }
        "off" => {
            on_progress(0.20, "Reading OFF file");
            let src = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read OFF file: {e}"))?;
            on_progress(0.50, "Parsing OFF geometry");
            wrap_single_mesh_as_scene(root_name, load_off_str(&src)?)
        }
        "blend" => {
            on_progress(0.20, "Reading BLEND file");
            let bytes = std::fs::read(path)
                .map_err(|e| format!("failed to read BLEND file: {e}"))?;
            on_progress(0.50, "Parsing BLEND geometry");
            wrap_single_mesh_as_scene(root_name, load_blend_bytes(&bytes)?)
        }
        other => {
            return Err(format!("unsupported 3D model extension: .{other}"));
        }
    };

    on_progress(1.0, "Model import complete");
    Ok(scene)
}

pub(crate) fn compute_scene_root_normalization(
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
    has_bounds: bool,
) -> (f32, [f32; 3]) {
    if !has_bounds {
        return (1.0, [0.0, 0.0, 0.0]);
    }
    let root_scale = 1.0f32;
    let center_x = (bounds_min[0] + bounds_max[0]) * 0.5;
    let center_z = (bounds_min[2] + bounds_max[2]) * 0.5;
    let base_y = bounds_min[1];
    let root_offset = [
        -center_x * root_scale,
        -base_y * root_scale,
        -center_z * root_scale,
    ];
    (root_scale, root_offset)
}

fn wrap_single_mesh_as_scene(root_name: String, mut mesh: ImportedMesh) -> ImportedScene {
    if mesh.uvs.len() != mesh.positions.len() {
        mesh.uvs.resize(mesh.positions.len(), [0.0, 0.0]);
    }
    let has_bounds = !mesh.positions.is_empty();
    let (bounds_min, bounds_max) = if has_bounds {
        compute_bounds(&mesh.positions)
    } else {
        ([0.0; 3], [0.0; 3])
    };
    mesh.bounds_min = bounds_min;
    mesh.bounds_max = bounds_max;
    let (root_scale, root_offset) =
        compute_scene_root_normalization(bounds_min, bounds_max, has_bounds);

    let textures = std::mem::take(&mut mesh.embedded_textures);
    let materials: Vec<ImportedMaterial> = mesh.material.take().into_iter().collect();
    let material_index = if materials.is_empty() { None } else { Some(0) };

    let submeshes = vec![ImportedSubMesh {
        name: root_name.clone(),
        mesh,
        material_index,
        pivot_offset: [0.0, 0.0, 0.0],
    }];
    let nodes = vec![ImportedSceneNode {
        name: root_name.clone(),
        parent: None,
        translation: [0.0, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        submesh_indices: vec![0],
        light_index: None,
        skin_index: None,
        custom_properties: BTreeMap::new(),
        ..Default::default()
    }];

    ImportedScene {
        root_name,
        nodes,
        submeshes,
        materials,
        textures,
        lights: Vec::new(),
        skeletons: Vec::new(),
        animations: Vec::new(),
        bounds_min,
        bounds_max,
        root_scale,
        root_offset,
        warnings: Vec::new(),
    }
}

struct ObjBucket {
    group_name: String,
    material_name: Option<String>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    explicit_normal: Vec<bool>,
    indices: Vec<u32>,
    dedup: HashMap<(usize, Option<usize>, Option<usize>), u32>,
}

pub fn load_obj_scene_str_with_base(
    src: &str,
    base_dir: Option<&Path>,
    root_name: &str,
) -> Result<ImportedScene, String> {
    let est_verts = (src.len() / 64).clamp(32, crate::import_guard::MAX_VERTICES);
    let mut raw_positions: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut raw_normals: Vec<[f32; 3]> = Vec::with_capacity(est_verts);
    let mut raw_uvs: Vec<[f32; 2]> = Vec::with_capacity(est_verts);

    let mut mtl_libs: Vec<String> = Vec::new();
    let mut current_object = root_name.to_string();
    let mut current_group: Option<String> = None;
    let mut current_mtl: Option<String> = None;

    let mut buckets: Vec<ObjBucket> = Vec::new();
    let mut bucket_map: HashMap<(String, Option<String>), usize> = HashMap::new();
    let mut face_verts: Vec<u32> = Vec::with_capacity(8);

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        let rest = line[tag.len()..].trim();
        match tag {
            "mtllib" => {
                if !rest.is_empty() {
                    mtl_libs.push(rest.to_string());
                }
            }
            "o" => {
                current_object = if rest.is_empty() {
                    root_name.to_string()
                } else {
                    rest.to_string()
                };
                current_group = None;
            }
            "g" => {
                current_group = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_string())
                };
            }
            "usemtl" => {
                current_mtl = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_string())
                };
            }
            "v" => {
                let x = parse_f32_token(parts.next(), line_idx + 1, "v.x")?;
                let y = parse_f32_token(parts.next(), line_idx + 1, "v.y")?;
                let z = parse_f32_token(parts.next(), line_idx + 1, "v.z")?;
                raw_positions.push([x, y, z]);
            }
            "vn" => {
                let x = parse_f32_token(parts.next(), line_idx + 1, "vn.x")?;
                let y = parse_f32_token(parts.next(), line_idx + 1, "vn.y")?;
                let z = parse_f32_token(parts.next(), line_idx + 1, "vn.z")?;
                raw_normals.push(normalize3([x, y, z]));
            }
            "vt" => {
                let u = parse_f32_token(parts.next(), line_idx + 1, "vt.u")?;
                let v = parse_f32_token(parts.next(), line_idx + 1, "vt.v")?;
                raw_uvs.push([u, 1.0 - v]);
            }
            "f" => {
                let group_name = current_group
                    .clone()
                    .unwrap_or_else(|| current_object.clone());
                let bucket_key = (group_name.clone(), current_mtl.clone());
                let bucket_idx = if let Some(&idx) = bucket_map.get(&bucket_key) {
                    idx
                } else {
                    let idx = buckets.len();
                    buckets.push(ObjBucket {
                        group_name,
                        material_name: current_mtl.clone(),
                        positions: Vec::new(),
                        normals: Vec::new(),
                        uvs: Vec::new(),
                        explicit_normal: Vec::new(),
                        indices: Vec::new(),
                        dedup: HashMap::new(),
                    });
                    bucket_map.insert(bucket_key, idx);
                    idx
                };
                let bucket = &mut buckets[bucket_idx];
                face_verts.clear();
                for token in parts {
                    let (v_opt, vt_opt, vn_opt) = parse_obj_face_vertex(token, line_idx + 1)?;
                    let v_raw = v_opt.ok_or_else(|| {
                        format!("line {}: face vertex missing position index", line_idx + 1)
                    })?;
                    let v_idx = resolve_obj_index(v_raw, raw_positions.len(), line_idx + 1, "v")?;
                    let vt_idx = match vt_opt {
                        Some(raw) => {
                            Some(resolve_obj_index(raw, raw_uvs.len(), line_idx + 1, "vt")?)
                        }
                        None => None,
                    };
                    let vn_idx = match vn_opt {
                        Some(raw) => Some(resolve_obj_index(
                            raw,
                            raw_normals.len(),
                            line_idx + 1,
                            "vn",
                        )?),
                        None => None,
                    };
                    let key = (v_idx, vt_idx, vn_idx);
                    let out_idx = if let Some(&existing) = bucket.dedup.get(&key) {
                        existing
                    } else {
                        crate::import_guard::checked_alloc_count(
                            bucket.positions.len() + 1,
                            std::mem::size_of::<[f32; 3]>(),
                            crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
                            "OBJ scene vertices",
                        )?;
                        let next_idx = u32::try_from(bucket.positions.len())
                            .map_err(|_| "mesh exceeds u32 vertex limit".to_string())?;
                        bucket.positions.push(raw_positions[v_idx]);
                        bucket
                            .uvs
                            .push(vt_idx.map(|i| raw_uvs[i]).unwrap_or([0.0, 0.0]));
                        if let Some(ni) = vn_idx {
                            bucket.normals.push(raw_normals[ni]);
                            bucket.explicit_normal.push(true);
                        } else {
                            bucket.normals.push([0.0, 0.0, 0.0]);
                            bucket.explicit_normal.push(false);
                        }
                        bucket.dedup.insert(key, next_idx);
                        next_idx
                    };
                    face_verts.push(out_idx);
                }
                if face_verts.len() < 3 {
                    return Err(format!(
                        "line {}: face requires at least 3 vertices",
                        line_idx + 1
                    ));
                }
                let new_indices = bucket
                    .indices
                    .len()
                    .saturating_add((face_verts.len() - 2).saturating_mul(3));
                crate::import_guard::checked_alloc_count(
                    new_indices,
                    std::mem::size_of::<u32>(),
                    crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
                    "OBJ scene indices",
                )?;
                for k in 1..face_verts.len() - 1 {
                    bucket.indices.push(face_verts[0]);
                    bucket.indices.push(face_verts[k]);
                    bucket.indices.push(face_verts[k + 1]);
                }
            }
            _ => {}
        }
    }

    buckets.retain(|b| !b.positions.is_empty() && !b.indices.is_empty());
    if buckets.is_empty() {
        return Err("OBJ contains no geometry".to_string());
    }

    let mut parsed_mtls: HashMap<String, (ImportedMaterial, std::path::PathBuf)> = HashMap::new();
    if let Some(dir) = base_dir {
        for lib in &mtl_libs {
            let normalized = lib.replace('\\', "/");
            let mtl_path = if let Some(candidate) =
                crate::import_guard::safe_resolve_companion_path(dir, lib).filter(|p| p.is_file())
            {
                candidate
            } else if !normalized.contains("..") {
                let Some(file_name) = Path::new(&normalized).file_name().and_then(|s| s.to_str())
                else {
                    continue;
                };
                let Some(fallback) =
                    crate::import_guard::safe_resolve_companion_path(dir, file_name)
                        .filter(|p| p.is_file())
                else {
                    continue;
                };
                fallback
            } else {
                continue;
            };
            if let Ok(mtl_src) = std::fs::read_to_string(&mtl_path) {
                let this_mtl_dir = mtl_path
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| dir.to_path_buf());
                let (parsed, _) = parse_mtl_str(&mtl_src);
                for (k, v) in parsed {
                    parsed_mtls.entry(k).or_insert((v, this_mtl_dir.clone()));
                }
            }
        }
    }

    let mut materials: Vec<ImportedMaterial> = Vec::new();
    let mut mat_name_to_idx: HashMap<String, usize> = HashMap::new();
    let mut textures: Vec<ExtractedTexture> = Vec::new();
    let mut path_to_idx: HashMap<String, usize> = HashMap::new();
    let mut hash_map: HashMap<u64, Vec<usize>> = HashMap::new();

    let mut group_counts: HashMap<String, usize> = HashMap::new();
    for b in &buckets {
        *group_counts.entry(b.group_name.clone()).or_insert(0) += 1;
    }

    let mut submeshes: Vec<ImportedSubMesh> = Vec::with_capacity(buckets.len());
    let mut nodes: Vec<ImportedSceneNode> = Vec::with_capacity(buckets.len());
    let mut scene_min = [f32::INFINITY; 3];
    let mut scene_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;

    for mut bucket in buckets {
        if bucket.explicit_normal.iter().any(|&has| !has) {
            let computed = compute_smooth_normals(&bucket.positions, &bucket.indices);
            for (i, has) in bucket.explicit_normal.iter().enumerate() {
                if !*has {
                    bucket.normals[i] = computed[i];
                }
            }
        }

        let material_index = if let Some(ref mtl_name) = bucket.material_name {
            if let Some(&idx) = mat_name_to_idx.get(mtl_name) {
                Some(idx)
            } else if let Some((mut mat, mat_dir)) = parsed_mtls.remove(mtl_name) {
                if mat.name.is_empty() {
                    mat.name = mtl_name.clone();
                }
                resolve_material_external_textures(
                    &mat_dir,
                    &mut mat,
                    &mut textures,
                    &mut path_to_idx,
                    &mut hash_map,
                );
                let idx = materials.len();
                materials.push(mat);
                mat_name_to_idx.insert(mtl_name.clone(), idx);
                Some(idx)
            } else {
                None
            }
        } else {
            None
        };

        let (bounds_min, bounds_max) = compute_bounds(&bucket.positions);
        for axis in 0..3 {
            scene_min[axis] = scene_min[axis].min(bounds_min[axis]);
            scene_max[axis] = scene_max[axis].max(bounds_max[axis]);
        }
        has_bounds = true;

        let multi_in_group = group_counts.get(&bucket.group_name).copied().unwrap_or(0) > 1;
        let sub_name = match (&bucket.material_name, multi_in_group) {
            (Some(mtl), true) => format!("{}_{}", bucket.group_name, mtl),
            _ => bucket.group_name.clone(),
        };

        let sub_idx = submeshes.len();
        submeshes.push(ImportedSubMesh {
            name: sub_name.clone(),
            mesh: ImportedMesh {
                positions: bucket.positions,
                normals: bucket.normals,
                uvs: bucket.uvs,
                colors: Vec::new(),
                indices: bucket.indices,
                bounds_min,
                bounds_max,
                material: None,
                embedded_textures: Vec::new(),
                ..Default::default()
            },
            material_index,
            pivot_offset: [0.0, 0.0, 0.0],
        });
        nodes.push(ImportedSceneNode {
            name: sub_name,
            parent: None,
            translation: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            submesh_indices: vec![sub_idx],
            light_index: None,
            skin_index: None,
            custom_properties: BTreeMap::new(),
            ..Default::default()
        });
    }

    let (bounds_min, bounds_max) = if has_bounds {
        (scene_min, scene_max)
    } else {
        ([0.0; 3], [0.0; 3])
    };
    let (root_scale, root_offset) =
        compute_scene_root_normalization(bounds_min, bounds_max, has_bounds);
    recenter_scene_submesh_pivots(&mut nodes, &mut submeshes);

    Ok(ImportedScene {
        root_name: root_name.to_string(),
        nodes,
        submeshes,
        materials,
        textures,
        lights: Vec::new(),
        skeletons: Vec::new(),
        animations: Vec::new(),
        bounds_min,
        bounds_max,
        root_scale,
        root_offset,
        warnings: Vec::new(),
    })
}

struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 3]>,
    indices: Vec<u32>,
    material: Option<ImportedMaterial>,
    embedded_textures: Vec<ExtractedTexture>,
    skin_joints: Vec<[u16; 4]>,
    skin_weights: Vec<[u8; 4]>,
    bind_positions: Vec<[f32; 3]>,
    bind_normals: Vec<[f32; 3]>,
}

struct PrimitiveSkinData<'a> {
    joints: &'a [[u16; 4]],
    weights: &'a [[u8; 4]],
    bind_positions: &'a [[f32; 3]],
    bind_normals: &'a [[f32; 3]],
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
            material: None,
            embedded_textures: Vec::new(),
            skin_joints: Vec::new(),
            skin_weights: Vec::new(),
            bind_positions: Vec::new(),
            bind_normals: Vec::new(),
        }
    }

    fn reserve(&mut self, verts: usize, indices: usize) {
        self.positions.reserve(verts);
        self.normals.reserve(verts);
        self.uvs.reserve(verts);
        self.indices.reserve(indices);
    }

    fn push_colors(&mut self, prim_colors: Option<&[[f32; 3]]>, prev_verts: usize, vert_count: usize) {
        if let Some(cols) = prim_colors {
            if self.colors.len() < prev_verts {
                self.colors.resize(prev_verts, [1.0, 1.0, 1.0]);
            }
            if cols.len() >= vert_count {
                self.colors.extend_from_slice(&cols[..vert_count]);
            } else {
                self.colors.extend_from_slice(cols);
                self.colors.resize(prev_verts + vert_count, [1.0, 1.0, 1.0]);
            }
        } else if !self.colors.is_empty() {
            self.colors.resize(prev_verts + vert_count, [1.0, 1.0, 1.0]);
        }
    }

    fn push_skin_data(
        &mut self,
        prim_skin: Option<PrimitiveSkinData<'_>>,
        prev_verts: usize,
        vert_count: usize,
    ) {
        let target_len = prev_verts + vert_count;
        if let Some(sd) = prim_skin {
            if self.skin_joints.len() < prev_verts {
                let start = self.skin_joints.len();
                self.skin_joints.resize(prev_verts, [0; 4]);
                self.skin_weights.resize(prev_verts, [255, 0, 0, 0]);
                let pos_end = prev_verts.min(self.positions.len());
                if start < pos_end {
                    self.bind_positions.extend_from_slice(&self.positions[start..pos_end]);
                }
                self.bind_positions.resize(prev_verts, [0.0, 0.0, 0.0]);
                let norm_end = prev_verts.min(self.normals.len());
                if start < norm_end {
                    self.bind_normals.extend_from_slice(&self.normals[start..norm_end]);
                }
                self.bind_normals.resize(prev_verts, [0.0, 1.0, 0.0]);
            }
            let copy_len = vert_count
                .min(sd.joints.len())
                .min(sd.weights.len())
                .min(sd.bind_positions.len())
                .min(sd.bind_normals.len());
            self.skin_joints.extend_from_slice(&sd.joints[..copy_len]);
            self.skin_weights.extend_from_slice(&sd.weights[..copy_len]);
            self.bind_positions.extend_from_slice(&sd.bind_positions[..copy_len]);
            self.bind_normals.extend_from_slice(&sd.bind_normals[..copy_len]);
            if copy_len < vert_count {
                let pad_start = prev_verts + copy_len;
                self.skin_joints.resize(target_len, [0; 4]);
                self.skin_weights.resize(target_len, [255, 0, 0, 0]);
                let pos_end = target_len.min(self.positions.len());
                if pad_start < pos_end {
                    self.bind_positions.extend_from_slice(&self.positions[pad_start..pos_end]);
                }
                self.bind_positions.resize(target_len, [0.0, 0.0, 0.0]);
                let norm_end = target_len.min(self.normals.len());
                if pad_start < norm_end {
                    self.bind_normals.extend_from_slice(&self.normals[pad_start..norm_end]);
                }
                self.bind_normals.resize(target_len, [0.0, 1.0, 0.0]);
            }
        } else if !self.skin_joints.is_empty() {
            self.skin_joints.resize(target_len, [0; 4]);
            self.skin_weights.resize(target_len, [255, 0, 0, 0]);
            let pos_end = target_len.min(self.positions.len());
            if prev_verts < pos_end {
                self.bind_positions.extend_from_slice(&self.positions[prev_verts..pos_end]);
            }
            self.bind_positions.resize(target_len, [0.0, 0.0, 0.0]);
            let norm_end = target_len.min(self.normals.len());
            if prev_verts < norm_end {
                self.bind_normals.extend_from_slice(&self.normals[prev_verts..norm_end]);
            }
            self.bind_normals.resize(target_len, [0.0, 1.0, 0.0]);
        }
    }

    fn append_transformed(
        &mut self,
        prim_positions: &[[f32; 3]],
        prim_normals: Option<&[[f32; 3]]>,
        prim_uvs: &[[f32; 2]],
        prim_indices: &[u32],
        world: Mat4,
    ) -> Result<(), String> {
        self.append_transformed_with_colors(
            prim_positions,
            prim_normals,
            prim_uvs,
            None,
            prim_indices,
            world,
        )
    }

    fn append_transformed_with_colors(
        &mut self,
        prim_positions: &[[f32; 3]],
        prim_normals: Option<&[[f32; 3]]>,
        prim_uvs: &[[f32; 2]],
        prim_colors: Option<&[[f32; 3]]>,
        prim_indices: &[u32],
        world: Mat4,
    ) -> Result<(), String> {
        self.append_transformed_with_colors_and_skin(
            prim_positions,
            prim_normals,
            prim_uvs,
            prim_colors,
            None,
            prim_indices,
            world,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn append_transformed_with_colors_and_skin(
        &mut self,
        prim_positions: &[[f32; 3]],
        prim_normals: Option<&[[f32; 3]]>,
        prim_uvs: &[[f32; 2]],
        prim_colors: Option<&[[f32; 3]]>,
        prim_skin: Option<PrimitiveSkinData<'_>>,
        prim_indices: &[u32],
        world: Mat4,
    ) -> Result<(), String> {
        if prim_positions.is_empty() || prim_indices.is_empty() {
            return Ok(());
        }
        let upper3 = Mat3::from_mat4(world);
        let det = upper3.determinant();
        let flip_winding = det < 0.0;
        let normal_mat = if det.abs() > 1e-12 {
            upper3.inverse().transpose()
        } else {
            Mat3::IDENTITY
        };

        let prev_verts = self.positions.len();
        let base_vertex = u32::try_from(prev_verts)
            .map_err(|_| "combined mesh exceeds u32 vertex limit".to_string())?;
        let vert_count = prim_positions.len();
        let tri_count = (prim_indices.len() / 3) * 3;
        self.reserve(vert_count, tri_count);

        if let Some(raw_norms) = prim_normals {
            for &p in prim_positions {
                self.positions
                    .push(world.transform_point3(Vec3::from(p)).to_array());
            }
            for &n in raw_norms {
                self.normals
                    .push(normalize3((normal_mat * Vec3::from(n)).to_array()));
            }
            if prim_uvs.len() >= vert_count {
                self.uvs.extend_from_slice(&prim_uvs[..vert_count]);
            } else {
                self.uvs.extend_from_slice(prim_uvs);
                self.uvs
                    .resize(self.positions.len(), [0.0, 0.0]);
            }
            self.push_colors(prim_colors, prev_verts, vert_count);
            self.push_skin_data(prim_skin, prev_verts, vert_count);
            for tri in prim_indices.chunks_exact(3) {
                let (i0, i1, i2) = if flip_winding {
                    (tri[0], tri[2], tri[1])
                } else {
                    (tri[0], tri[1], tri[2])
                };
                self.indices.push(
                    base_vertex
                        .checked_add(i0)
                        .ok_or_else(|| "combined mesh index overflow".to_string())?,
                );
                self.indices.push(
                    base_vertex
                        .checked_add(i1)
                        .ok_or_else(|| "combined mesh index overflow".to_string())?,
                );
                self.indices.push(
                    base_vertex
                        .checked_add(i2)
                        .ok_or_else(|| "combined mesh index overflow".to_string())?,
                );
            }
            return Ok(());
        }

        let mut world_positions = Vec::with_capacity(vert_count);
        for &p in prim_positions {
            world_positions.push(world.transform_point3(Vec3::from(p)).to_array());
        }

        let mut tri_indices = Vec::with_capacity(tri_count);
        for tri in prim_indices.chunks_exact(3) {
            if flip_winding {
                tri_indices.push(tri[0]);
                tri_indices.push(tri[2]);
                tri_indices.push(tri[1]);
            } else {
                tri_indices.push(tri[0]);
                tri_indices.push(tri[1]);
                tri_indices.push(tri[2]);
            }
        }

        let world_normals = compute_smooth_normals(&world_positions, &tri_indices);
        self.positions.extend_from_slice(&world_positions);
        self.normals.extend_from_slice(&world_normals);
        if prim_uvs.len() >= vert_count {
            self.uvs.extend_from_slice(&prim_uvs[..vert_count]);
        } else {
            self.uvs.extend_from_slice(prim_uvs);
            self.uvs.resize(self.positions.len(), [0.0, 0.0]);
        }
        self.push_colors(prim_colors, prev_verts, vert_count);
        self.push_skin_data(prim_skin, prev_verts, vert_count);
        for idx in tri_indices {
            let shifted = base_vertex
                .checked_add(idx)
                .ok_or_else(|| "combined mesh index overflow".to_string())?;
            self.indices.push(shifted);
        }
        Ok(())
    }

    fn finish(self, empty_err: &str) -> Result<ImportedMesh, String> {
        if self.positions.is_empty() || self.indices.is_empty() {
            return Err(empty_err.to_string());
        }
        let (bounds_min, bounds_max) = compute_bounds(&self.positions);
        Ok(ImportedMesh {
            positions: self.positions,
            normals: self.normals,
            uvs: self.uvs,
            colors: self.colors,
            indices: self.indices,
            bounds_min,
            bounds_max,
            material: self.material,
            embedded_textures: self.embedded_textures,
            skin_joints: self.skin_joints,
            skin_weights: self.skin_weights,
            bind_positions: self.bind_positions,
            bind_normals: self.bind_normals,
        })
    }
}

fn load_gltf_document(
    root: &JsonValue,
    buffers: &[Vec<u8>],
    base_dir: Option<&Path>,
) -> Result<ImportedMesh, String> {
    validate_gltf_extensions_required(root)?;
    let buffer_views = parse_buffer_views(root)?;
    let accessors = parse_accessors(root)?;
    let meshes = root
        .get_array("meshes")
        .ok_or_else(|| "glTF JSON missing meshes array".to_string())?;

    let (est_verts, est_indices) = estimate_gltf_counts(meshes, &accessors);
    let mut builder = MeshBuilder::new();
    builder.reserve(est_verts, est_indices);

    let skins = parse_gltf_skins(root, &accessors, &buffer_views, buffers)?;
    let mut primary_material: Option<usize> = None;
    let nodes = root.get_array("nodes");

    if let Some(nodes_arr) = nodes.filter(|n| !n.is_empty()) {
        let node_worlds = compute_gltf_node_world_matrices(root, nodes_arr);
        let root_indices = collect_gltf_root_nodes(root, nodes_arr);
        for root_idx in root_indices {
            traverse_gltf_node(
                root_idx,
                Mat4::IDENTITY,
                nodes_arr,
                meshes,
                &skins,
                &node_worlds,
                &accessors,
                &buffer_views,
                buffers,
                &mut builder,
                &mut primary_material,
                0,
            )?;
        }
    }

    if builder.positions.is_empty() {
        for mesh_val in meshes {
            emit_gltf_mesh(
                mesh_val,
                Mat4::IDENTITY,
                None,
                &[],
                &[],
                &accessors,
                &buffer_views,
                buffers,
                &mut builder,
                &mut primary_material,
            )?;
        }
    }

    let (material, embedded_textures) = extract_gltf_material_and_textures(
        root,
        &buffer_views,
        buffers,
        base_dir,
        primary_material,
    );
    builder.material = material;
    builder.embedded_textures = embedded_textures;

    builder.finish("glTF contains no triangle geometry")
}

fn estimate_gltf_counts(meshes: &[JsonValue], accessors: &[AccessorDef]) -> (usize, usize) {
    let mut verts = 0usize;
    let mut indices = 0usize;
    for mesh_val in meshes {
        if let Some(primitives) = mesh_val.get_array("primitives") {
            for prim in primitives {
                if let Some(attrs) = prim.get_object("attributes") {
                    if let Some(pos_idx) = attrs.get_usize("POSITION") {
                        if let Some(acc) = accessors.get(pos_idx) {
                            verts = verts.saturating_add(acc.count);
                        }
                    }
                }
                if let Some(idx_acc) = prim.get_usize("indices") {
                    if let Some(acc) = accessors.get(idx_acc) {
                        indices = indices.saturating_add(acc.count);
                    }
                }
            }
        }
    }
    (verts, indices)
}

pub(crate) fn euler_yxz_deg_to_quat(rot_deg: [f32; 3]) -> Quat {
    (Quat::from_rotation_y(rot_deg[1].to_radians())
        * Quat::from_rotation_x(rot_deg[0].to_radians())
        * Quat::from_rotation_z(rot_deg[2].to_radians()))
    .normalize()
}

fn parse_gltf_texture_transform(tex_info: &JsonValue) -> Option<TextureTransform> {
    let khr = tex_info
        .get_object("extensions")
        .and_then(|e| e.get_object("KHR_texture_transform"))?;
    let offset = khr
        .get_array("offset")
        .filter(|a| a.len() >= 2)
        .and_then(|a| Some([a[0].as_f32()?, a[1].as_f32()?]))
        .unwrap_or([0.0, 0.0]);
    let rotation = khr.get_f32("rotation").unwrap_or(0.0);
    let scale = khr
        .get_array("scale")
        .filter(|a| a.len() >= 2)
        .and_then(|a| Some([a[0].as_f32()?, a[1].as_f32()?]))
        .unwrap_or([1.0, 1.0]);
    let tex_coord = khr.get_usize("texCoord");
    Some(TextureTransform {
        offset,
        rotation,
        scale,
        tex_coord,
    })
}

fn apply_texture_transform(uvs: &mut [[f32; 2]], tf: TextureTransform) {
    let cos_r = tf.rotation.cos();
    let sin_r = tf.rotation.sin();
    for uv in uvs {
        let su = uv[0] * tf.scale[0];
        let sv = uv[1] * tf.scale[1];
        let ru = su * cos_r + sv * sin_r;
        let rv = -su * sin_r + sv * cos_r;
        uv[0] = ru + tf.offset[0];
        uv[1] = rv + tf.offset[1];
    }
}

pub(crate) fn recenter_scene_submesh_pivots(
    nodes: &mut [ImportedSceneNode],
    submeshes: &mut [ImportedSubMesh],
) {
    let mut has_children = vec![false; nodes.len()];
    for node in nodes.iter() {
        if let Some(p) = node.parent {
            if p < has_children.len() {
                has_children[p] = true;
            }
        }
    }

    let mut under_bone = vec![false; nodes.len()];
    for (node_idx, node) in nodes.iter().enumerate() {
        if node.parent_bone.is_some() {
            under_bone[node_idx] = true;
        } else {
            let mut cur = node.parent;
            let mut depth = 0usize;
            while let Some(p) = cur {
                if p >= nodes.len() || depth > 256 {
                    break;
                }
                if nodes[p].parent_bone.is_some() {
                    under_bone[node_idx] = true;
                    break;
                }
                cur = nodes[p].parent;
                depth += 1;
            }
        }
    }

    let mut referenced = vec![false; submeshes.len()];
    let mut can_absorb_into_node = vec![true; submeshes.len()];
    let mut bone_attached_submesh = vec![false; submeshes.len()];
    for (node_idx, node) in nodes.iter().enumerate() {
        let single_leaf = !has_children[node_idx]
            && !under_bone[node_idx]
            && node.submesh_indices.len() == 1
            && node.light_index.is_none();
        for &si in &node.submesh_indices {
            if si < submeshes.len() {
                referenced[si] = true;
                if under_bone[node_idx] {
                    bone_attached_submesh[si] = true;
                    can_absorb_into_node[si] = false;
                } else if !single_leaf {
                    can_absorb_into_node[si] = false;
                }
            }
        }
    }
    for si in 0..submeshes.len() {
        if !referenced[si] {
            can_absorb_into_node[si] = false;
        }
    }

    for (si, sub) in submeshes.iter_mut().enumerate() {
        if sub.mesh.positions.is_empty()
            || !sub.mesh.skin_joints.is_empty()
            || !sub.mesh.bind_positions.is_empty()
            || bone_attached_submesh[si]
        {
            sub.pivot_offset = [0.0, 0.0, 0.0];
            continue;
        }
        let (min_b, max_b) = compute_bounds(&sub.mesh.positions);
        let c = [
            (min_b[0] + max_b[0]) * 0.5,
            (min_b[1] + max_b[1]) * 0.5,
            (min_b[2] + max_b[2]) * 0.5,
        ];
        let c_len_sq = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
        if c_len_sq > 1e-4 {
            for pos in &mut sub.mesh.positions {
                pos[0] -= c[0];
                pos[1] -= c[1];
                pos[2] -= c[2];
            }
            sub.mesh.bounds_min = [min_b[0] - c[0], min_b[1] - c[1], min_b[2] - c[2]];
            sub.mesh.bounds_max = [max_b[0] - c[0], max_b[1] - c[1], max_b[2] - c[2]];
            sub.pivot_offset = c;
        } else {
            sub.pivot_offset = [0.0, 0.0, 0.0];
        }
    }

    for (node_idx, node) in nodes.iter_mut().enumerate() {
        if !has_children[node_idx] && node.submesh_indices.len() == 1 && node.light_index.is_none()
        {
            let si = node.submesh_indices[0];
            if si < submeshes.len() && can_absorb_into_node[si] {
                let c = submeshes[si].pivot_offset;
                if c[0] != 0.0 || c[1] != 0.0 || c[2] != 0.0 {
                    let q = euler_yxz_deg_to_quat(node.rotation_deg);
                    let scaled_c = Vec3::new(
                        node.scale[0] * c[0],
                        node.scale[1] * c[1],
                        node.scale[2] * c[2],
                    );
                    let delta = q * scaled_c;
                    node.translation[0] += delta.x;
                    node.translation[1] += delta.y;
                    node.translation[2] += delta.z;
                }
            }
        }
    }

    for (si, sub) in submeshes.iter_mut().enumerate() {
        if can_absorb_into_node[si] {
            sub.pivot_offset = [0.0, 0.0, 0.0];
        }
    }
}

pub fn slerp_euler_yxz_deg(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let qa = (Quat::from_rotation_y(a[1].to_radians())
        * Quat::from_rotation_x(a[0].to_radians())
        * Quat::from_rotation_z(a[2].to_radians()))
    .normalize();
    let mut qb = (Quat::from_rotation_y(b[1].to_radians())
        * Quat::from_rotation_x(b[0].to_radians())
        * Quat::from_rotation_z(b[2].to_radians()))
    .normalize();
    if qa.dot(qb) < 0.0 {
        qb = -qb;
    }
    quat_to_euler_yxz_deg(qa.slerp(qb, t.clamp(0.0, 1.0)).normalize())
}

pub fn quat_to_euler_yxz_deg(q: Quat) -> [f32; 3] {
    let n = if q.length_squared() > 1e-12 {
        q.normalize()
    } else {
        Quat::IDENTITY
    };
    let r12 = 2.0 * (n.y * n.z - n.w * n.x);
    let rx = (-r12).clamp(-1.0, 1.0).asin();
    let cos_x = rx.cos();
    let (ry, rz) = if cos_x.abs() > 1e-5 {
        let r02 = 2.0 * (n.x * n.z + n.w * n.y);
        let r22 = 1.0 - 2.0 * (n.x * n.x + n.y * n.y);
        let r10 = 2.0 * (n.x * n.y + n.w * n.z);
        let r11 = 1.0 - 2.0 * (n.x * n.x + n.z * n.z);
        (r02.atan2(r22), r10.atan2(r11))
    } else {
        let r20 = 2.0 * (n.x * n.z - n.w * n.y);
        let r00 = 1.0 - 2.0 * (n.y * n.y + n.z * n.z);
        ((-r20).atan2(r00), 0.0)
    };
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

pub(crate) fn decompose_mat4_trs_yxz_deg(mat: Mat4) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let translation = [mat.w_axis.x, mat.w_axis.y, mat.w_axis.z];
    let mut c0 = mat.x_axis.truncate();
    let c1 = mat.y_axis.truncate();
    let c2 = mat.z_axis.truncate();
    let det = Mat3::from_cols(c0, c1, c2).determinant();
    let neg_det = det < 0.0;
    if neg_det {
        c0 = -c0;
    }
    let sx_mag = c0.length();
    let r0 = if sx_mag > 1e-8 { c0 / sx_mag } else { Vec3::X };
    let c1_orth = c1 - r0 * c1.dot(r0);
    let sy_orth = c1_orth.length();
    let r1 = if sy_orth > 1e-8 {
        c1_orth / sy_orth
    } else {
        let fallback = if r0.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let f = (fallback - r0 * fallback.dot(r0)).normalize_or_zero();
        if f.length_squared() > 1e-8 {
            f
        } else {
            Vec3::Y
        }
    };
    let c2_orth = c2 - r0 * c2.dot(r0) - r1 * c2.dot(r1);
    let sz_orth = c2_orth.length();
    let mut r2 = if sz_orth > 1e-8 {
        c2_orth / sz_orth
    } else {
        r0.cross(r1).normalize_or_zero()
    };
    let mut neg_z = false;
    if r0.cross(r1).dot(r2) < 0.0 {
        r2 = -r2;
        neg_z = true;
    }
    let rot_q = Quat::from_mat3(&Mat3::from_cols(r0, r1, r2)).normalize();
    let rotation_deg = quat_to_euler_yxz_deg(rot_q);
    let sx = if sx_mag > 1e-8 {
        if neg_det { -sx_mag } else { sx_mag }
    } else {
        0.0
    };
    let c1_len = c1.length();
    let sy = if c1_len > 1e-8 {
        if sy_orth > 1e-8 { sy_orth } else { c1_len }
    } else {
        0.0
    };
    let c2_len = c2.length();
    let sz = if c2_len > 1e-8 {
        let mag = if sz_orth > 1e-8 { sz_orth } else { c2_len };
        if neg_z { -mag } else { mag }
    } else {
        0.0
    };
    (translation, rotation_deg, [sx, sy, sz])
}

fn gltf_node_trs_and_matrix(node: &JsonValue) -> ([f32; 3], [f32; 3], [f32; 3], Mat4) {
    if let Some(mat_arr) = node.get_array("matrix") {
        if mat_arr.len() == 16 {
            let mut cols = [0.0f32; 16];
            let mut ok = true;
            for (i, val) in mat_arr.iter().enumerate() {
                if let Some(f) = val.as_f32() {
                    cols[i] = f;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                let mat = Mat4::from_cols_array(&cols);
                let (t, r, s) = decompose_mat4_trs_yxz_deg(mat);
                return (t, r, s, mat);
            }
        }
    }
    let translation = node
        .get_array("translation")
        .and_then(parse_json_vec3)
        .unwrap_or(Vec3::ZERO);
    let rotation = node
        .get_array("rotation")
        .and_then(parse_json_quat)
        .unwrap_or(Quat::IDENTITY);
    let scale = node
        .get_array("scale")
        .and_then(parse_json_vec3)
        .unwrap_or(Vec3::ONE);
    let mat = Mat4::from_scale_rotation_translation(scale, rotation, translation);
    (
        translation.to_array(),
        quat_to_euler_yxz_deg(rotation),
        scale.to_array(),
        mat,
    )
}

fn json_value_to_string(val: &JsonValue) -> String {
    match val {
        JsonValue::Null => "null".to_string(),
        JsonValue::Bool(b) => b.to_string(),
        JsonValue::Number(n) => {
            if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        JsonValue::String(s) => s.clone(),
        JsonValue::Array(arr) => {
            let parts: Vec<String> = arr.iter().map(json_value_to_string).collect();
            format!("[{}]", parts.join(", "))
        }
        JsonValue::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{k}: {}", json_value_to_string(&map[k])))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn flatten_json_extras_prefixed(
    val: &JsonValue,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
    overwrite: bool,
) {
    match val {
        JsonValue::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                let child_key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                match &map[k] {
                    JsonValue::Object(_) => {
                        flatten_json_extras_prefixed(&map[k], &child_key, out, overwrite);
                    }
                    other => {
                        let value = json_value_to_string(other);
                        if overwrite {
                            out.insert(child_key, value);
                        } else {
                            out.entry(child_key).or_insert(value);
                        }
                    }
                }
            }
        }
        other => {
            let key = if prefix.is_empty() {
                "extras".to_string()
            } else {
                prefix.to_string()
            };
            let value = json_value_to_string(other);
            if overwrite {
                out.insert(key, value);
            } else {
                out.entry(key).or_insert(value);
            }
        }
    }
}

fn normalize_gltf_light_intensity(kind: ImportedLightKind, raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    match kind {
        ImportedLightKind::Directional => raw.clamp(0.0, 50.0),
        ImportedLightKind::Point | ImportedLightKind::Spot => {
            if raw <= 50.0 {
                raw
            } else {
                (50.0 + (raw - 50.0).sqrt()).min(100.0)
            }
        }
    }
}

fn extract_gltf_lights(
    root: &JsonValue,
    warnings: &mut Vec<String>,
) -> (Vec<ImportedLight>, Vec<Option<usize>>) {
    let Some(lights_arr) = root
        .get_object("extensions")
        .and_then(|e| e.get_object("KHR_lights_punctual"))
        .and_then(|lp| lp.get_array("lights"))
    else {
        return (Vec::new(), Vec::new());
    };

    let mut lights = Vec::with_capacity(lights_arr.len());
    let mut index_map = vec![None; lights_arr.len()];

    for (idx, light_json) in lights_arr.iter().enumerate() {
        let kind = match light_json.get_str("type") {
            Some("point") => ImportedLightKind::Point,
            Some("spot") => ImportedLightKind::Spot,
            Some("directional") => ImportedLightKind::Directional,
            other => {
                warnings.push(format!(
                    "skipped unsupported KHR_lights_punctual type: {}",
                    other.unwrap_or("<missing>")
                ));
                continue;
            }
        };
        let name = light_json
            .get_str("name")
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Light_{idx}"));
        let color = light_json
            .get_array("color")
            .and_then(|c| {
                if c.len() >= 3 {
                    Some([
                        c[0].as_f32()?.max(0.0),
                        c[1].as_f32()?.max(0.0),
                        c[2].as_f32()?.max(0.0),
                    ])
                } else {
                    None
                }
            })
            .unwrap_or([1.0, 1.0, 1.0]);
        let raw_intensity = light_json.get_f32("intensity").unwrap_or(1.0);
        let intensity = normalize_gltf_light_intensity(kind, raw_intensity);
        let range = match kind {
            ImportedLightKind::Directional => 0.0,
            ImportedLightKind::Point | ImportedLightKind::Spot => light_json
                .get_f32("range")
                .filter(|r| r.is_finite() && *r > 0.0)
                .unwrap_or(10.0),
        };
        let (inner_cone_deg, outer_cone_deg) = if kind == ImportedLightKind::Spot {
            let spot_obj = light_json.get_object("spot");
            let inner_rad = spot_obj
                .and_then(|s| s.get_f32("innerConeAngle"))
                .unwrap_or(0.0)
                .max(0.0);
            let outer_rad = spot_obj
                .and_then(|s| s.get_f32("outerConeAngle"))
                .unwrap_or(FRAC_PI_4)
                .max(inner_rad);
            let inner = inner_rad.to_degrees().clamp(0.0, 89.0);
            let outer = outer_rad.to_degrees().clamp(inner.max(1.0), 89.9);
            (inner, outer)
        } else {
            (0.0, 45.0)
        };

        let out_idx = lights.len();
        lights.push(ImportedLight {
            name,
            kind,
            color,
            intensity,
            range,
            inner_cone_deg,
            outer_cone_deg,
        });
        index_map[idx] = Some(out_idx);
    }

    (lights, index_map)
}

fn extract_gltf_all_materials_and_textures(
    root: &JsonValue,
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    base_dir: Option<&Path>,
) -> (Vec<ImportedMaterial>, Vec<ExtractedTexture>) {
    let images_arr = root.get_array("images").unwrap_or(&[]);
    let mut embedded_textures: Vec<ExtractedTexture> = Vec::new();
    let mut hash_map: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut image_to_embedded: Vec<Option<usize>> = vec![None; images_arr.len()];
    let mut image_to_rel_path: Vec<Option<String>> = vec![None; images_arr.len()];

    for (img_idx, img) in images_arr.iter().enumerate() {
        let mime = img.get_str("mimeType");
        let explicit_name = img
            .get_str("name")
            .filter(|s| !s.is_empty())
            .map(sanitize_texture_name);

        if let Some(bv_idx) = img.get_usize("bufferView") {
            if let Some(bv) = buffer_views.get(bv_idx) {
                if let Some(buf) = buffers.get(bv.buffer) {
                    if let Some(end) = bv.byte_offset.checked_add(bv.byte_length) {
                        if end <= buf.len() {
                            let data = buf[bv.byte_offset..end].to_vec();
                            let ext = detect_image_extension(&data, mime, None);
                            let name = explicit_name.unwrap_or_else(|| format!("tex_{img_idx}"));
                            let emb_idx = push_dedup_texture(
                                &mut embedded_textures,
                                &mut hash_map,
                                name,
                                data,
                                ext,
                            );
                            image_to_embedded[img_idx] = Some(emb_idx);
                        }
                    }
                }
            }
        } else if let Some(uri) = img.get_str("uri") {
            if uri.starts_with("data:") {
                if let Ok(data) = decode_data_uri(uri) {
                    let uri_mime = extract_data_uri_mime(uri);
                    let ext = detect_image_extension(&data, mime.or(uri_mime), None);
                    let name = explicit_name.unwrap_or_else(|| format!("tex_{img_idx}"));
                    let emb_idx = push_dedup_texture(
                        &mut embedded_textures,
                        &mut hash_map,
                        name,
                        data,
                        ext,
                    );
                    image_to_embedded[img_idx] = Some(emb_idx);
                }
            } else {
                let decoded_rel = percent_decode(uri).replace('\\', "/");
                if !decoded_rel.is_empty() {
                    image_to_rel_path[img_idx] = Some(decoded_rel.clone());
                    if let Some(dir) = base_dir {
                        if let Some(candidate) =
                            crate::import_guard::safe_resolve_companion_path(dir, &decoded_rel)
                                .filter(|p| p.is_file())
                        {
                            if let Ok(data) = std::fs::read(&candidate) {
                                let ext =
                                    detect_image_extension(&data, mime, Some(&decoded_rel));
                                let name = explicit_name
                                    .or_else(|| {
                                        Path::new(&decoded_rel)
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .filter(|s| !s.is_empty())
                                            .map(sanitize_texture_name)
                                    })
                                    .unwrap_or_else(|| format!("tex_{img_idx}"));
                                let emb_idx = push_dedup_texture(
                                    &mut embedded_textures,
                                    &mut hash_map,
                                    name,
                                    data,
                                    ext,
                                );
                                image_to_embedded[img_idx] = Some(emb_idx);
                            }
                        }
                    }
                }
            }
        }
    }

    let textures_arr = root.get_array("textures").unwrap_or(&[]);
    let samplers_arr = root.get_array("samplers").unwrap_or(&[]);
    let materials_arr = root.get_array("materials").unwrap_or(&[]);
    if materials_arr.is_empty() {
        return (Vec::new(), embedded_textures);
    }

    let resolve_sampler =
        |tex_info: Option<&JsonValue>| -> Option<(ImportedWrapMode, ImportedWrapMode, ImportedFilterMode)> {
            let info = tex_info?;
            let tex_idx = info.get_usize("index")?;
            let tex_obj = textures_arr.get(tex_idx)?;
            let sampler_idx = tex_obj.get_usize("sampler")?;
            let sampler_obj = samplers_arr.get(sampler_idx)?;
            Some((
                parse_gltf_wrap_mode(sampler_obj.get_usize("wrapS")),
                parse_gltf_wrap_mode(sampler_obj.get_usize("wrapT")),
                parse_gltf_filter_mode(
                    sampler_obj.get_usize("magFilter"),
                    sampler_obj.get_usize("minFilter"),
                ),
            ))
        };

    let resolve_tex =
        |tex_info: Option<&JsonValue>| -> (Option<usize>, Option<String>, Option<usize>) {
            let Some(info) = tex_info else {
                return (None, None, None);
            };
            let Some(tex_idx) = info.get_usize("index") else {
                return (None, None, None);
            };
            let Some(tex_obj) = textures_arr.get(tex_idx) else {
                return (None, None, None);
            };
            let img_idx = tex_obj
                .get_usize("source")
                .or_else(|| {
                    tex_obj
                        .get_object("extensions")
                        .and_then(|ext| ext.get_object("EXT_texture_webp"))
                        .and_then(|webp| webp.get_usize("source"))
                })
                .or_else(|| {
                    tex_obj
                        .get_object("extensions")
                        .and_then(|ext| ext.get_object("KHR_texture_basisu"))
                        .and_then(|basisu| basisu.get_usize("source"))
                });
            let Some(img_i) = img_idx else {
                return (None, None, None);
            };
            let emb = image_to_embedded.get(img_i).copied().flatten();
            let rel = image_to_rel_path.get(img_i).cloned().flatten();
            (emb, rel, Some(img_i))
        };

    let mut materials = Vec::with_capacity(materials_arr.len());
    for (mat_idx, mat_json) in materials_arr.iter().enumerate() {
        let mut mat = ImportedMaterial {
            name: mat_json
                .get_str("name")
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Material_{mat_idx}")),
            ..ImportedMaterial::default()
        };

        let mut orm_img_idx: Option<usize> = None;
        let mut base_color_tf: Option<TextureTransform> = None;
        let mut base_color_tc: Option<usize> = None;
        let mut fallback_tf: Option<TextureTransform> = None;
        let mut fallback_tc: Option<usize> = None;
        let mut has_albedo_tex_obj = false;
        let mut albedo_sampler: Option<(ImportedWrapMode, ImportedWrapMode, ImportedFilterMode)> =
            None;
        let mut fallback_sampler: Option<(ImportedWrapMode, ImportedWrapMode, ImportedFilterMode)> =
            None;

        let mut record_tex_info =
            |tex_info: Option<&JsonValue>, is_base_color: bool| {
                let Some(info) = tex_info else {
                    return;
                };
                let tf = parse_gltf_texture_transform(info);
                let eff_tc = tf
                    .and_then(|t| t.tex_coord)
                    .or_else(|| info.get_usize("texCoord"));
                if is_base_color {
                    base_color_tf = tf;
                    base_color_tc = eff_tc;
                } else {
                    if fallback_tf.is_none() {
                        fallback_tf = tf;
                    }
                    if fallback_tc.is_none() {
                        fallback_tc = eff_tc;
                    }
                }
            };

        if let Some(pbr) = mat_json.get_object("pbrMetallicRoughness") {
            if let Some(bcf) = pbr.get_array("baseColorFactor") {
                if bcf.len() >= 4 {
                    if let (Some(r), Some(g), Some(b), Some(a)) = (
                        bcf[0].as_f32(),
                        bcf[1].as_f32(),
                        bcf[2].as_f32(),
                        bcf[3].as_f32(),
                    ) {
                        mat.base_color = [r, g, b, a];
                        mat.opacity = a.clamp(0.0, 1.0);
                    }
                }
            }
            let base_tex_obj = pbr.get_object("baseColorTexture");
            record_tex_info(base_tex_obj, true);
            if base_tex_obj.is_some() {
                has_albedo_tex_obj = true;
                albedo_sampler = resolve_sampler(base_tex_obj);
            }
            let (albedo_idx, albedo_rel, _) = resolve_tex(base_tex_obj);
            mat.albedo_tex_index = albedo_idx;
            mat.albedo_rel_path = albedo_rel;

            let mr_tex_obj = pbr.get_object("metallicRoughnessTexture");
            record_tex_info(mr_tex_obj, false);
            if fallback_sampler.is_none() {
                fallback_sampler = resolve_sampler(mr_tex_obj);
            }
            let (orm_idx, orm_rel, orm_img) = resolve_tex(mr_tex_obj);
            mat.orm_tex_index = orm_idx;
            mat.orm_rel_path = orm_rel;
            orm_img_idx = orm_img;

            let has_orm = mat.orm_tex_index.is_some() || mat.orm_rel_path.is_some();
            mat.metallic = pbr
                .get_f32("metallicFactor")
                .unwrap_or(if has_orm { 1.0 } else { 0.0 })
                .clamp(0.0, 1.0);
            mat.roughness = pbr.get_f32("roughnessFactor").unwrap_or(1.0).clamp(0.0, 1.0);
        }

        if let Some(sg) = mat_json
            .get_object("extensions")
            .and_then(|e| e.get_object("KHR_materials_pbrSpecularGlossiness"))
        {
            if let Some(df) = sg.get_array("diffuseFactor") {
                if df.len() >= 4 {
                    if let (Some(r), Some(g), Some(b), Some(a)) = (
                        df[0].as_f32(),
                        df[1].as_f32(),
                        df[2].as_f32(),
                        df[3].as_f32(),
                    ) {
                        mat.base_color = [r, g, b, a];
                        mat.opacity = a.clamp(0.0, 1.0);
                    }
                }
            }
            let diff_tex_obj = sg.get_object("diffuseTexture");
            if diff_tex_obj.is_some() {
                record_tex_info(diff_tex_obj, true);
                let (diff_idx, diff_rel, _) = resolve_tex(diff_tex_obj);
                mat.albedo_tex_index = diff_idx;
                mat.albedo_rel_path = diff_rel;
                has_albedo_tex_obj = true;
                albedo_sampler = resolve_sampler(diff_tex_obj);
            }
            let sg_tex_obj = sg.get_object("specularGlossinessTexture");
            if sg_tex_obj.is_some() {
                record_tex_info(sg_tex_obj, false);
                if fallback_sampler.is_none() {
                    fallback_sampler = resolve_sampler(sg_tex_obj);
                }
                mat.custom_properties
                    .insert("khr_specular_glossiness_texture".to_string(), "true".to_string());
            }
            let glossiness = sg.get_f32("glossinessFactor").unwrap_or(1.0).clamp(0.0, 1.0);
            mat.roughness = (1.0 - glossiness).clamp(0.04, 1.0);
            let mut sg_metallic = 0.0f32;
            if let Some(sf) = sg.get_array("specularFactor") {
                if sf.len() >= 3 {
                    if let (Some(sr), Some(sg_c), Some(sb)) =
                        (sf[0].as_f32(), sf[1].as_f32(), sf[2].as_f32())
                    {
                        let sr = sr.clamp(0.0, 1.0);
                        let sg_c = sg_c.clamp(0.0, 1.0);
                        let sb = sb.clamp(0.0, 1.0);
                        mat.custom_properties.insert(
                            "khr_specular_factor".to_string(),
                            format!("{sr:.3},{sg_c:.3},{sb:.3}"),
                        );
                        let max_spec = sr.max(sg_c).max(sb);
                        let diff_lum = 0.299 * mat.base_color[0]
                            + 0.587 * mat.base_color[1]
                            + 0.114 * mat.base_color[2];
                        if max_spec > 0.5 && diff_lum < 0.3 {
                            sg_metallic = ((max_spec - 0.5) * 2.0).clamp(0.0, 1.0);
                        }
                    }
                }
            }
            mat.metallic = sg_metallic;
        }

        let normal_tex_obj = mat_json.get_object("normalTexture");
        record_tex_info(normal_tex_obj, false);
        if fallback_sampler.is_none() {
            fallback_sampler = resolve_sampler(normal_tex_obj);
        }
        let (normal_idx, normal_rel, _) = resolve_tex(normal_tex_obj);
        mat.normal_tex_index = normal_idx;
        mat.normal_rel_path = normal_rel;
        mat.normal_scale = normal_tex_obj
            .and_then(|o| o.get_f32("scale"))
            .unwrap_or(1.0)
            .clamp(0.0, 4.0);

        if let Some(occ_obj) = mat_json.get_object("occlusionTexture") {
            record_tex_info(Some(occ_obj), false);
            if fallback_sampler.is_none() {
                fallback_sampler = resolve_sampler(Some(occ_obj));
            }
            let (occ_idx, occ_rel, occ_img) = resolve_tex(Some(occ_obj));
            mat.occlusion_tex_index = occ_idx;
            mat.occlusion_rel_path = occ_rel;
            mat.occlusion_strength = occ_obj.get_f32("strength").unwrap_or(1.0).clamp(0.0, 1.0);
            let shares_image = (occ_img.is_some() && occ_img == orm_img_idx)
                || (occ_idx.is_some() && occ_idx == mat.orm_tex_index)
                || (mat.occlusion_rel_path.is_some() && mat.occlusion_rel_path == mat.orm_rel_path);
            mat.has_packed_ao = shares_image;
        }

        let emissive_tex_obj = mat_json.get_object("emissiveTexture");
        record_tex_info(emissive_tex_obj, false);
        if fallback_sampler.is_none() {
            fallback_sampler = resolve_sampler(emissive_tex_obj);
        }
        let (emissive_idx, emissive_rel, _) = resolve_tex(emissive_tex_obj);
        mat.emissive_tex_index = emissive_idx;
        mat.emissive_rel_path = emissive_rel;

        let chosen_sampler = if has_albedo_tex_obj {
            albedo_sampler
        } else {
            fallback_sampler
        };
        if let Some((wu, wv, flt)) = chosen_sampler {
            mat.wrap_u = wu;
            mat.wrap_v = wv;
            mat.filter = flt;
        }

        mat.uv_transform = base_color_tf.or(fallback_tf);
        mat.uv_tex_coord = base_color_tc
            .or_else(|| mat.uv_transform.and_then(|t| t.tex_coord))
            .or(fallback_tc)
            .unwrap_or(0);

        if let Some(ef) = mat_json.get_array("emissiveFactor") {
            if ef.len() >= 3 {
                if let (Some(r), Some(g), Some(b)) =
                    (ef[0].as_f32(), ef[1].as_f32(), ef[2].as_f32())
                {
                    mat.emissive = [r, g, b];
                }
            }
        }
        mat.emissive_strength = mat_json
            .get_object("extensions")
            .and_then(|e| e.get_object("KHR_materials_emissive_strength"))
            .and_then(|es| es.get_f32("emissiveStrength"))
            .unwrap_or(1.0)
            .max(0.0);

        mat.alpha_mode = match mat_json.get_str("alphaMode") {
            Some("MASK") => 1,
            Some("BLEND") => 2,
            _ => 0,
        };
        mat.alpha_cutoff = mat_json.get_f32("alphaCutoff").unwrap_or(0.5).clamp(0.0, 1.0);
        mat.double_sided = mat_json.get_bool("doubleSided").unwrap_or(false);
        mat.unlit = mat_json
            .get_object("extensions")
            .and_then(|e| e.get_object("KHR_materials_unlit"))
            .is_some();

        if let Some(exts) = mat_json.get_object("extensions") {
            if let Some(ior_ext) = exts.get_object("KHR_materials_ior") {
                if let Some(ior) = ior_ext.get_f32("ior").filter(|v| v.is_finite()) {
                    mat.custom_properties
                        .insert("khr_ior".to_string(), format!("{:.3}", ior.clamp(1.0, 3.0)));
                }
            }
            if let Some(spec_ext) = exts.get_object("KHR_materials_specular") {
                if let Some(sf) = spec_ext.get_f32("specularFactor").filter(|v| v.is_finite()) {
                    mat.custom_properties.insert(
                        "khr_specular_factor_ext".to_string(),
                        format!("{:.3}", sf.clamp(0.0, 1.0)),
                    );
                }
            }
            if let Some(cc_ext) = exts.get_object("KHR_materials_clearcoat") {
                let cc_factor = cc_ext
                    .get_f32("clearcoatFactor")
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let cc_rough = cc_ext
                    .get_f32("clearcoatRoughnessFactor")
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                if cc_factor > 0.0 {
                    mat.custom_properties
                        .insert("khr_clearcoat_factor".to_string(), format!("{cc_factor:.3}"));
                    mat.custom_properties.insert(
                        "khr_clearcoat_roughness".to_string(),
                        format!("{cc_rough:.3}"),
                    );
                    if cc_factor > 0.25 && mat.orm_tex_index.is_none() && mat.orm_rel_path.is_none() {
                        let blend = (cc_factor * 0.35).clamp(0.0, 0.35);
                        mat.roughness = (mat.roughness * (1.0 - blend) + cc_rough * blend).clamp(0.04, 1.0);
                    }
                }
            }
            if let Some(tr_ext) = exts.get_object("KHR_materials_transmission") {
                let tr_factor = tr_ext
                    .get_f32("transmissionFactor")
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                if tr_factor > 0.0 {
                    mat.custom_properties.insert(
                        "khr_transmission_factor".to_string(),
                        format!("{tr_factor:.3}"),
                    );
                    if tr_factor > 0.1 && mat.alpha_mode == 0 {
                        mat.alpha_mode = 2;
                        mat.opacity = (mat.opacity * (1.0 - tr_factor * 0.85)).clamp(0.10, 1.0);
                    }
                }
            }
        }

        if let Some(extras) = mat_json.get("extras") {
            flatten_json_extras_prefixed(extras, "", &mut mat.custom_properties, true);
        }

        materials.push(mat);
    }

    (materials, embedded_textures)
}

fn parse_gltf_wrap_mode(val: Option<usize>) -> ImportedWrapMode {
    match val {
        Some(33071) => ImportedWrapMode::ClampToEdge,
        Some(33648) => ImportedWrapMode::MirroredRepeat,
        _ => ImportedWrapMode::Repeat,
    }
}

fn parse_gltf_filter_mode(mag: Option<usize>, min: Option<usize>) -> ImportedFilterMode {
    if let Some(m) = mag {
        return match m {
            9728 => ImportedFilterMode::Nearest,
            _ => ImportedFilterMode::Linear,
        };
    }
    match min {
        Some(9728 | 9984 | 9986) => ImportedFilterMode::Nearest,
        _ => ImportedFilterMode::Linear,
    }
}

fn extract_gltf_material_and_textures(
    root: &JsonValue,
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    base_dir: Option<&Path>,
    primary_material: Option<usize>,
) -> (Option<ImportedMaterial>, Vec<ExtractedTexture>) {
    let (mut materials, embedded_textures) =
        extract_gltf_all_materials_and_textures(root, buffer_views, buffers, base_dir);
    if materials.is_empty() {
        return (None, embedded_textures);
    }
    let mat_idx = primary_material
        .filter(|&i| i < materials.len())
        .unwrap_or(0);
    let mat = materials.swap_remove(mat_idx);
    (Some(mat), embedded_textures)
}

fn load_gltf_scene_document<F: FnMut(f32, &str)>(
    root: &JsonValue,
    buffers: &[Vec<u8>],
    base_dir: Option<&Path>,
    root_name: &str,
    on_progress: &mut F,
) -> Result<ImportedScene, String> {
    validate_gltf_extensions_required(root)?;
    let buffer_views = parse_buffer_views(root)?;
    let accessors = parse_accessors(root)?;
    let meshes = root.get_array("meshes").unwrap_or(&[]);
    let mut warnings = Vec::new();

    on_progress(0.45, "Extracting materials and textures");
    let (materials, textures) =
        extract_gltf_all_materials_and_textures(root, &buffer_views, buffers, base_dir);
    let (lights, light_index_map) = extract_gltf_lights(root, &mut warnings);

    let mut submeshes: Vec<ImportedSubMesh> = Vec::new();
    let mut mesh_to_submeshes: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut nodes: Vec<ImportedSceneNode> = Vec::new();
    let mut scene_min = [f32::INFINITY; 3];
    let mut scene_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;

    let skins = parse_gltf_skins(root, &accessors, &buffer_views, buffers)?;
    let mut imported_skeletons = Vec::new();

    let mut skin_joint_nodes = HashSet::new();
    let mut joint_node_to_bone: HashMap<usize, (usize, usize)> = HashMap::new();
    for (si, s) in skins.iter().enumerate() {
        for (bi, &ji) in s.joints.iter().enumerate() {
            skin_joint_nodes.insert(ji);
            joint_node_to_bone.entry(ji).or_insert((si, bi));
        }
    }
    if let Some(skins_arr) = root.get_array("skins") {
        for s_val in skins_arr {
            if let Some(skel_idx) = s_val.get_usize("skeleton") {
                skin_joint_nodes.insert(skel_idx);
            }
        }
    }

    on_progress(0.65, "Building scene hierarchy");
    if let Some(nodes_arr) = root.get_array("nodes").filter(|n| !n.is_empty()) {
        let node_worlds = compute_gltf_node_world_matrices(root, nodes_arr);
        let root_indices = collect_gltf_root_nodes(root, nodes_arr);
        let subtree_has_content =
            compute_gltf_subtree_has_content(nodes_arr, &light_index_map);
        for root_idx in root_indices {
            traverse_gltf_scene_node(
                root_idx,
                None,
                None,
                Mat4::IDENTITY,
                nodes_arr,
                meshes,
                &skins,
                &skin_joint_nodes,
                &joint_node_to_bone,
                &subtree_has_content,
                &node_worlds,
                &accessors,
                &buffer_views,
                buffers,
                &materials,
                &light_index_map,
                &mut submeshes,
                &mut mesh_to_submeshes,
                &mut nodes,
                &mut scene_min,
                &mut scene_max,
                &mut has_bounds,
                &mut warnings,
                0,
            )?;
        }
        imported_skeletons = build_imported_skeletons(root, nodes_arr, &skins, &node_worlds);
    } else if !meshes.is_empty() {
        for (mesh_idx, mesh_val) in meshes.iter().enumerate() {
            let (sub_indices, _) = emit_gltf_mesh_submeshes(
                mesh_idx,
                mesh_val,
                None,
                None,
                &[],
                &[],
                &accessors,
                &buffer_views,
                buffers,
                &materials,
                &mut submeshes,
                &mut mesh_to_submeshes,
                &mut warnings,
            )?;
            let mut custom_properties = BTreeMap::new();
            if let Some(extras) = mesh_val.get("extras") {
                flatten_json_extras_prefixed(extras, "", &mut custom_properties, true);
            }
            for &si in &sub_indices {
                for &p in &submeshes[si].mesh.positions {
                    for axis in 0..3 {
                        scene_min[axis] = scene_min[axis].min(p[axis]);
                        scene_max[axis] = scene_max[axis].max(p[axis]);
                    }
                    has_bounds = true;
                }
            }
            let node_name = mesh_val
                .get_str("name")
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Mesh_{mesh_idx}"));
            nodes.push(ImportedSceneNode {
                name: node_name,
                parent: None,
                translation: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                submesh_indices: sub_indices,
                light_index: None,
                skin_index: None,
                custom_properties,
                ..Default::default()
            });
        }
    }

    if submeshes.is_empty() && lights.is_empty() {
        return Err("glTF contains no triangle geometry or lights".to_string());
    }

    let (bounds_min, bounds_max) = if has_bounds {
        (scene_min, scene_max)
    } else {
        ([0.0; 3], [0.0; 3])
    };
    let (root_scale, root_offset) =
        compute_scene_root_normalization(bounds_min, bounds_max, has_bounds);
    recenter_scene_submesh_pivots(&mut nodes, &mut submeshes);

    let imported_animations = parse_gltf_animations(root, root.get_array("nodes").unwrap_or(&[]), &accessors, &buffer_views, buffers);

    on_progress(0.90, "Finalizing imported scene");
    Ok(ImportedScene {
        root_name: root_name.to_string(),
        nodes,
        submeshes,
        materials,
        textures,
        lights,
        skeletons: imported_skeletons,
        animations: imported_animations,
        bounds_min,
        bounds_max,
        root_scale,
        root_offset,
        warnings,
    })
}

fn compute_gltf_subtree_has_content(
    nodes_arr: &[JsonValue],
    light_index_map: &[Option<usize>],
) -> Vec<bool> {
    fn dfs(
        idx: usize,
        nodes_arr: &[JsonValue],
        light_index_map: &[Option<usize>],
        memo: &mut [Option<bool>],
        depth: usize,
    ) -> bool {
        if depth > 128 || idx >= nodes_arr.len() {
            return false;
        }
        if let Some(cached) = memo[idx] {
            return cached;
        }
        memo[idx] = Some(false);
        let node = &nodes_arr[idx];
        let mut has = node.get_usize("mesh").is_some()
            || node
                .get_object("extensions")
                .and_then(|e| e.get_object("KHR_lights_punctual"))
                .and_then(|lp| lp.get_usize("light"))
                .and_then(|raw_idx| light_index_map.get(raw_idx).copied().flatten())
                .is_some();
        if let Some(children) = node.get_array("children") {
            for ch in children {
                if let Some(ci) = ch.as_usize() {
                    if dfs(ci, nodes_arr, light_index_map, memo, depth + 1) {
                        has = true;
                    }
                }
            }
        }
        memo[idx] = Some(has);
        has
    }
    let mut memo = vec![None; nodes_arr.len()];
    for i in 0..nodes_arr.len() {
        dfs(i, nodes_arr, light_index_map, &mut memo, 0);
    }
    memo.into_iter().map(|v| v.unwrap_or(false)).collect()
}

#[allow(clippy::too_many_arguments)]
fn traverse_gltf_scene_node(
    gltf_node_idx: usize,
    parent_scene_node: Option<usize>,
    parent_bone: Option<(usize, usize)>,
    parent_world: Mat4,
    nodes_arr: &[JsonValue],
    meshes: &[JsonValue],
    skins: &[SkinDef],
    skin_joint_nodes: &HashSet<usize>,
    joint_node_to_bone: &HashMap<usize, (usize, usize)>,
    subtree_has_content: &[bool],
    node_worlds: &[Mat4],
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    materials: &[ImportedMaterial],
    light_index_map: &[Option<usize>],
    submeshes: &mut Vec<ImportedSubMesh>,
    mesh_to_submeshes: &mut HashMap<usize, Vec<usize>>,
    out_nodes: &mut Vec<ImportedSceneNode>,
    scene_min: &mut [f32; 3],
    scene_max: &mut [f32; 3],
    has_bounds: &mut bool,
    warnings: &mut Vec<String>,
    depth: usize,
) -> Result<(), String> {
    if depth > 128 {
        return Ok(());
    }
    let Some(node) = nodes_arr.get(gltf_node_idx) else {
        return Ok(());
    };
    if skin_joint_nodes.contains(&gltf_node_idx)
        && !subtree_has_content.get(gltf_node_idx).copied().unwrap_or(false)
    {
        return Ok(());
    }

    let (translation, rotation_deg, scale, local_mat) = gltf_node_trs_and_matrix(node);
    let world = parent_world * local_mat;
    let node_name = node
        .get_str("name")
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Node_{gltf_node_idx}"));

    let mut custom_properties = BTreeMap::new();
    if let Some(extras) = node.get("extras") {
        flatten_json_extras_prefixed(extras, "", &mut custom_properties, true);
    }

    let skin_opt = node.get_usize("skin").and_then(|si| skins.get(si));
    let mut submesh_indices = Vec::new();
    let mut is_skinned = false;
    if let Some(mesh_idx) = node.get_usize("mesh") {
        if let Some(mesh_val) = meshes.get(mesh_idx) {
            if let Some(mesh_extras) = mesh_val.get("extras") {
                flatten_json_extras_prefixed(mesh_extras, "", &mut custom_properties, false);
            }
            let node_weights = extract_json_f32_array(node, "weights");
            let (subs, applied_skin) = emit_gltf_mesh_submeshes(
                mesh_idx,
                mesh_val,
                Some(&node_name),
                skin_opt,
                &node_weights,
                node_worlds,
                accessors,
                buffer_views,
                buffers,
                materials,
                submeshes,
                mesh_to_submeshes,
                warnings,
            )?;
            submesh_indices = subs;
            is_skinned = applied_skin;
            for &si in &submesh_indices {
                for &p in &submeshes[si].mesh.positions {
                    let wp = if is_skinned {
                        p
                    } else {
                        world.transform_point3(Vec3::from(p)).to_array()
                    };
                    for axis in 0..3 {
                        scene_min[axis] = scene_min[axis].min(wp[axis]);
                        scene_max[axis] = scene_max[axis].max(wp[axis]);
                    }
                    *has_bounds = true;
                }
            }
        }
    }

    let light_index = node
        .get_object("extensions")
        .and_then(|e| e.get_object("KHR_lights_punctual"))
        .and_then(|lp| lp.get_usize("light"))
        .and_then(|raw_idx| light_index_map.get(raw_idx).copied().flatten());

    let node_skin_index = node.get_usize("skin").filter(|&si| si < skins.len());

    if let Some((si, bi)) = joint_node_to_bone.get(&gltf_node_idx).copied() {
        if is_skinned {
            out_nodes.push(ImportedSceneNode {
                name: node_name.clone(),
                parent: None,
                parent_bone: None,
                translation: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                submesh_indices,
                light_index: None,
                skin_index: node_skin_index,
                source_node_index: Some(gltf_node_idx),
                custom_properties: custom_properties.clone(),
                ..Default::default()
            });
            if light_index.is_some() {
                out_nodes.push(ImportedSceneNode {
                    name: node_name,
                    parent: None,
                    parent_bone: Some((si, bi)),
                    translation: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    submesh_indices: Vec::new(),
                    light_index,
                    skin_index: None,
                    source_node_index: Some(gltf_node_idx),
                    custom_properties,
                    ..Default::default()
                });
            }
        } else if !submesh_indices.is_empty() || light_index.is_some() {
            out_nodes.push(ImportedSceneNode {
                name: node_name,
                parent: None,
                parent_bone: Some((si, bi)),
                translation: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                submesh_indices,
                light_index,
                skin_index: None,
                source_node_index: Some(gltf_node_idx),
                custom_properties,
                ..Default::default()
            });
        }
        if let Some(children) = node.get_array("children") {
            for child_val in children {
                if let Some(child_idx) = child_val.as_usize() {
                    traverse_gltf_scene_node(
                        child_idx,
                        None,
                        Some((si, bi)),
                        world,
                        nodes_arr,
                        meshes,
                        skins,
                        skin_joint_nodes,
                        joint_node_to_bone,
                        subtree_has_content,
                        node_worlds,
                        accessors,
                        buffer_views,
                        buffers,
                        materials,
                        light_index_map,
                        submeshes,
                        mesh_to_submeshes,
                        out_nodes,
                        scene_min,
                        scene_max,
                        has_bounds,
                        warnings,
                        depth + 1,
                    )?;
                }
            }
        }
        return Ok(());
    }

    let has_children = node
        .get_array("children")
        .map(|c| !c.is_empty())
        .unwrap_or(false);

    let skinned_parent = if parent_scene_node.is_some()
        && mat4_max_abs_diff(parent_world, Mat4::IDENTITY) < 1e-4
    {
        parent_scene_node
    } else {
        None
    };

    let effective_parent_bone = if parent_scene_node.is_some() {
        None
    } else {
        parent_bone
    };

    let my_scene_idx = if is_skinned && !has_children && light_index.is_none() {
        let idx = out_nodes.len();
        out_nodes.push(ImportedSceneNode {
            name: node_name,
            parent: skinned_parent,
            parent_bone: None,
            translation: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            submesh_indices,
            light_index: None,
            skin_index: node_skin_index,
            source_node_index: Some(gltf_node_idx),
            custom_properties,
            ..Default::default()
        });
        idx
    } else if is_skinned {
        let idx = out_nodes.len();
        out_nodes.push(ImportedSceneNode {
            name: node_name.clone(),
            parent: parent_scene_node,
            parent_bone: effective_parent_bone,
            translation,
            rotation_deg,
            scale,
            submesh_indices: Vec::new(),
            light_index,
            skin_index: None,
            source_node_index: Some(gltf_node_idx),
            custom_properties: custom_properties.clone(),
            ..Default::default()
        });
        out_nodes.push(ImportedSceneNode {
            name: node_name,
            parent: skinned_parent,
            parent_bone: None,
            translation: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            submesh_indices,
            light_index: None,
            skin_index: node_skin_index,
            source_node_index: Some(gltf_node_idx),
            custom_properties,
            ..Default::default()
        });
        idx
    } else {
        let idx = out_nodes.len();
        out_nodes.push(ImportedSceneNode {
            name: node_name,
            parent: parent_scene_node,
            parent_bone: effective_parent_bone,
            translation,
            rotation_deg,
            scale,
            submesh_indices,
            light_index,
            skin_index: None,
            source_node_index: Some(gltf_node_idx),
            custom_properties,
            ..Default::default()
        });
        idx
    };

    if let Some(children) = node.get_array("children") {
        for child_val in children {
            if let Some(child_idx) = child_val.as_usize() {
                traverse_gltf_scene_node(
                    child_idx,
                    Some(my_scene_idx),
                    None,
                    world,
                    nodes_arr,
                    meshes,
                    skins,
                    skin_joint_nodes,
                    joint_node_to_bone,
                    subtree_has_content,
                    node_worlds,
                    accessors,
                    buffer_views,
                    buffers,
                    materials,
                    light_index_map,
                    submeshes,
                    mesh_to_submeshes,
                    out_nodes,
                    scene_min,
                    scene_max,
                    has_bounds,
                    warnings,
                    depth + 1,
                )?;
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn extract_json_f32_array(val: &JsonValue, key: &str) -> Vec<f32> {
    val.get_array(key)
        .map(|arr| arr.iter().filter_map(|v| v.as_f32()).collect())
        .unwrap_or_default()
}

fn apply_gltf_morph_targets(
    prim: &JsonValue,
    mesh_val: &JsonValue,
    node_weights: &[f32],
    positions: &mut [[f32; 3]],
    mut normals: Option<&mut [[f32; 3]]>,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<(), String> {
    let Some(targets) = prim.get_array("targets") else {
        return Ok(());
    };
    if targets.is_empty() {
        return Ok(());
    }
    let mesh_weights = extract_json_f32_array(mesh_val, "weights");
    let weights = if !node_weights.is_empty() {
        node_weights
    } else {
        mesh_weights.as_slice()
    };
    if weights.is_empty() {
        return Ok(());
    }
    let vert_count = positions.len();
    let mut morphed_normals = false;
    for (t_idx, target) in targets.iter().enumerate() {
        let w = weights.get(t_idx).copied().unwrap_or(0.0);
        if !w.is_finite() || w.abs() <= 1e-6 {
            continue;
        }
        if let Some(pos_acc) = target.get_usize("POSITION") {
            let deltas = read_vec3_accessor(pos_acc, accessors, buffer_views, buffers)?;
            if deltas.len() == vert_count {
                for v in 0..vert_count {
                    positions[v][0] += deltas[v][0] * w;
                    positions[v][1] += deltas[v][1] * w;
                    positions[v][2] += deltas[v][2] * w;
                }
            }
        }
        if let Some(ref mut norms) = normals {
            if let Some(norm_acc) = target.get_usize("NORMAL") {
                let deltas = read_vec3_accessor(norm_acc, accessors, buffer_views, buffers)?;
                if deltas.len() == vert_count {
                    for v in 0..vert_count {
                        norms[v][0] += deltas[v][0] * w;
                        norms[v][1] += deltas[v][1] * w;
                        norms[v][2] += deltas[v][2] * w;
                    }
                    morphed_normals = true;
                }
            }
        }
    }
    if morphed_normals {
        if let Some(norms) = normals {
            for n in norms.iter_mut() {
                *n = normalize3(*n);
            }
        }
    }
    Ok(())
}

fn validate_gltf_extensions_required(root: &JsonValue) -> Result<(), String> {
    let Some(req) = root.get_array("extensionsRequired") else {
        return Ok(());
    };
    let mut unsupported = Vec::new();
    for item in req {
        let JsonValue::String(ext) = item else {
            continue;
        };
        let ext = ext.as_str();
        let supported = matches!(
            ext,
            "KHR_materials_pbrSpecularGlossiness"
                | "KHR_materials_emissive_strength"
                | "KHR_materials_unlit"
                | "KHR_texture_transform"
                | "KHR_lights_punctual"
                | "KHR_mesh_quantization"
                | "KHR_materials_ior"
                | "KHR_materials_specular"
                | "KHR_materials_clearcoat"
                | "KHR_materials_transmission"
                | "KHR_materials_volume"
        );
        if !supported {
            unsupported.push(ext.to_string());
        }
    }
    if unsupported.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "glTF requires unsupported extension(s): {} (re-export without mesh/texture compression such as Draco, Meshopt, or KTX2)",
            unsupported.join(", ")
        ))
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_gltf_mesh_submeshes(
    mesh_idx: usize,
    mesh_val: &JsonValue,
    fallback_name: Option<&str>,
    skin_opt: Option<&SkinDef>,
    node_weights: &[f32],
    node_worlds: &[Mat4],
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    materials: &[ImportedMaterial],
    submeshes: &mut Vec<ImportedSubMesh>,
    mesh_to_submeshes: &mut HashMap<usize, Vec<usize>>,
    warnings: &mut Vec<String>,
) -> Result<(Vec<usize>, bool), String> {
    if skin_opt.is_none() && node_weights.is_empty() {
        if let Some(existing) = mesh_to_submeshes.get(&mesh_idx) {
            return Ok((existing.clone(), false));
        }
    }
    let Some(primitives) = mesh_val.get_array("primitives") else {
        if skin_opt.is_none() {
            mesh_to_submeshes.insert(mesh_idx, Vec::new());
        }
        return Ok((Vec::new(), false));
    };
    let base_name = mesh_val
        .get_str("name")
        .filter(|s| !s.is_empty())
        .or(fallback_name)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Mesh_{mesh_idx}"));

    let mut indices_out = Vec::new();
    let mut applied_any_skin = false;
    for (prim_idx, prim) in primitives.iter().enumerate() {
        let mode = prim.get_u32("mode").unwrap_or(4);
        if !matches!(mode, 4 | 5 | 6) {
            warnings.push(format!("skipped non-triangle glTF primitive mode {mode} in {base_name}"));
            continue;
        }
        let attributes = prim
            .get_object("attributes")
            .ok_or_else(|| "glTF primitive missing attributes".to_string())?;
        let pos_acc_idx = attributes
            .get_usize("POSITION")
            .ok_or_else(|| "glTF primitive missing POSITION attribute".to_string())?;

        let mut prim_positions = read_vec3_accessor(pos_acc_idx, accessors, buffer_views, buffers)?;
        if prim_positions.is_empty() {
            continue;
        }
        let vert_count = prim_positions.len();

        let material_index = prim.get_usize("material").filter(|&m| m < materials.len());
        let mat_opt = material_index.and_then(|mi| materials.get(mi));
        let requested_tc = mat_opt.map(|m| m.uv_tex_coord).unwrap_or(0);
        let uv_attr_key = match requested_tc {
            1 if attributes.get_usize("TEXCOORD_1").is_some() => "TEXCOORD_1",
            2 if attributes.get_usize("TEXCOORD_2").is_some() => "TEXCOORD_2",
            3 if attributes.get_usize("TEXCOORD_3").is_some() => "TEXCOORD_3",
            _ => "TEXCOORD_0",
        };

        let mut prim_uvs = if let Some(uv_acc_idx) = attributes.get_usize(uv_attr_key) {
            let mut loaded = read_vec2_accessor(uv_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                loaded.resize(vert_count, [0.0, 0.0]);
            }
            loaded
        } else {
            vec![[0.0, 0.0]; vert_count]
        };
        if let Some(tf) = mat_opt.and_then(|m| m.uv_transform) {
            apply_texture_transform(&mut prim_uvs, tf);
        }

        let raw_indices = if let Some(idx_acc_idx) = prim.get_usize("indices") {
            let loaded = read_index_accessor(idx_acc_idx, accessors, buffer_views, buffers)?;
            for &idx in &loaded {
                if (idx as usize) >= vert_count {
                    return Err("glTF primitive index out of bounds".to_string());
                }
            }
            loaded
        } else {
            (0..vert_count)
                .map(|i| {
                    u32::try_from(i)
                        .map_err(|_| "glTF primitive exceeds u32 vertex limit".to_string())
                })
                .collect::<Result<Vec<u32>, String>>()?
        };

        let mut tri_indices = expand_gltf_primitive_indices(mode, &raw_indices);
        if tri_indices.is_empty() {
            continue;
        }

        let mut explicit_normals = if let Some(norm_acc_idx) = attributes.get_usize("NORMAL") {
            let loaded = read_vec3_accessor(norm_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                return Err("glTF NORMAL count does not match POSITION count".to_string());
            }
            Some(loaded.into_iter().map(normalize3).collect::<Vec<[f32; 3]>>())
        } else {
            None
        };

        apply_gltf_morph_targets(
            prim,
            mesh_val,
            node_weights,
            &mut prim_positions,
            explicit_normals.as_deref_mut(),
            accessors,
            buffer_views,
            buffers,
        )?;

        let mut skin_joints = Vec::new();
        let mut skin_weights = Vec::new();
        let mut bind_positions = Vec::new();
        let mut bind_normals = Vec::new();
        if let Some(skin) = skin_opt {
            if let (Some(j_acc_idx), Some(w_acc_idx)) = (
                attributes.get_usize("JOINTS_0"),
                attributes.get_usize("WEIGHTS_0"),
            ) {
                let joints = read_joints_accessor(j_acc_idx, accessors, buffer_views, buffers)?;
                let weights = read_weights_accessor(w_acc_idx, accessors, buffer_views, buffers)?;
                let joints1 = attributes
                    .get_usize("JOINTS_1")
                    .and_then(|idx| read_joints_accessor(idx, accessors, buffer_views, buffers).ok());
                let weights1 = attributes
                    .get_usize("WEIGHTS_1")
                    .and_then(|idx| read_weights_accessor(idx, accessors, buffer_views, buffers).ok());
                if joints.len() == vert_count && weights.len() == vert_count {
                    let raw_bind_positions = prim_positions.clone();
                    let raw_bind_normals = explicit_normals
                        .clone()
                        .unwrap_or_else(|| compute_smooth_normals(&prim_positions, &tri_indices));
                    let (packed_joints, packed_weights) = pack_gltf_skin_influences(
                        &joints,
                        &weights,
                        joints1.as_deref(),
                        weights1.as_deref(),
                    );
                    let (bind_scale, bind_offset) = apply_gltf_bind_pose_skinning(
                        &mut prim_positions,
                        explicit_normals.as_deref_mut(),
                        &mut tri_indices,
                        &joints,
                        &weights,
                        joints1.as_deref(),
                        weights1.as_deref(),
                        skin,
                        node_worlds,
                        false,
                    );
                    let (ibm_positions, ibm_normals) = transform_bind_vertices_to_ibm_space(
                        raw_bind_positions,
                        raw_bind_normals,
                        bind_scale,
                        bind_offset,
                    );
                    skin_joints = packed_joints;
                    skin_weights = packed_weights;
                    bind_positions = ibm_positions;
                    bind_normals = ibm_normals;
                    applied_any_skin = true;
                }
            }
        }

        let prim_normals = explicit_normals
            .unwrap_or_else(|| compute_smooth_normals(&prim_positions, &tri_indices));

        let (bounds_min, bounds_max) = compute_bounds(&prim_positions);
        let sub_name = if primitives.len() > 1 {
            format!("{base_name}_{prim_idx}")
        } else {
            base_name.clone()
        };

        let prim_colors = if let Some(col_acc_idx) = attributes.get_usize("COLOR_0") {
            let mut loaded = read_color_accessor(col_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                loaded.resize(vert_count, [1.0, 1.0, 1.0]);
            }
            loaded
        } else {
            Vec::new()
        };

        let sub_idx = submeshes.len();
        submeshes.push(ImportedSubMesh {
            name: sub_name,
            mesh: ImportedMesh {
                positions: prim_positions,
                normals: prim_normals,
                uvs: prim_uvs,
                colors: prim_colors,
                indices: tri_indices,
                bounds_min,
                bounds_max,
                material: None,
                embedded_textures: Vec::new(),
                skin_joints,
                skin_weights,
                bind_positions,
                bind_normals,
            },
            material_index,
            pivot_offset: [0.0, 0.0, 0.0],
        });
        indices_out.push(sub_idx);
    }

    if skin_opt.is_none() && node_weights.is_empty() {
        mesh_to_submeshes.insert(mesh_idx, indices_out.clone());
    }
    Ok((indices_out, applied_any_skin))
}

fn extract_data_uri_mime(uri: &str) -> Option<&str> {
    let rest = uri.strip_prefix("data:")?;
    let end = rest.find([';', ','])?;
    let mime = &rest[..end];
    if mime.is_empty() {
        None
    } else {
        Some(mime)
    }
}

fn detect_image_extension(bytes: &[u8], mime: Option<&str>, path_hint: Option<&str>) -> String {
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return "png".to_string();
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return "jpg".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "webp".to_string();
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return "bmp".to_string();
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"GIF8" {
        return "gif".to_string();
    }
    if bytes.len() >= 8 && bytes[0..8] == [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB] {
        return "ktx2".to_string();
    }
    if let Some(m) = mime {
        let lower = m.to_ascii_lowercase();
        if lower.contains("png") {
            return "png".to_string();
        }
        if lower.contains("jpeg") || lower.contains("jpg") {
            return "jpg".to_string();
        }
        if lower.contains("webp") {
            return "webp".to_string();
        }
        if lower.contains("bmp") {
            return "bmp".to_string();
        }
        if lower.contains("ktx2") {
            return "ktx2".to_string();
        }
    }
    if let Some(hint) = path_hint {
        if let Some(ext) = Path::new(hint).extension().and_then(|e| e.to_str()) {
            let lower = ext.to_ascii_lowercase();
            if !lower.is_empty() {
                return lower;
            }
        }
    }
    "png".to_string()
}

fn sanitize_texture_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "texture".to_string()
    } else {
        out
    }
}

fn collect_gltf_root_nodes(root: &JsonValue, nodes_arr: &[JsonValue]) -> Vec<usize> {
    if let Some(scenes) = root.get_array("scenes").filter(|s| !s.is_empty()) {
        let default_scene = root.get_usize("scene").unwrap_or(0);
        let scene = scenes.get(default_scene).unwrap_or(&scenes[0]);
        if let Some(scene_nodes) = scene.get_array("nodes") {
            let roots: Vec<usize> = scene_nodes.iter().filter_map(JsonValue::as_usize).collect();
            if !roots.is_empty() {
                return roots;
            }
        }
    }
    let mut is_child = vec![false; nodes_arr.len()];
    for node in nodes_arr {
        if let Some(children) = node.get_array("children") {
            for c in children {
                if let Some(idx) = c.as_usize() {
                    if idx < is_child.len() {
                        is_child[idx] = true;
                    }
                }
            }
        }
    }
    let roots: Vec<usize> = (0..nodes_arr.len()).filter(|&i| !is_child[i]).collect();
    if roots.is_empty() {
        (0..nodes_arr.len()).collect()
    } else {
        roots
    }
}

fn gltf_node_local_matrix(node: &JsonValue) -> Mat4 {
    if let Some(mat_arr) = node.get_array("matrix") {
        if mat_arr.len() == 16 {
            let mut cols = [0.0f32; 16];
            let mut ok = true;
            for (i, val) in mat_arr.iter().enumerate() {
                if let Some(f) = val.as_f32() {
                    cols[i] = f;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Mat4::from_cols_array(&cols);
            }
        }
    }
    let translation = node
        .get_array("translation")
        .and_then(parse_json_vec3)
        .unwrap_or(Vec3::ZERO);
    let rotation = node
        .get_array("rotation")
        .and_then(parse_json_quat)
        .unwrap_or(Quat::IDENTITY);
    let scale = node
        .get_array("scale")
        .and_then(parse_json_vec3)
        .unwrap_or(Vec3::ONE);
    Mat4::from_scale_rotation_translation(scale, rotation, translation)
}

fn parse_json_vec3(arr: &[JsonValue]) -> Option<Vec3> {
    if arr.len() < 3 {
        return None;
    }
    Some(Vec3::new(arr[0].as_f32()?, arr[1].as_f32()?, arr[2].as_f32()?))
}

fn parse_json_quat(arr: &[JsonValue]) -> Option<Quat> {
    if arr.len() < 4 {
        return None;
    }
    let q = Quat::from_xyzw(
        arr[0].as_f32()?,
        arr[1].as_f32()?,
        arr[2].as_f32()?,
        arr[3].as_f32()?,
    );
    if q.length_squared() > 1e-12 {
        Some(q.normalize())
    } else {
        Some(Quat::IDENTITY)
    }
}

#[allow(clippy::too_many_arguments)]
fn traverse_gltf_node(
    node_idx: usize,
    parent_world: Mat4,
    nodes_arr: &[JsonValue],
    meshes: &[JsonValue],
    skins: &[SkinDef],
    node_worlds: &[Mat4],
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    builder: &mut MeshBuilder,
    primary_material: &mut Option<usize>,
    depth: usize,
) -> Result<(), String> {
    if depth > 128 {
        return Ok(());
    }
    let Some(node) = nodes_arr.get(node_idx) else {
        return Ok(());
    };
    let world = parent_world * gltf_node_local_matrix(node);
    let skin_opt = node.get_usize("skin").and_then(|si| skins.get(si));
    let node_weights = extract_json_f32_array(node, "weights");
    if let Some(mesh_idx) = node.get_usize("mesh") {
        if let Some(mesh_val) = meshes.get(mesh_idx) {
            emit_gltf_mesh(
                mesh_val,
                world,
                skin_opt,
                &node_weights,
                node_worlds,
                accessors,
                buffer_views,
                buffers,
                builder,
                primary_material,
            )?;
        }
    }
    if let Some(children) = node.get_array("children") {
        for child_val in children {
            if let Some(child_idx) = child_val.as_usize() {
                traverse_gltf_node(
                    child_idx,
                    world,
                    nodes_arr,
                    meshes,
                    skins,
                    node_worlds,
                    accessors,
                    buffer_views,
                    buffers,
                    builder,
                    primary_material,
                    depth + 1,
                )?;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_gltf_mesh(
    mesh_val: &JsonValue,
    world: Mat4,
    skin_opt: Option<&SkinDef>,
    node_weights: &[f32],
    node_worlds: &[Mat4],
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
    builder: &mut MeshBuilder,
    primary_material: &mut Option<usize>,
) -> Result<(), String> {
    let Some(primitives) = mesh_val.get_array("primitives") else {
        return Ok(());
    };
    for prim in primitives {
        let mode = prim.get_u32("mode").unwrap_or(4);
        if !matches!(mode, 4 | 5 | 6) {
            continue;
        }
        if primary_material.is_none() {
            if let Some(mat_idx) = prim.get_usize("material") {
                *primary_material = Some(mat_idx);
            }
        }
        let attributes = prim
            .get_object("attributes")
            .ok_or_else(|| "glTF primitive missing attributes".to_string())?;
        let pos_acc_idx = attributes
            .get_usize("POSITION")
            .ok_or_else(|| "glTF primitive missing POSITION attribute".to_string())?;

        let mut prim_positions = read_vec3_accessor(pos_acc_idx, accessors, buffer_views, buffers)?;
        if prim_positions.is_empty() {
            continue;
        }
        let vert_count = prim_positions.len();

        let prim_uvs = if let Some(uv_acc_idx) = attributes.get_usize("TEXCOORD_0") {
            let mut loaded = read_vec2_accessor(uv_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                loaded.resize(vert_count, [0.0, 0.0]);
            }
            loaded
        } else {
            vec![[0.0, 0.0]; vert_count]
        };

        let raw_indices = if let Some(idx_acc_idx) = prim.get_usize("indices") {
            let loaded = read_index_accessor(idx_acc_idx, accessors, buffer_views, buffers)?;
            for &idx in &loaded {
                if (idx as usize) >= vert_count {
                    return Err("glTF primitive index out of bounds".to_string());
                }
            }
            loaded
        } else {
            (0..vert_count)
                .map(|i| {
                    u32::try_from(i)
                        .map_err(|_| "glTF primitive exceeds u32 vertex limit".to_string())
                })
                .collect::<Result<Vec<u32>, String>>()?
        };

        let mut tri_indices = expand_gltf_primitive_indices(mode, &raw_indices);
        if tri_indices.is_empty() {
            continue;
        }

        let mut prim_normals = if let Some(norm_acc_idx) = attributes.get_usize("NORMAL") {
            let loaded = read_vec3_accessor(norm_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                return Err("glTF NORMAL count does not match POSITION count".to_string());
            }
            Some(loaded)
        } else {
            None
        };

        apply_gltf_morph_targets(
            prim,
            mesh_val,
            node_weights,
            &mut prim_positions,
            prim_normals.as_deref_mut(),
            accessors,
            buffer_views,
            buffers,
        )?;

        let mut prim_world = world;
        let mut skin_joints = Vec::new();
        let mut skin_weights = Vec::new();
        let mut bind_positions = Vec::new();
        let mut bind_normals = Vec::new();
        let mut has_skin_data = false;
        if let Some(skin) = skin_opt {
            if let (Some(j_acc_idx), Some(w_acc_idx)) = (
                attributes.get_usize("JOINTS_0"),
                attributes.get_usize("WEIGHTS_0"),
            ) {
                let joints = read_joints_accessor(j_acc_idx, accessors, buffer_views, buffers)?;
                let weights = read_weights_accessor(w_acc_idx, accessors, buffer_views, buffers)?;
                let joints1 = attributes
                    .get_usize("JOINTS_1")
                    .and_then(|idx| read_joints_accessor(idx, accessors, buffer_views, buffers).ok());
                let weights1 = attributes
                    .get_usize("WEIGHTS_1")
                    .and_then(|idx| read_weights_accessor(idx, accessors, buffer_views, buffers).ok());
                if joints.len() == vert_count && weights.len() == vert_count {
                    let raw_bind_positions = prim_positions.clone();
                    let raw_bind_normals = prim_normals
                        .clone()
                        .unwrap_or_else(|| compute_smooth_normals(&prim_positions, &tri_indices));
                    let (packed_joints, packed_weights) = pack_gltf_skin_influences(
                        &joints,
                        &weights,
                        joints1.as_deref(),
                        weights1.as_deref(),
                    );
                    let (bind_scale, bind_offset) = apply_gltf_bind_pose_skinning(
                        &mut prim_positions,
                        prim_normals.as_deref_mut(),
                        &mut tri_indices,
                        &joints,
                        &weights,
                        joints1.as_deref(),
                        weights1.as_deref(),
                        skin,
                        node_worlds,
                        false,
                    );
                    let (ibm_positions, ibm_normals) = transform_bind_vertices_to_ibm_space(
                        raw_bind_positions,
                        raw_bind_normals,
                        bind_scale,
                        bind_offset,
                    );
                    skin_joints = packed_joints;
                    skin_weights = packed_weights;
                    bind_positions = ibm_positions;
                    bind_normals = ibm_normals;
                    has_skin_data = true;
                    prim_world = Mat4::IDENTITY;
                }
            }
        }

        let prim_colors = if let Some(col_acc_idx) = attributes.get_usize("COLOR_0") {
            let mut loaded = read_color_accessor(col_acc_idx, accessors, buffer_views, buffers)?;
            if loaded.len() != vert_count {
                loaded.resize(vert_count, [1.0, 1.0, 1.0]);
            }
            Some(loaded)
        } else {
            None
        };

        let prim_skin = if has_skin_data {
            Some(PrimitiveSkinData {
                joints: &skin_joints,
                weights: &skin_weights,
                bind_positions: &bind_positions,
                bind_normals: &bind_normals,
            })
        } else {
            None
        };

        builder.append_transformed_with_colors_and_skin(
            &prim_positions,
            prim_normals.as_deref(),
            &prim_uvs,
            prim_colors.as_deref(),
            prim_skin,
            &tri_indices,
            prim_world,
        )?;
    }
    Ok(())
}

pub(crate) fn expand_gltf_primitive_indices(mode: u32, raw: &[u32]) -> Vec<u32> {
    match mode {
        4 => {
            let count = (raw.len() / 3) * 3;
            raw[..count].to_vec()
        }
        5 => {
            if raw.len() < 3 {
                return Vec::new();
            }
            let mut out = Vec::with_capacity((raw.len() - 2) * 3);
            for i in 0..(raw.len() - 2) {
                if i % 2 == 0 {
                    out.push(raw[i]);
                    out.push(raw[i + 1]);
                    out.push(raw[i + 2]);
                } else {
                    out.push(raw[i]);
                    out.push(raw[i + 2]);
                    out.push(raw[i + 1]);
                }
            }
            out
        }
        6 => {
            if raw.len() < 3 {
                return Vec::new();
            }
            let mut out = Vec::with_capacity((raw.len() - 2) * 3);
            for i in 1..(raw.len() - 1) {
                out.push(raw[0]);
                out.push(raw[i]);
                out.push(raw[i + 1]);
            }
            out
        }
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug)]
struct BufferViewDef {
    buffer: usize,
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}

#[derive(Clone, Debug)]
struct AccessorSparseDef {
    count: usize,
    indices_buffer_view: usize,
    indices_byte_offset: usize,
    indices_component_type: u32,
    values_buffer_view: usize,
    values_byte_offset: usize,
}

#[derive(Clone, Debug)]
struct AccessorDef {
    buffer_view: Option<usize>,
    byte_offset: usize,
    component_type: u32,
    normalized: bool,
    count: usize,
    accessor_type: String,
    sparse: Option<AccessorSparseDef>,
}

#[derive(Clone, Debug)]
pub(crate) struct SkinDef {
    pub(crate) joints: Vec<usize>,
    pub(crate) inverse_bind_matrices: Vec<Mat4>,
    pub(crate) joint_children: Vec<Vec<usize>>,
    pub(crate) shared_bind_correction: Option<(Vec3, Vec3)>,
    pub(crate) fallback_bind_correction: Option<(Vec3, Vec3)>,
}

fn fill_gltf_node_world(
    node_idx: usize,
    parent_world: Mat4,
    nodes_arr: &[JsonValue],
    worlds: &mut [Mat4],
    visited: &mut [bool],
    depth: usize,
) {
    if depth > 128 || node_idx >= nodes_arr.len() {
        return;
    }
    let node = &nodes_arr[node_idx];
    let world = parent_world * gltf_node_local_matrix(node);
    worlds[node_idx] = world;
    visited[node_idx] = true;
    if let Some(children) = node.get_array("children") {
        for child_val in children {
            if let Some(child_idx) = child_val.as_usize() {
                fill_gltf_node_world(child_idx, world, nodes_arr, worlds, visited, depth + 1);
            }
        }
    }
}

fn compute_gltf_node_world_matrices(root: &JsonValue, nodes_arr: &[JsonValue]) -> Vec<Mat4> {
    let mut worlds = vec![Mat4::IDENTITY; nodes_arr.len()];
    let mut visited = vec![false; nodes_arr.len()];
    let root_indices = collect_gltf_root_nodes(root, nodes_arr);
    for root_idx in root_indices {
        fill_gltf_node_world(
            root_idx,
            Mat4::IDENTITY,
            nodes_arr,
            &mut worlds,
            &mut visited,
            0,
        );
    }
    if visited.iter().any(|&v| !v) {
        let mut is_child = vec![false; nodes_arr.len()];
        for node in nodes_arr {
            if let Some(children) = node.get_array("children") {
                for c in children {
                    if let Some(ci) = c.as_usize() {
                        if ci < is_child.len() {
                            is_child[ci] = true;
                        }
                    }
                }
            }
        }
        for i in 0..nodes_arr.len() {
            if !visited[i] && !is_child[i] {
                fill_gltf_node_world(i, Mat4::IDENTITY, nodes_arr, &mut worlds, &mut visited, 0);
            }
        }
        for i in 0..nodes_arr.len() {
            if !visited[i] {
                worlds[i] = gltf_node_local_matrix(&nodes_arr[i]);
            }
        }
    }
    worlds
}


fn build_imported_skeletons(
    root: &JsonValue,
    nodes_arr: &[JsonValue],
    skins: &[SkinDef],
    node_worlds: &[Mat4],
) -> Vec<ImportedSkeleton> {
    if skins.is_empty() {
        return Vec::new();
    }
    let mut gltf_parent: Vec<Option<usize>> = vec![None; nodes_arr.len()];
    for (pi, node) in nodes_arr.iter().enumerate() {
        if let Some(children) = node.get_array("children") {
            for ch in children {
                if let Some(ci) = ch.as_usize() {
                    if ci < gltf_parent.len() {
                        gltf_parent[ci] = Some(pi);
                    }
                }
            }
        }
    }
    let skins_json = root.get_array("skins");
    let mut out = Vec::with_capacity(skins.len());
    for (skin_idx, skin) in skins.iter().enumerate() {
        let skin_name = skins_json
            .and_then(|arr| arr.get(skin_idx))
            .and_then(|v| v.get_str("name"))
            .filter(|n| !n.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Skeleton_{skin_idx}"));
        let mut node_to_bone = HashMap::with_capacity(skin.joints.len());
        for (bi, &ni) in skin.joints.iter().enumerate() {
            node_to_bone.insert(ni, bi);
        }
        let mut parent_bones: Vec<Option<usize>> = Vec::with_capacity(skin.joints.len());
        let mut first_child_pos: Vec<Option<Vec3>> = vec![None; skin.joints.len()];
        for &ni in &skin.joints {
            let mut cur = gltf_parent.get(ni).copied().flatten();
            let mut found = None;
            let mut depth = 0usize;
            while let Some(p) = cur {
                if depth > 256 {
                    break;
                }
                if let Some(&pbi) = node_to_bone.get(&p) {
                    found = Some(pbi);
                    break;
                }
                cur = gltf_parent.get(p).copied().flatten();
                depth += 1;
            }
            parent_bones.push(found);
        }
        for (bi, &pb_opt) in parent_bones.iter().enumerate() {
            if let Some(pbi) = pb_opt {
                if first_child_pos[pbi].is_none() {
                    let child_w = node_worlds.get(skin.joints[bi]).copied().unwrap_or(Mat4::IDENTITY);
                    first_child_pos[pbi] = Some(child_w.w_axis.truncate());
                }
            }
        }
        let mut bones = Vec::with_capacity(skin.joints.len());
        for (bi, &ni) in skin.joints.iter().enumerate() {
            let bone_name = nodes_arr
                .get(ni)
                .and_then(|v| v.get_str("name"))
                .filter(|n| !n.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Bone_{bi}"));
            let world_m = node_worlds.get(ni).copied().unwrap_or(Mat4::IDENTITY);
            let (raw_t, raw_r, raw_s, _) = nodes_arr
                .get(ni)
                .map(gltf_node_trs_and_matrix)
                .unwrap_or(([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], Mat4::IDENTITY));
            let direct_parent = gltf_parent.get(ni).copied().flatten();
            let (local_m, parent_prefix_mat) = if let Some(pbi) = parent_bones[bi] {
                let pni = skin.joints[pbi];
                let p_world = node_worlds.get(pni).copied().unwrap_or(Mat4::IDENTITY);
                let sx = p_world.x_axis.truncate().length();
                let sy = p_world.y_axis.truncate().length();
                let sz = p_world.z_axis.truncate().length();
                let scale_cube = sx * sy * sz;
                let det_abs = p_world.determinant().abs();
                let p_inv_opt = if scale_cube.is_finite()
                    && scale_cube > 0.0
                    && det_abs > 1e-24
                    && (det_abs / scale_cube) > 1e-6
                {
                    let inv = p_world.inverse();
                    if inv.is_finite() { Some(inv) } else { None }
                } else {
                    None
                };
                let lm = p_inv_opt.map(|inv| inv * world_m).unwrap_or(world_m);
                let prefix = if direct_parent == Some(pni) {
                    Mat4::IDENTITY
                } else if let Some(dp) = direct_parent {
                    let dp_world = node_worlds.get(dp).copied().unwrap_or(Mat4::IDENTITY);
                    p_inv_opt
                        .map(|inv| inv * dp_world)
                        .filter(|m| m.is_finite())
                        .unwrap_or(Mat4::IDENTITY)
                } else {
                    p_inv_opt.unwrap_or(Mat4::IDENTITY)
                };
                (lm, prefix)
            } else {
                let prefix = direct_parent
                    .and_then(|dp| node_worlds.get(dp).copied())
                    .filter(|m| m.is_finite())
                    .unwrap_or(Mat4::IDENTITY);
                (world_m, prefix)
            };
            let (translation, rotation_deg, scale) = decompose_mat4_trs_yxz_deg(local_m);
            let length = first_child_pos[bi]
                .map(|cp| (cp - world_m.w_axis.truncate()).length())
                .filter(|&d| d.is_finite() && d > 1e-3)
                .unwrap_or(0.25);
            let ibm = skin
                .inverse_bind_matrices
                .get(bi)
                .copied()
                .unwrap_or(Mat4::IDENTITY)
                .to_cols_array();
            bones.push(ImportedBone {
                name: bone_name,
                node_index: ni,
                parent_bone: parent_bones[bi],
                translation,
                rotation_deg,
                scale,
                raw_local_translation: raw_t,
                raw_local_rotation_deg: raw_r,
                raw_local_scale: raw_s,
                parent_prefix_matrix: parent_prefix_mat.to_cols_array(),
                rest_local_matrix: local_m.to_cols_array(),
                length,
                inverse_bind_matrix: ibm,
            });
        }
        out.push(ImportedSkeleton {
            name: skin_name,
            bones,
            parent_source_node: None,
        });
    }
    out
}

fn read_scalar_f32_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Option<Vec<f32>> {
    let acc = accessors.get(acc_idx)?;
    if acc.accessor_type != "SCALAR" || acc.component_type != 5126 {
        return None;
    }
    let bv = buffer_views.get(acc.buffer_view?)?;
    let buf = buffers.get(bv.buffer)?;
    let stride = bv.byte_stride.unwrap_or(4).max(4);
    let base = bv.byte_offset.checked_add(acc.byte_offset)?;
    let mut vals = Vec::with_capacity(acc.count);
    for i in 0..acc.count {
        let off = base.checked_add(i.checked_mul(stride)?)?;
        if off + 4 > buf.len() {
            break;
        }
        vals.push(f32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]));
    }
    Some(vals)
}

fn parse_gltf_animations(
    root: &JsonValue,
    nodes_arr: &[JsonValue],
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Vec<ImportedAnimationClip> {
    let Some(anims_arr) = root.get_array("animations") else {
        return Vec::new();
    };
    let mut clips = Vec::with_capacity(anims_arr.len());
    for (ai, anim_val) in anims_arr.iter().enumerate() {
        let name = anim_val
            .get_str("name")
            .filter(|n| !n.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Animation_{ai}"));
        let samplers = anim_val.get_array("samplers").unwrap_or(&[]);
        let raw_channels = anim_val.get_array("channels").unwrap_or(&[]);
        let mut channels = Vec::with_capacity(raw_channels.len());
        let mut clip_duration = 0.0f32;
        for ch in raw_channels {
            let Some(target) = ch.get_object("target") else {
                continue;
            };
            let Some(target_node) = target.get_usize("node") else {
                continue;
            };
            let property = target.get_str("path").unwrap_or("translation").to_string();
            let sampler_idx = ch.get_usize("sampler").unwrap_or(usize::MAX);
            let Some(sampler) = samplers.get(sampler_idx) else {
                continue;
            };
            let interpolation = match sampler.get_str("interpolation") {
                Some("STEP") => ImportedAnimInterpolation::Step,
                Some("CUBICSPLINE") => ImportedAnimInterpolation::CubicSpline,
                _ => ImportedAnimInterpolation::Linear,
            };
            let times = sampler
                .get_usize("input")
                .and_then(|idx| read_scalar_f32_accessor(idx, accessors, buffer_views, buffers))
                .unwrap_or_default();
            let ch_dur = times
                .iter()
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .fold(0.0f32, f32::max);
            clip_duration = clip_duration.max(ch_dur);
            let target_name = nodes_arr
                .get(target_node)
                .and_then(|n| n.get_str("name"))
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Node_{target_node}"));
            let output_idx = sampler.get_usize("output");
            let mut values: Vec<[f32; 3]> = Vec::new();
            if let Some(out_idx) = output_idx {
                let is_cubic = interpolation == ImportedAnimInterpolation::CubicSpline;
                if property == "rotation" {
                    if let Ok(raw) = read_vec4_accessor(out_idx, accessors, buffer_views, buffers) {
                        let stride_k = if is_cubic && raw.len() == times.len().saturating_mul(3) {
                            3
                        } else {
                            1
                        };
                        let offset_k = if stride_k == 3 { 1 } else { 0 };
                        values.reserve(times.len());
                        for i in 0..times.len() {
                            if let Some(q) = raw.get(i * stride_k + offset_k) {
                                let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
                                let quat = if len_sq > 1e-12 {
                                    Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
                                } else {
                                    Quat::IDENTITY
                                };
                                values.push(quat_to_euler_yxz_deg(quat));
                            }
                        }
                    }
                } else if property == "translation" || property == "scale" {
                    if let Ok(raw) = read_vec3_accessor(out_idx, accessors, buffer_views, buffers) {
                        let stride_k = if is_cubic && raw.len() == times.len().saturating_mul(3) {
                            3
                        } else {
                            1
                        };
                        let offset_k = if stride_k == 3 { 1 } else { 0 };
                        values.reserve(times.len());
                        for i in 0..times.len() {
                            if let Some(v) = raw.get(i * stride_k + offset_k) {
                                values.push(*v);
                            }
                        }
                    }
                }
            }
            let keyframe_count = times.len();
            channels.push(ImportedAnimChannel {
                target_node,
                target_name,
                property,
                interpolation,
                keyframe_count,
                duration_secs: ch_dur,
                times,
                values,
                ..Default::default()
            });
        }
        if !channels.is_empty() {
            clips.push(ImportedAnimationClip {
                name,
                duration_secs: clip_duration,
                channels,
            });
        }
    }
    clips
}

fn parse_gltf_skins(
    root: &JsonValue,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<SkinDef>, String> {
    let Some(skins_arr) = root.get_array("skins") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(skins_arr.len());
    for skin_val in skins_arr {
        let joints: Vec<usize> = skin_val
            .get_array("joints")
            .map(|arr| arr.iter().filter_map(JsonValue::as_usize).collect())
            .unwrap_or_default();
        let mut inverse_bind_matrices = if let Some(ibm_acc_idx) = skin_val.get_usize("inverseBindMatrices") {
            read_mat4_accessor(ibm_acc_idx, accessors, buffer_views, buffers)?
        } else {
            vec![Mat4::IDENTITY; joints.len()]
        };
        if inverse_bind_matrices.len() < joints.len() {
            inverse_bind_matrices.resize(joints.len(), Mat4::IDENTITY);
        }
        let mut joint_to_bi: HashMap<usize, usize> = HashMap::with_capacity(joints.len());
        for (bi, &jn) in joints.iter().enumerate() {
            joint_to_bi.insert(jn, bi);
        }
        let mut joint_children: Vec<Vec<usize>> = vec![Vec::new(); joints.len()];
        if let Some(nodes_arr) = root.get_array("nodes") {
            for (bi, &jn) in joints.iter().enumerate() {
                if let Some(ch_arr) = nodes_arr.get(jn).and_then(|n| n.get_array("children")) {
                    for ch in ch_arr {
                        if let Some(ci) = ch.as_usize()
                            && let Some(&c_bi) = joint_to_bi.get(&ci)
                        {
                            joint_children[bi].push(c_bi);
                        }
                    }
                }
            }
        }
        out.push(SkinDef {
            joints,
            inverse_bind_matrices,
            joint_children,
            shared_bind_correction: None,
            fallback_bind_correction: None,
        });
    }
    Ok(out)
}

fn median_f32(vals: &mut [f32]) -> f32 {
    let mid = vals.len() / 2;
    vals.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    vals[mid]
}

fn quantile_f32(vals: &mut [f32], q: f32) -> f32 {
    let idx = (((vals.len().saturating_sub(1)) as f32) * q.clamp(0.0, 1.0)).round() as usize;
    let idx = idx.min(vals.len().saturating_sub(1));
    vals.select_nth_unstable_by(idx, |a, b| a.total_cmp(b));
    vals[idx]
}

fn detect_anomalous_ibm_scale(
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    skin: &SkinDef,
    node_worlds: &[Mat4],
) -> Option<Vec3> {
    let mut used = vec![false; skin.joints.len()];
    for v in 0..joints.len() {
        let jv = joints[v];
        let wv = weights[v];
        for k in 0..4 {
            if wv[k] > 1e-4 {
                let ji = usize::from(jv[k]);
                if ji < used.len() {
                    used[ji] = true;
                }
            }
        }
    }
    let mut ibm_sx = Vec::new();
    let mut ibm_sy = Vec::new();
    let mut ibm_sz = Vec::new();
    let mut iso_world_count = 0usize;
    let mut total_used = 0usize;
    for (j_idx, &is_used) in used.iter().enumerate() {
        if !is_used {
            continue;
        }
        let Some(&ibm) = skin.inverse_bind_matrices.get(j_idx) else {
            continue;
        };
        let cx = ibm.x_axis.truncate().length();
        let cy = ibm.y_axis.truncate().length();
        let cz = ibm.z_axis.truncate().length();
        if !cx.is_finite()
            || !cy.is_finite()
            || !cz.is_finite()
            || cx <= 1e-6
            || cy <= 1e-6
            || cz <= 1e-6
        {
            continue;
        }
        let node_idx = skin.joints[j_idx];
        let j_world = node_worlds.get(node_idx).copied().unwrap_or(Mat4::IDENTITY);
        let wx = j_world.x_axis.truncate().length();
        let wy = j_world.y_axis.truncate().length();
        let wz = j_world.z_axis.truncate().length();
        if !wx.is_finite() || !wy.is_finite() || !wz.is_finite() {
            continue;
        }
        let w_min = wx.min(wy).min(wz);
        let w_max = wx.max(wy).max(wz);
        if w_min <= 1e-12 {
            continue;
        }
        total_used += 1;
        if w_max / w_min < 1.05 {
            iso_world_count += 1;
        }
        ibm_sx.push(cx);
        ibm_sy.push(cy);
        ibm_sz.push(cz);
    }
    if total_used < 2 || iso_world_count * 10 < total_used * 8 {
        return None;
    }
    let mut sx_tmp = ibm_sx.clone();
    let mut sy_tmp = ibm_sy.clone();
    let mut sz_tmp = ibm_sz.clone();
    let med_x = median_f32(&mut sx_tmp);
    let med_y = median_f32(&mut sy_tmp);
    let med_z = median_f32(&mut sz_tmp);
    let c_min = med_x.min(med_y).min(med_z);
    let c_max = med_x.max(med_y).max(med_z);
    if c_min <= 1e-6 || c_max / c_min <= 1.15 {
        return None;
    }
    let mut consistent = 0usize;
    for i in 0..total_used {
        if (ibm_sx[i] - med_x).abs() <= med_x * 0.10
            && (ibm_sy[i] - med_y).abs() <= med_y * 0.10
            && (ibm_sz[i] - med_z).abs() <= med_z * 0.10
        {
            consistent += 1;
        }
    }
    if consistent * 10 < total_used * 8 {
        return None;
    }
    let inv_scale = Vec3::new(1.0 / med_x, 1.0 / med_y, 1.0 / med_z)
        .clamp(Vec3::splat(0.25), Vec3::splat(4.0));
    if inv_scale.is_finite() {
        Some(inv_scale)
    } else {
        None
    }
}

fn mat4_max_abs_diff(a: Mat4, b: Mat4) -> f32 {
    let ac = a.to_cols_array();
    let bc = b.to_cols_array();
    let mut m = 0.0_f32;
    for i in 0..16 {
        let d = (ac[i] - bc[i]).abs();
        if !d.is_finite() {
            return f32::INFINITY;
        }
        if d > m {
            m = d;
        }
    }
    m
}

fn used_joints_match_bind_pose(
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    joints1: Option<&[[u16; 4]]>,
    weights1: Option<&[[f32; 4]]>,
    skin: &SkinDef,
    node_worlds: &[Mat4],
) -> bool {
    if skin.joints.is_empty() || skin.inverse_bind_matrices.is_empty() {
        return false;
    }
    let mut used = vec![false; skin.joints.len()];
    let has_second = joints1
        .zip(weights1)
        .is_some_and(|(j1, w1)| j1.len() == joints.len() && w1.len() == weights.len());
    for v in 0..joints.len() {
        let jv = joints[v];
        let wv = weights[v];
        for k in 0..4 {
            if wv[k].is_finite() && wv[k] > 1e-4 {
                let ji = usize::from(jv[k]);
                if ji < used.len() {
                    used[ji] = true;
                }
            }
        }
        if has_second
            && let (Some(jv1), Some(wv1)) = (
                joints1.and_then(|s| s.get(v)),
                weights1.and_then(|s| s.get(v)),
            )
        {
            for k in 0..4 {
                if wv1[k].is_finite() && wv1[k] > 1e-4 {
                    let ji = usize::from(jv1[k]);
                    if ji < used.len() {
                        used[ji] = true;
                    }
                }
            }
        }
    }
    let mut any_used = false;
    for (j_idx, &is_used) in used.iter().enumerate() {
        if !is_used {
            continue;
        }
        any_used = true;
        let Some(&ibm) = skin.inverse_bind_matrices.get(j_idx) else {
            return false;
        };
        let node_idx = skin.joints[j_idx];
        let j_world = node_worlds.get(node_idx).copied().unwrap_or(Mat4::IDENTITY);
        let prod = j_world * ibm;
        if mat4_max_abs_diff(prod, Mat4::IDENTITY) > 1e-2 {
            return false;
        }
    }
    any_used
}

fn fit_anomalous_ibm_joint_midpoints(
    positions: &[[f32; 3]],
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    joints1: Option<&[[u16; 4]]>,
    weights1: Option<&[[f32; 4]]>,
    skin: &SkinDef,
    node_worlds: &[Mat4],
    inv_col_scale: Vec3,
) -> Option<(Vec3, Vec3)> {
    let n_joints = skin.joints.len();
    if n_joints < 4 || skin.inverse_bind_matrices.len() < n_joints {
        return None;
    }
    let col_scale = Vec3::new(
        1.0 / inv_col_scale.x.max(1e-6),
        1.0 / inv_col_scale.y.max(1e-6),
        1.0 / inv_col_scale.z.max(1e-6),
    );
    let mut bone_mid_bind: Vec<Option<Vec3>> = vec![None; n_joints];
    for bi in 0..n_joints {
        let ibm = skin.inverse_bind_matrices[bi];
        let det = ibm.determinant();
        if !det.is_finite() || det.abs() <= 1e-12 {
            continue;
        }
        if ibm.w_axis.truncate().length() < 1e-3 {
            continue;
        }
        let inv_ibm = ibm.inverse();
        let p0 = inv_ibm.w_axis.truncate();
        if !p0.is_finite() {
            continue;
        }
        let jn = skin.joints[bi];
        let j_world = node_worlds.get(jn).copied().unwrap_or(Mat4::IDENTITY);
        let j_world_inv = j_world.inverse();
        let mut child_sum = Vec3::ZERO;
        let mut child_cnt = 0usize;
        if let Some(children) = skin.joint_children.get(bi)
            && j_world_inv.is_finite()
        {
            for &c_bi in children {
                if let Some(&c_jn) = skin.joints.get(c_bi)
                    && let Some(&c_world) = node_worlds.get(c_jn)
                {
                    let c_local = j_world_inv.transform_point3(c_world.w_axis.truncate());
                    let p1 = inv_ibm.transform_point3(c_local);
                    if p1.is_finite() {
                        child_sum += p1;
                        child_cnt += 1;
                    }
                }
            }
        }
        if child_cnt > 0 {
            let p1 = child_sum / (child_cnt as f32);
            bone_mid_bind[bi] = Some((p0 + p1) * 0.5);
        } else {
            bone_mid_bind[bi] = Some(p0);
        }
    }

    let has_second = joints1
        .zip(weights1)
        .is_some_and(|(j1, w1)| j1.len() == positions.len() && w1.len() == positions.len());
    let mut v_sums = vec![Vec3::ZERO; n_joints];
    let mut v_counts = vec![0usize; n_joints];
    for v in 0..positions.len() {
        let p = Vec3::from(positions[v]);
        let jv = joints[v];
        let wv = weights[v];
        let mut best_j: Option<usize> = None;
        let mut best_w = 0.5_f32;
        for k in 0..4 {
            let w = wv[k];
            if w.is_finite() && w > best_w {
                best_w = w;
                best_j = Some(usize::from(jv[k]));
            }
        }
        if has_second
            && let (Some(jv1), Some(wv1)) = (
                joints1.and_then(|s| s.get(v)),
                weights1.and_then(|s| s.get(v)),
            )
        {
            for k in 0..4 {
                let w = wv1[k];
                if w.is_finite() && w > best_w {
                    best_w = w;
                    best_j = Some(usize::from(jv1[k]));
                }
            }
        }
        if let Some(bi) = best_j
            && bi < n_joints
        {
            v_sums[bi] += p;
            v_counts[bi] += 1;
        }
    }

    let mut pairs: Vec<(Vec3, Vec3)> = Vec::new();
    for bi in 0..n_joints {
        if v_counts[bi] >= 5
            && let Some(target) = bone_mid_bind[bi]
        {
            let vmean = v_sums[bi] / (v_counts[bi] as f32);
            if vmean.is_finite() && target.is_finite() {
                pairs.push((vmean, target));
            }
        }
    }
    if pairs.len() < 4 {
        return None;
    }

    let mut xmin = [f32::INFINITY; 3];
    let mut xmax = [f32::NEG_INFINITY; 3];
    for &(x, _) in &pairs {
        let xa = x.to_array();
        for ax in 0..3 {
            xmin[ax] = xmin[ax].min(xa[ax]);
            xmax[ax] = xmax[ax].max(xa[ax]);
        }
    }
    let spans = [xmax[0] - xmin[0], xmax[1] - xmin[1], xmax[2] - xmin[2]];
    let max_span = spans[0].max(spans[1]).max(spans[2]);
    if !max_span.is_finite() || max_span < 1e-4 {
        return None;
    }

    let n_f = pairs.len() as f64;
    let mut fit_s = [1.0f32; 3];
    let mut well_cond = [false; 3];
    let mut bone_scales = [1.0f32; 3];
    let col_arr = col_scale.to_array();
    let mut well_count = 0usize;
    for ax in 0..3 {
        if spans[ax] < max_span * 0.25 {
            continue;
        }
        let mut sx = 0.0f64;
        let mut sy = 0.0f64;
        for &(x, y) in &pairs {
            sx += f64::from(x.to_array()[ax]);
            sy += f64::from(y.to_array()[ax]);
        }
        let mx = sx / n_f;
        let my = sy / n_f;
        let mut num = 0.0f64;
        let mut den = 0.0f64;
        for &(x, y) in &pairs {
            let dx = f64::from(x.to_array()[ax]) - mx;
            let dy = f64::from(y.to_array()[ax]) - my;
            num += dx * dy;
            den += dx * dx;
        }
        if den > 1e-9 {
            let slope = (num / den) as f32;
            if slope.is_finite() && slope > 0.25 && slope < 4.0 {
                fit_s[ax] = slope;
                well_cond[ax] = true;
                bone_scales[ax] = col_arr[ax] * slope;
                well_count += 1;
            }
        }
    }
    if well_count < 2 {
        return None;
    }
    let mean_bone_scale = {
        let mut sum = 0.0f32;
        for ax in 0..3 {
            if well_cond[ax] {
                sum += bone_scales[ax];
            }
        }
        sum / (well_count as f32)
    };
    for ax in 0..3 {
        if !well_cond[ax] {
            let ref_bs = if ax == 0 && well_cond[2] {
                bone_scales[2]
            } else if ax == 2 && well_cond[0] {
                bone_scales[0]
            } else {
                mean_bone_scale
            };
            fit_s[ax] = (ref_bs / col_arr[ax]).clamp(0.25, 4.0);
        }
    }
    let scale = Vec3::from_array(fit_s);
    let mut ox = Vec::with_capacity(pairs.len());
    let mut oy = Vec::with_capacity(pairs.len());
    let mut oz = Vec::with_capacity(pairs.len());
    for &(x, y) in &pairs {
        let d = y - x * scale;
        ox.push(d.x);
        oy.push(d.y);
        oz.push(d.z);
    }
    let offset = Vec3::new(
        median_f32(&mut ox),
        median_f32(&mut oy),
        median_f32(&mut oz),
    );
    if !scale.is_finite() || !offset.is_finite() {
        return None;
    }
    let mut raw_j_dists: Vec<f32> = pairs.iter().map(|&(x, y)| (y - x).length()).collect();
    let mut corr_j_dists: Vec<f32> = pairs
        .iter()
        .map(|&(x, y)| (y - (x * scale + offset)).length())
        .collect();
    let raw_j_med = median_f32(&mut raw_j_dists);
    let corr_j_med = median_f32(&mut corr_j_dists);
    if corr_j_med < raw_j_med * 0.65 {
        Some((scale, offset))
    } else {
        None
    }
}

pub(crate) fn detect_permuted_ibm_scale_fix(
    raw_pos: &[[f32; 3]],
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    skin: &SkinDef,
    node_locals: &[Mat4],
    node_parents: &[Option<usize>],
    node_worlds: &[Mat4],
) -> Option<(Vec3, Vec3)> {
    let ibms = &skin.inverse_bind_matrices;
    if raw_pos.is_empty()
        || joints.len() != raw_pos.len()
        || weights.len() != raw_pos.len()
        || ibms.len() < 4
    {
        return None;
    }
    let n_joints = ibms.len();
    let mut sum_pos = vec![Vec3::ZERO; n_joints];
    let mut counts = vec![0u32; n_joints];
    for vi in 0..raw_pos.len() {
        let p = Vec3::from(raw_pos[vi]);
        if !p.is_finite() {
            continue;
        }
        let j = joints[vi];
        let w = weights[vi];
        let mut best_k = 0usize;
        for k in 1..4 {
            if w[k] > w[best_k] {
                best_k = k;
            }
        }
        let bw = w[best_k];
        let ji = usize::from(j[best_k]);
        if bw.is_finite() && bw > 0.5 && ji < n_joints {
            sum_pos[ji] += p;
            counts[ji] += 1;
        }
    }

    let mut samples: Vec<(Vec3, Vec3)> = Vec::new();
    let mut weighted_jis: Vec<usize> = Vec::new();
    let mut scale_samples: Vec<Vec3> = Vec::new();
    for ji in 0..n_joints {
        if counts[ji] == 0 {
            continue;
        }
        let ibm = ibms[ji];
        if !ibm.is_finite() || ibm.determinant().abs() < 1e-12 {
            continue;
        }
        let c0 = ibm.x_axis.truncate();
        let c1 = ibm.y_axis.truncate();
        let c2 = ibm.z_axis.truncate();
        let s = Vec3::new(c0.length(), c1.length(), c2.length());
        if !s.is_finite() || s.min_element() < 1e-6 {
            continue;
        }
        let n0 = c0 / s.x;
        let n1 = c1 / s.y;
        let n2 = c2 / s.z;
        if n0.dot(n1).abs() > 0.05 || n0.dot(n2).abs() > 0.05 || n1.dot(n2).abs() > 0.05 {
            continue;
        }
        let ibm_inv = ibm.inverse();
        if !ibm_inv.is_finite() {
            continue;
        }
        let p_vert = sum_pos[ji] / (counts[ji] as f32);
        let p_bone = ibm_inv.w_axis.truncate();
        if p_vert.is_finite() && p_bone.is_finite() {
            samples.push((p_vert, p_bone));
            weighted_jis.push(ji);
            scale_samples.push(s);
        }
    }
    if samples.len() < 4 {
        return None;
    }

    let mut xs: Vec<f32> = scale_samples.iter().map(|s| s.x).collect();
    let mut ys: Vec<f32> = scale_samples.iter().map(|s| s.y).collect();
    let mut zs: Vec<f32> = scale_samples.iter().map(|s| s.z).collect();
    xs.sort_by(|a, b| a.total_cmp(b));
    ys.sort_by(|a, b| a.total_cmp(b));
    zs.sort_by(|a, b| a.total_cmp(b));
    let mid = scale_samples.len() / 2;
    let s_ibm = Vec3::new(xs[mid], ys[mid], zs[mid]);

    if s_ibm.max_element() / s_ibm.min_element() <= 1.08 {
        return None;
    }
    let consistent = scale_samples
        .iter()
        .filter(|s| {
            ((s.x - s_ibm.x).abs() / s_ibm.x) < 0.05
                && ((s.y - s_ibm.y).abs() / s_ibm.y) < 0.05
                && ((s.z - s_ibm.z).abs() / s_ibm.z) < 0.05
        })
        .count();
    if consistent * 2 < scale_samples.len() {
        return None;
    }

    let mut bmin = Vec3::splat(f32::MAX);
    let mut bmax = Vec3::splat(f32::MIN);
    for &(_, pb) in &samples {
        let sb = pb * s_ibm;
        bmin = bmin.min(sb);
        bmax = bmax.max(sb);
    }
    let skel_diag = (bmax - bmin).length();
    if !skel_diag.is_finite() || skel_diag < 1e-4 {
        return None;
    }

    let n = samples.len() as f32;
    let rms_with = |k: Vec3, t: Vec3| -> f32 {
        let sum_sq: f32 = samples
            .iter()
            .map(|&(pv, pb)| ((pv * k + t - pb) * s_ibm).length_squared())
            .sum();
        (sum_sq / n).sqrt()
    };

    let err_raw_id = rms_with(Vec3::ONE, Vec3::ZERO);
    if err_raw_id <= 0.15 * skel_diag {
        return None;
    }

    let t_id: Vec3 = samples.iter().map(|&(pv, pb)| pb - pv).sum::<Vec3>() / n;
    let err_id_t = rms_with(Vec3::ONE, t_id);
    let s_arr = [s_ibm.x, s_ibm.y, s_ibm.z];

    let mut joint_set = std::collections::HashSet::with_capacity(skin.joints.len());
    for &jn in &skin.joints {
        joint_set.insert(jn);
    }
    let mut parent_bone_of = vec![None; n_joints];
    for (p_bi, children) in skin.joint_children.iter().enumerate() {
        for &c_bi in children {
            if c_bi < n_joints {
                parent_bone_of[c_bi] = Some(p_bi);
            }
        }
    }
    let bone_depth = |ji: usize| -> usize {
        let mut d = 0usize;
        let mut cur = parent_bone_of.get(ji).copied().flatten();
        while let Some(p) = cur {
            d += 1;
            if d > 256 {
                break;
            }
            cur = parent_bone_of.get(p).copied().flatten();
        }
        d
    };
    let root_ji = weighted_jis.iter().copied().min_by_key(|&ji| (bone_depth(ji), ji));
    let m_root_inv = root_ji
        .and_then(|ji| {
            let jn = *skin.joints.get(ji)?;
            let jw = *node_worlds.get(jn)?;
            let m = jw * ibms[ji];
            if m.is_finite() && m.determinant().abs() > 1e-18 {
                let inv = m.inverse();
                inv.is_finite().then_some(inv)
            } else {
                None
            }
        });

    if let Some(m_root_inv) = m_root_inv {
        let is_under_skin_joint = |ni: usize| -> bool {
            let mut cur = Some(ni);
            let mut guard = 0usize;
            while let Some(idx) = cur {
                if joint_set.contains(&idx) {
                    return true;
                }
                guard += 1;
                if guard > 256 {
                    break;
                }
                cur = node_parents.get(idx).copied().flatten();
            }
            false
        };
        let scale_matches = |a: Vec3, b: Vec3| -> bool {
            ((a.x - b.x).abs() / b.x.max(1e-6)) < 0.02
                && ((a.y - b.y).abs() / b.y.max(1e-6)) < 0.02
                && ((a.z - b.z).abs() / b.z.max(1e-6)) < 0.02
        };

        let mut best_node_fix: Option<(f32, Vec3, Vec3)> = None;
        for (ni, &local_m) in node_locals.iter().enumerate() {
            if is_under_skin_joint(ni) || !local_m.is_finite() {
                continue;
            }
            let (s_node, q_node, _) = local_m.to_scale_rotation_translation();
            let s_abs = s_node.abs();
            if !s_abs.is_finite() || s_abs.min_element() < 1e-6 {
                continue;
            }
            let r_mat = Mat3::from_quat(q_node);
            let cols = [r_mat.x_axis, r_mat.y_axis, r_mat.z_axis];
            let mut perm = [0usize; 3];
            let mut valid_perm = true;
            for c in 0..3 {
                let a = [cols[c].x.abs(), cols[c].y.abs(), cols[c].z.abs()];
                let mut best_r = 0usize;
                if a[1] > a[best_r] {
                    best_r = 1;
                }
                if a[2] > a[best_r] {
                    best_r = 2;
                }
                if a[best_r] < 0.98 {
                    valid_perm = false;
                    break;
                }
                perm[c] = best_r;
            }
            if !valid_perm
                || perm[0] == perm[1]
                || perm[0] == perm[2]
                || perm[1] == perm[2]
                || perm == [0, 1, 2]
            {
                continue;
            }
            let Some(&w_node) = node_worlds.get(ni) else {
                continue;
            };
            let p0 = w_node.w_axis.truncate();
            if !p0.is_finite() {
                continue;
            }
            let origin_in_mesh = m_root_inv.transform_point3(p0);
            if !origin_in_mesh.is_finite() {
                continue;
            }

            let mut inv_perm = [0usize; 3];
            for c in 0..3 {
                inv_perm[perm[c]] = c;
            }
            let candidates = if inv_perm == perm {
                vec![perm]
            } else {
                vec![perm, inv_perm]
            };
            for cand in candidates {
                let s_mesh = Vec3::new(s_arr[cand[0]], s_arr[cand[1]], s_arr[cand[2]]);
                if !scale_matches(s_abs, s_ibm) && !scale_matches(s_abs, s_mesh) {
                    continue;
                }
                let k = s_mesh / s_ibm;
                let t_piv = origin_in_mesh * (Vec3::ONE - k);
                let err = rms_with(k, t_piv);
                if err < 0.40 * err_raw_id
                    && err < 0.50 * err_id_t
                    && best_node_fix.is_none_or(|(be, _, _)| err < be)
                {
                    best_node_fix = Some((err, k, t_piv));
                }
            }
        }
        if let Some((_, k_best, t_best)) = best_node_fix {
            return Some((k_best, t_best));
        }
    }

    let two_cycles: [[usize; 3]; 3] = [[0, 2, 1], [1, 0, 2], [2, 1, 0]];
    let three_cycles: [[usize; 3]; 2] = [[1, 2, 0], [2, 0, 1]];
    let eval_perm = |perm: [usize; 3]| -> (f32, Vec3, Vec3) {
        let s_mesh = Vec3::new(s_arr[perm[0]], s_arr[perm[1]], s_arr[perm[2]]);
        let k = s_mesh / s_ibm;
        let t_full: Vec3 = samples.iter().map(|&(pv, pb)| pb - pv * k).sum::<Vec3>() / n;
        let err_full = rms_with(k, t_full);
        (err_full, k, t_full)
    };
    let best_2 = two_cycles
        .into_iter()
        .map(eval_perm)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let best_3 = three_cycles
        .into_iter()
        .map(eval_perm)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;

    let (_, k_best, mut t_best) = if best_3.0 < 0.85 * best_2.0 {
        best_3
    } else {
        best_2
    };
    if (k_best.x - 1.0).abs() < 1e-4 {
        t_best.x = 0.0;
    }
    if (k_best.y - 1.0).abs() < 1e-4 {
        t_best.y = 0.0;
    }
    if (k_best.z - 1.0).abs() < 1e-4 {
        t_best.z = 0.0;
    }
    let err_best = rms_with(k_best, t_best);
    if err_best < 0.40 * err_raw_id && err_best < 0.50 * err_id_t {
        Some((k_best, t_best))
    } else {
        None
    }
}

pub(crate) fn compute_bind_pose_offset_correction(
    positions: &[[f32; 3]],
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    joints1: Option<&[[u16; 4]]>,
    weights1: Option<&[[f32; 4]]>,
    skin: &SkinDef,
    node_worlds: &[Mat4],
) -> (Vec3, Vec3) {
    if positions.is_empty() || skin.inverse_bind_matrices.is_empty() {
        return (Vec3::ONE, Vec3::ZERO);
    }
    if used_joints_match_bind_pose(joints, weights, joints1, weights1, skin, node_worlds) {
        return (Vec3::ONE, Vec3::ZERO);
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in positions {
        let v = Vec3::from(p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    let diag = (bmax - bmin).length();
    if !diag.is_finite() || diag < 1e-4 {
        return (Vec3::ONE, Vec3::ZERO);
    }
    let mut skel_min = Vec3::splat(f32::INFINITY);
    let mut skel_max = Vec3::splat(f32::NEG_INFINITY);
    let mut skel_valid = 0usize;
    let bind_positions: Vec<Option<Vec3>> = skin
        .inverse_bind_matrices
        .iter()
        .map(|ibm| {
            let det = ibm.determinant();
            if det.is_finite() && det.abs() > 1e-12 {
                let inv = ibm.inverse();
                let t = inv.w_axis.truncate();
                if t.is_finite() {
                    skel_min = skel_min.min(t);
                    skel_max = skel_max.max(t);
                    skel_valid += 1;
                    return Some(t);
                }
            }
            None
        })
        .collect();
    let skel_diag = if skel_valid >= 2 {
        (skel_max - skel_min).length()
    } else {
        0.0
    };
    let ref_diag = diag.max(skel_diag);
    let mut samples: Vec<(Vec3, Vec3)> = Vec::with_capacity(positions.len());
    let mut raw_dists = Vec::with_capacity(positions.len());
    let mut used_joint_flags = vec![false; bind_positions.len()];
    let mut used_skel_min = Vec3::splat(f32::INFINITY);
    let mut used_skel_max = Vec3::splat(f32::NEG_INFINITY);
    let mut distinct_used_joints = 0usize;
    let has_second = joints1
        .zip(weights1)
        .is_some_and(|(j1, w1)| j1.len() == positions.len() && w1.len() == positions.len());
    for v in 0..positions.len() {
        let jv = joints[v];
        let wv = weights[v];
        let mut w_acc = 0.0_f32;
        let mut bp_acc = Vec3::ZERO;
        for k in 0..4 {
            let w = wv[k];
            if !w.is_finite() || w <= 1e-6 {
                continue;
            }
            let ji = usize::from(jv[k]);
            if let Some(Some(bp)) = bind_positions.get(ji) {
                if !used_joint_flags[ji] {
                    used_joint_flags[ji] = true;
                    used_skel_min = used_skel_min.min(*bp);
                    used_skel_max = used_skel_max.max(*bp);
                    distinct_used_joints += 1;
                }
                bp_acc += *bp * w;
                w_acc += w;
            }
        }
        if has_second
            && let (Some(jv1), Some(wv1)) = (
                joints1.and_then(|s| s.get(v)),
                weights1.and_then(|s| s.get(v)),
            )
        {
            for k in 0..4 {
                let w = wv1[k];
                if !w.is_finite() || w <= 1e-6 {
                    continue;
                }
                let ji = usize::from(jv1[k]);
                if let Some(Some(bp)) = bind_positions.get(ji) {
                    if !used_joint_flags[ji] {
                        used_joint_flags[ji] = true;
                        used_skel_min = used_skel_min.min(*bp);
                        used_skel_max = used_skel_max.max(*bp);
                        distinct_used_joints += 1;
                    }
                    bp_acc += *bp * w;
                    w_acc += w;
                }
            }
        }
        if w_acc > 0.5 {
            let pos = Vec3::from(positions[v]);
            let bp = bp_acc / w_acc;
            let diff = bp - pos;
            if diff.is_finite() {
                samples.push((pos, bp));
                raw_dists.push(diff.length());
            }
        }
    }
    let used_skel_diag = if distinct_used_joints >= 2 {
        (used_skel_max - used_skel_min).length()
    } else {
        0.0
    };
    if samples.len() < 8 || distinct_used_joints < 2 || used_skel_diag < diag * 0.25 {
        return (Vec3::ONE, Vec3::ZERO);
    }
    let raw_med = median_f32(&mut raw_dists);
    let anomalous_scale = detect_anomalous_ibm_scale(joints, weights, skin, node_worlds);
    if raw_med < ref_diag * 0.35 && anomalous_scale.is_none() {
        return (Vec3::ONE, Vec3::ZERO);
    }

    if let Some(scale) = anomalous_scale {
        if let Some((mid_scale, mid_offset)) = fit_anomalous_ibm_joint_midpoints(
            positions,
            joints,
            weights,
            joints1,
            weights1,
            skin,
            node_worlds,
            scale,
        ) {
            return (mid_scale, mid_offset);
        }
        let mut ox = Vec::with_capacity(samples.len());
        let mut oy = Vec::with_capacity(samples.len());
        let mut oz = Vec::with_capacity(samples.len());
        for &(pos, bp) in &samples {
            let d = bp - pos * scale;
            ox.push(d.x);
            oy.push(d.y);
            oz.push(d.z);
        }
        let offset = Vec3::new(
            median_f32(&mut ox),
            median_f32(&mut oy),
            median_f32(&mut oz),
        );
        let mut corr_dists = Vec::with_capacity(samples.len());
        for &(pos, bp) in &samples {
            corr_dists.push((bp - (pos * scale + offset)).length());
        }
        let corr_med = median_f32(&mut corr_dists);
        if corr_med < raw_med * 0.65 {
            return (scale, offset);
        }
        if raw_med < ref_diag * 0.35 {
            return (Vec3::ONE, Vec3::ZERO);
        }
    }

    let mut dx = Vec::with_capacity(samples.len());
    let mut dy = Vec::with_capacity(samples.len());
    let mut dz = Vec::with_capacity(samples.len());
    for &(pos, bp) in &samples {
        let d = bp - pos;
        dx.push(d.x);
        dy.push(d.y);
        dz.push(d.z);
    }
    let delta = Vec3::new(
        median_f32(&mut dx),
        median_f32(&mut dy),
        median_f32(&mut dz),
    );
    let mut shifted_dists = Vec::with_capacity(samples.len());
    for &(pos, bp) in &samples {
        shifted_dists.push((bp - (pos + delta)).length());
    }
    let shifted_med = median_f32(&mut shifted_dists);
    if delta.length() >= ref_diag * 0.50 && shifted_med < raw_med * 0.50 {
        return (Vec3::ONE, delta);
    }

    if anomalous_scale.is_none() && raw_med <= ref_diag * 1.50 {
        return (Vec3::ONE, Vec3::ZERO);
    }

    let mut px = Vec::with_capacity(samples.len());
    let mut py = Vec::with_capacity(samples.len());
    let mut pz = Vec::with_capacity(samples.len());
    let mut bx = Vec::with_capacity(samples.len());
    let mut by = Vec::with_capacity(samples.len());
    let mut bz = Vec::with_capacity(samples.len());
    for &(pos, bp) in &samples {
        px.push(pos.x);
        py.push(pos.y);
        pz.push(pos.z);
        bx.push(bp.x);
        by.push(bp.y);
        bz.push(bp.z);
    }
    let fit_axis = |p: &mut [f32], b: &mut [f32]| -> (f32, f32) {
        let p10 = quantile_f32(p, 0.10);
        let p50 = quantile_f32(p, 0.50);
        let p90 = quantile_f32(p, 0.90);
        let b10 = quantile_f32(b, 0.10);
        let b50 = quantile_f32(b, 0.50);
        let b90 = quantile_f32(b, 0.90);
        let span_p = p90 - p10;
        let s = if span_p.abs() > 1e-5 {
            ((b90 - b10) / span_p).clamp(0.25, 4.0)
        } else {
            1.0
        };
        (s, b50 - s * p50)
    };
    let (sx, ox) = fit_axis(&mut px, &mut bx);
    let (sy, oy) = fit_axis(&mut py, &mut by);
    let (sz, oz) = fit_axis(&mut pz, &mut bz);
    let aff_scale = Vec3::new(sx, sy, sz);
    let aff_offset = Vec3::new(ox, oy, oz);
    let mut aff_dists = Vec::with_capacity(samples.len());
    for &(pos, bp) in &samples {
        aff_dists.push((bp - (pos * aff_scale + aff_offset)).length());
    }
    let aff_med = median_f32(&mut aff_dists);
    if aff_med < raw_med * 0.50 && aff_med < shifted_med * 0.75 {
        (aff_scale, aff_offset)
    } else {
        (Vec3::ONE, Vec3::ZERO)
    }
}

pub(crate) fn pack_gltf_skin_influences(
    joints0: &[[u16; 4]],
    weights0: &[[f32; 4]],
    joints1: Option<&[[u16; 4]]>,
    weights1: Option<&[[f32; 4]]>,
) -> (Vec<[u16; 4]>, Vec<[u8; 4]>) {
    let vert_count = joints0.len().min(weights0.len());
    let has_second = joints1
        .zip(weights1)
        .is_some_and(|(j1, w1)| j1.len() >= vert_count && w1.len() >= vert_count);
    let mut out_joints = Vec::with_capacity(vert_count);
    let mut out_weights = Vec::with_capacity(vert_count);

    for v in 0..vert_count {
        let jv0 = joints0[v];
        let wv0 = weights0[v];
        let mut selected: [(u16, f32); 4] = if has_second
            && let (Some(&jv1), Some(&wv1)) = (
                joints1.and_then(|s| s.get(v)),
                weights1.and_then(|s| s.get(v)),
            )
        {
            let raw = [
                (jv0[0], if wv0[0].is_finite() && wv0[0] > 0.0 { wv0[0] } else { 0.0 }),
                (jv0[1], if wv0[1].is_finite() && wv0[1] > 0.0 { wv0[1] } else { 0.0 }),
                (jv0[2], if wv0[2].is_finite() && wv0[2] > 0.0 { wv0[2] } else { 0.0 }),
                (jv0[3], if wv0[3].is_finite() && wv0[3] > 0.0 { wv0[3] } else { 0.0 }),
                (jv1[0], if wv1[0].is_finite() && wv1[0] > 0.0 { wv1[0] } else { 0.0 }),
                (jv1[1], if wv1[1].is_finite() && wv1[1] > 0.0 { wv1[1] } else { 0.0 }),
                (jv1[2], if wv1[2].is_finite() && wv1[2] > 0.0 { wv1[2] } else { 0.0 }),
                (jv1[3], if wv1[3].is_finite() && wv1[3] > 0.0 { wv1[3] } else { 0.0 }),
            ];
            let mut merged = [(0u16, 0.0f32); 8];
            let mut merged_len = 0usize;
            for (j, w) in raw {
                if w <= 0.0 {
                    continue;
                }
                if let Some(slot) = merged[..merged_len].iter_mut().find(|entry| entry.0 == j) {
                    slot.1 += w;
                } else {
                    merged[merged_len] = (j, w);
                    merged_len += 1;
                }
            }
            merged[..merged_len].sort_by(|a, b| b.1.total_cmp(&a.1));
            if merged_len > 4 && v == 0 {
                eprintln!(
                    "[bbe-assets] mesh vertex has {merged_len} bone influences; truncating to top 4 renormalized weights for 4-bone GPU skinning"
                );
            }
            [merged[0], merged[1], merged[2], merged[3]]
        } else {
            [
                (jv0[0], if wv0[0].is_finite() && wv0[0] > 0.0 { wv0[0] } else { 0.0 }),
                (jv0[1], if wv0[1].is_finite() && wv0[1] > 0.0 { wv0[1] } else { 0.0 }),
                (jv0[2], if wv0[2].is_finite() && wv0[2] > 0.0 { wv0[2] } else { 0.0 }),
                (jv0[3], if wv0[3].is_finite() && wv0[3] > 0.0 { wv0[3] } else { 0.0 }),
            ]
        };

        let w_sum = selected[0].1 + selected[1].1 + selected[2].1 + selected[3].1;
        if !w_sum.is_finite() || w_sum <= 1e-6 {
            out_joints.push([0, 0, 0, 0]);
            out_weights.push([255, 0, 0, 0]);
            continue;
        }

        let inv_sum = 1.0 / w_sum;
        let mut floors = [0u16; 4];
        let mut rems = [0.0f32; 4];
        let mut sum = 0u16;
        for k in 0..4 {
            let scaled = (selected[k].1 * inv_sum * 255.0).clamp(0.0, 255.0);
            let f = scaled.floor();
            floors[k] = f as u16;
            rems[k] = scaled - f;
            sum += floors[k];
        }

        if sum < 255 {
            let mut order = [0usize, 1, 2, 3];
            order.sort_by(|&a, &b| {
                rems[b]
                    .total_cmp(&rems[a])
                    .then_with(|| selected[b].1.total_cmp(&selected[a].1))
                    .then_with(|| a.cmp(&b))
            });
            let mut idx = 0usize;
            while sum < 255 {
                let slot = order[idx % 4];
                if floors[slot] < 255 {
                    floors[slot] += 1;
                    sum += 1;
                }
                idx += 1;
            }
        } else if sum > 255 {
            while sum > 255 {
                let mut max_slot = 0usize;
                for k in 1..4 {
                    if floors[k] > floors[max_slot] {
                        max_slot = k;
                    }
                }
                floors[max_slot] -= 1;
                sum -= 1;
            }
        }

        for k in 0..4 {
            if floors[k] == 0 {
                selected[k].0 = 0;
            }
        }

        out_joints.push([
            selected[0].0,
            selected[1].0,
            selected[2].0,
            selected[3].0,
        ]);
        out_weights.push([
            floors[0] as u8,
            floors[1] as u8,
            floors[2] as u8,
            floors[3] as u8,
        ]);
    }

    (out_joints, out_weights)
}

pub fn is_binary_cutout_alpha_texture(bytes: &[u8]) -> bool {
    if bytes.len() < 33 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    let mut pos = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut idat = Vec::new();
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            return false;
        };
        if data_end + 4 > bytes.len() {
            return false;
        }
        let chunk = &bytes[data_start..data_end];
        if ctype == b"IHDR" && chunk.len() >= 13 {
            width = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize;
            height = u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
            bit_depth = chunk[8];
            color_type = chunk[9];
            if chunk[12] != 0 {
                return false;
            }
        } else if ctype == b"IDAT" {
            if idat.len().saturating_add(chunk.len()) > 16 * 1024 * 1024 {
                return false;
            }
            idat.extend_from_slice(chunk);
        } else if ctype == b"IEND" {
            break;
        }
        pos = data_end + 4;
    }
    let bpp = match (bit_depth, color_type) {
        (8, 6) => 4usize,
        (8, 4) => 2usize,
        _ => return false,
    };
    if width == 0 || height == 0 || width > 4096 || height > 4096 || idat.is_empty() {
        return false;
    }
    let row_bytes = match width.checked_mul(bpp) {
        Some(v) => v,
        None => return false,
    };
    let expected = match row_bytes.checked_add(1).and_then(|r| r.checked_mul(height)) {
        Some(v) if v <= 64 * 1024 * 1024 => v,
        _ => return false,
    };
    let Ok(raw) = crate::import_guard::read_bounded_zlib(idat.as_slice(), expected as u64) else {
        return false;
    };
    if raw.len() < expected {
        return false;
    }
    let mut prev = vec![0u8; row_bytes];
    let mut cur = vec![0u8; row_bytes];
    let mut low = 0usize;
    let mut high = 0usize;
    let mut mid = 0usize;
    for y in 0..height {
        let base = y * (row_bytes + 1);
        let filter = raw[base];
        let src = &raw[base + 1..base + 1 + row_bytes];
        for i in 0..row_bytes {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            let recon = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => {
                    let pa = (i32::from(b) - i32::from(c)).abs();
                    let pb = (i32::from(a) - i32::from(c)).abs();
                    let pc = (i32::from(a) + i32::from(b) - 2 * i32::from(c)).abs();
                    let pr = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    src[i].wrapping_add(pr)
                }
                _ => return false,
            };
            cur[i] = recon;
        }
        for x in 0..width {
            let alpha = cur[x * bpp + (bpp - 1)];
            if alpha < 16 {
                low += 1;
            } else if alpha > 239 {
                high += 1;
            } else {
                mid += 1;
            }
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let total_f = (width * height) as f32;
    (low as f32 / total_f) >= 0.10
        && (high as f32 / total_f) >= 0.10
        && (mid as f32 / total_f) < 0.25
}

pub(crate) fn transform_bind_vertices_to_ibm_space(
    mut raw_positions: Vec<[f32; 3]>,
    mut raw_normals: Vec<[f32; 3]>,
    bind_scale: Vec3,
    bind_offset: Vec3,
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let identity_transform = bind_scale == Vec3::ONE && bind_offset == Vec3::ZERO;
    if identity_transform {
        for n in &mut raw_normals {
            *n = normalize3(*n);
        }
        return (raw_positions, raw_normals);
    }
    for p in &mut raw_positions {
        *p = (Vec3::from(*p) * bind_scale + bind_offset).to_array();
    }
    let inv_sx = if bind_scale.x.abs() > 1e-6 { 1.0 / bind_scale.x } else { 1.0 };
    let inv_sy = if bind_scale.y.abs() > 1e-6 { 1.0 / bind_scale.y } else { 1.0 };
    let inv_sz = if bind_scale.z.abs() > 1e-6 { 1.0 / bind_scale.z } else { 1.0 };
    for n in &mut raw_normals {
        *n = normalize3([n[0] * inv_sx, n[1] * inv_sy, n[2] * inv_sz]);
    }
    (raw_positions, raw_normals)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_gltf_bind_pose_skinning(
    positions: &mut [[f32; 3]],
    mut normals: Option<&mut [[f32; 3]]>,
    indices: &mut [u32],
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
    joints1: Option<&[[u16; 4]]>,
    weights1: Option<&[[f32; 4]]>,
    skin: &SkinDef,
    node_worlds: &[Mat4],
    swap_neg_det_indices: bool,
) -> (Vec3, Vec3) {
    let (bind_scale, bind_offset) = if let Some(shared) = skin.shared_bind_correction {
        shared
    } else {
        let local = compute_bind_pose_offset_correction(
            positions,
            joints,
            weights,
            joints1,
            weights1,
            skin,
            node_worlds,
        );
        if local == (Vec3::ONE, Vec3::ZERO) {
            skin.fallback_bind_correction.unwrap_or(local)
        } else {
            local
        }
    };
    let joint_matrices: Vec<Mat4> = skin
        .joints
        .iter()
        .enumerate()
        .map(|(j_idx, &node_idx)| {
            let j_world = node_worlds.get(node_idx).copied().unwrap_or(Mat4::IDENTITY);
            let ibm = skin
                .inverse_bind_matrices
                .get(j_idx)
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            j_world * ibm
        })
        .collect();

    let has_second = joints1
        .zip(weights1)
        .map(|(j1, w1)| j1.len() == positions.len() && w1.len() == positions.len())
        .unwrap_or(false);

    let bind_scale_mat = Mat3::from_diagonal(bind_scale);
    let mut neg_det_verts = vec![false; positions.len()];

    for v in 0..positions.len() {
        let jv0 = joints[v];
        let wv0 = weights[v];
        let mut w_sum = 0.0_f32;
        for k in 0..4 {
            if wv0[k].is_finite() && wv0[k] > 0.0 {
                w_sum += wv0[k];
            }
        }
        if has_second && let Some(wv1) = weights1.and_then(|s| s.get(v)) {
            for k in 0..4 {
                if wv1[k].is_finite() && wv1[k] > 0.0 {
                    w_sum += wv1[k];
                }
            }
        }
        if !w_sum.is_finite() || w_sum <= 1e-6 {
            continue;
        }
        let inv_sum = 1.0 / w_sum;
        let mut c0 = bbe_core::Vec4::ZERO;
        let mut c1 = bbe_core::Vec4::ZERO;
        let mut c2 = bbe_core::Vec4::ZERO;
        let mut c3 = bbe_core::Vec4::ZERO;
        for k in 0..4 {
            if !wv0[k].is_finite() || wv0[k] <= 0.0 {
                continue;
            }
            let w = wv0[k] * inv_sum;
            let jm = joint_matrices
                .get(usize::from(jv0[k]))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            c0 += jm.x_axis * w;
            c1 += jm.y_axis * w;
            c2 += jm.z_axis * w;
            c3 += jm.w_axis * w;
        }
        if has_second
            && let (Some(jv1), Some(wv1)) = (
                joints1.and_then(|s| s.get(v)),
                weights1.and_then(|s| s.get(v)),
            )
        {
            for k in 0..4 {
                if !wv1[k].is_finite() || wv1[k] <= 0.0 {
                    continue;
                }
                let w = wv1[k] * inv_sum;
                let jm = joint_matrices
                    .get(usize::from(jv1[k]))
                    .copied()
                    .unwrap_or(Mat4::IDENTITY);
                c0 += jm.x_axis * w;
                c1 += jm.y_axis * w;
                c2 += jm.z_axis * w;
                c3 += jm.w_axis * w;
            }
        }
        let m_skin = Mat4::from_cols(c0, c1, c2, c3);
        positions[v] = m_skin
            .transform_point3(Vec3::from(positions[v]) * bind_scale + bind_offset)
            .to_array();
        let m3 = Mat3::from_mat4(m_skin) * bind_scale_mat;
        let det = m3.determinant();
        let max_col_len = m3
            .x_axis
            .length()
            .max(m3.y_axis.length())
            .max(m3.z_axis.length());
        let (m3_norm, norm_det) = if max_col_len.is_finite() && max_col_len > 0.0 {
            let inv_s = max_col_len.recip();
            let mn = Mat3::from_cols(m3.x_axis * inv_s, m3.y_axis * inv_s, m3.z_axis * inv_s);
            (mn, mn.determinant())
        } else {
            (m3, 0.0)
        };
        if norm_det < 0.0 || det < 0.0 {
            neg_det_verts[v] = true;
        }
        if let Some(ref mut norms) = normals {
            let normal_mat = if norm_det.abs() > 1e-6 && det.abs() > 1e-24 {
                let inv_t = m3_norm.inverse().transpose();
                if inv_t.is_finite() {
                    if norm_det < 0.0 || det < 0.0 {
                        inv_t * -1.0
                    } else {
                        inv_t
                    }
                } else {
                    m3
                }
            } else {
                m3
            };
            let tn = normal_mat * Vec3::from(norms[v]);
            norms[v] = normalize3(tn.to_array());
        }
    }

    if swap_neg_det_indices {
        for tri in indices.chunks_exact_mut(3) {
            let mut neg_count = 0usize;
            for &idx in tri.iter() {
                if neg_det_verts.get(idx as usize).copied().unwrap_or(false) {
                    neg_count += 1;
                }
            }
            if neg_count >= 2 {
                tri.swap(1, 2);
            }
        }
    }
    (bind_scale, bind_offset)
}

fn parse_buffer_views(root: &JsonValue) -> Result<Vec<BufferViewDef>, String> {
    let Some(arr) = root.get_array("bufferViews") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let buffer = item.get_usize("buffer").unwrap_or(0);
        let byte_offset = item.get_usize("byteOffset").unwrap_or(0);
        let byte_length = item
            .get_usize("byteLength")
            .ok_or_else(|| "glTF bufferView missing byteLength".to_string())?;
        let byte_stride = item.get_usize("byteStride");
        out.push(BufferViewDef {
            buffer,
            byte_offset,
            byte_length,
            byte_stride,
        });
    }
    Ok(out)
}

fn parse_accessors(root: &JsonValue) -> Result<Vec<AccessorDef>, String> {
    let Some(arr) = root.get_array("accessors") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let buffer_view = item.get_usize("bufferView");
        let byte_offset = item.get_usize("byteOffset").unwrap_or(0);
        let component_type = item
            .get_u32("componentType")
            .ok_or_else(|| "glTF accessor missing componentType".to_string())?;
        let normalized = item.get_bool("normalized").unwrap_or(false);
        let count = item
            .get_usize("count")
            .ok_or_else(|| "glTF accessor missing count".to_string())?;
        let accessor_type = item
            .get_str("type")
            .ok_or_else(|| "glTF accessor missing type".to_string())?
            .to_string();
        let sparse = if let Some(sp) = item.get_object("sparse") {
            let sp_count = sp
                .get_usize("count")
                .ok_or_else(|| "glTF sparse accessor missing count".to_string())?;
            let indices_obj = sp
                .get_object("indices")
                .ok_or_else(|| "glTF sparse accessor missing indices".to_string())?;
            let values_obj = sp
                .get_object("values")
                .ok_or_else(|| "glTF sparse accessor missing values".to_string())?;
            let indices_buffer_view = indices_obj
                .get_usize("bufferView")
                .ok_or_else(|| "glTF sparse indices missing bufferView".to_string())?;
            let indices_byte_offset = indices_obj.get_usize("byteOffset").unwrap_or(0);
            let indices_component_type = indices_obj
                .get_u32("componentType")
                .ok_or_else(|| "glTF sparse indices missing componentType".to_string())?;
            let values_buffer_view = values_obj
                .get_usize("bufferView")
                .ok_or_else(|| "glTF sparse values missing bufferView".to_string())?;
            let values_byte_offset = values_obj.get_usize("byteOffset").unwrap_or(0);
            Some(AccessorSparseDef {
                count: sp_count,
                indices_buffer_view,
                indices_byte_offset,
                indices_component_type,
                values_buffer_view,
                values_byte_offset,
            })
        } else {
            None
        };
        out.push(AccessorDef {
            buffer_view,
            byte_offset,
            component_type,
            normalized,
            count,
            accessor_type,
            sparse,
        });
    }
    Ok(out)
}

fn buffer_view_slice_params<'a>(
    bv_idx: usize,
    byte_offset: usize,
    count: usize,
    buffer_views: &[BufferViewDef],
    buffers: &'a [Vec<u8>],
    elem_size: usize,
) -> Result<(&'a [u8], usize, usize), String> {
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| format!("glTF bufferView index {bv_idx} out of bounds"))?;
    let bin_data = buffers
        .get(bv.buffer)
        .ok_or_else(|| format!("glTF buffer index {} out of bounds", bv.buffer))?
        .as_slice();
    let stride = bv.byte_stride.unwrap_or(elem_size);
    if stride < elem_size {
        return Err("glTF bufferView byteStride smaller than element size".to_string());
    }
    let start = bv
        .byte_offset
        .checked_add(byte_offset)
        .ok_or_else(|| "glTF accessor byte offset overflow".to_string())?;
    let bv_end = bv
        .byte_offset
        .checked_add(bv.byte_length)
        .ok_or_else(|| "glTF bufferView range overflow".to_string())?;
    if bv_end > bin_data.len() {
        return Err("glTF bufferView exceeds buffer length".to_string());
    }
    if count > 0 {
        let last_start = start
            .checked_add(
                (count - 1)
                    .checked_mul(stride)
                    .ok_or_else(|| "glTF accessor span overflow".to_string())?,
            )
            .ok_or_else(|| "glTF accessor span overflow".to_string())?;
        let last_end = last_start
            .checked_add(elem_size)
            .ok_or_else(|| "glTF accessor end overflow".to_string())?;
        if last_end > bv_end {
            return Err("glTF accessor range exceeds bufferView length".to_string());
        }
    }
    Ok((bin_data, start, stride))
}

fn accessor_slice_params<'a>(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &'a [Vec<u8>],
    elem_size: usize,
) -> Result<(Cow<'a, [u8]>, usize, usize, usize), String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if let (Some(bv_idx), None) = (acc.buffer_view, &acc.sparse) {
        let (bin_data, start, stride) = buffer_view_slice_params(
            bv_idx,
            acc.byte_offset,
            acc.count,
            buffer_views,
            buffers,
            elem_size,
        )?;
        return Ok((Cow::Borrowed(bin_data), start, stride, acc.count));
    }
    let total_bytes = acc
        .count
        .checked_mul(elem_size)
        .ok_or_else(|| "glTF accessor byte length overflow".to_string())?;
    let mut dense = vec![0u8; total_bytes];
    if let Some(bv_idx) = acc.buffer_view {
        let (bin_data, start, stride) = buffer_view_slice_params(
            bv_idx,
            acc.byte_offset,
            acc.count,
            buffer_views,
            buffers,
            elem_size,
        )?;
        if stride == elem_size {
            if total_bytes > 0 {
                dense.copy_from_slice(&bin_data[start..start + total_bytes]);
            }
        } else {
            for i in 0..acc.count {
                let src_off = start + i * stride;
                let dst_off = i * elem_size;
                dense[dst_off..dst_off + elem_size]
                    .copy_from_slice(&bin_data[src_off..src_off + elem_size]);
            }
        }
    }
    if let Some(ref sp) = acc.sparse {
        if sp.count > 0 {
            let idx_elem_size = match sp.indices_component_type {
                COMPONENT_UNSIGNED_BYTE => 1usize,
                COMPONENT_UNSIGNED_SHORT => 2usize,
                COMPONENT_UNSIGNED_INT => 4usize,
                other => {
                    return Err(format!(
                        "unsupported glTF sparse indices componentType: {other}"
                    ))
                }
            };
            let (idx_data, idx_start, idx_stride) = buffer_view_slice_params(
                sp.indices_buffer_view,
                sp.indices_byte_offset,
                sp.count,
                buffer_views,
                buffers,
                idx_elem_size,
            )?;
            let (val_data, val_start, val_stride) = buffer_view_slice_params(
                sp.values_buffer_view,
                sp.values_byte_offset,
                sp.count,
                buffer_views,
                buffers,
                elem_size,
            )?;
            for k in 0..sp.count {
                let ioff = idx_start + k * idx_stride;
                let target_idx = match sp.indices_component_type {
                    COMPONENT_UNSIGNED_BYTE => usize::from(idx_data[ioff]),
                    COMPONENT_UNSIGNED_SHORT => {
                        usize::from(u16::from_le_bytes([idx_data[ioff], idx_data[ioff + 1]]))
                    }
                    COMPONENT_UNSIGNED_INT => read_u32_le(idx_data, ioff)? as usize,
                    _ => unreachable!(),
                };
                if target_idx >= acc.count {
                    return Err("glTF sparse accessor index out of bounds".to_string());
                }
                let voff = val_start + k * val_stride;
                let dst_off = target_idx * elem_size;
                dense[dst_off..dst_off + elem_size]
                    .copy_from_slice(&val_data[voff..voff + elem_size]);
            }
        }
    }
    Ok((Cow::Owned(dense), 0, elem_size, acc.count))
}

fn gltf_component_byte_size(component_type: u32) -> Result<usize, String> {
    match component_type {
        COMPONENT_BYTE | COMPONENT_UNSIGNED_BYTE => Ok(1),
        COMPONENT_SHORT | COMPONENT_UNSIGNED_SHORT => Ok(2),
        COMPONENT_FLOAT => Ok(4),
        other => Err(format!("unsupported glTF vector componentType: {other}")),
    }
}

fn decode_gltf_component_f32(
    bytes: &[u8],
    off: usize,
    component_type: u32,
    normalized: bool,
) -> Result<f32, String> {
    match component_type {
        COMPONENT_FLOAT => read_f32_le(bytes, off),
        COMPONENT_BYTE => {
            let v = bytes
                .get(off)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF i8 component".to_string())?
                as i8;
            Ok(if normalized {
                (f32::from(v) / 127.0).max(-1.0)
            } else {
                f32::from(v)
            })
        }
        COMPONENT_UNSIGNED_BYTE => {
            let v = bytes
                .get(off)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF u8 component".to_string())?;
            Ok(if normalized {
                f32::from(v) / 255.0
            } else {
                f32::from(v)
            })
        }
        COMPONENT_SHORT => {
            let b0 = bytes
                .get(off)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF i16 component".to_string())?;
            let b1 = bytes
                .get(off + 1)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF i16 component".to_string())?;
            let v = i16::from_le_bytes([b0, b1]);
            Ok(if normalized {
                (f32::from(v) / 32767.0).max(-1.0)
            } else {
                f32::from(v)
            })
        }
        COMPONENT_UNSIGNED_SHORT => {
            let b0 = bytes
                .get(off)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF u16 component".to_string())?;
            let b1 = bytes
                .get(off + 1)
                .copied()
                .ok_or_else(|| "unexpected EOF reading glTF u16 component".to_string())?;
            let v = u16::from_le_bytes([b0, b1]);
            Ok(if normalized {
                f32::from(v) / 65535.0
            } else {
                f32::from(v)
            })
        }
        other => Err(format!("unsupported glTF vector componentType: {other}")),
    }
}

fn read_vec3_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 3]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "VEC3" {
        return Err("glTF VEC3 accessor must have VEC3 type".to_string());
    }
    let comp_size = gltf_component_byte_size(acc.component_type)?;
    let (bin_data, start, stride, count) =
        accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comp_size * 3)?;
    let bytes = bin_data.as_ref();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = start + i * stride;
        let x = decode_gltf_component_f32(bytes, off, acc.component_type, acc.normalized)?;
        let y = decode_gltf_component_f32(
            bytes,
            off + comp_size,
            acc.component_type,
            acc.normalized,
        )?;
        let z = decode_gltf_component_f32(
            bytes,
            off + comp_size * 2,
            acc.component_type,
            acc.normalized,
        )?;
        out.push([x, y, z]);
    }
    Ok(out)
}

fn read_vec4_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 4]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "VEC4" {
        return Err("glTF VEC4 accessor must have VEC4 type".to_string());
    }
    let comp_size = gltf_component_byte_size(acc.component_type)?;
    let (bin_data, start, stride, count) =
        accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comp_size * 4)?;
    let bytes = bin_data.as_ref();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = start + i * stride;
        let x = decode_gltf_component_f32(bytes, off, acc.component_type, acc.normalized)?;
        let y = decode_gltf_component_f32(
            bytes,
            off + comp_size,
            acc.component_type,
            acc.normalized,
        )?;
        let z = decode_gltf_component_f32(
            bytes,
            off + comp_size * 2,
            acc.component_type,
            acc.normalized,
        )?;
        let w = decode_gltf_component_f32(
            bytes,
            off + comp_size * 3,
            acc.component_type,
            acc.normalized,
        )?;
        out.push([x, y, z, w]);
    }
    Ok(out)
}

fn read_vec2_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 2]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "VEC2" {
        return Err("glTF TEXCOORD accessor must have VEC2 type".to_string());
    }
    let comp_size = gltf_component_byte_size(acc.component_type)?;
    let (bin_data, start, stride, count) =
        accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comp_size * 2)?;
    let bytes = bin_data.as_ref();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = start + i * stride;
        let u = decode_gltf_component_f32(bytes, off, acc.component_type, acc.normalized)?;
        let v = decode_gltf_component_f32(
            bytes,
            off + comp_size,
            acc.component_type,
            acc.normalized,
        )?;
        out.push([u, v]);
    }
    Ok(out)
}

fn read_color_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 3]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    let comps = match acc.accessor_type.as_str() {
        "VEC3" => 3usize,
        "VEC4" => 4usize,
        _ => return Err("glTF COLOR_0 accessor must have VEC3 or VEC4 type".to_string()),
    };
    match acc.component_type {
        COMPONENT_FLOAT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comps * 4)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                let r = read_f32_le(bytes, off)?.clamp(0.0, 1.0);
                let g = read_f32_le(bytes, off + 4)?.clamp(0.0, 1.0);
                let b = read_f32_le(bytes, off + 8)?.clamp(0.0, 1.0);
                out.push([r, g, b]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_BYTE => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comps)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                let r = f32::from(bytes[off]) / 255.0;
                let g = f32::from(bytes[off + 1]) / 255.0;
                let b = f32::from(bytes[off + 2]) / 255.0;
                out.push([r, g, b]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_SHORT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, comps * 2)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                let r = f32::from(u16::from_le_bytes([bytes[off], bytes[off + 1]])) / 65535.0;
                let g = f32::from(u16::from_le_bytes([bytes[off + 2], bytes[off + 3]])) / 65535.0;
                let b = f32::from(u16::from_le_bytes([bytes[off + 4], bytes[off + 5]])) / 65535.0;
                out.push([r, g, b]);
            }
            Ok(out)
        }
        other => Err(format!("unsupported glTF COLOR_0 componentType: {other}")),
    }
}

fn read_index_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<u32>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "SCALAR" {
        return Err("glTF index accessor must have SCALAR type".to_string());
    }
    match acc.component_type {
        COMPONENT_UNSIGNED_BYTE => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 1)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                out.push(u32::from(bytes[start + i * stride]));
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_SHORT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 2)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                let v = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
                out.push(u32::from(v));
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_INT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 4)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                out.push(read_u32_le(bytes, start + i * stride)?);
            }
            Ok(out)
        }
        other => Err(format!("unsupported glTF index componentType: {other}")),
    }
}

fn read_mat4_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<Mat4>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.component_type != COMPONENT_FLOAT || acc.accessor_type != "MAT4" {
        return Err("glTF MAT4 accessor must use FLOAT componentType".to_string());
    }
    let (bin_data, start, stride, count) =
        accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 64)?;
    let bytes = bin_data.as_ref();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = start + i * stride;
        let mut cols = [0.0f32; 16];
        for (k, slot) in cols.iter_mut().enumerate() {
            *slot = read_f32_le(bytes, off + k * 4)?;
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

fn read_joints_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[u16; 4]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "VEC4" {
        return Err("glTF JOINTS_0 accessor must have VEC4 type".to_string());
    }
    match acc.component_type {
        COMPONENT_UNSIGNED_BYTE => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 4)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                out.push([
                    u16::from(bytes[off]),
                    u16::from(bytes[off + 1]),
                    u16::from(bytes[off + 2]),
                    u16::from(bytes[off + 3]),
                ]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_SHORT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 8)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                out.push([
                    u16::from_le_bytes([bytes[off], bytes[off + 1]]),
                    u16::from_le_bytes([bytes[off + 2], bytes[off + 3]]),
                    u16::from_le_bytes([bytes[off + 4], bytes[off + 5]]),
                    u16::from_le_bytes([bytes[off + 6], bytes[off + 7]]),
                ]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_INT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 16)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                let j0 = u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
                    .min(u32::from(u16::MAX)) as u16;
                let j1 = u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]])
                    .min(u32::from(u16::MAX)) as u16;
                let j2 = u32::from_le_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]])
                    .min(u32::from(u16::MAX)) as u16;
                let j3 = u32::from_le_bytes([bytes[off + 12], bytes[off + 13], bytes[off + 14], bytes[off + 15]])
                    .min(u32::from(u16::MAX)) as u16;
                out.push([j0, j1, j2, j3]);
            }
            Ok(out)
        }
        other => Err(format!("unsupported glTF JOINTS_0 componentType: {other}")),
    }
}

fn read_weights_accessor(
    acc_idx: usize,
    accessors: &[AccessorDef],
    buffer_views: &[BufferViewDef],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 4]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor index {acc_idx} out of bounds"))?;
    if acc.accessor_type != "VEC4" {
        return Err("glTF WEIGHTS_0 accessor must have VEC4 type".to_string());
    }
    match acc.component_type {
        COMPONENT_FLOAT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 16)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                out.push([
                    read_f32_le(bytes, off)?,
                    read_f32_le(bytes, off + 4)?,
                    read_f32_le(bytes, off + 8)?,
                    read_f32_le(bytes, off + 12)?,
                ]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_BYTE => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 4)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                out.push([
                    f32::from(bytes[off]) / 255.0,
                    f32::from(bytes[off + 1]) / 255.0,
                    f32::from(bytes[off + 2]) / 255.0,
                    f32::from(bytes[off + 3]) / 255.0,
                ]);
            }
            Ok(out)
        }
        COMPONENT_UNSIGNED_SHORT => {
            let (bin_data, start, stride, count) =
                accessor_slice_params(acc_idx, accessors, buffer_views, buffers, 8)?;
            let bytes = bin_data.as_ref();
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = start + i * stride;
                out.push([
                    f32::from(u16::from_le_bytes([bytes[off], bytes[off + 1]])) / 65535.0,
                    f32::from(u16::from_le_bytes([bytes[off + 2], bytes[off + 3]])) / 65535.0,
                    f32::from(u16::from_le_bytes([bytes[off + 4], bytes[off + 5]])) / 65535.0,
                    f32::from(u16::from_le_bytes([bytes[off + 6], bytes[off + 7]])) / 65535.0,
                ]);
            }
            Ok(out)
        }
        other => Err(format!("unsupported glTF WEIGHTS_0 componentType: {other}")),
    }
}

pub(crate) fn decode_data_uri(uri: &str) -> Result<Vec<u8>, String> {
    let comma = uri
        .find(',')
        .ok_or_else(|| "invalid glTF data URI: missing comma".to_string())?;
    let meta = &uri[..comma];
    let payload = &uri[comma + 1..];
    if meta.contains(";base64") {
        decode_base64(payload)
    } else {
        Ok(percent_decode(payload).into_bytes())
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut vals: Vec<u8> = Vec::with_capacity(input.len());
    for &b in input.as_bytes() {
        if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
            continue;
        }
        vals.push(b);
    }
    if vals.len() % 4 != 0 {
        return Err("invalid base64 length".to_string());
    }
    let mut out = Vec::with_capacity((vals.len() / 4) * 3);
    for chunk in vals.chunks_exact(4) {
        let a = b64_val(chunk[0])?;
        let b = b64_val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = b64_val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = b64_val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

fn b64_val(b: u8) -> Result<u8, String> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(format!("invalid base64 byte: 0x{b:02x}")),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Debug)]
enum FbxProp {
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    String(String),
    Bytes,
    F32Array(Vec<f32>),
    F64Array(Vec<f64>),
    I32Array(Vec<i32>),
    I64Array(Vec<i64>),
    BoolArray,
}

impl FbxProp {
    fn as_i64(&self) -> Option<i64> {
        match *self {
            FbxProp::I64(v) => Some(v),
            FbxProp::I32(v) => Some(i64::from(v)),
            FbxProp::I16(v) => Some(i64::from(v)),
            FbxProp::F64(v) => Some(v as i64),
            FbxProp::F32(v) => Some(v as i64),
            FbxProp::Bool(v) => Some(i64::from(v)),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match *self {
            FbxProp::F64(v) => Some(v),
            FbxProp::F32(v) => Some(f64::from(v)),
            FbxProp::I64(v) => Some(v as f64),
            FbxProp::I32(v) => Some(f64::from(v)),
            FbxProp::I16(v) => Some(f64::from(v)),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            FbxProp::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn to_f64_vec(&self) -> Option<Vec<f64>> {
        match self {
            FbxProp::F64Array(v) => Some(v.clone()),
            FbxProp::F32Array(v) => Some(v.iter().map(|&x| f64::from(x)).collect()),
            FbxProp::I32Array(v) => Some(v.iter().map(|&x| f64::from(x)).collect()),
            FbxProp::I64Array(v) => Some(v.iter().map(|&x| x as f64).collect()),
            _ => None,
        }
    }

    fn to_i32_vec(&self) -> Option<Vec<i32>> {
        match self {
            FbxProp::I32Array(v) => Some(v.clone()),
            FbxProp::I64Array(v) => Some(v.iter().map(|&x| x as i32).collect()),
            FbxProp::F64Array(v) => Some(v.iter().map(|&x| x as i32).collect()),
            FbxProp::F32Array(v) => Some(v.iter().map(|&x| x as i32).collect()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
struct FbxNode {
    name: String,
    props: Vec<FbxProp>,
    children: Vec<FbxNode>,
}

impl FbxNode {
    fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|c| c.name == name)
    }

    fn extract_f64_array(&self) -> Option<Vec<f64>> {
        for prop in &self.props {
            if let Some(arr) = prop.to_f64_vec() {
                return Some(arr);
            }
        }
        if let Some(a_node) = self.child("a") {
            if let Some(prop) = a_node.props.first() {
                if let Some(arr) = prop.to_f64_vec() {
                    return Some(arr);
                }
            }
            let vals: Vec<f64> = a_node.props.iter().filter_map(FbxProp::as_f64).collect();
            if !vals.is_empty() {
                return Some(vals);
            }
        }
        let vals: Vec<f64> = self.props.iter().filter_map(FbxProp::as_f64).collect();
        if !vals.is_empty() {
            Some(vals)
        } else {
            None
        }
    }

    fn extract_i32_array(&self) -> Option<Vec<i32>> {
        for prop in &self.props {
            if let Some(arr) = prop.to_i32_vec() {
                return Some(arr);
            }
        }
        if let Some(a_node) = self.child("a") {
            if let Some(prop) = a_node.props.first() {
                if let Some(arr) = prop.to_i32_vec() {
                    return Some(arr);
                }
            }
            let vals: Vec<i32> = a_node
                .props
                .iter()
                .filter_map(FbxProp::as_i64)
                .map(|v| v as i32)
                .collect();
            if !vals.is_empty() {
                return Some(vals);
            }
        }
        let vals: Vec<i32> = self
            .props
            .iter()
            .filter_map(FbxProp::as_i64)
            .map(|v| v as i32)
            .collect();
        if !vals.is_empty() {
            Some(vals)
        } else {
            None
        }
    }
}

fn parse_fbx_binary(bytes: &[u8]) -> Result<Vec<FbxNode>, String> {
    if bytes.len() < 27 {
        return Err("FBX binary too short for header".to_string());
    }
    let version = read_u32_le(bytes, 23)?;
    let is_64 = version >= 7500;
    let mut cursor = 27usize;
    let mut roots = Vec::new();
    while cursor < bytes.len() {
        let Some(node) = parse_fbx_binary_node(bytes, &mut cursor, is_64, 0)? else {
            break;
        };
        roots.push(node);
    }
    Ok(roots)
}

fn parse_fbx_binary_node(
    bytes: &[u8],
    cursor: &mut usize,
    is_64: bool,
    depth: usize,
) -> Result<Option<FbxNode>, String> {
    if depth > 128 {
        return Err("FBX binary nesting depth exceeded".to_string());
    }
    let header_len = if is_64 { 25 } else { 13 };
    if *cursor + header_len > bytes.len() {
        return Ok(None);
    }
    let (end_offset, num_properties, property_list_len) = if is_64 {
        let eo = read_u64_le(bytes, *cursor)? as usize;
        let np = read_u64_le(bytes, *cursor + 8)? as usize;
        let pl = read_u64_le(bytes, *cursor + 16)? as usize;
        *cursor += 24;
        (eo, np, pl)
    } else {
        let eo = read_u32_le(bytes, *cursor)? as usize;
        let np = read_u32_le(bytes, *cursor + 4)? as usize;
        let pl = read_u32_le(bytes, *cursor + 8)? as usize;
        *cursor += 12;
        (eo, np, pl)
    };
    let name_len = bytes[*cursor] as usize;
    *cursor += 1;

    if end_offset == 0 && num_properties == 0 && property_list_len == 0 && name_len == 0 {
        return Ok(None);
    }
    if end_offset > bytes.len() || end_offset < *cursor {
        return Err("FBX binary node end_offset out of bounds".to_string());
    }
    let name_end = cursor
        .checked_add(name_len)
        .ok_or_else(|| "FBX node name length overflow".to_string())?;
    if name_end > end_offset {
        return Err("FBX node name exceeds end_offset".to_string());
    }
    let name = std::str::from_utf8(&bytes[*cursor..name_end])
        .map_err(|_| "FBX node name is not valid UTF-8".to_string())?
        .to_string();
    *cursor = name_end;

    let prop_end = cursor
        .checked_add(property_list_len)
        .ok_or_else(|| "FBX property list length overflow".to_string())?;
    if prop_end > end_offset {
        return Err("FBX property list exceeds node end_offset".to_string());
    }

    let mut props = Vec::with_capacity(num_properties.min(64));
    for _ in 0..num_properties {
        props.push(parse_fbx_binary_prop(bytes, cursor, prop_end)?);
    }
    *cursor = prop_end;

    let mut children = Vec::new();
    while *cursor < end_offset {
        let Some(child) = parse_fbx_binary_node(bytes, cursor, is_64, depth + 1)? else {
            break;
        };
        children.push(child);
    }
    *cursor = end_offset;

    Ok(Some(FbxNode {
        name,
        props,
        children,
    }))
}

fn parse_fbx_binary_prop(
    bytes: &[u8],
    cursor: &mut usize,
    limit: usize,
) -> Result<FbxProp, String> {
    if *cursor >= limit {
        return Err("FBX property truncated".to_string());
    }
    let tag = bytes[*cursor];
    *cursor += 1;
    match tag {
        b'C' => {
            if *cursor + 1 > limit {
                return Err("FBX bool property truncated".to_string());
            }
            let v = (bytes[*cursor] & 1) != 0;
            *cursor += 1;
            Ok(FbxProp::Bool(v))
        }
        b'Y' => {
            if *cursor + 2 > limit {
                return Err("FBX i16 property truncated".to_string());
            }
            let v = i16::from_le_bytes([bytes[*cursor], bytes[*cursor + 1]]);
            *cursor += 2;
            Ok(FbxProp::I16(v))
        }
        b'I' => {
            if *cursor + 4 > limit {
                return Err("FBX i32 property truncated".to_string());
            }
            let v = read_u32_le(bytes, *cursor)? as i32;
            *cursor += 4;
            Ok(FbxProp::I32(v))
        }
        b'L' => {
            if *cursor + 8 > limit {
                return Err("FBX i64 property truncated".to_string());
            }
            let v = read_u64_le(bytes, *cursor)? as i64;
            *cursor += 8;
            Ok(FbxProp::I64(v))
        }
        b'F' => {
            if *cursor + 4 > limit {
                return Err("FBX f32 property truncated".to_string());
            }
            let v = read_f32_le(bytes, *cursor)?;
            *cursor += 4;
            Ok(FbxProp::F32(v))
        }
        b'D' => {
            if *cursor + 8 > limit {
                return Err("FBX f64 property truncated".to_string());
            }
            let v = f64::from_bits(read_u64_le(bytes, *cursor)?);
            *cursor += 8;
            Ok(FbxProp::F64(v))
        }
        b'S' => {
            if *cursor + 4 > limit {
                return Err("FBX string length truncated".to_string());
            }
            let len = read_u32_le(bytes, *cursor)? as usize;
            *cursor += 4;
            let end = cursor
                .checked_add(len)
                .ok_or_else(|| "FBX string length overflow".to_string())?;
            if end > limit {
                return Err("FBX string payload truncated".to_string());
            }
            let s = String::from_utf8_lossy(&bytes[*cursor..end]).into_owned();
            *cursor = end;
            Ok(FbxProp::String(s))
        }
        b'R' => {
            if *cursor + 4 > limit {
                return Err("FBX raw length truncated".to_string());
            }
            let len = read_u32_le(bytes, *cursor)? as usize;
            *cursor += 4;
            let end = cursor
                .checked_add(len)
                .ok_or_else(|| "FBX raw length overflow".to_string())?;
            if end > limit {
                return Err("FBX raw payload truncated".to_string());
            }
            *cursor = end;
            Ok(FbxProp::Bytes)
        }
        b'f' | b'd' | b'l' | b'i' | b'b' | b'c' => {
            if *cursor + 12 > limit {
                return Err("FBX array header truncated".to_string());
            }
            let array_len = read_u32_le(bytes, *cursor)? as usize;
            let encoding = read_u32_le(bytes, *cursor + 4)?;
            let compressed_len = read_u32_le(bytes, *cursor + 8)? as usize;
            *cursor += 12;
            let end = cursor
                .checked_add(compressed_len)
                .ok_or_else(|| "FBX array payload length overflow".to_string())?;
            if end > limit {
                return Err("FBX array payload truncated".to_string());
            }
            let raw_slice = &bytes[*cursor..end];
            *cursor = end;

            let elem_size = match tag {
                b'b' | b'c' => 1usize,
                b'f' | b'i' => 4usize,
                b'd' | b'l' => 8usize,
                _ => unreachable!(),
            };
            crate::import_guard::checked_alloc_count(
                array_len,
                elem_size,
                crate::import_guard::MAX_DECOMPRESSED_BYTES as usize,
                "FBX array",
            )?;
            let expected_bytes = array_len
                .checked_mul(elem_size)
                .ok_or_else(|| "FBX array byte size overflow".to_string())?;

            let decoded: Vec<u8> = match encoding {
                0 => raw_slice.to_vec(),
                1 => crate::import_guard::read_bounded_zlib(
                    raw_slice,
                    crate::import_guard::MAX_DECOMPRESSED_BYTES,
                )
                .map_err(|e| format!("FBX zlib decompression failed: {e}"))?,
                other => return Err(format!("unsupported FBX array encoding: {other}")),
            };

            if decoded.len() < expected_bytes {
                return Err("FBX decoded array shorter than declared length".to_string());
            }

            match tag {
                b'f' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_f32_le(&decoded, i * 4)?);
                    }
                    Ok(FbxProp::F32Array(out))
                }
                b'd' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(f64::from_bits(read_u64_le(&decoded, i * 8)?));
                    }
                    Ok(FbxProp::F64Array(out))
                }
                b'i' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_u32_le(&decoded, i * 4)? as i32);
                    }
                    Ok(FbxProp::I32Array(out))
                }
                b'l' => {
                    let mut out = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        out.push(read_u64_le(&decoded, i * 8)? as i64);
                    }
                    Ok(FbxProp::I64Array(out))
                }
                b'b' | b'c' => Ok(FbxProp::BoolArray),
                _ => unreachable!(),
            }
        }
        other => Err(format!("unsupported FBX property type byte: 0x{other:02x}")),
    }
}

struct FbxAsciiParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> FbxAsciiParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(&b) = self.bytes.get(self.pos) {
                if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.bytes.get(self.pos) == Some(&b';') {
                while let Some(&b) = self.bytes.get(self.pos) {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn skip_horizontal_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_nodes(&mut self, stop_at_brace: bool, depth: usize) -> Result<Vec<FbxNode>, String> {
        if depth > 128 {
            return Err("ASCII FBX nesting depth exceeded".to_string());
        }
        let mut nodes = Vec::new();
        loop {
            self.skip_ws_and_comments();
            match self.peek() {
                None => break,
                Some(b'}') => {
                    if stop_at_brace {
                        self.pos += 1;
                    }
                    break;
                }
                _ => {}
            }
            let name = self.parse_identifier()?;
            self.skip_horizontal_ws();
            if self.peek() != Some(b':') {
                return Err(format!("ASCII FBX expected ':' after '{name}'"));
            }
            self.pos += 1;

            if name == "a" {
                let arr = self.parse_ascii_number_array()?;
                nodes.push(FbxNode {
                    name,
                    props: vec![FbxProp::F64Array(arr)],
                    children: Vec::new(),
                });
                continue;
            }

            let mut props = Vec::new();
            let mut children = Vec::new();
            loop {
                self.skip_horizontal_ws();
                match self.peek() {
                    None | Some(b'\n') | Some(b'\r') | Some(b';') | Some(b'}') => break,
                    Some(b'{') => {
                        self.pos += 1;
                        children = self.parse_nodes(true, depth + 1)?;
                        break;
                    }
                    Some(b',') => {
                        self.pos += 1;
                        self.skip_ws_and_comments();
                    }
                    Some(b'"') => {
                        props.push(FbxProp::String(self.parse_string()?));
                    }
                    Some(b'*') => {
                        self.pos += 1;
                        let _ = self.parse_token_until_delim();
                    }
                    Some(_) => {
                        let tok = self.parse_token_until_delim();
                        if !tok.is_empty() {
                            if let Ok(iv) = tok.parse::<i64>() {
                                props.push(FbxProp::I64(iv));
                            } else if let Ok(fv) = tok.parse::<f64>() {
                                props.push(FbxProp::F64(fv));
                            } else {
                                props.push(FbxProp::String(tok));
                            }
                        }
                    }
                }
            }

            nodes.push(FbxNode {
                name,
                props,
                children,
            });
        }
        Ok(nodes)
    }

    fn parse_identifier(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("ASCII FBX expected identifier at byte {}", self.pos));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                let s = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
                self.pos += 1;
                return Ok(s);
            }
            self.pos += 1;
        }
        Err("ASCII FBX unterminated string".to_string())
    }

    fn parse_token_until_delim(&mut self) -> String {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b',' | b'{' | b'}' | b'\n' | b'\r' | b';' | b' ' | b'\t') {
                break;
            }
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned()
    }

    fn parse_ascii_number_array(&mut self) -> Result<Vec<f64>, String> {
        let mut out = Vec::new();
        loop {
            self.skip_ws_and_comments();
            match self.peek() {
                None | Some(b'}') => break,
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b) if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.') => {
                    let tok = self.parse_token_until_delim();
                    let v = tok
                        .parse::<f64>()
                        .map_err(|_| format!("ASCII FBX invalid array number '{tok}'"))?;
                    out.push(v);
                }
                _ => break,
            }
        }
        Ok(out)
    }
}

fn parse_fbx_ascii(src: &str) -> Result<Vec<FbxNode>, String> {
    let mut parser = FbxAsciiParser::new(src);
    parser.parse_nodes(false, 0)
}

#[derive(Clone, Debug)]
struct FbxGeometry {
    id: i64,
    positions: Vec<[f32; 3]>,
    polygon_vertex_indices: Vec<i32>,
    normals: Option<FbxLayerVec3>,
    uvs: Option<FbxLayerVec2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FbxMappingMode {
    ByControlPoint,
    ByPolygonVertex,
    ByPolygon,
    AllSame,
}

impl FbxMappingMode {
    fn from_str(s: &str) -> Self {
        match s {
            "ByVertice" | "ByVertex" | "ByControlPoint" => Self::ByControlPoint,
            "ByPolygon" => Self::ByPolygon,
            "AllSame" => Self::AllSame,
            _ => Self::ByPolygonVertex,
        }
    }
}

#[derive(Clone, Debug)]
struct FbxLayerVec3 {
    mapping: FbxMappingMode,
    values: Vec<[f32; 3]>,
    indices: Option<Vec<i32>>,
}

#[derive(Clone, Debug)]
struct FbxLayerVec2 {
    mapping: FbxMappingMode,
    values: Vec<[f32; 2]>,
    indices: Option<Vec<i32>>,
}

#[derive(Clone, Debug)]
struct FbxModel {
    id: i64,
    lcl_translation: Vec3,
    lcl_rotation_deg: Vec3,
    lcl_scaling: Vec3,
    pre_rotation_deg: Vec3,
    post_rotation_deg: Vec3,
    rotation_order: i32,
    geom_translation: Vec3,
    geom_rotation_deg: Vec3,
    geom_scaling: Vec3,
}

impl FbxModel {
    fn new(id: i64) -> Self {
        Self {
            id,
            lcl_translation: Vec3::ZERO,
            lcl_rotation_deg: Vec3::ZERO,
            lcl_scaling: Vec3::ONE,
            pre_rotation_deg: Vec3::ZERO,
            post_rotation_deg: Vec3::ZERO,
            rotation_order: 0,
            geom_translation: Vec3::ZERO,
            geom_rotation_deg: Vec3::ZERO,
            geom_scaling: Vec3::ONE,
        }
    }

    fn local_matrix(&self) -> Mat4 {
        let t = Mat4::from_translation(self.lcl_translation);
        let pre_r = fbx_euler_matrix(self.pre_rotation_deg, 0);
        let lcl_r = fbx_euler_matrix(self.lcl_rotation_deg, self.rotation_order);
        let post_r_inv = fbx_euler_matrix(self.post_rotation_deg, 0).inverse();
        let s = Mat4::from_scale(self.lcl_scaling);
        t * pre_r * lcl_r * post_r_inv * s
    }

    fn geometric_matrix(&self) -> Mat4 {
        let t = Mat4::from_translation(self.geom_translation);
        let r = fbx_euler_matrix(self.geom_rotation_deg, 0);
        let s = Mat4::from_scale(self.geom_scaling);
        t * r * s
    }
}

fn fbx_euler_matrix(deg: Vec3, order: i32) -> Mat4 {
    let rx = Mat4::from_rotation_x(deg.x.to_radians());
    let ry = Mat4::from_rotation_y(deg.y.to_radians());
    let rz = Mat4::from_rotation_z(deg.z.to_radians());
    match order {
        1 => ry * rz * rx,
        2 => rx * rz * ry,
        3 => rz * rx * ry,
        4 => ry * rx * rz,
        5 => rx * ry * rz,
        _ => rz * ry * rx,
    }
}

fn fbx_axis_unit(axis: i64, sign: i64) -> Vec3 {
    let s = if sign < 0 { -1.0 } else { 1.0 };
    match axis {
        0 => Vec3::new(s, 0.0, 0.0),
        1 => Vec3::new(0.0, s, 0.0),
        2 => Vec3::new(0.0, 0.0, s),
        _ => Vec3::new(0.0, s, 0.0),
    }
}

fn parse_fbx_up_axis_matrix(nodes: &[FbxNode]) -> Mat4 {
    let mut up_axis = 1i64;
    let mut up_sign = 1i64;
    let mut front_axis = 2i64;
    let mut front_sign = 1i64;
    let mut coord_axis = 0i64;
    let mut coord_sign = 1i64;
    let mut has_front_or_coord = false;
    let mut unit_scale = 1.0f32;
    if let Some(gs) = nodes.iter().find(|n| n.name == "GlobalSettings") {
        if let Some(p70) = gs.child("Properties70") {
            for p in &p70.children {
                if p.name != "P" || p.props.len() < 5 {
                    continue;
                }
                match p.props[0].as_str() {
                    Some("UpAxis") => {
                        if let Some(v) = p.props[4].as_i64() {
                            up_axis = v;
                        }
                    }
                    Some("UpAxisSign") => {
                        if let Some(v) = p.props[4].as_i64() {
                            up_sign = v;
                        }
                    }
                    Some("FrontAxis") => {
                        if let Some(v) = p.props[4].as_i64() {
                            front_axis = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("FrontAxisSign") => {
                        if let Some(v) = p.props[4].as_i64() {
                            front_sign = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("CoordAxis") => {
                        if let Some(v) = p.props[4].as_i64() {
                            coord_axis = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("CoordAxisSign") => {
                        if let Some(v) = p.props[4].as_i64() {
                            coord_sign = v;
                            has_front_or_coord = true;
                        }
                    }
                    Some("UnitScaleFactor") => {
                        if let Some(v) = p.props[4].as_f64() {
                            let s = (v as f32) * 0.01;
                            if s.is_finite() && s > 0.0 {
                                unit_scale = s;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let axis_mat = if has_front_or_coord
        && up_axis != front_axis
        && up_axis != coord_axis
        && front_axis != coord_axis
        && (0..=2).contains(&up_axis)
        && (0..=2).contains(&front_axis)
        && (0..=2).contains(&coord_axis)
    {
        let right = fbx_axis_unit(coord_axis, coord_sign);
        let up = fbx_axis_unit(up_axis, up_sign);
        let front = fbx_axis_unit(front_axis, front_sign);
        let rot3 = Mat3::from_cols(
            Vec3::new(right.x, up.x, front.x),
            Vec3::new(right.y, up.y, front.y),
            Vec3::new(right.z, up.z, front.z),
        );
        Mat4::from_mat3(rot3)
    } else {
        match up_axis {
            2 => {
                if up_sign >= 0 {
                    Mat4::from_rotation_x(-FRAC_PI_2)
                } else {
                    Mat4::from_rotation_x(FRAC_PI_2)
                }
            }
            0 => {
                if up_sign >= 0 {
                    Mat4::from_rotation_z(FRAC_PI_2)
                } else {
                    Mat4::from_rotation_z(-FRAC_PI_2)
                }
            }
            _ => Mat4::IDENTITY,
        }
    };
    axis_mat * Mat4::from_scale(Vec3::splat(unit_scale))
}

fn parse_fbx_geometry_node(node: &FbxNode, fallback_id: i64) -> Option<FbxGeometry> {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let verts_flat = node.child("Vertices")?.extract_f64_array()?;
    let poly_indices = node.child("PolygonVertexIndex")?.extract_i32_array()?;
    if verts_flat.len() < 9 || poly_indices.len() < 3 {
        return None;
    }
    let mut positions = Vec::with_capacity(verts_flat.len() / 3);
    for tri in verts_flat.chunks_exact(3) {
        positions.push([tri[0] as f32, tri[1] as f32, tri[2] as f32]);
    }

    let normals = node.child("LayerElementNormal").and_then(|ln| {
        let mapping = ln
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygonVertex");
        let reference = ln
            .child("ReferenceInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("Direct");
        let raw = ln.child("Normals")?.extract_f64_array()?;
        let values: Vec<[f32; 3]> = raw
            .chunks_exact(3)
            .map(|c| normalize3([c[0] as f32, c[1] as f32, c[2] as f32]))
            .collect();
        if values.is_empty() {
            return None;
        }
        let indices = if reference == "IndexToDirect" {
            ln.child("NormalsIndex").and_then(FbxNode::extract_i32_array)
        } else {
            None
        };
        Some(FbxLayerVec3 {
            mapping: FbxMappingMode::from_str(mapping),
            values,
            indices,
        })
    });

    let uvs = node.child("LayerElementUV").and_then(|lu| {
        let mapping = lu
            .child("MappingInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("ByPolygonVertex");
        let reference = lu
            .child("ReferenceInformationType")
            .and_then(|n| n.props.first())
            .and_then(FbxProp::as_str)
            .unwrap_or("Direct");
        let raw = lu.child("UV")?.extract_f64_array()?;
        let values: Vec<[f32; 2]> = raw
            .chunks_exact(2)
            .map(|c| [c[0] as f32, 1.0 - (c[1] as f32)])
            .collect();
        if values.is_empty() {
            return None;
        }
        let indices = if reference == "IndexToDirect" {
            lu.child("UVIndex").and_then(FbxNode::extract_i32_array)
        } else {
            None
        };
        Some(FbxLayerVec2 {
            mapping: FbxMappingMode::from_str(mapping),
            values,
            indices,
        })
    });

    Some(FbxGeometry {
        id,
        positions,
        polygon_vertex_indices: poly_indices,
        normals,
        uvs,
    })
}

fn parse_fbx_model_node(node: &FbxNode, fallback_id: i64) -> FbxModel {
    let id = node
        .props
        .first()
        .and_then(FbxProp::as_i64)
        .unwrap_or(fallback_id);
    let mut model = FbxModel::new(id);
    if let Some(p70) = node.child("Properties70") {
        for p in &p70.children {
            if p.name != "P" || p.props.len() < 5 {
                continue;
            }
            let Some(prop_name) = p.props[0].as_str() else {
                continue;
            };
            if prop_name == "RotationOrder" {
                if let Some(ord) = p.props[4].as_i64() {
                    model.rotation_order = ord as i32;
                }
                continue;
            }
            if p.props.len() < 7 {
                continue;
            }
            let (Some(x), Some(y), Some(z)) = (
                p.props[4].as_f64(),
                p.props[5].as_f64(),
                p.props[6].as_f64(),
            ) else {
                continue;
            };
            let v = Vec3::new(x as f32, y as f32, z as f32);
            match prop_name {
                "Lcl Translation" => model.lcl_translation = v,
                "Lcl Rotation" => model.lcl_rotation_deg = v,
                "Lcl Scaling" => model.lcl_scaling = v,
                "PreRotation" => model.pre_rotation_deg = v,
                "PostRotation" => model.post_rotation_deg = v,
                "GeometricTranslation" => model.geom_translation = v,
                "GeometricRotation" => model.geom_rotation_deg = v,
                "GeometricScaling" => model.geom_scaling = v,
                _ => {}
            }
        }
    }
    model
}

fn compute_fbx_model_world(
    model_id: i64,
    models: &HashMap<i64, FbxModel>,
    model_parents: &HashMap<i64, i64>,
    axis_mat: Mat4,
) -> Mat4 {
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    let mut curr = Some(model_id);
    while let Some(id) = curr {
        if !visited.insert(id) {
            break;
        }
        if let Some(m) = models.get(&id) {
            chain.push(m);
        }
        curr = model_parents.get(&id).copied();
    }
    let mut world = axis_mat;
    for m in chain.iter().rev() {
        world *= m.local_matrix();
    }
    if let Some(leaf) = models.get(&model_id) {
        world *= leaf.geometric_matrix();
    }
    world
}

fn build_mesh_from_fbx_nodes(nodes: &[FbxNode]) -> Result<ImportedMesh, String> {
    let axis_mat = parse_fbx_up_axis_matrix(nodes);

    let mut geometries: Vec<FbxGeometry> = Vec::new();
    let mut geom_ids: HashSet<i64> = HashSet::new();
    let mut models: HashMap<i64, FbxModel> = HashMap::new();

    if let Some(objects) = nodes.iter().find(|n| n.name == "Objects") {
        let mut synthetic_id = -1i64;
        for child in &objects.children {
            match child.name.as_str() {
                "Geometry" => {
                    if let Some(g) = parse_fbx_geometry_node(child, synthetic_id) {
                        geom_ids.insert(g.id);
                        geometries.push(g);
                    }
                    synthetic_id -= 1;
                }
                "Model" => {
                    let m = parse_fbx_model_node(child, synthetic_id);
                    models.insert(m.id, m);
                    synthetic_id -= 1;
                }
                _ => {}
            }
        }
    }

    if geometries.is_empty() {
        let mut synthetic_id = -1i64;
        for node in nodes {
            if node.name == "Geometry" {
                if let Some(g) = parse_fbx_geometry_node(node, synthetic_id) {
                    geom_ids.insert(g.id);
                    geometries.push(g);
                }
                synthetic_id -= 1;
            }
        }
    }

    if geometries.is_empty() {
        return Err("FBX contains no Geometry nodes".to_string());
    }

    let mut geom_to_models: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut model_parents: HashMap<i64, i64> = HashMap::new();

    if let Some(conns) = nodes.iter().find(|n| n.name == "Connections") {
        for c in &conns.children {
            if c.name != "C" && c.name != "Connect" {
                continue;
            }
            if c.props.len() < 3 {
                continue;
            }
            let conn_type = c.props[0].as_str().unwrap_or("");
            if conn_type != "OO" {
                continue;
            }
            let (Some(child_id), Some(parent_id)) = (c.props[1].as_i64(), c.props[2].as_i64())
            else {
                continue;
            };
            if geom_ids.contains(&child_id) && models.contains_key(&parent_id) {
                geom_to_models.entry(child_id).or_default().push(parent_id);
            } else if models.contains_key(&child_id) && models.contains_key(&parent_id) {
                model_parents.insert(child_id, parent_id);
            }
        }
    }

    let mut builder = MeshBuilder::new();
    for geom in &geometries {
        let linked = geom_to_models.get(&geom.id);
        let transforms: Vec<Mat4> = match linked {
            Some(model_ids) if !model_ids.is_empty() => model_ids
                .iter()
                .map(|&mid| compute_fbx_model_world(mid, &models, &model_parents, axis_mat))
                .collect(),
            _ => vec![axis_mat],
        };

        let (prim_pos, prim_norms, prim_uvs, prim_indices) = triangulate_fbx_geometry(geom)?;
        for world in transforms {
            builder.append_transformed(
                &prim_pos,
                prim_norms.as_deref(),
                &prim_uvs,
                &prim_indices,
                world,
            )?;
        }
    }

    builder.finish("FBX contains no triangle geometry")
}

#[allow(clippy::type_complexity)]
fn triangulate_fbx_geometry(
    geom: &FbxGeometry,
) -> Result<(Vec<[f32; 3]>, Option<Vec<[f32; 3]>>, Vec<[f32; 2]>, Vec<u32>), String> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let has_normals = geom.normals.is_some();
    let mut poly: Vec<(usize, usize)> = Vec::new();
    let mut poly_idx = 0usize;

    for (pv_idx, &raw) in geom.polygon_vertex_indices.iter().enumerate() {
        let end_of_poly = raw < 0;
        let v_idx = if end_of_poly {
            (!raw) as usize
        } else {
            raw as usize
        };
        if v_idx >= geom.positions.len() {
            return Err("FBX PolygonVertexIndex out of bounds".to_string());
        }
        poly.push((v_idx, pv_idx));

        if end_of_poly {
            if poly.len() >= 3 {
                let mut poly_out_indices = Vec::with_capacity(poly.len());
                for &(vi, pvi) in &poly {
                    let out_idx = u32::try_from(positions.len())
                        .map_err(|_| "FBX geometry exceeds u32 vertex limit".to_string())?;
                    positions.push(geom.positions[vi]);
                    if let Some(layer_n) = &geom.normals {
                        normals.push(sample_fbx_vec3(layer_n, vi, pvi, poly_idx));
                    }
                    if let Some(layer_uv) = &geom.uvs {
                        uvs.push(sample_fbx_vec2(layer_uv, vi, pvi, poly_idx));
                    } else {
                        uvs.push([0.0, 0.0]);
                    }
                    poly_out_indices.push(out_idx);
                }
                for k in 1..(poly_out_indices.len() - 1) {
                    indices.push(poly_out_indices[0]);
                    indices.push(poly_out_indices[k]);
                    indices.push(poly_out_indices[k + 1]);
                }
            }
            poly.clear();
            poly_idx += 1;
        }
    }

    let opt_normals = if has_normals { Some(normals) } else { None };
    Ok((positions, opt_normals, uvs, indices))
}

fn sample_fbx_vec3(
    layer: &FbxLayerVec3,
    v_idx: usize,
    pv_idx: usize,
    poly_idx: usize,
) -> [f32; 3] {
    let lookup = match layer.mapping {
        FbxMappingMode::ByControlPoint => v_idx,
        FbxMappingMode::ByPolygonVertex => pv_idx,
        FbxMappingMode::ByPolygon => poly_idx,
        FbxMappingMode::AllSame => 0,
    };
    let direct_idx = if let Some(idx_arr) = &layer.indices {
        idx_arr.get(lookup).copied().unwrap_or(0).max(0) as usize
    } else {
        lookup
    };
    layer
        .values
        .get(direct_idx)
        .copied()
        .unwrap_or([0.0, 1.0, 0.0])
}

fn sample_fbx_vec2(
    layer: &FbxLayerVec2,
    v_idx: usize,
    pv_idx: usize,
    poly_idx: usize,
) -> [f32; 2] {
    let lookup = match layer.mapping {
        FbxMappingMode::ByControlPoint => v_idx,
        FbxMappingMode::ByPolygonVertex => pv_idx,
        FbxMappingMode::ByPolygon => poly_idx,
        FbxMappingMode::AllSame => 0,
    };
    let direct_idx = if let Some(idx_arr) = &layer.indices {
        idx_arr.get(lookup).copied().unwrap_or(0).max(0) as usize
    } else {
        lookup
    };
    layer.values.get(direct_idx).copied().unwrap_or([0.0, 0.0])
}

fn parse_f32_token(token: Option<&str>, line_no: usize, label: &str) -> Result<f32, String> {
    let raw = token.ok_or_else(|| format!("line {line_no}: missing {label}"))?;
    let val = raw
        .parse::<f32>()
        .map_err(|_| format!("line {line_no}: invalid float for {label}: '{raw}'"))?;
    if !val.is_finite() {
        return Err(format!("line {line_no}: non-finite float for {label}"));
    }
    Ok(val)
}

fn parse_obj_face_vertex(
    token: &str,
    line_no: usize,
) -> Result<(Option<isize>, Option<isize>, Option<isize>), String> {
    let mut segs = token.split('/');
    let v = match segs.next() {
        Some("") | None => None,
        Some(s) => Some(
            s.parse::<isize>()
                .map_err(|_| format!("line {line_no}: invalid face position index '{s}'"))?,
        ),
    };
    let vt = match segs.next() {
        Some("") | None => None,
        Some(s) => Some(
            s.parse::<isize>()
                .map_err(|_| format!("line {line_no}: invalid face uv index '{s}'"))?,
        ),
    };
    let vn = match segs.next() {
        Some("") | None => None,
        Some(s) => Some(
            s.parse::<isize>()
                .map_err(|_| format!("line {line_no}: invalid face normal index '{s}'"))?,
        ),
    };
    if segs.next().is_some() {
        return Err(format!("line {line_no}: malformed face vertex '{token}'"));
    }
    Ok((v, vt, vn))
}

fn resolve_obj_index(
    raw: isize,
    len: usize,
    line_no: usize,
    kind: &str,
) -> Result<usize, String> {
    let resolved = if raw > 0 {
        (raw - 1) as isize
    } else if raw < 0 {
        (len as isize) + raw
    } else {
        return Err(format!("line {line_no}: zero {kind} index is invalid"));
    };
    if resolved < 0 || (resolved as usize) >= len {
        return Err(format!(
            "line {line_no}: {kind} index {raw} out of range (len {len})"
        ));
    }
    Ok(resolved as usize)
}

pub(crate) fn compute_bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    if positions.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    let mut min_b = [f32::INFINITY; 3];
    let mut max_b = [f32::NEG_INFINITY; 3];
    for p in positions {
        for axis in 0..3 {
            if p[axis] < min_b[axis] {
                min_b[axis] = p[axis];
            }
            if p[axis] > max_b[axis] {
                max_b[axis] = p[axis];
            }
        }
    }
    (min_b, max_b)
}

pub(crate) fn compute_smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut accum = vec![[0.0f32; 3]; positions.len()];
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let face_n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for idx in [i0, i1, i2] {
            accum[idx][0] += face_n[0];
            accum[idx][1] += face_n[1];
            accum[idx][2] += face_n[2];
        }
    }
    accum.into_iter().map(normalize3).collect()
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| "u32 read offset overflow".to_string())?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| "unexpected EOF reading u32".to_string())?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let end = offset
        .checked_add(8)
        .ok_or_else(|| "u64 read offset overflow".to_string())?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| "unexpected EOF reading u64".to_string())?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32_le(bytes, offset)?))
}

#[derive(Clone, Debug)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(HashMap<String, JsonValue>),
}

impl JsonValue {
    fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(map) => map.get(key),
            _ => None,
        }
    }

    fn get_object(&self, key: &str) -> Option<&JsonValue> {
        match self.get(key) {
            Some(v @ JsonValue::Object(_)) => Some(v),
            _ => None,
        }
    }

    fn get_array(&self, key: &str) -> Option<&[JsonValue]> {
        match self.get(key) {
            Some(JsonValue::Array(arr)) => Some(arr.as_slice()),
            _ => None,
        }
    }

    fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(JsonValue::String(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_f32(&self) -> Option<f32> {
        match self {
            JsonValue::Number(n) if n.is_finite() => Some(*n as f32),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            JsonValue::Number(n) if *n >= 0.0 && *n <= (usize::MAX as f64) => Some(*n as usize),
            _ => None,
        }
    }

    fn get_u32(&self, key: &str) -> Option<u32> {
        match self.get(key) {
            Some(JsonValue::Number(n)) if *n >= 0.0 && *n <= (u32::MAX as f64) => Some(*n as u32),
            _ => None,
        }
    }

    fn get_usize(&self, key: &str) -> Option<usize> {
        self.get(key).and_then(JsonValue::as_usize)
    }

    fn get_f32(&self, key: &str) -> Option<f32> {
        self.get(key).and_then(JsonValue::as_f32)
    }

    fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(JsonValue::Bool(b)) => Some(*b),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        let b = self
            .peek()
            .ok_or_else(|| "unexpected end of JSON".to_string())?;
        match b {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => self.expect_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_literal(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(format!("unexpected JSON token at byte {}", self.pos)),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        let end = self.pos + lit.len();
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at byte {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1;
        let mut map = HashMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected JSON object key at byte {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at byte {}", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
        Ok(JsonValue::Object(map))
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1;
        let mut arr = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(arr));
        }
        loop {
            let value = self.parse_value()?;
            arr.push(value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
        Ok(JsonValue::Array(arr))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unterminated JSON escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex_slice = self
                            .bytes
                            .get(self.pos..self.pos + 4)
                            .ok_or_else(|| "truncated JSON unicode escape".to_string())?;
                        let hex_str = std::str::from_utf8(hex_slice)
                            .map_err(|_| "invalid unicode escape".to_string())?;
                        let code = u32::from_str_radix(hex_str, 16)
                            .map_err(|_| "invalid hex in unicode escape".to_string())?;
                        self.pos += 4;
                        let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                        out.push(ch);
                    }
                    _ => return Err("invalid JSON escape sequence".to_string()),
                }
            } else {
                let rest = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "invalid UTF-8 in JSON string".to_string())?;
                let ch = rest
                    .chars()
                    .next()
                    .ok_or_else(|| "unterminated JSON string".to_string())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let num_str = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid UTF-8 in JSON number".to_string())?;
        let val = num_str
            .parse::<f64>()
            .map_err(|_| format!("invalid JSON number '{num_str}'"))?;
        Ok(JsonValue::Number(val))
    }
}

fn parse_json(src: &str) -> Result<JsonValue, String> {
    let mut parser = JsonParser::new(src);
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("trailing characters after JSON root".to_string());
    }
    Ok(value)
}


pub fn load_stl_bytes(bytes: &[u8]) -> Result<ImportedMesh, String> {
    if bytes.len() >= 84 {
        let tri_count = read_u32_le(bytes, 80)? as usize;
        if let Some(expected) = tri_count.checked_mul(50).and_then(|n| n.checked_add(84)) {
            if tri_count > 0 && expected == bytes.len() {
                return parse_stl_binary(bytes, tri_count);
            }
        }
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        let trimmed = text.trim_start();
        if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("solid") {
            if let Ok(mesh) = parse_stl_ascii(text) {
                return Ok(mesh);
            }
        }
    }
    if bytes.len() >= 84 {
        let tri_count = read_u32_le(bytes, 80)? as usize;
        if let Some(expected) = tri_count.checked_mul(50).and_then(|n| n.checked_add(84)) {
            if tri_count > 0 && expected <= bytes.len() {
                return parse_stl_binary(bytes, tri_count);
            }
        }
    }
    Err("invalid STL file: neither valid binary STL nor ASCII STL".to_string())
}

fn stl_z_up_to_y_up(v: [f32; 3]) -> [f32; 3] {
    [v[0], v[2], -v[1]]
}

fn parse_stl_binary(bytes: &[u8], tri_count: usize) -> Result<ImportedMesh, String> {
    let vert_count = tri_count
        .checked_mul(3)
        .ok_or_else(|| "STL triangle count overflow".to_string())?;
    let vert_count = crate::import_guard::checked_alloc_count(
        vert_count,
        std::mem::size_of::<[f32; 3]>(),
        crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
        "STL vertices",
    )?;
    let mut positions = Vec::with_capacity(vert_count);
    let mut normals = Vec::with_capacity(vert_count);
    let mut uvs = Vec::with_capacity(vert_count);
    let mut indices = Vec::with_capacity(vert_count);

    for i in 0..tri_count {
        let off = 84 + i * 50;
        let nx = read_f32_le(bytes, off)?;
        let ny = read_f32_le(bytes, off + 4)?;
        let nz = read_f32_le(bytes, off + 8)?;
        let v0 = stl_z_up_to_y_up([
            read_f32_le(bytes, off + 12)?,
            read_f32_le(bytes, off + 16)?,
            read_f32_le(bytes, off + 20)?,
        ]);
        let v1 = stl_z_up_to_y_up([
            read_f32_le(bytes, off + 24)?,
            read_f32_le(bytes, off + 28)?,
            read_f32_le(bytes, off + 32)?,
        ]);
        let v2 = stl_z_up_to_y_up([
            read_f32_le(bytes, off + 36)?,
            read_f32_le(bytes, off + 40)?,
            read_f32_le(bytes, off + 44)?,
        ]);
        let n_len_sq = nx * nx + ny * ny + nz * nz;
        let n = if n_len_sq > 1e-12 && nx.is_finite() && ny.is_finite() && nz.is_finite() {
            normalize3(stl_z_up_to_y_up([nx, ny, nz]))
        } else {
            face_normal(v0, v1, v2)
        };
        let base = u32::try_from(positions.len())
            .map_err(|_| "STL exceeds u32 vertex limit".to_string())?;
        positions.push(v0);
        positions.push(v1);
        positions.push(v2);
        normals.push(n);
        normals.push(n);
        normals.push(n);
        uvs.push([0.0, 0.0]);
        uvs.push([0.0, 0.0]);
        uvs.push([0.0, 0.0]);
        indices.push(base);
        indices.push(base + 1);
        indices.push(base + 2);
    }

    if positions.is_empty() {
        return Err("binary STL contains no triangles".to_string());
    }
    let (bounds_min, bounds_max) = compute_bounds(&positions);
    Ok(ImportedMesh {
        positions,
        normals,
        uvs,
        colors: Vec::new(),
        indices,
        bounds_min,
        bounds_max,
        material: None,
        embedded_textures: Vec::new(),
        ..Default::default()
    })
}

fn parse_stl_ascii(src: &str) -> Result<ImportedMesh, String> {
    let est_verts = (src.len() / 56).clamp(32, crate::import_guard::MAX_VERTICES);
    let mut positions = Vec::with_capacity(est_verts);
    let mut normals = Vec::with_capacity(est_verts);
    let mut uvs = Vec::with_capacity(est_verts);
    let mut indices = Vec::with_capacity(est_verts);

    let mut cur_normal: Option<[f32; 3]> = None;
    let mut cur_verts: Vec<[f32; 3]> = Vec::new();

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        if first.eq_ignore_ascii_case("facet") {
            cur_verts.clear();
            cur_normal = None;
            if let Some(second) = parts.next() {
                if second.eq_ignore_ascii_case("normal") {
                    if let (Ok(nx), Ok(ny), Ok(nz)) = (
                        parse_f32_token(parts.next(), line_idx + 1, "nx"),
                        parse_f32_token(parts.next(), line_idx + 1, "ny"),
                        parse_f32_token(parts.next(), line_idx + 1, "nz"),
                    ) {
                        let len_sq = nx * nx + ny * ny + nz * nz;
                        if len_sq > 1e-12 {
                            cur_normal = Some(normalize3(stl_z_up_to_y_up([nx, ny, nz])));
                        }
                    }
                }
            }
        } else if first.eq_ignore_ascii_case("vertex") {
            let x = parse_f32_token(parts.next(), line_idx + 1, "vertex.x")?;
            let y = parse_f32_token(parts.next(), line_idx + 1, "vertex.y")?;
            let z = parse_f32_token(parts.next(), line_idx + 1, "vertex.z")?;
            cur_verts.push(stl_z_up_to_y_up([x, y, z]));
        } else if first.eq_ignore_ascii_case("endfacet") {
            if cur_verts.len() >= 3 {
                let n = cur_normal
                    .unwrap_or_else(|| face_normal(cur_verts[0], cur_verts[1], cur_verts[2]));
                let base = u32::try_from(positions.len())
                    .map_err(|_| "STL exceeds u32 vertex limit".to_string())?;
                for &v in &cur_verts {
                    positions.push(v);
                    normals.push(n);
                    uvs.push([0.0, 0.0]);
                }
                for k in 1..(cur_verts.len() - 1) {
                    indices.push(base);
                    indices.push(base + k as u32);
                    indices.push(base + (k + 1) as u32);
                }
            }
            cur_verts.clear();
            cur_normal = None;
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("ASCII STL contains no triangles".to_string());
    }
    let (bounds_min, bounds_max) = compute_bounds(&positions);
    Ok(ImportedMesh {
        positions,
        normals,
        uvs,
        colors: Vec::new(),
        indices,
        bounds_min,
        bounds_max,
        material: None,
        embedded_textures: Vec::new(),
        ..Default::default()
    })
}

fn face_normal(v0: [f32; 3], v1: [f32; 3], v2: [f32; 3]) -> [f32; 3] {
    let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
    let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
    normalize3([
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlyFormat {
    Ascii,
    BinaryLe,
    BinaryBe,
}

#[derive(Clone, Copy)]
enum PlyScalarType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl PlyScalarType {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "char" | "int8" => Some(Self::I8),
            "uchar" | "uint8" => Some(Self::U8),
            "short" | "int16" => Some(Self::I16),
            "ushort" | "uint16" => Some(Self::U16),
            "int" | "int32" => Some(Self::I32),
            "uint" | "uint32" => Some(Self::U32),
            "float" | "float32" => Some(Self::F32),
            "double" | "float64" => Some(Self::F64),
            _ => None,
        }
    }

    fn read_bin(self, bytes: &[u8], cursor: &mut usize, le: bool) -> Result<f64, String> {
        match self {
            Self::I8 => {
                let b = *bytes
                    .get(*cursor)
                    .ok_or_else(|| "unexpected EOF in PLY i8".to_string())?;
                *cursor += 1;
                Ok(f64::from(b as i8))
            }
            Self::U8 => {
                let b = *bytes
                    .get(*cursor)
                    .ok_or_else(|| "unexpected EOF in PLY u8".to_string())?;
                *cursor += 1;
                Ok(f64::from(b))
            }
            Self::I16 => {
                let s = bytes
                    .get(*cursor..*cursor + 2)
                    .ok_or_else(|| "unexpected EOF in PLY i16".to_string())?;
                *cursor += 2;
                let v = if le {
                    i16::from_le_bytes([s[0], s[1]])
                } else {
                    i16::from_be_bytes([s[0], s[1]])
                };
                Ok(f64::from(v))
            }
            Self::U16 => {
                let s = bytes
                    .get(*cursor..*cursor + 2)
                    .ok_or_else(|| "unexpected EOF in PLY u16".to_string())?;
                *cursor += 2;
                let v = if le {
                    u16::from_le_bytes([s[0], s[1]])
                } else {
                    u16::from_be_bytes([s[0], s[1]])
                };
                Ok(f64::from(v))
            }
            Self::I32 => {
                let s = bytes
                    .get(*cursor..*cursor + 4)
                    .ok_or_else(|| "unexpected EOF in PLY i32".to_string())?;
                *cursor += 4;
                let v = if le {
                    i32::from_le_bytes([s[0], s[1], s[2], s[3]])
                } else {
                    i32::from_be_bytes([s[0], s[1], s[2], s[3]])
                };
                Ok(f64::from(v))
            }
            Self::U32 => {
                let s = bytes
                    .get(*cursor..*cursor + 4)
                    .ok_or_else(|| "unexpected EOF in PLY u32".to_string())?;
                *cursor += 4;
                let v = if le {
                    u32::from_le_bytes([s[0], s[1], s[2], s[3]])
                } else {
                    u32::from_be_bytes([s[0], s[1], s[2], s[3]])
                };
                Ok(f64::from(v))
            }
            Self::F32 => {
                let s = bytes
                    .get(*cursor..*cursor + 4)
                    .ok_or_else(|| "unexpected EOF in PLY f32".to_string())?;
                *cursor += 4;
                let v = if le {
                    f32::from_le_bytes([s[0], s[1], s[2], s[3]])
                } else {
                    f32::from_be_bytes([s[0], s[1], s[2], s[3]])
                };
                Ok(f64::from(v))
            }
            Self::F64 => {
                let s = bytes
                    .get(*cursor..*cursor + 8)
                    .ok_or_else(|| "unexpected EOF in PLY f64".to_string())?;
                *cursor += 8;
                let v = if le {
                    f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
                } else {
                    f64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
                };
                Ok(v)
            }
        }
    }
}

enum PlyProp {
    Scalar {
        name: String,
        ty: PlyScalarType,
    },
    List {
        name: String,
        count_ty: PlyScalarType,
        item_ty: PlyScalarType,
    },
}

struct PlyElement {
    name: String,
    count: usize,
    props: Vec<PlyProp>,
}

pub fn load_ply_bytes(bytes: &[u8]) -> Result<ImportedMesh, String> {
    let mut header_end = None;
    let mut line_start = 0usize;
    let mut header_lines = Vec::new();
    while line_start < bytes.len() {
        let mut line_end = line_start;
        while line_end < bytes.len() && bytes[line_end] != b'\n' {
            line_end += 1;
        }
        let slice = if line_end > line_start && bytes[line_end - 1] == b'\r' {
            &bytes[line_start..line_end - 1]
        } else {
            &bytes[line_start..line_end]
        };
        let line = std::str::from_utf8(slice)
            .map_err(|_| "PLY header is not valid UTF-8".to_string())?
            .trim();
        let next_start = if line_end < bytes.len() {
            line_end + 1
        } else {
            bytes.len()
        };
        if line == "end_header" {
            header_end = Some(next_start);
            break;
        }
        header_lines.push(line.to_string());
        line_start = next_start;
    }

    let body_offset = header_end.ok_or_else(|| "PLY missing end_header".to_string())?;
    if header_lines.first().map(String::as_str) != Some("ply") {
        return Err("PLY header must start with 'ply'".to_string());
    }

    let mut format = None;
    let mut elements: Vec<PlyElement> = Vec::new();
    for line in header_lines.iter().skip(1) {
        if line.is_empty() || line.starts_with("comment") || line.starts_with("obj_info") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        match tokens.first().copied() {
            Some("format") if tokens.len() >= 2 => {
                format = match tokens[1] {
                    "ascii" => Some(PlyFormat::Ascii),
                    "binary_little_endian" => Some(PlyFormat::BinaryLe),
                    "binary_big_endian" => Some(PlyFormat::BinaryBe),
                    other => return Err(format!("unsupported PLY format: {other}")),
                };
            }
            Some("element") if tokens.len() >= 3 => {
                let count = tokens[2]
                    .parse::<usize>()
                    .map_err(|_| format!("invalid PLY element count '{}'", tokens[2]))?;
                elements.push(PlyElement {
                    name: tokens[1].to_string(),
                    count,
                    props: Vec::new(),
                });
            }
            Some("property") if tokens.len() >= 3 => {
                let elem = elements
                    .last_mut()
                    .ok_or_else(|| "PLY property before element".to_string())?;
                if tokens[1] == "list" && tokens.len() >= 5 {
                    let count_ty = PlyScalarType::from_str(tokens[2])
                        .ok_or_else(|| format!("unsupported PLY list count type '{}'", tokens[2]))?;
                    let item_ty = PlyScalarType::from_str(tokens[3])
                        .ok_or_else(|| format!("unsupported PLY list item type '{}'", tokens[3]))?;
                    elem.props.push(PlyProp::List {
                        name: tokens[4].to_string(),
                        count_ty,
                        item_ty,
                    });
                } else {
                    let ty = PlyScalarType::from_str(tokens[1])
                        .ok_or_else(|| format!("unsupported PLY scalar type '{}'", tokens[1]))?;
                    elem.props.push(PlyProp::Scalar {
                        name: tokens[2].to_string(),
                        ty,
                    });
                }
            }
            _ => {}
        }
    }

    let format = format.ok_or_else(|| "PLY missing format declaration".to_string())?;
    let est_verts: usize = elements
        .iter()
        .filter(|e| e.name == "vertex")
        .try_fold(0usize, |acc, e| acc.checked_add(e.count))
        .ok_or_else(|| "PLY vertex count overflow".to_string())?;
    let est_faces: usize = elements
        .iter()
        .filter(|e| e.name == "face")
        .try_fold(0usize, |acc, e| acc.checked_add(e.count))
        .ok_or_else(|| "PLY face count overflow".to_string())?;
    crate::import_guard::checked_alloc_count(
        est_verts,
        std::mem::size_of::<[f32; 3]>(),
        crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
        "PLY vertices",
    )?;
    let est_indices = est_faces
        .checked_mul(3)
        .ok_or_else(|| "PLY face count overflow".to_string())?;
    crate::import_guard::checked_alloc_count(
        est_indices,
        std::mem::size_of::<u32>(),
        crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
        "PLY indices",
    )?;
    let cap_verts = est_verts.min(bytes.len());
    let cap_indices = est_indices.min(bytes.len());
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(cap_verts);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(cap_verts);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(cap_verts);
    let mut colors: Vec<[f32; 3]> = Vec::with_capacity(cap_verts);
    let mut indices: Vec<u32> = Vec::with_capacity(cap_indices);
    let mut has_normals = false;
    let mut has_colors = false;

    let norm_ply_color = |val: f32, ty: PlyScalarType| -> f32 {
        match ty {
            PlyScalarType::U8 => (val / 255.0).clamp(0.0, 1.0),
            PlyScalarType::U16 => (val / 65535.0).clamp(0.0, 1.0),
            PlyScalarType::F32 | PlyScalarType::F64 => val.clamp(0.0, 1.0),
            _ => {
                if val > 1.0 {
                    (val / 255.0).clamp(0.0, 1.0)
                } else {
                    val.clamp(0.0, 1.0)
                }
            }
        }
    };

    match format {
        PlyFormat::Ascii => {
            let body = std::str::from_utf8(&bytes[body_offset..])
                .map_err(|_| "ASCII PLY body is not valid UTF-8".to_string())?;
            let mut lines = body
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty());

            for elem in &elements {
                let has_explicit_vert_list = elem.name == "face"
                    && elem.props.iter().any(|p| {
                        matches!(
                            p,
                            PlyProp::List { name, .. }
                                if name == "vertex_indices" || name == "vertex_index"
                        )
                    });
                for _ in 0..elem.count {
                    let line = lines
                        .next()
                        .ok_or_else(|| "unexpected EOF in ASCII PLY body".to_string())?;
                    let toks: Vec<&str> = line.split_whitespace().collect();
                    let mut t_idx = 0usize;

                    if elem.name == "vertex" {
                        let mut p = [0.0f32; 3];
                        let mut n = [0.0f32; 3];
                        let mut uv = [0.0f32; 2];
                        let mut col = [1.0f32; 3];
                        let mut got_n = 0u8;
                        let mut got_c = 0u8;
                        for prop in &elem.props {
                            match prop {
                                PlyProp::Scalar { name, ty } => {
                                    let val = toks
                                        .get(t_idx)
                                        .ok_or_else(|| "truncated ASCII PLY vertex".to_string())?
                                        .parse::<f32>()
                                        .map_err(|_| "invalid float in ASCII PLY vertex".to_string())?;
                                    t_idx += 1;
                                    match name.as_str() {
                                        "x" => p[0] = val,
                                        "y" => p[1] = val,
                                        "z" => p[2] = val,
                                        "nx" => {
                                            n[0] = val;
                                            got_n |= 1;
                                        }
                                        "ny" => {
                                            n[1] = val;
                                            got_n |= 2;
                                        }
                                        "nz" => {
                                            n[2] = val;
                                            got_n |= 4;
                                        }
                                        "s" | "u" | "texture_u" => uv[0] = val,
                                        "t" | "v" | "texture_v" => uv[1] = 1.0 - val,
                                        "red" | "r" | "diffuse_red" => {
                                            col[0] = norm_ply_color(val, *ty);
                                            got_c |= 1;
                                        }
                                        "green" | "g" | "diffuse_green" => {
                                            col[1] = norm_ply_color(val, *ty);
                                            got_c |= 2;
                                        }
                                        "blue" | "b" | "diffuse_blue" => {
                                            col[2] = norm_ply_color(val, *ty);
                                            got_c |= 4;
                                        }
                                        _ => {}
                                    }
                                }
                                PlyProp::List { .. } => {
                                    let cnt = toks
                                        .get(t_idx)
                                        .and_then(|s| s.parse::<usize>().ok())
                                        .unwrap_or(0);
                                    t_idx += 1 + cnt;
                                }
                            }
                        }
                        if got_n == 7 {
                            has_normals = true;
                            normals.push(normalize3(n));
                        } else {
                            normals.push([0.0, 1.0, 0.0]);
                        }
                        if got_c == 7 {
                            has_colors = true;
                            colors.push(col);
                        } else {
                            colors.push([1.0, 1.0, 1.0]);
                        }
                        positions.push(p);
                        uvs.push(uv);
                    } else if elem.name == "face" {
                        let mut picked = false;
                        for prop in &elem.props {
                            match prop {
                                PlyProp::Scalar { .. } => {
                                    t_idx += 1;
                                }
                                PlyProp::List { name, .. } => {
                                    let cnt = toks
                                        .get(t_idx)
                                        .ok_or_else(|| "truncated ASCII PLY face".to_string())?
                                        .parse::<usize>()
                                        .map_err(|_| "invalid ASCII PLY face count".to_string())?;
                                    t_idx += 1;
                                    let is_vert_list = if has_explicit_vert_list {
                                        !picked
                                            && (name == "vertex_indices"
                                                || name == "vertex_index")
                                    } else {
                                        !picked
                                    };
                                    if is_vert_list && cnt >= 3 {
                                        crate::import_guard::checked_alloc_count(
                                            cnt,
                                            std::mem::size_of::<u32>(),
                                            crate::import_guard::MAX_INDICES
                                                * std::mem::size_of::<u32>(),
                                            "PLY face polygon",
                                        )?;
                                        let mut poly = Vec::with_capacity(cnt.min(toks.len()));
                                        for k in 0..cnt {
                                            let vi = toks
                                                .get(t_idx + k)
                                                .ok_or_else(|| {
                                                    "truncated ASCII PLY face indices".to_string()
                                                })?
                                                .parse::<u32>()
                                                .map_err(|_| {
                                                    "invalid ASCII PLY face index".to_string()
                                                })?;
                                            poly.push(vi);
                                        }
                                        for k in 1..(poly.len() - 1) {
                                            indices.push(poly[0]);
                                            indices.push(poly[k]);
                                            indices.push(poly[k + 1]);
                                        }
                                        picked = true;
                                    }
                                    t_idx += cnt;
                                }
                            }
                        }
                    }
                }
            }
        }
        PlyFormat::BinaryLe | PlyFormat::BinaryBe => {
            let le = format == PlyFormat::BinaryLe;
            let mut cursor = body_offset;
            for elem in &elements {
                let has_explicit_vert_list = elem.name == "face"
                    && elem.props.iter().any(|p| {
                        matches!(
                            p,
                            PlyProp::List { name, .. }
                                if name == "vertex_indices" || name == "vertex_index"
                        )
                    });
                for _ in 0..elem.count {
                    if elem.name == "vertex" {
                        let mut p = [0.0f32; 3];
                        let mut n = [0.0f32; 3];
                        let mut uv = [0.0f32; 2];
                        let mut col = [1.0f32; 3];
                        let mut got_n = 0u8;
                        let mut got_c = 0u8;
                        for prop in &elem.props {
                            match prop {
                                PlyProp::Scalar { name, ty } => {
                                    let val = ty.read_bin(bytes, &mut cursor, le)? as f32;
                                    match name.as_str() {
                                        "x" => p[0] = val,
                                        "y" => p[1] = val,
                                        "z" => p[2] = val,
                                        "nx" => {
                                            n[0] = val;
                                            got_n |= 1;
                                        }
                                        "ny" => {
                                            n[1] = val;
                                            got_n |= 2;
                                        }
                                        "nz" => {
                                            n[2] = val;
                                            got_n |= 4;
                                        }
                                        "s" | "u" | "texture_u" => uv[0] = val,
                                        "t" | "v" | "texture_v" => uv[1] = 1.0 - val,
                                        "red" | "r" | "diffuse_red" => {
                                            col[0] = norm_ply_color(val, *ty);
                                            got_c |= 1;
                                        }
                                        "green" | "g" | "diffuse_green" => {
                                            col[1] = norm_ply_color(val, *ty);
                                            got_c |= 2;
                                        }
                                        "blue" | "b" | "diffuse_blue" => {
                                            col[2] = norm_ply_color(val, *ty);
                                            got_c |= 4;
                                        }
                                        _ => {}
                                    }
                                }
                                PlyProp::List {
                                    count_ty, item_ty, ..
                                } => {
                                    let cnt = count_ty.read_bin(bytes, &mut cursor, le)? as usize;
                                    for _ in 0..cnt {
                                        let _ = item_ty.read_bin(bytes, &mut cursor, le)?;
                                    }
                                }
                            }
                        }
                        if got_n == 7 {
                            has_normals = true;
                            normals.push(normalize3(n));
                        } else {
                            normals.push([0.0, 1.0, 0.0]);
                        }
                        if got_c == 7 {
                            has_colors = true;
                            colors.push(col);
                        } else {
                            colors.push([1.0, 1.0, 1.0]);
                        }
                        positions.push(p);
                        uvs.push(uv);
                    } else if elem.name == "face" {
                        let mut picked = false;
                        for prop in &elem.props {
                            match prop {
                                PlyProp::Scalar { ty, .. } => {
                                    let _ = ty.read_bin(bytes, &mut cursor, le)?;
                                }
                                PlyProp::List {
                                    name,
                                    count_ty,
                                    item_ty,
                                } => {
                                    let cnt = count_ty.read_bin(bytes, &mut cursor, le)? as usize;
                                    let is_vert_list = if has_explicit_vert_list {
                                        !picked
                                            && (name == "vertex_indices"
                                                || name == "vertex_index")
                                    } else {
                                        !picked
                                    };
                                    if is_vert_list {
                                        crate::import_guard::checked_alloc_count(
                                            cnt,
                                            std::mem::size_of::<u32>(),
                                            crate::import_guard::MAX_INDICES
                                                * std::mem::size_of::<u32>(),
                                            "PLY face polygon",
                                        )?;
                                    }
                                    let mut poly = Vec::with_capacity(if is_vert_list {
                                        cnt.min(bytes.len())
                                    } else {
                                        0
                                    });
                                    for _ in 0..cnt {
                                        let val = item_ty.read_bin(bytes, &mut cursor, le)? as u32;
                                        if is_vert_list {
                                            poly.push(val);
                                        }
                                    }
                                    if is_vert_list && poly.len() >= 3 {
                                        for k in 1..(poly.len() - 1) {
                                            indices.push(poly[0]);
                                            indices.push(poly[k]);
                                            indices.push(poly[k + 1]);
                                        }
                                        picked = true;
                                    }
                                }
                            }
                        }
                    } else {
                        for prop in &elem.props {
                            match prop {
                                PlyProp::Scalar { ty, .. } => {
                                    let _ = ty.read_bin(bytes, &mut cursor, le)?;
                                }
                                PlyProp::List {
                                    count_ty, item_ty, ..
                                } => {
                                    let cnt = count_ty.read_bin(bytes, &mut cursor, le)? as usize;
                                    for _ in 0..cnt {
                                        let _ = item_ty.read_bin(bytes, &mut cursor, le)?;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("PLY contains no geometry".to_string());
    }
    for &idx in &indices {
        if (idx as usize) >= positions.len() {
            return Err("PLY face index out of bounds".to_string());
        }
    }
    if !has_normals {
        normals = compute_smooth_normals(&positions, &indices);
    }
    let (bounds_min, bounds_max) = compute_bounds(&positions);
    Ok(ImportedMesh {
        positions,
        normals,
        uvs,
        colors: if has_colors { colors } else { Vec::new() },
        indices,
        bounds_min,
        bounds_max,
        material: None,
        embedded_textures: Vec::new(),
        ..Default::default()
    })
}

pub fn load_off_str(src: &str) -> Result<ImportedMesh, String> {
    let mut lines = src
        .lines()
        .map(|l| match l.find('#') {
            Some(pos) => &l[..pos],
            None => l,
        })
        .map(str::trim)
        .filter(|l| !l.is_empty());

    let header_line = lines
        .next()
        .ok_or_else(|| "empty OFF file".to_string())?;
    let mut header_toks = header_line.split_whitespace();
    let magic = header_toks.next().unwrap_or("");
    if !magic.ends_with("OFF") {
        return Err(format!("invalid OFF header: '{magic}'"));
    }
    let prefix = &magic[..magic.len() - 3];
    let has_uvs = prefix.contains("ST");
    let has_normals = prefix.contains('N');
    let has_colors = prefix.contains('C');
    let normals_before_colors = match (prefix.find('N'), prefix.find('C')) {
        (Some(ni), Some(ci)) => ni < ci,
        _ => false,
    };

    let counts_tokens: Vec<&str> = {
        let rest: Vec<&str> = header_toks.collect();
        if rest.len() >= 2 {
            rest
        } else {
            let next_line = lines
                .next()
                .ok_or_else(|| "OFF missing vertex/face counts".to_string())?;
            next_line.split_whitespace().collect()
        }
    };
    if counts_tokens.len() < 2 {
        return Err("OFF counts line requires vertex and face count".to_string());
    }
    let vert_count = counts_tokens[0]
        .parse::<usize>()
        .map_err(|_| "invalid OFF vertex count".to_string())?;
    let face_count = counts_tokens[1]
        .parse::<usize>()
        .map_err(|_| "invalid OFF face count".to_string())?;
    crate::import_guard::checked_alloc_count(
        vert_count,
        std::mem::size_of::<[f32; 3]>(),
        crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
        "OFF vertices",
    )?;
    let est_indices = face_count
        .checked_mul(3)
        .ok_or_else(|| "OFF face count overflow".to_string())?;
    crate::import_guard::checked_alloc_count(
        est_indices,
        std::mem::size_of::<u32>(),
        crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
        "OFF indices",
    )?;

    let cap_verts = vert_count.min(src.len());
    let mut positions = Vec::with_capacity(cap_verts);
    let mut normals = Vec::with_capacity(cap_verts);
    let mut uvs = Vec::with_capacity(cap_verts);
    let mut colors = Vec::with_capacity(cap_verts);
    let mut parsed_normals = false;
    let mut parsed_colors = false;

    for i in 0..vert_count {
        let line = lines
            .next()
            .ok_or_else(|| format!("OFF truncated at vertex {i}"))?;
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 3 {
            return Err(format!("OFF vertex {i} has fewer than 3 coordinates"));
        }
        let x = toks[0]
            .parse::<f32>()
            .map_err(|_| "invalid OFF vertex x".to_string())?;
        let y = toks[1]
            .parse::<f32>()
            .map_err(|_| "invalid OFF vertex y".to_string())?;
        let z = toks[2]
            .parse::<f32>()
            .map_err(|_| "invalid OFF vertex z".to_string())?;
        positions.push([x, y, z]);

        let uv_tail = if has_uvs && toks.len() >= 5 { 2 } else { 0 };
        let body_end = toks.len() - uv_tail;
        let rem = body_end.saturating_sub(3);

        let (c_start, n_start) = match (has_colors, has_normals) {
            (true, true) => {
                if normals_before_colors {
                    (Some(6usize), Some(3usize))
                } else {
                    let color_len = if rem >= 7 { 4usize } else { 3usize };
                    (Some(3usize), Some(3 + color_len))
                }
            }
            (true, false) => (Some(3usize), None),
            (false, true) => (None, Some(3usize)),
            (false, false) => (None, None),
        };

        if let Some(ns) = n_start {
            if body_end >= ns + 3 {
                if let (Ok(nx), Ok(ny), Ok(nz)) = (
                    toks[ns].parse::<f32>(),
                    toks[ns + 1].parse::<f32>(),
                    toks[ns + 2].parse::<f32>(),
                ) {
                    normals.push(normalize3([nx, ny, nz]));
                    parsed_normals = true;
                } else {
                    normals.push([0.0, 1.0, 0.0]);
                }
            } else {
                normals.push([0.0, 1.0, 0.0]);
            }
        } else {
            normals.push([0.0, 1.0, 0.0]);
        }

        if let Some(cs) = c_start {
            if body_end >= cs + 3 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    toks[cs].parse::<f32>(),
                    toks[cs + 1].parse::<f32>(),
                    toks[cs + 2].parse::<f32>(),
                ) {
                    let scale = if r > 1.0 || g > 1.0 || b > 1.0 {
                        1.0 / 255.0
                    } else {
                        1.0
                    };
                    colors.push([
                        (r * scale).clamp(0.0, 1.0),
                        (g * scale).clamp(0.0, 1.0),
                        (b * scale).clamp(0.0, 1.0),
                    ]);
                    parsed_colors = true;
                } else {
                    colors.push([1.0, 1.0, 1.0]);
                }
            } else {
                colors.push([1.0, 1.0, 1.0]);
            }
        } else {
            colors.push([1.0, 1.0, 1.0]);
        }

        if uv_tail == 2 {
            if let (Ok(u), Ok(v)) = (
                toks[body_end].parse::<f32>(),
                toks[body_end + 1].parse::<f32>(),
            ) {
                uvs.push([u, 1.0 - v]);
            } else {
                uvs.push([0.0, 0.0]);
            }
        } else {
            uvs.push([0.0, 0.0]);
        }
    }

    let mut indices = Vec::with_capacity(est_indices.min(src.len()));
    for i in 0..face_count {
        let line = lines
            .next()
            .ok_or_else(|| format!("OFF truncated at face {i}"))?;
        let toks: Vec<&str> = line.split_whitespace().collect();
        let n = toks
            .first()
            .ok_or_else(|| "empty OFF face".to_string())?
            .parse::<usize>()
            .map_err(|_| "invalid OFF face vertex count".to_string())?;
        if n < 3 || toks.len() < 1 + n {
            continue;
        }
        crate::import_guard::checked_alloc_count(
            n,
            std::mem::size_of::<u32>(),
            crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
            "OFF face polygon",
        )?;
        let mut poly = Vec::with_capacity(n);
        for k in 0..n {
            let vi = toks[1 + k]
                .parse::<u32>()
                .map_err(|_| "invalid OFF face index".to_string())?;
            if (vi as usize) >= positions.len() {
                return Err("OFF face index out of bounds".to_string());
            }
            poly.push(vi);
        }
        for k in 1..(poly.len() - 1) {
            indices.push(poly[0]);
            indices.push(poly[k]);
            indices.push(poly[k + 1]);
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("OFF contains no geometry".to_string());
    }
    if !parsed_normals {
        normals = compute_smooth_normals(&positions, &indices);
    }
    let (bounds_min, bounds_max) = compute_bounds(&positions);
    Ok(ImportedMesh {
        positions,
        normals,
        uvs,
        colors: if parsed_colors { colors } else { Vec::new() },
        indices,
        bounds_min,
        bounds_max,
        material: None,
        embedded_textures: Vec::new(),
        ..Default::default()
    })
}

#[derive(Clone, Debug)]
struct XmlNode {
    tag: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }

    fn child(&self, tag: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.tag == tag)
    }

    fn children_by_tag<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |c| c.tag == tag)
    }
}

struct XmlParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, pat: &[u8]) -> bool {
        self.bytes.get(self.pos..self.pos + pat.len()) == Some(pat)
    }

    fn skip_prolog_and_comments(&mut self) {
        loop {
            self.skip_ws();
            if self.starts_with(b"<?") {
                if let Some(end) = self.find_bytes(b"?>") {
                    self.pos = end + 2;
                    continue;
                }
            }
            if self.starts_with(b"<!--") {
                if let Some(end) = self.find_bytes(b"-->") {
                    self.pos = end + 3;
                    continue;
                }
            }
            if self.starts_with(b"<!") {
                if let Some(end) = self.find_bytes(b">") {
                    self.pos = end + 1;
                    continue;
                }
            }
            break;
        }
    }

    fn find_bytes(&self, needle: &[u8]) -> Option<usize> {
        if needle.is_empty() {
            return Some(self.pos);
        }
        let mut i = self.pos;
        while i + needle.len() <= self.bytes.len() {
            if &self.bytes[i..i + needle.len()] == needle {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn parse_node(&mut self, depth: usize) -> Result<Option<XmlNode>, String> {
        if depth > 128 {
            return Err("COLLADA XML nesting depth exceeded".to_string());
        }
        self.skip_prolog_and_comments();
        if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'<' {
            return Ok(None);
        }
        if self.starts_with(b"</") {
            return Ok(None);
        }
        self.pos += 1;
        let tag = self.parse_name()?;
        let mut attrs = HashMap::new();
        loop {
            self.skip_ws();
            if self.starts_with(b"/>") {
                self.pos += 2;
                return Ok(Some(XmlNode {
                    tag,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                }));
            }
            if self.bytes.get(self.pos) == Some(&b'>') {
                self.pos += 1;
                break;
            }
            if self.pos >= self.bytes.len() {
                return Err("unterminated XML open tag".to_string());
            }
            let k = self.parse_name()?;
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b'=') {
                self.pos += 1;
                self.skip_ws();
                let v = self.parse_attr_value()?;
                attrs.insert(k, v);
            }
        }

        let mut text = String::new();
        let mut children = Vec::new();
        while self.pos < self.bytes.len() {
            if self.starts_with(b"</") {
                self.pos += 2;
                let _ = self.parse_name();
                if let Some(gt) = self.find_bytes(b">") {
                    self.pos = gt + 1;
                }
                break;
            }
            if self.starts_with(b"<!--") {
                if let Some(end) = self.find_bytes(b"-->") {
                    self.pos = end + 3;
                    continue;
                }
            }
            if self.bytes[self.pos] == b'<' {
                if let Some(child) = self.parse_node(depth + 1)? {
                    children.push(child);
                } else {
                    break;
                }
            } else {
                let start = self.pos;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'<' {
                    self.pos += 1;
                }
                text.push_str(&String::from_utf8_lossy(&self.bytes[start..self.pos]));
            }
        }

        Ok(Some(XmlNode {
            tag,
            attrs,
            text,
            children,
        }))
    }

    fn parse_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("expected XML name at byte {}", self.pos));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    fn parse_attr_value(&mut self) -> Result<String, String> {
        let quote = *self
            .bytes
            .get(self.pos)
            .ok_or_else(|| "expected XML attribute value".to_string())?;
        if quote != b'"' && quote != b'\'' {
            return Err("expected quoted XML attribute value".to_string());
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == quote {
                let val = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
                self.pos += 1;
                return Ok(val);
            }
            self.pos += 1;
        }
        Err("unterminated XML attribute string".to_string())
    }
}

struct DaePrimitive {
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn parse_dae_node_local_matrix(node: &XmlNode) -> Mat4 {
    let mut local = Mat4::IDENTITY;
    for child in &node.children {
        match child.tag.as_str() {
            "matrix" => {
                let vals: Vec<f32> = child
                    .text
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if vals.len() == 16 {
                    let mat = Mat4::from_cols_array(&[
                        vals[0], vals[4], vals[8], vals[12],
                        vals[1], vals[5], vals[9], vals[13],
                        vals[2], vals[6], vals[10], vals[14],
                        vals[3], vals[7], vals[11], vals[15],
                    ]);
                    local *= mat;
                }
            }
            "translate" => {
                let vals: Vec<f32> = child
                    .text
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if vals.len() >= 3 {
                    local *= Mat4::from_translation(Vec3::new(vals[0], vals[1], vals[2]));
                }
            }
            "rotate" => {
                let vals: Vec<f32> = child
                    .text
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if vals.len() >= 4 {
                    let axis = Vec3::new(vals[0], vals[1], vals[2]);
                    if axis.length_squared() > 1e-10 {
                        local *= Mat4::from_axis_angle(axis.normalize(), vals[3].to_radians());
                    }
                }
            }
            "scale" => {
                let vals: Vec<f32> = child
                    .text
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if vals.len() >= 3 {
                    local *= Mat4::from_scale(Vec3::new(vals[0], vals[1], vals[2]));
                }
            }
            _ => {}
        }
    }
    local
}

fn traverse_dae_visual_node(
    node: &XmlNode,
    parent_world: Mat4,
    asset_mat: Mat4,
    geometries: &HashMap<String, Vec<DaePrimitive>>,
    builder: &mut MeshBuilder,
    emitted_any: &mut bool,
    depth: usize,
) -> Result<(), String> {
    if depth > 128 {
        return Ok(());
    }
    let world = parent_world * parse_dae_node_local_matrix(node);
    for inst in node.children_by_tag("instance_geometry") {
        if let Some(url) = inst.attr("url") {
            let geom_id = url.trim_start_matches('#');
            if let Some(prims) = geometries.get(geom_id) {
                let final_mat = asset_mat * world;
                for p in prims {
                    builder.append_transformed(
                        &p.positions,
                        p.normals.as_deref(),
                        &p.uvs,
                        &p.indices,
                        final_mat,
                    )?;
                }
                *emitted_any = true;
            }
        }
    }
    for child in node.children_by_tag("node") {
        traverse_dae_visual_node(
            child,
            world,
            asset_mat,
            geometries,
            builder,
            emitted_any,
            depth + 1,
        )?;
    }
    Ok(())
}

pub fn load_dae_str(src: &str) -> Result<ImportedMesh, String> {
    let mut parser = XmlParser::new(src);
    let root = parser
        .parse_node(0)?
        .ok_or_else(|| "empty COLLADA XML document".to_string())?;

    let up_mat = root
        .child("asset")
        .and_then(|a| a.child("up_axis"))
        .map(|u| match u.text.trim() {
            "Z_UP" => Mat4::from_rotation_x(-FRAC_PI_2),
            "X_UP" => Mat4::from_rotation_z(FRAC_PI_2),
            _ => Mat4::IDENTITY,
        })
        .unwrap_or(Mat4::IDENTITY);

    let unit_scale = root
        .child("asset")
        .and_then(|a| a.child("unit"))
        .and_then(|u| u.attr("meter"))
        .and_then(|m| m.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    let asset_mat = up_mat * Mat4::from_scale(Vec3::splat(unit_scale));

    let lib_geoms = root
        .child("library_geometries")
        .ok_or_else(|| "COLLADA missing library_geometries".to_string())?;

    let mut geometries: HashMap<String, Vec<DaePrimitive>> = HashMap::new();
    let mut geom_order: Vec<String> = Vec::new();
    let mut anon_counter = 0usize;

    for geom in lib_geoms.children_by_tag("geometry") {
        let Some(mesh_node) = geom.child("mesh") else {
            continue;
        };
        let geom_id = geom
            .attr("id")
            .map(str::to_string)
            .unwrap_or_else(|| {
                let id = format!("__anon_geom_{anon_counter}");
                anon_counter += 1;
                id
            });
        let mut sources: HashMap<String, (Vec<f32>, usize)> = HashMap::new();
        for src_node in mesh_node.children_by_tag("source") {
            let Some(id) = src_node.attr("id") else {
                continue;
            };
            let Some(float_arr) = src_node.child("float_array") else {
                continue;
            };
            let vals: Vec<f32> = float_arr
                .text
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            let stride = src_node
                .child("technique_common")
                .and_then(|tc| tc.child("accessor"))
                .and_then(|acc| acc.attr("stride"))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(3)
                .max(1);
            sources.insert(id.to_string(), (vals, stride));
        }

        let mut vertices_map: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for v_node in mesh_node.children_by_tag("vertices") {
            let Some(id) = v_node.attr("id") else {
                continue;
            };
            let mut entries = Vec::new();
            for inp in v_node.children_by_tag("input") {
                if let (Some(sem), Some(src_ref)) = (inp.attr("semantic"), inp.attr("source")) {
                    entries.push((sem.to_string(), src_ref.trim_start_matches('#').to_string()));
                }
            }
            vertices_map.insert(id.to_string(), entries);
        }

        let mut geom_prims: Vec<DaePrimitive> = Vec::new();
        for prim in &mesh_node.children {
            if !matches!(prim.tag.as_str(), "triangles" | "polylist" | "polygons") {
                continue;
            }
            let mut pos_src: Option<(String, usize)> = None;
            let mut norm_src: Option<(String, usize)> = None;
            let mut uv_src: Option<(String, usize)> = None;
            let mut max_offset = 0usize;

            for inp in prim.children_by_tag("input") {
                let offset = inp
                    .attr("offset")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                max_offset = max_offset.max(offset);
                let sem = inp.attr("semantic").unwrap_or("");
                let src_id = inp.attr("source").unwrap_or("").trim_start_matches('#');
                match sem {
                    "VERTEX" => {
                        if let Some(v_entries) = vertices_map.get(src_id) {
                            for (v_sem, v_src) in v_entries {
                                match v_sem.as_str() {
                                    "POSITION" => pos_src = Some((v_src.clone(), offset)),
                                    "NORMAL" if norm_src.is_none() => {
                                        norm_src = Some((v_src.clone(), offset))
                                    }
                                    "TEXCOORD" if uv_src.is_none() => {
                                        uv_src = Some((v_src.clone(), offset))
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    "POSITION" => pos_src = Some((src_id.to_string(), offset)),
                    "NORMAL" => norm_src = Some((src_id.to_string(), offset)),
                    "TEXCOORD" if uv_src.is_none() => uv_src = Some((src_id.to_string(), offset)),
                    _ => {}
                }
            }

            let Some((pos_id, pos_off)) = pos_src else {
                continue;
            };
            let Some((pos_data, pos_stride)) = sources.get(&pos_id) else {
                continue;
            };
            let norm_lookup = norm_src
                .as_ref()
                .and_then(|(id, off)| sources.get(id).map(|s| (s, *off)));
            let uv_lookup = uv_src
                .as_ref()
                .and_then(|(id, off)| sources.get(id).map(|s| (s, *off)));

            let input_stride = max_offset + 1;
            let mut prim_positions = Vec::new();
            let mut prim_normals = Vec::new();
            let mut prim_uvs = Vec::new();
            let mut prim_indices = Vec::new();

            let mut polygons_idx_lists: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
            if prim.tag == "polygons" {
                for p_node in prim.children_by_tag("p") {
                    let p_vals: Vec<usize> = p_node
                        .text
                        .split_whitespace()
                        .filter_map(|t| t.parse::<usize>().ok())
                        .collect();
                    let vcnt = p_vals.len() / input_stride;
                    if vcnt >= 3 {
                        polygons_idx_lists.push((vec![vcnt], p_vals));
                    }
                }
            } else if let Some(p_node) = prim.child("p") {
                let p_vals: Vec<usize> = p_node
                    .text
                    .split_whitespace()
                    .filter_map(|t| t.parse::<usize>().ok())
                    .collect();
                let vcounts = if prim.tag == "polylist" {
                    prim.child("vcount")
                        .map(|vc| {
                            vc.text
                                .split_whitespace()
                                .filter_map(|t| t.parse::<usize>().ok())
                                .collect::<Vec<usize>>()
                        })
                        .unwrap_or_default()
                } else {
                    let tri_count = p_vals.len() / (input_stride * 3);
                    crate::import_guard::checked_alloc_count(
                        tri_count,
                        std::mem::size_of::<usize>(),
                        crate::import_guard::MAX_INDICES * std::mem::size_of::<usize>(),
                        "COLLADA triangles",
                    )?;
                    vec![3; tri_count]
                };
                polygons_idx_lists.push((vcounts, p_vals));
            }

            for (vcounts, p_vals) in polygons_idx_lists {
                let mut cursor = 0usize;
                for vc in vcounts {
                    let Some(needed) = vc.checked_mul(input_stride) else {
                        break;
                    };
                    if cursor.saturating_add(needed) > p_vals.len() || vc < 3 {
                        cursor = cursor.saturating_add(needed);
                        continue;
                    }
                    crate::import_guard::checked_alloc_count(
                        prim_positions.len().saturating_add(vc),
                        std::mem::size_of::<[f32; 3]>(),
                        crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
                        "COLLADA vertices",
                    )?;
                    let base = prim_positions.len() as u32;
                    for v_i in 0..vc {
                        let base_tok = cursor + v_i * input_stride;
                        let pi = p_vals[base_tok + pos_off];
                        let p_start = pi * pos_stride;
                        if p_start + 3 > pos_data.len() {
                            continue;
                        }
                        prim_positions.push([
                            pos_data[p_start],
                            pos_data[p_start + 1],
                            pos_data[p_start + 2],
                        ]);
                        if let Some(((ndata, nstride), noff)) = norm_lookup {
                            let ni = p_vals[base_tok + noff];
                            let ns = ni * nstride;
                            if ns + 3 <= ndata.len() {
                                prim_normals.push(normalize3([ndata[ns], ndata[ns + 1], ndata[ns + 2]]));
                            } else {
                                prim_normals.push([0.0, 1.0, 0.0]);
                            }
                        }
                        if let Some(((udata, ustride), uoff)) = uv_lookup {
                            let ui = p_vals[base_tok + uoff];
                            let us = ui * ustride;
                            if us + 2 <= udata.len() {
                                prim_uvs.push([udata[us], 1.0 - udata[us + 1]]);
                            } else {
                                prim_uvs.push([0.0, 0.0]);
                            }
                        } else {
                            prim_uvs.push([0.0, 0.0]);
                        }
                    }
                    let added = (prim_positions.len() as u32) - base;
                    if added >= 3 {
                        for k in 1..(added - 1) {
                            prim_indices.push(base);
                            prim_indices.push(base + k);
                            prim_indices.push(base + k + 1);
                        }
                    }
                    cursor += needed;
                }
            }

            let opt_norms = if norm_lookup.is_some() && prim_normals.len() == prim_positions.len() {
                Some(prim_normals)
            } else {
                None
            };
            geom_prims.push(DaePrimitive {
                positions: prim_positions,
                normals: opt_norms,
                uvs: prim_uvs,
                indices: prim_indices,
            });
        }
        geom_order.push(geom_id.clone());
        geometries.insert(geom_id, geom_prims);
    }

    let mut builder = MeshBuilder::new();
    let mut emitted_any = false;

    if let Some(lib_vs) = root.child("library_visual_scenes") {
        let active_vs_id = root
            .child("scene")
            .and_then(|s| s.child("instance_visual_scene"))
            .and_then(|iv| iv.attr("url"))
            .map(|u| u.trim_start_matches('#'));
        let chosen_vs = active_vs_id
            .and_then(|id| {
                lib_vs
                    .children_by_tag("visual_scene")
                    .find(|vs| vs.attr("id") == Some(id))
            })
            .or_else(|| lib_vs.child("visual_scene"));
        if let Some(vs) = chosen_vs {
            for node in vs.children_by_tag("node") {
                traverse_dae_visual_node(
                    node,
                    Mat4::IDENTITY,
                    asset_mat,
                    &geometries,
                    &mut builder,
                    &mut emitted_any,
                    0,
                )?;
            }
        }
    }

    if !emitted_any {
        for geom_id in &geom_order {
            if let Some(prims) = geometries.get(geom_id) {
                for p in prims {
                    builder.append_transformed(
                        &p.positions,
                        p.normals.as_deref(),
                        &p.uvs,
                        &p.indices,
                        asset_mat,
                    )?;
                }
            }
        }
    }

    builder.finish("COLLADA contains no triangle geometry")
}

struct BlendBlock<'a> {
    code: [u8; 4],
    count: u32,
    data: &'a [u8],
}

struct SdnaField {
    offset: usize,
}

struct SdnaStruct {
    size: usize,
    fields: HashMap<String, SdnaField>,
}

struct SdnaTable {
    structs: HashMap<String, SdnaStruct>,
}

impl SdnaTable {
    fn field_offset(&self, struct_name: &str, field_name: &str) -> Option<usize> {
        self.structs
            .get(struct_name)
            .and_then(|s| s.fields.get(field_name))
            .map(|f| f.offset)
    }

    fn struct_size(&self, struct_name: &str) -> Option<usize> {
        self.structs.get(struct_name).map(|s| s.size)
    }
}

pub fn load_blend_bytes(bytes: &[u8]) -> Result<ImportedMesh, String> {
    if bytes.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        return Err(
            "Blend file uses zstd compression; re-save uncompressed in Blender or export as .glb or .fbx"
                .to_string(),
        );
    }

    let owned_decompressed;
    let raw: &[u8] = if bytes.starts_with(&[0x1F, 0x8B]) {
        owned_decompressed = crate::import_guard::read_bounded_gzip(
            bytes,
            crate::import_guard::MAX_DECOMPRESSED_BYTES,
        )
        .map_err(|e| format!("failed to decompress gzip .blend file: {e}"))?;
        &owned_decompressed
    } else {
        bytes
    };

    if raw.len() < 12 || &raw[0..7] != b"BLENDER" {
        return Err("invalid .blend header: missing BLENDER magic".to_string());
    }
    let ptr_size: usize = match raw[7] {
        b'_' => 4,
        b'-' => 8,
        _ => return Err("invalid .blend pointer size flag".to_string()),
    };
    let le = match raw[8] {
        b'v' => true,
        b'V' => false,
        _ => return Err("invalid .blend endianness flag".to_string()),
    };

    let mut blocks: Vec<BlendBlock<'_>> = Vec::new();
    let mut ptr_map: HashMap<u64, usize> = HashMap::new();
    let mut cursor = 12usize;
    let header_len = 16 + ptr_size;

    while cursor + header_len <= raw.len() {
        let code = [
            raw[cursor],
            raw[cursor + 1],
            raw[cursor + 2],
            raw[cursor + 3],
        ];
        let size = blend_read_u32(raw, cursor + 4, le)? as usize;
        let old_ptr = blend_read_ptr(raw, cursor + 8, ptr_size, le)?;
        let count = blend_read_u32(raw, cursor + 12 + ptr_size, le)?;
        cursor += header_len;
        if &code == b"ENDB" {
            break;
        }
        let data_end = cursor
            .checked_add(size)
            .ok_or_else(|| ".blend block size overflow".to_string())?;
        if data_end > raw.len() {
            return Err(".blend block exceeds file size".to_string());
        }
        let idx = blocks.len();
        if old_ptr != 0 {
            ptr_map.insert(old_ptr, idx);
        }
        blocks.push(BlendBlock {
            code,
            count,
            data: &raw[cursor..data_end],
        });
        cursor = data_end;
    }

    let dna_block = blocks
        .iter()
        .find(|b| &b.code == b"DNA1")
        .ok_or_else(|| ".blend file missing DNA1 schema block".to_string())?;
    let sdna = parse_blend_sdna(dna_block.data, ptr_size, le)?;

    let mut builder = MeshBuilder::new();
    let z_up_to_y_up = Mat4::from_rotation_x(-FRAC_PI_2);

    for block in &blocks {
        if &block.code != b"ME\0\0" {
            continue;
        }
        let me_data = block.data;
        let mut verts = extract_blend_mesh_verts(me_data, &sdna, &blocks, &ptr_map, ptr_size, le);
        let indices = extract_blend_mesh_indices(me_data, &sdna, &blocks, &ptr_map, ptr_size, le, verts.len());
        if verts.is_empty() || indices.is_empty() {
            verts.clear();
            continue;
        }
        let uvs = vec![[0.0, 0.0]; verts.len()];
        builder.append_transformed(&verts, None, &uvs, &indices, z_up_to_y_up)?;
    }

    builder.finish(
        "Blend file has no applied static mesh data (may use unevaluated modifiers or Geometry Nodes); export as .glb or .fbx from Blender",
    )
}

fn parse_blend_sdna(data: &[u8], ptr_size: usize, le: bool) -> Result<SdnaTable, String> {
    if data.len() < 8 || &data[0..4] != b"SDNA" {
        return Err("invalid DNA1 block: missing SDNA header".to_string());
    }
    let mut pos = 4usize;
    if data.get(pos..pos + 4) != Some(b"NAME") {
        return Err("DNA1 missing NAME section".to_string());
    }
    pos += 4;
    let name_count = blend_read_u32(data, pos, le)? as usize;
    pos += 4;
    crate::import_guard::checked_alloc_count(
        name_count,
        std::mem::size_of::<String>(),
        crate::import_guard::MAX_DECOMPRESSED_BYTES as usize,
        "BLEND SDNA names",
    )?;
    let mut names = Vec::with_capacity(name_count.min(data.len()));
    for _ in 0..name_count {
        let s = read_cstr(data, &mut pos)?;
        names.push(s);
    }
    pos = (pos + 3) & !3;

    if data.get(pos..pos + 4) != Some(b"TYPE") {
        return Err("DNA1 missing TYPE section".to_string());
    }
    pos += 4;
    let type_count = blend_read_u32(data, pos, le)? as usize;
    pos += 4;
    crate::import_guard::checked_alloc_count(
        type_count,
        std::mem::size_of::<String>(),
        crate::import_guard::MAX_DECOMPRESSED_BYTES as usize,
        "BLEND SDNA types",
    )?;
    let mut types = Vec::with_capacity(type_count.min(data.len()));
    for _ in 0..type_count {
        let s = read_cstr(data, &mut pos)?;
        types.push(s);
    }
    pos = (pos + 3) & !3;

    if data.get(pos..pos + 4) != Some(b"TLEN") {
        return Err("DNA1 missing TLEN section".to_string());
    }
    pos += 4;
    let mut type_lens = Vec::with_capacity(type_count.min(data.len()));
    for _ in 0..type_count {
        let len = blend_read_u16(data, pos, le)? as usize;
        pos += 2;
        type_lens.push(len);
    }
    pos = (pos + 3) & !3;

    if data.get(pos..pos + 4) != Some(b"STRC") {
        return Err("DNA1 missing STRC section".to_string());
    }
    pos += 4;
    let struct_count = blend_read_u32(data, pos, le)? as usize;
    pos += 4;

    let mut structs = HashMap::new();
    for _ in 0..struct_count {
        let type_idx = blend_read_u16(data, pos, le)? as usize;
        let field_count = blend_read_u16(data, pos + 2, le)? as usize;
        pos += 4;
        let struct_name = types.get(type_idx).cloned().unwrap_or_default();
        let struct_size = type_lens.get(type_idx).copied().unwrap_or(0);
        let mut fields = HashMap::new();
        let mut field_offset = 0usize;
        for _ in 0..field_count {
            let f_type_idx = blend_read_u16(data, pos, le)? as usize;
            let f_name_idx = blend_read_u16(data, pos + 2, le)? as usize;
            pos += 4;
            let raw_name = names.get(f_name_idx).map(String::as_str).unwrap_or("");
            let base_type_size = type_lens.get(f_type_idx).copied().unwrap_or(0);
            let field_size = sdna_field_size(raw_name, base_type_size, ptr_size);
            let clean_name = sdna_clean_field_name(raw_name);
            fields.insert(
                clean_name,
                SdnaField {
                    offset: field_offset,
                },
            );
            field_offset += field_size;
        }
        structs.insert(
            struct_name,
            SdnaStruct {
                size: struct_size.max(field_offset),
                fields,
            },
        );
    }

    Ok(SdnaTable { structs })
}

fn sdna_clean_field_name(raw: &str) -> String {
    let trimmed = raw.trim_start_matches('*');
    let without_fn = trimmed.trim_start_matches('(').trim_start_matches('*');
    let end = without_fn
        .find(|c: char| matches!(c, '[' | ')'))
        .unwrap_or(without_fn.len());
    without_fn[..end].to_string()
}

fn sdna_field_size(raw_name: &str, base_type_size: usize, ptr_size: usize) -> usize {
    let is_ptr = raw_name.starts_with('*') || raw_name.starts_with("(*");
    let elem = if is_ptr { ptr_size } else { base_type_size };
    let mut mult = 1usize;
    let mut rest = raw_name;
    while let Some(open) = rest.find('[') {
        if let Some(close) = rest[open + 1..].find(']') {
            let num_str = &rest[open + 1..open + 1 + close];
            if let Ok(n) = num_str.parse::<usize>() {
                mult = mult.saturating_mul(n);
            }
            rest = &rest[open + 1 + close + 1..];
        } else {
            break;
        }
    }
    elem.saturating_mul(mult)
}

fn extract_blend_mesh_verts(
    me_data: &[u8],
    sdna: &SdnaTable,
    blocks: &[BlendBlock<'_>],
    ptr_map: &HashMap<u64, usize>,
    ptr_size: usize,
    le: bool,
) -> Vec<[f32; 3]> {
    if let Some(mvert_off) = sdna.field_offset("Mesh", "mvert") {
        if let Ok(ptr) = blend_read_ptr(me_data, mvert_off, ptr_size, le) {
            if let Some(&b_idx) = ptr_map.get(&ptr) {
                let blk = &blocks[b_idx];
                let mvert_size = sdna.struct_size("MVert").unwrap_or(20);
                let co_off = sdna.field_offset("MVert", "co").unwrap_or(0);
                if mvert_size >= 12 {
                    let count = (blk.data.len() / mvert_size).min(blk.count as usize);
                    if crate::import_guard::checked_alloc_count(
                        count,
                        std::mem::size_of::<[f32; 3]>(),
                        crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
                        "BLEND vertices",
                    )
                    .is_err()
                    {
                        return Vec::new();
                    }
                    let mut out = Vec::with_capacity(count);
                    for i in 0..count {
                        let off = i * mvert_size + co_off;
                        if off + 12 <= blk.data.len() {
                            if let (Ok(x), Ok(y), Ok(z)) = (
                                blend_read_f32(blk.data, off, le),
                                blend_read_f32(blk.data, off + 4, le),
                                blend_read_f32(blk.data, off + 8, le),
                            ) {
                                out.push([x, y, z]);
                            }
                        }
                    }
                    if !out.is_empty() {
                        return out;
                    }
                }
            }
        }
    }

    if let Some(vdata_off) = sdna.field_offset("Mesh", "vdata") {
        if let Some(pos_blk) = find_blend_customdata_layer(
            me_data,
            vdata_off,
            "position",
            sdna,
            blocks,
            ptr_map,
            ptr_size,
            le,
        ) {
            let count = pos_blk.data.len() / 12;
            if crate::import_guard::checked_alloc_count(
                count,
                std::mem::size_of::<[f32; 3]>(),
                crate::import_guard::MAX_VERTICES * std::mem::size_of::<[f32; 3]>(),
                "BLEND vertices",
            )
            .is_err()
            {
                return Vec::new();
            }
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let off = i * 12;
                if let (Ok(x), Ok(y), Ok(z)) = (
                    blend_read_f32(pos_blk.data, off, le),
                    blend_read_f32(pos_blk.data, off + 4, le),
                    blend_read_f32(pos_blk.data, off + 8, le),
                ) {
                    out.push([x, y, z]);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }

    Vec::new()
}

fn extract_blend_mesh_indices(
    me_data: &[u8],
    sdna: &SdnaTable,
    blocks: &[BlendBlock<'_>],
    ptr_map: &HashMap<u64, usize>,
    ptr_size: usize,
    le: bool,
    vert_count: usize,
) -> Vec<u32> {
    if let (Some(mpoly_off), Some(mloop_off)) = (
        sdna.field_offset("Mesh", "mpoly"),
        sdna.field_offset("Mesh", "mloop"),
    ) {
        if let (Ok(mp_ptr), Ok(ml_ptr)) = (
            blend_read_ptr(me_data, mpoly_off, ptr_size, le),
            blend_read_ptr(me_data, mloop_off, ptr_size, le),
        ) {
            if let (Some(&mp_idx), Some(&ml_idx)) = (ptr_map.get(&mp_ptr), ptr_map.get(&ml_ptr)) {
                let mp_blk = &blocks[mp_idx];
                let ml_blk = &blocks[ml_idx];
                let mpoly_size = sdna.struct_size("MPoly").unwrap_or(12);
                let ls_off = sdna.field_offset("MPoly", "loopstart").unwrap_or(0);
                let tl_off = sdna.field_offset("MPoly", "totloop").unwrap_or(4);
                let mloop_size = sdna.struct_size("MLoop").unwrap_or(8);
                let lv_off = sdna.field_offset("MLoop", "v").unwrap_or(0);

                let loop_count = ml_blk.data.len() / mloop_size.max(4);
                if crate::import_guard::checked_alloc_count(
                    loop_count,
                    std::mem::size_of::<u32>(),
                    crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
                    "BLEND loop vertices",
                )
                .is_err()
                {
                    return Vec::new();
                }
                let mut loop_verts = Vec::with_capacity(loop_count);
                for i in 0..loop_count {
                    let off = i * mloop_size + lv_off;
                    if off + 4 <= ml_blk.data.len() {
                        if let Ok(v) = blend_read_u32(ml_blk.data, off, le) {
                            loop_verts.push(v);
                        }
                    }
                }

                let poly_count = (mp_blk.data.len() / mpoly_size.max(8)).min(mp_blk.count as usize);
                let mut indices = Vec::new();
                for i in 0..poly_count {
                    let off = i * mpoly_size;
                    if off + tl_off + 4 <= mp_blk.data.len() {
                        let start = blend_read_u32(mp_blk.data, off + ls_off, le).unwrap_or(0) as usize;
                        let count = blend_read_u32(mp_blk.data, off + tl_off, le).unwrap_or(0) as usize;
                        if count >= 3
                            && start
                                .checked_add(count)
                                .is_some_and(|end| end <= loop_verts.len())
                        {
                            let v0 = loop_verts[start];
                            for k in 1..(count - 1) {
                                let v1 = loop_verts[start + k];
                                let v2 = loop_verts[start + k + 1];
                                if (v0 as usize) < vert_count
                                    && (v1 as usize) < vert_count
                                    && (v2 as usize) < vert_count
                                {
                                    indices.push(v0);
                                    indices.push(v1);
                                    indices.push(v2);
                                }
                            }
                        }
                    }
                }
                if !indices.is_empty() {
                    return indices;
                }
            }
        }
    }

    if let (Some(poly_offs_field), Some(ldata_off)) = (
        sdna.field_offset("Mesh", "face_offset_indices")
            .or_else(|| sdna.field_offset("Mesh", "poly_offset_indices")),
        sdna.field_offset("Mesh", "ldata"),
    ) {
        if let Ok(po_ptr) = blend_read_ptr(me_data, poly_offs_field, ptr_size, le) {
            if let (Some(&po_idx), Some(cv_blk)) = (
                ptr_map.get(&po_ptr),
                find_blend_customdata_layer(
                    me_data,
                    ldata_off,
                    ".corner_vert",
                    sdna,
                    blocks,
                    ptr_map,
                    ptr_size,
                    le,
                ),
            ) {
                let po_blk = &blocks[po_idx];
                let po_count = po_blk.data.len() / 4;
                if crate::import_guard::checked_alloc_count(
                    po_count,
                    std::mem::size_of::<usize>(),
                    crate::import_guard::MAX_INDICES * std::mem::size_of::<usize>(),
                    "BLEND polygon offsets",
                )
                .is_err()
                {
                    return Vec::new();
                }
                let mut offsets = Vec::with_capacity(po_count);
                for i in 0..po_count {
                    if let Ok(v) = blend_read_u32(po_blk.data, i * 4, le) {
                        offsets.push(v as usize);
                    }
                }
                let cv_count = cv_blk.data.len() / 4;
                if crate::import_guard::checked_alloc_count(
                    cv_count,
                    std::mem::size_of::<u32>(),
                    crate::import_guard::MAX_INDICES * std::mem::size_of::<u32>(),
                    "BLEND corner vertices",
                )
                .is_err()
                {
                    return Vec::new();
                }
                let mut corners = Vec::with_capacity(cv_count);
                for i in 0..cv_count {
                    if let Ok(v) = blend_read_u32(cv_blk.data, i * 4, le) {
                        corners.push(v);
                    }
                }
                let mut indices = Vec::new();
                for w in offsets.windows(2) {
                    let start = w[0];
                    let end = w[1];
                    if end > start + 2 && end <= corners.len() {
                        let v0 = corners[start];
                        for k in (start + 1)..(end - 1) {
                            let v1 = corners[k];
                            let v2 = corners[k + 1];
                            if (v0 as usize) < vert_count
                                && (v1 as usize) < vert_count
                                && (v2 as usize) < vert_count
                            {
                                indices.push(v0);
                                indices.push(v1);
                                indices.push(v2);
                            }
                        }
                    }
                }
                if !indices.is_empty() {
                    return indices;
                }
            }
        }
    }

    if let Some(mface_off) = sdna.field_offset("Mesh", "mface") {
        if let Ok(mf_ptr) = blend_read_ptr(me_data, mface_off, ptr_size, le) {
            if let Some(&mf_idx) = ptr_map.get(&mf_ptr) {
                let mf_blk = &blocks[mf_idx];
                let mface_size = sdna.struct_size("MFace").unwrap_or(20);
                let v1_off = sdna.field_offset("MFace", "v1").unwrap_or(0);
                let v2_off = sdna.field_offset("MFace", "v2").unwrap_or(4);
                let v3_off = sdna.field_offset("MFace", "v3").unwrap_or(8);
                let v4_off = sdna.field_offset("MFace", "v4").unwrap_or(12);
                let count = (mf_blk.data.len() / mface_size.max(16)).min(mf_blk.count as usize);
                let mut indices = Vec::new();
                for i in 0..count {
                    let off = i * mface_size;
                    if off + v4_off + 4 <= mf_blk.data.len() {
                        let v1 = blend_read_u32(mf_blk.data, off + v1_off, le).unwrap_or(0);
                        let v2 = blend_read_u32(mf_blk.data, off + v2_off, le).unwrap_or(0);
                        let v3 = blend_read_u32(mf_blk.data, off + v3_off, le).unwrap_or(0);
                        let v4 = blend_read_u32(mf_blk.data, off + v4_off, le).unwrap_or(0);
                        if (v1 as usize) < vert_count
                            && (v2 as usize) < vert_count
                            && (v3 as usize) < vert_count
                        {
                            indices.push(v1);
                            indices.push(v2);
                            indices.push(v3);
                            if v4 != 0 && (v4 as usize) < vert_count {
                                indices.push(v1);
                                indices.push(v3);
                                indices.push(v4);
                            }
                        }
                    }
                }
                return indices;
            }
        }
    }

    Vec::new()
}

#[allow(clippy::too_many_arguments)]
fn find_blend_customdata_layer<'a>(
    me_data: &[u8],
    cdata_offset: usize,
    layer_name: &str,
    sdna: &SdnaTable,
    blocks: &'a [BlendBlock<'a>],
    ptr_map: &HashMap<u64, usize>,
    ptr_size: usize,
    le: bool,
) -> Option<&'a BlendBlock<'a>> {
    let layers_off = sdna.field_offset("CustomData", "layers")?;
    let totlayer_off = sdna.field_offset("CustomData", "totlayer")?;
    let layers_ptr = blend_read_ptr(me_data, cdata_offset + layers_off, ptr_size, le).ok()?;
    let totlayer = blend_read_u32(me_data, cdata_offset + totlayer_off, le).ok()? as usize;
    let &layers_blk_idx = ptr_map.get(&layers_ptr)?;
    let layers_blk = &blocks[layers_blk_idx];

    let layer_size = sdna.struct_size("CustomDataLayer")?;
    let name_off = sdna.field_offset("CustomDataLayer", "name")?;
    let data_off = sdna.field_offset("CustomDataLayer", "data")?;

    let count = totlayer.min(layers_blk.data.len() / layer_size.max(1));
    for i in 0..count {
        let base = i * layer_size;
        let name_slice = layers_blk.data.get(base + name_off..base + layer_size)?;
        let nul_pos = name_slice.iter().position(|&b| b == 0).unwrap_or(name_slice.len());
        let name_str = std::str::from_utf8(&name_slice[..nul_pos]).unwrap_or("");
        if name_str == layer_name {
            let data_ptr = blend_read_ptr(layers_blk.data, base + data_off, ptr_size, le).ok()?;
            let &data_blk_idx = ptr_map.get(&data_ptr)?;
            return Some(&blocks[data_blk_idx]);
        }
    }
    None
}

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let start = *pos;
    while *pos < data.len() && data[*pos] != 0 {
        *pos += 1;
    }
    if *pos >= data.len() {
        return Err("unterminated string in DNA1".to_string());
    }
    let s = String::from_utf8_lossy(&data[start..*pos]).into_owned();
    *pos += 1;
    Ok(s)
}

fn blend_read_u16(bytes: &[u8], offset: usize, le: bool) -> Result<u16, String> {
    let s = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| "unexpected EOF reading blend u16".to_string())?;
    Ok(if le {
        u16::from_le_bytes([s[0], s[1]])
    } else {
        u16::from_be_bytes([s[0], s[1]])
    })
}

fn blend_read_u32(bytes: &[u8], offset: usize, le: bool) -> Result<u32, String> {
    let s = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "unexpected EOF reading blend u32".to_string())?;
    Ok(if le {
        u32::from_le_bytes([s[0], s[1], s[2], s[3]])
    } else {
        u32::from_be_bytes([s[0], s[1], s[2], s[3]])
    })
}

fn blend_read_f32(bytes: &[u8], offset: usize, le: bool) -> Result<f32, String> {
    Ok(f32::from_bits(blend_read_u32(bytes, offset, le)?))
}

fn blend_read_ptr(bytes: &[u8], offset: usize, ptr_size: usize, le: bool) -> Result<u64, String> {
    if ptr_size == 4 {
        Ok(u64::from(blend_read_u32(bytes, offset, le)?))
    } else {
        let s = bytes
            .get(offset..offset + 8)
            .ok_or_else(|| "unexpected EOF reading blend ptr64".to_string())?;
        Ok(if le {
            u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
        } else {
            u64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn supported_model_extensions_cover_all_four_formats() {
        assert!(is_supported_model_extension("obj"));
        assert!(is_supported_model_extension(".OBJ"));
        assert!(is_supported_model_extension("glb"));
        assert!(is_supported_model_extension("GLTF"));
        assert!(is_supported_model_extension(".fbx"));
        assert!(is_supported_model_extension("stl"));
        assert!(is_supported_model_extension("PLY"));
        assert!(is_supported_model_extension(".dae"));
        assert!(is_supported_model_extension("off"));
        assert!(is_supported_model_extension(".BLEND"));
        assert!(!is_supported_model_extension("png"));
        assert!(!is_supported_model_extension("bb"));
    }

    #[test]
    fn obj_triangle_and_quad_fan_triangulation_with_auto_normals() {
        let obj = "\
v 0.0 0.0 0.0
v 2.0 0.0 0.0
v 2.0 2.0 0.0
v 0.0 2.0 0.0
vt 0.0 0.0
vt 1.0 0.0
vt 1.0 1.0
vt 0.0 1.0
f 1/1 2/2 3/3 4/4
";
        let mesh = load_obj_str(obj).unwrap();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.uvs.len(), 4);
        assert_eq!(mesh.normals.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh.bounds_min, [0.0, 0.0, 0.0]);
        assert_eq!(mesh.bounds_max, [2.0, 2.0, 0.0]);
        for n in &mesh.normals {
            assert!((n[2] - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn obj_negative_indices_and_explicit_normals() {
        let obj = [
            "v 0 0 0",
            "v 1 0 0",
            "v 0 1 0",
            "vn 0 0 1",
            "f -3\x2f\x2f-1 -2\x2f\x2f-1 -1\x2f\x2f-1",
        ]
        .join("\n");
        let mesh = load_obj_str(&obj).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);
        assert_eq!(mesh.uvs[0], [0.0, 0.0]);
    }

    #[test]
    fn obj_v_vt_vn_format_and_normalize_for_editor() {
        let obj = "\
v 100.0 10.0 50.0
v 120.0 10.0 50.0
v 100.0 30.0 50.0
vt 0.25 0.5
vt 0.75 0.5
vt 0.25 1.0
vn 0.0 0.0 1.0
f 1/1/1 2/2/1 3/3/1
";
        let mut mesh = load_obj_str(obj).unwrap();
        assert_eq!(mesh.bounds_min, [100.0, 10.0, 50.0]);
        assert_eq!(mesh.bounds_max, [120.0, 30.0, 50.0]);
        mesh.normalize_for_editor();
        assert!((mesh.bounds_min[1]).abs() < 1e-5);
        assert!(((mesh.bounds_max[0] - mesh.bounds_min[0]) - 2.0).abs() < 1e-5);
        assert!(((mesh.bounds_min[0] + mesh.bounds_max[0]) * 0.5).abs() < 1e-5);
        assert!(((mesh.bounds_min[2] + mesh.bounds_max[2]) * 0.5).abs() < 1e-5);
    }

    fn encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0];
            let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
            out.push(TABLE[(b0 >> 2) as usize] as char);
            out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
            if chunk.len() > 1 {
                out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(TABLE[(b2 & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    fn wrap_glb(json_str: String, mut bin: Vec<u8>) -> Vec<u8> {
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let mut json_bytes = json_str.into_bytes();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
        glb.extend_from_slice(&bin);
        glb
    }

    fn build_triangle_bin() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in v {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        bin
    }

    #[test]
    fn glb_parent_child_trs_hierarchy_transforms_positions() {
        let bin = build_triangle_bin();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"translation":[10.0,0.0,0.0],"scale":[2.0,2.0,2.0],"children":[1]}},{{"translation":[1.0,3.0,0.0],"mesh":0}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
            bin.len()
        );
        let glb = wrap_glb(json, bin);
        let mesh = load_glb_bytes(&glb).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert!((mesh.positions[0][0] - 12.0).abs() < 1e-4);
        assert!((mesh.positions[0][1] - 6.0).abs() < 1e-4);
        assert!((mesh.positions[1][0] - 14.0).abs() < 1e-4);
        assert!((mesh.positions[2][1] - 8.0).abs() < 1e-4);
    }

    #[test]
    fn gltf_embedded_base64_and_external_bin_files() {
        let bin = build_triangle_bin();
        let b64 = encode_base64(&bin);
        let embedded_json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{b64}","byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
            bin.len()
        );
        let embedded = load_gltf_str(&embedded_json, None).unwrap();
        assert_eq!(embedded.positions.len(), 3);
        assert_eq!(embedded.indices, vec![0, 1, 2]);

        let dir = std::env::temp_dir().join("bbe_gltf_ext_test");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("mesh.bin"), &bin).unwrap();
        let external_json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"mesh.bin","byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
            bin.len()
        );
        let gltf_path = dir.join("scene.gltf");
        std::fs::write(&gltf_path, &external_json).unwrap();
        let ext_mesh = load_model_file(&gltf_path).unwrap();
        assert_eq!(ext_mesh.positions.len(), 3);
        assert!((ext_mesh.bounds_min[1]).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn encode_fbx_prop(prop: &FbxProp, compress_arrays: bool) -> Vec<u8> {
        let mut out = Vec::new();
        match prop {
            FbxProp::I64(v) => {
                out.push(b'L');
                out.extend_from_slice(&v.to_le_bytes());
            }
            FbxProp::I32(v) => {
                out.push(b'I');
                out.extend_from_slice(&v.to_le_bytes());
            }
            FbxProp::F64(v) => {
                out.push(b'D');
                out.extend_from_slice(&v.to_le_bytes());
            }
            FbxProp::String(s) => {
                out.push(b'S');
                out.extend_from_slice(&(s.len() as u32).to_le_bytes());
                out.extend_from_slice(s.as_bytes());
            }
            FbxProp::F64Array(arr) => {
                let mut raw = Vec::with_capacity(arr.len() * 8);
                for v in arr {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
                let (enc, payload) = if compress_arrays {
                    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
                    z.write_all(&raw).unwrap();
                    (1u32, z.finish().unwrap())
                } else {
                    (0u32, raw)
                };
                out.push(b'd');
                out.extend_from_slice(&(arr.len() as u32).to_le_bytes());
                out.extend_from_slice(&enc.to_le_bytes());
                out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                out.extend_from_slice(&payload);
            }
            FbxProp::I32Array(arr) => {
                let mut raw = Vec::with_capacity(arr.len() * 4);
                for v in arr {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
                let (enc, payload) = if compress_arrays {
                    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
                    z.write_all(&raw).unwrap();
                    (1u32, z.finish().unwrap())
                } else {
                    (0u32, raw)
                };
                out.push(b'i');
                out.extend_from_slice(&(arr.len() as u32).to_le_bytes());
                out.extend_from_slice(&enc.to_le_bytes());
                out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                out.extend_from_slice(&payload);
            }
            _ => unreachable!(),
        }
        out
    }

    fn write_fbx_node(
        buf: &mut Vec<u8>,
        name: &str,
        props: &[FbxProp],
        children: &[FbxNode],
        is_64: bool,
        compress_arrays: bool,
    ) {
        let mut prop_bytes = Vec::new();
        for p in props {
            prop_bytes.extend_from_slice(&encode_fbx_prop(p, compress_arrays));
        }
        let header_pos = buf.len();
        let header_size = if is_64 { 25 } else { 13 };
        buf.resize(header_pos + header_size, 0);
        buf.extend_from_slice(name.as_bytes());
        buf.extend_from_slice(&prop_bytes);
        if !children.is_empty() {
            for c in children {
                write_fbx_node(buf, &c.name, &c.props, &c.children, is_64, compress_arrays);
            }
            buf.resize(buf.len() + header_size, 0);
        }
        let end_offset = buf.len();
        if is_64 {
            buf[header_pos..header_pos + 8].copy_from_slice(&(end_offset as u64).to_le_bytes());
            buf[header_pos + 8..header_pos + 16]
                .copy_from_slice(&(props.len() as u64).to_le_bytes());
            buf[header_pos + 16..header_pos + 24]
                .copy_from_slice(&(prop_bytes.len() as u64).to_le_bytes());
            buf[header_pos + 24] = name.len() as u8;
        } else {
            buf[header_pos..header_pos + 4].copy_from_slice(&(end_offset as u32).to_le_bytes());
            buf[header_pos + 4..header_pos + 8]
                .copy_from_slice(&(props.len() as u32).to_le_bytes());
            buf[header_pos + 8..header_pos + 12]
                .copy_from_slice(&(prop_bytes.len() as u32).to_le_bytes());
            buf[header_pos + 12] = name.len() as u8;
        }
    }

    fn build_synthetic_binary_fbx(version: u32, compress_arrays: bool) -> Vec<u8> {
        let is_64 = version >= 7500;
        let geom_node = FbxNode {
            name: "Geometry".to_string(),
            props: vec![
                FbxProp::I64(100),
                FbxProp::String("Mesh".to_string()),
                FbxProp::String("Mesh".to_string()),
            ],
            children: vec![
                FbxNode {
                    name: "Vertices".to_string(),
                    props: vec![FbxProp::F64Array(vec![
                        0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 2.0, 0.0, 0.0, 2.0, 0.0,
                    ])],
                    children: Vec::new(),
                },
                FbxNode {
                    name: "PolygonVertexIndex".to_string(),
                    props: vec![FbxProp::I32Array(vec![0, 1, 2, -4])],
                    children: Vec::new(),
                },
            ],
        };
        let model_node = FbxNode {
            name: "Model".to_string(),
            props: vec![
                FbxProp::I64(200),
                FbxProp::String("Cube".to_string()),
                FbxProp::String("Mesh".to_string()),
            ],
            children: vec![FbxNode {
                name: "Properties70".to_string(),
                props: Vec::new(),
                children: vec![FbxNode {
                    name: "P".to_string(),
                    props: vec![
                        FbxProp::String("Lcl Translation".to_string()),
                        FbxProp::String("Lcl Translation".to_string()),
                        FbxProp::String(String::new()),
                        FbxProp::String("A".to_string()),
                        FbxProp::F64(5.0),
                        FbxProp::F64(2.0),
                        FbxProp::F64(0.0),
                    ],
                    children: Vec::new(),
                }],
            }],
        };
        let objects = FbxNode {
            name: "Objects".to_string(),
            props: Vec::new(),
            children: vec![geom_node, model_node],
        };
        let connections = FbxNode {
            name: "Connections".to_string(),
            props: Vec::new(),
            children: vec![FbxNode {
                name: "C".to_string(),
                props: vec![
                    FbxProp::String("OO".to_string()),
                    FbxProp::I64(100),
                    FbxProp::I64(200),
                ],
                children: Vec::new(),
            }],
        };

        let mut buf = Vec::new();
        buf.extend_from_slice(FBX_BINARY_MAGIC);
        buf.extend_from_slice(&[0x1A, 0x00]);
        buf.extend_from_slice(&version.to_le_bytes());
        write_fbx_node(
            &mut buf,
            &objects.name,
            &objects.props,
            &objects.children,
            is_64,
            compress_arrays,
        );
        write_fbx_node(
            &mut buf,
            &connections.name,
            &connections.props,
            &connections.children,
            is_64,
            compress_arrays,
        );
        buf.resize(buf.len() + if is_64 { 25 } else { 13 }, 0);
        buf
    }

    #[test]
    fn binary_fbx_v7400_uncompressed_and_v7500_zlib_compressed_with_model_transform() {
        let fbx74 = build_synthetic_binary_fbx(7400, false);
        let mesh74 = load_fbx_bytes(&fbx74).unwrap();
        assert_eq!(mesh74.positions.len(), 4);
        assert_eq!(mesh74.indices, vec![0, 1, 2, 0, 2, 3]);
        assert!((mesh74.bounds_min[0] - 5.0).abs() < 1e-4);
        assert!((mesh74.bounds_min[1] - 2.0).abs() < 1e-4);
        assert!((mesh74.bounds_max[0] - 7.0).abs() < 1e-4);

        let fbx75 = build_synthetic_binary_fbx(7500, true);
        let mesh75 = load_fbx_bytes(&fbx75).unwrap();
        assert_eq!(mesh75.positions, mesh74.positions);
        assert_eq!(mesh75.indices, mesh74.indices);
    }

    #[test]
    fn ascii_fbx_quad_with_normals_and_uvs() {
        let ascii = r#"
; FBX 7.4.0 project file
Objects:  {
    Geometry: 1001, "Geometry::Quad", "Mesh" {
        Vertices: *12 {
            a: 0,0,0, 1,0,0, 1,1,0, 0,1,0
        }
        PolygonVertexIndex: *4 {
            a: 0,1,2,-4
        }
        LayerElementNormal: 0 {
            MappingInformationType: "ByPolygonVertex"
            ReferenceInformationType: "Direct"
            Normals: *12 {
                a: 0,0,1, 0,0,1, 0,0,1, 0,0,1
            }
        }
        LayerElementUV: 0 {
            MappingInformationType: "ByPolygonVertex"
            ReferenceInformationType: "IndexToDirect"
            UV: *8 {
                a: 0,0, 1,0, 1,1, 0,1
            }
            UVIndex: *4 {
                a: 0,1,2,3
            }
        }
    }
}
"#;
        let mesh = load_fbx_bytes(ascii.as_bytes()).unwrap();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);
        assert!((mesh.uvs[0][0] - 0.0).abs() < 1e-5);
        assert!((mesh.uvs[0][1] - 1.0).abs() < 1e-5);
        assert!((mesh.uvs[2][1] - 0.0).abs() < 1e-5);
    }

    #[test]
    fn stl_binary_and_ascii_import() {
        let mut bin = vec![0u8; 80];
        bin.extend_from_slice(&1u32.to_le_bytes());
        for val in [0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&val.to_le_bytes());
        }
        bin.extend_from_slice(&0u16.to_le_bytes());
        let mesh_bin = load_stl_bytes(&bin).unwrap();
        assert_eq!(mesh_bin.positions.len(), 3);
        assert_eq!(mesh_bin.indices, vec![0, 1, 2]);
        assert!((mesh_bin.normals[0][1] - 1.0).abs() < 1e-5);

        let ascii = "\
solid tri
  facet normal 0 0 1
    outer loop
      vertex 0 0 0
      vertex 2 0 0
      vertex 0 2 0
    endloop
  endfacet
endsolid tri
";
        let mesh_ascii = load_stl_bytes(ascii.as_bytes()).unwrap();
        assert_eq!(mesh_ascii.positions.len(), 3);
        assert_eq!(mesh_ascii.bounds_min, [0.0, 0.0, -2.0]);
        assert_eq!(mesh_ascii.bounds_max, [2.0, 0.0, 0.0]);
    }

    #[test]
    fn ply_ascii_and_binary_little_endian() {
        let ascii = "\
ply
format ascii 1.0
element vertex 4
property float x
property float y
property float z
property float s
property float t
element face 1
property list uchar int vertex_indices
end_header
0 0 0 0 0
1 0 0 1 0
1 1 0 1 1
0 1 0 0 1
4 0 1 2 3
";
        let mesh_a = load_ply_bytes(ascii.as_bytes()).unwrap();
        assert_eq!(mesh_a.positions.len(), 4);
        assert_eq!(mesh_a.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh_a.uvs[2], [1.0, 0.0]);

        let header = "ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
        let mut bin = header.as_bytes().to_vec();
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in v {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        bin.push(3u8);
        for idx in [0i32, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let mesh_b = load_ply_bytes(&bin).unwrap();
        assert_eq!(mesh_b.positions.len(), 3);
        assert_eq!(mesh_b.indices, vec![0, 1, 2]);
    }

    #[test]
    fn dae_collada_polylist_and_z_up_conversion() {
        let dae = r##"<?xml version="1.0" encoding="utf-8"?>
<COLLADA version="1.4.1">
  <asset><up_axis>Z_UP</up_axis></asset>
  <library_geometries>
    <geometry id="Quad-mesh">
      <mesh>
        <source id="Quad-positions">
          <float_array id="Quad-positions-array" count="12">0 0 0 1 0 0 1 0 2 0 0 2</float_array>
          <technique_common><accessor source="#Quad-positions-array" count="4" stride="3"/></technique_common>
        </source>
        <vertices id="Quad-vertices">
          <input semantic="POSITION" source="#Quad-positions"/>
        </vertices>
        <polylist count="1">
          <input semantic="VERTEX" source="#Quad-vertices" offset="0"/>
          <vcount>4</vcount>
          <p>0 1 2 3</p>
        </polylist>
      </mesh>
    </geometry>
  </library_geometries>
</COLLADA>"##;
        let mesh = load_dae_str(dae).unwrap();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert!((mesh.bounds_max[1] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn off_quad_import() {
        let off = "\
OFF
4 1 0
0 0 0
2 0 0
2 2 0
0 2 0
4 0 1 2 3
";
        let mesh = load_off_str(off).unwrap();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh.bounds_max, [2.0, 2.0, 0.0]);
    }

    fn write_blend_block(out: &mut Vec<u8>, code: &[u8; 4], old_ptr: u64, count: u32, payload: &[u8]) {
        out.extend_from_slice(code);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&old_ptr.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(payload);
    }

    #[test]
    fn blend_synthetic_sdna_mesh_and_zstd_clear_error() {
        let zstd_err = load_blend_bytes(&[0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x00]).unwrap_err();
        assert!(zstd_err.contains("zstd"));

        let mut dna = Vec::new();
        dna.extend_from_slice(b"SDNA");
        let names = ["*mvert", "*mpoly", "*mloop", "co[3]", "loopstart", "totloop", "v"];
        dna.extend_from_slice(b"NAME");
        dna.extend_from_slice(&(names.len() as u32).to_le_bytes());
        for n in names {
            dna.extend_from_slice(n.as_bytes());
            dna.push(0);
        }
        while dna.len() % 4 != 0 {
            dna.push(0);
        }

        let types = ["float", "int", "MVert", "MPoly", "MLoop", "Mesh"];
        let tlens: [u16; 6] = [4, 4, 12, 8, 4, 24];
        dna.extend_from_slice(b"TYPE");
        dna.extend_from_slice(&(types.len() as u32).to_le_bytes());
        for t in types {
            dna.extend_from_slice(t.as_bytes());
            dna.push(0);
        }
        while dna.len() % 4 != 0 {
            dna.push(0);
        }

        dna.extend_from_slice(b"TLEN");
        for l in tlens {
            dna.extend_from_slice(&l.to_le_bytes());
        }
        while dna.len() % 4 != 0 {
            dna.push(0);
        }

        dna.extend_from_slice(b"STRC");
        dna.extend_from_slice(&4u32.to_le_bytes());
        for (ti, fields) in [
            (2u16, vec![(0u16, 3u16)]),
            (3u16, vec![(1u16, 4u16), (1u16, 5u16)]),
            (4u16, vec![(1u16, 6u16)]),
            (5u16, vec![(2u16, 0u16), (3u16, 1u16), (4u16, 2u16)]),
        ] {
            dna.extend_from_slice(&ti.to_le_bytes());
            dna.extend_from_slice(&(fields.len() as u16).to_le_bytes());
            for (ft, fn_i) in fields {
                dna.extend_from_slice(&ft.to_le_bytes());
                dna.extend_from_slice(&fn_i.to_le_bytes());
            }
        }

        let mut verts_payload = Vec::new();
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 3.0]] {
            for c in v {
                verts_payload.extend_from_slice(&c.to_le_bytes());
            }
        }
        let mut poly_payload = Vec::new();
        poly_payload.extend_from_slice(&0u32.to_le_bytes());
        poly_payload.extend_from_slice(&3u32.to_le_bytes());

        let mut loop_payload = Vec::new();
        for vi in [0u32, 1, 2] {
            loop_payload.extend_from_slice(&vi.to_le_bytes());
        }

        let mut me_payload = Vec::new();
        me_payload.extend_from_slice(&0x1000u64.to_le_bytes());
        me_payload.extend_from_slice(&0x2000u64.to_le_bytes());
        me_payload.extend_from_slice(&0x3000u64.to_le_bytes());

        let mut blend = Vec::new();
        blend.extend_from_slice(b"BLENDER-v306");
        write_blend_block(&mut blend, b"DATA", 0x1000, 3, &verts_payload);
        write_blend_block(&mut blend, b"DATA", 0x2000, 1, &poly_payload);
        write_blend_block(&mut blend, b"DATA", 0x3000, 3, &loop_payload);
        write_blend_block(&mut blend, b"ME\0\0", 0x4000, 1, &me_payload);
        write_blend_block(&mut blend, b"DNA1", 0, 1, &dna);
        write_blend_block(&mut blend, b"ENDB", 0, 0, &[]);

        let mesh = load_blend_bytes(&blend).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert!((mesh.bounds_max[1] - 3.0).abs() < 1e-4);
    }
    #[test]
    fn glb_extracts_embedded_texture_material_and_u16_uvs() {
        let mut bin = Vec::new();
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        for p in positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uv_offset = bin.len();
        let uvs_u16: [[u16; 2]; 3] = [[0, 0], [65535, 0], [0, 65535]];
        for uv in uvs_u16 {
            for c in uv {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uv_len = bin.len() - uv_offset;
        let idx_offset = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let img_offset = bin.len();
        let fake_png: [u8; 12] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        bin.extend_from_slice(&fake_png);
        let img_len = fake_png.len();
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{uv_offset},"byteLength":{uv_len}}},
                    {{"buffer":0,"byteOffset":{idx_offset},"byteLength":{idx_len}}},
                    {{"buffer":0,"byteOffset":{img_offset},"byteLength":{img_len}}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"VEC2","normalized":true}},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[{{"name":"wood_albedo","bufferView":3,"mimeType":"image/png"}}],
                "textures":[{{"source":0}}],
                "materials":[{{
                    "doubleSided":true,
                    "emissiveFactor":[0.25,0.5,0.75],
                    "pbrMetallicRoughness":{{
                        "baseColorFactor":[0.8,0.6,0.4,1.0],
                        "metallicFactor":0.3,
                        "roughnessFactor":0.7,
                        "baseColorTexture":{{"index":0}}
                    }}
                }}],
                "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
                "nodes":[{{"mesh":0}}],
                "scenes":[{{"nodes":[0]}}],
                "scene":0
            }}"#,
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
        glb.extend_from_slice(&bin);

        let mut mesh = load_glb_bytes(&glb).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.uvs.len(), 3);
        assert!((mesh.uvs[1][0] - 1.0).abs() < 1e-4);
        assert!((mesh.uvs[2][1] - 1.0).abs() < 1e-4);
        assert_eq!(mesh.embedded_textures.len(), 1);
        assert_eq!(mesh.embedded_textures[0].name, "wood_albedo");
        assert_eq!(mesh.embedded_textures[0].extension, "png");
        assert_eq!(mesh.embedded_textures[0].bytes, fake_png);

        let mat = mesh.material.as_ref().unwrap();
        assert!(mat.double_sided);
        assert_eq!(mat.albedo_tex_index, Some(0));
        assert!((mat.metallic - 0.3).abs() < 1e-5);
        assert!((mat.roughness - 0.7).abs() < 1e-5);
        assert!((mat.base_color[0] - 0.8).abs() < 1e-5);
        assert!((mat.emissive[1] - 0.5).abs() < 1e-5);

        mesh.normalize_for_editor();
        assert_eq!(mesh.embedded_textures.len(), 1);
        assert!(mesh.material.is_some());
        assert_eq!(mesh.uvs.len(), mesh.positions.len());
    }

    #[test]
    fn gltf_extracts_data_uri_image_and_external_rel_path() {
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let bin_b64 = encode_base64_for_test(&bin);
        let jpeg_b64 = encode_base64_for_test(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]);

        let gltf = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"uri":"data:application/octet-stream;base64,{bin_b64}","byteLength":{}}}],
                "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}}],
                "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],
                "images":[
                    {{"uri":"data:image/jpeg;base64,{jpeg_b64}"}},
                    {{"uri":"textures/normal_map.png"}}
                ],
                "textures":[{{"source":0}},{{"source":1}}],
                "materials":[{{
                    "pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}},
                    "normalTexture":{{"index":1}}
                }}],
                "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}]
            }}"#,
            bin.len(),
            bin.len()
        );

        let mesh = load_gltf_str(&gltf, None).unwrap();
        assert_eq!(mesh.uvs.len(), 3);
        assert_eq!(mesh.embedded_textures.len(), 1);
        assert_eq!(mesh.embedded_textures[0].extension, "jpg");
        let mat = mesh.material.as_ref().unwrap();
        assert_eq!(mat.albedo_tex_index, Some(0));
        assert_eq!(mat.normal_tex_index, None);
        assert_eq!(mat.normal_rel_path.as_deref(), Some("textures/normal_map.png"));
    }

    #[test]
    fn obj_loads_companion_mtl_and_embedded_textures() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_obj_mtl_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tex")).unwrap();

        let fake_png: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        std::fs::write(dir.join("tex/brick.png"), fake_png).unwrap();
        std::fs::write(
            dir.join("house.mtl"),
            "newmtl BrickMat
Kd 0.9 0.4 0.2
Ke 0.1 0.0 0.0
Pr 0.65
Pm 0.15
map_Kd tex/brick.png
map_Bump -bm 1.0 tex/brick_n.png
map_Pr tex/brick_r.png
map_Ke tex/brick_e.png
",
        )
        .unwrap();
        let obj_path = dir.join("house.obj");
        std::fs::write(
            &obj_path,
            "mtllib house.mtl
usemtl BrickMat
v 0 0 0
v 1 0 0
v 0 1 0
vt 0 0
vt 1 0
vt 0 1
f 1/1 2/2 3/3
",
        )
        .unwrap();

        let mesh = load_obj_file(&obj_path).unwrap();
        let mat = mesh.material.as_ref().unwrap();
        assert!((mat.base_color[0] - 0.9).abs() < 1e-5);
        assert!((mat.roughness - 0.65).abs() < 1e-5);
        assert!((mat.metallic - 0.15).abs() < 1e-5);
        assert!((mat.emissive[0] - 0.1).abs() < 1e-5);
        assert_eq!(mat.albedo_rel_path.as_deref(), Some("tex/brick.png"));
        assert_eq!(mat.normal_rel_path.as_deref(), Some("tex/brick_n.png"));
        assert_eq!(mat.roughness_rel_path.as_deref(), Some("tex/brick_r.png"));
        assert_eq!(mat.orm_rel_path, None);
        assert_eq!(mat.emissive_rel_path.as_deref(), Some("tex/brick_e.png"));
        assert_eq!(mat.albedo_tex_index, Some(0));
        assert_eq!(mesh.embedded_textures.len(), 1);
        assert_eq!(mesh.embedded_textures[0].extension, "png");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn glb_scene_multi_node_multi_material_lights_extras_and_packed_ao() {
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let tex0_off = bin.len();
        let fake_png_a: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        bin.extend_from_slice(&fake_png_a);
        let tex1_off = bin.len();
        let fake_png_b: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0B];
        bin.extend_from_slice(&fake_png_b);
        let tex2_off = bin.len();
        bin.extend_from_slice(&fake_png_a);

        let rot_y_90 = Quat::from_rotation_y(FRAC_PI_2);
        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "extensionsUsed":["KHR_lights_punctual","KHR_materials_emissive_strength"],
                "extensions":{{
                    "KHR_lights_punctual":{{
                        "lights":[
                            {{"name":"LampPoint","type":"point","color":[1.0,0.9,0.7],"intensity":12.0,"range":18.0}},
                            {{"name":"StageSpot","type":"spot","color":[0.4,0.6,1.0],"intensity":25.0,"range":30.0,"spot":{{"innerConeAngle":0.2,"outerConeAngle":0.6}}}}
                        ]
                    }}
                }},
                "scene":0,
                "scenes":[{{"nodes":[0]}}],
                "nodes":[
                    {{"name":"RootPivot","translation":[2.0,1.0,-3.0],"rotation":[{},{},{},{}],"scale":[1.0,2.0,1.0],"children":[1,2,3],"extras":{{"tag":"building","floors":3}}}},
                    {{"name":"BodyMesh","translation":[0.0,0.5,0.0],"mesh":0,"extras":{{"role":"hull"}}}},
                    {{"name":"LampNode","translation":[0.0,4.0,0.0],"extensions":{{"KHR_lights_punctual":{{"light":0}}}}}},
                    {{"name":"SpotNode","translation":[3.0,5.0,0.0],"extensions":{{"KHR_lights_punctual":{{"light":1}}}}}}
                ],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":{}}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[
                    {{"name":"orm_shared","mimeType":"image/png","bufferView":2}},
                    {{"name":"leaf_alpha","mimeType":"image/png","bufferView":3}},
                    {{"name":"orm_dup","mimeType":"image/png","bufferView":4}}
                ],
                "textures":[
                    {{"source":0}},
                    {{"source":1}},
                    {{"source":2}}
                ],
                "materials":[
                    {{
                        "name":"PackedMetal",
                        "pbrMetallicRoughness":{{"baseColorFactor":[0.8,0.7,0.6,0.9],"metallicFactor":0.9,"roughnessFactor":0.3,"metallicRoughnessTexture":{{"index":0}}}},
                        "occlusionTexture":{{"index":2,"strength":0.75}},
                        "emissiveFactor":[1.0,0.5,0.0],
                        "extensions":{{"KHR_materials_emissive_strength":{{"emissiveStrength":4.5}}}},
                        "extras":{{"surface":"metal"}}
                    }},
                    {{
                        "name":"FoliageMask",
                        "pbrMetallicRoughness":{{"baseColorFactor":[0.2,0.8,0.2,1.0],"baseColorTexture":{{"index":1}}}},
                        "alphaMode":"MASK",
                        "alphaCutoff":0.42,
                        "doubleSided":true
                    }}
                ],
                "meshes":[
                    {{
                        "name":"MultiPart",
                        "extras":{{"mesh_hint":"static","role":"fallback_ignored"}},
                        "primitives":[
                            {{"attributes":{{"POSITION":0}},"indices":1,"material":0}},
                            {{"attributes":{{"POSITION":0}},"indices":1,"material":1}}
                        ]
                    }}
                ]
            }}"#,
            rot_y_90.x,
            rot_y_90.y,
            rot_y_90.z,
            rot_y_90.w,
            bin.len(),
            pos_len,
            pos_len,
            tex0_off,
            tex1_off,
            tex2_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "TestAsset").unwrap();

        assert_eq!(scene.root_name, "TestAsset");
        assert_eq!(scene.nodes.len(), 4);
        assert_eq!(scene.submeshes.len(), 2);
        assert_eq!(scene.materials.len(), 2);
        assert_eq!(scene.textures.len(), 2);
        assert_eq!(scene.lights.len(), 2);

        let root_node = &scene.nodes[0];
        assert_eq!(root_node.name, "RootPivot");
        assert_eq!(root_node.parent, None);
        assert_eq!(root_node.translation, [2.0, 1.0, -3.0]);
        assert!((root_node.rotation_deg[1] - 90.0).abs() < 1e-3);
        assert_eq!(root_node.scale, [1.0, 2.0, 1.0]);
        assert_eq!(root_node.custom_properties.get("tag").map(String::as_str), Some("building"));
        assert_eq!(root_node.custom_properties.get("floors").map(String::as_str), Some("3"));

        let body_node = &scene.nodes[1];
        assert_eq!(body_node.parent, Some(0));
        assert_eq!(body_node.submesh_indices, vec![0, 1]);
        assert_eq!(body_node.custom_properties.get("role").map(String::as_str), Some("hull"));
        assert_eq!(body_node.custom_properties.get("mesh_hint").map(String::as_str), Some("static"));

        assert_eq!(scene.submeshes[0].material_index, Some(0));
        assert_eq!(scene.submeshes[1].material_index, Some(1));
        assert_eq!(scene.submeshes[0].pivot_offset, [0.5, 0.5, 0.0]);
        assert_eq!(scene.submeshes[0].mesh.positions[0], [-0.5, -0.5, 0.0]);
        assert_eq!(scene.submeshes[0].mesh.positions[1], [0.5, -0.5, 0.0]);

        let m0 = &scene.materials[0];
        assert_eq!(m0.name, "PackedMetal");
        assert!((m0.opacity - 0.9).abs() < 1e-5);
        assert_eq!(m0.alpha_mode, 0);
        assert_eq!(m0.orm_tex_index, Some(0));
        assert_eq!(m0.occlusion_tex_index, Some(0));
        assert!((m0.occlusion_strength - 0.75).abs() < 1e-5);
        assert!(m0.has_packed_ao);
        assert!((m0.emissive_strength - 4.5).abs() < 1e-5);
        assert_eq!(m0.custom_properties.get("surface").map(String::as_str), Some("metal"));

        let m1 = &scene.materials[1];
        assert_eq!(m1.name, "FoliageMask");
        assert_eq!(m1.alpha_mode, 1);
        assert!((m1.alpha_cutoff - 0.42).abs() < 1e-5);
        assert!(!m1.has_packed_ao);
        assert!(m1.double_sided);

        assert_eq!(scene.nodes[2].light_index, Some(0));
        assert_eq!(scene.nodes[3].light_index, Some(1));
        assert_eq!(scene.lights[0].kind, ImportedLightKind::Point);
        assert!((scene.lights[0].intensity - 12.0).abs() < 1e-5);
        assert!((scene.lights[0].range - 18.0).abs() < 1e-5);
        assert_eq!(scene.lights[1].kind, ImportedLightKind::Spot);
        assert!((scene.lights[1].inner_cone_deg - 0.2f32.to_degrees()).abs() < 1e-3);
        assert!((scene.lights[1].outer_cone_deg - 0.6f32.to_degrees()).abs() < 1e-3);
    }

    #[test]
    fn obj_scene_multi_group_multi_material_and_uv_v_flip() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_obj_scene_multi_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let fake_png: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        std::fs::write(dir.join("shared.png"), fake_png).unwrap();
        std::fs::write(dir.join("shared_copy.png"), fake_png).unwrap();
        std::fs::write(
            dir.join("multi.mtl"),
            "newmtl Wood
Kd 0.6 0.3 0.1
map_Kd shared.png

newmtl Glass
Kd 0.8 0.9 1.0
d 0.4
map_Kd shared_copy.png
",
        )
        .unwrap();

        let obj_path = dir.join("cabin.obj");
        std::fs::write(
            &obj_path,
            "mtllib multi.mtl
v 0 0 0
v 2 0 0
v 0 2 0
v 2 2 0
vt 0.25 0.2
vt 0.75 0.2
vt 0.25 0.9
vt 0.75 0.9
o Walls
usemtl Wood
f 1/1 2/2 3/3
o Windows
usemtl Glass
f 2/2 4/4 3/3
",
        )
        .unwrap();

        let mut progress_steps = Vec::new();
        let scene = load_model_scene_with_progress(&obj_path, |p, _| {
            progress_steps.push(p);
        })
        .unwrap();

        assert!(!progress_steps.is_empty());
        assert!((progress_steps.last().copied().unwrap_or(0.0) - 1.0).abs() < 1e-5);
        assert_eq!(scene.root_name, "cabin");
        assert_eq!(scene.nodes.len(), 2);
        assert_eq!(scene.submeshes.len(), 2);
        assert_eq!(scene.materials.len(), 2);
        assert_eq!(scene.textures.len(), 1);

        assert_eq!(scene.nodes[0].name, "Walls");
        assert_eq!(scene.nodes[1].name, "Windows");
        assert_eq!(scene.submeshes[0].material_index, Some(0));
        assert_eq!(scene.submeshes[1].material_index, Some(1));
        assert_eq!(scene.materials[0].name, "Wood");
        assert_eq!(scene.materials[1].name, "Glass");
        assert!((scene.materials[1].opacity - 0.4).abs() < 1e-5);
        assert_eq!(scene.materials[1].alpha_mode, 2);
        assert_eq!(scene.materials[0].albedo_tex_index, Some(0));
        assert_eq!(scene.materials[1].albedo_tex_index, Some(0));

        assert!((scene.submeshes[0].mesh.uvs[0][0] - 0.25).abs() < 1e-5);
        assert!((scene.submeshes[0].mesh.uvs[0][1] - 0.8).abs() < 1e-5);
        assert!((scene.submeshes[0].mesh.uvs[2][1] - 0.1).abs() < 1e-5);

        let legacy_mesh = load_obj_file(&obj_path).unwrap();
        assert!((legacy_mesh.uvs[0][1] - 0.8).abs() < 1e-5);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_gltf_scene_wraps_single_node_and_computes_root_scale_offset() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_off_scene_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let off_path = dir.join("giant_tower.off");
        std::fs::write(
            &off_path,
            "OFF
3 1 0
100.0 10.0 50.0
120.0 10.0 50.0
100.0 30.0 50.0
3 0 1 2
",
        )
        .unwrap();

        let scene = load_model_scene(&off_path).unwrap();
        assert_eq!(scene.root_name, "giant_tower");
        assert_eq!(scene.nodes.len(), 1);
        assert_eq!(scene.submeshes.len(), 1);
        assert_eq!(scene.bounds_min, [100.0, 10.0, 50.0]);
        assert_eq!(scene.bounds_max, [120.0, 30.0, 50.0]);
        assert!((scene.root_scale - 1.0).abs() < 1e-5);
        assert!((scene.root_offset[0] - (-110.0)).abs() < 1e-4);
        assert!((scene.root_offset[1] - (-10.0)).abs() < 1e-4);
        assert!((scene.root_offset[2] - (-50.0)).abs() < 1e-4);
        assert_eq!(scene.submeshes[0].mesh.positions[0], [100.0, 10.0, 50.0]);

        let _ = std::fs::remove_dir_all(&dir);
    }


    #[test]
    fn gltf_khr_texture_transform_and_texcoord_1_bake_into_submesh_uvs() {
        let mut bin: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let uv0_off = bin.len();
        for f in [0.25f32, 0.5, 1.0, 0.0, 0.0, 1.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let uv1_off = bin.len();
        for f in [0.5f32, 0.25, 0.0, 1.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let tex_off = bin.len();
        let fake_png: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        bin.extend_from_slice(&fake_png);

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "extensionsUsed":["KHR_texture_transform"],
                "scene":0,
                "scenes":[{{"nodes":[0,1,2]}}],
                "nodes":[
                    {{"name":"Planks","mesh":0}},
                    {{"name":"RotatedTC1","mesh":1}},
                    {{"name":"FallbackNormalTf","mesh":2}}
                ],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}},
                    {{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}},
                    {{"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[{{"name":"wood","mimeType":"image/png","bufferView":4}}],
                "textures":[{{"source":0}}],
                "materials":[
                    {{
                        "name":"WoodPlanks",
                        "pbrMetallicRoughness":{{
                            "baseColorTexture":{{
                                "index":0,
                                "extensions":{{
                                    "KHR_texture_transform":{{
                                        "offset":[0.1,0.2],
                                        "scale":[4.0,2.0]
                                    }}
                                }}
                            }}
                        }}
                    }},
                    {{
                        "name":"RotatedMat",
                        "pbrMetallicRoughness":{{
                            "baseColorTexture":{{
                                "index":0,
                                "texCoord":0,
                                "extensions":{{
                                    "KHR_texture_transform":{{
                                        "offset":[1.0,-1.0],
                                        "rotation":{},
                                        "scale":[2.0,4.0],
                                        "texCoord":1
                                    }}
                                }}
                            }}
                        }}
                    }},
                    {{
                        "name":"NormalOnlyTf",
                        "normalTexture":{{
                            "index":0,
                            "extensions":{{
                                "KHR_texture_transform":{{
                                    "offset":[0.5,0.25],
                                    "scale":[3.0,3.0],
                                    "texCoord":1
                                }}
                            }}
                        }}
                    }}
                ],
                "meshes":[
                    {{"name":"M0","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":3,"material":0}}]}},
                    {{"name":"M1","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1,"TEXCOORD_1":2}},"indices":3,"material":1}}]}},
                    {{"name":"M2","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":3,"material":2}}]}}
                ]
            }}"#,
            bin.len(),
            uv0_off,
            uv1_off,
            idx_off,
            tex_off,
            FRAC_PI_2,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "TransformTest").unwrap();

        let uv0_m0 = scene.submeshes[0].mesh.uvs[0];
        assert!((uv0_m0[0] - (0.25 * 4.0 + 0.1)).abs() < 1e-5, "got {uv0_m0:?}");
        assert!((uv0_m0[1] - (0.5 * 2.0 + 0.2)).abs() < 1e-5, "got {uv0_m0:?}");

        let uv0_m1 = scene.submeshes[1].mesh.uvs[0];
        assert!((uv0_m1[0] - 2.0).abs() < 1e-4, "got {uv0_m1:?}");
        assert!((uv0_m1[1] - (-2.0)).abs() < 1e-4, "got {uv0_m1:?}");

        let uv0_m2 = scene.submeshes[2].mesh.uvs[0];
        assert!((uv0_m2[0] - (0.25 * 3.0 + 0.5)).abs() < 1e-5, "got {uv0_m2:?}");
        assert!((uv0_m2[1] - (0.5 * 3.0 + 0.25)).abs() < 1e-5, "got {uv0_m2:?}");
    }

    #[test]
    fn gltf_off_center_submesh_pivot_recentering_preserves_exact_world_positions() {
        let orig_verts: [[f32; 3]; 3] = [
            [10.0, 2.0, -4.0],
            [12.0, 2.0, -4.0],
            [10.0, 6.0, -2.0],
        ];
        let mut bin: Vec<u8> = Vec::new();
        for v in &orig_verts {
            for f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let chair_rot = Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_4);
        let chair_t = Vec3::new(3.0, -1.0, 5.0);
        let chair_s = Vec3::new(2.0, 0.5, 3.0);

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "scene":0,
                "scenes":[{{"nodes":[0,1]}}],
                "nodes":[
                    {{
                        "name":"adirondack_chair_1",
                        "translation":[{},{},{}],
                        "rotation":[{},{},{},{}],
                        "scale":[{},{},{}],
                        "mesh":0
                    }},
                    {{
                        "name":"parent_with_mesh",
                        "translation":[1.0,2.0,3.0],
                        "mesh":1,
                        "children":[2]
                    }},
                    {{
                        "name":"grandchild_empty",
                        "translation":[0.0,5.0,0.0]
                    }}
                ],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "meshes":[
                    {{"name":"ChairMesh","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}},
                    {{"name":"ParentMesh","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}
                ]
            }}"#,
            chair_t.x,
            chair_t.y,
            chair_t.z,
            chair_rot.x,
            chair_rot.y,
            chair_rot.z,
            chair_rot.w,
            chair_s.x,
            chair_s.y,
            chair_s.z,
            bin.len(),
            idx_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "CabinScene").unwrap();

        let chair_node = &scene.nodes[0];
        let chair_sub = &scene.submeshes[chair_node.submesh_indices[0]];
        assert_eq!(chair_sub.pivot_offset, [0.0, 0.0, 0.0]);
        let chair_center = [
            (chair_sub.mesh.bounds_min[0] + chair_sub.mesh.bounds_max[0]) * 0.5,
            (chair_sub.mesh.bounds_min[1] + chair_sub.mesh.bounds_max[1]) * 0.5,
            (chair_sub.mesh.bounds_min[2] + chair_sub.mesh.bounds_max[2]) * 0.5,
        ];
        assert!(chair_center[0].abs() < 1e-5);
        assert!(chair_center[1].abs() < 1e-5);
        assert!(chair_center[2].abs() < 1e-5);

        let new_q = euler_yxz_deg_to_quat(chair_node.rotation_deg);
        let new_t = Vec3::from(chair_node.translation);
        let new_s = Vec3::from(chair_node.scale);
        for (i, &orig_v) in orig_verts.iter().enumerate() {
            let expected_w = chair_t + chair_rot * (chair_s * Vec3::from(orig_v));
            let actual_w = new_t + new_q * (new_s * Vec3::from(chair_sub.mesh.positions[i]));
            assert!(
                (expected_w - actual_w).length() < 1e-4,
                "vertex {i}: expected {expected_w:?}, got {actual_w:?}"
            );
        }

        let parent_node = &scene.nodes[1];
        assert_eq!(parent_node.translation, [1.0, 2.0, 3.0]);
        let parent_sub = &scene.submeshes[parent_node.submesh_indices[0]];
        assert_eq!(parent_sub.pivot_offset, [11.0, 4.0, -3.0]);
        for (i, &orig_v) in orig_verts.iter().enumerate() {
            let p = parent_sub.mesh.positions[i];
            let reconstructed = [
                p[0] + parent_sub.pivot_offset[0],
                p[1] + parent_sub.pivot_offset[1],
                p[2] + parent_sub.pivot_offset[2],
            ];
            assert!((reconstructed[0] - orig_v[0]).abs() < 1e-5);
            assert!((reconstructed[1] - orig_v[1]).abs() < 1e-5);
            assert!((reconstructed[2] - orig_v[2]).abs() < 1e-5);
        }
    }

    fn encode_base64_for_test(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0];
            let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
            out.push(TABLE[(b0 >> 2) as usize] as char);
            out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
            if chunk.len() > 1 {
                out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(TABLE[(b2 & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    #[test]
    fn gltf_spec_gloss_separate_occlusion_and_sampler_modes() {
        let mut bin = Vec::new();
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for v in &verts {
            for &f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let uv0_off = bin.len();
        let uvs0: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        for u in &uvs0 {
            for &f in u {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let uv1_off = bin.len();
        let uvs1: [[f32; 2]; 3] = [[0.5, 0.5], [1.0, 0.5], [0.5, 1.0]];
        for u in &uvs1 {
            for &f in u {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for idx in [0u16, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let tex0_off = bin.len();
        let png0: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bin.extend_from_slice(&png0);
        let tex1_off = bin.len();
        let png1: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0B];
        bin.extend_from_slice(&png1);
        let tex2_off = bin.len();
        let png2: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0C];
        bin.extend_from_slice(&png2);

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}},
                    {{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}},
                    {{"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[
                    {{"bufferView":4,"mimeType":"image/png","name":"diff"}},
                    {{"bufferView":5,"mimeType":"image/png","name":"mr"}},
                    {{"bufferView":6,"mimeType":"image/png","name":"ao_only"}}
                ],
                "samplers":[
                    {{"wrapS":33071,"wrapT":33648,"magFilter":9728,"minFilter":9984}},
                    {{"wrapS":10497,"wrapT":10497,"magFilter":9729,"minFilter":9987}}
                ],
                "textures":[
                    {{"source":0,"sampler":0}},
                    {{"source":1,"sampler":1}},
                    {{"source":2,"sampler":1}}
                ],
                "materials":[
                    {{
                        "name":"SpecGlossMat",
                        "extensions":{{
                            "KHR_materials_pbrSpecularGlossiness":{{
                                "diffuseFactor":[0.8,0.4,0.2,0.75],
                                "glossinessFactor":0.6,
                                "specularFactor":[0.1,0.1,0.1],
                                "diffuseTexture":{{
                                    "index":0,
                                    "texCoord":1,
                                    "extensions":{{
                                        "KHR_texture_transform":{{"offset":[0.25,0.5],"scale":[2.0,2.0]}}
                                    }}
                                }}
                            }}
                        }}
                    }},
                    {{
                        "name":"SeparateAoMat",
                        "pbrMetallicRoughness":{{
                            "baseColorFactor":[0.9,0.9,0.9,1.0],
                            "metallicRoughnessTexture":{{"index":1}}
                        }},
                        "occlusionTexture":{{"index":2,"strength":0.65}}
                    }},
                    {{
                        "name":"SpecGlossMetal",
                        "extensions":{{
                            "KHR_materials_pbrSpecularGlossiness":{{
                                "diffuseFactor":[0.05,0.05,0.05,1.0],
                                "glossinessFactor":0.9,
                                "specularFactor":[0.95,0.85,0.6]
                            }}
                        }}
                    }}
                ],
                "meshes":[
                    {{"name":"M0","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1,"TEXCOORD_1":2}},"indices":3,"material":0}}]}},
                    {{"name":"M1","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":3,"material":1}}]}},
                    {{"name":"M2","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":3,"material":2}}]}}
                ]
            }}"#,
            bin.len(),
            uv0_off,
            uv1_off,
            idx_off,
            tex0_off,
            tex1_off,
            tex2_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "SpecGlossAoSampler").unwrap();
        assert_eq!(scene.materials.len(), 3);

        let m0 = &scene.materials[0];
        assert!((m0.base_color[0] - 0.8).abs() < 1e-5);
        assert!((m0.base_color[1] - 0.4).abs() < 1e-5);
        assert!((m0.base_color[2] - 0.2).abs() < 1e-5);
        assert!((m0.opacity - 0.75).abs() < 1e-5);
        assert!((m0.roughness - 0.4).abs() < 1e-5);
        assert!((m0.metallic - 0.0).abs() < 1e-5);
        assert_eq!(m0.albedo_tex_index, Some(0));
        assert_eq!(m0.uv_tex_coord, 1);
        assert!(m0.uv_transform.is_some());
        assert_eq!(m0.wrap_u, ImportedWrapMode::ClampToEdge);
        assert_eq!(m0.wrap_v, ImportedWrapMode::MirroredRepeat);
        assert_eq!(m0.filter, ImportedFilterMode::Nearest);
        let uv0_m0 = scene.submeshes[0].mesh.uvs[0];
        assert!((uv0_m0[0] - (0.5 * 2.0 + 0.25)).abs() < 1e-5);
        assert!((uv0_m0[1] - (0.5 * 2.0 + 0.5)).abs() < 1e-5);

        let m1 = &scene.materials[1];
        assert_eq!(m1.orm_tex_index, Some(1));
        assert_eq!(m1.occlusion_tex_index, Some(2));
        assert_ne!(m1.occlusion_tex_index, m1.orm_tex_index);
        assert!(!m1.has_packed_ao);
        assert!((m1.occlusion_strength - 0.65).abs() < 1e-5);
        assert_eq!(m1.wrap_u, ImportedWrapMode::Repeat);
        assert_eq!(m1.wrap_v, ImportedWrapMode::Repeat);
        assert_eq!(m1.filter, ImportedFilterMode::Linear);

        let m2 = &scene.materials[2];
        assert!((m2.roughness - 0.1).abs() < 1e-5);
        assert!(m2.metallic > 0.8);
        assert!(m2.custom_properties.contains_key("khr_specular_factor"));
    }

    #[test]
    fn gltf_imports_normal_scale_unlit_and_vertex_colors() {
        let mut bin = Vec::new();
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for p in positions {
            for v in p {
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        let col_off = bin.len();
        let colors: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for c in colors {
            for v in c {
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let tex_off = bin.len();
        let png = [
            0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        bin.extend_from_slice(&png);
        let tex_len = png.len();
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":{}}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[{{"bufferView":3,"mimeType":"image/png"}}],
                "textures":[{{"source":0}}],
                "materials":[
                    {{
                        "name":"ScaledNormal",
                        "normalTexture":{{"index":0,"scale":2.25}},
                        "extensions":{{"KHR_materials_unlit":{{}}}}
                    }}
                ],
                "meshes":[{{
                    "name":"ColorTri",
                    "primitives":[{{
                        "attributes":{{"POSITION":0,"COLOR_0":1}},
                        "indices":2,
                        "material":0
                    }}]
                }}],
                "nodes":[{{"name":"N0","mesh":0}}],
                "scenes":[{{"nodes":[0]}}],
                "scene":0
            }}"#,
            bin.len(),
            col_off,
            idx_off,
            tex_off,
            tex_len,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "NormalUnlitColor").unwrap();
        assert_eq!(scene.materials.len(), 1);
        let mat = &scene.materials[0];
        assert!((mat.normal_scale - 2.25).abs() < 1e-5);
        assert!(mat.unlit);
        assert_eq!(scene.submeshes.len(), 1);
        assert_eq!(scene.submeshes[0].mesh.colors.len(), 3);
        assert_eq!(scene.submeshes[0].mesh.colors[0], [1.0, 0.0, 0.0]);
        assert_eq!(scene.submeshes[0].mesh.colors[1], [0.0, 1.0, 0.0]);
        assert_eq!(scene.submeshes[0].mesh.colors[2], [0.0, 0.0, 1.0]);

        let merged = load_glb_bytes(&glb).unwrap();
        assert_eq!(merged.colors.len(), 3);
        assert_eq!(merged.colors[2], [0.0, 0.0, 1.0]);
        let m = merged.material.unwrap();
        assert!((m.normal_scale - 2.25).abs() < 1e-5);
        assert!(m.unlit);
    }

    #[test]
    fn gltf_bind_pose_skinning_transforms_vertices_and_ignores_mesh_node_transform() {
        let mut bin = Vec::new();
        let positions = [[1.0f32, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
        for p in positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_off = bin.len();
        for _ in 0..3 {
            for c in [1.0f32, 0.0, 0.0] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let joints_off = bin.len();
        for _ in 0..3 {
            bin.extend_from_slice(&[0u8, 0, 0, 0]);
        }
        let weights_off = bin.len();
        for _ in 0..3 {
            for c in [1.0f32, 0.0, 0.0, 0.0] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let ibm_off = bin.len();
        let ibm = Mat4::from_translation(Vec3::new(-1.0, 0.0, 0.0));
        for c in ibm.to_cols_array() {
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let rot_y_90 = Quat::from_rotation_y(FRAC_PI_2);
        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "scene":0,
                "scenes":[{{"nodes":[0,2]}}],
                "nodes":[
                    {{"name":"OuterParent","translation":[100.0,0.0,0.0],"children":[1]}},
                    {{"name":"SkinnedBody","translation":[0.0,50.0,0.0],"mesh":0,"skin":0}},
                    {{"name":"Joint0","translation":[10.0,2.0,0.0],"rotation":[{},{},{},{}]}}
                ],
                "skins":[{{"joints":[2],"inverseBindMatrices":4}}],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":12}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":64}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5121,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5126,"count":1,"type":"MAT4"}},
                    {{"bufferView":5,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "meshes":[{{
                    "name":"BodyMesh",
                    "primitives":[{{
                        "attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}},
                        "indices":5
                    }}]
                }}]
            }}"#,
            rot_y_90.x,
            rot_y_90.y,
            rot_y_90.z,
            rot_y_90.w,
            bin.len(),
            norm_off,
            joints_off,
            weights_off,
            ibm_off,
            idx_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "SkinnedHero").unwrap();
        let skinned_node = scene
            .nodes
            .iter()
            .find(|n| n.name == "SkinnedBody")
            .unwrap();
        assert_eq!(skinned_node.parent, None);
        assert_eq!(skinned_node.rotation_deg, [0.0, 0.0, 0.0]);
        assert_eq!(skinned_node.scale, [1.0, 1.0, 1.0]);

        let sub = &scene.submeshes[skinned_node.submesh_indices[0]];
        let expected_world = [
            Vec3::new(10.0, 2.0, 0.0),
            Vec3::new(10.0, 2.0, -1.0),
            Vec3::new(10.0, 3.0, 0.0),
        ];
        for (i, exp) in expected_world.iter().enumerate() {
            let p = Vec3::from(skinned_node.translation) + Vec3::from(sub.mesh.positions[i]);
            assert!((p - *exp).length() < 1e-4);
        }
        assert!((Vec3::from(sub.mesh.normals[0]) - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4);

        let merged = load_glb_bytes(&glb).unwrap();
        for (i, exp) in expected_world.iter().enumerate() {
            assert!((Vec3::from(merged.positions[i]) - *exp).length() < 1e-4);
        }
        assert!((Vec3::from(merged.normals[0]) - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4);
    }

    #[test]
    fn gltf_sparse_bufferviewless_accessor_and_sheared_matrix_decomposition() {
        let mut bin = Vec::new();
        let sparse_idx_off = bin.len();
        for i in [1u16, 2u16] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let sparse_val_off = bin.len();
        for p in [[2.0f32, 0.0, 0.0], [0.0, 3.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "scene":0,
                "scenes":[{{"nodes":[0,1]}}],
                "nodes":[
                    {{
                        "name":"SparseMesh",
                        "mesh":0,
                        "matrix":[2.0,0.0,0.0,0.0, 1.0,3.0,0.0,0.0, 0.0,0.0,4.0,0.0, 5.0,6.0,7.0,1.0]
                    }},
                    {{
                        "name":"ZeroHelper",
                        "matrix":[0.0,0.0,0.0,0.0, 0.0,0.0,0.0,0.0, 0.0,0.0,0.0,0.0, 1.0,2.0,3.0,1.0]
                    }}
                ],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":{},"byteLength":4}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}}
                ],
                "accessors":[
                    {{
                        "componentType":5126,
                        "count":3,
                        "type":"VEC3",
                        "sparse":{{
                            "count":2,
                            "indices":{{"bufferView":0,"componentType":5123}},
                            "values":{{"bufferView":1}}
                        }}
                    }},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "meshes":[{{
                    "primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]
                }}]
            }}"#,
            bin.len(),
            sparse_idx_off,
            sparse_val_off,
            idx_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "SparseSheared").unwrap();
        let mesh_node = scene.nodes.iter().find(|n| n.name == "SparseMesh").unwrap();
        assert!(mesh_node.rotation_deg.iter().all(|v| v.is_finite()));
        assert!((mesh_node.scale[0] - 2.0).abs() < 1e-4);
        assert!((mesh_node.scale[1] - 3.0).abs() < 1e-4);
        assert!((mesh_node.scale[2] - 4.0).abs() < 1e-4);

        let zero_node = scene.nodes.iter().find(|n| n.name == "ZeroHelper").unwrap();
        assert_eq!(zero_node.scale, [0.0, 0.0, 0.0]);
        assert_eq!(zero_node.translation, [1.0, 2.0, 3.0]);

        let sub = &scene.submeshes[mesh_node.submesh_indices[0]];
        let p0 = Vec3::from(sub.mesh.positions[0]);
        let p1 = Vec3::from(sub.mesh.positions[1]);
        let p2 = Vec3::from(sub.mesh.positions[2]);
        assert!(((p1 - p0) - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-4);
        assert!(((p2 - p0) - Vec3::new(0.0, 3.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn gltf_basisu_and_specular_glossiness_texture_fallbacks() {
        let mut bin = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let img0_off = bin.len();
        let fake_ktx: [u8; 8] = [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB];
        bin.extend_from_slice(&fake_ktx);
        let img1_off = bin.len();
        let fake_png: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        bin.extend_from_slice(&fake_png);

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "scene":0,
                "scenes":[{{"nodes":[0]}}],
                "nodes":[{{"name":"SpecNode","mesh":0}}],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "images":[
                    {{"bufferView":2,"mimeType":"image/ktx2"}},
                    {{"bufferView":3,"mimeType":"image/png"}}
                ],
                "textures":[
                    {{"extensions":{{"KHR_texture_basisu":{{"source":0}}}}}},
                    {{"source":1}}
                ],
                "materials":[{{
                    "name":"SpecMat",
                    "extensions":{{
                        "KHR_materials_pbrSpecularGlossiness":{{
                            "diffuseTexture":{{"index":0}},
                            "specularGlossinessTexture":{{"index":1}},
                            "glossinessFactor":0.8
                        }}
                    }}
                }}],
                "meshes":[{{
                    "primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]
                }}]
            }}"#,
            bin.len(),
            idx_off,
            img0_off,
            img1_off,
        );

        let glb = wrap_glb(json, bin);
        let scene = load_glb_scene_bytes(&glb, "BasisuSpec").unwrap();
        assert_eq!(scene.materials.len(), 1);
        let mat = &scene.materials[0];
        assert_eq!(mat.albedo_tex_index, Some(0));
        assert_eq!(mat.orm_tex_index, None);
        assert_eq!(
            mat.custom_properties
                .get("khr_specular_glossiness_texture")
                .map(String::as_str),
            Some("true")
        );
        assert!((mat.roughness - 0.2).abs() < 1e-5);
    }

    #[test]
    fn obj_separate_metallic_roughness_and_multi_mtl_directories() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_obj_multi_mtl_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mats_a")).unwrap();
        std::fs::create_dir_all(dir.join("mats_b")).unwrap();

        let fake_png_a: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let fake_png_b: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0B];
        std::fs::write(dir.join("mats_a/metal.png"), fake_png_a).unwrap();
        std::fs::write(dir.join("mats_a/rough.png"), fake_png_b).unwrap();
        std::fs::write(dir.join("mats_b/albedo.png"), fake_png_a).unwrap();

        std::fs::write(
            dir.join("mats_a/a.mtl"),
            "newmtl MatA\nmap_Pm metal.png\nmap_Pr rough.png\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("mats_b/b.mtl"),
            "newmtl MatB\nmap_Kd albedo.png\n",
        )
        .unwrap();

        let obj_path = dir.join("scene.obj");
        std::fs::write(
            &obj_path,
            "mtllib mats_a/a.mtl\nmtllib mats_b/b.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 2 0 0\nv 3 0 0\nv 2 1 0\nusemtl MatA\nf 1 2 3\nusemtl MatB\nf 4 5 6\n",
        )
        .unwrap();

        let scene = load_model_scene(&obj_path).unwrap();
        let mat_a = scene.materials.iter().find(|m| m.name == "MatA").unwrap();
        let mat_b = scene.materials.iter().find(|m| m.name == "MatB").unwrap();
        assert_eq!(mat_a.metallic_rel_path.as_deref(), Some("metal.png"));
        assert_eq!(mat_a.roughness_rel_path.as_deref(), Some("rough.png"));
        assert_eq!(mat_a.orm_rel_path, None);
        assert_eq!(mat_b.albedo_rel_path.as_deref(), Some("albedo.png"));
        assert!(mat_b.albedo_tex_index.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ply_uv_flip_vertex_colors_and_strict_vertex_indices() {
        let ply = "\
ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
property float s
property float t
property uchar red
property uchar green
property uchar blue
element face 1
property list uchar float texcoord
property list uchar int vertex_indices
end_header
0 0 0 0.25 0.25 255 0 0
1 0 0 0.75 0.75 0 255 0
0 1 0 0.50 1.00 0 0 255
6 0.0 0.0 1.0 0.0 0.0 1.0 3 0 1 2
";
        let mesh = load_ply_bytes(ply.as_bytes()).unwrap();
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert!((mesh.uvs[0][0] - 0.25).abs() < 1e-5);
        assert!((mesh.uvs[0][1] - 0.75).abs() < 1e-5);
        assert!((mesh.uvs[1][1] - 0.25).abs() < 1e-5);
        assert!((mesh.uvs[2][1] - 0.0).abs() < 1e-5);
        assert_eq!(mesh.colors.len(), 3);
        assert_eq!(mesh.colors[0], [1.0, 0.0, 0.0]);
        assert_eq!(mesh.colors[1], [0.0, 1.0, 0.0]);
        assert_eq!(mesh.colors[2], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn off_rgba_cnoff_normal_offset_colors_and_stoff_uvs() {
        let cnoff = "\
CNOFF
3 1 0
0 0 0  1.0 0.5 0.0 1.0  0 1 0
1 0 0  0.0 1.0 0.5 1.0  0 1 0
0 0 1  0.5 0.0 1.0 1.0  0 1 0
3 0 1 2
";
        let mesh_c = load_off_str(cnoff).unwrap();
        assert_eq!(mesh_c.colors.len(), 3);
        assert!((mesh_c.colors[0][0] - 1.0).abs() < 1e-5);
        assert!((mesh_c.colors[0][1] - 0.5).abs() < 1e-5);
        assert!((mesh_c.normals[0][1] - 1.0).abs() < 1e-5);

        let stoff = "\
STOFF
3 1 0
0 0 0 0.2 0.8
1 0 0 0.6 0.4
0 1 0 0.9 0.1
3 0 1 2
";
        let mesh_st = load_off_str(stoff).unwrap();
        assert!((mesh_st.uvs[0][0] - 0.2).abs() < 1e-5);
        assert!((mesh_st.uvs[0][1] - 0.2).abs() < 1e-5);
        assert!((mesh_st.uvs[2][0] - 0.9).abs() < 1e-5);
    }

    #[test]
    fn fbx_unit_scale_pre_post_rotation_and_by_polygon_all_same() {
        let ascii = r#"
GlobalSettings: {
    Properties70: {
        P: "UnitScaleFactor", "double", "Number", "", 1.0
        P: "UpAxis", "int", "Integer", "", 1
        P: "UpAxisSign", "int", "Integer", "", 1
        P: "FrontAxis", "int", "Integer", "", 2
        P: "FrontAxisSign", "int", "Integer", "", 1
        P: "CoordAxis", "int", "Integer", "", 0
        P: "CoordAxisSign", "int", "Integer", "", 1
    }
}
Objects: {
    Geometry: 100, "Geometry::", "Mesh" {
        Vertices: *9 {
            a: 0,0,0, 100,0,0, 0,100,0
        }
        PolygonVertexIndex: *3 {
            a: 0,1,-3
        }
        LayerElementNormal: 0 {
            MappingInformationType: "ByPolygon"
            ReferenceInformationType: "Direct"
            Normals: *3 {
                a: 0,0,1
            }
        }
        LayerElementUV: 0 {
            MappingInformationType: "AllSame"
            ReferenceInformationType: "Direct"
            UV: *2 {
                a: 0.25,0.75
            }
        }
    }
    Model: 200, "Model::RotatedTri", "Mesh" {
        Properties70: {
            P: "PreRotation", "Vector3D", "Vector", "", 0, 90, 0
            P: "Lcl Translation", "Lcl Translation", "", "A", 100, 0, 0
        }
    }
}
Connections: {
    C: "OO", 100, 200
}
"#;
        let mesh = load_fbx_bytes(ascii.as_bytes()).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert!((Vec3::from(mesh.positions[0]) - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.positions[1]) - Vec3::new(1.0, 0.0, -1.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.positions[2]) - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.normals[0]) - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-4);
        assert!((mesh.uvs[0][0] - 0.25).abs() < 1e-5);
        assert!((mesh.uvs[0][1] - 0.25).abs() < 1e-5);
        assert_eq!(mesh.uvs[1], mesh.uvs[0]);
    }

    #[test]
    fn dae_unit_meter_and_visual_scene_node_transforms() {
        let dae = r##"<?xml version="1.0" encoding="utf-8"?>
<COLLADA version="1.4.1">
  <asset>
    <unit meter="0.5"/>
    <up_axis>Y_UP</up_axis>
  </asset>
  <library_geometries>
    <geometry id="Tri-mesh">
      <mesh>
        <source id="Tri-positions">
          <float_array id="Tri-positions-array" count="9">0 0 0 2 0 0 0 2 0</float_array>
          <technique_common><accessor source="#Tri-positions-array" count="3" stride="3"/></technique_common>
        </source>
        <vertices id="Tri-vertices">
          <input semantic="POSITION" source="#Tri-positions"/>
        </vertices>
        <triangles count="1">
          <input semantic="VERTEX" source="#Tri-vertices" offset="0"/>
          <p>0 1 2</p>
        </triangles>
      </mesh>
    </geometry>
  </library_geometries>
  <library_visual_scenes>
    <visual_scene id="Scene">
      <node id="PartA">
        <translate>10 0 0</translate>
        <instance_geometry url="#Tri-mesh"/>
      </node>
      <node id="PartB">
        <translate>0 4 0</translate>
        <scale>2 1 1</scale>
        <instance_geometry url="#Tri-mesh"/>
      </node>
    </visual_scene>
  </library_visual_scenes>
</COLLADA>"##;
        let mesh = load_dae_str(dae).unwrap();
        assert_eq!(mesh.positions.len(), 6);
        assert!((Vec3::from(mesh.positions[0]) - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.positions[1]) - Vec3::new(6.0, 0.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.positions[3]) - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(mesh.positions[4]) - Vec3::new(2.0, 2.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn scene_root_normalization_preserves_normal_scale_and_clamps_outliers() {
        let (scale_25m, offset_25m) =
            compute_scene_root_normalization([0.0, 0.0, 0.0], [25.0, 10.0, 15.0], true);
        assert!((scale_25m - 1.0).abs() < 1e-6);
        assert!((offset_25m[0] - (-12.5)).abs() < 1e-5);
        assert!((offset_25m[1] - 0.0).abs() < 1e-5);
        assert!((offset_25m[2] - (-7.5)).abs() < 1e-5);

        let (scale_huge, _) =
            compute_scene_root_normalization([0.0, 0.0, 0.0], [100.0, 10.0, 10.0], true);
        assert!((scale_huge - 1.0).abs() < 1e-6);

        let (scale_tiny, _) =
            compute_scene_root_normalization([0.0, 0.0, 0.0], [0.01, 0.005, 0.005], true);
        assert!((scale_tiny - 1.0).abs() < 1e-6);
    }
    #[test]
    fn gltf_negative_determinant_skinning_preserves_normals_and_flips_winding() {
        let mut positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut normals = vec![[0.0, 0.0, 1.0]; 3];
        let mut indices = vec![0u32, 1, 2];
        let joints = vec![[0u16, 0, 0, 0]; 3];
        let weights = vec![[1.0f32, 0.0, 0.0, 0.0]; 3];
        let skin = SkinDef {
            joints: vec![0],
            inverse_bind_matrices: vec![Mat4::IDENTITY],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let mirrored_world = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        apply_gltf_bind_pose_skinning(
            &mut positions,
            Some(&mut normals),
            &mut indices,
            &joints,
            &weights,
            None,
            None,
            &skin,
            &[mirrored_world],
            true,
        );
        assert_eq!(indices, vec![0, 2, 1]);
        assert!((positions[1][0] - (-1.0)).abs() < 1e-5);
        for n in &normals {
            assert!(n[2] < -0.99);
        }
    }

    #[test]
    fn gltf_bind_pose_repair_fixes_anomalous_non_uniform_ibm_and_preserves_valid_rigs() {
        let mut positions = Vec::new();
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        for i in 0..12 {
            let t = i as f32 / 11.0;
            positions.push([0.0, t * 2.0, (t - 0.5) * 0.4]);
            let j = if i < 6 { 0u16 } else { 1u16 };
            joints.push([j, 0, 0, 0]);
            weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        let valid_skin = SkinDef {
            joints: vec![0, 1],
            inverse_bind_matrices: vec![
                Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0)),
                Mat4::from_translation(Vec3::new(0.0, -1.5, 0.0)),
            ],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let valid_worlds = vec![
            Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            Mat4::from_translation(Vec3::new(0.0, 1.5, 0.0)),
        ];
        let (s_valid, o_valid) = compute_bind_pose_offset_correction(
            &positions,
            &joints,
            &weights,
            None,
            None,
            &valid_skin,
            &valid_worlds,
        );
        assert!((s_valid - Vec3::ONE).length() < 1e-6);
        assert!(o_valid.length() < 1e-6);

        let bad_col_scale = Vec3::new(0.785, 0.710, 1.222);
        let shift = Vec3::new(10.0, -5.0, 20.0);
        let bad_ibm_0 =
            Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0)) * Mat4::from_scale(bad_col_scale);
        let bad_ibm_1 =
            Mat4::from_translation(Vec3::new(0.0, -1.5, 0.0)) * Mat4::from_scale(bad_col_scale);
        let bad_skin = SkinDef {
            joints: vec![0, 1],
            inverse_bind_matrices: vec![bad_ibm_0, bad_ibm_1],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let shifted_positions: Vec<[f32; 3]> = positions
            .iter()
            .map(|p| (Vec3::from(*p) + shift).to_array())
            .collect();
        let (s_bad, _o_bad) = compute_bind_pose_offset_correction(
            &shifted_positions,
            &joints,
            &weights,
            None,
            None,
            &bad_skin,
            &valid_worlds,
        );
        assert!((s_bad.x - 1.0 / 0.785).abs() < 1e-3);
        assert!((s_bad.y - 1.0 / 0.710).abs() < 1e-3);
        assert!((s_bad.z - 1.0 / 1.222).abs() < 1e-3);
    }

    #[test]
    fn gltf_khr_mesh_quantization_reads_all_integer_vec3_and_vec2_types() {
        let mut bin = Vec::new();
        let pos_i16_off = bin.len();
        for v in [0i16, 0, 0, 1000, 0, 0, 0, 2000, 0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let norm_i8_off = bin.len();
        for v in [0i8, 0, 127, 0, 0, 127, 0, 0, -128] {
            bin.push(v as u8);
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let uv_i16_norm_off = bin.len();
        for v in [0i16, 0, 32767, 0, -32768, 32767] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let uv_u8_raw_off = bin.len();
        for v in [0u8, 1, 2, 3, 4, 5] {
            bin.push(v);
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let idx_off = bin.len();
        for idx in [0u16, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "extensionsUsed":["KHR_mesh_quantization"],
                "extensionsRequired":["KHR_mesh_quantization"],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":{},"byteLength":18}},
                    {{"buffer":0,"byteOffset":{},"byteLength":9}},
                    {{"buffer":0,"byteOffset":{},"byteLength":12}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5122,"count":3,"type":"VEC3","normalized":false}},
                    {{"bufferView":1,"componentType":5120,"count":3,"type":"VEC3","normalized":true}},
                    {{"bufferView":2,"componentType":5122,"count":3,"type":"VEC2","normalized":true}},
                    {{"bufferView":3,"componentType":5121,"count":3,"type":"VEC2","normalized":false}},
                    {{"bufferView":4,"componentType":5123,"count":3,"type":"SCALAR"}}
                ],
                "meshes":[{{
                    "primitives":[{{
                        "attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},
                        "indices":4
                    }}]
                }}]
            }}"#,
            bin.len(),
            pos_i16_off,
            norm_i8_off,
            uv_i16_norm_off,
            uv_u8_raw_off,
            idx_off,
        );

        let glb = wrap_glb(json, bin.clone());
        let scene = load_glb_scene_bytes(&glb, "Quantized").unwrap();
        assert_eq!(scene.submeshes.len(), 1);
        let mesh = &scene.submeshes[0].mesh;
        assert_eq!(mesh.positions.len(), 3);
        assert!(((mesh.positions[1][0] - mesh.positions[0][0]) - 1000.0).abs() < 1e-4);
        assert!(((mesh.positions[2][1] - mesh.positions[0][1]) - 2000.0).abs() < 1e-4);
        assert!((mesh.normals[0][2] - 1.0).abs() < 1e-4);
        assert!((mesh.normals[2][2] - (-1.0)).abs() < 1e-4);
        assert!((mesh.uvs[1][0] - 1.0).abs() < 1e-4);
        assert!((mesh.uvs[2][0] - (-1.0)).abs() < 1e-4);
        assert!((mesh.uvs[2][1] - 1.0).abs() < 1e-4);

        let accessors = vec![
            AccessorDef {
                buffer_view: Some(0),
                byte_offset: 0,
                component_type: COMPONENT_UNSIGNED_BYTE,
                normalized: false,
                count: 3,
                accessor_type: "VEC2".to_string(),
                sparse: None,
            },
            AccessorDef {
                buffer_view: Some(1),
                byte_offset: 0,
                component_type: COMPONENT_UNSIGNED_SHORT,
                normalized: true,
                count: 1,
                accessor_type: "VEC3".to_string(),
                sparse: None,
            },
        ];
        let mut raw_buf = vec![0u8, 1, 2, 3, 4, 5];
        let u16_off = raw_buf.len();
        for v in [0u16, 32768, 65535] {
            raw_buf.extend_from_slice(&v.to_le_bytes());
        }
        let bvs = vec![
            BufferViewDef {
                buffer: 0,
                byte_offset: 0,
                byte_length: 6,
                byte_stride: None,
            },
            BufferViewDef {
                buffer: 0,
                byte_offset: u16_off,
                byte_length: 6,
                byte_stride: None,
            },
        ];
        let bufs = vec![raw_buf];
        let uvs_raw = read_vec2_accessor(0, &accessors, &bvs, &bufs).unwrap();
        assert_eq!(uvs_raw, vec![[0.0, 1.0], [2.0, 3.0], [4.0, 5.0]]);
        let pos_u16 = read_vec3_accessor(1, &accessors, &bvs, &bufs).unwrap();
        assert!((pos_u16[0][0] - 0.0).abs() < 1e-5);
        assert!((pos_u16[0][1] - (32768.0 / 65535.0)).abs() < 1e-5);
        assert!((pos_u16[0][2] - 1.0).abs() < 1e-5);
    }
    #[test]
    fn real_sketchfab_external_fbx_glbs_have_accurate_proportions_and_alignment() {
        let compute_scene_worlds = |scene: &ImportedScene| -> Vec<Mat4> {
            let n = scene.nodes.len();
            let locals: Vec<Mat4> = scene
                .nodes
                .iter()
                .map(|node| {
                    Mat4::from_scale_rotation_translation(
                        Vec3::from(node.scale),
                        euler_yxz_deg_to_quat(node.rotation_deg),
                        Vec3::from(node.translation),
                    )
                })
                .collect();
            let mut worlds = vec![Mat4::IDENTITY; n];
            for i in 0..n {
                let mut m = locals[i];
                let mut cur = scene.nodes[i].parent;
                let mut depth = 0usize;
                while let Some(p) = cur {
                    m = locals[p] * m;
                    cur = scene.nodes[p].parent;
                    depth += 1;
                    if depth > 128 {
                        break;
                    }
                }
                worlds[i] = m;
            }
            worlds
        };

        let slendrina_path = std::path::Path::new(
            "/working_dir/c_faf722887b3feb68/user_uploaded_files/ttl=63d/user_uploaded/slendrinas_mother_in_christmas_theme.glb",
        );
        if slendrina_path.exists() {
            let scene = load_model_scene(slendrina_path).unwrap();
            let worlds = compute_scene_worlds(&scene);
            let mut skinned_min = Vec3::splat(f32::INFINITY);
            let mut skinned_max = Vec3::splat(f32::NEG_INFINITY);
            let mut shadow_y = None;
            for (ni, node) in scene.nodes.iter().enumerate() {
                for &sub_idx in &node.submesh_indices {
                    let sub = &scene.submeshes[sub_idx];
                    let m = worlds[ni];
                    let mut wmin = Vec3::splat(f32::INFINITY);
                    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
                    for &p in &sub.mesh.positions {
                        let wp = m.transform_point3(Vec3::from(p));
                        wmin = wmin.min(wp);
                        wmax = wmax.max(wp);
                    }
                    if sub.mesh.positions.len() > 1000 {
                        skinned_min = skinned_min.min(wmin);
                        skinned_max = skinned_max.max(wmax);
                    } else {
                        shadow_y = Some(wmin.y);
                    }
                }
            }
            let ext = skinned_max - skinned_min;
            let sy = shadow_y.unwrap();
            eprintln!(
                "SLENDRINA: skinned_min={:?} skinned_max={:?} ext={:?} shadow_y={:.5} hem_gap={:.5}",
                skinned_min,
                skinned_max,
                ext,
                sy,
                (skinned_min.y - sy).abs()
            );
            assert!((skinned_min.y - sy).abs() < ext.y * 0.05);
            assert!(ext.y > ext.z * 1.2);
        }

        let granny_path = std::path::Path::new(
            "/working_dir/c_faf722887b3feb68/user_uploaded_files/ttl=63d/user_uploaded/granny_7.glb",
        );
        if granny_path.exists() {
            let scene = load_model_scene(granny_path).unwrap();
            let worlds = compute_scene_worlds(&scene);
            let mut skinned_min = Vec3::splat(f32::INFINITY);
            let mut skinned_max = Vec3::splat(f32::NEG_INFINITY);
            let mut leg_min_y = f32::INFINITY;
            let mut leg_max_y = f32::NEG_INFINITY;
            let mut eye_min_y = f32::INFINITY;
            let mut eye_max_y = f32::NEG_INFINITY;
            let mut hat_min_y = f32::INFINITY;
            for (ni, node) in scene.nodes.iter().enumerate() {
                for &sub_idx in &node.submesh_indices {
                    let sub = &scene.submeshes[sub_idx];
                    let m = worlds[ni];
                    let mut wmin = Vec3::splat(f32::INFINITY);
                    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
                    for &p in &sub.mesh.positions {
                        let wp = m.transform_point3(Vec3::from(p));
                        wmin = wmin.min(wp);
                        wmax = wmax.max(wp);
                    }
                    let lname = node.name.to_ascii_lowercase();
                    if sub.mesh.positions.len() > 2000 {
                        skinned_min = skinned_min.min(wmin);
                        skinned_max = skinned_max.max(wmax);
                    } else if lname.contains("leg") {
                        leg_min_y = leg_min_y.min(wmin.y);
                        leg_max_y = leg_max_y.max(wmax.y);
                    } else if lname.contains("eyes_eye") {
                        eye_min_y = eye_min_y.min(wmin.y);
                        eye_max_y = eye_max_y.max(wmax.y);
                    } else if lname.contains("hat") {
                        hat_min_y = hat_min_y.min(wmin.y);
                    }
                }
            }
            let ext = skinned_max - skinned_min;
            eprintln!(
                "GRANNY: skinned_min={:?} skinned_max={:?} ext={:?} legs_y=[{:.5},{:.5}] eyes_y=[{:.5},{:.5}] hat_min_y={:.5}",
                skinned_min, skinned_max, ext, leg_min_y, leg_max_y, eye_min_y, eye_max_y, hat_min_y
            );
            assert!(skinned_min.y >= leg_min_y && skinned_min.y <= leg_max_y);
            assert!(skinned_max.y >= eye_max_y);
            assert!((skinned_max.y - hat_min_y).abs() < ext.y * 0.10);
            assert!(ext.y > ext.z * 1.2);
        }
    }

    #[test]
    fn gltf_valid_bind_pose_small_detached_primitives_are_not_warped_or_crushed() {
        let mut eye_positions = Vec::new();
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        for i in 0..16 {
            let a = (i as f32) * 0.39;
            eye_positions.push([0.04 + a.cos() * 0.012, 1.62 + a.sin() * 0.012, 0.11]);
            joints.push([1u16, 0, 0, 0]);
            weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        let skin = SkinDef {
            joints: vec![0, 1],
            inverse_bind_matrices: vec![
                Mat4::from_translation(Vec3::new(0.0, -0.90, 0.0)),
                Mat4::from_translation(Vec3::new(0.0, -1.52, 0.0)),
            ],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let worlds = vec![
            Mat4::from_translation(Vec3::new(0.0, 0.90, 0.0)),
            Mat4::from_translation(Vec3::new(0.0, 1.52, 0.0)),
        ];
        let (scale, offset) = compute_bind_pose_offset_correction(
            &eye_positions,
            &joints,
            &weights,
            None,
            None,
            &skin,
            &worlds,
        );
        assert!((scale - Vec3::ONE).length() < 1e-6);
        assert!(offset.length() < 1e-6);

        let posed_worlds = vec![
            Mat4::from_translation(Vec3::new(0.0, 0.90, 0.0)),
            Mat4::from_translation(Vec3::new(0.0, 1.52, 0.0))
                * Mat4::from_rotation_y(0.35),
        ];
        let (scale_p, offset_p) = compute_bind_pose_offset_correction(
            &eye_positions,
            &joints,
            &weights,
            None,
            None,
            &skin,
            &posed_worlds,
        );
        assert!((scale_p - Vec3::ONE).length() < 1e-6);
        assert!(offset_p.length() < 1e-6);
    }

    #[test]
    fn gltf_eight_bone_skinning_blends_joints_1_and_weights_1() {
        let mut positions = vec![[0.0, 0.0, 0.0]; 3];
        let mut indices = vec![0u32, 1, 2];
        let joints0 = vec![[0u16, 1, 2, 3]; 3];
        let weights0 = vec![[0.125f32; 4]; 3];
        let joints1 = vec![[4u16, 5, 6, 7]; 3];
        let weights1 = vec![[0.125f32; 4]; 3];
        let skin = SkinDef {
            joints: (0..8).collect(),
            inverse_bind_matrices: vec![Mat4::IDENTITY; 8],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let mut worlds = vec![Mat4::IDENTITY; 8];
        worlds[7] = Mat4::from_translation(Vec3::new(8.0, 0.0, 0.0));
        apply_gltf_bind_pose_skinning(
            &mut positions,
            None,
            &mut indices,
            &joints0,
            &weights0,
            Some(&joints1),
            Some(&weights1),
            &skin,
            &worlds,
            true,
        );
        assert!((positions[0][0] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn gltf_morph_targets_and_extensions_required_and_joint_pruning_work() {
        let mut bin = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let delta_off = bin.len();
        for f in [0.0f32, 2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "extensionsRequired":["KHR_materials_transmission","KHR_materials_clearcoat","KHR_materials_ior"],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}}
                ],
                "materials":[{{
                    "name":"GlassCoat",
                    "pbrMetallicRoughness":{{"baseColorFactor":[1,1,1,1],"roughnessFactor":0.8}},
                    "extensions":{{
                        "KHR_materials_transmission":{{"transmissionFactor":0.8}},
                        "KHR_materials_clearcoat":{{"clearcoatFactor":1.0,"clearcoatRoughnessFactor":0.05}},
                        "KHR_materials_ior":{{"ior":1.52}}
                    }}
                }}],
                "meshes":[{{
                    "name":"MorphTri",
                    "weights":[0.5],
                    "primitives":[{{
                        "attributes":{{"POSITION":0}},
                        "material":0,
                        "targets":[{{"POSITION":1}}]
                    }}]
                }}],
                "skins":[{{"joints":[1]}}],
                "nodes":[
                    {{"name":"Armature","children":[1,2]}},
                    {{"name":"Bone_Root"}},
                    {{"name":"FaceMesh","mesh":0}}
                ],
                "scenes":[{{"nodes":[0]}}],
                "scene":0
            }}"#,
            bin.len(),
            delta_off
        );
        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin.clone()], None, "Morph", &mut |_, _| {}).unwrap();
        assert_eq!(scene.nodes.len(), 2);
        assert!(scene.nodes.iter().all(|n| n.name != "Bone_Root"));
        assert!((scene.bounds_min[1] - 1.0).abs() < 1e-4);
        assert_eq!(scene.materials[0].alpha_mode, 2);
        assert!(scene.materials[0].opacity < 0.5);
        assert_eq!(scene.materials[0].custom_properties.get("khr_ior").map(String::as_str), Some("1.520"));

        let draco_json = r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"]}"#;
        let draco_root = parse_json(draco_json).unwrap();
        let err = load_gltf_scene_document(&draco_root, &[], None, "Draco", &mut |_, _| {}).unwrap_err();
        assert!(err.contains("KHR_draco_mesh_compression"));
    }

    #[test]
    fn gltf_rigged_and_animated_model_imports_skeleton_bones_and_clips() {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let joints_off = bin.len();
        for j in [0u16, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0] {
            bin.extend_from_slice(&j.to_le_bytes());
        }
        let weights_off = bin.len();
        for w in [1.0f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
        let times_off = bin.len();
        for t in [0.0f32, 0.5, 1.25] {
            bin.extend_from_slice(&t.to_le_bytes());
        }
        let trans_off = bin.len();
        for v in [0.0f32, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":12}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"VEC4"}},
                    {{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"SCALAR"}},
                    {{"bufferView":4,"componentType":5126,"count":3,"type":"VEC3"}}
                ],
                "meshes":[{{"name":"HeroMesh","primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],
                "skins":[{{"name":"HeroRig","joints":[1,2]}}],
                "nodes":[
                    {{"name":"CharacterRoot","children":[1,3]}},
                    {{"name":"Hips","translation":[0,1,0],"children":[2]}},
                    {{"name":"Spine","translation":[0,0.6,0]}},
                    {{"name":"Body","mesh":0,"skin":0}}
                ],
                "animations":[{{
                    "name":"Walk",
                    "samplers":[{{"input":3,"output":4,"interpolation":"LINEAR"}}],
                    "channels":[{{"sampler":0,"target":{{"node":1,"path":"translation"}}}}]
                }}],
                "scenes":[{{"nodes":[0]}}],
                "scene":0
            }}"#,
            bin.len(),
            joints_off,
            weights_off,
            times_off,
            trans_off
        );
        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin], None, "Hero", &mut |_, _| {}).unwrap();
        assert_eq!(scene.skeletons.len(), 1);
        let skel = &scene.skeletons[0];
        assert_eq!(skel.name, "HeroRig");
        assert_eq!(skel.bones.len(), 2);
        assert_eq!(skel.bones[0].name, "Hips");
        assert_eq!(skel.bones[0].parent_bone, None);
        assert!((skel.bones[0].length - 0.6).abs() < 1e-3);
        assert_eq!(skel.bones[1].name, "Spine");
        assert_eq!(skel.bones[1].parent_bone, Some(0));
        assert!(scene.nodes.iter().any(|n| n.name == "Body" && n.skin_index == Some(0)));
        assert_eq!(scene.animations.len(), 1);
        assert_eq!(scene.animations[0].name, "Walk");
        assert!((scene.animations[0].duration_secs - 1.25).abs() < 1e-4);
        assert_eq!(scene.animations[0].channels.len(), 1);
        assert_eq!(scene.animations[0].channels[0].target_name, "Hips");
        assert_eq!(scene.animations[0].channels[0].property, "translation");
        assert_eq!(scene.animations[0].channels[0].keyframe_count, 3);
    }
    #[test]
    fn gltf_rigged_mesh_populates_skin_weights_joints_and_bind_vertices() {
        let mut bin = Vec::new();
        for v in [
            0.0f32, 0.0, 0.0,
            1.0, 0.0, 0.0,
            0.0, 1.0, 0.0,
        ] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let norm_off = bin.len();
        for n in [
            0.0f32, 0.0, 1.0,
            0.0, 0.0, 1.0,
            0.0, 0.0, 1.0,
        ] {
            bin.extend_from_slice(&n.to_le_bytes());
        }
        let j0_off = bin.len();
        for j in [
            0u16, 1, 2, 3,
            1, 0, 0, 0,
            0, 0, 0, 0,
        ] {
            bin.extend_from_slice(&j.to_le_bytes());
        }
        let w0_off = bin.len();
        for w in [
            0.25f32, 0.25, 0.25, 0.25,
            0.20, 0.10, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
        let j1_off = bin.len();
        for j in [
            4u16, 5, 0, 0,
            2, 3, 4, 5,
            0, 0, 0, 0,
        ] {
            bin.extend_from_slice(&j.to_le_bytes());
        }
        let w1_off = bin.len();
        for w in [
            0.0f32, 0.0, 0.0, 0.0,
            0.40, 0.30, 0.05, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
        let ibm_off = bin.len();
        let ibms = [
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)),
            Mat4::from_translation(Vec3::new(0.0, -2.0, 0.0)),
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            Mat4::IDENTITY,
        ];
        for m in ibms {
            for f in m.to_cols_array() {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let static_pos_off = bin.len();
        for v in [
            2.0f32, 0.0, 0.0,
            3.0, 0.0, 0.0,
            2.0, 1.0, 0.0,
        ] {
            bin.extend_from_slice(&v.to_le_bytes());
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":384}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5123,"count":3,"type":"VEC4"}},
                    {{"bufferView":5,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":6,"componentType":5126,"count":6,"type":"MAT4"}},
                    {{"bufferView":7,"componentType":5126,"count":3,"type":"VEC3"}}
                ],
                "meshes":[{{
                    "name":"MixedHero",
                    "primitives":[
                        {{"attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3,"JOINTS_1":4,"WEIGHTS_1":5}}}},
                        {{"attributes":{{"POSITION":7}}}}
                    ]
                }}],
                "skins":[{{"name":"Rig","joints":[1,2,3,4,5,6],"inverseBindMatrices":6}}],
                "nodes":[
                    {{"name":"Root","children":[1,7]}},
                    {{"name":"J0","children":[2]}},
                    {{"name":"J1","translation":[0,1,0],"children":[3]}},
                    {{"name":"J2","translation":[0,1,0],"children":[4]}},
                    {{"name":"J3","children":[5]}},
                    {{"name":"J4","children":[6]}},
                    {{"name":"J5"}},
                    {{"name":"Body","mesh":0,"skin":0}}
                ],
                "scenes":[{{"nodes":[0]}}],
                "scene":0
            }}"#,
            bin.len(),
            norm_off,
            j0_off,
            w0_off,
            j1_off,
            w1_off,
            ibm_off,
            static_pos_off
        );

        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin.clone()], None, "Hero", &mut |_, _| {}).unwrap();
        assert_eq!(scene.submeshes[0].pivot_offset, [0.0, 0.0, 0.0]);
        let body_node = scene.nodes.iter().find(|n| n.name == "Body").unwrap();
        assert_eq!(body_node.translation, [0.0, 0.0, 0.0]);
        assert_eq!(body_node.scale, [1.0, 1.0, 1.0]);
        let skinned_sub = &scene.submeshes[0].mesh;
        assert_eq!(skinned_sub.positions.len(), 3);
        assert_eq!(skinned_sub.skin_joints.len(), skinned_sub.positions.len());
        assert_eq!(skinned_sub.skin_weights.len(), skinned_sub.positions.len());
        assert_eq!(skinned_sub.bind_positions.len(), skinned_sub.positions.len());
        assert_eq!(skinned_sub.bind_normals.len(), skinned_sub.positions.len());
        for w in &skinned_sub.skin_weights {
            let s: u16 = w.iter().map(|&b| u16::from(b)).sum();
            assert_eq!(s, 255);
        }
        assert_eq!(skinned_sub.skin_weights[0], [64, 64, 64, 63]);
        assert_eq!(skinned_sub.skin_joints[1], [2, 3, 1, 0]);
        assert_eq!(skinned_sub.skin_joints[2], [0, 0, 0, 0]);
        assert_eq!(skinned_sub.skin_weights[2], [255, 0, 0, 0]);
        assert!((Vec3::from(skinned_sub.bind_positions[1]) - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-4);
        assert!((Vec3::from(skinned_sub.bind_normals[0]) - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-4);

        let merged = load_gltf_document(&root, &[bin], None).unwrap();
        assert_eq!(merged.positions.len(), 6);
        assert_eq!(merged.skin_joints.len(), merged.positions.len());
        assert_eq!(merged.skin_weights.len(), merged.positions.len());
        assert_eq!(merged.bind_positions.len(), merged.positions.len());
        assert_eq!(merged.bind_normals.len(), merged.positions.len());
        for w in &merged.skin_weights {
            let s: u16 = w.iter().map(|&b| u16::from(b)).sum();
            assert_eq!(s, 255);
        }
        for i in 3..6 {
            assert_eq!(merged.skin_joints[i], [0, 0, 0, 0]);
            assert_eq!(merged.skin_weights[i], [255, 0, 0, 0]);
            assert_eq!(merged.bind_positions[i], merged.positions[i]);
            assert_eq!(merged.bind_normals[i], merged.normals[i]);
        }

        if let Some(granny_path) = std::env::var("BBE_GRANNY_GLB")
            .ok()
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists())
        {
            let g_scene = load_model_scene(&granny_path).unwrap();
            let mut found_skinned = false;
            for sub in &g_scene.submeshes {
                if !sub.mesh.skin_joints.is_empty() {
                    found_skinned = true;
                    assert_eq!(sub.pivot_offset, [0.0, 0.0, 0.0]);
                    assert_eq!(sub.mesh.skin_joints.len(), sub.mesh.positions.len());
                    assert_eq!(sub.mesh.skin_weights.len(), sub.mesh.positions.len());
                    assert_eq!(sub.mesh.bind_positions.len(), sub.mesh.positions.len());
                    assert_eq!(sub.mesh.bind_normals.len(), sub.mesh.positions.len());
                    for w in &sub.mesh.skin_weights {
                        let s: u16 = w.iter().map(|&b| u16::from(b)).sum();
                        assert_eq!(s, 255);
                    }
                }
            }
            assert!(found_skinned);
            for node in &g_scene.nodes {
                if node.skin_index.is_some() {
                    assert_eq!(node.translation, [0.0, 0.0, 0.0]);
                    assert_eq!(node.scale, [1.0, 1.0, 1.0]);
                }
            }
        }
    }

    #[test]
    fn gltf_skinned_mesh_skips_pivot_recentering_with_offset_bind_pose() {
        let mut bin = Vec::new();
        for v in [
            10.0f32, 5.0, -3.0,
            11.0, 5.0, -3.0,
            10.0, 6.0, -3.0,
        ] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let norm_off = bin.len();
        for _ in 0..3 {
            for v in [0.0f32, 0.0, 1.0] {
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        let j0_off = bin.len();
        for _ in 0..3 {
            for j in [0u16, 0, 0, 0] {
                bin.extend_from_slice(&j.to_le_bytes());
            }
        }
        let w0_off = bin.len();
        for _ in 0..3 {
            for w in [1.0f32, 0.0, 0.0, 0.0] {
                bin.extend_from_slice(&w.to_le_bytes());
            }
        }
        let ibm_off = bin.len();
        let ibm0 = Mat4::from_translation(Vec3::new(-10.0, -5.0, 3.0));
        for f in ibm0.to_cols_array() {
            bin.extend_from_slice(&f.to_le_bytes());
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":64}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5126,"count":1,"type":"MAT4"}}
                ],
                "meshes":[{{
                    "name":"OffsetBody",
                    "primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}}}}]
                }}],
                "skins":[{{"name":"OffsetRig","joints":[0],"inverseBindMatrices":4}}],
                "nodes":[
                    {{"name":"RootJoint","translation":[10.0,5.0,-3.0]}},
                    {{"name":"SkinnedLeaf","mesh":0,"skin":0}}
                ],
                "scenes":[{{"nodes":[0,1]}}],
                "scene":0
            }}"#,
            bin.len(),
            norm_off,
            j0_off,
            w0_off,
            ibm_off
        );

        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin], None, "OffsetHero", &mut |_, _| {}).unwrap();
        assert_eq!(scene.submeshes.len(), 1);
        let sub = &scene.submeshes[0];
        assert_eq!(sub.pivot_offset, [0.0, 0.0, 0.0]);
        assert!((Vec3::from(sub.mesh.positions[0]) - Vec3::new(10.0, 5.0, -3.0)).length() < 1e-4);
        let leaf = scene.nodes.iter().find(|n| n.name == "SkinnedLeaf").unwrap();
        assert_eq!(leaf.translation, [0.0, 0.0, 0.0]);
        assert_eq!(leaf.scale, [1.0, 1.0, 1.0]);
        assert_eq!(leaf.skin_index, Some(0));
    }

    #[test]
    fn gltf_rigid_prop_parented_to_bone_attaches_to_bone_without_duplicate_joint_node() {
        let mut bin = Vec::new();
        for v in [
            0.0f32, 0.0, 0.0,
            1.0, 0.0, 0.0,
            0.0, 1.0, 0.0,
        ] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let norm_off = bin.len();
        for _ in 0..3 {
            for v in [0.0f32, 0.0, 1.0] {
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        let j0_off = bin.len();
        for _ in 0..3 {
            for j in [0u16, 0, 0, 0] {
                bin.extend_from_slice(&j.to_le_bytes());
            }
        }
        let w0_off = bin.len();
        for _ in 0..3 {
            for w in [1.0f32, 0.0, 0.0, 0.0] {
                bin.extend_from_slice(&w.to_le_bytes());
            }
        }
        let ibm_off = bin.len();
        for m in [
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)),
        ] {
            for f in m.to_cols_array() {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":128}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5123,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5126,"count":2,"type":"MAT4"}}
                ],
                "meshes":[
                    {{
                        "name":"BodyMesh",
                        "primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}}}}]
                    }},
                    {{
                        "name":"BatMesh",
                        "primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}}}}]
                    }}
                ],
                "skins":[{{"name":"Rig","joints":[0,1],"inverseBindMatrices":4}}],
                "nodes":[
                    {{"name":"RootBone","children":[1]}},
                    {{"name":"RightHandBone","translation":[0.0,1.0,0.0],"children":[2]}},
                    {{"name":"BaseballBat","mesh":1,"translation":[0.2,0.0,0.0]}},
                    {{"name":"SkinnedBody","mesh":0,"skin":0}}
                ],
                "scenes":[{{"nodes":[0,3]}}],
                "scene":0
            }}"#,
            bin.len(),
            norm_off,
            j0_off,
            w0_off,
            ibm_off
        );

        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin], None, "PropRig", &mut |_, _| {}).unwrap();
        assert_eq!(scene.skeletons.len(), 1);
        assert_eq!(scene.skeletons[0].bones.len(), 2);
        assert!(scene.nodes.iter().all(|n| n.name != "RootBone" && n.name != "RightHandBone"));
        let bat = scene.nodes.iter().find(|n| n.name == "BaseballBat").unwrap();
        assert_eq!(bat.parent, None);
        assert_eq!(bat.parent_bone, Some((0, 1)));
        assert_eq!(bat.skin_index, None);
        let body = scene.nodes.iter().find(|n| n.name == "SkinnedBody").unwrap();
        assert_eq!(body.parent_bone, None);
        assert_eq!(body.skin_index, Some(0));
    }

    #[test]
    fn gltf_non_joint_ancestor_prefix_and_bone_prop_pivot_are_preserved() {
        let mut bin = Vec::new();
        let positions: [[f32; 3]; 3] = [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.2, 1.0, 0.0],
        ];
        for p in &positions {
            for &c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_off = bin.len();
        for _ in 0..3 {
            for &c in &[0.0f32, 0.0, 1.0] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let j0_off = bin.len();
        for _ in 0..3 {
            bin.extend_from_slice(&[0u8, 0, 0, 0]);
        }
        let w0_off = bin.len();
        for _ in 0..3 {
            for &c in &[1.0f32, 0.0, 0.0, 0.0] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let ibm_off = bin.len();
        let ancestor = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.01),
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            Vec3::ZERO,
        );
        let joint_local = Mat4::from_translation(Vec3::new(0.0, 100.0, 0.0));
        let joint_world = ancestor * joint_local;
        for &v in &joint_world.inverse().to_cols_array() {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let prop_pos_off = bin.len();
        let prop_positions: [[f32; 3]; 3] = [
            [0.0, 5.0, 0.0],
            [0.0, 15.0, 0.0],
            [1.0, 15.0, 0.0],
        ];
        for p in &prop_positions {
            for &c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":12}},
                    {{"buffer":0,"byteOffset":{},"byteLength":48}},
                    {{"buffer":0,"byteOffset":{},"byteLength":64}},
                    {{"buffer":0,"byteOffset":{},"byteLength":36}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0.2,1,0]}},
                    {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":2,"componentType":5121,"count":3,"type":"VEC4"}},
                    {{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5126,"count":1,"type":"MAT4"}},
                    {{"bufferView":5,"componentType":5126,"count":3,"type":"VEC3","min":[0,5,0],"max":[1,15,0]}}
                ],
                "meshes":[
                    {{"name":"Body","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}}}}]}},
                    {{"name":"Bat","primitives":[{{"attributes":{{"POSITION":5,"NORMAL":1}}}}]}}
                ],
                "skins":[{{"joints":[1],"inverseBindMatrices":4}}],
                "nodes":[
                    {{"name":"RootScale","rotation":[-0.70710677,0.0,0.0,0.70710677],"scale":[0.01,0.01,0.01],"children":[1]}},
                    {{"name":"HandJoint","translation":[0.0,100.0,0.0],"children":[2]}},
                    {{"name":"BatNode","mesh":1}},
                    {{"name":"BodyNode","mesh":0,"skin":0}}
                ],
                "scenes":[{{"nodes":[0,3]}}],
                "scene":0
            }}"#,
            bin.len(),
            norm_off,
            j0_off,
            w0_off,
            ibm_off,
            prop_pos_off
        );

        let root = parse_json(&json).unwrap();
        let scene = load_gltf_scene_document(&root, &[bin], None, "PrefixRig", &mut |_, _| {}).unwrap();
        assert_eq!(scene.skeletons.len(), 1);
        let bone = &scene.skeletons[0].bones[0];
        assert!((bone.raw_local_translation[1] - 100.0).abs() < 1e-4);
        let prefix = Mat4::from_cols_array(&bone.parent_prefix_matrix);
        let rest_m = Mat4::from_cols_array(&bone.rest_local_matrix);
        let recomposed = prefix * joint_local;
        for (a, b) in recomposed.to_cols_array().iter().zip(rest_m.to_cols_array().iter()) {
            assert!((a - b).abs() < 1e-4);
        }
        let bat = scene.nodes.iter().find(|n| n.name == "BatNode").unwrap();
        assert_eq!(bat.parent_bone, Some((0, 0)));
        let bat_sub = &scene.submeshes[bat.submesh_indices[0]];
        assert_eq!(bat_sub.pivot_offset, [0.0, 0.0, 0.0]);
        assert!((bat_sub.mesh.positions[0][1] - 5.0).abs() < 1e-4);
    }

    #[test]
    fn single_bone_eyes_primitive_does_not_shift_onto_head_bone_origin() {
        let positions: Vec<[f32; 3]> = (0..12)
            .map(|i| {
                let a = (i as f32) * 0.5;
                [0.03 * a.cos(), 1.55 + 0.02 * a.sin(), 0.14]
            })
            .collect();
        let joints = vec![[1u16, 0, 0, 0]; 12];
        let weights = vec![[1.0f32, 0.0, 0.0, 0.0]; 12];
        let head_bind = Mat4::from_translation(Vec3::new(0.0, 1.80, 0.0));
        let skin = SkinDef {
            joints: vec![0, 1],
            inverse_bind_matrices: vec![Mat4::IDENTITY, head_bind.inverse()],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let node_worlds = vec![
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::new(0.0, 1.80, 0.0))
                * Mat4::from_rotation_x(0.35),
        ];
        let (scale, offset) = compute_bind_pose_offset_correction(
            &positions,
            &joints,
            &weights,
            None,
            None,
            &skin,
            &node_worlds,
        );
        assert_eq!(scale, Vec3::ONE);
        assert_eq!(offset, Vec3::ZERO);
    }

    #[test]
    fn gpu_skinned_indices_are_not_mutated_by_neg_det_bind_pose_skinning() {
        let mut positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut normals = vec![[0.0, 0.0, 1.0]; 3];
        let mut indices = vec![0u32, 1, 2];
        let joints = vec![[0u16, 0, 0, 0]; 3];
        let weights = vec![[1.0f32, 0.0, 0.0, 0.0]; 3];
        let skin = SkinDef {
            joints: vec![0],
            inverse_bind_matrices: vec![Mat4::IDENTITY],
            joint_children: Vec::new(),
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };
        let mirrored_world = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        apply_gltf_bind_pose_skinning(
            &mut positions,
            Some(&mut normals),
            &mut indices,
            &joints,
            &weights,
            None,
            None,
            &skin,
            &[mirrored_world],
            false,
        );
        assert_eq!(indices, vec![0, 1, 2]);
    }

    #[test]
    fn shared_skin_bind_correction_keeps_single_joint_eye_mesh_aligned_with_body() {
        let s_ibm = Vec3::new(1.0, 2.0, 1.0);
        let s_mesh = Vec3::new(1.0, 1.0, 2.0);
        let k_true = s_mesh / s_ibm;
        let t_true = Vec3::new(0.0, 0.5, -0.25);

        let bone_pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.5, 1.5, 0.2),
            Vec3::new(-0.5, 1.5, -0.2),
            Vec3::new(0.0, 2.2, 0.0),
        ];
        let mut ibms = Vec::new();
        let mut node_worlds = Vec::new();
        let mut node_locals = Vec::new();
        let mut node_parents = Vec::new();

        let rot_m90x = bbe_core::Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let anc_m = Mat4::from_scale_rotation_translation(s_ibm, rot_m90x, Vec3::ZERO);
        node_locals.push(anc_m);
        node_worlds.push(anc_m);
        node_parents.push(None);

        let mut joints = Vec::new();
        for (i, &bp) in bone_pts.iter().enumerate() {
            let bind_world = Mat4::from_scale_rotation_translation(
                Vec3::ONE / s_ibm,
                bbe_core::Quat::IDENTITY,
                bp,
            );
            let ibm = bind_world.inverse();
            ibms.push(ibm);
            let ni = i + 1;
            joints.push(ni);
            node_locals.push(Mat4::IDENTITY);
            node_worlds.push(bind_world);
            node_parents.push(if i == 0 { Some(0) } else { Some(i) });
        }

        let mut skin = SkinDef {
            joints,
            inverse_bind_matrices: ibms,
            joint_children: vec![vec![1], vec![2, 3, 4], vec![], vec![], vec![]],
            shared_bind_correction: None,
            fallback_bind_correction: None,
        };

        let mut body_pos = Vec::new();
        let mut body_j = Vec::new();
        let mut body_w = Vec::new();
        for (ji, &bp) in bone_pts.iter().enumerate() {
            for off in [Vec3::new(0.05, 0.0, 0.0), Vec3::new(-0.05, 0.02, 0.01)] {
                let raw_p = ((bp + off) - t_true) / k_true;
                body_pos.push(raw_p.to_array());
                body_j.push([ji as u16, 0, 0, 0]);
                body_w.push([1.0, 0.0, 0.0, 0.0]);
            }
        }

        let detected = detect_permuted_ibm_scale_fix(
            &body_pos,
            &body_j,
            &body_w,
            &skin,
            &node_locals,
            &node_parents,
            &node_worlds,
        );
        let (k_det, t_det) = detected.expect("permuted IBM scale fix should be detected");
        assert!((k_det - k_true).length() < 0.05, "k_det={k_det:?} k_true={k_true:?}");
        assert!((t_det - t_true).length() < 0.10, "t_det={t_det:?} t_true={t_true:?}");

        skin.shared_bind_correction = Some((k_det, t_det));
        let head_bp = bone_pts[4];
        let eye_raw = ((head_bp + Vec3::new(0.1, 0.05, 0.12)) - t_true) / k_true;
        let mut eye_pos = vec![eye_raw.to_array()];
        let mut eye_idx = vec![0u32];
        let eye_j = vec![[4u16, 0, 0, 0]];
        let eye_w = vec![[1.0_f32, 0.0, 0.0, 0.0]];
        let (bs, bo) = apply_gltf_bind_pose_skinning(
            &mut eye_pos,
            None,
            &mut eye_idx,
            &eye_j,
            &eye_w,
            None,
            None,
            &skin,
            &node_worlds,
            false,
        );
        assert!((bs - k_det).length() < 1e-4);
        assert!((bo - t_det).length() < 1e-4);
        let expected_eye = head_bp + Vec3::new(0.1, 0.05, 0.12);
        let err = (Vec3::from(eye_pos[0]) - expected_eye).length();
        assert!(err < 0.12, "single-joint eye mesh drifted by {err}");
    }

    #[test]
    fn png_alpha_probe_rejects_zlib_bomb_without_oom() {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write;
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&vec![0u8; 256 * 1024]).expect("write bomb");
        let idat_payload = enc.finish().expect("finish bomb");
        let mut png = Vec::new();
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&1u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&(ihdr.len() as u32).to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(&(idat_payload.len() as u32).to_be_bytes());
        png.extend_from_slice(b"IDAT");
        png.extend_from_slice(&idat_payload);
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IEND");
        png.extend_from_slice(&0u32.to_be_bytes());
        assert!(!super::is_binary_cutout_alpha_texture(&png));
    }

    #[test]
    fn wave3_deduplicate_and_reindex_eliminates_unindexed_face_corner_bloat() {
        // Two triangles forming a quad stored as 6 unindexed face-corner vertices (2 shared corners)
        let mut mesh = ImportedMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [-0.0, 0.0, 0.0], // -0.0 must weld with +0.0
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 6],
            uvs: vec![
                [0.0, 0.0],
                [1.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 1.0],
            ],
            colors: Vec::new(),
            indices: vec![0, 1, 2, 3, 4, 5],
            bounds_min: [0.0, 0.0, 0.0],
            bounds_max: [1.0, 1.0, 0.0],
            material: None,
            embedded_textures: Vec::new(),
            skin_joints: vec![[1, 0, 0, 0]; 6],
            skin_weights: vec![[255, 0, 0, 0]; 6],
            bind_positions: Vec::new(),
            bind_normals: Vec::new(),
        };
        let orig_tris: Vec<[f32; 3]> = mesh
            .indices
            .iter()
            .map(|&i| mesh.positions[i as usize])
            .collect();

        mesh.deduplicate_and_reindex();
        assert_eq!(mesh.positions.len(), 4, "6 unindexed quad corners must collapse to 4");
        assert_eq!(mesh.normals.len(), 4);
        assert_eq!(mesh.uvs.len(), 4);
        assert_eq!(mesh.skin_joints.len(), 4);
        assert_eq!(mesh.indices.len(), 6);
        let new_tris: Vec<[f32; 3]> = mesh
            .indices
            .iter()
            .map(|&i| mesh.positions[i as usize])
            .collect();
        assert_eq!(orig_tris, new_tris, "triangle geometry must be bit-identical");
    }

    #[test]
    fn wave4_deduplicate_and_reindex_aborts_on_out_of_bounds_index() {
        let mut mesh = ImportedMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            colors: Vec::new(),
            indices: vec![0, 1, 99],
            bounds_min: [0.0; 3],
            bounds_max: [1.0, 0.0, 0.0],
            material: None,
            embedded_textures: Vec::new(),
            skin_joints: Vec::new(),
            skin_weights: Vec::new(),
            bind_positions: Vec::new(),
            bind_normals: Vec::new(),
        };
        mesh.deduplicate_and_reindex();
        assert_eq!(mesh.positions.len(), 3, "must abort without mutating vertices");
        assert_eq!(mesh.indices, vec![0, 1, 99], "must preserve indices unchanged when corrupt");
    }
}
