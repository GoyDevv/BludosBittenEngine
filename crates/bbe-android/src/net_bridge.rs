use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use bbe_engine::{CoopHotelClient, CoopHotelHost, GeneratedHotel, HotelGenConfig};
use bbe_net::{
    ClientStatus, PeerId, ProximityVoiceBridge, RelayTransport, UdpTransport, generate_join_code,
};
use jni::EnvUnowned;
use jni::objects::{JClass, JShortArray, JString};
use jni::sys::{jboolean, jfloat, jint, jlong, jstring};

const RELAY_KEEPALIVE_INTERVAL_SECS: f64 = 5.0;

enum ActiveCoopSession {
    None,
    Host(Box<CoopHotelHost<UdpTransport>>),
    Client(Box<CoopHotelClient<UdpTransport>>),
    RelayHost(Box<CoopHotelHost<RelayTransport<UdpTransport>>>),
    RelayClient(Box<CoopHotelClient<RelayTransport<UdpTransport>>>),
}

struct NetRuntimeState {
    started_at: Instant,
    last_keepalive_sec: f64,
    voice_seq: u16,
    session: ActiveCoopSession,
}

static GLOBAL_NET: OnceLock<Mutex<NetRuntimeState>> = OnceLock::new();

fn net_state() -> &'static Mutex<NetRuntimeState> {
    GLOBAL_NET.get_or_init(|| {
        Mutex::new(NetRuntimeState {
            started_at: Instant::now(),
            last_keepalive_sec: 0.0,
            voice_seq: 0,
            session: ActiveCoopSession::None,
        })
    })
}

fn resolve_socket_addr(addr: &str) -> Option<SocketAddr> {
    if let Ok(parsed) = addr.trim().parse::<SocketAddr>() {
        return Some(parsed);
    }
    addr.trim()
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.find(|a| a.is_ipv4()).or_else(|| it.next()))
}

/// Starts a host-authoritative 1-4 player direct UDP co-op horror hotel session.
/// Returns the 6-character join code on success.
pub fn start_coop_host(
    bind_addr: &str,
    host_name: &str,
    hotel_seed: u64,
    max_players: u8,
) -> Option<String> {
    let transport = UdpTransport::bind(bind_addr).ok()?;
    let cfg = HotelGenConfig {
        seed: hotel_seed,
        ..Default::default()
    };
    let host = CoopHotelHost::new(transport, host_name, cfg, max_players);
    let code = host.join_code().to_string();
    let Ok(mut guard) = net_state().lock() else {
        return None;
    };
    guard.started_at = Instant::now();
    guard.last_keepalive_sec = 0.0;
    guard.voice_seq = 0;
    guard.session = ActiveCoopSession::Host(Box::new(host));
    Some(code)
}

/// Starts a host-authoritative 1-4 player online co-op session tunneled through a UDP
/// `RelayServer` (NAT-traversal safe for mobile carrier-grade NAT).
/// Returns the 6-character room / join code on success.
pub fn start_coop_relay_host(
    relay_addr: &str,
    host_name: &str,
    hotel_seed: u64,
    max_players: u8,
) -> Option<String> {
    let relay_sock = resolve_socket_addr(relay_addr)?;
    let udp = UdpTransport::bind("0.0.0.0:0").ok()?;
    let room_code = generate_join_code(hotel_seed);
    let relay = RelayTransport::connect(udp, relay_sock, &room_code, true).ok()?;
    let cfg = HotelGenConfig {
        seed: hotel_seed,
        ..Default::default()
    };
    let host = CoopHotelHost::new(relay, host_name, cfg, max_players);
    let code = host.join_code().to_string();
    let Ok(mut guard) = net_state().lock() else {
        return None;
    };
    guard.started_at = Instant::now();
    guard.last_keepalive_sec = 0.0;
    guard.voice_seq = 0;
    guard.session = ActiveCoopSession::RelayHost(Box::new(host));
    Some(code)
}

/// Connects to an active direct UDP co-op horror hotel host using its address and 6-character join code.
pub fn start_coop_client(host_addr: &str, join_code: &str, player_name: &str) -> bool {
    let Some(remote) = resolve_socket_addr(host_addr) else {
        return false;
    };
    let Ok(transport) = UdpTransport::bind("0.0.0.0:0") else {
        return false;
    };
    let Ok(mut guard) = net_state().lock() else {
        return false;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    let client = CoopHotelClient::connect(
        transport,
        remote,
        join_code,
        player_name,
        HotelGenConfig::default(),
        now_sec,
    );
    guard.last_keepalive_sec = now_sec;
    guard.voice_seq = 0;
    guard.session = ActiveCoopSession::Client(Box::new(client));
    true
}

/// Connects to an active online co-op host through a UDP `RelayServer` using its address and
/// 6-character room / join code (works behind carrier-grade NAT with no port forwarding).
pub fn start_coop_relay_client(relay_addr: &str, join_code: &str, player_name: &str) -> bool {
    let Some(relay_sock) = resolve_socket_addr(relay_addr) else {
        return false;
    };
    let Ok(udp) = UdpTransport::bind("0.0.0.0:0") else {
        return false;
    };
    let Ok(relay) = RelayTransport::connect(udp, relay_sock, join_code, false) else {
        return false;
    };
    let Ok(mut guard) = net_state().lock() else {
        return false;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    let client = CoopHotelClient::connect(
        relay,
        RelayTransport::<UdpTransport>::host_virtual_addr(),
        join_code,
        player_name,
        HotelGenConfig::default(),
        now_sec,
    );
    guard.last_keepalive_sec = now_sec;
    guard.voice_seq = 0;
    guard.session = ActiveCoopSession::RelayClient(Box::new(client));
    true
}

/// Encodes mono PCM16 microphone audio as mu-law and sends it over the active co-op session.
#[allow(clippy::too_many_arguments)]
pub fn send_coop_voice_pcm16(
    mono_pcm: &[i16],
    sample_rate: u32,
    x: f32,
    y: f32,
    z: f32,
    max_distance: f32,
    occlusion: f32,
) -> bool {
    if mono_pcm.is_empty() || sample_rate == 0 {
        return false;
    }
    let Ok(mut guard) = net_state().lock() else {
        return false;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    guard.voice_seq = guard.voice_seq.wrapping_add(1);
    let seq = guard.voice_seq;
    match &mut guard.session {
        ActiveCoopSession::None => false,
        ActiveCoopSession::Host(host) => {
            let pkt = ProximityVoiceBridge::build_voice_packet(
                PeerId::HOST,
                seq,
                sample_rate,
                mono_pcm,
                [x, y, z],
                max_distance,
                occlusion,
            );
            host.host.send_host_voice(pkt, now_sec);
            true
        }
        ActiveCoopSession::RelayHost(host) => {
            let pkt = ProximityVoiceBridge::build_voice_packet(
                PeerId::HOST,
                seq,
                sample_rate,
                mono_pcm,
                [x, y, z],
                max_distance,
                occlusion,
            );
            host.host.send_host_voice(pkt, now_sec);
            true
        }
        ActiveCoopSession::Client(client) => {
            let speaker = match client.client.status() {
                ClientStatus::Connected { peer_id, .. } => *peer_id,
                _ => return false,
            };
            let pkt = ProximityVoiceBridge::build_voice_packet(
                speaker,
                seq,
                sample_rate,
                mono_pcm,
                [x, y, z],
                max_distance,
                occlusion,
            );
            client.send_voice(pkt, now_sec);
            true
        }
        ActiveCoopSession::RelayClient(client) => {
            let speaker = match client.client.status() {
                ClientStatus::Connected { peer_id, .. } => *peer_id,
                _ => return false,
            };
            let pkt = ProximityVoiceBridge::build_voice_packet(
                speaker,
                seq,
                sample_rate,
                mono_pcm,
                [x, y, z],
                max_distance,
                occlusion,
            );
            client.send_voice(pkt, now_sec);
            true
        }
    }
}

/// Steps the active co-op host or client session (direct UDP or NAT-traversed Relay),
/// sending periodic relay NAT keepalives and routing incoming proximity voice directly
/// into `audio_bridge::GLOBAL_AUDIO` so Android's `AudioTrack` stream plays teammate voices.
pub fn step_coop_session(dt_sec: f32) -> i32 {
    let Ok(mut guard) = net_state().lock() else {
        return 0;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    let send_keepalive = (now_sec - guard.last_keepalive_sec) >= RELAY_KEEPALIVE_INTERVAL_SECS;
    if send_keepalive {
        guard.last_keepalive_sec = now_sec;
    }
    match &mut guard.session {
        ActiveCoopSession::None => 0,
        ActiveCoopSession::Host(host) => {
            let clamped = dt_sec.clamp(0.001, 0.1);
            let count = crate::audio_bridge::with_global_audio(|audio| {
                host.step_with_audio(clamped, now_sec, audio);
                host.host.player_count() as i32
            });
            count.unwrap_or_else(|| {
                host.step(clamped, now_sec);
                host.host.player_count() as i32
            })
        }
        ActiveCoopSession::RelayHost(host) => {
            if send_keepalive {
                let t = host.host.transport_mut();
                if t.is_registered() {
                    let _ = t.send_keepalive();
                } else {
                    let _ = t.resend_register();
                }
            }
            let clamped = dt_sec.clamp(0.001, 0.1);
            let count = crate::audio_bridge::with_global_audio(|audio| {
                host.step_with_audio(clamped, now_sec, audio);
                host.host.player_count() as i32
            });
            count.unwrap_or_else(|| {
                host.step(clamped, now_sec);
                host.host.player_count() as i32
            })
        }
        ActiveCoopSession::Client(client) => {
            let count = crate::audio_bridge::with_global_audio(|audio| {
                client.step_with_audio(now_sec, audio);
                match client.client.status() {
                    ClientStatus::Connected { .. } => client.client.players().len() as i32,
                    _ => 0,
                }
            });
            count.unwrap_or_else(|| {
                client.step(now_sec);
                match client.client.status() {
                    ClientStatus::Connected { .. } => client.client.players().len() as i32,
                    _ => 0,
                }
            })
        }
        ActiveCoopSession::RelayClient(client) => {
            if send_keepalive {
                let t = client.client.transport_mut();
                if t.is_registered() {
                    let _ = t.send_keepalive();
                } else {
                    let _ = t.resend_register();
                }
            }
            let count = crate::audio_bridge::with_global_audio(|audio| {
                client.step_with_audio(now_sec, audio);
                match client.client.status() {
                    ClientStatus::Connected { .. } => client.client.players().len() as i32,
                    _ => 0,
                }
            });
            count.unwrap_or_else(|| {
                client.step(now_sec);
                match client.client.status() {
                    ClientStatus::Connected { .. } => client.client.players().len() as i32,
                    _ => 0,
                }
            })
        }
    }
}

/// Moves/stacks a prop on the active co-op host (updating Rapier physics & replicating to peers).
pub fn place_coop_prop(prop_id: u32, pos: [f32; 3]) -> bool {
    let Ok(mut guard) = net_state().lock() else {
        return false;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    match &mut guard.session {
        ActiveCoopSession::Host(host) => host.place_prop(prop_id, pos, PeerId::HOST, now_sec),
        ActiveCoopSession::RelayHost(host) => host.place_prop(prop_id, pos, PeerId::HOST, now_sec),
        _ => false,
    }
}

/// Evaluates camera photo evidence verification on the active co-op host.
pub fn snap_coop_photo(floor_idx: u32, cam_pos: [f32; 3], cam_fwd: [f32; 3]) -> Option<(u32, u32)> {
    let Ok(mut guard) = net_state().lock() else {
        return None;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    match &mut guard.session {
        ActiveCoopSession::Host(host) => {
            host.snap_camera_photo(floor_idx, PeerId::HOST, cam_pos, cam_fwd, 65.0, now_sec)
        }
        ActiveCoopSession::RelayHost(host) => {
            host.snap_camera_photo(floor_idx, PeerId::HOST, cam_pos, cam_fwd, 65.0, now_sec)
        }
        _ => None,
    }
}

pub fn stop_coop_session() {
    if let Ok(mut guard) = net_state().lock() {
        guard.session = ActiveCoopSession::None;
    }
}

/// Generates a deterministic procedural horror hotel summary JSON for mobile UI/editor previews.
pub fn generate_hotel_summary_json(seed: u64, floor_count: u32, rooms_per_floor: u8) -> String {
    let hotel = GeneratedHotel::generate(HotelGenConfig {
        seed,
        floor_count: floor_count.clamp(1, 20),
        rooms_per_floor: rooms_per_floor.clamp(1, 2),
        ..Default::default()
    });
    let total_rooms: usize = hotel.floors.iter().map(|f| f.rooms.len()).sum();
    let total_props: usize = hotel.floors.iter().map(|f| f.props.len()).sum();
    let total_loot: usize = hotel.floors.iter().map(|f| f.loot.len()).sum();
    let total_evidence: usize = hotel.floors.iter().map(|f| f.evidence.len()).sum();
    format!(
        "{{\"seed\":{},\"floors\":{},\"rooms\":{},\"props\":{},\"loot\":{},\"evidence\":{}}}",
        hotel.config.seed,
        hotel.floors.len(),
        total_rooms,
        total_props,
        total_loot,
        total_evidence
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopHostStart<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    bind_addr: JString<'local>,
    host_name: JString<'local>,
    hotel_seed: jlong,
    max_players: jint,
) -> jstring {
    crate::crash_guard::run_guarded(
        "BbeNativeBridge.coopHostStart",
        std::ptr::null_mut(),
        || {
            let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jstring> {
                let bind = bind_addr.to_string();
                let name = host_name.to_string();
                let code = start_coop_host(&bind, &name, hotel_seed as u64, max_players as u8)
                    .unwrap_or_default();
                let jstr = env.new_string(code)?;
                Ok(jstr.into_raw())
            });
            outcome.resolve::<jni::errors::LogErrorAndDefault>()
        },
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopRelayHostStart<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    relay_addr: JString<'local>,
    host_name: JString<'local>,
    hotel_seed: jlong,
    max_players: jint,
) -> jstring {
    crate::crash_guard::run_guarded(
        "BbeNativeBridge.coopRelayHostStart",
        std::ptr::null_mut(),
        || {
            let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jstring> {
                let relay = relay_addr.to_string();
                let name = host_name.to_string();
                let code =
                    start_coop_relay_host(&relay, &name, hotel_seed as u64, max_players as u8)
                        .unwrap_or_default();
                let jstr = env.new_string(code)?;
                Ok(jstr.into_raw())
            });
            outcome.resolve::<jni::errors::LogErrorAndDefault>()
        },
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopJoin<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    host_addr: JString<'local>,
    join_code: JString<'local>,
    player_name: JString<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("BbeNativeBridge.coopJoin", false, || {
        let outcome = unowned_env.with_env(|_env| -> jni::errors::Result<jboolean> {
            let ok = start_coop_client(
                &host_addr.to_string(),
                &join_code.to_string(),
                &player_name.to_string(),
            );
            Ok(ok)
        });
        outcome.resolve::<jni::errors::LogErrorAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopRelayJoin<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    relay_addr: JString<'local>,
    join_code: JString<'local>,
    player_name: JString<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("BbeNativeBridge.coopRelayJoin", false, || {
        let outcome = unowned_env.with_env(|_env| -> jni::errors::Result<jboolean> {
            let ok = start_coop_relay_client(
                &relay_addr.to_string(),
                &join_code.to_string(),
                &player_name.to_string(),
            );
            Ok(ok)
        });
        outcome.resolve::<jni::errors::LogErrorAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopSendVoicePcm16<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pcm: JShortArray<'local>,
    sample_rate: jint,
    x: jfloat,
    y: jfloat,
    z: jfloat,
    max_dist: jfloat,
    occlusion: jfloat,
) -> jboolean {
    crate::crash_guard::run_guarded("BbeNativeBridge.coopSendVoicePcm16", false, || {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jboolean> {
            let len = pcm.len(env)?;
            if len == 0 {
                return Ok(false);
            }
            let mut buf = vec![0i16; len];
            pcm.get_region(env, 0, &mut buf)?;
            Ok(send_coop_voice_pcm16(
                &buf,
                sample_rate.max(8_000) as u32,
                x,
                y,
                z,
                max_dist,
                occlusion,
            ))
        });
        outcome.resolve::<jni::errors::LogErrorAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopStep<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    dt_sec: jfloat,
) -> jint {
    crate::crash_guard::run_guarded("BbeNativeBridge.coopStep", 0, || step_coop_session(dt_sec))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_coopStop<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("BbeNativeBridge.coopStop", (), stop_coop_session);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_hotelGenerateSummaryJson<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    seed: jlong,
    floor_count: jint,
    rooms_per_floor: jint,
) -> jstring {
    crate::crash_guard::run_guarded(
        "BbeNativeBridge.hotelGenerateSummaryJson",
        std::ptr::null_mut(),
        || {
            let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jstring> {
                let json = generate_hotel_summary_json(
                    seed as u64,
                    floor_count.max(1) as u32,
                    rooms_per_floor.clamp(1, 2) as u8,
                );
                let jstr = env.new_string(json)?;
                Ok(jstr.into_raw())
            });
            outcome.resolve::<jni::errors::LogErrorAndDefault>()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_bridge::{init_native_audio, render_native_pcm_i16};
    use bbe_net::{NetTransport, RelayServer};

    static TEST_NET_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn native_coop_host_starts_steps_sends_voice_and_generates_hotel_summary() {
        let _lock = TEST_NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(init_native_audio(48_000));
        let code = start_coop_host("127.0.0.1:0", "AndroidHost", 99_999, 4)
            .expect("UDP host bound");
        assert_eq!(code.len(), 6);
        assert_eq!(step_coop_session(1.0 / 60.0), 1);

        // Sending host voice succeeds and doesn't panic.
        assert!(send_coop_voice_pcm16(
            &[1500; 320],
            16_000,
            1.0,
            1.6,
            0.0,
            18.0,
            0.0
        ));

        // Verify GLOBAL_AUDIO renders cleanly after stepping co-op with shared audio mixer.
        let mut out = vec![0i16; 64];
        assert_eq!(render_native_pcm_i16(&mut out), 64);

        stop_coop_session();
        assert_eq!(step_coop_session(1.0 / 60.0), 0);

        let summary = generate_hotel_summary_json(99_999, 3, 2);
        assert!(summary.contains("\"floors\":3"));
        assert!(summary.contains("\"rooms\":6"));
    }

    #[test]
    fn native_coop_relay_host_and_client_connect_through_udp_relay() {
        let _lock = TEST_NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let relay_udp = UdpTransport::bind("127.0.0.1:0").expect("bind relay");
        let relay_addr = relay_udp.local_addr();
        let mut relay_server = RelayServer::new(relay_udp);

        let code = start_coop_relay_host(&relay_addr.to_string(), "RelayHost", 42_424, 4)
            .expect("relay host started");
        assert_eq!(code.len(), 6);

        // Spin up a separate relayed client over UDP pointing only at the relay server.
        let client_udp = UdpTransport::bind("127.0.0.1:0").expect("bind client");
        let client_relay = RelayTransport::connect(client_udp, relay_addr, &code, false)
            .expect("connect client relay");

        // Let the relay server process host + client registrations before the handshake begins.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _ = relay_server.poll();

        let mut client = CoopHotelClient::connect(
            client_relay,
            RelayTransport::<UdpTransport>::host_virtual_addr(),
            &code,
            "RelayGuest",
            HotelGenConfig::default(),
            0.0,
        );

        let mut connected = false;
        let mut host_players = 0;
        for tick in 0..40 {
            let now = tick as f64 * 0.05;
            let _ = relay_server.poll();
            host_players = step_coop_session(1.0 / 60.0);
            let _ = relay_server.poll();
            client.step(now);
            if matches!(client.client.status(), ClientStatus::Connected { .. })
                && host_players >= 2
            {
                connected = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        stop_coop_session();
        assert!(
            connected,
            "relayed client must connect to RelayHost through UDP RelayServer (host_players={host_players})"
        );
        assert!(
            relay_server.forwarded_packets() > 0,
            "UDP relay server must have forwarded co-op packets"
        );
    }
}
