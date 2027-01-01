# BludosBittenEngine Public MCP Relay (Cloudflare Workers Free Tier)

Gives every BludosBittenEngine user a permanent public HTTPS MCP endpoint (`https://<your-worker>.workers.dev/mcp/<device_id>?token=<token>`) with a universal daily `[LIMITED]` quota meter (100,000 free requests/day on Cloudflare Workers Free).

## Deploy in 3 Minutes

```bash
cd workers/bbe-mcp-relay
npm install
npx wrangler login
npx wrangler deploy
```

Wrangler prints your permanent URL, e.g.:
```
https://bbe-mcp-relay.<your-subdomain>.workers.dev
```

Then:
1. Paste that URL into **Studio → MCP Server → Relay & Key** (or set `DEFAULT_PUBLIC_RELAY_URL` in `crates/bbe-engine/src/mcp.rs` so every user gets it out of the box).
2. The Studio UI automatically reads `X-BBE-Quota-Used` and `X-BBE-Quota-Limit` headers and displays the live **`[LIMITED]`** remaining daily usage meter.
