use crate::pbr_shader::{
    LIVE_SHADOW_ALPHA_WGSL, LIVE_SHADOW_WGSL, PbrShaderKey, compose_pbr_wgsl,
};
use crate::postfx_pass::{
    AO_BLUR_WGSL, AO_DEPTH_WGSL, BLOOM_DOWN_WGSL, BLOOM_UP_WGSL, GTAO_WGSL, POSTFX_FAST_WGSL, POSTFX_WGSL,
    VOLUMETRIC_BLUR_WGSL, VOLUMETRIC_MARCH_WGSL,
};
use crate::shader::compile_wgsl;

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTimings {
    pub frame_index: u64,
    pub gpu_shadow_csm_ms: f32,
    pub gpu_shadow_local_ms: f32,
    pub gpu_scene_pbr_ms: f32,
    pub gpu_gtao_ms: f32,
    pub gpu_volumetric_ms: f32,
    pub gpu_bloom_ms: f32,
    pub gpu_postfx_ms: f32,
    pub gpu_total_ms: f32,
    pub cpu_scene_build_ms: f32,
    pub cpu_culling_ms: f32,
    pub cpu_draw_submit_ms: f32,
    pub cpu_total_ms: f32,
    pub draw_calls: u32,
    pub shadow_draw_calls: u32,
    pub local_shadow_draw_calls: u32,
    pub triangle_count: u64,
    pub active_lights: u32,
    pub shadow_casting_lights: u32,
    pub visible_objects: u32,
    pub culled_objects: u32,
    pub est_bandwidth_bytes: u64,
    pub render_width: u32,
    pub render_height: u32,
    pub output_width: u32,
    pub output_height: u32,
}

impl FrameTimings {
    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\"frame_index\":{},",
                "\"gpu_shadow_csm_ms\":{:.4},\"gpu_shadow_local_ms\":{:.4},\"gpu_scene_pbr_ms\":{:.4},",
                "\"gpu_gtao_ms\":{:.4},\"gpu_volumetric_ms\":{:.4},\"gpu_bloom_ms\":{:.4},",
                "\"gpu_postfx_ms\":{:.4},\"gpu_total_ms\":{:.4},",
                "\"cpu_scene_build_ms\":{:.4},\"cpu_culling_ms\":{:.4},",
                "\"cpu_draw_submit_ms\":{:.4},\"cpu_total_ms\":{:.4},",
                "\"draw_calls\":{},\"shadow_draw_calls\":{},\"local_shadow_draw_calls\":{},",
                "\"triangle_count\":{},\"active_lights\":{},\"shadow_casting_lights\":{},",
                "\"visible_objects\":{},\"culled_objects\":{},\"est_bandwidth_bytes\":{},",
                "\"render_width\":{},\"render_height\":{},\"output_width\":{},\"output_height\":{}}}"
            ),
            self.frame_index,
            self.gpu_shadow_csm_ms,
            self.gpu_shadow_local_ms,
            self.gpu_scene_pbr_ms,
            self.gpu_gtao_ms,
            self.gpu_volumetric_ms,
            self.gpu_bloom_ms,
            self.gpu_postfx_ms,
            self.gpu_total_ms,
            self.cpu_scene_build_ms,
            self.cpu_culling_ms,
            self.cpu_draw_submit_ms,
            self.cpu_total_ms,
            self.draw_calls,
            self.shadow_draw_calls,
            self.local_shadow_draw_calls,
            self.triangle_count,
            self.active_lights,
            self.shadow_casting_lights,
            self.visible_objects,
            self.culled_objects,
            self.est_bandwidth_bytes,
            self.render_width,
            self.render_height,
            self.output_width,
            self.output_height,
        )
    }

    pub fn overlay_summary_lines(&self) -> [String; 5] {
        [
            format!(
                "GPU {:.2}ms | CSM {:.2} LocSh {:.2} PBR {:.2}",
                self.gpu_total_ms,
                self.gpu_shadow_csm_ms,
                self.gpu_shadow_local_ms,
                self.gpu_scene_pbr_ms
            ),
            format!(
                "FX  AO {:.2} Vol {:.2} Blm {:.2} Post {:.2}",
                self.gpu_gtao_ms,
                self.gpu_volumetric_ms,
                self.gpu_bloom_ms,
                self.gpu_postfx_ms
            ),
            format!(
                "CPU {:.2}ms | Build {:.2} Cull {:.2} Sub {:.2}",
                self.cpu_total_ms,
                self.cpu_scene_build_ms,
                    self.cpu_culling_ms,
                self.cpu_draw_submit_ms
            ),
            format!(
                "DC {} (Sh {}+{}) | Tris {}k | Lights {} (Sh {})",
                self.draw_calls,
                self.shadow_draw_calls,
                self.local_shadow_draw_calls,
                self.triangle_count / 1000,
                self.active_lights,
                self.shadow_casting_lights
            ),
            format!(
                "Obj {}/{} vis | BW {:.1} MB/f | {}x{} -> {}x{}",
                self.visible_objects,
                self.visible_objects + self.culled_objects,
                self.est_bandwidth_bytes as f64 / (1024.0 * 1024.0),
                self.render_width,
                self.render_height,
                self.output_width,
                self.output_height
            ),
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShaderSpvStats {
    pub name: String,
    pub stage: String,
    pub total_instructions: u32,
    pub alu_ops: u32,
    pub tex_ops: u32,
    pub branch_ops: u32,
    pub mem_ops: u32,
    pub word_count: usize,
}

impl ShaderSpvStats {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"name\":\"{}\",\"stage\":\"{}\",\"total_instructions\":{},\"alu_ops\":{},\"tex_ops\":{},\"branch_ops\":{},\"mem_ops\":{},\"word_count\":{}}}",
            self.name,
            self.stage,
            self.total_instructions,
            self.alu_ops,
            self.tex_ops,
            self.branch_ops,
            self.mem_ops,
            self.word_count
        )
    }
}

pub fn analyze_spirv_words(name: &str, stage: &str, words: &[u32]) -> ShaderSpvStats {
    let mut stats = ShaderSpvStats {
        name: name.to_string(),
        stage: stage.to_string(),
        word_count: words.len(),
        ..Default::default()
    };
    if words.len() < 5 || words[0] != 0x0723_0203 {
        return stats;
    }
    let mut idx = 5usize;
    let mut in_function = false;
    while idx < words.len() {
        let header = words[idx];
        let word_count = ((header >> 16) & 0xFFFF) as usize;
        let opcode = (header & 0xFFFF) as u16;
        if word_count == 0 || idx + word_count > words.len() {
            break;
        }
        if opcode == 54 {
            in_function = true;
        } else if opcode == 56 {
            in_function = false;
        } else if in_function {
            stats.total_instructions += 1;
            match opcode {
                126..=165 | 168..=190 | 194..=207 | 12 => {
                    stats.alu_ops += 1;
                }
                86..=107 => {
                    stats.tex_ops += 1;
                }
                245..=253 => {
                    stats.branch_ops += 1;
                }
                61 | 62 | 65 | 66 => {
                    stats.mem_ops += 1;
                }
                _ => {}
            }
        }
        idx += word_count;
    }
    stats
}

pub fn collect_core_shader_stats() -> Vec<ShaderSpvStats> {
    let pbr_textured_src = compose_pbr_wgsl(PbrShaderKey::RIGID_ALPHA);
    let specs: &[(&str, &str, &str, &str)] = &[
        ("pbr_textured", &pbr_textured_src, "vs_pbr", "fs_pbr"),
        ("shadow", LIVE_SHADOW_WGSL, "vs_shadow", "fs_shadow"),
        ("shadow_alpha", LIVE_SHADOW_ALPHA_WGSL, "vs_shadow_alpha", "fs_shadow_alpha"),
        ("ao_depth", AO_DEPTH_WGSL, "vs_ao", "fs_ao_depth"),
        ("gtao", GTAO_WGSL, "vs_ao", "fs_gtao"),
        ("ao_blur_h", AO_BLUR_WGSL, "vs_ao", "fs_ao_blur_h"),
        ("ao_blur_v", AO_BLUR_WGSL, "vs_ao", "fs_ao_blur_v"),
        ("volumetric_march", VOLUMETRIC_MARCH_WGSL, "vs_vol", "fs_vol_march"),
        ("volumetric_blur", VOLUMETRIC_BLUR_WGSL, "vs_vol", "fs_vol_blur"),
        ("bloom_down", BLOOM_DOWN_WGSL, "vs_bloom", "fs_bloom_down"),
        ("bloom_up", BLOOM_UP_WGSL, "vs_bloom", "fs_bloom_up"),
        ("postfx_fast", POSTFX_FAST_WGSL, "vs_postfx", "fs_postfx_fast"),
        ("postfx_full", POSTFX_WGSL, "vs_postfx", "fs_postfx_composite"),
    ];
    let mut out = Vec::with_capacity(specs.len() * 2);
    for &(name, wgsl, vs, fs) in specs {
        if let Ok(spv) = compile_wgsl(wgsl, vs, fs) {
            out.push(analyze_spirv_words(name, "module", &spv.spirv));
        }
    }
    out
}

pub struct BandwidthEstimateInput {
    pub hdr_width: u32,
    pub hdr_height: u32,
    pub hdr_bpp: u64,
    pub depth_bpp: u64,
    pub depth_stored: bool,
    pub output_width: u32,
    pub output_height: u32,
    pub csm_rendered: bool,
    pub csm_size: u32,
    pub local_shadow_rendered: bool,
    pub local_shadow_atlas_size: u32,
    pub ao_rendered: bool,
    pub ao_width: u32,
    pub ao_height: u32,
    pub vol_rendered: bool,
    pub vol_width: u32,
    pub vol_height: u32,
    pub bloom_rendered: bool,
}

pub fn estimate_frame_bandwidth_bytes(inp: &BandwidthEstimateInput) -> u64 {
    let mut bytes = 0u64;
    let shadow_bpp = inp.depth_bpp.max(2);
    if inp.csm_rendered {
        // CSM writes all 4 cascade layers (CASCADE_COUNT = 4).
        bytes += (inp.csm_size as u64) * (inp.csm_size as u64) * shadow_bpp * (crate::csm::CASCADE_COUNT as u64);
    }
    if inp.local_shadow_rendered {
        bytes += (inp.local_shadow_atlas_size as u64) * (inp.local_shadow_atlas_size as u64) * shadow_bpp;
    }
    let hdr_px = (inp.hdr_width as u64) * (inp.hdr_height as u64);
    bytes += hdr_px * inp.hdr_bpp;
    if inp.depth_stored {
        bytes += hdr_px * inp.depth_bpp;
    }
    if inp.ao_rendered {
        let ao_px = (inp.ao_width as u64) * (inp.ao_height as u64);
        bytes += hdr_px * inp.depth_bpp + ao_px * 3;
    }
    if inp.vol_rendered {
        let vol_px = (inp.vol_width as u64) * (inp.vol_height as u64);
        bytes += hdr_px * inp.depth_bpp + vol_px * 16;
    }
    if inp.bloom_rendered {
        bytes += hdr_px * inp.hdr_bpp * 2;
    }
    let out_px = (inp.output_width as u64) * (inp.output_height as u64);
    bytes += hdr_px * inp.hdr_bpp + out_px * 4;
    bytes
}

#[derive(Clone, Debug, Default)]
pub struct ProfilerRing {
    samples: Vec<FrameTimings>,
    capacity: usize,
    cursor: usize,
}

impl ProfilerRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: Vec::with_capacity(capacity.max(1)),
            capacity: capacity.max(1),
            cursor: 0,
        }
    }

    pub fn push(&mut self, sample: FrameTimings) {
        if self.samples.len() < self.capacity {
            self.samples.push(sample);
        } else {
            self.samples[self.cursor] = sample;
            self.cursor = (self.cursor + 1) % self.capacity;
        }
    }

    pub fn average(&self) -> FrameTimings {
        if self.samples.is_empty() {
            return FrameTimings::default();
        }
        let latest_idx = if self.samples.len() < self.capacity {
            self.samples.len() - 1
        } else {
            (self.cursor + self.capacity - 1) % self.capacity
        };
        let last = self.samples[latest_idx];
        let n = self.samples.len() as f32;
        let mut avg = last;
        avg.gpu_shadow_csm_ms = self.samples.iter().map(|s| s.gpu_shadow_csm_ms).sum::<f32>() / n;
        avg.gpu_shadow_local_ms = self.samples.iter().map(|s| s.gpu_shadow_local_ms).sum::<f32>() / n;
        avg.gpu_scene_pbr_ms = self.samples.iter().map(|s| s.gpu_scene_pbr_ms).sum::<f32>() / n;
        avg.gpu_gtao_ms = self.samples.iter().map(|s| s.gpu_gtao_ms).sum::<f32>() / n;
        avg.gpu_volumetric_ms = self.samples.iter().map(|s| s.gpu_volumetric_ms).sum::<f32>() / n;
        avg.gpu_bloom_ms = self.samples.iter().map(|s| s.gpu_bloom_ms).sum::<f32>() / n;
        avg.gpu_postfx_ms = self.samples.iter().map(|s| s.gpu_postfx_ms).sum::<f32>() / n;
        avg.gpu_total_ms = self.samples.iter().map(|s| s.gpu_total_ms).sum::<f32>() / n;
        avg.cpu_scene_build_ms = self.samples.iter().map(|s| s.cpu_scene_build_ms).sum::<f32>() / n;
        avg.cpu_culling_ms = self.samples.iter().map(|s| s.cpu_culling_ms).sum::<f32>() / n;
        avg.cpu_draw_submit_ms = self.samples.iter().map(|s| s.cpu_draw_submit_ms).sum::<f32>() / n;
        avg.cpu_total_ms = self.samples.iter().map(|s| s.cpu_total_ms).sum::<f32>() / n;
        avg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_shader_spirv_stats_are_nonzero() {
        let stats = collect_core_shader_stats();
        assert!(stats.len() >= 10);
        let pbr_frag = stats
            .iter()
            .find(|s| s.name == "pbr_textured" && s.stage == "module")
            .unwrap();
        assert!(pbr_frag.total_instructions > 100);
        assert!(pbr_frag.alu_ops > 20);
        assert!(pbr_frag.tex_ops > 0);
    }

    #[test]
    fn frame_timings_json_contains_expected_fields() {
        let t = FrameTimings {
            frame_index: 42,
            gpu_scene_pbr_ms: 4.5,
            cpu_total_ms: 1.25,
            draw_calls: 17,
            ..Default::default()
        };
        let j = t.to_json();
        assert!(j.contains("\"frame_index\":42"));
        assert!(j.contains("\"gpu_scene_pbr_ms\":4.5000"));
        assert!(j.contains("\"draw_calls\":17"));
    }

    #[test]
    fn wave2_profiler_ring_tracks_latest_after_wraparound_and_csm_4x_bandwidth() {
        let mut ring = ProfilerRing::new(2);
        let mut a = FrameTimings::default();
        a.draw_calls = 10;
        let mut b = FrameTimings::default();
        b.draw_calls = 20;
        let mut c = FrameTimings::default();
        c.draw_calls = 30;
        ring.push(a);
        ring.push(b);
        ring.push(c);
        assert_eq!(ring.average().draw_calls, 30, "latest sample after wraparound must be cursor-1, not samples.last()");
        let bw = estimate_frame_bandwidth_bytes(&BandwidthEstimateInput {
            csm_rendered: true,
            csm_size: 1024,
            local_shadow_rendered: false,
            local_shadow_atlas_size: 0,
            hdr_width: 0,
            hdr_height: 0,
            hdr_bpp: 8,
            depth_stored: false,
            depth_bpp: 4,
            output_width: 0,
            output_height: 0,
            ao_rendered: false,
            ao_width: 0,
            ao_height: 0,
            vol_rendered: false,
            vol_width: 0,
            vol_height: 0,
            bloom_rendered: false,
        });
        assert_eq!(bw, 1024 * 1024 * 4 * 4, "CSM bandwidth must account for 4 cascades * 4 bpp D32F");
    }
}
