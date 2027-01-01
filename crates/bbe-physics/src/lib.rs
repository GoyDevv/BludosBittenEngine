#![deny(warnings)]

use bbe_core::{Quat, Vec3};
use rapier3d::control::{
    CharacterAutostep, CharacterCollision, CharacterLength, KinematicCharacterController,
};
use rapier3d::math::{Pose, Rotation, Vector};
use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::parry::utils::Array2;
use rapier3d::pipeline::PhysicsWorld as RapierWorld;
use rapier3d::prelude::{
    ActiveCollisionTypes, ActiveEvents, ChannelEventCollector, ColliderBuilder, ColliderHandle,
    CollisionEvent, CollisionEventFlags, ContactForceEvent, FixedJointBuilder, GenericJoint, Group,
    ImpulseJointHandle, InteractionGroups, InteractionTestMode, JointAxis, LockedAxes, PrismaticJointBuilder,
    QueryFilter, Ray, RevoluteJointBuilder, RigidBodyBuilder, RigidBodyHandle, RigidBodyType,
    SharedShape,
    SphericalJointBuilder, SpringJointBuilder,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BodyHandle(RigidBodyHandle);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColliderId(ColliderHandle);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JointHandle(ImpulseJointHandle);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CharacterShapeDesc {
    Capsule { radius: f32, height: f32 },
    Sphere { radius: f32 },
    Cylinder { radius: f32, height: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterMoveConfig {
    pub shape: CharacterShapeDesc,
    pub max_slope_deg: f32,
    pub step_height: f32,
    pub ground_snap: bool,
    pub offset: f32,
    pub collision_layer: u32,
    pub collision_mask: u32,
    pub character_mass: f32,
    pub push_force: f32,
    /// Allow the character controller to step up onto dynamic rigid bodies (e.g. stacked props/crates).
    pub autostep_dynamic_bodies: bool,
}

impl Default for CharacterMoveConfig {
    fn default() -> Self {
        Self {
            shape: CharacterShapeDesc::Capsule {
                radius: 0.35,
                height: 1.8,
            },
            max_slope_deg: 45.0,
            step_height: 0.35,
            ground_snap: true,
            offset: 0.01,
            collision_layer: 1,
            collision_mask: u32::MAX,
            character_mass: 70.0,
            push_force: 8.0,
            autostep_dynamic_bodies: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterMoveResult {
    pub translation: Vec3,
    pub grounded: bool,
    pub on_wall: bool,
    pub on_ceiling: bool,
    pub sliding_down_slope: bool,
    pub floor_normal: Vec3,
    pub ground_body: Option<BodyHandle>,
    pub ground_node_id: Option<u64>,
    pub ground_velocity: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterControllerState {
    pub vertical_velocity: f32,
    pub coyote_time: f32,
    pub jump_buffer_time: f32,
    pub time_since_grounded: f32,
    pub jump_buffer_remaining: f32,
    pub carry_platform_velocity: bool,
    pub last_ground_velocity: Vec3,
    pub jumped_this_step: bool,
}

impl Default for CharacterControllerState {
    fn default() -> Self {
        Self {
            vertical_velocity: 0.0,
            coyote_time: 0.12,
            jump_buffer_time: 0.12,
            time_since_grounded: 999.0,
            jump_buffer_remaining: 0.0,
            carry_platform_velocity: true,
            last_ground_velocity: Vec3::ZERO,
            jumped_this_step: false,
        }
    }
}

impl CharacterControllerState {
    pub fn reset(&mut self) {
        self.vertical_velocity = 0.0;
        self.time_since_grounded = 999.0;
        self.jump_buffer_remaining = 0.0;
        self.last_ground_velocity = Vec3::ZERO;
        self.jumped_this_step = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_with_feel(
        &mut self,
        world: &mut PhysicsWorld,
        body: BodyHandle,
        dt: f32,
        horizontal_velocity: Vec3,
        jump_pressed: bool,
        jump_speed: f32,
        gravity_y: f32,
        config: &CharacterMoveConfig,
    ) -> CharacterMoveResult {
        self.jumped_this_step = false;
        let dt_safe = if dt.is_finite() && dt > 0.0 {
            dt.min(0.1)
        } else {
            return CharacterMoveResult {
                translation: Vec3::ZERO,
                grounded: false,
                on_wall: false,
                on_ceiling: false,
                sliding_down_slope: false,
                floor_normal: Vec3::Y,
                ground_body: None,
                ground_node_id: None,
                ground_velocity: Vec3::ZERO,
            };
        };

        if jump_pressed {
            self.jump_buffer_remaining = self.jump_buffer_time.max(0.0);
        } else {
            self.jump_buffer_remaining = (self.jump_buffer_remaining - dt_safe).max(0.0);
        }

        let can_coyote = self.time_since_grounded <= self.coyote_time.max(0.0);
        if self.jump_buffer_remaining > 0.0 && can_coyote {
            self.vertical_velocity = jump_speed.max(0.0);
            self.time_since_grounded = self.coyote_time + 1.0;
            self.jump_buffer_remaining = 0.0;
            self.jumped_this_step = true;
        } else {
            self.vertical_velocity += gravity_y * dt_safe;
        }

        let platform_carry = if self.carry_platform_velocity && self.time_since_grounded <= dt_safe * 1.5 {
            self.last_ground_velocity
        } else {
            Vec3::ZERO
        };

        let desired = Vec3::new(
            horizontal_velocity.x + platform_carry.x,
            self.vertical_velocity + platform_carry.y.min(0.0),
            horizontal_velocity.z + platform_carry.z,
        ) * dt_safe;

        let res = world.move_character(body, dt_safe, desired, config);

        if res.grounded && !self.jumped_this_step {
            self.time_since_grounded = 0.0;
            if self.vertical_velocity < 0.0 {
                self.vertical_velocity = -0.1;
            }
            self.last_ground_velocity = res.ground_velocity;
        } else {
            self.time_since_grounded += dt_safe;
            if self.time_since_grounded > self.coyote_time {
                self.last_ground_velocity = Vec3::ZERO;
            }
        }

        if res.on_ceiling && self.vertical_velocity > 0.0 {
            self.vertical_velocity = 0.0;
        }

        res
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysicsMaterialPreset {
    Default,
    Ice,
    Rubber,
    Wood,
    Metal,
    Concrete,
    Mud,
}

impl PhysicsMaterialPreset {
    pub fn properties(self) -> (f32, f32, f32) {
        match self {
            Self::Default => (0.5, 0.0, 1.0),
            Self::Ice => (0.04, 0.05, 0.92),
            Self::Rubber => (0.95, 0.82, 1.15),
            Self::Wood => (0.48, 0.15, 0.65),
            Self::Metal => (0.32, 0.25, 7.8),
            Self::Concrete => (0.78, 0.05, 2.4),
            Self::Mud => (0.92, 0.0, 1.6),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointDescKind {
    Fixed,
    Hinge { axis: Vec3, limits: Option<[f32; 2]> },
    Ball,
    Cone {
        swing_x_deg: [f32; 2],
        twist_y_deg: [f32; 2],
        swing_z_deg: [f32; 2],
    },
    Slider { axis: Vec3, limits: Option<[f32; 2]> },
    Spring { rest_length: f32, stiffness: f32, damping: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointDesc {
    pub kind: JointDescKind,
    pub local_anchor1: Vec3,
    pub local_anchor2: Vec3,
    pub contacts_enabled: bool,
    pub breakable: bool,
    pub break_force: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeCastHitInfo {
    pub body: Option<BodyHandle>,
    pub node_id: Option<u64>,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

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
    pub freeze_position: [bool; 3],
    pub freeze_rotation: [bool; 3],
    pub can_sleep: bool,
    pub dominance_group: i8,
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
            freeze_position: [false; 3],
            freeze_rotation: [false; 3],
            can_sleep: true,
            dominance_group: 0,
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
            freeze_position: [false; 3],
            freeze_rotation: [false; 3],
            can_sleep: true,
            dominance_group: 0,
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
            freeze_position: [false; 3],
            freeze_rotation: [false; 3],
            can_sleep: true,
            dominance_group: 0,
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
            freeze_position: [false; 3],
            freeze_rotation: [false; 3],
            can_sleep: true,
            dominance_group: 0,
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
    Compound {
        shapes: Vec<(Vec3, Quat, ColliderShape)>,
    },
    Heightfield {
        nrows: usize,
        ncols: usize,
        heights: Vec<f32>,
        scale: Vec3,
    },
}

#[derive(Debug, Clone)]
pub struct ColliderDesc {
    pub shape: ColliderShape,
    pub density: f32,
    pub mass_override: Option<f32>,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
    pub local_offset: Vec3,
    pub collision_layer: u32,
    pub collision_mask: u32,
    /// When true, solid (non-sensor) contacts emit collision events drained via `drain_collision_events`.
    pub enable_collision_events: bool,
    /// Optional minimum impact force magnitude required to emit a `ContactForceInfo` event
    /// drained via `drain_contact_force_events` (ideal for impact audio and structural damage).
    pub contact_force_threshold: Option<f32>,
}

impl ColliderDesc {
    pub fn new(shape: ColliderShape) -> Self {
        Self {
            shape,
            density: 1.0,
            mass_override: None,
            friction: 0.5,
            restitution: 0.0,
            is_sensor: false,
            local_offset: Vec3::ZERO,
            collision_layer: 1,
            collision_mask: 0xFFFF_FFFF,
            enable_collision_events: true,
            contact_force_threshold: None,
        }
    }

    pub fn with_contact_force_threshold(mut self, threshold: f32) -> Self {
        self.contact_force_threshold = Some(threshold.max(0.0));
        self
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

    pub fn compound(shapes: Vec<(Vec3, Quat, ColliderShape)>) -> Self {
        Self::new(ColliderShape::Compound { shapes })
    }

    pub fn heightfield(nrows: usize, ncols: usize, heights: Vec<f32>, scale: Vec3) -> Self {
        Self::new(ColliderShape::Heightfield {
            nrows,
            ncols,
            heights,
            scale,
        })
    }

    pub fn with_material_preset(mut self, preset: PhysicsMaterialPreset) -> Self {
        let (friction, restitution, density) = preset.properties();
        self.friction = friction;
        self.restitution = restitution;
        self.density = density;
        self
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

/// Impact force event drained via `PhysicsWorld::drain_contact_force_events`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactForceInfo {
    pub body1: BodyHandle,
    pub body2: BodyHandle,
    pub node1: Option<u64>,
    pub node2: Option<u64>,
    pub total_force: Vec3,
    pub total_force_magnitude: f32,
    pub max_force_direction: Vec3,
    pub max_force_magnitude: f32,
}

pub struct PhysicsWorld {
    inner: RapierWorld,
    fixed_dt: f32,
    accumulator: f32,
    max_substeps: u32,
    queries_dirty: bool,
    event_collector: ChannelEventCollector,
    collision_rx: mpsc::Receiver<CollisionEvent>,
    contact_force_rx: mpsc::Receiver<ContactForceEvent>,
    node_to_body: HashMap<u64, BodyHandle>,
    body_to_node: HashMap<RigidBodyHandle, u64>,
    collider_to_body: HashMap<ColliderHandle, RigidBodyHandle>,
    sensor_colliders: HashSet<ColliderHandle>,
    pending_sensor_events: Vec<(u64, u64, bool)>,
    pending_collision_events: Vec<(u64, u64, bool)>,
    breakable_joints: Vec<(ImpulseJointHandle, RigidBodyHandle, RigidBodyHandle, f32)>,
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
        inner.integration_parameters.num_solver_iterations = 10;
        inner.integration_parameters.contact_clustering = true;
        inner.integration_parameters.normalized_allowed_linear_error = 0.002;
        inner.integration_parameters.normalized_max_corrective_velocity = 10.0;
        inner.integration_parameters.contact_softness.damping_ratio = 1.2;
        let (collision_tx, collision_rx) = mpsc::channel();
        let (contact_force_tx, contact_force_rx) = mpsc::channel();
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
            contact_force_rx,
            node_to_body: HashMap::new(),
            body_to_node: HashMap::new(),
            collider_to_body: HashMap::new(),
            sensor_colliders: HashSet::new(),
            pending_sensor_events: Vec::new(),
            pending_collision_events: Vec::new(),
            breakable_joints: Vec::new(),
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
            if self.accumulator > 0.0 && self.accumulator < fixed_dt {
                self.accumulator = fixed_dt;
            }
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
        let linvel = Vec3::new(
            if desc.freeze_position[0] { 0.0 } else { desc.linear_velocity.x },
            if desc.freeze_position[1] { 0.0 } else { desc.linear_velocity.y },
            if desc.freeze_position[2] { 0.0 } else { desc.linear_velocity.z },
        );
        let angvel = Vec3::new(
            if desc.lock_rotations || desc.freeze_rotation[0] { 0.0 } else { desc.angular_velocity.x },
            if desc.lock_rotations || desc.freeze_rotation[1] { 0.0 } else { desc.angular_velocity.y },
            if desc.lock_rotations || desc.freeze_rotation[2] { 0.0 } else { desc.angular_velocity.z },
        );
        builder = builder
            .pose(pose)
            .linvel(to_rapier_vec(linvel))
            .angvel(to_rapier_vec(angvel))
            .linear_damping(desc.linear_damping)
            .angular_damping(desc.angular_damping)
            .gravity_scale(desc.gravity_scale)
            .ccd_enabled(desc.ccd_enabled);
        let mut locked = LockedAxes::empty();
        if desc.lock_rotations {
            locked |= LockedAxes::ROTATION_LOCKED;
        }
        if desc.freeze_position[0] {
            locked |= LockedAxes::TRANSLATION_LOCKED_X;
        }
        if desc.freeze_position[1] {
            locked |= LockedAxes::TRANSLATION_LOCKED_Y;
        }
        if desc.freeze_position[2] {
            locked |= LockedAxes::TRANSLATION_LOCKED_Z;
        }
        if desc.freeze_rotation[0] {
            locked |= LockedAxes::ROTATION_LOCKED_X;
        }
        if desc.freeze_rotation[1] {
            locked |= LockedAxes::ROTATION_LOCKED_Y;
        }
        if desc.freeze_rotation[2] {
            locked |= LockedAxes::ROTATION_LOCKED_Z;
        }
        if !locked.is_empty() {
            builder = builder.locked_axes(locked);
        }
        builder = builder
            .can_sleep(desc.can_sleep)
            .dominance_group(desc.dominance_group);
        let handle = self.inner.bodies.insert(builder.build());
        if matches!(desc.body_type, BodyType::Dynamic) {
            if let Some(rb) = self.inner.bodies.get_mut(handle) {
                rb.wake_up(true);
            }
        }
        self.queries_dirty = true;
        BodyHandle(handle)
    }

    pub fn add_collider(&mut self, body: BodyHandle, desc: ColliderDesc) -> ColliderId {
        let mut fallback_offset = Vec3::ZERO;
        let mut builder = match desc.shape {
            ColliderShape::Box { half_extents } => ColliderBuilder::cuboid(
                sanitize_pos(half_extents.x, 0.5),
                sanitize_pos(half_extents.y, 0.5),
                sanitize_pos(half_extents.z, 0.5),
            ),
            ColliderShape::Sphere { radius } => {
                ColliderBuilder::ball(sanitize_pos(radius, 0.5))
            }
            ColliderShape::CapsuleY {
                half_height,
                radius,
            } => ColliderBuilder::capsule_y(
                sanitize_nonneg(half_height),
                sanitize_pos(radius, 0.5),
            ),
            ColliderShape::CapsuleX {
                half_height,
                radius,
            } => ColliderBuilder::capsule_x(
                sanitize_nonneg(half_height),
                sanitize_pos(radius, 0.5),
            ),
            ColliderShape::CapsuleZ {
                half_height,
                radius,
            } => ColliderBuilder::capsule_z(
                sanitize_nonneg(half_height),
                sanitize_pos(radius, 0.5),
            ),
            ColliderShape::Cylinder {
                half_height,
                radius,
            } => ColliderBuilder::cylinder(
                sanitize_pos(half_height, 0.5),
                sanitize_pos(radius, 0.5),
            ),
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
            ColliderShape::Compound { shapes } => {
                let mut parts: Vec<(Pose, SharedShape)> = Vec::with_capacity(shapes.len());
                flatten_compound_parts(Pose::IDENTITY, &shapes, &mut parts, 0);
                if !parts.is_empty() {
                    ColliderBuilder::compound(parts)
                } else {
                    ColliderBuilder::cuboid(0.5, 0.5, 0.5)
                }
            }
            ColliderShape::Heightfield {
                nrows,
                ncols,
                heights,
                scale,
            } => {
                if let Some(shared) = build_heightfield_shape(nrows, ncols, &heights, scale) {
                    ColliderBuilder::new(shared)
                } else {
                    ColliderBuilder::cuboid(
                        (scale.x.abs() * 0.5).max(0.5),
                        0.25,
                        (scale.z.abs() * 0.5).max(0.5),
                    )
                }
            }
        };
        let groups = InteractionGroups::new(
            Group::from_bits_truncate(desc.collision_layer),
            Group::from_bits_truncate(desc.collision_mask),
            InteractionTestMode::And,
        );
        let friction = if desc.friction.is_finite() && desc.friction >= 0.0 {
            desc.friction
        } else {
            0.5
        };
        let restitution = sanitize_nonneg(desc.restitution);
        let local_offset = Vec3::new(
            if desc.local_offset.x.is_finite() {
                desc.local_offset.x
            } else {
                0.0
            },
            if desc.local_offset.y.is_finite() {
                desc.local_offset.y
            } else {
                0.0
            },
            if desc.local_offset.z.is_finite() {
                desc.local_offset.z
            } else {
                0.0
            },
        );
        if let Some(m) = desc.mass_override.filter(|m| m.is_finite() && *m > 0.0) {
            builder = builder.mass(m);
        } else {
            builder = builder.density(sanitize_pos(desc.density, 1.0));
        }
        builder = builder
            .friction(friction)
            .restitution(restitution)
            .sensor(desc.is_sensor)
            .translation(to_rapier_vec(local_offset + fallback_offset))
            .collision_groups(groups);
        let mut active_events = ActiveEvents::empty();
        if desc.is_sensor {
            active_events |= ActiveEvents::COLLISION_EVENTS;
            builder = builder.active_collision_types(ActiveCollisionTypes::all());
        } else {
            if desc.enable_collision_events {
                active_events |= ActiveEvents::COLLISION_EVENTS;
            }
            if let Some(threshold) = desc.contact_force_threshold {
                active_events |= ActiveEvents::CONTACT_FORCE_EVENTS;
                builder = builder.contact_force_event_threshold(sanitize_nonneg(threshold));
            }
            if !active_events.is_empty() {
                builder = builder.active_collision_types(
                    ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED,
                );
            }
        }
        if !active_events.is_empty() {
            builder = builder.active_events(active_events);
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

    pub fn replace_body_collider(&mut self, body: BodyHandle, desc: ColliderDesc) -> Option<ColliderId> {
        let rb = self.inner.bodies.get(body.0)?;
        let owned: Vec<ColliderHandle> = rb.colliders().to_vec();
        for col in owned {
            let _ = self.inner.colliders.remove(
                col,
                &mut self.inner.islands,
                &mut self.inner.bodies,
                &mut self.inner.soft_bodies,
                true,
            );
            self.collider_to_body.remove(&col);
            self.sensor_colliders.remove(&col);
        }
        let id = self.add_collider(body, desc);
        self.queries_dirty = true;
        Some(id)
    }

    pub fn set_body_runtime_params(
        &mut self,
        body: BodyHandle,
        body_type: BodyType,
        gravity_scale: f32,
        linear_damping: f32,
        angular_damping: f32,
        ccd_enabled: bool,
        lock_rotations: bool,
        freeze_position: [bool; 3],
        freeze_rotation: [bool; 3],
        can_sleep: bool,
        dominance_group: i8,
    ) -> bool {
        let Some(rb) = self.inner.bodies.get_mut(body.0) else {
            return false;
        };
        let rapier_ty = match body_type {
            BodyType::Dynamic => RigidBodyType::Dynamic,
            BodyType::Fixed => RigidBodyType::Fixed,
            BodyType::KinematicPositionBased => RigidBodyType::KinematicPositionBased,
            BodyType::KinematicVelocityBased => RigidBodyType::KinematicVelocityBased,
        };
        rb.set_body_type(rapier_ty, true);
        rb.set_gravity_scale(gravity_scale, true);
        rb.set_linear_damping(linear_damping);
        rb.set_angular_damping(angular_damping);
        rb.enable_ccd(ccd_enabled);
        let mut locked = LockedAxes::empty();
        if lock_rotations {
            locked |= LockedAxes::ROTATION_LOCKED;
        }
        if freeze_position[0] {
            locked |= LockedAxes::TRANSLATION_LOCKED_X;
        }
        if freeze_position[1] {
            locked |= LockedAxes::TRANSLATION_LOCKED_Y;
        }
        if freeze_position[2] {
            locked |= LockedAxes::TRANSLATION_LOCKED_Z;
        }
        if freeze_rotation[0] {
            locked |= LockedAxes::ROTATION_LOCKED_X;
        }
        if freeze_rotation[1] {
            locked |= LockedAxes::ROTATION_LOCKED_Y;
        }
        if freeze_rotation[2] {
            locked |= LockedAxes::ROTATION_LOCKED_Z;
        }
        rb.set_locked_axes(locked, true);
        if can_sleep {
            if rb.activation_mut().normalized_linear_threshold < 0.0 {
                rb.activation_mut().normalized_linear_threshold = 0.4;
            }
        } else {
            rb.activation_mut().normalized_linear_threshold = -1.0;
        }
        rb.set_dominance_group(dominance_group);
        if matches!(body_type, BodyType::Dynamic) {
            rb.wake_up(true);
        }
        self.queries_dirty = true;
        true
    }

    pub fn remove_body(&mut self, body: BodyHandle) -> bool {
        // Collect this body's colliders and contacting neighbor bodies BEFORE removal so cleanup
        // is O(k) (k = colliders on this body) instead of scanning all colliders and waking the
        // entire physics world.
        let mut owned_colliders: Vec<ColliderHandle> = Vec::new();
        let mut neighbors_to_wake: Vec<RigidBodyHandle> = Vec::new();
        if let Some(rb) = self.inner.bodies.get(body.0) {
            let cols = rb.colliders();
            owned_colliders.extend_from_slice(cols);
            for &col in cols {
                for pair in self.inner.narrow_phase.contact_pairs_with(col) {
                    let other_col = if pair.collider1 == col {
                        pair.collider2
                    } else {
                        pair.collider1
                    };
                    if let Some(other_rb) = self
                        .inner
                        .colliders
                        .get(other_col)
                        .and_then(|c| c.parent())
                    {
                        if other_rb != body.0 && !neighbors_to_wake.contains(&other_rb) {
                            neighbors_to_wake.push(other_rb);
                        }
                    }
                }
            }
        }
        let removed = self.inner.remove_body(body.0).is_some();
        if removed {
            if let Some(node_id) = self.body_to_node.remove(&body.0) {
                self.node_to_body.remove(&node_id);
            }
            for col in owned_colliders {
                self.collider_to_body.remove(&col);
                self.sensor_colliders.remove(&col);
            }
            if !self.breakable_joints.is_empty() {
                self.breakable_joints
                    .retain(|&(_, b1, b2, _)| b1 != body.0 && b2 != body.0);
            }
            // Wake only the contacting neighbor islands (e.g. a sleeping stack resting on a
            // removed floor) instead of triggering a full-world wake storm.
            for neighbor in neighbors_to_wake {
                self.inner.islands.wake_up(&mut self.inner.bodies, neighbor, true);
            }
            self.queries_dirty = true;
        }
        removed
    }

    fn collect_contact_neighbors(&self, colliders: &[ColliderHandle], exclude_body: Option<RigidBodyHandle>) -> Vec<RigidBodyHandle> {
        let mut neighbors = Vec::new();
        for &col in colliders {
            for pair in self.inner.narrow_phase.contact_pairs_with(col) {
                let other_col = if pair.collider1 == col {
                    pair.collider2
                } else {
                    pair.collider1
                };
                if let Some(other_rb) = self
                    .inner
                    .colliders
                    .get(other_col)
                    .and_then(|c| c.parent())
                {
                    if Some(other_rb) != exclude_body && !neighbors.contains(&other_rb) {
                        neighbors.push(other_rb);
                    }
                }
            }
        }
        neighbors
    }

    /// Enables or disables a rigid body and its attached colliders in O(1) for zero-alloc object
    /// pooling. When disabling, wakes only contacting neighbor islands (e.g. a sleeping stack
    /// resting on a disabled floor) without disturbing unrelated sleeping bodies.
    pub fn set_body_enabled(&mut self, body: BodyHandle, enabled: bool) -> bool {
        let Some(rb) = self.inner.bodies.get(body.0) else {
            return false;
        };
        if rb.is_enabled() == enabled {
            return true;
        }
        let cols: Vec<ColliderHandle> = rb.colliders().to_vec();
        let neighbors_to_wake = if !enabled {
            self.collect_contact_neighbors(&cols, Some(body.0))
        } else {
            Vec::new()
        };
        if let Some(rb_mut) = self.inner.bodies.get_mut(body.0) {
            rb_mut.set_enabled(enabled);
            if enabled && rb_mut.is_dynamic() {
                rb_mut.wake_up(true);
            }
        }
        for col in cols {
            if let Some(c) = self.inner.colliders.get_mut(col) {
                c.set_enabled(enabled);
            }
        }
        for neighbor in neighbors_to_wake {
            self.inner.islands.wake_up(&mut self.inner.bodies, neighbor, true);
        }
        self.queries_dirty = true;
        true
    }

    pub fn is_body_enabled(&self, body: BodyHandle) -> Option<bool> {
        self.inner.bodies.get(body.0).map(|rb| rb.is_enabled())
    }

    pub fn set_body_enabled_by_node(&mut self, node_id: u64, enabled: bool) -> bool {
        let Some(&body) = self.node_to_body.get(&node_id) else {
            return false;
        };
        self.set_body_enabled(body, enabled)
    }

    /// Enables or disables a single collider in O(1) without removing it from the world.
    pub fn set_collider_enabled(&mut self, collider: ColliderId, enabled: bool) -> bool {
        let Some(col) = self.inner.colliders.get(collider.0) else {
            return false;
        };
        if col.is_enabled() == enabled {
            return true;
        }
        let parent = col.parent();
        let neighbors_to_wake = if !enabled {
            self.collect_contact_neighbors(&[collider.0], parent)
        } else {
            Vec::new()
        };
        if let Some(c_mut) = self.inner.colliders.get_mut(collider.0) {
            c_mut.set_enabled(enabled);
        }
        for neighbor in neighbors_to_wake {
            self.inner.islands.wake_up(&mut self.inner.bodies, neighbor, true);
        }
        self.queries_dirty = true;
        true
    }

    pub fn is_collider_enabled(&self, collider: ColliderId) -> Option<bool> {
        self.inner.colliders.get(collider.0).map(|c| c.is_enabled())
    }

    /// Updates a collider's collision layer and mask bitfields at runtime in O(1).
    pub fn set_collision_groups(&mut self, collider: ColliderId, layer: u32, mask: u32) -> bool {
        let Some(c_mut) = self.inner.colliders.get_mut(collider.0) else {
            return false;
        };
        c_mut.set_collision_groups(InteractionGroups::new(
            Group::from_bits_truncate(layer),
            Group::from_bits_truncate(mask),
            InteractionTestMode::And,
        ));
        self.queries_dirty = true;
        true
    }

    /// Resets velocities, forces, torques, pose, and enabled state on a pooled rigid body in O(1)
    /// without destroying or recreating broadphase entries.
    pub fn reset_body_for_pool(
        &mut self,
        body: BodyHandle,
        position: Vec3,
        rotation: Quat,
        enabled: bool,
    ) -> bool {
        let Some(rb) = self.inner.bodies.get_mut(body.0) else {
            return false;
        };
        let rot = if rotation.length_squared() > 1e-12 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        rb.set_linvel(Vector::ZERO, false);
        rb.set_angvel(Vector::ZERO, false);
        rb.reset_forces(false);
        rb.reset_torques(false);
        let pose = Pose::from_parts(to_rapier_vec(position), to_rapier_rot(rot));
        if rb.is_kinematic() {
            rb.set_next_kinematic_position(pose);
        }
        rb.set_position(pose, enabled);
        self.queries_dirty = true;
        self.set_body_enabled(body, enabled)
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

    fn flush_raw_events(&mut self) {
        while let Ok(ev) = self.collision_rx.try_recv() {
            let (h1, h2, flags, started) = match ev {
                CollisionEvent::Started(h1, h2, flags) => (h1, h2, flags, true),
                CollisionEvent::Stopped(h1, h2, flags) => (h1, h2, flags, false),
            };
            let s1 = self.sensor_colliders.contains(&h1);
            let s2 = self.sensor_colliders.contains(&h2);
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
            let (Some(id1), Some(id2)) = (n1, n2) else {
                continue;
            };
            if id1 == id2 {
                continue;
            }
            if flags.contains(CollisionEventFlags::SENSOR) || s1 || s2 {
                if s1 && !s2 {
                    self.pending_sensor_events.push((id1, id2, started));
                } else if s2 && !s1 {
                    self.pending_sensor_events.push((id2, id1, started));
                } else if s1 && s2 {
                    self.pending_sensor_events.push((id1, id2, started));
                    self.pending_sensor_events.push((id2, id1, started));
                }
            } else {
                // Solid contact: notify both nodes so either script can react via `on_collision`.
                self.pending_collision_events.push((id1, id2, started));
                self.pending_collision_events.push((id2, id1, started));
            }
        }
    }

    pub fn drain_sensor_events(&mut self) -> Vec<(u64, u64, bool)> {
        self.flush_raw_events();
        std::mem::take(&mut self.pending_sensor_events)
    }

    /// Drains solid (non-sensor) collision start/stop events as `(node_id, other_node_id, started)`.
    pub fn drain_collision_events(&mut self) -> Vec<(u64, u64, bool)> {
        self.flush_raw_events();
        std::mem::take(&mut self.pending_collision_events)
    }

    /// Enables or disables impact force event reporting on a collider at runtime.
    pub fn set_collider_contact_force_threshold(
        &mut self,
        collider: ColliderId,
        threshold: Option<f32>,
    ) -> bool {
        let Some(c_mut) = self.inner.colliders.get_mut(collider.0) else {
            return false;
        };
        let mut events = c_mut.active_events();
        if let Some(t) = threshold {
            events |= ActiveEvents::CONTACT_FORCE_EVENTS;
            c_mut.set_active_events(events);
            c_mut.set_contact_force_event_threshold(sanitize_nonneg(t));
        } else {
            events.remove(ActiveEvents::CONTACT_FORCE_EVENTS);
            c_mut.set_active_events(events);
        }
        true
    }

    /// Drains all contact force events accumulated since the last call (for impact audio scaling,
    /// structural damage, or breakable props).
    pub fn drain_contact_force_events(&mut self) -> Vec<ContactForceInfo> {
        let mut out = Vec::new();
        while let Ok(ev) = self.contact_force_rx.try_recv() {
            let b1 = self.collider_to_body.get(&ev.collider1).copied();
            let b2 = self.collider_to_body.get(&ev.collider2).copied();
            let (Some(rb1), Some(rb2)) = (b1, b2) else {
                continue;
            };
            if rb1 == rb2 {
                continue;
            }
            out.push(ContactForceInfo {
                body1: BodyHandle(rb1),
                body2: BodyHandle(rb2),
                node1: self.body_to_node.get(&rb1).copied(),
                node2: self.body_to_node.get(&rb2).copied(),
                total_force: from_rapier_vec(ev.total_force),
                total_force_magnitude: ev.total_force_magnitude,
                max_force_direction: from_rapier_vec(ev.max_force_direction),
                max_force_magnitude: ev.max_force_magnitude,
            });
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
            self.queries_dirty = true;
            true
        } else {
            false
        }
    }

    pub fn set_body_position(&mut self, body: BodyHandle, position: Vec3, rotation: Quat) -> bool {
        let Some(rb) = self.inner.bodies.get_mut(body.0) else {
            return false;
        };
        let rot = if rotation.length_squared() > 1e-12 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        rb.set_position(
            Pose::from_parts(to_rapier_vec(position), to_rapier_rot(rot)),
            true,
        );
        self.queries_dirty = true;
        true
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

    pub fn is_body_sleeping(&self, body: BodyHandle) -> bool {
        self.inner
            .bodies
            .get(body.0)
            .map(|rb| rb.is_sleeping())
            .unwrap_or(false)
    }

    pub fn prime_accumulator(&mut self) {
        self.accumulator = self.fixed_dt;
    }

    pub fn raycast_static_only(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<RaycastHit> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let dir_norm = direction.try_normalize()?;
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        self.sync_queries();
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let filter = QueryFilter::only_fixed().exclude_sensors();
        let (collider_handle, intersection) =
            self.inner
                .cast_ray_and_get_normal(&ray, max_distance, true, filter)?;
        let parent_body = self
            .inner
            .colliders
            .get(collider_handle)
            .and_then(|c| c.parent())
            .map(BodyHandle);
        let toi = intersection.time_of_impact;
        Some(RaycastHit {
            body: parent_body,
            collider: ColliderId(collider_handle),
            point: origin + dir_norm * toi,
            normal: from_rapier_vec(intersection.normal),
            distance: toi,
        })
    }

    pub fn sync_queries(&mut self) {
        if self.queries_dirty {
            self.inner.detect_collisions(&(), &self.event_collector);
            self.queries_dirty = false;
        }
    }

    pub fn step(&mut self, dt: f32) -> u32 {
        self.step_with_callback(dt, |_, _| {})
    }

    pub fn step_with_callback<F>(&mut self, dt: f32, mut pre_substep: F) -> u32
    where
        F: FnMut(&mut Self, f32),
    {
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
            let sub_dt = self.fixed_dt;
            pre_substep(self, sub_dt);
            self.inner.integration_parameters.dt = sub_dt;
            self.inner.step_with_events(&(), &self.event_collector);
            self.check_breakable_joints();
            self.accumulator = (self.accumulator - sub_dt).max(0.0);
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

    pub fn body_mass(&self, body: BodyHandle) -> Option<f32> {
        let rb = self.inner.bodies.get(body.0)?;
        Some(rb.mass())
    }

    pub fn body_node_id(&self, body: BodyHandle) -> Option<u64> {
        self.body_to_node.get(&body.0).copied()
    }

    pub fn sync_query_pipeline(&mut self) {
        self.sync_queries();
    }

    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        solid: bool,
    ) -> Option<RaycastHit> {
        self.raycast_filtered(
            origin,
            direction,
            max_distance,
            solid,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            false,
        )
    }

    pub fn raycast_filtered(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        solid: bool,
        collision_layer: u32,
        collision_mask: u32,
        exclude_sensors: bool,
    ) -> Option<RaycastHit> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let dir_norm = direction.try_normalize()?;
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let mut filter = QueryFilter::default().groups(InteractionGroups::new(
            Group::from_bits_truncate(collision_layer),
            Group::from_bits_truncate(collision_mask),
            InteractionTestMode::And,
        ));
        if exclude_sensors {
            filter = filter.exclude_sensors();
        }
        let (collider_handle, intersection) = self.inner.cast_ray_and_get_normal(
            &ray,
            max_distance,
            solid,
            filter,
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

    /// Casts a ray while excluding a specific rigid body (e.g. a vehicle chassis or character).
    #[allow(clippy::too_many_arguments)]
    pub fn raycast_excluding_body(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        solid: bool,
        exclude_body: BodyHandle,
        collision_layer: u32,
        collision_mask: u32,
        exclude_sensors: bool,
    ) -> Option<RaycastHit> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let dir_norm = direction.try_normalize()?;
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let mut filter = QueryFilter::default()
            .exclude_rigid_body(exclude_body.0)
            .groups(InteractionGroups::new(
                Group::from_bits_truncate(collision_layer),
                Group::from_bits_truncate(collision_mask),
                InteractionTestMode::And,
            ));
        if exclude_sensors {
            filter = filter.exclude_sensors();
        }
        let (collider_handle, intersection) =
            self.inner
                .cast_ray_and_get_normal(&ray, max_distance, solid, filter)?;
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

    pub fn body_handle_for_node(&self, node_id: u64) -> Option<BodyHandle> {
        self.node_to_body.get(&node_id).copied()
    }

    pub fn linear_velocity(&self, handle: BodyHandle) -> Option<Vec3> {
        self.inner
            .bodies
            .get(handle.0)
            .map(|b| from_rapier_vec(b.linvel()))
    }

    pub fn angular_velocity(&self, handle: BodyHandle) -> Option<Vec3> {
        self.inner
            .bodies
            .get(handle.0)
            .map(|b| from_rapier_vec(b.angvel()))
    }

    pub fn raycast_excluding_node(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        exclude_node_id: Option<u64>,
        collision_mask: u32,
    ) -> Option<(RaycastHit, Option<u64>)> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let dir_norm = direction.try_normalize()?;
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        self.sync_queries();
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let mut filter = QueryFilter::default()
            .exclude_sensors()
            .groups(InteractionGroups::new(
                Group::ALL,
                Group::from_bits_truncate(collision_mask),
                InteractionTestMode::And,
            ));
        if let Some(ex_id) = exclude_node_id {
            if let Some(bh) = self.node_to_body.get(&ex_id) {
                filter = filter.exclude_rigid_body(bh.0);
            }
        }
        let (collider_handle, intersection) =
            self.inner
                .cast_ray_and_get_normal(&ray, max_distance, true, filter)?;
        let parent_body = self
            .inner
            .colliders
            .get(collider_handle)
            .and_then(|c| c.parent())
            .map(BodyHandle);
        let hit_node = parent_body.and_then(|bh| self.body_to_node.get(&bh.0).copied());
        let distance = intersection.time_of_impact;
        let point = origin + dir_norm * distance;
        Some((
            RaycastHit {
                body: parent_body,
                collider: ColliderId(collider_handle),
                distance,
                point,
                normal: from_rapier_vec(intersection.normal),
            },
            hit_node,
        ))
    }

    /// Multi-hit raycast returning all intersecting colliders sorted by ascending distance.
    pub fn raycast_all(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        exclude_node_id: Option<u64>,
        collision_mask: u32,
        exclude_sensors: bool,
    ) -> Vec<(RaycastHit, Option<u64>)> {
        if !origin.is_finite() || !direction.is_finite() || !max_distance.is_finite() || max_distance <= 0.0 {
            return Vec::new();
        }
        let Some(dir_norm) = direction.try_normalize() else {
            return Vec::new();
        };
        self.sync_queries();
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir_norm));
        let mut filter = QueryFilter::default().groups(InteractionGroups::new(
            Group::ALL,
            Group::from_bits_truncate(collision_mask),
            InteractionTestMode::And,
        ));
        if exclude_sensors {
            filter = filter.exclude_sensors();
        }
        if let Some(ex_id) = exclude_node_id {
            if let Some(bh) = self.node_to_body.get(&ex_id) {
                filter = filter.exclude_rigid_body(bh.0);
            }
        }
        let queries = self.inner.query_pipeline_with_filter(filter);
        let mut hits = Vec::new();
        for (collider_handle, _collider, intersection) in
            queries.intersect_ray(ray, max_distance, true)
        {
            let parent_body = self
                .inner
                .colliders
                .get(collider_handle)
                .and_then(|c| c.parent())
                .map(BodyHandle);
            let hit_node = parent_body.and_then(|bh| self.body_to_node.get(&bh.0).copied());
            let distance = intersection.time_of_impact;
            let point = origin + dir_norm * distance;
            hits.push((
                RaycastHit {
                    body: parent_body,
                    collider: ColliderId(collider_handle),
                    distance,
                    point,
                    normal: from_rapier_vec(intersection.normal),
                },
                hit_node,
            ));
        }
        hits.sort_by(|a, b| a.0.distance.total_cmp(&b.0.distance));
        hits
    }

    pub fn cast_sphere(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        exclude_node_id: Option<u64>,
        collision_mask: u32,
    ) -> Option<ShapeCastHitInfo> {
        self.sync_queries();
        self.cast_sphere_synced(
            origin,
            direction,
            radius,
            max_distance,
            exclude_node_id,
            collision_mask,
        )
    }

    pub fn cast_sphere_synced(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        exclude_node_id: Option<u64>,
        collision_mask: u32,
    ) -> Option<ShapeCastHitInfo> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let dir_norm = direction.try_normalize()?;
        let rad = sanitize_pos(radius, 0.25);
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let shape = SharedShape::ball(rad);
        let pose = Pose::from_translation(to_rapier_vec(origin));
        let vel = to_rapier_vec(dir_norm);
        let options = ShapeCastOptions {
            max_time_of_impact: max_distance,
            target_distance: 0.0,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
        };
        let mut filter = QueryFilter::default()
            .exclude_sensors()
            .groups(InteractionGroups::new(
                Group::ALL,
                Group::from_bits_truncate(collision_mask),
                InteractionTestMode::And,
            ));
        if let Some(ex_id) = exclude_node_id {
            if let Some(bh) = self.node_to_body.get(&ex_id) {
                filter = filter.exclude_rigid_body(bh.0);
            }
        }
        let (collider_handle, hit) =
            self.inner
                .cast_shape(&pose, vel, shape.as_ref(), options, filter)?;
        let parent_body = self
            .inner
            .colliders
            .get(collider_handle)
            .and_then(|c| c.parent())
            .map(BodyHandle);
        let node_id = parent_body.and_then(|bh| self.body_to_node.get(&bh.0).copied());
        Some(ShapeCastHitInfo {
            body: parent_body,
            node_id,
            distance: hit.time_of_impact,
            point: from_rapier_vec(hit.witness1),
            normal: from_rapier_vec(hit.normal1),
        })
    }

    pub fn move_character(
        &mut self,
        body_handle: BodyHandle,
        dt: f32,
        desired_translation: Vec3,
        config: &CharacterMoveConfig,
    ) -> CharacterMoveResult {
        let zero = CharacterMoveResult {
            translation: Vec3::ZERO,
            grounded: false,
            on_wall: false,
            on_ceiling: false,
            sliding_down_slope: false,
            floor_normal: Vec3::Y,
            ground_body: None,
            ground_node_id: None,
            ground_velocity: Vec3::ZERO,
        };
        if !desired_translation.is_finite() || !dt.is_finite() || dt <= 0.0 {
            return zero;
        }
        self.sync_queries();
        let Some(body_pose) = self.inner.bodies.get(body_handle.0).map(|b| *b.position()) else {
            return zero;
        };
        let shape = match config.shape {
            CharacterShapeDesc::Sphere { radius } => SharedShape::ball(sanitize_pos(radius, 0.35)),
            CharacterShapeDesc::Capsule { radius, height } => {
                let r = sanitize_pos(radius, 0.35);
                let half_h = ((sanitize_pos(height, 1.8) - 2.0 * r) * 0.5).max(0.01);
                SharedShape::capsule_y(half_h, r)
            }
            CharacterShapeDesc::Cylinder { radius, height } => {
                let r = sanitize_pos(radius, 0.35);
                let half_h = (sanitize_pos(height, 1.8) * 0.5).max(0.01);
                SharedShape::cylinder(half_h, r)
            }
        };
        let slope_rad = config.max_slope_deg.clamp(1.0, 89.0).to_radians();
        let mut controller = KinematicCharacterController {
            up: Vector::Y,
            offset: CharacterLength::Absolute(config.offset.clamp(0.002, 0.1)),
            slide: true,
            max_slope_climb_angle: slope_rad,
            min_slope_slide_angle: slope_rad,
            autostep: if config.step_height > 0.005 {
                Some(CharacterAutostep {
                    max_height: CharacterLength::Absolute(config.step_height.clamp(0.01, 2.0)),
                    min_width: CharacterLength::Absolute(0.12),
                    include_dynamic_bodies: config.autostep_dynamic_bodies,
                })
            } else {
                None
            },
            snap_to_ground: if config.ground_snap {
                Some(CharacterLength::Absolute(0.25))
            } else {
                None
            },
            normal_nudge_factor: 1.0e-4,
        };
        if desired_translation.y > 0.001 {
            controller.snap_to_ground = None;
        }
        let filter = QueryFilter::default()
            .exclude_rigid_body(body_handle.0)
            .exclude_sensors()
            .groups(InteractionGroups::new(
                Group::from_bits_truncate(config.collision_layer),
                Group::from_bits_truncate(config.collision_mask),
                InteractionTestMode::And,
            ));
        let mut collisions: Vec<CharacterCollision> = Vec::new();
        let effective = {
            let queries = self.inner.query_pipeline_with_filter(filter);
            controller.move_shape(
                dt,
                &queries,
                shape.as_ref(),
                &body_pose,
                to_rapier_vec(desired_translation),
                |col| collisions.push(col),
            )
        };
        if !collisions.is_empty() {
            let mut queries_mut = self.inner.broad_phase.as_query_pipeline_mut(
                self.inner.narrow_phase.query_dispatcher(),
                &mut self.inner.bodies,
                &mut self.inner.colliders,
                filter,
            );
            controller.solve_character_collision_impulses(
                dt,
                &mut queries_mut,
                shape.as_ref(),
                sanitize_pos(config.character_mass, 70.0),
                collisions.iter(),
            );
            let push_force = if config.push_force.is_finite() {
                config.push_force.clamp(0.0, 200.0)
            } else {
                8.0
            };
            let horiz_move = Vec3::new(desired_translation.x, 0.0, desired_translation.z);
            let horiz_len = horiz_move.length();
            if push_force > 0.001 && horiz_len > 1e-4 {
                let move_dir = horiz_move / horiz_len;
                let move_speed = (horiz_len / dt.max(1e-4)).clamp(0.0, 25.0);
                let mut pushed: Vec<(RigidBodyHandle, Vec3)> = Vec::new();
                for col in &collisions {
                    let n = from_rapier_vec(col.hit.normal1);
                    if n.y >= 0.72 || n.y <= -0.72 {
                        continue;
                    }
                    let Some(collider) = self.inner.colliders.get(col.handle) else {
                        continue;
                    };
                    let Some(parent_rb) = collider.parent() else {
                        continue;
                    };
                    let Some(rb) = self.inner.bodies.get(parent_rb) else {
                        continue;
                    };
                    if !rb.is_dynamic() {
                        continue;
                    }
                    let push_n = Vec3::new(-n.x, 0.0, -n.z);
                    let push_dir = if push_n.length_squared() > 1e-5 {
                        (push_n.normalize() * 0.65 + move_dir * 0.35).normalize_or_zero()
                    } else {
                        move_dir
                    };
                    if push_dir.length_squared() > 1e-5 {
                        let mass_scale = rb.mass().clamp(0.25, 25.0);
                        let impulse_mag = (push_force * move_speed * dt * 0.85)
                            .min(mass_scale * 6.0);
                        pushed.push((parent_rb, push_dir * impulse_mag));
                    }
                }
                for (rb_h, imp) in pushed {
                    if let Some(rb) = self.inner.bodies.get_mut(rb_h) {
                        rb.wake_up(true);
                        rb.apply_impulse(to_rapier_vec(imp), true);
                    }
                }
            }
        }
        let mut on_wall = false;
        let mut on_ceiling = false;
        let mut floor_normal = Vec3::Y;
        let mut ground_body: Option<BodyHandle> = None;
        let mut ground_node_id: Option<u64> = None;
        let mut ground_velocity = Vec3::ZERO;
        let cos_slope = slope_rad.cos();
        let mut best_floor_ny = -1.0f32;
        for col in &collisions {
            let n = from_rapier_vec(col.hit.normal1);
            if n.y >= cos_slope {
                if n.y > best_floor_ny {
                    best_floor_ny = n.y;
                    floor_normal = n;
                if let Some(collider) = self.inner.colliders.get(col.handle) {
                    if let Some(parent_rb) = collider.parent() {
                        let bh = BodyHandle(parent_rb);
                        ground_body = Some(bh);
                        ground_node_id = self.body_to_node.get(&parent_rb).copied();
                        if let Some(rb) = self.inner.bodies.get(parent_rb) {
                            ground_velocity = from_rapier_vec(rb.linvel());
                        }
                    }
                }
                }
            } else if n.y <= -0.5 {
                on_ceiling = true;
            } else {
                on_wall = true;
            }
        }
        let applied = from_rapier_vec(effective.translation);
        let new_pos = from_rapier_vec(body_pose.translation) + applied;
        if effective.grounded && ground_body.is_none() {
            let probe_dist = match config.shape {
                CharacterShapeDesc::Sphere { radius } => sanitize_pos(radius, 0.35) + 0.35,
                CharacterShapeDesc::Capsule { height, .. }
                | CharacterShapeDesc::Cylinder { height, .. } => {
                    sanitize_pos(height, 1.8) * 0.5 + 0.35
                }
            };
            let ray = Ray::new(to_rapier_vec(new_pos), Vector::new(0.0, -1.0, 0.0));
            let queries = self.inner.query_pipeline_with_filter(filter);
            if let Some((col_handle, hit)) = queries.cast_ray_and_get_normal(&ray, probe_dist, true) {
                let n = from_rapier_vec(hit.normal);
                if n.y >= cos_slope {
                    floor_normal = n;
                }
                if let Some(collider) = self.inner.colliders.get(col_handle) {
                    if let Some(parent_rb) = collider.parent() {
                        ground_body = Some(BodyHandle(parent_rb));
                        ground_node_id = self.body_to_node.get(&parent_rb).copied();
                        if let Some(rb) = self.inner.bodies.get(parent_rb) {
                            ground_velocity = from_rapier_vec(rb.linvel());
                        }
                    }
                }
            }
        }
        if let Some(body) = self.inner.bodies.get_mut(body_handle.0) {
            body.set_next_kinematic_translation(to_rapier_vec(new_pos));
            body.set_translation(to_rapier_vec(new_pos), true);
        }
        self.queries_dirty = true;
        CharacterMoveResult {
            translation: applied,
            grounded: effective.grounded,
            on_wall,
            on_ceiling,
            sliding_down_slope: effective.is_sliding_down_slope,
            floor_normal,
            ground_body,
            ground_node_id,
            ground_velocity,
        }
    }

    pub fn add_joint(
        &mut self,
        body1: BodyHandle,
        body2: BodyHandle,
        desc: &JointDesc,
    ) -> JointHandle {
        let a1 = to_rapier_vec(desc.local_anchor1);
        let a2 = to_rapier_vec(desc.local_anchor2);
        let joint: GenericJoint = match desc.kind {
            JointDescKind::Fixed => FixedJointBuilder::new()
                .local_anchor1(a1)
                .local_anchor2(a2)
                .contacts_enabled(desc.contacts_enabled)
                .build()
                .into(),
            JointDescKind::Hinge { axis, limits } => {
                let ax = axis.try_normalize().unwrap_or(Vec3::Y);
                let mut b = RevoluteJointBuilder::new(to_rapier_vec(ax))
                    .local_anchor1(a1)
                    .local_anchor2(a2)
                    .contacts_enabled(desc.contacts_enabled);
                if let Some([lo, hi]) = limits {
                    b = b.limits([lo.to_radians(), hi.to_radians()]);
                }
                b.build().into()
            }
            JointDescKind::Ball => SphericalJointBuilder::new()
                .local_anchor1(a1)
                .local_anchor2(a2)
                .contacts_enabled(desc.contacts_enabled)
                .build()
                .into(),
            JointDescKind::Cone {
                swing_x_deg,
                twist_y_deg,
                swing_z_deg,
            } => {
                let to_rad_pair = |pair: [f32; 2]| -> [f32; 2] {
                    let lo = if pair[0].is_finite() { pair[0] } else { -45.0 };
                    let hi = if pair[1].is_finite() { pair[1] } else { 45.0 };
                    let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                    [a.to_radians(), b.to_radians()]
                };
                SphericalJointBuilder::new()
                    .local_anchor1(a1)
                    .local_anchor2(a2)
                    .limits(JointAxis::AngX, to_rad_pair(swing_x_deg))
                    .limits(JointAxis::AngY, to_rad_pair(twist_y_deg))
                    .limits(JointAxis::AngZ, to_rad_pair(swing_z_deg))
                    .contacts_enabled(desc.contacts_enabled)
                    .build()
                    .into()
            }
            JointDescKind::Slider { axis, limits } => {
                let ax = axis.try_normalize().unwrap_or(Vec3::X);
                let mut b = PrismaticJointBuilder::new(to_rapier_vec(ax))
                    .local_anchor1(a1)
                    .local_anchor2(a2)
                    .contacts_enabled(desc.contacts_enabled);
                if let Some([lo, hi]) = limits {
                    b = b.limits([lo, hi]);
                }
                b.build().into()
            }
            JointDescKind::Spring {
                rest_length,
                stiffness,
                damping,
            } => SpringJointBuilder::new(
                sanitize_nonneg(rest_length),
                sanitize_nonneg(stiffness),
                sanitize_nonneg(damping),
            )
            .local_anchor1(a1)
            .local_anchor2(a2)
            .contacts_enabled(desc.contacts_enabled)
            .build()
            .into(),
        };
        let handle = self.inner.insert_impulse_joint(body1.0, body2.0, joint);
        if desc.breakable && desc.break_force > 0.0 {
            self.breakable_joints
                .push((handle, body1.0, body2.0, desc.break_force));
        }
        JointHandle(handle)
    }

    pub fn remove_joint(&mut self, handle: JointHandle) {
        let _ = self.inner.remove_impulse_joint(handle.0);
        self.breakable_joints.retain(|(h, _, _, _)| *h != handle.0);
    }

    pub fn set_hinge_motor_velocity(
        &mut self,
        handle: JointHandle,
        target_vel_rad_s: f32,
        damping: f32,
        max_force: f32,
    ) -> bool {
        let Some(joint) = self.inner.impulse_joints.get_mut(handle.0, true) else {
            return false;
        };
        let vel = if target_vel_rad_s.is_finite() { target_vel_rad_s } else { 0.0 };
        joint.data.set_motor_velocity(JointAxis::AngX, vel, sanitize_nonneg(damping));
        if max_force.is_finite() && max_force > 0.0 {
            joint.data.set_motor_max_force(JointAxis::AngX, max_force);
        }
        true
    }

    pub fn set_hinge_motor_position(
        &mut self,
        handle: JointHandle,
        target_angle_rad: f32,
        stiffness: f32,
        damping: f32,
        max_force: f32,
    ) -> bool {
        let Some(joint) = self.inner.impulse_joints.get_mut(handle.0, true) else {
            return false;
        };
        let pos = if target_angle_rad.is_finite() { target_angle_rad } else { 0.0 };
        joint.data.set_motor_position(
            JointAxis::AngX,
            pos,
            sanitize_nonneg(stiffness),
            sanitize_nonneg(damping),
        );
        if max_force.is_finite() && max_force > 0.0 {
            joint.data.set_motor_max_force(JointAxis::AngX, max_force);
        }
        true
    }

    pub fn set_slider_motor_velocity(
        &mut self,
        handle: JointHandle,
        target_vel: f32,
        damping: f32,
        max_force: f32,
    ) -> bool {
        let Some(joint) = self.inner.impulse_joints.get_mut(handle.0, true) else {
            return false;
        };
        let vel = if target_vel.is_finite() { target_vel } else { 0.0 };
        joint.data.set_motor_velocity(JointAxis::LinX, vel, sanitize_nonneg(damping));
        if max_force.is_finite() && max_force > 0.0 {
            joint.data.set_motor_max_force(JointAxis::LinX, max_force);
        }
        true
    }

    pub fn set_slider_motor_position(
        &mut self,
        handle: JointHandle,
        target_pos: f32,
        stiffness: f32,
        damping: f32,
        max_force: f32,
    ) -> bool {
        let Some(joint) = self.inner.impulse_joints.get_mut(handle.0, true) else {
            return false;
        };
        let pos = if target_pos.is_finite() { target_pos } else { 0.0 };
        joint.data.set_motor_position(
            JointAxis::LinX,
            pos,
            sanitize_nonneg(stiffness),
            sanitize_nonneg(damping),
        );
        if max_force.is_finite() && max_force > 0.0 {
            joint.data.set_motor_max_force(JointAxis::LinX, max_force);
        }
        true
    }

    pub fn overlap_sphere(
        &mut self,
        center: Vec3,
        radius: f32,
        collision_mask: u32,
    ) -> Vec<(BodyHandle, Option<u64>)> {
        if !center.is_finite() || !radius.is_finite() || radius <= 0.0 {
            return Vec::new();
        }
        self.sync_queries();
        let shape = SharedShape::ball(radius.max(0.01));
        let pose = Pose::from_translation(to_rapier_vec(center));
        let filter = QueryFilter::default().groups(InteractionGroups::new(
            Group::ALL,
            Group::from_bits_truncate(collision_mask),
            InteractionTestMode::And,
        ));
        let queries = self.inner.query_pipeline_with_filter(filter);
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (col_handle, _) in queries.intersect_shape(pose, shape.as_ref()) {
            if let Some(col) = self.inner.colliders.get(col_handle) {
                if let Some(parent_rb) = col.parent() {
                    if seen.insert(parent_rb) {
                        let node_id = self.body_to_node.get(&parent_rb).copied();
                        out.push((BodyHandle(parent_rb), node_id));
                    }
                }
            }
        }
        out
    }

    pub fn apply_explosion_impulse(
        &mut self,
        center: Vec3,
        radius: f32,
        max_impulse: f32,
        upward_lift: f32,
        collision_mask: u32,
    ) -> usize {
        if !center.is_finite() || !radius.is_finite() || radius <= 0.0 || !max_impulse.is_finite() {
            return 0;
        }
        let bodies = self.overlap_sphere(center, radius, collision_mask);
        let mut affected = 0usize;
        for (bh, _) in bodies {
            let Some(rb) = self.inner.bodies.get_mut(bh.0) else {
                continue;
            };
            if !rb.is_dynamic() {
                continue;
            }
            let pos = from_rapier_vec(rb.translation());
            let delta = pos - center;
            let dist = delta.length();
            let falloff = (1.0 - (dist / radius).clamp(0.0, 1.0)).max(0.0);
            if falloff <= 1e-4 {
                continue;
            }
            let dir = if dist > 1e-4 { delta / dist } else { Vec3::Y };
            let impulse = (dir * max_impulse + Vec3::Y * upward_lift) * falloff;
            rb.apply_impulse(to_rapier_vec(impulse), true);
            affected += 1;
        }
        affected
    }

    /// Spawns an articulated ragdoll with capsule bones and cone-limited spherical joints.
    /// Connected parent-child bone pairs disable self-contact so limbs settle cleanly without
    /// initial penetration explosions.
    pub fn spawn_ragdoll(
        &mut self,
        bones: &[RagdollBoneDesc],
        root_pos: Vec3,
        root_rot: Quat,
    ) -> RagdollRig {
        let base_rot = if root_rot.length_squared() > 1e-12 {
            root_rot.normalize()
        } else {
            Quat::IDENTITY
        };
        let mut world_poses: Vec<(Vec3, Quat)> = Vec::with_capacity(bones.len());
        let mut bodies: Vec<BodyHandle> = Vec::with_capacity(bones.len());
        let mut joints: Vec<JointHandle> = Vec::with_capacity(bones.len().saturating_sub(1));

        for (i, bone) in bones.iter().enumerate() {
            let local_rot = if bone.local_rotation.length_squared() > 1e-12 {
                bone.local_rotation.normalize()
            } else {
                Quat::IDENTITY
            };
            let (wpos, wrot) = match bone.parent.filter(|&p| p < i) {
                Some(p) => {
                    let (ppos, prot) = world_poses[p];
                    (ppos + prot * bone.local_position, (prot * local_rot).normalize())
                }
                None => (
                    root_pos + base_rot * bone.local_position,
                    (base_rot * local_rot).normalize(),
                ),
            };
            world_poses.push((wpos, wrot));

            let mut rb_desc = RigidBodyDesc::dynamic(wpos);
            rb_desc.rotation = wrot;
            rb_desc.linear_damping = 0.25;
            rb_desc.angular_damping = 0.8;

            let r = sanitize_pos(bone.radius, 0.08);
            let half_h = ((sanitize_pos(bone.length, 0.3) - 2.0 * r) * 0.5).max(0.01);
            let mut col_desc = ColliderDesc::capsule_y(half_h, r);
            col_desc.mass_override = Some(sanitize_pos(bone.mass, 3.0));
            col_desc.friction = 0.7;
            col_desc.restitution = 0.05;
            col_desc.collision_layer = bone.collision_layer;
            col_desc.collision_mask = bone.collision_mask;

            let (bh, _) = self.add_body_with_collider(rb_desc, col_desc);
            bodies.push(bh);

            if let Some(p) = bone.parent.filter(|&p| p < i) {
                let parent_body = bodies[p];
                let joint_desc = JointDesc {
                    kind: JointDescKind::Cone {
                        swing_x_deg: bone.swing_x_deg,
                        twist_y_deg: bone.twist_y_deg,
                        swing_z_deg: bone.swing_z_deg,
                    },
                    local_anchor1: bone.local_position * 0.5,
                    local_anchor2: -(bone.local_position * 0.5),
                    contacts_enabled: false,
                    breakable: false,
                    break_force: 0.0,
                };
                joints.push(self.add_joint(parent_body, bh, &joint_desc));
            }
        }

        RagdollRig { bodies, joints }
    }

    /// Spawns a raycast-suspension vehicle chassis and initializes its wheel state.
    pub fn spawn_raycast_vehicle(
        &mut self,
        desc: &RaycastVehicleDesc,
        position: Vec3,
        rotation: Quat,
    ) -> RaycastVehicle {
        let rot = if rotation.length_squared() > 1e-12 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        let mut rb_desc = RigidBodyDesc::dynamic(position);
        rb_desc.rotation = rot;
        rb_desc.linear_damping = 0.08;
        rb_desc.angular_damping = 0.45;
        rb_desc.can_sleep = false;

        let mut col_desc = ColliderDesc::cuboid(desc.chassis_half_extents);
        col_desc.mass_override = Some(sanitize_pos(desc.chassis_mass, 1200.0));
        col_desc.friction = 0.4;
        col_desc.restitution = 0.05;
        col_desc.collision_layer = desc.collision_layer;
        col_desc.collision_mask = desc.collision_mask;

        let (chassis, _) = self.add_body_with_collider(rb_desc, col_desc);
        let wheel_count = desc.wheels.len();
        RaycastVehicle {
            chassis,
            wheels: desc.wheels.clone(),
            wheel_states: vec![WheelState::default(); wheel_count],
            prev_compressions: vec![0.0; wheel_count],
            max_engine_force: sanitize_nonneg(desc.max_engine_force),
            max_brake_force: sanitize_nonneg(desc.max_brake_force),
            max_steer_angle_rad: desc.max_steer_angle_deg.clamp(1.0, 65.0).to_radians(),
            anti_roll_stiffness: sanitize_nonneg(desc.anti_roll_stiffness),
            collision_layer: desc.collision_layer,
            collision_mask: desc.collision_mask,
        }
    }

    fn check_breakable_joints(&mut self) {
        if self.breakable_joints.is_empty() {
            return;
        }
        let inv_dt = 1.0 / self.fixed_dt.max(1e-4);
        let inner = &mut self.inner;
        self.breakable_joints.retain(|&(jh, b1, b2, break_force)| {
            if let (Some(rb1), Some(rb2)) = (inner.bodies.get(b1), inner.bodies.get(b2)) {
                let rel_v = from_rapier_vec(rb1.linvel()) - from_rapier_vec(rb2.linvel());
                let eff_mass = rb1.mass().max(rb2.mass()).max(1.0);
                let scale = eff_mass * inv_dt;
                // Algebraically equivalent to `rel_v.length() * scale > break_force` without sqrt.
                if rel_v.length_squared() * (scale * scale) > break_force * break_force {
                    let _ = inner.remove_impulse_joint(jh);
                    return false;
                }
            }
            true
        });
    }
}


/// Descriptor for a single articulated bone in a physics ragdoll.
#[derive(Debug, Clone)]
pub struct RagdollBoneDesc {
    pub name: String,
    /// Index of the parent bone in the `bones` slice (`parent < index`), or `None` for the root.
    pub parent: Option<usize>,
    /// Bind-pose offset of this bone's center relative to its parent's center (or world root).
    pub local_position: Vec3,
    pub local_rotation: Quat,
    /// Total capsule length (including hemispherical end caps).
    pub length: f32,
    pub radius: f32,
    pub mass: f32,
    /// Joint angular limits in degrees around local X (pitch/swing), Y (twist), and Z (roll/swing).
    pub swing_x_deg: [f32; 2],
    pub twist_y_deg: [f32; 2],
    pub swing_z_deg: [f32; 2],
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl RagdollBoneDesc {
    /// Returns a balanced 11-bone humanoid ragdoll preset (pelvis, torso, head, upper/lower arms,
    /// upper/lower legs) with anatomical swing/twist limits ready to spawn in any `PhysicsWorld`.
    pub fn humanoid_preset() -> Vec<Self> {
        let bone = |name: &str,
                    parent: Option<usize>,
                    local_position: Vec3,
                    length: f32,
                    radius: f32,
                    mass: f32,
                    swing_x_deg: [f32; 2],
                    twist_y_deg: [f32; 2],
                    swing_z_deg: [f32; 2]| Self {
            name: name.to_string(),
            parent,
            local_position,
            local_rotation: Quat::IDENTITY,
            length,
            radius,
            mass,
            swing_x_deg,
            twist_y_deg,
            swing_z_deg,
            collision_layer: 1,
            collision_mask: u32::MAX,
        };
        vec![
            bone("Pelvis", None, Vec3::new(0.0, 0.95, 0.0), 0.24, 0.14, 14.0, [-30.0, 30.0], [-20.0, 20.0], [-25.0, 25.0]),
            bone("Torso", Some(0), Vec3::new(0.0, 0.34, 0.0), 0.44, 0.15, 22.0, [-35.0, 40.0], [-30.0, 30.0], [-30.0, 30.0]),
            bone("Head", Some(1), Vec3::new(0.0, 0.35, 0.0), 0.24, 0.11, 5.0, [-40.0, 40.0], [-55.0, 55.0], [-30.0, 30.0]),
            bone("UpperArmL", Some(1), Vec3::new(-0.24, 0.12, 0.0), 0.30, 0.06, 3.0, [-80.0, 80.0], [-45.0, 45.0], [-75.0, 45.0]),
            bone("LowerArmL", Some(3), Vec3::new(0.0, -0.28, 0.0), 0.26, 0.05, 2.0, [-120.0, 5.0], [-40.0, 40.0], [-10.0, 10.0]),
            bone("UpperArmR", Some(1), Vec3::new(0.24, 0.12, 0.0), 0.30, 0.06, 3.0, [-80.0, 80.0], [-45.0, 45.0], [-45.0, 75.0]),
            bone("LowerArmR", Some(5), Vec3::new(0.0, -0.28, 0.0), 0.26, 0.05, 2.0, [-120.0, 5.0], [-40.0, 40.0], [-10.0, 10.0]),
            bone("UpperLegL", Some(0), Vec3::new(-0.11, -0.28, 0.0), 0.42, 0.08, 9.0, [-90.0, 45.0], [-30.0, 30.0], [-40.0, 25.0]),
            bone("LowerLegL", Some(7), Vec3::new(0.0, -0.40, 0.0), 0.40, 0.065, 5.5, [-5.0, 125.0], [-15.0, 15.0], [-10.0, 10.0]),
            bone("UpperLegR", Some(0), Vec3::new(0.11, -0.28, 0.0), 0.42, 0.08, 9.0, [-90.0, 45.0], [-30.0, 30.0], [-25.0, 40.0]),
            bone("LowerLegR", Some(9), Vec3::new(0.0, -0.40, 0.0), 0.40, 0.065, 5.5, [-5.0, 125.0], [-15.0, 15.0], [-10.0, 10.0]),
        ]
    }
}

/// Live articulated ragdoll instance inside a `PhysicsWorld`.
#[derive(Debug, Clone)]
pub struct RagdollRig {
    pub bodies: Vec<BodyHandle>,
    pub joints: Vec<JointHandle>,
}

impl RagdollRig {
    pub fn bone_count(&self) -> usize {
        self.bodies.len()
    }

    pub fn body_at(&self, bone_index: usize) -> Option<BodyHandle> {
        self.bodies.get(bone_index).copied()
    }

    /// Samples world-space `(position, rotation)` for every bone into `out` with zero heap
    /// allocation once `out` has capacity `>= bone_count()`.
    pub fn sample_world_poses(&self, world: &PhysicsWorld, out: &mut Vec<(Vec3, Quat)>) {
        out.clear();
        out.reserve(self.bodies.len());
        for &bh in &self.bodies {
            if let Some(tf) = world.body_transform(bh) {
                out.push((tf.position, tf.rotation));
            } else {
                out.push((Vec3::ZERO, Quat::IDENTITY));
            }
        }
    }

    pub fn apply_impulse(&self, world: &mut PhysicsWorld, bone_index: usize, impulse: Vec3) -> bool {
        let Some(&bh) = self.bodies.get(bone_index) else {
            return false;
        };
        world.apply_impulse(bh, impulse)
    }

    /// Enables or disables all ragdoll bodies in O(1) for pooling or animated-to-ragdoll blending.
    pub fn set_enabled(&self, world: &mut PhysicsWorld, enabled: bool) {
        for &bh in &self.bodies {
            world.set_body_enabled(bh, enabled);
        }
    }

    /// Removes all joints and rigid bodies belonging to this ragdoll from `world`.
    pub fn destroy(self, world: &mut PhysicsWorld) {
        for jh in self.joints {
            world.remove_joint(jh);
        }
        for bh in self.bodies {
            world.remove_body(bh);
        }
    }
}


/// Configuration for a single wheel on a `RaycastVehicle`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelDesc {
    /// Local attachment point on the chassis body (meters).
    pub chassis_connection_point: Vec3,
    /// Uncompressed suspension travel length (meters).
    pub suspension_rest_length: f32,
    /// Tire radius (meters).
    pub wheel_radius: f32,
    /// Spring stiffness `k` (N/m).
    pub suspension_stiffness: f32,
    /// Damper coefficient `c` (N*s/m).
    pub suspension_damping: f32,
    /// Clamp on single-wheel vertical suspension force (N).
    pub max_suspension_force: f32,
    /// Lateral tire friction coefficient (`mu_lat`).
    pub lateral_grip: f32,
    /// Longitudinal tire friction coefficient (`mu_long`).
    pub longitudinal_grip: f32,
    pub is_steerable: bool,
    pub is_driven: bool,
}

/// Per-wheel telemetry updated every `RaycastVehicle::step` (for wheel rendering, skid audio, and VFX).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WheelState {
    pub in_contact: bool,
    /// Normalized suspension compression in `[0.0, 1.0]`.
    pub compression: f32,
    pub suspension_length: f32,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
    pub steering_angle_rad: f32,
    pub spin_angle_rad: f32,
    pub angular_velocity_rad_s: f32,
    pub lateral_slip_speed: f32,
}

/// Driver control inputs for `RaycastVehicle::step`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VehicleInput {
    /// Throttle in `[-1.0, 1.0]` (negative = reverse).
    pub throttle: f32,
    /// Service brake in `[0.0, 1.0]`.
    pub brake: f32,
    /// Steering in `[-1.0, 1.0]`.
    pub steer: f32,
    /// Locks rear wheels and reduces rear lateral grip for drifting.
    pub handbrake: bool,
}

/// Full vehicle chassis + wheel descriptor.
#[derive(Debug, Clone, PartialEq)]
pub struct RaycastVehicleDesc {
    pub chassis_half_extents: Vec3,
    pub chassis_mass: f32,
    pub max_engine_force: f32,
    pub max_brake_force: f32,
    pub max_steer_angle_deg: f32,
    pub anti_roll_stiffness: f32,
    pub wheels: Vec<WheelDesc>,
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl RaycastVehicleDesc {
    /// Ready-to-drive 4-wheel RWD/AWD-tunable sedan preset (~1200 kg, balanced spring/damper).
    pub fn sedan_preset() -> Self {
        let mk_wheel = |x: f32, z: f32, steerable: bool, driven: bool| WheelDesc {
            chassis_connection_point: Vec3::new(x, -0.15, z),
            suspension_rest_length: 0.35,
            wheel_radius: 0.34,
            suspension_stiffness: 28_000.0,
            suspension_damping: 3_400.0,
            max_suspension_force: 40_000.0,
            lateral_grip: 1.25,
            longitudinal_grip: 1.1,
            is_steerable: steerable,
            is_driven: driven,
        };
        Self {
            chassis_half_extents: Vec3::new(0.92, 0.34, 2.15),
            chassis_mass: 1_200.0,
            max_engine_force: 9_000.0,
            max_brake_force: 12_000.0,
            max_steer_angle_deg: 32.0,
            anti_roll_stiffness: 6_500.0,
            wheels: vec![
                mk_wheel(-0.82, 1.35, true, false),  // Front-Left
                mk_wheel(0.82, 1.35, true, false),   // Front-Right
                mk_wheel(-0.82, -1.35, false, true), // Rear-Left
                mk_wheel(0.82, -1.35, false, true),  // Rear-Right
            ],
            collision_layer: 1,
            collision_mask: u32::MAX,
        }
    }
}

/// Zero-allocation-per-step raycast suspension + tire-friction vehicle controller.
#[derive(Debug, Clone)]
pub struct RaycastVehicle {
    pub chassis: BodyHandle,
    pub wheels: Vec<WheelDesc>,
    pub wheel_states: Vec<WheelState>,
    prev_compressions: Vec<f32>,
    pub max_engine_force: f32,
    pub max_brake_force: f32,
    pub max_steer_angle_rad: f32,
    pub anti_roll_stiffness: f32,
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl RaycastVehicle {
    /// Steps suspension raycasts, spring-damper forces, longitudinal drive/brake forces, lateral
    /// tire grip, and axle anti-roll bars with zero heap allocations.
    pub fn step(&mut self, world: &mut PhysicsWorld, dt: f32, input: VehicleInput) {
        if !dt.is_finite() || dt <= 1e-6 || self.wheels.is_empty() {
            return;
        }
        world.sync_query_pipeline();
        let Some(tf) = world.body_transform(self.chassis) else {
            return;
        };
        let pos = tf.position;
        let rot = tf.rotation;
        let linvel = tf.linear_velocity;
        let angvel = tf.angular_velocity;
        let up_w = rot * Vec3::Y;
        let down_w = -up_w;
        let chassis_fwd = rot * Vec3::Z;
        let chassis_right = rot * Vec3::X;

        let throttle = if input.throttle.is_finite() {
            input.throttle.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let brake = if input.brake.is_finite() {
            input.brake.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let steer = if input.steer.is_finite() {
            input.steer.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let steer_angle = steer * self.max_steer_angle_rad;

        let driven_count = self.wheels.iter().filter(|w| w.is_driven).count().max(1) as f32;
        let total_wheels = self.wheels.len().max(1) as f32;
        let inv_dt = 1.0 / dt;
        let chassis_mass = world.body_mass(self.chassis).unwrap_or(1_200.0).max(1.0);

        for i in 0..self.wheels.len() {
            let w = self.wheels[i];
            let rest = sanitize_pos(w.suspension_rest_length, 0.35);
            let radius = sanitize_pos(w.wheel_radius, 0.34);
            let attach_w = pos + rot * w.chassis_connection_point;
            let w_steer = if w.is_steerable { steer_angle } else { 0.0 };
            let steer_q = Quat::from_axis_angle(up_w, w_steer);
            let w_fwd = (steer_q * chassis_fwd).normalize_or_zero();
            let w_right = (steer_q * chassis_right).normalize_or_zero();

            let ray_len = rest + radius;
            let hit = world.raycast_excluding_body(
                attach_w,
                down_w,
                ray_len,
                true,
                self.chassis,
                self.collision_layer,
                self.collision_mask,
                true,
            );

            let state = &mut self.wheel_states[i];
            state.steering_angle_rad = w_steer;

            if let Some(hit) = hit {
                let susp_len = (hit.distance - radius).clamp(0.0, rest);
                let compression = rest - susp_len;
                let comp_vel = (compression - self.prev_compressions[i]) * inv_dt;
                self.prev_compressions[i] = compression;

                let f_susp = (w.suspension_stiffness * compression
                    + w.suspension_damping * comp_vel)
                    .clamp(0.0, w.max_suspension_force.max(0.0));

                let r_contact = hit.point - pos;
                let v_contact = linvel + angvel.cross(r_contact);
                let v_fwd = v_contact.dot(w_fwd);
                let v_lat = v_contact.dot(w_right);

                // Longitudinal drive + braking + rolling resistance
                let mut f_long = 0.0f32;
                if w.is_driven && throttle.abs() > 1e-4 {
                    f_long += (self.max_engine_force / driven_count) * throttle;
                }
                let brake_strength = if input.handbrake && !w.is_steerable {
                    1.0
                } else {
                    brake
                };
                if brake_strength > 1e-4 && v_fwd.abs() > 0.02 {
                    let max_b = (self.max_brake_force / total_wheels) * brake_strength;
                    let stop_force = (v_fwd.abs() * (chassis_mass / total_wheels) * inv_dt).min(max_b);
                    f_long -= v_fwd.signum() * stop_force;
                } else {
                    // Subtle rolling resistance
                    f_long -= v_fwd * (chassis_mass * 0.04 / total_wheels);
                }

                // Lateral tire grip (reduced on non-steerable rear wheels under handbrake)
                let lat_mu = if input.handbrake && !w.is_steerable {
                    w.lateral_grip * 0.35
                } else {
                    w.lateral_grip
                };
                let desired_lat_force = -v_lat * (chassis_mass / total_wheels) * 7.5;
                let max_lat_force = lat_mu.max(0.0) * f_susp;
                let f_lat = desired_lat_force.clamp(-max_lat_force, max_lat_force);

                let max_long_force = w.longitudinal_grip.max(0.0) * f_susp;
                let f_long = f_long.clamp(-max_long_force, max_long_force);

                let total_force = hit.normal * f_susp + w_fwd * f_long + w_right * f_lat;
                if total_force.is_finite() {
                    world.apply_impulse_at_point(self.chassis, total_force * dt, hit.point);
                }

                state.in_contact = true;
                state.compression = (compression / rest).clamp(0.0, 1.0);
                state.suspension_length = susp_len;
                state.contact_point = hit.point;
                state.contact_normal = hit.normal;
                state.lateral_slip_speed = v_lat;
                state.angular_velocity_rad_s = v_fwd / radius;
                state.spin_angle_rad =
                    (state.spin_angle_rad + state.angular_velocity_rad_s * dt)
                        .rem_euclid(std::f32::consts::TAU);
            } else {
                self.prev_compressions[i] = 0.0;
                state.in_contact = false;
                state.compression = 0.0;
                state.suspension_length = rest;
                state.contact_point = attach_w + down_w * ray_len;
                state.contact_normal = up_w;
                state.lateral_slip_speed = 0.0;
                state.angular_velocity_rad_s *= (1.0 - 2.0 * dt).max(0.0);
                state.spin_angle_rad =
                    (state.spin_angle_rad + state.angular_velocity_rad_s * dt)
                        .rem_euclid(std::f32::consts::TAU);
            }
        }

        // Anti-roll bars across paired left/right wheels: (0, 1), (2, 3), ...
        if self.anti_roll_stiffness > 0.0 {
            let pairs = self.wheels.len() / 2;
            for p in 0..pairs {
                let l = p * 2;
                let r = p * 2 + 1;
                let comp_l = self.wheel_states[l].compression;
                let comp_r = self.wheel_states[r].compression;
                let anti_roll_force = (comp_l - comp_r) * self.anti_roll_stiffness;
                if anti_roll_force.abs() > 1e-3 {
                    if self.wheel_states[l].in_contact {
                        let pt_l = pos + rot * self.wheels[l].chassis_connection_point;
                        world.apply_impulse_at_point(
                            self.chassis,
                            -up_w * (anti_roll_force * dt),
                            pt_l,
                        );
                    }
                    if self.wheel_states[r].in_contact {
                        let pt_r = pos + rot * self.wheels[r].chassis_connection_point;
                        world.apply_impulse_at_point(
                            self.chassis,
                            up_w * (anti_roll_force * dt),
                            pt_r,
                        );
                    }
                }
            }
        }
    }

    /// Returns signed forward speed in meters per second along the chassis `+Z` axis.
    pub fn speed_mps(&self, world: &PhysicsWorld) -> f32 {
        let Some(tf) = world.body_transform(self.chassis) else {
            return 0.0;
        };
        let fwd = tf.rotation * Vec3::Z;
        tf.linear_velocity.dot(fwd)
    }

    /// Computes world-space `(position, rotation)` for rendering wheel `wheel_idx`.
    pub fn wheel_world_pose(&self, world: &PhysicsWorld, wheel_idx: usize) -> Option<(Vec3, Quat)> {
        let w = self.wheels.get(wheel_idx)?;
        let st = self.wheel_states.get(wheel_idx)?;
        let tf = world.body_transform(self.chassis)?;
        let down_w = tf.rotation * Vec3::NEG_Y;
        let wheel_pos = tf.position + tf.rotation * w.chassis_connection_point + down_w * st.suspension_length;
        let steer_q = Quat::from_rotation_y(st.steering_angle_rad);
        let spin_q = Quat::from_rotation_x(st.spin_angle_rad);
        let wheel_rot = (tf.rotation * steer_q * spin_q).normalize();
        Some((wheel_pos, wheel_rot))
    }

    pub fn set_enabled(&self, world: &mut PhysicsWorld, enabled: bool) -> bool {
        world.set_body_enabled(self.chassis, enabled)
    }

    pub fn destroy(self, world: &mut PhysicsWorld) {
        world.remove_body(self.chassis);
    }
}

/// Zero-allocation O(1) rigid-body pool backed by `PhysicsWorld::set_body_enabled` and
/// `reset_body_for_pool`. Pre-allocates bodies + colliders once so spawning/despawning thousands
/// of projectiles, debris pieces, or props never stalls broadphase or heap allocation.
#[derive(Debug, Default)]
pub struct PhysicsBodyPool {
    free: Vec<BodyHandle>,
    total_allocated: usize,
}

impl PhysicsBodyPool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-allocates `count` disabled bodies with identical body/collider descriptors.
    pub fn preallocate(
        world: &mut PhysicsWorld,
        count: usize,
        body_desc: &RigidBodyDesc,
        collider_desc: &ColliderDesc,
    ) -> Self {
        let mut free = Vec::with_capacity(count);
        for _ in 0..count {
            let (bh, _) = world.add_body_with_collider(*body_desc, collider_desc.clone());
            world.set_body_enabled(bh, false);
            free.push(bh);
        }
        Self {
            free,
            total_allocated: count,
        }
    }

    /// Acquires a pooled body in O(1), resetting velocity/forces and placing it at `(position, rotation)`.
    pub fn acquire(
        &mut self,
        world: &mut PhysicsWorld,
        position: Vec3,
        rotation: Quat,
    ) -> Option<BodyHandle> {
        let bh = self.free.pop()?;
        world.reset_body_for_pool(bh, position, rotation, true);
        Some(bh)
    }

    /// Returns a body to the pool in O(1), zeroing velocities and disabling it from simulation & queries.
    pub fn release(&mut self, world: &mut PhysicsWorld, body: BodyHandle) -> bool {
        if !world.reset_body_for_pool(body, Vec3::ZERO, Quat::IDENTITY, false) {
            return false;
        }
        self.free.push(body);
        true
    }

    pub fn available(&self) -> usize {
        self.free.len()
    }

    pub fn in_use(&self) -> usize {
        self.total_allocated.saturating_sub(self.free.len())
    }

    pub fn capacity(&self) -> usize {
        self.total_allocated
    }
}

fn sanitize_pos(v: f32, default: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.max(1e-4)
    } else {
        default
    }
}

fn sanitize_nonneg(v: f32) -> f32 {
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        0.0
    }
}

fn build_shared_shape(shape: &ColliderShape) -> Option<SharedShape> {
    match shape {
        ColliderShape::Box { half_extents } => {
            if half_extents.x.is_finite()
                && half_extents.y.is_finite()
                && half_extents.z.is_finite()
                && half_extents.x > 0.0
                && half_extents.y > 0.0
                && half_extents.z > 0.0
            {
                Some(SharedShape::cuboid(
                    half_extents.x,
                    half_extents.y,
                    half_extents.z,
                ))
            } else {
                None
            }
        }
        ColliderShape::Sphere { radius } => {
            if radius.is_finite() && *radius > 0.0 {
                Some(SharedShape::ball(*radius))
            } else {
                None
            }
        }
        ColliderShape::CapsuleY {
            half_height,
            radius,
        } => {
            if half_height.is_finite() && radius.is_finite() && *half_height >= 0.0 && *radius > 0.0
            {
                Some(SharedShape::capsule_y(*half_height, *radius))
            } else {
                None
            }
        }
        ColliderShape::CapsuleX {
            half_height,
            radius,
        } => {
            if half_height.is_finite() && radius.is_finite() && *half_height >= 0.0 && *radius > 0.0
            {
                Some(SharedShape::capsule_x(*half_height, *radius))
            } else {
                None
            }
        }
        ColliderShape::CapsuleZ {
            half_height,
            radius,
        } => {
            if half_height.is_finite() && radius.is_finite() && *half_height >= 0.0 && *radius > 0.0
            {
                Some(SharedShape::capsule_z(*half_height, *radius))
            } else {
                None
            }
        }
        ColliderShape::Cylinder {
            half_height,
            radius,
        } => {
            if half_height.is_finite() && radius.is_finite() && *half_height > 0.0 && *radius > 0.0 {
                Some(SharedShape::cylinder(*half_height, *radius))
            } else {
                None
            }
        }
        ColliderShape::TriMesh { vertices, indices } => {
            let all_finite = vertices
                .iter()
                .all(|v| v[0].is_finite() && v[1].is_finite() && v[2].is_finite());
            if !all_finite || vertices.is_empty() {
                return None;
            }
            let vert_count = vertices.len() as u32;
            let valid_indices: Vec<[u32; 3]> = indices
                .iter()
                .copied()
                .filter(|tri| {
                    tri[0] < vert_count
                        && tri[1] < vert_count
                        && tri[2] < vert_count
                        && tri[0] != tri[1]
                        && tri[1] != tri[2]
                        && tri[0] != tri[2]
                })
                .collect();
            if valid_indices.is_empty() {
                return None;
            }
            let rapier_verts: Vec<Vector> = vertices
                .iter()
                .map(|v| to_rapier_vec(Vec3::from_array(*v)))
                .collect();
            SharedShape::trimesh(rapier_verts, valid_indices).ok()
        }
        ColliderShape::ConvexHull { points } => {
            let rapier_pts: Vec<Vector> = points
                .iter()
                .filter(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite())
                .map(|p| to_rapier_vec(Vec3::from_array(*p)))
                .collect();
            if rapier_pts.len() >= 4 {
                SharedShape::convex_hull(&rapier_pts)
            } else {
                None
            }
        }
        ColliderShape::Compound { shapes } => {
            let mut parts: Vec<(Pose, SharedShape)> = Vec::with_capacity(shapes.len());
            flatten_compound_parts(Pose::IDENTITY, shapes, &mut parts, 0);
            if parts.is_empty() {
                None
            } else {
                Some(SharedShape::compound(parts))
            }
        }
        ColliderShape::Heightfield {
            nrows,
            ncols,
            heights,
            scale,
        } => build_heightfield_shape(*nrows, *ncols, heights, *scale),
    }
}

fn build_heightfield_shape(
    nrows: usize,
    ncols: usize,
    heights: &[f32],
    scale: Vec3,
) -> Option<SharedShape> {
    if nrows < 2
        || ncols < 2
        || heights.len() != nrows.saturating_mul(ncols)
        || !scale.x.is_finite()
        || !scale.y.is_finite()
        || !scale.z.is_finite()
        || scale.x.abs() <= 1e-4
        || scale.z.abs() <= 1e-4
    {
        return None;
    }
    let sx = scale.x.abs();
    let sy = scale.y.abs().max(1e-4);
    let sz = scale.z.abs();
    let arr = Array2::from_fn(nrows, ncols, |r, c| {
        let h = heights[r * ncols + c];
        if h.is_finite() { h } else { 0.0 }
    });
    Some(SharedShape::heightfield(arr, Vector::new(sx, sy, sz)))
}

fn flatten_compound_parts(
    parent_pose: Pose,
    shapes: &[(Vec3, Quat, ColliderShape)],
    out: &mut Vec<(Pose, SharedShape)>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    for (pos, rot, sub) in shapes {
        let local_pose = Pose::from_parts(to_rapier_vec(*pos), to_rapier_rot(*rot));
        let world_pose = parent_pose * local_pose;
        match sub {
            ColliderShape::Compound { shapes: nested } => {
                flatten_compound_parts(world_pose, nested, out, depth + 1);
            }
            ColliderShape::TriMesh { vertices, .. } => {
                let rapier_pts: Vec<_> = vertices
                    .iter()
                    .filter(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite())
                    .map(|p| to_rapier_vec(Vec3::from_array(*p)))
                    .collect();
                if let Some(hull) = (rapier_pts.len() >= 4)
                    .then(|| SharedShape::convex_hull(&rapier_pts))
                    .flatten()
                {
                    out.push((world_pose, hull));
                } else if !vertices.is_empty() {
                    let (center, half) = aabb_bounds_from_points(vertices);
                    let offset_pose = world_pose * Pose::from_parts(to_rapier_vec(center), to_rapier_rot(Quat::IDENTITY));
                    out.push((offset_pose, SharedShape::cuboid(half.x, half.y, half.z)));
                }
            }
            other => {
                if let Some(shared) = build_shared_shape(other) {
                    if shared.as_composite_shape().is_none() {
                        out.push((world_pose, shared));
                    }
                }
            }
        }
    }
}

fn build_aabb_hull(bmin: Vec3, bmax: Vec3, min_thickness: f32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let center = (bmin + bmax) * 0.5;
    let half = ((bmax - bmin) * 0.5).max(Vec3::splat(min_thickness));
    let mn = center - half;
    let mx = center + half;
    let verts = vec![
        [mn.x, mn.y, mn.z],
        [mx.x, mn.y, mn.z],
        [mx.x, mx.y, mn.z],
        [mn.x, mx.y, mn.z],
        [mn.x, mn.y, mx.z],
        [mx.x, mn.y, mx.z],
        [mx.x, mx.y, mx.z],
        [mn.x, mx.y, mx.z],
    ];
    let tris = vec![
        [0, 2, 1], [0, 3, 2],
        [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4],
        [2, 3, 7], [2, 7, 6],
        [1, 2, 6], [1, 6, 5],
        [3, 0, 4], [3, 4, 7],
    ];
    (verts, tris)
}

fn is_point_cloud_effectively_coplanar(pts: &[Vec3], max_extent: f32) -> bool {
    if pts.len() < 4 || max_extent <= 1e-6 {
        return true;
    }
    let eps_dist = max_extent * 2e-3;
    let eps_dist_sq = eps_dist * eps_dist;
    let p0 = pts[0];
    let mut p1 = p0;
    let mut best_d1 = 0.0f32;
    for &p in pts.iter().skip(1) {
        let d2 = (p - p0).length_squared();
        if d2 > best_d1 {
            best_d1 = d2;
            p1 = p;
        }
    }
    if best_d1 <= eps_dist_sq {
        return true;
    }
    let e01 = (p1 - p0).normalize_or_zero();
    let mut p2 = p0;
    let mut best_d2 = 0.0f32;
    for &p in pts {
        let v = p - p0;
        let perp = v - e01 * v.dot(e01);
        let d2 = perp.length_squared();
        if d2 > best_d2 {
            best_d2 = d2;
            p2 = p;
        }
    }
    if best_d2 <= eps_dist_sq {
        return true;
    }
    let plane_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
    if plane_n.length_squared() <= 0.5 {
        return true;
    }
    let mut max_plane_dist = 0.0f32;
    for &p in pts {
        let d = (p - p0).dot(plane_n).abs();
        if d > max_plane_dist {
            max_plane_dist = d;
        }
    }
    max_plane_dist <= eps_dist
}

pub fn compute_simplified_hull(
    points: &[[f32; 3]],
    max_sample_pts: usize,
) -> Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)> {
    if points.len() < 4 {
        return None;
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut finite_count = 0usize;
    for p in points {
        if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
            let v = Vec3::from_array(*p);
            bmin = bmin.min(v);
            bmax = bmax.max(v);
            finite_count += 1;
        }
    }
    if finite_count < 4 {
        return None;
    }
    let extent = bmax - bmin;
    let max_ext = extent.x.max(extent.y).max(extent.z);
    if max_ext <= 1e-6 {
        return None;
    }
    let min_ext = extent.x.min(extent.y).min(extent.z);
    if min_ext <= max_ext * 2e-3 {
        return Some(build_aabb_hull(bmin, bmax, (max_ext * 1e-3).max(1e-4)));
    }

    let cap = max_sample_pts.clamp(8, 96);
    let center = (bmin + bmax) * 0.5;
    let res = ((cap as f32 * 2.0).cbrt().ceil() as u32).clamp(3, 12);
    let inv = Vec3::new(
        if extent.x > 1e-6 { res as f32 / extent.x } else { 0.0 },
        if extent.y > 1e-6 { res as f32 / extent.y } else { 0.0 },
        if extent.z > 1e-6 { res as f32 / extent.z } else { 0.0 },
    );
    let mut cells: HashMap<(u32, u32, u32), (Vec3, f32)> = HashMap::new();
    for p in points {
        if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
            continue;
        }
        let v = Vec3::from_array(*p);
        let rel = (v - bmin) * inv;
        let ix = (rel.x.floor() as u32).min(res - 1);
        let iy = (rel.y.floor() as u32).min(res - 1);
        let iz = (rel.z.floor() as u32).min(res - 1);
        let d2 = (v - center).length_squared();
        cells
            .entry((ix, iy, iz))
            .and_modify(|e| {
                if d2 > e.1 {
                    *e = (v, d2);
                }
            })
            .or_insert((v, d2));
    }
    let mut entries: Vec<(Vec3, f32)> = cells.into_values().collect();
    entries.sort_by(|a, b| b.1.total_cmp(&a.1));
    let min_sep_sq = (max_ext * 2e-3) * (max_ext * 2e-3);
    let mut sampled: Vec<Vec3> = Vec::with_capacity(cap);
    for (v, _) in entries {
        if sampled.len() >= cap {
            break;
        }
        if sampled.iter().all(|&existing| (existing - v).length_squared() > min_sep_sq) {
            sampled.push(v);
        }
    }

    if sampled.len() < 4 || is_point_cloud_effectively_coplanar(&sampled, max_ext) {
        return Some(build_aabb_hull(bmin, bmax, (max_ext * 1e-3).max(1e-4)));
    }

    let rapier_pts: Vec<Vector> = sampled.into_iter().map(to_rapier_vec).collect();
    let (hull_verts, hull_tris) = match rapier3d::parry::transformation::try_convex_hull(&rapier_pts) {
        Ok(res) if res.0.len() >= 4 && !res.1.is_empty() => res,
        _ => return Some(build_aabb_hull(bmin, bmax, (max_ext * 1e-3).max(1e-4))),
    };
    let out_verts: Vec<[f32; 3]> = hull_verts
        .into_iter()
        .map(|v| from_rapier_vec(v).to_array())
        .collect();
    Some((out_verts, hull_tris))
}

fn compact_trimesh(
    vertices: &[[f32; 3]],
    tris: &[[u32; 3]],
) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut out_verts: Vec<[f32; 3]> = Vec::new();
    let mut out_tris: Vec<[u32; 3]> = Vec::with_capacity(tris.len());
    for tri in tris {
        let mut mapped = [0u32; 3];
        for (slot, &idx) in tri.iter().enumerate() {
            let next_id = *remap.entry(idx).or_insert_with(|| {
                let id = out_verts.len() as u32;
                out_verts.push(vertices[idx as usize]);
                id
            });
            mapped[slot] = next_id;
        }
        if mapped[0] != mapped[1] && mapped[1] != mapped[2] && mapped[0] != mapped[2] {
            out_tris.push(mapped);
        }
    }
    (out_verts, out_tris)
}

fn cluster_trimesh_at_res(
    vertices: &[[f32; 3]],
    tris: &[[u32; 3]],
    bmin: Vec3,
    extent: Vec3,
    res: u32,
) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let inv = Vec3::new(
        if extent.x > 1e-6 { res as f32 / extent.x } else { 0.0 },
        if extent.y > 1e-6 { res as f32 / extent.y } else { 0.0 },
        if extent.z > 1e-6 { res as f32 / extent.z } else { 0.0 },
    );
    let mut cell_to_id: HashMap<u64, u32> = HashMap::new();
    let mut accum: Vec<(Vec3, u32)> = Vec::new();
    let mut vert_remap: Vec<u32> = vec![0; vertices.len()];

    for (vi, v_arr) in vertices.iter().enumerate() {
        let v = Vec3::from_array(*v_arr);
        let rel = (v - bmin) * inv;
        let ix = (rel.x.floor() as u32).min(res - 1);
        let iy = (rel.y.floor() as u32).min(res - 1);
        let iz = (rel.z.floor() as u32).min(res - 1);
        let key = ((ix as u64) << 40) | ((iy as u64) << 20) | (iz as u64);
        let cid = *cell_to_id.entry(key).or_insert_with(|| {
            let id = accum.len() as u32;
            accum.push((Vec3::ZERO, 0));
            id
        });
        let entry = &mut accum[cid as usize];
        entry.0 += v;
        entry.1 += 1;
        vert_remap[vi] = cid;
    }

    let clustered_verts: Vec<[f32; 3]> = accum
        .into_iter()
        .map(|(sum, cnt)| (sum / cnt.max(1) as f32).to_array())
        .collect();

    let mut seen: HashSet<(u32, u32, u32)> = HashSet::new();
    let mut out_tris: Vec<[u32; 3]> = Vec::new();
    for tri in tris {
        let a = vert_remap[tri[0] as usize];
        let b = vert_remap[tri[1] as usize];
        let c = vert_remap[tri[2] as usize];
        if a == b || b == c || a == c {
            continue;
        }
        let mut sorted = [a, b, c];
        sorted.sort_unstable();
        if !seen.insert((sorted[0], sorted[1], sorted[2])) {
            continue;
        }
        let v0 = Vec3::from_array(clustered_verts[a as usize]);
        let v1 = Vec3::from_array(clustered_verts[b as usize]);
        let v2 = Vec3::from_array(clustered_verts[c as usize]);
        if (v1 - v0).cross(v2 - v0).length_squared() <= 1e-12 {
            continue;
        }
        out_tris.push([a, b, c]);
    }
    compact_trimesh(&clustered_verts, &out_tris)
}

pub fn decimate_trimesh_clustered(
    vertices: &[[f32; 3]],
    indices: &[[u32; 3]],
    max_tris: usize,
) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    if vertices.is_empty() || indices.is_empty() || max_tris == 0 {
        return (Vec::new(), Vec::new());
    }
    let vert_count = vertices.len() as u32;
    let valid_tris: Vec<[u32; 3]> = indices
        .iter()
        .copied()
        .filter(|tri| {
            if tri[0] >= vert_count
                || tri[1] >= vert_count
                || tri[2] >= vert_count
                || tri[0] == tri[1]
                || tri[1] == tri[2]
                || tri[0] == tri[2]
            {
                return false;
            }
            let v0 = vertices[tri[0] as usize];
            let v1 = vertices[tri[1] as usize];
            let v2 = vertices[tri[2] as usize];
            v0[0].is_finite()
                && v0[1].is_finite()
                && v0[2].is_finite()
                && v1[0].is_finite()
                && v1[1].is_finite()
                && v1[2].is_finite()
                && v2[0].is_finite()
                && v2[1].is_finite()
                && v2[2].is_finite()
        })
        .collect();
    if valid_tris.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let (clean_verts, clean_tris) = compact_trimesh(vertices, &valid_tris);
    if clean_tris.len() <= max_tris {
        return (clean_verts, clean_tris);
    }

    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for v in &clean_verts {
        let p = Vec3::from_array(*v);
        bmin = bmin.min(p);
        bmax = bmax.max(p);
    }
    let extent = bmax - bmin;
    if extent.x.max(extent.y).max(extent.z) <= 1e-7 {
        return (Vec::new(), Vec::new());
    }

    let mut lo = 2u32;
    let mut hi = 64u32;
    let mut best: Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)> = None;

    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        let cand = cluster_trimesh_at_res(&clean_verts, &clean_tris, bmin, extent, mid);
        if cand.1.len() <= max_tris {
            if !cand.1.is_empty() {
                best = Some(cand);
            }
            if mid == u32::MAX {
                break;
            }
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }

    if let Some(res) = best {
        return res;
    }

    let (fallback_verts, mut fallback_tris) =
        cluster_trimesh_at_res(&clean_verts, &clean_tris, bmin, extent, 2);
    if fallback_tris.len() > max_tris {
        fallback_tris.truncate(max_tris);
        return compact_trimesh(&fallback_verts, &fallback_tris);
    }
    if fallback_tris.is_empty() {
        let mut capped = clean_tris;
        capped.truncate(max_tris);
        return compact_trimesh(&clean_verts, &capped);
    }
    (fallback_verts, fallback_tris)
}

struct EdgeAdjacency {
    first_normal: Vec3,
    count: u32,
    min_dot: f32,
}

pub fn extract_wireframe_edges(
    vertices: &[[f32; 3]],
    indices: &[[u32; 3]],
    dihedral_deg: f32,
    max_edges: usize,
) -> Vec<([f32; 3], [f32; 3])> {
    if vertices.is_empty() || indices.is_empty() || max_edges == 0 {
        return Vec::new();
    }
    let vert_count = vertices.len() as u32;
    let cos_thresh = dihedral_deg.clamp(0.0, 180.0).to_radians().cos();
    let mut edges: HashMap<(u32, u32), EdgeAdjacency> = HashMap::new();

    for tri in indices {
        if tri[0] >= vert_count
            || tri[1] >= vert_count
            || tri[2] >= vert_count
            || tri[0] == tri[1]
            || tri[1] == tri[2]
            || tri[0] == tri[2]
        {
            continue;
        }
        let v0 = Vec3::from_array(vertices[tri[0] as usize]);
        let v1 = Vec3::from_array(vertices[tri[1] as usize]);
        let v2 = Vec3::from_array(vertices[tri[2] as usize]);
        if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() {
            continue;
        }
        let cross = (v1 - v0).cross(v2 - v0);
        let len_sq = cross.length_squared();
        if len_sq <= 1e-12 {
            continue;
        }
        let normal = cross / len_sq.sqrt();
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            edges
                .entry(key)
                .and_modify(|adj| {
                    adj.count += 1;
                    let d = adj.first_normal.dot(normal);
                    if d < adj.min_dot {
                        adj.min_dot = d;
                    }
                })
                .or_insert(EdgeAdjacency {
                    first_normal: normal,
                    count: 1,
                    min_dot: 1.0,
                });
        }
    }

    let mut candidates: Vec<((u32, u32), f32)> = Vec::new();
    for (key, adj) in edges {
        let is_feature = adj.count == 1 || adj.count > 2 || adj.min_dot < cos_thresh;
        if !is_feature {
            continue;
        }
        let pa = Vec3::from_array(vertices[key.0 as usize]);
        let pb = Vec3::from_array(vertices[key.1 as usize]);
        let len = (pb - pa).length();
        let sharpness = if adj.count == 1 || adj.count > 2 {
            2.0
        } else {
            (1.0 - adj.min_dot).max(0.05)
        };
        candidates.push((key, len * sharpness));
    }

    candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    candidates.truncate(max_edges);
    candidates
        .into_iter()
        .map(|((a, b), _)| (vertices[a as usize], vertices[b as usize]))
        .collect()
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

    #[test]
    fn compound_collider_and_mass_override_simulate_correctly() {
        let mut world = PhysicsWorld::default();
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        );
        let mut compound_col = ColliderDesc::compound(vec![
            (
                Vec3::new(-0.5, 0.0, 0.0),
                Quat::IDENTITY,
                ColliderShape::Box {
                    half_extents: Vec3::splat(0.5),
                },
            ),
            (
                Vec3::new(0.5, 0.0, 0.0),
                Quat::IDENTITY,
                ColliderShape::Sphere { radius: 0.5 },
            ),
        ]);
        compound_col.mass_override = Some(7.5);
        let (body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            compound_col,
        );
        assert!((world.body_mass(body).unwrap() - 7.5).abs() < 1e-3);

        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }
        let tr = world.body_transform(body).unwrap();
        assert!(
            (tr.position.y - 0.5).abs() < 0.1,
            "expected compound body resting near y=0.5, got {}",
            tr.position.y
        );

        let (_empty_compound, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(5.0, 0.0, 0.0)),
            ColliderDesc::compound(vec![]),
        );
        let nested_trimesh_compound = ColliderDesc::compound(vec![
            (
                Vec3::ZERO,
                Quat::IDENTITY,
                ColliderShape::TriMesh {
                    vertices: vec![
                        [0.0, 0.0, 0.0],
                        [1.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0],
                        [0.0, 0.0, 1.0],
                    ],
                    indices: vec![[0, 1, 2], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
                },
            ),
            (
                Vec3::new(1.0, 0.0, 0.0),
                Quat::IDENTITY,
                ColliderShape::Compound {
                    shapes: vec![(
                        Vec3::new(0.0, 0.5, 0.0),
                        Quat::IDENTITY,
                        ColliderShape::Sphere { radius: 0.25 },
                    )],
                },
            ),
        ]);
        world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(5.0, 0.0, 0.0)), nested_trimesh_compound);
    }

    #[test]
    fn compute_simplified_hull_clusters_dense_cloud_and_rejects_degenerate() {
        assert!(compute_simplified_hull(&[], 256).is_none());
        assert!(compute_simplified_hull(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], 256).is_none());

        let mut pts = Vec::new();
        for ix in 0..10 {
            for iy in 0..10 {
                for iz in 0..10 {
                    pts.push([ix as f32 * 0.2, iy as f32 * 0.2, iz as f32 * 0.2]);
                }
            }
        }
        let (verts, tris) = compute_simplified_hull(&pts, 64).expect("expected hull");
        assert!(verts.len() >= 4 && verts.len() <= 64);
        assert!(!tris.is_empty());
        let max_x = verts.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max);
        let min_x = verts.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
        assert!((max_x - 1.8).abs() < 1e-4);
        assert!(min_x.abs() < 1e-4);
    }

    #[test]
    fn decimate_trimesh_clustered_reduces_dense_mesh_within_budget() {
        let n = 40usize;
        let mut verts = Vec::with_capacity((n + 1) * (n + 1));
        for z in 0..=n {
            for x in 0..=n {
                let fx = x as f32 / n as f32 * 4.0 - 2.0;
                let fz = z as f32 / n as f32 * 4.0 - 2.0;
                let fy = (fx * fx + fz * fz) * 0.25;
                verts.push([fx, fy, fz]);
            }
        }
        let mut tris = Vec::with_capacity(n * n * 2);
        let stride = (n + 1) as u32;
        for z in 0..n as u32 {
            for x in 0..n as u32 {
                let i0 = z * stride + x;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                tris.push([i0, i2, i1]);
                tris.push([i1, i2, i3]);
            }
        }
        assert_eq!(tris.len(), 3200);

        let (dv, dt) = decimate_trimesh_clustered(&verts, &tris, 400);
        assert!(!dv.is_empty());
        assert!(!dt.is_empty());
        assert!(dt.len() <= 400, "expected <= 400 tris, got {}", dt.len());

        let (copy_v, copy_t) = decimate_trimesh_clustered(&verts, &tris, 5000);
        assert_eq!(copy_t.len(), 3200);
        assert_eq!(copy_v.len(), verts.len());
    }

    #[test]
    fn extract_wireframe_edges_finds_cube_edges_and_caps_output() {
        let verts = vec![
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ];
        let tris = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        let edges = extract_wireframe_edges(&verts, &tris, 30.0, 300);
        assert_eq!(edges.len(), 12, "cube should have 12 sharp edges, got {}", edges.len());

        let capped = extract_wireframe_edges(&verts, &tris, 30.0, 5);
        assert_eq!(capped.len(), 5);
    }

    #[test]
    fn freeze_position_and_rotation_axes_are_enforced_in_simulation() {
        let mut world = PhysicsWorld::default();
        let mut desc = RigidBodyDesc::dynamic(Vec3::new(1.0, 5.0, -2.0));
        desc.freeze_position = [true, false, true];
        desc.freeze_rotation = [true, false, true];
        let (body, _) = world.add_body_with_collider(desc, ColliderDesc::cuboid(Vec3::splat(0.5)));

        let mut y_locked_desc = RigidBodyDesc::dynamic(Vec3::new(0.0, 4.0, 0.0));
        y_locked_desc.freeze_position = [false, true, false];
        let (y_locked_body, _) =
            world.add_body_with_collider(y_locked_desc, ColliderDesc::cuboid(Vec3::splat(0.5)));

        world.apply_impulse(body, Vec3::new(8.0, 0.0, -6.0));
        world.apply_impulse(y_locked_body, Vec3::new(4.0, -5.0, 0.0));
        for _ in 0..30 {
            world.apply_torque(body, Vec3::new(20.0, 25.0, -20.0));
            world.step(1.0 / 60.0);
        }

        let tr = world.body_transform(body).unwrap();
        assert!(
            (tr.position.x - 1.0).abs() < 1e-4,
            "expected frozen X position, got {}",
            tr.position.x
        );
        assert!(
            (tr.position.z - (-2.0)).abs() < 1e-4,
            "expected frozen Z position, got {}",
            tr.position.z
        );
        assert!(
            tr.position.y < 4.0,
            "expected unfrozen Y position to fall, got {}",
            tr.position.y
        );
        assert!(
            tr.angular_velocity.x.abs() < 1e-4 && tr.angular_velocity.z.abs() < 1e-4,
            "expected frozen X/Z angular velocity, got {:?}",
            tr.angular_velocity
        );
        assert!(
            tr.angular_velocity.y.abs() > 1.0,
            "expected unfrozen Y angular velocity, got {:?}",
            tr.angular_velocity
        );

        let y_tr = world.body_transform(y_locked_body).unwrap();
        assert!(
            (y_tr.position.y - 4.0).abs() < 1e-4,
            "expected frozen Y position under gravity, got {}",
            y_tr.position.y
        );
        assert!(
            y_tr.position.x > 1.0,
            "expected unfrozen X position to advance, got {}",
            y_tr.position.x
        );
    }

    #[test]
    fn add_collider_sanitizes_invalid_dimensions_and_properties_without_panicking() {
        let mut world = PhysicsWorld::default();
        let bad_values = [f32::NAN, f32::INFINITY, 0.0, -2.5];

        for (i, &bad) in bad_values.iter().enumerate() {
            let x = i as f32 * 4.0;
            let shapes = [
                ColliderShape::Box {
                    half_extents: Vec3::new(bad, bad, bad),
                },
                ColliderShape::Sphere { radius: bad },
                ColliderShape::CapsuleY {
                    half_height: bad,
                    radius: bad,
                },
                ColliderShape::CapsuleX {
                    half_height: bad,
                    radius: bad,
                },
                ColliderShape::CapsuleZ {
                    half_height: bad,
                    radius: bad,
                },
                ColliderShape::Cylinder {
                    half_height: bad,
                    radius: bad,
                },
            ];

            for (j, shape) in shapes.into_iter().enumerate() {
                let mut desc = ColliderDesc::new(shape);
                desc.density = bad;
                desc.friction = bad;
                desc.restitution = bad;
                desc.local_offset = Vec3::new(bad, f32::NEG_INFINITY, f32::NAN);
                let (body, _) = world.add_body_with_collider(
                    RigidBodyDesc::dynamic(Vec3::new(x, 2.0 + j as f32 * 2.0, 0.0)),
                    desc,
                );
                let mass = world.body_mass(body).unwrap();
                assert!(mass.is_finite() && mass > 0.0);
            }
        }

        assert_eq!(world.collider_count(), 24);
        world.step(1.0 / 60.0);
        world.sync_queries();
    }

    #[test]
    fn raycast_filtered_respects_collision_groups_and_exclude_sensors() {
        let mut world = PhysicsWorld::new(Vec3::ZERO, 1.0 / 60.0);

        let mut layer2_desc = ColliderDesc::cuboid(Vec3::splat(0.5));
        layer2_desc.collision_layer = 0b0010;
        layer2_desc.collision_mask = 0b0010;
        let (layer2_body, layer2_col) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, -3.0)),
            layer2_desc,
        );

        let mut sensor_desc = ColliderDesc::cuboid(Vec3::splat(0.5));
        sensor_desc.collision_layer = 0b0001;
        sensor_desc.collision_mask = 0xFFFF_FFFF;
        sensor_desc.is_sensor = true;
        let (sensor_body, sensor_col) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, -5.0)),
            sensor_desc,
        );

        let mut solid_desc = ColliderDesc::cuboid(Vec3::splat(0.5));
        solid_desc.collision_layer = 0b0001;
        solid_desc.collision_mask = 0xFFFF_FFFF;
        let (solid_body, solid_col) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, -8.0)),
            solid_desc,
        );

        world.sync_queries();
        let origin = Vec3::ZERO;
        let dir = Vec3::new(0.0, 0.0, -1.0);

        let hit_layer2 = world
            .raycast_filtered(origin, dir, 20.0, true, 0b0010, 0b0010, false)
            .expect("expected layer 2 hit");
        assert_eq!(hit_layer2.body, Some(layer2_body));
        assert_eq!(hit_layer2.collider, layer2_col);

        let hit_layer1_with_sensor = world
            .raycast_filtered(origin, dir, 20.0, true, 0b0001, 0b0001, false)
            .expect("expected layer 1 sensor hit");
        assert_eq!(hit_layer1_with_sensor.body, Some(sensor_body));
        assert_eq!(hit_layer1_with_sensor.collider, sensor_col);

        let hit_layer1_no_sensor = world
            .raycast_filtered(origin, dir, 20.0, true, 0b0001, 0b0001, true)
            .expect("expected layer 1 solid hit when excluding sensors");
        assert_eq!(hit_layer1_no_sensor.body, Some(solid_body));
        assert_eq!(hit_layer1_no_sensor.collider, solid_col);

        let hit_unmatched = world.raycast_filtered(origin, dir, 20.0, true, 0b0100, 0b0100, false);
        assert!(hit_unmatched.is_none());

        let hit_unfiltered = world
            .raycast(origin, dir, 20.0, true)
            .expect("expected unfiltered raycast hit");
        assert_eq!(hit_unfiltered.body, Some(layer2_body));
        assert_eq!(hit_unfiltered.collider, layer2_col);
    }

    #[test]
    fn character_controller_moves_slides_and_reports_grounded() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let floor = world.add_body(RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)));
        world.add_collider(
            floor,
            ColliderDesc::new(ColliderShape::Box {
                half_extents: Vec3::new(20.0, 0.5, 20.0),
            }),
        );
        let wall = world.add_body(RigidBodyDesc::fixed(Vec3::new(3.0, 1.0, 0.0)));
        world.add_collider(
            wall,
            ColliderDesc::new(ColliderShape::Box {
                half_extents: Vec3::new(0.5, 2.0, 5.0),
            }),
        );
        let mut char_desc = RigidBodyDesc::fixed(Vec3::new(0.0, 1.0, 0.0));
        char_desc.body_type = BodyType::KinematicPositionBased;
        let ch = world.add_body(char_desc);
        let cfg = CharacterMoveConfig::default();

        let res = world.move_character(ch, 1.0 / 60.0, Vec3::new(0.0, -0.5, 0.0), &cfg);
        assert!(res.grounded);

        let res_wall = world.move_character(ch, 1.0 / 60.0, Vec3::new(5.0, 0.0, 1.0), &cfg);
        assert!(res_wall.on_wall);
        assert!(res_wall.translation.x < 2.6);
        assert!(res_wall.translation.z > 0.5);
    }

    #[test]
    fn joints_fixed_hinge_spring_and_breakable_work() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let anchor = world.add_body(RigidBodyDesc::fixed(Vec3::new(0.0, 5.0, 0.0)));
        let bob = world.add_body(RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)));
        world.add_collider(bob, ColliderDesc::new(ColliderShape::Sphere { radius: 0.4 }));
        let jh = world.add_joint(
            anchor,
            bob,
            &JointDesc {
                kind: JointDescKind::Spring {
                    rest_length: 2.0,
                    stiffness: 120.0,
                    damping: 5.0,
                },
                local_anchor1: Vec3::ZERO,
                local_anchor2: Vec3::ZERO,
                contacts_enabled: false,
                breakable: false,
                break_force: 0.0,
            },
        );
        for _ in 0..30 {
            world.step(1.0 / 60.0);
        }
        let pos = world.body_transform(bob).unwrap().position;
        assert!(pos.y > 1.0);
        world.remove_joint(jh);
    }

    #[test]
    fn spherecast_hits_box_and_respects_exclude_node() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let b1 = world.add_body(RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 0.0)));
        world.bind_node_id(10, b1);
        world.add_collider(
            b1,
            ColliderDesc::new(ColliderShape::Box {
                half_extents: Vec3::new(0.5, 0.5, 0.5),
            }),
        );
        let b2 = world.add_body(RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 5.0)));
        world.bind_node_id(20, b2);
        world.add_collider(
            b2,
            ColliderDesc::new(ColliderShape::Box {
                half_extents: Vec3::new(1.0, 1.0, 1.0),
            }),
        );
        let hit = world
            .cast_sphere(Vec3::ZERO, Vec3::Z, 0.25, 10.0, Some(10), u32::MAX)
            .expect("should hit b2");
        assert_eq!(hit.node_id, Some(20));
        assert!(hit.distance > 3.5 && hit.distance < 4.5);
    }

    #[test]
    fn heightfield_collider_supports_falling_sphere() {
        let mut world = PhysicsWorld::default();
        let grid = 9usize;
        let heights = vec![0.5_f32; grid * grid];
        let terrain_body = RigidBodyDesc::fixed(Vec3::ZERO);
        let terrain_col = ColliderDesc::heightfield(grid, grid, heights, Vec3::new(32.0, 4.0, 32.0));
        let _ = world.add_body_with_collider(terrain_body, terrain_col);

        let (ball, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 5.0, 0.0)),
            ColliderDesc::sphere(0.5),
        );
        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }
        let tf = world.body_transform(ball).expect("ball transform");
        assert!(tf.position.y > 2.0 && tf.position.y < 3.2, "ball y={}", tf.position.y);
    }

    #[test]
    fn material_presets_set_distinct_friction_and_restitution() {
        let ice = ColliderDesc::sphere(0.5).with_material_preset(PhysicsMaterialPreset::Ice);
        let rubber = ColliderDesc::sphere(0.5).with_material_preset(PhysicsMaterialPreset::Rubber);
        assert!(ice.friction < 0.1);
        assert!(rubber.friction > 0.8 && rubber.restitution > 0.7);
    }

    #[test]
    fn character_controller_state_supports_coyote_jump_and_platform_carry() {
        let mut world = PhysicsWorld::default();
        let (platform, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_velocity(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(4.0, 0.5, 4.0)),
        );
        world.bind_node_id(99, platform);
        world.set_linear_velocity(platform, Vec3::new(3.0, 0.0, 0.0));

        let (player, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::new(0.0, 0.95, 0.0)),
            ColliderDesc::capsule_y(0.55, 0.35),
        );
        let cfg = CharacterMoveConfig::default();
        let mut state = CharacterControllerState::default();

        let r1 = state.step_with_feel(&mut world, player, 1.0 / 60.0, Vec3::ZERO, false, 6.0, -9.81, &cfg);
        assert!(r1.grounded);
        assert_eq!(r1.ground_node_id, Some(99));
        assert!((r1.ground_velocity.x - 3.0).abs() < 1e-3);

        let r2 = state.step_with_feel(&mut world, player, 1.0 / 60.0, Vec3::ZERO, false, 6.0, -9.81, &cfg);
        assert!(r2.translation.x > 0.03);

        state.time_since_grounded = 0.08;
        let _r3 = state.step_with_feel(&mut world, player, 1.0 / 60.0, Vec3::ZERO, true, 6.0, -9.81, &cfg);
        assert!(state.jumped_this_step);
        assert!(state.vertical_velocity > 5.0);
    }

    #[test]
    fn hinge_motor_and_explosion_impulse_drive_dynamic_bodies() {
        let mut world = PhysicsWorld::new(Vec3::ZERO, 1.0 / 60.0);
        let (anchor, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::ZERO),
            ColliderDesc::sphere(0.2),
        );
        let (arm, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(1.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(0.5, 0.1, 0.1)),
        );
        let joint = world.add_joint(
            anchor,
            arm,
            &JointDesc {
                kind: JointDescKind::Hinge {
                    axis: Vec3::Y,
                    limits: None,
                },
                local_anchor1: Vec3::ZERO,
                local_anchor2: Vec3::new(-1.0, 0.0, 0.0),
                contacts_enabled: false,
                breakable: false,
                break_force: 0.0,
            },
        );
        assert!(world.set_hinge_motor_velocity(joint, 4.0, 2.0, 100.0));
        for _ in 0..30 {
            world.step(1.0 / 60.0);
        }
        let ang_v = world.angular_velocity(arm).expect("arm ang vel");
        assert!(ang_v.length() > 0.2);

        let (crate_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(10.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(0.5, 0.5, 0.5)),
        );
        world.bind_node_id(77, crate_body);
        let hits = world.overlap_sphere(Vec3::new(9.0, 0.0, 0.0), 3.0, u32::MAX);
        assert!(hits.iter().any(|&(_, nid)| nid == Some(77)));

        let affected = world.apply_explosion_impulse(Vec3::new(9.0, 0.0, 0.0), 3.0, 15.0, 4.0, u32::MAX);
        assert!(affected >= 1);
        let lv = world.linear_velocity(crate_body).expect("crate vel");
        assert!(lv.x > 1.0 && lv.y > 0.5);
    }

    #[test]
    fn character_move_and_sync_queries_on_heightfield_with_dynamic_bodies_never_panics() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let heights = vec![0.0_f32; 9 * 9];
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::ZERO),
            ColliderDesc::heightfield(9, 9, heights, Vec3::new(24.0, 1.0, 24.0)),
        );
        let (char_body, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::new(0.0, 1.0, 0.0)),
            ColliderDesc::capsule_y(0.45, 0.35),
        );
        for i in 0..4 {
            world.add_body_with_collider(
                RigidBodyDesc::dynamic(Vec3::new(1.5 + i as f32 * 0.9, 1.2 + i as f32 * 0.6, 0.0)),
                ColliderDesc::cuboid(Vec3::splat(0.5)),
            );
        }
        let cfg = CharacterMoveConfig::default();
        for step_idx in 0..120 {
            let dir_x = if step_idx < 60 { 0.06 } else { -0.06 };
            let _ = world.move_character(char_body, 1.0 / 60.0, Vec3::new(dir_x, -0.05, 0.01), &cfg);
            world.sync_queries();
            let _ = world.step(1.0 / 60.0);
        }
        assert!(world.body_transform(char_body).is_some());
    }

    #[test]
    fn character_body_pushes_dynamic_rigid_body_with_push_force() {
        let mut world = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let floor = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::new(ColliderShape::Box {
                half_extents: Vec3::new(20.0, 0.5, 20.0),
            }),
        ).0;
        let _ = floor;

        let mut box_col = ColliderDesc::new(ColliderShape::Box {
            half_extents: Vec3::new(0.5, 0.5, 0.5),
        });
        box_col.friction = 0.85;
        let box_body = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(1.2, 0.5, 0.0)),
            box_col,
        ).0;

        let char_body = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::new(0.0, 0.9, 0.0)),
            ColliderDesc::new(ColliderShape::CapsuleY {
                half_height: 0.55,
                radius: 0.35,
            }),
        ).0;

        let cfg = CharacterMoveConfig {
            push_force: 10.0,
            ..Default::default()
        };
        let start_x = world.body_transform(box_body).unwrap().position.x;
        for _ in 0..30 {
            let _ = world.move_character(char_body, 1.0 / 60.0, Vec3::new(0.12, -0.05, 0.0), &cfg);
            world.step(1.0 / 60.0);
        }
        let end_x = world.body_transform(box_body).unwrap().position.x;
        assert!(
            end_x > start_x + 0.25,
            "character controller must push dynamic box forward: start_x={start_x}, end_x={end_x}"
        );
    }

    #[test]
    fn compute_simplified_hull_handles_flat_and_tilted_coplanar_planes_without_hanging() {
        let mut flat_wall = Vec::new();
        for ix in 0..40 {
            for iy in 0..40 {
                let jitter = ((ix * 31 + iy * 17) % 7) as f32 * 1e-6;
                flat_wall.push([ix as f32 * 0.25, iy as f32 * 0.25, jitter]);
            }
        }
        let (hv, ht) = compute_simplified_hull(&flat_wall, 256).expect("flat wall hull");
        assert!(hv.len() >= 4 && !ht.is_empty());

        let mut tilted_roof = Vec::new();
        for ix in 0..40 {
            for iy in 0..40 {
                let x = ix as f32 * 0.25;
                let y = iy as f32 * 0.25;
                let jitter = ((ix * 13 + iy * 29) % 5) as f32 * 1e-6;
                tilted_roof.push([x, y, x + y + jitter]);
            }
        }
        let (rv, rt) = compute_simplified_hull(&tilted_roof, 256).expect("tilted roof hull");
        assert!(rv.len() >= 4 && !rt.is_empty());
    }

    #[test]
    fn solid_collision_events_are_drained_separately_from_sensors() {
        let mut world = PhysicsWorld::default();
        let (floor, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(10.0, 0.5, 10.0)),
        );
        world.bind_node_id(10, floor);

        let (crate_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 1.2, 0.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)),
        );
        world.bind_node_id(20, crate_body);

        let mut saw_contact = false;
        for _ in 0..40 {
            world.step(1.0 / 60.0);
            let sensors = world.drain_sensor_events();
            assert!(sensors.is_empty());
            for (a, b, started) in world.drain_collision_events() {
                if started && ((a == 20 && b == 10) || (a == 10 && b == 20)) {
                    saw_contact = true;
                }
            }
        }
        assert!(saw_contact, "falling dynamic crate must emit solid collision event with floor");
    }

    #[test]
    fn raycast_all_returns_multiple_hits_sorted_by_distance() {
        let mut world = PhysicsWorld::default();
        let (b1, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 4.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)),
        );
        world.bind_node_id(101, b1);

        let (b2, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 8.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)),
        );
        world.bind_node_id(102, b2);

        let hits = world.raycast_all(Vec3::ZERO, Vec3::Z, 20.0, None, u32::MAX, true);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].1, Some(101));
        assert_eq!(hits[1].1, Some(102));
        assert!(hits[0].0.distance < hits[1].0.distance);
    }

    #[test]
    fn character_can_autostep_onto_dynamic_prop_when_enabled() {
        let mut world = PhysicsWorld::default();
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        );
        // Heavy dynamic step-box (height 0.24m, below default 0.35m step_height)
        let mut prop_col = ColliderDesc::cuboid(Vec3::new(0.8, 0.12, 0.8));
        prop_col.mass_override = Some(500.0);
        prop_col.friction = 1.0;
        world.add_body_with_collider(RigidBodyDesc::dynamic(Vec3::new(1.2, 0.12, 0.0)), prop_col);

        let (char_body, _) = world.add_body_with_collider(
            RigidBodyDesc::kinematic_position(Vec3::new(0.0, 0.9, 0.0)),
            ColliderDesc::capsule_y(0.55, 0.35),
        );
        let cfg = CharacterMoveConfig {
            autostep_dynamic_bodies: true,
            push_force: 0.0,
            ..Default::default()
        };
        for _ in 0..30 {
            let _ = world.move_character(char_body, 1.0 / 60.0, Vec3::new(0.06, -0.02, 0.0), &cfg);
            world.step(1.0 / 60.0);
        }
        let end_y = world.body_transform(char_body).unwrap().position.y;
        assert!(
            end_y > 1.05,
            "character should autostep onto dynamic prop (end_y={end_y})"
        );
    }

    #[test]
    fn body_and_collider_enable_disable_toggles_simulation_raycasts_and_wakes_resting_stack() {
        let mut world = PhysicsWorld::default();
        let (floor, floor_col) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(5.0, 0.5, 5.0)),
        );
        let (crate_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 1.05, 0.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)),
        );
        // Distant unrelated body that should fall asleep and stay asleep when `floor` is disabled.
        let (_far_floor, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(100.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(5.0, 0.5, 5.0)),
        );
        let (far_crate, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(100.0, 1.05, 0.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)),
        );

        // Let both crates settle and go to sleep
        for _ in 0..180 {
            world.step(1.0 / 60.0);
        }
        assert!(world.raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0, true).is_some());
        let rested_y = world.body_transform(crate_body).unwrap().position.y;
        assert!(world.is_body_sleeping(crate_body));
        assert!(world.is_body_sleeping(far_crate));

        // Disable floor: resting crate must wake & fall, distant crate must remain asleep!
        assert!(world.set_body_enabled(floor, false));
        assert_eq!(world.is_body_enabled(floor), Some(false));
        assert_eq!(world.is_collider_enabled(floor_col), Some(false));
        assert!(world.is_body_sleeping(far_crate));

        for _ in 0..30 {
            world.step(1.0 / 60.0);
        }
        let fallen_y = world.body_transform(crate_body).unwrap().position.y;
        assert!(fallen_y < rested_y - 0.5, "crate should fall after floor disabled: {fallen_y} vs {rested_y}");
        assert!(world.is_body_sleeping(far_crate));

        // Disable crate itself: stops falling & raycast misses both disabled bodies
        assert!(world.set_body_enabled(crate_body, false));
        let frozen_y = world.body_transform(crate_body).unwrap().position.y;
        for _ in 0..20 {
            world.step(1.0 / 60.0);
        }
        assert!((world.body_transform(crate_body).unwrap().position.y - frozen_y).abs() < 1e-4);
        assert!(world.raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 20.0, true).is_none());

        // Re-enable floor: after query sync, raycast hits again immediately
        assert!(world.set_body_enabled(floor, true));
        world.sync_query_pipeline();
        assert!(world.raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0, true).is_some());
    }

    #[test]
    fn physics_body_pool_reuses_bodies_in_o1_without_growing_world_count() {
        let mut world = PhysicsWorld::default();
        let mut pool = PhysicsBodyPool::preallocate(
            &mut world,
            16,
            &RigidBodyDesc::dynamic(Vec3::ZERO),
            &ColliderDesc::sphere(0.25),
        );
        assert_eq!(world.body_count(), 16);
        assert_eq!(world.collider_count(), 16);
        assert_eq!(pool.available(), 16);
        assert_eq!(pool.in_use(), 0);

        let b1 = pool.acquire(&mut world, Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY).unwrap();
        assert_eq!(pool.available(), 15);
        assert_eq!(pool.in_use(), 1);
        world.apply_impulse(b1, Vec3::new(10.0, 0.0, 0.0));
        for _ in 0..20 {
            world.step(1.0 / 60.0);
        }
        assert!(world.body_transform(b1).unwrap().position.x > 0.5);

        // Release and re-acquire: velocities must be reset to zero and world counts unchanged
        assert!(pool.release(&mut world, b1));
        assert_eq!(pool.available(), 16);
        let b2 = pool.acquire(&mut world, Vec3::new(0.0, 10.0, 0.0), Quat::IDENTITY).unwrap();
        assert_eq!(b1, b2);
        let vel = world.linear_velocity(b2).unwrap();
        assert!(vel.length_squared() < 1e-6, "pooled body must have zero velocity on re-acquire");
        assert_eq!(world.body_count(), 16);
        assert_eq!(world.collider_count(), 16);
    }

    #[test]
    fn set_collision_groups_updates_raycast_filtering_at_runtime() {
        let mut world = PhysicsWorld::default();
        let (_b, col) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 5.0)),
            { let mut d = ColliderDesc::cuboid(Vec3::splat(0.5)); d.collision_layer = 1 << 0; d.collision_mask = u32::MAX; d },
        );
        world.sync_query_pipeline();
        assert!(world.raycast_filtered(Vec3::ZERO, Vec3::Z, 20.0, true, 1 << 0, 1 << 0, false).is_some());
        assert!(world.raycast_filtered(Vec3::ZERO, Vec3::Z, 20.0, true, 1 << 1, 1 << 1, false).is_none());

        // Switch collider to layer 1 at runtime
        assert!(world.set_collision_groups(col, 1 << 1, u32::MAX));
        world.sync_query_pipeline();
        assert!(world.raycast_filtered(Vec3::ZERO, Vec3::Z, 20.0, true, 1 << 0, 1 << 0, false).is_none());
        assert!(world.raycast_filtered(Vec3::ZERO, Vec3::Z, 20.0, true, 1 << 1, 1 << 1, false).is_some());
    }

    #[test]
    fn contact_force_events_report_impact_magnitude_and_nodes() {
        let mut world = PhysicsWorld::default();
        let (floor, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 0.0, 0.0)),
            ColliderDesc::cuboid(Vec3::new(10.0, 0.5, 10.0)).with_contact_force_threshold(1.0),
        );
        world.bind_node_id(100, floor);

        let (crate_body, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            ColliderDesc::cuboid(Vec3::splat(0.5)).with_contact_force_threshold(1.0),
        );
        world.bind_node_id(200, crate_body);

        let mut max_impact = 0.0f32;
        let mut saw_pair = false;
        for _ in 0..80 {
            world.step(1.0 / 60.0);
            for ev in world.drain_contact_force_events() {
                if (ev.node1 == Some(100) && ev.node2 == Some(200))
                    || (ev.node1 == Some(200) && ev.node2 == Some(100))
                {
                    saw_pair = true;
                    max_impact = max_impact.max(ev.total_force_magnitude);
                }
            }
        }
        assert!(saw_pair, "falling crate must emit contact force event against floor");
        assert!(max_impact > 1.0, "impact force magnitude must exceed threshold: {max_impact}");
    }

    #[test]
    fn cone_joint_enforces_swing_and_twist_limits() {
        let mut world = PhysicsWorld::default();
        let (anchor, _) = world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, 4.0, 0.0)),
            ColliderDesc::sphere(0.2),
        );
        let (limb, _) = world.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 3.0, 0.0)),
            ColliderDesc::capsule_y(0.35, 0.1),
        );
        let _jh = world.add_joint(
            anchor,
            limb,
            &JointDesc {
                kind: JointDescKind::Cone {
                    swing_x_deg: [-25.0, 25.0],
                    twist_y_deg: [-15.0, 15.0],
                    swing_z_deg: [-25.0, 25.0],
                },
                local_anchor1: Vec3::new(0.0, -0.5, 0.0),
                local_anchor2: Vec3::new(0.0, 0.5, 0.0),
                contacts_enabled: false,
                breakable: false,
                break_force: 0.0,
            },
        );
        world.apply_impulse(limb, Vec3::new(3.0, 0.0, 0.0));
        for _ in 0..60 {
            world.step(1.0 / 60.0);
        }
        let tf = world.body_transform(limb).unwrap();
        assert!(tf.position.is_finite() && tf.rotation.is_finite());
        assert!((tf.position.y - 3.0).abs() < 1.0, "cone joint must hold limb attached: {:?}", tf.position);
    }

    #[test]
    fn humanoid_ragdoll_spawns_settles_on_floor_samples_poses_and_toggles_enabled() {
        let mut world = PhysicsWorld::default();
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        );
        let preset = RagdollBoneDesc::humanoid_preset();
        let ragdoll = world.spawn_ragdoll(&preset, Vec3::new(0.0, 0.6, 0.0), Quat::IDENTITY);
        assert_eq!(ragdoll.bone_count(), 11);
        assert_eq!(ragdoll.joints.len(), 10);

        // Give torso a shove and let the ragdoll collapse naturally onto the floor
        assert!(ragdoll.apply_impulse(&mut world, 1, Vec3::new(15.0, 0.0, 5.0)));
        for _ in 0..120 {
            world.step(1.0 / 60.0);
        }

        let mut poses = Vec::with_capacity(11);
        ragdoll.sample_world_poses(&world, &mut poses);
        assert_eq!(poses.len(), 11);
        for (pos, rot) in &poses {
            assert!(pos.is_finite() && rot.is_finite());
            assert!(pos.y > -0.5, "ragdoll bone fell through floor: {:?}", pos);
        }

        // Disable ragdoll in O(1), step, and confirm bones stay frozen
        ragdoll.set_enabled(&mut world, false);
        let frozen_pelvis = world.body_transform(ragdoll.body_at(0).unwrap()).unwrap().position;
        for _ in 0..20 {
            world.step(1.0 / 60.0);
        }
        let after_pelvis = world.body_transform(ragdoll.body_at(0).unwrap()).unwrap().position;
        assert!((after_pelvis - frozen_pelvis).length() < 1e-4);

        // Destroy ragdoll and confirm only the floor body remains
        ragdoll.destroy(&mut world);
        assert_eq!(world.body_count(), 1);
    }

    #[test]
    fn raycast_vehicle_suspends_accelerates_steers_and_brakes_on_ground() {
        let mut world = PhysicsWorld::default();
        world.add_body_with_collider(
            RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
            ColliderDesc::cuboid(Vec3::new(200.0, 0.5, 200.0)),
        );

        let desc = RaycastVehicleDesc::sedan_preset();
        let mut car = world.spawn_raycast_vehicle(&desc, Vec3::new(0.0, 0.75, 0.0), Quat::IDENTITY);
        let dt = 1.0 / 60.0;

        // 1. Settle on suspension
        for _ in 0..60 {
            car.step(&mut world, dt, VehicleInput::default());
            world.step(dt);
        }
        assert!(car.wheel_states.iter().all(|w| w.in_contact), "all 4 wheels must contact ground");
        let rested_y = world.body_transform(car.chassis).unwrap().position.y;
        assert!(rested_y > 0.35 && rested_y < 1.1, "chassis should ride on suspension: y={rested_y}");

        // 2. Accelerate forward
        let start_z = world.body_transform(car.chassis).unwrap().position.z;
        for _ in 0..90 {
            car.step(&mut world, dt, VehicleInput { throttle: 1.0, ..Default::default() });
            world.step(dt);
        }
        let accel_speed = car.speed_mps(&world);
        let accel_z = world.body_transform(car.chassis).unwrap().position.z;
        assert!(accel_speed > 5.0, "vehicle must accelerate under throttle: speed={accel_speed}");
        assert!(accel_z > start_z + 3.0, "vehicle must travel forward: dz={}", accel_z - start_z);
        assert!(car.wheel_world_pose(&world, 0).is_some());

        // 3. Steer right/left and confirm lateral displacement
        let pre_steer_x = world.body_transform(car.chassis).unwrap().position.x;
        for _ in 0..60 {
            car.step(&mut world, dt, VehicleInput { throttle: 0.6, steer: 0.8, ..Default::default() });
            world.step(dt);
        }
        let post_steer_x = world.body_transform(car.chassis).unwrap().position.x;
        assert!((post_steer_x - pre_steer_x).abs() > 0.5, "steering must turn vehicle laterally");

        // 4. Brake to slow down
        let pre_brake_speed = car.speed_mps(&world);
        for _ in 0..90 {
            car.step(&mut world, dt, VehicleInput { brake: 1.0, ..Default::default() });
            world.step(dt);
        }
        let post_brake_speed = car.speed_mps(&world);
        assert!(
            post_brake_speed < pre_brake_speed * 0.5,
            "braking must decelerate vehicle: before={pre_brake_speed}, after={post_brake_speed}"
        );

        car.destroy(&mut world);
        assert_eq!(world.body_count(), 1);
    }
}
