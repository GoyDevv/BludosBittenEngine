use bbe_renderer::{
    LiveGlobalIlluminationParams, LiveLight, LiveSceneObject, LiveSceneParams, PrimitiveShape,
    VulkanLiveRenderer,
};
use image::{ImageBuffer, Rgba};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

fn cube(id: u64, pos: [f32; 3], scale: [f32; 3], color: [f32; 3]) -> LiveSceneObject {
    let mut o = LiveSceneObject::default();
    o.id = id;
    o.shape = PrimitiveShape::Cube;
    o.position = pos;
    o.scale = scale;
    o.base_color = color;
    o.roughness = 0.82;
    o
}

fn indoor_gi() -> LiveGlobalIlluminationParams {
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

fn performance_gi() -> LiveGlobalIlluminationParams {
    let mut gi = indoor_gi();
    gi.fast_live = true;
    gi
}

fn make_scene(gi: LiveGlobalIlluminationParams, lights_on: bool) -> LiveSceneParams {
    let mut p = LiveSceneParams::default();
    p.env_gi = gi;
    p.gi_intensity = gi.intensity;
    p.sun_enabled = false;
    p.sun_intensity = 0.0;
    p.time_of_day_hours = 22.0;
    p.camera_target = [0.0, 1.4, 0.0];
    p.camera_dist = 6.5;
    p.camera_yaw = 0.98;
    p.camera_pitch = 0.18;
    p.exposure = 1.05;
    p.auto_exposure_enabled = false;
    p.bloom_intensity = 0.04;
    let wall = [0.78, 0.72, 0.42];
    let floor = [0.42, 0.38, 0.28];
    let ceil = [0.86, 0.84, 0.72];
    p.objects = vec![
        cube(1, [0.0, -0.05, 0.0], [16.0, 0.1, 8.0], floor),
        cube(2, [0.0, 3.05, 0.0], [16.0, 0.1, 8.0], ceil),
        cube(3, [0.0, 1.5, -4.05], [16.0, 3.0, 0.1], wall),
        cube(4, [0.0, 1.5, 4.05], [16.0, 3.0, 0.1], wall),
        cube(5, [-8.05, 1.5, 0.0], [0.1, 3.0, 8.0], wall),
        cube(6, [8.05, 1.5, 0.0], [0.1, 3.0, 8.0], wall),
        cube(7, [-3.0, 1.5, -1.2], [0.12, 3.0, 2.4], wall),
        cube(8, [3.0, 1.5, 1.2], [0.12, 3.0, 2.4], wall),
    ];
    let mut lamp_a = LiveLight::default();
    lamp_a.id = 1;
    lamp_a.position = [-2.4, 2.55, 0.0];
    lamp_a.color = [1.0, 0.92, 0.72];
    lamp_a.intensity = if lights_on { 16.0 } else { 0.0 };
    lamp_a.range = 9.0;
    let mut lamp_b = LiveLight::default();
    lamp_b.id = 2;
    lamp_b.position = [2.4, 2.55, 0.0];
    lamp_b.color = [1.0, 0.92, 0.72];
    lamp_b.intensity = 12.0;
    lamp_b.range = 9.0;
    p.lights = vec![lamp_a, lamp_b];
    p
}

fn save_png(path: &PathBuf, w: u32, h: u32, pixels: &[u8]) {
    let img: ImageBuffer<Rgba<u8>, _> =
        ImageBuffer::from_raw(w, h, pixels.to_vec()).expect("rgba frame");
    img.save(path).expect("save png");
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

fn psnr(a: &[u8], b: &[u8]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut mse = 0.0_f64;
    for i in 0..n {
        let d = a[i] as f64 - b[i] as f64;
        mse += d * d;
    }
    mse /= n as f64;
    if mse <= 1e-12 {
        99.0
    } else {
        (10.0 * (255.0 * 255.0 / mse).log10()) as f32
    }
}

fn run_preset(
    name: &str,
    gi: LiveGlobalIlluminationParams,
    out_dir: &PathBuf,
    w: u32,
    h: u32,
) -> (Vec<u8>, Vec<f32>) {
    let mut params = make_scene(gi, true);
    let mut renderer =
        VulkanLiveRenderer::new_headless(w, h, params.clone(), None).expect("headless vulkan");
    for _ in 0..24 {
        let _ = renderer.render_frame_headless().expect("warmup");
    }
    std::thread::sleep(std::time::Duration::from_millis(2800));
    for _ in 0..36 {
        let _ = renderer.render_frame_headless().expect("gi settle");
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    renderer.set_params(params.clone());
    let mut settled = renderer.render_frame_headless().expect("settled");
    for _ in 0..16 {
        settled = renderer.render_frame_headless().expect("settled");
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    save_png(&out_dir.join(format!("{name}_settled.png")), w, h, &settled);
    save_png(&out_dir.join(format!("{name}_still.png")), w, h, &settled);

    let mut samples = Vec::new();
    for frame in 0..48 {
        let t = frame as f32 / 48.0;
        params.camera_yaw = 0.55 + t * 0.85;
        params.camera_target = [t * 1.6 - 0.8, 1.4, (t * 6.0).sin() * 0.35];
        if frame == 24 {
            params.lights[0].intensity = 0.0;
        }
        renderer.set_params(params.clone());
        let t0 = Instant::now();
        let pix = renderer.render_frame_headless().expect("frame");
        samples.push(t0.elapsed().as_secs_f32() * 1000.0);
        if frame == 24 || frame == 30 || frame == 36 || frame == 42 {
            save_png(
                &out_dir.join(format!("{name}_fade_{frame:02}.png")),
                w,
                h,
                &pix,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    (settled, samples)
}

fn main() {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/opt/cursor/artifacts/gi-bench/gpu".to_owned()),
    );
    fs::create_dir_all(&out_dir).expect("out dir");
    let w = 640u32;
    let h = 360u32;
    println!("preset,frames,avg_ms,avg_fps,p50_ms,p99_ms,worst_ms,one_percent_low_fps");
    let (indoor_px, indoor_s) = run_preset("indoor", indoor_gi(), &out_dir, w, h);
    let (perf_px, perf_s) = run_preset("performance", performance_gi(), &out_dir, w, h);
    for (name, samples) in [("indoor", indoor_s), ("performance", perf_s)] {
        let mut sorted = samples.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let avg = mean(&samples);
        let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
        let p99 = percentile(&sorted, 0.99);
        let low = if p99 > 0.0 { 1000.0 / p99 } else { 0.0 };
        println!(
            "{},{},{:.3},{:.2},{:.3},{:.3},{:.3},{:.2}",
            name,
            samples.len(),
            avg,
            fps,
            percentile(&sorted, 0.50),
            p99,
            sorted.last().copied().unwrap_or(0.0),
            low
        );
    }
    println!(
        "psnr_performance_vs_indoor,{:.3}",
        psnr(&perf_px, &indoor_px)
    );
}
