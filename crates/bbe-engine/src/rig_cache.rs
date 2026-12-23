use std::collections::HashMap;
use bbe_core::Mat4;

#[derive(Clone, Debug, PartialEq)]
pub struct RigBoneInput {
    pub bone_index: u32,
    pub world_matrix: Mat4,
    pub inverse_bind_matrix: [f32; 16],
}

#[derive(Clone, Debug, Default)]
pub struct RigRuntimeCache {
    palettes: HashMap<u32, Vec<[f32; 4]>>,
    scratch_globals: Vec<Mat4>,
    scratch_ibms: Vec<Mat4>,
    scratch_palette: Vec<[f32; 4]>,
    version: u64,
}

impl RigRuntimeCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn palettes(&self) -> &HashMap<u32, Vec<[f32; 4]>> {
        &self.palettes
    }

    pub fn clone_palettes(&self) -> HashMap<u32, Vec<[f32; 4]>> {
        self.palettes.clone()
    }

    pub fn update_skeleton(
        &mut self,
        skeleton_id: u32,
        skeleton_inv_world: Mat4,
        bones: &[RigBoneInput],
    ) -> bool {
        if bones.is_empty() {
            if self.palettes.remove(&skeleton_id).is_some() {
                self.version = self.version.wrapping_add(1).max(1);
                return true;
            }
            return false;
        }

        let raw_max_idx = bones
            .iter()
            .map(|b| b.bone_index as usize)
            .max()
            .unwrap_or(0);
        let sparse_limit = bones.len().saturating_mul(4).max(1024).min(u16::MAX as usize);
        if raw_max_idx > sparse_limit {
            eprintln!(
                "rig_cache: rejecting malformed sparse bone index {} for {}-bone skeleton {}",
                raw_max_idx,
                bones.len(),
                skeleton_id
            );
            return false;
        }
        let max_idx = raw_max_idx;

        self.scratch_globals.clear();
        self.scratch_globals.resize(max_idx + 1, Mat4::IDENTITY);
        self.scratch_ibms.clear();
        self.scratch_ibms.resize(max_idx + 1, Mat4::IDENTITY);

        for b in bones {
            let idx = b.bone_index as usize;
            if idx <= max_idx {
                self.scratch_globals[idx] = skeleton_inv_world * b.world_matrix;
                self.scratch_ibms[idx] = Mat4::from_cols_array(&b.inverse_bind_matrix);
            }
        }

        bbe_anim::compute_skin_matrices_flat_vec4(
            &self.scratch_globals,
            &self.scratch_ibms,
            &mut self.scratch_palette,
        );

        if let Some(existing) = self.palettes.get(&skeleton_id)
            && palette_approx_eq(existing, &self.scratch_palette)
        {
            return false;
        }

        if let Some(existing) = self.palettes.get_mut(&skeleton_id) {
            existing.clear();
            existing.extend_from_slice(&self.scratch_palette);
        } else {
            self.palettes
                .insert(skeleton_id, self.scratch_palette.clone());
        }
        self.version = self.version.wrapping_add(1).max(1);
        true
    }

    pub fn retain_skeletons(&mut self, active_ids: &[u32]) -> bool {
        let before = self.palettes.len();
        self.palettes.retain(|id, _| active_ids.contains(id));
        if self.palettes.len() < before {
            self.version = self.version.wrapping_add(1).max(1);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.scratch_globals.clear();
        self.scratch_ibms.clear();
        self.scratch_palette.clear();
        if !self.palettes.is_empty() {
            self.palettes.clear();
            self.version = self.version.wrapping_add(1).max(1);
        }
    }
}

fn palette_approx_eq(a: &[[f32; 4]], b: &[[f32; 4]]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for (va, vb) in a.iter().zip(b.iter()) {
        for i in 0..4 {
            if !((va[i] - vb[i]).abs() <= 1e-6) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_core::Vec3;

    fn assert_identity_bone(palette: &[[f32; 4]], bone_index: usize) {
        let base = bone_index * 3;
        let expected = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for row in 0..3 {
            for col in 0..4 {
                assert!(
                    (palette[base + row][col] - expected[row][col]).abs() < 1e-5,
                    "bone {bone_index} row {row} col {col}: expected {}, got {}",
                    expected[row][col],
                    palette[base + row][col]
                );
            }
        }
    }

    #[test]
    fn bind_pose_produces_identity_palette() {
        let mut cache = RigRuntimeCache::new();
        assert_eq!(cache.version(), 0);

        let skel_world = Mat4::from_translation(Vec3::new(3.0, -2.0, 5.0));
        let skel_inv_world = skel_world.inverse();
        let bind_b0 = Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0));
        let bind_b1 = Mat4::from_translation(Vec3::new(0.0, 3.0, 0.0));

        let bones = vec![
            RigBoneInput {
                bone_index: 0,
                world_matrix: skel_world * bind_b0,
                inverse_bind_matrix: bind_b0.inverse().to_cols_array(),
            },
            RigBoneInput {
                bone_index: 1,
                world_matrix: skel_world * bind_b1,
                inverse_bind_matrix: bind_b1.inverse().to_cols_array(),
            },
        ];

        assert!(cache.update_skeleton(1, skel_inv_world, &bones));
        assert_eq!(cache.version(), 1);
        let pal = cache.palettes().get(&1).expect("skeleton palette");
        assert_eq!(pal.len(), 6);
        assert_identity_bone(pal, 0);
        assert_identity_bone(pal, 1);
    }

    #[test]
    fn dirty_detection_skips_unchanged_and_bumps_on_change() {
        let mut cache = RigRuntimeCache::new();
        let bone = RigBoneInput {
            bone_index: 0,
            world_matrix: Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)),
            inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
        };

        assert!(cache.update_skeleton(42, Mat4::IDENTITY, std::slice::from_ref(&bone)));
        let v1 = cache.version();
        assert_eq!(v1, 1);

        assert!(!cache.update_skeleton(42, Mat4::IDENTITY, std::slice::from_ref(&bone)));
        assert_eq!(cache.version(), v1);

        let tiny_delta = RigBoneInput {
            bone_index: 0,
            world_matrix: Mat4::from_translation(Vec3::new(1.0 + 1e-7, 2.0, 3.0)),
            inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
        };
        assert!(!cache.update_skeleton(42, Mat4::IDENTITY, &[tiny_delta]));
        assert_eq!(cache.version(), v1);

        let moved = RigBoneInput {
            bone_index: 0,
            world_matrix: Mat4::from_translation(Vec3::new(1.5, 2.0, 3.0)),
            inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
        };
        assert!(cache.update_skeleton(42, Mat4::IDENTITY, &[moved]));
        let v2 = cache.version();
        assert!(v2 > v1);

        assert!(cache.update_skeleton(42, Mat4::IDENTITY, &[]));
        let v3 = cache.version();
        assert!(v3 > v2);
        assert!(!cache.palettes().contains_key(&42));

        assert!(!cache.update_skeleton(42, Mat4::IDENTITY, &[]));
        assert_eq!(cache.version(), v3);
    }

    #[test]
    fn out_of_order_and_sparse_bone_indices() {
        let mut cache = RigRuntimeCache::new();
        let bones = vec![
            RigBoneInput {
                bone_index: 3,
                world_matrix: Mat4::from_translation(Vec3::new(0.0, 0.0, 7.0)),
                inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
            },
            RigBoneInput {
                bone_index: 0,
                world_matrix: Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0)),
                inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
            },
            RigBoneInput {
                bone_index: 2,
                world_matrix: Mat4::from_translation(Vec3::new(0.0, 5.0, 0.0)),
                inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
            },
        ];

        assert!(cache.update_skeleton(7, Mat4::IDENTITY, &bones));
        let pal = cache.palettes().get(&7).expect("palette");
        assert_eq!(pal.len(), 12);
        assert!((pal[0][3] - 2.0).abs() < 1e-5);
        assert_identity_bone(pal, 1);
        assert!((pal[6 + 1][3] - 5.0).abs() < 1e-5);
        assert!((pal[9 + 2][3] - 7.0).abs() < 1e-5);
    }

    #[test]
    fn retain_skeletons_prunes_inactive_and_clear_resets() {
        let mut cache = RigRuntimeCache::new();
        let bone = RigBoneInput {
            bone_index: 0,
            world_matrix: Mat4::IDENTITY,
            inverse_bind_matrix: Mat4::IDENTITY.to_cols_array(),
        };
        assert!(cache.update_skeleton(10, Mat4::IDENTITY, std::slice::from_ref(&bone)));
        assert!(cache.update_skeleton(20, Mat4::IDENTITY, std::slice::from_ref(&bone)));
        assert!(cache.update_skeleton(30, Mat4::IDENTITY, std::slice::from_ref(&bone)));

        let v_before = cache.version();
        assert!(!cache.retain_skeletons(&[10, 20, 30]));
        assert_eq!(cache.version(), v_before);

        assert!(cache.retain_skeletons(&[10, 30]));
        assert!(cache.version() > v_before);
        let cloned = cache.clone_palettes();
        assert_eq!(cloned.len(), 2);
        assert!(cloned.contains_key(&10));
        assert!(!cloned.contains_key(&20));
        assert!(cloned.contains_key(&30));

        let v_before_clear = cache.version();
        cache.clear();
        assert!(cache.palettes().is_empty());
        assert!(cache.version() > v_before_clear);
    }
}
