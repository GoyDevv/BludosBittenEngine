//! Pure-Rust Model Context Protocol (MCP) Server + Permanent Per-Device Identity Vault
//! + Zero-Cloudflare Self-Hosted Reverse-Tunnel Client.
//!
//! Features:
//! - Permanent unique per-device identity (`device_id` + 256-bit `bearer_token`) persisted
//!   **outside app-private data** (`Documents/BludosBittenKeys/mcp_device_identity.json` on Android)
//!   so uninstalling or clearing app data never changes or loses a device's permanent MCP link.
//! - Spec-compliant MCP JSON-RPC 2.0 (`2025-03-26` Streamable HTTP + `2024-11-05` SSE) with CORS,
//!   directly compatible with Claude Desktop, Claude.ai custom connectors, Cursor, and Gemini CLI.
//! - Zero third-party Cloudflare dependency: serves directly over local/LAN HTTP with a permanent
//!   path (`/mcp/<device_id>`) AND supports an optional self-hosted open relay (`bbe-mcp-relay`)
//!   for permanent public HTTPS URLs across mobile NAT/CGNAT with no rate limits.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

pub const DEFAULT_MCP_PORT: u16 = 7742;
/// Optional universal default Cloudflare Worker relay URL baked into builds
/// (e.g. `"https://bbe-mcp-relay.<your-subdomain>.workers.dev"`). Leave empty
/// until deployed; users can always override via `relay_base_url` in Studio.
pub const DEFAULT_PUBLIC_RELAY_URL: &str = "";
const IDENTITY_FILENAME: &str = "mcp_device_identity.json";

/// Permanent per-device MCP identity persisted outside app-private data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpDeviceIdentity {
    /// Permanent unique device slug, e.g. `bbe-9f4a21c8e30b`.
    pub device_id: String,
    /// 256-bit hex secret bearer token for authenticating MCP clients.
    pub bearer_token: String,
    /// Local HTTP bind port (default 7742).
    pub port: u16,
    /// Optional user-attached public HTTPS URL (e.g. permanent ngrok free domain, Cloudflare Tunnel,
    /// Tailscale Funnel, or reverse proxy forwarding to local `port`).
    pub public_url: String,
    /// Optional self-hosted relay base URL (e.g. `https://mcp.yourdomain.com`).
    pub relay_base_url: String,
    /// Whether the MCP server should auto-start when Studio launches.
    pub enabled: bool,
    /// Path where this identity file is stored outside app-private data.
    #[serde(skip)]
    pub vault_file_path: String,
}

impl Default for McpDeviceIdentity {
    fn default() -> Self {
        Self {
            device_id: generate_device_id(),
            bearer_token: generate_hex_token(32),
            port: DEFAULT_MCP_PORT,
            public_url: String::new(),
            relay_base_url: String::new(),
            enabled: true,
            vault_file_path: String::new(),
        }
    }
}

impl McpDeviceIdentity {
    /// Permanent direct LAN/local MCP endpoint URL for this device.
    pub fn permanent_local_url(&self, lan_ip: &str) -> String {
        let host = if lan_ip.trim().is_empty() {
            "127.0.0.1"
        } else {
            lan_ip.trim()
        };
        format!(
            "http://{}:{}/mcp/{}?token={}",
            host, self.port, self.device_id, self.bearer_token
        )
    }

    /// Permanent public HTTPS MCP endpoint URL via a user-attached tunnel/domain
    /// (ngrok static domain, Cloudflare Tunnel, Tailscale Funnel, or reverse proxy).
    pub fn permanent_public_url(&self) -> Option<String> {
        let base = normalize_public_base_url(&self.public_url);
        if base.is_empty() {
            return None;
        }
        Some(format!(
            "{}/mcp/{}?token={}",
            base, self.device_id, self.bearer_token
        ))
    }

    /// Effective relay base URL: prefers user-configured `relay_base_url`,
    /// falling back to `DEFAULT_PUBLIC_RELAY_URL` if baked into the build.
    pub fn effective_relay_base_url(&self) -> String {
        let user_base = normalize_public_base_url(&self.relay_base_url);
        if !user_base.is_empty() {
            return user_base;
        }
        normalize_public_base_url(DEFAULT_PUBLIC_RELAY_URL)
    }

    /// Permanent public MCP endpoint URL through the Cloudflare Worker or self-hosted relay.
    pub fn permanent_relay_url(&self) -> Option<String> {
        let base = self.effective_relay_base_url();
        if base.is_empty() {
            return None;
        }
        Some(format!(
            "{}/mcp/{}?token={}",
            base, self.device_id, self.bearer_token
        ))
    }

    /// Primary permanent MCP URL (prefers attached public HTTPS link, then self-hosted relay, then LAN).
    pub fn primary_permanent_url(&self, lan_ip: &str) -> String {
        self.permanent_public_url()
            .or_else(|| self.permanent_relay_url())
            .unwrap_or_else(|| self.permanent_local_url(lan_ip))
    }

    /// Ready-to-paste Claude Desktop / MCP client JSON config snippet.
    pub fn claude_config_json(&self, lan_ip: &str) -> String {
        let url = self.primary_permanent_url(lan_ip);
        serde_json::to_string_pretty(&json!({
            "mcpServers": {
                "bludos-bitten-engine": {
                    "type": "http",
                    "url": url,
                    "headers": {
                        "Authorization": format!("Bearer {}", self.bearer_token)
                    }
                }
            }
        }))
        .unwrap_or_default()
    }
}

/// Normalizes a user-supplied public tunnel or relay base URL (ngrok free domain, Cloudflare
/// Tunnel, Tailscale Funnel, custom reverse proxy, etc.).
///
/// - Trims whitespace and trailing slashes.
/// - Strips accidental `/mcp/...` or `?query` suffixes so `/mcp/<device_id>` is never duplicated.
/// - Automatically prepends `https://` when no scheme is provided, and upgrades `http://` to
///   `https://` for non-local public hostnames.
pub fn normalize_public_base_url(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return String::new();
    }
    if let Some((before_q, _)) = s.split_once('?') {
        s = before_q.trim().to_string();
    }
    let has_scheme = s.starts_with("https://") || s.starts_with("http://");
    if !has_scheme {
        s = format!("https://{s}");
    } else if let Some(rest) = s.strip_prefix("http://") {
        let host = rest.split('/').next().unwrap_or("").to_ascii_lowercase();
        let host_no_port = host.split(':').next().unwrap_or("");
        let is_local = host_no_port == "localhost"
            || host_no_port == "127.0.0.1"
            || host_no_port == "[::1]"
            || host_no_port.starts_with("10.")
            || host_no_port.starts_with("192.168.")
            || host_no_port
                .strip_prefix("172.")
                .and_then(|r| r.split('.').next())
                .and_then(|o| o.parse::<u8>().ok())
                .is_some_and(|o| (16..=31).contains(&o));
        if !is_local {
            s = format!("https://{rest}");
        }
    }
    if let Some(scheme_end) = s.find("://") {
        let after_scheme = &s[scheme_end + 3..];
        if let Some(mcp_pos) = after_scheme.find("/mcp/") {
            s.truncate(scheme_end + 3 + mcp_pos);
        } else if let Some(stripped) = s.strip_suffix("/mcp") {
            s = stripped.to_string();
        }
    }
    s.trim_end_matches('/').to_string()
}

/// Loads or creates the permanent per-device MCP identity inside `vault_dir` (outside app data).
pub fn load_or_create_device_identity(vault_dir: &Path) -> Result<McpDeviceIdentity, String> {
    std::fs::create_dir_all(vault_dir)
        .map_err(|e| format!("Failed to create MCP identity vault dir: {e}"))?;
    let path = vault_dir.join(IDENTITY_FILENAME);
    if path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut id) = serde_json::from_str::<McpDeviceIdentity>(&raw) {
                if !id.device_id.trim().is_empty() && !id.bearer_token.trim().is_empty() {
                    if id.port == 0 {
                        id.port = DEFAULT_MCP_PORT;
                    }
                    id.vault_file_path = path.to_string_lossy().to_string();
                    return Ok(id);
                }
            }
        }
    }
    let mut id = McpDeviceIdentity::default();
    id.vault_file_path = path.to_string_lossy().to_string();
    save_device_identity(vault_dir, &id)?;
    Ok(id)
}

/// Saves the permanent per-device MCP identity atomically with restricted permissions.
pub fn save_device_identity(vault_dir: &Path, identity: &McpDeviceIdentity) -> Result<PathBuf, String> {
    std::fs::create_dir_all(vault_dir)
        .map_err(|e| format!("Failed to create MCP identity vault dir: {e}"))?;
    let path = vault_dir.join(IDENTITY_FILENAME);
    let tmp = vault_dir.join(format!("{IDENTITY_FILENAME}.tmp"));
    let payload = serde_json::to_string_pretty(identity)
        .map_err(|e| format!("Failed to serialize MCP identity: {e}"))?;
    std::fs::write(&tmp, payload.as_bytes())
        .map_err(|e| format!("Failed to write MCP identity temp file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("Failed to commit MCP identity file: {e}"))?;
    Ok(path)
}

/// Rotates only the secret bearer token while keeping the permanent `device_id` unchanged.
pub fn rotate_device_token(vault_dir: &Path, identity: &mut McpDeviceIdentity) -> Result<PathBuf, String> {
    identity.bearer_token = generate_hex_token(32);
    let path = save_device_identity(vault_dir, identity)?;
    identity.vault_file_path = path.to_string_lossy().to_string();
    Ok(path)
}

/// Detects the device's local LAN IPv4 address without sending any network packets.
pub fn detect_local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.is_empty() && ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn fill_os_random(out: &mut [u8]) {
    #[cfg(unix)]
    {
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(out).is_ok() {
                return;
            }
        }
    }
    // Fallback deterministic entropy mixer if /dev/urandom is unavailable.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut x = nanos ^ (std::process::id() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    for b in out.iter_mut() {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        *b = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8;
    }
}

fn generate_hex_token(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    fill_os_random(&mut bytes);
    let mut s = String::with_capacity(num_bytes * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn generate_device_id() -> String {
    format!("bbe-{}", generate_hex_token(6))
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

// ============================================================================
// Real-Time Engine Bridge Request / Response Channel
// ============================================================================

/// A real-time MCP tool invocation sent from the HTTP/Tunnel worker to the live StudioHost.
pub struct McpToolRequest {
    pub tool_name: String,
    pub arguments: Value,
    pub reply_tx: mpsc::SyncSender<Result<Value, String>>,
}

/// Live runtime telemetry for the Studio UI MCP panel.
#[derive(Clone, Debug, Default)]
pub struct McpServerStats {
    pub running: bool,
    pub bound_port: u16,
    pub lan_ip: String,
    pub total_requests: u64,
    pub last_tool: String,
    pub last_error: Option<String>,
    pub relay_connected: bool,
    pub relay_quota_used: u64,
    pub relay_quota_limit: u64,
}

/// Complete MCP tool catalog exposed to Claude / MCP clients.
pub fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "get_engine_status",
            "description": "Get live BludosBittenEngine status: active project, active scene, FPS, Vulkan backend, workspace tab, playtest state, node count, and permanent MCP link.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_projects",
            "description": "List all projects stored on this device.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_project_files",
            "description": "Recursively list all files inside the active project with relative paths and byte sizes.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "read_project_file",
            "description": "Read a text/script/json/shader file inside the active project.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Relative path inside the active project" } },
                "required": ["path"]
            }
        },
        {
            "name": "write_project_file",
            "description": "Create or overwrite a text/script/json/shader file inside the active project in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }
        },
        {
            "name": "delete_project_file",
            "description": "Delete a file inside the active project.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        },
        {
            "name": "verify_project_files",
            "description": "Verify all files in the active project: compiles & typechecks every .bb script with exact line/column diagnostics and checks that all referenced meshes, textures, UI PNGs, and audio files exist.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "get_scene_tree",
            "description": "Return the full live scene node hierarchy (IDs, names, kinds, parent_id, visibility, transforms, attached scripts).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "get_node",
            "description": "Return the complete JSON representation of all properties on a specific scene node.",
            "inputSchema": {
                "type": "object",
                "properties": { "node_id": { "type": "integer" } },
                "required": ["node_id"]
            }
        },
        {
            "name": "create_node",
            "description": "Create any 3D, 2D, Light, Camera, Audio, Particle, or Game UI node in the live scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "description": "NodeKind name e.g. Cube, Sphere, Plane, Camera, PointLight, SpotLight, UiTextView, UiTextButton, UiImageView, UiImageButton, UiProgressBar, UiSlider, UiToggle, UiPanel, UiJoyStick" },
                    "name": { "type": "string" },
                    "parent_id": { "type": "integer" },
                    "position": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }
                },
                "required": ["kind"]
            }
        },
        {
            "name": "delete_node",
            "description": "Delete a node and its children from the live scene.",
            "inputSchema": {
                "type": "object",
                "properties": { "node_id": { "type": "integer" } },
                "required": ["node_id"]
            }
        },
        {
            "name": "duplicate_node",
            "description": "Duplicate an existing node in the live scene.",
            "inputSchema": {
                "type": "object",
                "properties": { "node_id": { "type": "integer" } },
                "required": ["node_id"]
            }
        },
        {
            "name": "select_node",
            "description": "Select a node in the Studio Explorer and Inspector in real time.",
            "inputSchema": {
                "type": "object",
                "properties": { "node_id": { "type": "integer" } },
                "required": ["node_id"]
            }
        },
        {
            "name": "set_node_transform",
            "description": "Update position, rotation_deg, scale, visibility, or name of a node in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "name": { "type": "string" },
                    "visible": { "type": "boolean" },
                    "position": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "rotation_deg": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "scale": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "set_camera_properties",
            "description": "Update Camera3D properties in real time (fov_deg, near_clip, far_clip, orthographic, ortho_size, is_active, priority, clear_color).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "fov_deg": { "type": "number" },
                    "near_clip": { "type": "number" },
                    "far_clip": { "type": "number" },
                    "orthographic": { "type": "boolean" },
                    "ortho_size": { "type": "number" },
                    "is_active": { "type": "boolean" },
                    "priority": { "type": "integer" },
                    "clear_color": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "set_material_properties",
            "description": "Update PBR material properties on any 3D node in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "color": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "metallic": { "type": "number" },
                    "roughness": { "type": "number" },
                    "emissive_color": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "emissive_strength": { "type": "number" },
                    "albedo_texture": { "type": "string" }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "set_ui_properties",
            "description": "Update any Game UI node property in real time (text, image_path, progress, checked, pos_x, pos_y, width, height, bg_color, text_color, anim_kind, anim_duration, anim_looping, anim_auto_play).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "text": { "type": "string" },
                    "image_path": { "type": "string" },
                    "progress": { "type": "number" },
                    "checked": { "type": "boolean" },
                    "pos_x": { "type": "number" },
                    "pos_y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "bg_color": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "text_color": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "anim_kind": { "type": "string" },
                    "anim_duration": { "type": "number" },
                    "anim_looping": { "type": "boolean" },
                    "anim_auto_play": { "type": "boolean" }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "patch_node_json",
            "description": "Deep-merge an arbitrary JSON object into any SceneNode so literally every property on every node type can be updated in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "patch": { "type": "object" }
                },
                "required": ["node_id", "patch"]
            }
        },
        {
            "name": "validate_bb_script",
            "description": "Compile and typecheck a .bb script (either inline source or relative project file path) and return exact diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "path": { "type": "string" }
                }
            }
        },
        {
            "name": "attach_script_to_node",
            "description": "Attach a .bb script file to a scene node in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "script_path": { "type": "string" }
                },
                "required": ["node_id", "script_path"]
            }
        },
        {
            "name": "set_workspace_mode",
            "description": "Switch the active Studio tab (home, ui, game, shader, script) and optional fullscreen toggle.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab": { "type": "string", "enum": ["home", "ui", "game", "shader", "script"] },
                    "fullscreen": { "type": "boolean" }
                },
                "required": ["tab"]
            }
        },
        {
            "name": "control_playtest",
            "description": "Start, pause, resume, or stop Playtest in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["start", "stop", "pause", "resume"] }
                },
                "required": ["action"]
            }
        },
        {
            "name": "get_console_logs",
            "description": "Read recent Studio console logs and .bb runtime diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": { "limit": { "type": "integer" } }
            }
        },
        {
            "name": "get_signing_key_info",
            "description": "Inspect public-only APK signing key metadata for the active project (never exposes private key).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "save_scene",
            "description": "Save the active scene immediately to disk.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "get_engine_docs",
            "description": "Get complete BludosBittenEngine documentation including the full .bb script language specification, all ~110 built-in host functions, NodeKinds, model importing, and real-time animation guides.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "enum": ["all", "bb_script", "nodes", "animation", "workflow"] }
                }
            }
        },
        {
            "name": "import_asset_base64",
            "description": "Upload any binary asset (.glb, .gltf, .obj, .fbx, .png, .jpg, .wav, .ogg, .bbpak) directly as base64 into the active project. Set auto_import_model=true for 3D models to immediately parse meshes/textures/skeletons/animations and spawn them into the live scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative destination path inside active project, e.g. models/monster.glb or textures/btn.png" },
                    "base64_data": { "type": "string", "description": "Base64-encoded file bytes" },
                    "auto_import_model": { "type": "boolean", "description": "If true and path is a 3D model (.glb/.gltf/.obj/.fbx), immediately run the full engine model importer and spawn into the live scene" }
                },
                "required": ["path", "base64_data"]
            }
        },
        {
            "name": "import_3d_model",
            "description": "Run BludosBittenEngine's full 3D model importer on a .glb/.gltf/.obj/.fbx file in the active project (or copy from an absolute path into models/) to extract PBR textures, Skeleton3D/Bone3D, AnimationPlayer clips, and spawn nodes into the live scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative path inside project (e.g. models/hero.glb) or absolute path on device" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "get_import_status",
            "description": "Check live progress of an active or recently finished 3D model import job.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "create_animation_clip",
            "description": "Enable AnimationPlayer on a node and create (or select) a named keyframe animation clip in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer", "description": "Node ID that owns the AnimationPlayer" },
                    "clip_name": { "type": "string" },
                    "duration_secs": { "type": "number" },
                    "fps": { "type": "integer" },
                    "looping": { "type": "boolean" }
                },
                "required": ["node_id", "clip_name"]
            }
        },
        {
            "name": "add_animation_keyframe",
            "description": "Add or update a keyframe (position, rotation_deg, scale, easing) for a target node on an animation clip track and refresh the live pose.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "player_node_id": { "type": "integer" },
                    "clip_name": { "type": "string" },
                    "target_node_id": { "type": "integer", "description": "Scene node to animate (defaults to player_node_id)" },
                    "frame": { "type": "integer" },
                    "position": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "rotation_deg": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "scale": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "easing": { "type": "string", "enum": ["Linear", "EaseIn", "EaseOut", "EaseInOut", "Step"] }
                },
                "required": ["player_node_id", "clip_name", "frame"]
            }
        },
        {
            "name": "play_animation",
            "description": "Play an animation clip live in the Studio viewport in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "player_node_id": { "type": "integer" },
                    "clip_name": { "type": "string" },
                    "speed": { "type": "number" },
                    "looping": { "type": "boolean" }
                },
                "required": ["player_node_id"]
            }
        },
        {
            "name": "stop_animation",
            "description": "Stop/pause live animation playback.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "scrub_animation",
            "description": "Jump to an exact frame or time_secs on an AnimationPlayer, evaluate and apply the pose immediately to the live scene, and return the resulting node transforms.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "player_node_id": { "type": "integer" },
                    "clip_name": { "type": "string" },
                    "frame": { "type": "number" },
                    "time_secs": { "type": "number" }
                },
                "required": ["player_node_id"]
            }
        },
        {
            "name": "get_animation_state",
            "description": "Inspect all clips, tracks, keyframe counts, active clip, current frame, and playing state on an AnimationPlayer node.",
            "inputSchema": {
                "type": "object",
                "properties": { "player_node_id": { "type": "integer" } }
            }
        },
        {
            "name": "observe_live_scene",
            "description": "Watch the running engine in real time: returns active camera pose & FOV, every node's live transform/visibility, UI node values/animations, animation playback frame, playtest state, FPS, and recent console output.",
            "inputSchema": {
                "type": "object",
                "properties": { "log_limit": { "type": "integer" } }
            }
        },
        {
            "name": "step_and_observe",
            "description": "Advance live animation playback or playtest forward by N frames and return sampled node transforms, animation frame, and any new console output so the AI can watch motion & scripts work in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["animation", "playtest"] },
                    "frames": { "type": "integer", "description": "Number of frames to advance (1..120, default 10)" },
                    "player_node_id": { "type": "integer" },
                    "watch_node_ids": { "type": "array", "items": { "type": "integer" } }
                },
                "required": ["mode"]
            }
        },
        {
            "name": "manage_project_scene",
            "description": "Create or open a project, or list/switch scenes in the active project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create_project", "open_project", "list_scenes", "switch_scene"] },
                    "name": { "type": "string" },
                    "template": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "set_light_and_environment",
            "description": "Update Light properties (color, intensity, range, cast_shadows) on a light node in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "color": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "intensity": { "type": "number" },
                    "range": { "type": "number" },
                    "cast_shadows": { "type": "boolean" }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "set_environment_world",
            "description": "Inspect or deep-merge any scene EnvironmentSettings (sky, sun, fog, ambient) and PostProcessSettings (bloom, exposure, vignette, tone-mapping, color grading) in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "environment_patch": { "type": "object" },
                    "post_process_patch": { "type": "object" }
                }
            }
        },
        {
            "name": "set_physics_and_collider",
            "description": "Configure Rigidbody physics, Collider shape/trigger, or CharacterBody3D movement on any node in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "integer" },
                    "physics_patch": { "type": "object" },
                    "collider_patch": { "type": "object" },
                    "has_character_body": { "type": "boolean" },
                    "character_body_patch": { "type": "object" }
                },
                "required": ["node_id"]
            }
        },
        {
            "name": "shader_code",
            "description": "Read or write a shader file (.wgsl/.glsl/.shader) inside the active project in real time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["read", "write"] },
                    "path": { "type": "string", "description": "Relative shader path e.g. shaders/custom.wgsl" },
                    "source": { "type": "string" }
                },
                "required": ["action", "path"]
            }
        },
        {
            "name": "export_project_apk",
            "description": "Export the active project as a .bbpak or signed Android APK (APK Sig v2 using the project's permanent external ECDSA P-256 signing key) directly over MCP.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["bbpak", "android_apk"] }
                }
            }
        }
    ])
}

/// Deep-merges JSON `patch` into `target` in place (used by `patch_node_json`).
pub fn deep_merge_json(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t_map), Value::Object(p_map)) => {
            for (k, v) in p_map {
                deep_merge_json(t_map.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (t, p) => {
            *t = p.clone();
        }
    }
}

/// Pure-Rust RFC 4648 base64 decoder (ignores ASCII whitespace and optional `data:...;base64,` prefix).
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    let payload = if let Some((_, rhs)) = trimmed.split_once(";base64,") {
        rhs
    } else {
        trimmed
    };
    let mut out = Vec::with_capacity((payload.len() * 3) / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in payload.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(format!("Invalid base64 byte: 0x{b:02x}")),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Handles a single MCP JSON-RPC 2.0 request object, dispatching `tools/call` over `req_tx`.
pub fn handle_mcp_jsonrpc(
    body: &Value,
    req_tx: &mpsc::Sender<McpToolRequest>,
    last_tool_out: &Arc<Mutex<String>>,
    req_counter: &Arc<AtomicU64>,
) -> Option<Value> {
    let id = body.get("id").cloned();
    let method = body.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = body.get("params").cloned().unwrap_or(Value::Null);

    // JSON-RPC notifications (no `id`) receive no response body.
    if method.starts_with("notifications/") && id.is_none() {
        return None;
    }

    let id_val = id.unwrap_or(Value::Null);
    req_counter.fetch_add(1, Ordering::Relaxed);

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "BludosBittenEngine",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": crate::mcp_docs::MCP_INITIALIZE_INSTRUCTIONS
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "tools": mcp_tool_definitions()
            }
        })),
        "resources/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "resources": [
                    {
                        "uri": "bbe://scene/tree",
                        "name": "Active Scene Tree",
                        "mimeType": "application/json",
                        "description": "Live hierarchy and transforms of all nodes in the active scene"
                    },
                    {
                        "uri": "bbe://project/files",
                        "name": "Active Project Files",
                        "mimeType": "application/json",
                        "description": "All files inside the active project directory"
                    },
                    {
                        "uri": "bbe://engine/status",
                        "name": "Engine Status",
                        "mimeType": "application/json",
                        "description": "Live FPS, Vulkan backend, workspace mode, and active project status"
                    },
                    {
                        "uri": "bbe://docs/bb-script-reference",
                        "name": ".bb Script Language Complete Reference",
                        "mimeType": "text/markdown",
                        "description": "Full .bb language syntax, types (f64/i32/bool/str), all lifecycle & UI hooks, and all ~110 built-in host functions"
                    },
                    {
                        "uri": "bbe://docs/node-kinds-and-properties",
                        "name": "NodeKinds & Live Property Editing Guide",
                        "mimeType": "text/markdown",
                        "description": "Every 3D/2D/UI/Light/Camera/FX NodeKind and how to inspect/patch any property in real time"
                    },
                    {
                        "uri": "bbe://docs/animation-and-import-guide",
                        "name": "3D Model Import & Real-Time Animation Guide",
                        "mimeType": "text/markdown",
                        "description": "How to upload/import .glb/.gltf/.obj/.fbx/.png/.wav assets, create keyframe clips, play/scrub animations, and watch live telemetry"
                    },
                    {
                        "uri": "bbe://docs/mcp-workflow",
                        "name": "Recommended Real-Time AI Workflow",
                        "mimeType": "text/markdown",
                        "description": "End-to-end verification, live playtest observation, and saving workflow"
                    }
                ]
            }
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(|u| u.as_str()).unwrap_or("");
            let static_doc = match uri {
                "bbe://docs/bb-script-reference" => Some(crate::mcp_docs::DOC_BB_SCRIPT_REFERENCE),
                "bbe://docs/node-kinds-and-properties" => Some(crate::mcp_docs::DOC_NODES_AND_PROPERTIES),
                "bbe://docs/animation-and-import-guide" => Some(crate::mcp_docs::DOC_ANIMATION_AND_IMPORT),
                "bbe://docs/mcp-workflow" => Some(crate::mcp_docs::DOC_MCP_WORKFLOW),
                _ => None,
            };
            if let Some(doc_text) = static_doc {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": doc_text
                        }]
                    }
                }));
            }
            let tool_name = match uri {
                "bbe://scene/tree" => "get_scene_tree",
                "bbe://project/files" => "list_project_files",
                "bbe://engine/status" => "get_engine_status",
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id_val,
                        "error": { "code": -32602, "message": format!("Unknown resource URI: {uri}") }
                    }));
                }
            };
            match dispatch_tool_sync(req_tx, tool_name, json!({})) {
                Ok(val) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&val).unwrap_or_default()
                        }]
                    }
                })),
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "error": { "code": -32000, "message": err }
                })),
            }
        }
        "tools/call" => {
            let tool_name = params
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            if let Ok(mut lt) = last_tool_out.lock() {
                *lt = tool_name.clone();
            }
            if tool_name == "get_engine_docs" {
                let topic = arguments.get("topic").and_then(|v| v.as_str()).unwrap_or("all");
                let (resolved, markdown) = crate::mcp_docs::get_doc_by_topic(topic);
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": format!("<!-- topic: {resolved} -->
{markdown}")
                        }],
                        "isError": false
                    }
                }));
            }
            match dispatch_tool_sync(req_tx, &tool_name, arguments) {
                Ok(val) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&val).unwrap_or_default()
                        }],
                        "isError": false
                    }
                })),
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": err
                        }],
                        "isError": true
                    }
                })),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        })),
    }
}

fn dispatch_tool_sync(
    req_tx: &mpsc::Sender<McpToolRequest>,
    tool_name: &str,
    arguments: Value,
) -> Result<Value, String> {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    req_tx
        .send(McpToolRequest {
            tool_name: tool_name.to_string(),
            arguments,
            reply_tx,
        })
        .map_err(|_| "Studio host bridge disconnected".to_string())?;
    reply_rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| format!("Timed out waiting for Studio host to execute `{tool_name}`"))?
}

// ============================================================================
// Embedded Pure-Rust HTTP + SSE MCP Server & Optional Self-Hosted Relay Worker
// ============================================================================

struct ActiveRelayBridge {
    shutdown: Arc<AtomicBool>,
    identity: Arc<Mutex<McpDeviceIdentity>>,
    relay_connected: Arc<AtomicBool>,
    relay_quota_used: Arc<AtomicU64>,
    relay_quota_limit: Arc<AtomicU64>,
    bound_port: u16,
}

static ACTIVE_RELAY_BRIDGE: std::sync::OnceLock<Mutex<Option<ActiveRelayBridge>>> =
    std::sync::OnceLock::new();

/// Returns JSON config for native platform HTTPS relay workers (e.g. Android `McpRelayClient.kt`).
pub fn active_relay_config_json() -> String {
    let lock = ACTIVE_RELAY_BRIDGE.get_or_init(|| Mutex::new(None));
    let guard = match lock.lock() {
        Ok(g) => g,
        Err(_) => return String::new(),
    };
    let Some(b) = guard.as_ref() else {
        return String::new();
    };
    let id = b.identity.lock().map(|g| g.clone()).unwrap_or_default();
    json!({
        "running": !b.shutdown.load(Ordering::Relaxed),
        "relay_base_url": id.effective_relay_base_url(),
        "device_id": id.device_id,
        "bearer_token": id.bearer_token,
        "bound_port": b.bound_port,
    })
    .to_string()
}

/// Reports live relay connection & daily `[LIMITED]` quota headers from a native platform worker.
pub fn report_external_relay_status(connected: bool, quota_used: u64, quota_limit: u64) {
    let lock = ACTIVE_RELAY_BRIDGE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some(b) = guard.as_ref() {
            b.relay_connected.store(connected, Ordering::Relaxed);
            if quota_limit > 0 {
                b.relay_quota_used.store(quota_used, Ordering::Relaxed);
                b.relay_quota_limit.store(quota_limit, Ordering::Relaxed);
            }
        }
    }
}

/// Handle to the live background MCP server thread(s).
pub struct McpServerHandle {
    shutdown: Arc<AtomicBool>,
    identity: Arc<Mutex<McpDeviceIdentity>>,
    req_counter: Arc<AtomicU64>,
    last_tool: Arc<Mutex<String>>,
    last_error: Arc<Mutex<Option<String>>>,
    relay_connected: Arc<AtomicBool>,
    relay_quota_used: Arc<AtomicU64>,
    relay_quota_limit: Arc<AtomicU64>,
    bound_port: u16,
    lan_ip: String,
    pub rx: mpsc::Receiver<McpToolRequest>,
}

impl McpServerHandle {
    /// Starts the embedded MCP HTTP/SSE server bound to `0.0.0.0:<identity.port>` (falls back to
    /// an ephemeral port if the default port is already in use).
    pub fn start(identity: McpDeviceIdentity) -> Result<Self, String> {
        let desired_port = if identity.port == 0 {
            DEFAULT_MCP_PORT
        } else {
            identity.port
        };
        let listener = TcpListener::bind(("0.0.0.0", desired_port))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|e| format!("Failed to bind MCP HTTP server: {e}"))?;
        let bound_port = listener
            .local_addr()
            .map(|a| a.port())
            .unwrap_or(desired_port);
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed to configure MCP listener: {e}"))?;

        let lan_ip = detect_local_lan_ip();
        let (tx, rx) = mpsc::channel::<McpToolRequest>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shared_id = Arc::new(Mutex::new(identity));
        let req_counter = Arc::new(AtomicU64::new(0));
        let last_tool = Arc::new(Mutex::new(String::new()));
        let last_error = Arc::new(Mutex::new(None));
        let relay_connected = Arc::new(AtomicBool::new(false));
        let relay_quota_used = Arc::new(AtomicU64::new(0));
        let relay_quota_limit = Arc::new(AtomicU64::new(0));

        // 1. Local / LAN HTTP + SSE server thread
        {
            let shutdown_c = Arc::clone(&shutdown);
            let id_c = Arc::clone(&shared_id);
            let tx_c = tx.clone();
            let counter_c = Arc::clone(&req_counter);
            let last_tool_c = Arc::clone(&last_tool);
            let last_err_c = Arc::clone(&last_error);
            thread::Builder::new()
                .name("bbe-mcp-http".to_string())
                .spawn(move || {
                    while !shutdown_c.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((stream, _peer)) => {
                                let id_h = Arc::clone(&id_c);
                                let tx_h = tx_c.clone();
                                let cnt_h = Arc::clone(&counter_c);
                                let lt_h = Arc::clone(&last_tool_c);
                                let shut_h = Arc::clone(&shutdown_c);
                                let _ = thread::Builder::new()
                                    .name("bbe-mcp-conn".to_string())
                                    .spawn(move || {
                                        let _ = handle_http_connection(
                                            stream, &id_h, &tx_h, &lt_h, &cnt_h, &shut_h,
                                        );
                                    });
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(20));
                            }
                            Err(e) => {
                                if let Ok(mut le) = last_err_c.lock() {
                                    *le = Some(format!("MCP accept error: {e}"));
                                }
                                thread::sleep(Duration::from_millis(100));
                            }
                        }
                    }
                })
                .map_err(|e| format!("Failed to spawn MCP HTTP thread: {e}"))?;
        }

        // 2. Self-hosted reverse-tunnel worker (zero Cloudflare; activates only when relay_base_url is set)
        {
            let shutdown_c = Arc::clone(&shutdown);
            let id_c = Arc::clone(&shared_id);
            let tx_c = tx;
            let counter_c = Arc::clone(&req_counter);
            let last_tool_c = Arc::clone(&last_tool);
            let relay_conn_c = Arc::clone(&relay_connected);
            let quota_used_c = Arc::clone(&relay_quota_used);
            let quota_limit_c = Arc::clone(&relay_quota_limit);
            let _ = thread::Builder::new()
                .name("bbe-mcp-relay-client".to_string())
                .spawn(move || {
                    run_self_hosted_relay_loop(
                        &shutdown_c,
                        &id_c,
                        &tx_c,
                        &last_tool_c,
                        &counter_c,
                        &relay_conn_c,
                        &quota_used_c,
                        &quota_limit_c,
                    );
                });
        }

        if let Ok(mut slot) = ACTIVE_RELAY_BRIDGE.get_or_init(|| Mutex::new(None)).lock() {
            *slot = Some(ActiveRelayBridge {
                shutdown: Arc::clone(&shutdown),
                identity: Arc::clone(&shared_id),
                relay_connected: Arc::clone(&relay_connected),
                relay_quota_used: Arc::clone(&relay_quota_used),
                relay_quota_limit: Arc::clone(&relay_quota_limit),
                bound_port,
            });
        }

        Ok(Self {
            shutdown,
            identity: shared_id,
            req_counter,
            last_tool,
            last_error,
            relay_connected,
            relay_quota_used,
            relay_quota_limit,
            bound_port,
            lan_ip,
            rx,
        })
    }

    pub fn update_identity(&self, identity: McpDeviceIdentity) {
        if let Ok(mut guard) = self.identity.lock() {
            *guard = identity;
        }
    }

    pub fn current_identity(&self) -> McpDeviceIdentity {
        self.identity.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Directly evaluates a JSON-RPC payload string against the live engine channel.
    /// Used by native platform HTTPS relay workers (e.g. Android HttpsURLConnection).
    pub fn dispatch_jsonrpc_sync(&self, payload_json: &str) -> Option<String> {
        let val: Value = serde_json::from_str(payload_json).ok()?;
        let id = self.current_identity();
        // Forward via local loopback endpoint to reuse the exact live tx channel
        let addr = format!("127.0.0.1:{}", self.bound_port);
        let path = format!("/mcp/{}", id.device_id);
        let body = val.to_string();
        match http_plain_request(&addr, "POST", &path, &id.bearer_token, Some(&body), 20) {
            Ok((200, resp, _)) if !resp.trim().is_empty() => Some(resp),
            _ => None,
        }
    }

    /// Lock-free atomic change token `(total_requests, relay_connected, running, quota_used, quota_limit)`
    /// so the render loop skips mutex locks & String clones on frames where MCP state did not change.
    pub fn stats_snapshot_key(&self) -> (u64, bool, bool, u64, u64) {
        (
            self.req_counter.load(Ordering::Relaxed),
            self.relay_connected.load(Ordering::Relaxed),
            !self.shutdown.load(Ordering::Relaxed),
            self.relay_quota_used.load(Ordering::Relaxed),
            self.relay_quota_limit.load(Ordering::Relaxed),
        )
    }

    pub fn stats(&self) -> McpServerStats {
        McpServerStats {
            running: !self.shutdown.load(Ordering::Relaxed),
            bound_port: self.bound_port,
            lan_ip: self.lan_ip.clone(),
            total_requests: self.req_counter.load(Ordering::Relaxed),
            last_tool: self.last_tool.lock().map(|s| s.clone()).unwrap_or_default(),
            last_error: self.last_error.lock().ok().and_then(|s| s.clone()),
            relay_connected: self.relay_connected.load(Ordering::Relaxed),
            relay_quota_used: self.relay_quota_used.load(Ordering::Relaxed),
            relay_quota_limit: self.relay_quota_limit.load(Ordering::Relaxed),
        }
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

impl Drop for McpServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn parse_query_params(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

fn handle_http_connection(
    mut stream: TcpStream,
    identity: &Arc<Mutex<McpDeviceIdentity>>,
    req_tx: &mpsc::Sender<McpToolRequest>,
    last_tool: &Arc<Mutex<String>>,
    req_counter: &Arc<AtomicU64>,
    shutdown: &Arc<AtomicBool>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_http_response(&mut stream, 400, "application/json", r#"{"error":"bad request"}"#);
    }
    let method = parts[0];
    let raw_target = parts[1];
    let (path, query_str) = raw_target
        .split_once('?')
        .unwrap_or((raw_target, ""));
    let query = parse_query_params(query_str);

    let mut headers = HashMap::new();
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
        return write_http_response_with_session(&mut stream, 204, "text/plain", "", None);
    }

    let id_snapshot = identity
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let expected_prefix = format!("/mcp/{}", id_snapshot.device_id);
    if path == "/health" {
        let info = json!({
            "server": "BludosBittenEngine MCP",
            "device_id": id_snapshot.device_id,
            "protocol": "2025-03-26",
            "status": "ok"
        });
        return write_http_response_with_session(&mut stream, 200, "application/json", &info.to_string(), None);
    }

    if !path.starts_with(&expected_prefix) {
        return write_http_response_with_session(&mut stream, 404, "application/json", r#"{"error":"unknown device endpoint"}"#, None);
    }

    if method == "HEAD" && path == expected_prefix {
        return write_http_response_with_session(
            &mut stream,
            200,
            "application/json",
            "",
            Some(&id_snapshot.device_id),
        );
    }

    // Authenticate via Authorization: Bearer <token> OR ?token=<token>
    let auth_token = headers
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(|s| s.trim().to_string())
        .or_else(|| query.get("token").cloned())
        .unwrap_or_default();
    let authed = constant_time_eq(&auth_token, &id_snapshot.bearer_token);

    // Unauthenticated health probe on GET /mcp/<device_id> (non-SSE) returns JSON status
    let accepts_sse = headers
        .get("accept")
        .map(|a| a.to_ascii_lowercase().contains("text/event-stream"))
        .unwrap_or(false);
    if method == "GET" && path == expected_prefix && !accepts_sse {
        let info = json!({
            "server": "BludosBittenEngine MCP",
            "device_id": id_snapshot.device_id,
            "protocol": "2025-03-26",
            "status": "ok"
        });
        return write_http_response_with_session(
            &mut stream,
            200,
            "application/json",
            &info.to_string(),
            Some(&id_snapshot.device_id),
        );
    }

    if !authed {
        return write_http_response_with_session(&mut stream, 401, "application/json", r#"{"error":"unauthorized"}"#, None);
    }

    // Streamable HTTP 2025-03-26 session close (`DELETE /mcp/<device_id>`)
    if method == "DELETE" && path == expected_prefix {
        return write_http_response_with_session(
            &mut stream,
            204,
            "text/plain",
            "",
            Some(&id_snapshot.device_id),
        );
    }

    // Streamable HTTP 2025-03-26 SSE channel (`GET /mcp/<device_id>` with Accept: text/event-stream)
    // AND Legacy SSE stream endpoint (`GET /mcp/<device_id>/sse`)
    let sse_path = format!("{expected_prefix}/sse");
    if method == "GET" && (path == sse_path || (path == expected_prefix && accepts_sse)) {
        let is_legacy = path == sse_path;
        let session_id = &id_snapshot.device_id;
        let mut hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nMcp-Session-Id: {session_id}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: Mcp-Session-Id\r\n\r\n"
        );
        if is_legacy {
            let msg_endpoint = format!("{expected_prefix}/messages?token={}", id_snapshot.bearer_token);
            hdr.push_str(&format!("event: endpoint\ndata: {msg_endpoint}\n\n"));
        } else {
            hdr.push_str(": connected\n\n");
        }
        stream.write_all(hdr.as_bytes())?;
        stream.flush()?;
        while !shutdown.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_secs(15));
            if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                break;
            }
        }
        return Ok(());
    }

    // Streamable HTTP (`POST /mcp/<device_id>`) & Legacy SSE messages (`POST /mcp/<device_id>/messages`)
    let msg_path = format!("{expected_prefix}/messages");
    if method == "POST" && (path == expected_prefix || path == msg_path) {
        let is_chunked = headers
            .get("transfer-encoding")
            .map(|v| v.to_ascii_lowercase().contains("chunked"))
            .unwrap_or(false);
        let body_bytes = if is_chunked {
            read_chunked_body(&mut reader, 8 * 1024 * 1024)?
        } else {
            let content_len: usize = headers
                .get("content-length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
                .min(8 * 1024 * 1024);
            let mut buf = vec![0u8; content_len];
            if content_len > 0 {
                reader.read_exact(&mut buf)?;
            }
            buf
        };
        let body_val: Value = match serde_json::from_slice(&body_bytes) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                return write_http_response_with_session(
                    &mut stream,
                    400,
                    "application/json",
                    &err_resp.to_string(),
                    Some(&id_snapshot.device_id),
                );
            }
        };
        if let Some(arr) = body_val.as_array() {
            let mut replies = Vec::with_capacity(arr.len());
            for item in arr {
                if let Some(r) = handle_mcp_jsonrpc(item, req_tx, last_tool, req_counter) {
                    replies.push(r);
                }
            }
            if replies.is_empty() {
                return write_http_response_with_session(
                    &mut stream,
                    202,
                    "application/json",
                    "",
                    Some(&id_snapshot.device_id),
                );
            }
            return write_http_response_with_session(
                &mut stream,
                200,
                "application/json",
                &Value::Array(replies).to_string(),
                Some(&id_snapshot.device_id),
            );
        }
        if let Some(resp_val) = handle_mcp_jsonrpc(&body_val, req_tx, last_tool, req_counter) {
            return write_http_response_with_session(
                &mut stream,
                200,
                "application/json",
                &resp_val.to_string(),
                Some(&id_snapshot.device_id),
            );
        } else {
            return write_http_response_with_session(
                &mut stream,
                202,
                "application/json",
                "",
                Some(&id_snapshot.device_id),
            );
        }
    }

    write_http_response_with_session(&mut stream, 405, "application/json", r#"{"error":"method not allowed"}"#, None)
}

fn read_chunked_body<R: BufRead>(reader: &mut R, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        if reader.read_line(&mut size_line)? == 0 {
            break;
        }
        let hex_part = size_line
            .trim()
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let chunk_size = usize::from_str_radix(hex_part, 16).unwrap_or(0);
        if chunk_size == 0 {
            let mut trailer = String::new();
            let _ = reader.read_line(&mut trailer);
            break;
        }
        if out.len().saturating_add(chunk_size) > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "chunked body exceeds 8 MiB limit",
            ));
        }
        let start = out.len();
        out.resize(start + chunk_size, 0);
        reader.read_exact(&mut out[start..])?;
        let mut crlf = [0u8; 2];
        let _ = reader.read_exact(&mut crlf);
    }
    Ok(out)
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    write_http_response_with_session(stream, status, content_type, body, None)
}

fn write_http_response_with_session(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
    session_id: Option<&str>,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let session_hdr = match session_id {
        Some(sid) if !sid.is_empty() => format!("Mcp-Session-Id: {sid}\r\n"),
        _ => String::new(),
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{session_hdr}Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, DELETE, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, Accept, Mcp-Session-Id, MCP-Protocol-Version, ngrok-skip-browser-warning\r\nAccess-Control-Expose-Headers: Mcp-Session-Id\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}

/// Reverse-tunnel client for Cloudflare Worker (`workers/bbe-mcp-relay`) or self-hosted relay.
/// Connects over HTTP or HTTPS when `relay_base_url` or `DEFAULT_PUBLIC_RELAY_URL` is configured,
/// and tracks universal daily `[LIMITED]` quota headers (`X-BBE-Quota-Used` / `X-BBE-Quota-Limit`).
fn run_self_hosted_relay_loop(
    shutdown: &Arc<AtomicBool>,
    identity: &Arc<Mutex<McpDeviceIdentity>>,
    req_tx: &mpsc::Sender<McpToolRequest>,
    last_tool: &Arc<Mutex<String>>,
    req_counter: &Arc<AtomicU64>,
    relay_connected: &Arc<AtomicBool>,
    relay_quota_used: &Arc<AtomicU64>,
    relay_quota_limit: &Arc<AtomicU64>,
) {
    while !shutdown.load(Ordering::Relaxed) {
        let id_snap = identity.lock().map(|g| g.clone()).unwrap_or_default();
        let base = id_snap.effective_relay_base_url();
        if cfg!(target_os = "android") && base.starts_with("https://") {
            // Handled natively on Android by McpRelayClient.kt (HttpsURLConnection, zero curl/Termux).
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        if base.is_empty() || (!base.starts_with("http://") && !base.starts_with("https://")) {
            relay_connected.store(false, Ordering::Relaxed);
            relay_quota_used.store(0, Ordering::Relaxed);
            relay_quota_limit.store(0, Ordering::Relaxed);
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        let poll_path = format!("/tunnel/poll/{}", id_snap.device_id);
        let poll_res = relay_http_request(&base, "GET", &poll_path, &id_snap.bearer_token, None, 25);
        match poll_res {
            Ok((200, body, quota)) if !body.trim().is_empty() => {
                relay_connected.store(true, Ordering::Relaxed);
                if let Some((used, limit)) = quota {
                    relay_quota_used.store(used, Ordering::Relaxed);
                    relay_quota_limit.store(limit, Ordering::Relaxed);
                }
                if let Ok(envelope) = serde_json::from_str::<Value>(&body) {
                    let req_id = envelope
                        .get("request_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let payload = envelope.get("payload").cloned().unwrap_or(Value::Null);
                    let reply = handle_mcp_jsonrpc(&payload, req_tx, last_tool, req_counter)
                        .unwrap_or_else(|| json!({}));
                    if !req_id.is_empty() {
                        let reply_path = format!("/tunnel/reply/{req_id}");
                        if let Ok((_, _, Some((used, limit)))) = relay_http_request(
                            &base,
                            "POST",
                            &reply_path,
                            &id_snap.bearer_token,
                            Some(&reply.to_string()),
                            10,
                        ) {
                            relay_quota_used.store(used, Ordering::Relaxed);
                            relay_quota_limit.store(limit, Ordering::Relaxed);
                        }
                    }
                }
            }
            Ok((204, _, quota)) => {
                relay_connected.store(true, Ordering::Relaxed);
                if let Some((used, limit)) = quota {
                    relay_quota_used.store(used, Ordering::Relaxed);
                    relay_quota_limit.store(limit, Ordering::Relaxed);
                }
            }
            Ok((429, _, quota)) => {
                relay_connected.store(false, Ordering::Relaxed);
                if let Some((used, limit)) = quota {
                    relay_quota_used.store(used, Ordering::Relaxed);
                    relay_quota_limit.store(limit, Ordering::Relaxed);
                }
                thread::sleep(Duration::from_secs(15));
            }
            _ => {
                relay_connected.store(false, Ordering::Relaxed);
                thread::sleep(Duration::from_secs(3));
            }
        }
    }
    relay_connected.store(false, Ordering::Relaxed);
}

/// Parses `X-BBE-Quota-Used` and `X-BBE-Quota-Limit` from raw HTTP response headers.
pub fn parse_quota_headers(head: &str) -> Option<(u64, u64)> {
    let mut used: Option<u64> = None;
    let mut limit: Option<u64> = None;
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("x-bbe-quota-used") {
                used = v.trim().parse::<u64>().ok();
            } else if key.eq_ignore_ascii_case("x-bbe-quota-limit") {
                limit = v.trim().parse::<u64>().ok();
            }
        }
    }
    match (used, limit) {
        (Some(u), Some(l)) if l > 0 => Some((u, l)),
        _ => None,
    }
}

fn split_http_head_body(raw: &str) -> (&str, &str) {
    if let Some((h, b)) = raw.split_once("\r\n\r\n") {
        (h, b)
    } else if let Some((h, b)) = raw.split_once("\n\n") {
        (h, b)
    } else {
        (raw, "")
    }
}

fn relay_http_request(
    base_url: &str,
    method: &str,
    path: &str,
    bearer_token: &str,
    body: Option<&str>,
    timeout_secs: u64,
) -> std::io::Result<(u16, String, Option<(u64, u64)>)> {
    if let Some(rest) = base_url.strip_prefix("http://") {
        let host_port = rest.split('/').next().unwrap_or("");
        let base_path = rest.strip_prefix(host_port).unwrap_or("");
        let addr = if host_port.contains(':') {
            host_port.to_string()
        } else {
            format!("{host_port}:80")
        };
        let full_path = format!("{base_path}{path}");
        return http_plain_request(&addr, method, &full_path, bearer_token, body, timeout_secs);
    }
    if base_url.starts_with("https://") {
        let full_url = format!("{base_url}{path}");
        let mut cmd = std::process::Command::new("curl");
        cmd.arg("-sS")
            .arg("-i")
            .arg("--max-time")
            .arg(timeout_secs.to_string())
            .arg("-X")
            .arg(method)
            .arg("-H")
            .arg(format!("Authorization: Bearer {bearer_token}"))
            .arg("-H")
            .arg("Content-Type: application/json")
            .arg("-w")
            .arg("\n%{http_code}");
        if let Some(b) = body {
            cmd.arg("--data-raw").arg(b);
        }
        cmd.arg(&full_url);
        let output = cmd.output()?;
        if !output.status.success() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let (raw_http, code_str) = text.rsplit_once('\n').unwrap_or(("", text.trim()));
        let status = code_str.trim().parse::<u16>().unwrap_or(500);
        // Handle optional `HTTP/1.1 100 Continue` prefix before final headers
        let mut rest = raw_http;
        let (mut head, mut resp_body) = split_http_head_body(rest);
        while head.starts_with("HTTP/") && head.lines().next().unwrap_or("").contains(" 100 ") {
            rest = resp_body;
            let pair = split_http_head_body(rest);
            head = pair.0;
            resp_body = pair.1;
        }
        let quota = parse_quota_headers(head);
        return Ok((status, resp_body.to_string(), quota));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "relay URL must start with http:// or https://",
    ))
}

fn http_plain_request(
    addr: &str,
    method: &str,
    path: &str,
    bearer_token: &str,
    body: Option<&str>,
    timeout_secs: u64,
) -> std::io::Result<(u16, String, Option<(u64, u64)>)> {
    let mut stream = TcpStream::connect(addr)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let body_str = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Authorization: Bearer {bearer_token}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body_str}",
        body_str.len()
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;
    let (head, resp_body) = split_http_head_body(&raw);
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(500);
    let quota = parse_quota_headers(head);
    Ok((status, resp_body.to_string(), quota))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permanent_device_identity_persists_outside_app_data_and_rotates_token() {
        let vault = std::env::temp_dir().join(format!(
            "bbe_mcp_vault_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut id1 = load_or_create_device_identity(&vault).expect("create identity");
        assert!(id1.device_id.starts_with("bbe-"));
        assert_eq!(id1.bearer_token.len(), 64);

        let id2 = load_or_create_device_identity(&vault).expect("reload identity");
        assert_eq!(id1.device_id, id2.device_id);
        assert_eq!(id1.bearer_token, id2.bearer_token);

        let old_token = id1.bearer_token.clone();
        rotate_device_token(&vault, &mut id1).expect("rotate token");
        assert_eq!(id1.device_id, id2.device_id, "device_id must remain permanent");
        assert_ne!(id1.bearer_token, old_token, "bearer token must rotate");

        let url = id1.permanent_local_url("192.168.1.42");
        assert!(url.starts_with("http://192.168.1.42:7742/mcp/bbe-"));
        let _ = std::fs::remove_dir_all(&vault);
    }

    #[test]
    fn mcp_http_server_handles_initialize_tools_list_and_realtime_tool_call() {
        let mut id = McpDeviceIdentity::default();
        id.port = 0; // ephemeral port for test
        let server = McpServerHandle::start(id.clone()).expect("start mcp server");
        let port = server.bound_port;

        let addr = format!("127.0.0.1:{port}");
        let path = format!("/mcp/{}", id.device_id);
        let token = id.bearer_token.clone();

        let client_handle = thread::spawn(move || {
            // 1. Unauthorized request must be rejected with 401
            let (st_unauth, _, _) = http_plain_request(
                &addr,
                "POST",
                &path,
                "wrong_token",
                Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
                5,
            )
            .expect("unauth req");
            assert_eq!(st_unauth, 401);

            // 2. Initialize handshake
            let (st_init, body_init, _) = http_plain_request(
                &addr,
                "POST",
                &path,
                &token,
                Some(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
                5,
            )
            .expect("init req");
            assert_eq!(st_init, 200);
            let init_val: Value = serde_json::from_str(&body_init).unwrap();
            assert_eq!(init_val["result"]["serverInfo"]["name"], "BludosBittenEngine");

            // 3. tools/list
            let (st_list, body_list, _) = http_plain_request(
                &addr,
                "POST",
                &path,
                &token,
                Some(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
                5,
            )
            .expect("list req");
            assert_eq!(st_list, 200);
            let list_val: Value = serde_json::from_str(&body_list).unwrap();
            assert!(list_val["result"]["tools"].as_array().unwrap().len() >= 20);

            // 4. Real-time tools/call
            let (st_call, body_call, _) = http_plain_request(
                &addr,
                "POST",
                &path,
                &token,
                Some(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_engine_status","arguments":{}}}"#),
                5,
            )
            .expect("call req");
            assert_eq!(st_call, 200);
            let call_val: Value = serde_json::from_str(&body_call).unwrap();
            assert_eq!(call_val["result"]["isError"], false);
            assert!(call_val["result"]["content"][0]["text"].as_str().unwrap().contains("\"fps\": 60"));
        });

        let req = server
            .rx
            .recv_timeout(Duration::from_secs(5))
            .expect("receive realtime tool request");
        assert_eq!(req.tool_name, "get_engine_status");
        let _ = req.reply_tx.send(Ok(json!({ "fps": 60, "nodes": 5 })));

        client_handle.join().expect("client assertions passed");
    }

    #[test]
    fn mcp_streamable_http_supports_chunked_post_head_delete_and_session_header() {
        let mut id = McpDeviceIdentity::default();
        id.port = 0;
        let server = McpServerHandle::start(id.clone()).expect("start mcp server");
        let port = server.bound_port;
        let addr = format!("127.0.0.1:{port}");
        let path = format!("/mcp/{}", id.device_id);

        // 1. Chunked POST ping
        let mut s = TcpStream::connect(&addr).expect("connect");
        let payload = r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
        let chunked = format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{:x}\r\n{payload}\r\n0\r\n\r\n",
            id.bearer_token,
            payload.len()
        );
        s.write_all(chunked.as_bytes()).unwrap();
        let mut raw = String::new();
        s.read_to_string(&mut raw).unwrap();
        assert!(raw.starts_with("HTTP/1.1 200 OK"), "unexpected chunked resp: {raw}");
        assert!(raw.contains(&format!("Mcp-Session-Id: {}", id.device_id)));
        assert!(raw.contains(r#""id":7"#));

        // 2. HEAD probe
        let (st_head, _, _) = http_plain_request(&addr, "HEAD", &path, "", None, 5).unwrap();
        assert_eq!(st_head, 200);

        // 3. DELETE session
        let (st_del, _, _) = http_plain_request(&addr, "DELETE", &path, &id.bearer_token, None, 5).unwrap();
        assert_eq!(st_del, 204);
        // 4. Verify strict HTTP/1.1 framing (no obs-fold leading spaces before headers or JSON body)
        assert!(!raw.contains("\r\n Content-Type:"), "obs-fold space in headers: {raw}");
        let (_, resp_body) = raw.split_once("\r\n\r\n").expect("http header/body split");
        assert!(resp_body.starts_with('{'), "unexpected leading whitespace before JSON body: {resp_body:?}");
    }

    #[test]
    fn normalize_public_url_and_priority() {
        assert_eq!(
            normalize_public_base_url("my-app.ngrok-free.app/"),
            "https://my-app.ngrok-free.app"
        );
        assert_eq!(
            normalize_public_base_url("http://mcp.example.com/mcp/bbe-123?token=abc"),
            "https://mcp.example.com"
        );
        assert_eq!(
            normalize_public_base_url("https://foo.trycloudflare.com/mcp"),
            "https://foo.trycloudflare.com"
        );
        assert_eq!(
            normalize_public_base_url("http://192.168.1.50:7742/"),
            "http://192.168.1.50:7742"
        );

        let mut id = McpDeviceIdentity::default();
        assert!(id.primary_permanent_url("10.0.0.5").starts_with("http://10.0.0.5:"));
        id.relay_base_url = "https://relay.example.com".to_string();
        assert!(id.primary_permanent_url("10.0.0.5").starts_with("https://relay.example.com/mcp/"));
        id.public_url = "my-static.ngrok-free.app".to_string();
        assert!(id.primary_permanent_url("10.0.0.5").starts_with("https://my-static.ngrok-free.app/mcp/"));
    }

    #[test]
    fn parses_cloudflare_daily_quota_headers() {
        let head = "HTTP/2 204\r\ncontent-type: application/json\r\nX-BBE-Quota-Limited: true\r\nX-BBE-Quota-Used: 1420\r\nX-BBE-Quota-Limit: 100000\r\n";
        assert_eq!(parse_quota_headers(head), Some((1420, 100_000)));
        assert_eq!(parse_quota_headers("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n"), None);
    }
}
