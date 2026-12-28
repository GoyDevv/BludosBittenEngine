use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct EngineClock {
    start: Instant,
    last_frame: Instant,
    raw_dt: f32,
    scaled_dt: f32,
    elapsed_secs: f64,
    unscaled_elapsed_secs: f64,
    time_scale: f32,
    max_dt: f32,
    paused: bool,
    frame_index: u64,
}

impl EngineClock {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            last_frame: now,
            raw_dt: 0.0,
            scaled_dt: 0.0,
            elapsed_secs: 0.0,
            unscaled_elapsed_secs: 0.0,
            time_scale: 1.0,
            max_dt: 0.1,
            paused: false,
            frame_index: 0,
        }
    }

    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        self.tick_with_dt(dt)
    }

    pub fn tick_with_dt(&mut self, dt_secs: f32) -> f32 {
        let clamped = if dt_secs.is_finite() {
            dt_secs.clamp(0.0, self.max_dt)
        } else {
            0.0
        };
        self.raw_dt = clamped;
        self.unscaled_elapsed_secs += clamped as f64;
        self.scaled_dt = if self.paused {
            0.0
        } else {
            clamped * self.time_scale
        };
        self.elapsed_secs += self.scaled_dt as f64;
        self.frame_index = self.frame_index.wrapping_add(1);
        self.scaled_dt
    }

    pub fn set_time_scale(&mut self, scale: f32) {
        if scale.is_finite() {
            self.time_scale = scale.clamp(0.0, 16.0);
        }
    }

    pub fn set_max_dt(&mut self, max_dt: f32) {
        if max_dt.is_finite() && max_dt > 0.0 {
            self.max_dt = max_dt;
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn raw_dt(&self) -> f32 {
        self.raw_dt
    }

    pub fn dt(&self) -> f32 {
        self.scaled_dt
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.elapsed_secs
    }

    pub fn unscaled_elapsed_secs(&self) -> f64 {
        self.unscaled_elapsed_secs
    }

    pub fn uptime(&self) -> Duration {
        self.start.elapsed()
    }

    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }
}

impl Default for EngineClock {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
pub struct FixedTimestep {
    fixed_dt: f32,
    accumulator: f32,
    max_substeps: u32,
    total_steps: u64,
}

impl FixedTimestep {
    pub fn new(fixed_dt: f32, max_substeps: u32) -> Self {
        let safe_dt = if fixed_dt.is_finite() && fixed_dt > 1e-5 {
            fixed_dt
        } else {
            1.0 / 60.0
        };
        Self {
            fixed_dt: safe_dt,
            accumulator: 0.0,
            max_substeps: max_substeps.max(1),
            total_steps: 0,
        }
    }

    pub fn fixed_dt(&self) -> f32 {
        self.fixed_dt
    }

    pub fn accumulator(&self) -> f32 {
        self.accumulator
    }

    pub fn alpha(&self) -> f32 {
        (self.accumulator / self.fixed_dt).clamp(0.0, 1.0)
    }

    pub fn total_steps(&self) -> u64 {
        self.total_steps
    }

    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }

    pub fn step<F: FnMut(f32)>(&mut self, frame_dt: f32, mut on_fixed_step: F) -> u32 {
        if !frame_dt.is_finite() || frame_dt <= 0.0 {
            return 0;
        }
        let max_accum = self.fixed_dt * (self.max_substeps as f32);
        self.accumulator = (self.accumulator + frame_dt).min(max_accum);
        let mut steps = 0;
        while self.accumulator >= self.fixed_dt && steps < self.max_substeps {
            on_fixed_step(self.fixed_dt);
            self.accumulator -= self.fixed_dt;
            steps += 1;
            self.total_steps = self.total_steps.wrapping_add(1);
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_clamps_dt_and_respects_pause_and_scale() {
        let mut clock = EngineClock::new();
        clock.set_max_dt(0.05);
        assert!((clock.tick_with_dt(0.5) - 0.05).abs() < 1e-6);
        clock.set_time_scale(0.5);
        assert!((clock.tick_with_dt(0.04) - 0.02).abs() < 1e-6);
        clock.set_paused(true);
        assert_eq!(clock.tick_with_dt(0.04), 0.0);
        assert_eq!(clock.frame_index(), 3);
    }

    #[test]
    fn fixed_timestep_accumulates_and_caps_substeps() {
        let mut fixed = FixedTimestep::new(1.0 / 60.0, 4);
        let mut ran = 0;
        let steps = fixed.step(0.051, |_| ran += 1);
        assert_eq!(steps, 3);
        assert_eq!(ran, 3);
        assert!(fixed.alpha() >= 0.0 && fixed.alpha() <= 1.0);

        let capped = fixed.step(10.0, |_| {});
        assert_eq!(capped, 4);
    }
}
