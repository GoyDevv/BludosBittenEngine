/**
 * BludosBittenEngine Universal Public MCP Relay — Cloudflare Worker + Durable Objects
 *
 * Gives every BludosBittenEngine device a permanent public HTTPS MCP URL:
 *   https://<worker>.workers.dev/mcp/<device_id>?token=<bearer_token>
 *
 * Protocol:
 * - External AI Clients (Claude, Cursor, Gemini CLI, etc.):
 *     POST/GET/HEAD/DELETE /mcp/<device_id>?token=<token>
 * - BludosBittenEngine Device Tunnel Client:
 *     GET  /tunnel/poll/<device_id>    (long-polls up to 20s; returns 200 {request_id, payload} or 204)
 *     POST /tunnel/reply/<request_id>  (delivers JSON-RPC response back to waiting AI client)
 * - Universal Daily Quota (Free-tier [LIMITED] meter):
 *     GET  /quota                      (returns { limited, used, limit, remaining, reset_utc })
 *     Every response carries X-BBE-Quota-Limited, X-BBE-Quota-Used, X-BBE-Quota-Limit,
 *     X-BBE-Quota-Remaining, and X-BBE-Quota-Reset headers.
 */

export interface Env {
  DEVICE_TUNNEL: DurableObjectNamespace;
  QUOTA_TRACKER: DurableObjectNamespace;
  DAILY_QUOTA_LIMIT?: string;
}

interface QuotaSnapshot {
  limited: boolean;
  used: number;
  limit: number;
  remaining: number;
  reset_utc: string;
}

const CORS_HEADERS: Record<string, string> = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, DELETE, HEAD, OPTIONS",
  "Access-Control-Allow-Headers":
    "Content-Type, Authorization, Accept, Mcp-Session-Id, MCP-Protocol-Version",
  "Access-Control-Expose-Headers":
    "Mcp-Session-Id, X-BBE-Quota-Limited, X-BBE-Quota-Used, X-BBE-Quota-Limit, X-BBE-Quota-Remaining, X-BBE-Quota-Reset",
};

function quotaHeaders(q: QuotaSnapshot): Record<string, string> {
  return {
    ...CORS_HEADERS,
    "X-BBE-Quota-Limited": q.limited ? "1" : "0",
    "X-BBE-Quota-Used": String(q.used),
    "X-BBE-Quota-Limit": String(q.limit),
    "X-BBE-Quota-Remaining": String(q.remaining),
    "X-BBE-Quota-Reset": q.reset_utc,
  };
}

function jsonResponse(
  data: unknown,
  status: number,
  extraHeaders: Record<string, string> = {},
): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "Content-Type": "application/json",
      ...CORS_HEADERS,
      ...extraHeaders,
    },
  });
}

function extractBearerToken(req: Request, url: URL): string {
  const auth = req.headers.get("Authorization") ?? "";
  if (auth.toLowerCase().startsWith("bearer ")) {
    return auth.slice(7).trim();
  }
  return (url.searchParams.get("token") ?? "").trim();
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }

    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";

    const dailyLimit = Math.max(
      1000,
      Number.parseInt(env.DAILY_QUOTA_LIMIT ?? "100000", 10) || 100000,
    );

    const quotaStub = env.QUOTA_TRACKER.get(
      env.QUOTA_TRACKER.idFromName("global-daily-quota"),
    );

    if (path === "/" || path === "/health") {
      const q = await readQuota(quotaStub, dailyLimit, false);
      return jsonResponse(
        {
          service: "BludosBittenEngine Public MCP Relay",
          protocol: "2025-03-26",
          status: "ok",
          tier: "LIMITED",
          quota: q,
        },
        200,
        quotaHeaders(q),
      );
    }

    if (path === "/quota") {
      const q = await readQuota(quotaStub, dailyLimit, false);
      return jsonResponse(q, 200, quotaHeaders(q));
    }

    // Increment universal daily counter for active tunnel & MCP requests
    const q = await readQuota(quotaStub, dailyLimit, true);
    if (q.remaining <= 0 && !path.startsWith("/tunnel/reply/")) {
      return jsonResponse(
        {
          error: "daily_public_tunnel_limit_reached",
          message:
            "Free public tunnel daily quota reached. Resets at 00:00 UTC, or attach your own relay/domain.",
          quota: q,
        },
        429,
        quotaHeaders(q),
      );
    }

    // 1. Device long-poll: GET /tunnel/poll/<device_id>
    const pollMatch = path.match(/^\/tunnel\/poll\/([A-Za-z0-9._-]+)$/);
    if (pollMatch && request.method === "GET") {
      const deviceId = pollMatch[1];
      const token = extractBearerToken(request, url);
      if (!token) {
        return jsonResponse({ error: "missing bearer token" }, 401, quotaHeaders(q));
      }
      const stub = env.DEVICE_TUNNEL.get(env.DEVICE_TUNNEL.idFromName(deviceId));
      const doResp = await stub.fetch("https://do.internal/poll", {
        method: "GET",
        headers: { "X-Device-Token": token },
      });
      return attachHeaders(doResp, quotaHeaders(q));
    }

    // 2. Device reply: POST /tunnel/reply/<request_id>
    // request_id format: "<device_id>::<uuid>" so we route straight to the right DO
    const replyMatch = path.match(/^\/tunnel\/reply\/([^/]+)$/);
    if (replyMatch && request.method === "POST") {
      const rawReqId = decodeURIComponent(replyMatch[1]);
      const sep = rawReqId.indexOf("::");
      if (sep <= 0) {
        return jsonResponse({ error: "invalid request_id" }, 400, quotaHeaders(q));
      }
      const deviceId = rawReqId.slice(0, sep);
      const token = extractBearerToken(request, url);
      const stub = env.DEVICE_TUNNEL.get(env.DEVICE_TUNNEL.idFromName(deviceId));
      const doResp = await stub.fetch(
        `https://do.internal/reply?request_id=${encodeURIComponent(rawReqId)}`,
        {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "X-Device-Token": token,
          },
          body: request.body,
        },
      );
      return attachHeaders(doResp, quotaHeaders(q));
    }

    // 3. External AI Client MCP Endpoint: /mcp/<device_id>
    const mcpMatch = path.match(/^\/mcp\/([A-Za-z0-9._-]+)$/);
    if (mcpMatch) {
      const deviceId = mcpMatch[1];
      const token = extractBearerToken(request, url);

      if (request.method === "HEAD") {
        return new Response(null, {
          status: 200,
          headers: { "Mcp-Session-Id": deviceId, ...quotaHeaders(q) },
        });
      }
      if (request.method === "DELETE") {
        return new Response(null, {
          status: 204,
          headers: { "Mcp-Session-Id": deviceId, ...quotaHeaders(q) },
        });
      }
      if (request.method === "GET") {
        return jsonResponse(
          {
            server: "BludosBittenEngine MCP",
            device_id: deviceId,
            protocol: "2025-03-26",
            status: "ok",
            tier: "LIMITED",
            quota: q,
          },
          200,
          { "Mcp-Session-Id": deviceId, ...quotaHeaders(q) },
        );
      }
      if (request.method === "POST") {
        if (!token) {
          return jsonResponse({ error: "unauthorized" }, 401, quotaHeaders(q));
        }
        const stub = env.DEVICE_TUNNEL.get(env.DEVICE_TUNNEL.idFromName(deviceId));
        const doResp = await stub.fetch("https://do.internal/mcp", {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "X-Device-Id": deviceId,
            "X-Device-Token": token,
          },
          body: request.body,
        });
        return attachHeaders(doResp, {
          "Mcp-Session-Id": deviceId,
          ...quotaHeaders(q),
        });
      }
      return jsonResponse({ error: "method not allowed" }, 405, quotaHeaders(q));
    }

    return jsonResponse({ error: "not found" }, 404, quotaHeaders(q));
  },
};

async function readQuota(
  stub: DurableObjectStub,
  limit: number,
  increment: boolean,
): Promise<QuotaSnapshot> {
  const resp = await stub.fetch(
    `https://do.internal/${increment ? "inc" : "get"}?limit=${limit}`,
  );
  return (await resp.json()) as QuotaSnapshot;
}

function attachHeaders(
  resp: Response,
  extra: Record<string, string>,
): Response {
  const headers = new Headers(resp.headers);
  for (const [k, v] of Object.entries(extra)) {
    headers.set(k, v);
  }
  return new Response(resp.body, { status: resp.status, headers });
}

/**
 * Durable Object: Universal Daily Quota Tracker (resets automatically at 00:00 UTC).
 */
export class DailyQuotaTracker {
  private state: DurableObjectState;
  private dayKey = "";
  private count = 0;

  constructor(state: DurableObjectState) {
    this.state = state;
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const limit = Math.max(
      1000,
      Number.parseInt(url.searchParams.get("limit") ?? "100000", 10) || 100000,
    );
    const now = new Date();
    const today = now.toISOString().slice(0, 10); // YYYY-MM-DD UTC

    if (this.dayKey !== today) {
      const storedDay = await this.state.storage.get<string>("day");
      const storedCount = (await this.state.storage.get<number>("count")) ?? 0;
      if (storedDay === today) {
        this.dayKey = today;
        this.count = storedCount;
      } else {
        this.dayKey = today;
        this.count = 0;
        await this.state.storage.put({ day: today, count: 0 });
      }
    }

    if (url.pathname === "/inc") {
      this.count += 1;
      // Persist every 10 increments (or near limit) to minimize storage writes
      if (this.count % 10 === 0 || this.count >= limit - 50) {
        await this.state.storage.put({ day: this.dayKey, count: this.count });
      }
    }

    const tomorrow = new Date(
      Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + 1),
    );
    const remaining = Math.max(0, limit - this.count);
    const snapshot: QuotaSnapshot = {
      limited: true,
      used: this.count,
      limit,
      remaining,
      reset_utc: tomorrow.toISOString(),
    };
    return new Response(JSON.stringify(snapshot), {
      headers: { "Content-Type": "application/json" },
    });
  }
}

interface PendingRpc {
  requestId: string;
  payload: unknown;
  resolve: (body: string) => void;
  timer: ReturnType<typeof setTimeout>;
}

/**
 * Durable Object: Per-Device Reverse Tunnel Rendezvous.
 * Connects an external AI client's POST /mcp/<device_id> to the device's
 * outbound GET /tunnel/poll/<device_id> + POST /tunnel/reply/<request_id>.
 */
export class DeviceTunnel {
  private deviceToken = "";
  private queue: PendingRpc[] = [];
  private inflight = new Map<string, PendingRpc>();
  private waitingPoll: ((envelope: { request_id: string; payload: unknown } | null) => void) | null =
    null;

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const token = request.headers.get("X-Device-Token") ?? "";

    // 1. Device long-poll
    if (url.pathname === "/poll" && request.method === "GET") {
      if (token) {
        this.deviceToken = token;
      }
      if (this.queue.length > 0) {
        const next = this.queue.shift()!;
        this.inflight.set(next.requestId, next);
        return new Response(
          JSON.stringify({ request_id: next.requestId, payload: next.payload }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        );
      }

      // Cancel any superseded poll
      if (this.waitingPoll) {
        this.waitingPoll(null);
        this.waitingPoll = null;
      }

      const envelope = await new Promise<{ request_id: string; payload: unknown } | null>(
        (resolve) => {
          const timer = setTimeout(() => {
            if (this.waitingPoll === onReady) {
              this.waitingPoll = null;
            }
            resolve(null);
          }, 20_000);

          const onReady = (env: { request_id: string; payload: unknown } | null) => {
            clearTimeout(timer);
            resolve(env);
          };
          this.waitingPoll = onReady;
        },
      );

      if (!envelope) {
        return new Response(null, { status: 204 });
      }
      return new Response(JSON.stringify(envelope), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }

    // 2. Device reply
    if (url.pathname === "/reply" && request.method === "POST") {
      if (this.deviceToken && token !== this.deviceToken) {
        return new Response(JSON.stringify({ error: "unauthorized" }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        });
      }
      const reqId = url.searchParams.get("request_id") ?? "";
      const body = await request.text();
      const pending = this.inflight.get(reqId);
      if (pending) {
        clearTimeout(pending.timer);
        this.inflight.delete(reqId);
        pending.resolve(body);
      }
      return new Response(null, { status: 204 });
    }

    // 3. External AI client JSON-RPC POST
    if (url.pathname === "/mcp" && request.method === "POST") {
      if (!this.deviceToken) {
        return new Response(
          JSON.stringify({
            jsonrpc: "2.0",
            error: {
              code: -32001,
              message: "BludosBittenEngine device is offline or not connected to relay.",
            },
          }),
          { status: 503, headers: { "Content-Type": "application/json" } },
        );
      }
      if (token !== this.deviceToken) {
        return new Response(JSON.stringify({ error: "unauthorized" }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        });
      }
      const deviceId = request.headers.get("X-Device-Id") ?? "device";
      let payload: unknown;
      try {
        payload = await request.json();
      } catch {
        return new Response(JSON.stringify({ error: "invalid json" }), {
          status: 400,
          headers: { "Content-Type": "application/json" },
        });
      }

      const requestId = `${deviceId}::${crypto.randomUUID()}`;
      const replyBody = await new Promise<string>((resolve) => {
        const timer = setTimeout(() => {
          this.inflight.delete(requestId);
          this.queue = this.queue.filter((item) => item.requestId !== requestId);
          resolve(
            JSON.stringify({
              jsonrpc: "2.0",
              error: { code: -32002, message: "Device timed out responding to MCP request." },
            }),
          );
        }, 25_000);

        const entry: PendingRpc = { requestId, payload, resolve, timer };
        if (this.waitingPoll) {
          const wake = this.waitingPoll;
          this.waitingPoll = null;
          this.inflight.set(requestId, entry);
          wake({ request_id: requestId, payload });
        } else {
          this.queue.push(entry);
        }
      });

      return new Response(replyBody, {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }

    return new Response("Not found", { status: 404 });
  }
}
