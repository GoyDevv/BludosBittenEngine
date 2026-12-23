#![deny(warnings)]

pub mod graph;
pub mod ik;
pub use graph::*;
pub use ik::*;

use bbe_core::{Mat4, Quat, Vec3};
use std::fmt;

pub type Mat3x4 = [[f32; 4]; 3];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimError {
    MismatchedJointArrayLengths,
    InvalidParentIndex { joint: usize, parent: usize },
    MismatchedTrackLengths,
    NonMonotonicKeyframes,
    MissingCubicTangents,
    JointOutOfBounds { joint: usize, joint_count: usize },
}

impl fmt::Display for AnimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MismatchedJointArrayLengths => {
                write!(f, "skeleton joint arrays must have identical lengths")
            }
            Self::InvalidParentIndex { joint, parent } => {
                write!(f, "joint {joint} references invalid parent {parent}")
            }
            Self::MismatchedTrackLengths => {
                write!(f, "track keyframe times and values must have identical lengths")
            }
            Self::NonMonotonicKeyframes => {
                write!(f, "track keyframe times must be strictly increasing")
            }
            Self::MissingCubicTangents => {
                write!(f, "cubic spline tracks require in_tangents and out_tangents matching values")
            }
            Self::JointOutOfBounds { joint, joint_count } => {
                write!(f, "joint index {joint} out of bounds for skeleton with {joint_count} joints")
            }
        }
    }
}

impl std::error::Error for AnimError {}

#[derive(Debug, Clone)]
pub struct Skeleton {
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub bind_translations: Vec<Vec3>,
    pub bind_rotations: Vec<Quat>,
    pub bind_scales: Vec<Vec3>,
    pub inverse_bind_matrices: Vec<Mat4>,
}

impl Skeleton {
    pub fn new(
        names: Vec<String>,
        parents: Vec<Option<usize>>,
        bind_translations: Vec<Vec3>,
        bind_rotations: Vec<Quat>,
        bind_scales: Vec<Vec3>,
        inverse_bind_matrices: Vec<Mat4>,
    ) -> Result<Self, AnimError> {
        let count = names.len();
        if parents.len() != count
            || bind_translations.len() != count
            || bind_rotations.len() != count
            || bind_scales.len() != count
            || inverse_bind_matrices.len() != count
        {
            return Err(AnimError::MismatchedJointArrayLengths);
        }

        for (joint, &parent) in parents.iter().enumerate() {
            if let Some(p) = parent
                && p >= joint
            {
                return Err(AnimError::InvalidParentIndex { joint, parent: p });
            }
        }

        let normalized_rotations = bind_rotations.into_iter().map(Quat::normalize).collect();

        Ok(Self {
            names,
            parents,
            bind_translations,
            bind_rotations: normalized_rotations,
            bind_scales,
            inverse_bind_matrices,
        })
    }

    pub fn from_bind_trs(
        names: Vec<String>,
        parents: Vec<Option<usize>>,
        bind_translations: Vec<Vec3>,
        bind_rotations: Vec<Quat>,
        bind_scales: Vec<Vec3>,
    ) -> Result<Self, AnimError> {
        let count = names.len();
        if parents.len() != count
            || bind_translations.len() != count
            || bind_rotations.len() != count
            || bind_scales.len() != count
        {
            return Err(AnimError::MismatchedJointArrayLengths);
        }

        for (joint, &parent) in parents.iter().enumerate() {
            if let Some(p) = parent
                && p >= joint
            {
                return Err(AnimError::InvalidParentIndex { joint, parent: p });
            }
        }

        let normalized_rotations: Vec<Quat> =
            bind_rotations.into_iter().map(Quat::normalize).collect();
        let mut globals = Vec::with_capacity(count);
        let mut inverse_bind_matrices = Vec::with_capacity(count);

        for i in 0..count {
            let local = Mat4::from_scale_rotation_translation(
                bind_scales[i],
                normalized_rotations[i],
                bind_translations[i],
            );
            let global = match parents[i] {
                Some(p) => globals[p] * local,
                None => local,
            };
            globals.push(global);
            inverse_bind_matrices.push(global.inverse());
        }

        Ok(Self {
            names,
            parents,
            bind_translations,
            bind_rotations: normalized_rotations,
            bind_scales,
            inverse_bind_matrices,
        })
    }

    pub fn joint_count(&self) -> usize {
        self.names.len()
    }

    pub fn find_joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn bind_pose(&self) -> PoseBuffer {
        PoseBuffer {
            translations: self.bind_translations.clone(),
            rotations: self.bind_rotations.clone(),
            scales: self.bind_scales.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Step,
    Linear,
    CubicSpline,
}

pub trait AnimValue: Copy {
    fn normalize_value(self) -> Self;
    fn lerp_value(self, other: Self, t: f32) -> Self;
    fn cubic_hermite(
        v0: Self,
        out_tangent0: Self,
        v1: Self,
        in_tangent1: Self,
        dt: f32,
        s: f32,
    ) -> Self;
}

impl AnimValue for Vec3 {
    fn normalize_value(self) -> Self {
        self
    }

    fn lerp_value(self, other: Self, t: f32) -> Self {
        self.lerp(other, t)
    }

    fn cubic_hermite(
        v0: Self,
        out_tangent0: Self,
        v1: Self,
        in_tangent1: Self,
        dt: f32,
        s: f32,
    ) -> Self {
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        v0 * h00 + out_tangent0 * (h10 * dt) + v1 * h01 + in_tangent1 * (h11 * dt)
    }
}

impl AnimValue for Quat {
    fn normalize_value(self) -> Self {
        self.normalize()
    }

    fn lerp_value(self, other: Self, t: f32) -> Self {
        shortest_slerp(self, other, t)
    }

    fn cubic_hermite(
        v0: Self,
        out_tangent0: Self,
        v1: Self,
        in_tangent1: Self,
        dt: f32,
        s: f32,
    ) -> Self {
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        let sign = if v0.dot(v1) < 0.0 { -1.0 } else { 1.0 };
        let q1 = Quat::from_xyzw(v1.x * sign, v1.y * sign, v1.z * sign, v1.w * sign);
        let in1 = Quat::from_xyzw(
            in_tangent1.x * sign,
            in_tangent1.y * sign,
            in_tangent1.z * sign,
            in_tangent1.w * sign,
        );
        let x = v0.x * h00 + out_tangent0.x * (h10 * dt) + q1.x * h01 + in1.x * (h11 * dt);
        let y = v0.y * h00 + out_tangent0.y * (h10 * dt) + q1.y * h01 + in1.y * (h11 * dt);
        let z = v0.z * h00 + out_tangent0.z * (h10 * dt) + q1.z * h01 + in1.z * (h11 * dt);
        let w = v0.w * h00 + out_tangent0.w * (h10 * dt) + q1.w * h01 + in1.w * (h11 * dt);
        Quat::from_xyzw(x, y, z, w).normalize()
    }
}

#[derive(Debug, Clone)]
pub struct Track<T> {
    pub times: Vec<f32>,
    pub values: Vec<T>,
    pub in_tangents: Vec<T>,
    pub out_tangents: Vec<T>,
    pub interpolation: Interpolation,
}

impl<T: AnimValue> Track<T> {
    pub fn new(
        times: Vec<f32>,
        values: Vec<T>,
        interpolation: Interpolation,
    ) -> Result<Self, AnimError> {
        if interpolation == Interpolation::CubicSpline {
            return Err(AnimError::MissingCubicTangents);
        }
        validate_times(&times, values.len())?;
        Ok(Self {
            times,
            values,
            in_tangents: Vec::new(),
            out_tangents: Vec::new(),
            interpolation,
        })
    }

    pub fn cubic_spline(
        times: Vec<f32>,
        values: Vec<T>,
        in_tangents: Vec<T>,
        out_tangents: Vec<T>,
    ) -> Result<Self, AnimError> {
        validate_times(&times, values.len())?;
        if in_tangents.len() != values.len() || out_tangents.len() != values.len() {
            return Err(AnimError::MissingCubicTangents);
        }
        Ok(Self {
            times,
            values,
            in_tangents,
            out_tangents,
            interpolation: Interpolation::CubicSpline,
        })
    }

    pub fn sample(&self, time: f32) -> Option<T> {
        let len = self.times.len();
        if len == 0 {
            return None;
        }
        if !time.is_finite() || len == 1 || time <= self.times[0] {
            return Some(self.values[0].normalize_value());
        }
        let last = len - 1;
        if time >= self.times[last] {
            return Some(self.values[last].normalize_value());
        }

        let upper = self.times.partition_point(|&t| t <= time);
        let lower = upper.saturating_sub(1);
        let t0 = self.times[lower];
        let t1 = self.times[upper];
        let dt = t1 - t0;
        let s = if dt > 0.0 { (time - t0) / dt } else { 0.0 };

        let sampled = match self.interpolation {
            Interpolation::Step => self.values[lower].normalize_value(),
            Interpolation::Linear => self.values[lower].lerp_value(self.values[upper], s),
            Interpolation::CubicSpline => T::cubic_hermite(
                self.values[lower],
                self.out_tangents[lower],
                self.values[upper],
                self.in_tangents[upper],
                dt,
                s,
            ),
        };
        Some(sampled)
    }
}

fn validate_times(times: &[f32], value_count: usize) -> Result<(), AnimError> {
    if times.len() != value_count {
        return Err(AnimError::MismatchedTrackLengths);
    }
    if times.iter().any(|t| !t.is_finite()) {
        return Err(AnimError::NonMonotonicKeyframes);
    }
    for pair in times.windows(2) {
        if !(pair[1] > pair[0]) {
            return Err(AnimError::NonMonotonicKeyframes);
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub looping: bool,
    pub translation_joints: Vec<usize>,
    pub translation_tracks: Vec<Track<Vec3>>,
    pub rotation_joints: Vec<usize>,
    pub rotation_tracks: Vec<Track<Quat>>,
    pub scale_joints: Vec<usize>,
    pub scale_tracks: Vec<Track<Vec3>>,
}

impl AnimationClip {
    pub fn new(name: impl Into<String>, duration: f32, looping: bool) -> Self {
        Self {
            name: name.into(),
            duration: duration.max(0.0),
            looping,
            translation_joints: Vec::new(),
            translation_tracks: Vec::new(),
            rotation_joints: Vec::new(),
            rotation_tracks: Vec::new(),
            scale_joints: Vec::new(),
            scale_tracks: Vec::new(),
        }
    }

    pub fn add_translation_track(&mut self, joint: usize, track: Track<Vec3>) {
        self.translation_joints.push(joint);
        self.translation_tracks.push(track);
    }

    pub fn add_rotation_track(&mut self, joint: usize, track: Track<Quat>) {
        self.rotation_joints.push(joint);
        self.rotation_tracks.push(track);
    }

    pub fn add_scale_track(&mut self, joint: usize, track: Track<Vec3>) {
        self.scale_joints.push(joint);
        self.scale_tracks.push(track);
    }

    pub fn resolve_time(&self, time: f32) -> f32 {
        if !time.is_finite() || self.duration <= 0.0 {
            return 0.0;
        }
        if self.looping {
            time.rem_euclid(self.duration)
        } else {
            time.clamp(0.0, self.duration)
        }
    }

    pub fn sample_clip(&self, skeleton: &Skeleton, time: f32) -> PoseBuffer {
        let mut pose = skeleton.bind_pose();
        sample_clip_into(skeleton, self, time, &mut pose);
        pose
    }

    pub fn sample_clip_clamped(&self, skeleton: &Skeleton, time: f32) -> PoseBuffer {
        let mut pose = skeleton.bind_pose();
        let t = if !time.is_finite() || self.duration <= 0.0 {
            0.0
        } else {
            time.clamp(0.0, self.duration)
        };
        let joint_count = skeleton.joint_count();
        for (&joint, track) in self.translation_joints.iter().zip(&self.translation_tracks) {
            if joint < joint_count {
                if let Some(v) = track.sample(t) {
                    pose.translations[joint] = v;
                }
            }
        }
        for (&joint, track) in self.rotation_joints.iter().zip(&self.rotation_tracks) {
            if joint < joint_count {
                if let Some(q) = track.sample(t) {
                    pose.rotations[joint] = q;
                }
            }
        }
        for (&joint, track) in self.scale_joints.iter().zip(&self.scale_tracks) {
            if joint < joint_count {
                if let Some(sc) = track.sample(t) {
                    pose.scales[joint] = sc;
                }
            }
        }
        pose
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoseBuffer {
    pub translations: Vec<Vec3>,
    pub rotations: Vec<Quat>,
    pub scales: Vec<Vec3>,
}

impl PoseBuffer {
    pub fn identity(joint_count: usize) -> Self {
        Self {
            translations: vec![Vec3::ZERO; joint_count],
            rotations: vec![Quat::IDENTITY; joint_count],
            scales: vec![Vec3::ONE; joint_count],
        }
    }

    pub fn from_skeleton_bind(skeleton: &Skeleton) -> Self {
        skeleton.bind_pose()
    }

    pub fn joint_count(&self) -> usize {
        debug_assert_eq!(self.translations.len(), self.rotations.len());
        debug_assert_eq!(self.translations.len(), self.scales.len());
        self.translations.len()
    }

    pub fn reset_to_bind(&mut self, skeleton: &Skeleton) {
        self.translations.clear();
        self.translations
            .extend_from_slice(&skeleton.bind_translations);
        self.rotations.clear();
        self.rotations.extend_from_slice(&skeleton.bind_rotations);
        self.scales.clear();
        self.scales.extend_from_slice(&skeleton.bind_scales);
    }
}

pub fn sample_clip(skeleton: &Skeleton, clip: &AnimationClip, time: f32) -> PoseBuffer {
    clip.sample_clip(skeleton, time)
}

pub fn sample_clip_into(
    skeleton: &Skeleton,
    clip: &AnimationClip,
    time: f32,
    out_pose: &mut PoseBuffer,
) {
    out_pose.reset_to_bind(skeleton);
    let eval_time = clip.resolve_time(time);
    let joint_count = skeleton.joint_count();

    for (&joint, track) in clip
        .translation_joints
        .iter()
        .zip(clip.translation_tracks.iter())
    {
        if joint < joint_count
            && let Some(val) = track.sample(eval_time)
        {
            out_pose.translations[joint] = val;
        }
    }

    for (&joint, track) in clip.rotation_joints.iter().zip(clip.rotation_tracks.iter()) {
        if joint < joint_count
            && let Some(val) = track.sample(eval_time)
        {
            out_pose.rotations[joint] = val;
        }
    }

    for (&joint, track) in clip.scale_joints.iter().zip(clip.scale_tracks.iter()) {
        if joint < joint_count
            && let Some(val) = track.sample(eval_time)
        {
            out_pose.scales[joint] = val;
        }
    }
}

pub fn blend_poses(a: &PoseBuffer, b: &PoseBuffer, weight: f32) -> PoseBuffer {
    let mut out = PoseBuffer::identity(a.joint_count());
    blend_poses_into(a, b, weight, &mut out);
    out
}

pub fn blend_poses_into(a: &PoseBuffer, b: &PoseBuffer, weight: f32, out: &mut PoseBuffer) {
    let count = a.joint_count();
    assert_eq!(count, b.joint_count());
    let w = weight.clamp(0.0, 1.0);

    out.translations.resize(count, Vec3::ZERO);
    out.rotations.resize(count, Quat::IDENTITY);
    out.scales.resize(count, Vec3::ONE);

    for i in 0..count {
        out.translations[i] = a.translations[i].lerp(b.translations[i], w);
        out.rotations[i] = shortest_slerp(a.rotations[i], b.rotations[i], w);
        out.scales[i] = a.scales[i].lerp(b.scales[i], w);
    }
}

pub fn compute_global_transforms(
    skeleton: &Skeleton,
    pose: &PoseBuffer,
    out_globals: &mut Vec<Mat4>,
) {
    let count = skeleton.joint_count();
    assert_eq!(count, pose.joint_count());
    out_globals.clear();
    out_globals.reserve(count);

    for i in 0..count {
        let local = Mat4::from_scale_rotation_translation(
            pose.scales[i],
            pose.rotations[i].normalize(),
            pose.translations[i],
        );
        let global = match skeleton.parents[i] {
            Some(p) => out_globals[p] * local,
            None => local,
        };
        out_globals.push(global);
    }
}

pub fn compute_skinning_palette_mat3x4(
    skeleton: &Skeleton,
    pose: &PoseBuffer,
    out_palette: &mut Vec<Mat3x4>,
) {
    let mut globals = Vec::with_capacity(skeleton.joint_count());
    compute_global_transforms(skeleton, pose, &mut globals);

    out_palette.clear();
    out_palette.reserve(globals.len());

    for (global, inv_bind) in globals.iter().zip(skeleton.inverse_bind_matrices.iter()) {
        let skin = *global * *inv_bind;
        out_palette.push(mat4_to_mat3x4(skin));
    }
}

pub fn mat4_to_mat3x4(m: Mat4) -> Mat3x4 {
    let c0 = m.x_axis;
    let c1 = m.y_axis;
    let c2 = m.z_axis;
    let c3 = m.w_axis;
    [
        [c0.x, c1.x, c2.x, c3.x],
        [c0.y, c1.y, c2.y, c3.y],
        [c0.z, c1.z, c2.z, c3.z],
    ]
}

pub fn transform_point_mat3x4(m: &Mat3x4, p: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z + m[0][3],
        m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z + m[1][3],
        m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z + m[2][3],
    )
}

pub fn shortest_slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let a_norm = a.normalize();
    let mut b_norm = b.normalize();
    if a_norm.dot(b_norm) < 0.0 {
        b_norm = -b_norm;
    }
    a_norm.slerp(b_norm, t)
}

pub fn quantize_skin_weights_u8(weights: [f32; 4]) -> [u8; 4] {
    let mut clean = [0.0f64; 4];
    let mut sum = 0.0f64;
    for i in 0..4 {
        let w = weights[i];
        if w.is_finite() && w > 0.0 {
            let w64 = w as f64;
            clean[i] = w64;
            sum += w64;
        }
    }
    if !sum.is_finite() || sum <= 1e-8 {
        return [255, 0, 0, 0];
    }

    let scale = 255.0 / sum;
    let mut floors = [0u16; 4];
    let mut remainders = [0.0f64; 4];
    let mut floor_sum: u16 = 0;

    for i in 0..4 {
        let exact = clean[i] * scale;
        let f = exact.floor().clamp(0.0, 255.0);
        let fi = f as u16;
        floors[i] = fi;
        remainders[i] = exact - f;
        floor_sum += fi;
    }

    if floor_sum < 255 {
        let mut order = [0usize, 1, 2, 3];
        order.sort_by(|&a, &b| {
            remainders[b]
                .total_cmp(&remainders[a])
                .then_with(|| a.cmp(&b))
        });
        let mut remaining = (255 - floor_sum) as usize;
        for &idx in &order {
            if remaining == 0 {
                break;
            }
            if floors[idx] < 255 {
                floors[idx] += 1;
                remaining -= 1;
            }
        }
    } else if floor_sum > 255 {
        let mut order = [0usize, 1, 2, 3];
        order.sort_by(|&a, &b| {
            remainders[a]
                .total_cmp(&remainders[b])
                .then_with(|| b.cmp(&a))
        });
        let mut excess = (floor_sum - 255) as usize;
        for &idx in &order {
            if excess == 0 {
                break;
            }
            if floors[idx] > 0 {
                floors[idx] -= 1;
                excess -= 1;
            }
        }
    }

    [
        floors[0] as u8,
        floors[1] as u8,
        floors[2] as u8,
        floors[3] as u8,
    ]
}

fn pack_skin_mat3x4(m: Mat4) -> [[f32; 4]; 3] {
    let cols = m.to_cols_array_2d();
    let rows = [
        [cols[0][0], cols[1][0], cols[2][0], cols[3][0]],
        [cols[0][1], cols[1][1], cols[2][1], cols[3][1]],
        [cols[0][2], cols[1][2], cols[2][2], cols[3][2]],
    ];
    if rows.iter().flatten().all(|v| v.is_finite()) {
        rows
    } else {
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ]
    }
}

pub fn compute_skin_matrices_mat3x4(
    global_transforms: &[Mat4],
    inverse_bind_matrices: &[Mat4],
    out: &mut Vec<[[f32; 4]; 3]>,
) {
    out.clear();
    out.reserve(global_transforms.len());
    for (i, &g) in global_transforms.iter().enumerate() {
        let inv_bind = inverse_bind_matrices
            .get(i)
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        let m = g * inv_bind;
        out.push(pack_skin_mat3x4(m));
    }
}

pub fn compute_skin_matrices_flat_vec4(
    global_transforms: &[Mat4],
    inverse_bind_matrices: &[Mat4],
    out: &mut Vec<[f32; 4]>,
) {
    out.clear();
    out.reserve(global_transforms.len() * 3);
    for (i, &g) in global_transforms.iter().enumerate() {
        let inv_bind = inverse_bind_matrices
            .get(i)
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        let m = g * inv_bind;
        let rows = pack_skin_mat3x4(m);
        out.push(rows[0]);
        out.push(rows[1]);
        out.push(rows[2]);
    }
}

pub fn skin_normal_cofactor(m_rows: [[f32; 4]; 3], n: Vec3) -> Vec3 {
    let mut r0 = Vec3::new(m_rows[0][0], m_rows[0][1], m_rows[0][2]);
    let mut r1 = Vec3::new(m_rows[1][0], m_rows[1][1], m_rows[1][2]);
    let mut r2 = Vec3::new(m_rows[2][0], m_rows[2][1], m_rows[2][2]);
    let s = r0.length().max(r1.length()).max(r2.length());
    if !s.is_finite() || s <= 1e-12 {
        return Vec3::Y;
    }
    r0 /= s;
    r1 /= s;
    r2 /= s;
    let c0 = r1.cross(r2);
    let c1 = r2.cross(r0);
    let c2 = r0.cross(r1);
    let det = r0.dot(c0);
    let mut out = Vec3::new(c0.dot(n), c1.dot(n), c2.dot(n));
    if det < 0.0 {
        out = -out;
    }
    let len_sq = out.length_squared();
    if out.is_finite() && len_sq.is_finite() && len_sq > 1e-12 {
        out.normalize()
    } else {
        Vec3::Y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn approx_vec3(a: Vec3, b: Vec3, eps: f32) {
        assert!(
            (a - b).length() <= eps,
            "expected {b:?}, got {a:?} (diff={})",
            (a - b).length()
        );
    }

    fn approx_mat3x4(a: &Mat3x4, b: &Mat3x4, eps: f32) {
        for r in 0..3 {
            for c in 0..4 {
                assert!(
                    (a[r][c] - b[r][c]).abs() <= eps,
                    "mismatch at [{r}][{c}]: expected {}, got {}",
                    b[r][c],
                    a[r][c]
                );
            }
        }
    }

    fn two_bone_arm() -> Skeleton {
        Skeleton::from_bind_trs(
            vec!["root".to_owned(), "elbow".to_owned(), "hand".to_owned()],
            vec![None, Some(0), Some(1)],
            vec![Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 0.0)],
            vec![Quat::IDENTITY, Quat::IDENTITY, Quat::IDENTITY],
            vec![Vec3::ONE, Vec3::ONE, Vec3::ONE],
        )
        .unwrap()
    }

    #[test]
    fn hierarchical_fk_and_skinning_mat3x4() {
        let skel = two_bone_arm();

        let bind_pose = skel.bind_pose();
        let mut bind_palette = Vec::new();
        compute_skinning_palette_mat3x4(&skel, &bind_pose, &mut bind_palette);
        let identity_3x4: Mat3x4 = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for mat in &bind_palette {
            approx_mat3x4(mat, &identity_3x4, 1e-5);
        }

        let mut pose = skel.bind_pose();
        pose.rotations[0] = Quat::from_rotation_z(FRAC_PI_2);
        pose.rotations[1] = Quat::from_rotation_z(FRAC_PI_2);

        let mut globals = Vec::new();
        compute_global_transforms(&skel, &pose, &mut globals);

        approx_vec3(globals[0].transform_point3(Vec3::ZERO), Vec3::ZERO, 1e-5);
        approx_vec3(
            globals[1].transform_point3(Vec3::ZERO),
            Vec3::new(0.0, 2.0, 0.0),
            1e-5,
        );
        approx_vec3(
            globals[2].transform_point3(Vec3::ZERO),
            Vec3::new(-3.0, 2.0, 0.0),
            1e-5,
        );

        let mut palette = Vec::new();
        compute_skinning_palette_mat3x4(&skel, &pose, &mut palette);

        let bind_hand_world = Vec3::new(5.0, 0.0, 0.0);
        let skinned_hand = transform_point_mat3x4(&palette[2], bind_hand_world);
        approx_vec3(skinned_hand, Vec3::new(-3.0, 2.0, 0.0), 1e-5);
    }

    #[test]
    fn step_linear_and_cubic_spline_sampling() {
        let skel = two_bone_arm();

        let step_track = Track::new(
            vec![0.0, 1.0, 2.0],
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::new(20.0, 0.0, 0.0),
            ],
            Interpolation::Step,
        )
        .unwrap();
        approx_vec3(step_track.sample(0.75).unwrap(), Vec3::new(0.0, 0.0, 0.0), 1e-5);
        approx_vec3(step_track.sample(1.5).unwrap(), Vec3::new(10.0, 0.0, 0.0), 1e-5);

        let linear_track = Track::new(
            vec![0.0, 2.0],
            vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 8.0, 0.0)],
            Interpolation::Linear,
        )
        .unwrap();
        approx_vec3(
            linear_track.sample(0.5).unwrap(),
            Vec3::new(1.0, 2.0, 0.0),
            1e-5,
        );

        let cubic_track = Track::cubic_spline(
            vec![0.0, 1.0],
            vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)],
            vec![Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0)],
            vec![Vec3::new(3.0, 0.0, 0.0), Vec3::ZERO],
        )
        .unwrap();
        approx_vec3(
            cubic_track.sample(0.5).unwrap(),
            Vec3::new(0.5, 0.0, 0.0),
            1e-5,
        );

        let cubic_curved = Track::cubic_spline(
            vec![0.0, 2.0],
            vec![Vec3::ZERO, Vec3::new(0.0, 0.0, 0.0)],
            vec![Vec3::ZERO, Vec3::new(0.0, -4.0, 0.0)],
            vec![Vec3::new(0.0, 4.0, 0.0), Vec3::ZERO],
        )
        .unwrap();
        approx_vec3(
            cubic_curved.sample(1.0).unwrap(),
            Vec3::new(0.0, 2.0, 0.0),
            1e-5,
        );

        let mut clip = AnimationClip::new("test_clip", 2.0, true);
        clip.add_translation_track(0, linear_track);
        let rot_track = Track::new(
            vec![0.0, 2.0],
            vec![Quat::IDENTITY, Quat::from_rotation_z(FRAC_PI_2)],
            Interpolation::Linear,
        )
        .unwrap();
        clip.add_rotation_track(1, rot_track);

        let pose_mid = sample_clip(&skel, &clip, 1.0);
        approx_vec3(pose_mid.translations[0], Vec3::new(2.0, 4.0, 0.0), 1e-5);
        let expected_rot = Quat::from_rotation_z(FRAC_PI_2 * 0.5);
        assert!(pose_mid.rotations[1].dot(expected_rot).abs() > 0.9999);

        let pose_loop = sample_clip(&skel, &clip, 3.0);
        approx_vec3(pose_loop.translations[0], Vec3::new(2.0, 4.0, 0.0), 1e-5);
    }

    #[test]
    fn pose_blending_interpolates_trs_and_shortest_arc() {
        let skel = two_bone_arm();
        let mut a = skel.bind_pose();
        let mut b = skel.bind_pose();

        a.translations[0] = Vec3::new(0.0, 0.0, 0.0);
        b.translations[0] = Vec3::new(10.0, 20.0, 30.0);

        a.rotations[1] = Quat::IDENTITY;
        b.rotations[1] = -Quat::from_rotation_z(FRAC_PI_2);

        a.scales[2] = Vec3::ONE;
        b.scales[2] = Vec3::splat(3.0);

        let blended = blend_poses(&a, &b, 0.5);
        approx_vec3(blended.translations[0], Vec3::new(5.0, 10.0, 15.0), 1e-5);
        let expected_q = Quat::from_rotation_z(FRAC_PI_2 * 0.5);
        assert!(blended.rotations[1].dot(expected_q).abs() > 0.9999);
        approx_vec3(blended.scales[2], Vec3::splat(2.0), 1e-5);
    }

    #[test]
    fn skeleton_rejects_invalid_parent_order() {
        let err = Skeleton::from_bind_trs(
            vec!["a".to_owned(), "b".to_owned()],
            vec![Some(1), None],
            vec![Vec3::ZERO, Vec3::ZERO],
            vec![Quat::IDENTITY, Quat::IDENTITY],
            vec![Vec3::ONE, Vec3::ONE],
        )
        .unwrap_err();
        assert_eq!(err, AnimError::InvalidParentIndex { joint: 0, parent: 1 });
    }

    #[test]
    fn quantize_skin_weights_u8_exact_sum_and_sanitization() {
        let eq = quantize_skin_weights_u8([1.0, 1.0, 1.0, 1.0]);
        assert_eq!(eq.iter().map(|&v| v as u32).sum::<u32>(), 255);
        assert_eq!(eq, [64, 64, 64, 63]);

        let lrm = quantize_skin_weights_u8([0.25, 0.25, 0.5, 0.0]);
        assert_eq!(lrm.iter().map(|&v| v as u32).sum::<u32>(), 255);
        assert_eq!(lrm, [64, 64, 127, 0]);

        let varied = quantize_skin_weights_u8([0.1, 0.2, 0.3, 0.4]);
        assert_eq!(varied.iter().map(|&v| v as u32).sum::<u32>(), 255);

        assert_eq!(quantize_skin_weights_u8([0.0, 0.0, 0.0, 0.0]), [255, 0, 0, 0]);
        assert_eq!(quantize_skin_weights_u8([1e-9, 0.0, 0.0, 0.0]), [255, 0, 0, 0]);
        assert_eq!(
            quantize_skin_weights_u8([f32::NAN, -1.0, f32::INFINITY, f32::NEG_INFINITY]),
            [255, 0, 0, 0]
        );

        let sanitized = quantize_skin_weights_u8([f32::NAN, -2.0, 1.0, 3.0]);
        assert_eq!(sanitized.iter().map(|&v| v as u32).sum::<u32>(), 255);
        assert_eq!(sanitized, [0, 0, 64, 191]);
    }

    #[test]
    fn compute_skin_matrices_mat3x4_and_flat_vec4_match_mat4() {
        let g0 = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 0.5, 1.5),
            Quat::from_rotation_y(FRAC_PI_2),
            Vec3::new(3.0, -4.0, 5.0),
        );
        let g1 = Mat4::from_translation(Vec3::new(-2.0, 7.0, 1.0));
        let g2 = Mat4::from_cols_array(&[f32::NAN; 16]);
        let inv0 = Mat4::from_translation(Vec3::new(-1.0, 2.0, -3.0));

        let globals = [g0, g1, g2];
        let inv_binds = [inv0];

        let mut mat3x4_out = vec![[[9.0; 4]; 3]];
        compute_skin_matrices_mat3x4(&globals, &inv_binds, &mut mat3x4_out);
        assert_eq!(mat3x4_out.len(), 3);

        let mut flat_out = vec![[9.0; 4]];
        compute_skin_matrices_flat_vec4(&globals, &inv_binds, &mut flat_out);
        assert_eq!(flat_out.len(), 9);

        let sample_point = Vec3::new(1.5, -2.25, 4.0);
        let expected0 = (g0 * inv0).transform_point3(sample_point);
        let actual0 = transform_point_mat3x4(&mat3x4_out[0], sample_point);
        approx_vec3(actual0, expected0, 1e-4);

        let expected1 = g1.transform_point3(sample_point);
        let actual1 = transform_point_mat3x4(&mat3x4_out[1], sample_point);
        approx_vec3(actual1, expected1, 1e-4);

        let identity_3x4: Mat3x4 = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        approx_mat3x4(&mat3x4_out[2], &identity_3x4, 1e-6);

        for i in 0..3 {
            let flat_mat = [flat_out[i * 3], flat_out[i * 3 + 1], flat_out[i * 3 + 2]];
            approx_mat3x4(&flat_mat, &mat3x4_out[i], 1e-6);
        }
    }

    #[test]
    fn skin_normal_cofactor_non_uniform_scale_and_reflection() {
        let non_uniform = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 0.5, 1.0),
            Quat::from_rotation_z(FRAC_PI_2 * 0.5),
            Vec3::new(10.0, -5.0, 2.0),
        );
        let rows = pack_skin_mat3x4(non_uniform);
        let n = Vec3::new(1.0, 1.0, 0.0).normalize();
        let t1 = Vec3::new(-1.0, 1.0, 0.0).normalize();
        let t2 = Vec3::Z;

        let skinned_n = skin_normal_cofactor(rows, n);
        assert!((skinned_n.length() - 1.0).abs() <= 1e-5);
        let skinned_t1 = non_uniform.transform_vector3(t1);
        let skinned_t2 = non_uniform.transform_vector3(t2);
        assert!(skinned_n.dot(skinned_t1).abs() <= 1e-5);
        assert!(skinned_n.dot(skinned_t2).abs() <= 1e-5);

        let reflected = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        let reflected_rows = pack_skin_mat3x4(reflected);
        approx_vec3(skin_normal_cofactor(reflected_rows, Vec3::X), -Vec3::X, 1e-5);
        approx_vec3(skin_normal_cofactor(reflected_rows, Vec3::Y), Vec3::Y, 1e-5);

        let reflected_non_uniform = Mat4::from_scale(Vec3::new(-2.0, 1.0, 0.5));
        let rnu_rows = pack_skin_mat3x4(reflected_non_uniform);
        let rn = skin_normal_cofactor(rnu_rows, Vec3::new(1.0, 1.0, 0.0).normalize());
        let rt = reflected_non_uniform.transform_vector3(Vec3::new(-1.0, 1.0, 0.0));
        assert!((rn.length() - 1.0).abs() <= 1e-5);
        assert!(rn.dot(rt).abs() <= 1e-5);
        assert!(rn.x < 0.0 && rn.y > 0.0);

        let zero_rows = [[0.0; 4]; 3];
        approx_vec3(skin_normal_cofactor(zero_rows, Vec3::X), Vec3::Y, 1e-6);
    }

    #[test]
    fn skin_normal_cofactor_tiny_uniform_scale_and_negative_det() {
        let s = 2.037e-4_f32;
        let rot = Quat::from_rotation_y(FRAC_PI_2);
        let tiny_pos = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, Vec3::ZERO);
        let pos_rows = pack_skin_mat3x4(tiny_pos);

        let n_x = skin_normal_cofactor(pos_rows, Vec3::X);
        approx_vec3(n_x, rot * Vec3::X, 1e-5);
        assert!((n_x.length() - 1.0).abs() <= 1e-5);

        let n_diag = Vec3::new(0.3, -0.5, 0.8).normalize();
        let skinned_diag = skin_normal_cofactor(pos_rows, n_diag);
        approx_vec3(skinned_diag, (rot * n_diag).normalize(), 1e-5);
        assert!((skinned_diag.length() - 1.0).abs() <= 1e-5);

        let tiny_neg = Mat4::from_scale(Vec3::new(-s, s, s));
        let neg_rows = pack_skin_mat3x4(tiny_neg);
        approx_vec3(skin_normal_cofactor(neg_rows, Vec3::X), -Vec3::X, 1e-5);
        approx_vec3(skin_normal_cofactor(neg_rows, Vec3::Z), Vec3::Z, 1e-5);

        let tiny_neg_all = Mat4::from_scale(Vec3::splat(-s));
        let neg_all_rows = pack_skin_mat3x4(tiny_neg_all);
        let skinned_neg = skin_normal_cofactor(neg_all_rows, n_diag);
        approx_vec3(skinned_neg, -n_diag, 1e-5);
        assert!((skinned_neg.length() - 1.0).abs() <= 1e-5);
    }
}
