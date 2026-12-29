//! Self-Hosted Zero-Cloudflare MCP Reverse-Tunnel Relay for BludosBittenEngine.
//!
//! Run this lightweight binary on any VPS, home server, or reverse-proxied host (e.g. behind
//! Caddy/Nginx TLS) to give every BludosBittenEngine device a permanent, unlimited public MCP URL:
//!   `https://mcp.yourdomain.com/mcp/<device_id>?token=<secret>`
//!
//! Usage:
//!   BBE_RELAY_BIND=0.0.0.0:8787 cargo run --release --bin bbe-mcp-relay

#![deny(warnings)]

use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::Duration;

struct PendingCall {
    req_id: String,
    payload: Value,
    reply_tx: mpsc::SyncSender<Value>,
}

struct DeviceMailbox {
    token: String,
    queue: VecDeque<PendingCall>,
}

struct RelayState {
    devices: Mutex<HashMap<String, DeviceMailbox>>,
    notify: Condvar,
    inflight: Mutex<HashMap<String, mpsc::SyncSender<Value>>>,
    seq: AtomicU64,
}

impl RelayState {
    fn new() -> Self {
        Self {
            devices: Mutex::new(HashMap::new()),
            notify: Condvar::new(),
            inflight: Mutex::new(HashMap::new()),
            seq: AtomicU64::new(1),
        }
    }
}

fn main() {
    let bind = std::env::var("BBE_RELAY_BIND").unwrap_or_else(|_| "0.0.0.0:8787".to_string());
    let listener = TcpListener::bind(&bind)
        .unwrap_or_else(|e| panic!("Failed to bind bbe-mcp-relay on {bind}: {e}"));
    eprintln!("bbe-mcp-relay listening on http://{bind} (zero Cloudflare, permanent per-device MCP routes)");

    let state = Arc::new(RelayState::new());
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        let st = Arc::clone(&state);
        let _ = thread::Builder::new()
            .name("bbe-relay-conn".to_string())
            .spawn(move || {
                let _ = handle_connection(stream, &st);
            });
    }
}

fn handle_connection(mut stream: TcpStream, state: &Arc<RelayState>) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_http(&mut stream, 400, "Bad Request", "application/json", r#"{"error":"bad request"}"#);
    }
    let method = parts[0];
    let raw_target = parts[1];
    let (path, query) = raw_target.split_once('?').unwrap_or((raw_target, ""));

    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    if method == "OPTIONS" {
        return write_http(&mut stream, 204, "No Content", "text/plain", "");
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(8 * 1024 * 1024);
    let mut body_bytes = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body_bytes)?;
    }
    let body_str = String::from_utf8_lossy(&body_bytes).to_string();
    let bearer = extract_token(&headers, query);

    if path == "/health" {
        return write_http(&mut stream, 200, "OK", "application/json", r#"{"status":"ok","relay":"bbe-mcp-relay"}"#);
    }

    // Device long-poll: GET /tunnel/poll/<device_id>
    if method == "GET" {
        if let Some(device_id) = path.strip_prefix("/tunnel/poll/") {
            if device_id.is_empty() || bearer.is_empty() {
                return write_http(&mut stream, 401, "Unauthorized", "application/json", r#"{"error":"missing token"}"#);
            }
            let mut guard = state.devices.lock().unwrap();
            let mailbox = guard
                .entry(device_id.to_string())
                .or_insert_with(|| DeviceMailbox {
                    token: bearer.clone(),
                    queue: VecDeque::new(),
                });
            // Keep latest registered token synced with device
            mailbox.token = bearer.clone();

            if let Some(call) = mailbox.queue.pop_front() {
                drop(guard);
                state.inflight.lock().unwrap().insert(call.req_id.clone(), call.reply_tx);
                let out = json!({ "req_id": call.req_id, "payload": call.payload }).to_string();
                return write_http(&mut stream, 200, "OK", "application/json", &out);
            }

            let (mut guard_after, _) = state
                .notify
                .wait_timeout(guard, Duration::from_secs(20))
                .unwrap();
            if let Some(mailbox) = guard_after.get_mut(device_id) {
                if let Some(call) = mailbox.queue.pop_front() {
                    drop(guard_after);
                    state.inflight.lock().unwrap().insert(call.req_id.clone(), call.reply_tx);
                    let out = json!({ "req_id": call.req_id, "payload": call.payload }).to_string();
                    return write_http(&mut stream, 200, "OK", "application/json", &out);
                }
            }
            return write_http(&mut stream, 204, "No Content", "application/json", "");
        }
    }

    // Device reply: POST /tunnel/reply/<req_id>
    if method == "POST" {
        if let Some(req_id) = path.strip_prefix("/tunnel/reply/") {
            let reply_val: Value = serde_json::from_str(&body_str).unwrap_or_else(|_| json!({}));
            if let Some(tx) = state.inflight.lock().unwrap().remove(req_id) {
                let _ = tx.send(reply_val);
            }
            return write_http(&mut stream, 200, "OK", "application/json", r#"{"ok":true}"#);
        }

        // External MCP client call: POST /mcp/<device_id>
        if let Some(device_id) = path.strip_prefix("/mcp/") {
            let device_id = device_id.trim_end_matches('/');
            let payload: Value = match serde_json::from_str(&body_str) {
                Ok(v) => v,
                Err(e) => {
                    let err = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {e}")}}).to_string();
                    return write_http(&mut stream, 400, "Bad Request", "application/json", &err);
                }
            };
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            let req_id = format!("r{}", state.seq.fetch_add(1, Ordering::Relaxed));
            {
                let mut guard = state.devices.lock().unwrap();
                let Some(mailbox) = guard.get_mut(device_id) else {
                    let err = json!({"jsonrpc":"2.0","id":payload.get("id").cloned().unwrap_or(Value::Null),"error":{"code":-32001,"message":"Device is offline or has not connected to this relay yet"}}).to_string();
                    return write_http(&mut stream, 503, "Service Unavailable", "application/json", &err);
                };
                if !constant_time_eq(&mailbox.token, &bearer) {
                    return write_http(&mut stream, 401, "Unauthorized", "application/json", r#"{"error":"invalid token"}"#);
                }
                mailbox.queue.push_back(PendingCall {
                    req_id: req_id.clone(),
                    payload,
                    reply_tx,
                });
                state.notify.notify_all();
            }

            match reply_rx.recv_timeout(Duration::from_secs(15)) {
                Ok(resp) => {
                    return write_http(&mut stream, 200, "OK", "application/json", &resp.to_string());
                }
                Err(_) => {
                    state.inflight.lock().unwrap().remove(&req_id);
                    let err = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32002,"message":"Timed out waiting for device response"}}).to_string();
                    return write_http(&mut stream, 504, "Gateway Timeout", "application/json", &err);
                }
            }
        }
    }

    write_http(&mut stream, 404, "Not Found", "application/json", r#"{"error":"not found"}"#)
}

fn extract_token(headers: &HashMap<String, String>, query: &str) -> String {
    if let Some(auth) = headers.get("authorization") {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            return tok.trim().to_string();
        }
    }
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "token" {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn write_http(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, Mcp-Session-Id\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}
