use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use bbe_core::{Mat4, Quat, Vec3};

use crate::mesh_import::{
    ExtractedTexture, ImportedAnimChannel, ImportedAnimInterpolation, ImportedAnimationClip,
    ImportedBone, ImportedFilterMode, ImportedLight, ImportedLightKind, ImportedMaterial,
    ImportedMesh, ImportedScene, ImportedSceneNode, ImportedSkeleton, ImportedSubMesh,
    ImportedWrapMode, SkinDef, TextureTransform, apply_gltf_bind_pose_skinning, compute_bind_pose_offset_correction, compute_bounds, detect_permuted_ibm_scale_fix,
    compute_scene_root_normalization, compute_smooth_normals, decode_data_uri,
    decompose_mat4_trs_yxz_deg, expand_gltf_primitive_indices, pack_gltf_skin_influences,
    quat_to_euler_yxz_deg, recenter_scene_submesh_pivots, transform_bind_vertices_to_ibm_space,
};

const FALLBACK_LEGACY: &str = "FALLBACK_LEGACY";

pub(crate) fn load_glb_scene_bytes_v2<F: FnMut(f32, &str)>(
    bytes: &[u8],
    root_name: &str,
    on_progress: &mut F,
) -> Result<ImportedScene, String> {
    let gltf = gltf::Gltf::from_slice_without_validation(bytes).map_err(|e| format!("gltf parse error: {e}"))?;
    load_parsed_gltf(gltf, None, root_name, on_progress)
}

pub(crate) fn load_gltf_scene_str_v2<F: FnMut(f32, &str)>(
    src: &str,
    base_dir: Option<&Path>,
    root_name: &str,
    on_progress: &mut F,
) -> Result<ImportedScene, String> {
    let gltf =
        gltf::Gltf::from_slice_without_validation(src.as_bytes()).map_err(|e| format!("gltf parse error: {e}"))?;
    load_parsed_gltf(gltf, base_dir, root_name, on_progress)
}

fn load_parsed_gltf<F: FnMut(f32, &str)>(
    gltf: gltf::Gltf,
    base_dir: Option<&Path>,
    root_name: &str,
    on_progress: &mut F,
) -> Result<ImportedScene, String> {
    let doc = gltf.document;
    for ext in doc.extensions_required() {
        if ext == "KHR_draco_mesh_compression" {
            return Err(
                "glTF requires KHR_draco_mesh_compression which is not supported".to_string(),
            );
        }
        if ext == "KHR_mesh_quantization" || ext == "KHR_texture_basisu" {
            return Err(FALLBACK_LEGACY.to_string());
        }
    }
    for ext in doc.extensions_used() {
        if ext == "KHR_mesh_quantization" || ext == "KHR_texture_basisu" {
            return Err(FALLBACK_LEGACY.to_string());
        }
    }
    if doc.textures().any(|t| t.source().is_none()) {
        return Err(FALLBACK_LEGACY.to_string());
    }

    on_progress(0.35, "Resolving glTF buffers");
    let mut buffers: Vec<Vec<u8>> = Vec::with_capacity(doc.buffers().len());
    let mut blob = gltf.blob;
    for buf in doc.buffers() {
        match buf.source() {
            gltf::buffer::Source::Bin => {
                buffers.push(blob.take().unwrap_or_default());
            }
            gltf::buffer::Source::Uri(uri) => {
                if uri.starts_with("data:") {
                    buffers.push(decode_data_uri(uri)?);
                } else if let Some(dir) = base_dir {
                    let path = crate::import_guard::safe_resolve_companion_path(dir, uri)
                        .ok_or_else(|| format!("rejected unsafe external buffer path '{uri}'"))?;
                    let data = std::fs::read(&path)
                        .map_err(|e| format!("failed to read external buffer '{uri}': {e}"))?;
                    buffers.push(data);
                } else {
                    buffers.push(Vec::new());
                }
            }
        }
    }

    on_progress(0.45, "Extracting textures and materials");
    let mut textures: Vec<ExtractedTexture> = Vec::with_capacity(doc.images().len());
    let mut image_to_tex_index: Vec<usize> = Vec::with_capacity(doc.images().len());
    for (img_idx, img) in doc.images().enumerate() {
        let base_name = img
            .name()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("tex_{img_idx}"));
        let (raw, ext) = match img.source() {
            gltf::image::Source::View { view, mime_type } => {
                let b_idx = view.buffer().index();
                let start = view.offset();
                let end = start.saturating_add(view.length());
                let raw = buffers
                    .get(b_idx)
                    .and_then(|b| b.get(start..end))
                    .map(|s| s.to_vec())
                    .unwrap_or_default();
                (raw, mime_to_ext(mime_type).to_string())
            }
            gltf::image::Source::Uri { uri, mime_type } => {
                let (raw, mime) = if uri.starts_with("data:") {
                    let mime = mime_type
                        .map(str::to_string)
                        .unwrap_or_else(|| infer_data_uri_mime(uri));
                    (decode_data_uri(uri).unwrap_or_default(), mime)
                } else if let Some(dir) = base_dir {
                    let raw = crate::import_guard::safe_resolve_companion_path(dir, uri)
                        .and_then(|p| std::fs::read(&p).ok())
                        .unwrap_or_default();
                    let mime = mime_type
                        .map(str::to_string)
                        .unwrap_or_else(|| infer_path_mime(uri));
                    (raw, mime)
                } else {
                    (
                        Vec::new(),
                        mime_type
                            .map(str::to_string)
                            .unwrap_or_else(|| "image/png".to_string()),
                    )
                };
                (raw, mime_to_ext(&mime).to_string())
            }
        };
        let content_hash = fnv1a_64(&raw);
        let dedup_idx = if !raw.is_empty() {
            textures
                .iter()
                .position(|existing| existing.content_hash == content_hash && existing.bytes == raw)
        } else {
            None
        };
        if let Some(existing_idx) = dedup_idx {
            image_to_tex_index.push(existing_idx);
        } else {
            let idx = textures.len();
            textures.push(ExtractedTexture {
                name: format!("{base_name}.{ext}"),
                extension: ext,
                content_hash,
                bytes: raw,
            });
            image_to_tex_index.push(idx);
        }
    }
    let resolve_img = |img: Option<gltf::Image<'_>>| -> Option<usize> {
        img.and_then(|i| image_to_tex_index.get(i.index()).copied())
    };

    let mut materials: Vec<ImportedMaterial> = Vec::with_capacity(doc.materials().len());
    for (m_idx, mat) in doc.materials().enumerate() {
        let pbr = mat.pbr_metallic_roughness();
        let mut out = ImportedMaterial {
            name: mat
                .name()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Material_{m_idx}")),
            base_color: pbr.base_color_factor(),
            opacity: pbr.base_color_factor()[3],
            alpha_mode: match mat.alpha_mode() {
                gltf::material::AlphaMode::Opaque => 0,
                gltf::material::AlphaMode::Mask => 1,
                gltf::material::AlphaMode::Blend => 2,
            },
            alpha_cutoff: mat.alpha_cutoff().unwrap_or(0.5),
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            emissive: mat.emissive_factor(),
            emissive_strength: mat.emissive_strength().unwrap_or(1.0),
            double_sided: mat.double_sided(),
            unlit: mat.unlit(),
            ..Default::default()
        };

        if let Some(info) = pbr.base_color_texture() {
            let tex = info.texture();
            out.albedo_tex_index = resolve_img(tex.source());
            out.uv_tex_coord = info.tex_coord() as usize;
            let (wu, wv, filt) = sampler_modes(tex.sampler());
            out.wrap_u = wu;
            out.wrap_v = wv;
            out.filter = filt;
            if let Some(xf) = info.texture_transform() {
                out.uv_transform = Some(TextureTransform {
                    offset: xf.offset(),
                    rotation: xf.rotation(),
                    scale: xf.scale(),
                    tex_coord: xf.tex_coord().map(|c| c as usize),
                });
                if let Some(tc) = xf.tex_coord() {
                    out.uv_tex_coord = tc as usize;
                }
            }
        }
        if let Some(sg) = mat.pbr_specular_glossiness() {
            let diff = sg.diffuse_factor();
            let spec = sg.specular_factor();
            let max_spec = spec[0].max(spec[1]).max(spec[2]);
            let max_diff = diff[0].max(diff[1]).max(diff[2]);
            out.base_color = diff;
            out.opacity = diff[3];
            out.roughness = (1.0 - sg.glossiness_factor()).clamp(0.0, 1.0);
            out.metallic = if max_spec > 0.2 && max_spec > max_diff {
                ((max_spec - 0.04) / 0.96).clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.custom_properties.insert(
                "khr_specular_factor".to_string(),
                format!("{:.3},{:.3},{:.3}", spec[0], spec[1], spec[2]),
            );
            if sg.specular_glossiness_texture().is_some() {
                out.custom_properties.insert(
                    "khr_specular_glossiness_texture".to_string(),
                    "true".to_string(),
                );
            }
            if let Some(info) = sg.diffuse_texture() {
                let tex = info.texture();
                out.albedo_tex_index = resolve_img(tex.source());
                out.uv_tex_coord = info.tex_coord() as usize;
                let (wu, wv, filt) = sampler_modes(tex.sampler());
                out.wrap_u = wu;
                out.wrap_v = wv;
                out.filter = filt;
                if let Some(xf) = info.texture_transform() {
                    out.uv_transform = Some(TextureTransform {
                        offset: xf.offset(),
                        rotation: xf.rotation(),
                        scale: xf.scale(),
                        tex_coord: xf.tex_coord().map(|c| c as usize),
                    });
                    if let Some(tc) = xf.tex_coord() {
                        out.uv_tex_coord = tc as usize;
                    }
                }
            }
        }
        if let Some(n_info) = mat.normal_texture() {
            out.normal_tex_index = resolve_img(n_info.texture().source());
            out.normal_scale = n_info.scale();
            if out.uv_transform.is_none()
                && let Some(json_mat) = doc.as_json().materials.get(m_idx)
                && let Some(nt) = json_mat.normal_texture.as_ref()
                && let Some(ext) = nt.extensions.as_ref()
                && let Some(tf_val) = ext.others.get("KHR_texture_transform")
            {
                let off_x = tf_val.get("offset").and_then(|v| v.get(0)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let off_y = tf_val.get("offset").and_then(|v| v.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let sc_x = tf_val.get("scale").and_then(|v| v.get(0)).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let sc_y = tf_val.get("scale").and_then(|v| v.get(1)).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let rot = tf_val.get("rotation").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let tc = tf_val.get("texCoord").and_then(|v| v.as_u64()).map(|c| c as usize);
                out.uv_transform = Some(TextureTransform {
                    offset: [off_x, off_y],
                    rotation: rot,
                    scale: [sc_x, sc_y],
                    tex_coord: tc,
                });
                if let Some(c) = tc {
                    out.uv_tex_coord = c;
                }
            }
        }
        if let Some(mr_info) = pbr.metallic_roughness_texture() {
            out.orm_tex_index = resolve_img(mr_info.texture().source());
            if out.uv_transform.is_none()
                && let Some(xf) = mr_info.texture_transform()
            {
                out.uv_transform = Some(TextureTransform {
                    offset: xf.offset(),
                    rotation: xf.rotation(),
                    scale: xf.scale(),
                    tex_coord: xf.tex_coord().map(|c| c as usize),
                });
                if let Some(tc) = xf.tex_coord() {
                    out.uv_tex_coord = tc as usize;
                }
            }
        }
        if let Some(occ_info) = mat.occlusion_texture() {
            out.occlusion_strength = occ_info.strength();
            if let Some(occ_idx) = resolve_img(occ_info.texture().source()) {
                out.occlusion_tex_index = Some(occ_idx);
                if out.orm_tex_index == Some(occ_idx) {
                    out.has_packed_ao = true;
                }
            }

        }
        if let Some(em_info) = mat.emissive_texture() {
            out.emissive_tex_index = resolve_img(em_info.texture().source());
            if out.uv_transform.is_none()
                && let Some(xf) = em_info.texture_transform()
            {
                out.uv_transform = Some(TextureTransform {
                    offset: xf.offset(),
                    rotation: xf.rotation(),
                    scale: xf.scale(),
                    tex_coord: xf.tex_coord().map(|c| c as usize),
                });
                if let Some(tc) = xf.tex_coord() {
                    out.uv_tex_coord = tc as usize;
                }
            }
        }
        if let Some(raw_extras) = mat.extras().as_ref() {
            extract_extras_map(raw_extras.get(), &mut out.custom_properties);
        }
        if out.alpha_mode == 2
            && out.opacity >= 0.95
            && let Some(ti) = out.albedo_tex_index
            && let Some(tex) = textures.get(ti)
            && crate::mesh_import::is_binary_cutout_alpha_texture(&tex.bytes)
        {
            out.alpha_mode = 1;
            out.alpha_cutoff = 0.45;
        }
        materials.push(out);
    }

    let mut lights: Vec<ImportedLight> = Vec::new();
    let mut light_index_map: HashMap<usize, usize> = HashMap::new();
    if let Some(punctual) = doc.lights() {
        for l in punctual {
            let idx = lights.len();
            let (kind, inner_cone_deg, outer_cone_deg) = match l.kind() {
                gltf::khr_lights_punctual::Kind::Directional => {
                    (ImportedLightKind::Directional, 0.0, 45.0)
                }
                gltf::khr_lights_punctual::Kind::Point => (ImportedLightKind::Point, 0.0, 45.0),
                gltf::khr_lights_punctual::Kind::Spot {
                    inner_cone_angle,
                    outer_cone_angle,
                } => (
                    ImportedLightKind::Spot,
                    inner_cone_angle.to_degrees(),
                    outer_cone_angle.to_degrees(),
                ),
            };
            lights.push(ImportedLight {
                name: l
                    .name()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Light_{idx}")),
                kind,
                color: l.color(),
                intensity: l.intensity(),
                range: l.range().unwrap_or(10.0),
                inner_cone_deg,
                outer_cone_deg,
            });
            light_index_map.insert(l.index(), idx);
        }
    }

    on_progress(0.55, "Building hierarchy and skeletons");
    let node_count = doc.nodes().len();
    let mut node_locals = vec![Mat4::IDENTITY; node_count];
    let mut node_trs: Vec<([f32; 3], [f32; 3], [f32; 3])> =
        vec![([0.0; 3], [0.0; 3], [1.0; 3]); node_count];
    let mut node_parents: Vec<Option<usize>> = vec![None; node_count];
    let mut node_children: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut node_names: Vec<String> = vec![String::new(); node_count];
    let mut node_mesh_idx: Vec<Option<usize>> = vec![None; node_count];
    let mut node_skin_idx: Vec<Option<usize>> = vec![None; node_count];
    let mut node_light_idx: Vec<Option<usize>> = vec![None; node_count];
    let mut node_extras: Vec<BTreeMap<String, String>> = vec![BTreeMap::new(); node_count];

    for node in doc.nodes() {
        let i = node.index();
        let xf = node.transform();
        node_locals[i] = Mat4::from_cols_array_2d(&xf.clone().matrix());
        node_trs[i] = match xf {
            gltf::scene::Transform::Decomposed {
                translation,
                rotation,
                scale,
            } => {
                let q = Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3])
                    .normalize();
                (translation, quat_to_euler_yxz_deg(q), scale)
            }
            gltf::scene::Transform::Matrix { .. } => decompose_mat4_trs_yxz_deg(node_locals[i]),
        };
        node_names[i] = node
            .name()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Node_{i}"));
        node_mesh_idx[i] = node.mesh().map(|m| m.index());
        node_skin_idx[i] = node.skin().map(|s| s.index());
        node_light_idx[i] = node
            .light()
            .and_then(|l| light_index_map.get(&l.index()).copied());
        if let Some(raw_extras) = node.extras().as_ref() {
            extract_extras_map(raw_extras.get(), &mut node_extras[i]);
        }
        if let Some(m) = node.mesh()
            && let Some(raw_mesh_extras) = m.extras().as_ref()
        {
            let mut mesh_map = BTreeMap::new();
            extract_extras_map(raw_mesh_extras.get(), &mut mesh_map);
            for (k, v) in mesh_map {
                node_extras[i].entry(k).or_insert(v);
            }
        }
        for child in node.children() {
            let ci = child.index();
            node_parents[ci] = Some(i);
            node_children[i].push(ci);
        }
    }

    let mut node_worlds = vec![Mat4::IDENTITY; node_count];
    let mut visited = vec![false; node_count];
    fn compute_world(
        i: usize,
        parents: &[Option<usize>],
        locals: &[Mat4],
        worlds: &mut [Mat4],
        visited: &mut [bool],
    ) -> Mat4 {
        if visited[i] {
            return worlds[i];
        }
        visited[i] = true;
        let w = if let Some(p) = parents[i] {
            compute_world(p, parents, locals, worlds, visited) * locals[i]
        } else {
            locals[i]
        };
        worlds[i] = w;
        w
    }
    for i in 0..node_count {
        compute_world(i, &node_parents, &node_locals, &mut node_worlds, &mut visited);
    }

    let mut skins: Vec<SkinDef> = Vec::with_capacity(doc.skins().len());
    let mut skeletons: Vec<ImportedSkeleton> = Vec::with_capacity(doc.skins().len());
    let mut joint_node_to_bone: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut skin_joint_nodes: Vec<bool> = vec![false; node_count];

    for (skin_idx, skin) in doc.skins().enumerate() {
        let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let reader = skin.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
        let mut ibms: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|iter| iter.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
        if ibms.len() < joints.len() {
            ibms.resize(joints.len(), Mat4::IDENTITY);
        }

        let mut joint_map: HashMap<usize, usize> = HashMap::with_capacity(joints.len());
        for (bi, &jn) in joints.iter().enumerate() {
            joint_map.insert(jn, bi);
            joint_node_to_bone.entry(jn).or_insert((skin_idx, bi));
            if jn < skin_joint_nodes.len() {
                skin_joint_nodes[jn] = true;
            }
        }

        let mut bones: Vec<ImportedBone> = Vec::with_capacity(joints.len());
        for (bi, &jn) in joints.iter().enumerate() {
            let mut ancestor_bone: Option<usize> = None;
            let mut prefix = Mat4::IDENTITY;
            let mut cur = node_parents.get(jn).copied().flatten();
            let mut chain: Vec<usize> = Vec::new();
            let mut guard = 0usize;
            while let Some(p) = cur {
                guard += 1;
                if guard > 256 {
                    break;
                }
                if let Some(&p_bi) = joint_map.get(&p) {
                    ancestor_bone = Some(p_bi);
                    break;
                }
                chain.push(p);
                cur = node_parents.get(p).copied().flatten();
            }
            for &anc in chain.iter().rev() {
                prefix *= node_locals[anc];
            }
            let raw_local = node_locals[jn];
            let effective_local = prefix * raw_local;
            let (t, r_deg, s) = decompose_mat4_trs_yxz_deg(effective_local);
            let (rt, rr_deg, rs) = decompose_mat4_trs_yxz_deg(raw_local);

            let child_len = node_children[jn]
                .iter()
                .filter(|c| joint_map.contains_key(c))
                .map(|&c| {
                    let p_w = node_worlds[jn].w_axis.truncate();
                    let c_w = node_worlds[c].w_axis.truncate();
                    (c_w - p_w).length()
                })
                .fold(0.0_f32, f32::max);

            bones.push(ImportedBone {
                name: node_names[jn].clone(),
                node_index: jn,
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
                inverse_bind_matrix: ibms[bi].to_cols_array(),
            });
        }

        let mut common_parent: Option<Option<usize>> = None;
        for b in &bones {
            if b.parent_bone.is_none() {
                let p_src = node_parents.get(b.node_index).copied().flatten();
                match common_parent {
                    None => common_parent = Some(p_src),
                    Some(prev) if prev != p_src => {
                        common_parent = Some(None);
                        break;
                    }
                    _ => {}
                }
            }
        }
        let parent_source_node = common_parent
            .flatten()
            .filter(|&pn| pn < skin_joint_nodes.len() && !skin_joint_nodes[pn]);
        skeletons.push(ImportedSkeleton {
            name: skin
                .name()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Skeleton_{skin_idx}")),
            bones,
            parent_source_node,
        });
        let mut joint_children: Vec<Vec<usize>> = vec![Vec::new(); joints.len()];
        for (bi, &jn) in joints.iter().enumerate() {
            if let Some(children) = node_children.get(jn) {
                for &ci in children {
                    if let Some(&c_bi) = joint_map.get(&ci) {
                        joint_children[bi].push(c_bi);
                    }
                }
            }
        }
        skins.push(SkinDef {
            joints,
            inverse_bind_matrices: ibms,
            joint_children,
            shared_bind_correction: None,
            fallback_bind_correction: None,
        });
    }

    on_progress(0.68, "Loading mesh geometry");
    let meshes_vec: Vec<gltf::Mesh<'_>> = doc.meshes().collect();

    if !skins.is_empty() {
        let mut skin_pos: Vec<Vec<[f32; 3]>> = vec![Vec::new(); skins.len()];
        let mut skin_jts: Vec<Vec<[u16; 4]>> = vec![Vec::new(); skins.len()];
        let mut skin_wts: Vec<Vec<[f32; 4]>> = vec![Vec::new(); skins.len()];
        for ni in 0..node_count {
            let Some(mi) = node_mesh_idx[ni] else {
                continue;
            };
            let Some(si) = node_skin_idx[ni] else {
                continue;
            };
            if si >= skins.len() {
                continue;
            }
            let Some(mesh) = meshes_vec.get(mi) else {
                continue;
            };
            for prim in mesh.primitives() {
                let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
                let Some(pos) = reader.read_positions().map(|p| p.collect::<Vec<[f32; 3]>>()) else {
                    continue;
                };
                let Some(j0) = reader.read_joints(0).map(|j| j.into_u16().collect::<Vec<[u16; 4]>>()) else {
                    continue;
                };
                let Some(w0) = reader.read_weights(0).map(|w| w.into_f32().collect::<Vec<[f32; 4]>>()) else {
                    continue;
                };
                if pos.len() == j0.len() && pos.len() == w0.len() {
                    skin_pos[si].extend_from_slice(&pos);
                    skin_jts[si].extend_from_slice(&j0);
                    skin_wts[si].extend_from_slice(&w0);
                }
            }
        }
        for (si, skin_def) in skins.iter_mut().enumerate() {
            if skin_pos[si].is_empty() {
                continue;
            }
            let (bs, bo) = compute_bind_pose_offset_correction(
                &skin_pos[si],
                &skin_jts[si],
                &skin_wts[si],
                None,
                None,
                skin_def,
                &node_worlds,
            );
            if bs != Vec3::ONE || bo != Vec3::ZERO {
                skin_def.fallback_bind_correction = Some((bs, bo));
            } else if let Some((k, t)) = detect_permuted_ibm_scale_fix(
                &skin_pos[si],
                &skin_jts[si],
                &skin_wts[si],
                skin_def,
                &node_locals,
                &node_parents,
                &node_worlds,
            ) {
                skin_def.shared_bind_correction = Some((k, t));
            }
        }
    }
    let mut submeshes: Vec<ImportedSubMesh> = Vec::new();
    let mut static_mesh_cache: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut out_nodes: Vec<ImportedSceneNode> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut scene_min = [f32::INFINITY; 3];
    let mut scene_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;

    let mut subtree_has_content = vec![false; node_count];
    fn mark_content(
        i: usize,
        node_mesh: &[Option<usize>],
        node_light: &[Option<usize>],
        children: &[Vec<usize>],
        out: &mut [bool],
        depth: usize,
    ) -> bool {
        if depth > 256 {
            return false;
        }
        let mut any = node_mesh[i].is_some() || node_light[i].is_some();
        for &c in &children[i] {
            if mark_content(c, node_mesh, node_light, children, out, depth + 1) {
                any = true;
            }
        }
        out[i] = any;
        any
    }

    let root_indices: Vec<usize> = if let Some(sc) = doc.default_scene().or_else(|| doc.scenes().next()) {
        sc.nodes().map(|n| n.index()).collect()
    } else {
        (0..node_count).filter(|&i| node_parents[i].is_none()).collect()
    };
    for &r in &root_indices {
        mark_content(
            r,
            &node_mesh_idx,
            &node_light_idx,
            &node_children,
            &mut subtree_has_content,
            0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn build_mesh_submeshes(
        mesh: &gltf::Mesh<'_>,
        skin_idx: Option<usize>,
        skins: &[SkinDef],
        node_worlds: &[Mat4],
        buffers: &[Vec<u8>],
        materials: &[ImportedMaterial],
        submeshes: &mut Vec<ImportedSubMesh>,
        static_cache: &mut HashMap<usize, Vec<usize>>,
        warnings: &mut Vec<String>,
    ) -> Vec<usize> {
        if skin_idx.is_none()
            && let Some(cached) = static_cache.get(&mesh.index())
        {
            return cached.clone();
        }
        let mesh_name = mesh
            .name()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mesh_{}", mesh.index()));
        let mut created: Vec<usize> = Vec::new();
        for (p_idx, prim) in mesh.primitives().enumerate() {
            let mode_u32 = prim.mode().as_gl_enum();
            if mode_u32 != 4 && mode_u32 != 5 && mode_u32 != 6 {
                continue;
            }
            let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
            let Some(pos_iter) = reader.read_positions() else {
                continue;
            };
            let mut positions: Vec<[f32; 3]> = pos_iter.collect();
            if positions.is_empty() {
                continue;
            }
            let raw_indices: Vec<u32> = reader
                .read_indices()
                .map(|r| r.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());
            let mut indices = expand_gltf_primitive_indices(mode_u32, &raw_indices);
            if indices.is_empty() {
                continue;
            }
            let mut normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|iter| iter.collect())
                .unwrap_or_else(|| compute_smooth_normals(&positions, &indices));
            if normals.len() != positions.len() {
                normals = compute_smooth_normals(&positions, &indices);
            }

            let mat_idx = prim.material().index();
            let uv_set = mat_idx
                .and_then(|mi| materials.get(mi))
                .map(|m| m.uv_tex_coord as u32)
                .unwrap_or(0);
            let mut uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(uv_set)
                .or_else(|| reader.read_tex_coords(0))
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
            if uvs.len() != positions.len() {
                uvs.resize(positions.len(), [0.0, 0.0]);
            }
            if let Some(xf) = mat_idx
                .and_then(|mi| materials.get(mi))
                .and_then(|m| m.uv_transform)
            {
                let cos_r = xf.rotation.cos();
                let sin_r = xf.rotation.sin();
                for uv in &mut uvs {
                    let sx = uv[0] * xf.scale[0];
                    let sy = uv[1] * xf.scale[1];
                    uv[0] = sx * cos_r + sy * sin_r + xf.offset[0];
                    uv[1] = -sx * sin_r + sy * cos_r + xf.offset[1];
                }
            }

            let colors: Vec<[f32; 3]> = reader
                .read_colors(0)
                .map(|c| c.into_rgb_f32().collect())
                .unwrap_or_default();

            let mut bind_positions: Vec<[f32; 3]> = Vec::new();
            let mut bind_normals: Vec<[f32; 3]> = Vec::new();
            let mut skin_joints: Vec<[u16; 4]> = Vec::new();
            let mut skin_weights: Vec<[u8; 4]> = Vec::new();

            if let Some(si) = skin_idx
                && let Some(skin_def) = skins.get(si)
            {
                let j0: Option<Vec<[u16; 4]>> =
                    reader.read_joints(0).map(|j| j.into_u16().collect());
                let w0: Option<Vec<[f32; 4]>> =
                    reader.read_weights(0).map(|w| w.into_f32().collect());
                if let (Some(joints0), Some(weights0)) = (j0, w0)
                    && joints0.len() == positions.len()
                    && weights0.len() == positions.len()
                {
                    let j1: Option<Vec<[u16; 4]>> =
                        reader.read_joints(1).map(|j| j.into_u16().collect());
                    let w1: Option<Vec<[f32; 4]>> =
                        reader.read_weights(1).map(|w| w.into_f32().collect());
                    let raw_bind_pos = positions.clone();
                    let raw_bind_nrm = normals.clone();
                    let (bind_scale, bind_offset) = apply_gltf_bind_pose_skinning(
                        &mut positions,
                        Some(&mut normals),
                        &mut indices,
                        &joints0,
                        &weights0,
                        j1.as_deref(),
                        w1.as_deref(),
                        skin_def,
                        node_worlds,
                        false,
                    );
                    let (bp, bn) = transform_bind_vertices_to_ibm_space(
                        raw_bind_pos,
                        raw_bind_nrm,
                        bind_scale,
                        bind_offset,
                    );
                    bind_positions = bp;
                    bind_normals = bn;
                    let (pj, pw) = pack_gltf_skin_influences(
                        &joints0,
                        &weights0,
                        j1.as_deref(),
                        w1.as_deref(),
                    );
                    skin_joints = pj;
                    skin_weights = pw;
                } else {
                    warnings.push(format!(
                        "Skinned mesh '{mesh_name}' primitive {p_idx} missing JOINTS_0/WEIGHTS_0"
                    ));
                }
            }

            let (bounds_min, bounds_max) = compute_bounds(&positions);
            let sub_name = if mesh.primitives().len() == 1 {
                mesh_name.clone()
            } else {
                format!("{mesh_name}_{p_idx}")
            };
            let sub_idx = submeshes.len();
            submeshes.push(ImportedSubMesh {
                name: sub_name,
                mesh: ImportedMesh {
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
                },
                material_index: mat_idx,
                pivot_offset: [0.0; 3],
            });
            created.push(sub_idx);
        }
        if skin_idx.is_none() {
            static_cache.insert(mesh.index(), created.clone());
        }
        created
    }

    #[allow(clippy::too_many_arguments)]
    fn traverse_node(
        ni: usize,
        parent_out_idx: Option<usize>,
        parent_bone: Option<(usize, usize)>,
        node_locals: &[Mat4],
        node_trs: &[([f32; 3], [f32; 3], [f32; 3])],
        node_worlds: &[Mat4],
        node_names: &[String],
        node_mesh_idx: &[Option<usize>],
        node_skin_idx: &[Option<usize>],
        node_light_idx: &[Option<usize>],
        node_extras: &[BTreeMap<String, String>],
        node_children: &[Vec<usize>],
        skin_joint_nodes: &[bool],
        joint_node_to_bone: &HashMap<usize, (usize, usize)>,
        subtree_has_content: &[bool],
        meshes_vec: &[gltf::Mesh<'_>],
        skins: &[SkinDef],
        buffers: &[Vec<u8>],
        materials: &[ImportedMaterial],
        submeshes: &mut Vec<ImportedSubMesh>,
        static_cache: &mut HashMap<usize, Vec<usize>>,
        out_nodes: &mut Vec<ImportedSceneNode>,
        scene_min: &mut [f32; 3],
        scene_max: &mut [f32; 3],
        has_bounds: &mut bool,
        warnings: &mut Vec<String>,
        depth: usize,
    ) {
        if depth > 256 {
            return;
        }
        let is_joint = skin_joint_nodes.get(ni).copied().unwrap_or(false);
        let mesh_i = node_mesh_idx[ni];
        let skin_i = node_skin_idx[ni];
        let light_i = node_light_idx[ni];
        let submesh_indices = if let Some(mi) = mesh_i {
            build_mesh_submeshes(
                &meshes_vec[mi],
                skin_i,
                skins,
                node_worlds,
                buffers,
                materials,
                submeshes,
                static_cache,
                warnings,
            )
        } else {
            Vec::new()
        };

        if !submesh_indices.is_empty() {
            let world_m = if skin_i.is_some() {
                Mat4::IDENTITY
            } else {
                node_worlds[ni]
            };
            for &si in &submesh_indices {
                let m = &submeshes[si].mesh;
                for p in &m.positions {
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
            let bone_ref = joint_node_to_bone.get(&ni).copied();
            if !submesh_indices.is_empty() || light_i.is_some() {
                out_nodes.push(ImportedSceneNode {
                    name: node_names[ni].clone(),
                    parent: None,
                    parent_bone: if skin_i.is_some() { None } else { bone_ref },
                    translation: [0.0; 3],
                    rotation_deg: [0.0; 3],
                    scale: [1.0; 3],
                    submesh_indices,
                    light_index: light_i,
                    skin_index: skin_i,
                    source_node_index: Some(ni),
                    custom_properties: node_extras[ni].clone(),
                });
            }
            for &ci in &node_children[ni] {
                traverse_node(
                    ci,
                    None,
                    bone_ref,
                    node_locals,
                    node_trs,
                    node_worlds,
                    node_names,
                    node_mesh_idx,
                    node_skin_idx,
                    node_light_idx,
                    node_extras,
                    node_children,
                    skin_joint_nodes,
                    joint_node_to_bone,
                    subtree_has_content,
                    meshes_vec,
                    skins,
                    buffers,
                    materials,
                    submeshes,
                    static_cache,
                    out_nodes,
                    scene_min,
                    scene_max,
                    has_bounds,
                    warnings,
                    depth + 1,
                );
            }
            return;
        }

        let _ = (node_locals, subtree_has_content);

        let (translation, rotation_deg, scale) = if skin_i.is_some() {
            ([0.0; 3], [0.0; 3], [1.0; 3])
        } else {
            node_trs[ni]
        };

        let my_out_idx = out_nodes.len();
        out_nodes.push(ImportedSceneNode {
            name: node_names[ni].clone(),
            parent: if skin_i.is_some() {
                None
            } else {
                parent_out_idx
            },
            parent_bone: if skin_i.is_some() { None } else { parent_bone },
            translation,
            rotation_deg,
            scale,
            submesh_indices,
            light_index: light_i,
            skin_index: skin_i,
            source_node_index: Some(ni),
            custom_properties: node_extras[ni].clone(),
        });

        for &ci in &node_children[ni] {
            traverse_node(
                ci,
                Some(my_out_idx),
                None,
                node_locals,
                node_trs,
                node_worlds,
                node_names,
                node_mesh_idx,
                node_skin_idx,
                node_light_idx,
                node_extras,
                node_children,
                skin_joint_nodes,
                joint_node_to_bone,
                subtree_has_content,
                meshes_vec,
                skins,
                buffers,
                materials,
                submeshes,
                static_cache,
                out_nodes,
                scene_min,
                scene_max,
                has_bounds,
                warnings,
                depth + 1,
            );
        }
    }

    for &r in &root_indices {
        traverse_node(
            r,
            None,
            None,
            &node_locals,
            &node_trs,
            &node_worlds,
            &node_names,
            &node_mesh_idx,
            &node_skin_idx,
            &node_light_idx,
            &node_extras,
            &node_children,
            &skin_joint_nodes,
            &joint_node_to_bone,
            &subtree_has_content,
            &meshes_vec,
            &skins,
            &buffers,
            &materials,
            &mut submeshes,
            &mut static_mesh_cache,
            &mut out_nodes,
            &mut scene_min,
            &mut scene_max,
            &mut has_bounds,
            &mut warnings,
            0,
        );
    }

    if out_nodes.is_empty() && !meshes_vec.is_empty() {
        for mesh in &meshes_vec {
            let sub_indices = build_mesh_submeshes(
                mesh,
                None,
                &skins,
                &node_worlds,
                &buffers,
                &materials,
                &mut submeshes,
                &mut static_mesh_cache,
                &mut warnings,
            );
            if !sub_indices.is_empty() {
                for &si in &sub_indices {
                    for p in &submeshes[si].mesh.positions {
                        if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
                            scene_min[0] = scene_min[0].min(p[0]);
                            scene_min[1] = scene_min[1].min(p[1]);
                            scene_min[2] = scene_min[2].min(p[2]);
                            scene_max[0] = scene_max[0].max(p[0]);
                            scene_max[1] = scene_max[1].max(p[1]);
                            scene_max[2] = scene_max[2].max(p[2]);
                            has_bounds = true;
                        }
                    }
                }
                let name = mesh
                    .name()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Mesh_{}", mesh.index()));
                out_nodes.push(ImportedSceneNode {
                    name,
                    parent: None,
                    parent_bone: None,
                    translation: [0.0; 3],
                    rotation_deg: [0.0; 3],
                    scale: [1.0; 3],
                    submesh_indices: sub_indices,
                    light_index: None,
                    skin_index: None,
                    source_node_index: None,
                    custom_properties: BTreeMap::new(),
                });
            }
        }
    }

    on_progress(0.85, "Extracting animations");
    let mut animations: Vec<ImportedAnimationClip> = Vec::with_capacity(doc.animations().len());
    for (a_idx, anim) in doc.animations().enumerate() {
        let clip_name = anim
            .name()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Animation_{a_idx}"));
        let mut clip_duration = 0.0_f32;
        let mut channels: Vec<ImportedAnimChannel> = Vec::new();

        for ch in anim.channels() {
            let target = ch.target();
            let target_node = target.node().index();
            let target_name = node_names
                .get(target_node)
                .cloned()
                .unwrap_or_else(|| format!("Node_{target_node}"));
            let property = match target.property() {
                gltf::animation::Property::Translation => "translation",
                gltf::animation::Property::Rotation => "rotation",
                gltf::animation::Property::Scale => "scale",
                gltf::animation::Property::MorphTargetWeights => "weights",
            };
            let interpolation = match ch.sampler().interpolation() {
                gltf::animation::Interpolation::Linear => ImportedAnimInterpolation::Linear,
                gltf::animation::Interpolation::Step => ImportedAnimInterpolation::Step,
                gltf::animation::Interpolation::CubicSpline => {
                    ImportedAnimInterpolation::CubicSpline
                }
            };
            let reader = ch.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
            let Some(times_iter) = reader.read_inputs() else {
                continue;
            };
            let times: Vec<f32> = times_iter.collect();
            if times.is_empty() {
                continue;
            }
            let ch_dur = times.last().copied().unwrap_or(0.0).max(0.0);
            if ch_dur > clip_duration {
                clip_duration = ch_dur;
            }
            let is_cubic = interpolation == ImportedAnimInterpolation::CubicSpline;
            let mut values: Vec<[f32; 3]> = Vec::new();
            let mut rotations: Vec<[f32; 4]> = Vec::new();
            let mut in_tangents: Vec<[f32; 4]> = Vec::new();
            let mut out_tangents: Vec<[f32; 4]> = Vec::new();

            if let Some(outputs) = reader.read_outputs() {
                match outputs {
                    gltf::animation::util::ReadOutputs::Translations(iter)
                    | gltf::animation::util::ReadOutputs::Scales(iter) => {
                        let raw: Vec<[f32; 3]> = iter.collect();
                        if is_cubic && raw.len() == times.len().saturating_mul(3) {
                            values.reserve(times.len());
                            in_tangents.reserve(times.len());
                            out_tangents.reserve(times.len());
                            for i in 0..times.len() {
                                let tin = raw[i * 3];
                                let val = raw[i * 3 + 1];
                                let tout = raw[i * 3 + 2];
                                values.push(val);
                                in_tangents.push([tin[0], tin[1], tin[2], 0.0]);
                                out_tangents.push([tout[0], tout[1], tout[2], 0.0]);
                            }
                        } else {
                            values = raw;
                        }
                    }
                    gltf::animation::util::ReadOutputs::Rotations(iter) => {
                        let raw: Vec<[f32; 4]> = iter.into_f32().collect();
                        if is_cubic && raw.len() == times.len().saturating_mul(3) {
                            values.reserve(times.len());
                            rotations.reserve(times.len());
                            in_tangents.reserve(times.len());
                            out_tangents.reserve(times.len());
                            for i in 0..times.len() {
                                let tin = raw[i * 3];
                                let q_raw = raw[i * 3 + 1];
                                let tout = raw[i * 3 + 2];
                                let q = normalize_quat_arr(q_raw);
                                rotations.push(q);
                                values.push(quat_to_euler_yxz_deg(Quat::from_xyzw(
                                    q[0], q[1], q[2], q[3],
                                )));
                                in_tangents.push(tin);
                                out_tangents.push(tout);
                            }
                        } else {
                            values.reserve(raw.len());
                            rotations.reserve(raw.len());
                            for q_raw in raw {
                                let q = normalize_quat_arr(q_raw);
                                rotations.push(q);
                                values.push(quat_to_euler_yxz_deg(Quat::from_xyzw(
                                    q[0], q[1], q[2], q[3],
                                )));
                            }
                        }
                    }
                    gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => {}
                }
            }

            let keyframe_count = times.len();
            channels.push(ImportedAnimChannel {
                target_node,
                target_name,
                property: property.to_string(),
                interpolation,
                keyframe_count,
                duration_secs: ch_dur,
                times,
                values,
                rotations,
                in_tangents,
                out_tangents,
            });
        }

        if !channels.is_empty() {
            animations.push(ImportedAnimationClip {
                name: clip_name,
                duration_secs: clip_duration,
                channels,
            });
        }
    }

    recenter_scene_submesh_pivots(&mut out_nodes, &mut submeshes);

    if !has_bounds {
        scene_min = [0.0; 3];
        scene_max = [0.0; 3];
    }
    let (root_scale, root_offset) = compute_scene_root_normalization(scene_min, scene_max, has_bounds);

    on_progress(1.0, "glTF import complete");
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

fn normalize_quat_arr(q: [f32; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq.is_finite() && len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn sampler_modes(
    sampler: gltf::texture::Sampler<'_>,
) -> (ImportedWrapMode, ImportedWrapMode, ImportedFilterMode) {
    let map_wrap = |w: gltf::texture::WrappingMode| match w {
        gltf::texture::WrappingMode::ClampToEdge => ImportedWrapMode::ClampToEdge,
        gltf::texture::WrappingMode::MirroredRepeat => ImportedWrapMode::MirroredRepeat,
        gltf::texture::WrappingMode::Repeat => ImportedWrapMode::Repeat,
    };
    let filter = match sampler.mag_filter() {
        Some(gltf::texture::MagFilter::Nearest) => ImportedFilterMode::Nearest,
        _ => ImportedFilterMode::Linear,
    };
    (map_wrap(sampler.wrap_s()), map_wrap(sampler.wrap_t()), filter)
}

fn mime_to_ext(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/ktx2" => "ktx2",
        _ => "png",
    }
}

fn infer_data_uri_mime(uri: &str) -> String {
    if let Some(rest) = uri.strip_prefix("data:")
        && let Some((header, _)) = rest.split_once(',')
        && let Some(mime) = header.split(';').next()
        && !mime.is_empty()
    {
        return mime.to_string();
    }
    "image/png".to_string()
}

fn infer_path_mime(uri: &str) -> String {
    let lower = uri.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg".to_string()
    } else if lower.ends_with(".webp") {
        "image/webp".to_string()
    } else {
        "image/png".to_string()
    }
}

fn extract_extras_map(raw_json: &str, out: &mut BTreeMap<String, String>) {
    let trimmed = raw_json.trim();
    let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return;
    };
    let mut chars = inner.chars().peekable();
    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ',') {
            chars.next();
        }
        if chars.peek() != Some(&'"') {
            break;
        }
        let Some(key) = parse_json_str(&mut chars) else {
            break;
        };
        while matches!(chars.peek(), Some(c) if c.is_whitespace()) {
            chars.next();
        }
        if chars.next() != Some(':') {
            break;
        }
        while matches!(chars.peek(), Some(c) if c.is_whitespace()) {
            chars.next();
        }
        let val = if chars.peek() == Some(&'"') {
            parse_json_str(&mut chars).unwrap_or_default()
        } else {
            let mut buf = String::new();
            let mut depth = 0i32;
            while let Some(&c) = chars.peek() {
                if depth == 0 && c == ',' {
                    break;
                }
                if c == '{' || c == '[' {
                    depth += 1;
                } else if c == '}' || c == ']' {
                    depth -= 1;
                }
                buf.push(c);
                chars.next();
            }
            buf.trim().to_string()
        };
        if !key.is_empty() && !val.is_empty() {
            out.insert(key, val);
        }
    }
}

fn parse_json_str(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.next() != Some('"') {
        return None;
    }
    let mut s = String::new();
    while let Some(c) = chars.next() {
        if c == '"' {
            return Some(s);
        }
        if c == '\\' {
            if let Some(esc) = chars.next() {
                match esc {
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    other => s.push(other),
                }
            }
        } else {
            s.push(c);
        }
    }
    None
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap_test_glb(json: String, mut bin: Vec<u8>) -> Vec<u8> {
        let mut jb = json.into_bytes();
        while jb.len() % 4 != 0 {
            jb.push(b' ');
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let total_len = 12 + 8 + jb.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        out.extend_from_slice(&jb);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn gltf_v2_preserves_native_quaternions_exact_times_step_and_cubicspline_tangents() {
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

        let times_off = bin.len();
        let times = [0.0f32, 0.125f32];
        for t in times {
            bin.extend_from_slice(&t.to_le_bytes());
        }

        let rot_off = bin.len();
        let q0 = Quat::from_rotation_y(0.0);
        let q1 = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let cubic_rot = [
            [0.0f32, 0.1, 0.0, 0.0],
            [q0.x, q0.y, q0.z, q0.w],
            [0.0f32, 0.25, 0.0, 0.0],
            [0.0f32, -0.25, 0.0, 0.0],
            [q1.x, q1.y, q1.z, q1.w],
            [0.0f32, 0.0, 0.0, 0.0],
        ];
        for v in cubic_rot {
            for c in v {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }

        let step_pos_off = bin.len();
        for v in [[0.0f32, 0.0, 0.0], [2.0f32, 3.0, 4.0]] {
            for c in v {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }

        let json = format!(
            r#"{{
                "asset":{{"version":"2.0"}},
                "scene":0,
                "scenes":[{{"nodes":[0]}}],
                "nodes":[{{"name":"AnimatedNode","mesh":0}}],
                "buffers":[{{"byteLength":{}}}],
                "bufferViews":[
                    {{"buffer":0,"byteOffset":0,"byteLength":36}},
                    {{"buffer":0,"byteOffset":{},"byteLength":6}},
                    {{"buffer":0,"byteOffset":{},"byteLength":8}},
                    {{"buffer":0,"byteOffset":{},"byteLength":96}},
                    {{"buffer":0,"byteOffset":{},"byteLength":24}}
                ],
                "accessors":[
                    {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                    {{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}},
                    {{"bufferView":2,"componentType":5126,"count":2,"type":"SCALAR"}},
                    {{"bufferView":3,"componentType":5126,"count":6,"type":"VEC4"}},
                    {{"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"}}
                ],
                "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
                "animations":[{{
                    "name":"SplineAndStep",
                    "samplers":[
                        {{"input":2,"interpolation":"CUBICSPLINE","output":3}},
                        {{"input":2,"interpolation":"STEP","output":4}}
                    ],
                    "channels":[
                        {{"sampler":0,"target":{{"node":0,"path":"rotation"}}}},
                        {{"sampler":1,"target":{{"node":0,"path":"translation"}}}}
                    ]
                }}]
            }}"#,
            bin.len(),
            idx_off,
            times_off,
            rot_off,
            step_pos_off,
        );

        let glb = wrap_test_glb(json, bin);
        let scene = load_glb_scene_bytes_v2(&glb, "AnimV2", &mut |_, _| {}).unwrap();
        assert_eq!(scene.animations.len(), 1);
        let clip = &scene.animations[0];
        assert_eq!(clip.channels.len(), 2);

        let rot_ch = &clip.channels[0];
        assert_eq!(rot_ch.interpolation, ImportedAnimInterpolation::CubicSpline);
        assert_eq!(rot_ch.times, vec![0.0, 0.125]);
        assert_eq!(rot_ch.rotations.len(), 2);
        assert!((rot_ch.rotations[1][1] - q1.y).abs() < 1e-5);
        assert!((rot_ch.rotations[1][3] - q1.w).abs() < 1e-5);
        assert_eq!(rot_ch.in_tangents.len(), 2);
        assert_eq!(rot_ch.out_tangents.len(), 2);
        assert!((rot_ch.out_tangents[0][1] - 0.25).abs() < 1e-5);
        assert!((rot_ch.in_tangents[1][1] - (-0.25)).abs() < 1e-5);

        let pos_ch = &clip.channels[1];
        assert_eq!(pos_ch.interpolation, ImportedAnimInterpolation::Step);
        assert_eq!(pos_ch.times, vec![0.0, 0.125]);
        assert_eq!(pos_ch.values[1], [2.0, 3.0, 4.0]);
    }
    #[test]
    fn granny_7_fixture_numerical_verification() {
        let fixture = Path::new("/working_dir/c_552232271db3308d/user_uploaded_files/ttl=63d/user_uploaded/granny_7 (1).glb");
        if !fixture.exists() {
            return;
        }
        let bytes = std::fs::read(fixture).expect("read granny_7.glb");
        let scene = load_glb_scene_bytes_v2(&bytes, "granny_7", &mut |_, _| {}).expect("import granny_7");
        assert_eq!(scene.skeletons.len(), 1);
        assert_eq!(scene.skeletons[0].bones.len(), 63);
        assert_eq!(scene.submeshes.len(), 11);
        assert_eq!(scene.materials.len(), 10);
        assert_eq!(scene.animations.len(), 9);

        let skinned_count = scene
            .submeshes
            .iter()
            .filter(|s| !s.mesh.skin_joints.is_empty())
            .count();
        assert_eq!(skinned_count, 1);

        let attached_nodes: Vec<(&str, &str)> = scene
            .nodes
            .iter()
            .filter_map(|n| {
                let (si, bi) = n.parent_bone?;
                let bname = scene.skeletons.get(si)?.bones.get(bi)?.name.as_str();
                Some((n.name.as_str(), bname))
            })
            .collect();
        assert!(
            attached_nodes
                .iter()
                .any(|(n, b)| n.contains("Bat") && b.contains("R Hand")),
            "expected Bat attached to R Hand, got {attached_nodes:?}"
        );
        assert!(
            attached_nodes
                .iter()
                .any(|(n, b)| n.contains("Eyes") && b.contains("Head")),
            "expected Eyes attached to Head, got {attached_nodes:?}"
        );

        let transparent_mats: Vec<&str> = scene
            .materials
            .iter()
            .filter(|m| m.alpha_mode == 2 && m.opacity <= 0.01)
            .map(|m| m.name.as_str())
            .collect();
        assert!(
            transparent_mats.iter().any(|n| n.contains("Hat")),
            "expected transparent hat material, got {transparent_mats:?}"
        );

        let mut total_rot_channels = 0usize;
        for clip in &scene.animations {
            for ch in &clip.channels {
                if ch.property == "rotation" {
                    total_rot_channels += 1;
                    assert_eq!(ch.rotations.len(), ch.times.len());
                    for q in &ch.rotations {
                        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                        assert!((len - 1.0).abs() < 1e-3, "non-unit quat {q:?}");
                    }
                }
            }
        }
        assert!(total_rot_channels > 0);

        let skel = &scene.skeletons[0];
        let mut bone_worlds = vec![Mat4::IDENTITY; skel.bones.len()];
        for (bi, b) in skel.bones.iter().enumerate() {
            let local = Mat4::from_cols_array(&b.rest_local_matrix);
            bone_worlds[bi] = match b.parent_bone {
                Some(pbi) => bone_worlds[pbi] * local,
                None => local,
            };
        }

        let head_bi = skel
            .bones
            .iter()
            .position(|b| b.name.contains("Head") && !b.name.contains("Nub"))
            .expect("head bone");
        let rhand_bi = skel
            .bones
            .iter()
            .position(|b| b.name.contains("R Hand"))
            .expect("right hand bone");

        let skinned_sub = scene
            .submeshes
            .iter()
            .find(|s| !s.mesh.skin_joints.is_empty())
            .expect("skinned submesh");
        assert_eq!(skinned_sub.mesh.positions.len(), skinned_sub.mesh.bind_positions.len());

        let mut head_min = Vec3::splat(f32::INFINITY);
        let mut head_max = Vec3::splat(f32::NEG_INFINITY);
        let mut rhand_min = Vec3::splat(f32::INFINITY);
        let mut rhand_max = Vec3::splat(f32::NEG_INFINITY);
        let mut max_gpu_cpu_err = 0.0f32;
        let skin_mats: Vec<Mat4> = skel
            .bones
            .iter()
            .enumerate()
            .map(|(bi, b)| bone_worlds[bi] * Mat4::from_cols_array(&b.inverse_bind_matrix))
            .collect();

        for vi in 0..skinned_sub.mesh.positions.len() {
            let jv = skinned_sub.mesh.skin_joints[vi];
            let wv = skinned_sub.mesh.skin_weights[vi];
            let p_cpu = Vec3::from_array(skinned_sub.mesh.positions[vi]);
            let bp = Vec3::from_array(skinned_sub.mesh.bind_positions[vi]);
            let mut p_gpu = Vec3::ZERO;
            let mut w_sum = 0.0f32;
            for k in 0..4 {
                let w = f32::from(wv[k]) / 255.0;
                if w > 0.0 {
                    p_gpu += skin_mats[usize::from(jv[k])].transform_point3(bp) * w;
                    w_sum += w;
                }
            }
            if w_sum > 0.0 {
                p_gpu /= w_sum;
            }
            max_gpu_cpu_err = max_gpu_cpu_err.max((p_gpu - p_cpu).length());

            for k in 0..4 {
                if wv[k] > 128 {
                    let ji = usize::from(jv[k]);
                    if ji == head_bi {
                        head_min = head_min.min(p_cpu);
                        head_max = head_max.max(p_cpu);
                    } else if ji == rhand_bi {
                        rhand_min = rhand_min.min(p_cpu);
                        rhand_max = rhand_max.max(p_cpu);
                    }
                }
            }
        }
        assert!(max_gpu_cpu_err < 1e-4, "GPU vs CPU skinning mismatch: {max_gpu_cpu_err}");

        let mut node_worlds = vec![Mat4::IDENTITY; scene.nodes.len()];
        for (ni, n) in scene.nodes.iter().enumerate() {
            let local = Mat4::from_scale_rotation_translation(
                Vec3::from_array(n.scale),
                crate::mesh_import::euler_yxz_deg_to_quat(n.rotation_deg),
                Vec3::from_array(n.translation),
            );
            let parent_m = if let Some(pi) = n.parent {
                node_worlds[pi]
            } else if let Some((_, bi)) = n.parent_bone {
                bone_worlds[bi]
            } else {
                Mat4::IDENTITY
            };
            node_worlds[ni] = parent_m * local;
        }

        let prop_bounds = |needle: &str| -> (Vec3, Vec3) {
            let mut pmin = Vec3::splat(f32::INFINITY);
            let mut pmax = Vec3::splat(f32::NEG_INFINITY);
            for (ni, n) in scene.nodes.iter().enumerate() {
                if n.name.contains(needle) && !n.submesh_indices.is_empty() {
                    let wm = node_worlds[ni];
                    for &si in &n.submesh_indices {
                        let sub = &scene.submeshes[si];
                        let piv = Vec3::from_array(sub.pivot_offset);
                        for p in &sub.mesh.positions {
                            let wp = wm.transform_point3(Vec3::from_array(*p) + piv);
                            pmin = pmin.min(wp);
                            pmax = pmax.max(wp);
                        }
                    }
                }
            }
            (pmin, pmax)
        };

        let (_hair_min, hair_max) = prop_bounds("Hair_HairMap");
        let (eyes_min, eyes_max) = prop_bounds("Eyes_Eye");
        let (bat_min, bat_max) = prop_bounds("BatBloody_ASHSEN");

        assert!(
            (head_max.y - hair_max.y).abs() < 0.0005,
            "head top {head_max:?} must align with hair top {hair_max:?}"
        );
        assert!(
            (head_max.x - hair_max.x).abs() < 0.0005,
            "head back {head_max:?} must align with hair back {hair_max:?}"
        );
        assert!(
            eyes_min.y > head_min.y + 0.004 && eyes_max.y < head_max.y - 0.001,
            "eyes {eyes_min:?}..{eyes_max:?} must sit inside eye socket band of head {head_min:?}..{head_max:?}"
        );
        let rhand_center = (rhand_min + rhand_max) * 0.5;
        assert!(
            (rhand_center.y - bat_min.y).abs() < 0.003,
            "right hand {rhand_center:?} must grip bat handle {bat_min:?}..{bat_max:?}"
        );

        println!(
            "GRANNY_7_OK: bones={} submeshes={} head_max={:?} hair_max={:?} eyes_y=[{:.5}..{:.5}] rhand_y={:.5} bat_y=[{:.5}..{:.5}] gpu_err={:.2e}",
            scene.skeletons[0].bones.len(),
            scene.submeshes.len(),
            head_max,
            hair_max,
            eyes_min.y,
            eyes_max.y,
            rhand_center.y,
            bat_min.y,
            bat_max.y,
            max_gpu_cpu_err,
        );
    }

}
