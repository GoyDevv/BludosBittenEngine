use crate::{PoseBuffer, Skeleton, compute_global_transforms, shortest_slerp};
use bbe_core::{Mat4, Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoBoneIkParams {
    pub root_joint: usize,
    pub mid_joint: usize,
    pub tip_joint: usize,
    pub target_pos: Vec3,
    pub pole_pos: Vec3,
    pub weight: f32,
}

fn rotation_from_to(from: Vec3, to: Vec3) -> Quat {
    let f = from.normalize_or_zero();
    let t = to.normalize_or_zero();
    if f.length_squared() < 1e-10 || t.length_squared() < 1e-10 {
        return Quat::IDENTITY;
    }
    let dot = f.dot(t).clamp(-1.0, 1.0);
    if dot > 0.99999 {
        return Quat::IDENTITY;
    }
    if dot < -0.99999 {
        let mut ortho = Vec3::X.cross(f);
        if ortho.length_squared() < 1e-6 {
            ortho = Vec3::Y.cross(f);
        }
        return Quat::from_axis_angle(ortho.normalize(), std::f32::consts::PI);
    }
    Quat::from_rotation_arc(f, t).normalize()
}

pub fn solve_two_bone_ik(skeleton: &Skeleton, pose: &mut PoseBuffer, params: TwoBoneIkParams) -> bool {
    let count = skeleton.joint_count();
    let weight = params.weight.clamp(0.0, 1.0);
    if weight <= 1e-5
        || params.root_joint >= count
        || params.mid_joint >= count
        || params.tip_joint >= count
        || params.root_joint == params.mid_joint
        || params.mid_joint == params.tip_joint
    {
        return false;
    }

    let mut globals = Vec::with_capacity(count);
    compute_global_transforms(skeleton, pose, &mut globals);

    let p_root = globals[params.root_joint].w_axis.truncate();
    let p_mid = globals[params.mid_joint].w_axis.truncate();
    let p_tip = globals[params.tip_joint].w_axis.truncate();

    let upper_vec = p_mid - p_root;
    let lower_vec = p_tip - p_mid;
    let len_upper = upper_vec.length();
    let len_lower = lower_vec.length();
    if len_upper < 1e-5 || len_lower < 1e-5 {
        return false;
    }

    let to_target = params.target_pos - p_root;
    let max_reach = (len_upper + len_lower) * 0.999;
    let min_reach = (len_upper - len_lower).abs().max(1e-4);
    let dist = to_target.length().clamp(min_reach, max_reach);
    let target_dir = if to_target.length_squared() > 1e-10 {
        to_target.normalize()
    } else {
        upper_vec.normalize()
    };

    let cos_root = ((len_upper * len_upper + dist * dist - len_lower * len_lower)
        / (2.0 * len_upper * dist))
        .clamp(-1.0, 1.0);
    let root_angle = cos_root.acos();

    let pole_vec = params.pole_pos - p_root;
    let mut bend_plane_dir = pole_vec - target_dir * pole_vec.dot(target_dir);
    if bend_plane_dir.length_squared() < 1e-8 {
        let cur_perp = upper_vec - target_dir * upper_vec.dot(target_dir);
        if cur_perp.length_squared() > 1e-8 {
            bend_plane_dir = cur_perp;
        } else {
            let fallback = if target_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
            bend_plane_dir = fallback - target_dir * fallback.dot(target_dir);
        }
    }
    let bend_dir = bend_plane_dir.normalize();

    let desired_mid = p_root + (target_dir * root_angle.cos() + bend_dir * root_angle.sin()) * len_upper;
    let desired_tip = p_root + target_dir * dist;

    let root_parent_rot = skeleton.parents[params.root_joint]
        .map(|p| globals[p].to_scale_rotation_translation().1.normalize())
        .unwrap_or(Quat::IDENTITY);
    let cur_root_world_rot = globals[params.root_joint]
        .to_scale_rotation_translation()
        .1
        .normalize();

    let delta_root_world = rotation_from_to(upper_vec, desired_mid - p_root);
    let target_root_world_rot = (delta_root_world * cur_root_world_rot).normalize();
    let target_root_local_rot = (root_parent_rot.inverse() * target_root_world_rot).normalize();
    pose.rotations[params.root_joint] =
        shortest_slerp(pose.rotations[params.root_joint], target_root_local_rot, weight);

    compute_global_transforms(skeleton, pose, &mut globals);
    let p_mid_after = globals[params.mid_joint].w_axis.truncate();
    let p_tip_after = globals[params.tip_joint].w_axis.truncate();
    let cur_lower = p_tip_after - p_mid_after;
    let desired_lower = desired_tip - p_mid_after;

    let mid_parent_rot = skeleton.parents[params.mid_joint]
        .map(|p| globals[p].to_scale_rotation_translation().1.normalize())
        .unwrap_or(Quat::IDENTITY);
    let cur_mid_world_rot = globals[params.mid_joint]
        .to_scale_rotation_translation()
        .1
        .normalize();
    let delta_mid_world = rotation_from_to(cur_lower, desired_lower);
    let target_mid_world_rot = (delta_mid_world * cur_mid_world_rot).normalize();
    let target_mid_local_rot = (mid_parent_rot.inverse() * target_mid_world_rot).normalize();
    pose.rotations[params.mid_joint] =
        shortest_slerp(pose.rotations[params.mid_joint], target_mid_local_rot, weight);

    true
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootIkChain {
    pub thigh_joint: usize,
    pub shin_joint: usize,
    pub foot_joint: usize,
    pub pole_offset: Vec3,
    pub foot_height_offset: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootGroundSample {
    pub hit: bool,
    pub ground_y: f32,
    pub ground_normal: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootIkConfig {
    pub pelvis_joint: usize,
    pub left_leg: FootIkChain,
    pub right_leg: FootIkChain,
    pub max_pelvis_drop: f32,
    pub max_foot_tilt_rad: f32,
    pub weight: f32,
}

pub fn solve_foot_grounding_ik(
    skeleton: &Skeleton,
    pose: &mut PoseBuffer,
    config: &FootIkConfig,
    left_sample: FootGroundSample,
    right_sample: FootGroundSample,
) -> bool {
    let count = skeleton.joint_count();
    let w = config.weight.clamp(0.0, 1.0);
    if w <= 1e-5 || config.pelvis_joint >= count {
        return false;
    }

    let mut globals = Vec::with_capacity(count);
    compute_global_transforms(skeleton, pose, &mut globals);

    let mut pelvis_shift = 0.0_f32;
    let mut active_hits = 0u32;
    for (chain, sample) in [
        (config.left_leg, left_sample),
        (config.right_leg, right_sample),
    ] {
        if sample.hit && chain.foot_joint < count {
            let foot_y = globals[chain.foot_joint].w_axis.y;
            let desired_y = sample.ground_y + chain.foot_height_offset;
            let diff = desired_y - foot_y;
            if active_hits == 0 || diff < pelvis_shift {
                pelvis_shift = diff;
            }
            active_hits += 1;
        }
    }
    if active_hits == 0 {
        return false;
    }

    let clamped_pelvis = pelvis_shift.clamp(-config.max_pelvis_drop.abs(), config.max_pelvis_drop.abs() * 0.5);
    pose.translations[config.pelvis_joint].y += clamped_pelvis * w;

    compute_global_transforms(skeleton, pose, &mut globals);
    let mut solved_any = false;
    for (chain, sample) in [
        (config.left_leg, left_sample),
        (config.right_leg, right_sample),
    ] {
        if !sample.hit || chain.foot_joint >= count || chain.shin_joint >= count {
            continue;
        }
        let foot_pos = globals[chain.foot_joint].w_axis.truncate();
        let shin_pos = globals[chain.shin_joint].w_axis.truncate();
        let target_pos = Vec3::new(foot_pos.x, sample.ground_y + chain.foot_height_offset, foot_pos.z);
        let pole_pos = shin_pos + chain.pole_offset;
        if solve_two_bone_ik(
            skeleton,
            pose,
            TwoBoneIkParams {
                root_joint: chain.thigh_joint,
                mid_joint: chain.shin_joint,
                tip_joint: chain.foot_joint,
                target_pos,
                pole_pos,
                weight: w,
            },
        ) {
            solved_any = true;
            let normal = sample.ground_normal.normalize_or_zero();
            if normal.length_squared() > 0.5 {
                let raw_tilt = rotation_from_to(Vec3::Y, normal);
                let (axis, angle) = raw_tilt.to_axis_angle();
                let clamped_angle = angle.min(config.max_foot_tilt_rad.clamp(0.0, 1.2));
                let tilt_rot = if clamped_angle > 1e-5 {
                    Quat::from_axis_angle(axis, clamped_angle)
                } else {
                    Quat::IDENTITY
                };
                compute_global_transforms(skeleton, pose, &mut globals);
                let foot_parent_rot = skeleton.parents[chain.foot_joint]
                    .map(|p| globals[p].to_scale_rotation_translation().1.normalize())
                    .unwrap_or(Quat::IDENTITY);
                let cur_foot_world = globals[chain.foot_joint]
                    .to_scale_rotation_translation()
                    .1
                    .normalize();
                let target_normal = (tilt_rot * Vec3::Y).normalize_or_zero();
                let cur_up = (cur_foot_world * Vec3::Y).normalize_or_zero();
                let align_rot = if target_normal.length_squared() > 0.5 && cur_up.length_squared() > 0.5 {
                    rotation_from_to(cur_up, target_normal)
                } else {
                    Quat::IDENTITY
                };
                let desired_foot_world = (align_rot * cur_foot_world).normalize();
                let desired_foot_local = (foot_parent_rot.inverse() * desired_foot_world).normalize();
                pose.rotations[chain.foot_joint] =
                    shortest_slerp(pose.rotations[chain.foot_joint], desired_foot_local, w);
            }
        }
    }
    solved_any
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookAtIkParams {
    pub joint: usize,
    pub target_pos: Vec3,
    pub forward_axis: Vec3,
    pub max_angle_rad: f32,
    pub weight: f32,
}

pub fn solve_look_at_ik(skeleton: &Skeleton, pose: &mut PoseBuffer, params: LookAtIkParams) -> bool {
    let count = skeleton.joint_count();
    let weight = params.weight.clamp(0.0, 1.0);
    if weight <= 1e-5 || params.joint >= count {
        return false;
    }

    let mut globals = Vec::with_capacity(count);
    compute_global_transforms(skeleton, pose, &mut globals);

    let joint_pos = globals[params.joint].w_axis.truncate();
    let to_target = params.target_pos - joint_pos;
    if to_target.length_squared() < 1e-8 {
        return false;
    }

    let cur_world_rot = globals[params.joint]
        .to_scale_rotation_translation()
        .1
        .normalize();
    let local_fwd = params.forward_axis.normalize_or_zero();
    let fwd_axis = if local_fwd.length_squared() > 0.5 {
        local_fwd
    } else {
        Vec3::Z
    };
    let cur_world_fwd = (cur_world_rot * fwd_axis).normalize();
    let desired_world_fwd = to_target.normalize();

    let delta = rotation_from_to(cur_world_fwd, desired_world_fwd);
    let (axis, angle) = delta.to_axis_angle();
    let clamped_angle = angle.min(params.max_angle_rad.clamp(0.0, std::f32::consts::PI));
    let limited_delta = if clamped_angle > 1e-5 {
        Quat::from_axis_angle(axis, clamped_angle)
    } else {
        Quat::IDENTITY
    };

    let parent_rot = skeleton.parents[params.joint]
        .map(|p| globals[p].to_scale_rotation_translation().1.normalize())
        .unwrap_or(Quat::IDENTITY);
    let desired_world_rot = (limited_delta * cur_world_rot).normalize();
    let desired_local_rot = (parent_rot.inverse() * desired_world_rot).normalize();
    pose.rotations[params.joint] =
        shortest_slerp(pose.rotations[params.joint], desired_local_rot, weight);
    true
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonRetargetMap {
    pub pairs: Vec<(usize, usize)>,
    pub root_pair: Option<(usize, usize)>,
    pub root_scale_ratio: f32,
    pub src_rest_world: Vec<Quat>,
    pub dst_rest_world: Vec<Quat>,
}

fn canonical_bone_key(name: &str) -> String {
    let stripped = name
        .rsplit_once(':')
        .map(|(_, tail)| tail)
        .unwrap_or(name);
    let lower_raw = stripped.to_ascii_lowercase();
    let trimmed = ["def", "org", "jnt", "bone"]
        .iter()
        .find_map(|pfx| {
            lower_raw
                .strip_prefix(pfx)
                .and_then(|rest| rest.strip_prefix(['_', '-', '.', ' ']))
        })
        .unwrap_or(&lower_raw);
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        }
    }
    for prefix in ["mixamorig", "bip01", "bip001"] {
        if let Some(rest) = out.strip_prefix(prefix)
            && !rest.is_empty()
        {
            return rest.to_string();
        }
    }
    out
}

impl SkeletonRetargetMap {
    pub fn auto_match(src: &Skeleton, dst: &Skeleton) -> Self {
        let src_keys: Vec<String> = src.names.iter().map(|n| canonical_bone_key(n)).collect();
        let dst_keys: Vec<String> = dst.names.iter().map(|n| canonical_bone_key(n)).collect();

        let mut pairs = Vec::new();
        for (dst_idx, dk) in dst_keys.iter().enumerate() {
            if dk.is_empty() {
                continue;
            }
            if let Some(src_idx) = src_keys.iter().position(|sk| sk == dk) {
                pairs.push((src_idx, dst_idx));
            }
        }

        let root_pair = pairs
            .iter()
            .copied()
            .find(|&(si, di)| src.parents[si].is_none() && dst.parents[di].is_none())
            .or_else(|| pairs.first().copied());

        let root_scale_ratio = if let Some((si, di)) = root_pair {
            let src_h = src.bind_translations[si].y.abs();
            let dst_h = dst.bind_translations[di].y.abs();
            if src_h > 1e-4 && dst_h > 1e-4 {
                (dst_h / src_h).clamp(0.1, 10.0)
            } else {
                1.0
            }
        } else {
            1.0
        };

        let src_rest_world = compute_world_rest_rotations(src);
        let dst_rest_world = compute_world_rest_rotations(dst);
        Self {
            pairs,
            root_pair,
            root_scale_ratio,
            src_rest_world,
            dst_rest_world,
        }
    }
}

fn compute_world_rest_rotations(skeleton: &Skeleton) -> Vec<Quat> {
    let n = skeleton.joint_count();
    let mut world = vec![Quat::IDENTITY; n];
    for i in 0..n {
        let local = {
            let q = skeleton.bind_rotations[i];
            if q.length_squared().is_finite() && q.length_squared() > 1e-12 {
                q.normalize()
            } else {
                Quat::IDENTITY
            }
        };
        world[i] = match skeleton.parents[i] {
            Some(p) if p < i => (world[p] * local).normalize(),
            _ => local,
        };
    }
    world
}

/// Conjugates source rest-relative rotation delta through world rest-pose frames.
pub fn retarget_pose_into(
    src_skeleton: &Skeleton,
    dst_skeleton: &Skeleton,
    map: &SkeletonRetargetMap,
    src_pose: &PoseBuffer,
    dst_pose: &mut PoseBuffer,
) {
    dst_pose.reset_to_bind(dst_skeleton);
    let src_rest_fallback;
    let src_rest_world: &[Quat] = if map.src_rest_world.len() == src_skeleton.joint_count() {
        &map.src_rest_world
    } else {
        src_rest_fallback = compute_world_rest_rotations(src_skeleton);
        &src_rest_fallback
    };
    let dst_rest_fallback;
    let dst_rest_world: &[Quat] = if map.dst_rest_world.len() == dst_skeleton.joint_count() {
        &map.dst_rest_world
    } else {
        dst_rest_fallback = compute_world_rest_rotations(dst_skeleton);
        &dst_rest_fallback
    };
    for &(src_idx, dst_idx) in &map.pairs {
        if src_idx >= src_skeleton.joint_count() || dst_idx >= dst_skeleton.joint_count() {
            continue;
        }
        let q_src_rest = {
            let q = src_skeleton.bind_rotations[src_idx];
            if q.length_squared().is_finite() && q.length_squared() > 1e-12 {
                q.normalize()
            } else {
                Quat::IDENTITY
            }
        };
        let q_src_anim = {
            let q = src_pose.rotations[src_idx];
            if q.length_squared().is_finite() && q.length_squared() > 1e-12 {
                q.normalize()
            } else {
                q_src_rest
            }
        };
        let src_parent_w = src_skeleton.parents[src_idx]
            .and_then(|p| src_rest_world.get(p).copied())
            .unwrap_or(Quat::IDENTITY);
        let dst_parent_w = dst_skeleton.parents[dst_idx]
            .and_then(|p| dst_rest_world.get(p).copied())
            .unwrap_or(Quat::IDENTITY);
        let q_world_delta =
            (src_parent_w * (q_src_anim * q_src_rest.inverse()) * src_parent_w.inverse())
                .normalize();
        let q_dst_local =
            (dst_parent_w.inverse() * q_world_delta * dst_rest_world[dst_idx]).normalize();
        dst_pose.rotations[dst_idx] = q_dst_local;
    }

    if let Some((src_root, dst_root)) = map.root_pair
        && src_root < src_skeleton.joint_count()
        && dst_root < dst_skeleton.joint_count()
    {
        let src_delta = src_pose.translations[src_root] - src_skeleton.bind_translations[src_root];
        dst_pose.translations[dst_root] =
            dst_skeleton.bind_translations[dst_root] + src_delta * map.root_scale_ratio;
    }
}

pub fn retarget_pose(
    src_skeleton: &Skeleton,
    dst_skeleton: &Skeleton,
    map: &SkeletonRetargetMap,
    src_pose: &PoseBuffer,
) -> PoseBuffer {
    let mut out = dst_skeleton.bind_pose();
    retarget_pose_into(src_skeleton, dst_skeleton, map, src_pose, &mut out);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct MorphTarget {
    pub name: String,
    pub vertex_indices: Vec<u32>,
    pub position_deltas: Vec<Vec3>,
    pub normal_deltas: Vec<Vec3>,
}

#[derive(Debug, Clone, Default)]
pub struct MorphTargetSet {
    pub targets: Vec<MorphTarget>,
    pub weights: Vec<f32>,
}

impl MorphTargetSet {
    pub fn new(targets: Vec<MorphTarget>) -> Self {
        let len = targets.len();
        Self {
            targets,
            weights: vec![0.0; len],
        }
    }

    pub fn set_weight(&mut self, index: usize, weight: f32) {
        if let Some(slot) = self.weights.get_mut(index) {
            *slot = weight.clamp(0.0, 1.0);
        }
    }

    pub fn set_weight_by_name(&mut self, name: &str, weight: f32) -> bool {
        if let Some(idx) = self.targets.iter().position(|t| t.name == name) {
            self.set_weight(idx, weight);
            true
        } else {
            false
        }
    }

    pub fn evaluate_into(
        &self,
        base_positions: &[Vec3],
        base_normals: &[Vec3],
        out_positions: &mut Vec<Vec3>,
        out_normals: &mut Vec<Vec3>,
    ) {
        out_positions.clear();
        out_positions.extend_from_slice(base_positions);
        out_normals.clear();
        out_normals.extend_from_slice(base_normals);

        let mut normals_touched = false;
        for (target, &weight) in self.targets.iter().zip(self.weights.iter()) {
            let w = weight.clamp(0.0, 1.0);
            if w <= 1e-5 {
                continue;
            }
            for (k, &vidx) in target.vertex_indices.iter().enumerate() {
                let idx = vidx as usize;
                if idx < out_positions.len()
                    && let Some(&dp) = target.position_deltas.get(k)
                {
                    out_positions[idx] += dp * w;
                }
                if idx < out_normals.len()
                    && let Some(&dn) = target.normal_deltas.get(k)
                {
                    out_normals[idx] += dn * w;
                    normals_touched = true;
                }
            }
        }

        if normals_touched {
            for n in out_normals.iter_mut() {
                if n.length_squared() > 1e-10 {
                    *n = n.normalize();
                }
            }
        }
    }
}

pub fn solve_two_bone_ik_world_chain(
    root_world: Mat4,
    mid_world: Mat4,
    tip_world: Mat4,
    root_parent_world: Mat4,
    target_world: Vec3,
    pole_world: Vec3,
) -> Option<(Quat, Quat)> {
    let p_root = root_world.w_axis.truncate();
    let p_mid = mid_world.w_axis.truncate();
    let p_tip = tip_world.w_axis.truncate();
    let upper_vec = p_mid - p_root;
    let lower_vec = p_tip - p_mid;
    let len_upper = upper_vec.length();
    let len_lower = lower_vec.length();
    if len_upper < 1e-5 || len_lower < 1e-5 {
        return None;
    }

    let to_target = target_world - p_root;
    let max_reach = (len_upper + len_lower) * 0.999;
    let min_reach = (len_upper - len_lower).abs().max(1e-4);
    let dist = to_target.length().clamp(min_reach, max_reach);
    let target_dir = if to_target.length_squared() > 1e-10 {
        to_target.normalize()
    } else {
        upper_vec.normalize()
    };

    let cos_root = ((len_upper * len_upper + dist * dist - len_lower * len_lower)
        / (2.0 * len_upper * dist))
        .clamp(-1.0, 1.0);
    let root_angle = cos_root.acos();

    let pole_vec = pole_world - p_root;
    let mut bend_plane = pole_vec - target_dir * pole_vec.dot(target_dir);
    if bend_plane.length_squared() < 1e-8 {
        let cur_perp = upper_vec - target_dir * upper_vec.dot(target_dir);
        bend_plane = if cur_perp.length_squared() > 1e-8 {
            cur_perp
        } else {
            let fallback = if target_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
            fallback - target_dir * fallback.dot(target_dir)
        };
    }
    let bend_dir = bend_plane.normalize();

    let desired_mid = p_root + (target_dir * root_angle.cos() + bend_dir * root_angle.sin()) * len_upper;
    let desired_tip = p_root + target_dir * dist;

    let root_parent_rot = root_parent_world.to_scale_rotation_translation().1.normalize();
    let cur_root_world_rot = root_world.to_scale_rotation_translation().1.normalize();
    let delta_root = rotation_from_to(upper_vec, desired_mid - p_root);
    let new_root_world_rot = (delta_root * cur_root_world_rot).normalize();
    let new_root_local_rot = (root_parent_rot.inverse() * new_root_world_rot).normalize();

    let cur_mid_world_rot = mid_world.to_scale_rotation_translation().1.normalize();
    let rotated_mid_world_rot = (delta_root * cur_mid_world_rot).normalize();
    let rotated_lower = delta_root * lower_vec;
    let delta_mid = rotation_from_to(rotated_lower, desired_tip - desired_mid);
    let new_mid_world_rot = (delta_mid * rotated_mid_world_rot).normalize();
    let new_mid_local_rot = (new_root_world_rot.inverse() * new_mid_world_rot).normalize();

    Some((new_root_local_rot, new_mid_local_rot))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_arm_skeleton() -> Skeleton {
        Skeleton::from_bind_trs(
            vec!["Shoulder".into(), "Elbow".into(), "Hand".into()],
            vec![None, Some(0), Some(1)],
            vec![
                Vec3::ZERO,
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
            ],
            vec![Quat::IDENTITY; 3],
            vec![Vec3::ONE; 3],
        )
        .unwrap()
    }

    #[test]
    fn two_bone_ik_reaches_target_within_tolerance() {
        let skel = make_arm_skeleton();
        let mut pose = skel.bind_pose();
        let target = Vec3::new(0.8, -0.9, 0.6);
        let pole = Vec3::new(0.0, -0.5, 2.0);
        assert!(solve_two_bone_ik(
            &skel,
            &mut pose,
            TwoBoneIkParams {
                root_joint: 0,
                mid_joint: 1,
                tip_joint: 2,
                target_pos: target,
                pole_pos: pole,
                weight: 1.0,
            },
        ));
        let mut globals = Vec::new();
        compute_global_transforms(&skel, &pose, &mut globals);
        let tip = globals[2].w_axis.truncate();
        assert!((tip - target).length() < 1e-3, "tip={tip:?} target={target:?}");
    }

    #[test]
    fn foot_grounding_ik_plants_feet_on_sloped_ground() {
        let skel = Skeleton::from_bind_trs(
            vec![
                "Pelvis".into(),
                "LThigh".into(),
                "LShin".into(),
                "LFoot".into(),
                "RThigh".into(),
                "RShin".into(),
                "RFoot".into(),
            ],
            vec![None, Some(0), Some(1), Some(2), Some(0), Some(4), Some(5)],
            vec![
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(-0.15, 0.0, 0.0),
                Vec3::new(0.0, -0.5, 0.0),
                Vec3::new(0.0, -0.5, 0.0),
                Vec3::new(0.15, 0.0, 0.0),
                Vec3::new(0.0, -0.5, 0.0),
                Vec3::new(0.0, -0.5, 0.0),
            ],
            vec![Quat::IDENTITY; 7],
            vec![Vec3::ONE; 7],
        )
        .unwrap();

        let mut pose = skel.bind_pose();
        let cfg = FootIkConfig {
            pelvis_joint: 0,
            left_leg: FootIkChain {
                thigh_joint: 1,
                shin_joint: 2,
                foot_joint: 3,
                pole_offset: Vec3::new(0.0, 0.0, 0.5),
                foot_height_offset: 0.05,
            },
            right_leg: FootIkChain {
                thigh_joint: 4,
                shin_joint: 5,
                foot_joint: 6,
                pole_offset: Vec3::new(0.0, 0.0, 0.5),
                foot_height_offset: 0.05,
            },
            max_pelvis_drop: 0.4,
            max_foot_tilt_rad: 0.6,
            weight: 1.0,
        };

        assert!(solve_foot_grounding_ik(
            &skel,
            &mut pose,
            &cfg,
            FootGroundSample {
                hit: true,
                ground_y: 0.2,
                ground_normal: Vec3::new(0.2, 0.98, 0.0).normalize(),
            },
            FootGroundSample {
                hit: true,
                ground_y: -0.1,
                ground_normal: Vec3::Y,
            },
        ));

        let mut globals = Vec::new();
        compute_global_transforms(&skel, &pose, &mut globals);
        let l_foot_y = globals[3].w_axis.y;
        let r_foot_y = globals[6].w_axis.y;
        assert!((l_foot_y - 0.25).abs() < 0.02, "l_foot_y={l_foot_y}");
        assert!((r_foot_y - (-0.05)).abs() < 0.02, "r_foot_y={r_foot_y}");
    }

    #[test]
    fn look_at_ik_rotates_head_toward_target_with_clamp() {
        let skel = Skeleton::from_bind_trs(
            vec!["Spine".into(), "Head".into()],
            vec![None, Some(0)],
            vec![Vec3::ZERO, Vec3::new(0.0, 1.5, 0.0)],
            vec![Quat::IDENTITY; 2],
            vec![Vec3::ONE; 2],
        )
        .unwrap();

        let mut pose = skel.bind_pose();
        assert!(solve_look_at_ik(
            &skel,
            &mut pose,
            LookAtIkParams {
                joint: 1,
                target_pos: Vec3::new(2.0, 1.5, 2.0),
                forward_axis: Vec3::Z,
                max_angle_rad: 1.0,
                weight: 1.0,
            },
        ));
        let fwd = (pose.rotations[1] * Vec3::Z).normalize();
        assert!((fwd - Vec3::new(1.0, 0.0, 1.0).normalize()).length() < 1e-3);
    }

    #[test]
    fn retarget_map_matches_prefixed_bones_and_transfers_delta() {
        let src = Skeleton::from_bind_trs(
            vec!["mixamorig:Hips".into(), "mixamorig:Spine".into()],
            vec![None, Some(0)],
            vec![Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.4, 0.0)],
            vec![Quat::IDENTITY, Quat::IDENTITY],
            vec![Vec3::ONE; 2],
        )
        .unwrap();
        let dst = Skeleton::from_bind_trs(
            vec!["Hips".into(), "Spine".into()],
            vec![None, Some(0)],
            vec![Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 0.8, 0.0)],
            vec![Quat::IDENTITY, Quat::from_rotation_x(0.2)],
            vec![Vec3::ONE; 2],
        )
        .unwrap();

        let map = SkeletonRetargetMap::auto_match(&src, &dst);
        assert_eq!(map.pairs.len(), 2);
        assert!((map.root_scale_ratio - 2.0).abs() < 1e-4);

        let mut src_pose = src.bind_pose();
        src_pose.translations[0] = Vec3::new(0.0, 1.25, 0.5);
        src_pose.rotations[1] = Quat::from_rotation_y(0.5);

        let dst_pose = retarget_pose(&src, &dst, &map, &src_pose);
        assert!((dst_pose.translations[0].y - 2.5).abs() < 1e-4);
        assert!((dst_pose.translations[0].z - 1.0).abs() < 1e-4);
        let expected_rot = (Quat::from_rotation_y(0.5) * Quat::from_rotation_x(0.2)).normalize();
        assert!(dst_pose.rotations[1].dot(expected_rot).abs() > 0.9999);
    }

    #[test]
    fn morph_target_set_applies_weighted_position_and_normal_deltas() {
        let base_pos = vec![Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0)];
        let base_nrm = vec![Vec3::Y, Vec3::Y];
        let mut set = MorphTargetSet::new(vec![MorphTarget {
            name: "Smile".into(),
            vertex_indices: vec![1],
            position_deltas: vec![Vec3::new(0.0, 0.4, 0.2)],
            normal_deltas: vec![Vec3::new(0.0, 0.0, 1.0)],
        }]);
        assert!(set.set_weight_by_name("Smile", 0.5));

        let mut out_p = Vec::new();
        let mut out_n = Vec::new();
        set.evaluate_into(&base_pos, &base_nrm, &mut out_p, &mut out_n);
        assert!((out_p[1] - Vec3::new(1.0, 0.2, 0.1)).length() < 1e-5);
        assert!((out_n[1].length() - 1.0).abs() < 1e-5);
        assert!(out_n[1].z > 0.3);
    }

    #[test]
    fn wave2_canonical_bone_key_does_not_mangle_default() {
        assert_eq!(canonical_bone_key("default"), "default");
        assert_eq!(canonical_bone_key("DEF_Spine"), "spine");
        assert_eq!(canonical_bone_key("mixamorig:Hips"), "hips");
    }
}
