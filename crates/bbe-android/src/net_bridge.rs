use std::net::SocketAddr;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use bbe_engine::{CoopHotelClient, CoopHotelHost, GeneratedHotel, HotelGenConfig};
use bbe_net::{ClientStatus, UdpTransport};
use jni::EnvUnowned;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jfloat, jint, jlong, jstring};

enum ActiveCoopSession {
    None,
    Host(Box<CoopHotelHost<UdpTransport>>),
    Client(Box<CoopHotelClient<UdpTransport>>),
}

struct NetRuntimeState {
    started_at: Instant,
    session: ActiveCoopSession,
}

static GLOBAL_NET: OnceLock<Mutex<NetRuntimeState>> = OnceLock::new();

fn net_state() -> &'static Mutex<NetRuntimeState> {
    GLOBAL_NET.get_or_init(|| {
        Mutex::new(NetRuntimeState {
            started_at: Instant::now(),
            session: ActiveCoopSession::None,
        })
    })
}

/// Starts a host-authoritative 1-4 player UDP co-op horror hotel session.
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
    guard.session = ActiveCoopSession::Host(Box::new(host));
    Some(code)
}

/// Connects to an active UDP co-op horror hotel host using its address and 6-character join code.
pub fn start_coop_client(host_addr: &str, join_code: &str, player_name: &str) -> bool {
    let Ok(remote) = host_addr.parse::<SocketAddr>() else {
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
    guard.session = ActiveCoopSession::Client(Box::new(client));
    true
}

/// Steps the active co-op host or client session and returns the current player count (or 0 if idle).
pub fn step_coop_session(dt_sec: f32) -> i32 {
    let Ok(mut guard) = net_state().lock() else {
        return 0;
    };
    let now_sec = guard.started_at.elapsed().as_secs_f64();
    match &mut guard.session {
        ActiveCoopSession::None => 0,
        ActiveCoopSession::Host(host) => {
            host.step(dt_sec.clamp(0.001, 0.1), now_sec);
            host.host.player_count() as i32
        }
        ActiveCoopSession::Client(client) => {
            client.step(now_sec);
            match client.client.status() {
                ClientStatus::Connected { .. } => client.client.players().len() as i32,
                _ => 0,
            }
        }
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

    #[test]
    fn native_coop_host_starts_steps_and_generates_hotel_summary() {
        let code = start_coop_host("127.0.0.1:0", "AndroidHost", 99_999, 4)
            .expect("UDP host bound");
        assert_eq!(code.len(), 6);
        assert_eq!(step_coop_session(1.0 / 60.0), 1);
        stop_coop_session();
        assert_eq!(step_coop_session(1.0 / 60.0), 0);

        let summary = generate_hotel_summary_json(99_999, 3, 2);
        assert!(summary.contains("\"floors\":3"));
        assert!(summary.contains("\"rooms\":6"));
    }
}
