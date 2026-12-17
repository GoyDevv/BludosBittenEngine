#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveSdfParams {
    pub enabled: bool,
    pub resolution: u32,
    pub ao_strength: f32,
    pub ao_radius: f32,
    pub contact_shadows: bool,
    pub contact_shadow_strength: f32,
    pub contact_shadow_distance: f32,
    pub glossy_reflections: bool,
    pub roughness_cutoff: f32,
    pub trace_steps: u32,
    pub volume_extent: f32,
}

impl Default for LiveSdfParams {
    fn default() -> Self {
        Self {
            enabled: false,
            resolution: 32,
            ao_strength: 0.50,
            ao_radius: 1.0,
            contact_shadows: true,
            contact_shadow_strength: 0.65,
            contact_shadow_distance: 1.5,
            glossy_reflections: false,
            roughness_cutoff: 0.35,
            trace_steps: 8,
            volume_extent: 28.0,
        }
    }
}

impl LiveSdfParams {
    pub fn effective_voxel_dims(&self) -> [u32; 3] {
        let r = self.resolution.clamp(16, 96);
        let ry = ((r * 3) / 4).max(12);
        [r, ry, r]
    }

    pub fn effective_trace_steps(&self) -> u32 {
        if !self.enabled || !self.glossy_reflections {
            return 0;
        }
        self.trace_steps.clamp(4, 24)
    }

    pub fn estimated_vram_kb(&self) -> u32 {
        let [nx, ny, nz] = self.effective_voxel_dims();
        let bytes = (nx as u64) * (ny as u64) * (nz as u64) * 2;
        ((bytes + 1023) / 1024).max(1) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_sdf_params_defaults_and_vram_are_independent_of_gi() {
        let mut p = LiveSdfParams::default();
        assert!(!p.enabled);
        assert_eq!(p.effective_voxel_dims(), [32, 24, 32]);
        assert_eq!(p.effective_trace_steps(), 0);
        assert_eq!(p.estimated_vram_kb(), 48);

        p.enabled = true;
        p.glossy_reflections = true;
        p.trace_steps = 12;
        assert_eq!(p.effective_trace_steps(), 12);
    }
}
