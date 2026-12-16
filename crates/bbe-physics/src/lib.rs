#![deny(warnings)]

use bbe_core::{Quat, Vec3};
use rapier3d::math::{Pose, Rotation, Vector};
use rapier3d::pipeline::PhysicsWorld as RapierWorld;
use rapier3d::prelude::{
    ActiveCollisionTypes, ActiveEvents, ChannelEventCollector, ColliderBuilder, ColliderHandle,
    CollisionEvent, CollisionEventFlags, Group, InteractionGroups, InteractionTestMode,
    QueryFilter, Ray, RigidBodyBuilder, RigidBodyHandle,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BodyHandle(RigidBodyHandle);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColliderId(ColliderHandle);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyType {
    Dynamic,
    Fixed,
    KinematicPositionBased,
    KinematicVelocityBased,
}

#[derive(Debug, Clone, Copy)]
pub struct RigidBodyDesc {
    pub body_type: BodyType,
    pub position: Vec3,
    pub rotation: Quat,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub ccd_enabled: bool,
    pub lock_rotations: bool,
}

impl RigidBodyDesc {
    pub fn dynamic(position: Vec3) -> Self {
        Self {
            body_type: BodyType::Dynamic,
            position,
            rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
            ccd_enabled: false,
            lock_rotations: false,
        }
    }

    pub fn fixed(position: Vec3) -> Self {
        Self {
            body_type: BodyType::Fixed,
            position,
            rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 0.0,
            ccd_enabled: false,
            lock_rotations: false,
        }
    }

    pub fn kinematic_position(position: Vec3) -> Self {
        Self {
            body_type: BodyType::KinematicPositionBased,
            position,
            rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 0.0,
            ccd_enabled: false,
            lock_rotations: false,
        }
    }

    pub fn kinematic_velocity(position: Vec3) -> Self {
        Self {
            body_type: BodyType::KinematicVelocityBased,
            position,
            rotation: Quat::IDENTITY,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 0.0,
            ccd_enabled: false,
            lock_rotations: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ColliderShape {
    Box { half_extents: Vec3 },
    Sphere { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
    Cylinder { half_height: f32, radius: f32 },
    TriMesh {
        vertices: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
    },
    ConvexHull {
        points: Vec<[f32; 3]>,
    },
}

#[derive(Debug, Clone)]
pub struct ColliderDesc {
    pub shape: ColliderShape,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
    pub local_offset: Vec3,
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl ColliderDesc {
    pub fn new(shape: ColliderShape) -> Self {
        Self {
            shape,
            density: 1.0,
            friction: 0.5,
            restitution: 0.0,
            is_sensor: false,
            local_offset: Vec3::ZERO,
            collision_layer: 1,
            collision_mask: 0xFFFF_FFFF,
        }
    }

    pub fn cuboid(half_extents: Vec3) -> Self {
        Self::new(ColliderShape::Box { half_extents })
    }

    pub fn sphere(radius: f32) -> Self {
        Self::new(ColliderShape::Sphere { radius })
    }

    pub fn capsule_y(half_height: f32, radius: f32) -> Self {
        Self::new(ColliderShape::CapsuleY {
            half_height,
            radius,
        })
    }

    pub fn cylinder(half_height: f32, radius: f32) -> Self {
        Self::new(ColliderShape::Cylinder {
            half_height,
            radius,
        })
    }

    pub fn trimesh(vertices: Vec<[f32; 3]>, indices: Vec<[u32; 3]>) -> Self {
        Self::new(ColliderShape::TriMesh { vertices, indices })
    }

    pub fn convex_hull(points: Vec<[f32; 3]>) -> Self {
        Self::new(ColliderShape::ConvexHull { points })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyTransform {
    pub position: Vec3,
    pub rotation: Quat,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaycastHit {
    pub body: Option<BodyHandle>,
    pub collider: ColliderId,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

pub struct PhysicsWorld {
    inner: RapierWorld,
    fixed_dt: f32,
    accumulator: f32,
    max_substeps: u32,
    queries_dirty: bool,
    event_collector: ChannelEventCollector,
    collision_rx: mpsc::Receiver<CollisionEvent>,
    node_to_body: HashMap<u64, BodyHandle>,
    body_to_node: HashMap<RigidBodyHandle, u64>,
    collider_to_body: HashMap<ColliderHandle, RigidBodyHandle>,
    sensor_colliders: HashSet<ColliderHandle>,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0)
    }
}

impl PhysicsWorld {
    pub fn new(gravity: Vec3, fixed_dt: f32) -> Self {
        assert!(fixed_dt > 0.0 && fixed_dt.is_finite());
        let mut inner = RapierWorld::new();
        inner.gravity = to_rapier_vec(gravity);
        inner.integration_parameters.dt = fixed_dt;
        inner.integration_parameters.num_solver_iterations = 8;
        let (collision_tx, collision_rx) = mpsc::channel();
        let (contact_force_tx, _contact_force_rx) = mpsc::channel();
        let (soft_body_tear_tx, _soft_body_tear_rx) = mpsc::channel();
        let event_collector =
            ChannelEventCollector::new(collision_tx, contact_force_tx, soft_body_tear_tx);
        Self {
            inner,
            fixed_dt,
            accumulator: 0.0,
            max_substeps: 8,
            queries_dirty: false,
            event_collector,
            collision_rx,
            node_to_body: HashMap::new(),
            body_to_node: HashMap::new(),
            collider_to_body: HashMap::new(),
            sensor_colliders: HashSet::new(),
        }
    }

    pub fn gravity(&self) -> Vec3 {
        from_rapier_vec(self.inner.gravity)
    }

    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.inner.gravity = to_rapier_vec(gravity);
    }

    pub fn set_config(&mut self, gravity_y: f32, solver_iterations: usize, fixed_dt: f32) {
        if gravity_y.is_finite() {
            self.inner.gravity = to_rapier_vec(Vec3::new(0.0, gravity_y, 0.0));
        }
        self.inner.integration_parameters.num_solver_iterations = solver_iterations.max(1);
        if fixed_dt.is_finite() && fixed_dt > 0.0 {
            self.fixed_dt = fixed_dt;
            self.inner.integration_parameters.dt = fixed_dt;
        }
    }

    pub fn fixed_dt(&self) -> f32 {
        self.fixed_dt
    }

    pub fn accumulator(&self) -> f32 {
        self.accumulator
    }

    pub fn set_max_substeps(&mut self, max_substeps: u32) {
        assert!(max_substeps > 0);
        self.max_substeps = max_substeps;
    }

    pub fn set_solver_iterations(&mut self, iters: usize) {
        self.inner.integration_parameters.num_solver_iterations = iters.max(1);
    }

    pub fn solver_iterations(&self) -> usize {
        self.inner.integration_parameters.num_solver_iterations
    }

    pub fn body_count(&self) -> usize {
        self.inner.bodies.len()
    }

    pub fn collider_count(&self) -> usize {
        self.inner.colliders.len()
    }

    pub fn bind_node_id(&mut self, node_id: u64, body: BodyHandle) {
        self.node_to_body.insert(node_id, body);
        self.body_to_node.insert(body.0, node_id);
    }

    pub fn node_id_for_body(&self, body: BodyHandle) -> Option<u64> {
        self.body_to_node.get(&body.0).copied()
    }

    pub fn add_body(&mut self, desc: RigidBodyDesc) -> BodyHandle {
        let mut builder = match desc.body_type {
            BodyType::Dynamic => RigidBodyBuilder::dynamic(),
            BodyType::Fixed => RigidBodyBuilder::fixed(),
            BodyType::KinematicPositionBased => RigidBodyBuilder::kinematic_position_based(),
            BodyType::KinematicVelocityBased => RigidBodyBuilder::kinematic_velocity_based(),
        };
        let pose = Pose::from_parts(
            to_rapier_vec(desc.position),
            to_rapier_rot(desc.rotation),
        );
        builder = builder
            .pose(pose)
            .linvel(to_rapier_vec(desc.linear_velocity))
            .angvel(to_rapier_vec(desc.angular_velocity))
            .linear_damping(desc.linear_damping)
            .angular_damping(desc.angular_damping)
            .gravity_scale(desc.gravity_scale)
            .ccd_enabled(desc.ccd_enabled);
        if desc.lock_rotations {
            builder = builder.lock_rotations();
        }
        let handle = self.inner.bodies.insert(builder.build());
        self.queries_dirty = true;
        BodyHandle(handle)
    }

    pub fn add_collider(&mut self, body: BodyHandle, desc: ColliderDesc) -> ColliderId {
        let mut fallback_offset = Vec3::ZERO;
        let mut builder = match desc.shape {
            ColliderShape::Box { half_extents } => {
                assert!(half_extents.x > 0.0 && half_extents.y > 0.0 && half_extents.z > 0.0);
                ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
            }
            ColliderShape::Sphere { radius } => {
                assert!(radius > 0.0);
                ColliderBuilder::ball(radius)
            }
            ColliderShape::CapsuleY {
                half_height,
                radius,
            } => {
                assert!(half_height >= 0.0 && radius > 0.0);
                ColliderBuilder::capsule_y(half_height, radius)
            }
            ColliderShape::CapsuleX {
                half_height,
                radius,
            } => {
                assert!(half_height >= 0.0 && radius > 0.0);
                ColliderBuilder::capsule_x(half_height, radius)
            }
            ColliderShape::CapsuleZ {
                half_height,
                radius,
            } => {
                assert!(half_height >= 0.0 && radius > 0.0);
                ColliderBuilder::capsule_z(half_height, radius)
            }
            ColliderShape::Cylinder {
                half_height,
                radius,
            } => {
                assert!(half_height > 0.0 && radius > 0.0);
                ColliderBuilder::cylinder(half_height, radius)
            }
            ColliderShape::TriMesh { vertices, indices } => {
                let rapier_verts: Vec<Vector> = vertices
                    .iter()
                    .map(|v| to_rapier_vec(Vec3::from_array(*v)))
                    .collect();
                let vert_count = rapier_verts.len() as u32;
                let valid_indices: Vec<[u32; 3]> = indices
                    .into_iter()
                    .filter(|tri| {
                        tri[0] < vert_count
                            && tri[1] < vert_count
                            && tri[2] < vert_count
                            && tri[0] != tri[1]
                            && tri[1] != tri[2]
                            && tri[0] != tri[2]
                    })
                    .collect();
                let all_finite = vertices
                    .iter()
                    .all(|v| v[0].is_finite() && v[1].is_finite() && v[2].is_finite());
                if all_finite && !rapier_verts.is_empty() && !valid_indices.is_empty() {
                    match ColliderBuilder::trimesh(rapier_verts, valid_indices) {
                        Ok(b) => b,
                        Err(_) => {
                            let (center, half) = aabb_bounds_from_points(&vertices);
                            fallback_offset = center;
                            ColliderBuilder::cuboid(half.x, half.y, half.z)
                        }
                    }
                } else {
                    let (center, half) = aabb_bounds_from_points(&vertices);
                    fallback_offset = center;
                    ColliderBuilder::cuboid(half.x, half.y, half.z)
                }
            }
            ColliderShape::ConvexHull { points } => {
                let rapier_pts: Vec<Vector> = points
                    .iter()
                    .filter(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite())
                    .map(|p| to_rapier_vec(Vec3::from_array(*p)))
                    .collect();
                if rapier_pts.len() >= 4 {
                    match ColliderBuilder::convex_hull(&rapier_pts) {
                        Some(b) => b,
                        None => {
                            let (center, half) = aabb_bounds_from_points(&points);
                            fallback_offset = center;
                            ColliderBuilder::cuboid(half.x, half.y, half.z)
                        }
                    }
                } else {
                    let (center, half) = aabb_bounds_from_points(&points);
                    fallback_offset = center;
                    ColliderBuilder::cuboid(half.x, half.y, half.z)
                }
            }
        };
        let groups = InteractionGroups::new(
            Group::from_bits_truncate(desc.collision_layer),
            Group::from_bits_truncate(desc.collision_mask),
            InteractionTestMode::And,
        );
        builder = builder
            .density(desc.density)
            .friction(desc.friction)
            .restitution(desc.restitution)
            .sensor(desc.is_sensor)
            .translation(to_rapier_vec(desc.local_offset + fallback_offset))
            .collision_groups(groups);
        if desc.is_sensor {
            builder = builder
                .active_events(ActiveEvents::COLLISION_EVENTS)
                .active_collision_types(ActiveCollisionTypes::all());
        }
        let handle = self
            .inner
            .colliders
            .insert_with_parent(builder.build(), body.0, &mut self.inner.bodies);
        self.collider_to_body.insert(handle, body.0);
        if desc.is_sensor {
            self.sensor_colliders.insert(handle);
        }
        self.queries_dirty = true;
        ColliderId(handle)
    }

    pub fn add_body_with_collider(
        &mut self,
        body_desc: RigidBodyDesc,
        collider_desc: ColliderDesc,
    ) -> (BodyHandle, ColliderId) {
        let body = self.add_body(body_desc);
        let collider = self.add_collider(body, collider_desc);
        (body, collider)
    }

    pub fn remove_body(&mut self, body: BodyHandle) -> bool {
        let removed = self.inner.remove_body(body.0).is_some();
        if removed {
            if let Some(node_id) = self.body_to_node.remove(&body.0) {
                self.node_to_body.remove(&node_id);
            }
            self.collider_to_body.retain(|col, rb| {
                let keep = *rb != body.0;
                if !keep {
                    self.sensor_colliders.remove(col);
                }
                keep
            });
            self.queries_dirty = true;
        }
        removed
    }

    pub fn set_body_pose(&mut self, node_id: u64, pos: [f32; 3], rot: [f32; 4]) -> bool {
        let Some(&body) = self.node_to_body.get(&node_id) else {
            return false;
        };
        let Some(rb) = self.inner.bodies.get_mut(body.0) else {
            return false;
        };
        let q = Quat::from_xyzw(rot[0], rot[1], rot[2], rot[3]);
        let norm_q = if q.length_squared() > 1e-8 {
            q.normalize()
        } else {
            Quat::IDENTITY
        };
        let pose = Pose::from_parts(to_rapier_vec(Vec3::from_array(pos)), to_rapier_rot(norm_q));
        if rb.is_kinematic() {
            rb.set_next_kinematic_position(pose);
        } else {
            rb.set_position(pose, true);
        }
        self.queries_dirty = true;
        true
    }

    pub fn drain_sensor_events(&mut self) -> Vec<(u64, u64, bool)> {
        let mut out = Vec::new();
        while let Ok(ev) = self.collision_rx.try_recv() {
            let (h1, h2, flags, started) = match ev {
                CollisionEvent::Started(h1, h2, flags) => (h1, h2, flags, true),
                CollisionEvent::Stopped(h1, h2, flags) => (h1, h2, flags, false),
            };
            let s1 = self.sensor_colliders.contains(&h1);
            let s2 = self.sensor_colliders.contains(&h2);
            if !flags.contains(CollisionEventFlags::SENSOR) && !s1 && !s2 {
                continue;
            }
            let n1 = self
                .collider_to_body
                .get(&h1)
                .and_then(|rb| self.body_to_node.get(rb))
                .copied();
            let n2 = self
                .collider_to_body
                .get(&h2)
                .and_then(|rb| self.body_to_node.get(rb))
                .copied();
            if let (Some(id1), Some(id2)) = (n1, n2) {
                if id1 == id2 {
                    continue;
                }
                if s1 && !s2 {
                    out.push((id1, id2, started));
                } else if s2 && !s1 {
                    out.push((id2, id1, started));
                } else if s1 && s2 {
                    out.push((id1, id2, started));
                    out.push((id2, id1, started));
                }
            }
        }
        out
    }

    pub fn set_kinematic_position(
        &mut self,
        body: BodyHandle,
        position: Vec3,
        rotation: Quat,
    ) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.set_next_kinematic_position(Pose::from_parts(
                to_rapier_vec(position),
                to_rapier_rot(rotation),
            ));
            true
        } else {
            false
        }
    }

    pub fn set_linear_velocity(&mut self, body: BodyHandle, velocity: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.set_linvel(to_rapier_vec(velocity), true);
            true
        } else {
            false
        }
    }

    pub fn set_angular_velocity(&mut self, body: BodyHandle, velocity: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.set_angvel(to_rapier_vec(velocity), true);
            true
        } else {
            false
        }
    }

    pub fn apply_force(&mut self, body: BodyHandle, force: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.add_force(to_rapier_vec(force), true);
            true
        } else {
            false
        }
    }

    pub fn apply_torque(&mut self, body: BodyHandle, torque: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.add_torque(to_rapier_vec(torque), true);
            true
        } else {
            false
        }
    }

    pub fn apply_impulse(&mut self, body: BodyHandle, impulse: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.apply_impulse(to_rapier_vec(impulse), true);
            true
        } else {
            false
        }
    }

    pub fn apply_impulse_at_point(&mut self, body: BodyHandle, impulse: Vec3, point: Vec3) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.apply_impulse_at_point(to_rapier_vec(impulse), to_rapier_vec(point), true);
            true
        } else {
            false
        }
    }

    pub fn wake_body(&mut self, body: BodyHandle) -> bool {
        if let Some(rb) = self.inner.bodies.get_mut(body.0) {
            rb.wake_up(true);
            true
        } else {
            false
        }
    }

    pub fn sync_queries(&mut self) {
        if self.queries_dirty {
            self.inner.detect_collisions(&(), &self.event_collector);
            self.queries_dirty = false;
        }
    }

    pub fn step(&mut self, dt: f32) -> u32 {
        if !dt.is_finite() || dt <= 0.0 {
            return 0;
        }
        self.accumulator += dt;
        let max_accum = self.fixed_dt * self.max_substeps as f32;
        if self.accumulator > max_accum {
            self.accumulator = max_accum;
        }
        let mut steps = 0u32;
        while self.accumulator + 1e-6 >= self.fixed_dt && steps < self.max_substeps {
            self.inner.integration_parameters.dt = self.fixed_dt;
            self.inner.step_with_events(&(), &self.event_collector);
            self.accumulator = (self.accumulator - self.fixed_dt).max(0.0);
            steps += 1;
            self.queries_dirty = false;
        }
        if steps == 0 && self.queries_dirty {
            self.sync_queries();
        }
        steps
    }

    pub fn body_transform(&self, body: BodyHandle) -> Option<BodyTransform> {
        let rb = self.inner.bodies.get(body.0)?;
        Some(BodyTransform {
            position: from_rapier_vec(rb.translation()),
            rotation: from_rapier_rot(*rb.rotation()),
            linear_velocity: from_rapier_vec(rb.linvel()),
            angular_velocity: from_rapier_vec(rb.angvel()),
        })
    }

    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        solid: bool,
    ) -> Option<RaycastHit> {
        let dir_norm = direction.try_normalize()?;
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let (collider_handle, intersection) = self.inner.cast_ray_and_get_normal(
            &ray,
            max_distance,
            solid,
            QueryFilter::default(),
        )?;
        let parent_body = self
            .inner
            .colliders
            .get(collider_handle)
            .and_then(|c| c.parent())
            .map(BodyHandle);
        let distance = intersection.time_of_impact;
        let point = origin + dir_norm * distance;
        Some(RaycastHit {
            body: parent_body,
            collider: ColliderId(collider_handle),
            distance,
            point,
            normal: from_rapier_vec(intersection.normal),
        })
    }
}

fn aabb_bounds_from_points(points: &[[f32; 3]]) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for p in points {
        let v = Vec3::from_array(*p);
        if v.x.is_finite() && v.y.is_finite() && v.z.is_finite() {
            min = min.min(v);
            max = max.max(v);
            any = true;
        }
    }
    if !any {
        return (Vec3::ZERO, Vec3::splat(0.5));
    }
    let center = (min + max) * 0.5;
    let half = (max - min) * 0.5;
    (
        center,
        Vec3::new(half.x.max(0.05), half.y.max(0.05), half.z.max(0.05)),
    )
}

fn to_rapier_vec(v: Vec3) -> Vector {
    Vector::new(v.x, v.y, v.z)
}

fn from_rapier_vec(v: Vector) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_rapier_rot(q: Quat) -> Rotation {
    let n = q.normalize();
    Rotation::from_xyzw(n.x, n.y, n.z, n.w)
}

fn from_rapier_rot(r: Rotation) -> Quat {
    Quat::from_xyzw(r.x, r.y, r.z, r.w).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_body_falls_under_gravity() {
        let mut world = PhysicsWorld::default();
        let (ball, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 10.0, 0.0)),
            ColliderDesc::sphere(0.5),
        );

        let initial_y = world.body_transform(ball).unwrap().position.y;
        let mut total_steps = 0u32;
        for _ in 0..60 {
            total_steps += world.step(1.0 / 60.0);
        }
        assert_eq!(total_steps, 60);

        let after = world.body_transform(ball).unwrap();
        assert!(after.position.y < initial_y - 4.0);
        assert!(after.linear_velocity.y < -9.0);
    }

    #[test]
    fn dynamic_body_collides_and_rests_on_fixed_ground() {
        let mut world = PhysicsWorld::default();
        let (_ground, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        );
        let (box_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5)),
        );

        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }

        let transform = world.body_transform(box_body).unwrap();
        assert!(
            (transform.position.y - 0.5).abs() < 0.05,
            "expected box resting near y=0.5, got {}",
            transform.position.y
        );
        assert!(transform.linear_velocity.y.abs() < 0.1);
    }

    #[test]
    fn raycast_hits_capsule_and_misses_empty_space() {
        let mut world = PhysicsWorld::default();
        let (capsule_body, capsule_collider) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 1.0, -5.0)),
            ColliderDesc::capsule_y(0.5, 0.5),
        );
        world.sync_queries();

        let hit = world
            .raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, -1.0), 20.0, true)
            .expect("expected raycast hit");
        assert_eq!(hit.body, Some(capsule_body));
        assert_eq!(hit.collider, capsule_collider);
        assert!((hit.distance - 4.5).abs() < 0.02);
        assert!(hit.normal.z > 0.9);

        let miss = world.raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0), 20.0, true);
        assert!(miss.is_none());
    }

    #[test]
    fn kinematic_body_moves_with_fixed_timestep_accumulator() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let (kin, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::ZERO),
            ColliderDesc::sphere(0.25),
        );

        assert_eq!(world.step(0.005), 0);
        assert!(world.set_kinematic_position(kin, Vec3::new(2.0, 0.0, 0.0), Quat::IDENTITY));
        assert_eq!(world.step(0.015), 1);

        let transform = world.body_transform(kin).unwrap();
        assert!((transform.position.x - 2.0).abs() < 1e-4);
    }

    #[test]
    fn cylinder_collider_falls_and_rests_on_ground() {
        let mut world = PhysicsWorld::default();
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        );
        let (cyl, cyl_col) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            ColliderDesc::cylinder(0.6, 0.4),
        );

        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }

        let tr = world.body_transform(cyl).unwrap();
        assert!(
            (tr.position.y - 0.6).abs() < 0.06,
            "expected cylinder resting near y=0.6, got {}",
            tr.position.y
        );
        assert!(tr.linear_velocity.y.abs() < 0.1);

        world.sync_queries();
        let hit = world
            .raycast(Vec3::new(0.0, 0.6, 4.0), Vec3::new(0.0, 0.0, -1.0), 10.0, true)
            .expect("expected raycast hit on cylinder");
        assert_eq!(hit.body, Some(cyl));
        assert_eq!(hit.collider, cyl_col);
        assert!((hit.distance - 3.6).abs() < 0.05);
    }

    #[test]
    fn angular_torque_force_and_impulse_at_point_drive_body() {
        let mut world = PhysicsWorld::new(Vec3::ZERO, 1.0 / 60.0);
        let (body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::ZERO),
            ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5)),
        );

        assert!(world.wake_body(body));
        assert!(world.apply_torque(body, Vec3::new(0.0, 8.0, 0.0)));
        for _ in 0..10 {
            world.step(1.0 / 60.0);
        }
        let after_torque = world.body_transform(body).unwrap();
        assert!(
            after_torque.angular_velocity.y > 0.5,
            "expected positive Y spin from torque, got {:?}",
            after_torque.angular_velocity
        );

        assert!(world.set_angular_velocity(body, Vec3::new(0.0, 0.0, 3.0)));
        world.step(1.0 / 60.0);
        let after_angvel = world.body_transform(body).unwrap();
        assert!((after_angvel.angular_velocity.z - 3.0).abs() < 0.1);

        assert!(world.apply_force(body, Vec3::new(20.0, 0.0, 0.0)));
        world.step(1.0 / 60.0);
        let after_force = world.body_transform(body).unwrap();
        assert!(after_force.linear_velocity.x > 0.1);

        assert!(world.apply_impulse_at_point(
            body,
            Vec3::new(0.0, 0.0, 4.0),
            after_force.position + Vec3::new(0.5, 0.0, 0.0),
        ));
        world.step(1.0 / 60.0);
        let after_imp = world.body_transform(body).unwrap();
        assert!(after_imp.linear_velocity.z > 1.0);
        assert!(after_imp.angular_velocity.y.abs() > 0.5);
    }

    #[test]
    fn five_cube_tower_stacks_stably_under_gravity() {
        let mut world = PhysicsWorld::default();
        assert!(world.solver_iterations() >= 8);
        world.set_solver_iterations(10);
        assert_eq!(world.solver_iterations(), 10);

        let mut floor_col = ColliderDesc::cuboid(Vec3::new(25.0, 0.5, 25.0));
        floor_col.friction = 0.8;
        world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)), floor_col);

        let mut cubes = Vec::new();
        for i in 0..5 {
            let mut body = RigidBodyDesc::dynamic(Vec3::new(0.0, 0.5 + i as f32, 0.0));
            body.linear_damping = 0.05;
            body.angular_damping = 0.1;
            let mut col = ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5));
            col.friction = 0.75;
            col.restitution = 0.05;
            let (handle, _) = world.add_body_with_collider(body, col);
            cubes.push(handle);
        }

        for _ in 0..240 {
            world.step(1.0 / 60.0);
        }

        for (i, &handle) in cubes.iter().enumerate() {
            let tr = world.body_transform(handle).unwrap();
            let expected_y = 0.5 + i as f32;
            assert!(
                (tr.position.y - expected_y).abs() < 0.12,
                "cube {i} drifted vertically: expected ~{expected_y}, got {}",
                tr.position.y
            );
            assert!(
                tr.position.x.abs() < 0.15 && tr.position.z.abs() < 0.15,
                "cube {i} toppled horizontally: pos={:?}",
                tr.position
            );
        }
    }

    #[test]
    fn ccd_fast_projectile_impacts_thin_wall_without_tunneling() {
        let mut world = PhysicsWorld::new(Vec3::ZERO, 1.0 / 60.0);
        let mut wall_col = ColliderDesc::cuboid(Vec3::new(0.05, 5.0, 5.0));
        wall_col.restitution = 0.4;
        world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(5.0, 0.0, 0.0)), wall_col);

        let mut bullet_desc = RigidBodyDesc::dynamic(Vec3::new(0.0, 0.0, 0.0));
        bullet_desc.linear_velocity = Vec3::new(150.0, 0.0, 0.0);
        bullet_desc.ccd_enabled = true;
        let mut bullet_col = ColliderDesc::sphere(0.15);
        bullet_col.restitution = 0.4;
        let (bullet, _) = world.add_body_with_collider(bullet_desc, bullet_col);

        for _ in 0..10 {
            world.step(1.0 / 60.0);
        }

        let tr = world.body_transform(bullet).unwrap();
        assert!(
            tr.position.x < 5.0,
            "CCD projectile tunneled through thin wall: x={}",
            tr.position.x
        );
        assert!(
            tr.linear_velocity.x <= 0.0,
            "expected projectile to bounce or stop at wall, got vx={}",
            tr.linear_velocity.x
        );
    }

    #[test]
    fn collision_layer_and_mask_filter_interactions() {
        let mut world = PhysicsWorld::default();
        let mut floor_col = ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0));
        floor_col.collision_layer = 0b0001;
        floor_col.collision_mask = 0b0001;
        world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)), floor_col);

        let mut ghost_col = ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5));
        ghost_col.collision_layer = 0b0010;
        ghost_col.collision_mask = 0b0010;
        let (ghost_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 2.0, 0.0)),
            ghost_col,
        );

        let mut solid_col = ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5));
        solid_col.collision_layer = 0b0001;
        solid_col.collision_mask = 0b0001;
        let (solid_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(3.0, 2.0, 0.0)),
            solid_col,
        );

        for _ in 0..120 {
            world.step(1.0 / 60.0);
        }

        let ghost_tr = world.body_transform(ghost_body).unwrap();
        let solid_tr = world.body_transform(solid_body).unwrap();
        assert!(
            ghost_tr.position.y < -5.0,
            "expected layer-filtered body to pass through floor, got y={}",
            ghost_tr.position.y
        );
        assert!(
            (solid_tr.position.y - 0.5).abs() < 0.08,
            "expected matching-layer body to rest on floor, got y={}",
            solid_tr.position.y
        );
    }

    #[test]
    fn sensor_collider_emits_started_and_stopped_events() {
        let mut world = PhysicsWorld::new(Vec3::ZERO, 1.0 / 60.0);
        let mut sensor_col = ColliderDesc::cuboid(Vec3::new(1.0, 1.0, 1.0));
        sensor_col.is_sensor = true;
        let (sensor_body, _) =
            world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(2.0, 0.0, 0.0)), sensor_col);
        world.bind_node_id(100, sensor_body);

        let (mover_body, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::new(-2.0, 0.0, 0.0)),
            ColliderDesc::sphere(0.4),
        );
        world.bind_node_id(200, mover_body);

        world.step(1.0 / 60.0);
        assert!(world.drain_sensor_events().is_empty());

        assert!(world.set_body_pose(200, [2.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]));
        world.step(1.0 / 60.0);
        world.step(1.0 / 60.0);
        let enter_events = world.drain_sensor_events();
        assert!(
            enter_events.contains(&(100, 200, true)),
            "expected sensor enter event (100, 200, true), got {enter_events:?}"
        );

        assert!(world.set_body_pose(200, [6.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]));
        world.step(1.0 / 60.0);
        world.step(1.0 / 60.0);
        let exit_events = world.drain_sensor_events();
        assert!(
            exit_events.contains(&(100, 200, false)),
            "expected sensor exit event (100, 200, false), got {exit_events:?}"
        );
    }

    #[test]
    fn trimesh_convex_hull_and_degenerate_fallbacks_work() {
        let mut world = PhysicsWorld::default();
        let floor_verts = vec![
            [-10.0, 0.0, -10.0],
            [10.0, 0.0, -10.0],
            [10.0, 0.0, 10.0],
            [-10.0, 0.0, 10.0],
        ];
        let floor_indices = vec![[0, 1, 2], [0, 2, 3]];
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::ZERO),
            ColliderDesc::trimesh(floor_verts, floor_indices),
        );

        let tetra = vec![
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.0, -0.5, 0.5],
            [0.0, 0.5, 0.0],
        ];
        let (hull_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            ColliderDesc::convex_hull(tetra),
        );

        let (degen_hull, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(3.0, 3.0, 0.0)),
            ColliderDesc::convex_hull(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
        );
        let (_degen_mesh, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(6.0, 0.0, 0.0)),
            ColliderDesc::trimesh(vec![], vec![]),
        );

        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }

        let hull_tr = world.body_transform(hull_body).unwrap();
        let degen_tr = world.body_transform(degen_hull).unwrap();
        assert!(hull_tr.position.y > -0.2 && hull_tr.position.y < 1.5);
        assert!(degen_tr.position.y > -0.2 && degen_tr.position.y < 1.5);
    }

    #[test]
    fn set_config_updates_gravity_solver_and_dt() {
        let mut world = PhysicsWorld::default();
        world.set_config(-20.0, 12, 1.0 / 120.0);
        assert!((world.gravity().y - (-20.0)).abs() < 1e-5);
        assert_eq!(world.solver_iterations(), 12);
        assert!((world.fixed_dt() - (1.0 / 120.0)).abs() < 1e-6);
    }
}
