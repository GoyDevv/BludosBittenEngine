use bbe_core::Vec3;
use bbe_renderer::gi::{
    GiLightSample, GiSurfaceSample, GiVolumeCache, LiveGlobalIlluminationParams, ShL2,
};
use bbe_renderer::voxel_gi::VoxelGiGrid;
use std::time::Instant;

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    gi: LiveGlobalIlluminationParams,
}

fn indoor_preset() -> LiveGlobalIlluminationParams {
    LiveGlobalIlluminationParams {
        enabled: true,
        intensity: 1.25,
        bounce_strength: 1.05,
        multi_bounce: true,
        sky_strength: 0.35,
        sun_bounce: 1.60,
        ground_factor: 0.50,
        bounce_albedo: 0.80,
        ambient: 0.05,
        ambient_color: [0.55, 0.62, 0.75],
        probe_range: 14.0,
        fast_live: false,
    }
}

fn cinematic_preset() -> LiveGlobalIlluminationParams {
    LiveGlobalIlluminationParams {
        enabled: true,
        intensity: 1.15,
        bounce_strength: 0.95,
        multi_bounce: true,
        sky_strength: 0.45,
        sun_bounce: 2.00,
        ground_factor: 0.40,
        bounce_albedo: 0.75,
        ambient: 0.03,
        ambient_color: [0.55, 0.62, 0.75],
        probe_range: 18.0,
        fast_live: false,
    }
}

fn torchlight_preset() -> LiveGlobalIlluminationParams {
    LiveGlobalIlluminationParams {
        enabled: true,
        intensity: 1.35,
        bounce_strength: 1.20,
        multi_bounce: true,
        sky_strength: 0.05,
        sun_bounce: 0.25,
        ground_factor: 0.30,
        bounce_albedo: 0.78,
        ambient: 0.02,
        ambient_color: [0.55, 0.62, 0.75],
        probe_range: 12.0,
        fast_live: false,
    }
}

fn studio_preset() -> LiveGlobalIlluminationParams {
    LiveGlobalIlluminationParams {
        enabled: true,
        intensity: 1.0,
        bounce_strength: 0.70,
        multi_bounce: true,
        sky_strength: 0.55,
        sun_bounce: 2.20,
        ground_factor: 0.45,
        bounce_albedo: 0.68,
        ambient: 0.08,
        ambient_color: [0.55, 0.62, 0.75],
        probe_range: 14.0,
        fast_live: false,
    }
}

fn outdoor_preset() -> LiveGlobalIlluminationParams {
    LiveGlobalIlluminationParams {
        enabled: true,
        intensity: 1.15,
        bounce_strength: 0.85,
        multi_bounce: true,
        sky_strength: 1.00,
        sun_bounce: 2.50,
        ground_factor: 0.55,
        bounce_albedo: 0.72,
        ambient: 0.10,
        ambient_color: [0.55, 0.62, 0.75],
        probe_range: 24.0,
        fast_live: false,
    }
}

fn backrooms_surfaces() -> Vec<GiSurfaceSample> {
    let wall = Vec3::new(0.78, 0.72, 0.42);
    let floor = Vec3::new(0.42, 0.38, 0.28);
    let ceil = Vec3::new(0.86, 0.84, 0.72);
    let mut s = Vec::new();
    s.push(GiSurfaceSample {
        position: Vec3::new(0.0, -0.05, 0.0),
        half_extents: Vec3::new(18.0, 0.05, 8.0),
        albedo: floor,
        emissive: Vec3::ZERO,
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(0.0, 3.05, 0.0),
        half_extents: Vec3::new(18.0, 0.05, 8.0),
        albedo: ceil,
        emissive: Vec3::ZERO,
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(0.0, 1.5, -8.05),
        half_extents: Vec3::new(18.0, 1.5, 0.05),
        albedo: wall,
        emissive: Vec3::ZERO,
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(0.0, 1.5, 8.05),
        half_extents: Vec3::new(18.0, 1.5, 0.05),
        albedo: wall,
        emissive: Vec3::ZERO,
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(-18.05, 1.5, 0.0),
        half_extents: Vec3::new(0.05, 1.5, 8.0),
        albedo: wall,
        emissive: Vec3::ZERO,
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(18.05, 1.5, 0.0),
        half_extents: Vec3::new(0.05, 1.5, 8.0),
        albedo: wall,
        emissive: Vec3::ZERO,
    });
    for i in 0..8 {
        let x = -14.0 + i as f32 * 4.0;
        s.push(GiSurfaceSample {
            position: Vec3::new(x, 1.5, -2.4),
            half_extents: Vec3::new(0.08, 1.5, 2.4),
            albedo: wall,
            emissive: Vec3::ZERO,
        });
        s.push(GiSurfaceSample {
            position: Vec3::new(x + 2.0, 1.5, 2.4),
            half_extents: Vec3::new(0.08, 1.5, 2.4),
            albedo: wall,
            emissive: Vec3::ZERO,
        });
    }
    s.push(GiSurfaceSample {
        position: Vec3::new(-6.0, 2.85, 0.0),
        half_extents: Vec3::new(0.35, 0.04, 0.12),
        albedo: Vec3::new(0.9, 0.9, 0.85),
        emissive: Vec3::new(4.5, 4.2, 3.4),
    });
    s.push(GiSurfaceSample {
        position: Vec3::new(6.0, 2.85, 0.0),
        half_extents: Vec3::new(0.35, 0.04, 0.12),
        albedo: Vec3::new(0.9, 0.9, 0.85),
        emissive: Vec3::new(4.5, 4.2, 3.4),
    });
    s
}

fn lights_on() -> Vec<GiLightSample> {
    vec![
        GiLightSample::point(Vec3::new(-6.0, 2.6, 0.0), Vec3::new(1.0, 0.92, 0.72), 18.0, 10.0),
        GiLightSample::point(Vec3::new(6.0, 2.6, 0.0), Vec3::new(1.0, 0.92, 0.72), 18.0, 10.0),
        GiLightSample::point(Vec3::new(0.0, 2.6, 0.0), Vec3::new(1.0, 0.95, 0.8), 12.0, 9.0),
    ]
}

fn lights_off() -> Vec<GiLightSample> {
    vec![GiLightSample::point(
        Vec3::new(0.0, 2.6, 0.0),
        Vec3::new(1.0, 0.95, 0.8),
        12.0,
        9.0,
    )]
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f32 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn mean(v: &[f32]) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f32>() / v.len() as f32
    }
}

fn sh_energy(grid: &VoxelGiGrid) -> f32 {
    let mut e = 0.0;
    let n = grid.sh_l1_r.len().min(grid.sh_l1_g.len()).min(grid.sh_l1_b.len());
    let step = (n / 4096).max(1);
    let mut c = 0u32;
    let mut i = 0;
    while i < n {
        e += grid.sh_l1_r[i][0].abs() + grid.sh_l1_g[i][0].abs() + grid.sh_l1_b[i][0].abs();
        c += 1;
        i += step;
    }
    if c == 0 { 0.0 } else { e / c as f32 }
}

fn radiance_energy(grid: &VoxelGiGrid) -> f32 {
    let mut e = 0.0;
    let mut c = 0u32;
    for (i, r) in grid.radiance.iter().enumerate() {
        if grid.opacity[i] >= 0.5 {
            e += r.x + r.y + r.z;
            c += 1;
        }
    }
    if c == 0 { 0.0 } else { e / c as f32 }
}

fn main() {
    let sky = ShL2::default();
    let sun_dir = Vec3::new(0.25, 0.92, 0.18).normalize();
    let sun_color = Vec3::new(1.0, 0.96, 0.88);
    let surfaces = backrooms_surfaces();
    let presets = [
        Preset { name: "studio", gi: studio_preset() },
        Preset { name: "outdoor", gi: outdoor_preset() },
        Preset { name: "indoor", gi: indoor_preset() },
        Preset { name: "torchlight", gi: torchlight_preset() },
        Preset { name: "cinematic", gi: cinematic_preset() },
        Preset {
            name: "performance",
            gi: {
                let mut gi = indoor_preset();
                gi.fast_live = true;
                gi
            },
        },
    ];

    println!("preset,stage,ms");
    for p in &presets {
        let t0 = Instant::now();
        let mut grid = VoxelGiGrid::build_from_scene(
            &p.gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            sun_dir,
            sun_color,
            &surfaces,
            &lights_on(),
        );
        let build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        println!("{},full_build,{:.3}", p.name, build_ms);

        let t1 = Instant::now();
        grid.relight_in_place(&p.gi, &sky, sun_dir, sun_color, &lights_on());
        let relight_ms = t1.elapsed().as_secs_f32() * 1000.0;
        println!("{},relight,{:.3}", p.name, relight_ms);

        let t1b = Instant::now();
        grid.relight_in_place(&p.gi, &sky, sun_dir, sun_color, &lights_off());
        let partial_ms = t1b.elapsed().as_secs_f32() * 1000.0;
        println!("{},partial_relight,{:.3}", p.name, partial_ms);
        grid.relight_in_place(&p.gi, &sky, sun_dir, sun_color, &lights_on());

        let target = grid.radiance.clone();
        let t2 = Instant::now();
        let _ = grid.step_temporal_radiance(&target, 1.0 / 60.0);
        let temporal_ms = t2.elapsed().as_secs_f32() * 1000.0;
        println!("{},temporal_step,{:.3}", p.name, temporal_ms);

        let mut gpu = grid.build_gpu_volume();
        let t3 = Instant::now();
        grid.write_gpu_volume_into(&mut gpu);
        let pack_ms = t3.elapsed().as_secs_f32() * 1000.0;
        println!("{},write_gpu_volume,{:.3}", p.name, pack_ms);
        println!(
            "{},energy_radiance,{:.5}",
            p.name,
            radiance_energy(&grid)
        );
        println!("{},energy_sh,{:.5}", p.name, sh_energy(&grid));
    }

    println!("scenario,preset,frames,avg_ms,p50_ms,p99_ms,worst_ms,rebuilds,uploads");
    for p in &presets {
        let mut cache = GiVolumeCache::default();
        cache.enable_async_updates();
        let lights = lights_on();
        let mut samples = Vec::new();
        let mut rebuilds = 0u32;
        let mut uploads = 0u32;
        for frame in 0..90 {
            let t = frame as f32 / 60.0;
            let focus = Vec3::new(-12.0 + t * 8.0, 1.5, (t * 1.7).sin() * 1.2);
            let t0 = Instant::now();
            let (_v, rebuilt) = cache.solve_or_reuse_voxel_temporal(
                &p.gi,
                &sky,
                focus,
                sun_dir,
                sun_color,
                &surfaces,
                &lights,
                1.0 / 60.0,
            );
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            samples.push(ms);
            if rebuilt {
                rebuilds += 1;
                uploads += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "camera_walk,{},{},{:.3},{:.3},{:.3},{:.3},{},{}",
            p.name,
            samples.len(),
            mean(&samples),
            percentile(&samples, 0.50),
            percentile(&samples, 0.99),
            samples.last().copied().unwrap_or(0.0),
            rebuilds,
            uploads
        );
    }

    for p in &presets {
        let mut cache = GiVolumeCache::default();
        cache.enable_async_updates();
        let mut samples = Vec::new();
        let mut rebuilds = 0u32;
        let mut fade_sh = Vec::new();
        let mut fade_rad = Vec::new();
        for frame in 0..120 {
            let lights = if frame < 20 {
                lights_on()
            } else {
                lights_off()
            };
            let t0 = Instant::now();
            let (_v, rebuilt) = cache.solve_or_reuse_voxel_temporal(
                &p.gi,
                &sky,
                Vec3::new(0.0, 1.5, 0.0),
                sun_dir,
                sun_color,
                &surfaces,
                &lights,
                1.0 / 60.0,
            );
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            samples.push(ms);
            if rebuilt {
                rebuilds += 1;
            }
            if frame == 0 || frame == 20 {
                cache.wait_for_pending();
            }
            if let Some(grid) = cache.current_voxel_grid() {
                if frame >= 19 {
                    fade_sh.push(sh_energy(grid));
                    fade_rad.push(radiance_energy(grid));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "light_toggle,{},{},{:.3},{:.3},{:.3},{:.3},{},{}",
            p.name,
            samples.len(),
            mean(&samples),
            percentile(&samples, 0.50),
            percentile(&samples, 0.99),
            samples.last().copied().unwrap_or(0.0),
            rebuilds,
            rebuilds
        );
        if fade_sh.len() >= 8 {
            println!(
                "fade_sh,{},before={:.5},off1={:.5},off8={:.5},off30={:.5},end={:.5}",
                p.name,
                fade_sh[0],
                fade_sh[1],
                fade_sh[8.min(fade_sh.len() - 1)],
                fade_sh[30.min(fade_sh.len() - 1)],
                fade_sh[fade_sh.len() - 1]
            );
            println!(
                "fade_rad,{},before={:.5},off1={:.5},off8={:.5},off30={:.5},end={:.5}",
                p.name,
                fade_rad[0],
                fade_rad[1],
                fade_rad[8.min(fade_rad.len() - 1)],
                fade_rad[30.min(fade_rad.len() - 1)],
                fade_rad[fade_rad.len() - 1]
            );
        }
    }
}
