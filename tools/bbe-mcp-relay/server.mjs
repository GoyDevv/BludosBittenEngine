// Zero-Cloudflare, zero-dependency public HTTPS MCP Relay for BludosBittenEngine.
// Supports Streamable HTTP (2025-03-26) for Gemini Web, Claude Mobile/Web, Cursor, and Gemini CLI.
// Deploy free on Render, Railway, Fly.io, Koyeb, or any VPS (Node.js >= 18).
import http from "node:http";
import crypto from "node:crypto";

const PORT = Number(process.env.PORT || 8787);
const POLL_TIMEOUT_MS = 25_000;
const REPLY_TIMEOUT_MS = 25_000;

// deviceId -> { queues: Array<Envelope>, waiters: Array<(env) => void> }
const devices = new Map();
// requestId -> { resolve, timer }
const pendingReplies = new Map();

function getDevice(id) {
  let d = devices.get(id);
  if (!d) {
    d = { queue: [], waiters: [] };
    devices.set(id, d);
  }
  return d;
}

function sendJson(res, status, obj, sessionId) {
  const body = obj === null ? "" : JSON.stringify(obj);
  const headers = {
    "Content-Type": "application/json",
    "Content-Length": Buffer.byteLength(body),
    "Access-Control-Allow-Origin": "*",
    "Access-Control-Allow-Methods": "GET, POST, DELETE, HEAD, OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type, Authorization, Accept, Mcp-Session-Id, MCP-Protocol-Version",
    "Access-Control-Expose-Headers": "Mcp-Session-Id",
  };
  if (sessionId) headers["Mcp-Session-Id"] = sessionId;
  res.writeHead(status, headers);
  res.end(body);
}

function readBody(req, limit = 8 * 1024 * 1024) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    req.on("data", (c) => {
      total += c.length;
      if (total > limit) {
        reject(new Error("body too large"));
        req.destroy();
        return;
      }
      chunks.push(c);
    });
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", reject);
  });
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url || "/", `http://${req.headers.host || "localhost"}`);
  const path = url.pathname;

  if (req.method === "OPTIONS") {
    return sendJson(res, 204, null);
  }
  if (path === "/health" || path === "/") {
    return sendJson(res, 200, { service: "bbe-mcp-relay", status: "ok", protocol: "2025-03-26" });
  }

  // Phone outbound tunnel poll: GET /tunnel/poll/<device_id>
  const pollMatch = path.match(/^\/tunnel\/poll\/([^/]+)$/);
  if (req.method === "GET" && pollMatch) {
    const deviceId = decodeURIComponent(pollMatch[1]);
    const dev = getDevice(deviceId);
    if (dev.queue.length > 0) {
      return sendJson(res, 200, dev.queue.shift(), deviceId);
    }
    const timer = setTimeout(() => {
      const idx = dev.waiters.indexOf(onEnvelope);
      if (idx >= 0) dev.waiters.splice(idx, 1);
      sendJson(res, 204, null, deviceId);
    }, POLL_TIMEOUT_MS);
    const onEnvelope = (env) => {
      clearTimeout(timer);
      sendJson(res, 200, env, deviceId);
    };
    dev.waiters.push(onEnvelope);
    req.on("close", () => {
      clearTimeout(timer);
      const idx = dev.waiters.indexOf(onEnvelope);
      if (idx >= 0) dev.waiters.splice(idx, 1);
    });
    return;
  }

  // Phone outbound tunnel reply: POST /tunnel/reply/<request_id>
  const replyMatch = path.match(/^\/tunnel\/reply\/([^/]+)$/);
  if (req.method === "POST" && replyMatch) {
    const requestId = decodeURIComponent(replyMatch[1]);
    const body = await readBody(req).catch(() => "");
    const pending = pendingReplies.get(requestId);
    if (pending) {
      clearTimeout(pending.timer);
      pendingReplies.delete(requestId);
      pending.resolve(body);
    }
    return sendJson(res, 200, { ok: true });
  }

  // Public MCP endpoint: /mcp/<device_id>
  const mcpMatch = path.match(/^\/mcp\/([^/]+)(\/sse|\/messages)?$/);
  if (mcpMatch) {
    const deviceId = decodeURIComponent(mcpMatch[1]);
    if (req.method === "HEAD") {
      return sendJson(res, 200, null, deviceId);
    }
    if (req.method === "DELETE") {
      return sendJson(res, 204, null, deviceId);
    }
    const acceptsSse = String(req.headers["accept"] || "").toLowerCase().includes("text/event-stream");
    if (req.method === "GET" && (mcpMatch[2] === "/sse" || acceptsSse)) {
      res.writeHead(200, {
        "Content-Type": "text/event-stream",
        "Cache-Control": "no-cache",
        Connection: "keep-alive",
        "Mcp-Session-Id": deviceId,
        "Access-Control-Allow-Origin": "*",
        "Access-Control-Expose-Headers": "Mcp-Session-Id",
      });
      if (mcpMatch[2] === "/sse") {
        const tok = url.searchParams.get("token") || "";
        res.write(`event: endpoint\ndata: /mcp/${deviceId}/messages${tok ? `?token=${tok}` : ""}\n\n`);
      } else {
        res.write(": connected\n\n");
      }
      const ka = setInterval(() => res.write(": keepalive\n\n"), 15_000);
      req.on("close", () => clearInterval(ka));
      return;
    }
    if (req.method === "GET") {
      return sendJson(res, 200, { server: "BludosBittenEngine MCP Relay", device_id: deviceId, protocol: "2025-03-26", status: "ok" }, deviceId);
    }
    if (req.method === "POST") {
      const raw = await readBody(req).catch(() => "");
      let payload;
      try {
        payload = JSON.parse(raw);
      } catch (e) {
        return sendJson(res, 400, { jsonrpc: "2.0", id: null, error: { code: -32700, message: String(e) } }, deviceId);
      }
      const requestId = crypto.randomUUID();
      const envelope = { request_id: requestId, payload };
      const dev = getDevice(deviceId);

      const replyPromise = new Promise((resolve) => {
        const timer = setTimeout(() => {
          pendingReplies.delete(requestId);
          resolve(null);
        }, REPLY_TIMEOUT_MS);
        pendingReplies.set(requestId, { resolve, timer });
      });

      if (dev.waiters.length > 0) {
        dev.waiters.shift()(envelope);
      } else {
        dev.queue.push(envelope);
      }

      const replyRaw = await replyPromise;
      if (replyRaw === null) {
        return sendJson(res, 504, { error: "Device offline or did not respond in time" }, deviceId);
      }
      if (!replyRaw.trim() || replyRaw.trim() === "{}") {
        return sendJson(res, 202, null, deviceId);
      }
      res.writeHead(200, {
        "Content-Type": "application/json",
        "Content-Length": Buffer.byteLength(replyRaw),
        "Mcp-Session-Id": deviceId,
        "Access-Control-Allow-Origin": "*",
        "Access-Control-Expose-Headers": "Mcp-Session-Id",
      });
      return res.end(replyRaw);
    }
  }

  sendJson(res, 404, { error: "not found" });
});

server.listen(PORT, "0.0.0.0", () => {
  console.log(`bbe-mcp-relay listening on 0.0.0.0:${PORT}`);
});
