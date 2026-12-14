package com.tinyandr.smsbridge.client.harness

import org.json.JSONArray
import org.json.JSONObject
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URI
import java.security.SecureRandom
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Base64
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocket

/** One `/v1/sms` row as the fake phone hands it out. */
data class FakeSms(
    val id: Long,
    val address: String,
    val body: String,
    val date: Long,
    val type: String = "inbox",
    val slot: Int = 0,
    val subId: Int = 1,
    val carrier: String = "中国电信",
    val simNumber: String = "+8613800000000",
    val read: Boolean = true,
)

/** One SIM slot in `GET /v1/health`. */
data class FakeSim(val slot: Int, val subId: Int, val carrier: String, val number: String)

/** One request the fake phone actually received, i.e. after TLS succeeded. */
class RecordedRequest(
    val method: String,
    val path: String,
    val rawQuery: String,
    val headers: Map<String, String>,
) {
    @Volatile
    var status: Int = 0

    val clientId: String? get() = headers["x-client-id"]
    val signature: String? get() = headers["x-signature"]
    val nonce: String? get() = headers["x-nonce"]

    /** Parsed raw query, so tests do not depend on parameter order. */
    fun params(): Map<String, String> = Signing.parseQuery(rawQuery)
}

/**
 * In-process HTTPS stand-in for the phone app (`android/app`, see `API.md`).
 *
 * It is intentionally strict rather than a rubber stamp: `/v1/sms`, `/v1/whoami`
 * and `/v1/revoke-self` verify the HMAC-SHA256 signature over the *raw* query
 * string, the ±5 minute clock window and single-use nonces exactly like
 * `BridgeServer.kt` / `Auth.kt` on the phone. That is what makes the integration
 * tests meaningful: a client that signs the decoded instead of the raw query, or
 * reuses a nonce, gets a 401 here.
 *
 * The transport is a plain [SSLServerSocket] plus a hand-rolled HTTP/1.1
 * responder (one request per connection, `Connection: close`). It deliberately
 * avoids `com.sun.net.httpserver`: that package lives in the JDK's
 * `jdk.httpserver` module, which is **not** on an Android unit-test *compile*
 * classpath, so a `HttpsServer` fixture would not even compile here.
 *
 * The certificate comes from [CertFixtures], so the fingerprint the client pins
 * is a real one: `probe` reads it and `pair` refuses a mismatch.
 */
class FakeBridgeServer(
    p12Resource: String = CertFixtures.MAIN_P12,
    var pairCode: String = "123456",
    var model: String = "Pixel 9 (test)",
    var appVersion: String = "1.0.0",
    var battery: Int = 87,
    var verificationCodeBlocked: Boolean = false,
    var sims: List<FakeSim> = listOf(
        FakeSim(0, 1, "中国电信", "+8613800000000"),
        FakeSim(1, 2, "中国联通", ""),
    ),
) : AutoCloseable {

    private class Client(
        val id: String,
        val name: String,
        val token: String,
        @Volatile var revoked: Boolean = false,
    )

    private val keyStore = CertFixtures.loadKeyStore(p12Resource)
    private val executor: ExecutorService = Executors.newFixedThreadPool(4)
    private val serverSocket: ServerSocket

    /** SMS the phone "has in its database". Tests append with [addMessage]. */
    val messages = CopyOnWriteArrayList<FakeSms>()

    /** Every request that reached the HTTP layer, oldest first. */
    val requests = ConcurrentLinkedQueue<RecordedRequest>()

    private val clients = ConcurrentHashMap<String, Client>()
    private val usedNonces = ConcurrentHashMap<String, Long>()
    private val nonceLock = Any()
    private val clientSeq = AtomicInteger(0)

    @Volatile
    private var codeConsumed = false

    @Volatile
    private var closed = false

    val port: Int
    val baseUrl: String

    init {
        val keyManagers = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
            .apply { init(keyStore, CertFixtures.STORE_PASS.toCharArray()) }
        val sslContext = SSLContext.getInstance("TLS").apply {
            init(keyManagers.keyManagers, null, SecureRandom())
        }
        serverSocket = (sslContext.serverSocketFactory
            .createServerSocket(0, 32, InetAddress.getByName("127.0.0.1")) as SSLServerSocket)
            .apply { soTimeout = 0 }
        port = serverSocket.localPort
        baseUrl = "https://127.0.0.1:$port"
        Thread({ acceptLoop() }, "fake-bridge-acceptor").apply {
            isDaemon = true
            start()
        }
    }

    fun addMessage(message: FakeSms): FakeSms {
        messages += message
        return message
    }

    fun addMessages(rows: List<FakeSms>): List<FakeSms> {
        messages += rows
        return rows
    }

    fun requestsTo(path: String): List<RecordedRequest> = requests.filter { it.path == path }

    fun pairAttempts(): Int = requestsTo("/v1/pair").size

    fun revokedCount(): Int = clients.values.count { it.revoked }

    override fun close() {
        closed = true
        try {
            serverSocket.close()
        } catch (_: Exception) {
            // Already closed.
        }
        executor.shutdownNow()
    }

    // ------------------------------------------------------------------ transport

    private fun acceptLoop() {
        while (!closed) {
            val socket = try {
                serverSocket.accept()
            } catch (_: Exception) {
                return
            }
            try {
                executor.execute { serve(socket) }
            } catch (_: Exception) {
                try {
                    socket.close()
                } catch (_: Exception) {
                    // Shutting down.
                }
            }
        }
    }

    private fun serve(socket: Socket) {
        try {
            socket.soTimeout = 10_000
            socket.use { connection ->
                val input = connection.inputStream
                // The TLS handshake happens on the first read; a client that
                // refuses our certificate aborts here and never becomes a request.
                val requestLine = readLine(input) ?: return
                if (requestLine.isBlank()) return
                val parts = requestLine.split(' ')
                if (parts.size < 2) return
                val method = parts[0].uppercase(Locale.ROOT)
                val target = parts[1]
                val headers = readHeaders(input)
                val bodyLength = headers["content-length"]?.toIntOrNull() ?: 0
                val body = if (bodyLength > 0) {
                    val bytes = ByteArray(bodyLength)
                    readFully(input, bytes)
                    String(bytes, Charsets.UTF_8)
                } else {
                    ""
                }

                val uri = URI.create(target)
                val path = uri.path ?: "/"
                val rawQuery = uri.rawQuery ?: ""
                val record = RecordedRequest(method, path, rawQuery, headers)
                requests += record

                val (status, json) = try {
                    route(method, path, rawQuery, headers, body)
                } catch (t: Throwable) {
                    HTTP_INTERNAL_ERROR to error(
                        "internal_error",
                        t.message ?: t.javaClass.simpleName,
                    )
                }
                record.status = status
                writeResponse(connection.getOutputStream(), status, json.toString())
            }
        } catch (_: Exception) {
            // Client hung up, handshake rejected, or socket closed by close().
        } finally {
            try {
                socket.close()
            } catch (_: Exception) {
                // Nothing useful to do.
            }
        }
    }

    private fun readHeaders(input: InputStream): MutableMap<String, String> {
        val headers = LinkedHashMap<String, String>()
        while (true) {
            val line = readLine(input) ?: break
            if (line.isEmpty()) break
            val colon = line.indexOf(':')
            if (colon > 0) {
                headers[line.substring(0, colon).trim().lowercase(Locale.ROOT)] =
                    line.substring(colon + 1).trim()
            }
        }
        return headers
    }

    private fun readLine(input: InputStream): String? {
        val builder = StringBuilder()
        while (true) {
            val byte = input.read()
            if (byte < 0) return if (builder.isEmpty()) null else builder.toString()
            if (byte == '\n'.code) return builder.toString().trimEnd('\r')
            builder.append(byte.toChar())
        }
    }

    private fun readFully(input: InputStream, target: ByteArray) {
        var offset = 0
        while (offset < target.size) {
            val read = input.read(target, offset, target.size - offset)
            if (read < 0) return
            offset += read
        }
    }

    private fun writeResponse(output: OutputStream, status: Int, body: String) {
        val bytes = body.toByteArray(Charsets.UTF_8)
        val head = buildString {
            append("HTTP/1.1 ").append(status).append(' ').append(reason(status)).append("\r\n")
            append("Content-Type: application/json; charset=utf-8\r\n")
            append("Content-Length: ").append(bytes.size).append("\r\n")
            // One request per connection keeps the fixture simple and correct.
            append("Connection: close\r\n\r\n")
        }
        output.write(head.toByteArray(Charsets.US_ASCII))
        output.write(bytes)
        output.flush()
    }

    private fun reason(status: Int): String = when (status) {
        200 -> "OK"
        400 -> "Bad Request"
        401 -> "Unauthorized"
        403 -> "Forbidden"
        404 -> "Not Found"
        429 -> "Too Many Requests"
        else -> "Internal Server Error"
    }

    // ------------------------------------------------------------------- routing

    private fun route(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>,
        body: String,
    ): Pair<Int, JSONObject> = when {
        method == "GET" && path == "/v1/health" -> HTTP_OK to healthJson()
        method == "POST" && path == "/v1/pair" -> pair(body)
        method == "GET" && path == "/v1/sms" ->
            withAuth(method, path, rawQuery, headers) { smsJson(rawQuery) }
        method == "GET" && path == "/v1/whoami" ->
            withAuth(method, path, rawQuery, headers) { whoamiJson(it) }
        method == "POST" && path == "/v1/revoke-self" ->
            withAuth(method, path, rawQuery, headers) { revokeJson(it) }
        else -> HTTP_NOT_FOUND to error("not_found", path)
    }

    private fun withAuth(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>,
        handler: (Client) -> JSONObject,
    ): Pair<Int, JSONObject> {
        val auth = authenticate(method, path, rawQuery, headers)
        val client = auth.first ?: return HTTP_UNAUTHORIZED to error("unauthorized", auth.second)
        return HTTP_OK to handler(client)
    }

    // -------------------------------------------------------------------- public

    private fun healthJson(): JSONObject {
        val simsJson = JSONArray()
        sims.forEach { sim ->
            simsJson.put(
                JSONObject()
                    .put("slot", sim.slot)
                    .put("sub_id", sim.subId)
                    .put("carrier", sim.carrier)
                    .put("number", sim.number)
            )
        }
        return JSONObject()
            .put("ok", true)
            .put("app", "SmsBridge")
            .put("version", appVersion)
            .put("android", "16")
            .put("sdk", 36)
            .put("model", model)
            .put("battery", battery)
            .put("charging", false)
            .put("uptime_s", 1234)
            .put("paired_clients", clients.size)
            .put("pending_events", 0)
            .put("latest_seq", 0)
            .put("server_time", System.currentTimeMillis())
            .put("verification_code_blocked", verificationCodeBlocked)
            .put("sims", simsJson)
    }

    private fun pair(body: String): Pair<Int, JSONObject> {
        val request = try {
            JSONObject(body)
        } catch (_: Throwable) {
            return HTTP_BAD_REQUEST to error("bad_request", "body must be JSON")
        }
        val code = request.optString("code", "")
        val name = request.optString("name", "agent")
        if (code != pairCode || codeConsumed) {
            return HTTP_UNAUTHORIZED to error("pair_failed", "wrong or expired code")
        }
        codeConsumed = true
        val client = Client(
            id = "client-${clientSeq.incrementAndGet()}",
            name = name,
            token = randomToken(),
        )
        clients[client.id] = client
        return HTTP_OK to JSONObject()
            .put("ok", true)
            .put("client_id", client.id)
            .put("client_name", client.name)
            .put("token", client.token)
            .put("note", "store the token on the agent side; the phone never shows it again")
    }

    private fun whoamiJson(client: Client): JSONObject = JSONObject()
        .put("ok", true)
        .put("client_id", client.id)
        .put("name", client.name)
        .put("created_at", 1_760_000_000_000L)
        .put("last_active_at", System.currentTimeMillis())
        .put("request_count", requestsTo("/v1/whoami").size)
        .put("phone_model", model)

    private fun revokeJson(client: Client): JSONObject {
        client.revoked = true
        return JSONObject().put("ok", true).put("revoked", client.id)
    }

    // ---------------------------------------------------------------------- sms

    private fun smsJson(rawQuery: String): JSONObject {
        val params = Signing.parseQuery(rawQuery)
        val box = (params["box"] ?: "inbox").lowercase(Locale.ROOT)
        val limit = (params["limit"]?.toIntOrNull() ?: 50).coerceIn(1, 200)
        val offset = (params["offset"]?.toIntOrNull() ?: 0).coerceAtLeast(0)
        val days = params["days"]?.toIntOrNull()
        val sinceId = params["since_id"]?.toLongOrNull()
        val slot = params["slot"]?.toIntOrNull()
        val keyword = params["q"]?.takeIf { it.isNotBlank() }
        val purpose = params["purpose"]?.lowercase(Locale.ROOT)
        val addresses = params["address"]
            ?.split(',')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            .orEmpty()
        val now = System.currentTimeMillis()

        val matched = messages.filter { row ->
            (box == "all" || row.type == box) &&
                (days == null || row.date >= now - days.toLong() * 86_400_000L) &&
                (sinceId == null || row.id > sinceId) &&
                (slot == null || row.slot == slot) &&
                (addresses.isEmpty() || addresses.any { row.address == it || row.address.endsWith(it) }) &&
                (keyword == null || row.body.contains(keyword))
        }.sortedWith(compareByDescending<FakeSms> { it.date }.thenByDescending { it.id })

        // purpose=otp is not exercised by the reader; return nothing rather than
        // pretending to mask bodies.
        val rows = if (purpose == "otp") emptyList() else matched.drop(offset).take(limit)

        val array = JSONArray()
        rows.forEach { row ->
            array.put(
                JSONObject()
                    .put("id", row.id)
                    .put("address", row.address)
                    .put("date", row.date)
                    .put("date_iso", iso(row.date))
                    .put("type", row.type)
                    .put("slot", row.slot)
                    .put("sub_id", row.subId)
                    .put("carrier", row.carrier)
                    .put("sim_number", row.simNumber)
                    .put("read", row.read)
                    .put("body", row.body)
            )
        }

        return JSONObject()
            .put("ok", true)
            .put(
                "query",
                JSONObject()
                    .put("days", days ?: JSONObject.NULL)
                    .put("box", box)
                    .put(
                        "address",
                        if (addresses.isEmpty()) JSONObject.NULL else JSONArray(addresses)
                    )
                    .put("slot", slot ?: JSONObject.NULL)
                    .put("limit", limit)
                    .put("offset", offset)
                    .put("purpose", if (purpose == "otp") "otp" else "full")
            )
            .put("count", array.length())
            .put("messages", array)
    }

    // --------------------------------------------------------------------- auth

    /** @return client → empty reason on success; null → reason on failure. */
    private fun authenticate(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>,
    ): Pair<Client?, String> {
        val clientId = headers["x-client-id"]
        val timestamp = headers["x-timestamp"]
        val nonce = headers["x-nonce"]
        val signature = headers["x-signature"]
        if (clientId.isNullOrEmpty() || timestamp.isNullOrEmpty() ||
            nonce.isNullOrEmpty() || signature.isNullOrEmpty()
        ) {
            return null to "missing signature headers"
        }
        val client = clients[clientId] ?: return null to "unknown client"
        if (client.revoked) return null to "revoked"
        if (timestamp.length != 13) return null to "bad timestamp"
        val timestampMs = timestamp.toLongOrNull() ?: return null to "bad timestamp"
        val skew = System.currentTimeMillis() - timestampMs
        if (skew > WINDOW_MS || skew < -WINDOW_MS) return null to "clock skew"
        if (nonce.length < 16) return null to "nonce too short"
        synchronized(nonceLock) {
            val now = System.currentTimeMillis()
            usedNonces.entries.removeIf { now - it.value > WINDOW_MS }
            if (usedNonces.containsKey(nonce)) return null to "nonce replay"
        }
        val expected = Signing.hmacHex(
            client.token,
            Signing.canonical(method, path, rawQuery, timestampMs, nonce),
        )
        if (!expected.equals(signature, ignoreCase = true)) return null to "bad signature"
        usedNonces[nonce] = System.currentTimeMillis()
        return client to ""
    }

    // --------------------------------------------------------------------- utils

    private fun randomToken(): String {
        val bytes = ByteArray(32).also { SecureRandom().nextBytes(it) }
        return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
    }

    private fun iso(ms: Long): String = ISO.format(Instant.ofEpochMilli(ms))

    private fun error(code: String, message: String): JSONObject = JSONObject()
        .put("ok", false)
        .put("error", JSONObject().put("code", code).put("message", message))

    companion object {
        /** Same ±5 minute window as the phone's `Auth.verify`. */
        const val WINDOW_MS = 5 * 60 * 1000L

        private const val HTTP_OK = 200
        private const val HTTP_BAD_REQUEST = 400
        private const val HTTP_UNAUTHORIZED = 401
        private const val HTTP_NOT_FOUND = 404
        private const val HTTP_INTERNAL_ERROR = 500

        private val ISO: DateTimeFormatter =
            DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss").withZone(ZoneId.systemDefault())
    }
}
