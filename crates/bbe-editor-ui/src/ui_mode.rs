use crate::icons;
use crate::model::NodeKind;
use crate::studio::{BbeStudioUi, StudioAction};
use crate::theme::Palette;
use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UiGizmoMode {
    Select,
    Move,
    Resize,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DeviceOrientation {
    Portrait,
    Landscape,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CutoutKind {
    None,
    DynamicIsland,
    PunchHoleCenter,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DeviceFrameKind {
    Iphone15Pro,
    Pixel9,
}

pub struct DevicePreset {
    pub label: &'static str,
    pub aspect_label: &'static str,
    pub portrait_size: [f32; 2],
    pub safe_insets_portrait: [f32; 4],
    pub cutout: CutoutKind,
    pub has_home_indicator: bool,
    pub frame: Option<(DeviceFrameKind, [f32; 4])>,
    pub default_landscape: bool,
}

pub const DEVICE_PRESETS: &[DevicePreset] = &[
    DevicePreset {
        label: "iPhone 15 / 16 Pro",
        aspect_label: "19.5:9",
        portrait_size: [393.0, 852.0],
        safe_insets_portrait: [59.0, 0.0, 34.0, 0.0],
        cutout: CutoutKind::DynamicIsland,
        has_home_indicator: true,
        frame: Some((DeviceFrameKind::Iphone15Pro, [0.0437, 0.0198, 0.9563, 0.9797])),
        default_landscape: true,
    },
    DevicePreset {
        label: "Pixel 9",
        aspect_label: "20:9",
        portrait_size: [412.0, 924.0],
        safe_insets_portrait: [44.0, 0.0, 24.0, 0.0],
        cutout: CutoutKind::PunchHoleCenter,
        has_home_indicator: true,
        frame: Some((DeviceFrameKind::Pixel9, [0.0469, 0.0222, 0.9458, 0.9773])),
        default_landscape: true,
    },
    DevicePreset {
        label: "Galaxy S24 Ultra",
        aspect_label: "19.5:9",
        portrait_size: [412.0, 892.0],
        safe_insets_portrait: [40.0, 0.0, 24.0, 0.0],
        cutout: CutoutKind::PunchHoleCenter,
        has_home_indicator: true,
        frame: Some((DeviceFrameKind::Pixel9, [0.0469, 0.0222, 0.9458, 0.9773])),
        default_landscape: true,
    },
    DevicePreset {
        label: "Generic 16:9",
        aspect_label: "16:9",
        portrait_size: [720.0, 1280.0],
        safe_insets_portrait: [0.0, 0.0, 0.0, 0.0],
        cutout: CutoutKind::None,
        has_home_indicator: false,
        frame: None,
        default_landscape: true,
    },
    DevicePreset {
        label: "iPad Air (4:3)",
        aspect_label: "4:3",
        portrait_size: [820.0, 1180.0],
        safe_insets_portrait: [24.0, 0.0, 20.0, 0.0],
        cutout: CutoutKind::None,
        has_home_indicator: true,
        frame: None,
        default_landscape: true,
    },
    DevicePreset {
        label: "Ultrawide 21:9",
        aspect_label: "21:9",
        portrait_size: [1080.0, 2520.0],
        safe_insets_portrait: [36.0, 0.0, 20.0, 0.0],
        cutout: CutoutKind::PunchHoleCenter,
        has_home_indicator: true,
        frame: None,
        default_landscape: true,
    },
];

static IPHONE_15_PRO_PNG: &[u8] = include_bytes!("../assets/device_frames/iphone_15_pro.png");
static PIXEL_9_PNG: &[u8] = include_bytes!("../assets/device_frames/pixel_9.png");

fn load_device_frame_texture(
    ctx: &egui::Context,
    kind: DeviceFrameKind,
) -> Option<egui::TextureHandle> {
    let key = match kind {
        DeviceFrameKind::Iphone15Pro => "bbe_device_frame_iphone15pro",
        DeviceFrameKind::Pixel9 => "bbe_device_frame_pixel9",
    };
    let id = Id::new(key);
    if let Some(existing) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(existing);
    }
    let bytes = match kind {
        DeviceFrameKind::Iphone15Pro => IPHONE_15_PRO_PNG,
        DeviceFrameKind::Pixel9 => PIXEL_9_PNG,
    };
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    let tex = ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Registers an in-memory RGBA8 texture under `path` for `UiImageView` / `UiImageButton`.
pub fn register_ui_image_rgba(
    ctx: &egui::Context,
    path: &str,
    width: usize,
    height: usize,
    rgba: &[u8],
) -> Option<egui::TextureHandle> {
    if width == 0 || height == 0 || rgba.len() != width.saturating_mul(height).saturating_mul(4) {
        return None;
    }
    let id = Id::new(("bbe_ui_image_tex", path));
    let color_img = egui::ColorImage::from_rgba_unmultiplied([width, height], rgba);
    let tex = ctx.load_texture(
        format!("bbe_ui_img:{path}"),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp::<Option<egui::TextureHandle>>(id, Some(tex.clone())));
    Some(tex)
}

fn resolve_ui_image_path(path: &str, project_root: Option<&std::path::Path>) -> std::path::PathBuf {
    let trimmed = path.trim();
    let raw = std::path::Path::new(trimmed);
    if raw.is_absolute() || raw.exists() {
        raw.to_path_buf()
    } else if let Some(root) = project_root {
        let cand = root.join(trimmed);
        if cand.exists() {
            cand
        } else {
            let assets_cand = root.join("assets").join(trimmed);
            if assets_cand.exists() {
                assets_cand
            } else {
                cand
            }
        }
    } else {
        raw.to_path_buf()
    }
}

/// Clears any cached UI texture entry for `path` so it will reload on next paint.
pub fn invalidate_ui_image_cache(ctx: &egui::Context, path: &str) {
    let proj_root = ctx
        .data(|d| d.get_temp::<Option<std::path::PathBuf>>(Id::new("bbe_active_project_root")))
        .flatten();
    invalidate_ui_image_cache_in_project(ctx, path, proj_root.as_deref());
}

pub fn invalidate_ui_image_cache_in_project(
    ctx: &egui::Context,
    path: &str,
    project_root: Option<&std::path::Path>,
) {
    let trimmed = path.trim();
    let raw_id = Id::new(("bbe_ui_image_tex", trimmed));
    let resolved_key = resolve_ui_image_path(trimmed, project_root)
        .to_string_lossy()
        .to_string();
    let res_id = Id::new(("bbe_ui_image_tex", resolved_key.as_str()));
    ctx.data_mut(|d| {
        d.remove::<Option<egui::TextureHandle>>(raw_id);
        d.remove::<Option<egui::TextureHandle>>(res_id);
    });
}

pub fn load_ui_image_texture(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    load_ui_image_texture_in_project(ctx, path, None)
}

pub fn load_ui_image_texture_in_project(
    ctx: &egui::Context,
    path: &str,
    project_root: Option<&std::path::Path>,
) -> Option<egui::TextureHandle> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let resolved = resolve_ui_image_path(trimmed, project_root);
    let cache_key = resolved.to_string_lossy().to_string();
    let id = Id::new(("bbe_ui_image_tex", cache_key.as_str()));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let loaded = std::fs::read(&resolved)
        .ok()
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
        .map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture(
                format!("bbe_ui_img:{cache_key}"),
                color_img,
                egui::TextureOptions::LINEAR,
            )
        });
    ctx.data_mut(|d| d.insert_temp::<Option<egui::TextureHandle>>(id, loaded.clone()));
    loaded
}

fn rgba_to_color32(rgba: [f32; 4], opacity: f32) -> Color32 {
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (rgba[3].clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn compute_device_rects(
    outer: Rect,
    preset: &DevicePreset,
    orientation: DeviceOrientation,
    fit: bool,
    zoom: f32,
    show_frame: bool,
) -> (Rect, Rect, f32) {
    let (dev_w, dev_h) = match orientation {
        DeviceOrientation::Portrait => (preset.portrait_size[0], preset.portrait_size[1]),
        DeviceOrientation::Landscape => (preset.portrait_size[1], preset.portrait_size[0]),
    };
    let pad = if show_frame { 22.0 } else { 16.0 };
    let avail_w = (outer.width() - pad * 2.0).max(120.0);
    let avail_h = (outer.height() - pad * 2.0).max(80.0);
    let target_aspect = dev_w / dev_h.max(1.0);
    let (mut cw, mut ch) = if avail_w / avail_h > target_aspect {
        (avail_h * target_aspect, avail_h)
    } else {
        (avail_w, avail_w / target_aspect)
    };
    if !fit {
        let z = zoom.clamp(0.4, 2.0);
        cw = (cw * z).min(avail_w * 1.45);
        ch = (ch * z).min(avail_h * 1.45);
    }
    let screen_rect = Rect::from_center_size(outer.center(), vec2(cw, ch));
    let scale = (cw / dev_w).min(ch / dev_h);
    let frame_rect = if show_frame {
        if let Some((_, uv)) = preset.frame {
            let (u0, v0, u1, v1) = match orientation {
                DeviceOrientation::Portrait => (uv[0], uv[1], uv[2], uv[3]),
                DeviceOrientation::Landscape => (uv[1], 1.0 - uv[2], uv[3], 1.0 - uv[0]),
            };
            let uw = (u1 - u0).max(0.5);
            let vh = (v1 - v0).max(0.5);
            let fw = cw / uw;
            let fh = ch / vh;
            let left = screen_rect.left() - u0 * fw;
            let top = screen_rect.top() - v0 * fh;
            Rect::from_min_size(pos2(left, top), vec2(fw, fh))
        } else {
            screen_rect.expand(10.0)
        }
    } else {
        screen_rect
    };
    (frame_rect, screen_rect, scale)
}

fn paint_device_overlays(
    painter: &egui::Painter,
    screen_rect: Rect,
    preset: &DevicePreset,
    orientation: DeviceOrientation,
    scale: f32,
    show_safe_area: bool,
    has_png_frame: bool,
) {
    let insets = preset.safe_insets_portrait;
    let (top_i, right_i, bottom_i, left_i) = match orientation {
        DeviceOrientation::Portrait => (
            insets[0] * scale,
            insets[1] * scale,
            insets[2] * scale,
            insets[3] * scale,
        ),
        DeviceOrientation::Landscape => (
            insets[1] * scale,
            insets[2] * scale,
            insets[3] * scale,
            insets[0] * scale,
        ),
    };
    if show_safe_area && (top_i > 1.0 || right_i > 1.0 || bottom_i > 1.0 || left_i > 1.0) {
        let band_col = Color32::from_rgba_unmultiplied(0xE8, 0x5D, 0x4A, 28);
        let line_col = Color32::from_rgba_unmultiplied(0xE8, 0x5D, 0x4A, 140);
        if top_i > 1.0 {
            painter.rect_filled(
                Rect::from_min_max(screen_rect.min, pos2(screen_rect.right(), screen_rect.top() + top_i)),
                CornerRadius::ZERO,
                band_col,
            );
        }
        if bottom_i > 1.0 {
            painter.rect_filled(
                Rect::from_min_max(pos2(screen_rect.left(), screen_rect.bottom() - bottom_i), screen_rect.max),
                CornerRadius::ZERO,
                band_col,
            );
        }
        if left_i > 1.0 {
            painter.rect_filled(
                Rect::from_min_max(screen_rect.min, pos2(screen_rect.left() + left_i, screen_rect.bottom())),
                CornerRadius::ZERO,
                band_col,
            );
        }
        if right_i > 1.0 {
            painter.rect_filled(
                Rect::from_min_max(pos2(screen_rect.right() - right_i, screen_rect.top()), screen_rect.max),
                CornerRadius::ZERO,
                band_col,
            );
        }
        let safe_rect = Rect::from_min_max(
            pos2(screen_rect.left() + left_i, screen_rect.top() + top_i),
            pos2(screen_rect.right() - right_i, screen_rect.bottom() - bottom_i),
        );
        if safe_rect.width() > 4.0 && safe_rect.height() > 4.0 {
            painter.rect_stroke(
                safe_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, line_col),
                StrokeKind::Inside,
            );
        }
    }
    if !has_png_frame {
        let cutout_col = Color32::from_rgb(0x09, 0x0A, 0x0D);
        match preset.cutout {
            CutoutKind::DynamicIsland => {
                let (w, h, center) = match orientation {
                    DeviceOrientation::Portrait => (
                        (118.0 * scale).max(24.0),
                        (32.0 * scale).max(8.0),
                        pos2(screen_rect.center().x, screen_rect.top() + (26.0 * scale).max(10.0)),
                    ),
                    DeviceOrientation::Landscape => (
                        (32.0 * scale).max(8.0),
                        (118.0 * scale).max(24.0),
                        pos2(screen_rect.left() + (26.0 * scale).max(10.0), screen_rect.center().y),
                    ),
                };
                painter.rect_filled(
                    Rect::from_center_size(center, vec2(w, h)),
                    CornerRadius::same((w.min(h) * 0.5).round() as u8),
                    cutout_col,
                );
            }
            CutoutKind::PunchHoleCenter => {
                let r = (9.0 * scale).clamp(3.0, 9.0);
                let center = match orientation {
                    DeviceOrientation::Portrait => {
                        pos2(screen_rect.center().x, screen_rect.top() + (22.0 * scale).max(8.0))
                    }
                    DeviceOrientation::Landscape => {
                        pos2(screen_rect.left() + (22.0 * scale).max(8.0), screen_rect.center().y)
                    }
                };
                painter.circle_filled(center, r, cutout_col);
            }
            CutoutKind::None => {}
        }
    }
    if preset.has_home_indicator && show_safe_area {
        let bar_w = (screen_rect.width() * 0.34).clamp(40.0, 140.0);
        let bar_h = (4.5 * scale).clamp(2.5, 5.0);
        let center = pos2(screen_rect.center().x, screen_rect.bottom() - (8.0 * scale).max(5.0));
        painter.rect_filled(
            Rect::from_center_size(center, vec2(bar_w, bar_h)),
            CornerRadius::same(3),
            Color32::from_rgba_unmultiplied(255, 255, 255, 110),
        );
    }
}

fn paint_device_frame(
    ctx: &egui::Context,
    painter: &egui::Painter,
    frame_rect: Rect,
    preset: &DevicePreset,
    orientation: DeviceOrientation,
) -> bool {
    if let Some((kind, _)) = preset.frame {
        if let Some(tex) = load_device_frame_texture(ctx, kind) {
            let mut mesh = egui::Mesh::with_texture(tex.id());
            let (uv_tl, uv_tr, uv_br, uv_bl) = match orientation {
                DeviceOrientation::Portrait => (
                    pos2(0.0, 0.0),
                    pos2(1.0, 0.0),
                    pos2(1.0, 1.0),
                    pos2(0.0, 1.0),
                ),
                DeviceOrientation::Landscape => (
                    pos2(0.0, 1.0),
                    pos2(0.0, 0.0),
                    pos2(1.0, 0.0),
                    pos2(1.0, 1.0),
                ),
            };
            mesh.vertices.push(egui::epaint::Vertex {
                pos: frame_rect.left_top(),
                uv: uv_tl,
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: frame_rect.right_top(),
                uv: uv_tr,
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: frame_rect.right_bottom(),
                uv: uv_br,
                color: Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: frame_rect.left_bottom(),
                uv: uv_bl,
                color: Color32::WHITE,
            });
            mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(mesh));
            return true;
        }
    }
    painter.rect_stroke(
        frame_rect,
        CornerRadius::same(16),
        Stroke::new(3.0_f32, Color32::from_rgb(0x3A, 0x3E, 0x47)),
        StrokeKind::Inside,
    );
    false
}

fn ui_uniform_scale(canvas: Rect) -> f32 {
    (canvas.width() / 1280.0)
        .min(canvas.height() / 720.0)
        .clamp(0.25, 2.0)
}

fn ui_node_rect_in_parent(
    parent_rect: Rect,
    scale: f32,
    props: &crate::model::UiElementProps,
) -> (Rect, Pos2) {
    let ax = parent_rect.left() + props.anchor_x.clamp(0.0, 1.0) * parent_rect.width();
    let ay = parent_rect.top() + props.anchor_y.clamp(0.0, 1.0) * parent_rect.height();
    let w = props.width.clamp(16.0, 2560.0) * scale;
    let h = props.height.clamp(16.0, 2560.0) * scale;
    let px = props.pivot_x.clamp(0.0, 1.0);
    let py = props.pivot_y.clamp(0.0, 1.0);
    let left = ax + props.pos_x * scale - px * w;
    let top = ay + props.pos_y * scale - py * h;
    (Rect::from_min_size(pos2(left, top), vec2(w, h)), pos2(ax, ay))
}

struct ResolvedUiNode {
    id: u32,
    kind: NodeKind,
    props: crate::model::UiElementProps,
    rect: Rect,
    anchor_pos: Pos2,
    clip_rect: Rect,
}

fn resolve_ui_tree_rects(studio: &BbeStudioUi, root_canvas: Rect) -> (Vec<ResolvedUiNode>, f32) {
    let scale = ui_uniform_scale(root_canvas);
    let mut node_rects: std::collections::HashMap<u32, (Rect, Rect)> = std::collections::HashMap::new();
    let mut out = Vec::new();
    let visible_ui: Vec<&crate::model::SceneNode> = studio
        .scene
        .nodes
        .iter()
        .filter(|n| n.kind.is_ui_element() && studio.scene.is_effectively_visible(n.id))
        .collect();

    fn compute_for(
        node_id: u32,
        studio: &BbeStudioUi,
        root_canvas: Rect,
        scale: f32,
        cache: &mut std::collections::HashMap<u32, (Rect, Rect)>,
        depth: usize,
    ) -> (Rect, Pos2, Rect) {
        if depth > 16 {
            return (root_canvas, root_canvas.center(), root_canvas);
        }
        let Some(node) = studio.scene.node_by_id(node_id) else {
            return (root_canvas, root_canvas.center(), root_canvas);
        };
        let (parent_rect, parent_clip) = if let Some(pid) = node.parent_id {
            if let Some(pnode) = studio.scene.node_by_id(pid) {
                if pnode.kind.is_ui_element() {
                    if let Some(&cached) = cache.get(&pid) {
                        cached
                    } else {
                        let (pr, _, pc) = compute_for(pid, studio, root_canvas, scale, cache, depth + 1);
                        let next_clip = if pnode.ui.clip_children { pc.intersect(pr) } else { pc };
                        cache.insert(pid, (pr, next_clip));
                        (pr, next_clip)
                    }
                } else {
                    (root_canvas, root_canvas)
                }
            } else {
                (root_canvas, root_canvas)
            }
        } else {
            (root_canvas, root_canvas)
        };
        let (r, anchor_pos) = ui_node_rect_in_parent(parent_rect, scale, &node.ui);
        let child_clip = if node.ui.clip_children {
            parent_clip.intersect(r)
        } else {
            parent_clip
        };
        cache.insert(node_id, (r, child_clip));
        (r, anchor_pos, parent_clip)
    }

    for n in visible_ui {
        let (r, anchor_pos, clip_rect) = compute_for(n.id, studio, root_canvas, scale, &mut node_rects, 0);
        out.push(ResolvedUiNode {
            id: n.id,
            kind: n.kind,
            props: n.ui.clone(),
            rect: r,
            anchor_pos,
            clip_rect,
        });
    }
    out.sort_by_key(|item| item.props.z_index);
    (out, scale)
}

pub fn eval_ui_animation(
    anim: &crate::model::UiAnimationProps,
    t: f32,
    base: Rect,
    scale_factor: f32,
) -> (Rect, f32) {
    use crate::model::UiAnimKind;
    if anim.kind == UiAnimKind::None {
        return (base, 1.0);
    }
    let delay = anim.delay.max(0.0);
    let dur = anim.duration.max(0.05);
    let elapsed = (t - delay).max(0.0);
    let raw_u = if t < delay {
        0.0
    } else if anim.looping {
        (elapsed % dur) / dur
    } else {
        (elapsed / dur).min(1.0)
    };
    let u = match anim.ease {
        0 => raw_u,
        1 => raw_u * raw_u,
        2 => 1.0 - (1.0 - raw_u) * (1.0 - raw_u),
        3 => raw_u * raw_u * (3.0 - 2.0 * raw_u),
        4 => {
            let c1 = 1.70158_f32;
            let c3 = c1 + 1.0;
            let x = raw_u - 1.0;
            (1.0 + c3 * x * x * x + c1 * x * x).clamp(0.0, 1.25)
        }
        _ => raw_u,
    };
    let k = anim.intensity.clamp(0.05, 5.0);
    let s = scale_factor.max(0.1);
    let scale_rect = |r: Rect, fac: f32| -> Rect {
        let f = fac.max(0.05);
        Rect::from_center_size(r.center(), r.size() * f)
    };
    match anim.kind {
        UiAnimKind::None => (base, 1.0),
        UiAnimKind::FadeIn => (base, u.clamp(0.0, 1.0)),
        UiAnimKind::FadeOut => (base, (1.0 - u).clamp(0.0, 1.0)),
        UiAnimKind::Pulse => {
            let fac = 1.0 + 0.08 * k * (raw_u * std::f32::consts::TAU).sin();
            (scale_rect(base, fac), 1.0)
        }
        UiAnimKind::SlideInLeft => {
            let dx = -(1.0 - u) * 140.0 * k * s;
            (base.translate(vec2(dx, 0.0)), u.clamp(0.0, 1.0).sqrt())
        }
        UiAnimKind::SlideInRight => {
            let dx = (1.0 - u) * 140.0 * k * s;
            (base.translate(vec2(dx, 0.0)), u.clamp(0.0, 1.0).sqrt())
        }
        UiAnimKind::SlideInTop => {
            let dy = -(1.0 - u) * 100.0 * k * s;
            (base.translate(vec2(0.0, dy)), u.clamp(0.0, 1.0).sqrt())
        }
        UiAnimKind::SlideInBottom => {
            let dy = (1.0 - u) * 100.0 * k * s;
            (base.translate(vec2(0.0, dy)), u.clamp(0.0, 1.0).sqrt())
        }
        UiAnimKind::Bounce => {
            let dy = -(raw_u * std::f32::consts::PI).sin().abs() * 22.0 * k * s;
            (base.translate(vec2(0.0, dy)), 1.0)
        }
        UiAnimKind::Shake => {
            let damp = if anim.looping { 1.0 } else { 1.0 - raw_u * 0.5 };
            let dx = (raw_u * std::f32::consts::TAU * 4.0).sin() * damp * 10.0 * k * s;
            (base.translate(vec2(dx, 0.0)), 1.0)
        }
        UiAnimKind::ScalePop => {
            let fac = 0.35 + 0.65 * u;
            (scale_rect(base, fac), (raw_u * 2.5).clamp(0.0, 1.0))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_ui_element_ex(
    painter: &egui::Painter,
    node_kind: NodeKind,
    rect: Rect,
    ui_props: &crate::model::UiElementProps,
    knob_offset: [f32; 2],
    pressed: bool,
    hovered: bool,
    anim_alpha: f32,
    scale_factor: f32,
) {
    let op = (ui_props.opacity * anim_alpha).clamp(0.0, 1.0);
    let mut bg = rgba_to_color32(ui_props.bg_color, op);
    if pressed {
        bg = Color32::from_rgba_unmultiplied(
            bg.r().saturating_sub(28),
            bg.g().saturating_sub(28),
            bg.b().saturating_sub(28),
            bg.a(),
        );
    }
    let stroke_col = rgba_to_color32(ui_props.stroke_color, op);
    let stroke_w = (ui_props.stroke_width.max(0.0) * scale_factor).clamp(0.0, 12.0);
    let cr = ((ui_props.corner_radius.max(0.0) * scale_factor).round() as u8).min(64);
    let stroke = if stroke_w > 0.05 {
        Stroke::new(stroke_w, stroke_col)
    } else {
        Stroke::NONE
    };

    match node_kind {
        NodeKind::UiJoyStick => {
            let center = rect.center();
            let outer_r = (rect.width().min(rect.height()) * 0.5).max(16.0);
            let knob_ratio = (ui_props.joystick_knob_radius / ui_props.joystick_outer_radius.max(1.0))
                .clamp(0.2, 0.7);
            let knob_r = (outer_r * knob_ratio).max(8.0);
            let ring_fill = Color32::from_rgba_unmultiplied(
                bg.r(),
                bg.g(),
                bg.b(),
                ((f32::from(bg.a()) * 0.28).round() as u8).max(24),
            );
            painter.circle_filled(center, outer_r, ring_fill);
            painter.circle_stroke(
                center,
                outer_r,
                Stroke::new((stroke_w.max(1.8)).min(6.0), bg),
            );
            let max_travel = (outer_r - knob_r * 0.65).max(4.0);
            let knob_center = pos2(
                center.x + knob_offset[0].clamp(-1.0, 1.0) * max_travel,
                center.y + knob_offset[1].clamp(-1.0, 1.0) * max_travel,
            );
            let knob_col = rgba_to_color32(ui_props.joystick_knob_color, op);
            painter.circle_filled(knob_center, knob_r, knob_col);
            painter.circle_stroke(
                knob_center,
                knob_r,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 70)),
            );
        }
        NodeKind::UiFrame => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
        }
        NodeKind::UiTextView | NodeKind::UiTextButton => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
            let text_col = rgba_to_color32(ui_props.text_color, op);
            let fsize = (ui_props.font_size.max(8.0) * scale_factor).clamp(8.0, 64.0);
            let align = match ui_props.text_align {
                0 => Align2::LEFT_CENTER,
                2 => Align2::RIGHT_CENTER,
                _ => Align2::CENTER_CENTER,
            };
            let pad_x = ui_props.padding[3].max(6.0) * scale_factor;
            let text_pos = match ui_props.text_align {
                0 => pos2(rect.left() + pad_x, rect.center().y),
                2 => pos2(rect.right() - pad_x, rect.center().y),
                _ => rect.center(),
            };
            painter.text(
                text_pos,
                align,
                &ui_props.text,
                FontId::proportional(fsize),
                text_col,
            );
        }
        NodeKind::UiImageView | NodeKind::UiImageButton => {
            let tint_rgba = if node_kind == NodeKind::UiImageButton && pressed {
                ui_props.pressed_tint
            } else if node_kind == NodeKind::UiImageButton && hovered {
                ui_props.hover_tint
            } else {
                ui_props.image_tint
            };
            let tint = rgba_to_color32(tint_rgba, op);
            let proj_root = painter
                .ctx()
                .data(|d| d.get_temp::<Option<std::path::PathBuf>>(Id::new("bbe_active_project_root")))
                .flatten();
            let tex = ui_props
                .image_path
                .as_deref()
                .and_then(|path| load_ui_image_texture_in_project(painter.ctx(), path, proj_root.as_deref()));
            if let Some(tex) = tex {
                if bg.a() > 0 {
                    painter.rect_filled(rect, CornerRadius::same(cr), bg);
                }
                let [tw, th] = tex.size();
                let img_aspect = (tw.max(1) as f32) / (th.max(1) as f32);
                let box_aspect = rect.width().max(1.0) / rect.height().max(1.0);
                let (draw_rect, uv) = match ui_props.image_fit {
                    1 => {
                        // Contain
                        let sz = if box_aspect > img_aspect {
                            vec2(rect.height() * img_aspect, rect.height())
                        } else {
                            vec2(rect.width(), rect.width() / img_aspect)
                        };
                        (
                            Rect::from_center_size(rect.center(), sz),
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        )
                    }
                    2 => {
                        // Cover
                        let uv = if box_aspect > img_aspect {
                            let v_span = (img_aspect / box_aspect).clamp(0.05, 1.0);
                            let v_pad = (1.0 - v_span) * 0.5;
                            Rect::from_min_max(pos2(0.0, v_pad), pos2(1.0, 1.0 - v_pad))
                        } else {
                            let u_span = (box_aspect / img_aspect).clamp(0.05, 1.0);
                            let u_pad = (1.0 - u_span) * 0.5;
                            Rect::from_min_max(pos2(u_pad, 0.0), pos2(1.0 - u_pad, 1.0))
                        };
                        (rect, uv)
                    }
                    _ => (rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))),
                };
                painter.image(tex.id(), draw_rect, uv, tint);
                if node_kind == NodeKind::UiImageButton && !ui_props.text.trim().is_empty() {
                    let text_col = rgba_to_color32(ui_props.text_color, op);
                    let fsize = (ui_props.font_size.max(8.0) * scale_factor).clamp(8.0, 48.0);
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        &ui_props.text,
                        FontId::proportional(fsize),
                        text_col,
                    );
                }
                if stroke_w > 0.05 {
                    painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
                }
            } else {
                let fill = if bg.a() > 0 { bg } else { tint };
                painter.rect_filled(rect, CornerRadius::same(cr), fill);
                if stroke_w > 0.05 {
                    painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
                }
                let label = ui_props
                    .image_path
                    .as_deref()
                    .and_then(|p| p.rsplit('/').next())
                    .unwrap_or(if node_kind == NodeKind::UiImageButton {
                        "ImageButton"
                    } else {
                        "ImageView"
                    });
                let text_col = rgba_to_color32(ui_props.text_color, op);
                let fsize = (12.0 * scale_factor).clamp(8.0, 22.0);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{} {label}", icons::IMAGE),
                    FontId::proportional(fsize),
                    text_col,
                );
            }
        }
        NodeKind::UiProgressBar => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            let frac = ui_props.progress.clamp(0.0, 1.0);
            if frac > 0.001 {
                let fill_rect = Rect::from_min_size(
                    rect.min,
                    vec2((rect.width() * frac).max(2.0), rect.height()),
                );
                let fill_col = rgba_to_color32(ui_props.fill_color, op);
                painter.rect_filled(fill_rect, CornerRadius::same(cr), fill_col);
            }
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
            if ui_props.show_value_text {
                let text_col = rgba_to_color32(ui_props.text_color, op);
                let fsize = (ui_props.font_size.max(8.0) * scale_factor).clamp(8.0, 42.0);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{:.0}%", frac * 100.0),
                    FontId::proportional(fsize),
                    text_col,
                );
            }
        }
        NodeKind::UiSlider => {
            let span = (ui_props.max_value - ui_props.min_value).max(1e-4);
            let frac = ((ui_props.progress - ui_props.min_value) / span).clamp(0.0, 1.0);
            let track_h = (rect.height() * 0.28).clamp(4.0, 14.0);
            let thumb_r = (rect.height() * 0.42).clamp(6.0, 20.0);
            let track_left = rect.left() + thumb_r;
            let track_right = (rect.right() - thumb_r).max(track_left + 4.0);
            let track_rect = Rect::from_min_max(
                pos2(track_left, rect.center().y - track_h * 0.5),
                pos2(track_right, rect.center().y + track_h * 0.5),
            );
            let track_cr = (track_h * 0.5).round() as u8;
            painter.rect_filled(track_rect, CornerRadius::same(track_cr), bg);
            let fill_x = track_left + (track_right - track_left) * frac;
            let fill_rect = Rect::from_min_max(track_rect.min, pos2(fill_x, track_rect.max.y));
            let fill_col = rgba_to_color32(ui_props.fill_color, op);
            painter.rect_filled(fill_rect, CornerRadius::same(track_cr), fill_col);
            let thumb_center = pos2(fill_x, rect.center().y);
            let thumb_col = if pressed {
                Color32::from_rgba_unmultiplied(220, 235, 255, (op * 255.0) as u8)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, (op * 255.0) as u8)
            };
            painter.circle_filled(thumb_center, thumb_r, thumb_col);
            painter.circle_stroke(thumb_center, thumb_r, Stroke::new(1.5_f32, fill_col));
            if ui_props.show_value_text {
                let text_col = rgba_to_color32(ui_props.text_color, op);
                let fsize = (10.0 * scale_factor).clamp(8.0, 20.0);
                painter.text(
                    pos2(rect.center().x, rect.top() - 2.0),
                    Align2::CENTER_BOTTOM,
                    format!("{:.2}", ui_props.progress),
                    FontId::monospace(fsize),
                    text_col,
                );
            }
        }
        NodeKind::UiToggle => {
            let pill_h = rect.height().min(rect.width() * 0.65).max(14.0);
            let pill_w = (pill_h * 1.85).min(rect.width());
            let pill_rect = Rect::from_min_size(
                pos2(rect.left(), rect.center().y - pill_h * 0.5),
                vec2(pill_w, pill_h),
            );
            let pill_cr = (pill_h * 0.5).round() as u8;
            let track_col = if ui_props.checked {
                rgba_to_color32(ui_props.fill_color, op)
            } else {
                bg
            };
            painter.rect_filled(pill_rect, CornerRadius::same(pill_cr), track_col);
            if stroke_w > 0.05 {
                painter.rect_stroke(pill_rect, CornerRadius::same(pill_cr), stroke, StrokeKind::Inside);
            }
            let knob_r = (pill_h * 0.38).max(4.0);
            let knob_x = if ui_props.checked {
                pill_rect.right() - pill_h * 0.5
            } else {
                pill_rect.left() + pill_h * 0.5
            };
            painter.circle_filled(
                pos2(knob_x, pill_rect.center().y),
                knob_r,
                Color32::from_rgba_unmultiplied(255, 255, 255, (op * 255.0) as u8),
            );
            if !ui_props.text.trim().is_empty() && rect.width() > pill_w + 16.0 {
                let text_col = rgba_to_color32(ui_props.text_color, op);
                let fsize = (ui_props.font_size.max(9.0) * scale_factor).clamp(8.0, 36.0);
                painter.text(
                    pos2(pill_rect.right() + 8.0 * scale_factor, rect.center().y),
                    Align2::LEFT_CENTER,
                    &ui_props.text,
                    FontId::proportional(fsize),
                    text_col,
                );
            }
        }
        NodeKind::UiPanel => {
            painter.rect_filled(rect, CornerRadius::same(cr), bg);
            if !ui_props.text.trim().is_empty() {
                let hdr_h = (28.0 * scale_factor).clamp(16.0, rect.height() * 0.45);
                let hdr_rect = Rect::from_min_size(rect.min, vec2(rect.width(), hdr_h));
                let hdr_bg = Color32::from_rgba_unmultiplied(
                    bg.r().saturating_add(16),
                    bg.g().saturating_add(18),
                    bg.b().saturating_add(22),
                    bg.a(),
                );
                painter.rect_filled(hdr_rect, CornerRadius { nw: cr, ne: cr, sw: 0, se: 0 }, hdr_bg);
                let text_col = rgba_to_color32(ui_props.text_color, op);
                let fsize = (ui_props.font_size.max(10.0) * scale_factor).clamp(9.0, 36.0);
                painter.text(
                    pos2(hdr_rect.left() + 10.0 * scale_factor, hdr_rect.center().y),
                    Align2::LEFT_CENTER,
                    &ui_props.text,
                    FontId::proportional(fsize),
                    text_col,
                );
            }
            if stroke_w > 0.05 {
                painter.rect_stroke(rect, CornerRadius::same(cr), stroke, StrokeKind::Inside);
            }
        }
        _ => {}
    }
}

pub fn render_ui_mode_canvas(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("bbe_active_project_root"), studio.project_root_dir.clone()));
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, Palette::BG_DEEP);

        let canvas_outer = rect.shrink2(vec2(8.0, 8.0));
        let preset = &DEVICE_PRESETS[studio.ui_device_preset_idx.min(DEVICE_PRESETS.len() - 1)];
        let (frame_rect, canvas, dev_scale) = compute_device_rects(
            canvas_outer,
            preset,
            studio.ui_device_orientation,
            studio.ui_device_fit,
            studio.ui_device_zoom,
            studio.ui_show_device_frame,
        );
        let outer_painter = ui.painter_at(canvas_outer);
        let painter = ui.painter_at(canvas);
        painter.rect_filled(canvas, CornerRadius::same(6), Color32::from_rgb(20, 22, 28));
        if !studio.ui_show_device_frame {
            outer_painter.rect_stroke(
                canvas,
                CornerRadius::same(6),
                Stroke::new(1.5_f32, Palette::BORDER_BRIGHT),
                StrokeKind::Outside,
            );
        }

        let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
        let cols = 16;
        let rows = 9;
        for i in 1..cols {
            let x = canvas.left() + (i as f32 / cols as f32) * canvas.width();
            painter.line_segment([pos2(x, canvas.top()), pos2(x, canvas.bottom())], Stroke::new(1.0_f32, grid_col));
        }
        for j in 1..rows {
            let y = canvas.top() + (j as f32 / rows as f32) * canvas.height();
            painter.line_segment([pos2(canvas.left(), y), pos2(canvas.right(), y)], Stroke::new(1.0_f32, grid_col));
        }

        let (resolved_nodes, scale_factor) = resolve_ui_tree_rects(studio, canvas);

        let mut clicked_id: Option<u32> = None;
        let mut move_delta: Option<(u32, f32, f32)> = None;
        let mut resize_delta: Option<(u32, f32, f32, f32, f32)> = None;
        let mut drag_started = false;

        if studio.ui_anim_preview_active {
            let dt = ui.ctx().input(|i| i.stable_dt.clamp(0.0, 0.05));
            studio.ui_anim_preview_time += dt;
            ui.ctx().request_repaint();
        }
        for item in &resolved_nodes {
            let item_painter = ui.painter_at(item.clip_rect);
            let (paint_rect, anim_alpha) = if studio.ui_anim_preview_active {
                eval_ui_animation(&item.props.animation, studio.ui_anim_preview_time, item.rect, scale_factor)
            } else {
                (item.rect, 1.0)
            };
            paint_ui_element_ex(&item_painter, item.kind, paint_rect, &item.props, [0.0, 0.0], false, false, anim_alpha, scale_factor);

            let hit_rect = item.rect.intersect(item.clip_rect);
            if hit_rect.width() > 1.0 && hit_rect.height() > 1.0 {
                let resp = ui.interact(hit_rect, Id::new(("bbe_ui_canvas_el", item.id)), Sense::click_and_drag());
                if resp.clicked() || resp.drag_started() {
                    clicked_id = Some(item.id);
                }
                if resp.drag_started() {
                    drag_started = true;
                }
                if resp.dragged() && studio.ui_gizmo_mode != UiGizmoMode::Resize {
                    let d = resp.drag_delta();
                    if d.x.abs() > 0.0 || d.y.abs() > 0.0 {
                        move_delta = Some((item.id, d.x / scale_factor.max(0.01), d.y / scale_factor.max(0.01)));
                    }
                }
            }
        }

        if let Some(sel_id) = studio.selected_node_id {
            if let Some(item) = resolved_nodes.iter().find(|n| n.id == sel_id) {
                let r = item.rect;
                let gizmo_col = Color32::from_rgb(0x38, 0xBD, 0xF8);
                let anchor_col = Color32::from_rgb(0xF5, 0x9E, 0x0B);
                painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.8_f32, gizmo_col), StrokeKind::Outside);
                let pivot_pt = pos2(
                    r.left() + item.props.pivot_x.clamp(0.0, 1.0) * r.width(),
                    r.top() + item.props.pivot_y.clamp(0.0, 1.0) * r.height(),
                );
                painter.line_segment([item.anchor_pos, pivot_pt], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 158, 11, 140)));
                painter.circle_stroke(item.anchor_pos, 4.5, Stroke::new(1.5_f32, anchor_col));
                painter.circle_filled(pivot_pt, 3.0, gizmo_col);
                painter.text(
                    pos2(r.center().x, r.top() - 10.0),
                    Align2::CENTER_BOTTOM,
                    format!("{:.0} x {:.0}", item.props.width, item.props.height),
                    FontId::monospace(9.5),
                    gizmo_col,
                );

                let handle_sz = 10.0;
                let handles: [(Pos2, f32, f32, &str); 4] = [
                    (r.left_top(), -1.0, -1.0, "lt"),
                    (r.right_top(), 1.0, -1.0, "rt"),
                    (r.left_bottom(), -1.0, 1.0, "lb"),
                    (r.right_bottom(), 1.0, 1.0, "rb"),
                ];
                let px = item.props.pivot_x.clamp(0.0, 1.0);
                let py = item.props.pivot_y.clamp(0.0, 1.0);
                for (hpos, sx_mul, sy_mul, tag) in handles {
                    let hrect = Rect::from_center_size(hpos, vec2(handle_sz, handle_sz));
                    painter.rect_filled(hrect, CornerRadius::same(2), Color32::WHITE);
                    painter.rect_stroke(hrect, CornerRadius::same(2), Stroke::new(1.5_f32, gizmo_col), StrokeKind::Outside);
                    let hresp = ui.interact(
                        hrect.expand(4.0),
                        Id::new(("bbe_ui_resize_handle", sel_id, tag)),
                        Sense::drag(),
                    );
                    if hresp.drag_started() {
                        drag_started = true;
                    }
                    if hresp.dragged() {
                        let d = hresp.drag_delta();
                        let dx = d.x / scale_factor.max(0.01);
                        let dy = d.y / scale_factor.max(0.01);
                        let dw = dx * sx_mul;
                        let dh = dy * sy_mul;
                        let dpx = if sx_mul < 0.0 { dx * (1.0 - px) } else { dx * px };
                        let dpy = if sy_mul < 0.0 { dy * (1.0 - py) } else { dy * py };
                        resize_delta = Some((sel_id, dpx, dpy, dw, dh));
                    }
                }
            }
        }

        if drag_started {
            studio.push_undo();
        }
        let has_png_frame = if studio.ui_show_device_frame {
            paint_device_frame(
                ui.ctx(),
                &outer_painter,
                frame_rect,
                preset,
                studio.ui_device_orientation,
            )
        } else {
            false
        };
        paint_device_overlays(
            &painter,
            canvas,
            preset,
            studio.ui_device_orientation,
            dev_scale,
            studio.ui_show_safe_area,
            has_png_frame,
        );

        let pill_bg = Color32::from_rgba_unmultiplied(15, 17, 23, 226);
        let pill_stroke = Stroke::new(1.0_f32, Color32::from_rgb(56, 62, 76));

        let left_rail_rect = Rect::from_min_size(
            pos2(rect.left() + 10.0, rect.top() + 12.0),
            vec2(38.0, 290.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(left_rail_rect), |ui| {
            Frame::new()
                .fill(pill_bg)
                .stroke(pill_stroke)
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(4, 6))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (mode, ico, tip) in [
                            (UiGizmoMode::Select, icons::MOUSE_POINTER_2, "Select"),
                            (UiGizmoMode::Move, icons::MOVE, "Move"),
                            (UiGizmoMode::Resize, icons::MAXIMIZE_2, "Resize"),
                        ] {
                            let active = studio.ui_gizmo_mode == mode;
                            if ui
                                .add(
                                    Button::new(RichText::new(ico).size(13.0).color(if active {
                                        Color32::WHITE
                                    } else {
                                        Palette::TEXT_MUTED
                                    }))
                                    .fill(if active { Palette::ACCENT } else { Color32::TRANSPARENT })
                                    .corner_radius(CornerRadius::same(14))
                                    .min_size(vec2(28.0, 28.0)),
                                )
                                .on_hover_text(tip)
                                .clicked()
                            {
                                studio.ui_gizmo_mode = mode;
                            }
                        }

                        let anchor_popup_id = Id::new("ui_corner_anchor_popup");
                        let anchor_btn = ui
                            .add(
                                Button::new(RichText::new(icons::CROSSHAIR).size(13.0).color(Palette::TEXT_PRIMARY))
                                    .fill(Color32::TRANSPARENT)
                                    .corner_radius(CornerRadius::same(14))
                                    .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text("Anchor Presets (3x3)");
                        if anchor_btn.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(anchor_popup_id));
                        }
                        egui::popup_below_widget(
                            ui,
                            anchor_popup_id,
                            &anchor_btn,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.label(RichText::new("Anchor & Pivot").size(10.0).strong().color(Color32::WHITE));
                                ui.add_space(4.0);
                                egui::Grid::new("ui_rail_anchor_grid")
                                    .spacing(vec2(4.0, 4.0))
                                    .show(ui, |ui| {
                                        for (idx, ap) in crate::model::UiAnchor::ALL.iter().enumerate() {
                                            let [ax, ay] = ap.normalized_origin();
                                            let active = studio
                                                .selected_node_id
                                                .and_then(|id| studio.scene.node_by_id(id))
                                                .is_some_and(|n| {
                                                    n.kind.is_ui_element()
                                                        && (n.ui.anchor_x - ax).abs() < 0.02
                                                        && (n.ui.anchor_y - ay).abs() < 0.02
                                                });
                                            if ui
                                                .add(
                                                    Button::new(RichText::new(if active { "●" } else { "·" }).size(11.0))
                                                        .fill(if active { Palette::ACCENT } else { Palette::BG_SURFACE })
                                                        .corner_radius(CornerRadius::same(4))
                                                        .min_size(vec2(24.0, 22.0)),
                                                )
                                                .on_hover_text(ap.label())
                                                .clicked()
                                            {
                                                if let Some(sid) = studio.selected_node_id {
                                                    studio.push_undo();
                                                    if let Some(n) = studio.scene.node_by_id_mut(sid) {
                                                        if n.kind.is_ui_element() {
                                                            n.ui.anchor_x = ax;
                                                            n.ui.anchor_y = ay;
                                                            n.ui.pivot_x = ax;
                                                            n.ui.pivot_y = ay;
                                                            studio.dirty = true;
                                                        }
                                                    }
                                                }
                                            }
                                            if idx % 3 == 2 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            },
                        );

                        ui.separator();

                        if ui
                            .add(
                                Button::new(RichText::new(icons::MAGNET).size(13.0).color(if studio.ui_snap_grid {
                                    Palette::ACCENT
                                } else {
                                    Palette::TEXT_MUTED
                                }))
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(CornerRadius::same(14))
                                .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text("Toggle Grid Snap")
                            .clicked()
                        {
                            studio.ui_snap_grid = !studio.ui_snap_grid;
                        }
                        if ui
                            .add(
                                Button::new(RichText::new(icons::MAXIMIZE).size(13.0).color(if studio.ui_show_safe_area {
                                    Palette::ACCENT
                                } else {
                                    Palette::TEXT_MUTED
                                }))
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(CornerRadius::same(14))
                                .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text("Toggle Safe Area")
                            .clicked()
                        {
                            studio.ui_show_safe_area = !studio.ui_show_safe_area;
                        }
                        if ui
                            .add(
                                Button::new(RichText::new(icons::SMARTPHONE).size(13.0).color(if studio.ui_show_device_frame {
                                    Palette::ACCENT
                                } else {
                                    Palette::TEXT_MUTED
                                }))
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(CornerRadius::same(14))
                                .min_size(vec2(28.0, 28.0)),
                            )
                            .on_hover_text("Toggle Device Frame")
                            .clicked()
                        {
                            studio.ui_show_device_frame = !studio.ui_show_device_frame;
                        }
                    });
                });
        });

        let top_right_w = 278.0_f32.min((rect.width() - 70.0).max(120.0));
        let top_right_rect = Rect::from_min_size(
            pos2(rect.right() - top_right_w - 10.0, rect.top() + 12.0),
            vec2(top_right_w, 34.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(top_right_rect), |ui| {
            Frame::new()
                .fill(pill_bg)
                .stroke(pill_stroke)
                .corner_radius(CornerRadius::same(17))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let cur_p = &DEVICE_PRESETS[studio.ui_device_preset_idx.min(DEVICE_PRESETS.len() - 1)];
                        egui::ComboBox::from_id_salt("ui_corner_device_preset")
                            .width(96.0)
                            .selected_text(RichText::new(cur_p.label).size(10.0))
                            .show_ui(ui, |ui| {
                                for (idx, p) in DEVICE_PRESETS.iter().enumerate() {
                                    ui.selectable_value(&mut studio.ui_device_preset_idx, idx, p.label);
                                }
                            });
                        if ui
                            .add(
                                Button::new(RichText::new(icons::ROTATE_CW).size(11.5).color(Palette::TEXT_PRIMARY))
                                    .frame(false),
                            )
                            .on_hover_text("Toggle Portrait / Landscape")
                            .clicked()
                        {
                            studio.ui_device_orientation = match studio.ui_device_orientation {
                                DeviceOrientation::Portrait => DeviceOrientation::Landscape,
                                DeviceOrientation::Landscape => DeviceOrientation::Portrait,
                            };
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if studio.ui_device_fit {
                                        "Fit".to_string()
                                    } else {
                                        format!("{:.0}%", studio.ui_device_zoom * 100.0)
                                    })
                                    .size(10.0)
                                    .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(38.0, 22.0)),
                            )
                            .on_hover_text("Cycle Zoom (Fit / 50% / 75% / 100% / 125%)")
                            .clicked()
                        {
                            if studio.ui_device_fit {
                                studio.ui_device_fit = false;
                                studio.ui_device_zoom = 0.75;
                            } else if studio.ui_device_zoom < 0.9 {
                                studio.ui_device_zoom = 1.0;
                            } else if studio.ui_device_zoom < 1.15 {
                                studio.ui_device_zoom = 1.25;
                            } else {
                                studio.ui_device_fit = true;
                                studio.ui_device_zoom = 1.0;
                            }
                        }
                        if ui
                            .add(
                                Button::new(RichText::new(icons::X).size(12.0).color(Palette::TEXT_MUTED))
                                    .frame(false),
                            )
                            .on_hover_text("Exit UI Mode")
                            .clicked()
                        {
                            studio.ui_mode_active = false;
                            studio.top_ribbon_tab = 0;
                        }
                    });
                });
        });

        let bot_pill_w = 138.0;
        let bot_pill_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 26.0),
            vec2(bot_pill_w, 36.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(bot_pill_rect), |ui| {
            Frame::new()
                .fill(pill_bg)
                .stroke(pill_stroke)
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let has_sel_ui = studio
                            .selected_node_id
                            .and_then(|id| studio.scene.node_by_id(id))
                            .is_some_and(|n| n.kind.is_ui_element());
                        if ui
                            .add_enabled(
                                has_sel_ui,
                                Button::new(RichText::new(icons::TRASH_2).size(13.0).color(Color32::from_rgb(245, 115, 115)))
                                    .frame(false)
                                    .min_size(vec2(26.0, 26.0)),
                            )
                            .on_hover_text("Delete selected UI node")
                            .clicked()
                        {
                            if let Some(sid) = studio.selected_node_id {
                                studio.push_undo();
                                studio.scene.remove_node(sid);
                                studio.selected_node_id = None;
                                studio.dirty = true;
                            }
                        }

                        let add_popup_id = Id::new("ui_corner_add_popup");
                        let add_btn = ui
                            .add(
                                Button::new(RichText::new(icons::PLUS).size(15.0).strong().color(Color32::BLACK))
                                    .fill(Color32::WHITE)
                                    .corner_radius(CornerRadius::same(14))
                                    .min_size(vec2(38.0, 26.0)),
                            )
                            .on_hover_text("Add UI Element");
                        if add_btn.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(add_popup_id));
                        }
                        egui::popup_above_or_below_widget(
                            ui,
                            add_popup_id,
                            &add_btn,
                            egui::AboveOrBelow::Above,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(136.0);
                                for (kind, ico, lbl) in [
                                    (NodeKind::UiFrame, icons::SQUARE, "Frame"),
                                    (NodeKind::UiPanel, icons::LAYOUT_GRID, "Panel"),
                                    (NodeKind::UiTextView, icons::TYPE, "Text View"),
                                    (NodeKind::UiTextButton, icons::MOUSE_POINTER_2, "Text Button"),
                                    (NodeKind::UiImageView, icons::IMAGE, "Image View"),
                                    (NodeKind::UiImageButton, icons::BADGE_PLUS, "Image Button"),
                                    (NodeKind::UiProgressBar, icons::SLIDERS_HORIZONTAL, "Progress Bar"),
                                    (NodeKind::UiSlider, icons::SLIDERS_HORIZONTAL, "Slider"),
                                    (NodeKind::UiToggle, icons::CHECK, "Toggle"),
                                    (NodeKind::UiJoyStick, icons::GAMEPAD_2, "JoyStick"),
                                ] {
                                    if ui.button(format!("{ico}  {lbl}")).clicked() {
                                        studio.add_ui_element_auto_parent(kind);
                                    }
                                }
                            },
                        );

                        if ui
                            .add_enabled(
                                has_sel_ui,
                                Button::new(RichText::new(icons::COPY).size(13.0).color(Palette::TEXT_PRIMARY))
                                    .frame(false)
                                    .min_size(vec2(26.0, 26.0)),
                            )
                            .on_hover_text("Duplicate selected UI node")
                            .clicked()
                        {
                            if let Some(sid) = studio.selected_node_id {
                                studio.push_undo();
                                if let Some(new_id) = studio.scene.duplicate_node(sid) {
                                    if let Some(n) = studio.scene.node_by_id_mut(new_id) {
                                        n.ui.pos_x += 16.0;
                                        n.ui.pos_y += 16.0;
                                    }
                                    studio.select_single_node(new_id);
                                    studio.dirty = true;
                                }
                            }
                        }
                    });
                });
        });

        if let Some(cid) = clicked_id {
            studio.select_single_node(cid);
        }
        if let Some((nid, dx, dy)) = move_delta {
            if let Some(n) = studio.scene.node_by_id_mut(nid) {
                n.ui.pos_x += dx;
                n.ui.pos_y += dy;
                if studio.ui_snap_grid {
                    n.ui.pos_x = (n.ui.pos_x / 8.0).round() * 8.0;
                    n.ui.pos_y = (n.ui.pos_y / 8.0).round() * 8.0;
                }
                studio.dirty = true;
            }
        }
        if let Some((nid, dpx, dpy, dw, dh)) = resize_delta {
            if let Some(n) = studio.scene.node_by_id_mut(nid) {
                let old_w = n.ui.width;
                let old_h = n.ui.height;
                let mut new_w = (old_w + dw).clamp(16.0, 2560.0);
                let mut new_h = (old_h + dh).clamp(16.0, 2560.0);
                if studio.ui_snap_grid {
                    new_w = ((new_w / 8.0).round() * 8.0).clamp(16.0, 2560.0);
                    new_h = ((new_h / 8.0).round() * 8.0).clamp(16.0, 2560.0);
                }
                let actual_dw = new_w - old_w;
                let actual_dh = new_h - old_h;
                if dw.abs() > 1e-4 {
                    n.ui.pos_x += dpx * (actual_dw / dw);
                }
                if dh.abs() > 1e-4 {
                    n.ui.pos_y += dpy * (actual_dh / dh);
                }
                n.ui.width = new_w;
                n.ui.height = new_h;
                studio.dirty = true;
            }
        }
    });
}

fn compute_joystick_axis(r: Rect, pos: Pos2, deadzone: f32) -> [f32; 2] {
    let center = r.center();
    let outer_r = (r.width().min(r.height()) * 0.5).max(16.0);
    let mut dx = (pos.x - center.x) / outer_r;
    let mut dy = (pos.y - center.y) / outer_r;
    let len = (dx * dx + dy * dy).sqrt();
    if len > 1.0 {
        dx /= len;
        dy /= len;
    }
    let dz = deadzone.clamp(0.0, 0.5);
    if len >= dz {
        [dx, -dy]
    } else {
        [0.0, 0.0]
    }
}

pub fn render_playtest_gui_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("bbe_active_project_root"), studio.project_root_dir.clone()));
    let (resolved_pt, scale_factor) = resolve_ui_tree_rects(studio, rect);
    let ui_nodes: Vec<(u32, NodeKind, crate::model::UiElementProps, Rect, Rect)> = resolved_pt
        .into_iter()
        .map(|item| (item.id, item.kind, item.props, item.rect, item.clip_rect))
        .collect();
    if ui_nodes.is_empty() {
        studio.playtest_touch_events.clear();
        return;
    }

    if !studio.playtest_touch_events.is_empty()
        || !studio.playtest_touches.is_empty()
        || !studio.playtest_touch_captures.is_empty()
    {
        studio.using_multitouch_backend = true;
    }
    let use_multitouch = studio.using_multitouch_backend;

    if use_multitouch {
        let events: Vec<(i32, u8, [f32; 2])> = std::mem::take(&mut studio.playtest_touch_events);
        for (pid, action, pos_arr) in events {
            let pos = Pos2::new(pos_arr[0], pos_arr[1]);
            match action {
                0 => {
                    if !rect.contains(pos) {
                        continue;
                    }
                    let hit = ui_nodes.iter().rev().find(|(_, kind, props, r, clip)| {
                        let interactive = match kind {
                            NodeKind::UiJoyStick
                            | NodeKind::UiTextButton
                            | NodeKind::UiImageButton
                            | NodeKind::UiSlider
                            | NodeKind::UiToggle
                            | NodeKind::UiFrame => props.interactive && !props.pass_through,
                            _ => false,
                        };
                        interactive && r.intersect(*clip).contains(pos)
                    });
                    if let Some((nid, kind, props, r, _clip)) = hit {
                        let nid = *nid;
                        let kind = *kind;
                        let r = *r;
                        studio.playtest_touch_captures.insert(pid, nid);
                        studio.playtest_touch_prev_pos.insert(pid, pos_arr);
                        match kind {
                            NodeKind::UiJoyStick => {
                                let axis = compute_joystick_axis(r, pos, props.joystick_deadzone);
                                studio.runtime_joystick_axes.insert(nid, axis);
                                actions.push(StudioAction::UiJoystick {
                                    node_id: nid,
                                    x: axis[0],
                                    y: axis[1],
                                });
                            }
                            NodeKind::UiTextButton | NodeKind::UiImageButton => {
                                studio.runtime_button_states.insert(nid, true);
                                actions.push(StudioAction::UiButton {
                                    node_id: nid,
                                    pressed: true,
                                    clicked: false,
                                });
                            }
                            NodeKind::UiSlider => {
                                let thumb_r = (r.height() * 0.42).clamp(6.0, 20.0);
                                let left = r.left() + thumb_r;
                                let right = (r.right() - thumb_r).max(left + 1.0);
                                let frac = ((pos.x - left) / (right - left)).clamp(0.0, 1.0);
                                let val = props.min_value + frac * (props.max_value - props.min_value);
                                if let Some(n) = studio.scene.node_by_id_mut(nid) {
                                    n.ui.progress = val;
                                }
                                actions.push(StudioAction::UiSliderChanged { node_id: nid, value: val });
                            }
                            NodeKind::UiFrame => {
                                actions.push(StudioAction::UiTouch {
                                    node_id: nid,
                                    phase: 0,
                                    x: pos.x - r.left(),
                                    y: pos.y - r.top(),
                                    dx: 0.0,
                                    dy: 0.0,
                                });
                            }
                            _ => {}
                        }
                    }
                }
                2 => {
                    if let Some(&nid) = studio.playtest_touch_captures.get(&pid) {
                        let prev = studio
                            .playtest_touch_prev_pos
                            .insert(pid, pos_arr)
                            .unwrap_or(pos_arr);
                        let dx = pos_arr[0] - prev[0];
                        let dy = pos_arr[1] - prev[1];
                        if let Some((_, kind, props, r, _clip)) = ui_nodes.iter().find(|(id, _, _, _, _)| *id == nid) {
                            match kind {
                                NodeKind::UiJoyStick => {
                                    let axis = compute_joystick_axis(*r, pos, props.joystick_deadzone);
                                    studio.runtime_joystick_axes.insert(nid, axis);
                                    actions.push(StudioAction::UiJoystick {
                                        node_id: nid,
                                        x: axis[0],
                                        y: axis[1],
                                    });
                                }
                                NodeKind::UiSlider => {
                                    let thumb_r = (r.height() * 0.42).clamp(6.0, 20.0);
                                    let left = r.left() + thumb_r;
                                    let right = (r.right() - thumb_r).max(left + 1.0);
                                    let frac = ((pos.x - left) / (right - left)).clamp(0.0, 1.0);
                                    let val = props.min_value + frac * (props.max_value - props.min_value);
                                    if let Some(n) = studio.scene.node_by_id_mut(nid) {
                                        n.ui.progress = val;
                                    }
                                    actions.push(StudioAction::UiSliderChanged { node_id: nid, value: val });
                                }
                                NodeKind::UiFrame => {
                                    if dx.abs() > 0.0 || dy.abs() > 0.0 {
                                        actions.push(StudioAction::UiTouch {
                                            node_id: nid,
                                            phase: 1,
                                            x: pos.x - r.left(),
                                            y: pos.y - r.top(),
                                            dx,
                                            dy,
                                        });
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                1 | 3 => {
                    studio.playtest_touch_prev_pos.remove(&pid);
                    if let Some(nid) = studio.playtest_touch_captures.remove(&pid) {
                        let still_held = studio.playtest_touch_captures.values().any(|&v| v == nid);
                        if let Some((_, kind, _, r, clip)) = ui_nodes.iter().find(|(id, _, _, _, _)| *id == nid) {
                            match kind {
                                NodeKind::UiJoyStick => {
                                    if !still_held {
                                        studio.runtime_joystick_axes.insert(nid, [0.0, 0.0]);
                                        actions.push(StudioAction::UiJoystick {
                                            node_id: nid,
                                            x: 0.0,
                                            y: 0.0,
                                        });
                                    }
                                }
                                NodeKind::UiTextButton | NodeKind::UiImageButton => {
                                    if !still_held {
                                        let clicked = action == 1 && r.intersect(*clip).contains(pos);
                                        studio.runtime_button_states.insert(nid, false);
                                        actions.push(StudioAction::UiButton {
                                            node_id: nid,
                                            pressed: false,
                                            clicked,
                                        });
                                    }
                                }
                                NodeKind::UiToggle => {
                                    if !still_held && action == 1 && r.intersect(*clip).contains(pos) {
                                        if let Some(n) = studio.scene.node_by_id_mut(nid) {
                                            n.ui.checked = !n.ui.checked;
                                            let checked = n.ui.checked;
                                            actions.push(StudioAction::UiToggleChanged { node_id: nid, checked });
                                        }
                                    }
                                }
                                NodeKind::UiFrame => {
                                    actions.push(StudioAction::UiTouch {
                                        node_id: nid,
                                        phase: 2,
                                        x: pos.x - r.left(),
                                        y: pos.y - r.top(),
                                        dx: 0.0,
                                        dy: 0.0,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let anim_t = studio.playtest_2d_elapsed;
        for (nid, kind, props, r, clip) in &ui_nodes {
            let item_painter = ui.painter_at(*clip);
            let (ar, aa) = if props.animation.auto_play && props.animation.kind != crate::model::UiAnimKind::None {
                ui.ctx().request_repaint();
                eval_ui_animation(&props.animation, anim_t, *r, scale_factor)
            } else {
                (*r, 1.0)
            };
            match kind {
                NodeKind::UiJoyStick => {
                    let live_axis = studio
                        .runtime_joystick_axes
                        .get(nid)
                        .copied()
                        .unwrap_or([0.0, 0.0]);
                    let active = studio.playtest_touch_captures.values().any(|&v| v == *nid);
                    paint_ui_element_ex(
                        &item_painter,
                        *kind,
                        ar,
                        props,
                        [live_axis[0], -live_axis[1]],
                        active,
                        false,
                        aa,
                        scale_factor,
                    );
                }
                NodeKind::UiTextButton | NodeKind::UiImageButton => {
                    let pressed = studio.runtime_button_states.get(nid).copied().unwrap_or(false);
                    paint_ui_element_ex(&item_painter, *kind, ar, props, [0.0, 0.0], pressed, false, aa, scale_factor);
                }
                NodeKind::UiSlider | NodeKind::UiToggle => {
                    let live_props = studio
                        .scene
                        .node_by_id(*nid)
                        .map(|n| &n.ui)
                        .unwrap_or(props);
                    let active = studio.playtest_touch_captures.values().any(|&v| v == *nid);
                    paint_ui_element_ex(&item_painter, *kind, ar, live_props, [0.0, 0.0], active, false, aa, scale_factor);
                }
                NodeKind::UiFrame
                | NodeKind::UiPanel
                | NodeKind::UiTextView
                | NodeKind::UiImageView
                | NodeKind::UiProgressBar => {
                    paint_ui_element_ex(&item_painter, *kind, ar, props, [0.0, 0.0], false, false, aa, scale_factor);
                }
                _ => {}
            }
        }
        return;
    }

    let anim_t = studio.playtest_2d_elapsed;
    let mut slider_updates: Vec<(u32, f32)> = Vec::new();
    let mut toggle_flips: Vec<u32> = Vec::new();
    for (nid, kind, props, r, clip) in &ui_nodes {
        let item_painter = ui.painter_at(*clip);
        let (anim_r, anim_a) = if props.animation.auto_play && props.animation.kind != crate::model::UiAnimKind::None {
            ui.ctx().request_repaint();
            eval_ui_animation(&props.animation, anim_t, *r, scale_factor)
        } else {
            (*r, 1.0)
        };
        let hit_r = anim_r.intersect(*clip);
        let r = anim_r;
        match kind {
            NodeKind::UiJoyStick => {
                let resp = if props.interactive && !props.pass_through && hit_r.width() > 1.0 && hit_r.height() > 1.0 { Some(ui.interact(hit_r, Id::new(("bbe_pt_joy", *nid)), Sense::drag())) } else { None };
                let joy_dragged = resp.as_ref().is_some_and(|rr| rr.dragged());
                if joy_dragged {
                    let axis = resp
                        .as_ref()
                        .and_then(|rr| rr.interact_pointer_pos())
                        .map(|pos| compute_joystick_axis(r, pos, props.joystick_deadzone))
                        .unwrap_or([0.0, 0.0]);
                    studio.runtime_joystick_axes.insert(*nid, axis);
                    actions.push(StudioAction::UiJoystick {
                        node_id: *nid,
                        x: axis[0],
                        y: axis[1],
                    });
                } else if resp.as_ref().is_some_and(|rr| rr.drag_stopped()) {
                    studio.runtime_joystick_axes.insert(*nid, [0.0, 0.0]);
                    actions.push(StudioAction::UiJoystick {
                        node_id: *nid,
                        x: 0.0,
                        y: 0.0,
                    });
                }
                let live_axis = studio
                    .runtime_joystick_axes
                    .get(nid)
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                paint_ui_element_ex(
                    &item_painter,
                    *kind,
                    r,
                    props,
                    [live_axis[0], -live_axis[1]],
                    joy_dragged,
                    false,
                    anim_a,
                    scale_factor,
                );
            }
            NodeKind::UiTextButton | NodeKind::UiImageButton => {
                let resp = if props.interactive && !props.pass_through {
                    if hit_r.width() > 1.0 && hit_r.height() > 1.0 { Some(ui.interact(hit_r, Id::new(("bbe_pt_btn", *nid)), Sense::click_and_drag())) } else { None }
                } else {
                    None
                };
                let pressed = resp.as_ref().is_some_and(|r| r.is_pointer_button_down_on());
                let clicked = resp.as_ref().is_some_and(|r| r.clicked());
                let prev = studio.runtime_button_states.get(nid).copied().unwrap_or(false);
                if pressed != prev || clicked {
                    studio.runtime_button_states.insert(*nid, pressed);
                    actions.push(StudioAction::UiButton {
                        node_id: *nid,
                        pressed,
                        clicked,
                    });
                }
                let hovered = resp.as_ref().is_some_and(|r| r.hovered());
                paint_ui_element_ex(&item_painter, *kind, r, props, [0.0, 0.0], pressed, hovered, anim_a, scale_factor);
            }
            NodeKind::UiFrame => {
                paint_ui_element_ex(&item_painter, *kind, r, props, [0.0, 0.0], false, false, anim_a, scale_factor);
                if props.interactive && !props.pass_through && hit_r.width() > 1.0 && hit_r.height() > 1.0 {
                    let resp = ui.interact(hit_r, Id::new(("bbe_pt_frame", *nid)), Sense::click_and_drag());
                    if resp.drag_started() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        actions.push(StudioAction::UiTouch {
                            node_id: *nid,
                            phase: 0,
                            x: p.x - r.left(),
                            y: p.y - r.top(),
                            dx: 0.0,
                            dy: 0.0,
                        });
                    }
                    if resp.dragged() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        let d = resp.drag_delta();
                        if d.x.abs() > 0.0 || d.y.abs() > 0.0 {
                            actions.push(StudioAction::UiTouch {
                                node_id: *nid,
                                phase: 1,
                                x: p.x - r.left(),
                                y: p.y - r.top(),
                                dx: d.x,
                                dy: d.y,
                            });
                        }
                    }
                    if resp.drag_stopped() {
                        let p = resp.interact_pointer_pos().unwrap_or(r.center());
                        actions.push(StudioAction::UiTouch {
                            node_id: *nid,
                            phase: 2,
                            x: p.x - r.left(),
                            y: p.y - r.top(),
                            dx: 0.0,
                            dy: 0.0,
                        });
                    }
                }
            }
            NodeKind::UiSlider => {
                let resp = if props.interactive && !props.pass_through && hit_r.width() > 1.0 && hit_r.height() > 1.0 {
                    Some(ui.interact(hit_r, Id::new(("bbe_pt_slider", *nid)), Sense::click_and_drag()))
                } else {
                    None
                };
                let pressed = resp.as_ref().is_some_and(|rr| rr.is_pointer_button_down_on() || rr.dragged());
                let hovered = resp.as_ref().is_some_and(|rr| rr.hovered());
                let mut draw_props = props.clone();
                if pressed {
                    if let Some(pos) = resp.as_ref().and_then(|rr| rr.interact_pointer_pos()) {
                        let thumb_r = (r.height() * 0.42).clamp(6.0, 20.0);
                        let left = r.left() + thumb_r;
                        let right = (r.right() - thumb_r).max(left + 1.0);
                        let frac = ((pos.x - left) / (right - left)).clamp(0.0, 1.0);
                        let val = props.min_value + frac * (props.max_value - props.min_value);
                        draw_props.progress = val;
                        slider_updates.push((*nid, val));
                    }
                }
                paint_ui_element_ex(&item_painter, *kind, r, &draw_props, [0.0, 0.0], pressed, hovered, anim_a, scale_factor);
            }
            NodeKind::UiToggle => {
                let resp = if props.interactive && !props.pass_through && hit_r.width() > 1.0 && hit_r.height() > 1.0 {
                    Some(ui.interact(hit_r, Id::new(("bbe_pt_toggle", *nid)), Sense::click()))
                } else {
                    None
                };
                let hovered = resp.as_ref().is_some_and(|rr| rr.hovered());
                if resp.as_ref().is_some_and(|rr| rr.clicked()) {
                    toggle_flips.push(*nid);
                }
                paint_ui_element_ex(&item_painter, *kind, r, props, [0.0, 0.0], false, hovered, anim_a, scale_factor);
            }
            NodeKind::UiTextView | NodeKind::UiImageView | NodeKind::UiProgressBar | NodeKind::UiPanel => {
                paint_ui_element_ex(&item_painter, *kind, r, props, [0.0, 0.0], false, false, anim_a, scale_factor);
            }
            _ => {}
        }
    }
    for (nid, val) in slider_updates {
        if let Some(n) = studio.scene.node_by_id_mut(nid) {
            n.ui.progress = val;
        }
        actions.push(StudioAction::UiSliderChanged { node_id: nid, value: val });
    }
    for nid in toggle_flips {
        if let Some(n) = studio.scene.node_by_id_mut(nid) {
            n.ui.checked = !n.ui.checked;
            let checked = n.ui.checked;
            actions.push(StudioAction::UiToggleChanged { node_id: nid, checked });
        }
    }
}

/// Renders the live Game UI overlay in the Game preview tab (when not running full playtest).
pub fn render_game_preview_gui_overlay(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
) {
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("bbe_active_project_root"), studio.project_root_dir.clone()));
    let (resolved, scale_factor) = resolve_ui_tree_rects(studio, rect);
    if resolved.is_empty() {
        return;
    }
    let dt = ui.ctx().input(|i| i.stable_dt.clamp(0.0, 0.05));
    let any_anim = resolved
        .iter()
        .any(|it| it.props.animation.auto_play && it.props.animation.kind != crate::model::UiAnimKind::None);
    if any_anim {
        studio.ui_anim_preview_time += dt;
        ui.ctx().request_repaint();
    }
    let t = studio.ui_anim_preview_time;
    for item in &resolved {
        let item_painter = ui.painter_at(item.clip_rect);
        let (ar, aa) = if item.props.animation.auto_play && item.props.animation.kind != crate::model::UiAnimKind::None {
            eval_ui_animation(&item.props.animation, t, item.rect, scale_factor)
        } else {
            (item.rect, 1.0)
        };
        paint_ui_element_ex(&item_painter, item.kind, ar, &item.props, [0.0, 0.0], false, false, aa, scale_factor);
    }
}

#[cfg(test)]
mod ui_image_tests {
    use super::*;

    #[test]
    fn ui_image_view_registers_caches_and_loads_real_png_textures() {
        let ctx = egui::Context::default();
        // 1. In-memory RGBA texture registration
        let rgba = vec![255u8, 64, 32, 255, 32, 255, 64, 255, 64, 32, 255, 255, 255, 255, 255, 255];
        let tex = register_ui_image_rgba(&ctx, "pak://hud/flashlight.png", 2, 2, &rgba)
            .expect("register rgba");
        let cached = load_ui_image_texture(&ctx, "pak://hud/flashlight.png").expect("cached");
        assert_eq!(tex.id(), cached.id());

        // 2. Real PNG file on disk
        let tmp_path = std::env::temp_dir().join("bbe_ui_image_view_test.png");
        let img = image::RgbaImage::from_raw(2, 2, rgba).expect("rgba image");
        img.save(&tmp_path).expect("save png");
        let path_str = tmp_path.to_string_lossy().to_string();
        let disk_tex = load_ui_image_texture(&ctx, &path_str).expect("load png from disk");
        assert_eq!(disk_tex.size(), [2, 2]);
        invalidate_ui_image_cache(&ctx, &path_str);
        let _ = std::fs::remove_file(&tmp_path);
    }
}
