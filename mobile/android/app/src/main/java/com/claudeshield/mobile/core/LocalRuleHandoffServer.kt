package com.claudeshield.mobile.core

import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketTimeoutException
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Ephemeral loopback-only (`127.0.0.1:0`) one-shot HTTP server for handing off generated anti-leak
 * rule bundles directly to locally installed Android proxy clients (`clash://install-config`,
 * `flclash://install-config`, `sing-box://import-remote-profile`, etc.).
 *
 * Security invariants:
 * - Strictly binds to `127.0.0.1` (never LAN/WAN).
 * - Gated by a 128-bit CSPRNG token in the request path.
 * - Serves ONLY `GET` / `HEAD` for the exact published filename; auto-closes after 90s TTL.
 */
object LocalRuleHandoffServer {
    private val secureRandom = SecureRandom()
    private val activeSession = AtomicReference<HandoffSession?>(null)
    private val scheduler: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "cs-rule-handoff-ttl").apply { isDaemon = true }
    }

    private val SAFE_FILENAME_RE = Regex("^[a-zA-Z0-9._-]{1,80}$")

    /** Token paths whose full payload was actually fetched by the proxy client (honest delivery proof). */
    private val deliveredPaths: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** `true` only after a client completed a `GET` of this exact handoff URL. */
    fun isDelivered(handoffUrl: String): Boolean {
        val path = handoffUrl.substringAfter("://").substringAfter('/', "")
        return path.isNotEmpty() && deliveredPaths.contains("/$path")
    }

    fun sanitizeFilename(raw: String): String {
        val trimmed = raw.trim()
        return if (SAFE_FILENAME_RE.matches(trimmed)) trimmed else "claude-shield-rules.txt"
    }

    /**
     * Publishes [content] on an ephemeral `127.0.0.1` HTTP URL valid for [ttlSeconds] (default 90s).
     * Automatically tears down any previous handoff session.
     */
    fun publish(
        filename: String,
        mimeType: String,
        content: String,
        ttlSeconds: Long = 90L,
    ): String {
        stopActive()
        val safeName = sanitizeFilename(filename)
        val token = generateToken()
        val payload = content.toByteArray(Charsets.UTF_8)
        val cleanMime = mimeType.ifBlank { "text/plain; charset=utf-8" }
        val serverSocket = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1")).apply {
            soTimeout = 1_500
        }
        val expectedPath = "/r/$token/$safeName"
        val session = HandoffSession(
            socket = serverSocket,
            expectedPath = expectedPath,
            safeFilename = safeName,
            mimeType = cleanMime,
            payload = payload,
            ttlSeconds = ttlSeconds.coerceIn(10L, 180L),
        )
        activeSession.set(session)
        session.start()
        return "http://127.0.0.1:${serverSocket.localPort}$expectedPath"
    }

    fun stopActive() {
        activeSession.getAndSet(null)?.close()
    }

    internal fun generateToken(): String {
        val bytes = ByteArray(16)
        secureRandom.nextBytes(bytes)
        val sb = StringBuilder(32)
        for (b in bytes) {
            sb.append(String.format("%02x", b))
        }
        return sb.toString()
    }

    private class HandoffSession(
        private val socket: ServerSocket,
        private val expectedPath: String,
        private val safeFilename: String,
        private val mimeType: String,
        private val payload: ByteArray,
        private val ttlSeconds: Long,
    ) {
        private val closed = AtomicBoolean(false)

        fun start() {
            scheduler.schedule({ close() }, ttlSeconds, TimeUnit.SECONDS)
            Thread({ serveLoop() }, "cs-rule-handoff-http").apply {
                isDaemon = true
                start()
            }
        }

        private fun serveLoop() {
            var servedCount = 0
            while (!closed.get() && servedCount < 16) {
                val client = try {
                    socket.accept()
                } catch (_: SocketTimeoutException) {
                    continue
                } catch (_: Throwable) {
                    break
                }
                servedCount++
                try {
                    client.soTimeout = 3_000
                    val reader = BufferedReader(InputStreamReader(client.getInputStream(), Charsets.ISO_8859_1))
                    val requestLine = reader.readLine().orEmpty()
                    // Drain headers up to blank line (bounded)
                    var headerCount = 0
                    while (headerCount < 40) {
                        val line = reader.readLine() ?: break
                        if (line.isEmpty()) break
                        headerCount++
                    }
                    val parts = requestLine.split(' ')
                    val method = parts.getOrNull(0).orEmpty().uppercase()
                    val rawTarget = parts.getOrNull(1).orEmpty().substringBefore('?')
                    val out = client.getOutputStream()
                    when {
                        method != "GET" && method != "HEAD" -> {
                            val err = "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            out.write(err.toByteArray(Charsets.ISO_8859_1))
                        }
                        rawTarget != expectedPath -> {
                            val err = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            out.write(err.toByteArray(Charsets.ISO_8859_1))
                        }
                        else -> {
                            val headers = buildString {
                                append("HTTP/1.1 200 OK\r\n")
                                append("Content-Type: ").append(mimeType).append("\r\n")
                                append("Content-Disposition: attachment; filename=\"").append(safeFilename).append("\"\r\n")
                                append("Content-Length: ").append(payload.size).append("\r\n")
                                append("Cache-Control: no-store\r\n")
                                append("X-Content-Type-Options: nosniff\r\n")
                                append("Connection: close\r\n\r\n")
                            }
                            out.write(headers.toByteArray(Charsets.ISO_8859_1))
                            if (method == "GET") {
                                out.write(payload)
                                out.flush()
                                if (deliveredPaths.size > 32) deliveredPaths.clear()
                                deliveredPaths.add(expectedPath)
                            }
                        }
                    }
                    out.flush()
                } catch (_: Throwable) {
                    // Client disconnected early; ignore cleanly.
                } finally {
                    runCatching { client.close() }
                }
            }
            close()
        }

        fun close() {
            if (closed.compareAndSet(false, true)) {
                runCatching { socket.close() }
            }
        }
    }
}
