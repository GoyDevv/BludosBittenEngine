use std::collections::{HashMap, HashSet};
use std::time::Duration;
use bbe_bb::bytecode::CompiledModule;
use bbe_bb::heap::ObjKind;
use bbe_bb::{Diagnostic, HostCommand, LineIndex, Value, Vm, VmError, compile_source};
use bbe_core::{FixedTimestep, LogLevel, Quat, Vec3, log_event};
use bbe_input::{InputState, KeyCode};
use bbe_physics::{BodyHandle, CharacterMoveConfig, CharacterShapeDesc, ColliderDesc, ColliderShape, JointDesc, JointDescKind, PhysicsWorld, RigidBodyDesc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaytestState {
    Stopped,
    Running,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelColliderPayload {
    TriMesh(std::sync::Arc<(Vec<[f32; 3]>, Vec<[u32; 3]>)>),
    ConvexHull(std::sync::Arc<Vec<[f32; 3]>>),
    Compound(Vec<ChildColliderPayload>),
    Heightfield {
        nrows: usize,
        ncols: usize,
        heights: std::sync::Arc<Vec<f32>>,
        scale: [f32; 3],
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChildColliderPayload {
    pub local_pos: [f32; 3],
    pub local_rot_deg: [f32; 3],
    pub local_scale: [f32; 3],
    pub static_trimesh: Option<std::sync::Arc<(Vec<[f32; 3]>, Vec<[u32; 3]>)>>,
    pub dynamic_hull: Option<std::sync::Arc<Vec<[f32; 3]>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsBodyConfig {
    pub shape_kind: u32,
    pub enabled: bool,
    pub is_static: bool,
    pub body_type: u8,
    pub mass: f32,
    pub restitution: f32,
    pub gravity_scale: f32,
    pub friction: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub ccd_enabled: bool,
    pub lock_rotation: bool,
    pub freeze_position: [bool; 3],
    pub freeze_rotation: [bool; 3],
    pub can_sleep: bool,
    pub dominance_group: i8,
    pub initial_linear_velocity: [f32; 3],
    pub initial_angular_velocity: [f32; 3],
    pub collider_enabled: bool,
    pub collider_shape: u8,
    pub collider_size: [f32; 3],
    pub collider_radius: f32,
    pub collider_height: f32,
    pub collider_offset: [f32; 3],
    pub collision_layer: u32,
    pub collision_mask: u32,
    pub trimesh_data: Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)>,
    pub model_collider: Option<ModelColliderPayload>,
    pub is_sensor: bool,
    pub is_character_body: bool,
    pub character_shape: u8,
    pub character_radius: f32,
    pub character_height: f32,
    pub character_offset: [f32; 3],
    pub character_slope_limit_deg: f32,
    pub character_step_height: f32,
    pub character_snap_distance: f32,
    pub character_skin_width: f32,
    pub character_push_force: f32,
}

impl Default for PhysicsBodyConfig {
    fn default() -> Self {
        Self {
            shape_kind: 0,
            enabled: false,
            is_static: false,
            body_type: 0,
            mass: 1.0,
            restitution: 0.35,
            gravity_scale: 1.0,
            friction: 0.55,
            linear_damping: 0.05,
            angular_damping: 0.08,
            ccd_enabled: false,
            lock_rotation: false,
            freeze_position: [false; 3],
            freeze_rotation: [false; 3],
            can_sleep: true,
            dominance_group: 0,
            initial_linear_velocity: [0.0; 3],
            initial_angular_velocity: [0.0; 3],
            collider_enabled: true,
            collider_shape: 0,
            collider_size: [0.0, 0.0, 0.0],
            collider_radius: 0.0,
            collider_height: 0.0,
            collider_offset: [0.0, 0.0, 0.0],
            collision_layer: 1,
            collision_mask: 0xFFFF_FFFF,
            trimesh_data: None,
            model_collider: None,
            is_sensor: false,
            is_character_body: false,
            character_shape: 0,
            character_radius: 0.4,
            character_height: 1.8,
            character_offset: [0.0, 0.9, 0.0],
            character_slope_limit_deg: 45.0,
            character_step_height: 0.35,
            character_snap_distance: 0.2,
            character_skin_width: 0.02,
            character_push_force: 8.0,
        }
    }
}

impl PhysicsBodyConfig {
    pub fn effective_body_type(&self) -> u8 {
        if self.body_type == 3 {
            3
        } else if self.body_type == 2 {
            2
        } else if self.body_type == 1 || self.is_static {
            1
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransformSnapshot {
    pub id: u64,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub physics: PhysicsBodyConfig,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyTransformUpdate {
    pub id: u64,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerZoneConfig {
    pub node_id: u64,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub half_extents: [f32; 3],
    pub one_shot: bool,
    pub enabled: bool,
    pub collision_layer: u32,
    pub collision_mask: u32,
}

impl Default for TriggerZoneConfig {
    fn default() -> Self {
        Self {
            node_id: 0,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            half_extents: [0.5, 0.5, 0.5],
            one_shot: false,
            enabled: true,
            collision_layer: 1,
            collision_mask: 0xFFFF_FFFF,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerEvent {
    pub zone_node_id: u64,
    pub entered_node_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeScriptAttachment {
    pub node_id: u64,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointSceneConfig {
    pub node_a: u64,
    pub node_b: u64,
    pub kind: u8,
    pub anchor_a: [f32; 3],
    pub anchor_b: [f32; 3],
    pub axis: [f32; 3],
    pub limits_enabled: bool,
    pub min_limit: f32,
    pub max_limit: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub rest_length: f32,
    pub breakable: bool,
    pub break_force: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterVolumeConfig {
    pub node_id: u64,
    pub position: [f32; 3],
    pub half_extents: [f32; 3],
    pub density: f32,
    pub drag: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindZoneConfig {
    pub node_id: u64,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub inv_rotation: [f32; 4],
    pub box_half_extents: [f32; 3],
    pub box_range: bool,
    pub strength: f32,
    pub turbulence: f32,
    pub gust_frequency: f32,
    pub radius: f32,
    pub is_radial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiTouchPhase {
    Down,
    Drag,
    Up,
}

struct CharacterBodyRuntime {
    handle: BodyHandle,
    config: CharacterMoveConfig,
    on_floor: bool,
    on_wall: bool,
    on_ceiling: bool,
    last_ground_velocity: Vec3,
}

struct NodeScriptRuntime {
    node_id: u64,
    vm: Vm,
    on_repeat: Option<(u16, u8)>,
    on_update: Option<(u16, u8)>,
    on_fixed_update: Option<(u16, u8)>,
    on_trigger: Option<(u16, u8)>,
    on_trigger_stay: Option<(u16, u8)>,
    on_trigger_exit: Option<(u16, u8)>,
    on_touch_down: Option<(u16, u8)>,
    on_touch_drag: Option<(u16, u8)>,
    on_touch_up: Option<(u16, u8)>,
    on_click: Option<(u16, u8)>,
    on_slider_change: Option<(u16, u8)>,
    on_toggle_change: Option<(u16, u8)>,
    on_joystick: Option<(u16, u8)>,
    on_collision: Option<(u16, u8)>,
    on_collision_enter: Option<(u16, u8)>,
    on_collision_exit: Option<(u16, u8)>,
    on_destroy: Option<(u16, u8)>,
    on_input: Option<(u16, u8)>,
    on_signal: Option<(u16, u8)>,
    faulted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlaytestAnimRequest {
    Play {
        node_id: u32,
        clip_name: String,
        looping: bool,
    },
    Stop {
        node_id: u32,
    },
    SetSpeed {
        node_id: u32,
        speed: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaytestTickOutput {
    pub script_result: Option<String>,
    pub elapsed_secs: f32,
    pub rotation_delta_y_deg: f32,
    pub body_updates: Vec<BodyTransformUpdate>,
    pub host_commands: Vec<HostCommand>,
    pub trigger_events: Vec<TriggerEvent>,
    pub collision_events: Vec<(u64, u64, bool)>,
    pub anim_requests: Vec<PlaytestAnimRequest>,
    pub script_errors: Vec<String>,
}

pub type PlaytestRuntime = PlaytestSession;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectActionBinding {
    pub name: String,
    pub keys: Vec<String>,
    pub gamepad_buttons: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TweenChannel {
    Pos,
    Rot,
    Scale,
}

#[derive(Clone, Debug)]
struct ActiveTween {
    node_id: u64,
    channel: TweenChannel,
    start: [f32; 3],
    target: [f32; 3],
    elapsed: f32,
    duration: f32,
    ease: u8,
}

fn eval_ease(ease: u8, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match ease {
        1 => t * t * t, // ease_in
        2 => {
            let u = 1.0 - t;
            1.0 - u * u * u // ease_out
        }
        3 => t * t * (3.0 - 2.0 * t), // ease_in_out (smoothstep)
        4 => {
            // ease_out_bounce
            let n1 = 7.5625;
            let d1 = 2.75;
            if t < 1.0 / d1 {
                n1 * t * t
            } else if t < 2.0 / d1 {
                let x = t - 1.5 / d1;
                n1 * x * x + 0.75
            } else if t < 2.5 / d1 {
                let x = t - 2.25 / d1;
                n1 * x * x + 0.9375
            } else {
                let x = t - 2.625 / d1;
                n1 * x * x + 0.984375
            }
        }
        _ => t, // linear
    }
}

#[derive(Clone, Debug, Default)]
struct ScriptedAnimClip {
    pos_keys: Vec<(f32, [f32; 3])>,
    rot_keys: Vec<(f32, [f32; 3])>,
    scale_keys: Vec<(f32, [f32; 3])>,
}

impl ScriptedAnimClip {
    fn insert_key(track: &mut Vec<(f32, [f32; 3])>, time: f32, val: [f32; 3]) {
        if let Some(existing) = track.iter_mut().find(|(t, _)| (*t - time).abs() < 1e-5) {
            existing.1 = val;
        } else {
            track.push((time, val));
            track.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }

    fn duration(&self) -> f32 {
        let p = self.pos_keys.last().map(|k| k.0).unwrap_or(0.0);
        let r = self.rot_keys.last().map(|k| k.0).unwrap_or(0.0);
        let s = self.scale_keys.last().map(|k| k.0).unwrap_or(0.0);
        p.max(r).max(s)
    }

    fn sample(track: &[(f32, [f32; 3])], t: f32) -> Option<[f32; 3]> {
        if track.is_empty() {
            return None;
        }
        if track.len() == 1 || t <= track[0].0 {
            return Some(track[0].1);
        }
        if t >= track[track.len() - 1].0 {
            return Some(track[track.len() - 1].1);
        }
        for w in track.windows(2) {
            let (t0, v0) = w[0];
            let (t1, v1) = w[1];
            if t >= t0 && t <= t1 {
                let span = (t1 - t0).max(1e-6);
                let alpha = ((t - t0) / span).clamp(0.0, 1.0);
                return Some([
                    v0[0] + (v1[0] - v0[0]) * alpha,
                    v0[1] + (v1[1] - v0[1]) * alpha,
                    v0[2] + (v1[2] - v0[2]) * alpha,
                ]);
            }
        }
        Some(track[track.len() - 1].1)
    }
}

#[derive(Clone, Debug)]
struct ActiveScriptedAnim {
    clip_name: String,
    time: f32,
    speed: f32,
    looping: bool,
}

pub struct PlaytestSession {
    state: PlaytestState,
    module: CompiledModule,
    vm: Vm,
    snapshots: Vec<TransformSnapshot>,
    physics: PhysicsWorld,
    physics_bodies: Vec<(u64, BodyHandle)>,
    elapsed_secs: f32,
    on_once: Option<(u16, u8)>,
    on_repeat: Option<(u16, u8)>,
    on_update: Option<(u16, u8)>,
    on_fixed_update: Option<(u16, u8)>,
    on_trigger: Option<(u16, u8)>,
    on_trigger_stay: Option<(u16, u8)>,
    on_trigger_exit: Option<(u16, u8)>,
    on_collision_enter: Option<(u16, u8)>,
    on_collision_exit: Option<(u16, u8)>,
    on_destroy: Option<(u16, u8)>,
    on_input: Option<(u16, u8)>,
    on_signal: Option<(u16, u8)>,
    main_fn: Option<(u16, u8)>,
    start_hooks_ran: bool,
    pending_commands: Vec<HostCommand>,
    cmd_scratch: Vec<HostCommand>,
    node_positions: HashMap<u64, [f32; 3]>,
    node_rotations: HashMap<u64, [f32; 3]>,
    node_scales: HashMap<u64, [f32; 3]>,
    node_collision_groups: HashMap<u64, (u32, u32)>,
    node_names: HashMap<String, u64>,
    node_tags: HashMap<u64, Vec<String>>,
    node_parents: HashMap<u64, u64>,
    character_bodies: HashMap<u64, CharacterBodyRuntime>,
    water_volumes: Vec<WaterVolumeConfig>,
    nav_crowd: crate::navmesh::NavCrowd,
    joint_handles: HashMap<u64, (bbe_physics::JointHandle, u8)>,
    wind_zones: Vec<WindZoneConfig>,
    ui_joysticks: HashMap<u64, [f32; 2]>,
    ui_buttons: HashMap<u64, bool>,
    script_vars: HashMap<String, f64>,
    save_path: Option<std::path::PathBuf>,
    save_store: crate::save_system::SaveStore,
    pending_scene_name: Option<String>,
    pending_instances: Vec<(String, [f32; 3], u32)>,
    node_physics: HashMap<u64, PhysicsBodyConfig>,
    active_camera_id: Option<u64>,
    last_step_dt: f32,
    triggers: Vec<TriggerZoneConfig>,
    active_overlaps: HashSet<(u64, u64)>,
    fired_one_shots: HashSet<u64>,
    node_scripts: Vec<NodeScriptRuntime>,
    on_collision: Option<(u16, u8)>,
    input: InputState,
    fixed_clock: FixedTimestep,
    interaction: crate::interaction::InteractionController,
    ai_agents: HashMap<u64, crate::ai_fsm::AiAgent>,
    action_bindings: Vec<ProjectActionBinding>,
    raw_keys_down: std::collections::HashSet<String>,
    prev_raw_keys_down: std::collections::HashSet<String>,
    prev_actions_down: std::collections::HashSet<String>,
    last_input_x: f32,
    last_input_y: f32,
    active_tweens: Vec<ActiveTween>,
    scripted_anims: HashMap<String, ScriptedAnimClip>,
    active_scripted_anims: HashMap<u64, ActiveScriptedAnim>,
    next_spawn_id: u32,
    script_timers: HashMap<String, f64>,
    script_timers_done: HashSet<String>,
    script_signals: HashMap<String, f64>,
    pending_signals: HashMap<String, f64>,
}

impl PlaytestSession {
    pub fn start(
        script_source: &str,
        snapshots: Vec<TransformSnapshot>,
    ) -> Result<Self, String> {
        let mut session = Self::start_deferred(script_source, snapshots)?;
        session.run_start_hooks()?;
        Ok(session)
    }

    pub fn run_start_hooks(&mut self) -> Result<(), String> {
        if self.start_hooks_ran {
            return Ok(());
        }
        self.start_hooks_ran = true;
        if let Some((id, 0)) = self.on_once {
            self.vm
                .call_id(id, &[])
                .map_err(|err| format_vm_error("on_once", err))?;
        }
        if let Some((id, 0)) = self.main_fn {
            self.vm
                .call_id(id, &[])
                .map_err(|err| format_vm_error("main", err))?;
        }
        self.vm.drain_host_commands_into(&mut self.pending_commands);
        Ok(())
    }

    pub fn start_deferred(
        script_source: &str,
        snapshots: Vec<TransformSnapshot>,
    ) -> Result<Self, String> {
        let module = compile_source(script_source)
            .map_err(|diags| format_diagnostics(script_source, &diags))?;

        let on_once = lookup_hook(&module, "on_once")
            .or_else(|| lookup_hook(&module, "on_start"))
            .or_else(|| lookup_hook(&module, "on_ready"));
        let on_repeat = lookup_hook(&module, "on_repeat");
        let on_update = lookup_hook(&module, "on_update");
        let on_fixed_update = lookup_hook(&module, "on_fixed_update")
            .or_else(|| lookup_hook(&module, "on_physics_update"));
        let on_trigger = lookup_hook(&module, "on_trigger")
            .or_else(|| lookup_hook(&module, "on_trigger_enter"));
        let on_trigger_stay = lookup_hook(&module, "on_trigger_stay");
        let on_trigger_exit = lookup_hook(&module, "on_trigger_exit");
        let on_collision = lookup_hook(&module, "on_collision");
        let on_collision_enter = lookup_hook(&module, "on_collision_enter");
        let on_collision_exit = lookup_hook(&module, "on_collision_exit");
        let on_destroy = lookup_hook(&module, "on_destroy");
        let on_input = lookup_hook(&module, "on_input");
        let on_signal = lookup_hook(&module, "on_signal");
        let main_fn = lookup_hook(&module, "main");

        let mut vm = Vm::new(module.clone());
        vm.set_elapsed_secs(0.0);
        let mut node_positions = HashMap::with_capacity(snapshots.len());
        let mut node_rotations = HashMap::with_capacity(snapshots.len());
        let mut node_scales = HashMap::with_capacity(snapshots.len());
        let mut node_collision_groups = HashMap::with_capacity(snapshots.len());
        let mut node_physics = HashMap::with_capacity(snapshots.len());
        for snap in &snapshots {
            node_physics.insert(snap.id, snap.physics.clone());
            vm.set_host_position(snap.id, snap.position);
            vm.set_host_rotation(snap.id, snap.rotation_deg);
            vm.set_host_scale(snap.id, snap.scale);
            node_positions.insert(snap.id, snap.position);
            node_rotations.insert(snap.id, snap.rotation_deg);
            node_scales.insert(snap.id, snap.scale);
            seed_physics_props(&mut vm, snap.id, &snap.physics);
            node_collision_groups.insert(
                snap.id,
                (
                    layer_index_to_mask(snap.physics.collision_layer),
                    snap.physics.collision_mask,
                ),
            );
        }
        let pending_commands = Vec::new();

        let mut physics = PhysicsWorld::default();
        let has_static_floor = snapshots.iter().any(|snap| {
            let is_static_body = snap.physics.effective_body_type() == 1;
            let has_solid_collider = snap.physics.enabled
                && is_static_body
                && snap.physics.collider_enabled
                && !snap.physics.is_sensor
                && snap.physics.shape_kind != 255
                && snap.physics.collider_shape != 255;
            if !has_solid_collider {
                return false;
            }
            let is_plane = snap.physics.shape_kind == 2
                || snap.physics.shape_kind == 4
                || snap.physics.collider_shape == 7;
            let sx = snap.scale[0].abs();
            let sy = snap.scale[1].abs();
            let sz = snap.scale[2].abs();
            let is_flat_wide_cube = (snap.physics.shape_kind == 0 || snap.physics.collider_shape == 1)
                && sy <= 1.0
                && sx.max(sz) >= 2.0;
            let has_trimesh_data = snap
                .physics
                .trimesh_data
                .as_ref()
                .is_some_and(|(verts, indices)| !verts.is_empty() && !indices.is_empty());
            let is_static_trimesh = match snap.physics.collider_shape {
                5 => has_trimesh_data,
                8 => match &snap.physics.model_collider {
                    Some(ModelColliderPayload::TriMesh(arc)) => {
                        !arc.0.is_empty() && !arc.1.is_empty()
                    }
                    Some(ModelColliderPayload::Compound(children)) => children.iter().any(|child| {
                        child
                            .static_trimesh
                            .as_ref()
                            .is_some_and(|arc| !arc.0.is_empty() && !arc.1.is_empty())
                    }),
                    Some(ModelColliderPayload::Heightfield { heights, .. }) => !heights.is_empty(),
                    Some(ModelColliderPayload::ConvexHull(_)) => false,
                    None => has_trimesh_data,
                },
                _ => false,
            };
            is_plane || is_flat_wide_cube || is_static_trimesh
        });
        if !has_static_floor {
            let mut ground_col = ColliderDesc::cuboid(Vec3::new(500.0, 0.5, 500.0));
            ground_col.friction = 0.72;
            ground_col.restitution = 0.0;
            physics.add_body_with_collider(
                RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)),
                ground_col,
            );
        }

        let mut physics_bodies = Vec::new();
        let mut character_bodies = HashMap::new();
        for snap in &snapshots {
            if snap.physics.is_character_body {
                let pos = Vec3::from_array(snap.position);
                let rot = euler_deg_to_quat(snap.rotation_deg);
                let mut body_desc = RigidBodyDesc::kinematic_position(pos);
                body_desc.rotation = rot;
                let r = snap.physics.character_radius.abs().max(0.05);
                let h = snap.physics.character_height.abs().max(r * 2.0);
                let hh = ((h - 2.0 * r) * 0.5).max(0.05);
                let (char_shape, mut col_desc) = match snap.physics.character_shape {
                    1 => (CharacterShapeDesc::Sphere { radius: r }, ColliderDesc::sphere(r)),
                    2 => (
                        CharacterShapeDesc::Cylinder { height: h, radius: r },
                        ColliderDesc::cylinder((h * 0.5).max(0.05), r),
                    ),
                    _ => (
                        CharacterShapeDesc::Capsule { height: h, radius: r },
                        ColliderDesc::capsule_y(hh, r),
                    ),
                };
                let layer_mask = layer_index_to_mask(snap.physics.collision_layer);
                col_desc.local_offset = Vec3::from_array(snap.physics.character_offset);
                col_desc.collision_layer = layer_mask;
                col_desc.collision_mask = snap.physics.collision_mask;
                let handle = physics.add_body_with_collider(body_desc, col_desc).0;
                physics.bind_node_id(snap.id, handle);
                physics_bodies.push((snap.id, handle));
                character_bodies.insert(
                    snap.id,
                    CharacterBodyRuntime {
                        handle,
                        config: CharacterMoveConfig {
                            shape: char_shape,
                            offset: snap.physics.character_skin_width.clamp(0.002, 0.2),
                            max_slope_deg: snap.physics.character_slope_limit_deg.clamp(5.0, 89.0),
                            step_height: snap.physics.character_step_height.max(0.0),
                            ground_snap: snap.physics.character_snap_distance > 0.0,
                            character_mass: snap.physics.mass.max(1.0),
                            push_force: snap.physics.character_push_force.clamp(0.0, 200.0),
                            collision_layer: layer_mask,
                            collision_mask: snap.physics.collision_mask,
                            autostep_dynamic_bodies: true,
                        },
                        on_floor: false,
                        on_wall: false,
                        on_ceiling: false,
                        last_ground_velocity: Vec3::ZERO,
                    },
                );
                continue;
            }
            if !snap.physics.enabled {
                continue;
            }
            let effective_type = snap.physics.effective_body_type();
            let pos = Vec3::from_array(snap.position);
            let rot = euler_deg_to_quat(snap.rotation_deg);
            let mut body_desc = match effective_type {
                1 => RigidBodyDesc::fixed(pos),
                2 => RigidBodyDesc::kinematic_position(pos),
                3 => RigidBodyDesc::kinematic_velocity(pos),
                _ => {
                    let mut d = RigidBodyDesc::dynamic(pos);
                    d.gravity_scale = snap.physics.gravity_scale.clamp(-5.0, 5.0);
                    d.linear_damping = snap.physics.linear_damping.clamp(0.0, 100.0);
                    d.angular_damping = snap.physics.angular_damping.clamp(0.0, 100.0);
                    d.ccd_enabled = snap.physics.ccd_enabled;
                    d.lock_rotations = snap.physics.lock_rotation;
                    d.freeze_position = snap.physics.freeze_position;
                    d.freeze_rotation = snap.physics.freeze_rotation;
                    d.can_sleep = snap.physics.can_sleep;
                    d.dominance_group = snap.physics.dominance_group;
                    d.linear_velocity = Vec3::from_array(snap.physics.initial_linear_velocity);
                    d.angular_velocity = Vec3::from_array(snap.physics.initial_angular_velocity);
                    d
                }
            };
            body_desc.rotation = rot;

            let skip_collider = !snap.physics.collider_enabled
                || snap.physics.shape_kind == 255
                || snap.physics.collider_shape == 255;

            let handle = if !skip_collider {
                let collider = build_collider_desc(snap);
                physics.add_body_with_collider(body_desc, collider).0
            } else {
                physics.add_body(body_desc)
            };
            physics.bind_node_id(snap.id, handle);
            if effective_type == 0 {
                physics.wake_body(handle);
            }
            if effective_type != 1 {
                physics_bodies.push((snap.id, handle));
            }
        }
        physics.prime_accumulator();
        Ok(Self {
            state: PlaytestState::Running,
            module,
            vm,
            snapshots,
            physics,
            physics_bodies,
            elapsed_secs: 0.0,
            on_once,
            on_repeat,
            on_update,
            on_fixed_update,
            on_trigger,
            on_trigger_stay,
            on_trigger_exit,
            on_collision_enter,
            on_collision_exit,
            on_destroy,
            on_input,
            on_signal,
            main_fn,
            start_hooks_ran: false,
            pending_commands,
            cmd_scratch: Vec::new(),
            node_positions,
            node_rotations,
            node_scales,
            node_collision_groups,
            node_names: HashMap::new(),
            node_tags: HashMap::new(),
            node_parents: HashMap::new(),
            character_bodies,
            water_volumes: Vec::new(),
            nav_crowd: crate::navmesh::NavCrowd::new(),
            joint_handles: HashMap::new(),
            wind_zones: Vec::new(),
            ui_joysticks: HashMap::new(),
            ui_buttons: HashMap::new(),
            script_vars: HashMap::new(),
            save_path: None,
            save_store: crate::save_system::SaveStore::default(),
            pending_scene_name: None,
            pending_instances: Vec::new(),
            node_physics,
            active_camera_id: None,
            last_step_dt: 1.0 / 60.0,
            triggers: Vec::new(),
            active_overlaps: HashSet::new(),
            fired_one_shots: HashSet::new(),
            node_scripts: Vec::new(),
            on_collision,
            input: InputState::new(),
            fixed_clock: FixedTimestep::new(1.0 / 60.0, 8),
            interaction: crate::interaction::InteractionController::new(crate::interaction::GrabConfig::default()),
            ai_agents: HashMap::new(),
            action_bindings: Vec::new(),
            raw_keys_down: std::collections::HashSet::new(),
            prev_raw_keys_down: std::collections::HashSet::new(),
            prev_actions_down: std::collections::HashSet::new(),
            last_input_x: 0.0,
            last_input_y: 0.0,
            active_tweens: Vec::new(),
            scripted_anims: HashMap::new(),
            active_scripted_anims: HashMap::new(),
            next_spawn_id: 100_000,
            script_timers: HashMap::new(),
            script_timers_done: HashSet::new(),
            script_signals: HashMap::new(),
            pending_signals: HashMap::new(),
        })
    }

    pub fn set_physics_settings(
        &mut self,
        gravity_y: f32,
        solver_iterations: usize,
        fixed_dt: f32,
    ) {
        self.physics.set_config(gravity_y, solver_iterations, fixed_dt);
    }

    pub fn apply_project_runtime_settings(
        &mut self,
        app_name: &str,
        version_name: &str,
        target_fps: u32,
        gravity_y: f32,
        window_width: u32,
        window_height: u32,
        vsync: bool,
        gi_quality: &str,
    ) {
        let apply = |vm: &mut Vm| {
            vm.set_host_project_text("app_name", app_name);
            vm.set_host_project_text("version_name", version_name);
            vm.set_host_project_num("target_fps", f64::from(target_fps));
            vm.set_host_project_num("gravity_y", f64::from(gravity_y));
            vm.set_host_project_num("window_width", f64::from(window_width));
            vm.set_host_project_num("window_height", f64::from(window_height));
            vm.set_host_project_num("vsync", if vsync { 1.0 } else { 0.0 });
            vm.set_host_project_text("gi_quality", gi_quality);
        };
        apply(&mut self.vm);
        for ns in &mut self.node_scripts {
            apply(&mut ns.vm);
        }
    }

    pub fn set_triggers(&mut self, triggers: Vec<TriggerZoneConfig>) {
        self.triggers = triggers;
    }

    pub fn set_node_metadata(&mut self, metadata: Vec<(u64, String, Option<u64>)>) {
        self.node_names.clear();
        self.node_parents.clear();
        for (id, name, parent) in metadata {
            self.node_names.insert(name.clone(), id);
            self.vm.set_host_node_name(name.clone(), id);
            if let Some(pid) = parent {
                self.node_parents.insert(id, pid);
                self.vm.set_host_node_parent(id, pid);
            }
            for ns in &mut self.node_scripts {
                ns.vm.set_host_node_name(name.clone(), id);
                if let Some(pid) = parent {
                    ns.vm.set_host_node_parent(id, pid);
                }
            }
        }
    }

    pub fn set_joints(&mut self, joints: Vec<JointSceneConfig>) {
        for j in joints {
            let Some(ha) = self.physics.body_handle_for_node(j.node_a) else {
                continue;
            };
            let Some(hb) = self.physics.body_handle_for_node(j.node_b) else {
                continue;
            };
            let limits = if j.limits_enabled {
                Some([j.min_limit, j.max_limit])
            } else {
                None
            };
            let kind = match j.kind {
                1 => JointDescKind::Hinge {
                    axis: Vec3::from_array(j.axis),
                    limits,
                },
                2 => JointDescKind::Ball,
                3 => JointDescKind::Slider {
                    axis: Vec3::from_array(j.axis),
                    limits,
                },
                4 => JointDescKind::Spring {
                    rest_length: j.rest_length,
                    stiffness: j.stiffness,
                    damping: j.damping,
                },
                _ => JointDescKind::Fixed,
            };
            let desc = JointDesc {
                kind,
                local_anchor1: Vec3::from_array(j.anchor_a),
                local_anchor2: Vec3::from_array(j.anchor_b),
                contacts_enabled: false,
                breakable: j.breakable,
                break_force: j.break_force,
            };
            let jh = self.physics.add_joint(ha, hb, &desc);
            self.joint_handles.insert(j.node_b, (jh, j.kind));
            self.joint_handles.entry(j.node_a).or_insert((jh, j.kind));
        }
    }

    pub fn set_water_volumes(&mut self, waters: Vec<WaterVolumeConfig>) {
        self.water_volumes = waters;
    }

    pub fn set_navmeshes(&mut self, navmeshes: Vec<crate::navmesh::NavMesh>) {
        self.nav_crowd.set_navmeshes(navmeshes);
    }

    pub fn add_off_mesh_link(&mut self, link: crate::navmesh::OffMeshLink) {
        self.nav_crowd.add_off_mesh_link(link);
    }

    pub fn set_nav_dynamic_obstacles(&mut self, obstacles: &[crate::navmesh::NavObstacleBox], radius: f32) {
        self.nav_crowd.set_dynamic_obstacles(obstacles, radius);
    }

    pub fn set_wind_zones(&mut self, winds: Vec<WindZoneConfig>) {
        self.wind_zones = winds;
    }

    pub fn active_camera_id(&self) -> Option<u64> {
        self.active_camera_id
    }

    /// Synchronize live Global Illumination settings into the main and node VMs
    /// so BB `get_gi_*()` calls always observe the current live renderer state.
    pub fn set_host_gi(&mut self, gi: bbe_bb::HostGiState) {
        self.vm.set_host_gi(gi);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_gi(gi);
        }
    }

    pub fn set_ui_joystick(&mut self, node_id: u64, x: f32, y: f32) -> Result<Vec<HostCommand>, String> {
        let cx = x.clamp(-1.0, 1.0);
        let cy = y.clamp(-1.0, 1.0);
        self.ui_joysticks.insert(node_id, [cx, cy]);
        self.vm.set_host_joystick(node_id, cx, cy);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_joystick(node_id, cx, cy);
            if ns.node_id == node_id {
                ns.vm.set_host_joystick(0, cx, cy);
            }
        }
        let mut emitted = Vec::new();
        for ns in &mut self.node_scripts {
            if ns.node_id != node_id {
                continue;
            }
            if let Some((id, arity)) = ns.on_joystick {
                match arity {
                    0 => {
                        ns.vm.call_id(id, &[])
                            .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_joystick", err)))?;
                    }
                    2 => {
                        ns.vm.call_id(id, &[Value::from_f64(f64::from(cx)), Value::from_f64(f64::from(cy))])
                            .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_joystick", err)))?;
                    }
                    _ => {}
                }
                self.cmd_scratch.clear();
                ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                for cmd in self.cmd_scratch.drain(..) {
                    emitted.push(retarget_node_cmd(cmd, ns.node_id));
                }
            }
        }
        if !emitted.is_empty() {
            self.apply_commands_to_state_and_physics(&emitted);
        }
        Ok(emitted)
    }

    pub fn set_ui_button(&mut self, node_id: u64, pressed: bool, clicked: bool) -> Result<Vec<HostCommand>, String> {
        self.ui_buttons.insert(node_id, pressed);
        self.vm.set_host_button(node_id, pressed);
        if clicked {
            self.vm.set_host_button_clicked(node_id, true);
        }
        for ns in &mut self.node_scripts {
            ns.vm.set_host_button(node_id, pressed);
            if clicked {
                ns.vm.set_host_button_clicked(node_id, true);
            }
            if ns.node_id == node_id {
                ns.vm.set_host_button(0, pressed);
                if clicked {
                    ns.vm.set_host_button_clicked(0, true);
                }
            }
        }
        let mut emitted = Vec::new();
        if clicked {
            for ns in &mut self.node_scripts {
                if ns.node_id != node_id {
                    continue;
                }
                if let Some((id, 0)) = ns.on_click {
                    ns.vm.call_id(id, &[])
                        .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_click", err)))?;
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
            }
        }
        if !emitted.is_empty() {
            self.apply_commands_to_state_and_physics(&emitted);
        }
        Ok(emitted)
    }

    pub fn sync_ui_control_state(&mut self, node_id: u64, progress: f32, checked: bool) {
        self.vm.set_host_ui_progress(node_id, progress);
        self.vm.set_host_ui_checked(node_id, checked);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_ui_progress(node_id, progress);
            ns.vm.set_host_ui_checked(node_id, checked);
            if ns.node_id == node_id {
                ns.vm.set_host_ui_progress(0, progress);
                ns.vm.set_host_ui_checked(0, checked);
            }
        }
    }

    pub fn set_ui_slider(&mut self, node_id: u64, value: f32) -> Result<Vec<HostCommand>, String> {
        self.vm.set_host_ui_progress(node_id, value);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_ui_progress(node_id, value);
            if ns.node_id == node_id {
                ns.vm.set_host_ui_progress(0, value);
            }
        }
        let mut emitted = Vec::new();
        for ns in &mut self.node_scripts {
            if ns.node_id != node_id {
                continue;
            }
            match ns.on_slider_change {
                Some((id, 1)) => {
                    ns.vm
                        .call_id(id, &[Value::from_f64(f64::from(value))])
                        .map_err(|err| {
                            format!("Node #{}: {}", ns.node_id, format_vm_error("on_slider_change", err))
                        })?;
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
                Some((id, 0)) => {
                    ns.vm.call_id(id, &[]).map_err(|err| {
                        format!("Node #{}: {}", ns.node_id, format_vm_error("on_slider_change", err))
                    })?;
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
                _ => {}
            }
        }
        if !emitted.is_empty() {
            self.apply_commands_to_state_and_physics(&emitted);
        }
        Ok(emitted)
    }

    pub fn set_ui_toggle(&mut self, node_id: u64, checked: bool) -> Result<Vec<HostCommand>, String> {
        self.vm.set_host_ui_checked(node_id, checked);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_ui_checked(node_id, checked);
            if ns.node_id == node_id {
                ns.vm.set_host_ui_checked(0, checked);
            }
        }
        let mut emitted = Vec::new();
        for ns in &mut self.node_scripts {
            if ns.node_id != node_id {
                continue;
            }
            match ns.on_toggle_change {
                Some((id, 1)) => {
                    ns.vm
                        .call_id(id, &[Value::from_f64(if checked { 1.0 } else { 0.0 })])
                        .map_err(|err| {
                            format!("Node #{}: {}", ns.node_id, format_vm_error("on_toggle_change", err))
                        })?;
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
                Some((id, 0)) => {
                    ns.vm.call_id(id, &[]).map_err(|err| {
                        format!("Node #{}: {}", ns.node_id, format_vm_error("on_toggle_change", err))
                    })?;
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
                _ => {}
            }
        }
        if !emitted.is_empty() {
            self.apply_commands_to_state_and_physics(&emitted);
        }
        Ok(emitted)
    }

    pub fn fire_ui_touch(
        &mut self,
        node_id: u64,
        phase: UiTouchPhase,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    ) -> Result<Vec<HostCommand>, String> {
        let mut emitted = Vec::new();
        for ns in &mut self.node_scripts {
            if ns.node_id != node_id {
                continue;
            }
            let (hook_name, hook, args): (&str, Option<(u16, u8)>, [f64; 2]) = match phase {
                UiTouchPhase::Down => ("on_touch_down", ns.on_touch_down, [f64::from(x), f64::from(y)]),
                UiTouchPhase::Drag => ("on_touch_drag", ns.on_touch_drag, [f64::from(dx), f64::from(dy)]),
                UiTouchPhase::Up => ("on_touch_up", ns.on_touch_up, [f64::from(x), f64::from(y)]),
            };
            if let Some((id, arity)) = hook {
                match arity {
                    0 => {
                        ns.vm.call_id(id, &[])
                            .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error(hook_name, err)))?;
                    }
                    2 => {
                        ns.vm.call_id(id, &[Value::from_f64(args[0]), Value::from_f64(args[1])])
                            .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error(hook_name, err)))?;
                    }
                    _ => {}
                }
                self.cmd_scratch.clear();
                ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                for cmd in self.cmd_scratch.drain(..) {
                    emitted.push(retarget_node_cmd(cmd, ns.node_id));
                }
            }
        }
        if !emitted.is_empty() {
            self.apply_commands_to_state_and_physics(&emitted);
        }
        Ok(emitted)
    }

    pub fn character_flags(&self, node_id: u64) -> Option<(bool, bool, bool)> {
        self.character_bodies
            .get(&node_id)
            .map(|c| (c.on_floor, c.on_wall, c.on_ceiling))
    }

    pub fn node_position(&self, node_id: u64) -> Option<[f32; 3]> {
        self.node_positions.get(&node_id).copied()
    }

    pub fn node_rotation(&self, node_id: u64) -> Option<[f32; 3]> {
        self.node_rotations.get(&node_id).copied()
    }

    pub fn set_input(&mut self, input_x: f32, input_y: f32, pressed_mask: u64) {
        self.last_input_x = input_x.clamp(-1.0, 1.0);
        self.last_input_y = input_y.clamp(-1.0, 1.0);
        self.vm.set_host_input(input_x, input_y, pressed_mask);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_input(input_x, input_y, pressed_mask);
        }
    }

    pub fn set_action_bindings(&mut self, bindings: Vec<ProjectActionBinding>) {
        self.action_bindings = bindings;
    }

    pub fn set_raw_keys_down(&mut self, keys: std::collections::HashSet<String>) {
        self.raw_keys_down = keys
            .into_iter()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
    }

    fn sync_input_actions_to_vms(&mut self) {
        let keys_down = self.raw_keys_down.clone();
        let keys_just_pressed: std::collections::HashSet<String> = keys_down
            .difference(&self.prev_raw_keys_down)
            .cloned()
            .collect();

        let mut actions_down: HashMap<String, f32> = HashMap::new();
        for binding in &self.action_bindings {
            let name_lc = binding.name.trim().to_ascii_lowercase();
            if name_lc.is_empty() {
                continue;
            }
            let mut strength = 0.0_f32;
            for k in &binding.keys {
                if keys_down.contains(&k.trim().to_ascii_lowercase()) {
                    strength = 1.0;
                    break;
                }
            }
            if strength <= 0.0 {
                for b in &binding.gamepad_buttons {
                    let blc = b.trim().to_ascii_lowercase();
                    if keys_down.contains(&blc) || keys_down.contains(&format!("gamepad_{blc}")) {
                        strength = 1.0;
                        break;
                    }
                }
            }
            if strength <= 0.0 {
                match name_lc.as_str() {
                    "move_left" if self.last_input_x < -0.05 => strength = (-self.last_input_x).clamp(0.0, 1.0),
                    "move_right" if self.last_input_x > 0.05 => strength = self.last_input_x.clamp(0.0, 1.0),
                    "move_forward" if self.last_input_y > 0.05 => strength = self.last_input_y.clamp(0.0, 1.0),
                    "move_back" if self.last_input_y < -0.05 => strength = (-self.last_input_y).clamp(0.0, 1.0),
                    _ => {}
                }
            }
            if strength > 0.0 {
                actions_down.insert(name_lc, strength);
            }
        }

        let current_action_names: std::collections::HashSet<String> =
            actions_down.keys().cloned().collect();
        let actions_just_pressed: std::collections::HashSet<String> = current_action_names
            .difference(&self.prev_actions_down)
            .cloned()
            .collect();

        self.vm.set_host_input_actions(
            actions_down.clone(),
            actions_just_pressed.clone(),
            keys_down.clone(),
            keys_just_pressed.clone(),
        );
        let (mouse_dx, mouse_dy) = self.mouse_look_delta();
        self.vm.set_host_mouse_delta(mouse_dx, mouse_dy);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_input_actions(
                actions_down.clone(),
                actions_just_pressed.clone(),
                keys_down.clone(),
                keys_just_pressed.clone(),
            );
            ns.vm.set_host_mouse_delta(mouse_dx, mouse_dy);
        }

        self.prev_raw_keys_down = keys_down;
        self.prev_actions_down = current_action_names;
    }

    pub fn input(&self) -> &InputState {
        &self.input
    }

    pub fn input_mut(&mut self) -> &mut InputState {
        &mut self.input
    }

    pub fn set_key(&mut self, key: KeyCode, pressed: bool) {
        self.input.keyboard.set_key(key, pressed);
    }

    pub fn set_mouse_delta(&mut self, dx: f32, dy: f32) {
        self.input.mouse.push_relative_delta(dx, dy);
    }

    pub fn set_pointer_locked(&mut self, locked: bool) {
        self.input.mouse.pointer_locked = locked;
    }

    pub fn mouse_look_delta(&self) -> (f32, f32) {
        self.input.mouse.look_delta().into()
    }

    /// Synchronizes `InputState` (keyboard/mouse/gamepad/action map) into the script VMs.
    pub fn sync_input_to_vms(&mut self) {
        self.input.sync_mapped_actions();
        let mut ix = 0.0f32;
        let mut iy = 0.0f32;
        if self.input.keyboard.is_pressed(KeyCode::A)
            || self.input.keyboard.is_pressed(KeyCode::ArrowLeft)
        {
            ix -= 1.0;
        }
        if self.input.keyboard.is_pressed(KeyCode::D)
            || self.input.keyboard.is_pressed(KeyCode::ArrowRight)
        {
            ix += 1.0;
        }
        if self.input.keyboard.is_pressed(KeyCode::W)
            || self.input.keyboard.is_pressed(KeyCode::ArrowUp)
        {
            iy += 1.0;
        }
        if self.input.keyboard.is_pressed(KeyCode::S)
            || self.input.keyboard.is_pressed(KeyCode::ArrowDown)
        {
            iy -= 1.0;
        }
        {
            let ls = self.input.gamepad.left_stick();
            if ls.x.abs() > 0.05 {
                ix = (ix + ls.x).clamp(-1.0, 1.0);
            }
            if ls.y.abs() > 0.05 {
                iy = (iy + ls.y).clamp(-1.0, 1.0);
            }
        }
        let mut mask = 0u64;
        if self.input.keyboard.is_pressed(KeyCode::Space) {
            mask |= 1 << 0;
        }
        if self.input.keyboard.is_pressed(KeyCode::LeftShift) {
            mask |= 1 << 1;
        }
        if self.input.keyboard.is_pressed(KeyCode::E) {
            mask |= 1 << 2;
        }
        if self.input.keyboard.is_pressed(KeyCode::F) {
            mask |= 1 << 3;
        }
        if self.input.keyboard.is_pressed(KeyCode::LeftControl)
            || self.input.keyboard.is_pressed(KeyCode::C)
        {
            mask |= 1 << 4;
        }
        if ix != 0.0 || iy != 0.0 || mask != 0 {
            self.set_input(ix, iy, mask);
        }
        let mouse = self.input.mouse.position;
        let delta = self.input.mouse.look_delta();
        let mut buttons = 0u8;
        let mut just = 0u8;
        if self.input.mouse.is_pressed(bbe_input::MouseButton::Left) {
            buttons |= 1;
        }
        if self.input.mouse.is_pressed(bbe_input::MouseButton::Right) {
            buttons |= 2;
        }
        if self.input.mouse.is_pressed(bbe_input::MouseButton::Middle) {
            buttons |= 4;
        }
        if self.input.mouse.just_pressed(bbe_input::MouseButton::Left) {
            just |= 1;
        }
        if self.input.mouse.just_pressed(bbe_input::MouseButton::Right) {
            just |= 2;
        }
        if self.input.mouse.just_pressed(bbe_input::MouseButton::Middle) {
            just |= 4;
        }
        let ls = self.input.gamepad.left_stick();
        let connected = ls.x.abs() > 0.0
            || ls.y.abs() > 0.0
            || self.input.gamepad.is_pressed(bbe_input::GamepadButton::South)
            || self.input.gamepad.is_pressed(bbe_input::GamepadButton::East)
            || self.input.gamepad.is_pressed(bbe_input::GamepadButton::West)
            || self.input.gamepad.is_pressed(bbe_input::GamepadButton::North)
            || self.input.gamepad.is_pressed(bbe_input::GamepadButton::Start);
        let mut pad_buttons = std::collections::HashSet::new();
        let named = [
            (bbe_input::GamepadButton::South, "south"),
            (bbe_input::GamepadButton::East, "east"),
            (bbe_input::GamepadButton::West, "west"),
            (bbe_input::GamepadButton::North, "north"),
            (bbe_input::GamepadButton::Start, "start"),
            (bbe_input::GamepadButton::Select, "select"),
        ];
        for (btn, name) in named {
            if self.input.gamepad.is_pressed(btn) {
                pad_buttons.insert(name.to_string());
            }
        }
        let mut touches = Vec::new();
        let mut just_touch = Vec::new();
        for p in self.input.touches.active_touches() {
            touches.push([p.position.x, p.position.y]);
            just_touch.push(matches!(p.phase, bbe_input::TouchPhase::Began));
        }
        self.vm.set_host_mouse(mouse.x, mouse.y, delta.x, delta.y, buttons, just);
        self.vm
            .set_host_gamepad(ls.x, ls.y, pad_buttons.clone(), connected);
        self.vm.set_host_touches(touches.clone(), just_touch.clone());
        for ns in &mut self.node_scripts {
            ns.vm
                .set_host_mouse(mouse.x, mouse.y, delta.x, delta.y, buttons, just);
            ns.vm
                .set_host_gamepad(ls.x, ls.y, pad_buttons.clone(), connected);
            ns.vm.set_host_touches(touches.clone(), just_touch.clone());
        }
        self.input.mouse.begin_frame();
    }

    /// Hot-reloads the main scene script without restarting physics or resetting node state.
    pub fn hot_reload_main_script(&mut self, new_source: &str) -> Result<u64, String> {
        let new_module = compile_source(new_source)
            .map_err(|diags| format_diagnostics(new_source, &diags))?;
        self.on_once = lookup_hook(&new_module, "on_once")
            .or_else(|| lookup_hook(&new_module, "on_start"))
            .or_else(|| lookup_hook(&new_module, "on_ready"));
        self.on_repeat = lookup_hook(&new_module, "on_repeat");
        self.on_update = lookup_hook(&new_module, "on_update");
        self.on_fixed_update = lookup_hook(&new_module, "on_fixed_update")
            .or_else(|| lookup_hook(&new_module, "on_physics_update"));
        self.on_trigger = lookup_hook(&new_module, "on_trigger")
            .or_else(|| lookup_hook(&new_module, "on_trigger_enter"));
        self.on_trigger_stay = lookup_hook(&new_module, "on_trigger_stay");
        self.on_trigger_exit = lookup_hook(&new_module, "on_trigger_exit");
        self.on_collision = lookup_hook(&new_module, "on_collision");
        self.on_collision_enter = lookup_hook(&new_module, "on_collision_enter");
        self.on_collision_exit = lookup_hook(&new_module, "on_collision_exit");
        self.on_destroy = lookup_hook(&new_module, "on_destroy");
        self.on_input = lookup_hook(&new_module, "on_input");
        self.on_signal = lookup_hook(&new_module, "on_signal");
        self.main_fn = lookup_hook(&new_module, "main");
        self.module = new_module.clone();
        self.vm.hot_reload(new_module);
        Ok(self.vm.module_version())
    }

    /// Hot-reloads a node's attached script in place and clears any prior fault state.
    pub fn hot_reload_node_script(
        &mut self,
        node_id: u64,
        new_source: &str,
    ) -> Result<u64, String> {
        let new_module = compile_source(new_source)
            .map_err(|diags| format!("Node #{node_id}: {}", format_diagnostics(new_source, &diags)))?;
        let Some(ns) = self.node_scripts.iter_mut().find(|n| n.node_id == node_id) else {
            return Err(format!("Node #{node_id} has no attached script to hot-reload"));
        };
        ns.on_repeat = lookup_hook(&new_module, "on_repeat");
        ns.on_update = lookup_hook(&new_module, "on_update");
        ns.on_fixed_update = lookup_hook(&new_module, "on_fixed_update")
            .or_else(|| lookup_hook(&new_module, "on_physics_update"));
        ns.on_trigger = lookup_hook(&new_module, "on_trigger")
            .or_else(|| lookup_hook(&new_module, "on_trigger_enter"));
        ns.on_trigger_stay = lookup_hook(&new_module, "on_trigger_stay");
        ns.on_trigger_exit = lookup_hook(&new_module, "on_trigger_exit");
        ns.on_touch_down = lookup_hook(&new_module, "on_touch_down");
        ns.on_touch_drag = lookup_hook(&new_module, "on_touch_drag");
        ns.on_touch_up = lookup_hook(&new_module, "on_touch_up");
        ns.on_click = lookup_hook(&new_module, "on_click");
        ns.on_slider_change = lookup_hook(&new_module, "on_slider_change");
        ns.on_toggle_change = lookup_hook(&new_module, "on_toggle_change");
        ns.on_joystick = lookup_hook(&new_module, "on_joystick");
        ns.on_collision = lookup_hook(&new_module, "on_collision");
        ns.on_collision_enter = lookup_hook(&new_module, "on_collision_enter");
        ns.on_collision_exit = lookup_hook(&new_module, "on_collision_exit");
        ns.on_destroy = lookup_hook(&new_module, "on_destroy");
        ns.on_input = lookup_hook(&new_module, "on_input");
        ns.on_signal = lookup_hook(&new_module, "on_signal");
        ns.faulted = false;
        ns.vm.hot_reload(new_module);
        Ok(ns.vm.module_version())
    }

    /// Configures the persistent atomic save file path (e.g. `<project>/saves/save_slot_0.json`),
    /// loads any existing checksum-verified save (with `.json.bak` auto-recovery), and seeds all VMs.
    pub fn set_save_path(&mut self, path: impl Into<std::path::PathBuf>) {
        let p = path.into();
        self.save_store = crate::save_system::SaveStore::load_or_default(&p);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
            self.vm.set_host_user_data_path(parent.to_string_lossy().into_owned());
            for ns in &mut self.node_scripts {
                ns.vm.set_host_user_data_path(parent.to_string_lossy().into_owned());
            }
        }
        self.save_path = Some(p);
        self.sync_save_store_to_vms();
    }

    pub fn set_user_data_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        let dir = dir.into();
        let _ = std::fs::create_dir_all(&dir);
        self.set_save_path(dir.join("save_slot_0.json"));
    }

    pub fn use_default_user_data_dir(&mut self, project_name: &str) {
        let dir = default_user_data_dir(project_name);
        self.set_user_data_dir(dir);
    }

    pub fn pending_scene_name(&self) -> Option<&str> {
        self.pending_scene_name.as_deref()
    }

    pub fn pending_instances(&self) -> &[(String, [f32; 3], u32)] {
        &self.pending_instances
    }

    pub fn script_var(&self, key: &str) -> Option<f64> {
        self.script_vars.get(key).copied()
    }

    pub fn save_store(&self) -> &crate::save_system::SaveStore {
        &self.save_store
    }

    fn sync_save_store_to_vms(&mut self) {
        self.vm.clear_host_save_vars();
        for (k, &v) in &self.save_store.numbers {
            self.vm.set_host_save_var(k.clone(), v);
        }
        for (k, v) in &self.save_store.strings {
            self.vm.set_host_save_str(k.clone(), v.clone());
        }
        for ns in &mut self.node_scripts {
            ns.vm.clear_host_save_vars();
            for (k, &v) in &self.save_store.numbers {
                ns.vm.set_host_save_var(k.clone(), v);
            }
            for (k, v) in &self.save_store.strings {
                ns.vm.set_host_save_str(k.clone(), v.clone());
            }
        }
    }

    pub fn attach_node_scripts(&mut self, scripts: Vec<NodeScriptAttachment>) -> Result<(), String> {
        self.node_scripts.clear();
        for att in scripts {
            if att.source.trim().is_empty() {
                continue;
            }
            let module = compile_source(&att.source)
                .map_err(|diags| format!("Node #{}: {}", att.node_id, format_diagnostics(&att.source, &diags)))?;
            let on_once = lookup_hook(&module, "on_once")
                .or_else(|| lookup_hook(&module, "on_start"))
                .or_else(|| lookup_hook(&module, "on_ready"));
            let on_repeat = lookup_hook(&module, "on_repeat");
            let on_update = lookup_hook(&module, "on_update");
            let on_fixed_update = lookup_hook(&module, "on_fixed_update")
                .or_else(|| lookup_hook(&module, "on_physics_update"));
            let on_trigger = lookup_hook(&module, "on_trigger")
                .or_else(|| lookup_hook(&module, "on_trigger_enter"));
            let on_trigger_stay = lookup_hook(&module, "on_trigger_stay");
            let on_trigger_exit = lookup_hook(&module, "on_trigger_exit");
            let on_touch_down = lookup_hook(&module, "on_touch_down");
            let on_touch_drag = lookup_hook(&module, "on_touch_drag");
            let on_touch_up = lookup_hook(&module, "on_touch_up");
            let on_click = lookup_hook(&module, "on_click");
            let on_slider_change = lookup_hook(&module, "on_slider_change");
            let on_toggle_change = lookup_hook(&module, "on_toggle_change");
            let on_joystick = lookup_hook(&module, "on_joystick");
            let on_collision = lookup_hook(&module, "on_collision");
            let on_collision_enter = lookup_hook(&module, "on_collision_enter");
            let on_collision_exit = lookup_hook(&module, "on_collision_exit");
            let on_destroy = lookup_hook(&module, "on_destroy");
            let on_input = lookup_hook(&module, "on_input");
            let on_signal = lookup_hook(&module, "on_signal");
            let mut vm = Vm::new(module);
            vm.set_elapsed_secs(self.elapsed_secs);
            vm.set_host_self_id(att.node_id);
            for (name, &nid) in &self.node_names {
                vm.set_host_node_name(name.clone(), nid);
            }
            for (&nid, &pid) in &self.node_parents {
                vm.set_host_node_parent(nid, pid);
            }
            for (&nid, &pos) in &self.node_positions {
                vm.set_host_position(nid, pos);
                if nid == att.node_id {
                    vm.set_host_position(0, pos);
                }
            }
            for (&nid, &rot) in &self.node_rotations {
                vm.set_host_rotation(nid, rot);
                if nid == att.node_id {
                    vm.set_host_rotation(0, rot);
                }
            }
            for (k, &v) in &self.save_store.numbers {
                vm.set_host_save_var(k.clone(), v);
            }
            for (k, v) in &self.save_store.strings {
                vm.set_host_save_str(k.clone(), v.clone());
            }
            if let Some(parent) = self.save_path.as_ref().and_then(|p| p.parent()) {
                vm.set_host_user_data_path(parent.to_string_lossy().into_owned());
            }
            for (&nid, tags) in &self.node_tags {
                for tag in tags {
                    vm.add_host_node_tag(nid, tag.clone());
                }
            }
            if let Some((id, 0)) = on_once {
                vm.call_id(id, &[])
                    .map_err(|err| format!("Node #{}: {}", att.node_id, format_vm_error("on_once", err)))?;
            }
            self.cmd_scratch.clear();
            vm.drain_host_commands_into(&mut self.cmd_scratch);
            for cmd in self.cmd_scratch.drain(..) {
                self.pending_commands.push(retarget_node_cmd(cmd, att.node_id));
            }
            self.node_scripts.push(NodeScriptRuntime {
                node_id: att.node_id,
                vm,
                on_repeat,
                on_update,
                on_fixed_update,
                on_trigger,
                on_trigger_stay,
                on_trigger_exit,
                on_touch_down,
                on_touch_drag,
                on_touch_up,
                on_click,
                on_slider_change,
                on_toggle_change,
                on_joystick,
                on_collision,
                on_collision_enter,
                on_collision_exit,
                on_destroy,
                on_input,
                on_signal,
                faulted: false,
            });
        }
        Ok(())
    }

    pub fn state(&self) -> PlaytestState {
        self.state
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.state != PlaytestState::Stopped {
            self.state = if paused {
                PlaytestState::Paused
            } else {
                PlaytestState::Running
            };
        }
    }

    pub fn is_paused(&self) -> bool {
        self.state == PlaytestState::Paused
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed_secs
    }

    pub fn module(&self) -> &CompiledModule {
        &self.module
    }

    pub fn snapshots(&self) -> &[TransformSnapshot] {
        &self.snapshots
    }

    pub fn physics_body_count(&self) -> usize {
        self.physics_bodies.len()
    }

    pub fn live_body_mass(&self, node_id: u64) -> Option<f32> {
        let handle = self.physics.body_handle_for_node(node_id)?;
        self.physics.body_mass(handle)
    }

    pub fn live_body_is_dynamic(&self, node_id: u64) -> bool {
        self.physics_bodies.iter().any(|&(id, _)| id == node_id)
            && self
                .node_physics
                .get(&node_id)
                .is_some_and(|cfg| cfg.effective_body_type() == 0)
    }

    fn rebuild_node_physics(&mut self, node_id: u64) {
        let Some(cfg) = self.node_physics.get(&node_id).cloned() else {
            return;
        };
        if let Some(handle) = self.physics.body_handle_for_node(node_id) {
            if let Some(tf) = self.physics.body_transform(handle) {
                self.node_positions.insert(node_id, tf.position.to_array());
            }
            if !cfg.enabled && !cfg.is_character_body {
                let _ = self.physics.set_body_enabled(handle, false);
                self.physics_bodies.retain(|&(id, _)| id != node_id);
                self.character_bodies.remove(&node_id);
                self.physics.sync_query_pipeline();
                return;
            }
            let _ = self.physics.set_body_enabled(handle, true);
            let pos = self
                .node_positions
                .get(&node_id)
                .copied()
                .unwrap_or([0.0; 3]);
            let rot_deg = self
                .node_rotations
                .get(&node_id)
                .copied()
                .unwrap_or([0.0; 3]);
            let scale = self.node_scales.get(&node_id).copied().unwrap_or([1.0; 3]);
            let snap = TransformSnapshot {
                id: node_id,
                position: pos,
                rotation_deg: rot_deg,
                scale,
                physics: cfg.clone(),
            };
            if cfg.is_character_body {
                let r = cfg.character_radius.abs().max(0.05);
                let h = cfg.character_height.abs().max(r * 2.0);
                let hh = ((h - 2.0 * r) * 0.5).max(0.05);
                let (char_shape, mut col_desc) = match cfg.character_shape {
                    1 => (CharacterShapeDesc::Sphere { radius: r }, ColliderDesc::sphere(r)),
                    2 => (
                        CharacterShapeDesc::Cylinder { height: h, radius: r },
                        ColliderDesc::cylinder((h * 0.5).max(0.05), r),
                    ),
                    _ => (
                        CharacterShapeDesc::Capsule { height: h, radius: r },
                        ColliderDesc::capsule_y(hh, r),
                    ),
                };
                let layer_mask = layer_index_to_mask(cfg.collision_layer);
                col_desc.local_offset = Vec3::from_array(cfg.character_offset);
                col_desc.collision_layer = layer_mask;
                col_desc.collision_mask = cfg.collision_mask;
                let _ = self.physics.replace_body_collider(handle, col_desc);
                let _ = self.physics.set_body_runtime_params(
                    handle,
                    bbe_physics::BodyType::KinematicPositionBased,
                    1.0,
                    0.0,
                    0.0,
                    false,
                    false,
                    [false; 3],
                    [false; 3],
                    true,
                    0,
                );
                self.character_bodies.insert(
                    node_id,
                    CharacterBodyRuntime {
                        handle,
                        config: CharacterMoveConfig {
                            shape: char_shape,
                            offset: cfg.character_skin_width.clamp(0.002, 0.2),
                            max_slope_deg: cfg.character_slope_limit_deg.clamp(5.0, 89.0),
                            step_height: cfg.character_step_height.max(0.0),
                            ground_snap: cfg.character_snap_distance > 0.0,
                            character_mass: cfg.mass.max(1.0),
                            push_force: cfg.character_push_force.clamp(0.0, 200.0),
                            collision_layer: layer_mask,
                            collision_mask: cfg.collision_mask,
                            autostep_dynamic_bodies: true,
                        },
                        on_floor: false,
                        on_wall: false,
                        on_ceiling: false,
                        last_ground_velocity: Vec3::ZERO,
                    },
                );
            } else {
                self.character_bodies.remove(&node_id);
                let skip_collider =
                    !cfg.collider_enabled || cfg.shape_kind == 255 || cfg.collider_shape == 255;
                if skip_collider {
                    if let Some(col) = self
                        .physics
                        .replace_body_collider(handle, ColliderDesc::sphere(0.05))
                    {
                        let _ = self.physics.set_collider_enabled(col, false);
                    }
                } else {
                    let collider = build_collider_desc(&snap);
                    let _ = self.physics.replace_body_collider(handle, collider);
                }
                let body_type = match cfg.effective_body_type() {
                    1 => bbe_physics::BodyType::Fixed,
                    2 => bbe_physics::BodyType::KinematicPositionBased,
                    3 => bbe_physics::BodyType::KinematicVelocityBased,
                    _ => bbe_physics::BodyType::Dynamic,
                };
                let _ = self.physics.set_body_runtime_params(
                    handle,
                    body_type,
                    cfg.gravity_scale.clamp(-5.0, 5.0),
                    cfg.linear_damping.clamp(0.0, 100.0),
                    cfg.angular_damping.clamp(0.0, 100.0),
                    cfg.ccd_enabled,
                    cfg.lock_rotation,
                    cfg.freeze_position,
                    cfg.freeze_rotation,
                    cfg.can_sleep,
                    cfg.dominance_group,
                );
            }
            self.physics_bodies.retain(|&(id, _)| id != node_id);
            if cfg.is_character_body || cfg.effective_body_type() != 1 {
                self.physics_bodies.push((node_id, handle));
            }
            self.physics.sync_query_pipeline();
            return;
        }
        self.physics_bodies.retain(|&(id, _)| id != node_id);
        self.character_bodies.remove(&node_id);
        if !cfg.enabled && !cfg.is_character_body {
            self.physics.sync_query_pipeline();
            return;
        }
        let pos = self
            .node_positions
            .get(&node_id)
            .copied()
            .unwrap_or([0.0; 3]);
        let rot_deg = self
            .node_rotations
            .get(&node_id)
            .copied()
            .unwrap_or([0.0; 3]);
        let scale = self.node_scales.get(&node_id).copied().unwrap_or([1.0; 3]);
        let snap = TransformSnapshot {
            id: node_id,
            position: pos,
            rotation_deg: rot_deg,
            scale,
            physics: cfg.clone(),
        };
        let rot = euler_deg_to_quat(rot_deg);
        if cfg.is_character_body {
            let mut body_desc = RigidBodyDesc::kinematic_position(Vec3::from_array(pos));
            body_desc.rotation = rot;
            let r = cfg.character_radius.abs().max(0.05);
            let h = cfg.character_height.abs().max(r * 2.0);
            let hh = ((h - 2.0 * r) * 0.5).max(0.05);
            let (char_shape, mut col_desc) = match cfg.character_shape {
                1 => (CharacterShapeDesc::Sphere { radius: r }, ColliderDesc::sphere(r)),
                2 => (
                    CharacterShapeDesc::Cylinder { height: h, radius: r },
                    ColliderDesc::cylinder((h * 0.5).max(0.05), r),
                ),
                _ => (
                    CharacterShapeDesc::Capsule { height: h, radius: r },
                    ColliderDesc::capsule_y(hh, r),
                ),
            };
            let layer_mask = layer_index_to_mask(cfg.collision_layer);
            col_desc.local_offset = Vec3::from_array(cfg.character_offset);
            col_desc.collision_layer = layer_mask;
            col_desc.collision_mask = cfg.collision_mask;
            let handle = self.physics.add_body_with_collider(body_desc, col_desc).0;
            self.physics.bind_node_id(node_id, handle);
            self.physics_bodies.push((node_id, handle));
            self.character_bodies.insert(
                node_id,
                CharacterBodyRuntime {
                    handle,
                    config: CharacterMoveConfig {
                        shape: char_shape,
                        offset: cfg.character_skin_width.clamp(0.002, 0.2),
                        max_slope_deg: cfg.character_slope_limit_deg.clamp(5.0, 89.0),
                        step_height: cfg.character_step_height.max(0.0),
                        ground_snap: cfg.character_snap_distance > 0.0,
                        character_mass: cfg.mass.max(1.0),
                        push_force: cfg.character_push_force.clamp(0.0, 200.0),
                        collision_layer: layer_mask,
                        collision_mask: cfg.collision_mask,
                        autostep_dynamic_bodies: true,
                    },
                    on_floor: false,
                    on_wall: false,
                    on_ceiling: false,
                    last_ground_velocity: Vec3::ZERO,
                },
            );
            self.physics.sync_query_pipeline();
            return;
        }
        let effective_type = cfg.effective_body_type();
        let mut body_desc = match effective_type {
            1 => RigidBodyDesc::fixed(Vec3::from_array(pos)),
            2 => RigidBodyDesc::kinematic_position(Vec3::from_array(pos)),
            3 => RigidBodyDesc::kinematic_velocity(Vec3::from_array(pos)),
            _ => {
                let mut d = RigidBodyDesc::dynamic(Vec3::from_array(pos));
                d.gravity_scale = cfg.gravity_scale.clamp(-5.0, 5.0);
                d.linear_damping = cfg.linear_damping.clamp(0.0, 100.0);
                d.angular_damping = cfg.angular_damping.clamp(0.0, 100.0);
                d.ccd_enabled = cfg.ccd_enabled;
                d.lock_rotations = cfg.lock_rotation;
                d.freeze_position = cfg.freeze_position;
                d.freeze_rotation = cfg.freeze_rotation;
                d.can_sleep = cfg.can_sleep;
                d.dominance_group = cfg.dominance_group;
                d.linear_velocity = Vec3::ZERO;
                d.angular_velocity = Vec3::ZERO;
                d
            }
        };
        body_desc.rotation = rot;
        let skip_collider =
            !cfg.collider_enabled || cfg.shape_kind == 255 || cfg.collider_shape == 255;
        let handle = if !skip_collider {
            let collider = build_collider_desc(&snap);
            self.physics.add_body_with_collider(body_desc, collider).0
        } else {
            self.physics.add_body(body_desc)
        };
        self.physics.bind_node_id(node_id, handle);
        if effective_type == 0 {
            self.physics.wake_body(handle);
        }
        if effective_type != 1 {
            self.physics_bodies.push((node_id, handle));
        }
        self.physics.sync_query_pipeline();
    }

    pub fn sync_node_position(&mut self, node_id: u64, pos: [f32; 3]) {
        self.node_positions.insert(node_id, pos);
        self.vm.set_host_position(node_id, pos);
        for ns in &mut self.node_scripts {
            ns.vm.set_host_position(node_id, pos);
            if ns.node_id == node_id {
                ns.vm.set_host_position(0, pos);
            }
        }
    }

    fn apply_commands_to_state_and_physics(&mut self, commands: &[HostCommand]) {
        let mut pose_changed = false;
        let mut physics_rebuilds = HashSet::new();
        for cmd in commands {
            match cmd {
                &HostCommand::SetVelocity { node_id, vx, vy, vz } => {
                    for &(nid, handle) in &self.physics_bodies {
                        if node_id == 0 || nid == u64::from(node_id) {
                            self.physics.set_linear_velocity(handle, Vec3::new(vx, vy, vz));
                        }
                    }
                }
                &HostCommand::ApplyImpulse { node_id, ix, iy, iz } => {
                    for &(nid, handle) in &self.physics_bodies {
                        if node_id == 0 || nid == u64::from(node_id) {
                            self.physics.apply_impulse(handle, Vec3::new(ix, iy, iz));
                        }
                    }
                }
                &HostCommand::MoveNode { id, delta } => {
                    for (&nid, pos) in self.node_positions.iter_mut() {
                        if id == 0 || nid == id {
                            pos[0] += delta[0];
                            pos[1] += delta[1];
                            pos[2] += delta[2];
                            let updated = *pos;
                            self.vm.set_host_position(nid, updated);
                            for ns in &mut self.node_scripts {
                                ns.vm.set_host_position(nid, updated);
                                if ns.node_id == nid {
                                    ns.vm.set_host_position(0, updated);
                                }
                            }
                            let rot_deg = self.node_rotations.get(&nid).copied().unwrap_or([0.0; 3]);
                            let q = euler_deg_to_quat(rot_deg);
                            if self.physics.set_body_pose(nid, updated, [q.x, q.y, q.z, q.w]) {
                                pose_changed = true;
                            }
                        }
                    }
                }
                &HostCommand::SetPos { id, pos: new_pos } => {
                    for (&nid, pos) in self.node_positions.iter_mut() {
                        if id == 0 || nid == id {
                            *pos = new_pos;
                            self.vm.set_host_position(nid, new_pos);
                            for ns in &mut self.node_scripts {
                                ns.vm.set_host_position(nid, new_pos);
                                if ns.node_id == nid {
                                    ns.vm.set_host_position(0, new_pos);
                                }
                            }
                            let rot_deg = self.node_rotations.get(&nid).copied().unwrap_or([0.0; 3]);
                            let q = euler_deg_to_quat(rot_deg);
                            if self.physics.set_body_pose(nid, new_pos, [q.x, q.y, q.z, q.w]) {
                                pose_changed = true;
                            }
                        }
                    }
                }
                &HostCommand::ApplyForce { node_id, fx, fy, fz } => {
                    let dt = self.last_step_dt.max(1.0 / 240.0);
                    for &(nid, handle) in &self.physics_bodies {
                        if node_id == 0 || nid == u64::from(node_id) {
                            self.physics.apply_impulse(handle, Vec3::new(fx * dt, fy * dt, fz * dt));
                        }
                    }
                }
                &HostCommand::ApplyTorque { node_id, tx, ty, tz } => {
                    let dt = self.last_step_dt.max(1.0 / 240.0);
                    for &(nid, handle) in &self.physics_bodies {
                        if node_id == 0 || nid == u64::from(node_id) {
                            let cur = self.physics.angular_velocity(handle).unwrap_or(Vec3::ZERO);
                            self.physics.set_angular_velocity(
                                handle,
                                Vec3::new(cur.x + tx * dt, cur.y + ty * dt, cur.z + tz * dt),
                            );
                        }
                    }
                }
                &HostCommand::SetAngularVelocity { node_id, vx, vy, vz } => {
                    for &(nid, handle) in &self.physics_bodies {
                        if node_id == 0 || nid == u64::from(node_id) {
                            self.physics.set_angular_velocity(handle, Vec3::new(vx, vy, vz));
                        }
                    }
                }
                &HostCommand::MoveAndSlide { node_id, dx, dy, dz } => {
                    let target_id = u64::from(node_id);
                    let dt = self.last_step_dt.max(1.0 / 240.0);
                    if let Some(cb) = self.character_bodies.get_mut(&target_id) {
                        let carry = if cb.on_floor && cb.last_ground_velocity.is_finite() {
                            Vec3::new(
                                cb.last_ground_velocity.x * dt,
                                cb.last_ground_velocity.y.min(0.0) * dt,
                                cb.last_ground_velocity.z * dt,
                            )
                        } else {
                            Vec3::ZERO
                        };
                        let res = self.physics.move_character(
                            cb.handle,
                            dt,
                            Vec3::new(dx, dy, dz) + carry,
                            &cb.config,
                        );
                        cb.on_floor = res.grounded;
                        cb.on_wall = res.on_wall;
                        cb.on_ceiling = res.on_ceiling;
                        cb.last_ground_velocity = if res.grounded && res.ground_velocity.is_finite() {
                            res.ground_velocity
                        } else {
                            Vec3::ZERO
                        };
                        let pos = self.node_positions.entry(target_id).or_insert([0.0; 3]);
                        pos[0] += res.translation.x;
                        pos[1] += res.translation.y;
                        pos[2] += res.translation.z;
                        let updated = *pos;
                        let rot_deg = self.node_rotations.get(&target_id).copied().unwrap_or([0.0; 3]);
                        let q = euler_deg_to_quat(rot_deg);
                        self.physics.set_body_pose(target_id, updated, [q.x, q.y, q.z, q.w]);
                        self.vm.set_host_position(target_id, updated);
                        self.vm.set_host_char_flags(target_id, res.grounded, res.on_wall, res.on_ceiling);
                        let eff_vel = [res.translation.x / dt, res.translation.y / dt, res.translation.z / dt];
                        self.vm.set_host_velocity(target_id, eff_vel);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_position(target_id, updated);
                            ns.vm.set_host_char_flags(target_id, res.grounded, res.on_wall, res.on_ceiling);
                            ns.vm.set_host_velocity(target_id, eff_vel);
                            if ns.node_id == target_id {
                                ns.vm.set_host_position(0, updated);
                                ns.vm.set_host_char_flags(0, res.grounded, res.on_wall, res.on_ceiling);
                                ns.vm.set_host_velocity(0, eff_vel);
                            }
                        }
                        pose_changed = true;
                    } else if let Some(pos) = self.node_positions.get_mut(&target_id) {
                        pos[0] += dx;
                        pos[1] += dy;
                        pos[2] += dz;
                        let updated = *pos;
                        self.vm.set_host_position(target_id, updated);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_position(target_id, updated);
                            if ns.node_id == target_id {
                                ns.vm.set_host_position(0, updated);
                            }
                        }
                    }
                }
                &HostCommand::SetActiveCamera { node_id } => {
                    self.active_camera_id = if node_id == 0 { None } else { Some(u64::from(node_id)) };
                }
                HostCommand::SetVar { key, value } => {
                    self.script_vars.insert(key.clone(), *value);
                    self.vm.set_host_var(key.clone(), *value);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_var(key.clone(), *value);
                    }
                }
                HostCommand::SaveVar { key, value } => {
                    self.save_store.set_number(key.clone(), *value);
                    self.vm.set_host_save_var(key.clone(), *value);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_save_var(key.clone(), *value);
                    }
                    if let Some(ref path) = self.save_path {
                        let _ = self.save_store.flush(path);
                    }
                }
                HostCommand::DeleteSaveVar { key } => {
                    self.save_store.delete(key);
                    self.vm.remove_host_save_var(key);
                    for ns in &mut self.node_scripts {
                        ns.vm.remove_host_save_var(key);
                    }
                    if let Some(ref path) = self.save_path {
                        let _ = self.save_store.flush(path);
                    }
                }
                HostCommand::SaveStr { key, value } => {
                    self.save_store.set_string(key.clone(), value.clone());
                    self.vm.set_host_save_str(key.clone(), value.clone());
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_save_str(key.clone(), value.clone());
                    }
                    if let Some(ref path) = self.save_path {
                        let _ = self.save_store.flush(path);
                    }
                }
                &HostCommand::TweenPos {
                    node_id,
                    target,
                    duration,
                    ease,
                } => {
                    let nid = u64::from(node_id);
                    let start = self.node_positions.get(&nid).copied().unwrap_or([0.0; 3]);
                    self.active_tweens
                        .retain(|tw| !(tw.node_id == nid && tw.channel == TweenChannel::Pos));
                    self.active_tweens.push(ActiveTween {
                        node_id: nid,
                        channel: TweenChannel::Pos,
                        start,
                        target,
                        elapsed: 0.0,
                        duration: duration.max(0.0),
                        ease,
                    });
                }
                &HostCommand::TweenRot {
                    node_id,
                    target_deg,
                    duration,
                    ease,
                } => {
                    let nid = u64::from(node_id);
                    let start = self.node_rotations.get(&nid).copied().unwrap_or([0.0; 3]);
                    self.active_tweens
                        .retain(|tw| !(tw.node_id == nid && tw.channel == TweenChannel::Rot));
                    self.active_tweens.push(ActiveTween {
                        node_id: nid,
                        channel: TweenChannel::Rot,
                        start,
                        target: target_deg,
                        elapsed: 0.0,
                        duration: duration.max(0.0),
                        ease,
                    });
                }
                &HostCommand::TweenScale {
                    node_id,
                    target,
                    duration,
                    ease,
                } => {
                    let nid = u64::from(node_id);
                    let start = self.node_scales.get(&nid).copied().unwrap_or([1.0; 3]);
                    self.active_tweens
                        .retain(|tw| !(tw.node_id == nid && tw.channel == TweenChannel::Scale));
                    self.active_tweens.push(ActiveTween {
                        node_id: nid,
                        channel: TweenChannel::Scale,
                        start,
                        target,
                        elapsed: 0.0,
                        duration: duration.max(0.0),
                        ease,
                    });
                }
                &HostCommand::StopTweens { node_id } => {
                    let nid = u64::from(node_id);
                    self.active_tweens.retain(|tw| tw.node_id != nid);
                }
                HostCommand::AnimCreate { clip_name } => {
                    self.scripted_anims
                        .insert(clip_name.clone(), ScriptedAnimClip::default());
                }
                HostCommand::AnimAddKeyPos {
                    clip_name,
                    time,
                    pos,
                } => {
                    let clip = self.scripted_anims.entry(clip_name.clone()).or_default();
                    ScriptedAnimClip::insert_key(&mut clip.pos_keys, *time, *pos);
                }
                HostCommand::AnimAddKeyRot {
                    clip_name,
                    time,
                    rot_deg,
                } => {
                    let clip = self.scripted_anims.entry(clip_name.clone()).or_default();
                    ScriptedAnimClip::insert_key(&mut clip.rot_keys, *time, *rot_deg);
                }
                HostCommand::AnimAddKeyScale {
                    clip_name,
                    time,
                    scale,
                } => {
                    let clip = self.scripted_anims.entry(clip_name.clone()).or_default();
                    ScriptedAnimClip::insert_key(&mut clip.scale_keys, *time, *scale);
                }
                HostCommand::AnimPlayScripted {
                    node_id,
                    clip_name,
                    looping,
                } => {
                    self.active_scripted_anims.insert(
                        u64::from(*node_id),
                        ActiveScriptedAnim {
                            clip_name: clip_name.clone(),
                            time: 0.0,
                            speed: 1.0,
                            looping: *looping,
                        },
                    );
                }
                HostCommand::SpawnPrimitive {
                    node_id,
                    kind: _,
                    pos,
                    scale,
                } => {
                    let nid = u64::from(*node_id);
                    self.next_spawn_id = self.next_spawn_id.max(node_id.saturating_add(1));
                    self.node_positions.insert(nid, *pos);
                    self.node_rotations.insert(nid, [0.0; 3]);
                    self.node_scales.insert(nid, *scale);
                    if !self.snapshots.iter().any(|s| s.id == nid) {
                        self.snapshots.push(TransformSnapshot {
                            id: nid,
                            position: *pos,
                            rotation_deg: [0.0; 3],
                            scale: *scale,
                            physics: PhysicsBodyConfig::default(),
                        });
                    }
                    self.vm.set_host_position(nid, *pos);
                    self.vm.set_host_rotation(nid, [0.0; 3]);
                    self.vm.set_host_scale(nid, *scale);
                    self.vm.set_host_next_spawn_id(self.next_spawn_id);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_position(nid, *pos);
                        ns.vm.set_host_rotation(nid, [0.0; 3]);
                        ns.vm.set_host_scale(nid, *scale);
                        ns.vm.set_host_next_spawn_id(self.next_spawn_id);
                    }
                }
                &HostCommand::CloneNode {
                    new_node_id,
                    src_node_id,
                    pos,
                } => {
                    let nid = u64::from(new_node_id);
                    let src_id = u64::from(src_node_id);
                    self.next_spawn_id = self.next_spawn_id.max(new_node_id.saturating_add(1));
                    let rot = self.node_rotations.get(&src_id).copied().unwrap_or([0.0; 3]);
                    let scale = self.node_scales.get(&src_id).copied().unwrap_or([1.0; 3]);
                    self.node_positions.insert(nid, pos);
                    self.node_rotations.insert(nid, rot);
                    self.node_scales.insert(nid, scale);
                    if !self.snapshots.iter().any(|s| s.id == nid) {
                        self.snapshots.push(TransformSnapshot {
                            id: nid,
                            position: pos,
                            rotation_deg: rot,
                            scale,
                            physics: PhysicsBodyConfig::default(),
                        });
                    }
                    self.vm.set_host_position(nid, pos);
                    self.vm.set_host_rotation(nid, rot);
                    self.vm.set_host_scale(nid, scale);
                    self.vm.set_host_next_spawn_id(self.next_spawn_id);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_position(nid, pos);
                        ns.vm.set_host_rotation(nid, rot);
                        ns.vm.set_host_scale(nid, scale);
                        ns.vm.set_host_next_spawn_id(self.next_spawn_id);
                    }
                }
                &HostCommand::DestroyNode { node_id } => {
                    let nid = u64::from(node_id);
                    if let Some(idx) = self.node_scripts.iter().position(|ns| ns.node_id == nid) {
                        if let Some((id, _)) = self.node_scripts[idx].on_destroy {
                            let _ = self.node_scripts[idx].vm.call_id(id, &[]);
                        }
                        self.node_scripts.remove(idx);
                    }
                    self.node_positions.remove(&nid);
                    self.node_rotations.remove(&nid);
                    self.node_scales.remove(&nid);
                    self.node_parents.remove(&nid);
                    self.node_parents.retain(|_, p| *p != nid);
                    self.active_tweens.retain(|tw| tw.node_id != nid);
                    self.active_scripted_anims.remove(&nid);
                    self.snapshots.retain(|s| s.id != nid);
                    self.vm.remove_host_node(nid);
                    for ns in &mut self.node_scripts {
                        ns.vm.remove_host_node(nid);
                    }
                }
                &HostCommand::SetParent {
                    child_id,
                    parent_id,
                } => {
                    let cid = u64::from(child_id);
                    if parent_id == 0 {
                        self.node_parents.remove(&cid);
                        self.vm.clear_host_node_parent(cid);
                        for ns in &mut self.node_scripts {
                            ns.vm.clear_host_node_parent(cid);
                        }
                    } else {
                        let pid = u64::from(parent_id);
                        self.node_parents.insert(cid, pid);
                        self.vm.set_host_node_parent(cid, pid);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_node_parent(cid, pid);
                        }
                    }
                }
                HostCommand::TimerSet { name, duration } => {
                    self.script_timers.insert(name.clone(), f64::from(*duration));
                    self.script_timers_done.remove(name);
                    self.vm
                        .set_host_timers(self.script_timers.clone(), self.script_timers_done.clone());
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_timers(
                            self.script_timers.clone(),
                            self.script_timers_done.clone(),
                        );
                    }
                }
                HostCommand::LoadScene { scene_index } => {
                    self.pending_scene_name = Some(format!("scene_{scene_index}"));
                }
                HostCommand::LoadSceneName { name } => {
                    self.pending_scene_name = Some(name.clone());
                }
                HostCommand::InstanceScene { name, pos } => {
                    let id = self.next_spawn_id;
                    self.next_spawn_id = self.next_spawn_id.saturating_add(1);
                    let nid = u64::from(id);
                    self.node_positions.insert(nid, *pos);
                    self.node_rotations.insert(nid, [0.0; 3]);
                    self.node_scales.insert(nid, [1.0; 3]);
                    self.node_names.insert(name.clone(), nid);
                    self.pending_instances.push((name.clone(), *pos, id));
                    self.vm.set_host_position(nid, *pos);
                    self.vm.set_host_node_name(name.clone(), nid);
                    self.vm.set_host_next_spawn_id(self.next_spawn_id);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_position(nid, *pos);
                        ns.vm.set_host_node_name(name.clone(), nid);
                        ns.vm.set_host_next_spawn_id(self.next_spawn_id);
                    }
                }
                HostCommand::SetNodePropNum { node_id, key, value } => {
                    let nid = u64::from(*node_id);
                    self.vm.set_host_prop_num(nid, key.clone(), *value);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_prop_num(nid, key.clone(), *value);
                    }
                    if key.starts_with("collider.") {
                        let cfg = self
                            .node_physics
                            .entry(nid)
                            .or_insert_with(PhysicsBodyConfig::default);
                        apply_collider_prop(cfg, key, *value);
                        if let Some(snap) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                            snap.physics = cfg.clone();
                        }
                        physics_rebuilds.insert(nid);
                    }
                }
                HostCommand::SetNodePropText { node_id, key, value } => {
                    let nid = u64::from(*node_id);
                    self.vm.set_host_prop_text(nid, key.clone(), value.clone());
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_prop_text(nid, key.clone(), value.clone());
                    }
                }
                HostCommand::AddNodeTag { node_id, tag } => {
                    let nid = u64::from(*node_id);
                    let tags = self.node_tags.entry(nid).or_default();
                    if !tags.iter().any(|t| t == tag) {
                        tags.push(tag.clone());
                    }
                    self.vm.add_host_node_tag(nid, tag.clone());
                    for ns in &mut self.node_scripts {
                        ns.vm.add_host_node_tag(nid, tag.clone());
                    }
                }
                HostCommand::RemoveNodeTag { node_id, tag } => {
                    let nid = u64::from(*node_id);
                    if let Some(tags) = self.node_tags.get_mut(&nid) {
                        tags.retain(|t| t != tag);
                        if tags.is_empty() {
                            self.node_tags.remove(&nid);
                        }
                    }
                    self.vm.remove_host_node_tag(nid, tag);
                    for ns in &mut self.node_scripts {
                        ns.vm.remove_host_node_tag(nid, tag);
                    }
                }
                HostCommand::CallNodeMethod { node_id, method } => {
                    let nid = u64::from(*node_id);
                    if nid == 0 {
                        let _ = self.vm.call(method, &[]);
                        self.cmd_scratch.clear();
                        self.vm.drain_host_commands_into(&mut self.cmd_scratch);
                        self.pending_commands.extend(self.cmd_scratch.drain(..));
                    } else if let Some(ns) = self.node_scripts.iter_mut().find(|n| n.node_id == nid) {
                        let _ = ns.vm.call(method, &[]);
                        self.cmd_scratch.clear();
                        ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                        for sub in self.cmd_scratch.drain(..) {
                            self.pending_commands.push(retarget_node_cmd(sub, ns.node_id));
                        }
                    }
                }
                HostCommand::EmitSignal { name, value } => {
                    self.script_signals.insert(name.clone(), *value);
                    self.pending_signals.insert(name.clone(), *value);
                    self.vm.set_host_signals(self.script_signals.clone());
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_signals(self.script_signals.clone());
                    }
                }
                &HostCommand::SetScale { id, scale } => {
                    let clamped = [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)];
                    self.node_scales.insert(id, clamped);
                    self.vm.set_host_scale(id, clamped);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_scale(id, clamped);
                        if ns.node_id == id {
                            ns.vm.set_host_scale(0, clamped);
                        }
                    }
                }
                &HostCommand::RotateNode { id, delta_deg } => {
                    for (&nid, rot) in self.node_rotations.iter_mut() {
                        if id == 0 || nid == id {
                            rot[0] += delta_deg[0];
                            rot[1] += delta_deg[1];
                            rot[2] += delta_deg[2];
                            let updated_rot = *rot;
                            self.vm.set_host_rotation(nid, updated_rot);
                            for ns in &mut self.node_scripts {
                                ns.vm.set_host_rotation(nid, updated_rot);
                                if ns.node_id == nid {
                                    ns.vm.set_host_rotation(0, updated_rot);
                                }
                            }
                            if let Some(&pos) = self.node_positions.get(&nid) {
                                let q = euler_deg_to_quat(updated_rot);
                                if self.physics.set_body_pose(nid, pos, [q.x, q.y, q.z, q.w]) {
                                    pose_changed = true;
                                }
                            }
                        }
                    }
                }
                &HostCommand::SetRot { id, rot_deg: new_rot } => {
                    for (&nid, rot) in self.node_rotations.iter_mut() {
                        if id == 0 || nid == id {
                            *rot = new_rot;
                            self.vm.set_host_rotation(nid, new_rot);
                            for ns in &mut self.node_scripts {
                                ns.vm.set_host_rotation(nid, new_rot);
                                if ns.node_id == nid {
                                    ns.vm.set_host_rotation(0, new_rot);
                                }
                            }
                            if let Some(&pos) = self.node_positions.get(&nid) {
                                let q = euler_deg_to_quat(new_rot);
                                if self.physics.set_body_pose(nid, pos, [q.x, q.y, q.z, q.w]) {
                                    pose_changed = true;
                                }
                            }
                        }
                    }
                }
                &HostCommand::GrabProp { node_id, cam_pos } => {
                    let nid = u64::from(node_id);
                    if let Some((_, bh)) = self.physics_bodies.iter().find(|&&(id, _)| id == nid).copied() {
                        let hh = self
                            .node_scales
                            .get(&nid)
                            .map(|s| (s[1].abs() * 0.5).max(0.05))
                            .unwrap_or(0.5);
                        self.interaction.try_grab(&self.physics, node_id, bh, hh, cam_pos);
                    }
                }
                &HostCommand::UpdateHeldProp { cam_pos, cam_fwd } => {
                    if let Some((prop_id, pos)) = self.interaction.update_held(&mut self.physics, cam_pos, cam_fwd) {
                        let nid = u64::from(prop_id);
                        self.node_positions.insert(nid, pos);
                        self.vm.set_host_position(nid, pos);
                        pose_changed = true;
                    }
                }
                &HostCommand::ReleaseProp { cam_fwd, throw_prop } => {
                    if throw_prop {
                        let _ = self.interaction.throw_held(&mut self.physics, cam_fwd);
                    } else if let Some(held) = self.interaction.held {
                        let cur_pos = self
                            .physics
                            .body_transform(held.body)
                            .map(|tf| tf.position.to_array())
                            .unwrap_or([0.0, 0.5, 0.0]);
                        let _ = self.interaction.place_held_on_surface(
                            &mut self.physics,
                            [cur_pos[0], cur_pos[1] - held.half_height, cur_pos[2]],
                        );
                    }
                    pose_changed = true;
                }
                &HostCommand::AiRegister { node_id, view_range, hear_range } => {
                    let nid = u64::from(node_id);
                    let pos = self.node_positions.get(&nid).copied().unwrap_or([0.0; 3]);
                    let mut cfg = crate::ai_fsm::PerceptionConfig::default();
                    cfg.vision_range = view_range;
                    cfg.hearing_range = hear_range;
                    let agent = crate::ai_fsm::AiAgent::new(node_id, pos, cfg);
                    self.vm.set_host_ai_state(nid, agent.state.alert_level());
                    self.ai_agents.insert(nid, agent);
                }
                &HostCommand::AiNotifySound { pos, loudness } => {
                    for agent in self.ai_agents.values_mut() {
                        agent.notify_sound(pos, loudness);
                    }
                }
                &HostCommand::AiSetPeek { node_id, target } => {
                    let nid = u64::from(node_id);
                    if let Some(agent) = self.ai_agents.get_mut(&nid) {
                        agent.enter_peek(target);
                        self.vm.set_host_ai_state(nid, agent.state.alert_level());
                    }
                }
                _ => {}
            }
        }
        if !physics_rebuilds.is_empty() {
            let mut ids: Vec<u64> = physics_rebuilds.into_iter().collect();
            ids.sort_unstable();
            for nid in ids {
                self.rebuild_node_physics(nid);
            }
            pose_changed = true;
        }
        if pose_changed {
            self.physics.sync_queries();
        }
    }

    pub fn fire_external_triggers(&mut self, events: &[TriggerEvent]) -> Result<Vec<HostCommand>, String> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let mut emitted = Vec::new();
        if let Some((id, arity)) = self.on_trigger {
            for ev in events {
                match arity {
                    0 => {
                        self.vm
                            .call_id(id, &[])
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    1 => {
                        self.vm
                            .call_id(id, &[Value::from_f64(ev.entered_node_id as f64)])
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    2 => {
                        self.vm
                            .call_id(
                                id,
                                &[
                                    Value::from_f64(ev.zone_node_id as f64),
                                    Value::from_f64(ev.entered_node_id as f64),
                                ],
                            )
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    _ => {}
                }
            }
            self.cmd_scratch.clear();
            self.vm.drain_host_commands_into(&mut self.cmd_scratch);
            emitted.extend(self.cmd_scratch.drain(..));
        }
        for ns in &mut self.node_scripts {
            if let Some((id, arity)) = ns.on_trigger {
                let mut matched = false;
                for ev in events {
                    if ns.node_id != ev.zone_node_id && ns.node_id != ev.entered_node_id {
                        continue;
                    }
                    matched = true;
                    let other_id = if ns.node_id == ev.zone_node_id {
                        ev.entered_node_id
                    } else {
                        ev.zone_node_id
                    };
                    match arity {
                        0 => {
                            ns.vm
                                .call_id(id, &[])
                                .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                        }
                        1 => {
                            ns.vm
                                .call_id(id, &[Value::from_f64(other_id as f64)])
                                .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                        }
                        2 => {
                            ns.vm
                                .call_id(
                                    id,
                                    &[
                                        Value::from_f64(ev.zone_node_id as f64),
                                        Value::from_f64(ev.entered_node_id as f64),
                                    ],
                                )
                                .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                        }
                        _ => {}
                    }
                }
                if matched {
                    self.cmd_scratch.clear();
                    ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    for cmd in self.cmd_scratch.drain(..) {
                        emitted.push(retarget_node_cmd(cmd, ns.node_id));
                    }
                }
            }
        }
        self.apply_commands_to_state_and_physics(&emitted);
        Ok(emitted)
    }

    pub fn step(&mut self, dt: f32) -> Result<PlaytestTickOutput, String> {
        if self.state == PlaytestState::Paused {
            return Ok(PlaytestTickOutput {
                script_result: None,
                elapsed_secs: self.elapsed_secs,
                rotation_delta_y_deg: 0.0,
                body_updates: Vec::new(),
                host_commands: Vec::new(),
                trigger_events: Vec::new(),
                collision_events: Vec::new(),
                anim_requests: Vec::new(),
                script_errors: Vec::new(),
            });
        }
        if self.state != PlaytestState::Running {
            return Err("playtest session is not running".to_owned());
        }
        self.sync_input_actions_to_vms();
        let input_x = self.last_input_x;
        let input_y = self.last_input_y;
        if let Some((id, arity)) = self.on_input {
            let _ = match arity {
                0 => self.vm.call_id(id, &[]),
                1 => self.vm.call_id(id, &[Value::from_f64(f64::from(input_x))]),
                _ => self.vm.call_id(
                    id,
                    &[
                        Value::from_f64(f64::from(input_x)),
                        Value::from_f64(f64::from(input_y)),
                    ],
                ),
            };
        }
        for ns in &mut self.node_scripts {
            if let Some((id, arity)) = ns.on_input {
                let _ = match arity {
                    0 => ns.vm.call_id(id, &[]),
                    _ => ns.vm.call_id(
                        id,
                        &[
                            Value::from_f64(f64::from(input_x)),
                            Value::from_f64(f64::from(input_y)),
                        ],
                    ),
                };
            }
        }

        let clamped_dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        if clamped_dt > 0.0 {
            self.last_step_dt = clamped_dt;
        }
        self.elapsed_secs += clamped_dt;
        // Signals emitted during the previous step are visible throughout this step.
        self.script_signals = std::mem::take(&mut self.pending_signals);

        let mut host_commands = std::mem::take(&mut self.pending_commands);
        self.apply_commands_to_state_and_physics(&host_commands);

        // Tick active timers (including any created in on_once) by clamped_dt.
        self.script_timers_done.clear();
        let mut finished_timers = Vec::new();
        for (tname, left) in self.script_timers.iter_mut() {
            *left -= f64::from(clamped_dt);
            if *left <= 0.0 {
                finished_timers.push(tname.clone());
            }
        }
        for tname in finished_timers {
            self.script_timers.remove(&tname);
            self.script_timers_done.insert(tname);
        }

        self.vm.set_elapsed_secs(self.elapsed_secs);
        self.vm.set_host_dt(f64::from(clamped_dt));
        self.vm.set_host_next_spawn_id(self.next_spawn_id);
        self.vm
            .set_host_timers(self.script_timers.clone(), self.script_timers_done.clone());
        self.vm.set_host_signals(self.script_signals.clone());
        for ns in &mut self.node_scripts {
            ns.vm.set_elapsed_secs(self.elapsed_secs);
            ns.vm.set_host_dt(f64::from(clamped_dt));
            ns.vm.set_host_next_spawn_id(self.next_spawn_id);
            ns.vm
                .set_host_timers(self.script_timers.clone(), self.script_timers_done.clone());
            ns.vm.set_host_signals(self.script_signals.clone());
        }
        if let Some((id, arity)) = self.on_signal {
            let pending: Vec<(String, f64)> = self
                .script_signals
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect();
            for (name, value) in pending {
                let _ = match arity {
                    0 => self.vm.call_id(id, &[]),
                    1 => {
                        let h = self.vm.heap.alloc_string(&name);
                        self.vm.call_id(id, &[Value::from_handle(h)])
                    }
                    _ => {
                        let h = self.vm.heap.alloc_string(&name);
                        self.vm
                            .call_id(id, &[Value::from_handle(h), Value::from_f64(value)])
                    }
                };
            }
        }
        for ns in &mut self.node_scripts {
            if let Some((id, arity)) = ns.on_signal {
                let pending: Vec<(String, f64)> = self
                    .script_signals
                    .iter()
                    .map(|(k, v)| (k.clone(), *v))
                    .collect();
                for (name, value) in pending {
                    let _ = match arity {
                        0 => ns.vm.call_id(id, &[]),
                        _ => {
                            let h = ns.vm.heap.alloc_string(&name);
                            ns.vm
                                .call_id(id, &[Value::from_handle(h), Value::from_f64(value)])
                        }
                    };
                }
            }
        }

        self.sync_input_to_vms();
        let mut script_errors: Vec<String> = Vec::new();
        let mut collision_events: Vec<(u64, u64, bool)> = Vec::new();
        let mut fixed_substeps: u32 = 0;
        let mut fixed_substep_dt: f32 = 1.0 / 60.0;

        let mut trigger_events = Vec::new();
        let mut trigger_exit_events = Vec::new();
        let mut body_updates = Vec::with_capacity(self.physics_bodies.len());
        if !self.physics_bodies.is_empty() && clamped_dt > 0.0 {
            let phys_dt = clamped_dt.min(0.05);
            let physics_bodies = &self.physics_bodies;
            let character_bodies = &self.character_bodies;
            let water_volumes = &self.water_volumes;
            let wind_zones = &self.wind_zones;
            let node_scales = &self.node_scales;
            if self.elapsed_secs < 0.12 {
                for &(node_id, handle) in physics_bodies {
                    if !character_bodies.contains_key(&node_id) {
                        self.physics.wake_body(handle);
                    }
                }
            }
            let mut sim_time = self.elapsed_secs;
            self.physics.step_with_callback(phys_dt, |world, sub_dt| {
                fixed_substeps += 1;
                fixed_substep_dt = sub_dt;
                sim_time += sub_dt;
                for &(node_id, handle) in physics_bodies {
                    if character_bodies.contains_key(&node_id) {
                        continue;
                    }
                    if let Some(tr) = world.body_transform(handle) {
                        let pos = tr.position;
                        let vel = world.linear_velocity(handle).unwrap_or(Vec3::ZERO);
                        for water in water_volumes {
                            let wpos = Vec3::from_array(water.position);
                            let he = Vec3::from_array(water.half_extents);
                            if (pos.x - wpos.x).abs() <= he.x
                                && (pos.y - wpos.y).abs() <= he.y
                                && (pos.z - wpos.z).abs() <= he.z
                            {
                                let surface_y = wpos.y + he.y;
                                let depth = (surface_y - pos.y).clamp(0.0, 2.0);
                                let mass = world.body_mass(handle).unwrap_or(1.0).max(0.1);
                                let buoyancy = mass * 9.81 * water.density.max(0.1) * (0.5 + depth * 0.5);
                                let drag_f = -vel * (water.drag.max(0.0) * mass);
                                world.apply_impulse(
                                    handle,
                                    Vec3::new(drag_f.x * sub_dt, (buoyancy + drag_f.y) * sub_dt, drag_f.z * sub_dt),
                                );
                            }
                        }
                        for wind in wind_zones {
                            if wind.strength.abs() <= 1e-4 {
                                continue;
                            }
                            let wpos = Vec3::from_array(wind.position);
                            let diff = pos - wpos;
                            let falloff = if wind.box_range {
                                let inv_q = bbe_core::Quat::from_xyzw(
                                    wind.inv_rotation[0],
                                    wind.inv_rotation[1],
                                    wind.inv_rotation[2],
                                    wind.inv_rotation[3],
                                );
                                let local = inv_q * diff;
                                let hx = wind.box_half_extents[0].max(0.25);
                                let hy = wind.box_half_extents[1].max(0.25);
                                let hz = wind.box_half_extents[2].max(0.25);
                                let nx = (local.x.abs() / hx).clamp(0.0, 2.0);
                                let ny = (local.y.abs() / hy).clamp(0.0, 2.0);
                                let nz = (local.z.abs() / hz).clamp(0.0, 2.0);
                                let m = nx.max(ny).max(nz);
                                if m > 1.0 {
                                    0.0
                                } else {
                                    (1.0_f32 - (m - 0.75_f32).max(0.0_f32) * 3.2_f32).clamp(0.25_f32, 1.0_f32)
                                }
                            } else {
                                let dist_sq = diff.length_squared();
                                let max_r = wind.radius.max(0.1);
                                if dist_sq <= max_r * max_r {
                                    (1.0 - (dist_sq.sqrt() / max_r)).clamp(0.15, 1.0)
                                } else {
                                    0.0
                                }
                            };
                            if falloff <= 0.0 {
                                continue;
                            }
                            let dist_to_body = diff.length();
                            if dist_to_body > 0.35 {
                                if let Some(hit) = world.raycast_static_only(
                                    wpos,
                                    diff / dist_to_body,
                                    dist_to_body - 0.15,
                                ) {
                                    let is_between = hit.distance > 0.005 && hit.distance < dist_to_body - 0.15;
                                    let crosses_y = (wpos.y - hit.point.y) * (pos.y - hit.point.y) < -1e-4;
                                    if is_between && (hit.normal.y.abs() < 0.75 || crosses_y) {
                                        continue;
                                    }
                                }
                            }
                            let dir = if wind.is_radial && !wind.box_range {
                                diff.normalize_or_zero()
                            } else {
                                Vec3::from_array(wind.direction).normalize_or_zero()
                            };
                            if dir.length_squared() < 1e-6 {
                                continue;
                            }
                            let gust = 1.0 + 0.30 * (sim_time * wind.gust_frequency * std::f32::consts::TAU).sin();
                            let wind_speed = wind.strength * gust * falloff;
                            let mut v_wind = dir * wind_speed;
                            if wind.turbulence > 1e-4 {
                                let tx = (pos.z * 0.8 + sim_time * 2.1).sin();
                                let ty = (pos.x * 0.7 - sim_time * 1.6).cos() * 0.45;
                                let tz = (pos.x * 0.8 - sim_time * 1.9).cos();
                                v_wind += Vec3::new(tx, ty, tz) * (wind.strength.abs() * 0.25 * wind.turbulence * falloff);
                            }
                            let v_rel = v_wind - vel;
                            let rel_speed = v_rel.length();
                            if rel_speed > 1e-4 {
                                let sc = node_scales.get(&node_id).copied().unwrap_or([1.0, 1.0, 1.0]);
                                let sx = sc[0].abs().max(0.2);
                                let sy = sc[1].abs().max(0.2);
                                let sz = sc[2].abs().max(0.2);
                                let v_rel_dir = v_rel / rel_speed;
                                let area = (sx * sy * v_rel_dir.z.abs()
                                    + sy * sz * v_rel_dir.x.abs()
                                    + sx * sz * v_rel_dir.y.abs())
                                    .clamp(0.25, 25.0);
                                let drag_coeff = 1.15_f32;
                                let air_density = 1.225_f32;
                                let drag_force = v_rel * (0.5 * air_density * drag_coeff * area * rel_speed);
                                let along_speed = vel.dot(dir);
                                let target_speed = wind_speed.abs().max(0.5);
                                let stream_factor = (1.0 - (along_speed / (target_speed * 1.35))).clamp(0.18, 1.0);
                                let steady_push = dir * (wind_speed * area * 1.45 * stream_factor);
                                let total_force = drag_force + steady_push;
                                world.wake_body(handle);
                                world.apply_impulse(handle, total_force * sub_dt);
                            }
                        }
                    }
                }
            });
            for &(node_id, handle) in &self.physics_bodies {
                if self.character_bodies.contains_key(&node_id) {
                    continue;
                }
                if let Some(tr) = self.physics.body_transform(handle) {
                    let pos = tr.position.to_array();
                    let rot_deg = quat_to_euler_deg(tr.rotation);
                    let vel = self.physics.linear_velocity(handle).unwrap_or(Vec3::ZERO).to_array();
                    self.vm.set_host_position(node_id, pos);
                    self.vm.set_host_rotation(node_id, rot_deg);
                    self.vm.set_host_velocity(node_id, vel);
                    self.node_positions.insert(node_id, pos);
                    self.node_rotations.insert(node_id, rot_deg);
                    body_updates.push(BodyTransformUpdate {
                        id: node_id,
                        position: pos,
                        rotation_deg: rot_deg,
                    });
                }
            }
            for (sensor_node_id, other_node_id, started) in self.physics.drain_sensor_events() {
                if sensor_node_id != 0 && other_node_id != 0 && sensor_node_id != other_node_id {
                    let ev = TriggerEvent {
                        zone_node_id: sensor_node_id,
                        entered_node_id: other_node_id,
                    };
                    if started {
                        if !trigger_events.contains(&ev) {
                            trigger_events.push(ev);
                        }
                    } else if !trigger_exit_events.contains(&ev) {
                        trigger_exit_events.push(ev);
                    }
                }
            }
            collision_events = self.physics.drain_collision_events();
        } else if clamped_dt > 0.0 {
            fixed_substeps = self.fixed_clock.step(clamped_dt, |_| {});
            fixed_substep_dt = self.fixed_clock.fixed_dt();
        }

        let use_rapier_raycast = self.physics.collider_count() > 0;
        if use_rapier_raycast {
            self.physics.sync_query_pipeline();
        }
        let collider_aabbs: Vec<(u64, [f32; 3], [f32; 3])> = {
            let mut aabbs = Vec::with_capacity(self.node_positions.len());
            for (&nid, &pos) in &self.node_positions {
                let sc = self.node_scales.get(&nid).copied().unwrap_or([1.0; 3]);
                let hx = (sc[0].abs() * 0.5).max(0.05);
                let hy = (sc[1].abs() * 0.5).max(0.05);
                let hz = (sc[2].abs() * 0.5).max(0.05);
                aabbs.push((
                    nid,
                    [pos[0] - hx, pos[1] - hy, pos[2] - hz],
                    [pos[0] + hx, pos[1] + hy, pos[2] + hz],
                ));
            }
            self.vm.set_host_colliders(aabbs.clone());
            aabbs
        };
        let physics_ref = &self.physics;
        let rapier_cast = |origin: [f32; 3], dir: [f32; 3], radius: f32, max_dist: f32| -> Option<(u64, f32)> {
            let o = Vec3::from_array(origin);
            let d = Vec3::from_array(dir);
            if radius > 0.0 {
                let hit = physics_ref.cast_sphere_synced(o, d, radius, max_dist, None, 0xFFFF_FFFF)?;
                Some((hit.node_id.unwrap_or(0), hit.distance))
            } else {
                let hit = physics_ref.raycast_filtered(o, d, max_dist, true, 0xFFFF_FFFF, 0xFFFF_FFFF, true)?;
                let nid = hit.body.and_then(|bh| physics_ref.body_node_id(bh)).unwrap_or(0);
                Some((nid, hit.distance))
            }
        };
        let call_vm = |vm: &mut Vm, id: u16, args: &[Value]| -> Result<Value, VmError> {
            let res = if vm.is_yielded() {
                vm.tick_wait(clamped_dt);
                if vm.wait_remaining() > 0.0 {
                    return Ok(Value::NIL);
                }
                if use_rapier_raycast {
                    vm.call_id_with_raycast(vm.resume_function_id(), args, &rapier_cast)
                } else {
                    vm.call_id(vm.resume_function_id(), args)
                }
            } else if use_rapier_raycast {
                vm.call_id_with_raycast(id, args, &rapier_cast)
            } else {
                vm.call_id(id, args)
            };
            match res {
                Err(VmError::Yielded) => Ok(Value::NIL),
                other => other,
            }
        };

        let tick_hook = if let Some((id, arity)) = self.on_repeat {
            Some(("on_repeat", id, arity))
        } else if let Some((id, arity)) = self.on_update {
            Some(("on_update", id, arity))
        } else {
            None
        };

        let value = if let Some((hook_name, id, arity)) = tick_hook {
            match arity {
                0 => Some(
                    call_vm(&mut self.vm, id, &[])
                        .map_err(|err| format_vm_error(hook_name, err))?,
                ),
                1 => Some(
                    call_vm(&mut self.vm, id, &[Value::from_f64(f64::from(clamped_dt))])
                        .map_err(|err| format_vm_error(hook_name, err))?,
                ),
                2 => Some(
                    call_vm(
                        &mut self.vm,
                        id,
                        &[
                            Value::from_f64(f64::from(clamped_dt)),
                            Value::from_f64(f64::from(self.elapsed_secs)),
                        ],
                    )
                    .map_err(|err| format_vm_error(hook_name, err))?,
                ),
                other => {
                    return Err(format!(
                        "unsupported {hook_name} arity {other}: expected 0, 1, or 2 parameters"
                    ));
                }
            }
        } else if let Some((id, 0)) = self.main_fn {
            Some(
                call_vm(&mut self.vm, id, &[])
                    .map_err(|err| format_vm_error("main", err))?,
            )
        } else {
            None
        };

        if let Some((id, arity)) = self.on_fixed_update {
            let steps = fixed_substeps.max(if clamped_dt > 0.0 { 1 } else { 0 });
            for _ in 0..steps {
                let res = match arity {
                    0 => call_vm(&mut self.vm, id, &[]),
                    1 => call_vm(&mut self.vm, id, &[Value::from_f64(f64::from(fixed_substep_dt))]),
                    _ => Ok(Value::NIL),
                };
                if let Err(err) = res {
                    return Err(format_vm_error_with_loc(&self.vm, "on_fixed_update", err));
                }
            }
        }
        if let Some((id, arity)) = self.on_collision {
            for &(node_a, other_id, started) in &collision_events {
                let res = match arity {
                    0 => call_vm(&mut self.vm, id, &[]),
                    1 => call_vm(&mut self.vm, id, &[Value::from_f64(other_id as f64)]),
                    2 => call_vm(
                        &mut self.vm,
                        id,
                        &[
                            Value::from_f64(node_a as f64),
                            Value::from_f64(other_id as f64),
                        ],
                    ),
                    3 => call_vm(
                        &mut self.vm,
                        id,
                        &[
                            Value::from_f64(node_a as f64),
                            Value::from_f64(other_id as f64),
                            Value::from_f64(if started { 1.0 } else { 0.0 }),
                        ],
                    ),
                    _ => Ok(Value::NIL),
                };
                if let Err(err) = res {
                    return Err(format_vm_error_with_loc(&self.vm, "on_collision", err));
                }
            }
        }
        for &(node_a, other_id, started) in &collision_events {
            let hook = if started {
                self.on_collision_enter
            } else {
                self.on_collision_exit
            };
            if let Some((id, arity)) = hook {
                let _ = node_a;
                let res = match arity {
                    0 => self.vm.call_id(id, &[]),
                    _ => self.vm.call_id(id, &[Value::from_f64(other_id as f64)]),
                };
                if let Err(err) = res {
                    let name = if started {
                        "on_collision_enter"
                    } else {
                        "on_collision_exit"
                    };
                    return Err(format_vm_error_with_loc(&self.vm, name, err));
                }
            }
        }
        let frame_cmd_start = host_commands.len();
        self.cmd_scratch.clear();
        self.vm.drain_host_commands_into(&mut self.cmd_scratch);
        host_commands.extend(self.cmd_scratch.drain(..));

        for ns in &mut self.node_scripts {
            if ns.faulted {
                continue;
            }
            if !use_rapier_raycast {
                ns.vm.set_host_colliders(collider_aabbs.clone());
            }
            for (&nid, &pos) in &self.node_positions {
                ns.vm.set_host_position(nid, pos);
                if nid == ns.node_id {
                    ns.vm.set_host_position(0, pos);
                }
            }
            for (&nid, &rot) in &self.node_rotations {
                ns.vm.set_host_rotation(nid, rot);
                if nid == ns.node_id {
                    ns.vm.set_host_rotation(0, rot);
                }
            }
            if let Some((id, arity)) = ns.on_fixed_update {
                let steps = fixed_substeps.max(if clamped_dt > 0.0 { 1 } else { 0 });
                for _ in 0..steps {
                    let res = match arity {
                        0 => call_vm(&mut ns.vm, id, &[]),
                        1 => call_vm(&mut ns.vm, id, &[Value::from_f64(f64::from(fixed_substep_dt))]),
                        _ => Ok(Value::NIL),
                    };
                    if let Err(err) = res {
                        let msg = format!(
                            "Node #{}: {}",
                            ns.node_id,
                            format_vm_error_with_loc(&ns.vm, "on_fixed_update", err)
                        );
                        log_event(LogLevel::Error, "playtest", &msg);
                        script_errors.push(msg);
                        ns.faulted = true;
                        break;
                    }
                }
                self.cmd_scratch.clear();
                ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                for cmd in self.cmd_scratch.drain(..) {
                    host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                }
                if ns.faulted {
                    continue;
                }
            }
            if let Some((id, arity)) = ns.on_collision {
                for &(node_a, other_id, started) in &collision_events {
                    if node_a != ns.node_id {
                        continue;
                    }
                    let res = match arity {
                        0 => call_vm(&mut ns.vm, id, &[]),
                        1 => call_vm(&mut ns.vm, id, &[Value::from_f64(other_id as f64)]),
                        2 => call_vm(
                            &mut ns.vm,
                            id,
                            &[
                                Value::from_f64(other_id as f64),
                                Value::from_f64(if started { 1.0 } else { 0.0 }),
                            ],
                        ),
                        _ => Ok(Value::NIL),
                    };
                    if let Err(err) = res {
                        let msg = format!(
                            "Node #{}: {}",
                            ns.node_id,
                            format_vm_error_with_loc(&ns.vm, "on_collision", err)
                        );
                        log_event(LogLevel::Error, "playtest", &msg);
                        script_errors.push(msg);
                        ns.faulted = true;
                        break;
                    }
                }
                self.cmd_scratch.clear();
                ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                for cmd in self.cmd_scratch.drain(..) {
                    host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                }
                if ns.faulted {
                    continue;
                }
            }
            let hook = if let Some((id, a)) = ns.on_repeat {
                Some(("on_repeat", id, a))
            } else if let Some((id, a)) = ns.on_update {
                Some(("on_update", id, a))
            } else {
                None
            };
            if let Some((hook_name, id, arity)) = hook {
                let res = match arity {
                    0 => call_vm(&mut ns.vm, id, &[]),
                    1 => call_vm(&mut ns.vm, id, &[Value::from_f64(f64::from(clamped_dt))]),
                    2 => call_vm(
                        &mut ns.vm,
                        id,
                        &[
                            Value::from_f64(f64::from(clamped_dt)),
                            Value::from_f64(f64::from(self.elapsed_secs)),
                        ],
                    ),
                    _ => Ok(Value::NIL),
                };
                if let Err(err) = res {
                    let msg = format!(
                        "Node #{}: {}",
                        ns.node_id,
                        format_vm_error_with_loc(&ns.vm, hook_name, err)
                    );
                    log_event(LogLevel::Error, "playtest", &msg);
                    script_errors.push(msg);
                    ns.faulted = true;
                }
                self.cmd_scratch.clear();
                ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                for cmd in self.cmd_scratch.drain(..) {
                    host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                }
            }
        }

        if frame_cmd_start < host_commands.len() {
            let new_cmds = host_commands[frame_cmd_start..].to_vec();
            self.apply_commands_to_state_and_physics(&new_cmds);
        }
        let mut cb_ids: Vec<u64> = self.character_bodies.keys().copied().collect();
        cb_ids.sort_unstable();
        for cb_id in cb_ids {
            if let Some(&pos) = self.node_positions.get(&cb_id) {
                let rot_deg = self.node_rotations.get(&cb_id).copied().unwrap_or([0.0; 3]);
                body_updates.push(BodyTransformUpdate {
                    id: cb_id,
                    position: pos,
                    rotation_deg: rot_deg,
                });
            }
        }

        if !self.triggers.is_empty() && !self.node_positions.is_empty() {
            let mut next_overlaps = HashSet::new();
            let mut tracked_ids: Vec<u64> = self.node_positions.keys().copied().collect();
            tracked_ids.sort_unstable();
            for zone in &self.triggers {
                if !zone.enabled {
                    continue;
                }
                if zone.one_shot && self.fired_one_shots.contains(&zone.node_id) {
                    continue;
                }
                let zone_pos = Vec3::from_array(
                    self.node_positions
                        .get(&zone.node_id)
                        .copied()
                        .unwrap_or(zone.position),
                );
                let zone_rot = self
                    .node_rotations
                    .get(&zone.node_id)
                    .copied()
                    .unwrap_or(zone.rotation_deg);
                let inv_rot = euler_deg_to_quat(zone_rot).conjugate();
                let zone_layer = layer_index_to_mask(zone.collision_layer);
                let sx = zone.scale[0].abs().max(1e-4);
                let sy = zone.scale[1].abs().max(1e-4);
                let sz = zone.scale[2].abs().max(1e-4);
                let hx = (zone.half_extents[0].abs() * sx).max(0.05);
                let hy = (zone.half_extents[1].abs() * sy).max(0.05);
                let hz = (zone.half_extents[2].abs() * sz).max(0.05);
                for &nid in &tracked_ids {
                    if nid == zone.node_id {
                        continue;
                    }
                    let (node_layer, node_mask) = self
                        .node_collision_groups
                        .get(&nid)
                        .copied()
                        .unwrap_or((1, 0xFFFF_FFFF));
                    if (zone_layer & node_mask) == 0 || (node_layer & zone.collision_mask) == 0 {
                        continue;
                    }
                    let pos = Vec3::from_array(self.node_positions[&nid]);
                    let local_p = inv_rot * (pos - zone_pos);
                    let inside = local_p.x.abs() <= hx
                        && local_p.y.abs() <= hy
                        && local_p.z.abs() <= hz;
                    if inside {
                        next_overlaps.insert((zone.node_id, nid));
                        if !self.active_overlaps.contains(&(zone.node_id, nid)) {
                            let ev = TriggerEvent {
                                zone_node_id: zone.node_id,
                                entered_node_id: nid,
                            };
                            if !trigger_events.contains(&ev) {
                                trigger_events.push(ev);
                            }
                            if zone.one_shot {
                                self.fired_one_shots.insert(zone.node_id);
                                break;
                            }
                        }
                    }
                }
            }
            let mut exit_pairs: Vec<(u64, u64)> = self
                .active_overlaps
                .difference(&next_overlaps)
                .copied()
                .filter(|(zid, _)| !self.fired_one_shots.contains(zid))
                .collect();
            exit_pairs.sort_unstable();
            for (zone_id, other_id) in exit_pairs {
                let ev = TriggerEvent {
                    zone_node_id: zone_id,
                    entered_node_id: other_id,
                };
                if !trigger_exit_events.contains(&ev) {
                    trigger_exit_events.push(ev);
                }
            }
            let mut stay_pairs: Vec<(u64, u64)> = self
                .active_overlaps
                .intersection(&next_overlaps)
                .copied()
                .collect();
            stay_pairs.sort_unstable();
            let stay_events: Vec<TriggerEvent> = stay_pairs
                .into_iter()
                .map(|(zone_node_id, entered_node_id)| TriggerEvent {
                    zone_node_id,
                    entered_node_id,
                })
                .collect();
            self.active_overlaps = next_overlaps;
            if !stay_events.is_empty() {
                if let Some((id, arity)) = self.on_trigger_stay {
                    for ev in &stay_events {
                        match arity {
                            0 => {
                                self.vm.call_id(id, &[])
                                    .map_err(|err| format_vm_error("on_trigger_stay", err))?;
                            }
                            1 => {
                                self.vm.call_id(id, &[Value::from_f64(ev.entered_node_id as f64)])
                                    .map_err(|err| format_vm_error("on_trigger_stay", err))?;
                            }
                            2 => {
                                self.vm.call_id(
                                    id,
                                    &[Value::from_f64(ev.zone_node_id as f64), Value::from_f64(ev.entered_node_id as f64)],
                                ).map_err(|err| format_vm_error("on_trigger_stay", err))?;
                            }
                            _ => {}
                        }
                    }
                    self.cmd_scratch.clear();
                    self.vm.drain_host_commands_into(&mut self.cmd_scratch);
                    host_commands.extend(self.cmd_scratch.drain(..));
                }
                for ns in &mut self.node_scripts {
                    if let Some((id, arity)) = ns.on_trigger_stay {
                        let mut matched = false;
                        for ev in &stay_events {
                            if ns.node_id != ev.zone_node_id && ns.node_id != ev.entered_node_id {
                                continue;
                            }
                            matched = true;
                            let other_id = if ns.node_id == ev.zone_node_id { ev.entered_node_id } else { ev.zone_node_id };
                            match arity {
                                0 => {
                                    ns.vm.call_id(id, &[])
                                        .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger_stay", err)))?;
                                }
                                1 => {
                                    ns.vm.call_id(id, &[Value::from_f64(other_id as f64)])
                                        .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger_stay", err)))?;
                                }
                                2 => {
                                    ns.vm.call_id(
                                        id,
                                        &[Value::from_f64(ev.zone_node_id as f64), Value::from_f64(ev.entered_node_id as f64)],
                                    ).map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger_stay", err)))?;
                                }
                                _ => {}
                            }
                        }
                        if matched {
                            self.cmd_scratch.clear();
                            ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                            for cmd in self.cmd_scratch.drain(..) {
                                host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                            }
                        }
                    }
                }
            }
        }

        let trigger_cmd_start = host_commands.len();
        if let Some((id, arity)) = self.on_trigger {
            for ev in &trigger_events {
                match arity {
                    0 => {
                        self.vm
                            .call_id(id, &[])
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    1 => {
                        self.vm
                            .call_id(id, &[Value::from_f64(ev.entered_node_id as f64)])
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    2 => {
                        self.vm
                            .call_id(
                                id,
                                &[
                                    Value::from_f64(ev.zone_node_id as f64),
                                    Value::from_f64(ev.entered_node_id as f64),
                                ],
                            )
                            .map_err(|err| format_vm_error("on_trigger", err))?;
                    }
                    _ => {}
                }
            }
            if !trigger_events.is_empty() {
                self.cmd_scratch.clear();
                self.vm.drain_host_commands_into(&mut self.cmd_scratch);
                host_commands.extend(self.cmd_scratch.drain(..));
            }
        }
        if !trigger_events.is_empty() {
            for ns in &mut self.node_scripts {
                if let Some((id, arity)) = ns.on_trigger {
                    let mut matched = false;
                    for ev in &trigger_events {
                        if ns.node_id != ev.zone_node_id && ns.node_id != ev.entered_node_id {
                            continue;
                        }
                        matched = true;
                        let other_id = if ns.node_id == ev.zone_node_id {
                            ev.entered_node_id
                        } else {
                            ev.zone_node_id
                        };
                        match arity {
                            0 => {
                                ns.vm.call_id(id, &[])
                                    .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                            }
                            1 => {
                                ns.vm.call_id(id, &[Value::from_f64(other_id as f64)])
                                    .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                            }
                            2 => {
                                ns.vm.call_id(
                                    id,
                                    &[
                                        Value::from_f64(ev.zone_node_id as f64),
                                        Value::from_f64(ev.entered_node_id as f64),
                                    ],
                                )
                                .map_err(|err| format!("Node #{}: {}", ns.node_id, format_vm_error("on_trigger", err)))?;
                            }
                            _ => {}
                        }
                    }
                    if matched {
                        self.cmd_scratch.clear();
                        ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                        for cmd in self.cmd_scratch.drain(..) {
                            host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                        }
                    }
                }
            }
        }
        if let Some((id, arity)) = self.on_trigger_exit {
            for ev in &trigger_exit_events {
                match arity {
                    0 => {
                        self.vm
                            .call_id(id, &[])
                            .map_err(|err| format_vm_error("on_trigger_exit", err))?;
                    }
                    1 => {
                        self.vm
                            .call_id(id, &[Value::from_f64(ev.entered_node_id as f64)])
                            .map_err(|err| format_vm_error("on_trigger_exit", err))?;
                    }
                    2 => {
                        self.vm
                            .call_id(
                                id,
                                &[
                                    Value::from_f64(ev.zone_node_id as f64),
                                    Value::from_f64(ev.entered_node_id as f64),
                                ],
                            )
                            .map_err(|err| format_vm_error("on_trigger_exit", err))?;
                    }
                    _ => {}
                }
            }
            if !trigger_exit_events.is_empty() {
                self.cmd_scratch.clear();
                self.vm.drain_host_commands_into(&mut self.cmd_scratch);
                host_commands.extend(self.cmd_scratch.drain(..));
            }
        }
        if !trigger_exit_events.is_empty() {
            for ns in &mut self.node_scripts {
                if let Some((id, arity)) = ns.on_trigger_exit {
                    let mut matched = false;
                    for ev in &trigger_exit_events {
                        if ns.node_id != ev.zone_node_id && ns.node_id != ev.entered_node_id {
                            continue;
                        }
                        matched = true;
                        let other_id = if ns.node_id == ev.zone_node_id {
                            ev.entered_node_id
                        } else {
                            ev.zone_node_id
                        };
                        match arity {
                            0 => {
                                ns.vm
                                    .call_id(id, &[])
                                    .map_err(|err| {
                                        format!(
                                            "Node #{}: {}",
                                            ns.node_id,
                                            format_vm_error("on_trigger_exit", err)
                                        )
                                    })?;
                            }
                            1 => {
                                ns.vm
                                    .call_id(
                                        id,
                                        &[Value::from_f64(other_id as f64)],
                                    )
                                    .map_err(|err| {
                                        format!(
                                            "Node #{}: {}",
                                            ns.node_id,
                                            format_vm_error("on_trigger_exit", err)
                                        )
                                    })?;
                            }
                            2 => {
                                ns.vm
                                    .call_id(
                                        id,
                                        &[
                                            Value::from_f64(ev.zone_node_id as f64),
                                            Value::from_f64(ev.entered_node_id as f64),
                                        ],
                                    )
                                    .map_err(|err| {
                                        format!(
                                            "Node #{}: {}",
                                            ns.node_id,
                                            format_vm_error("on_trigger_exit", err)
                                        )
                                    })?;
                            }
                            _ => {}
                        }
                    }
                    if matched {
                        self.cmd_scratch.clear();
                        ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
                        for cmd in self.cmd_scratch.drain(..) {
                            host_commands.push(retarget_node_cmd(cmd, ns.node_id));
                        }
                    }
                }
            }
        }
        if trigger_cmd_start < host_commands.len() {
            let new_cmds = host_commands[trigger_cmd_start..].to_vec();
            self.apply_commands_to_state_and_physics(&new_cmds);
        }

        let (script_result, rotation_speed_deg_per_sec) = match value {
            Some(val) => (
                format_value(&self.vm, val),
                extract_rotation_speed(val).unwrap_or(0.0),
            ),
            None => (None, 0.0),
        };

        let gc_budget = Duration::from_micros(64);
        self.vm.gc_step(gc_budget);
        for ns in &mut self.node_scripts {
            ns.vm.gc_step(gc_budget);
        }

        let mut anim_requests = Vec::new();
        for cmd in &host_commands {
            match cmd {
                HostCommand::PlayAnim {
                    node_id,
                    clip_name,
                    looping,
                } => {
                    anim_requests.push(PlaytestAnimRequest::Play {
                        node_id: *node_id,
                        clip_name: clip_name.clone(),
                        looping: *looping,
                    });
                }
                HostCommand::StopAnim { node_id } => {
                    self.active_scripted_anims.remove(&u64::from(*node_id));
                    anim_requests.push(PlaytestAnimRequest::Stop { node_id: *node_id });
                }
                HostCommand::SetAnimSpeed { node_id, speed } => {
                    if let Some(active) = self.active_scripted_anims.get_mut(&u64::from(*node_id)) {
                        active.speed = *speed;
                    }
                    anim_requests.push(PlaytestAnimRequest::SetSpeed {
                        node_id: *node_id,
                        speed: *speed,
                    });
                }
                HostCommand::NavMoveTo {
                    node_id,
                    x,
                    y,
                    z,
                    speed,
                } => {
                    let start = self
                        .snapshots
                        .iter()
                        .find(|sn| sn.id == *node_id as u64)
                        .map(|sn| bbe_core::Vec3::from_array(sn.position))
                        .unwrap_or(bbe_core::Vec3::ZERO);
                    self.nav_crowd.set_agent_target(
                        *node_id,
                        start,
                        bbe_core::Vec3::new(*x, *y, *z),
                        *speed,
                        0.4,
                    );
                }
                HostCommand::NavStop { node_id } => {
                    self.nav_crowd.stop_agent(*node_id);
                }
                HostCommand::NavAddLink { start, end, bidirectional } => {
                    self.nav_crowd.add_off_mesh_link(crate::navmesh::OffMeshLink::new(
                        Vec3::from_array(*start),
                        Vec3::from_array(*end),
                        *bidirectional,
                    ));
                }
                HostCommand::PhysicsExplosion { x, y, z, radius, force, lift } => {
                    let _ = self.physics.apply_explosion_impulse(
                        Vec3::new(*x, *y, *z),
                        *radius,
                        *force,
                        *lift,
                        u32::MAX,
                    );
                }
                HostCommand::JointSetMotor { node_id, target_vel, max_force } => {
                    if let Some(&(jh, kind)) = self.joint_handles.get(&u64::from(*node_id)) {
                        match kind {
                            1 => {
                                let _ = self.physics.set_hinge_motor_velocity(jh, *target_vel, 1.5, *max_force);
                            }
                            3 => {
                                let _ = self.physics.set_slider_motor_velocity(jh, *target_vel, 1.5, *max_force);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }

        let nav_updates = self.nav_crowd.step(clamped_dt);
        for (nid, new_pos, yaw_opt) in nav_updates {
            let pos_arr = new_pos.to_array();
            if let Some(sn) = self.snapshots.iter_mut().find(|sn| sn.id == nid as u64) {
                sn.position = pos_arr;
                if let Some(yaw) = yaw_opt {
                    sn.rotation_deg[1] = yaw;
                }
            }
            self.vm.set_host_position(nid as u64, pos_arr);
            for ns in &mut self.node_scripts {
                ns.vm.set_host_position(nid as u64, pos_arr);
            }
            host_commands.push(HostCommand::SetPos {
                id: nid as u64,
                pos: pos_arr,
            });
            if let Some(yaw) = yaw_opt {
                host_commands.push(HostCommand::SetRot {
                    id: nid as u64,
                    rot_deg: [0.0, yaw, 0.0],
                });
            }
        }
        let rem_snap = self.nav_crowd.agent_remaining_snapshot();
        for (nid, dist) in rem_snap {
            self.vm.set_nav_remaining(nid, dist);
            for ns in &mut self.node_scripts {
                ns.vm.set_nav_remaining(nid, dist);
                if ns.node_id == nid as u64 {
                    ns.vm.set_nav_remaining(0, dist);
                }
            }
        }

        // Advance active tweens and emit transform commands.
        if !self.active_tweens.is_empty() && clamped_dt > 0.0 {
            let mut completed_indices = Vec::new();
            for (idx, tw) in self.active_tweens.iter_mut().enumerate() {
                tw.elapsed += clamped_dt;
                let raw_t = if tw.duration <= 1e-6 {
                    1.0
                } else {
                    (tw.elapsed / tw.duration).clamp(0.0, 1.0)
                };
                let e = eval_ease(tw.ease, raw_t);
                let val = [
                    tw.start[0] + (tw.target[0] - tw.start[0]) * e,
                    tw.start[1] + (tw.target[1] - tw.start[1]) * e,
                    tw.start[2] + (tw.target[2] - tw.start[2]) * e,
                ];
                let nid = tw.node_id;
                match tw.channel {
                    TweenChannel::Pos => {
                        self.node_positions.insert(nid, val);
                        if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                            sn.position = val;
                        }
                        self.vm.set_host_position(nid, val);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_position(nid, val);
                            if ns.node_id == nid {
                                ns.vm.set_host_position(0, val);
                            }
                        }
                        host_commands.push(HostCommand::SetPos { id: nid, pos: val });
                    }
                    TweenChannel::Rot => {
                        self.node_rotations.insert(nid, val);
                        if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                            sn.rotation_deg = val;
                        }
                        self.vm.set_host_rotation(nid, val);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_rotation(nid, val);
                            if ns.node_id == nid {
                                ns.vm.set_host_rotation(0, val);
                            }
                        }
                        host_commands.push(HostCommand::SetRot { id: nid, rot_deg: val });
                    }
                    TweenChannel::Scale => {
                        let clamped = [val[0].max(0.001), val[1].max(0.001), val[2].max(0.001)];
                        self.node_scales.insert(nid, clamped);
                        if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                            sn.scale = clamped;
                        }
                        self.vm.set_host_scale(nid, clamped);
                        for ns in &mut self.node_scripts {
                            ns.vm.set_host_scale(nid, clamped);
                            if ns.node_id == nid {
                                ns.vm.set_host_scale(0, clamped);
                            }
                        }
                        host_commands.push(HostCommand::SetScale {
                            id: nid,
                            scale: clamped,
                        });
                    }
                }
                if raw_t >= 1.0 {
                    completed_indices.push(idx);
                }
            }
            for idx in completed_indices.into_iter().rev() {
                self.active_tweens.swap_remove(idx);
            }
        }

        // Advance active scripted keyframe animation clips and emit transform commands.
        if !self.active_scripted_anims.is_empty() && clamped_dt > 0.0 {
            let mut finished_anims = Vec::new();
            let anim_nodes: Vec<u64> = self.active_scripted_anims.keys().copied().collect();
            for nid in anim_nodes {
                let Some(active) = self.active_scripted_anims.get_mut(&nid) else {
                    continue;
                };
                let Some(clip) = self.scripted_anims.get(&active.clip_name) else {
                    finished_anims.push(nid);
                    continue;
                };
                let dur = clip.duration();
                active.time += clamped_dt * active.speed;
                if dur > 1e-6 {
                    if active.looping {
                        active.time = active.time.rem_euclid(dur);
                    } else if active.time >= dur {
                        active.time = dur;
                        finished_anims.push(nid);
                    }
                } else if !active.looping {
                    finished_anims.push(nid);
                }
                let sample_t = active.time;
                if let Some(pos) = ScriptedAnimClip::sample(&clip.pos_keys, sample_t) {
                    self.node_positions.insert(nid, pos);
                    if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                        sn.position = pos;
                    }
                    self.vm.set_host_position(nid, pos);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_position(nid, pos);
                        if ns.node_id == nid {
                            ns.vm.set_host_position(0, pos);
                        }
                    }
                    host_commands.push(HostCommand::SetPos { id: nid, pos });
                }
                if let Some(rot) = ScriptedAnimClip::sample(&clip.rot_keys, sample_t) {
                    self.node_rotations.insert(nid, rot);
                    if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                        sn.rotation_deg = rot;
                    }
                    self.vm.set_host_rotation(nid, rot);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_rotation(nid, rot);
                        if ns.node_id == nid {
                            ns.vm.set_host_rotation(0, rot);
                        }
                    }
                    host_commands.push(HostCommand::SetRot {
                        id: nid,
                        rot_deg: rot,
                    });
                }
                if let Some(scale) = ScriptedAnimClip::sample(&clip.scale_keys, sample_t) {
                    let clamped = [scale[0].max(0.001), scale[1].max(0.001), scale[2].max(0.001)];
                    self.node_scales.insert(nid, clamped);
                    if let Some(sn) = self.snapshots.iter_mut().find(|s| s.id == nid) {
                        sn.scale = clamped;
                    }
                    self.vm.set_host_scale(nid, clamped);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_scale(nid, clamped);
                        if ns.node_id == nid {
                            ns.vm.set_host_scale(0, clamped);
                        }
                    }
                    host_commands.push(HostCommand::SetScale {
                        id: nid,
                        scale: clamped,
                    });
                }
            }
            for nid in finished_anims {
                self.active_scripted_anims.remove(&nid);
            }
        }

        self.vm.clear_host_button_clicks();
        if !self.ai_agents.is_empty() {
            let mut targets = Vec::new();
            if let Some(cam_id) = self.active_camera_id {
                if let Some(&pos) = self.node_positions.get(&cam_id) {
                    targets.push(crate::ai_fsm::TargetCandidate {
                        id: cam_id.min(u32::MAX as u64) as u32,
                        position: pos,
                        noise_level: 0.0,
                    });
                }
            }
            if targets.is_empty() {
                for &cb_id in self.character_bodies.keys() {
                    if let Some(&pos) = self.node_positions.get(&cb_id) {
                        targets.push(crate::ai_fsm::TargetCandidate {
                            id: cb_id.min(u32::MAX as u64) as u32,
                            position: pos,
                            noise_level: 0.0,
                        });
                    }
                }
            }
            let mut occluders: Vec<bbe_core::Aabb> = Vec::new();
            for (&nid, &pos) in &self.node_positions {
                if self.ai_agents.contains_key(&nid) || self.active_camera_id == Some(nid) || self.character_bodies.contains_key(&nid) {
                    continue;
                }
                let sc = self.node_scales.get(&nid).copied().unwrap_or([1.0; 3]);
                let half = Vec3::new(
                    (sc[0].abs() * 0.5).max(0.05),
                    (sc[1].abs() * 0.5).max(0.05),
                    (sc[2].abs() * 0.5).max(0.05),
                );
                let p = Vec3::from_array(pos);
                occluders.push(bbe_core::Aabb::from_center_half_extents(p, half));
            }
            let mut ai_ids: Vec<u64> = self.ai_agents.keys().copied().collect();
            ai_ids.sort_unstable();
            for ai_id in ai_ids {
                if let Some(agent) = self.ai_agents.get_mut(&ai_id) {
                    let out = agent.step_with_crowd(clamped_dt, &targets, &occluders, &[], &self.nav_crowd);
                    let lvl = out.alert_level;
                    let agent_pos = agent.position;
                    self.node_positions.insert(ai_id, agent_pos);
                    let yaw_deg = out.look_dir[0].atan2(-out.look_dir[2]).to_degrees();
                    let rot_deg = [0.0, yaw_deg, 0.0];
                    self.node_rotations.insert(ai_id, rot_deg);
                    self.vm.set_host_position(ai_id, agent_pos);
                    self.vm.set_host_rotation(ai_id, rot_deg);
                    self.vm.set_host_ai_state(ai_id, lvl);
                    for ns in &mut self.node_scripts {
                        ns.vm.set_host_ai_state(ai_id, lvl);
                        if ns.node_id == ai_id {
                            ns.vm.set_host_ai_state(0, lvl);
                        }
                    }
                    body_updates.push(BodyTransformUpdate {
                        id: ai_id,
                        position: agent_pos,
                        rotation_deg: rot_deg,
                    });
                }
            }
        }
        for ns in &mut self.node_scripts {
            ns.vm.clear_host_button_clicks();
        }
        self.input.begin_frame();
        Ok(PlaytestTickOutput {
            script_result,
            elapsed_secs: self.elapsed_secs,
            rotation_delta_y_deg: rotation_speed_deg_per_sec * clamped_dt,
            body_updates,
            host_commands,
            trigger_events,
            collision_events,
            anim_requests,
            script_errors,
        })
    }

    pub fn stop(mut self) -> Vec<TransformSnapshot> {
        if let Some((id, _)) = self.on_destroy {
            let _ = self.vm.call_id(id, &[]);
        }
        for ns in &mut self.node_scripts {
            if let Some((id, _)) = ns.on_destroy {
                let _ = ns.vm.call_id(id, &[]);
            }
        }
        self.cmd_scratch.clear();
        self.vm.drain_host_commands_into(&mut self.cmd_scratch);
        for ns in &mut self.node_scripts {
            ns.vm.drain_host_commands_into(&mut self.cmd_scratch);
        }
        let cmds = self.cmd_scratch.clone();
        self.apply_commands_to_state_and_physics(&cmds);
        self.state = PlaytestState::Stopped;
        self.snapshots
    }
}

fn build_collider_desc(snap: &TransformSnapshot) -> ColliderDesc {
    let scale_x = snap.scale[0].abs().max(0.05);
    let scale_y = snap.scale[1].abs().max(0.05);
    let scale_z = snap.scale[2].abs().max(0.05);
    let sx = if snap.physics.collider_size[0] > 0.0 {
        (scale_x * snap.physics.collider_size[0].abs()).max(0.05)
    } else {
        scale_x
    };
    let sy = if snap.physics.collider_size[1] > 0.0 {
        (scale_y * snap.physics.collider_size[1].abs()).max(0.05)
    } else {
        scale_y
    };
    let sz = if snap.physics.collider_size[2] > 0.0 {
        (scale_z * snap.physics.collider_size[2].abs()).max(0.05)
    } else {
        scale_z
    };
    let sphere_scale = scale_x.max(scale_y).max(scale_z);
    let radial_scale = scale_x.max(scale_z);
    let sphere_r = if snap.physics.collider_radius > 0.0 {
        (snap.physics.collider_radius.abs() * sphere_scale).max(0.05)
    } else {
        (sx.max(sy).max(sz) * 0.5).max(0.05)
    };
    let capsule_r = if snap.physics.collider_radius > 0.0 {
        (snap.physics.collider_radius.abs() * radial_scale).max(0.05)
    } else {
        (sx.max(sz) * 0.35).max(0.05)
    };
    let capsule_hh = if snap.physics.collider_height > 0.0 {
        ((snap.physics.collider_height.abs() * scale_y - 2.0 * capsule_r).max(0.0)) * 0.5
    } else {
        ((sy - 2.0 * capsule_r).max(0.0)) * 0.5
    };
    let cyl_r = if snap.physics.collider_radius > 0.0 {
        (snap.physics.collider_radius.abs() * radial_scale).max(0.05)
    } else {
        (sx.max(sz) * 0.5).max(0.05)
    };
    let cyl_hh = if snap.physics.collider_height > 0.0 {
        (snap.physics.collider_height.abs() * scale_y * 0.5).max(0.05)
    } else {
        (sy * 0.5).max(0.05)
    };

    let scale_vec = [
        snap.scale[0].abs().max(0.05),
        snap.scale[1].abs().max(0.05),
        snap.scale[2].abs().max(0.05),
    ];
    let scaled_mesh = || {
        snap.physics.trimesh_data.as_ref().map(|(verts, indices)| {
            let sv: Vec<[f32; 3]> = verts
                .iter()
                .map(|v| [v[0] * scale_vec[0], v[1] * scale_vec[1], v[2] * scale_vec[2]])
                .collect();
            (sv, indices.clone())
        })
    };

    let mut collider = match snap.physics.collider_shape {
        1 => ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5)),
        2 => ColliderDesc::sphere(sphere_r),
        3 => ColliderDesc::capsule_y(capsule_hh, capsule_r),
        4 => ColliderDesc::cylinder(cyl_hh, cyl_r),
        5 => {
            if let Some((verts, indices)) = scaled_mesh() {
                ColliderDesc::trimesh(verts, indices)
            } else {
                ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5))
            }
        }
        6 => {
            if let Some((verts, _)) = scaled_mesh() {
                ColliderDesc::convex_hull(verts)
            } else {
                ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5))
            }
        }
        7 => ColliderDesc::cuboid(Vec3::new(sx.max(1.0) * 0.5, 0.04, sz.max(1.0) * 0.5)),
        8 => {
            let is_static = snap.physics.effective_body_type() == 1;
            let scale_pts = |pts: &[[f32; 3]], s: [f32; 3]| -> Vec<[f32; 3]> {
                pts.iter()
                    .map(|v| [v[0] * s[0], v[1] * s[1], v[2] * s[2]])
                    .collect()
            };
            if let Some(payload) = &snap.physics.model_collider {
                match payload {
                    ModelColliderPayload::Heightfield {
                        nrows,
                        ncols,
                        heights,
                        scale: hf_scale,
                    } => ColliderDesc::heightfield(
                        *nrows,
                        *ncols,
                        heights.as_ref().clone(),
                        Vec3::from_array(*hf_scale),
                    ),
                    ModelColliderPayload::TriMesh(arc) => {
                        let sv = scale_pts(&arc.0, scale_vec);
                        if is_static {
                            ColliderDesc::trimesh(sv, arc.1.clone())
                        } else {
                            ColliderDesc::convex_hull(sv)
                        }
                    }
                    ModelColliderPayload::ConvexHull(arc) => {
                        let sv = scale_pts(arc, scale_vec);
                        ColliderDesc::convex_hull(sv)
                    }
                    ModelColliderPayload::Compound(children) => {
                        if is_static && children.iter().any(|c| c.static_trimesh.is_some()) {
                            let mut merged_verts: Vec<[f32; 3]> = Vec::new();
                            let mut merged_indices: Vec<[u32; 3]> = Vec::new();
                            for child in children {
                                let Some(tm) = &child.static_trimesh else {
                                    continue;
                                };
                                let cpos = Vec3::new(
                                    child.local_pos[0] * scale_vec[0],
                                    child.local_pos[1] * scale_vec[1],
                                    child.local_pos[2] * scale_vec[2],
                                );
                                let crot = euler_deg_to_quat(child.local_rot_deg);
                                let cs = [
                                    child.local_scale[0].abs().max(0.05) * scale_vec[0],
                                    child.local_scale[1].abs().max(0.05) * scale_vec[1],
                                    child.local_scale[2].abs().max(0.05) * scale_vec[2],
                                ];
                                let base = merged_verts.len() as u32;
                                for v in &tm.0 {
                                    let p = cpos + crot * Vec3::new(v[0] * cs[0], v[1] * cs[1], v[2] * cs[2]);
                                    merged_verts.push(p.to_array());
                                }
                                for tri in &tm.1 {
                                    merged_indices.push([base + tri[0], base + tri[1], base + tri[2]]);
                                }
                            }
                            if !merged_indices.is_empty() {
                                ColliderDesc::trimesh(merged_verts, merged_indices)
                            } else {
                                ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5))
                            }
                        } else {
                            let mut parts = Vec::with_capacity(children.len());
                            for child in children {
                                let cpos = Vec3::new(
                                    child.local_pos[0] * scale_vec[0],
                                    child.local_pos[1] * scale_vec[1],
                                    child.local_pos[2] * scale_vec[2],
                                );
                                let crot = euler_deg_to_quat(child.local_rot_deg);
                                let cs = [
                                    child.local_scale[0].abs().max(0.05) * scale_vec[0],
                                    child.local_scale[1].abs().max(0.05) * scale_vec[1],
                                    child.local_scale[2].abs().max(0.05) * scale_vec[2],
                                ];
                                let shape = if let Some(hull) = &child.dynamic_hull {
                                    Some(ColliderShape::ConvexHull {
                                        points: scale_pts(hull, cs),
                                    })
                                } else {
                                    child.static_trimesh.as_ref().map(|tm| ColliderShape::ConvexHull {
                                        points: scale_pts(&tm.0, cs),
                                    })
                                };
                                if let Some(sh) = shape {
                                    parts.push((cpos, crot, sh));
                                }
                            }
                            if !parts.is_empty() {
                                ColliderDesc::compound(parts)
                            } else {
                                ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5))
                            }
                        }
                    }
                }
            } else if let Some((verts, indices)) = scaled_mesh() {
                if is_static {
                    ColliderDesc::trimesh(verts, indices)
                } else {
                    ColliderDesc::convex_hull(verts)
                }
            } else {
                ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5))
            }
        }
        _ => match snap.physics.shape_kind {
            1 => ColliderDesc::sphere(sphere_r),
            2 => ColliderDesc::cuboid(Vec3::new(sx * 0.5, (sy * 0.05).max(0.05), sz * 0.5)),
            4 => ColliderDesc::cuboid(Vec3::new(sx.max(1.0) * 0.5, 0.04, sz.max(1.0) * 0.5)),
            5 => ColliderDesc::cylinder(cyl_hh, cyl_r),
            6 => ColliderDesc::capsule_y(capsule_hh, capsule_r),
            _ => ColliderDesc::cuboid(Vec3::new(sx * 0.5, sy * 0.5, sz * 0.5)),
        },
    };

    let volume = (sx * sy * sz).max(0.01);
    collider.density = (snap.physics.mass.max(0.05) / volume).clamp(0.05, 500.0);
    if snap.physics.effective_body_type() == 0 {
        collider.mass_override = Some(snap.physics.mass.max(0.01));
    }
    collider.restitution = snap.physics.restitution.clamp(0.0, 1.0);
    collider.friction = snap.physics.friction.clamp(0.0, 10.0);
    collider.is_sensor = snap.physics.is_sensor;
    collider.local_offset = Vec3::from_array(snap.physics.collider_offset);
    collider.collision_layer = layer_index_to_mask(snap.physics.collision_layer);
    collider.collision_mask = snap.physics.collision_mask;
    collider
}

pub fn layer_index_to_mask(layer: u32) -> u32 {
    1u32 << layer.clamp(1, 32).saturating_sub(1)
}

pub fn euler_deg_to_quat(rot_deg: [f32; 3]) -> Quat {
    (Quat::from_rotation_y(rot_deg[1].to_radians())
        * Quat::from_rotation_x(rot_deg[0].to_radians())
        * Quat::from_rotation_z(rot_deg[2].to_radians()))
    .normalize()
}

pub fn quat_to_euler_deg(q: Quat) -> [f32; 3] {
    let n = q.normalize();
    let r12 = 2.0 * (n.y * n.z - n.w * n.x);
    let rx = (-r12).clamp(-1.0, 1.0).asin();
    let cos_x = rx.cos();
    let (ry, rz) = if cos_x.abs() > 1e-5 {
        let r02 = 2.0 * (n.x * n.z + n.w * n.y);
        let r22 = 1.0 - 2.0 * (n.x * n.x + n.y * n.y);
        let r10 = 2.0 * (n.x * n.y + n.w * n.z);
        let r11 = 1.0 - 2.0 * (n.x * n.x + n.z * n.z);
        (r02.atan2(r22), r10.atan2(r11))
    } else {
        let r20 = 2.0 * (n.x * n.z - n.w * n.y);
        let r00 = 1.0 - 2.0 * (n.y * n.y + n.z * n.z);
        ((-r20).atan2(r00), 0.0)
    };
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

pub(crate) fn format_diagnostics(source: &str, diagnostics: &[Diagnostic]) -> String {
    let index = LineIndex::new(source);
    diagnostics
        .iter()
        .map(|diag| {
            let (line, col) = index.line_col(diag.span.start);
            format!("{line}:{col}: {}", diag.message)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn retarget_node_cmd(cmd: HostCommand, owner_id: u64) -> HostCommand {
    match cmd {
        HostCommand::MoveNode { id: 0, delta } => HostCommand::MoveNode { id: owner_id, delta },
        HostCommand::SetPos { id: 0, pos } => HostCommand::SetPos { id: owner_id, pos },
        HostCommand::RotateNode { id: 0, delta_deg } => HostCommand::RotateNode { id: owner_id, delta_deg },
        HostCommand::SetRot { id: 0, rot_deg } => HostCommand::SetRot { id: owner_id, rot_deg },
        HostCommand::SetScale { id: 0, scale } => HostCommand::SetScale { id: owner_id, scale },
        HostCommand::SetUiChecked { id: 0, checked } => HostCommand::SetUiChecked { id: owner_id, checked },
        HostCommand::PlayUiAnim { id: 0, preset } => HostCommand::PlayUiAnim { id: owner_id, preset },
        HostCommand::StopUiAnim { id: 0 } => HostCommand::StopUiAnim { id: owner_id },
        HostCommand::SetFov { node_id: 0, fov_deg } => HostCommand::SetFov {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            fov_deg,
        },
        HostCommand::NavMoveTo {
            node_id: 0,
            x,
            y,
            z,
            speed,
        } => HostCommand::NavMoveTo {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            x,
            y,
            z,
            speed,
        },
        HostCommand::NavStop { node_id: 0 } => HostCommand::NavStop {
            node_id: owner_id.min(u32::MAX as u64) as u32,
        },
        HostCommand::SetVelocity { node_id: 0, vx, vy, vz } => HostCommand::SetVelocity {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            vx,
            vy,
            vz,
        },
        HostCommand::ApplyImpulse { node_id: 0, ix, iy, iz } => HostCommand::ApplyImpulse {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            ix,
            iy,
            iz,
        },
        HostCommand::EmitParticles { node_id: 0, count } => HostCommand::EmitParticles {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            count,
        },
        HostCommand::AddNodeTag { node_id: 0, tag } => HostCommand::AddNodeTag {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            tag,
        },
        HostCommand::RemoveNodeTag { node_id: 0, tag } => HostCommand::RemoveNodeTag {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            tag,
        },
        HostCommand::SetVisible { node_id: 0, visible } => HostCommand::SetVisible {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            visible,
        },
        HostCommand::PlayAnim {
            node_id: 0,
            clip_name,
            looping,
        } => HostCommand::PlayAnim {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            clip_name,
            looping,
        },
        HostCommand::StopAnim { node_id: 0 } => HostCommand::StopAnim {
            node_id: owner_id.min(u32::MAX as u64) as u32,
        },
        HostCommand::SetAnimSpeed { node_id: 0, speed } => HostCommand::SetAnimSpeed {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            speed,
        },
        HostCommand::MoveAndSlide { node_id: 0, dx, dy, dz } => HostCommand::MoveAndSlide {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            dx,
            dy,
            dz,
        },
        HostCommand::ApplyForce { node_id: 0, fx, fy, fz } => HostCommand::ApplyForce {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            fx,
            fy,
            fz,
        },
        HostCommand::ApplyTorque { node_id: 0, tx, ty, tz } => HostCommand::ApplyTorque {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            tx,
            ty,
            tz,
        },
        HostCommand::SetAngularVelocity { node_id: 0, vx, vy, vz } => HostCommand::SetAngularVelocity {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            vx,
            vy,
            vz,
        },
        HostCommand::SetUiText { id: 0, text } => HostCommand::SetUiText { id: owner_id, text },
        HostCommand::SetUiColor { id: 0, rgba } => HostCommand::SetUiColor { id: owner_id, rgba },
        HostCommand::SetUiPos { id: 0, x, y } => HostCommand::SetUiPos { id: owner_id, x, y },
        HostCommand::TweenPos {
            node_id: 0,
            target,
            duration,
            ease,
        } => HostCommand::TweenPos {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            target,
            duration,
            ease,
        },
        HostCommand::TweenRot {
            node_id: 0,
            target_deg,
            duration,
            ease,
        } => HostCommand::TweenRot {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            target_deg,
            duration,
            ease,
        },
        HostCommand::TweenScale {
            node_id: 0,
            target,
            duration,
            ease,
        } => HostCommand::TweenScale {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            target,
            duration,
            ease,
        },
        HostCommand::StopTweens { node_id: 0 } => HostCommand::StopTweens {
            node_id: owner_id.min(u32::MAX as u64) as u32,
        },
        HostCommand::AnimPlayScripted {
            node_id: 0,
            clip_name,
            looping,
        } => HostCommand::AnimPlayScripted {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            clip_name,
            looping,
        },
        HostCommand::CloneNode {
            new_node_id,
            src_node_id: 0,
            pos,
        } => HostCommand::CloneNode {
            new_node_id,
            src_node_id: owner_id.min(u32::MAX as u64) as u32,
            pos,
        },
        HostCommand::DestroyNode { node_id: 0 } => HostCommand::DestroyNode {
            node_id: owner_id.min(u32::MAX as u64) as u32,
        },
        HostCommand::SetParent {
            child_id: 0,
            parent_id,
        } => HostCommand::SetParent {
            child_id: owner_id.min(u32::MAX as u64) as u32,
            parent_id,
        },
        HostCommand::SetMaterialColor { node_id: 0, rgba } => HostCommand::SetMaterialColor {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            rgba,
        },
        HostCommand::SetMaterialPbr {
            node_id: 0,
            metallic,
            roughness,
        } => HostCommand::SetMaterialPbr {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            metallic,
            roughness,
        },
        HostCommand::SetEmissive {
            node_id: 0,
            color,
            strength,
        } => HostCommand::SetEmissive {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            color,
            strength,
        },
        HostCommand::SetLightEnabled { node_id: 0, enabled } => HostCommand::SetLightEnabled {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            enabled,
        },
        HostCommand::SetLightIntensity { node_id: 0, intensity } => HostCommand::SetLightIntensity {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            intensity,
        },
        HostCommand::SetLightColor { node_id: 0, color } => HostCommand::SetLightColor {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            color,
        },
        HostCommand::SetLightRange { node_id: 0, range } => HostCommand::SetLightRange {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            range,
        },
        HostCommand::AiRegister { node_id: 0, view_range, hear_range } => HostCommand::AiRegister {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            view_range,
            hear_range,
        },
        HostCommand::AiSetPeek { node_id: 0, target } => HostCommand::AiSetPeek {
            node_id: owner_id.min(u32::MAX as u64) as u32,
            target,
        },
        other => other,
    }
}

pub fn default_user_data_dir(project_name: &str) -> std::path::PathBuf {
    if let Ok(custom) = std::env::var("BBE_USER_DATA") {
        return std::path::PathBuf::from(custom).join(project_name);
    }
    if let Ok(home) = std::env::var("HOME") {
        return std::path::PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("bbe")
            .join(project_name);
    }
    std::env::temp_dir().join("bbe").join(project_name)
}

fn seed_physics_props(vm: &mut Vm, id: u64, physics: &PhysicsBodyConfig) {
    let pairs = [
        ("collider.enabled", if physics.enabled { 1.0 } else { 0.0 }),
        ("collider.body_type", f64::from(physics.body_type)),
        ("collider.mass", f64::from(physics.mass)),
        ("collider.restitution", f64::from(physics.restitution)),
        ("collider.gravity_scale", f64::from(physics.gravity_scale)),
        ("collider.friction", f64::from(physics.friction)),
        ("collider.linear_damping", f64::from(physics.linear_damping)),
        ("collider.angular_damping", f64::from(physics.angular_damping)),
        ("collider.ccd", if physics.ccd_enabled { 1.0 } else { 0.0 }),
        ("collider.lock_rotation", if physics.lock_rotation { 1.0 } else { 0.0 }),
        ("collider.freeze_position_x", if physics.freeze_position[0] { 1.0 } else { 0.0 }),
        ("collider.freeze_position_y", if physics.freeze_position[1] { 1.0 } else { 0.0 }),
        ("collider.freeze_position_z", if physics.freeze_position[2] { 1.0 } else { 0.0 }),
        ("collider.freeze_rotation_x", if physics.freeze_rotation[0] { 1.0 } else { 0.0 }),
        ("collider.freeze_rotation_y", if physics.freeze_rotation[1] { 1.0 } else { 0.0 }),
        ("collider.freeze_rotation_z", if physics.freeze_rotation[2] { 1.0 } else { 0.0 }),
        ("collider.can_sleep", if physics.can_sleep { 1.0 } else { 0.0 }),
        ("collider.dominance", f64::from(physics.dominance_group)),
        ("collider.shape_enabled", if physics.collider_enabled { 1.0 } else { 0.0 }),
        ("collider.shape", f64::from(physics.collider_shape)),
        ("collider.size_x", f64::from(physics.collider_size[0])),
        ("collider.size_y", f64::from(physics.collider_size[1])),
        ("collider.size_z", f64::from(physics.collider_size[2])),
        ("collider.radius", f64::from(physics.collider_radius)),
        ("collider.height", f64::from(physics.collider_height)),
        ("collider.offset_x", f64::from(physics.collider_offset[0])),
        ("collider.offset_y", f64::from(physics.collider_offset[1])),
        ("collider.offset_z", f64::from(physics.collider_offset[2])),
        ("collider.layer", f64::from(physics.collision_layer)),
        ("collider.mask", f64::from(physics.collision_mask)),
        ("collider.sensor", if physics.is_sensor { 1.0 } else { 0.0 }),
        ("collider.character", if physics.is_character_body { 1.0 } else { 0.0 }),
        ("collider.character_shape", f64::from(physics.character_shape)),
        ("collider.character_radius", f64::from(physics.character_radius)),
        ("collider.character_height", f64::from(physics.character_height)),
        ("collider.character_offset_x", f64::from(physics.character_offset[0])),
        ("collider.character_offset_y", f64::from(physics.character_offset[1])),
        ("collider.character_offset_z", f64::from(physics.character_offset[2])),
        ("collider.slope_limit", f64::from(physics.character_slope_limit_deg)),
        ("collider.step_height", f64::from(physics.character_step_height)),
        ("collider.snap_distance", f64::from(physics.character_snap_distance)),
        ("collider.skin_width", f64::from(physics.character_skin_width)),
        ("collider.push_force", f64::from(physics.character_push_force)),
    ];
    for (key, value) in pairs {
        vm.set_host_prop_num(id, key, value);
    }
}

fn apply_collider_prop(cfg: &mut PhysicsBodyConfig, key: &str, value: f64) {
    match key {
        "collider.enabled" => cfg.enabled = value != 0.0,
        "collider.body_type" => cfg.body_type = value as u8,
        "collider.mass" => cfg.mass = value as f32,
        "collider.restitution" => cfg.restitution = value as f32,
        "collider.gravity_scale" => cfg.gravity_scale = value as f32,
        "collider.friction" => cfg.friction = value as f32,
        "collider.linear_damping" => cfg.linear_damping = value as f32,
        "collider.angular_damping" => cfg.angular_damping = value as f32,
        "collider.ccd" => cfg.ccd_enabled = value != 0.0,
        "collider.lock_rotation" => cfg.lock_rotation = value != 0.0,
        "collider.freeze_position_x" => cfg.freeze_position[0] = value != 0.0,
        "collider.freeze_position_y" => cfg.freeze_position[1] = value != 0.0,
        "collider.freeze_position_z" => cfg.freeze_position[2] = value != 0.0,
        "collider.freeze_rotation_x" => cfg.freeze_rotation[0] = value != 0.0,
        "collider.freeze_rotation_y" => cfg.freeze_rotation[1] = value != 0.0,
        "collider.freeze_rotation_z" => cfg.freeze_rotation[2] = value != 0.0,
        "collider.can_sleep" => cfg.can_sleep = value != 0.0,
        "collider.dominance" => cfg.dominance_group = value as i8,
        "collider.shape_enabled" => cfg.collider_enabled = value != 0.0,
        "collider.shape" => cfg.collider_shape = value as u8,
        "collider.size_x" => cfg.collider_size[0] = value as f32,
        "collider.size_y" => cfg.collider_size[1] = value as f32,
        "collider.size_z" => cfg.collider_size[2] = value as f32,
        "collider.radius" => cfg.collider_radius = value as f32,
        "collider.height" => cfg.collider_height = value as f32,
        "collider.offset_x" => cfg.collider_offset[0] = value as f32,
        "collider.offset_y" => cfg.collider_offset[1] = value as f32,
        "collider.offset_z" => cfg.collider_offset[2] = value as f32,
        "collider.layer" => cfg.collision_layer = value as u32,
        "collider.mask" => cfg.collision_mask = value as u32,
        "collider.sensor" => cfg.is_sensor = value != 0.0,
        "collider.character" => cfg.is_character_body = value != 0.0,
        "collider.character_shape" => cfg.character_shape = value as u8,
        "collider.character_radius" => cfg.character_radius = value as f32,
        "collider.character_height" => cfg.character_height = value as f32,
        "collider.character_offset_x" => cfg.character_offset[0] = value as f32,
        "collider.character_offset_y" => cfg.character_offset[1] = value as f32,
        "collider.character_offset_z" => cfg.character_offset[2] = value as f32,
        "collider.slope_limit" => cfg.character_slope_limit_deg = value as f32,
        "collider.step_height" => cfg.character_step_height = value as f32,
        "collider.snap_distance" => cfg.character_snap_distance = value as f32,
        "collider.skin_width" => cfg.character_skin_width = value as f32,
        "collider.push_force" => cfg.character_push_force = value as f32,
        _ => {}
    }
}

fn lookup_hook(module: &CompiledModule, name: &str) -> Option<(u16, u8)> {
    let &id = module.fn_lookup.get(name)?;
    Some((id, module.functions[id as usize].arity))
}

fn format_vm_error_with_loc(vm: &Vm, entry: &str, err: VmError) -> String {
    let report = vm.last_error_report(entry);
    let base = format_vm_error(entry, err);
    if let Some((fn_name, line)) = vm.last_error_location() {
        if line > 0 {
            return format!("{base} (in `{fn_name}` at line {line}); {report}");
        }
    }
    if report.contains(" at ") {
        format!("{base}; {report}")
    } else {
        base
    }
}

fn format_vm_error(entry: &str, err: VmError) -> String {
    match err {
        VmError::FunctionNotFound(name) => format!("runtime error in {entry}: function '{name}' not found"),
        VmError::DivisionByZero => format!("runtime error in {entry}: division by zero"),
        VmError::IndexOutOfBounds => format!("runtime error in {entry}: index out of bounds"),
        VmError::InvalidOpcode(op) => format!("runtime error in {entry}: invalid opcode {op}"),
        VmError::FuelExhausted => format!("runtime error in {entry}: instruction fuel exhausted"),
        VmError::CallDepthExceeded => format!("runtime error in {entry}: call depth exceeded"),
        VmError::Yielded => format!("runtime yield in {entry}"),
    }
}

fn extract_rotation_speed(value: Value) -> Option<f32> {
    if value.is_f64() {
        let speed = value.as_f64_unchecked();
        if speed.is_finite() {
            return Some(speed as f32);
        }
        None
    } else if value.is_i32() {
        Some(value.as_i32_unchecked() as f32)
    } else {
        None
    }
}

fn format_value(vm: &Vm, value: Value) -> Option<String> {
    if value == Value::NIL {
        None
    } else if value.is_bool() {
        Some(value.as_bool_unchecked().to_string())
    } else if value.is_i32() {
        Some(value.as_i32_unchecked().to_string())
    } else if value.is_f64() {
        Some(format!("{}", value.as_f64_unchecked()))
    } else if let Some(handle) = value.as_handle() {
        match vm.heap.get(handle) {
            Some(ObjKind::String(text)) => Some(text.clone()),
            Some(ObjKind::List(items)) => Some(format!("list(len={})", items.len())),
            Some(ObjKind::Map(entries)) => Some(format!("map(len={})", entries.len())),
            Some(ObjKind::Struct { fields, .. }) => Some(format!("shape(len={})", fields.len())),
            None => Some("object".to_owned()),
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshots() -> Vec<TransformSnapshot> {
        vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, 1.5, -3.0],
                rotation_deg: [10.0, 20.0, 30.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 2,
                position: [4.25, 0.0, 2.5],
                rotation_deg: [0.0, 90.0, 0.0],
                scale: [2.0, 2.0, 2.0],
                physics: PhysicsBodyConfig::default(),
            },
        ]
    }

    #[test]
    fn valid_script_with_on_update_steps_and_restores_snapshots() {
        let script = r#"
fn main() -> i32 {
    bite init = 1
    return init
}

fn on_update(dt: f64) -> f64 {
    bite speed = 90.0
    return speed
}
"#;
        let original = sample_snapshots();
        let mut session = PlaytestSession::start(script, original.clone()).unwrap();
        assert_eq!(session.state(), PlaytestState::Running);

        let tick1 = session.step(0.5).unwrap();
        assert_eq!(tick1.script_result.as_deref(), Some("90"));
        assert!((tick1.elapsed_secs - 0.5).abs() < 1e-6);
        assert!((tick1.rotation_delta_y_deg - 45.0).abs() < 1e-5);

        let tick2 = session.step(0.25).unwrap();
        assert_eq!(tick2.script_result.as_deref(), Some("90"));
        assert!((tick2.elapsed_secs - 0.75).abs() < 1e-6);
        assert!((tick2.rotation_delta_y_deg - 22.5).abs() < 1e-5);

        let restored = session.stop();
        assert_eq!(restored, original);
    }

    #[test]
    fn valid_script_with_main_only_uses_main_on_step() {
        let script = r#"
fn main() -> i32 {
    bite mut speed = 30
    speed = speed + 30
    return speed
}
"#;
        let original = sample_snapshots();
        let mut session = PlaytestSession::start(script, original.clone()).unwrap();

        let tick = session.step(0.5).unwrap();
        assert_eq!(tick.script_result.as_deref(), Some("60"));
        assert!((tick.rotation_delta_y_deg - 30.0).abs() < 1e-5);

        assert_eq!(session.stop(), original);
    }

    #[test]
    fn void_script_keeps_static_scene_stationary() {
        let script = r#"
on update(dt)
    bite unused = dt
end
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).unwrap();
        let tick = session.step(1.0).unwrap();
        assert_eq!(tick.script_result, None);
        assert_eq!(tick.rotation_delta_y_deg, 0.0);
    }

    #[test]
    fn rigid_body_falls_to_ground_and_pauses_cleanly() {
        let script = "on update(dt)\n    give 0.0\nend\n";
        let snaps = vec![TransformSnapshot {
            id: 7,
            position: [0.0, 4.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                shape_kind: 0,
                enabled: true,
                is_static: false,
                mass: 1.0,
                restitution: 0.2,
                gravity_scale: 1.0,
                ..PhysicsBodyConfig::default()
            },
        }];
        let mut session = PlaytestSession::start(script, snaps.clone()).unwrap();
        assert_eq!(session.physics_body_count(), 1);

        let mut last_y = 4.0f32;
        for _ in 0..90 {
            let tick = session.step(1.0 / 60.0).unwrap();
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 7) {
                last_y = u.position[1];
            }
        }
        assert!(last_y < 1.2 && last_y > 0.35, "expected cube settled near ground, got y={last_y}");

        session.set_paused(true);
        assert!(session.is_paused());
        let paused_tick = session.step(1.0 / 60.0).unwrap();
        assert!(paused_tick.body_updates.is_empty());
        assert_eq!(paused_tick.rotation_delta_y_deg, 0.0);

        let restored = session.stop();
        assert_eq!(restored, snaps);
    }

    #[test]
    fn invalid_syntax_rejected_with_line_and_col() {
        let bad_syntax = "fn main() -> i32 {\n    bite x = \n}\n";
        let err = match PlaytestSession::start(bad_syntax, Vec::new()) {
            Ok(_) => panic!("expected syntax error"),
            Err(err) => err,
        };
        assert!(err.contains(':'), "expected line:col format, got: {err}");
        let mut parts = err.splitn(3, ':');
        let line: u32 = parts.next().unwrap().parse().unwrap();
        let col: u32 = parts.next().unwrap().parse().unwrap();
        assert!(line >= 1);
        assert!(col >= 1);
    }

    #[test]
    fn invalid_type_error_rejected_with_line_and_col() {
        let bad_types = "act main()\n    lock x = 10\n    x = 20\n    give x\nend\n";
        let err = match PlaytestSession::start(bad_types, Vec::new()) {
            Ok(_) => panic!("expected type error"),
            Err(err) => err,
        };
        assert!(err.starts_with("3:"), "expected error on line 3, got: {err}");
        assert!(err.contains("cannot change locked constant"));
    }

    #[test]
    fn runtime_division_by_zero_is_reported() {
        let div_zero = "fn main() -> i32 {\n    return 10 / 0\n}\n";
        let err = match PlaytestSession::start(div_zero, Vec::new()) {
            Ok(_) => panic!("expected runtime error"),
            Err(err) => err,
        };
        assert!(err.contains("division by zero"));
    }

    #[test]
    fn on_once_and_on_repeat_emit_live_host_commands() {
        let script = r#"
on once {
    set_pos(1, 0.0, 3.0, 0.0)
    set_time(17.5)
}

on repeat(dt) {
    move(1, 2.0 * dt, 0.0, 0.0)
    rotate(1, 0.0, 90.0 * dt, 0.0)
}
"#;
        let snaps = vec![TransformSnapshot {
            id: 1,
            position: [0.0, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start(script, snaps).unwrap();
        let tick = session.step(0.5).unwrap();
        assert_eq!(tick.rotation_delta_y_deg, 0.0);
        assert_eq!(tick.host_commands.len(), 4);
        assert_eq!(
            tick.host_commands[0],
            HostCommand::SetPos { id: 1, pos: [0.0, 3.0, 0.0] }
        );
        assert_eq!(tick.host_commands[1], HostCommand::SetTime { hours: 17.5 });
        assert_eq!(
            tick.host_commands[2],
            HostCommand::MoveNode { id: 1, delta: [1.0, 0.0, 0.0] }
        );
        assert_eq!(
            tick.host_commands[3],
            HostCommand::RotateNode { id: 1, delta_deg: [0.0, 45.0, 0.0] }
        );
    }

    #[test]
    fn trigger_zone_fires_on_trigger_and_respects_one_shot_and_rotation() {
        let src = r#"
on repeat(dt) {
    move(3, 2.0 * dt, 0.0, 0.0)
}
on trigger(other) {
    play_sound(7)
    log(other)
}
"#;
        let snaps = vec![TransformSnapshot {
            id: 3,
            position: [0.0, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start(src, snaps).expect("start");
        session.set_triggers(vec![TriggerZoneConfig {
            node_id: 9,
            position: [1.0, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            half_extents: [0.5, 0.5, 0.5],
            one_shot: true,
            enabled: true,
            ..TriggerZoneConfig::default()
        }]);

        let tick1 = session.step(0.1).expect("tick1");
        assert!(tick1.trigger_events.is_empty());

        let tick2 = session.step(0.3).expect("tick2");
        assert_eq!(tick2.trigger_events.len(), 1);
        assert_eq!(tick2.trigger_events[0].zone_node_id, 9);
        assert_eq!(tick2.trigger_events[0].entered_node_id, 3);
        assert!(tick2.host_commands.iter().any(|c| matches!(c, HostCommand::PlaySound { id: 7 })));
        assert!(tick2.host_commands.iter().any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 3.0).abs() < 1e-6)));

        let tick3 = session.step(0.1).expect("tick3");
        assert!(tick3.trigger_events.is_empty());
    }

    #[test]
    fn rotated_and_scaled_trigger_zone_uses_local_obb() {
        let src = "on trigger(z, other) {\n    log(other)\n}\n";
        let snaps = vec![TransformSnapshot {
            id: 4,
            position: [0.0, 0.0, 1.5],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start(src, snaps).expect("start");
        session.set_triggers(vec![TriggerZoneConfig {
            node_id: 10,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 90.0, 0.0],
            scale: [2.0, 1.0, 1.0],
            half_extents: [1.0, 0.5, 0.2],
            one_shot: false,
            enabled: true,
            ..TriggerZoneConfig::default()
        }]);
        let tick = session.step(0.016).expect("tick");
        assert_eq!(tick.trigger_events.len(), 1);
        assert_eq!(tick.trigger_events[0].zone_node_id, 10);
        assert_eq!(tick.trigger_events[0].entered_node_id, 4);
    }

    #[test]
    fn per_node_script_retargets_self_and_updates_ui() {
        let snaps = vec![TransformSnapshot {
            id: 5,
            position: [0.0, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start("on once { }", snaps).expect("start");
        session
            .attach_node_scripts(vec![NodeScriptAttachment {
                node_id: 5,
                source: r#"
on repeat(dt) {
    rotate(0, 0.0, 90.0 * dt, 0.0)
    set_ui_value(12, 42.0)
    set_ui_progress(13, 0.65)
}
"#.to_owned(),
            }])
            .expect("attach");

        let tick = session.step(0.5).expect("step");
        assert!(tick.host_commands.iter().any(|c| matches!(
            c,
            HostCommand::RotateNode { id: 5, delta_deg } if (delta_deg[1] - 45.0).abs() < 1e-4
        )));
        assert!(tick.host_commands.iter().any(|c| matches!(
            c,
            HostCommand::SetUiValue { id: 12, value } if (*value - 42.0).abs() < 1e-4
        )));
        assert!(tick.host_commands.iter().any(|c| matches!(
            c,
            HostCommand::SetUiProgress { id: 13, progress } if (*progress - 0.65).abs() < 1e-4
        )));
    }

    #[test]
    fn set_velocity_and_apply_impulse_retarget_and_drive_3d_body() {
        let snaps = vec![TransformSnapshot {
            id: 8,
            position: [0.0, 1.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                shape_kind: 0,
                enabled: true,
                is_static: false,
                mass: 1.0,
                restitution: 0.2,
                gravity_scale: 1.0,
                ..PhysicsBodyConfig::default()
            },
        }];
        let mut session = PlaytestSession::start("on once { }", snaps).expect("start");
        session
            .attach_node_scripts(vec![NodeScriptAttachment {
                node_id: 8,
                source: r#"
on once {
    set_velocity(0, 0.0, 12.0, 0.0)
    apply_impulse(0, 2.0, 0.0, 0.0)
}
"#.to_owned(),
            }])
            .expect("attach");

        let tick1 = session.step(1.0 / 60.0).expect("tick1");
        assert!(tick1.host_commands.iter().any(|c| matches!(
            c,
            HostCommand::SetVelocity { node_id: 8, vy, .. } if (*vy - 12.0).abs() < 1e-4
        )));
        assert!(tick1.host_commands.iter().any(|c| matches!(
            c,
            HostCommand::ApplyImpulse { node_id: 8, ix, .. } if (*ix - 2.0).abs() < 1e-4
        )));
        let u = tick1.body_updates.iter().find(|b| b.id == 8).expect("body update");
        assert!(u.position[1] > 1.05, "expected upward launch, got y={}", u.position[1]);
        assert!(u.position[0] > 0.01, "expected +x impulse, got x={}", u.position[0]);
    }

    #[test]
    fn cylinder_shape_uses_cylinder_collider_and_static_plane_skips_fallback_ground() {
        let snaps = vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, -4.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [20.0, 1.0, 20.0],
                physics: PhysicsBodyConfig {
                    shape_kind: 2,
                    enabled: true,
                    is_static: true,
                    friction: 0.8,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 2,
                position: [0.0, 1.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 2.0, 1.0],
                physics: PhysicsBodyConfig {
                    shape_kind: 5,
                    enabled: true,
                    is_static: false,
                    mass: 2.0,
                    restitution: 0.05,
                    friction: 0.7,
                    linear_damping: 0.02,
                    angular_damping: 0.1,
                    ccd_enabled: true,
                    lock_rotation: true,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestSession::start("on once { }", snaps).expect("start");
        let mut last_y = 1.0f32;
        let mut last_rot = [0.0f32; 3];
        for _ in 0..180 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 2) {
                last_y = u.position[1];
                last_rot = u.rotation_deg;
            }
        }
        assert!(
            last_y < -2.5 && last_y > -3.5,
            "expected cylinder to fall past y=0 and rest on static plane near y=-2.95, got y={last_y}"
        );
        assert!(
            last_rot[0].abs() < 1e-3 && last_rot[1].abs() < 1e-3 && last_rot[2].abs() < 1e-3,
            "expected locked rotation, got {last_rot:?}"
        );
    }

    #[test]
    fn sensor_collider_fires_on_trigger_hook() {
        let src = r#"
on trigger(zone, other) {
    play_sound(99)
    log(other)
}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 10,
                position: [0.0, 2.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [2.0, 2.0, 2.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    is_static: true,
                    body_type: 1,
                    is_sensor: true,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 20,
                position: [0.0, 5.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    is_static: false,
                    body_type: 0,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestSession::start(src, snaps).expect("start");
        let mut fired = false;
        let mut sound_emitted = false;
        for _ in 0..90 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if tick
                .trigger_events
                .iter()
                .any(|e| e.zone_node_id == 10 && e.entered_node_id == 20)
            {
                fired = true;
            }
            if tick
                .host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::PlaySound { id: 99 }))
            {
                sound_emitted = true;
            }
        }
        assert!(fired, "expected sensor collider to fire TriggerEvent");
        assert!(sound_emitted, "expected on_trigger script hook to run");
    }

    #[test]
    fn kinematic_body_moves_via_script_and_negative_gravity_rises() {
        let src = r#"
on repeat(dt) {
    move(1, 6.0 * dt, 0.0, 0.0)
}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, 2.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 2,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 2,
                position: [0.0, 2.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 0,
                    gravity_scale: -1.5,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestRuntime::start(src, snaps).expect("start");
        session.set_physics_settings(-9.81, 10, 1.0 / 60.0);
        let mut kin_x = 0.0f32;
        let mut anti_y = 2.0f32;
        for _ in 0..30 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 1) {
                kin_x = u.position[0];
            }
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 2) {
                anti_y = u.position[1];
            }
        }
        assert!(kin_x > 2.5, "expected kinematic body to advance in +X, got x={kin_x}");
        assert!(anti_y > 3.5, "expected negative gravity body to rise, got y={anti_y}");
    }

    #[test]
    fn yxz_euler_quat_round_trip_matches_across_angles() {
        let cases = [
            [0.0, 0.0, 0.0],
            [15.0, 35.0, -25.0],
            [-40.0, 120.0, 60.0],
            [70.0, -145.0, 110.0],
            [-65.0, 10.0, -85.0],
        ];
        for angles in cases {
            let q = euler_deg_to_quat(angles);
            let back = quat_to_euler_deg(q);
            let q2 = euler_deg_to_quat(back);
            assert!(
                q.dot(q2).abs() > 0.9999,
                "round-trip quaternion mismatch for {angles:?} -> {back:?}"
            );
            assert!((back[0] - angles[0]).abs() < 1e-2, "rx mismatch: {angles:?} -> {back:?}");
            assert!((back[1] - angles[1]).abs() < 1e-2, "ry mismatch: {angles:?} -> {back:?}");
            assert!((back[2] - angles[2]).abs() < 1e-2, "rz mismatch: {angles:?} -> {back:?}");
        }
    }

    #[test]
    fn build_collider_desc_scales_default_collider_props_by_transform_scale() {
        let floor_snap = TransformSnapshot {
            id: 1,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [20.0, 1.0, 20.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                is_static: true,
                collider_shape: 1,
                collider_size: [1.0, 1.0, 1.0],
                collider_radius: 0.5,
                collider_height: 2.0,
                ..PhysicsBodyConfig::default()
            },
        };
        let floor_col = super::build_collider_desc(&floor_snap);
        match floor_col.shape {
            bbe_physics::ColliderShape::Box { half_extents } => {
                assert!((half_extents.x - 10.0).abs() < 1e-4);
                assert!((half_extents.y - 0.5).abs() < 1e-4);
                assert!((half_extents.z - 10.0).abs() < 1e-4);
            }
            other => panic!("expected Box collider, got {other:?}"),
        }

        let plane_snap = TransformSnapshot {
            physics: PhysicsBodyConfig {
                collider_shape: 7,
                ..floor_snap.physics.clone()
            },
            ..floor_snap.clone()
        };
        let plane_col = super::build_collider_desc(&plane_snap);
        match plane_col.shape {
            bbe_physics::ColliderShape::Box { half_extents } => {
                assert!((half_extents.x - 10.0).abs() < 1e-4);
                assert!((half_extents.y - 0.04).abs() < 1e-4);
                assert!((half_extents.z - 10.0).abs() < 1e-4);
            }
            other => panic!("expected thin Plane Box collider, got {other:?}"),
        }

        let sphere_snap = TransformSnapshot {
            id: 2,
            position: [0.0, 2.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [3.0, 3.0, 3.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                collider_shape: 2,
                collider_size: [1.0, 1.0, 1.0],
                collider_radius: 0.5,
                collider_height: 2.0,
                ..PhysicsBodyConfig::default()
            },
        };
        match super::build_collider_desc(&sphere_snap).shape {
            bbe_physics::ColliderShape::Sphere { radius } => {
                assert!((radius - 1.5).abs() < 1e-4);
            }
            other => panic!("expected Sphere collider, got {other:?}"),
        }

        let cap_snap = TransformSnapshot {
            id: 3,
            position: [0.0, 2.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [2.0, 3.0, 2.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                collider_shape: 3,
                collider_size: [1.0, 1.0, 1.0],
                collider_radius: 0.5,
                collider_height: 2.0,
                ..PhysicsBodyConfig::default()
            },
        };
        match super::build_collider_desc(&cap_snap).shape {
            bbe_physics::ColliderShape::CapsuleY { half_height, radius } => {
                assert!((radius - 1.0).abs() < 1e-4);
                assert!((half_height - 2.0).abs() < 1e-4);
            }
            other => panic!("expected CapsuleY collider, got {other:?}"),
        }

        let cyl_snap = TransformSnapshot {
            physics: PhysicsBodyConfig {
                collider_shape: 4,
                ..cap_snap.physics.clone()
            },
            ..cap_snap
        };
        match super::build_collider_desc(&cyl_snap).shape {
            bbe_physics::ColliderShape::Cylinder { half_height, radius } => {
                assert!((radius - 1.0).abs() < 1e-4);
                assert!((half_height - 3.0).abs() < 1e-4);
            }
            other => panic!("expected Cylinder collider, got {other:?}"),
        }
    }

    #[test]
    fn model_collider_builds_static_trimesh_dynamic_hull_and_compound() {
        let verts = vec![
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [0.0, -1.0, 1.0],
            [0.0, 1.0, 0.0],
        ];
        let tris = vec![[0, 1, 2], [0, 1, 3], [1, 2, 3], [2, 0, 3]];

        let static_snap = TransformSnapshot {
            id: 10,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [2.0, 2.0, 2.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 1,
                collider_shape: 8,
                model_collider: Some(ModelColliderPayload::TriMesh(std::sync::Arc::new((
                    verts.clone(),
                    tris.clone(),
                )))),
                ..PhysicsBodyConfig::default()
            },
        };
        let static_col = super::build_collider_desc(&static_snap);
        assert!(static_col.mass_override.is_none());
        match static_col.shape {
            ColliderShape::TriMesh { vertices, indices } => {
                assert_eq!(vertices.len(), 4);
                assert!((vertices[1][0] - 2.0).abs() < 1e-4);
                assert_eq!(indices.len(), 4);
            }
            other => panic!("expected TriMesh for static model collider, got {other:?}"),
        }

        let dyn_snap = TransformSnapshot {
            id: 11,
            position: [0.0, 4.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 0,
                mass: 4.5,
                collider_shape: 8,
                model_collider: Some(ModelColliderPayload::ConvexHull(std::sync::Arc::new(
                    verts.clone(),
                ))),
                ..PhysicsBodyConfig::default()
            },
        };
        let dyn_col = super::build_collider_desc(&dyn_snap);
        assert_eq!(dyn_col.mass_override, Some(4.5));
        assert!(matches!(dyn_col.shape, ColliderShape::ConvexHull { .. }));

        let child = ChildColliderPayload {
            local_pos: [1.0, 0.0, 0.0],
            local_rot_deg: [0.0, 90.0, 0.0],
            local_scale: [1.0, 1.0, 1.0],
            static_trimesh: Some(std::sync::Arc::new((verts.clone(), tris.clone()))),
            dynamic_hull: Some(std::sync::Arc::new(verts.clone())),
        };
        let comp_static = TransformSnapshot {
            id: 12,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 1,
                collider_shape: 8,
                model_collider: Some(ModelColliderPayload::Compound(vec![child.clone()])),
                ..PhysicsBodyConfig::default()
            },
        };
        let comp_static_desc = super::build_collider_desc(&comp_static);
        match &comp_static_desc.shape {
            ColliderShape::TriMesh { vertices, indices } => {
                assert_eq!(vertices.len(), 4);
                assert_eq!(indices.len(), 4);
            }
            other => panic!("expected merged TriMesh for static compound model, got {other:?}"),
        }
        let mut pw = bbe_physics::PhysicsWorld::new(bbe_core::Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        pw.add_body_with_collider(
            bbe_physics::RigidBodyDesc::fixed(bbe_core::Vec3::ZERO),
            comp_static_desc,
        );

        let comp_dyn = TransformSnapshot {
            id: 13,
            position: [0.0, 3.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 0,
                mass: 3.0,
                collider_shape: 8,
                model_collider: Some(ModelColliderPayload::Compound(vec![child])),
                ..PhysicsBodyConfig::default()
            },
        };
        let comp_dyn_col = super::build_collider_desc(&comp_dyn);
        assert_eq!(comp_dyn_col.mass_override, Some(3.0));
        match comp_dyn_col.shape {
            ColliderShape::Compound { shapes } => {
                assert_eq!(shapes.len(), 1);
                assert!(matches!(shapes[0].2, ColliderShape::ConvexHull { .. }));
            }
            other => panic!("expected Compound of ConvexHull, got {other:?}"),
        }
    }

    #[test]
    fn shape_kind_cylinder_and_capsule_never_fallback_to_trimesh_or_hull() {
        let dummy_mesh = Some((
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            vec![[0, 1, 2]],
        ));
        let cyl_snap = TransformSnapshot {
            id: 21,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 2.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                shape_kind: 5,
                collider_shape: 0,
                trimesh_data: dummy_mesh.clone(),
                ..PhysicsBodyConfig::default()
            },
        };
        assert!(matches!(
            super::build_collider_desc(&cyl_snap).shape,
            ColliderShape::Cylinder { .. }
        ));

        let cap_snap = TransformSnapshot {
            id: 22,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 2.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                shape_kind: 6,
                collider_shape: 0,
                trimesh_data: dummy_mesh,
                ..PhysicsBodyConfig::default()
            },
        };
        assert!(matches!(
            super::build_collider_desc(&cap_snap).shape,
            ColliderShape::CapsuleY { .. }
        ));
    }

    #[test]
    fn layer_index_to_mask_and_dynamic_primitive_mass_override_work() {
        assert_eq!(layer_index_to_mask(0), 1);
        assert_eq!(layer_index_to_mask(1), 1);
        assert_eq!(layer_index_to_mask(2), 1 << 1);
        assert_eq!(layer_index_to_mask(5), 1 << 4);
        assert_eq!(layer_index_to_mask(32), 1u32 << 31);
        assert_eq!(layer_index_to_mask(99), 1u32 << 31);

        let sphere_snap = TransformSnapshot {
            id: 30,
            position: [0.0, 2.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 0,
                mass: 6.25,
                collider_shape: 2,
                collision_layer: 3,
                ..PhysicsBodyConfig::default()
            },
        };
        let col = super::build_collider_desc(&sphere_snap);
        assert_eq!(col.mass_override, Some(6.25));
        assert_eq!(col.collision_layer, 1 << 2);

        let static_sphere = TransformSnapshot {
            physics: PhysicsBodyConfig {
                body_type: 1,
                ..sphere_snap.physics.clone()
            },
            ..sphere_snap
        };
        assert!(super::build_collider_desc(&static_sphere).mass_override.is_none());
    }

    #[test]
    fn sensor_collider_dispatches_on_trigger_exit_when_body_leaves() {
        let src = r#"
on trigger(zone, other) {
    play_sound(11)
}
on trigger_exit(zone, other) {
    play_sound(22)
    log(other)
}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 10,
                position: [0.0, 2.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [2.0, 1.0, 2.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    is_static: true,
                    body_type: 1,
                    is_sensor: true,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 20,
                position: [0.0, 5.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [0.5, 0.5, 0.5],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    is_static: false,
                    body_type: 0,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 30,
                position: [0.0, -5.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [20.0, 1.0, 20.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    is_static: true,
                    body_type: 1,
                    shape_kind: 2,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestSession::start(src, snaps).expect("start");
        let mut saw_enter = false;
        let mut saw_exit = false;
        for _ in 0..120 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if tick
                .host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::PlaySound { id: 11 }))
            {
                saw_enter = true;
            }
            if tick
                .host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::PlaySound { id: 22 }))
            {
                saw_exit = true;
            }
        }
        assert!(saw_enter, "expected on_trigger on sensor enter");
        assert!(saw_exit, "expected on_trigger_exit on sensor exit");
    }

    #[test]
    fn playtest_forwards_freeze_position_and_rotation_axes() {
        let snaps = vec![TransformSnapshot {
            id: 40,
            position: [0.0, 3.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                body_type: 0,
                freeze_position: [false, true, false],
                freeze_rotation: [true, true, true],
                ..PhysicsBodyConfig::default()
            },
        }];
        let mut session = PlaytestSession::start("on once { }", snaps).expect("start");
        let mut last_y = 3.0f32;
        for _ in 0..30 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 40) {
                last_y = u.position[1];
            }
        }
        assert!(
            (last_y - 3.0).abs() < 1e-3,
            "expected frozen Y axis to hold body at y=3.0, got {last_y}"
        );
    }

    #[test]
    fn static_trimesh_terrain_suppresses_fallback_floor() {
        let verts = vec![
            [-20.0, 0.0, -20.0],
            [20.0, 0.0, -20.0],
            [20.0, 0.0, 20.0],
            [-20.0, 0.0, 20.0],
        ];
        let tris = vec![[0, 1, 2], [0, 2, 3]];

        let snaps_shape5 = vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, -4.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 1,
                    collider_shape: 5,
                    trimesh_data: Some((verts.clone(), tris.clone())),
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 2,
                position: [0.0, 1.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 0,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestSession::start("on once { }", snaps_shape5).expect("start");
        let mut last_y = 1.0f32;
        for _ in 0..180 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 2) {
                last_y = u.position[1];
            }
        }
        assert!(
            last_y < -2.5 && last_y > -4.0,
            "expected dynamic body to fall past y=0 and rest on static TriMesh near y=-3.5, got y={last_y}"
        );

        let snaps_shape8 = vec![
            TransformSnapshot {
                id: 10,
                position: [0.0, -4.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 1,
                    collider_shape: 8,
                    model_collider: Some(ModelColliderPayload::TriMesh(std::sync::Arc::new((
                        verts, tris,
                    )))),
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 11,
                position: [0.0, 1.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    enabled: true,
                    body_type: 0,
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session8 = PlaytestSession::start("on once { }", snaps_shape8).expect("start");
        let mut last_y8 = 1.0f32;
        for _ in 0..180 {
            let tick = session8.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|b| b.id == 11) {
                last_y8 = u.position[1];
            }
        }
        assert!(
            last_y8 < -2.5 && last_y8 > -4.0,
            "expected dynamic body to fall past y=0 and rest on static model TriMesh near y=-3.5, got y={last_y8}"
        );
    }

    #[test]
    fn node_script_on_trigger_is_scoped_and_passes_counterpart_id() {
        let global_src = r#"
on trigger(zone, other) {
    play_sound(100)
}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 3,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 7,
                position: [10.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 9,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
        ];
        let mut session = PlaytestSession::start(global_src, snaps).expect("start");
        session.set_triggers(vec![TriggerZoneConfig {
            node_id: 9,
            position: [0.0, 0.0, 0.0],
            half_extents: [1.0, 1.0, 1.0],
            ..TriggerZoneConfig::default()
        }]);
        session
            .attach_node_scripts(vec![
                NodeScriptAttachment {
                    node_id: 3,
                    source: "on trigger(other) {
    play_sound(30)
    log(other)
}
".to_owned(),
                },
                NodeScriptAttachment {
                    node_id: 7,
                    source: "on trigger(other) {
    play_sound(70)
}
".to_owned(),
                },
                NodeScriptAttachment {
                    node_id: 9,
                    source: "on trigger(other) {
    play_sound(90)
    log(other)
}
".to_owned(),
                },
            ])
            .expect("attach");

        let tick = session.step(0.016).expect("step");
        assert_eq!(tick.trigger_events.len(), 1);
        assert!(tick.host_commands.iter().any(|c| matches!(c, HostCommand::PlaySound { id: 100 })));
        assert!(tick.host_commands.iter().any(|c| matches!(c, HostCommand::PlaySound { id: 30 })));
        assert!(tick.host_commands.iter().any(|c| matches!(c, HostCommand::PlaySound { id: 90 })));
        assert!(!tick.host_commands.iter().any(|c| matches!(c, HostCommand::PlaySound { id: 70 })));
        assert!(tick.host_commands.iter().any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 9.0).abs() < 1e-6)));
        assert!(tick.host_commands.iter().any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 3.0).abs() < 1e-6)));
    }

    #[test]
    fn obb_trigger_zone_enforces_collision_layer_and_mask() {
        let snaps = vec![
            TransformSnapshot {
                id: 10,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    collision_layer: 2,
                    collision_mask: 0xFFFF_FFFF,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 11,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    collision_layer: 3,
                    collision_mask: 0xFFFF_FFFF,
                    ..PhysicsBodyConfig::default()
                },
            },
            TransformSnapshot {
                id: 12,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig {
                    collision_layer: 2,
                    collision_mask: layer_index_to_mask(1),
                    ..PhysicsBodyConfig::default()
                },
            },
        ];
        let mut session = PlaytestSession::start("on once { }", snaps).expect("start");
        session.set_triggers(vec![TriggerZoneConfig {
            node_id: 20,
            position: [0.0, 0.0, 0.0],
            half_extents: [1.0, 1.0, 1.0],
            collision_layer: 4,
            collision_mask: layer_index_to_mask(2),
            ..TriggerZoneConfig::default()
        }]);

        let tick = session.step(0.016).expect("step");
        assert_eq!(tick.trigger_events.len(), 1);
        assert_eq!(tick.trigger_events[0].zone_node_id, 20);
        assert_eq!(tick.trigger_events[0].entered_node_id, 10);
    }

    #[test]
    fn anim_script_commands_emit_requests_and_retarget_node_zero() {
        let global_src = r#"
on once {
    play_anim(12, "Walk", true)
    set_anim_speed(12, 1.5)
    stop_anim(12)
}
"#;
        let snaps = vec![TransformSnapshot {
            id: 7,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start(global_src, snaps).expect("start");
        session
            .attach_node_scripts(vec![NodeScriptAttachment {
                node_id: 7,
                source: r#"
on once {
    play_anim(0, "Idle", false)
    set_anim_speed(0, 0.75)
    stop_anim(0)
}
"#
                .to_owned(),
            }])
            .expect("attach");

        let tick = session.step(0.016).expect("step");
        assert_eq!(
            tick.anim_requests,
            vec![
                PlaytestAnimRequest::Play {
                    node_id: 12,
                    clip_name: "Walk".to_owned(),
                    looping: true,
                },
                PlaytestAnimRequest::SetSpeed {
                    node_id: 12,
                    speed: 1.5,
                },
                PlaytestAnimRequest::Stop { node_id: 12 },
                PlaytestAnimRequest::Play {
                    node_id: 7,
                    clip_name: "Idle".to_owned(),
                    looping: false,
                },
                PlaytestAnimRequest::SetSpeed {
                    node_id: 7,
                    speed: 0.75,
                },
                PlaytestAnimRequest::Stop { node_id: 7 },
            ]
        );

        session.set_paused(true);
        let paused = session.step(0.016).expect("paused step");
        assert!(paused.anim_requests.is_empty());
    }

    #[test]
    fn playtest_nav_move_to_steers_agent_and_updates_remaining() {
        let snap = TransformSnapshot {
            id: 5,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            physics: PhysicsBodyConfig::default(),
        };
        let script = r#"
            on once {
                nav_move_to(5, 4.0, 0.0, 0.0, 4.0)
            }
            on update(dt: num) {
                set_var("rem", nav_remaining(5))
            }
        "#;
        let mut session = PlaytestSession::start(script, vec![snap]).expect("start");
        let nav = crate::navmesh::NavMesh::bake(
            crate::navmesh::NavBakeConfig {
                bounds_size: [16.0, 4.0, 16.0],
                cell_size: 0.5,
                ..Default::default()
            },
            &[],
            |_, _| (0.0, [0.0, 1.0, 0.0]),
        );
        session.set_navmeshes(vec![nav]);
        let mut last_pos = [0.0_f32; 3];
        for _ in 0..90 {
            let out = session.step(1.0 / 60.0).expect("step");
            for cmd in &out.host_commands {
                if let HostCommand::SetPos { id: 5, pos } = *cmd {
                    last_pos = pos;
                }
            }
        }
        assert!(last_pos[0] > 3.5, "agent should reach goal X~4.0, got {:?}", last_pos);
    }

    #[test]
    fn playtest_physics_explosion_and_joint_motor_work_from_bb_script() {
        let mut phys = PhysicsBodyConfig::default();
        phys.enabled = true;
        phys.is_static = false;
        phys.collider_enabled = true;
        phys.gravity_scale = 0.0;
        let crate_snap = TransformSnapshot {
            id: 10,
            position: [1.5, 1.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: phys,
        };
        let script = r#"
            on once {
                physics_explosion(0.0, 1.0, 0.0, 5.0, 18.0, 4.0)
            }
        "#;
        let mut session = PlaytestSession::start(script, vec![crate_snap]).expect("start playtest");
        let mut moved_x = 1.5f32;
        for _ in 0..10 {
            let out = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = out.body_updates.iter().find(|u| u.id == 10) {
                moved_x = u.position[0];
            }
        }
        assert!(moved_x > 1.55);
    }

    #[test]
    fn dynamic_body_wakes_and_moves_on_first_frame() {
        let mut phys = PhysicsBodyConfig::default();
        phys.enabled = true;
        phys.is_static = false;
        phys.body_type = 0;
        phys.collider_enabled = true;
        let box_snap = TransformSnapshot {
            id: 40,
            position: [0.0, 5.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: phys,
        };
        let mut session = PlaytestSession::start("", vec![box_snap]).expect("start");
        let tick = session.step(0.004).expect("first small dt step");
        let y_after = tick
            .body_updates
            .iter()
            .find(|u| u.id == 40)
            .map(|u| u.position[1])
            .unwrap_or(5.0);
        assert!(y_after < 5.0, "dynamic body stayed stuck on frame 1: y={y_after}");
    }

    #[test]
    fn wind_zone_pushes_continuously_over_many_steps() {
        let mut phys = PhysicsBodyConfig::default();
        phys.enabled = true;
        phys.is_static = false;
        phys.body_type = 0;
        phys.collider_enabled = true;
        phys.gravity_scale = 0.0;
        let box_snap = TransformSnapshot {
            id: 41,
            position: [0.0, 1.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: phys,
        };
        let mut session = PlaytestSession::start("", vec![box_snap]).expect("start");
        session.set_wind_zones(vec![WindZoneConfig {
            node_id: 99,
            position: [0.0, 1.0, 0.0],
            direction: [1.0, 0.0, 0.0],
            inv_rotation: [0.0, 0.0, 0.0, 1.0],
            box_half_extents: [20.0, 20.0, 20.0],
            box_range: true,
            strength: 12.0,
            turbulence: 0.0,
            gust_frequency: 0.0,
            radius: 30.0,
            is_radial: false,
        }]);
        let mut x_at_15 = 0.0f32;
        let mut x_at_60 = 0.0f32;
        for step_idx in 0..60 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|u| u.id == 41) {
                if step_idx == 14 {
                    x_at_15 = u.position[0];
                }
                if step_idx == 59 {
                    x_at_60 = u.position[0];
                }
            }
        }
        assert!(x_at_15 > 0.05, "wind should move body early: x15={x_at_15}");
        assert!(
            x_at_60 > x_at_15 + 1.0,
            "wind should keep pushing continuously: x15={x_at_15} x60={x_at_60}"
        );
    }

    #[test]
    fn wind_zone_under_static_floor_is_occluded() {
        let floor_snap = TransformSnapshot {
            id: 50,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [20.0, 0.5, 20.0],
            physics: PhysicsBodyConfig {
                enabled: true,
                is_static: true,
                body_type: 1,
                collider_enabled: true,
                ..PhysicsBodyConfig::default()
            },
        };
        let box_snap = TransformSnapshot {
            id: 51,
            position: [0.0, 1.5, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: PhysicsBodyConfig {
                enabled: true,
                is_static: false,
                body_type: 0,
                collider_enabled: true,
                gravity_scale: 0.0,
                ..PhysicsBodyConfig::default()
            },
        };
        let mut session = PlaytestSession::start("", vec![floor_snap, box_snap]).expect("start");
        session.set_wind_zones(vec![WindZoneConfig {
            node_id: 100,
            position: [0.0, -2.0, 0.0],
            direction: [1.0, 0.0, 0.0],
            inv_rotation: [0.0, 0.0, 0.0, 1.0],
            box_half_extents: [15.0, 15.0, 15.0],
            box_range: true,
            strength: 25.0,
            turbulence: 0.0,
            gust_frequency: 0.0,
            radius: 25.0,
            is_radial: false,
        }]);
        let mut x_final = 0.0f32;
        for _ in 0..45 {
            let tick = session.step(1.0 / 60.0).expect("step");
            if let Some(u) = tick.body_updates.iter().find(|u| u.id == 51) {
                x_final = u.position[0];
            }
        }
        assert!(
            x_final.abs() < 0.01,
            "wind placed below static floor should be occluded: x={x_final}"
        );
    }
    #[test]
    fn main_script_on_collision_and_rapier_raycast_and_light_retarget_work() {
        let main_script = r#"
fn on_update(dt: f64) {
    let hit_id = raycast_node(0.0, 1.0, 5.0, 0.0, 0.0, -1.0, 20.0)
    let hit_d = raycast_dist(0.0, 1.0, 5.0, 0.0, 0.0, -1.0, 20.0)
    if hit_id == 11 { set_var("ray_node", 11.0) }
    set_var("ray_dist", hit_d)
}
fn on_collision(a: f64, b: f64, started: f64) {
    if started > 0.5 {
        set_var("col_a", a)
        set_var("col_b", b)
    }
}
"#;
        let light_node_script = r#"
fn on_update(dt: f64) {
    set_light_enabled(0, 0)
    set_light_intensity(0, 2.25)
}
"#;
        // Node 10: static ground floor at y = 0
        let mut floor_phys = PhysicsBodyConfig::default();
        floor_phys.enabled = true;
        floor_phys.body_type = 1;
        floor_phys.collider_enabled = true;
        floor_phys.collider_shape = 1;
        floor_phys.shape_kind = 0;

        // Node 11: dynamic falling cube at y = 1.0 (will collide with floor 10)
        let mut box_phys = PhysicsBodyConfig::default();
        box_phys.enabled = true;
        box_phys.body_type = 0;
        box_phys.collider_enabled = true;
        box_phys.collider_shape = 1;
        box_phys.shape_kind = 0;

        // Node 12: sensor right in front of the raycast origin (z = 3.0) — must be IGNORED by Rapier raycast!
        let mut sensor_phys = PhysicsBodyConfig::default();
        sensor_phys.enabled = true;
        sensor_phys.body_type = 1;
        sensor_phys.collider_enabled = true;
        sensor_phys.collider_shape = 1;
        sensor_phys.is_sensor = true;

        let snaps = vec![
            TransformSnapshot {
                id: 10,
                position: [0.0, -0.5, 0.0],
                rotation_deg: [0.0; 3],
                scale: [20.0, 1.0, 20.0],
                physics: floor_phys,
            },
            TransformSnapshot {
                id: 11,
                position: [0.0, 1.0, 0.0],
                rotation_deg: [0.0; 3],
                scale: [1.0, 1.0, 1.0],
                physics: box_phys,
            },
            TransformSnapshot {
                id: 12,
                position: [0.0, 1.0, 3.0],
                rotation_deg: [0.0; 3],
                scale: [2.0, 2.0, 0.5],
                physics: sensor_phys,
            },
            TransformSnapshot {
                id: 42,
                position: [0.0, 3.0, 0.0],
                rotation_deg: [0.0; 3],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
        ];

        let mut session = PlaytestSession::start(main_script, snaps).unwrap();
        session
            .attach_node_scripts(vec![NodeScriptAttachment {
                node_id: 42,
                source: light_node_script.to_string(),
            }])
            .unwrap();

        let mut saw_light_retarget = false;
        let mut saw_ray_hit_11 = false;
        let mut saw_main_collision = false;

        for _ in 0..45 {
            let out = session.step(1.0 / 60.0).unwrap();
            for cmd in &out.host_commands {
                if *cmd == (HostCommand::SetLightEnabled { node_id: 42, enabled: false }) {
                    saw_light_retarget = true;
                }
                if let HostCommand::SetVar { key, value } = cmd {
                    if key == "ray_node" && (value - 11.0).abs() < 0.01 {
                        saw_ray_hit_11 = true;
                    }
                    if key == "col_a" && (*value == 10.0 || *value == 11.0) {
                        saw_main_collision = true;
                    }
                }
            }
        }

        assert!(saw_light_retarget, "node script set_light_enabled(0, 0) must retarget to owner node 42");
        assert!(saw_ray_hit_11, "Rapier raycast must skip sensor node 12 and hit solid box node 11");
        assert!(saw_main_collision, "main script on_collision must fire when dynamic cube hits floor");
    }

    #[test]
    fn playtest_interaction_grab_carry_release_and_ai_agent_work_from_bb() {
        let script = r#"
fn on_once() {
    ai_register(20, 20.0, 15.0)
    ai_set_peek(20, 0.0, 1.0, 0.0)
    grab_prop(21, 0.0, 1.0, 0.0)
}
fn on_update(dt: f64) {
    update_held_prop(0.0, 1.0, 0.0, 0.0, 0.0, -1.0)
    let st = ai_get_state(20)
    if st == 2 {
        set_var("ai_peeking", 1.0)
    }
    if elapsed() > 0.04 {
        release_prop(0.0, 0.0, -1.0, 1)
    }
}
"#;
        let mut prop_phys = PhysicsBodyConfig::default();
        prop_phys.enabled = true;
        prop_phys.body_type = 0;
        prop_phys.collider_enabled = true;
        prop_phys.collider_shape = 1;
        prop_phys.shape_kind = 0;

        let snaps = vec![
            TransformSnapshot {
                id: 20,
                position: [0.0, 0.0, -6.0],
                rotation_deg: [0.0; 3],
                scale: [1.0, 2.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 21,
                position: [0.0, 1.0, -1.0],
                rotation_deg: [0.0; 3],
                scale: [0.6, 0.6, 0.6],
                physics: prop_phys,
            },
        ];

        let mut session = PlaytestSession::start(script, snaps).unwrap();
        let mut saw_ai_peeking = false;
        let mut held_moved = false;
        for _ in 0..10 {
            let out = session.step(1.0 / 60.0).unwrap();
            for cmd in &out.host_commands {
                if let HostCommand::SetVar { key, value } = cmd {
                    if key == "ai_peeking" && *value > 0.5 {
                        saw_ai_peeking = true;
                    }
                }
            }
            for u in &out.body_updates {
                if u.id == 21 && u.position[2] < -1.1 {
                    held_moved = true;
                }
            }
        }
        assert!(saw_ai_peeking, "ai_set_peek + ai_get_state must report alert level 2 (Peek)");
        assert!(held_moved, "grab_prop + update_held_prop + release_prop must move dynamic prop");
    }

    #[test]
    fn playtest_input_map_actions_and_keys_work_from_bb() {
        let script = r#"
on repeat(dt) {
    set_var("act_down", is_action_down("interact"))
    set_var("act_jp", is_action_just_pressed("interact"))
    set_var("act_str", action_strength("interact"))
    set_var("key_down", is_key_down("E"))
    set_var("key_jp", is_key_just_pressed("E"))
    set_var("pad_down", is_action_down("jump"))
}
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).expect("start playtest");
        session.set_action_bindings(vec![
            ProjectActionBinding {
                name: "interact".to_string(),
                keys: vec!["E".to_string()],
                gamepad_buttons: vec!["West".to_string()],
            },
            ProjectActionBinding {
                name: "jump".to_string(),
                keys: vec!["Space".to_string()],
                gamepad_buttons: vec!["South".to_string()],
            },
        ]);

        // Frame 1: press E + gamepad South
        let mut keys = std::collections::HashSet::new();
        keys.insert("E".to_string());
        keys.insert("South".to_string());
        session.set_raw_keys_down(keys.clone());
        let out1 = session.step(1.0 / 60.0).expect("step 1");
        let get_var = |cmds: &[bbe_bb::HostCommand], name: &str| -> Option<f64> {
            cmds.iter().rev().find_map(|c| match c {
                bbe_bb::HostCommand::SetVar { key, value } if key == name => Some(*value),
                _ => None,
            })
        };
        assert_eq!(get_var(&out1.host_commands, "act_down"), Some(1.0));
        assert_eq!(get_var(&out1.host_commands, "act_jp"), Some(1.0));
        assert_eq!(get_var(&out1.host_commands, "act_str"), Some(1.0));
        assert_eq!(get_var(&out1.host_commands, "key_down"), Some(1.0));
        assert_eq!(get_var(&out1.host_commands, "key_jp"), Some(1.0));
        assert_eq!(get_var(&out1.host_commands, "pad_down"), Some(1.0));

        // Frame 2: still held -> down stays 1.0, just_pressed drops to 0.0
        session.set_raw_keys_down(keys);
        let out2 = session.step(1.0 / 60.0).expect("step 2");
        assert_eq!(get_var(&out2.host_commands, "act_down"), Some(1.0));
        assert_eq!(get_var(&out2.host_commands, "act_jp"), Some(0.0));
        assert_eq!(get_var(&out2.host_commands, "key_down"), Some(1.0));
        assert_eq!(get_var(&out2.host_commands, "key_jp"), Some(0.0));
    }

    #[test]
    fn playtest_mouse_look_delta_is_readable_from_bb() {
        let script = r#"
on repeat(dt) {
    set_var("mdx", get_mouse_dx())
    set_var("mdy", get_mouse_dy())
}
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).expect("start playtest");
        session.set_mouse_delta(14.0, -6.0);
        let out = session.step(1.0 / 60.0).expect("step");
        let get_var = |cmds: &[bbe_bb::HostCommand], name: &str| -> Option<f64> {
            cmds.iter().rev().find_map(|c| match c {
                bbe_bb::HostCommand::SetVar { key, value } if key == name => Some(*value),
                _ => None,
            })
        };
        assert_eq!(get_var(&out.host_commands, "mdx"), Some(14.0));
        assert_eq!(get_var(&out.host_commands, "mdy"), Some(-6.0));
        let out2 = session.step(1.0 / 60.0).expect("step 2");
        assert_eq!(get_var(&out2.host_commands, "mdx"), Some(0.0));
        assert_eq!(get_var(&out2.host_commands, "mdy"), Some(0.0));
    }


    #[test]
    fn playtest_persistent_save_var_and_save_str_roundtrip_and_backup_recovery() {
        let dir = std::env::temp_dir().join("bbe_tier_e_save_test");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let save_file = dir.join("save_slot_0.json");

        // Session 1: write number + string, verify same-frame load_var & load_str.
        let src1 = r#"
on update(dt: f64) {
    save_var("floor", 7.0)
    save_str("checkpoint", "Room_402")
    let f: f64 = load_var("floor", 0.0)
    set_var("loaded_floor", f)
    set_var("has_cp", has_save_var("checkpoint"))
}
"#;
        let mut s1 = PlaytestSession::start(src1, vec![]).expect("start s1");
        s1.set_save_path(&save_file);
        s1.step(1.0 / 60.0).expect("step s1");
        assert!(save_file.is_file(), "atomic save file must exist on disk");
        assert!((s1.save_store().get_number("floor", 0.0) - 7.0).abs() < 1e-6);
        assert_eq!(s1.save_store().get_string("checkpoint", ""), "Room_402");

        // Session 2: fresh PlaytestSession loads persisted values from disk, deletes one, updates floor.
        let src2 = r#"
on update(dt: f64) {
    let f: f64 = load_var("floor", -1.0)
    let cp: str = load_str("checkpoint", "none")
    set_var("restored_floor", f)
    log_text(cp)
    delete_save_var("checkpoint")
    save_var("floor", 8.0)
}
"#;
        let mut s2 = PlaytestSession::start(src2, vec![]).expect("start s2");
        s2.set_save_path(&save_file);
        let out2 = s2.step(1.0 / 60.0).expect("step s2");
        let mut saw_floor_7 = false;
        let mut saw_cp_ok = false;
        for cmd in &out2.host_commands {
            if let HostCommand::SetVar { key, value } = cmd {
                if key == "restored_floor" && (*value - 7.0).abs() < 0.01 {
                    saw_floor_7 = true;
                }
            }
            if let HostCommand::LogText { text } = cmd {
                if text == "Room_402" {
                    saw_cp_ok = true;
                }
            }
        }
        assert!(saw_floor_7, "session 2 must load persisted floor=7.0 from disk");
        assert!(saw_cp_ok, "session 2 must load persisted checkpoint=Room_402 from disk");
        assert!(!s2.save_store().has("checkpoint"), "delete_save_var must remove key");
        assert!((s2.save_store().get_number("floor", 0.0) - 8.0).abs() < 1e-6);

        // Corrupt primary file; session 3 must recover cleanly from .json.bak!
        std::fs::write(&save_file, b"{corrupt").unwrap();
        let mut s3 = PlaytestSession::start("on update(dt: f64) {}", vec![]).expect("start s3");
        s3.set_save_path(&save_file);
        assert!(
            s3.save_store().has("floor"),
            "corrupt primary save must auto-recover from .json.bak"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playtest_tweens_and_scripted_keyframe_animations_interpolate_live() {
        let src = r#"
on once() {
    tween_pos(1, 10.0, 0.0, 0.0, 1.0, 0)
    anim_create("bob")
    anim_add_key_pos("bob", 0.0, 0.0, 0.0, 0.0)
    anim_add_key_pos("bob", 1.0, 0.0, 4.0, 0.0)
    anim_add_key_rot("bob", 0.0, 0.0, 0.0, 0.0)
    anim_add_key_rot("bob", 1.0, 0.0, 90.0, 0.0)
    anim_play_scripted(2, "bob", 1)
}
on update(dt: f64) {}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 1,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 2,
                position: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                physics: PhysicsBodyConfig::default(),
            },
        ];
        let mut session = PlaytestSession::start(src, snaps).expect("start playtest");
        let out1 = session.step(0.5).expect("step 0.5s");
        let p1 = out1.host_commands.iter().rev().find_map(|c| match *c {
            HostCommand::SetPos { id: 1, pos } => Some(pos),
            _ => None,
        }).expect("node 1 tween SetPos");
        assert!((p1[0] - 5.0).abs() < 0.05, "tween half-way x expected ~5.0, got {}", p1[0]);

        let p2 = out1.host_commands.iter().rev().find_map(|c| match *c {
            HostCommand::SetPos { id: 2, pos } => Some(pos),
            _ => None,
        }).expect("node 2 scripted anim SetPos");
        assert!((p2[1] - 2.0).abs() < 0.05, "scripted anim half-way y expected ~2.0, got {}", p2[1]);

        let r2 = out1.host_commands.iter().rev().find_map(|c| match *c {
            HostCommand::SetRot { id: 2, rot_deg } => Some(rot_deg),
            _ => None,
        }).expect("node 2 scripted anim SetRot");
        assert!((r2[1] - 45.0).abs() < 0.5, "scripted anim half-way yaw expected ~45, got {}", r2[1]);

        let out2 = session.step(0.5).expect("step another 0.5s");
        let p1_end = out2.host_commands.iter().rev().find_map(|c| match *c {
            HostCommand::SetPos { id: 1, pos } => Some(pos),
            _ => None,
        }).expect("node 1 tween final SetPos");
        assert!((p1_end[0] - 10.0).abs() < 0.05);
    }

    #[test]
    fn playtest_spawn_clone_destroy_hierarchy_timers_and_signals() {
        let src = r#"
on once() {
    let root: i32 = spawn_primitive("cube", 1.0, 2.0, 3.0, 1.0, 1.0, 1.0)
    let child: i32 = clone_node(root, 4.0, 5.0, 6.0)
    set_parent(child, root)
    timer_set("alarm", 0.3)
    emit_signal("power_out", 99.0)
}
on update(dt: f64) {
    if has_signal("power_out") > 0.5 {
        log(get_signal("power_out"))
    }
    if timer_done("alarm") > 0.5 {
        log_text("ALARM_FIRED")
    }
}
"#;
        let mut session = PlaytestSession::start(src, vec![]).expect("start session");
        // Frame 1 (0.2s): signal from on_once is active, timer still has 0.1s left
        let out1 = session.step(0.2).expect("step 1");
        assert!(out1.host_commands.iter().any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 99.0).abs() < 1e-6)));
        assert!(!out1.host_commands.iter().any(|c| matches!(c, HostCommand::LogText { text } if text == "ALARM_FIRED")));

        // Frame 2 (0.2s): timer finishes (0.1 - 0.2 <= 0) -> ALARM_FIRED!
        let out2 = session.step(0.2).expect("step 2");
        assert!(out2.host_commands.iter().any(|c| matches!(c, HostCommand::LogText { text } if text == "ALARM_FIRED")));

        // Frame 3 (0.2s): timer_done pulse cleared
        let out3 = session.step(0.2).expect("step 3");
        assert!(!out3.host_commands.iter().any(|c| matches!(c, HostCommand::LogText { text } if text == "ALARM_FIRED")));
    }

    #[test]
    fn ui_slider_and_toggle_callbacks_dispatch_to_node_scripts() {
        let slider_script = r#"
fn on_slider_change(val: f64) {
    if val > 0.5 {
        play_ui_anim(0, "pulse")
    } else {
        stop_ui_anim(0)
    }
}
"#;
        let toggle_script = r#"
fn on_toggle_change(checked: f64) {
    if checked > 0.5 {
        set_ui_text(0, "ON")
    } else {
        set_ui_text(0, "OFF")
    }
}
"#;
        let mut session = PlaytestSession::start("fn main() -> i32 { return 0 }", vec![])
            .expect("start session");
        session
            .attach_node_scripts(vec![
                NodeScriptAttachment {
                    node_id: 40,
                    source: slider_script.to_string(),
                },
                NodeScriptAttachment {
                    node_id: 41,
                    source: toggle_script.to_string(),
                },
            ])
            .expect("attach UI node scripts");

        let cmds1 = session.set_ui_slider(40, 0.8).expect("slider 0.8");
        assert!(cmds1.iter().any(|c| matches!(c, HostCommand::PlayUiAnim { id: 40, preset } if preset == "pulse")));

        let cmds2 = session.set_ui_slider(40, 0.2).expect("slider 0.2");
        assert!(cmds2.iter().any(|c| matches!(c, HostCommand::StopUiAnim { id: 40 })));

        let cmds3 = session.set_ui_toggle(41, true).expect("toggle true");
        assert!(cmds3.iter().any(|c| matches!(c, HostCommand::SetUiText { id: 41, text } if text == "ON")));

        let cmds4 = session.set_ui_toggle(41, false).expect("toggle false");
        assert!(cmds4.iter().any(|c| matches!(c, HostCommand::SetUiText { id: 41, text } if text == "OFF")));
    }

    #[test]
    fn playtest_hooks_properties_scene_and_user_data_roundtrip() {
        let dir = std::env::temp_dir().join(format!("bbe-user-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { std::env::set_var("BBE_USER_DATA", &dir); }
        let script = r#"
bite destroyed = 0.0
bite inputs = 0.0
bite signals = 0.0
on ready {
    save_var("hp", 42.0)
    set_prop_num(1, "position.y", 2.5)
    set_prop_num(1, "light.intensity", 3.0)
    set_prop_num(1, "camera.fov", 70.0)
    set_prop_num(1, "audio.volume", 0.25)
    set_prop_num(1, "material.metallic", 0.6)
    set_prop_num(1, "material.roughness", 0.2)
    set_prop_text(1, "ui.text", "Ready")
    create_node("cube", "Spawned")
    instance_scene("Enemy", 1.0, 0.0, 2.0)
    emit_signal("boot", 1.0)
}
on input(x, y) {
    inputs = inputs + 1.0
}
on signal(name, value) {
    signals = signals + value
}
on update(dt) {
    set_var("hp", load_var("hp", 0.0))
    set_var("y", get_prop_num(1, "position.y"))
    set_var("light", get_light_intensity(1))
    set_var("fov", get_fov(1))
    set_var("vol", get_audio_volume(1))
    set_var("metal", get_material_metallic(1))
    set_var("rough", get_material_roughness(1))
    set_var("text", 1.0)
    set_var("inputs", inputs)
    set_var("signals", signals)
    set_var("path", 1.0)
}
on destroy {
    destroyed = 1.0
    save_var("destroyed", destroyed)
}
"#;
        let snaps = vec![TransformSnapshot {
            id: 1,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start_deferred(script, snaps).expect("start");
        session.use_default_user_data_dir("hooktest");
        session.run_start_hooks().expect("ready");
        session.step(1.0 / 60.0).expect("step");
        assert_eq!(session.script_var("hp"), Some(42.0));
        assert_eq!(session.script_var("y"), Some(2.5));
        assert_eq!(session.script_var("light"), Some(3.0));
        assert_eq!(session.script_var("fov"), Some(70.0));
        assert_eq!(session.script_var("vol"), Some(0.25));
        assert_eq!(session.script_var("metal"), Some(0.6));
        assert_eq!(session.script_var("rough"), Some(0.2));
        assert!(session.script_var("inputs").unwrap_or(0.0) >= 1.0);
        assert!(session.pending_instances().iter().any(|(n, _, _)| n == "Enemy"));
        let save_file = dir.join("hooktest").join("save_slot_0.json");
        assert!(save_file.exists(), "save must land in user data dir");
        let _ = session.stop();
        let store = crate::save_system::SaveStore::load_or_default(&save_file);
        assert_eq!(store.numbers.get("destroyed").copied(), Some(1.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playtest_runtime_error_includes_file_and_line() {
        let script = r#"
on repeat(dt) {
    bite z = 1 / 0
}
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).expect("start");
        let err = session.step(1.0 / 60.0).expect_err("division by zero");
        assert!(
            err.contains("line") || err.contains(":") || err.contains("on_repeat"),
            "error should include location, got {err}"
        );
    }

    #[test]
    fn playtest_script_rebuilds_live_rapier_collider_and_body() {
        let script = r#"
bite phase = 0.0
on update(dt) {
    if phase < 0.5 {
        set_var("d0", raycast_dist(0.0, 8.0, 0.0, 0.0, -1.0, 0.0, 20.0))
        set_collider_size_y(1, 4.0)
        set_collider_mass(1, 9.0)
        phase = 1.0
    } elif phase < 1.5 {
        set_var("d1", raycast_dist(0.0, 8.0, 0.0, 0.0, -1.0, 0.0, 20.0))
        set_collider_body_type(1, 1.0)
        phase = 2.0
    } else {
        set_var("y", get_pos_y(1))
    }
}
"#;
        let mut physics = PhysicsBodyConfig::default();
        physics.enabled = true;
        physics.body_type = 0;
        physics.mass = 1.0;
        physics.gravity_scale = 0.0;
        physics.collider_shape = 1;
        physics.collider_size = [1.0, 1.0, 1.0];
        let snaps = vec![TransformSnapshot {
            id: 1,
            position: [0.0, 2.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics,
        }];
        let mut session = PlaytestSession::start(script, snaps).expect("start");
        session.step(1.0 / 60.0).expect("measure");
        let d0 = session.script_var("d0").expect("d0");
        session.step(1.0 / 60.0).expect("rebuild");
        let d1 = session.script_var("d1").expect("d1");
        assert!(d0 > 5.0 && d0 < 6.0, "initial top hit should be near 5.5, got {d0}");
        assert!(d1 > 3.5 && d1 < 4.5, "resized top hit should be near 4.0, got {d1}");
        assert!(
            (session.live_body_mass(1).unwrap_or(0.0) - 9.0).abs() < 0.05,
            "live Rapier mass should follow script mass, got {:?}",
            session.live_body_mass(1)
        );
        session.step(1.0 / 60.0).expect("freeze");
        let y_static = session.node_position(1).expect("pos")[1];
        for _ in 0..20 {
            session.step(1.0 / 60.0).expect("hold");
        }
        let y_later = session.node_position(1).expect("pos")[1];
        assert!(
            (y_later - y_static).abs() < 0.05,
            "static rebuild must stop falling, y0={y_static} y1={y_later}"
        );
        assert!(!session.live_body_is_dynamic(1));
    }

    #[test]
    fn playtest_dedicated_collider_particle_ui_roundtrip() {
        let script = r#"
on ready {
    set_collider_mass(1, 3.25)
    set_collider_friction(1, 0.15)
    set_particle_emission_rate(1, 33.0)
    set_ui_opacity(1, 0.4)
    set_ui_text(1, "Hi")
}
on update(dt) {
    set_var("mass", get_collider_mass(1))
    set_var("friction", get_collider_friction(1))
    set_var("rate", get_particle_emission_rate(1))
    set_var("opacity", get_ui_opacity(1))
}
"#;
        let snaps = vec![TransformSnapshot {
            id: 1,
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            physics: PhysicsBodyConfig::default(),
        }];
        let mut session = PlaytestSession::start(script, snaps).expect("start");
        session.step(1.0 / 60.0).expect("step");
        assert_eq!(session.script_var("mass"), Some(3.25));
        assert_eq!(session.script_var("friction"), Some(0.15));
        assert_eq!(session.script_var("rate"), Some(33.0));
        assert_eq!(session.script_var("opacity"), Some(0.4));
    }

    #[test]
    fn playtest_headless_complete_gameplay_sample() {
        let src = include_str!("../../../samples/complete_gameplay.bb");
        let mut session = PlaytestSession::start(src, Vec::new()).expect("sample compiles");
        for _ in 0..8 {
            session.step(1.0 / 60.0).expect("sample step");
        }
        assert_eq!(session.state(), PlaytestState::Running);
    }

    #[test]
    fn playtest_sandboxed_file_management_tags_and_cross_node_call() {
        let dir = std::env::temp_dir().join(format!("bbe_playtest_userdata_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let main_script = r#"
on once {
    add_tag(2, "target")
    call_node(2, "trigger_save")
}
"#;
        let node_script = r#"
fn trigger_save() {
    if has_tag(0, "target") == 1 {
        file_write("progress/note.txt", "hit_ok")
        if file_exists("progress/note.txt") == 1 {
            set_var("file_saved", 1.0)
        }
    }
}
"#;
        let snaps = vec![
            TransformSnapshot {
                id: 1,
                position: [0.0; 3],
                rotation_deg: [0.0; 3],
                scale: [1.0; 3],
                physics: PhysicsBodyConfig::default(),
            },
            TransformSnapshot {
                id: 2,
                position: [1.0, 0.0, 0.0],
                rotation_deg: [0.0; 3],
                scale: [1.0; 3],
                physics: PhysicsBodyConfig::default(),
            },
        ];
        let mut session = PlaytestSession::start(main_script, snaps).expect("start playtest");
        session.set_user_data_dir(&dir);
        session
            .attach_node_scripts(vec![NodeScriptAttachment {
                node_id: 2,
                source: node_script.to_string(),
            }])
            .expect("attach node script");
        // Step 1 dispatches main on_once commands (add_tag + call_node -> queues node's commands).
        session.step(1.0 / 60.0).expect("step 1");
        // Step 2 processes commands emitted by the cross-node method call.
        session.step(1.0 / 60.0).expect("step 2");

        let saved_path = dir.join("progress").join("note.txt");
        assert!(saved_path.exists(), "expected node script to write sandboxed file");
        assert_eq!(std::fs::read_to_string(&saved_path).unwrap(), "hit_ok");
        assert_eq!(session.script_var("file_saved"), Some(1.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

}
