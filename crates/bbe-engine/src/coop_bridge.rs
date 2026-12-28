use crate::hotel_gen::{
    check_peek_line_of_sight, verify_camera_evidence, GeneratedHotel, HotelGenConfig,
    HotelPhysicsHandles,
};
use bbe_audio::{AudioEngine, AudioListener};
use bbe_core::spatial::Aabb;
use bbe_core::{Quat, Vec3};
use bbe_net::{
    ClientStatus, CoopClient, CoopHost, EntityState, GameEvent, NetTransport, PeerId,
    ProximityVoiceBridge, ReplicatedKind, VoicePacket,
};
use bbe_physics::{BodyHandle, PhysicsWorld};
use std::collections::HashMap;
use std::net::SocketAddr;

/// Host-side co-op horror hotel runtime uniting deterministic hotel generation, two-way Rapier
/// physics synchronization, 1-4 player replication, prop sightline blocking, camera evidence
/// scoring, and proximity voice routing.
pub struct CoopHotelHost<T: NetTransport> {
    pub hotel: GeneratedHotel,
    pub host: CoopHost<T>,
    pub physics: PhysicsWorld,
    pub physics_handles: HotelPhysicsHandles,
    pub prop_body_map: HashMap<u32, BodyHandle>,
    pub audio: AudioEngine,
    pub voice_bridge: ProximityVoiceBridge,
    pub prop_positions: HashMap<u32, [f32; 3]>,
    pub total_loot_value: u32,
    pub total_evidence_score: u32,
}

impl<T: NetTransport> CoopHotelHost<T> {
    pub fn new(
        transport: T,
        host_name: impl Into<String>,
        config: HotelGenConfig,
        max_players: u8,
    ) -> Self {
        let seed = config.seed;
        let hotel = GeneratedHotel::generate(config);
        let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        let physics_handles = hotel.populate_physics_world(&mut physics);
        let prop_body_map: HashMap<u32, BodyHandle> =
            physics_handles.prop_bodies.iter().copied().collect();
        let mut host = CoopHost::new(transport, host_name, seed, max_players);

        let mut prop_positions = HashMap::new();
        for floor in &hotel.floors {
            for prop in &floor.props {
                prop_positions.insert(prop.prop_id, prop.position);
                host.upsert_entity(EntityState {
                    net_id: prop.prop_id,
                    kind: ReplicatedKind::StackableProp,
                    position: prop.position,
                    rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    flags: u16::from(prop.blocks_sightline),
                    held_by: None,
                });
            }
        }

        let mut audio = AudioEngine::new(48_000, 128);
        let _ = audio.set_listener(AudioListener::default());

        Self {
            hotel,
            host,
            physics,
            physics_handles,
            prop_body_map,
            audio,
            voice_bridge: ProximityVoiceBridge::new(),
            prop_positions,
            total_loot_value: 0,
            total_evidence_score: 0,
        }
    }

    pub fn join_code(&self) -> &str {
        self.host.join_code()
    }

    /// Moves/stacks a prop in both Rapier physics and network replication, zeroing residual
    /// velocity so stacked props settle cleanly.
    pub fn place_prop(
        &mut self,
        prop_id: u32,
        new_pos: [f32; 3],
        by_peer: PeerId,
        now_sec: f64,
    ) -> bool {
        if !self.prop_positions.contains_key(&prop_id) {
            return false;
        }
        if let Some(&body) = self.prop_body_map.get(&prop_id) {
            self.physics
                .set_body_position(body, Vec3::from_array(new_pos), Quat::IDENTITY);
            self.physics.set_linear_velocity(body, Vec3::ZERO);
            self.physics.set_angular_velocity(body, Vec3::ZERO);
        }
        self.prop_positions.insert(prop_id, new_pos);
        self.host.upsert_entity(EntityState {
            net_id: prop_id,
            kind: ReplicatedKind::StackableProp,
            position: new_pos,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            flags: 1,
            held_by: None,
        });
        self.host.broadcast_event(
            GameEvent::PropPlaced {
                prop_net_id: prop_id,
                position: new_pos,
                by_peer,
            },
            now_sec,
        );
        true
    }

    /// Evaluates whether a peeking entity on `floor_index` can see a player hiding at `target_pos`,
    /// taking into account both static walls and all currently placed stackable props.
    pub fn can_entity_see_target(
        &self,
        floor_index: u32,
        eye_pos: [f32; 3],
        target_pos: [f32; 3],
    ) -> bool {
        let walls = self.hotel.floor_wall_occluders(floor_index);
        let Some(floor) = self.hotel.floors.get(floor_index as usize) else {
            return false;
        };
        let prop_aabbs: Vec<Aabb> = floor
            .props
            .iter()
            .filter(|p| p.blocks_sightline)
            .map(|p| {
                let pos = self
                    .prop_positions
                    .get(&p.prop_id)
                    .copied()
                    .unwrap_or(p.position);
                Aabb::from_center_half_extents(
                    Vec3::from_array(pos),
                    Vec3::from_array(p.half_extents),
                )
            })
            .collect();
        check_peek_line_of_sight(eye_pos, target_pos, &walls, &prop_aabbs)
    }

    /// Attempts Phasmophobia-style camera photo verification against unverified evidence on `floor_index`.
    pub fn snap_camera_photo(
        &mut self,
        floor_index: u32,
        by_peer: PeerId,
        cam_pos: [f32; 3],
        cam_forward: [f32; 3],
        fov_deg: f32,
        now_sec: f64,
    ) -> Option<(u32, u32)> {
        let walls = self.hotel.floor_wall_occluders(floor_index);
        let floor = self.hotel.floors.get_mut(floor_index as usize)?;
        for ev in &mut floor.evidence {
            if ev.verified {
                continue;
            }
            if verify_camera_evidence(cam_pos, cam_forward, fov_deg, ev.verify_radius, ev, &walls) {
                ev.verified = true;
                let score = ev.kind.score();
                self.total_evidence_score += score;
                self.host.broadcast_event(
                    GameEvent::CameraEvidenceVerified {
                        evidence_id: ev.evidence_id,
                        by_peer,
                        label: ev.kind.label().to_string(),
                        score,
                    },
                    now_sec,
                );
                return Some((ev.evidence_id, score));
            }
        }
        None
    }

    /// Steps physics, syncs dynamic prop transforms back to network replication, polls events,
    /// and routes incoming proximity voice into the host's built-in `AudioEngine`.
    pub fn step(&mut self, dt_sec: f32, now_sec: f64) {
        let packets = self.step_simulation_and_net(dt_sec, now_sec);
        for pkt in packets {
            let _ = self.voice_bridge.ingest_voice_packet(&mut self.audio, &pkt);
        }
    }

    /// Steps simulation and networking, routing incoming proximity voice directly into an external
    /// `AudioEngine` (such as Android's `GLOBAL_AUDIO` output mixer).
    pub fn step_with_audio(
        &mut self,
        dt_sec: f32,
        now_sec: f64,
        external_audio: &mut AudioEngine,
    ) {
        let packets = self.step_simulation_and_net(dt_sec, now_sec);
        for pkt in packets {
            let _ = self.voice_bridge.ingest_voice_packet(external_audio, &pkt);
        }
    }

    fn step_simulation_and_net(&mut self, dt_sec: f32, now_sec: f64) -> Vec<VoicePacket> {
        self.physics.step(dt_sec);

        // Two-way physics -> network sync: read back dynamic Rapier prop transforms so falling
        // or pushed props replicate cleanly to all 1-4 clients.
        for (&prop_id, &body) in &self.prop_body_map {
            if let Some(tf) = self.physics.body_transform(body) {
                let pos = tf.position.to_array();
                self.prop_positions.insert(prop_id, pos);
                self.host.upsert_entity(EntityState {
                    net_id: prop_id,
                    kind: ReplicatedKind::StackableProp,
                    position: pos,
                    rotation_xyzw: tf.rotation.to_array(),
                    velocity: tf.linear_velocity.to_array(),
                    flags: 1,
                    held_by: None,
                });
            }
        }

        self.host.step(now_sec);

        for ev in self.host.drain_events() {
            match ev {
                GameEvent::LootCollected { value, .. } => {
                    self.total_loot_value += value;
                }
                GameEvent::PropPlaced {
                    prop_net_id,
                    position,
                    ..
                } => {
                    if let Some(&body) = self.prop_body_map.get(&prop_net_id) {
                        self.physics
                            .set_body_position(body, Vec3::from_array(position), Quat::IDENTITY);
                        self.physics.set_linear_velocity(body, Vec3::ZERO);
                        self.physics.set_angular_velocity(body, Vec3::ZERO);
                    }
                    self.prop_positions.insert(prop_net_id, position);
                }
                _ => {}
            }
        }

        self.host.drain_voice_packets()
    }
}

/// Client-side co-op horror hotel runtime that locally generates the identical hotel once `hotel_seed`
/// arrives from `JoinAccepted`, then syncs snapshots and spatial proximity voice.
pub struct CoopHotelClient<T: NetTransport> {
    pub client: CoopClient<T>,
    pub hotel: Option<GeneratedHotel>,
    pub template_config: HotelGenConfig,
    pub audio: AudioEngine,
    pub voice_bridge: ProximityVoiceBridge,
    pub verified_evidence_ids: Vec<u32>,
}

impl<T: NetTransport> CoopHotelClient<T> {
    pub fn connect(
        transport: T,
        host_addr: SocketAddr,
        join_code: impl Into<String>,
        player_name: impl Into<String>,
        template_config: HotelGenConfig,
        now_sec: f64,
    ) -> Self {
        let mut audio = AudioEngine::new(48_000, 128);
        let _ = audio.set_listener(AudioListener::default());
        Self {
            client: CoopClient::connect(transport, host_addr, join_code, player_name, now_sec),
            hotel: None,
            template_config,
            audio,
            voice_bridge: ProximityVoiceBridge::new(),
            verified_evidence_ids: Vec::new(),
        }
    }

    pub fn send_voice(&mut self, packet: VoicePacket, now_sec: f64) {
        self.client.send_voice(packet, now_sec);
    }

    pub fn step(&mut self, now_sec: f64) {
        let packets = self.step_net(now_sec);
        for pkt in packets {
            let _ = self.voice_bridge.ingest_voice_packet(&mut self.audio, &pkt);
        }
    }

    /// Steps client networking and routes incoming proximity voice directly into an external
    /// `AudioEngine` (such as Android's `GLOBAL_AUDIO` output mixer).
    pub fn step_with_audio(&mut self, now_sec: f64, external_audio: &mut AudioEngine) {
        let packets = self.step_net(now_sec);
        for pkt in packets {
            let _ = self.voice_bridge.ingest_voice_packet(external_audio, &pkt);
        }
    }

    fn step_net(&mut self, now_sec: f64) -> Vec<VoicePacket> {
        self.client.step(now_sec);
        if self.hotel.is_none() {
            if let ClientStatus::Connected { hotel_seed, .. } = self.client.status() {
                let mut cfg = self.template_config.clone();
                cfg.seed = *hotel_seed;
                self.hotel = Some(GeneratedHotel::generate(cfg));
            }
        }
        for ev in self.client.drain_events() {
            if let GameEvent::CameraEvidenceVerified { evidence_id, .. } = ev {
                if !self.verified_evidence_ids.contains(&evidence_id) {
                    self.verified_evidence_ids.push(evidence_id);
                }
            }
        }
        self.client.drain_voice_packets()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_net::LoopbackHub;

    #[test]
    fn host_and_client_sync_identical_hotel_prop_blocking_evidence_and_voice() {
        let hub = LoopbackHub::new(888);
        let cfg = HotelGenConfig {
            seed: 55_555,
            floor_count: 2,
            rooms_per_floor: 2,
            ..Default::default()
        };
        let mut host_rt = CoopHotelHost::new(hub.create_endpoint(8000), "Host", cfg.clone(), 4);
        let code = host_rt.join_code().to_string();
        let mut client_rt = CoopHotelClient::connect(
            hub.create_endpoint(8001),
            host_rt.host.local_addr(),
            &code,
            "Teammate",
            cfg,
            0.0,
        );

        for _ in 0..4 {
            let t = hub.advance_time(0.05);
            host_rt.step(1.0 / 60.0, t);
            client_rt.step(t);
        }

        // Client deterministically generated the exact same hotel from the replicated seed.
        assert_eq!(client_rt.hotel.as_ref(), Some(&host_rt.hotel));

        // Stack a prop directly in the peeking entity's sightline and verify both Rapier body
        // and sightline occlusion update.
        let anchor = host_rt.hotel.floors[0].peek_anchors[0].clone();
        let room = host_rt.hotel.floors[0]
            .rooms
            .iter()
            .find(|r| r.loft.loft_id == anchor.target_loft_id)
            .unwrap()
            .clone();
        let prop_id = host_rt.hotel.floors[0].props[0].prop_id;
        let mid = ((Vec3::from_array(anchor.eye_pos) + Vec3::from_array(room.loft.peek_aperture_pos))
            * 0.5)
            .to_array();

        let t = hub.advance_time(0.05);
        assert!(host_rt.place_prop(prop_id, mid, PeerId::HOST, t));
        let body_handle = host_rt.prop_body_map[&prop_id];
        let body_tf = host_rt.physics.body_transform(body_handle).unwrap();
        assert!((body_tf.position - Vec3::from_array(mid)).length() < 1e-4);
        assert!(!host_rt.can_entity_see_target(0, anchor.eye_pos, room.loft.peek_aperture_pos));

        // Snap a camera photo of floor 0 evidence and verify client receives the event.
        let ev_pos = host_rt.hotel.floors[0].evidence[0].position;
        let cam_pos = [ev_pos[0], ev_pos[1], ev_pos[2] + 1.2];
        let hit = host_rt.snap_camera_photo(0, PeerId::HOST, cam_pos, [0.0, 0.0, -1.0], 65.0, t);
        assert!(hit.is_some());

        // Send proximity voice from client to host and verify audio bridge plays it.
        let voice = ProximityVoiceBridge::build_voice_packet(
            PeerId(1),
            1,
            48_000,
            &[4000; 240],
            [2.0, 1.6, 0.0],
            16.0,
            0.1,
        );
        client_rt.send_voice(voice, t);

        for _ in 0..3 {
            let step_t = hub.advance_time(0.05);
            host_rt.step(1.0 / 60.0, step_t);
            client_rt.step(step_t);
        }

        assert_eq!(client_rt.verified_evidence_ids.len(), 1);
        assert_eq!(host_rt.voice_bridge.packets_played(), 1);
        // Prop falls slightly under gravity during the 3 physics steps and replicates its live Y!
        let synced_pos = client_rt.client.entities().get(&prop_id).unwrap().position;
        assert!(
            synced_pos[1] < mid[1],
            "two-way physics sync must replicate gravity fall from {} down to {}",
            mid[1],
            synced_pos[1]
        );
    }
}
