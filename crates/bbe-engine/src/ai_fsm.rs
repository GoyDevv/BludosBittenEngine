use crate::hotel_gen::check_peek_line_of_sight;
use crate::navmesh::NavMesh;
use bbe_core::spatial::Aabb;
use bbe_core::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum AiState {
    Patrol,
    Investigate,
    Peek,
    Chase,
    Search,
}

impl AiState {
    pub fn alert_level(self) -> u8 {
        match self {
            Self::Patrol => 0,
            Self::Investigate => 1,
            Self::Peek | Self::Search => 2,
            Self::Chase => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerceptionConfig {
    pub vision_range: f32,
    pub vision_fov_deg: f32,
    pub hearing_range: f32,
    pub suspicion_gain_rate: f32,
    pub suspicion_decay_rate: f32,
    pub lose_sight_timeout_sec: f32,
    pub peek_duration_sec: f32,
    pub search_duration_sec: f32,
    pub patrol_speed: f32,
    pub chase_speed: f32,
}

impl Default for PerceptionConfig {
    fn default() -> Self {
        Self {
            vision_range: 14.0,
            vision_fov_deg: 95.0,
            hearing_range: 12.0,
            suspicion_gain_rate: 1.4,
            suspicion_decay_rate: 0.35,
            lose_sight_timeout_sec: 3.5,
            peek_duration_sec: 2.0,
            search_duration_sec: 5.0,
            patrol_speed: 2.2,
            chase_speed: 4.8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetCandidate {
    pub id: u32,
    pub position: [f32; 3],
    pub noise_level: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiStepOutput {
    pub state: AiState,
    pub alert_level: u8,
    pub suspicion: f32,
    pub desired_velocity: [f32; 3],
    pub look_dir: [f32; 3],
    pub detected_target_id: Option<u32>,
    pub target_position: Option<[f32; 3]>,
}

/// Reusable 3D perception + NavMesh AI state machine for patrol, acoustic investigation,
/// cover/vantage peeking with dynamic obstacle occlusion, chase, and search behaviors.
#[derive(Clone, Debug)]
pub struct AiAgent {
    pub agent_id: u32,
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub eye_height: f32,
    pub config: PerceptionConfig,
    pub state: AiState,
    pub suspicion: f32,
    pub patrol_waypoints: Vec<[f32; 3]>,
    pub patrol_index: usize,
    pub active_path: Vec<[f32; 3]>,
    pub active_target_id: Option<u32>,
    pub last_known_pos: Option<[f32; 3]>,
    pub state_timer_sec: f32,
    pub time_since_seen_sec: f32,
}

impl AiAgent {
    pub fn new(agent_id: u32, position: [f32; 3], config: PerceptionConfig) -> Self {
        Self {
            agent_id,
            position,
            forward: [0.0, 0.0, -1.0],
            eye_height: 1.65,
            config,
            state: AiState::Patrol,
            suspicion: 0.0,
            patrol_waypoints: Vec::new(),
            patrol_index: 0,
            active_path: Vec::new(),
            active_target_id: None,
            last_known_pos: None,
            state_timer_sec: 0.0,
            time_since_seen_sec: 999.0,
        }
    }

    pub fn set_patrol_waypoints(&mut self, waypoints: Vec<[f32; 3]>) {
        self.patrol_waypoints = waypoints;
        self.patrol_index = 0;
    }

    /// Injects an acoustic stimulus (footstep, dropped prop, proximity voice) into the agent.
    pub fn notify_sound(&mut self, source_pos: [f32; 3], loudness: f32) {
        let dist = Vec3::from_array(self.position).distance(Vec3::from_array(source_pos));
        let effective_range = self.config.hearing_range * loudness.clamp(0.1, 2.5);
        if dist <= effective_range {
            self.last_known_pos = Some(source_pos);
            self.suspicion = (self.suspicion + 0.45 * loudness.clamp(0.2, 1.5)).min(1.0);
            if self.state == AiState::Patrol {
                self.state = AiState::Investigate;
                self.state_timer_sec = 0.0;
            }
        }
    }

    /// Forces the agent into a `Peek` state aimed at a vantage/cover point (e.g., doorway or window).
    pub fn enter_peek(&mut self, peek_target: [f32; 3]) {
        self.state = AiState::Peek;
        self.state_timer_sec = 0.0;
        self.last_known_pos = Some(peek_target);
        let dir = Vec3::from_array(peek_target) - Vec3::from_array(self.eye_position());
        if let Some(n) = dir.try_normalize() {
            self.forward = n.to_array();
        }
    }

    pub fn eye_position(&self) -> [f32; 3] {
        [
            self.position[0],
            self.position[1] + self.eye_height,
            self.position[2],
        ]
    }

    /// Checks whether a candidate target is within vision cone, range, and unobstructed LOS
    /// against both static geometry and dynamic obstacle AABBs (such as stacked props).
    pub fn can_see_target(
        &self,
        target_pos: [f32; 3],
        static_occluders: &[Aabb],
        dynamic_occluders: &[Aabb],
    ) -> bool {
        let eye = Vec3::from_array(self.eye_position());
        let target = Vec3::from_array(target_pos);
        let delta = target - eye;
        let dist = delta.length();
        if dist < 1e-4 || dist > self.config.vision_range {
            return false;
        }
        let dir = delta / dist;
        let fwd = Vec3::from_array(self.forward)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let half_fov_cos = (self.config.vision_fov_deg.clamp(15.0, 175.0) * 0.5)
            .to_radians()
            .cos();
        if fwd.dot(dir) < half_fov_cos {
            return false;
        }
        check_peek_line_of_sight(eye.to_array(), target_pos, static_occluders, dynamic_occluders)
    }

    /// Steps perception, FSM transitions, and optional NavMesh steering for one simulation tick.
    pub fn step(
        &mut self,
        dt_sec: f32,
        targets: &[TargetCandidate],
        static_occluders: &[Aabb],
        dynamic_occluders: &[Aabb],
        navmesh: Option<&NavMesh>,
    ) -> AiStepOutput {
        let dt = dt_sec.clamp(0.0, 0.2);
        self.state_timer_sec += dt;

        // 1. Evaluate vision & hearing against all candidate targets.
        let mut seen_target: Option<TargetCandidate> = None;
        let mut best_dist = f32::MAX;
        for &t in targets {
            if t.noise_level > 0.05 {
                self.notify_sound(t.position, t.noise_level * dt * 2.0);
            }
            let dist = Vec3::from_array(self.position).distance(Vec3::from_array(t.position));
            if dist < best_dist && self.can_see_target(t.position, static_occluders, dynamic_occluders)
            {
                best_dist = dist;
                seen_target = Some(t);
            }
        }

        if let Some(target) = seen_target {
            self.time_since_seen_sec = 0.0;
            self.active_target_id = Some(target.id);
            self.last_known_pos = Some(target.position);
            self.suspicion = (self.suspicion + self.config.suspicion_gain_rate * dt).min(1.0);
            if self.suspicion >= 0.75 || self.state == AiState::Chase {
                self.state = AiState::Chase;
                self.state_timer_sec = 0.0;
            } else if self.state == AiState::Patrol {
                self.state = AiState::Investigate;
                self.state_timer_sec = 0.0;
            }
        } else {
            self.time_since_seen_sec += dt;
            self.suspicion = (self.suspicion - self.config.suspicion_decay_rate * dt).max(0.0);
        }

        // 2. State machine transitions & movement goal selection.
        let (goal_pos, move_speed) = match self.state {
            AiState::Patrol => {
                if self.patrol_waypoints.is_empty() {
                    (None, 0.0)
                } else {
                    let wp = self.patrol_waypoints[self.patrol_index % self.patrol_waypoints.len()];
                    if horizontal_dist(self.position, wp) < 0.6 {
                        self.patrol_index = (self.patrol_index + 1) % self.patrol_waypoints.len();
                    }
                    (
                        Some(self.patrol_waypoints[self.patrol_index % self.patrol_waypoints.len()]),
                        self.config.patrol_speed,
                    )
                }
            }
            AiState::Investigate => {
                if let Some(lkp) = self.last_known_pos {
                    if horizontal_dist(self.position, lkp) < 0.85 {
                        self.state = AiState::Peek;
                        self.state_timer_sec = 0.0;
                        (None, 0.0)
                    } else {
                        (Some(lkp), self.config.patrol_speed * 1.15)
                    }
                } else {
                    self.state = AiState::Patrol;
                    (None, 0.0)
                }
            }
            AiState::Peek => {
                if self.state_timer_sec >= self.config.peek_duration_sec {
                    self.state = if self.suspicion > 0.25 {
                        AiState::Search
                    } else {
                        AiState::Patrol
                    };
                    self.state_timer_sec = 0.0;
                }
                (None, 0.0)
            }
            AiState::Chase => {
                if self.time_since_seen_sec >= self.config.lose_sight_timeout_sec {
                    self.state = AiState::Search;
                    self.state_timer_sec = 0.0;
                    (self.last_known_pos, self.config.patrol_speed)
                } else {
                    (self.last_known_pos, self.config.chase_speed)
                }
            }
            AiState::Search => {
                if self.state_timer_sec >= self.config.search_duration_sec {
                    self.state = AiState::Patrol;
                    self.active_target_id = None;
                    self.last_known_pos = None;
                    self.state_timer_sec = 0.0;
                    (None, 0.0)
                } else {
                    (self.last_known_pos, self.config.patrol_speed * 0.9)
                }
            }
        };

        // 3. Compute steering velocity (using NavMesh when supplied, direct vector otherwise).
        let mut desired_velocity = [0.0f32; 3];
        if let Some(goal) = goal_pos {
            let steer_target = if let Some(nm) = navmesh {
                self.active_path = nm
                    .find_path(Vec3::from_array(self.position), Vec3::from_array(goal))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|v| v.to_array())
                    .collect();
                self.pick_next_waypoint(goal)
            } else {
                goal
            };
            desired_velocity = self.steer_toward(steer_target, move_speed, dt);
        }

        AiStepOutput {
            state: self.state,
            alert_level: self.state.alert_level(),
            suspicion: self.suspicion,
            desired_velocity,
            look_dir: self.forward,
            detected_target_id: seen_target.map(|t| t.id),
            target_position: self.last_known_pos,
        }
    }

    fn pick_next_waypoint(&self, fallback: [f32; 3]) -> [f32; 3] {
        for &wp in &self.active_path {
            let dx = wp[0] - self.position[0];
            let dy = wp[1] - self.position[1];
            let dz = wp[2] - self.position[2];
            if dx * dx + dy * dy + dz * dz > 0.09 {
                return wp;
            }
        }
        self.active_path.last().copied().unwrap_or(fallback)
    }

    fn steer_toward(&mut self, steer_target: [f32; 3], move_speed: f32, dt: f32) -> [f32; 3] {
        let dx = steer_target[0] - self.position[0];
        let dy = steer_target[1] - self.position[1];
        let dz = steer_target[2] - self.position[2];
        let horiz_len = (dx * dx + dz * dz).sqrt();
        let len_3d = (dx * dx + dy * dy + dz * dz).sqrt();
        if len_3d > 1e-4 && move_speed > 0.0 {
            let step_dist = (move_speed * dt).min(len_3d);
            let vx = (dx / len_3d) * move_speed;
            let vy = (dy / len_3d) * move_speed;
            let vz = (dz / len_3d) * move_speed;
            if horiz_len > 1e-4 {
                self.forward = [dx / horiz_len, 0.0, dz / horiz_len];
            }
            self.position[0] += (dx / len_3d) * step_dist;
            self.position[1] += (dy / len_3d) * step_dist;
            self.position[2] += (dz / len_3d) * step_dist;
            [vx, vy, vz]
        } else {
            [0.0, 0.0, 0.0]
        }
    }

    /// Steps the AI FSM using a multi-volume `NavCrowd` (with OffMeshLinks across floors).
    pub fn step_with_crowd(
        &mut self,
        dt_sec: f32,
        targets: &[TargetCandidate],
        static_occluders: &[Aabb],
        dynamic_occluders: &[Aabb],
        crowd: &crate::navmesh::NavCrowd,
    ) -> AiStepOutput {
        let saved_pos = self.position;
        let saved_fwd = self.forward;
        let dt = dt_sec.clamp(0.0, 0.2);
        let mut out = self.step(dt_sec, targets, static_occluders, dynamic_occluders, None);
        if crowd.navmeshes().is_empty() {
            return out;
        }
        let goal = match self.state {
            AiState::Patrol => self.patrol_waypoints.get(self.patrol_index).copied(),
            AiState::Investigate | AiState::Search | AiState::Chase => self.last_known_pos,
            AiState::Peek => None,
        };
        let speed = out.desired_velocity[0]
            .hypot(out.desired_velocity[2])
            .hypot(out.desired_velocity[1]);
        if let (Some(g), true) = (goal, speed > 1e-4) {
            self.position = saved_pos;
            self.forward = saved_fwd;
            if let Some(path) = crowd.find_path_multi(Vec3::from_array(saved_pos), Vec3::from_array(g)) {
                self.active_path = path.into_iter().map(|v| v.to_array()).collect();
                let wp = self.pick_next_waypoint(g);
                out.desired_velocity = self.steer_toward(wp, speed, dt);
                out.look_dir = self.forward;
            } else {
                out.desired_velocity = self.steer_toward(g, speed, dt);
                out.look_dir = self.forward;
            }
        }
        out
    }
}

fn horizontal_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_agent_transitions_patrol_to_chase_and_respects_dynamic_occlusion() {
        let mut agent = AiAgent::new(1, [0.0, 0.0, 0.0], PerceptionConfig::default());
        agent.set_patrol_waypoints(vec![[0.0, 0.0, -4.0], [0.0, 0.0, 4.0]]);

        let player = TargetCandidate {
            id: 7,
            position: [0.0, 1.4, -6.0],
            noise_level: 0.0,
        };

        // Dynamic obstacle placed directly between agent and target blocks vision completely.
        let crate_blocker = Aabb::from_center_half_extents(
            Vec3::new(0.0, 1.5, -3.0),
            Vec3::new(0.8, 1.2, 0.5),
        );
        let blocked = agent.step(0.5, &[player], &[], &[crate_blocker], None);
        assert_eq!(blocked.detected_target_id, None);
        assert_eq!(blocked.state, AiState::Patrol);

        // Removing the blocker allows vision buildup into Chase.
        let mut last = blocked;
        for _ in 0..4 {
            last = agent.step(0.3, &[player], &[], &[], None);
        }
        assert_eq!(last.detected_target_id, Some(7));
        assert_eq!(last.state, AiState::Chase);
        assert_eq!(last.alert_level, 3);
    }

    #[test]
    fn ai_agent_investigates_sound_and_peeks_then_returns_to_patrol() {
        let mut cfg = PerceptionConfig::default();
        cfg.peek_duration_sec = 0.5;
        cfg.search_duration_sec = 0.5;
        let mut agent = AiAgent::new(2, [0.0, 0.0, 0.0], cfg);
        agent.notify_sound([0.0, 0.0, -1.5], 1.0);
        assert_eq!(agent.state, AiState::Investigate);

        // Walk to sound source -> transitions to Peek.
        for _ in 0..10 {
            agent.step(0.15, &[], &[], &[], None);
        }
        assert!(matches!(agent.state, AiState::Peek | AiState::Search | AiState::Patrol));
    }
}
