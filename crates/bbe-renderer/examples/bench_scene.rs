use bbe_assets::mesh_import::load_model_scene;
use bbe_renderer::{
    CpuMesh, DeviceQuirks, FrameTimings, LiveLight, LiveSceneObject, LiveSceneParams,
    LiveSdfParams, LiveSdfgiParams, MaterialCullMode, PrimitiveShape, SceneObjectMaterial, VulkanLiveRenderer,
    collect_core_shader_stats,
};
use image::{ImageBuffer, Rgba};
use std::collections::HashMap;
use std::sync::Arc;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct BenchConfig {
    glb_path: PathBuf,
    out_dir: PathBuf,
    width: u32,
    height: u32,
    frames: usize,
    render_scale: f32,
    light_count: usize,
    light_shadows: bool,
    lite_lights: bool,
    target_nodes: usize,
    gi_preset: u8,
    gi_enabled: bool,
    gi_bounce: f32,
    sdf_enabled: bool,
    mali_g52: bool,
    save_frames: Vec<usize>,
    fixed_camera: Option<String>,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            glb_path: PathBuf::from(
                "/working_dir/c_faf722887b3feb68/user_uploaded_files/ttl=63d/user_uploaded/american_backyard_deck.glb",
            ),
            out_dir: PathBuf::from("bench_out"),
            width: 1280,
            height: 720,
            frames: 300,
            render_scale: 1.0,
            light_count: 5,
            light_shadows: true,
            lite_lights: true,
            target_nodes: 232,
            gi_preset: 0,
            gi_enabled: true,
            gi_bounce: 1.0,
            sdf_enabled: true,
            mali_g52: true,
            save_frames: vec![0, 100, 200],
            fixed_camera: None,
        }
    }
}

fn parse_args() -> BenchConfig {
    let mut cfg = BenchConfig::default();
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--glb" if i + 1 < args.len() => {
                i += 1;
                cfg.glb_path = PathBuf::from(&args[i]);
            }
            "--out" if i + 1 < args.len() => {
                i += 1;
                cfg.out_dir = PathBuf::from(&args[i]);
            }
            "--width" if i + 1 < args.len() => {
                i += 1;
                cfg.width = args[i].parse().unwrap_or(1280);
            }
            "--height" if i + 1 < args.len() => {
                i += 1;
                cfg.height = args[i].parse().unwrap_or(720);
            }
            "--frames" if i + 1 < args.len() => {
                i += 1;
                cfg.frames = args[i].parse().unwrap_or(300);
            }
            "--scale" if i + 1 < args.len() => {
                i += 1;
                cfg.render_scale = args[i].parse().unwrap_or(1.0);
            }
            "--lights" if i + 1 < args.len() => {
                i += 1;
                cfg.light_count = args[i].parse().unwrap_or(5);
            }
            "--shadows" if i + 1 < args.len() => {
                i += 1;
                cfg.light_shadows = args[i] != "off" && args[i] != "false" && args[i] != "0";
            }
            "--full-lights" => {
                cfg.lite_lights = false;
            }
            "--lite-lights" => {
                cfg.lite_lights = true;
            }
            "--target-nodes" if i + 1 < args.len() => {
                i += 1;
                cfg.target_nodes = args[i].parse().unwrap_or(232);
            }
            "--gi" if i + 1 < args.len() => {
                i += 1;
                match args[i].as_str() {
                    "off" => cfg.gi_enabled = false,
                    "super_light" => {
                        cfg.gi_enabled = true;
                        cfg.gi_preset = 0;
                    }
                    "low" => {
                        cfg.gi_enabled = true;
                        cfg.gi_preset = 1;
                    }
                    "balanced" => {
                        cfg.gi_enabled = true;
                        cfg.gi_preset = 3;
                    }
                    "device_eater" => {
                        cfg.gi_enabled = true;
                        cfg.gi_preset = 7;
                    }
                    other => {
                        cfg.gi_enabled = true;
                        cfg.gi_preset = other.parse().unwrap_or(0);
                    }
                }
            }
            "--bounce" if i + 1 < args.len() => {
                i += 1;
                cfg.gi_bounce = args[i].parse().unwrap_or(1.0);
            }
            "--sdf" if i + 1 < args.len() => {
                i += 1;
                cfg.sdf_enabled = args[i] != "off" && args[i] != "false" && args[i] != "0";
            }
            "--no-mali" => {
                cfg.mali_g52 = false;
            }
            "--save-frames" if i + 1 < args.len() => {
                i += 1;
                cfg.save_frames = args[i]
                    .split(',')
                    .filter_map(|s| s.trim().parse::<usize>().ok())
                    .collect();
            }
            "--camera" if i + 1 < args.len() => {
                i += 1;
                cfg.fixed_camera = Some(args[i].clone());
            }
            _ => {}
        }
        i += 1;
    }
    cfg
}

fn build_scene_from_glb(cfg: &BenchConfig, tex_dir: &Path) -> Result<LiveSceneParams, String> {
    fs::create_dir_all(tex_dir).map_err(|e| format!("create tex_dir: {e}"))?;
    let imported = load_model_scene(&cfg.glb_path)?;
    let mut tex_paths: Vec<String> = Vec::with_capacity(imported.textures.len());
    for (idx, tex) in imported.textures.iter().enumerate() {
        let ext = if tex.extension.is_empty() {
            "png"
        } else {
            tex.extension.as_str()
        };
        let fname = format!("tex_{idx:03}_{:016x}.{ext}", tex.content_hash);
        let p = tex_dir.join(fname);
        if !p.exists() {
            fs::write(&p, &tex.bytes).map_err(|e| format!("write tex: {e}"))?;
        }
        tex_paths.push(p.to_string_lossy().into_owned());
    }

    let mut params = LiveSceneParams::default();
    params.render_scale = cfg.render_scale;
    params.cast_shadows = true;
    params.sun_enabled = true;
    params.time_of_day_hours = 18.6;
    params.sun_intensity = 1.4;
        params.exposure = 1.0;
    params.show_grid = false;
    params.ao_intensity = 0.35;
    params.bloom_intensity = 0.12;
    params.volumetric_fog.enabled = false;
    params.sdfgi = LiveSdfgiParams::from_preset(cfg.gi_preset as u32);
    params.sdfgi.enabled = cfg.gi_enabled;
    params.sdfgi.intensity = cfg.gi_bounce;
    params.sdf = LiveSdfParams::default();
    params.sdf.enabled = cfg.sdf_enabled;

    let mut custom_meshes: HashMap<String, Arc<CpuMesh>> = HashMap::new();
    let mut objects: Vec<LiveSceneObject> = Vec::new();
    let mut object_materials: HashMap<u64, SceneObjectMaterial> = HashMap::new();

    let mut floor = LiveSceneObject::default();
    floor.id = 1;
    floor.shape = PrimitiveShape::Plane;
    floor.position = [0.0, -0.02, 0.0];
    floor.scale = [40.0, 1.0, 40.0];
    floor.base_color = [0.22, 0.28, 0.16];
    floor.roughness = 0.92;
    floor.metallic = 0.0;
    floor.cast_shadows = false;
    objects.push(floor);

    let mut next_id = 10u64;
    let mut base_objects: Vec<(LiveSceneObject, Option<SceneObjectMaterial>)> = Vec::new();

    let scale_f = imported.root_scale;
    let offset = imported.root_offset;

    for (sm_idx, sm) in imported.submeshes.iter().enumerate() {
        let mesh_key = format!("glb_sm_{sm_idx:04}");
        let mut cpu = CpuMesh {
            positions: sm.mesh.positions.clone(),
            normals: sm.mesh.normals.clone(),
            uvs: sm.mesh.uvs.clone(),
            colors: sm.mesh.colors.clone(),
            indices: sm.mesh.indices.clone(),
        };
        if cpu.uvs.len() != cpu.positions.len() {
            cpu.uvs.resize(cpu.positions.len(), [0.0, 0.0]);
        }
        if cpu.normals.len() != cpu.positions.len() {
            cpu.normals.resize(cpu.positions.len(), [0.0, 1.0, 0.0]);
        }
        custom_meshes.insert(mesh_key.clone(), Arc::new(cpu));

        let mat_opt = sm.material_index.and_then(|mi| imported.materials.get(mi));
        let mut obj = LiveSceneObject::default();
        obj.id = next_id;
        next_id += 1;
        obj.mesh_path = Some(mesh_key);
        obj.position = [
            (sm.pivot_offset[0] + offset[0]) * scale_f,
            (sm.pivot_offset[1] + offset[1]) * scale_f,
            (sm.pivot_offset[2] + offset[2]) * scale_f,
        ];
        obj.scale = [scale_f, scale_f, scale_f];
        obj.cast_shadows = true;
        if let Some(m) = mat_opt {
            obj.base_color = [m.base_color[0], m.base_color[1], m.base_color[2]];
            obj.metallic = m.metallic;
            obj.roughness = m.roughness;
            let mut smat = SceneObjectMaterial::default();
            smat.opacity = m.opacity;
            smat.alpha_mode = m.alpha_mode as u32;
            smat.alpha_cutoff = m.alpha_cutoff;
            smat.cull_mode = if m.double_sided {
                MaterialCullMode::Disabled
            } else {
                MaterialCullMode::Back
            };
            smat.normal_scale = m.normal_scale;
            smat.emission_color = m.emissive;
            smat.emission_strength = m.emissive_strength;
            smat.unshaded = m.unlit;
            smat.ao_strength = m.occlusion_strength;
            if let Some(ti) = m.albedo_tex_index.and_then(|i| tex_paths.get(i)) {
                smat.albedo_tex_path = Some(ti.clone());
            }
            if let Some(ti) = m.normal_tex_index.and_then(|i| tex_paths.get(i)) {
                smat.normal_path = Some(ti.clone());
            }
            if let Some(ti) = m.orm_tex_index.and_then(|i| tex_paths.get(i)) {
                smat.orm_path = Some(ti.clone());
            }
            if let Some(ti) = m.occlusion_tex_index.and_then(|i| tex_paths.get(i)) {
                smat.ao_path = Some(ti.clone());
            }
            if let Some(ti) = m.emissive_tex_index.and_then(|i| tex_paths.get(i)) {
                smat.emission_tex_path = Some(ti.clone());
            }
            base_objects.push((obj, Some(smat)));
        } else {
            base_objects.push((obj, None));
        }
    }

    for (obj, mat) in &base_objects {
        if let Some(m) = mat {
            object_materials.insert(obj.id, m.clone());
        }
        objects.push(obj.clone());
    }

    if cfg.target_nodes > objects.len() && !base_objects.is_empty() {
        let mut ring = 1usize;
        while objects.len() < cfg.target_nodes {
            let angle = (ring as f32) * 0.7853982;
            let dist = 12.0 + ((ring / 8) as f32) * 10.0;
            let dx = angle.cos() * dist;
            let dz = angle.sin() * dist;
            for (src_obj, src_mat) in &base_objects {
                if objects.len() >= cfg.target_nodes {
                    break;
                }
                let mut cloned = src_obj.clone();
                cloned.id = next_id;
                next_id += 1;
                cloned.position[0] += dx;
                cloned.position[2] += dz;
                if let Some(m) = src_mat {
                    object_materials.insert(cloned.id, m.clone());
                }
                objects.push(cloned);
            }
            ring += 1;
        }
    }

    let mut lights = Vec::with_capacity(cfg.light_count);
    for li in 0..cfg.light_count {
        let t = (li as f32) / (cfg.light_count.max(1) as f32);
        let ang = t * TAU;
        let rad = if li < 5 { 2.4 + (li as f32) * 0.65 } else { 3.0 + (li % 6) as f32 * 2.2 };
        let height = if li < 5 { 2.6 } else { 1.8 + (li % 3) as f32 * 0.9 };
        let mut l = LiveLight::default();
        l.position = [ang.cos() * rad, height, ang.sin() * rad];
        l.color = [0.95, 0.82, 0.52];
        l.intensity = 5.25;
        l.range = 36.0;
        l.id = (li + 1) as u64;
        l.is_lite = cfg.lite_lights;
        l.cast_shadows = cfg.light_shadows;
        l.shadow_bias = 0.0001;
        l.shadow_range = 36.0;
        l.shadow_resolution = 512;
        lights.push(l);
    }

    params.objects = objects;
    params.custom_meshes = custom_meshes;
    params.custom_meshes_version = 1;
    params.object_materials = object_materials;
    params.lights = lights;
    params.scene_revision = 1;
    Ok(params)
}

fn apply_camera_for_frame(params: &mut LiveSceneParams, frame: usize, total: usize, fixed: &Option<String>) {
    if let Some(mode) = fixed.as_deref() {
        match mode {
            "back_deck" => {
                params.camera_target = [0.0, 1.4, 0.0];
                params.camera_dist = 5.2;
                params.camera_yaw = 0.55;
                params.camera_pitch = 0.22;
            }
            "front_porch" => {
                params.camera_target = [0.0, 1.8, 0.0];
                params.camera_dist = 7.5;
                params.camera_yaw = 3.14;
                params.camera_pitch = 0.16;
            }
            _ => {
                params.camera_target = [0.0, 1.5, 0.0];
                params.camera_dist = 6.5;
                params.camera_yaw = 0.8;
                params.camera_pitch = 0.28;
            }
        }
        return;
    }
    let t = (frame as f32) / (total.max(1) as f32);
    params.camera_target = [0.0, 1.4, 0.0];
    params.camera_dist = 5.5 + (t * TAU * 2.0).sin() * 2.0;
    params.camera_yaw = t * TAU;
    params.camera_pitch = 0.20 + (t * TAU).sin() * 0.12;
}

fn main() {
    let cfg = parse_args();
    fs::create_dir_all(&cfg.out_dir).expect("create out_dir");
    let tex_dir = cfg.out_dir.join("tex_cache");
    let mut params = build_scene_from_glb(&cfg, &tex_dir).expect("load GLB scene");
    apply_camera_for_frame(&mut params, 0, cfg.frames, &cfg.fixed_camera);

    let quirks_override = if cfg.mali_g52 {
        Some(DeviceQuirks::detect(
            DeviceQuirks::VENDOR_ARM,
            "Mali-G52 MC2",
            ash::vk::make_api_version(0, 1, 1, 130),
        ))
    } else {
        None
    };

    let init_t = Instant::now();
    let mut renderer = VulkanLiveRenderer::new_headless(
        cfg.width,
        cfg.height,
        params.clone(),
        quirks_override,
    )
    .expect("init headless VulkanLiveRenderer");
    let init_ms = init_t.elapsed().as_secs_f64() * 1000.0;

    let _ = renderer.render_frame_headless().expect("warmup frame");
    if cfg.gi_enabled {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = renderer.render_frame_headless().expect("gi upload warmup");
    }

    let mut timings: Vec<FrameTimings> = Vec::with_capacity(cfg.frames);
    let wall_start = Instant::now();
    for f in 0..cfg.frames {
        apply_camera_for_frame(&mut params, f, cfg.frames, &cfg.fixed_camera);
        renderer.set_params(params.clone());
        let pixels = renderer.render_frame_headless().expect("render frame");
        let t = renderer.last_frame_timings();
        timings.push(t);
        if cfg.save_frames.contains(&f) {
            let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
                ImageBuffer::from_raw(cfg.width, cfg.height, pixels).expect("rgba image");
            let png_path = cfg.out_dir.join(format!("frame_{f:04}.png"));
            img.save(&png_path).expect("save png");
        }
    }
    let wall_ms = wall_start.elapsed().as_secs_f64() * 1000.0;

    let n = timings.len().max(1) as f64;
    let avg = |f: fn(&FrameTimings) -> f32| -> f64 {
        timings.iter().map(|t| f(t) as f64).sum::<f64>() / n
    };
    let avg_gpu_csm = avg(|t| t.gpu_shadow_csm_ms);
    let avg_gpu_loc = avg(|t| t.gpu_shadow_local_ms);
    let avg_gpu_pbr = avg(|t| t.gpu_scene_pbr_ms);
    let avg_gpu_ao = avg(|t| t.gpu_gtao_ms);
    let avg_gpu_vol = avg(|t| t.gpu_volumetric_ms);
    let avg_gpu_blm = avg(|t| t.gpu_bloom_ms);
    let avg_gpu_post = avg(|t| t.gpu_postfx_ms);
    let avg_gpu_tot = avg(|t| t.gpu_total_ms);
    let avg_cpu_bld = avg(|t| t.cpu_scene_build_ms);
    let avg_cpu_gi = avg(|t| t.cpu_sdfgi_ms);
    let avg_cpu_cull = avg(|t| t.cpu_culling_ms);
    let avg_cpu_sub = avg(|t| t.cpu_draw_submit_ms);
    let avg_cpu_tot = avg(|t| t.cpu_total_ms);
    let avg_dc = timings.iter().map(|t| t.draw_calls as f64).sum::<f64>() / n;
    let avg_sh_dc = timings.iter().map(|t| t.shadow_draw_calls as f64).sum::<f64>() / n;
    let avg_loc_dc = timings.iter().map(|t| t.local_shadow_draw_calls as f64).sum::<f64>() / n;
    let avg_tris = timings.iter().map(|t| t.triangle_count as f64).sum::<f64>() / n;
    let avg_bw = timings.iter().map(|t| t.est_bandwidth_bytes as f64).sum::<f64>() / n;
    let wall_per_frame = wall_ms / n;
    let wall_fps = if wall_per_frame > 0.001 { 1000.0 / wall_per_frame } else { 0.0 };

    let shader_stats = collect_core_shader_stats();
    let shader_json = format!(
        "[{}]",
        shader_stats
            .iter()
            .map(|s| s.to_json())
            .collect::<Vec<_>>()
            .join(",")
    );
    fs::write(cfg.out_dir.join("shader_stats.json"), &shader_json).expect("write shader_stats");

    let summary_json = format!(
        concat!(
            "{{\"device\":\"{}\",\"mali_g52_quirks\":{},\"width\":{},\"height\":{},",
            "\"render_scale\":{:.2},\"frames\":{},\"nodes\":{},\"lights\":{},\"light_shadows\":{},",
            "\"lite_lights\":{},\"gi_enabled\":{},\"gi_preset\":{},\"init_ms\":{:.3},",
            "\"wall_frame_ms\":{:.3},\"wall_fps\":{:.2},",
            "\"gpu_shadow_csm_ms\":{:.4},\"gpu_shadow_local_ms\":{:.4},\"gpu_scene_pbr_ms\":{:.4},",
            "\"gpu_gtao_ms\":{:.4},\"gpu_volumetric_ms\":{:.4},\"gpu_bloom_ms\":{:.4},",
            "\"gpu_postfx_ms\":{:.4},\"gpu_total_ms\":{:.4},",
            "\"cpu_scene_build_ms\":{:.4},\"cpu_sdfgi_ms\":{:.4},\"cpu_culling_ms\":{:.4},",
            "\"cpu_draw_submit_ms\":{:.4},\"cpu_total_ms\":{:.4},",
            "\"draw_calls\":{:.1},\"shadow_draw_calls\":{:.1},\"local_shadow_draw_calls\":{:.1},",
            "\"triangle_count\":{:.0},\"est_bandwidth_mb\":{:.3}}}"
        ),
        renderer.device_name(),
        cfg.mali_g52,
        cfg.width,
        cfg.height,
        cfg.render_scale,
        cfg.frames,
        params.objects.len(),
        cfg.light_count,
        cfg.light_shadows,
        cfg.lite_lights,
        cfg.gi_enabled,
        cfg.gi_preset,
        init_ms,
        wall_per_frame,
        wall_fps,
        avg_gpu_csm,
        avg_gpu_loc,
        avg_gpu_pbr,
        avg_gpu_ao,
        avg_gpu_vol,
        avg_gpu_blm,
        avg_gpu_post,
        avg_gpu_tot,
        avg_cpu_bld,
        avg_cpu_gi,
        avg_cpu_cull,
        avg_cpu_sub,
        avg_cpu_tot,
        avg_dc,
        avg_sh_dc,
        avg_loc_dc,
        avg_tris,
        avg_bw / (1024.0 * 1024.0),
    );
    fs::write(cfg.out_dir.join("timing.json"), &summary_json).expect("write timing.json");
    println!("{summary_json}");
}
