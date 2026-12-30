use crate::lod::select_lod_level_sq;
use crate::mesh::{LiveSceneObject, MaterialCullMode, PrimitiveShape};
use bbe_core::spatial::{Frustum, Sphere};
use bbe_core::Vec3;
use std::collections::HashMap;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum PassBucket {
    Opaque,
    Transparent,
}

#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct InstanceBatchKey {
    pub pass: PassBucket,
    pub shape_debug: String,
    pub mesh_path: Option<String>,
    pub cull_mode: u8,
    pub lod_level: u8,
}

#[derive(Copy, Clone, Eq, PartialEq, Hash)]
struct BorrowedBatchKey<'a> {
    pass: PassBucket,
    shape: PrimitiveShape,
    mesh_path: Option<&'a str>,
    cull_mode: u8,
    lod_level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatchInstance {
    pub object_id: u64,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub distance_sq: f32,
}

#[derive(Clone, Debug)]
pub struct DrawBatch {
    pub key: InstanceBatchKey,
    pub instances: Vec<BatchInstance>,
    pub sort_distance_sq: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CullAndBatchStats {
    pub total_objects: usize,
    pub frustum_culled: usize,
    pub distance_culled: usize,
    pub visible_objects: usize,
    pub draw_calls: usize,
}

impl CullAndBatchStats {
    pub fn draw_call_reduction_pct(&self) -> f32 {
        if self.visible_objects == 0 {
            return 0.0;
        }
        let saved = self.visible_objects.saturating_sub(self.draw_calls);
        (saved as f32 / self.visible_objects as f32) * 100.0
    }
}

#[inline]
fn cull_mode_tag(mode: MaterialCullMode) -> u8 {
    match mode {
        MaterialCullMode::Back => 0,
        MaterialCullMode::Front => 1,
        MaterialCullMode::Disabled => 2,
    }
}

#[inline]
fn shape_static_name(shape: PrimitiveShape) -> &'static str {
    match shape {
        PrimitiveShape::Cube => "Cube",
        PrimitiveShape::Sphere => "Sphere",
        PrimitiveShape::Plane => "Plane",
        PrimitiveShape::Cylinder => "Cylinder",
        PrimitiveShape::Capsule => "Capsule",
    }
}

/// Estimates a conservative bounding sphere for a `LiveSceneObject`.
#[inline]
pub fn object_bounding_sphere(obj: &LiveSceneObject) -> Sphere {
    let max_scale = obj.scale[0]
        .abs()
        .max(obj.scale[1].abs())
        .max(obj.scale[2].abs())
        .max(0.05);
    let radius = max_scale * 0.87 + obj.extra_cull_margin.max(0.0);
    Sphere {
        center: Vec3::from_array(obj.position),
        radius,
    }
}

/// Frustum-culls, distance-culls (respecting per-object visibility ranges), selects LOD,
/// groups identical mesh+material draws into GPU instancing batches, and sorts opaque
/// batches front-to-back (for mobile early-Z) and transparent batches back-to-front.
pub fn build_culled_instance_batches(
    objects: &[LiveSceneObject],
    frustum: &Frustum,
    camera_pos: Vec3,
    max_draw_distance: f32,
    global_lod_bias: f32,
) -> (Vec<DrawBatch>, CullAndBatchStats) {
    let mut stats = CullAndBatchStats {
        total_objects: objects.len(),
        ..Default::default()
    };
    let max_dist = max_draw_distance.max(1.0);
    let safe_global_lod_bias = global_lod_bias.max(0.1);
    let mut grouped: HashMap<BorrowedBatchKey<'_>, Vec<BatchInstance>> =
        HashMap::with_capacity(objects.len().min(64));

    for obj in objects {
        if obj.is_fully_transparent() {
            continue;
        }
        let sphere = object_bounding_sphere(obj);
        let dist_sq = camera_pos.distance_squared(sphere.center);

        let obj_max_dist = if obj.visibility_range_end > 0.0 {
            obj.visibility_range_end.min(max_dist)
        } else {
            max_dist
        };
        let far_bound = obj_max_dist + sphere.radius;
        let too_far = dist_sq > far_bound * far_bound;
        let too_near = if obj.visibility_range_begin > sphere.radius {
            let near_bound = obj.visibility_range_begin - sphere.radius;
            dist_sq < near_bound * near_bound
        } else {
            false
        };
        if too_far || too_near {
            stats.distance_culled += 1;
            continue;
        }
        if !frustum.intersects_sphere(sphere) {
            stats.frustum_culled += 1;
            continue;
        }

        stats.visible_objects += 1;
        let lod_level = select_lod_level_sq(
            dist_sq,
            sphere.radius,
            obj.lod_bias * safe_global_lod_bias,
            0,
            true,
            true,
        );
        let pass = if obj.effective_opacity() < 0.999 || obj.effective_alpha_mode() == 2 {
            PassBucket::Transparent
        } else {
            PassBucket::Opaque
        };
        let key = BorrowedBatchKey {
            pass,
            shape: obj.shape,
            mesh_path: obj.mesh_path.as_deref(),
            cull_mode: cull_mode_tag(obj.effective_cull_mode()),
            lod_level,
        };
        grouped.entry(key).or_default().push(BatchInstance {
            object_id: obj.id,
            position: obj.position,
            rotation_deg: obj.rotation_deg,
            scale: obj.scale,
            distance_sq: dist_sq,
        });
    }

    let mut batches: Vec<DrawBatch> = Vec::with_capacity(grouped.len());
    for (bkey, instances) in grouped {
        let sort_distance_sq = match bkey.pass {
            PassBucket::Opaque => instances
                .iter()
                .map(|i| i.distance_sq)
                .fold(f32::INFINITY, f32::min),
            PassBucket::Transparent => instances
                .iter()
                .map(|i| i.distance_sq)
                .fold(0.0f32, f32::max),
        };
        batches.push(DrawBatch {
            key: InstanceBatchKey {
                pass: bkey.pass,
                shape_debug: shape_static_name(bkey.shape).to_string(),
                mesh_path: bkey.mesh_path.map(str::to_string),
                cull_mode: bkey.cull_mode,
                lod_level: bkey.lod_level,
            },
            instances,
            sort_distance_sq,
        });
    }

    // Opaque first (front-to-back for early-Z tile rejection), transparent last (back-to-front).
    batches.sort_by(|a, b| match (a.key.pass, b.key.pass) {
        (PassBucket::Opaque, PassBucket::Transparent) => std::cmp::Ordering::Less,
        (PassBucket::Transparent, PassBucket::Opaque) => std::cmp::Ordering::Greater,
        (PassBucket::Opaque, PassBucket::Opaque) => a.sort_distance_sq.total_cmp(&b.sort_distance_sq),
        (PassBucket::Transparent, PassBucket::Transparent) => {
            b.sort_distance_sq.total_cmp(&a.sort_distance_sq)
        }
    });

    stats.draw_calls = batches.len();
    (batches, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_core::Mat4;

    #[test]
    fn frustum_culling_and_instancing_batch_identical_meshes_front_to_back() {
        let proj = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let frustum = Frustum::from_view_proj(proj * view);

        let mut objects = Vec::new();
        // 10 identical cubes in front of the camera -> collapse into 1-2 LOD instanced batches.
        for i in 0..10 {
            let mut obj = LiveSceneObject::default();
            obj.id = i + 1;
            obj.position = [0.0, 0.0, -5.0 - (i as f32) * 0.5];
            objects.push(obj);
        }
        // 3 cubes behind the camera -> must be frustum-culled.
        for i in 0..3 {
            let mut behind = LiveSceneObject::default();
            behind.id = 100 + i;
            behind.position = [0.0, 0.0, 8.0 + i as f32];
            objects.push(behind);
        }
        // 1 transparent glass cube in front -> sorted after opaque pass.
        let mut glass = LiveSceneObject::default();
        glass.id = 200;
        glass.position = [0.0, 0.0, -4.0];
        glass.opacity = 0.4;
        objects.push(glass);

        let (batches, stats) =
            build_culled_instance_batches(&objects, &frustum, Vec3::ZERO, 80.0, 1.0);
        assert_eq!(stats.total_objects, 14);
        assert_eq!(stats.frustum_culled, 3);
        assert_eq!(stats.visible_objects, 11);
        assert!(
            stats.draw_calls <= 3,
            "expected instanced batching, got {}",
            stats.draw_calls
        );
        assert!(stats.draw_call_reduction_pct() > 60.0);
        assert_eq!(batches.last().unwrap().key.pass, PassBucket::Transparent);
    }
}
