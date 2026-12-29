use crate::protocol::{
    decode_packet, encode_packet, Channel, EntityState, GameEvent, NetMessage, PeerId,
    PlayerInfo, PlayerInputState, VoicePacket, MAX_COOP_PLAYERS,
};
use crate::reliability::ReliabilityLayer;
use crate::transport::NetTransport;
use bbe_core::SeededRng;
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;

const JOIN_CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Generates a 6-character human-friendly co-op lobby join code (omitting 0/O/1/I).
pub fn generate_join_code(seed: u64) -> String {
    let mut rng = SeededRng::from_seed(seed ^ 0x517C_C1B7_2722_0A95);
    let mut code = String::with_capacity(6);
    for _ in 0..6 {
        if let Some(&ch) = rng.choose(JOIN_CODE_ALPHABET) {
            code.push(ch as char);
        }
    }
    code
}

#[derive(Clone, Debug)]
struct RemotePeer {
    addr: SocketAddr,
    info: PlayerInfo,
    reliability: ReliabilityLayer,
    last_heard_sec: f64,
    last_input: PlayerInputState,
    last_snapshot_tick: u32,
    last_sent_entities: HashMap<u32, EntityState>,
}

/// Host-authoritative 1-4 player co-op session.
pub struct CoopHost<T: NetTransport> {
    transport: T,
    join_code: String,
    hotel_seed: u64,
    max_players: u8,
    host_info: PlayerInfo,
    peers: HashMap<PeerId, RemotePeer>,
    addr_to_peer: HashMap<SocketAddr, PeerId>,
    next_peer_id: u16,
    server_tick: u32,
    timeout_sec: f64,
    voice_max_relay_distance: f32,
    entities: HashMap<u32, EntityState>,
    removed_since_last_broadcast: Vec<u32>,
    incoming_events: Vec<GameEvent>,
    incoming_voice: Vec<VoicePacket>,
}

impl<T: NetTransport> CoopHost<T> {
    pub fn new(
        transport: T,
        host_name: impl Into<String>,
        hotel_seed: u64,
        max_players: u8,
    ) -> Self {
        let clamped_max = max_players.clamp(1, MAX_COOP_PLAYERS as u8);
        Self {
            transport,
            join_code: generate_join_code(hotel_seed),
            hotel_seed,
            max_players: clamped_max,
            host_info: PlayerInfo {
                peer_id: PeerId::HOST,
                name: host_name.into(),
                alive: true,
                current_floor: 1,
            },
            peers: HashMap::new(),
            addr_to_peer: HashMap::new(),
            next_peer_id: 1,
            server_tick: 0,
            timeout_sec: 12.0,
            voice_max_relay_distance: 28.0,
            entities: HashMap::new(),
            removed_since_last_broadcast: Vec::new(),
            incoming_events: Vec::new(),
            incoming_voice: Vec::new(),
        }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.transport.local_addr()
    }

    pub fn join_code(&self) -> &str {
        &self.join_code
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn hotel_seed(&self) -> u64 {
        self.hotel_seed
    }

    pub fn server_tick(&self) -> u32 {
        self.server_tick
    }

    pub fn player_count(&self) -> usize {
        1 + self.peers.len()
    }

    pub fn players(&self) -> Vec<PlayerInfo> {
        let mut list = Vec::with_capacity(self.player_count());
        list.push(self.host_info.clone());
        let mut remotes: Vec<_> = self.peers.values().map(|p| p.info.clone()).collect();
        remotes.sort_by_key(|p| p.peer_id.0);
        list.extend(remotes);
        list
    }

    pub fn upsert_entity(&mut self, state: EntityState) {
        self.entities.insert(state.net_id, state);
    }

    pub fn remove_entity(&mut self, net_id: u32) -> bool {
        if self.entities.remove(&net_id).is_some() {
            self.removed_since_last_broadcast.push(net_id);
            true
        } else {
            false
        }
    }

    pub fn latest_input(&self, peer_id: PeerId) -> Option<PlayerInputState> {
        self.peers.get(&peer_id).map(|p| p.last_input)
    }

    pub fn drain_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.incoming_events)
    }

    pub fn drain_voice_packets(&mut self) -> Vec<VoicePacket> {
        std::mem::take(&mut self.incoming_voice)
    }

    /// Broadcasts a reliable `GameEvent` to all connected peers.
    pub fn broadcast_event(&mut self, event: GameEvent, now_sec: f64) {
        let msg = NetMessage::GameEvent(event);
        let peer_ids: Vec<PeerId> = self.peers.keys().copied().collect();
        for pid in peer_ids {
            self.send_to_peer(pid, Channel::ReliableOrdered, msg.clone(), now_sec);
        }
    }

    /// Relays a host-originated voice packet to nearby clients.
    pub fn send_host_voice(&mut self, mut packet: VoicePacket, now_sec: f64) {
        packet.speaker = PeerId::HOST;
        self.relay_voice(None, packet, now_sec);
    }

    /// Polls incoming packets, handles lobby handshakes, retransmissions, timeouts,
    /// and emits delta-compressed snapshots for the current server tick.
    pub fn step(&mut self, now_sec: f64) {
        while let Ok(Some((from, bytes))) = self.transport.recv_from() {
            let Ok((header, message)) = decode_packet(&bytes) else {
                continue;
            };
            self.handle_packet(from, header, message, now_sec);
        }

        // Retransmit unacked reliable packets and check timeouts.
        let mut timed_out = Vec::new();
        let peer_ids: Vec<PeerId> = self.peers.keys().copied().collect();
        for pid in peer_ids {
            let (addr, resends, expired) = {
                let Some(peer) = self.peers.get_mut(&pid) else {
                    continue;
                };
                let expired = now_sec - peer.last_heard_sec > self.timeout_sec;
                let resends = peer.reliability.collect_retransmissions(now_sec);
                (peer.addr, resends, expired)
            };
            if expired {
                timed_out.push(pid);
                continue;
            }
            for (hdr, msg) in resends {
                if let Ok(bytes) = encode_packet(hdr, &msg) {
                    let _ = self.transport.send_to(addr, &bytes);
                }
            }
        }

        for pid in timed_out {
            if let Some(removed) = self.peers.remove(&pid) {
                self.addr_to_peer.remove(&removed.addr);
                let left_msg = NetMessage::PeerLeft { peer_id: pid };
                let remaining: Vec<PeerId> = self.peers.keys().copied().collect();
                for other in remaining {
                    self.send_to_peer(other, Channel::ReliableOrdered, left_msg.clone(), now_sec);
                }
            }
        }

        // Advance server tick and send per-peer delta-compressed snapshots.
        self.server_tick = self.server_tick.wrapping_add(1);
        let removed_ids = std::mem::take(&mut self.removed_since_last_broadcast);
        let active_peers: Vec<PeerId> = self.peers.keys().copied().collect();
        for pid in active_peers {
            let snapshot = {
                let Some(peer) = self.peers.get_mut(&pid) else {
                    continue;
                };
                let mut deltas = Vec::new();
                for (net_id, current) in &self.entities {
                    let baseline = peer.last_sent_entities.get(net_id);
                    if let Some(delta) = current.diff_from(baseline) {
                        deltas.push(delta);
                        peer.last_sent_entities.insert(*net_id, current.clone());
                    }
                }
                for rem in &removed_ids {
                    peer.last_sent_entities.remove(rem);
                }
                if deltas.is_empty() && removed_ids.is_empty() {
                    None
                } else {
                    let baseline_tick = peer.last_snapshot_tick;
                    peer.last_snapshot_tick = self.server_tick;
                    Some(NetMessage::WorldSnapshot {
                        server_tick: self.server_tick,
                        baseline_tick,
                        last_processed_input_tick: peer.last_input.tick,
                        entities: deltas,
                        removed_net_ids: removed_ids.clone(),
                    })
                }
            };
            if let Some(msg) = snapshot {
                self.send_to_peer(pid, Channel::UnreliableSequenced, msg, now_sec);
            }
        }
    }

    fn handle_packet(
        &mut self,
        from: SocketAddr,
        header: crate::protocol::PacketHeader,
        message: NetMessage,
        now_sec: f64,
    ) {
        if let NetMessage::JoinRequest {
            join_code,
            player_name,
        } = message
        {
            self.handle_join_request(from, join_code, player_name, now_sec);
            return;
        }

        let Some(&peer_id) = self.addr_to_peer.get(&from) else {
            return;
        };
        let is_fresh = {
            let Some(peer) = self.peers.get_mut(&peer_id) else {
                return;
            };
            peer.last_heard_sec = now_sec;
            peer.reliability.on_receive(&header, now_sec)
        };
        if !is_fresh {
            return;
        }

        match message {
            NetMessage::Ping { timestamp_ms } => {
                self.send_to_peer(
                    peer_id,
                    Channel::UnreliableSequenced,
                    NetMessage::Pong { timestamp_ms },
                    now_sec,
                );
            }
            NetMessage::PlayerInput(input) => {
                if let Some(peer) = self.peers.get_mut(&peer_id) {
                    if input.tick >= peer.last_input.tick {
                        peer.last_input = input;
                    }
                }
            }
            NetMessage::GameEvent(ev) => {
                self.incoming_events.push(ev.clone());
                let others: Vec<PeerId> = self
                    .peers
                    .keys()
                    .copied()
                    .filter(|&id| id != peer_id)
                    .collect();
                for other in others {
                    self.send_to_peer(
                        other,
                        Channel::ReliableOrdered,
                        NetMessage::GameEvent(ev.clone()),
                        now_sec,
                    );
                }
            }
            NetMessage::Voice(mut pkt) => {
                pkt.speaker = peer_id;
                self.incoming_voice.push(pkt.clone());
                self.relay_voice(Some(peer_id), pkt, now_sec);
            }
            _ => {}
        }
    }

    fn handle_join_request(
        &mut self,
        from: SocketAddr,
        join_code: String,
        player_name: String,
        now_sec: f64,
    ) {
        // Idempotent accept if already connected from this address.
        if let Some(&existing_id) = self.addr_to_peer.get(&from) {
            let players = self.players();
            self.send_to_peer(
                existing_id,
                Channel::ReliableOrdered,
                NetMessage::JoinAccepted {
                    peer_id: existing_id,
                    hotel_seed: self.hotel_seed,
                    max_players: self.max_players,
                    players,
                },
                now_sec,
            );
            return;
        }

        if join_code.trim().to_uppercase() != self.join_code {
            let mut tmp_rel = ReliabilityLayer::new();
            let hdr = tmp_rel.next_header(Channel::ReliableOrdered, now_sec);
            if let Ok(bytes) = encode_packet(
                hdr,
                &NetMessage::JoinRejected {
                    reason: "Invalid lobby join code".to_string(),
                },
            ) {
                let _ = self.transport.send_to(from, &bytes);
            }
            return;
        }

        if self.player_count() >= self.max_players as usize {
            let mut tmp_rel = ReliabilityLayer::new();
            let hdr = tmp_rel.next_header(Channel::ReliableOrdered, now_sec);
            if let Ok(bytes) = encode_packet(
                hdr,
                &NetMessage::JoinRejected {
                    reason: "Lobby is full (max 4 players)".to_string(),
                },
            ) {
                let _ = self.transport.send_to(from, &bytes);
            }
            return;
        }

        let peer_id = PeerId(self.next_peer_id);
        self.next_peer_id += 1;
        let info = PlayerInfo {
            peer_id,
            name: if player_name.trim().is_empty() {
                format!("Player {}", peer_id.0 + 1)
            } else {
                player_name.trim().to_string()
            },
            alive: true,
            current_floor: 1,
        };

        self.peers.insert(
            peer_id,
            RemotePeer {
                addr: from,
                info: info.clone(),
                reliability: ReliabilityLayer::new(),
                last_heard_sec: now_sec,
                last_input: PlayerInputState::default(),
                last_snapshot_tick: 0,
                last_sent_entities: HashMap::new(),
            },
        );
        self.addr_to_peer.insert(from, peer_id);

        let players = self.players();
        self.send_to_peer(
            peer_id,
            Channel::ReliableOrdered,
            NetMessage::JoinAccepted {
                peer_id,
                hotel_seed: self.hotel_seed,
                max_players: self.max_players,
                players,
            },
            now_sec,
        );

        let others: Vec<PeerId> = self
            .peers
            .keys()
            .copied()
            .filter(|&id| id != peer_id)
            .collect();
        for other in others {
            self.send_to_peer(
                other,
                Channel::ReliableOrdered,
                NetMessage::PeerJoined(info.clone()),
                now_sec,
            );
        }
    }

    fn relay_voice(&mut self, exclude: Option<PeerId>, packet: VoicePacket, now_sec: f64) {
        let max_dist_sq = packet
            .max_distance
            .min(self.voice_max_relay_distance)
            .max(1.0)
            .powi(2);

        let recipients: Vec<PeerId> = self
            .peers
            .keys()
            .copied()
            .filter(|&pid| Some(pid) != exclude)
            .filter(|&pid| {
                // If we have a replicated player entity with net_id == pid.0, cull out-of-range speakers.
                if let Some(ent) = self.entities.get(&(pid.0 as u32)) {
                    let dx = ent.position[0] - packet.world_pos[0];
                    let dy = ent.position[1] - packet.world_pos[1];
                    let dz = ent.position[2] - packet.world_pos[2];
                    (dx * dx + dy * dy + dz * dz) <= max_dist_sq
                } else {
                    true
                }
            })
            .collect();

        for pid in recipients {
            self.send_to_peer(pid, Channel::Voice, NetMessage::Voice(packet.clone()), now_sec);
        }
    }

    fn send_to_peer(
        &mut self,
        peer_id: PeerId,
        channel: Channel,
        message: NetMessage,
        now_sec: f64,
    ) {
        let Some(peer) = self.peers.get_mut(&peer_id) else {
            return;
        };
        let hdr = peer.reliability.next_header(channel, now_sec);
        if channel == Channel::ReliableOrdered {
            peer.reliability
                .track_reliable(hdr.seq, message.clone(), now_sec);
        }
        if let Ok(bytes) = encode_packet(hdr, &message) {
            let _ = self.transport.send_to(peer.addr, &bytes);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientStatus {
    Connecting,
    Connected {
        peer_id: PeerId,
        hotel_seed: u64,
    },
    Rejected(String),
}

#[derive(Clone, Debug)]
struct TimedSnapshot {
    received_at_sec: f64,
    entities: HashMap<u32, EntityState>,
}

/// Smoothly interpolates remote entities between the two latest server snapshots.
#[derive(Default)]
pub struct SnapshotInterpolator {
    history: VecDeque<TimedSnapshot>,
    interpolation_delay_sec: f64,
}

impl SnapshotInterpolator {
    pub fn new(interpolation_delay_sec: f64) -> Self {
        Self {
            history: VecDeque::new(),
            interpolation_delay_sec: interpolation_delay_sec.clamp(0.02, 0.25),
        }
    }

    pub fn push_snapshot(&mut self, received_at_sec: f64, entities: HashMap<u32, EntityState>) {
        self.history.push_back(TimedSnapshot {
            received_at_sec,
            entities,
        });
        while self.history.len() > 16 {
            self.history.pop_front();
        }
    }

    pub fn sample(&self, now_sec: f64, net_id: u32) -> Option<EntityState> {
        let render_time = now_sec - self.interpolation_delay_sec;
        if self.history.is_empty() {
            return None;
        }
        if self.history.len() == 1 {
            return self.history[0].entities.get(&net_id).cloned();
        }

        let mut prev = &self.history[0];
        let mut next = self.history.back().unwrap();
        for pair in self.history.iter().collect::<Vec<_>>().windows(2) {
            if pair[0].received_at_sec <= render_time && render_time <= pair[1].received_at_sec {
                prev = pair[0];
                next = pair[1];
                break;
            }
        }

        let Some(a) = prev.entities.get(&net_id) else {
            return next.entities.get(&net_id).cloned();
        };
        let Some(b) = next.entities.get(&net_id) else {
            return Some(a.clone());
        };

        let span = (next.received_at_sec - prev.received_at_sec).max(1e-5);
        let alpha = ((render_time - prev.received_at_sec) / span).clamp(0.0, 1.0) as f32;

        let mut blended = b.clone();
        for i in 0..3 {
            blended.position[i] = a.position[i] + (b.position[i] - a.position[i]) * alpha;
            blended.velocity[i] = a.velocity[i] + (b.velocity[i] - a.velocity[i]) * alpha;
        }
        Some(blended)
    }
}


/// Buffers unacknowledged local `PlayerInputState`s and reconciles predicted position
/// against authoritative server snapshots (`last_processed_input_tick`).
#[derive(Clone, Debug)]
pub struct ClientPredictor {
    predicted_pos: [f32; 3],
    move_speed: f32,
    pending_inputs: VecDeque<(PlayerInputState, f32)>,
    last_reconciled_tick: u32,
}

impl Default for ClientPredictor {
    fn default() -> Self {
        Self::new([0.0, 0.0, 0.0], 4.5)
    }
}

impl ClientPredictor {
    pub fn new(initial_pos: [f32; 3], move_speed: f32) -> Self {
        Self {
            predicted_pos: initial_pos,
            move_speed: move_speed.max(0.5),
            pending_inputs: VecDeque::new(),
            last_reconciled_tick: 0,
        }
    }

    pub fn predicted_position(&self) -> [f32; 3] {
        self.predicted_pos
    }

    pub fn pending_input_count(&self) -> usize {
        self.pending_inputs.len()
    }

    pub fn apply_input(&mut self, input: PlayerInputState, dt_sec: f32) -> [f32; 3] {
        let dt = dt_sec.clamp(0.0, 0.1);
        self.predicted_pos = Self::integrate_step(self.predicted_pos, input, self.move_speed, dt);
        self.pending_inputs.push_back((input, dt));
        while self.pending_inputs.len() > 128 {
            self.pending_inputs.pop_front();
        }
        self.predicted_pos
    }

    /// Reconciles local predicted state against an authoritative server position at `acked_tick`,
    /// dropping acknowledged inputs and replaying any newer unacknowledged inputs.
    pub fn reconcile(&mut self, authoritative_pos: [f32; 3], acked_tick: u32) -> [f32; 3] {
        if acked_tick >= self.last_reconciled_tick {
            self.last_reconciled_tick = acked_tick;
            while let Some((front, _)) = self.pending_inputs.front() {
                if front.tick <= acked_tick {
                    self.pending_inputs.pop_front();
                } else {
                    break;
                }
            }
            let mut pos = authoritative_pos;
            for &(inp, dt) in &self.pending_inputs {
                pos = Self::integrate_step(pos, inp, self.move_speed, dt);
            }
            self.predicted_pos = pos;
        }
        self.predicted_pos
    }

    fn integrate_step(pos: [f32; 3], input: PlayerInputState, base_speed: f32, dt: f32) -> [f32; 3] {
        let speed_mult = if (input.buttons & PlayerInputState::BTN_SPRINT) != 0 {
            1.45
        } else if (input.buttons & PlayerInputState::BTN_CROUCH) != 0 {
            0.55
        } else {
            1.0
        };
        let speed = base_speed * speed_mult;
        let len_sq = input.move_x * input.move_x + input.move_z * input.move_z;
        let (mx, mz) = if len_sq > 1.0 {
            let inv = len_sq.sqrt().recip();
            (input.move_x * inv, input.move_z * inv)
        } else {
            (input.move_x, input.move_z)
        };
        [pos[0] + mx * speed * dt, pos[1], pos[2] + mz * speed * dt]
    }
}

/// Co-op client connecting to a `CoopHost` over UDP or loopback.
pub struct CoopClient<T: NetTransport> {
    transport: T,
    host_addr: SocketAddr,
    status: ClientStatus,
    reliability: ReliabilityLayer,
    players: Vec<PlayerInfo>,
    entities: HashMap<u32, EntityState>,
    last_server_tick: u32,
    interpolator: SnapshotInterpolator,
    predictor: ClientPredictor,
    incoming_events: Vec<GameEvent>,
    incoming_voice: Vec<VoicePacket>,
}

impl<T: NetTransport> CoopClient<T> {
    pub fn connect(
        transport: T,
        host_addr: SocketAddr,
        join_code: impl Into<String>,
        player_name: impl Into<String>,
        now_sec: f64,
    ) -> Self {
        let mut client = Self {
            transport,
            host_addr,
            status: ClientStatus::Connecting,
            reliability: ReliabilityLayer::new(),
            players: Vec::new(),
            entities: HashMap::new(),
            last_server_tick: 0,
            interpolator: SnapshotInterpolator::new(0.08),
            predictor: ClientPredictor::default(),
            incoming_events: Vec::new(),
            incoming_voice: Vec::new(),
        };
        client.send(
            Channel::ReliableOrdered,
            NetMessage::JoinRequest {
                join_code: join_code.into(),
                player_name: player_name.into(),
            },
            now_sec,
        );
        client
    }

    pub fn status(&self) -> &ClientStatus {
        &self.status
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn players(&self) -> &[PlayerInfo] {
        &self.players
    }

    pub fn entities(&self) -> &HashMap<u32, EntityState> {
        &self.entities
    }

    pub fn interpolated_entity(&self, now_sec: f64, net_id: u32) -> Option<EntityState> {
        self.interpolator.sample(now_sec, net_id)
    }

    pub fn rtt_ms(&self) -> f32 {
        self.reliability.rtt_ms()
    }

    pub fn send_input(&mut self, input: PlayerInputState, now_sec: f64) {
        self.send(
            Channel::UnreliableSequenced,
            NetMessage::PlayerInput(input),
            now_sec,
        );
    }

    /// Predicts local player movement immediately and sends the input to the host.
    pub fn predict_and_send_input(
        &mut self,
        input: PlayerInputState,
        dt_sec: f32,
        now_sec: f64,
    ) -> [f32; 3] {
        let pos = self.predictor.apply_input(input, dt_sec);
        self.send_input(input, now_sec);
        pos
    }

    pub fn predicted_position(&self) -> [f32; 3] {
        self.predictor.predicted_position()
    }

    pub fn pending_predicted_inputs(&self) -> usize {
        self.predictor.pending_input_count()
    }

    pub fn send_event(&mut self, event: GameEvent, now_sec: f64) {
        self.send(
            Channel::ReliableOrdered,
            NetMessage::GameEvent(event),
            now_sec,
        );
    }

    pub fn send_voice(&mut self, packet: VoicePacket, now_sec: f64) {
        self.send(Channel::Voice, NetMessage::Voice(packet), now_sec);
    }

    pub fn drain_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.incoming_events)
    }

    pub fn drain_voice_packets(&mut self) -> Vec<VoicePacket> {
        std::mem::take(&mut self.incoming_voice)
    }

    pub fn step(&mut self, now_sec: f64) {
        while let Ok(Some((from, bytes))) = self.transport.recv_from() {
            if from != self.host_addr {
                continue;
            }
            let Ok((header, message)) = decode_packet(&bytes) else {
                continue;
            };
            if !self.reliability.on_receive(&header, now_sec) {
                continue;
            }
            match message {
                NetMessage::JoinAccepted {
                    peer_id,
                    hotel_seed,
                    players,
                    ..
                } => {
                    self.status = ClientStatus::Connected {
                        peer_id,
                        hotel_seed,
                    };
                    self.players = players;
                }
                NetMessage::JoinRejected { reason } => {
                    self.status = ClientStatus::Rejected(reason);
                }
                NetMessage::PeerJoined(info) => {
                    if !self.players.iter().any(|p| p.peer_id == info.peer_id) {
                        self.players.push(info);
                    }
                }
                NetMessage::PeerLeft { peer_id } => {
                    self.players.retain(|p| p.peer_id != peer_id);
                }
                NetMessage::WorldSnapshot {
                    server_tick,
                    last_processed_input_tick,
                    entities,
                    removed_net_ids,
                    ..
                } => {
                    if server_tick >= self.last_server_tick {
                        self.last_server_tick = server_tick;
                        for delta in &entities {
                            self.entities
                                .entry(delta.net_id)
                                .and_modify(|e| e.apply_delta(delta))
                                .or_insert_with(|| {
                                    let mut fresh = EntityState {
                                        net_id: delta.net_id,
                                        kind: delta.kind,
                                        position: [0.0; 3],
                                        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                                        velocity: [0.0; 3],
                                        flags: 0,
                                        held_by: None,
                                    };
                                    fresh.apply_delta(delta);
                                    fresh
                                });
                        }
                        for rem in removed_net_ids {
                            self.entities.remove(&rem);
                        }
                        self.interpolator
                            .push_snapshot(now_sec, self.entities.clone());
                        if let ClientStatus::Connected { peer_id, .. } = self.status {
                            if let Some(self_ent) = self.entities.get(&(peer_id.0 as u32)) {
                                self.predictor
                                    .reconcile(self_ent.position, last_processed_input_tick);
                            }
                        }
                    }
                }
                NetMessage::GameEvent(ev) => {
                    self.incoming_events.push(ev);
                }
                NetMessage::Voice(pkt) => {
                    self.incoming_voice.push(pkt);
                }
                _ => {}
            }
        }

        let resends = self.reliability.collect_retransmissions(now_sec);
        for (hdr, msg) in resends {
            if let Ok(bytes) = encode_packet(hdr, &msg) {
                let _ = self.transport.send_to(self.host_addr, &bytes);
            }
        }
    }

    fn send(&mut self, channel: Channel, message: NetMessage, now_sec: f64) {
        let hdr = self.reliability.next_header(channel, now_sec);
        if channel == Channel::ReliableOrdered {
            self.reliability
                .track_reliable(hdr.seq, message.clone(), now_sec);
        }
        if let Ok(bytes) = encode_packet(hdr, &message) {
            let _ = self.transport.send_to(self.host_addr, &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ReplicatedKind;
    use crate::transport::LoopbackHub;
    use crate::voice::ProximityVoiceBridge;

    #[test]
    fn four_player_lobby_syncs_seed_delta_snapshots_events_and_voice() {
        let hub = LoopbackHub::new(2026);
        let mut host = CoopHost::new(hub.create_endpoint(7000), "Host", 987_654, 4);
        let host_addr = host.local_addr();
        let code = host.join_code().to_string();

        let mut c1 = CoopClient::connect(hub.create_endpoint(7001), host_addr, &code, "P2", 0.0);
        let mut c2 = CoopClient::connect(hub.create_endpoint(7002), host_addr, &code, "P3", 0.0);
        let mut c3 = CoopClient::connect(hub.create_endpoint(7003), host_addr, &code, "P4", 0.0);
        // 5th player must be rejected because max_players == 4.
        let mut c4 = CoopClient::connect(hub.create_endpoint(7004), host_addr, &code, "P5", 0.0);

        for _ in 0..4 {
            let t = hub.advance_time(0.05);
            host.step(t);
            c1.step(t);
            c2.step(t);
            c3.step(t);
            c4.step(t);
        }

        assert_eq!(host.player_count(), 4);
        assert!(matches!(
            c1.status(),
            ClientStatus::Connected {
                hotel_seed: 987_654,
                ..
            }
        ));
        assert!(matches!(c2.status(), ClientStatus::Connected { .. }));
        assert!(matches!(c3.status(), ClientStatus::Connected { .. }));
        assert!(matches!(c4.status(), ClientStatus::Rejected(_)));

        // Replicate a stackable prop and verify delta sync + interpolation.
        let t1 = hub.advance_time(0.05);
        host.upsert_entity(EntityState {
            net_id: 500,
            kind: ReplicatedKind::StackableProp,
            position: [2.0, 1.0, -3.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            flags: 1,
            held_by: None,
        });
        host.broadcast_event(
            GameEvent::CameraEvidenceVerified {
                evidence_id: 9,
                by_peer: PeerId::HOST,
                label: "Bathroom Loft Scratch Marks".to_string(),
                score: 250,
            },
            t1,
        );
        host.step(t1);
        c1.step(t1);

        let prop = c1.entities().get(&500).expect("prop synced");
        assert_eq!(prop.position, [2.0, 1.0, -3.0]);
        assert_eq!(c1.drain_events().len(), 1);

        // Voice packet sent from c1 should reach host and nearby c2.
        let t2 = hub.advance_time(0.05);
        let voice = ProximityVoiceBridge::build_voice_packet(
            PeerId(1),
            1,
            16_000,
            &[1200, -1200, 1500, -1500],
            [0.0, 1.6, 0.0],
            15.0,
            0.0,
        );
        c1.send_voice(voice, t2);
        host.step(t2);
        c2.step(t2);
        assert_eq!(host.drain_voice_packets().len(), 1);
        assert_eq!(c2.drain_voice_packets().len(), 1);
    }

    #[test]
    fn reliable_events_survive_simulated_packet_loss() {
        let hub = LoopbackHub::new(42);
        hub.set_conditions(0.02, 0.25);

        let mut host = CoopHost::new(hub.create_endpoint(7100), "Host", 111, 2);
        let code = host.join_code().to_string();
        let mut client =
            CoopClient::connect(hub.create_endpoint(7101), host.local_addr(), &code, "Guest", 0.0);

        for _ in 0..40 {
            let t = hub.advance_time(0.05);
            host.step(t);
            client.step(t);
        }

        assert!(matches!(client.status(), ClientStatus::Connected { .. }));
    }

    #[test]
    fn client_side_prediction_reconciles_against_authoritative_snapshot() {
        let mut pred = ClientPredictor::new([0.0, 0.0, 0.0], 4.0);
        for tick in 1..=4 {
            let inp = PlayerInputState {
                tick,
                move_x: 1.0,
                move_z: 0.0,
                yaw: 0.0,
                pitch: 0.0,
                buttons: 0,
            };
            pred.apply_input(inp, 0.05);
        }
        assert_eq!(pred.pending_input_count(), 4);
        assert!((pred.predicted_position()[0] - 0.8).abs() < 1e-4);

        // Server acknowledges tick 2 at x = 0.35 (slightly corrected by wall friction).
        // Ticks 3 & 4 (0.4m) must replay on top of 0.35 -> 0.75.
        let reconciled = pred.reconcile([0.35, 0.0, 0.0], 2);
        assert_eq!(pred.pending_input_count(), 2);
        assert!((reconciled[0] - 0.75).abs() < 1e-4);
    }
}
