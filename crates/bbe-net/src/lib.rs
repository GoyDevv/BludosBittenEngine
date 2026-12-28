#![deny(warnings)]

pub mod protocol;
pub mod reliability;
pub mod session;
pub mod transport;
pub mod voice;

pub use protocol::{
    decode_packet, encode_packet, Channel, EntityDelta, EntityState, GameEvent, NetMessage,
    PacketHeader, PeerId, PlayerInfo, PlayerInputState, ProtocolError, ReplicatedKind,
    VoicePacket, MAX_COOP_PLAYERS, MAX_PACKET_BYTES, PROTOCOL_VERSION,
};
pub use reliability::{seq_more_recent, ReliabilityLayer};
pub use session::{generate_join_code, ClientPredictor, ClientStatus, CoopClient, CoopHost, SnapshotInterpolator};
pub use transport::{LoopbackHub, LoopbackTransport, NetTransport, UdpTransport};
pub use voice::{
    decode_ulaw_sample, decode_ulaw_to_f32, encode_ulaw_frame, encode_ulaw_sample,
    ProximityVoiceBridge,
};
