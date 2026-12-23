use std::collections::{HashMap, HashSet};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, TextEdit, pos2, vec2,
};
use serde::{Deserialize, Serialize};

use crate::icons;
use crate::model::CustomPostFxRef;
use crate::studio::BbeStudioUi;
use crate::theme::Palette;

#[derive(Debug, Clone, PartialEq)]
pub struct ShaderParamDecl {
    pub slot: usize,
    pub label: String,
    pub default_val: f32,
    pub min_val: f32,
    pub max_val: f32,
}

pub fn shader_file_display_name(pass: &CustomPostFxRef) -> String {
    let base = pass.name.trim();
    let base = if base.is_empty() { "Untitled" } else { base };
    let stem = base
        .strip_suffix(".wgsl")
        .or_else(|| base.strip_suffix(".sgraph"))
        .unwrap_or(base);
    if pass.use_graph {
        format!("{stem}.sgraph")
    } else {
        format!("{stem}.wgsl")
    }
}

pub fn parse_wgsl_param_decls(wgsl: &str) -> Vec<ShaderParamDecl> {
    let mut decls = Vec::new();
    let mut seen = [false; 16];
    for line in wgsl.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('/') {
            continue;
        }
        let body = trimmed.trim_start_matches('/').trim_start();
        let Some(rest) = body.strip_prefix("@param") else {
            continue;
        };
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let Ok(slot) = parts[0].parse::<usize>() else {
            continue;
        };
        if slot >= 16 || seen[slot] {
            continue;
        }
        let label = parts[1].replace('_', " ");
        let default_val = parts.get(2).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let min_val = parts.get(3).and_then(|v| v.parse::<f32>().ok()).unwrap_or(-10.0);
        let max_val = parts.get(4).and_then(|v| v.parse::<f32>().ok()).unwrap_or(10.0);
        let (lo, hi) = if min_val < max_val {
            (min_val, max_val)
        } else {
            (max_val, min_val + 0.01)
        };
        seen[slot] = true;
        decls.push(ShaderParamDecl {
            slot,
            label,
            default_val: default_val.clamp(lo, hi),
            min_val: lo,
            max_val: hi,
        });
    }
    decls.sort_by_key(|d| d.slot);
    decls
}

fn extract_wgsl_error_line_and_summary(raw: &str, user_code: &str) -> (Option<usize>, String) {
    let wrapped = !(user_code.contains("@vertex") && user_code.contains("@fragment"));
    let prelude_lines: usize = if wrapped { 77 } else { 0 };
    let mut found_line: Option<usize> = None;
    for tok in raw.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')') {
        if let Some((a, b)) = tok.split_once(':') {
            if let (Ok(ln), Ok(_col)) = (a.trim_start_matches("wgsl").trim_matches(':').parse::<usize>(), b.trim_matches(':').parse::<usize>()) {
                if ln > prelude_lines {
                    found_line = Some(ln - prelude_lines);
                    break;
                }
            }
        }
    }
    if found_line.is_none() {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.find("│") {
                if let Ok(ln) = trimmed[..pos].trim().parse::<usize>() {
                    if ln > prelude_lines {
                        found_line = Some(ln - prelude_lines);
                        break;
                    }
                }
            }
        }
    }
    let mut summary = String::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with("error:") {
            summary = t.trim_start_matches("error:").trim().to_string();
            break;
        }
    }
    if summary.is_empty() {
        summary = raw
            .replace("ShaderError::Parse(", "")
            .replace("ShaderError::Validate(", "")
            .lines()
            .next()
            .unwrap_or("WGSL compile error")
            .trim()
            .to_string();
    }
    if summary.chars().count() > 110 {
        summary = summary.chars().take(107).collect();
        summary.push_str("...");
    }
    (found_line, summary)
}

fn highlight_wgsl_layout_job(text: &str, wrap_width: f32, error_line: Option<usize>) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font = FontId::monospace(11.5);
    let col_plain = Color32::from_rgb(226, 232, 240);
    let col_kw = Color32::from_rgb(199, 146, 234);
    let col_ty = Color32::from_rgb(100, 210, 255);
    let col_builtin = Color32::from_rgb(255, 213, 128);
    let col_uniform = Color32::from_rgb(130, 170, 255);
    let col_num = Color32::from_rgb(163, 230, 161);
    let col_comment = Color32::from_rgb(106, 118, 138);

    let fmt_line = |color: Color32, is_err: bool| TextFormat {
        font_id: font.clone(),
        color,
        underline: if is_err {
            Stroke::new(1.5_f32, Color32::from_rgb(255, 85, 85))
        } else {
            Stroke::NONE
        },
        background: if is_err {
            Color32::from_rgba_unmultiplied(180, 35, 40, 38)
        } else {
            Color32::TRANSPARENT
        },
        ..Default::default()
    };

    for (line_idx, line) in text.split('\n').enumerate() {
        let is_err = error_line == Some(line_idx + 1);
        let fmt = |c: Color32| fmt_line(c, is_err);
        if line_idx > 0 {
            job.append("\n", 0.0, fmt_line(col_plain, false));
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                job.append(&line[i..], 0.0, fmt(col_comment));
                break;
            }
            let b = bytes[i];
            if b == b'@' {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                job.append(&line[start..i], 0.0, fmt(col_uniform));
                continue;
            }
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let tok = &line[start..i];
                let c = match tok {
                    "fn" | "let" | "var" | "const" | "return" | "if" | "else" | "for" | "while"
                    | "loop" | "break" | "continue" | "struct" | "switch" | "case" | "default" => {
                        col_kw
                    }
                    "f32" | "i32" | "u32" | "bool" | "vec2" | "vec3" | "vec4" | "mat2x2"
                    | "mat3x3" | "mat4x4" | "array" | "texture_2d" | "sampler" => col_ty,
                    "u_fx" | "t_scene" | "t_depth" | "s_linear" => col_uniform,
                    "postfx_main" | "sample_scene" | "sample_depth" | "linearize_depth"
                    | "sample_normal" | "screen_luma" | "hash12" | "clamp" | "mix"
                    | "smoothstep" | "step" | "dot" | "length" | "normalize" | "fract"
                    | "floor" | "ceil" | "sin" | "cos" | "tan" | "atan" | "atan2" | "sqrt"
                    | "pow" | "abs" | "min" | "max" | "select" | "exp" | "log" | "sign" => {
                        col_builtin
                    }
                    _ => col_plain,
                };
                job.append(tok, 0.0, fmt(c));
                continue;
            }
            if b.is_ascii_digit() {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                {
                    i += 1;
                }
                job.append(&line[start..i], 0.0, fmt(col_num));
                continue;
            }
            let ch = line[i..].chars().next().unwrap_or(' ');
            let len = ch.len_utf8();
            job.append(&line[i..i + len], 0.0, fmt(col_plain));
            i += len;
        }
    }
    job
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShaderNodeKind {
    ScreenUv,
    SceneColor,
    SceneDepth,
    Time,
    Resolution,
    Param { index: u8 },
    FisheyeUv { strength: f32 },
    PixelateUv { pixels: f32 },
    ChromaticAberration { amount: f32, start_offset: f32 },
    Vignette { intensity: f32, roundness: f32 },
    FilmGrain { amount: f32, size: f32 },
    ColorGrade { saturation: f32, contrast: f32, tint: [f32; 3] },
    Sharpen { strength: f32 },
    BoxBlur { radius: f32 },
    Invert,
    Grayscale,
    Add { bias: f32 },
    Multiply { factor: f32 },
    Mix { factor: f32 },
    PostFxOutput,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaderGraphNode {
    pub id: u32,
    pub pos: [f32; 2],
    pub kind: ShaderNodeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaderGraphLink {
    pub from_node: u32,
    pub from_slot: u8,
    pub to_node: u32,
    pub to_slot: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaderGraphDoc {
    pub next_id: u32,
    pub nodes: Vec<ShaderGraphNode>,
    pub links: Vec<ShaderGraphLink>,
}

impl Default for ShaderGraphDoc {
    fn default() -> Self {
        Self {
            next_id: 4,
            nodes: vec![
                ShaderGraphNode {
                    id: 1,
                    pos: [40.0, 120.0],
                    kind: ShaderNodeKind::ScreenUv,
                },
                ShaderGraphNode {
                    id: 2,
                    pos: [240.0, 110.0],
                    kind: ShaderNodeKind::SceneColor,
                },
                ShaderGraphNode {
                    id: 3,
                    pos: [460.0, 120.0],
                    kind: ShaderNodeKind::PostFxOutput,
                },
            ],
            links: vec![
                ShaderGraphLink {
                    from_node: 1,
                    from_slot: 0,
                    to_node: 2,
                    to_slot: 0,
                },
                ShaderGraphLink {
                    from_node: 2,
                    from_slot: 0,
                    to_node: 3,
                    to_slot: 0,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ShaderStudioState {
    pub selected_pass: usize,
    pub show_api_docs: bool,
    pub show_paste_modal: bool,
    pub paste_buffer: String,
    pub status_toast: String,
    pub status_toast_ttl: f32,
    pub code_undo_stack: Vec<String>,
    pub code_redo_stack: Vec<String>,
    pub graph_pan: [f32; 2],
    pub pending_wire_from: Option<(u32, u8)>,
    pub cached_graph_pass: Option<usize>,
    pub cached_graph_json: String,
    pub graph: ShaderGraphDoc,
    pub cached_compile_hash: u64,
    pub cached_compile_ok: bool,
    pub cached_compile_err: String,
    pub cached_compile_err_line: Option<usize>,
}

fn node_title(kind: &ShaderNodeKind) -> &'static str {
    match kind {
        ShaderNodeKind::ScreenUv => "Screen UV",
        ShaderNodeKind::SceneColor => "Scene Color",
        ShaderNodeKind::SceneDepth => "Scene Depth",
        ShaderNodeKind::Time => "Time",
        ShaderNodeKind::Resolution => "Resolution",
        ShaderNodeKind::Param { .. } => "Shader Param",
        ShaderNodeKind::FisheyeUv { .. } => "Fisheye / Barrel UV",
        ShaderNodeKind::PixelateUv { .. } => "Pixelate UV",
        ShaderNodeKind::ChromaticAberration { .. } => "Chromatic Aberration",
        ShaderNodeKind::Vignette { .. } => "Vignette",
        ShaderNodeKind::FilmGrain { .. } => "Film Grain",
        ShaderNodeKind::ColorGrade { .. } => "Color Grade",
        ShaderNodeKind::Sharpen { .. } => "Unsharp Sharpen",
        ShaderNodeKind::BoxBlur { .. } => "Box Blur",
        ShaderNodeKind::Invert => "Invert Color",
        ShaderNodeKind::Grayscale => "Grayscale",
        ShaderNodeKind::Add { .. } => "Add",
        ShaderNodeKind::Multiply { .. } => "Multiply",
        ShaderNodeKind::Mix { .. } => "Mix / Lerp",
        ShaderNodeKind::PostFxOutput => "PostFX Output",
    }
}

fn node_header_color(kind: &ShaderNodeKind) -> Color32 {
    match kind {
        ShaderNodeKind::ScreenUv
        | ShaderNodeKind::SceneColor
        | ShaderNodeKind::SceneDepth
        | ShaderNodeKind::Time
        | ShaderNodeKind::Resolution
        | ShaderNodeKind::Param { .. } => Color32::from_rgb(38, 72, 118),
        ShaderNodeKind::FisheyeUv { .. }
        | ShaderNodeKind::PixelateUv { .. }
        | ShaderNodeKind::ChromaticAberration { .. }
        | ShaderNodeKind::Vignette { .. }
        | ShaderNodeKind::FilmGrain { .. } => Color32::from_rgb(30, 96, 108),
        ShaderNodeKind::ColorGrade { .. }
        | ShaderNodeKind::Sharpen { .. }
        | ShaderNodeKind::BoxBlur { .. }
        | ShaderNodeKind::Invert
        | ShaderNodeKind::Grayscale => Color32::from_rgb(112, 74, 34),
        ShaderNodeKind::Add { .. }
        | ShaderNodeKind::Multiply { .. }
        | ShaderNodeKind::Mix { .. } => Color32::from_rgb(84, 52, 114),
        ShaderNodeKind::PostFxOutput => Color32::from_rgb(34, 106, 62),
    }
}

fn node_inputs(kind: &ShaderNodeKind) -> &'static [&'static str] {
    match kind {
        ShaderNodeKind::ScreenUv
        | ShaderNodeKind::Time
        | ShaderNodeKind::Resolution
        | ShaderNodeKind::Param { .. } => &[],
        ShaderNodeKind::SceneColor | ShaderNodeKind::SceneDepth => &["UV"],
        ShaderNodeKind::FisheyeUv { .. } | ShaderNodeKind::PixelateUv { .. } => &["UV", "Amt"],
        ShaderNodeKind::ChromaticAberration { .. } => &["UV", "Amt"],
        ShaderNodeKind::Vignette { .. } | ShaderNodeKind::FilmGrain { .. } => &["Color", "Amt"],
        ShaderNodeKind::ColorGrade { .. } => &["Color"],
        ShaderNodeKind::Sharpen { .. } | ShaderNodeKind::BoxBlur { .. } => &["UV", "Amt"],
        ShaderNodeKind::Invert | ShaderNodeKind::Grayscale => &["Color"],
        ShaderNodeKind::Add { .. } | ShaderNodeKind::Multiply { .. } => &["A", "B"],
        ShaderNodeKind::Mix { .. } => &["A", "B", "T"],
        ShaderNodeKind::PostFxOutput => &["Color"],
    }
}

fn node_outputs(kind: &ShaderNodeKind) -> &'static [&'static str] {
    match kind {
        ShaderNodeKind::PostFxOutput => &[],
        ShaderNodeKind::ScreenUv
        | ShaderNodeKind::FisheyeUv { .. }
        | ShaderNodeKind::PixelateUv { .. } => &["UV"],
        ShaderNodeKind::SceneDepth
        | ShaderNodeKind::Time
        | ShaderNodeKind::Param { .. } => &["Val"],
        ShaderNodeKind::Resolution => &["Size"],
        _ => &["Color"],
    }
}

fn pin_color(label: &str) -> Color32 {
    match label {
        "UV" | "Size" => Color32::from_rgb(76, 188, 232),
        "Val" | "Amt" | "T" => Color32::from_rgb(184, 134, 245),
        _ => Color32::from_rgb(245, 192, 76),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WireType {
    Vec2,
    Vec3,
    Scalar,
}

fn output_wire_type(kind: &ShaderNodeKind) -> WireType {
    match kind {
        ShaderNodeKind::ScreenUv
        | ShaderNodeKind::FisheyeUv { .. }
        | ShaderNodeKind::PixelateUv { .. }
        | ShaderNodeKind::Resolution => WireType::Vec2,
        ShaderNodeKind::SceneDepth | ShaderNodeKind::Time | ShaderNodeKind::Param { .. } => {
            WireType::Scalar
        }
        _ => WireType::Vec3,
    }
}

fn fmt_f32(v: f32) -> String {
    if !v.is_finite() {
        return "0.0".to_string();
    }
    let s = format!("{:.5}", v);
    if s.contains('.') {
        let trimmed = s.trim_end_matches('0');
        if trimmed.ends_with('.') {
            format!("{}0", trimmed)
        } else {
            trimmed.to_string()
        }
    } else {
        format!("{}.0", s)
    }
}

struct GraphCompiler<'a> {
    nodes: HashMap<u32, &'a ShaderGraphNode>,
    links: &'a [ShaderGraphLink],
    emitted: HashMap<u32, (String, WireType)>,
    visiting: HashSet<u32>,
    lines: Vec<String>,
}

impl<'a> GraphCompiler<'a> {
    fn link_for(&self, to_node: u32, to_slot: u8) -> Option<u32> {
        self.links
            .iter()
            .find(|l| l.to_node == to_node && l.to_slot == to_slot)
            .map(|l| l.from_node)
    }

    fn coerce(&self, expr: &str, from: WireType, to: WireType) -> String {
        if from == to {
            return expr.to_string();
        }
        match (from, to) {
            (WireType::Scalar, WireType::Vec3) => format!("vec3<f32>({expr})"),
            (WireType::Scalar, WireType::Vec2) => format!("vec2<f32>({expr})"),
            (WireType::Vec3, WireType::Scalar) => {
                format!("dot({expr}, vec3<f32>(0.2126, 0.7152, 0.0722))")
            }
            (WireType::Vec3, WireType::Vec2) => format!("({expr}).xy"),
            (WireType::Vec2, WireType::Vec3) => format!("vec3<f32>({expr}, 0.0)"),
            (WireType::Vec2, WireType::Scalar) => format!("length({expr})"),
            _ => expr.to_string(),
        }
    }

    fn eval_input(&mut self, node_id: u32, slot: u8, want: WireType, fallback: &str) -> String {
        if let Some(src_id) = self.link_for(node_id, slot) {
            if let Some((var, ty)) = self.emit_node(src_id) {
                return self.coerce(&var, ty, want);
            }
        }
        fallback.to_string()
    }

    fn emit_node(&mut self, node_id: u32) -> Option<(String, WireType)> {
        if let Some(existing) = self.emitted.get(&node_id) {
            return Some(existing.clone());
        }
        if !self.visiting.insert(node_id) {
            return None;
        }
        let node = *self.nodes.get(&node_id)?;
        let vname = format!("n_{node_id}");
        let out_ty = output_wire_type(&node.kind);

        match &node.kind {
            ShaderNodeKind::ScreenUv => {
                self.lines.push(format!("    let {vname} = uv;"));
            }
            ShaderNodeKind::SceneColor => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                self.lines.push(format!(
                    "    let {vname} = sample_scene(clamp({in_uv}, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
            }
            ShaderNodeKind::SceneDepth => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                self.lines.push(format!(
                    "    let {vname} = linearize_depth(sample_depth(clamp({in_uv}, vec2<f32>(0.0), vec2<f32>(1.0))));"
                ));
            }
            ShaderNodeKind::Time => {
                self.lines.push(format!("    let {vname} = u_fx.time_info.x;"));
            }
            ShaderNodeKind::Resolution => {
                self.lines.push(format!("    let {vname} = u_fx.resolution.xy;"));
            }
            ShaderNodeKind::Param { index } => {
                let idx = (*index).min(7);
                let field = match idx {
                    0 => "u_fx.params0.x",
                    1 => "u_fx.params0.y",
                    2 => "u_fx.params0.z",
                    3 => "u_fx.params0.w",
                    4 => "u_fx.params1.x",
                    5 => "u_fx.params1.y",
                    6 => "u_fx.params1.z",
                    _ => "u_fx.params1.w",
                };
                self.lines.push(format!("    let {vname} = {field};"));
            }
            ShaderNodeKind::FisheyeUv { strength } => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                let def_s = fmt_f32(*strength);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_s);
                self.lines.push(format!(
                    "    let {vname}_asp = u_fx.resolution.x / max(u_fx.resolution.y, 1.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_p = ({in_uv}) * 2.0 - vec2<f32>(1.0, 1.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_pa = vec2<f32>({vname}_p.x * {vname}_asp, {vname}_p.y);"
                ));
                self.lines.push(format!(
                    "    let {vname}_rn2 = dot({vname}_pa, {vname}_pa) / ({vname}_asp * {vname}_asp + 1.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_k = clamp({in_amt}, -0.65, 0.85);"
                ));
                self.lines.push(format!(
                    "    let {vname}_d = (1.0 + {vname}_k * {vname}_rn2) / (1.0 + max({vname}_k, 0.0));"
                ));
                self.lines.push(format!(
                    "    let {vname} = clamp(vec2<f32>(0.5, 0.5) + {vname}_p * 0.5 * {vname}_d, vec2<f32>(0.0), vec2<f32>(1.0));"
                ));
            }
            ShaderNodeKind::PixelateUv { pixels } => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                let def_p = fmt_f32(*pixels);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_p);
                self.lines.push(format!(
                    "    let {vname}_s = max({in_amt}, 8.0);"
                ));
                self.lines.push(format!(
                    "    let {vname} = (floor(({in_uv}) * {vname}_s) + vec2<f32>(0.5)) / {vname}_s;"
                ));
            }
            ShaderNodeKind::ChromaticAberration { amount, start_offset } => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                let def_a = fmt_f32(*amount);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_a);
                let st = fmt_f32(*start_offset);
                self.lines.push(format!(
                    "    let {vname}_c = ({in_uv}) - vec2<f32>(0.5, 0.5);"
                ));
                self.lines.push(format!(
                    "    let {vname}_m = smoothstep({st}, 1.0, length({vname}_c) * 1.4142135);"
                ));
                self.lines.push(format!(
                    "    let {vname}_sh = {vname}_c * (clamp({in_amt}, 0.0, 2.0) * 0.015 * {vname}_m);"
                ));
                self.lines.push(format!(
                    "    let {vname}_r = sample_scene(clamp(({in_uv}) + {vname}_sh, vec2<f32>(0.0), vec2<f32>(1.0))).r;"
                ));
                self.lines.push(format!(
                    "    let {vname}_g = sample_scene(clamp(({in_uv}), vec2<f32>(0.0), vec2<f32>(1.0))).g;"
                ));
                self.lines.push(format!(
                    "    let {vname}_b = sample_scene(clamp(({in_uv}) - {vname}_sh, vec2<f32>(0.0), vec2<f32>(1.0))).b;"
                ));
                self.lines.push(format!(
                    "    let {vname} = vec3<f32>({vname}_r, {vname}_g, {vname}_b);"
                ));
            }
            ShaderNodeKind::Vignette { intensity, roundness } => {
                let in_col = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                let def_i = fmt_f32(*intensity);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_i);
                let rnd = fmt_f32(*roundness);
                self.lines.push(format!(
                    "    let {vname}_asp = u_fx.resolution.x / max(u_fx.resolution.y, 1.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_p = (uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(mix(1.0, {vname}_asp, {rnd}), 1.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_r2 = dot({vname}_p, {vname}_p);"
                ));
                self.lines.push(format!(
                    "    let {vname}_v = clamp(1.0 - clamp({in_amt}, 0.0, 2.0) * {vname}_r2 * 1.4, 0.02, 1.0);"
                ));
                self.lines.push(format!("    let {vname} = ({in_col}) * {vname}_v;"));
            }
            ShaderNodeKind::FilmGrain { amount, size } => {
                let in_col = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                let def_a = fmt_f32(*amount);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_a);
                let sz = fmt_f32(size.clamp(0.5, 4.0));
                self.lines.push(format!(
                    "    let {vname}_t = floor(u_fx.time_info.x * 24.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_s = floor(uv * u_fx.resolution.xy / {sz}) + vec2<f32>({vname}_t * 17.3, {vname}_t * 31.7);"
                ));
                self.lines.push(format!(
                    "    let {vname}_n = fract(sin(dot({vname}_s, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;"
                ));
                self.lines.push(format!(
                    "    let {vname} = max(({in_col}) + vec3<f32>({vname}_n * clamp({in_amt}, 0.0, 1.0) * 0.18), vec3<f32>(0.0));"
                ));
            }
            ShaderNodeKind::ColorGrade { saturation, contrast, tint } => {
                let in_col = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                let sat = fmt_f32(*saturation);
                let con = fmt_f32(*contrast);
                let tr = fmt_f32(tint[0]);
                let tg = fmt_f32(tint[1]);
                let tb = fmt_f32(tint[2]);
                self.lines.push(format!(
                    "    let {vname}_c0 = max(({in_col}) * vec3<f32>({tr}, {tg}, {tb}), vec3<f32>(0.0));"
                ));
                self.lines.push(format!(
                    "    let {vname}_c1 = vec3<f32>(0.18) * pow(max({vname}_c0 * 5.5555556, vec3<f32>(1e-5)), vec3<f32>({con}));"
                ));
                self.lines.push(format!(
                    "    let {vname}_l = dot({vname}_c1, vec3<f32>(0.2126, 0.7152, 0.0722));"
                ));
                self.lines.push(format!(
                    "    let {vname} = max(mix(vec3<f32>({vname}_l), {vname}_c1, {sat}), vec3<f32>(0.0));"
                ));
            }
            ShaderNodeKind::Sharpen { strength } => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                let def_s = fmt_f32(*strength);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_s);
                self.lines.push(format!(
                    "    let {vname}_tx = u_fx.resolution.zw;"
                ));
                self.lines.push(format!(
                    "    let {vname}_c = sample_scene(clamp({in_uv}, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_n0 = sample_scene(clamp(({in_uv}) + vec2<f32>({vname}_tx.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_n1 = sample_scene(clamp(({in_uv}) - vec2<f32>({vname}_tx.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_n2 = sample_scene(clamp(({in_uv}) + vec2<f32>(0.0, {vname}_tx.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_n3 = sample_scene(clamp(({in_uv}) - vec2<f32>(0.0, {vname}_tx.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname} = max({vname}_c + ({vname}_c - ({vname}_n0 + {vname}_n1 + {vname}_n2 + {vname}_n3) * 0.25) * clamp({in_amt}, 0.0, 2.0), vec3<f32>(0.0));"
                ));
            }
            ShaderNodeKind::BoxBlur { radius } => {
                let in_uv = self.eval_input(node_id, 0, WireType::Vec2, "uv");
                let def_r = fmt_f32(*radius);
                let in_amt = self.eval_input(node_id, 1, WireType::Scalar, &def_r);
                self.lines.push(format!(
                    "    let {vname}_o = u_fx.resolution.zw * clamp({in_amt}, 0.0, 8.0);"
                ));
                self.lines.push(format!(
                    "    let {vname}_0 = sample_scene(clamp(({in_uv}) + vec2<f32>({vname}_o.x, {vname}_o.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_1 = sample_scene(clamp(({in_uv}) + vec2<f32>(-{vname}_o.x, {vname}_o.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_2 = sample_scene(clamp(({in_uv}) + vec2<f32>({vname}_o.x, -{vname}_o.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname}_3 = sample_scene(clamp(({in_uv}) + vec2<f32>(-{vname}_o.x, -{vname}_o.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;"
                ));
                self.lines.push(format!(
                    "    let {vname} = ({vname}_0 + {vname}_1 + {vname}_2 + {vname}_3) * 0.25;"
                ));
            }
            ShaderNodeKind::Invert => {
                let in_col = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                self.lines.push(format!(
                    "    let {vname} = max(vec3<f32>(1.0) - ({in_col}), vec3<f32>(0.0));"
                ));
            }
            ShaderNodeKind::Grayscale => {
                let in_col = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                self.lines.push(format!(
                    "    let {vname} = vec3<f32>(dot({in_col}, vec3<f32>(0.2126, 0.7152, 0.0722)));"
                ));
            }
            ShaderNodeKind::Add { bias } => {
                let a = self.eval_input(node_id, 0, WireType::Vec3, "vec3<f32>(0.0)");
                let def_b = format!("vec3<f32>({})", fmt_f32(*bias));
                let b = self.eval_input(node_id, 1, WireType::Vec3, &def_b);
                self.lines.push(format!("    let {vname} = ({a}) + ({b});"));
            }
            ShaderNodeKind::Multiply { factor } => {
                let a = self.eval_input(node_id, 0, WireType::Vec3, "vec3<f32>(1.0)");
                let def_b = format!("vec3<f32>({})", fmt_f32(*factor));
                let b = self.eval_input(node_id, 1, WireType::Vec3, &def_b);
                self.lines.push(format!("    let {vname} = ({a}) * ({b});"));
            }
            ShaderNodeKind::Mix { factor } => {
                let a = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                let b = self.eval_input(node_id, 1, WireType::Vec3, "vec3<f32>(0.0)");
                let def_t = fmt_f32(*factor);
                let t = self.eval_input(node_id, 2, WireType::Scalar, &def_t);
                self.lines.push(format!(
                    "    let {vname} = mix(({a}), ({b}), clamp({t}, 0.0, 1.0));"
                ));
            }
            ShaderNodeKind::PostFxOutput => {
                let c = self.eval_input(node_id, 0, WireType::Vec3, "sample_scene(uv).rgb");
                self.lines.push(format!("    let {vname} = {c};"));
            }
        }

        self.visiting.remove(&node_id);
        self.emitted.insert(node_id, (vname.clone(), out_ty));
        Some((vname, out_ty))
    }
}

pub fn compile_shader_graph_to_wgsl(doc: &ShaderGraphDoc) -> String {
    let out_node_id = doc
        .nodes
        .iter()
        .find(|n| matches!(n.kind, ShaderNodeKind::PostFxOutput))
        .map(|n| n.id);
    let Some(out_id) = out_node_id else {
        return bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string();
    };
    let mut compiler = GraphCompiler {
        nodes: doc.nodes.iter().map(|n| (n.id, n)).collect(),
        links: &doc.links,
        emitted: HashMap::new(),
        visiting: HashSet::new(),
        lines: Vec::new(),
    };
    let out_expr = compiler
        .emit_node(out_id)
        .map(|(v, _)| v)
        .unwrap_or_else(|| "sample_scene(uv).rgb".to_string());
    let mut wgsl = String::from("fn postfx_main(uv: vec2<f32>) -> vec4<f32> {\n");
    for line in &compiler.lines {
        wgsl.push_str(line);
        wgsl.push('\n');
    }
    wgsl.push_str(&format!("    return vec4<f32>({out_expr}, 1.0);\n}}\n"));
    wgsl
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn render_center_shader_editor(studio: &mut BbeStudioUi, ui: &mut egui::Ui, rect: Rect) {
    let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.1);
    if studio.shader_studio.status_toast_ttl > 0.0 {
        studio.shader_studio.status_toast_ttl = (studio.shader_studio.status_toast_ttl - dt).max(0.0);
        if studio.shader_studio.status_toast_ttl == 0.0 {
            studio.shader_studio.status_toast.clear();
        } else {
            ui.ctx().request_repaint();
        }
    }

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let ui = &mut child;
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), Palette::BG_DEEP);

    if studio.scene.post_process.custom_passes.is_empty() {
        studio
            .scene
            .post_process
            .custom_passes
            .push(CustomPostFxRef {
                name: "PostFX_1".to_string(),
                shader_path: String::new(),
                wgsl_code: bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string(),
                enabled: false,
                params: [0.0; 16],
                use_graph: false,
                shader_graph_json: None,
            });
    }

    let pass_count = studio.scene.post_process.custom_passes.len();
    if studio.shader_studio.selected_pass >= pass_count {
        studio.shader_studio.selected_pass = pass_count.saturating_sub(1);
    }

    let sidebar_w = (rect.width() * 0.24).clamp(176.0, 236.0);
    let sidebar_rect = Rect::from_min_size(rect.min, vec2(sidebar_w, rect.height()));
    let main_rect = Rect::from_min_max(pos2(sidebar_rect.right() + 1.0, rect.top()), rect.max);

    ui.painter()
        .rect_filled(sidebar_rect, CornerRadius::same(6), Palette::BG_PANEL);
    ui.painter().line_segment(
        [
            pos2(sidebar_rect.right(), rect.top()),
            pos2(sidebar_rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, Palette::BORDER),
    );

    let mut add_new_pass = false;
    let mut duplicate_idx: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;
    let mut move_up_idx: Option<usize> = None;
    let mut move_down_idx: Option<usize> = None;
    let mut changed = false;

    let mut side_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(sidebar_rect.shrink(6.0))
            .layout(Layout::top_down(Align::LEFT)),
    );
    side_ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}  SHADERS", icons::SPARKLES))
                .size(10.5)
                .strong()
                .color(Palette::TEXT_SECONDARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} New", icons::PLUS))
                            .size(10.0)
                            .color(Color32::WHITE),
                    )
                    .fill(Palette::BG_ACTIVE)
                    .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Create new shader pass")
                .clicked()
            {
                add_new_pass = true;
            }
        });
    });
    side_ui.add_space(6.0);

    let list_h = (sidebar_rect.height() - 78.0).max(90.0);
    ScrollArea::vertical()
        .id_salt("shader_studio_pass_list")
        .max_height(list_h)
        .show(&mut side_ui, |ui| {
            let total = studio.scene.post_process.custom_passes.len();
            for i in 0..total {
                let is_sel = studio.shader_studio.selected_pass == i;
                Frame::new()
                    .fill(if is_sel { Palette::BG_ACTIVE } else { Color32::TRANSPARENT })
                    .stroke(if is_sel {
                        Stroke::new(1.0_f32, Palette::ACCENT)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(5, 3))
                    .show(ui, |ui| {
                        ui.set_height(20.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let enabled = studio.scene.post_process.custom_passes[i].enabled;
                            let eye_icon = if enabled { icons::EYE } else { icons::EYE_OFF };
                            let eye_col = if enabled {
                                Color32::from_rgb(110, 220, 145)
                            } else {
                                Palette::TEXT_MUTED
                            };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(eye_icon).size(10.5).color(eye_col))
                                        .frame(false),
                                )
                                .on_hover_text("Toggle pass enabled")
                                .clicked()
                            {
                                studio.scene.post_process.custom_passes[i].enabled = !enabled;
                                changed = true;
                            }
                            let is_graph = studio.scene.post_process.custom_passes[i].use_graph;
                            let file_icon = if is_graph {
                                icons::GIT_BRANCH
                            } else {
                                icons::FILE_CODE_2
                            };
                            let icon_col = if is_graph {
                                Color32::from_rgb(199, 146, 234)
                            } else {
                                Color32::from_rgb(100, 210, 255)
                            };
                            ui.label(RichText::new(file_icon).size(10.5).color(icon_col));
                            let fname = shader_file_display_name(
                                &studio.scene.post_process.custom_passes[i],
                            );
                            let name_resp = ui.add(
                                egui::Label::new(
                                    RichText::new(fname)
                                        .size(10.5)
                                        .color(if enabled {
                                            Color32::WHITE
                                        } else {
                                            Palette::TEXT_MUTED
                                        }),
                                )
                                .truncate()
                                .sense(Sense::click()),
                            );
                            if name_resp.clicked() {
                                studio.shader_studio.selected_pass = i;
                                studio.shader_studio.pending_wire_from = None;
                                studio.shader_studio.code_undo_stack.clear();
                                studio.shader_studio.code_redo_stack.clear();
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.menu_button(
                                    RichText::new("⋯")
                                        .size(10.5)
                                        .color(Palette::TEXT_MUTED),
                                    |ui| {
                                        if i > 0 && ui.button(format!("{} Move Up", icons::CHEVRON_UP)).clicked() {
                                            move_up_idx = Some(i);
                                            ui.close_menu();
                                        }
                                        if i + 1 < total && ui.button(format!("{} Move Down", icons::CHEVRON_DOWN)).clicked() {
                                            move_down_idx = Some(i);
                                            ui.close_menu();
                                        }
                                        if ui.button(format!("{} Duplicate", icons::COPY)).clicked() {
                                            duplicate_idx = Some(i);
                                            ui.close_menu();
                                        }
                                        if total > 1 && ui.button(format!("{} Delete", icons::TRASH_2)).clicked() {
                                            delete_idx = Some(i);
                                            ui.close_menu();
                                        }
                                    },
                                );
                            });
                        });
                    });
                    ui.add_space(2.0);
            }
        });

    side_ui.add_space(6.0);
    Frame::new()
        .fill(Palette::BG_DEEP)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 5))
        .show(&mut side_ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "{} Custom variables & sliders live in Properties -> Post-Process.",
                    icons::SLIDERS_HORIZONTAL
                ))
                .size(9.5)
                .color(Palette::TEXT_MUTED),
            );
        });

    if add_new_pass {
        let n = studio.scene.post_process.custom_passes.len() + 1;
        studio
            .scene
            .post_process
            .custom_passes
            .push(CustomPostFxRef {
                name: format!("PostFX_{n}"),
                shader_path: String::new(),
                wgsl_code: bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string(),
                enabled: true,
                params: [0.0; 16],
                use_graph: false,
                shader_graph_json: None,
            });
        studio.shader_studio.selected_pass = studio.scene.post_process.custom_passes.len() - 1;
        studio.shader_studio.cached_graph_pass = None;
        studio.shader_studio.code_undo_stack.clear();
        studio.shader_studio.code_redo_stack.clear();
        changed = true;
    } else if let Some(i) = duplicate_idx {
        if let Some(mut cloned) = studio.scene.post_process.custom_passes.get(i).cloned() {
            cloned.name = format!("{}_Copy", cloned.name);
            studio.scene.post_process.custom_passes.insert(i + 1, cloned);
            studio.shader_studio.selected_pass = i + 1;
            studio.shader_studio.cached_graph_pass = None;
            changed = true;
        }
    } else if let Some(i) = delete_idx {
        if studio.scene.post_process.custom_passes.len() > 1 {
            studio.scene.post_process.custom_passes.remove(i);
            studio.shader_studio.selected_pass = studio
                .shader_studio
                .selected_pass
                .min(studio.scene.post_process.custom_passes.len() - 1);
            studio.shader_studio.cached_graph_pass = None;
            changed = true;
        }
    } else if let Some(i) = move_up_idx {
        if i > 0 {
            studio.scene.post_process.custom_passes.swap(i - 1, i);
            studio.shader_studio.selected_pass = i - 1;
            studio.shader_studio.cached_graph_pass = None;
            changed = true;
        }
    } else if let Some(i) = move_down_idx {
        if i + 1 < studio.scene.post_process.custom_passes.len() {
            studio.scene.post_process.custom_passes.swap(i, i + 1);
            studio.shader_studio.selected_pass = i + 1;
            studio.shader_studio.cached_graph_pass = None;
            changed = true;
        }
    }

    let sel_idx = studio.shader_studio.selected_pass;
    let mut main_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(main_rect.shrink(6.0))
            .layout(Layout::top_down(Align::LEFT)),
    );

    let mut close_shader_mode = false;
    let pass_name_before = studio.scene.post_process.custom_passes[sel_idx].name.clone();
    let pass_wgsl_hash = hash_str(&studio.scene.post_process.custom_passes[sel_idx].wgsl_code);
    if studio.shader_studio.cached_compile_hash != pass_wgsl_hash {
        let pass = &studio.scene.post_process.custom_passes[sel_idx];
        let spec = bbe_renderer::CustomPostFxPassSpec {
            name: pass.name.clone(),
            wgsl: pass.wgsl_code.clone(),
            enabled: true,
            params: [0.0; 16],
        };
        match bbe_renderer::validate_custom_postfx_wgsl(&spec) {
            Ok(_) => {
                studio.shader_studio.cached_compile_ok = true;
                studio.shader_studio.cached_compile_err.clear();
                studio.shader_studio.cached_compile_err_line = None;
            }
            Err(err) => {
                studio.shader_studio.cached_compile_ok = false;
                let (err_ln, short_msg) = extract_wgsl_error_line_and_summary(&err, &spec.wgsl);
                studio.shader_studio.cached_compile_err_line = err_ln;
                studio.shader_studio.cached_compile_err = short_msg;
            }
        }
        studio.shader_studio.cached_compile_hash = pass_wgsl_hash;
    }
    if studio.shader_studio.cached_compile_ok {
        let pass_name = &studio.scene.post_process.custom_passes[sel_idx].name;
        if let Some(gpu_err) = studio.custom_postfx_errors.get(pass_name) {
            studio.shader_studio.cached_compile_ok = false;
            studio.shader_studio.cached_compile_err = format!("GPU pipeline error: {gpu_err}");
        }
    }

    main_ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let pass = &mut studio.scene.post_process.custom_passes[sel_idx];
        let ext = if pass.use_graph { ".sgraph" } else { ".wgsl" };
        ui.add_sized(
            vec2(118.0, 22.0),
            TextEdit::singleline(&mut pass.name).font(FontId::proportional(11.5)),
        );
        ui.label(
            RichText::new(ext)
                .size(10.5)
                .monospace()
                .color(if pass.use_graph {
                    Color32::from_rgb(199, 146, 234)
                } else {
                    Color32::from_rgb(100, 210, 255)
                }),
        );
        if pass.name != pass_name_before {
            changed = true;
        }
        ui.add_space(4.0);
        if ui
            .add(
                egui::Button::new(
                    RichText::new(format!("{} Code", icons::CODE_2))
                        .size(10.5)
                        .color(if !pass.use_graph {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_MUTED
                        }),
                )
                .fill(if !pass.use_graph {
                    Palette::BG_ACTIVE
                } else {
                    Palette::BG_SURFACE
                })
                .corner_radius(CornerRadius::same(4)),
            )
            .clicked()
            && pass.use_graph
        {
            pass.use_graph = false;
            changed = true;
        }
        if ui
            .add(
                egui::Button::new(
                    RichText::new(format!("{} Graph", icons::GIT_BRANCH))
                        .size(10.5)
                        .color(if pass.use_graph {
                            Color32::WHITE
                        } else {
                            Palette::TEXT_MUTED
                        }),
                )
                .fill(if pass.use_graph {
                    Palette::BG_ACTIVE
                } else {
                    Palette::BG_SURFACE
                })
                .corner_radius(CornerRadius::same(4)),
            )
            .clicked()
            && !pass.use_graph
        {
            pass.use_graph = true;
            studio.shader_studio.cached_graph_pass = None;
            changed = true;
        }
        ui.add_space(4.0);
        if studio.shader_studio.cached_compile_ok {
            ui.label(
                RichText::new(format!("{} OK", icons::CHECK))
                    .size(10.5)
                    .strong()
                    .color(Color32::from_rgb(80, 215, 125)),
            );
        } else {
            ui.label(
                RichText::new(format!("{} ERR", icons::X))
                    .size(10.5)
                    .strong()
                    .color(Color32::from_rgb(245, 95, 95)),
            );
        }
        if !studio.shader_studio.status_toast.is_empty() {
            ui.label(
                RichText::new(&studio.shader_studio.status_toast)
                    .size(10.0)
                    .color(Color32::from_rgb(130, 210, 255)),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(icons::X)
                            .size(11.5)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Close Shader Studio")
                .clicked()
            {
                close_shader_mode = true;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Docs", icons::BOOKMARK))
                            .size(10.5)
                            .color(if studio.shader_studio.show_api_docs {
                                Color32::WHITE
                            } else {
                                Palette::TEXT_PRIMARY
                            }),
                    )
                    .fill(if studio.shader_studio.show_api_docs {
                        Palette::BG_ACTIVE
                    } else {
                        Palette::BG_SURFACE
                    })
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Open copyable Shader API Docs for AI & learning")
                .clicked()
            {
                studio.shader_studio.show_api_docs = !studio.shader_studio.show_api_docs;
            }
        });
    });

    if !studio.shader_studio.cached_compile_ok && !studio.shader_studio.cached_compile_err.is_empty() {
        main_ui.add_space(2.0);
        let prefix = match studio.shader_studio.cached_compile_err_line {
            Some(ln) => format!("Line {ln}: "),
            None => String::new(),
        };
        let short_diag = format!("{prefix}{}", studio.shader_studio.cached_compile_err);
        Frame::new()
            .fill(Color32::from_rgb(42, 16, 18))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(165, 55, 55)))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::symmetric(6, 2))
            .show(&mut main_ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&short_diag)
                            .size(9.5)
                            .monospace()
                            .color(Color32::from_rgb(255, 165, 165)),
                    )
                    .truncate(),
                )
                .on_hover_text(&short_diag);
            });
    }

    main_ui.add_space(4.0);

    if studio.shader_studio.show_api_docs {
        Frame::new()
            .fill(Color32::from_rgb(14, 16, 22))
            .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 6))
            .show(&mut main_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} Shader API Reference (AI & Learning)", icons::BOOKMARK))
                            .size(11.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{} Copy Docs for AI", icons::CLIPBOARD_COPY))
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Palette::BG_ACTIVE)
                                .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(bbe_renderer::CUSTOM_POSTFX_API_DOCS.to_string());
                            studio.shader_studio.status_toast = "Copied full docs!".to_string();
                            studio.shader_studio.status_toast_ttl = 2.5;
                        }
                    });
                });
                ui.add_space(4.0);
                ScrollArea::vertical()
                    .id_salt("shader_studio_api_docs")
                    .max_height(165.0)
                    .show(ui, |ui| {
                        let mut docs_ro = bbe_renderer::CUSTOM_POSTFX_API_DOCS;
                        ui.add(
                            TextEdit::multiline(&mut docs_ro)
                                .font(FontId::monospace(10.0))
                                .desired_width(f32::INFINITY)
                                .frame(false),
                        );
                    });
            });
        main_ui.add_space(4.0);
    }

    let use_graph = studio.scene.post_process.custom_passes[sel_idx].use_graph;
    if !use_graph {
        main_ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let pass = &mut studio.scene.post_process.custom_passes[sel_idx];
            let editor_id = egui::Id::new(("shader_studio_wgsl_edit", sel_idx));

            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Select All", icons::CHECK_SQUARE))
                            .size(10.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Select all WGSL code")
                .clicked()
            {
                let char_len = pass.wgsl_code.chars().count();
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), editor_id)
                    .unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(char_len),
                )));
                state.store(ui.ctx(), editor_id);
                ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                studio.shader_studio.status_toast = "Selected all".to_string();
                studio.shader_studio.status_toast_ttl = 1.5;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Copy", icons::CLIPBOARD_COPY))
                            .size(10.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Copy entire WGSL shader to clipboard")
                .clicked()
            {
                ui.ctx().copy_text(pass.wgsl_code.clone());
                studio.shader_studio.status_toast = "Copied WGSL!".to_string();
                studio.shader_studio.status_toast_ttl = 2.0;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Paste", icons::CLIPBOARD_PASTE))
                            .size(10.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Open touch-friendly Paste / Replace popup")
                .clicked()
            {
                studio.shader_studio.show_paste_modal = !studio.shader_studio.show_paste_modal;
                studio.shader_studio.paste_buffer.clear();
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Cut", icons::SCISSORS))
                            .size(10.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Copy code and reset to passthrough")
                .clicked()
            {
                studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                studio.shader_studio.code_redo_stack.clear();
                ui.ctx().copy_text(pass.wgsl_code.clone());
                pass.wgsl_code = bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string();
                studio.shader_studio.status_toast = "Cut to clipboard".to_string();
                studio.shader_studio.status_toast_ttl = 2.0;
                changed = true;
            }
            let can_undo = !studio.shader_studio.code_undo_stack.is_empty();
            if ui
                .add_enabled(
                    can_undo,
                    egui::Button::new(RichText::new(icons::UNDO_2).size(11.0))
                        .fill(Palette::BG_SURFACE)
                        .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Undo shader edit")
                .clicked()
            {
                if let Some(prev) = studio.shader_studio.code_undo_stack.pop() {
                    studio.shader_studio.code_redo_stack.push(pass.wgsl_code.clone());
                    pass.wgsl_code = prev;
                    changed = true;
                }
            }
            let can_redo = !studio.shader_studio.code_redo_stack.is_empty();
            if ui
                .add_enabled(
                    can_redo,
                    egui::Button::new(RichText::new(icons::REDO_2).size(11.0))
                        .fill(Palette::BG_SURFACE)
                        .corner_radius(CornerRadius::same(4)),
                )
                .on_hover_text("Redo shader edit")
                .clicked()
            {
                if let Some(next) = studio.shader_studio.code_redo_stack.pop() {
                    studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                    pass.wgsl_code = next;
                    changed = true;
                }
            }
            ui.separator();
            let param_snippet = concat!("/", "/ @param 0 Strength 0.5 0.0 2.0\n");
            for (lbl, snippet) in [
                ("+ @param", param_snippet),
                ("sample_scene", "sample_scene(uv)"),
                ("sample_depth", "linearize_depth(sample_depth(uv))"),
                ("sample_normal", "sample_normal(uv)"),
                ("time", "u_fx.time_info.x"),
                ("params0", "u_fx.params0"),
            ] {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(lbl).size(9.5).monospace().color(Color32::from_rgb(175, 205, 240)),
                        )
                        .fill(Color32::from_rgb(22, 26, 36))
                        .corner_radius(CornerRadius::same(3)),
                    )
                    .clicked()
                {
                    studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                    studio.shader_studio.code_redo_stack.clear();
                    if lbl == "+ @param" {
                        pass.wgsl_code = format!("{snippet}{}", pass.wgsl_code);
                    } else {
                        pass.wgsl_code.push_str(snippet);
                    }
                    changed = true;
                }
            }
        });

        if studio.shader_studio.show_paste_modal {
            main_ui.add_space(4.0);
            Frame::new()
                .fill(Color32::from_rgb(18, 22, 30))
                .stroke(Stroke::new(1.0_f32, Palette::ACCENT))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(6))
                .show(&mut main_ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} Paste WGSL Code", icons::CLIPBOARD_PASTE))
                                .size(10.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(icons::X).clicked() {
                                studio.shader_studio.show_paste_modal = false;
                            }
                        });
                    });
                    ui.add(
                        TextEdit::multiline(&mut studio.shader_studio.paste_buffer)
                            .hint_text("Long-press here and tap Paste (or Ctrl+V)...")
                            .font(FontId::monospace(10.5))
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        let pass = &mut studio.scene.post_process.custom_passes[sel_idx];
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{} Replace All", icons::CHECK))
                                        .size(10.5)
                                        .color(Color32::WHITE),
                                )
                                .fill(Palette::BG_ACTIVE)
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                            && !studio.shader_studio.paste_buffer.trim().is_empty()
                        {
                            studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                            studio.shader_studio.code_redo_stack.clear();
                            pass.wgsl_code = studio.shader_studio.paste_buffer.clone();
                            studio.shader_studio.paste_buffer.clear();
                            studio.shader_studio.show_paste_modal = false;
                            studio.shader_studio.status_toast = "Replaced shader code!".to_string();
                            studio.shader_studio.status_toast_ttl = 2.0;
                            changed = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{} Append", icons::PLUS))
                                        .size(10.5)
                                        .color(Palette::TEXT_PRIMARY),
                                )
                                .fill(Palette::BG_SURFACE)
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                            && !studio.shader_studio.paste_buffer.trim().is_empty()
                        {
                            studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                            studio.shader_studio.code_redo_stack.clear();
                            pass.wgsl_code.push('\n');
                            pass.wgsl_code.push_str(&studio.shader_studio.paste_buffer);
                            studio.shader_studio.paste_buffer.clear();
                            studio.shader_studio.show_paste_modal = false;
                            changed = true;
                        }
                    });
                });
        }

        main_ui.add_space(4.0);
        let avail = main_ui.available_size();
        Frame::new()
            .fill(Color32::from_rgb(10, 12, 16))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(4, 4))
            .show(&mut main_ui, |ui| {
                let err_line = studio.shader_studio.cached_compile_err_line;
                let editor_id = egui::Id::new(("shader_studio_wgsl_edit", sel_idx));
                ScrollArea::vertical()
                    .id_salt("shader_studio_code_scroll")
                    .auto_shrink([false, false])
                    .drag_to_scroll(true)
                    .show(ui, |ui| {
                        let pass = &mut studio.scene.post_process.custom_passes[sel_idx];
                        let line_count = pass.wgsl_code.split('\n').count().max(1);
                        let mut gutter_job = egui::text::LayoutJob::default();
                        for ln in 1..=line_count {
                            let is_err_ln = err_line == Some(ln);
                            gutter_job.append(
                                &format!("{ln:>3}\n"),
                                0.0,
                                egui::text::TextFormat {
                                    font_id: FontId::monospace(11.5),
                                    color: if is_err_ln {
                                        Color32::from_rgb(255, 90, 90)
                                    } else {
                                        Color32::from_rgb(84, 94, 112)
                                    },
                                    ..Default::default()
                                },
                            );
                        }
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add(egui::Label::new(gutter_job).selectable(false));
                            let mut layouter =
                                |ui: &egui::Ui, buf: &str, wrap_width: f32| {
                                    let job = highlight_wgsl_layout_job(buf, wrap_width, err_line);
                                    ui.fonts(|f| f.layout_job(job))
                                };
                            let code_before = pass.wgsl_code.clone();
                            let te_resp = ui.add_sized(
                                vec2((avail.x - 46.0).max(160.0), (avail.y - 16.0).max(180.0)),
                                TextEdit::multiline(&mut pass.wgsl_code)
                                    .id(editor_id)
                                    .code_editor()
                                    .frame(false)
                                    .layouter(&mut layouter)
                                    .desired_width(f32::INFINITY),
                            );
                            studio.shader_editor_focused = te_resp.has_focus();
                            if te_resp.changed() {
                                if studio.shader_studio.code_undo_stack.len() > 40 {
                                    studio.shader_studio.code_undo_stack.remove(0);
                                }
                                studio.shader_studio.code_undo_stack.push(code_before);
                                studio.shader_studio.code_redo_stack.clear();
                                changed = true;
                            }
                            te_resp.context_menu(|ui| {
                                if ui
                                    .button(format!("{} Select All", icons::CHECK_SQUARE))
                                    .clicked()
                                {
                                    let char_len = pass.wgsl_code.chars().count();
                                    if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), editor_id) {
                                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                            egui::text::CCursor::new(0),
                                            egui::text::CCursor::new(char_len),
                                        )));
                                        state.store(ui.ctx(), editor_id);
                                    }
                                    ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                                    ui.close_menu();
                                }
                                if ui
                                    .button(format!("{} Copy All", icons::CLIPBOARD_COPY))
                                    .clicked()
                                {
                                    ui.ctx().copy_text(pass.wgsl_code.clone());
                                    studio.shader_studio.status_toast = "Copied WGSL!".to_string();
                                    studio.shader_studio.status_toast_ttl = 2.0;
                                    ui.close_menu();
                                }
                                if ui
                                    .button(format!("{} Paste / Replace...", icons::CLIPBOARD_PASTE))
                                    .clicked()
                                {
                                    studio.shader_studio.show_paste_modal = true;
                                    studio.shader_studio.paste_buffer.clear();
                                    ui.close_menu();
                                }
                                if ui
                                    .button(format!("{} Cut All", icons::SCISSORS))
                                    .clicked()
                                {
                                    studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                                    ui.ctx().copy_text(pass.wgsl_code.clone());
                                    pass.wgsl_code =
                                        bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string();
                                    changed = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .button(format!("{} Reset to Passthrough", icons::REFRESH_CW))
                                    .clicked()
                                {
                                    studio.shader_studio.code_undo_stack.push(pass.wgsl_code.clone());
                                    pass.wgsl_code =
                                        bbe_renderer::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string();
                                    changed = true;
                                    ui.close_menu();
                                }
                            });
                        });
                    });
            });
    } else {
        let json_opt = studio.scene.post_process.custom_passes[sel_idx]
            .shader_graph_json
            .clone()
            .unwrap_or_default();
        if studio.shader_studio.cached_graph_pass != Some(sel_idx)
            || studio.shader_studio.cached_graph_json != json_opt
        {
            studio.shader_studio.graph = if json_opt.trim().is_empty() {
                ShaderGraphDoc::default()
            } else {
                serde_json::from_str(&json_opt).unwrap_or_default()
            };
            studio.shader_studio.cached_graph_pass = Some(sel_idx);
            studio.shader_studio.cached_graph_json = json_opt;
        }

        let mut graph_dirty = false;
        main_ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let spawn_pos = [
                160.0 - studio.shader_studio.graph_pan[0],
                120.0 - studio.shader_studio.graph_pan[1],
            ];
            let palette_items: [(&str, ShaderNodeKind); 14] = [
                ("+ UV", ShaderNodeKind::ScreenUv),
                ("+ Scene", ShaderNodeKind::SceneColor),
                ("+ Depth", ShaderNodeKind::SceneDepth),
                ("+ Time", ShaderNodeKind::Time),
                ("+ Param", ShaderNodeKind::Param { index: 0 }),
                ("+ Fisheye", ShaderNodeKind::FisheyeUv { strength: 0.35 }),
                ("+ Pixelate", ShaderNodeKind::PixelateUv { pixels: 160.0 }),
                (
                    "+ Chroma",
                    ShaderNodeKind::ChromaticAberration {
                        amount: 0.4,
                        start_offset: 0.2,
                    },
                ),
                (
                    "+ Vignette",
                    ShaderNodeKind::Vignette {
                        intensity: 0.55,
                        roundness: 0.5,
                    },
                ),
                (
                    "+ Grain",
                    ShaderNodeKind::FilmGrain {
                        amount: 0.25,
                        size: 1.0,
                    },
                ),
                (
                    "+ Grade",
                    ShaderNodeKind::ColorGrade {
                        saturation: 0.85,
                        contrast: 1.12,
                        tint: [0.97, 1.0, 1.04],
                    },
                ),
                ("+ Sharpen", ShaderNodeKind::Sharpen { strength: 0.5 }),
                ("+ Blur", ShaderNodeKind::BoxBlur { radius: 1.5 }),
                ("+ Mix", ShaderNodeKind::Mix { factor: 0.5 }),
            ];
            for (lbl, kind) in palette_items {
                if ui.small_button(lbl).clicked() {
                    let id = studio.shader_studio.graph.next_id;
                    studio.shader_studio.graph.next_id += 1;
                    let off = ((id % 6) as f32) * 26.0;
                    studio.shader_studio.graph.nodes.push(ShaderGraphNode {
                        id,
                        pos: [spawn_pos[0] + off, spawn_pos[1] + off],
                        kind,
                    });
                    graph_dirty = true;
                }
            }
            if ui.small_button("Reset View").clicked() {
                studio.shader_studio.graph_pan = [0.0, 0.0];
            }
        });
        main_ui.add_space(4.0);

        let canvas_rect = main_ui.available_rect_before_wrap();
        let canvas_resp = main_ui.allocate_rect(canvas_rect, Sense::click_and_drag());
        if canvas_resp.dragged() {
            let d = canvas_resp.drag_delta();
            studio.shader_studio.graph_pan[0] += d.x;
            studio.shader_studio.graph_pan[1] += d.y;
        }
        if canvas_resp.clicked() {
            studio.shader_studio.pending_wire_from = None;
        }

        let painter = main_ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, CornerRadius::same(6), Color32::from_rgb(12, 13, 17));
        let grid_step = 28.0_f32;
        let pan = vec2(
            studio.shader_studio.graph_pan[0],
            studio.shader_studio.graph_pan[1],
        );
        let gx0 = canvas_rect.left() + pan.x.rem_euclid(grid_step);
        let mut x = gx0;
        while x < canvas_rect.right() {
            painter.line_segment(
                [pos2(x, canvas_rect.top()), pos2(x, canvas_rect.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
            );
            x += grid_step;
        }
        let gy0 = canvas_rect.top() + pan.y.rem_euclid(grid_step);
        let mut y = gy0;
        while y < canvas_rect.bottom() {
            painter.line_segment(
                [pos2(canvas_rect.left(), y), pos2(canvas_rect.right(), y)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
            );
            y += grid_step;
        }

        let node_w = 162.0_f32;
        let header_h = 22.0_f32;
        let pin_row_h = 18.0_f32;
        let mut out_pin_pos: HashMap<(u32, u8), Pos2> = HashMap::new();
        let mut in_pin_pos: HashMap<(u32, u8), Pos2> = HashMap::new();
        let mut node_rects: HashMap<u32, Rect> = HashMap::new();

        for node in &studio.shader_studio.graph.nodes {
            let ins = node_inputs(&node.kind);
            let outs = node_outputs(&node.kind);
            let rows = ins.len().max(outs.len()).max(1) as f32;
            let extra_h = match &node.kind {
                ShaderNodeKind::ColorGrade { .. }
                | ShaderNodeKind::ChromaticAberration { .. }
                | ShaderNodeKind::Vignette { .. }
                | ShaderNodeKind::FilmGrain { .. } => 44.0,
                ShaderNodeKind::ScreenUv
                | ShaderNodeKind::SceneColor
                | ShaderNodeKind::SceneDepth
                | ShaderNodeKind::Time
                | ShaderNodeKind::Resolution
                | ShaderNodeKind::Invert
                | ShaderNodeKind::Grayscale
                | ShaderNodeKind::PostFxOutput => 6.0,
                _ => 24.0,
            };
            let h = header_h + rows * pin_row_h + extra_h + 8.0;
            let top_left = pos2(
                canvas_rect.left() + node.pos[0] + pan.x,
                canvas_rect.top() + node.pos[1] + pan.y,
            );
            let r = Rect::from_min_size(top_left, vec2(node_w, h));
            node_rects.insert(node.id, r);
            for (si, _) in ins.iter().enumerate() {
                in_pin_pos.insert(
                    (node.id, si as u8),
                    pos2(r.left() + 8.0, r.top() + header_h + 10.0 + si as f32 * pin_row_h),
                );
            }
            for (si, _) in outs.iter().enumerate() {
                out_pin_pos.insert(
                    (node.id, si as u8),
                    pos2(r.right() - 8.0, r.top() + header_h + 10.0 + si as f32 * pin_row_h),
                );
            }
        }

        for link in &studio.shader_studio.graph.links {
            if let (Some(&p0), Some(&p1)) = (
                out_pin_pos.get(&(link.from_node, link.from_slot)),
                in_pin_pos.get(&(link.to_node, link.to_slot)),
            ) {
                let dx = ((p1.x - p0.x).abs() * 0.5).max(36.0);
                let c0 = pos2(p0.x + dx, p0.y);
                let c1 = pos2(p1.x - dx, p1.y);
                let mut pts = Vec::with_capacity(17);
                for s in 0..=16 {
                    let t = s as f32 / 16.0;
                    let u = 1.0 - t;
                    let pt = p0.to_vec2() * (u * u * u)
                        + c0.to_vec2() * (3.0 * u * u * t)
                        + c1.to_vec2() * (3.0 * u * t * t)
                        + p1.to_vec2() * (t * t * t);
                    pts.push(pt.to_pos2());
                }
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(2.0_f32, Color32::from_rgb(130, 200, 255)),
                ));
            }
        }

        if let Some((from_id, from_slot)) = studio.shader_studio.pending_wire_from {
            if let (Some(&p0), Some(ptr)) = (
                out_pin_pos.get(&(from_id, from_slot)),
                main_ui.ctx().pointer_hover_pos(),
            ) {
                painter.line_segment(
                    [p0, ptr],
                    Stroke::new(2.0_f32, Color32::from_rgb(255, 220, 100)),
                );
            }
        }

        let mut remove_node_id: Option<u32> = None;
        let mut new_link: Option<ShaderGraphLink> = None;
        let mut clear_input: Option<(u32, u8)> = None;
        let node_count = studio.shader_studio.graph.nodes.len();

        for ni in 0..node_count {
            let node_id = studio.shader_studio.graph.nodes[ni].id;
            let Some(&r) = node_rects.get(&node_id) else {
                continue;
            };
            let title = node_title(&studio.shader_studio.graph.nodes[ni].kind);
            let hdr_col = node_header_color(&studio.shader_studio.graph.nodes[ni].kind);
            let is_output = matches!(
                studio.shader_studio.graph.nodes[ni].kind,
                ShaderNodeKind::PostFxOutput
            );

            painter.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(22, 24, 30));
            let hdr_rect = Rect::from_min_size(r.min, vec2(r.width(), header_h));
            painter.rect_filled(hdr_rect, CornerRadius::same(6), hdr_col);
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, Palette::BORDER),
                egui::StrokeKind::Inside,
            );
            painter.text(
                pos2(hdr_rect.left() + 7.0, hdr_rect.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(10.5),
                Color32::WHITE,
            );

            let drag_resp = main_ui.interact(
                hdr_rect,
                egui::Id::new(("shader_node_drag", sel_idx, node_id)),
                Sense::drag(),
            );
            if drag_resp.dragged() {
                let d = drag_resp.drag_delta();
                studio.shader_studio.graph.nodes[ni].pos[0] += d.x;
                studio.shader_studio.graph.nodes[ni].pos[1] += d.y;
                graph_dirty = true;
            }

            if !is_output {
                let del_rect = Rect::from_min_size(
                    pos2(hdr_rect.right() - 18.0, hdr_rect.top() + 3.0),
                    vec2(15.0, 15.0),
                );
                let del_resp = main_ui.interact(
                    del_rect,
                    egui::Id::new(("shader_node_del", sel_idx, node_id)),
                    Sense::click(),
                );
                painter.text(
                    del_rect.center(),
                    Align2::CENTER_CENTER,
                    "x",
                    FontId::proportional(10.0),
                    if del_resp.hovered() {
                        Color32::from_rgb(255, 110, 110)
                    } else {
                        Color32::from_rgb(200, 200, 210)
                    },
                );
                if del_resp.clicked() {
                    remove_node_id = Some(node_id);
                }
            }

            let ins = node_inputs(&studio.shader_studio.graph.nodes[ni].kind);
            let outs = node_outputs(&studio.shader_studio.graph.nodes[ni].kind);

            for (si, lbl) in ins.iter().enumerate() {
                if let Some(&p) = in_pin_pos.get(&(node_id, si as u8)) {
                    let pin_r = Rect::from_center_size(p, vec2(14.0, 14.0));
                    let pr = main_ui.interact(
                        pin_r,
                        egui::Id::new(("shader_in_pin", sel_idx, node_id, si)),
                        Sense::click(),
                    );
                    painter.circle_filled(p, 4.5, pin_color(lbl));
                    painter.text(
                        pos2(p.x + 8.0, p.y),
                        Align2::LEFT_CENTER,
                        *lbl,
                        FontId::proportional(9.5),
                        Palette::TEXT_SECONDARY,
                    );
                    if pr.clicked() {
                        if let Some((from_node, from_slot)) = studio.shader_studio.pending_wire_from {
                            if from_node != node_id {
                                new_link = Some(ShaderGraphLink {
                                    from_node,
                                    from_slot,
                                    to_node: node_id,
                                    to_slot: si as u8,
                                });
                            }
                            studio.shader_studio.pending_wire_from = None;
                        } else {
                            clear_input = Some((node_id, si as u8));
                        }
                    }
                }
            }

            for (si, lbl) in outs.iter().enumerate() {
                if let Some(&p) = out_pin_pos.get(&(node_id, si as u8)) {
                    let pin_r = Rect::from_center_size(p, vec2(14.0, 14.0));
                    let pr = main_ui.interact(
                        pin_r,
                        egui::Id::new(("shader_out_pin", sel_idx, node_id, si)),
                        Sense::click(),
                    );
                    let active_wire = studio.shader_studio.pending_wire_from
                        == Some((node_id, si as u8));
                    painter.circle_filled(
                        p,
                        if active_wire { 5.5 } else { 4.5 },
                        if active_wire {
                            Color32::from_rgb(255, 225, 90)
                        } else {
                            pin_color(lbl)
                        },
                    );
                    painter.text(
                        pos2(p.x - 8.0, p.y),
                        Align2::RIGHT_CENTER,
                        *lbl,
                        FontId::proportional(9.5),
                        Palette::TEXT_SECONDARY,
                    );
                    if pr.clicked() {
                        studio.shader_studio.pending_wire_from = Some((node_id, si as u8));
                    }
                }
            }

            let rows = ins.len().max(outs.len()).max(1) as f32;
            let ctrl_rect = Rect::from_min_max(
                pos2(r.left() + 6.0, r.top() + header_h + rows * pin_row_h + 4.0),
                pos2(r.right() - 6.0, r.bottom() - 4.0),
            );
            if ctrl_rect.height() >= 14.0 {
                let mut nui = main_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(ctrl_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                match &mut studio.shader_studio.graph.nodes[ni].kind {
                    ShaderNodeKind::Param { index } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Idx").size(9.5));
                            if ui
                                .add(egui::DragValue::new(index).range(0..=7))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::FisheyeUv { strength } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Curve").size(9.5));
                            if ui
                                .add(egui::DragValue::new(strength).speed(0.02).range(-0.65..=0.85))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::PixelateUv { pixels } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Grid").size(9.5));
                            if ui
                                .add(egui::DragValue::new(pixels).speed(2.0).range(8.0..=512.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::ChromaticAberration { amount, start_offset } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Amt").size(9.5));
                            if ui
                                .add(egui::DragValue::new(amount).speed(0.02).range(0.0..=2.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Start").size(9.5));
                            if ui
                                .add(egui::DragValue::new(start_offset).speed(0.02).range(0.0..=0.95))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::Vignette { intensity, roundness } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Int").size(9.5));
                            if ui
                                .add(egui::DragValue::new(intensity).speed(0.02).range(0.0..=2.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Rnd").size(9.5));
                            if ui
                                .add(egui::DragValue::new(roundness).speed(0.02).range(0.0..=1.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::FilmGrain { amount, size } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Amt").size(9.5));
                            if ui
                                .add(egui::DragValue::new(amount).speed(0.02).range(0.0..=1.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Size").size(9.5));
                            if ui
                                .add(egui::DragValue::new(size).speed(0.05).range(0.5..=4.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::ColorGrade { saturation, contrast, .. } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Sat").size(9.5));
                            if ui
                                .add(egui::DragValue::new(saturation).speed(0.02).range(0.0..=2.5))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Con").size(9.5));
                            if ui
                                .add(egui::DragValue::new(contrast).speed(0.02).range(0.4..=2.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::Sharpen { strength } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Str").size(9.5));
                            if ui
                                .add(egui::DragValue::new(strength).speed(0.02).range(0.0..=2.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::BoxBlur { radius } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Rad").size(9.5));
                            if ui
                                .add(egui::DragValue::new(radius).speed(0.1).range(0.0..=8.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::Add { bias } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Bias").size(9.5));
                            if ui
                                .add(egui::DragValue::new(bias).speed(0.02).range(-2.0..=2.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::Multiply { factor } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("Mul").size(9.5));
                            if ui
                                .add(egui::DragValue::new(factor).speed(0.02).range(0.0..=4.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    ShaderNodeKind::Mix { factor } => {
                        nui.horizontal(|ui| {
                            ui.label(RichText::new("T").size(9.5));
                            if ui
                                .add(egui::DragValue::new(factor).speed(0.02).range(0.0..=1.0))
                                .changed()
                            {
                                graph_dirty = true;
                            }
                        });
                    }
                    _ => {}
                }
            }
        }

        if let Some(rm_id) = remove_node_id {
            studio.shader_studio.graph.nodes.retain(|n| n.id != rm_id);
            studio
                .shader_studio
                .graph
                .links
                .retain(|l| l.from_node != rm_id && l.to_node != rm_id);
            graph_dirty = true;
        }
        if let Some(link) = new_link {
            studio
                .shader_studio
                .graph
                .links
                .retain(|l| !(l.to_node == link.to_node && l.to_slot == link.to_slot));
            studio.shader_studio.graph.links.push(link);
            graph_dirty = true;
        }
        if let Some((to_node, to_slot)) = clear_input {
            let before = studio.shader_studio.graph.links.len();
            studio
                .shader_studio
                .graph
                .links
                .retain(|l| !(l.to_node == to_node && l.to_slot == to_slot));
            if studio.shader_studio.graph.links.len() != before {
                graph_dirty = true;
            }
        }

        if graph_dirty {
            let compiled_wgsl = compile_shader_graph_to_wgsl(&studio.shader_studio.graph);
            let serialized = serde_json::to_string(&studio.shader_studio.graph).unwrap_or_default();
            let pass = &mut studio.scene.post_process.custom_passes[sel_idx];
            pass.wgsl_code = compiled_wgsl;
            pass.shader_graph_json = Some(serialized.clone());
            studio.shader_studio.cached_graph_json = serialized;
            changed = true;
        }
    }

    if changed {
        studio.dirty = true;
        studio.scene_revision = studio.scene_revision.wrapping_add(1);
    }

    if close_shader_mode {
        studio.shader_mode_active = false;
        studio.top_ribbon_tab = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ShaderGraphDoc, ShaderGraphLink, ShaderGraphNode, ShaderNodeKind,
        compile_shader_graph_to_wgsl,
    };

    #[test]
    fn shader_graph_compiles_default_and_bodycam_chain_to_valid_wgsl() {
        let default_wgsl = compile_shader_graph_to_wgsl(&ShaderGraphDoc::default());
        let spec = bbe_renderer::CustomPostFxPassSpec {
            name: "DefaultGraph".to_string(),
            wgsl: default_wgsl,
            enabled: true,
            params: [0.0; 16],
        };
        assert!(bbe_renderer::validate_custom_postfx_wgsl(&spec).is_ok());

        let chain = ShaderGraphDoc {
            next_id: 8,
            nodes: vec![
                ShaderGraphNode { id: 1, pos: [0.0, 0.0], kind: ShaderNodeKind::ScreenUv },
                ShaderGraphNode { id: 2, pos: [0.0, 0.0], kind: ShaderNodeKind::FisheyeUv { strength: 0.35 } },
                ShaderGraphNode { id: 3, pos: [0.0, 0.0], kind: ShaderNodeKind::ChromaticAberration { amount: 0.4, start_offset: 0.2 } },
                ShaderGraphNode { id: 4, pos: [0.0, 0.0], kind: ShaderNodeKind::ColorGrade { saturation: 0.8, contrast: 1.15, tint: [0.97, 1.0, 1.04] } },
                ShaderGraphNode { id: 5, pos: [0.0, 0.0], kind: ShaderNodeKind::FilmGrain { amount: 0.2, size: 1.0 } },
                ShaderGraphNode { id: 6, pos: [0.0, 0.0], kind: ShaderNodeKind::Vignette { intensity: 0.55, roundness: 0.5 } },
                ShaderGraphNode { id: 7, pos: [0.0, 0.0], kind: ShaderNodeKind::PostFxOutput },
            ],
            links: vec![
                ShaderGraphLink { from_node: 1, from_slot: 0, to_node: 2, to_slot: 0 },
                ShaderGraphLink { from_node: 2, from_slot: 0, to_node: 3, to_slot: 0 },
                ShaderGraphLink { from_node: 3, from_slot: 0, to_node: 4, to_slot: 0 },
                ShaderGraphLink { from_node: 4, from_slot: 0, to_node: 5, to_slot: 0 },
                ShaderGraphLink { from_node: 5, from_slot: 0, to_node: 6, to_slot: 0 },
                ShaderGraphLink { from_node: 6, from_slot: 0, to_node: 7, to_slot: 0 },
            ],
        };
        let chain_wgsl = compile_shader_graph_to_wgsl(&chain);
        let spec2 = bbe_renderer::CustomPostFxPassSpec {
            name: "BodycamChain".to_string(),
            wgsl: chain_wgsl,
            enabled: true,
            params: [0.0; 16],
        };
        assert!(bbe_renderer::validate_custom_postfx_wgsl(&spec2).is_ok());
    }

    #[test]
    fn wgsl_param_decl_parser_and_new_builtins_validate() {
        let header = concat!(
            "/", "/ @param 0 Distortion 0.35 0.0 1.2
",
            "/", "/ @param 5 Outline_Width 0.4 0.0 1.0
",
            "fn postfx_main(uv: vec2<f32>) -> vec4<f32> {
",
            "    let c = sample_scene(uv).rgb;
",
            "    let n = sample_normal(uv);
",
            "    let l = screen_luma(c);
",
            "    let h = hash12(uv * u_fx.resolution.xy);
",
            "    return vec4<f32>(mix(c, n * 0.5 + vec3<f32>(0.5), 0.1) + vec3<f32>(l * h * 0.01), 1.0);
",
            "}
"
        );
        let decls = super::parse_wgsl_param_decls(header);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].slot, 0);
        assert_eq!(decls[0].label, "Distortion");
        assert!((decls[0].default_val - 0.35).abs() < 1e-4);
        assert_eq!(decls[1].slot, 5);
        assert_eq!(decls[1].label, "Outline Width");

        let spec = bbe_renderer::CustomPostFxPassSpec {
            name: "BuiltinCheck".to_string(),
            wgsl: header.to_string(),
            enabled: true,
            params: [0.0; 16],
        };
        bbe_renderer::validate_custom_postfx_wgsl(&spec).expect("new WGSL builtins must compile");

        let mut pass = super::CustomPostFxRef::default();
        pass.name = "Bodycam".to_string();
        assert_eq!(super::shader_file_display_name(&pass), "Bodycam.wgsl");
        pass.use_graph = true;
        assert_eq!(super::shader_file_display_name(&pass), "Bodycam.sgraph");
    }
}
