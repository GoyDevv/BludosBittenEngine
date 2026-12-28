use bbe_core::SeededRng;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};

pub trait NetTransport {
    fn local_addr(&self) -> SocketAddr;
    fn send_to(&mut self, addr: SocketAddr, data: &[u8]) -> io::Result<usize>;
    fn recv_from(&mut self) -> io::Result<Option<(SocketAddr, Vec<u8>)>>;
}

/// Real non-blocking UDP socket transport for Android & desktop LAN/Internet play.
pub struct UdpTransport {
    socket: UdpSocket,
    local_addr: SocketAddr,
    recv_buf: Vec<u8>,
}

impl UdpTransport {
    pub fn bind(addr: &str) -> io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        let local_addr = socket.local_addr()?;
        Ok(Self {
            socket,
            local_addr,
            recv_buf: vec![0u8; 2048],
        })
    }
}

impl NetTransport for UdpTransport {
    fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    fn send_to(&mut self, addr: SocketAddr, data: &[u8]) -> io::Result<usize> {
        self.socket.send_to(data, addr)
    }

    fn recv_from(&mut self) -> io::Result<Option<(SocketAddr, Vec<u8>)>> {
        match self.socket.recv_from(&mut self.recv_buf) {
            Ok((len, addr)) => Ok(Some((addr, self.recv_buf[..len].to_vec()))),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(err) => Err(err),
        }
    }
}

#[derive(Clone, Debug)]
struct DelayedPacket {
    from: SocketAddr,
    deliver_at_sec: f64,
    data: Vec<u8>,
}

#[derive(Default)]
struct LoopbackHubInner {
    now_sec: f64,
    drop_rate: f32,
    latency_sec: f64,
    rng: Option<SeededRng>,
    inboxes: HashMap<SocketAddr, VecDeque<DelayedPacket>>,
}

/// Deterministic in-memory network fabric for testing 1-4 player co-op with optional packet loss and latency.
#[derive(Clone)]
pub struct LoopbackHub {
    inner: Arc<Mutex<LoopbackHubInner>>,
}

impl LoopbackHub {
    pub fn new(seed: u64) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LoopbackHubInner {
                now_sec: 0.0,
                drop_rate: 0.0,
                latency_sec: 0.0,
                rng: Some(SeededRng::from_seed(seed)),
                inboxes: HashMap::new(),
            })),
        }
    }

    pub fn set_conditions(&self, latency_sec: f64, drop_rate: f32) {
        let mut inner = self.inner.lock().unwrap();
        inner.latency_sec = latency_sec.max(0.0);
        inner.drop_rate = drop_rate.clamp(0.0, 0.95);
    }

    pub fn advance_time(&self, dt_sec: f64) -> f64 {
        let mut inner = self.inner.lock().unwrap();
        inner.now_sec += dt_sec.max(0.0);
        inner.now_sec
    }

    pub fn now_sec(&self) -> f64 {
        self.inner.lock().unwrap().now_sec
    }

    pub fn create_endpoint(&self, port: u16) -> LoopbackTransport {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let mut inner = self.inner.lock().unwrap();
        inner.inboxes.entry(addr).or_default();
        LoopbackTransport {
            addr,
            hub: self.clone(),
        }
    }
}

pub struct LoopbackTransport {
    addr: SocketAddr,
    hub: LoopbackHub,
}

impl NetTransport for LoopbackTransport {
    fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    fn send_to(&mut self, addr: SocketAddr, data: &[u8]) -> io::Result<usize> {
        let mut inner = self.hub.inner.lock().unwrap();
        if inner.drop_rate > 0.0 {
            if let Some(rng) = inner.rng.as_mut() {
                if rng.next_f32() < inner.drop_rate {
                    return Ok(data.len());
                }
            }
        }
        let deliver_at_sec = inner.now_sec + inner.latency_sec;
        if let Some(queue) = inner.inboxes.get_mut(&addr) {
            queue.push_back(DelayedPacket {
                from: self.addr,
                deliver_at_sec,
                data: data.to_vec(),
            });
        }
        Ok(data.len())
    }

    fn recv_from(&mut self) -> io::Result<Option<(SocketAddr, Vec<u8>)>> {
        let mut inner = self.hub.inner.lock().unwrap();
        let now = inner.now_sec;
        let Some(queue) = inner.inboxes.get_mut(&self.addr) else {
            return Ok(None);
        };
        if let Some(pos) = queue.iter().position(|pkt| pkt.deliver_at_sec <= now) {
            let pkt = queue.remove(pos).unwrap();
            Ok(Some((pkt.from, pkt.data)))
        } else {
            Ok(None)
        }
    }
}
