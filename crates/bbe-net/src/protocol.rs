use serde::{Deserialize, Serialize};
use std::fmt;

pub const PROTOCOL_MAGIC: [u8; 4] = *b"BBEN";
pub const PROTOCOL_VERSION: u8 = 1;
pub const HEADER_SIZE: usize = 16;
pub const MAX_PACKET_BYTES: usize = 1400;
pub const MAX_COOP_PLAYERS: usize = 4;

pub const DELTA_POS: u8 = 1 << 0;
pub const DELTA_ROT: u8 = 1 << 1;
pub const DELTA_VEL: u8 = 1 << 2;
pub const DELTA_FLAGS: u8 = 1 << 3;
pub const DELTA_HELD_BY: u8 = 1 << 4;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Serialize, Deserialize)]
pub struct PeerId(pub u16);

impl PeerId {
    pub const HOST: Self = Self(0);
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
#[repr(u8)]
pub enum Channel {
    ReliableOrdered = 0,
    UnreliableSequenced = 1,
    Voice = 2,
}

impl Channel {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::ReliableOrdered),
            1 => Some(Self::UnreliableSequenced),
            2 => Some(Self::Voice),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct PacketHeader {
    pub version: u8,
    pub channel: Channel,
    pub seq: u16,
    pub ack: u16,
    pub ack_bits: u32,
    pub payload_len: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProtocolError {
    PacketTooShort,
    InvalidMagic,
    UnsupportedVersion(u8),
    InvalidChannel(u8),
    PayloadTruncated,
    PacketTooLarge(usize),
    Serialization(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PacketTooShort => write!(f, "packet shorter than header"),
            Self::InvalidMagic => write!(f, "invalid BBEN packet magic"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported protocol version {v}"),
            Self::InvalidChannel(c) => write!(f, "invalid channel id {c}"),
            Self::PayloadTruncated => write!(f, "packet payload shorter than header length"),
            Self::PacketTooLarge(len) => write!(f, "packet size {len} exceeds MTU {MAX_PACKET_BYTES}"),
            Self::Serialization(msg) => write!(f, "serialization error: {msg}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub peer_id: PeerId,
    pub name: String,
    pub alive: bool,
    pub current_floor: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct PlayerInputState {
    pub tick: u32,
    pub move_x: f32,
    pub move_z: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Bitmask: 0=sprint, 1=crouch, 2=jump, 3=interact, 4=grab_prop, 5=camera_snap, 6=flashlight
    pub buttons: u16,
}

impl PlayerInputState {
    pub const BTN_SPRINT: u16 = 1 << 0;
    pub const BTN_CROUCH: u16 = 1 << 1;
    pub const BTN_JUMP: u16 = 1 << 2;
    pub const BTN_INTERACT: u16 = 1 << 3;
    pub const BTN_GRAB_PROP: u16 = 1 << 4;
    pub const BTN_CAMERA_SNAP: u16 = 1 << 5;
    pub const BTN_FLASHLIGHT: u16 = 1 << 6;
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ReplicatedKind {
    Player,
    StackableProp,
    EntityAi,
    LootItem,
    ElevatorCab,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityState {
    pub net_id: u32,
    pub kind: ReplicatedKind,
    pub position: [f32; 3],
    pub rotation_xyzw: [f32; 4],
    pub velocity: [f32; 3],
    pub flags: u16,
    pub held_by: Option<PeerId>,
}

impl EntityState {
    pub fn diff_from(&self, baseline: Option<&EntityState>) -> Option<EntityDelta> {
        let Some(prev) = baseline else {
            return Some(EntityDelta {
                net_id: self.net_id,
                kind: self.kind,
                mask: DELTA_POS | DELTA_ROT | DELTA_VEL | DELTA_FLAGS | DELTA_HELD_BY,
                position: Some(self.position),
                rotation_xyzw: Some(self.rotation_xyzw),
                velocity: Some(self.velocity),
                flags: Some(self.flags),
                held_by: Some(self.held_by),
            });
        };

        let mut mask = 0u8;
        let pos_changed = vec3_dist_sq(self.position, prev.position) > 1e-6;
        let rot_changed = quat_diff_sq(self.rotation_xyzw, prev.rotation_xyzw) > 1e-6;
        let vel_changed = vec3_dist_sq(self.velocity, prev.velocity) > 1e-5;
        let flags_changed = self.flags != prev.flags;
        let held_changed = self.held_by != prev.held_by;

        if pos_changed {
            mask |= DELTA_POS;
        }
        if rot_changed {
            mask |= DELTA_ROT;
        }
        if vel_changed {
            mask |= DELTA_VEL;
        }
        if flags_changed {
            mask |= DELTA_FLAGS;
        }
        if held_changed {
            mask |= DELTA_HELD_BY;
        }

        if mask == 0 {
            return None;
        }

        Some(EntityDelta {
            net_id: self.net_id,
            kind: self.kind,
            mask,
            position: pos_changed.then_some(self.position),
            rotation_xyzw: rot_changed.then_some(self.rotation_xyzw),
            velocity: vel_changed.then_some(self.velocity),
            flags: flags_changed.then_some(self.flags),
            held_by: held_changed.then_some(self.held_by),
        })
    }

    pub fn apply_delta(&mut self, delta: &EntityDelta) {
        self.kind = delta.kind;
        if let Some(pos) = delta.position {
            self.position = pos;
        }
        if let Some(rot) = delta.rotation_xyzw {
            self.rotation_xyzw = rot;
        }
        if let Some(vel) = delta.velocity {
            self.velocity = vel;
        }
        if let Some(flags) = delta.flags {
            self.flags = flags;
        }
        if let Some(held) = delta.held_by {
            self.held_by = held;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityDelta {
    pub net_id: u32,
    pub kind: ReplicatedKind,
    pub mask: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_xyzw: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_by: Option<Option<PeerId>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GameEvent {
    ElevatorFloorChanged {
        target_floor: u32,
        doors_open: bool,
    },
    LootCollected {
        loot_id: u32,
        by_peer: PeerId,
        value: u32,
    },
    CameraEvidenceVerified {
        evidence_id: u32,
        by_peer: PeerId,
        label: String,
        score: u32,
    },
    PropPlaced {
        prop_net_id: u32,
        position: [f32; 3],
        by_peer: PeerId,
    },
    EntityAlertChanged {
        entity_net_id: u32,
        alert_level: u8,
        target_peer: Option<PeerId>,
    },
    PlayerLoftStateChanged {
        peer_id: PeerId,
        in_loft: bool,
        loft_id: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoicePacket {
    pub speaker: PeerId,
    pub sequence: u16,
    pub sample_rate: u32,
    /// 8-bit mu-law encoded mono samples for low mobile bandwidth.
    pub ulaw_samples: Vec<u8>,
    pub world_pos: [f32; 3],
    pub max_distance: f32,
    pub occlusion: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NetMessage {
    JoinRequest {
        join_code: String,
        player_name: String,
    },
    JoinAccepted {
        peer_id: PeerId,
        hotel_seed: u64,
        max_players: u8,
        players: Vec<PlayerInfo>,
    },
    JoinRejected {
        reason: String,
    },
    PeerJoined(PlayerInfo),
    PeerLeft {
        peer_id: PeerId,
    },
    Ping {
        timestamp_ms: u64,
    },
    Pong {
        timestamp_ms: u64,
    },
    PlayerInput(PlayerInputState),
    WorldSnapshot {
        server_tick: u32,
        baseline_tick: u32,
        #[serde(default)]
        last_processed_input_tick: u32,
        entities: Vec<EntityDelta>,
        removed_net_ids: Vec<u32>,
    },
    GameEvent(GameEvent),
    Voice(VoicePacket),
}

pub fn encode_packet(
    header: PacketHeader,
    message: &NetMessage,
) -> Result<Vec<u8>, ProtocolError> {
    let payload =
        serde_json::to_vec(message).map_err(|e| ProtocolError::Serialization(e.to_string()))?;
    let total_len = HEADER_SIZE + payload.len();
    if total_len > MAX_PACKET_BYTES {
        return Err(ProtocolError::PacketTooLarge(total_len));
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&PROTOCOL_MAGIC);
    out.push(header.version);
    out.push(header.channel as u8);
    out.extend_from_slice(&header.seq.to_le_bytes());
    out.extend_from_slice(&header.ack.to_le_bytes());
    out.extend_from_slice(&header.ack_bits.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn decode_packet(bytes: &[u8]) -> Result<(PacketHeader, NetMessage), ProtocolError> {
    if bytes.len() < HEADER_SIZE {
        return Err(ProtocolError::PacketTooShort);
    }
    if bytes[0..4] != PROTOCOL_MAGIC {
        return Err(ProtocolError::InvalidMagic);
    }
    let version = bytes[4];
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }
    let channel = Channel::from_u8(bytes[5]).ok_or(ProtocolError::InvalidChannel(bytes[5]))?;
    let seq = u16::from_le_bytes([bytes[6], bytes[7]]);
    let ack = u16::from_le_bytes([bytes[8], bytes[9]]);
    let ack_bits = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
    let payload_len = u16::from_le_bytes([bytes[14], bytes[15]]);

    if bytes.len() < HEADER_SIZE + payload_len as usize {
        return Err(ProtocolError::PayloadTruncated);
    }
    let payload = &bytes[HEADER_SIZE..HEADER_SIZE + payload_len as usize];
    let message: NetMessage =
        serde_json::from_slice(payload).map_err(|e| ProtocolError::Serialization(e.to_string()))?;

    Ok((
        PacketHeader {
            version,
            channel,
            seq,
            ack,
            ack_bits,
            payload_len,
        },
        message,
    ))
}

fn vec3_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn quat_diff_sq(a: [f32; 4], b: [f32; 4]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    let dw = a[3] - b[3];
    dx * dx + dy * dy + dz * dz + dw * dw
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip_preserves_header_and_delta_snapshot() {
        let base = EntityState {
            net_id: 42,
            kind: ReplicatedKind::StackableProp,
            position: [1.0, 2.0, 3.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            flags: 0,
            held_by: None,
        };
        let mut moved = base.clone();
        moved.position = [1.5, 2.0, 3.0];
        let delta = moved.diff_from(Some(&base)).expect("position changed");
        assert_eq!(delta.mask, DELTA_POS);
        assert!(delta.rotation_xyzw.is_none());

        let msg = NetMessage::WorldSnapshot {
            server_tick: 120,
            baseline_tick: 118,
            last_processed_input_tick: 55,
            entities: vec![delta],
            removed_net_ids: vec![],
        };
        let header = PacketHeader {
            version: PROTOCOL_VERSION,
            channel: Channel::UnreliableSequenced,
            seq: 77,
            ack: 75,
            ack_bits: 0b1011,
            payload_len: 0,
        };

        let bytes = encode_packet(header, &msg).unwrap();
        let (decoded_hdr, decoded_msg) = decode_packet(&bytes).unwrap();
        assert_eq!(decoded_hdr.seq, 77);
        assert_eq!(decoded_hdr.ack, 75);
        assert_eq!(decoded_hdr.ack_bits, 0b1011);
        assert_eq!(decoded_hdr.channel, Channel::UnreliableSequenced);
        assert_eq!(decoded_msg, msg);
    }
}
