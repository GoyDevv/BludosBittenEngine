use bbe_editor_ui::{
    BbeStudioUi, BottomTab, ColorTarget, NodeKind, SceneDocument, apply_studio_theme,
};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

struct Tex {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Tex {
    fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        if self.w == 0 || self.h == 0 {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let fx = (u * self.w as f32 - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (v * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let fetch = |x: usize, y: usize| -> [f32; 4] {
            let i = (y * self.w + x) * 4;
            [
                self.rgba[i] as f32 / 255.0,
                self.rgba[i + 1] as f32 / 255.0,
                self.rgba[i + 2] as f32 / 255.0,
                self.rgba[i + 3] as f32 / 255.0,
            ]
        };
        let c00 = fetch(x0, y0);
        let c10 = fetch(x1, y0);
        let c01 = fetch(x0, y1);
        let c11 = fetch(x1, y1);
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let top = c00[c] * (1.0 - tx) + c10[c] * tx;
            let bot = c01[c] * (1.0 - tx) + c11[c] * tx;
            out[c] = top * (1.0 - ty) + bot * ty;
        }
        out
    }
}

fn image_to_rgba(image: &egui::ImageData) -> (usize, usize, Vec<u8>) {
    match image {
        egui::ImageData::Color(c) => {
            let mut out = Vec::with_capacity(c.pixels.len() * 4);
            for p in &c.pixels {
                out.extend_from_slice(&p.to_array());
            }
            (c.size[0], c.size[1], out)
        }
        egui::ImageData::Font(f) => {
            let mut out = Vec::with_capacity(f.pixels.len() * 4);
            for p in f.srgba_pixels(None) {
                out.extend_from_slice(&p.to_array());
            }
            (f.size[0], f.size[1], out)
        }
    }
}

fn apply_textures(textures: &mut HashMap<egui::TextureId, Tex>, delta: &egui::TexturesDelta) {
    for (id, d) in &delta.set {
        let (w, h, rgba) = image_to_rgba(&d.image);
        if let Some([px, py]) = d.pos {
            if let Some(existing) = textures.get_mut(id) {
                for row in 0..h {
                    let dy = py + row;
                    if dy >= existing.h {
                        continue;
                    }
                    let src_start = row * w * 4;
                    let dst_start = (dy * existing.w + px) * 4;
                    let copy_w = w.min(existing.w.saturating_sub(px)) * 4;
                    existing.rgba[dst_start..dst_start + copy_w]
                        .copy_from_slice(&rgba[src_start..src_start + copy_w]);
                }
            }
        } else {
            textures.insert(*id, Tex { w, h, rgba });
        }
    }
}

fn draw_3d_backdrop(fb: &mut [u8], width: usize, height: usize, vp: Option<[f32; 4]>) {
    let Some([vx, vy, vw, vh]) = vp else {
        return;
    };
    let x0 = (vx.max(0.0) as usize).min(width);
    let y0 = (vy.max(0.0) as usize).min(height);
    let x1 = ((vx + vw).max(0.0) as usize).min(width);
    let y1 = ((vy + vh).max(0.0) as usize).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let rw = (x1 - x0).max(1) as f32;
    let rh = (y1 - y0).max(1) as f32;
    let horizon = y0 as f32 + rh * 0.20;
    let cx = x0 as f32 + rw * 0.50;

    for y in y0..y1 {
        let fy = y as f32;
        for x in x0..x1 {
            let fx = x as f32;
            let idx = (y * width + x) * 4;
            let dy = (fy - horizon).max(8.0);
            let depth = 170.0 / dy;
            let wx = (fx - cx) * depth * 0.014;
            let wz = depth;
            let tx = wx * 0.78 - wz * 0.62;
            let tz = wx * 0.62 + wz * 0.78;
            let check = ((tx.floor() as i32 + tz.floor() as i32) & 1) == 0;
            let fog = (-depth * 0.09).exp().clamp(0.0, 1.0);
            let base = if check { 112.0 } else { 98.0 };
            let gx = (tx - tx.round()).abs();
            let gz = (tz - tz.round()).abs();
            let line = if gx < 0.035 || gz < 0.035 { 14.0 } else { 0.0 };
            let v = (base + line) * fog + 96.0 * (1.0 - fog);
            fb[idx] = (v - 2.0).clamp(0.0, 255.0) as u8;
            fb[idx + 1] = v.clamp(0.0, 255.0) as u8;
            fb[idx + 2] = (v + 6.0).clamp(0.0, 255.0) as u8;
            fb[idx + 3] = 255;
        }
    }

    let bx = (x0 as f32 + rw * 0.46) as i32;
    let by = (y0 as f32 + rh * 0.52) as i32;
    let s = (rh * 0.14).clamp(28.0, 62.0) as i32;
    for dy in -s..=s {
        for dx in -s..=s {
            let px = bx + dx;
            let py = by + dy;
            if px < x0 as i32 || py < y0 as i32 || px >= x1 as i32 || py >= y1 as i32 {
                continue;
            }
            let idx = (py as usize * width + px as usize) * 4;
            if dy < -s / 3 {
                fb[idx] = 216;
                fb[idx + 1] = 220;
                fb[idx + 2] = 228;
            } else if dx < 0 {
                fb[idx] = 74;
                fb[idx + 1] = 80;
                fb[idx + 2] = 92;
            } else {
                fb[idx] = 128;
                fb[idx + 1] = 134;
                fb[idx + 2] = 148;
            }
        }
    }
}

fn edge(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

fn rasterize_egui(
    fb: &mut [u8],
    width: usize,
    height: usize,
    ppp: f32,
    primitives: &[egui::ClippedPrimitive],
    textures: &HashMap<egui::TextureId, Tex>,
) {
    for clipped in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        let Some(tex) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let cmin_x = (clipped.clip_rect.min.x * ppp).floor().clamp(0.0, width as f32) as usize;
        let cmin_y = (clipped.clip_rect.min.y * ppp).floor().clamp(0.0, height as f32) as usize;
        let cmax_x = (clipped.clip_rect.max.x * ppp).ceil().clamp(0.0, width as f32) as usize;
        let cmax_y = (clipped.clip_rect.max.y * ppp).ceil().clamp(0.0, height as f32) as usize;
        if cmax_x <= cmin_x || cmax_y <= cmin_y {
            continue;
        }
        for tri in mesh.indices.chunks_exact(3) {
            let v0 = mesh.vertices[tri[0] as usize];
            let v1 = mesh.vertices[tri[1] as usize];
            let v2 = mesh.vertices[tri[2] as usize];
            let x0 = v0.pos.x * ppp;
            let y0 = v0.pos.y * ppp;
            let x1 = v1.pos.x * ppp;
            let y1 = v1.pos.y * ppp;
            let x2 = v2.pos.x * ppp;
            let y2 = v2.pos.y * ppp;
            let area = edge(x0, y0, x1, y1, x2, y2);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = (x0.min(x1).min(x2).floor().max(cmin_x as f32)) as usize;
            let max_x = (x0.max(x1).max(x2).ceil().min(cmax_x as f32)) as usize;
            let min_y = (y0.min(y1).min(y2).floor().max(cmin_y as f32)) as usize;
            let max_y = (y0.max(y1).max(y2).ceil().min(cmax_y as f32)) as usize;
            if max_x <= min_x || max_y <= min_y {
                continue;
            }
            let inv_area = 1.0 / area;
            let c0 = v0.color.to_array();
            let c1 = v1.color.to_array();
            let c2 = v2.color.to_array();
            for py in min_y..max_y {
                let fy = py as f32 + 0.5;
                for px in min_x..max_x {
                    let fx = px as f32 + 0.5;
                    let w0 = edge(x1, y1, x2, y2, fx, fy) * inv_area;
                    let w1 = edge(x2, y2, x0, y0, fx, fy) * inv_area;
                    let w2 = edge(x0, y0, x1, y1, fx, fy) * inv_area;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let u = w0 * v0.uv.x + w1 * v1.uv.x + w2 * v2.uv.x;
                    let v = w0 * v0.uv.y + w1 * v1.uv.y + w2 * v2.uv.y;
                    let ts = tex.sample_bilinear(u, v);
                    let vr = (w0 * c0[0] as f32 + w1 * c1[0] as f32 + w2 * c2[0] as f32) / 255.0;
                    let vg = (w0 * c0[1] as f32 + w1 * c1[1] as f32 + w2 * c2[1] as f32) / 255.0;
                    let vb = (w0 * c0[2] as f32 + w1 * c1[2] as f32 + w2 * c2[2] as f32) / 255.0;
                    let va = (w0 * c0[3] as f32 + w1 * c1[3] as f32 + w2 * c2[3] as f32) / 255.0;
                    let sr = vr * ts[0];
                    let sg = vg * ts[1];
                    let sb = vb * ts[2];
                    let sa = va * ts[3];
                    let idx = (py * width + px) * 4;
                    let dr = fb[idx] as f32 / 255.0;
                    let dg = fb[idx + 1] as f32 / 255.0;
                    let db = fb[idx + 2] as f32 / 255.0;
                    let inv_a = 1.0 - sa;
                    fb[idx] = ((sr + dr * inv_a).clamp(0.0, 1.0) * 255.0) as u8;
                    fb[idx + 1] = ((sg + dg * inv_a).clamp(0.0, 1.0) * 255.0) as u8;
                    fb[idx + 2] = ((sb + db * inv_a).clamp(0.0, 1.0) * 255.0) as u8;
                    fb[idx + 3] = 255;
                }
            }
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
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

fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

fn write_png(path: &PathBuf, width: usize, height: usize, rgba: &[u8]) {
    let mut raw = Vec::with_capacity(height * (1 + width * 4));
    for y in 0..height {
        raw.push(0);
        let row_start = y * width * 4;
        raw.extend_from_slice(&rgba[row_start..row_start + width * 4]);
    }
    let mut zlib = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    zlib.push(0x78);
    zlib.push(0x01);
    let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, ch) in chunks.iter().enumerate() {
        let last = if i + 1 == chunks.len() { 1u8 } else { 0u8 };
        zlib.push(last);
        let len = ch.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(ch);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.push(8);
    ihdr.push(6);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    write_chunk(&mut png, b"IEND", &[]);

    let mut f = File::create(path).unwrap();
    f.write_all(&png).unwrap();
}

fn render_shot(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, Tex>,
    studio: &mut BbeStudioUi,
    width: usize,
    height: usize,
    ppp: f32,
    out_path: PathBuf,
) {
    let mut full_output = None;
    let mut frame_out = None;
    for _ in 0..3 {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width as f32 / ppp, height as f32 / ppp),
            )),
            max_texture_side: Some(2048),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        let mut fo = None;
        let out = ctx.run(raw, |c| {
            fo = Some(studio.update_frame(
                c,
                [width as u32, height as u32],
                ppp,
                60.0,
                "Vulkan HDR",
                0.65,
                -0.35,
            ));
        });
        apply_textures(textures, &out.textures_delta);
        full_output = Some(out);
        frame_out = fo;
    }
    let out = full_output.unwrap();
    let fo = frame_out.unwrap();
    let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
    let mut fb = vec![0u8; width * height * 4];
    for px in fb.chunks_exact_mut(4) {
        px.copy_from_slice(&[9, 10, 13, 255]);
    }
    draw_3d_backdrop(&mut fb, width, height, fo.viewport_rect_px);
    rasterize_egui(&mut fb, width, height, ppp, &primitives, textures);
    write_png(&out_path, width, height, &fb);
    println!("Wrote {} ({}x{})", out_path.display(), width, height);
}

fn main() {
    let out_dir = PathBuf::from("/working_dir/c_faf722887b3feb68/artifacts/file_generation/ttl=63d/output");
    fs::create_dir_all(&out_dir).unwrap();
    let tmp_root = PathBuf::from("/tmp/bbe_preview_storage");
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).unwrap();

    let ctx = egui::Context::default();
    apply_studio_theme(&ctx);
    let mut textures: HashMap<egui::TextureId, Tex> = HashMap::new();

    let mut studio = BbeStudioUi::new(tmp_root);
    let _ = studio.storage.create_project("CyberArena", "empty_3d");
    let _ = studio.storage.create_project("ShadowCitadel", "3d_action");
    let _ = studio.storage.create_project("PixelRunner2D", "2d_platformer");
    let _ = studio.storage.create_project("MechLab", "3d_physics");
    let _ = studio.storage.create_project("MyGame676767", "empty_3d");
    let _ = studio.storage.create_project("MyGame7474", "empty_3d");
    let _ = studio.storage.create_project("BackyardDemo", "empty_3d");
    studio.refresh_projects_cache();
    studio.project_menu_open = None;

    render_shot(
        &ctx,
        &mut textures,
        &mut studio,
        2000,
        1080,
        2.0,
        out_dir.join("bbe_final_hub.png"),
    );

    studio.project_grid_view = false;
    render_shot(
        &ctx,
        &mut textures,
        &mut studio,
        2000,
        1080,
        2.0,
        out_dir.join("bbe_final_hub_list.png"),
    );
    studio.project_grid_view = true;

    studio.open_project("CyberArena");
    studio.scene = SceneDocument::default_3d();
    let hero_id = studio
        .scene
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Cube)
        .map(|n| n.id)
        .unwrap_or(1);
    studio.selected_node_id = Some(hero_id);
    studio.refresh_syntax_check();

    render_shot(
        &ctx,
        &mut textures,
        &mut studio,
        1600,
        720,
        2.0,
        out_dir.join("bbe_final_studio.png"),
    );

    studio.open_color_picker(
        "Albedo Color",
        ColorTarget::NodeBaseColor(hero_id),
        [0.24, 0.52, 0.94],
    );
    render_shot(
        &ctx,
        &mut textures,
        &mut studio,
        1600,
        720,
        2.0,
        out_dir.join("bbe_final_colorpicker.png"),
    );
    studio.color_picker = None;

    studio.bottom_expanded = true;
    studio.bottom_tab = BottomTab::Script;
    render_shot(
        &ctx,
        &mut textures,
        &mut studio,
        1600,
        720,
        2.0,
        out_dir.join("bbe_final_script.png"),
    );
}
