use crate::transport::NetTransport;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// RFC 5389 STUN magic cookie (`0x2112A442`).
pub const STUN_MAGIC_COOKIE: u32 = 0x2112_A442;
const STUN_BINDING_REQUEST: u16 = 0x0001;
const STUN_BINDING_SUCCESS: u16 = 0x0101;
const STUN_ATTR_MAPPED_ADDRESS: u16 = 0x0001;
const STUN_ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;

/// Builds a 20-byte RFC 5389 STUN Binding Request packet to discover a mobile device's
/// public NAT-mapped IP and port (e.g. against `stun.l.google.com:19302` or a custom STUN host).
pub fn build_stun_binding_request(tx_id: [u8; 12]) -> [u8; 20] {
    let mut pkt = [0u8; 20];
    pkt[0..2].copy_from_slice(&STUN_BINDING_REQUEST.to_be_bytes());
    pkt[2..4].copy_from_slice(&0u16.to_be_bytes());
    pkt[4..8].copy_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    pkt[8..20].copy_from_slice(&tx_id);
    pkt
}

/// Builds a minimal RFC 5389 STUN Binding Success response containing an IPv4 `XOR-MAPPED-ADDRESS`
/// (useful for self-hosted STUN/relay servers and unit tests).
pub fn build_stun_binding_response_v4(tx_id: [u8; 12], mapped: SocketAddr) -> Option<Vec<u8>> {
    let IpAddr::V4(v4) = mapped.ip() else {
        return None;
    };
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(&STUN_BINDING_SUCCESS.to_be_bytes());
    out.extend_from_slice(&12u16.to_be_bytes()); // 4-byte attr header + 8-byte IPv4 body
    out.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    out.extend_from_slice(&tx_id);

    // Attribute: XOR-MAPPED-ADDRESS (0x0020), length 8
    out.extend_from_slice(&STUN_ATTR_XOR_MAPPED_ADDRESS.to_be_bytes());
    out.extend_from_slice(&8u16.to_be_bytes());
    out.push(0x00); // reserved
    out.push(0x01); // IPv4 family
    let xport = mapped.port() ^ ((STUN_MAGIC_COOKIE >> 16) as u16);
    out.extend_from_slice(&xport.to_be_bytes());
    let xaddr = u32::from(v4) ^ STUN_MAGIC_COOKIE;
    out.extend_from_slice(&xaddr.to_be_bytes());
    Some(out)
}

/// Parses an RFC 5389 STUN Binding Success response and returns the discovered public `SocketAddr`
/// (supporting both `XOR-MAPPED-ADDRESS` and legacy `MAPPED-ADDRESS` for IPv4).
pub fn parse_stun_binding_response(packet: &[u8], expected_tx_id: [u8; 12]) -> Option<SocketAddr> {
    if packet.len() < 20 {
        return None;
    }
    let msg_type = u16::from_be_bytes([packet[0], packet[1]]);
    if msg_type != STUN_BINDING_SUCCESS {
        return None;
    }
    let msg_len = u16::from_be_bytes([packet[2], packet[3]]) as usize;
    let cookie = u32::from_be_bytes([packet[4], packet[5], packet[6], packet[7]]);
    if cookie != STUN_MAGIC_COOKIE || packet[8..20] != expected_tx_id {
        return None;
    }
    let end = (20 + msg_len).min(packet.len());
    let mut off = 20usize;
    let mut fallback_mapped = None;

    while off + 4 <= end {
        let attr_type = u16::from_be_bytes([packet[off], packet[off + 1]]);
        let attr_len = u16::from_be_bytes([packet[off + 2], packet[off + 3]]) as usize;
        off += 4;
        if off + attr_len > end {
            break;
        }
        let body = &packet[off..off + attr_len];
        if attr_len >= 8 && body[1] == 0x01 {
            let raw_port = u16::from_be_bytes([body[2], body[3]]);
            let raw_ip = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
            if attr_type == STUN_ATTR_XOR_MAPPED_ADDRESS {
                let port = raw_port ^ ((STUN_MAGIC_COOKIE >> 16) as u16);
                let ip = Ipv4Addr::from(raw_ip ^ STUN_MAGIC_COOKIE);
                return Some(SocketAddr::new(IpAddr::V4(ip), port));
            } else if attr_type == STUN_ATTR_MAPPED_ADDRESS {
                fallback_mapped = Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::from(raw_ip)), raw_port));
            }
        }
        // STUN attributes are padded to 4-byte boundaries.
        let padded = (attr_len + 3) & !3;
        off = off.saturating_add(padded);
    }

    fallback_mapped
}

// ---------------------------------------------------------------------------
// Lightweight UDP Relay Protocol ("BBER") for Carrier-Grade NAT Mobile Co-op
// ---------------------------------------------------------------------------

const RELAY_MAGIC: [u8; 4] = *b"BBER";
const RELAY_OP_REGISTER: u8 = 0x01;
const RELAY_OP_REGISTERED: u8 = 0x02;
const RELAY_OP_FORWARD: u8 = 0x03;
const RELAY_OP_DELIVER: u8 = 0x04;
const RELAY_OP_KEEPALIVE: u8 = 0x05;

/// Virtual IP space used to address relayed peers cleanly through `SocketAddr`.
pub const RELAY_VIRTUAL_IP: Ipv4Addr = Ipv4Addr::new(10, 250, 0, 1);

/// Virtual port always assigned to the room host inside a relay room.
pub const RELAY_HOST_VIRTUAL_PORT: u16 = 1;

fn normalize_room_code(code: &str) -> [u8; 6] {
    let mut out = [b'0'; 6];
    for (i, b) in code.bytes().take(6).enumerate() {
        out[i] = b.to_ascii_uppercase();
    }
    out
}

#[derive(Clone, Debug)]
struct RelayRoom {
    host_real_addr: Option<SocketAddr>,
    next_client_vport: u16,
    vport_to_real: HashMap<u16, SocketAddr>,
    real_to_vport: HashMap<SocketAddr, u16>,
}

impl Default for RelayRoom {
    fn default() -> Self {
        Self {
            host_real_addr: None,
            next_client_vport: 2,
            vport_to_real: HashMap::new(),
            real_to_vport: HashMap::new(),
        }
    }
}

/// Non-blocking UDP packet relay server for NAT'd mobile 1–4 player co-op lobbies.
///
/// Can run on any lightweight cloud host over `UdpTransport` or in-process over `LoopbackTransport`
/// for end-to-end testing without direct peer-to-peer connectivity.
pub struct RelayServer<T: NetTransport> {
    transport: T,
    rooms: HashMap<[u8; 6], RelayRoom>,
    addr_to_room: HashMap<SocketAddr, [u8; 6]>,
    forwarded_packets: u64,
}

impl<T: NetTransport> RelayServer<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            rooms: HashMap::new(),
            addr_to_room: HashMap::new(),
            forwarded_packets: 0,
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.transport.local_addr()
    }

    pub fn forwarded_packets(&self) -> u64 {
        self.forwarded_packets
    }

    /// Pumps all pending relay registration, keepalive, and packet-forwarding datagrams.
    pub fn poll(&mut self) -> io::Result<usize> {
        let mut processed = 0usize;
        while let Some((src_addr, data)) = self.transport.recv_from()? {
            if data.len() < 5 || data[0..4] != RELAY_MAGIC {
                continue;
            }
            processed += 1;
            match data[4] {
                RELAY_OP_REGISTER if data.len() >= 12 => {
                    let mut code = [0u8; 6];
                    code.copy_from_slice(&data[5..11]);
                    let is_host = data[11] == 0;
                    let room = self.rooms.entry(code).or_default();
                    let vport = if let Some(&existing) = room.real_to_vport.get(&src_addr) {
                        existing
                    } else if is_host {
                        room.host_real_addr = Some(src_addr);
                        room.vport_to_real.insert(RELAY_HOST_VIRTUAL_PORT, src_addr);
                        room.real_to_vport.insert(src_addr, RELAY_HOST_VIRTUAL_PORT);
                        RELAY_HOST_VIRTUAL_PORT
                    } else {
                        let vp = room.next_client_vport;
                        room.next_client_vport = room.next_client_vport.saturating_add(1).max(2);
                        room.vport_to_real.insert(vp, src_addr);
                        room.real_to_vport.insert(src_addr, vp);
                        vp
                    };
                    self.addr_to_room.insert(src_addr, code);

                    let mut ack = Vec::with_capacity(7);
                    ack.extend_from_slice(&RELAY_MAGIC);
                    ack.push(RELAY_OP_REGISTERED);
                    ack.extend_from_slice(&vport.to_be_bytes());
                    let _ = self.transport.send_to(src_addr, &ack);
                }
                RELAY_OP_FORWARD if data.len() >= 7 => {
                    let target_vport = u16::from_be_bytes([data[5], data[6]]);
                    let payload = &data[7..];
                    if let Some(&code) = self.addr_to_room.get(&src_addr) {
                        if let Some(room) = self.rooms.get(&code) {
                            if let (Some(&src_vport), Some(&target_real)) = (
                                room.real_to_vport.get(&src_addr),
                                room.vport_to_real.get(&target_vport),
                            ) {
                                let mut out = Vec::with_capacity(7 + payload.len());
                                out.extend_from_slice(&RELAY_MAGIC);
                                out.push(RELAY_OP_DELIVER);
                                out.extend_from_slice(&src_vport.to_be_bytes());
                                out.extend_from_slice(payload);
                                let _ = self.transport.send_to(target_real, &out);
                                self.forwarded_packets += 1;
                            }
                        }
                    }
                }
                RELAY_OP_KEEPALIVE => {
                    // Receiving the datagram refreshes the client's NAT mapping automatically.
                }
                _ => {}
            }
        }
        Ok(processed)
    }
}

/// Drop-in `NetTransport` wrapper that tunnels game traffic through a `RelayServer`
/// when direct P2P UDP is blocked by mobile carrier-grade NAT.
pub struct RelayTransport<T: NetTransport> {
    inner: T,
    relay_addr: SocketAddr,
    room_code: [u8; 6],
    is_host: bool,
    assigned_vport: Option<u16>,
    pending_delivered: VecDeque<(SocketAddr, Vec<u8>)>,
}

impl<T: NetTransport> RelayTransport<T> {
    pub fn connect(mut inner: T, relay_addr: SocketAddr, room_code: &str, is_host: bool) -> io::Result<Self> {
        let code = normalize_room_code(room_code);
        let mut reg = Vec::with_capacity(12);
        reg.extend_from_slice(&RELAY_MAGIC);
        reg.push(RELAY_OP_REGISTER);
        reg.extend_from_slice(&code);
        reg.push(if is_host { 0 } else { 1 });
        inner.send_to(relay_addr, &reg)?;
        Ok(Self {
            inner,
            relay_addr,
            room_code: code,
            is_host,
            assigned_vport: if is_host {
                Some(RELAY_HOST_VIRTUAL_PORT)
            } else {
                None
            },
            pending_delivered: VecDeque::new(),
        })
    }

    /// Virtual address of the room host inside this relay lobby (`10.250.0.1:1`).
    pub fn host_virtual_addr() -> SocketAddr {
        SocketAddr::new(IpAddr::V4(RELAY_VIRTUAL_IP), RELAY_HOST_VIRTUAL_PORT)
    }

    pub fn is_registered(&self) -> bool {
        self.assigned_vport.is_some()
    }

    pub fn room_code(&self) -> &str {
        std::str::from_utf8(&self.room_code).unwrap_or("000000")
    }

    pub fn send_keepalive(&mut self) -> io::Result<()> {
        let mut pkt = [0u8; 5];
        pkt[0..4].copy_from_slice(&RELAY_MAGIC);
        pkt[4] = RELAY_OP_KEEPALIVE;
        self.inner.send_to(self.relay_addr, &pkt)?;
        Ok(())
    }

    pub fn resend_register(&mut self) -> io::Result<()> {
        let mut reg = Vec::with_capacity(12);
        reg.extend_from_slice(&RELAY_MAGIC);
        reg.push(RELAY_OP_REGISTER);
        reg.extend_from_slice(&self.room_code);
        reg.push(if self.is_host { 0 } else { 1 });
        self.inner.send_to(self.relay_addr, &reg)?;
        Ok(())
    }
}

impl<T: NetTransport> NetTransport for RelayTransport<T> {
    fn local_addr(&self) -> SocketAddr {
        SocketAddr::new(
            IpAddr::V4(RELAY_VIRTUAL_IP),
            self.assigned_vport.unwrap_or(0),
        )
    }

    fn send_to(&mut self, addr: SocketAddr, data: &[u8]) -> io::Result<usize> {
        let mut pkt = Vec::with_capacity(7 + data.len());
        pkt.extend_from_slice(&RELAY_MAGIC);
        pkt.push(RELAY_OP_FORWARD);
        pkt.extend_from_slice(&addr.port().to_be_bytes());
        pkt.extend_from_slice(data);
        self.inner.send_to(self.relay_addr, &pkt)?;
        Ok(data.len())
    }

    fn recv_from(&mut self) -> io::Result<Option<(SocketAddr, Vec<u8>)>> {
        if let Some(pkt) = self.pending_delivered.pop_front() {
            return Ok(Some(pkt));
        }
        while let Some((_from, data)) = self.inner.recv_from()? {
            if data.len() < 5 || data[0..4] != RELAY_MAGIC {
                continue;
            }
            match data[4] {
                RELAY_OP_REGISTERED if data.len() >= 7 => {
                    self.assigned_vport = Some(u16::from_be_bytes([data[5], data[6]]));
                }
                RELAY_OP_DELIVER if data.len() >= 7 => {
                    let src_vport = u16::from_be_bytes([data[5], data[6]]);
                    let virtual_src = SocketAddr::new(IpAddr::V4(RELAY_VIRTUAL_IP), src_vport);
                    self.pending_delivered
                        .push_back((virtual_src, data[7..].to_vec()));
                }
                _ => {}
            }
        }
        Ok(self.pending_delivered.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{CoopClient, CoopHost};
    use crate::transport::LoopbackHub;

    #[test]
    fn stun_xor_mapped_address_round_trips_ipv4() {
        let tx_id = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let req = build_stun_binding_request(tx_id);
        assert_eq!(req.len(), 20);
        assert_eq!(&req[8..20], &tx_id);

        let public_addr: SocketAddr = "203.0.113.42:49152".parse().unwrap();
        let resp = build_stun_binding_response_v4(tx_id, public_addr).unwrap();
        let parsed = parse_stun_binding_response(&resp, tx_id);
        assert_eq!(parsed, Some(public_addr));

        // Mismatched transaction ID must be rejected.
        let wrong_tx = [9u8; 12];
        assert_eq!(parse_stun_binding_response(&resp, wrong_tx), None);
    }

    #[test]
    fn coop_host_and_client_sync_through_udp_relay_without_direct_route() {
        use crate::protocol::{EntityState, ReplicatedKind};
        use crate::session::{generate_join_code, ClientStatus};

        let hub = LoopbackHub::new(99);
        let mut relay = RelayServer::new(hub.create_endpoint(3478));
        let relay_addr = relay.addr();

        let world_seed = 0xBEEF_1234u64;
        let join_code = generate_join_code(world_seed);

        let host_net = RelayTransport::connect(hub.create_endpoint(5001), relay_addr, &join_code, true)
            .unwrap();
        let client_net =
            RelayTransport::connect(hub.create_endpoint(5002), relay_addr, &join_code, false)
                .unwrap();

        // Relay processes registrations and replies with virtual ports.
        relay.poll().unwrap();

        let mut host = CoopHost::new(host_net, "Host", world_seed, 4);
        let mut client = CoopClient::connect(
            client_net,
            RelayTransport::<crate::transport::LoopbackTransport>::host_virtual_addr(),
            &join_code,
            "MobileGuest",
            hub.now_sec(),
        );

        // Pump relay + host + client for a few ticks.
        for i in 0..10 {
            let now = hub.advance_time(0.05);
            relay.poll().unwrap();
            host.step(now);
            relay.poll().unwrap();
            client.step(now);
            if i == 4 {
                host.upsert_entity(EntityState {
                    net_id: 7,
                    kind: ReplicatedKind::StackableProp,
                    position: [1.5, 2.0, -3.0],
                    rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    flags: 1,
                    held_by: None,
                });
            }
        }

        assert!(matches!(
            client.status(),
            ClientStatus::Connected { hotel_seed, .. } if *hotel_seed == world_seed
        ));
        assert!(relay.forwarded_packets() > 0);
        assert_eq!(host.player_count(), 2);
        assert!(client.entities().contains_key(&7));
    }
}
