use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use bbe_core::{Mat4, Quat, Vec3};

use crate::mesh_import::{
    ExtractedTexture, ImportedAnimChannel, ImportedAnimInterpolation, ImportedAnimationClip,
    ImportedBone, ImportedFilterMode, ImportedLight, ImportedLightKind, ImportedMaterial,
    ImportedMesh, ImportedScene, ImportedSceneNode, ImportedSkeleton, ImportedSubMesh,
    ImportedWrapMode, SkinDef, apply_gltf_bind_pose_skinning, compute_bounds,
    compute_scene_root_normalization, compute_smooth_normals, decompose_mat4_trs_yxz_deg,
    pack_gltf_skin_influences, quat_to_euler_yxz_deg, recenter_scene_submesh_pivots,
};

pub(crate) fn load_fbx_scene_bytes_v2(
    bytes: &[u8],
    base_dir: Option<&Path>,
    root_name: &str,
) -> Result<ImportedScene, String> {
    let mut opts = ufbx::LoadOpts::default();
    opts.target_axes = ufbx::CoordinateAxes::right_handed_y_up();
    opts.file_format = ufbx::FileFormat::Fbx;
    opts.target_unit_meters = 1.0;
    opts.space_conversion = ufbx::SpaceConversion::ModifyGeometry;
    opts.geometry_transform_handling = ufbx::GeometryTransformHandling::ModifyGeometry;
    opts.generate_missing_normals = true;
    opts.normalize_normals = true;
    opts.clean_skin_weights = true;
    opts.use_blender_pbr_material = true;
    opts.ignore_missing_external_files = true;

    let scene = ufbx::load_memory(bytes, opts).map_err(|e| format!("ufbx parse error: {e:?}"))?;
    convert_ufbx_scene(&scene, base_dir, root_name)
}

fn ufbx_mat_to_mat4(m: ufbx::Matrix) -> Mat4 {
    Mat4::from_cols_array(&[
        m.m00 as f32,
        m.m10 as f32,
        m.m20 as f32,
        0.0,
        m.m01 as f32,
        m.m11 as f32,
        m.m21 as f32,
        0.0,
        m.m02 as f32,
        m.m12 as f32,
        m.m22 as f32,
        0.0,
        m.m03 as f32,
        m.m13 as f32,
        m.m23 as f32,
        1.0,
    ])
}

fn sanitize_f32(v: f64, fallback: f32) -> f32 {
    let f = v as f32;
    if f.is_finite() { f } else { fallback }
}

fn sanitize_vec3(v: ufbx::Vec3, fallback: [f32; 3]) -> [f32; 3] {
    [
        sanitize_f32(v.x, fallback[0]),
        sanitize_f32(v.y, fallback[1]),
        sanitize_f32(v.z, fallback[2]),
    ]
}

fn sanitize_quat(q: ufbx::Quat) -> [f32; 4] {
    let x = sanitize_f32(q.x, 0.0);
    let y = sanitize_f32(q.y, 0.0);
    let z = sanitize_f32(q.z, 0.0);
    let w = sanitize_f32(q.w, 1.0);
    let len_sq = x * x + y * y + z * z + w * w;
    if len_sq.is_finite() && len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [x * inv, y * inv, z * inv, w * inv]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn infer_ext_from_bytes_or_name(bytes: &[u8], name: &str) -> &'static str {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "png";
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "jpg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "webp";
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpg"
    } else if lower.ends_with(".webp") {
        "webp"
    } else if lower.ends_with(".tga") {
        "tga"
    } else if lower.ends_with(".bmp") {
        "bmp"
    } else {
        "png"
    }
}

fn map_wrap(w: ufbx::WrapMode) -> ImportedWrapMode {
    match w {
        ufbx::WrapMode::Clamp => ImportedWrapMode::ClampToEdge,
        ufbx::WrapMode::Repeat => ImportedWrapMode::Repeat,
    }
}

fn convert_ufbx_scene(
    scene: &ufbx::Scene,
    base_dir: Option<&Path>,
    root_name: &str,
) -> Result<ImportedScene, String> {
    let mut textures: Vec<ExtractedTexture> = Vec::new();
    let mut tex_id_to_index: HashMap<u32, usize> = HashMap::new();

    for (ti, tex) in scene.textures.iter().enumerate() {
        let raw_bytes: Vec<u8> = if !tex.content.is_empty() {
            tex.content.to_vec()
        } else if let Some(ref vid) = tex.video
            && !vid.content.is_empty()
        {
            vid.content.to_vec()
        } else if let Some(dir) = base_dir {
            let candidates = [
                &*tex.relative_filename,
                &*tex.filename,
                &*tex.absolute_filename,
            ];
            let mut found = Vec::new();
            for cand in candidates {
                if cand.is_empty() {
                    continue;
                }
                let norm = cand.replace('\\', "/");
                if let Some(rel_p) = crate::import_guard::safe_resolve_companion_path(dir, &norm) {
                    if let Ok(data) = std::fs::read(&rel_p) {
                        found = data;
                        break;
                    }
                }
                let raw_p = Path::new(&norm);
                if let Some(fname) = raw_p.file_name().and_then(|f| f.to_str()) {
                    if let Some(p) = crate::import_guard::safe_resolve_companion_path(dir, fname) {
                        if let Ok(data) = std::fs::read(&p) {
                            found = data;
                            break;
                        }
                    }
                }
            }
            found
        } else {
            Vec::new()
        };

        if raw_bytes.is_empty() {
            continue;
        }
        let hint_name = if !tex.element.name.is_empty() {
            &*tex.element.name
        } else if !tex.relative_filename.is_empty() {
            &*tex.relative_filename
        } else {
            &*tex.filename
        };
        let ext = infer_ext_from_bytes_or_name(&raw_bytes, hint_name);
        let content_hash = fnv1a_64(&raw_bytes);
        let dedup_idx = textures
            .iter()
            .position(|existing| existing.content_hash == content_hash && existing.bytes == raw_bytes);
        let out_idx = if let Some(existing_idx) = dedup_idx {
            existing_idx
        } else {
            let stem = Path::new(&hint_name.replace('\\', "/"))
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("fbx_tex_{ti}"));
            let idx = textures.len();
            textures.push(ExtractedTexture {
                name: format!("{stem}.{ext}"),
                extension: ext.to_string(),
                content_hash,
                bytes: raw_bytes,
            });
            idx
        };
        tex_id_to_index.insert(tex.element.element_id, out_idx);
    }

    let resolve_tex = |map: &ufbx::MaterialMap| -> Option<usize> {
        let tex = map.texture.as_ref()?;
        tex_id_to_index.get(&tex.element.element_id).copied()
    };

    let mut materials: Vec<ImportedMaterial> = Vec::with_capacity(scene.materials.len());
    let mut mat_id_to_index: HashMap<u32, usize> = HashMap::new();
    for (mi, mat) in scene.materials.iter().enumerate() {
        let name = if mat.element.name.trim().is_empty() {
            format!("Material_{mi}")
        } else {
            mat.element.name.to_string()
        };
        let base_rgb = if mat.pbr.base_color.has_value {
            let c = mat.pbr.base_color.value_vec4;
            let f = if mat.pbr.base_factor.has_value {
                sanitize_f32(mat.pbr.base_factor.value_vec4.x, 1.0)
            } else {
                1.0
            };
            [
                (sanitize_f32(c.x, 1.0) * f).clamp(0.0, 1.0),
                (sanitize_f32(c.y, 1.0) * f).clamp(0.0, 1.0),
                (sanitize_f32(c.z, 1.0) * f).clamp(0.0, 1.0),
            ]
        } else if mat.fbx.diffuse_color.has_value {
            let c = mat.fbx.diffuse_color.value_vec4;
            let f = if mat.fbx.diffuse_factor.has_value {
                sanitize_f32(mat.fbx.diffuse_factor.value_vec4.x, 1.0)
            } else {
                1.0
            };
            [
                (sanitize_f32(c.x, 1.0) * f).clamp(0.0, 1.0),
                (sanitize_f32(c.y, 1.0) * f).clamp(0.0, 1.0),
                (sanitize_f32(c.z, 1.0) * f).clamp(0.0, 1.0),
            ]
        } else {
            [1.0, 1.0, 1.0]
        };

        let opacity = if mat.pbr.opacity.has_value {
            sanitize_f32(mat.pbr.opacity.value_vec4.x, 1.0).clamp(0.0, 1.0)
        } else if mat.fbx.transparency_factor.has_value {
            (1.0 - sanitize_f32(mat.fbx.transparency_factor.value_vec4.x, 0.0)).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let metallic = if mat.pbr.metalness.has_value {
            sanitize_f32(mat.pbr.metalness.value_vec4.x, 0.0).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let roughness = if mat.pbr.roughness.has_value {
            sanitize_f32(mat.pbr.roughness.value_vec4.x, 0.5).clamp(0.04, 1.0)
        } else if mat.fbx.specular_exponent.has_value {
            let exp = sanitize_f32(mat.fbx.specular_exponent.value_vec4.x, 20.0).max(0.0);
            (2.0 / (exp + 2.0)).sqrt().clamp(0.04, 1.0)
        } else {
            0.5
        };

        let em_factor = if mat.pbr.emission_factor.has_value {
            sanitize_f32(mat.pbr.emission_factor.value_vec4.x, 1.0).max(0.0)
        } else if mat.fbx.emission_factor.has_value {
            sanitize_f32(mat.fbx.emission_factor.value_vec4.x, 1.0).max(0.0)
        } else {
            0.0
        };
        let em_color = if mat.pbr.emission_color.has_value {
            let c = mat.pbr.emission_color.value_vec4;
            [
                sanitize_f32(c.x, 0.0),
                sanitize_f32(c.y, 0.0),
                sanitize_f32(c.z, 0.0),
            ]
        } else if mat.fbx.emission_color.has_value {
            let c = mat.fbx.emission_color.value_vec4;
            [
                sanitize_f32(c.x, 0.0),
                sanitize_f32(c.y, 0.0),
                sanitize_f32(c.z, 0.0),
            ]
        } else {
            [0.0, 0.0, 0.0]
        };

        let resolve_rel = |map: &ufbx::MaterialMap| -> Option<String> {
            let t = map.texture.as_ref()?;
            let cand = if !t.relative_filename.is_empty() {
                &*t.relative_filename
            } else if !t.filename.is_empty() {
                &*t.filename
            } else {
                &*t.absolute_filename
            };
            if cand.is_empty() {
                None
            } else {
                Some(cand.replace('\\', "/"))
            }
        };
        let albedo_tex_index = resolve_tex(&mat.pbr.base_color)
            .or_else(|| resolve_tex(&mat.fbx.diffuse_color));
        let albedo_rel_path = if albedo_tex_index.is_none() {
            resolve_rel(&mat.pbr.base_color).or_else(|| resolve_rel(&mat.fbx.diffuse_color))
        } else {
            None
        };
        let normal_tex_index = resolve_tex(&mat.pbr.normal_map)
            .or_else(|| resolve_tex(&mat.fbx.normal_map))
            .or_else(|| resolve_tex(&mat.fbx.bump));
        let normal_rel_path = if normal_tex_index.is_none() {
            resolve_rel(&mat.pbr.normal_map)
                .or_else(|| resolve_rel(&mat.fbx.normal_map))
                .or_else(|| resolve_rel(&mat.fbx.bump))
        } else {
            None
        };
        let metallic_tex_index = resolve_tex(&mat.pbr.metalness);
        let metallic_rel_path = if metallic_tex_index.is_none() {
            resolve_rel(&mat.pbr.metalness)
        } else {
            None
        };
        let roughness_tex_index = resolve_tex(&mat.pbr.roughness);
        let roughness_rel_path = if roughness_tex_index.is_none() {
            resolve_rel(&mat.pbr.roughness)
        } else {
            None
        };
        let occlusion_tex_index = resolve_tex(&mat.pbr.ambient_occlusion)
            .or_else(|| resolve_tex(&mat.fbx.ambient_color));
        let occlusion_rel_path = if occlusion_tex_index.is_none() {
            resolve_rel(&mat.pbr.ambient_occlusion)
                .or_else(|| resolve_rel(&mat.fbx.ambient_color))
        } else {
            None
        };
        let orm_tex_index = if metallic_tex_index.is_some() && metallic_tex_index == roughness_tex_index {
            metallic_tex_index
        } else {
            None
        };
        let emissive_tex_index = resolve_tex(&mat.pbr.emission_color)
            .or_else(|| resolve_tex(&mat.fbx.emission_color));
        let emissive_rel_path = if emissive_tex_index.is_none() {
            resolve_rel(&mat.pbr.emission_color).or_else(|| resolve_rel(&mat.fbx.emission_color))
        } else {
            None
        };

        let (wrap_u, wrap_v) = mat
            .pbr
            .base_color
            .texture
            .as_ref()
            .or(mat.fbx.diffuse_color.texture.as_ref())
            .map(|t| (map_wrap(t.wrap_u), map_wrap(t.wrap_v)))
            .unwrap_or((ImportedWrapMode::Repeat, ImportedWrapMode::Repeat));

        let alpha_mode = if opacity < 0.999 { 2 } else { 0 };
        let out_idx = materials.len();
        let mut out_mat = ImportedMaterial {
            name,
            base_color: [base_rgb[0], base_rgb[1], base_rgb[2], opacity],
            opacity,
            alpha_mode,
            alpha_cutoff: 0.5,
            metallic,
            roughness,
            emissive: em_color,
            emissive_strength: em_factor.max(0.0),
            albedo_tex_index,
            normal_tex_index,
            orm_tex_index,
            metallic_tex_index: if orm_tex_index.is_some() { None } else { metallic_tex_index },
            roughness_tex_index: if orm_tex_index.is_some() { None } else { roughness_tex_index },
            occlusion_tex_index,
            emissive_tex_index,
            albedo_rel_path,
            normal_rel_path,
            metallic_rel_path,
            roughness_rel_path,
            occlusion_rel_path,
            emissive_rel_path,
            wrap_u,
            wrap_v,
            filter: ImportedFilterMode::Linear,
            ..Default::default()
        };
        if (out_mat.alpha_mode == 2 || out_mat.alpha_mode == 0)
            && out_mat.opacity >= 0.95
            && let Some(ti) = out_mat.albedo_tex_index
            && let Some(tex) = textures.get(ti)
            && crate::mesh_import::is_binary_cutout_alpha_texture(&tex.bytes)
        {
            out_mat.alpha_mode = 1;
            out_mat.alpha_cutoff = 0.45;
        }
        materials.push(out_mat);
        mat_id_to_index.insert(mat.element.element_id, out_idx);
    }

    let mut lights: Vec<ImportedLight> = Vec::new();
    let mut light_id_to_index: HashMap<u32, usize> = HashMap::new();
    for (li, l) in scene.lights.iter().enumerate() {
        let kind = match l.type_ {
            ufbx::LightType::Directional => ImportedLightKind::Directional,
            ufbx::LightType::Spot => ImportedLightKind::Spot,
            _ => ImportedLightKind::Point,
        };
        let out_idx = lights.len();
        lights.push(ImportedLight {
            name: if l.element.name.trim().is_empty() {
                format!("Light_{li}")
            } else {
                l.element.name.to_string()
            },
            kind,
            color: sanitize_vec3(l.color, [1.0, 1.0, 1.0]),
            intensity: sanitize_f32(l.intensity, 1.0).max(0.0),
            range: 15.0,
            inner_cone_deg: sanitize_f32(l.inner_angle, 0.0),
            outer_cone_deg: sanitize_f32(l.outer_angle, 45.0),
        });
        light_id_to_index.insert(l.element.element_id, out_idx);
    }

    let node_count = scene.nodes.len();
    let mut node_locals: Vec<Mat4> = Vec::with_capacity(node_count);
    let mut node_worlds: Vec<Mat4> = Vec::with_capacity(node_count);
    let mut node_parents: Vec<Option<usize>> = vec![None; node_count];
    let mut node_names: Vec<String> = Vec::with_capacity(node_count);
    for (ni, n) in scene.nodes.iter().enumerate() {
        node_locals.push(ufbx_mat_to_mat4(n.node_to_parent));
        node_worlds.push(ufbx_mat_to_mat4(n.node_to_world));
        if let Some(ref p) = n.parent {
            let p_idx = p.element.typed_id as usize;
            if p_idx < node_count {
                node_parents[ni] = Some(p_idx);
            }
        }
        node_names.push(if n.element.name.trim().is_empty() {
            format!("Node_{ni}")
        } else {
            n.element.name.to_string()
        });
    }

    let mut is_bone_node = vec![false; node_count];
    let mut bone_ibm_by_node: HashMap<usize, Mat4> = HashMap::new();
    for skin in &scene.skin_deformers {
        for cluster in &skin.clusters {
            if let Some(ref bn) = cluster.bone_node {
                let b_ni = bn.element.typed_id as usize;
                if b_ni < node_count {
                    is_bone_node[b_ni] = true;
                    let g2b = ufbx_mat_to_mat4(cluster.geometry_to_bone);
                    if g2b.to_cols_array().iter().all(|v| v.is_finite()) {
                        bone_ibm_by_node.entry(b_ni).or_insert(g2b);
                    }
                }
            }
        }
    }
    for (ni, n) in scene.nodes.iter().enumerate() {
        if n.bone.is_some() {
            is_bone_node[ni] = true;
        }
    }

    let mut bone_node_indices: Vec<usize> = Vec::new();
    let mut node_to_bone_idx: HashMap<usize, usize> = HashMap::new();
    for ni in 0..node_count {
        if is_bone_node[ni] {
            let bi = bone_node_indices.len();
            bone_node_indices.push(ni);
            node_to_bone_idx.insert(ni, bi);
        }
    }

    let mut skeletons: Vec<ImportedSkeleton> = Vec::new();
    let mut global_skin_def: Option<SkinDef> = None;
    if !bone_node_indices.is_empty() {
        let mut bones: Vec<ImportedBone> = Vec::with_capacity(bone_node_indices.len());
        let mut ibms: Vec<Mat4> = Vec::with_capacity(bone_node_indices.len());
        for &ni in &bone_node_indices {
            let mut ancestor_bone: Option<usize> = None;
            let mut prefix = Mat4::IDENTITY;
            let mut chain: Vec<usize> = Vec::new();
            let mut cur = node_parents[ni];
            let mut guard = 0usize;
            while let Some(p) = cur {
                guard += 1;
                if guard > 256 {
                    break;
                }
                if let Some(&p_bi) = node_to_bone_idx.get(&p) {
                    ancestor_bone = Some(p_bi);
                    break;
                }
                if p != 0 {
                    chain.push(p);
                }
                cur = node_parents[p];
            }
            for &anc in chain.iter().rev() {
                prefix *= node_locals[anc];
            }
            let raw_local = node_locals[ni];
            let effective_local = prefix * raw_local;
            let (t, r_deg, s) = decompose_mat4_trs_yxz_deg(effective_local);
            let (rt, rr_deg, rs) = decompose_mat4_trs_yxz_deg(raw_local);
            let ibm = bone_ibm_by_node.get(&ni).copied().unwrap_or_else(|| {
                let w = node_worlds[ni];
                let det = w.determinant();
                if det.is_finite() && det.abs() > 1e-10 {
                    w.inverse()
                } else {
                    Mat4::IDENTITY
                }
            });
            let child_len = scene.nodes[ni]
                .children
                .iter()
                .filter(|c| node_to_bone_idx.contains_key(&(c.element.typed_id as usize)))
                .map(|c| {
                    let c_ni = c.element.typed_id as usize;
                    let p_w = node_worlds[ni].w_axis.truncate();
                    let c_w = node_worlds[c_ni].w_axis.truncate();
                    (c_w - p_w).length()
                })
                .fold(0.0_f32, f32::max);

            ibms.push(ibm);
            bones.push(ImportedBone {
                name: node_names[ni].clone(),
                node_index: ni,
                parent_bone: ancestor_bone,
                translation: t,
                rotation_deg: r_deg,
                scale: s,
                raw_local_translation: rt,
                raw_local_rotation_deg: rr_deg,
                raw_local_scale: rs,
                parent_prefix_matrix: prefix.to_cols_array(),
                rest_local_matrix: effective_local.to_cols_array(),
                length: child_len,
                inverse_bind_matrix: ibm.to_cols_array(),
            });
        }
        let mut joint_children: Vec<Vec<usize>> = vec![Vec::new(); bones.len()];
        for (bi, b) in bones.iter().enumerate() {
            if let Some(p_bi) = b.parent_bone
                && p_bi < joint_children.len()
            {
                joint_children[p_bi].push(bi);
            }
        }
        skeletons.push(ImportedSkeleton {
            name: "Skeleton_0".to_string(),
            bones,
            parent_source_node: None,
        });
        global_skin_def = Some(SkinDef {
            joints: bone_node_indices.clone(),
            inverse_bind_matrices: ibms,
            joint_children,
            shared_bind_correction: None,
            fallback_bind_correction: None,
        });
    }

    let mut submeshes: Vec<ImportedSubMesh> = Vec::new();
    let mut out_nodes: Vec<ImportedSceneNode> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut scene_min = [f32::INFINITY; 3];
    let mut scene_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;
    let mut tri_buf: Vec<u32> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn build_ufbx_mesh_parts(
        mesh: &ufbx::Mesh,
        node_materials: &ufbx::RefList<ufbx::Material>,
        mat_id_to_index: &HashMap<u32, usize>,
        materials: &[ImportedMaterial],
        node_to_bone_idx: &HashMap<usize, usize>,
        global_skin_def: Option<&SkinDef>,
        node_worlds: &[Mat4],
        submeshes: &mut Vec<ImportedSubMesh>,
        tri_buf: &mut Vec<u32>,
    ) -> (Vec<usize>, bool) {
        let skin_opt = mesh.skin_deformers.first();
        let mut cluster_to_bone: Vec<u16> = Vec::new();
        let is_skinned = if let (Some(skin), Some(_)) = (skin_opt, global_skin_def) {
            cluster_to_bone.reserve(skin.clusters.len());
            for cl in &skin.clusters {
                let bi = cl
                    .bone_node
                    .as_ref()
                    .and_then(|bn| node_to_bone_idx.get(&(bn.element.typed_id as usize)).copied())
                    .unwrap_or(0) as u16;
                cluster_to_bone.push(bi);
            }
            !skin.clusters.is_empty() && !skin.vertices.is_empty()
        } else {
            false
        };

        let mesh_name = if mesh.element.name.trim().is_empty() {
            format!("Mesh_{}", mesh.element.typed_id)
        } else {
            mesh.element.name.to_string()
        };

        let mut parts: Vec<(Option<usize>, Vec<u32>)> = Vec::new();
        if !mesh.material_parts.is_empty() {
            for part in &mesh.material_parts {
                if part.num_triangles == 0 {
                    continue;
                }
                let mat_ref = node_materials
                    .get(part.index as usize)
                    .or_else(|| mesh.materials.get(part.index as usize));
                let mat_idx = mat_ref
                    .and_then(|m| mat_id_to_index.get(&m.element.element_id).copied());
                let faces: Vec<u32> = part.face_indices.iter().copied().collect();
                parts.push((mat_idx, faces));
            }
        }
        if parts.is_empty() && mesh.num_faces > 0 {
            let mat_idx = node_materials
                .first()
                .or_else(|| mesh.materials.first())
                .and_then(|m| mat_id_to_index.get(&m.element.element_id).copied());
            let faces: Vec<u32> = (0..mesh.num_faces as u32).collect();
            parts.push((mat_idx, faces));
        }

        let part_count = parts.len();
        let mut created: Vec<usize> = Vec::new();
        for (p_idx, (mat_idx, face_list)) in parts.into_iter().enumerate() {
            let mut positions: Vec<[f32; 3]> = Vec::new();
            let mut normals: Vec<[f32; 3]> = Vec::new();
            let mut uvs: Vec<[f32; 2]> = Vec::new();
            let mut colors: Vec<[f32; 3]> = Vec::new();
            let mut indices: Vec<u32> = Vec::new();
            let mut joints0: Vec<[u16; 4]> = Vec::new();
            let mut weights0: Vec<[f32; 4]> = Vec::new();
            let mut joints1: Vec<[u16; 4]> = Vec::new();
            let mut weights1: Vec<[f32; 4]> = Vec::new();
            let mut any_second_set = false;
            let has_colors = mesh.vertex_color.exists;
            let has_normals = mesh.vertex_normal.exists;
            let has_uvs = mesh.vertex_uv.exists;

            for face_idx in face_list {
                let Some(&face) = mesh.faces.get(face_idx as usize) else {
                    continue;
                };
                if face.num_indices < 3 {
                    continue;
                }
                let max_tris = face.num_indices.saturating_sub(2) as usize;
                tri_buf.resize(max_tris * 3, 0);
                let num_tris = ufbx::triangulate_face_vec(tri_buf, mesh, face) as usize;
                for &corner_idx in &tri_buf[..num_tris * 3] {
                    let ci = corner_idx as usize;
                    let pos = sanitize_vec3(mesh.vertex_position[ci], [0.0, 0.0, 0.0]);
                    let nrm = if has_normals {
                        sanitize_vec3(mesh.vertex_normal[ci], [0.0, 1.0, 0.0])
                    } else {
                        [0.0, 1.0, 0.0]
                    };
                    let uv = if has_uvs {
                        let raw_uv = mesh.vertex_uv[ci];
                        [
                            sanitize_f32(raw_uv.x, 0.0),
                            1.0 - sanitize_f32(raw_uv.y, 0.0),
                        ]
                    } else {
                        [0.0, 0.0]
                    };
                    let v_out = positions.len() as u32;
                    positions.push(pos);
                    normals.push(nrm);
                    uvs.push(uv);
                    if has_colors {
                        let c = mesh.vertex_color[ci];
                        colors.push([
                            sanitize_f32(c.x, 1.0).clamp(0.0, 1.0),
                            sanitize_f32(c.y, 1.0).clamp(0.0, 1.0),
                            sanitize_f32(c.z, 1.0).clamp(0.0, 1.0),
                        ]);
                    }
                    indices.push(v_out);

                    if is_skinned
                        && let Some(skin) = skin_opt
                    {
                        let orig_vi = mesh.vertex_indices[ci] as usize;
                        let mut j0 = [0u16; 4];
                        let mut w0 = [0.0f32; 4];
                        let mut j1 = [0u16; 4];
                        let mut w1 = [0.0f32; 4];
                        if let Some(sv) = skin.vertices.get(orig_vi) {
                            let start = sv.weight_begin as usize;
                            let count = (sv.num_weights as usize).min(8);
                            for k in 0..count {
                                if let Some(sw) = skin.weights.get(start + k) {
                                    let bi = cluster_to_bone
                                        .get(sw.cluster_index as usize)
                                        .copied()
                                        .unwrap_or(0);
                                    let w = sanitize_f32(sw.weight, 0.0).max(0.0);
                                    if k < 4 {
                                        j0[k] = bi;
                                        w0[k] = w;
                                    } else {
                                        j1[k - 4] = bi;
                                        w1[k - 4] = w;
                                        if w > 1e-6 {
                                            any_second_set = true;
                                        }
                                    }
                                }
                            }
                        }
                        joints0.push(j0);
                        weights0.push(w0);
                        joints1.push(j1);
                        weights1.push(w1);
                    }
                }
            }

            if positions.is_empty() || indices.is_empty() {
                continue;
            }
            if !has_normals {
                normals = compute_smooth_normals(&positions, &indices);
            }

            let mut bind_positions: Vec<[f32; 3]> = Vec::new();
            let mut bind_normals: Vec<[f32; 3]> = Vec::new();
            let mut skin_joints: Vec<[u16; 4]> = Vec::new();
            let mut skin_weights: Vec<[u8; 4]> = Vec::new();

            if is_skinned
                && let Some(skin_def) = global_skin_def
                && joints0.len() == positions.len()
            {
                let raw_bind_pos = positions.clone();
                let raw_bind_nrm = normals.clone();
                let j1_slice = if any_second_set {
                    Some(joints1.as_slice())
                } else {
                    None
                };
                let w1_slice = if any_second_set {
                    Some(weights1.as_slice())
                } else {
                    None
                };
                let (bind_scale, bind_offset) = apply_gltf_bind_pose_skinning(
                    &mut positions,
                    Some(&mut normals),
                    &mut indices,
                    &joints0,
                    &weights0,
                    j1_slice,
                    w1_slice,
                    skin_def,
                    node_worlds,
                    false,
                );
                let (bp, bn) = crate::mesh_import::transform_bind_vertices_to_ibm_space(
                    raw_bind_pos,
                    raw_bind_nrm,
                    bind_scale,
                    bind_offset,
                );
                bind_positions = bp;
                bind_normals = bn;
                let (pj, pw) =
                    pack_gltf_skin_influences(&joints0, &weights0, j1_slice, w1_slice);
                skin_joints = pj;
                skin_weights = pw;
            }

            let (bounds_min, bounds_max) = compute_bounds(&positions);
            let sub_name = if part_count <= 1 {
                mesh_name.clone()
            } else {
                format!("{mesh_name}_{p_idx}")
            };
            let sub_idx = submeshes.len();
            let mut mesh = ImportedMesh {
                positions,
                normals,
                uvs,
                colors,
                indices,
                bounds_min,
                bounds_max,
                material: mat_idx.and_then(|mi| materials.get(mi).cloned()),
                embedded_textures: Vec::new(),
                skin_joints,
                skin_weights,
                bind_positions,
                bind_normals,
            };
            mesh.deduplicate_and_reindex();
            submeshes.push(ImportedSubMesh {
                name: sub_name,
                mesh,
                material_index: mat_idx,
                pivot_offset: [0.0; 3],
            });
            created.push(sub_idx);
        }

        (created, is_skinned)
    }

    #[allow(clippy::too_many_arguments)]
    fn traverse_ufbx_node(
        ni: usize,
        parent_out_idx: Option<usize>,
        parent_bone: Option<(usize, usize)>,
        scene: &ufbx::Scene,
        node_locals: &[Mat4],
        node_worlds: &[Mat4],
        node_names: &[String],
        is_bone_node: &[bool],
        node_to_bone_idx: &HashMap<usize, usize>,
        mat_id_to_index: &HashMap<u32, usize>,
        light_id_to_index: &HashMap<u32, usize>,
        materials: &[ImportedMaterial],
        global_skin_def: Option<&SkinDef>,
        submeshes: &mut Vec<ImportedSubMesh>,
        out_nodes: &mut Vec<ImportedSceneNode>,
        tri_buf: &mut Vec<u32>,
        scene_min: &mut [f32; 3],
        scene_max: &mut [f32; 3],
        has_bounds: &mut bool,
        depth: usize,
    ) {
        if depth > 256 || ni >= scene.nodes.len() {
            return;
        }
        let node = &scene.nodes[ni];
        let is_root = ni == 0 && node.parent.is_none();
        if is_root {
            for child in &node.children {
                traverse_ufbx_node(
                    child.element.typed_id as usize,
                    None,
                    None,
                    scene,
                    node_locals,
                    node_worlds,
                    node_names,
                    is_bone_node,
                    node_to_bone_idx,
                    mat_id_to_index,
                    light_id_to_index,
                    materials,
                    global_skin_def,
                    submeshes,
                    out_nodes,
                    tri_buf,
                    scene_min,
                    scene_max,
                    has_bounds,
                    depth + 1,
                );
            }
            return;
        }

        let is_joint = is_bone_node[ni];
        let light_idx = node
            .light
            .as_ref()
            .and_then(|l| light_id_to_index.get(&l.element.element_id).copied());
        let (submesh_indices, is_skinned) = if let Some(ref mesh) = node.mesh {
            build_ufbx_mesh_parts(
                mesh,
                &node.materials,
                mat_id_to_index,
                materials,
                node_to_bone_idx,
                global_skin_def,
                node_worlds,
                submeshes,
                tri_buf,
            )
        } else {
            (Vec::new(), false)
        };

        if !submesh_indices.is_empty() {
            let world_m = if is_skinned {
                Mat4::IDENTITY
            } else {
                node_worlds[ni]
            };
            for &si in &submesh_indices {
                for p in &submeshes[si].mesh.positions {
                    let wp = world_m.transform_point3(Vec3::from_array(*p));
                    if wp.is_finite() {
                        scene_min[0] = scene_min[0].min(wp.x);
                        scene_min[1] = scene_min[1].min(wp.y);
                        scene_min[2] = scene_min[2].min(wp.z);
                        scene_max[0] = scene_max[0].max(wp.x);
                        scene_max[1] = scene_max[1].max(wp.y);
                        scene_max[2] = scene_max[2].max(wp.z);
                        *has_bounds = true;
                    }
                }
            }
        }

        if is_joint {
            let bone_ref = node_to_bone_idx.get(&ni).copied().map(|bi| (0usize, bi));
            if !submesh_indices.is_empty() || light_idx.is_some() {
                out_nodes.push(ImportedSceneNode {
                    name: node_names[ni].clone(),
                    parent: None,
                    parent_bone: if is_skinned { None } else { bone_ref },
                    translation: [0.0; 3],
                    rotation_deg: [0.0; 3],
                    scale: [1.0; 3],
                    submesh_indices,
                    light_index: light_idx,
                    skin_index: if is_skinned { Some(0) } else { None },
                    source_node_index: Some(ni),
                    custom_properties: BTreeMap::new(),
                });
            }
            for child in &node.children {
                traverse_ufbx_node(
                    child.element.typed_id as usize,
                    None,
                    bone_ref,
                    scene,
                    node_locals,
                    node_worlds,
                    node_names,
                    is_bone_node,
                    node_to_bone_idx,
                    mat_id_to_index,
                    light_id_to_index,
                    materials,
                    global_skin_def,
                    submeshes,
                    out_nodes,
                    tri_buf,
                    scene_min,
                    scene_max,
                    has_bounds,
                    depth + 1,
                );
            }
            return;
        }

        let (translation, rotation_deg, scale) = if is_skinned {
            ([0.0; 3], [0.0; 3], [1.0; 3])
        } else {
            decompose_mat4_trs_yxz_deg(node_locals[ni])
        };

        let my_out_idx = out_nodes.len();
        out_nodes.push(ImportedSceneNode {
            name: node_names[ni].clone(),
            parent: if is_skinned { None } else { parent_out_idx },
            parent_bone: if is_skinned { None } else { parent_bone },
            translation,
            rotation_deg,
            scale,
            submesh_indices,
            light_index: light_idx,
            skin_index: if is_skinned { Some(0) } else { None },
            source_node_index: Some(ni),
            custom_properties: BTreeMap::new(),
        });

        for child in &node.children {
            traverse_ufbx_node(
                child.element.typed_id as usize,
                Some(my_out_idx),
                None,
                scene,
                node_locals,
                node_worlds,
                node_names,
                is_bone_node,
                node_to_bone_idx,
                mat_id_to_index,
                light_id_to_index,
                materials,
                global_skin_def,
                submeshes,
                out_nodes,
                tri_buf,
                scene_min,
                scene_max,
                has_bounds,
                depth + 1,
            );
        }
    }

    if !scene.nodes.is_empty() {
        traverse_ufbx_node(
            0,
            None,
            None,
            scene,
            &node_locals,
            &node_worlds,
            &node_names,
            &is_bone_node,
            &node_to_bone_idx,
            &mat_id_to_index,
            &light_id_to_index,
            &materials,
            global_skin_def.as_ref(),
            &mut submeshes,
            &mut out_nodes,
            &mut tri_buf,
            &mut scene_min,
            &mut scene_max,
            &mut has_bounds,
            0,
        );
    }

    let mut animations: Vec<ImportedAnimationClip> = Vec::new();
    for (ai, stack) in scene.anim_stacks.iter().enumerate() {
        let mut bake_opts = ufbx::BakeOpts::default();
        bake_opts.trim_start_time = true;
        bake_opts.resample_rate = 30.0;
        let Ok(baked) = ufbx::bake_anim(scene, &stack.anim, bake_opts) else {
            warnings.push(format!("Failed to bake FBX animation stack {ai}"));
            continue;
        };
        let clip_name = if stack.element.name.trim().is_empty() {
            format!("Animation_{ai}")
        } else {
            stack.element.name.to_string()
        };
        let mut clip_duration = sanitize_f32(baked.playback_duration, 0.0).max(0.0);
        let mut channels: Vec<ImportedAnimChannel> = Vec::new();

        for bn in &baked.nodes {
            let target_node = bn.typed_id as usize;
            if target_node == 0 || target_node >= node_count {
                continue;
            }
            let target_name = node_names[target_node].clone();

            if !bn.translation_keys.is_empty() && (!bn.constant_translation || bn.translation_keys.len() > 1) {
                let mut times = Vec::with_capacity(bn.translation_keys.len());
                let mut values = Vec::with_capacity(bn.translation_keys.len());
                for k in &bn.translation_keys {
                    let t = sanitize_f32(k.time, 0.0).max(0.0);
                    times.push(t);
                    values.push(sanitize_vec3(k.value, [0.0, 0.0, 0.0]));
                }
                let dur = times.last().copied().unwrap_or(0.0).max(0.0);
                clip_duration = clip_duration.max(dur);
                channels.push(ImportedAnimChannel {
                    target_node,
                    target_name: target_name.clone(),
                    property: "translation".to_string(),
                    interpolation: ImportedAnimInterpolation::Linear,
                    keyframe_count: times.len(),
                    duration_secs: dur,
                    times,
                    values,
                    ..Default::default()
                });
            }

            if !bn.rotation_keys.is_empty() && (!bn.constant_rotation || bn.rotation_keys.len() > 1) {
                let mut times = Vec::with_capacity(bn.rotation_keys.len());
                let mut rotations = Vec::with_capacity(bn.rotation_keys.len());
                let mut values = Vec::with_capacity(bn.rotation_keys.len());
                for k in &bn.rotation_keys {
                    let t = sanitize_f32(k.time, 0.0).max(0.0);
                    let q = sanitize_quat(k.value);
                    times.push(t);
                    rotations.push(q);
                    values.push(quat_to_euler_yxz_deg(Quat::from_xyzw(
                        q[0], q[1], q[2], q[3],
                    )));
                }
                let dur = times.last().copied().unwrap_or(0.0).max(0.0);
                clip_duration = clip_duration.max(dur);
                channels.push(ImportedAnimChannel {
                    target_node,
                    target_name: target_name.clone(),
                    property: "rotation".to_string(),
                    interpolation: ImportedAnimInterpolation::Linear,
                    keyframe_count: times.len(),
                    duration_secs: dur,
                    times,
                    values,
                    rotations,
                    ..Default::default()
                });
            }

            if !bn.scale_keys.is_empty() && (!bn.constant_scale || bn.scale_keys.len() > 1) {
                let mut times = Vec::with_capacity(bn.scale_keys.len());
                let mut values = Vec::with_capacity(bn.scale_keys.len());
                for k in &bn.scale_keys {
                    let t = sanitize_f32(k.time, 0.0).max(0.0);
                    times.push(t);
                    values.push(sanitize_vec3(k.value, [1.0, 1.0, 1.0]));
                }
                let dur = times.last().copied().unwrap_or(0.0).max(0.0);
                clip_duration = clip_duration.max(dur);
                channels.push(ImportedAnimChannel {
                    target_node,
                    target_name: target_name.clone(),
                    property: "scale".to_string(),
                    interpolation: ImportedAnimInterpolation::Linear,
                    keyframe_count: times.len(),
                    duration_secs: dur,
                    times,
                    values,
                    ..Default::default()
                });
            }
        }

        if !channels.is_empty() {
            animations.push(ImportedAnimationClip {
                name: clip_name,
                duration_secs: clip_duration,
                channels,
            });
        }
    }

    if submeshes.is_empty() {
        return Err("ufbx scene contained no geometry".to_string());
    }

    recenter_scene_submesh_pivots(&mut out_nodes, &mut submeshes);

    if !has_bounds {
        scene_min = [0.0; 3];
        scene_max = [0.0; 3];
    }
    let (root_scale, root_offset) =
        compute_scene_root_normalization(scene_min, scene_max, has_bounds);

    Ok(ImportedScene {
        root_name: root_name.to_string(),
        nodes: out_nodes,
        submeshes,
        materials,
        textures,
        lights,
        skeletons,
        animations,
        bounds_min: scene_min,
        bounds_max: scene_max,
        root_scale,
        root_offset,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ufbx_loads_ascii_fbx_with_z_up_unit_scale_materials_and_native_quat_animation() {
        let ascii = r#"; FBX 7.4.0 project file
FBXHeaderExtension: {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
}
GlobalSettings: {
    Version: 1000
    Properties70: {
        P: "UpAxis", "int", "Integer", "",2
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",1
        P: "FrontAxisSign", "int", "Integer", "",-1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",100
    }
}
Objects: {
    Geometry: 100, "Geometry::BoxGeo", "Mesh" {
        Vertices: *12 {
            a: 0,0,0,1,0,0,1,0,1,0,0,1
        }
        PolygonVertexIndex: *4 {
            a: 0,1,2,-4
        }
        LayerElementUV: 0 {
            Version: 101
            MappingInformationType: "ByPolygonVertex"
            ReferenceInformationType: "Direct"
            UV: *8 {
                a: 0,0,1,0,1,1,0,1
            }
        }
        LayerElementMaterial: 0 {
            Version: 101
            MappingInformationType: "AllSame"
            ReferenceInformationType: "IndexToDirect"
            Materials: *1 {
                a: 0
            }
        }
        Layer: 0 {
            Version: 100
            LayerElement: {
                Type: "LayerElementUV"
                TypedIndex: 0
            }
            LayerElement: {
                Type: "LayerElementMaterial"
                TypedIndex: 0
            }
        }
    }
    Model: 200, "Model::RiggedBox", "Mesh" {
        Version: 232
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",0,0,1
        }
    }
    Material: 300, "Material::PaintedRed", "" {
        Version: 102
        ShadingModel: "phong"
        Properties70: {
            P: "DiffuseColor", "Color", "", "A",0.8,0.2,0.1
            P: "ShininessExponent", "Number", "", "A",32
        }
    }
    AnimationStack: 400, "AnimStack::Spin", "" {
        Properties70: {
            P: "LocalStart", "KTime", "Time", "",0
            P: "LocalStop", "KTime", "Time", "",46186158000
        }
    }
    AnimationLayer: 401, "AnimLayer::BaseLayer", "" {
    }
    AnimationCurveNode: 402, "AnimCurveNode::R", "" {
        Properties70: {
            P: "d|X", "Number", "", "A",0
            P: "d|Y", "Number", "", "A",0
            P: "d|Z", "Number", "", "A",0
        }
    }
    AnimationCurve: 403, "AnimCurve::", "" {
        KeyTime: *2 {
            a: 0,46186158000
        }
        KeyValueFloat: *2 {
            a: 0,90
        }
        KeyAttrFlags: *1 {
            a: 24836
        }
        KeyAttrDataFloat: *4 {
            a: 0,0,0,0
        }
        KeyAttrRefCount: *1 {
            a: 2
        }
    }
}
Connections: {
    C: "OO",200,0
    C: "OO",100,200
    C: "OO",300,200
    C: "OO",401,400
    C: "OO",402,401
    C: "OP",402,200,"Lcl Rotation"
    C: "OP",403,402,"d|Z"
}
"#;
        let scene = load_fbx_scene_bytes_v2(ascii.as_bytes(), None, "TestFbx")
            .expect("ufbx should load ASCII FBX");
        assert_eq!(scene.root_name, "TestFbx");
        assert_eq!(scene.submeshes.len(), 1);
        assert_eq!(scene.submeshes[0].mesh.indices.len(), 6);
        assert_eq!(scene.materials.len(), 1);
        assert!((scene.materials[0].base_color[0] - 0.8).abs() < 1e-4);
        assert_eq!(scene.animations.len(), 1);
        let clip = &scene.animations[0];
        assert!(clip.duration_secs > 0.9);
        let rot_ch = clip
            .channels
            .iter()
            .find(|c| c.property == "rotation")
            .expect("expected baked rotation channel");
        assert!(!rot_ch.rotations.is_empty());
        assert_eq!(rot_ch.rotations.len(), rot_ch.times.len());
        for q in &rot_ch.rotations {
            let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            assert!((len - 1.0).abs() < 1e-3);
        }
    }
    #[test]
    fn ufbx_loads_skinned_mesh_skeleton_and_bone_attached_rigid_prop() {
        let ascii = r#"; FBX 7.4.0 project file
FBXHeaderExtension: {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
}
GlobalSettings: {
    Version: 1000
    Properties70: {
        P: "UpAxis", "int", "Integer", "",1
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",2
        P: "FrontAxisSign", "int", "Integer", "",1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",100
    }
}
Objects: {
    Geometry: 100, "Geometry::BodyGeo", "Mesh" {
        Vertices: *9 {
            a: 0,0,0,1,0,0,0,1,0
        }
        PolygonVertexIndex: *3 {
            a: 0,1,-3
        }
    }
    Geometry: 101, "Geometry::BatGeo", "Mesh" {
        Vertices: *9 {
            a: 0,0,0,0.2,0,0,0,0.5,0
        }
        PolygonVertexIndex: *3 {
            a: 0,1,-3
        }
    }
    Model: 200, "Model::Body", "Mesh" {
        Version: 232
    }
    Model: 201, "Model::RootBone", "LimbNode" {
        Version: 232
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",0,1,0
        }
    }
    NodeAttribute: 202, "NodeAttribute::RootBoneAttr", "LimbNode" {
        TypeFlags: "Skeleton"
    }
    Model: 203, "Model::HandBone", "LimbNode" {
        Version: 232
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",0.5,0,0
        }
    }
    NodeAttribute: 204, "NodeAttribute::HandBoneAttr", "LimbNode" {
        TypeFlags: "Skeleton"
    }
    Model: 205, "Model::BatProp", "Mesh" {
        Version: 232
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",0,0.1,0
        }
    }
    Deformer: 300, "Deformer::BodySkin", "Skin" {
        Version: 101
    }
    Deformer: 301, "SubDeformer::HandCluster", "Cluster" {
        Version: 100
        Indexes: *3 {
            a: 0,1,2
        }
        Weights: *3 {
            a: 1,1,1
        }
        Transform: *16 {
            a: 1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1
        }
        TransformLink: *16 {
            a: 1,0,0,0,0,1,0,0,0,0,1,0,0.5,1,0,1
        }
    }
}
Connections: {
    C: "OO",200,0
    C: "OO",100,200
    C: "OO",201,0
    C: "OO",202,201
    C: "OO",203,201
    C: "OO",204,203
    C: "OO",205,203
    C: "OO",101,205
    C: "OO",300,100
    C: "OO",301,300
    C: "OO",203,301
}
"#;
        let scene = load_fbx_scene_bytes_v2(ascii.as_bytes(), None, "RiggedFbx")
            .expect("ufbx should load rigged FBX");
        assert_eq!(scene.skeletons.len(), 1);
        assert_eq!(scene.skeletons[0].bones.len(), 2);
        assert_eq!(scene.skeletons[0].bones[0].name, "RootBone");
        assert_eq!(scene.skeletons[0].bones[1].name, "HandBone");
        assert_eq!(scene.skeletons[0].bones[1].parent_bone, Some(0));

        let body_node = scene.nodes.iter().find(|n| n.name == "Body").expect("Body node");
        assert_eq!(body_node.skin_index, Some(0));
        let body_sub = &scene.submeshes[body_node.submesh_indices[0]];
        assert_eq!(body_sub.mesh.skin_joints.len(), 3);
        assert_eq!(body_sub.mesh.skin_weights.len(), 3);
        assert_eq!(body_sub.mesh.skin_joints[0][0], 1);
        assert_eq!(body_sub.mesh.skin_weights[0][0], 255);

        let bat_node = scene.nodes.iter().find(|n| n.name == "BatProp").expect("BatProp node");
        assert_eq!(bat_node.parent_bone, Some((0, 1)));
        assert_eq!(bat_node.skin_index, None);
    }

}
