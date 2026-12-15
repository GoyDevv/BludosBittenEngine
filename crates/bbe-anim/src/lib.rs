#![deny(warnings)]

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
        if len == 1 || time <= self.times[0] {
            return Some(self.values[0].normalize_value());
        }
        let last = len - 1;
        if time >= self.times[last] {
            return Some(self.values[last].normalize_value());
        }

        let upper = self.times.partition_point(|&t| t <= time);
        let lower = upper - 1;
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
        if self.duration <= 0.0 {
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

fn shortest_slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let a_norm = a.normalize();
    let mut b_norm = b.normalize();
    if a_norm.dot(b_norm) < 0.0 {
        b_norm = -b_norm;
    }
    a_norm.slerp(b_norm, t)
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
}
