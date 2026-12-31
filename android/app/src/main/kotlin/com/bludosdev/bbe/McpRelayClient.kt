package com.bludosdev.bbe

import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.HttpsURLConnection

/**
 * Native Android HTTPS reverse-tunnel client for BludosBittenEngine's Cloudflare Worker MCP relay.
 * Uses Android's built-in HttpsURLConnection (BoringSSL + system CA store) — zero Termux, zero curl.
 *
 * Long-polls `GET <relay_base_url>/tunnel/poll/<device_id>`, forwards incoming JSON-RPC payloads
 * to the local embedded MCP server on `127.0.0.1:<bound_port>`, posts the reply back to
 * `POST <relay_base_url>/tunnel/reply/<request_id>`, and reports live `[LIMITED]` daily quota
 * headers (`X-BBE-Quota-Used`, `X-BBE-Quota-Limit`) back to Studio UI.
 */
object McpRelayClient {
    private val running = AtomicBoolean(false)
    @Volatile
    private var workerThread: Thread? = null

    fun start() {
        if (!running.compareAndSet(false, true)) return
        val t = Thread({ runLoop() }, "bbe-android-mcp-relay")
        t.isDaemon = true
        workerThread = t
        t.start()
    }

    fun stop() {
        running.set(false)
        workerThread?.interrupt()
        workerThread = null
    }

    private fun runLoop() {
        while (running.get()) {
            try {
                val cfgStr = BbeNativeBridge.mcpGetRelayConfigJson()
                if (cfgStr.isNullOrBlank()) {
                    Thread.sleep(2000L)
                    continue
                }
                val cfg = JSONObject(cfgStr)
                val isRunning = cfg.optBoolean("running", false)
                val baseUrl = cfg.optString("relay_base_url", "").trim().trimEnd('/')
                val deviceId = cfg.optString("device_id", "").trim()
                val token = cfg.optString("bearer_token", "").trim()
                val boundPort = cfg.optInt("bound_port", 7742)

                if (!isRunning || !baseUrl.startsWith("https://") || deviceId.isEmpty() || token.isEmpty()) {
                    Thread.sleep(2000L)
                    continue
                }

                val pollRes = httpRequest(
                    urlStr = "$baseUrl/tunnel/poll/$deviceId",
                    method = "GET",
                    bearerToken = token,
                    body = null,
                    readTimeoutMs = 25_000
                )

                val used = pollRes.quotaUsed
                val limit = pollRes.quotaLimit

                when (pollRes.status) {
                    200 -> {
                        BbeNativeBridge.mcpReportRelayStatus(true, used, limit)
                        if (pollRes.body.isNotBlank()) {
                            val env = JSONObject(pollRes.body)
                            val reqId = env.optString("request_id", "")
                            val payload = env.opt("payload")?.toString() ?: "{}"
                            val replyBody = forwardToLocalMcp(boundPort, deviceId, token, payload)
                            if (reqId.isNotEmpty()) {
                                val repRes = httpRequest(
                                    urlStr = "$baseUrl/tunnel/reply/$reqId",
                                    method = "POST",
                                    bearerToken = token,
                                    body = replyBody,
                                    readTimeoutMs = 10_000
                                )
                                if (repRes.quotaLimit > 0L) {
                                    BbeNativeBridge.mcpReportRelayStatus(true, repRes.quotaUsed, repRes.quotaLimit)
                                }
                            }
                        }
                    }
                    204 -> {
                        BbeNativeBridge.mcpReportRelayStatus(true, used, limit)
                    }
                    429 -> {
                        BbeNativeBridge.mcpReportRelayStatus(false, used, limit)
                        Thread.sleep(15_000L)
                    }
                    else -> {
                        BbeNativeBridge.mcpReportRelayStatus(false, used, limit)
                        Thread.sleep(3000L)
                    }
                }
            } catch (_: InterruptedException) {
                break
            } catch (_: Throwable) {
                try {
                    BbeNativeBridge.mcpReportRelayStatus(false, 0L, 0L)
                } catch (_: Throwable) {
                }
                try {
                    Thread.sleep(3000L)
                } catch (_: InterruptedException) {
                    break
                }
            }
        }
    }

    private data class HttpRes(
        val status: Int,
        val body: String,
        val quotaUsed: Long,
        val quotaLimit: Long
    )

    private fun httpRequest(
        urlStr: String,
        method: String,
        bearerToken: String,
        body: String?,
        readTimeoutMs: Int
    ): HttpRes {
        val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 10_000
            readTimeout = readTimeoutMs
            useCaches = false
            setRequestProperty("Authorization", "Bearer $bearerToken")
            setRequestProperty("Content-Type", "application/json")
            if (this is HttpsURLConnection) {
                instanceFollowRedirects = true
            }
            if (body != null) {
                doOutput = true
                val bytes = body.toByteArray(Charsets.UTF_8)
                setFixedLengthStreamingMode(bytes.size)
                outputStream.use { it.write(bytes) }
            }
        }
        return try {
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = if (stream != null) {
                BufferedReader(InputStreamReader(stream, Charsets.UTF_8)).use { it.readText() }
            } else {
                ""
            }
            val qUsed = conn.getHeaderField("X-BBE-Quota-Used")?.trim()?.toLongOrNull() ?: 0L
            val qLimit = conn.getHeaderField("X-BBE-Quota-Limit")?.trim()?.toLongOrNull() ?: 0L
            HttpRes(code, text, qUsed, qLimit)
        } finally {
            conn.disconnect()
        }
    }

    private fun forwardToLocalMcp(port: Int, deviceId: String, token: String, payloadJson: String): String {
        val res = httpRequest(
            urlStr = "http://127.0.0.1:$port/mcp/$deviceId",
            method = "POST",
            bearerToken = token,
            body = payloadJson,
            readTimeoutMs = 20_000
        )
        return if (res.body.isNotBlank()) res.body else "{}"
    }
}
