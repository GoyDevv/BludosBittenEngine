use bbe_core::{Quat, Vec3};
use bbe_physics::{BodyHandle, PhysicsWorld};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrabConfig {
    pub max_grab_distance: f32,
    pub hold_distance: f32,
    pub hold_height_offset: f32,
    pub throw_impulse: f32,
    pub snap_surface_margin: f32,
}

impl Default for GrabConfig {
    fn default() -> Self {
        Self {
            max_grab_distance: 3.2,
            hold_distance: 1.65,
            hold_height_offset: -0.15,
            throw_impulse: 6.5,
            snap_surface_margin: 0.02,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClimbableZone {
    pub zone_id: u32,
    pub entry_pos: [f32; 3],
    pub top_pos: [f32; 3],
    pub entry_radius: f32,
    pub climb_duration_sec: f32,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ClimbState {
    Grounded,
    Climbing { zone_id: u32 },
    Mounted { zone_id: u32 },
    Dismounting { zone_id: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldPropState {
    pub prop_id: u32,
    pub body: BodyHandle,
    pub yaw_offset_rad: f32,
    pub half_height: f32,
}

/// Reusable first-person physics prop grab/carry/stack/throw and climbable ledge/loft controller.
#[derive(Clone, Debug)]
pub struct InteractionController {
    pub config: GrabConfig,
    pub held: Option<HeldPropState>,
    pub climb_state: ClimbState,
    climb_progress: f32,
    climb_start_pos: Vec3,
    climb_end_pos: Vec3,
    climb_duration: f32,
}

impl Default for InteractionController {
    fn default() -> Self {
        Self::new(GrabConfig::default())
    }
}

impl InteractionController {
    pub fn new(config: GrabConfig) -> Self {
        Self {
            config,
            held: None,
            climb_state: ClimbState::Grounded,
            climb_progress: 0.0,
            climb_start_pos: Vec3::ZERO,
            climb_end_pos: Vec3::ZERO,
            climb_duration: 0.45,
        }
    }

    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    /// Picks up a dynamic physics body if within `max_grab_distance` of `camera_pos`.
    pub fn try_grab(
        &mut self,
        physics: &PhysicsWorld,
        prop_id: u32,
        body: BodyHandle,
        half_height: f32,
        camera_pos: [f32; 3],
    ) -> bool {
        if self.held.is_some() {
            return false;
        }
        let Some(tf) = physics.body_transform(body) else {
            return false;
        };
        if tf.position.distance(Vec3::from_array(camera_pos)) > self.config.max_grab_distance {
            return false;
        }
        self.held = Some(HeldPropState {
            prop_id,
            body,
            yaw_offset_rad: 0.0,
            half_height: half_height.max(0.05),
        });
        true
    }

    pub fn rotate_held(&mut self, delta_yaw_rad: f32) {
        if let Some(held) = self.held.as_mut() {
            held.yaw_offset_rad = (held.yaw_offset_rad + delta_yaw_rad).rem_euclid(std::f32::consts::TAU);
        }
    }

    /// Updates the held physics body to track in front of the player camera while zeroing drift.
    pub fn update_held(
        &mut self,
        physics: &mut PhysicsWorld,
        camera_pos: [f32; 3],
        camera_forward: [f32; 3],
    ) -> Option<(u32, [f32; 3])> {
        let held = self.held?;
        let cam = Vec3::from_array(camera_pos);
        let fwd = Vec3::from_array(camera_forward)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let target = cam + fwd * self.config.hold_distance + Vec3::new(0.0, self.config.hold_height_offset, 0.0);
        let rot = Quat::from_rotation_y(held.yaw_offset_rad);
        physics.set_body_position(held.body, target, rot);
        physics.set_linear_velocity(held.body, Vec3::ZERO);
        physics.set_angular_velocity(held.body, Vec3::ZERO);
        Some((held.prop_id, target.to_array()))
    }

    /// Places/stacks the held prop cleanly at `surface_pos` (offset upward by its half-height)
    /// and zeroes velocity so stacked props settle without jitter.
    pub fn place_held_on_surface(
        &mut self,
        physics: &mut PhysicsWorld,
        surface_pos: [f32; 3],
    ) -> Option<(u32, [f32; 3])> {
        let held = self.held.take()?;
        let final_pos = Vec3::new(
            surface_pos[0],
            surface_pos[1] + held.half_height + self.config.snap_surface_margin,
            surface_pos[2],
        );
        let rot = Quat::from_rotation_y(held.yaw_offset_rad);
        physics.set_body_position(held.body, final_pos, rot);
        physics.set_linear_velocity(held.body, Vec3::ZERO);
        physics.set_angular_velocity(held.body, Vec3::ZERO);
        Some((held.prop_id, final_pos.to_array()))
    }

    /// Releases the held prop forward with `throw_impulse` velocity.
    pub fn throw_held(
        &mut self,
        physics: &mut PhysicsWorld,
        camera_forward: [f32; 3],
    ) -> Option<u32> {
        let held = self.held.take()?;
        let fwd = Vec3::from_array(camera_forward)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        physics.set_linear_velocity(held.body, fwd * self.config.throw_impulse);
        Some(held.prop_id)
    }

    /// Begins climbing into a `ClimbableZone` (ledge, ladder, vent, or overhead loft) if in range.
    pub fn try_start_climb(&mut self, player_pos: [f32; 3], zone: &ClimbableZone) -> bool {
        if self.climb_state != ClimbState::Grounded {
            return false;
        }
        let dist = Vec3::from_array(player_pos).distance(Vec3::from_array(zone.entry_pos));
        if dist > zone.entry_radius.max(0.5) {
            return false;
        }
        self.climb_state = ClimbState::Climbing {
            zone_id: zone.zone_id,
        };
        self.climb_progress = 0.0;
        self.climb_start_pos = Vec3::from_array(player_pos);
        self.climb_end_pos = Vec3::from_array(zone.top_pos);
        self.climb_duration = zone.climb_duration_sec.max(0.1);
        true
    }

    /// Begins dismounting from a mounted `ClimbableZone` back down to `zone.entry_pos`.
    pub fn try_dismount(&mut self, player_pos: [f32; 3], zone: &ClimbableZone) -> bool {
        if self.climb_state
            != (ClimbState::Mounted {
                zone_id: zone.zone_id,
            })
        {
            return false;
        }
        self.climb_state = ClimbState::Dismounting {
            zone_id: zone.zone_id,
        };
        self.climb_progress = 0.0;
        self.climb_start_pos = Vec3::from_array(player_pos);
        self.climb_end_pos = Vec3::from_array(zone.entry_pos);
        self.climb_duration = zone.climb_duration_sec.max(0.1);
        true
    }

    /// Advances active climb or dismount interpolation, returning the interpolated player position
    /// while transitioning.
    pub fn step_climb(&mut self, dt_sec: f32) -> Option<[f32; 3]> {
        match self.climb_state {
            ClimbState::Climbing { zone_id } => {
                self.climb_progress = (self.climb_progress + dt_sec.max(0.0) / self.climb_duration)
                    .clamp(0.0, 1.0);
                let t = smoothstep(self.climb_progress);
                let pos = self.climb_start_pos.lerp(self.climb_end_pos, t);
                if self.climb_progress >= 1.0 {
                    self.climb_state = ClimbState::Mounted { zone_id };
                }
                Some(pos.to_array())
            }
            ClimbState::Dismounting { .. } => {
                self.climb_progress = (self.climb_progress + dt_sec.max(0.0) / self.climb_duration)
                    .clamp(0.0, 1.0);
                let t = smoothstep(self.climb_progress);
                let pos = self.climb_start_pos.lerp(self.climb_end_pos, t);
                if self.climb_progress >= 1.0 {
                    self.climb_state = ClimbState::Grounded;
                }
                Some(pos.to_array())
            }
            _ => None,
        }
    }
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_physics::{ColliderDesc, RigidBodyDesc};

    #[test]
    fn grab_carry_stack_and_throw_prop_in_physics_world() {
        let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let (body, _) = physics.add_body_with_collider(
            RigidBodyDesc::dynamic(Vec3::new(0.0, 0.5, -1.5)),
            ColliderDesc::cuboid(Vec3::splat(0.4)),
        );
        let mut ctrl = InteractionController::default();

        assert!(ctrl.try_grab(&physics, 100, body, 0.4, [0.0, 1.6, 0.0]));
        ctrl.rotate_held(0.5);
        let carried = ctrl.update_held(&mut physics, [0.0, 1.6, 0.0], [0.0, 0.0, -1.0]);
        assert!(carried.is_some());

        let placed = ctrl.place_held_on_surface(&mut physics, [1.0, 0.8, -2.0]).unwrap();
        assert!((placed.1[1] - 1.22).abs() < 1e-4);
        assert!(!ctrl.is_holding());

        // Re-grab and throw forward.
        assert!(ctrl.try_grab(&physics, 100, body, 0.4, [1.0, 1.6, -1.0]));
        assert_eq!(ctrl.throw_held(&mut physics, [0.0, 0.0, -1.0]), Some(100));
        let vel = physics.body_transform(body).unwrap().linear_velocity;
        assert!(vel.z < -5.0);
    }

    #[test]
    fn climbable_zone_smoothly_climbs_mounts_and_dismounts() {
        let zone = ClimbableZone {
            zone_id: 3,
            entry_pos: [0.0, 0.0, 0.0],
            top_pos: [0.0, 2.4, -0.8],
            entry_radius: 1.5,
            climb_duration_sec: 0.4,
        };
        let mut ctrl = InteractionController::default();
        assert!(ctrl.try_start_climb([0.2, 0.0, 0.1], &zone));
        let mut pos = [0.0; 3];
        for _ in 0..4 {
            if let Some(p) = ctrl.step_climb(0.12) {
                pos = p;
            }
        }
        assert_eq!(ctrl.climb_state, ClimbState::Mounted { zone_id: 3 });
        assert!((pos[1] - 2.4).abs() < 1e-3);

        assert!(ctrl.try_dismount(pos, &zone));
        for _ in 0..4 {
            if let Some(p) = ctrl.step_climb(0.12) {
                pos = p;
            }
        }
        assert_eq!(ctrl.climb_state, ClimbState::Grounded);
        assert!(pos[1].abs() < 1e-3);
    }
}
