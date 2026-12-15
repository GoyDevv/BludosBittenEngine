use bbe_renderer::VulkanPbrOffscreenRenderer;
use std::env;
use std::fs::File;
use std::io::Write;
use std::time::Instant;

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

fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    let stride = width as usize * 4;
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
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
    ihdr.push(6);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

fn main() {
    let out_path = env::args()
        .nth(1)
        .unwrap_or_else(|| "bbe_pbr_render.png".to_string());
    let width = 1280u32;
    let height = 720u32;

    let renderer = VulkanPbrOffscreenRenderer::new().expect("init VulkanPbrOffscreenRenderer");

    let cold_t0 = Instant::now();
    let rgba = renderer
        .render_showcase(width, height)
        .expect("render showcase");
    let cold_ms = cold_t0.elapsed().as_secs_f64() * 1000.0;

    let png = encode_png_rgba(width, height, &rgba);
    let mut file = File::create(&out_path).expect("create output PNG");
    file.write_all(&png).expect("write PNG");
    println!(
        "Cold-start {}x{} PBR frame on Vulkan device '{}': {:.2} ms -> {}",
        width,
        height,
        renderer.device_name(),
        cold_ms,
        out_path
    );

    let (_, steady) = renderer
        .benchmark_showcase_steady_state(width, height, 1, 5)
        .expect("benchmark showcase steady state");
    let frames_fmt: Vec<String> = steady
        .frame_ms
        .iter()
        .map(|ms| format!("{:.2}", ms))
        .collect();
    let steady_fps = if steady.avg_ms > 0.0 {
        1000.0 / steady.avg_ms
    } else {
        0.0
    };
    println!(
        "Steady-state {}x{} on '{}' (1 warmup + 5 reused-pipeline frames): setup={:.2} ms, warmup={:.2} ms, frames=[{}] ms, avg={:.2} ms ({:.2} FPS), min={:.2} ms, max={:.2} ms",
        width,
        height,
        renderer.device_name(),
        steady.setup_ms,
        steady.warmup_ms,
        frames_fmt.join(", "),
        steady.avg_ms,
        steady_fps,
        steady.min_ms,
        steady.max_ms
    );
}
