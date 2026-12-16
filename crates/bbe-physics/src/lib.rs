#![deny(warnings)]

use bbe_core::{Quat, Vec3};
use rapier3d::math::{Pose, Rotation, Vector};
use rapier3d::pipeline::PhysicsWorld as RapierWorld;
use rapier3d::prelude::{
    ColliderBuilder, ColliderHandle, QueryFilter, Ray, RigidBodyBuilder, RigidBodyHandle,
};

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

#[derive(Debug, Clone, Copy)]
pub enum ColliderShape {
    Box { half_extents: Vec3 },
    Sphere { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
    Cylinder { half_height: f32, radius: f32 },
}

#[derive(Debug, Clone, Copy)]
pub struct ColliderDesc {
    pub shape: ColliderShape,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
    pub local_offset: Vec3,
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
        Self {
            inner,
            fixed_dt,
            accumulator: 0.0,
            max_substeps: 8,
            queries_dirty: false,
        }
    }

    pub fn gravity(&self) -> Vec3 {
        from_rapier_vec(self.inner.gravity)
    }

    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.inner.gravity = to_rapier_vec(gravity);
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
        };
        builder = builder
            .density(desc.density)
            .friction(desc.friction)
            .restitution(desc.restitution)
            .sensor(desc.is_sensor)
            .translation(to_rapier_vec(desc.local_offset));
        let handle = self
            .inner
            .colliders
            .insert_with_parent(builder.build(), body.0, &mut self.inner.bodies);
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
            self.queries_dirty = true;
        }
        removed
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
            self.inner.detect_collisions(&(), &());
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
            self.inner.step();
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
}
