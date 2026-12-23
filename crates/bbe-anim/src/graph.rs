use crate::{AnimationClip, PoseBuffer, Skeleton, blend_poses_into, sample_clip_into, shortest_slerp};
use bbe_core::{Quat, Vec2, Vec3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimParamValue {
    Float(f32),
    Bool(bool),
    Trigger(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnimCondition {
    FloatGreater(String, f32),
    FloatLess(String, f32),
    BoolEquals(String, bool),
    Trigger(String),
}

impl AnimCondition {
    pub fn is_met(&self, params: &HashMap<String, AnimParamValue>) -> bool {
        match self {
            Self::FloatGreater(name, threshold) => matches!(
                params.get(name),
                Some(AnimParamValue::Float(v)) if *v > *threshold
            ),
            Self::FloatLess(name, threshold) => matches!(
                params.get(name),
                Some(AnimParamValue::Float(v)) if *v < *threshold
            ),
            Self::BoolEquals(name, expected) => matches!(
                params.get(name),
                Some(AnimParamValue::Bool(v)) if *v == *expected
            ),
            Self::Trigger(name) => matches!(
                params.get(name),
                Some(AnimParamValue::Trigger(true))
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimState {
    pub name: String,
    pub clip_index: usize,
    pub speed: f32,
    pub looping: bool,
}

impl AnimState {
    pub fn new(name: impl Into<String>, clip_index: usize, speed: f32, looping: bool) -> Self {
        Self {
            name: name.into(),
            clip_index,
            speed: speed.max(0.0),
            looping,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimTransition {
    pub from: Option<usize>,
    pub to: usize,
    pub conditions: Vec<AnimCondition>,
    pub crossfade_secs: f32,
    pub exit_time: Option<f32>,
}

impl AnimTransition {
    pub fn new(
        from: Option<usize>,
        to: usize,
        conditions: Vec<AnimCondition>,
        crossfade_secs: f32,
    ) -> Self {
        Self {
            from,
            to,
            conditions,
            crossfade_secs: crossfade_secs.max(0.0),
            exit_time: None,
        }
    }

    pub fn with_exit_time(mut self, normalized_exit_time: f32) -> Self {
        self.exit_time = Some(normalized_exit_time.clamp(0.0, 1.0));
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ActiveCrossfade {
    from_state: usize,
    from_time: f32,
    elapsed: f32,
    duration: f32,
}

#[derive(Debug, Clone)]
pub struct AnimStateMachine {
    pub states: Vec<AnimState>,
    pub transitions: Vec<AnimTransition>,
    pub params: HashMap<String, AnimParamValue>,
    current_state: usize,
    current_time: f32,
    crossfade: Option<ActiveCrossfade>,
}

impl AnimStateMachine {
    pub fn new(states: Vec<AnimState>, entry_state: usize) -> Self {
        let clamped_entry = if states.is_empty() {
            0
        } else {
            entry_state.min(states.len() - 1)
        };
        Self {
            states,
            transitions: Vec::new(),
            params: HashMap::new(),
            current_state: clamped_entry,
            current_time: 0.0,
            crossfade: None,
        }
    }

    pub fn add_transition(&mut self, transition: AnimTransition) {
        self.transitions.push(transition);
    }

    pub fn set_float(&mut self, name: impl Into<String>, value: f32) {
        self.params.insert(name.into(), AnimParamValue::Float(value));
    }

    pub fn set_bool(&mut self, name: impl Into<String>, value: bool) {
        self.params.insert(name.into(), AnimParamValue::Bool(value));
    }

    pub fn fire_trigger(&mut self, name: impl Into<String>) {
        self.params.insert(name.into(), AnimParamValue::Trigger(true));
    }

    pub fn current_state_index(&self) -> usize {
        self.current_state
    }

    pub fn current_state_name(&self) -> Option<&str> {
        self.states.get(self.current_state).map(|s| s.name.as_str())
    }

    pub fn current_time(&self) -> f32 {
        self.current_time
    }

    pub fn is_crossfading(&self) -> bool {
        self.crossfade.is_some()
    }

    pub fn crossfade_progress(&self) -> f32 {
        match self.crossfade {
            Some(cf) if cf.duration > 1e-6 => (cf.elapsed / cf.duration).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn force_state(&mut self, target_state: usize, crossfade_secs: f32) {
        if target_state >= self.states.len() || target_state == self.current_state {
            return;
        }
        if crossfade_secs > 1e-5 {
            self.crossfade = Some(ActiveCrossfade {
                from_state: self.current_state,
                from_time: self.current_time,
                elapsed: 0.0,
                duration: crossfade_secs,
            });
        } else {
            self.crossfade = None;
        }
        self.current_state = target_state;
        self.current_time = 0.0;
    }

    pub fn update(&mut self, dt: f32, clips: &[AnimationClip]) {
        if self.states.is_empty() || dt < 0.0 {
            return;
        }

        let cur_idx = self.current_state.min(self.states.len() - 1);
        let cur_state = &self.states[cur_idx];
        let cur_duration = clips
            .get(cur_state.clip_index)
            .map(|c| c.duration)
            .unwrap_or(0.0);

        self.current_time = advance_clip_time(
            self.current_time,
            dt * cur_state.speed,
            cur_duration,
            cur_state.looping,
        );

        if let Some(mut cf) = self.crossfade {
            let from_state = &self.states[cf.from_state.min(self.states.len() - 1)];
            let from_duration = clips
                .get(from_state.clip_index)
                .map(|c| c.duration)
                .unwrap_or(0.0);
            cf.from_time = advance_clip_time(
                cf.from_time,
                dt * from_state.speed,
                from_duration,
                from_state.looping,
            );
            cf.elapsed += dt;
            if cf.elapsed >= cf.duration {
                self.crossfade = None;
            } else {
                self.crossfade = Some(cf);
            }
        }

        let normalized_time = if cur_duration > 1e-6 {
            (self.current_time / cur_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let mut matched_idx: Option<usize> = None;
        for (idx, tr) in self.transitions.iter().enumerate() {
            if tr.to >= self.states.len() || tr.to == self.current_state {
                continue;
            }
            if let Some(from) = tr.from
                && from != self.current_state
            {
                continue;
            }
            if let Some(exit) = tr.exit_time
                && normalized_time < exit
            {
                continue;
            }
            if tr.conditions.iter().all(|c| c.is_met(&self.params)) {
                matched_idx = Some(idx);
                break;
            }
        }

        if let Some(tr_idx) = matched_idx {
            let target = self.transitions[tr_idx].to;
            let fade = self.transitions[tr_idx].crossfade_secs;
            let consumed_triggers: Vec<String> = self.transitions[tr_idx]
                .conditions
                .iter()
                .filter_map(|c| match c {
                    AnimCondition::Trigger(name) => Some(name.clone()),
                    _ => None,
                })
                .collect();
            for trig in consumed_triggers {
                self.params.insert(trig, AnimParamValue::Trigger(false));
            }
            self.force_state(target, fade);
        }
    }

    pub fn evaluate_into(
        &self,
        skeleton: &Skeleton,
        clips: &[AnimationClip],
        out_pose: &mut PoseBuffer,
        scratch_from: &mut PoseBuffer,
        scratch_to: &mut PoseBuffer,
    ) {
        if self.states.is_empty() {
            out_pose.reset_to_bind(skeleton);
            return;
        }
        let cur = &self.states[self.current_state.min(self.states.len() - 1)];
        let Some(to_clip) = clips.get(cur.clip_index) else {
            out_pose.reset_to_bind(skeleton);
            return;
        };

        if let Some(cf) = self.crossfade {
            let from = &self.states[cf.from_state.min(self.states.len() - 1)];
            if let Some(from_clip) = clips.get(from.clip_index) {
                let raw_t = if cf.duration > 1e-6 {
                    (cf.elapsed / cf.duration).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let smooth_t = raw_t * raw_t * (3.0 - 2.0 * raw_t);
                sample_clip_into(skeleton, from_clip, cf.from_time, scratch_from);
                sample_clip_into(skeleton, to_clip, self.current_time, scratch_to);
                blend_poses_into(scratch_from, scratch_to, smooth_t, out_pose);
                return;
            }
        }

        sample_clip_into(skeleton, to_clip, self.current_time, out_pose);
    }
}

fn advance_clip_time(time: f32, delta: f32, duration: f32, looping: bool) -> f32 {
    if duration <= 1e-6 {
        return 0.0;
    }
    let next = time + delta;
    if looping {
        next.rem_euclid(duration)
    } else {
        next.clamp(0.0, duration)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendSample1D {
    pub clip_index: usize,
    pub threshold: f32,
}

#[derive(Debug, Clone, Default)]
pub struct BlendTree1D {
    pub samples: Vec<BlendSample1D>,
}

impl BlendTree1D {
    pub fn new(mut samples: Vec<BlendSample1D>) -> Self {
        samples.sort_by(|a, b| a.threshold.total_cmp(&b.threshold));
        Self { samples }
    }

    pub fn evaluate_into(
        &self,
        skeleton: &Skeleton,
        clips: &[AnimationClip],
        param: f32,
        normalized_phase: f32,
        out_pose: &mut PoseBuffer,
        scratch_a: &mut PoseBuffer,
        scratch_b: &mut PoseBuffer,
    ) {
        if self.samples.is_empty() {
            out_pose.reset_to_bind(skeleton);
            return;
        }
        let phase = if normalized_phase.is_finite() { normalized_phase.rem_euclid(1.0) } else { 0.0 };
        if self.samples.len() == 1 || param <= self.samples[0].threshold {
            if let Some(clip) = clips.get(self.samples[0].clip_index) {
                sample_clip_into(skeleton, clip, phase * clip.duration, out_pose);
            } else {
                out_pose.reset_to_bind(skeleton);
            }
            return;
        }
        let last = self.samples.len() - 1;
        if param >= self.samples[last].threshold {
            if let Some(clip) = clips.get(self.samples[last].clip_index) {
                sample_clip_into(skeleton, clip, phase * clip.duration, out_pose);
            } else {
                out_pose.reset_to_bind(skeleton);
            }
            return;
        }

        let mut hi = 1;
        while hi < self.samples.len() && self.samples[hi].threshold < param {
            hi += 1;
        }
        let lo = hi - 1;
        let s_lo = self.samples[lo];
        let s_hi = self.samples[hi];
        let span = (s_hi.threshold - s_lo.threshold).max(1e-6);
        let weight = ((param - s_lo.threshold) / span).clamp(0.0, 1.0);

        match (clips.get(s_lo.clip_index), clips.get(s_hi.clip_index)) {
            (Some(clip_a), Some(clip_b)) => {
                sample_clip_into(skeleton, clip_a, phase * clip_a.duration, scratch_a);
                sample_clip_into(skeleton, clip_b, phase * clip_b.duration, scratch_b);
                blend_poses_into(scratch_a, scratch_b, weight, out_pose);
            }
            (Some(clip_a), None) => {
                sample_clip_into(skeleton, clip_a, phase * clip_a.duration, out_pose);
            }
            (None, Some(clip_b)) => {
                sample_clip_into(skeleton, clip_b, phase * clip_b.duration, out_pose);
            }
            (None, None) => {
                out_pose.reset_to_bind(skeleton);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendSample2D {
    pub clip_index: usize,
    pub position: Vec2,
}

#[derive(Debug, Clone, Default)]
pub struct BlendTree2D {
    pub samples: Vec<BlendSample2D>,
}

impl BlendTree2D {
    pub fn new(samples: Vec<BlendSample2D>) -> Self {
        Self { samples }
    }

    pub fn compute_weights(&self, point: Vec2, out_weights: &mut Vec<f32>) {
        out_weights.clear();
        if self.samples.is_empty() {
            return;
        }
        out_weights.resize(self.samples.len(), 0.0);

        for (i, s) in self.samples.iter().enumerate() {
            if point.distance_squared(s.position) <= 1e-8 {
                out_weights[i] = 1.0;
                return;
            }
        }

        let mut sum = 0.0_f32;
        for (i, s) in self.samples.iter().enumerate() {
            let mut min_influence = f32::INFINITY;
            for (j, other) in self.samples.iter().enumerate() {
                if i == j {
                    continue;
                }
                let ij = other.position - s.position;
                let denom = ij.length_squared();
                if denom <= 1e-8 {
                    continue;
                }
                let ip = point - s.position;
                let influence = (1.0 - ip.dot(ij) / denom).clamp(0.0, 1.0);
                if influence < min_influence {
                    min_influence = influence;
                }
            }
            let w = if min_influence.is_finite() {
                min_influence
            } else {
                1.0
            };
            out_weights[i] = w;
            sum += w;
        }

        if sum > 1e-6 {
            for w in out_weights.iter_mut() {
                *w /= sum;
            }
        } else {
            let mut best_i = 0;
            let mut best_d = f32::INFINITY;
            for (i, s) in self.samples.iter().enumerate() {
                let d = point.distance_squared(s.position);
                if d < best_d {
                    best_d = d;
                    best_i = i;
                }
            }
            out_weights[best_i] = 1.0;
        }
    }

    pub fn evaluate_into(
        &self,
        skeleton: &Skeleton,
        clips: &[AnimationClip],
        point: Vec2,
        normalized_phase: f32,
        out_pose: &mut PoseBuffer,
        scratch_sample: &mut PoseBuffer,
        scratch_weights: &mut Vec<f32>,
    ) {
        if self.samples.is_empty() {
            out_pose.reset_to_bind(skeleton);
            return;
        }
        self.compute_weights(point, scratch_weights);
        let phase = if normalized_phase.is_finite() { normalized_phase.rem_euclid(1.0) } else { 0.0 };
        let count = skeleton.joint_count();
        out_pose.translations.clear();
        out_pose.translations.resize(count, Vec3::ZERO);
        out_pose.rotations.clear();
        out_pose.rotations.resize(count, Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
        out_pose.scales.clear();
        out_pose.scales.resize(count, Vec3::ZERO);

        let mut total_w = 0.0_f32;
        let mut ref_rots: Vec<Quat> = Vec::new();
        for (idx, &w) in scratch_weights.iter().enumerate() {
            if w <= 1e-5 {
                continue;
            }
            let Some(clip) = clips.get(self.samples[idx].clip_index) else {
                continue;
            };
            sample_clip_into(skeleton, clip, phase * clip.duration, scratch_sample);
            if ref_rots.is_empty() {
                ref_rots.extend_from_slice(&scratch_sample.rotations);
            }
            for j in 0..count {
                out_pose.translations[j] += scratch_sample.translations[j] * w;
                out_pose.scales[j] += scratch_sample.scales[j] * w;
                let mut q = scratch_sample.rotations[j].normalize();
                if q.dot(ref_rots[j]) < 0.0 {
                    q = Quat::from_xyzw(-q.x, -q.y, -q.z, -q.w);
                }
                let acc = out_pose.rotations[j];
                out_pose.rotations[j] = Quat::from_xyzw(
                    acc.x + q.x * w,
                    acc.y + q.y * w,
                    acc.z + q.z * w,
                    acc.w + q.w * w,
                );
            }
            total_w += w;
        }

        if total_w <= 1e-5 {
            out_pose.reset_to_bind(skeleton);
            return;
        }
        let inv = 1.0 / total_w;
        for j in 0..count {
            out_pose.translations[j] *= inv;
            out_pose.scales[j] *= inv;
            let q = out_pose.rotations[j];
            let len_sq = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
            out_pose.rotations[j] = if len_sq > 1e-10 {
                q.normalize()
            } else {
                skeleton.bind_rotations[j]
            };
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoneMask {
    pub weights: Vec<f32>,
}

impl BoneMask {
    pub fn all(joint_count: usize) -> Self {
        Self {
            weights: vec![1.0; joint_count],
        }
    }

    pub fn none(joint_count: usize) -> Self {
        Self {
            weights: vec![0.0; joint_count],
        }
    }

    pub fn from_subtree(skeleton: &Skeleton, root_joint: usize) -> Self {
        let count = skeleton.joint_count();
        let mut weights = vec![0.0; count];
        if root_joint >= count {
            return Self { weights };
        }
        weights[root_joint] = 1.0;
        for i in (root_joint + 1)..count {
            if let Some(p) = skeleton.parents[i]
                && weights[p] > 0.0
            {
                weights[i] = 1.0;
            }
        }
        Self { weights }
    }

    pub fn set_weight(&mut self, joint: usize, weight: f32) {
        if let Some(slot) = self.weights.get_mut(joint) {
            *slot = weight.clamp(0.0, 1.0);
        }
    }

    pub fn weight(&self, joint: usize) -> f32 {
        self.weights.get(joint).copied().unwrap_or(1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimLayerBlendMode {
    Override,
    Additive,
}

#[derive(Debug, Clone)]
pub struct AnimLayer {
    pub clip_index: usize,
    pub time: f32,
    pub weight: f32,
    pub mode: AnimLayerBlendMode,
    pub mask: Option<BoneMask>,
    pub reference_time: f32,
}

pub fn blend_masked_poses_into(
    base: &PoseBuffer,
    overlay: &PoseBuffer,
    mask: Option<&BoneMask>,
    weight: f32,
    out: &mut PoseBuffer,
) {
    let count = base.joint_count();
    assert_eq!(count, overlay.joint_count());
    let global_w = weight.clamp(0.0, 1.0);

    out.translations.resize(count, Vec3::ZERO);
    out.rotations.resize(count, Quat::IDENTITY);
    out.scales.resize(count, Vec3::ONE);

    for i in 0..count {
        let w = (global_w * mask.map_or(1.0, |m| m.weight(i))).clamp(0.0, 1.0);
        out.translations[i] = base.translations[i].lerp(overlay.translations[i], w);
        out.rotations[i] = shortest_slerp(base.rotations[i], overlay.rotations[i], w);
        out.scales[i] = base.scales[i].lerp(overlay.scales[i], w);
    }
}

pub fn apply_additive_pose_into(
    base: &PoseBuffer,
    additive: &PoseBuffer,
    reference: &PoseBuffer,
    mask: Option<&BoneMask>,
    weight: f32,
    out: &mut PoseBuffer,
) {
    let count = base.joint_count();
    assert_eq!(count, additive.joint_count());
    assert_eq!(count, reference.joint_count());
    let global_w = weight.clamp(0.0, 1.0);

    out.translations.resize(count, Vec3::ZERO);
    out.rotations.resize(count, Quat::IDENTITY);
    out.scales.resize(count, Vec3::ONE);

    for i in 0..count {
        let w = (global_w * mask.map_or(1.0, |m| m.weight(i))).clamp(0.0, 1.0);
        if w <= 1e-6 {
            out.translations[i] = base.translations[i];
            out.rotations[i] = base.rotations[i];
            out.scales[i] = base.scales[i];
            continue;
        }
        let dt = additive.translations[i] - reference.translations[i];
        out.translations[i] = base.translations[i] + dt * w;

        let q_ref_inv = reference.rotations[i].normalize().inverse();
        let q_delta = (additive.rotations[i].normalize() * q_ref_inv).normalize();
        let q_weighted = shortest_slerp(Quat::IDENTITY, q_delta, w);
        out.rotations[i] = (q_weighted * base.rotations[i].normalize()).normalize();

        let ref_s = reference.scales[i];
        let ratio = Vec3::new(
            if ref_s.x.abs() > 1e-6 {
                additive.scales[i].x / ref_s.x
            } else {
                1.0
            },
            if ref_s.y.abs() > 1e-6 {
                additive.scales[i].y / ref_s.y
            } else {
                1.0
            },
            if ref_s.z.abs() > 1e-6 {
                additive.scales[i].z / ref_s.z
            } else {
                1.0
            },
        );
        out.scales[i] = base.scales[i] * Vec3::ONE.lerp(ratio, w);
    }
}

#[derive(Debug, Clone)]
pub struct AnimGraphEvaluator {
    scratch_a: PoseBuffer,
    scratch_b: PoseBuffer,
    scratch_ref: PoseBuffer,
    scratch_tmp: PoseBuffer,
}

impl AnimGraphEvaluator {
    pub fn new(joint_count: usize) -> Self {
        Self {
            scratch_a: PoseBuffer::identity(joint_count),
            scratch_b: PoseBuffer::identity(joint_count),
            scratch_ref: PoseBuffer::identity(joint_count),
            scratch_tmp: PoseBuffer::identity(joint_count),
        }
    }

    pub fn evaluate_layers_into(
        &mut self,
        skeleton: &Skeleton,
        clips: &[AnimationClip],
        base_pose: &PoseBuffer,
        layers: &[AnimLayer],
        out_pose: &mut PoseBuffer,
    ) {
        out_pose.translations.clear();
        out_pose.translations.extend_from_slice(&base_pose.translations);
        out_pose.rotations.clear();
        out_pose.rotations.extend_from_slice(&base_pose.rotations);
        out_pose.scales.clear();
        out_pose.scales.extend_from_slice(&base_pose.scales);

        for layer in layers {
            if layer.weight <= 1e-5 {
                continue;
            }
            let Some(clip) = clips.get(layer.clip_index) else {
                continue;
            };
            sample_clip_into(skeleton, clip, layer.time, &mut self.scratch_a);
            match layer.mode {
                AnimLayerBlendMode::Override => {
                    blend_masked_poses_into(
                        out_pose,
                        &self.scratch_a,
                        layer.mask.as_ref(),
                        layer.weight,
                        &mut self.scratch_tmp,
                    );
                }
                AnimLayerBlendMode::Additive => {
                    sample_clip_into(skeleton, clip, layer.reference_time, &mut self.scratch_ref);
                    apply_additive_pose_into(
                        out_pose,
                        &self.scratch_a,
                        &self.scratch_ref,
                        layer.mask.as_ref(),
                        layer.weight,
                        &mut self.scratch_tmp,
                    );
                }
            }
            std::mem::swap(out_pose, &mut self.scratch_tmp);
        }
    }

    pub fn evaluate_state_machine_with_layers(
        &mut self,
        skeleton: &Skeleton,
        clips: &[AnimationClip],
        machine: &AnimStateMachine,
        layers: &[AnimLayer],
        out_pose: &mut PoseBuffer,
    ) {
        machine.evaluate_into(
            skeleton,
            clips,
            &mut self.scratch_tmp,
            &mut self.scratch_a,
            &mut self.scratch_b,
        );
        if layers.is_empty() {
            out_pose.translations.clear();
            out_pose
                .translations
                .extend_from_slice(&self.scratch_tmp.translations);
            out_pose.rotations.clear();
            out_pose
                .rotations
                .extend_from_slice(&self.scratch_tmp.rotations);
            out_pose.scales.clear();
            out_pose.scales.extend_from_slice(&self.scratch_tmp.scales);
            return;
        }
        let base = self.scratch_tmp.clone();
        self.evaluate_layers_into(skeleton, clips, &base, layers, out_pose);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RootMotionDelta {
    pub delta_translation: Vec3,
    pub delta_yaw_rad: f32,
}

fn safe_quat_norm(q: Quat) -> Quat {
    let len_sq = q.length_squared();
    if len_sq.is_finite() && len_sq > 1e-12 {
        q / len_sq.sqrt()
    } else {
        Quat::IDENTITY
    }
}

/// Intrinsic YXZ yaw extraction: rotates +Z forward to `(2(xz + wy), 2(yz - wx), 1 - 2(x^2 + y^2))`.
fn extract_yaw_rad(q: Quat) -> f32 {
    let q = safe_quat_norm(q);
    let siny_cosp = 2.0 * (q.w * q.y + q.x * q.z);
    let cosy_cosp = 1.0 - 2.0 * (q.x * q.x + q.y * q.y);
    siny_cosp.atan2(cosy_cosp)
}

fn wrap_angle_rad(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

pub fn extract_root_motion(
    skeleton: &Skeleton,
    clip: &AnimationClip,
    root_joint: usize,
    prev_time: f32,
    curr_time: f32,
    pose_to_strip: Option<&mut PoseBuffer>,
) -> RootMotionDelta {
    if root_joint >= skeleton.joint_count() || clip.duration <= 1e-6 {
        return RootMotionDelta::default();
    }
    let prev_pose = clip.sample_clip(skeleton, prev_time);
    let curr_pose = clip.sample_clip(skeleton, curr_time);

    let prev_t = clip.resolve_time(prev_time);
    let curr_t = clip.resolve_time(curr_time);

    let (delta_translation, delta_yaw_rad) = if clip.looping && curr_t < prev_t {
        let end_pose = clip.sample_clip_clamped(skeleton, clip.duration);
        let start_pose = clip.sample_clip_clamped(skeleton, 0.0);
        let dt1 = end_pose.translations[root_joint] - prev_pose.translations[root_joint];
        let dt2 = curr_pose.translations[root_joint] - start_pose.translations[root_joint];
        let dy1 = wrap_angle_rad(
            extract_yaw_rad(end_pose.rotations[root_joint])
                - extract_yaw_rad(prev_pose.rotations[root_joint]),
        );
        let dy2 = wrap_angle_rad(
            extract_yaw_rad(curr_pose.rotations[root_joint])
                - extract_yaw_rad(start_pose.rotations[root_joint]),
        );
        (dt1 + dt2, wrap_angle_rad(dy1 + dy2))
    } else {
        let dt = curr_pose.translations[root_joint] - prev_pose.translations[root_joint];
        let dy = wrap_angle_rad(
            extract_yaw_rad(curr_pose.rotations[root_joint])
                - extract_yaw_rad(prev_pose.rotations[root_joint]),
        );
        (dt, dy)
    };

    if let Some(pose) = pose_to_strip
        && root_joint < pose.joint_count()
    {
        pose.translations[root_joint].x = skeleton.bind_translations[root_joint].x;
        pose.translations[root_joint].z = skeleton.bind_translations[root_joint].z;
        let cur_yaw = extract_yaw_rad(pose.rotations[root_joint]);
        let bind_yaw = extract_yaw_rad(skeleton.bind_rotations[root_joint]);
        let yaw_delta = wrap_angle_rad(cur_yaw - bind_yaw);
        if yaw_delta.abs() > 1e-6 {
            pose.rotations[root_joint] =
                safe_quat_norm(Quat::from_rotation_y(-yaw_delta) * pose.rotations[root_joint]);
        }
    }

    RootMotionDelta {
        delta_translation,
        delta_yaw_rad,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Interpolation, Track};

    fn make_humanoid_mini_skeleton() -> Skeleton {
        Skeleton::from_bind_trs(
            vec![
                "Hips".into(),
                "Spine".into(),
                "Head".into(),
                "LeftLeg".into(),
            ],
            vec![None, Some(0), Some(1), Some(0)],
            vec![
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.5, 0.0),
                Vec3::new(0.0, 0.4, 0.0),
                Vec3::new(-0.2, -0.5, 0.0),
            ],
            vec![Quat::IDENTITY; 4],
            vec![Vec3::ONE; 4],
        )
        .unwrap()
    }

    fn make_translation_clip(name: &str, joint: usize, from: Vec3, to: Vec3, duration: f32) -> AnimationClip {
        let mut clip = AnimationClip::new(name, duration, true);
        clip.add_translation_track(
            joint,
            Track::new(vec![0.0, duration], vec![from, to], Interpolation::Linear).unwrap(),
        );
        clip
    }

    #[test]
    fn state_machine_crossfades_on_float_and_consumes_trigger() {
        let skel = make_humanoid_mini_skeleton();
        let idle = make_translation_clip("Idle", 0, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0), 1.0);
        let run = make_translation_clip("Run", 0, Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0), 1.0);
        let jump = make_translation_clip("Jump", 0, Vec3::new(0.0, 4.0, 0.0), Vec3::new(0.0, 4.0, 0.0), 0.5);
        let clips = vec![idle, run, jump];

        let mut sm = AnimStateMachine::new(
            vec![
                AnimState::new("Idle", 0, 1.0, true),
                AnimState::new("Run", 1, 1.0, true),
                AnimState::new("Jump", 2, 1.0, false),
            ],
            0,
        );
        sm.add_transition(AnimTransition::new(
            Some(0),
            1,
            vec![AnimCondition::FloatGreater("speed".into(), 0.5)],
            0.2,
        ));
        sm.add_transition(AnimTransition::new(
            None,
            2,
            vec![AnimCondition::Trigger("jump".into())],
            0.1,
        ));

        sm.set_float("speed", 1.5);
        sm.update(0.05, &clips);
        assert_eq!(sm.current_state_name(), Some("Run"));
        assert!(sm.is_crossfading());

        sm.update(0.1, &clips);
        let mut out = skel.bind_pose();
        let mut sa = skel.bind_pose();
        let mut sb = skel.bind_pose();
        sm.evaluate_into(&skel, &clips, &mut out, &mut sa, &mut sb);
        assert!((out.translations[0].y - 1.5).abs() < 1e-4);

        sm.update(0.15, &clips);
        assert!(!sm.is_crossfading());

        sm.fire_trigger("jump");
        sm.update(0.02, &clips);
        assert_eq!(sm.current_state_name(), Some("Jump"));
        assert_eq!(sm.params.get("jump"), Some(&AnimParamValue::Trigger(false)));
    }

    #[test]
    fn blend_tree_1d_and_2d_interpolate_cleanly() {
        let skel = make_humanoid_mini_skeleton();
        let idle = make_translation_clip("Idle", 1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 0.5, 0.0), 1.0);
        let walk = make_translation_clip("Walk", 1, Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.0, 1.5, 0.0), 1.0);
        let run = make_translation_clip("Run", 1, Vec3::new(0.0, 3.5, 0.0), Vec3::new(0.0, 3.5, 0.0), 1.0);
        let strafe_r = make_translation_clip("StrafeR", 1, Vec3::new(2.0, 0.5, 0.0), Vec3::new(2.0, 0.5, 0.0), 1.0);
        let clips = vec![idle, walk, run, strafe_r];

        let tree1d = BlendTree1D::new(vec![
            BlendSample1D { clip_index: 0, threshold: 0.0 },
            BlendSample1D { clip_index: 1, threshold: 1.0 },
            BlendSample1D { clip_index: 2, threshold: 3.0 },
        ]);
        let mut out = skel.bind_pose();
        let mut sa = skel.bind_pose();
        let mut sb = skel.bind_pose();
        tree1d.evaluate_into(&skel, &clips, 2.0, 0.25, &mut out, &mut sa, &mut sb);
        assert!((out.translations[1].y - 2.5).abs() < 1e-4);

        let tree2d = BlendTree2D::new(vec![
            BlendSample2D { clip_index: 0, position: Vec2::new(0.0, 0.0) },
            BlendSample2D { clip_index: 1, position: Vec2::new(0.0, 1.0) },
            BlendSample2D { clip_index: 3, position: Vec2::new(1.0, 0.0) },
        ]);
        let mut weights = Vec::new();
        tree2d.evaluate_into(&skel, &clips, Vec2::new(0.5, 0.5), 0.0, &mut out, &mut sa, &mut weights);
        assert!(out.translations[1].x > 0.5 && out.translations[1].y > 0.7);
    }

    #[test]
    fn masked_override_and_additive_layers_preserve_unmasked_bones() {
        let skel = make_humanoid_mini_skeleton();
        let base_clip = make_translation_clip("Base", 3, Vec3::new(-0.2, -0.5, 1.0), Vec3::new(-0.2, -0.5, 1.0), 1.0);
        let mut upper_clip = AnimationClip::new("Wave", 1.0, true);
        upper_clip.add_translation_track(
            2,
            Track::new(vec![0.0, 1.0], vec![Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.0, 0.8, 0.0)], Interpolation::Linear).unwrap(),
        );
        upper_clip.add_translation_track(
            3,
            Track::new(vec![0.0, 1.0], vec![Vec3::new(9.0, 9.0, 9.0), Vec3::new(9.0, 9.0, 9.0)], Interpolation::Linear).unwrap(),
        );
        let mut add_clip = AnimationClip::new("Recoil", 1.0, false);
        add_clip.add_translation_track(
            1,
            Track::new(vec![0.0, 1.0], vec![Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 0.5, -0.4)], Interpolation::Linear).unwrap(),
        );
        let clips = vec![base_clip, upper_clip, add_clip];

        let upper_mask = BoneMask::from_subtree(&skel, 1);
        assert_eq!(upper_mask.weight(0), 0.0);
        assert_eq!(upper_mask.weight(1), 1.0);
        assert_eq!(upper_mask.weight(2), 1.0);
        assert_eq!(upper_mask.weight(3), 0.0);

        let base_pose = clips[0].sample_clip(&skel, 0.0);
        let layers = vec![
            AnimLayer {
                clip_index: 1,
                time: 0.0,
                weight: 1.0,
                mode: AnimLayerBlendMode::Override,
                mask: Some(upper_mask.clone()),
                reference_time: 0.0,
            },
            AnimLayer {
                clip_index: 2,
                time: 1.0,
                weight: 0.5,
                mode: AnimLayerBlendMode::Additive,
                mask: Some(upper_mask),
                reference_time: 0.0,
            },
        ];

        let mut eval = AnimGraphEvaluator::new(skel.joint_count());
        let mut out = skel.bind_pose();
        eval.evaluate_layers_into(&skel, &clips, &base_pose, &layers, &mut out);

        assert!((out.translations[3].z - 1.0).abs() < 1e-5);
        assert!((out.translations[2].y - 0.8).abs() < 1e-5);
        assert!((out.translations[1].z - (-0.2)).abs() < 1e-5);
    }

    #[test]
    fn root_motion_handles_loop_wrap_and_strips_horizontal_translation() {
        let skel = make_humanoid_mini_skeleton();
        let walk = make_translation_clip(
            "Walk",
            0,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 2.0),
            1.0,
        );
        let mut pose = walk.sample_clip(&skel, 0.1);
        let delta = extract_root_motion(&skel, &walk, 0, 0.9, 1.1, Some(&mut pose));
        assert!((delta.delta_translation.z - 0.4).abs() < 1e-4);
        assert_eq!(pose.translations[0].x, 0.0);
        assert_eq!(pose.translations[0].z, 0.0);
        assert!((pose.translations[0].y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn wave2_extract_yaw_rad_unbiased_under_pitch() {
        let yaw = 0.75f32;
        let pitch = 0.6f32;
        let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
        let got = extract_yaw_rad(q);
        assert!((got - yaw).abs() < 1e-4, "expected yaw={yaw}, got {got}");
    }
}
