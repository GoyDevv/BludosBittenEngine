/// Adaptive mobile resolution scaler with hysteresis to hold locked 30/60/120 FPS
/// under Android thermal throttling without visual pumping.
#[derive(Clone, Debug)]
pub struct DynamicResolutionScaler {
    pub target_fps: u16,
    pub min_scale: f32,
    pub max_scale: f32,
    current_scale: f32,
    ewma_frame_ms: f32,
    over_budget_frames: u32,
    under_budget_frames: u32,
}

impl Default for DynamicResolutionScaler {
    fn default() -> Self {
        Self::new(60, 0.60, 1.0, 0.85)
    }
}

impl DynamicResolutionScaler {
    pub fn new(target_fps: u16, min_scale: f32, max_scale: f32, initial_scale: f32) -> Self {
        let fps = target_fps.clamp(24, 240);
        let lo = min_scale.clamp(0.45, 1.0);
        let hi = max_scale.clamp(lo, 1.0);
        Self {
            target_fps: fps,
            min_scale: lo,
            max_scale: hi,
            current_scale: initial_scale.clamp(lo, hi),
            ewma_frame_ms: 1000.0 / fps as f32,
            over_budget_frames: 0,
            under_budget_frames: 0,
        }
    }

    pub fn current_scale(&self) -> f32 {
        self.current_scale
    }

    pub fn ewma_frame_ms(&self) -> f32 {
        self.ewma_frame_ms
    }

    pub fn set_target(&mut self, target_fps: u16, max_scale: f32) {
        self.target_fps = target_fps.clamp(24, 240);
        self.max_scale = max_scale.clamp(self.min_scale, 1.0);
        self.current_scale = self.current_scale.clamp(self.min_scale, self.max_scale);
    }

    /// Feeds the latest measured frame time in milliseconds and returns the updated `render_scale`.
    pub fn record_frame_ms(&mut self, frame_ms: f32) -> f32 {
        if !frame_ms.is_finite() || frame_ms <= 0.0 {
            return self.current_scale;
        }
        let clamped_ms = frame_ms.clamp(1.0, 200.0);
        self.ewma_frame_ms = self.ewma_frame_ms * 0.85 + clamped_ms * 0.15;

        let budget_ms = 1000.0 / self.target_fps as f32;
        if self.ewma_frame_ms > budget_ms * 1.08 {
            self.over_budget_frames += 1;
            self.under_budget_frames = 0;
            if self.over_budget_frames >= 8 {
                self.current_scale = (self.current_scale - 0.05).max(self.min_scale);
                self.over_budget_frames = 0;
            }
        } else if self.ewma_frame_ms < budget_ms * 0.82 {
            self.under_budget_frames += 1;
            self.over_budget_frames = 0;
            if self.under_budget_frames >= 24 {
                self.current_scale = (self.current_scale + 0.05).min(self.max_scale);
                self.under_budget_frames = 0;
            }
        } else {
            self.over_budget_frames = 0;
            self.under_budget_frames = 0;
        }
        self.current_scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_resolution_scales_down_under_thermal_load_and_recovers() {
        let mut scaler = DynamicResolutionScaler::new(60, 0.60, 1.0, 1.0);
        // Simulate sustained 24ms frames (> 16.67ms budget).
        for _ in 0..30 {
            scaler.record_frame_ms(24.0);
        }
        assert!(
            scaler.current_scale() < 0.95,
            "scale should drop under load, got {}",
            scaler.current_scale()
        );
        let dropped = scaler.current_scale();

        // Simulate sustained 10ms frames -> recovers smoothly.
        for _ in 0..80 {
            scaler.record_frame_ms(10.0);
        }
        assert!(scaler.current_scale() > dropped);
    }
}
