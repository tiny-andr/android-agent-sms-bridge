package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.SmsRow
import org.json.JSONObject
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.URI
import java.security.SecureRandom
import java.security.cert.X509Certificate
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.TrustManager

/**
 * The real [BridgeApi]: a direct port of `windows-rust/src/smsbridge.rs` on the
 * JDK stack (`HttpsURLConnection` + `javax.net.ssl` + `javax.crypto`), because
 * the reader app ships no networking dependency.
 *
 * Security model, identical to the Windows client:
 *  - HTTPS only, never through a proxy (the phone is on the LAN).
 *  - Trust on first use: [probe] reads the certificate the phone presents and
 *    returns its SHA-256; from then on every request verifies that the leaf
 *    certificate's DER hashes to the *same* value. The default CA set is never
 *    consulted, and `HostnameVerifier` accepts everything on purpose — the pin
 *    is the boundary, and it cannot be downgraded by a name mismatch.
 *  - The pin is checked inside the handshake, so a host that swapped its
 *    certificate never receives a pairing code or a token signature.
 *
 * Calls block; callers wrap them in `Dispatchers.IO`.
 *
 * @param timeoutMs connect + read timeout, 12 s like the Windows client.
 * @param clock / nonceSource exist so the unit tests can pin the signature
 *   vector; production code uses the defaults.
 */
class BridgeApiImpl(
    /** Connect + read timeout, 12 s by default like the Windows client. */
    val timeoutMs: Int = BridgeProtocol.DEFAULT_TIMEOUT_MS,
    private val clock: () -> Long = System::currentTimeMillis,
    private val nonceSource: () -> String = { BridgeProtocol.randomNonce() },
) : BridgeApi {

    // ------------------------------------------------------------------ probe

    override fun probe(url: String): ProbeResult {
        val base = BridgeProtocol.normalizeBase(url)
        // Two connections on purpose: the certificate is read on a bare
        // handshake (so a phone whose /v1/health misbehaves still yields a
        // fingerprint) and /v1/health is then fetched trusting anything.
        val der = captureLeafCertificate(base)
        val fingerprint = BridgeProtocol.fingerprintOf(der)
        val health = fetchHealth(base, fingerprint = null, trustAny = true)
        return ProbeResult(
            baseUrl = base,
            fingerprint = fingerprint,
            prettyFingerprint = BridgeProtocol.prettyFingerprint(fingerprint),
            health = health,
        )
    }

    // ------------------------------------------------------------------- pair

    override fun pair(
        url: String,
        code: String,
        name: String,
        expectedFingerprint: String?,
    ): PairCredentials {
        val base = BridgeProtocol.normalizeBase(url)
        val label = name.trim().ifEmpty { BridgeProtocol.DEFAULT_CLIENT_NAME }
        val expected = expectedFingerprint
            ?.takeIf { it.isNotBlank() }
            ?.let { raw ->
                val hex = BridgeProtocol.normalizeFingerprint(raw)
                if (hex.length != 64) {
                    throw BridgeException(BridgeProtocol.CERT_PIN_INVALID, code = BridgeProtocol.CODE_TLS)
                }
                hex
            }

        var presented = ""
        val body = BridgeProtocol.pairBody(code, label)
        val raw = request(
            method = "POST",
            base = base,
            path = "/v1/pair",
            query = "",
            headers = emptyList(),
            body = body,
            // With an expected fingerprint the handshake itself refuses any
            // other certificate, so the code is never written to a stranger.
            fetch = if (expected != null) Fetch.Pinned(expected) else Fetch.Any,
            onCertificate = { der -> presented = BridgeProtocol.fingerprintOf(der) },
        )

        if (raw.status != 200) {
            throw BridgeProtocol.unauthorizedPair(
                BridgeProtocol.fail(raw.status, raw.text, BridgeProtocol.PAIR_FAILED)
            )
        }
        val json = BridgeProtocol.parseObject(raw.text)
            ?: throw BridgeException(BridgeProtocol.NOT_JSON, status = raw.status)
        if (!json.optBoolean("ok", false)) {
            throw BridgeProtocol.fail(raw.status, raw.text, BridgeProtocol.PAIR_FAILED)
        }
        val clientId = json.optString("client_id", "")
        val token = json.optString("token", "")
        if (clientId.isEmpty() || token.isEmpty()) {
            throw BridgeException(BridgeProtocol.PAIR_NO_CREDS, code = BridgeProtocol.CODE_PROTOCOL)
        }
        // Older phone builds decode the body as US-ASCII and echo U+FFFD back.
        // Prefer the echoed name only when it survived the round trip.
        val echoed = json.optString("client_name", "")
        val clientName = if (echoed.isEmpty() || echoed.contains('\uFFFD')) label else echoed
        return PairCredentials(
            clientId = clientId,
            token = token,
            clientName = clientName,
            fingerprint = presented.ifEmpty { expected ?: "" },
        )
    }

    // ----------------------------------------------------------------- health

    override fun health(url: String, fingerprint: String, trustAny: Boolean): HealthInfo =
        fetchHealth(BridgeProtocol.normalizeBase(url), fingerprint, trustAny)

    private fun fetchHealth(base: String, fingerprint: String?, trustAny: Boolean): HealthInfo {
        val fetch = when {
            trustAny -> Fetch.Any
            fingerprint.isNullOrBlank() -> throw BridgeException(
                BridgeProtocol.NOT_PINNED,
                code = BridgeProtocol.CODE_TLS,
            )
            else -> Fetch.Pinned(BridgeProtocol.requireFingerprint(fingerprint))
        }
        val raw = request("GET", base, "/v1/health", "", emptyList(), null, fetch)
        if (raw.status != 200) {
            throw BridgeProtocol.fail(raw.status, raw.text, BridgeProtocol.HEALTH_FAILED)
        }
        val json = BridgeProtocol.parseObject(raw.text)
            ?: throw BridgeException(BridgeProtocol.NOT_JSON, status = raw.status)
        if (!json.optBoolean("ok", false)) {
            throw BridgeProtocol.fail(raw.status, raw.text, BridgeProtocol.HEALTH_FAILED)
        }
        return BridgeProtocol.parseHealth(json, clock())
    }

    // -------------------------------------------------------------------- sms

    override fun sms(
        url: String,
        fingerprint: String,
        creds: BridgeCreds,
        query: SmsQuery,
    ): List<SmsRow> {
        val base = BridgeProtocol.normalizeBase(url)
        val raw = signedCall("GET", base, "/v1/sms", BridgeProtocol.queryOf(query), creds, fingerprint)
        return BridgeProtocol.parseSmsRows(raw)
    }

    override fun whoami(url: String, fingerprint: String, creds: BridgeCreds): String {
        val base = BridgeProtocol.normalizeBase(url)
        val json = signedCall("GET", base, "/v1/whoami", "", creds, fingerprint)
        return json.optString("name", "").ifEmpty { json.optString("client_name", "") }
    }

    override fun revokeSelf(url: String, fingerprint: String, creds: BridgeCreds) {
        val base = BridgeProtocol.normalizeBase(url)
        signedCall("POST", base, "/v1/revoke-self", "", creds, fingerprint)
    }

    // --------------------------------------------------------------- signing

    /** Header names and order the phone's `Auth.kt` expects. */
    private fun signedCall(
        method: String,
        base: String,
        path: String,
        query: String,
        creds: BridgeCreds,
        fingerprint: String,
    ): JSONObject {
        val pinned = BridgeProtocol.requireFingerprint(fingerprint)
        val timestamp = clock().toString()
        val nonce = nonceSource()
        val signature = BridgeProtocol.sign(
            creds.token,
            BridgeProtocol.canonical(method, path, query, timestamp, nonce),
        )
        val headers = listOf(
            "X-Client-Id" to creds.clientId,
            "X-Timestamp" to timestamp,
            "X-Nonce" to nonce,
            "X-Signature" to signature,
        )
        val raw = request(method, base, path, query, headers, null, Fetch.Pinned(pinned))
        val fallback = "请求失败 ($path)"
        if (raw.status != 200) throw BridgeProtocol.fail(raw.status, raw.text, fallback)
        val json = BridgeProtocol.parseObject(raw.text)
            ?: throw BridgeException(BridgeProtocol.NOT_JSON, code = BridgeProtocol.CODE_PROTOCOL, status = raw.status)
        // The phone sets ok=false on application errors; a missing "ok" is
        // tolerated here exactly like the Rust client does.
        if (!json.optBoolean("ok", true)) {
            throw BridgeProtocol.fail(raw.status, raw.text, BridgeProtocol.BAD_RESPONSE)
        }
        return json
    }

    // ------------------------------------------------------------- transport

    private class RawResponse(val status: Int, val text: String)

    /** Which certificates the handshake may accept. */
    private sealed interface Fetch {
        /** TOFU: accept whatever answers and record it. */
        data object Any : Fetch

        /** Only the certificate whose SHA-256 is [hex]. */
        class Pinned(val hex: String) : Fetch
    }

    private fun request(
        method: String,
        base: String,
        path: String,
        query: String,
        headers: List<Pair<String, String>>,
        body: String?,
        fetch: Fetch,
        onCertificate: ((ByteArray) -> Unit)? = null,
    ): RawResponse {
        val url = if (query.isEmpty()) "$base$path" else "$base$path?$query"
        val context = tlsContext(fetch, onCertificate)
        val connection: HttpsURLConnection = try {
            URI.create(url).toURL().openConnection(Proxy.NO_PROXY) as HttpsURLConnection
        } catch (e: Exception) {
            throw BridgeProtocol.transportError(e)
        }
        try {
            connection.sslSocketFactory = context.socketFactory
            // The pin already proves the phone's identity; a name mismatch would
            // only be noise (the phone is a LAN IP with a self-signed cert).
            connection.hostnameVerifier = HostnameVerifier { _, _ -> true }
            connection.connectTimeout = timeoutMs
            connection.readTimeout = timeoutMs
            connection.instanceFollowRedirects = false
            connection.requestMethod = method
            connection.setRequestProperty("Accept", "application/json")
            connection.setRequestProperty("User-Agent", USER_AGENT)
            headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }

            val payload = body?.toByteArray(Charsets.UTF_8)
            if (payload != null) {
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
            // One connection per request, freshly handshaked: the pin is a
            // per-request decision, so a pooled TLS connection established under
            // a different TrustManager must never be reused. It also keeps the
            // JDK from silently retrying a POST (which would burn a pairing code
            // the phone already consumed).
            connection.setRequestProperty("Connection", "close")
            // Handshake (and therefore the certificate check) happens here,
            // before a single byte of [body] can be written.
            connection.connect()

            // Note: the body must NOT be written in streaming mode
            // (`setFixedLengthStreamingMode`). In streaming mode the JDK leaves
            // `errorStream` empty, so a `401 {"ok":false,"error":…}` answer would
            // lose the phone's error code and the UI could only say "HTTP 401".
            if (payload != null) {
                connection.outputStream.use { it.write(payload) }
            }

            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            return RawResponse(status, text)
        } catch (e: Exception) {
            throw BridgeProtocol.transportError(e)
        } finally {
            try {
                connection.disconnect()
            } catch (_: Exception) {
                // Nothing useful to do; the call already succeeded or failed.
            }
        }
    }

    private fun tlsContext(fetch: Fetch, onCertificate: ((ByteArray) -> Unit)?): SSLContext {
        val manager = when (fetch) {
            Fetch.Any -> TrustAnyManager(onCertificate)
            is Fetch.Pinned -> PinnedTrustManager(fetch.hex, onCertificate)
        }
        val context = SSLContext.getInstance("TLS")
        context.init(null, arrayOf<TrustManager>(manager), SecureRandom())
        return context
    }

    /**
     * Reads the leaf certificate on a bare handshake — no HTTP on top, so a
     * phone whose endpoint misbehaves still yields the fingerprint the user
     * needs to compare with the pairing screen.
     */
    private fun captureLeafCertificate(base: String): ByteArray {
        val host = BridgeProtocol.hostOf(base)
        val port = BridgeProtocol.portOf(base)
        val socketFactory = tlsContext(Fetch.Any, null).socketFactory
        var socket: SSLSocket? = null
        try {
            socket = socketFactory.createSocket() as SSLSocket
            socket.connect(InetSocketAddress(host, port), timeoutMs)
            socket.soTimeout = timeoutMs
            socket.startHandshake()
            val leaf = socket.session.peerCertificates.firstOrNull() as? X509Certificate
                ?: throw BridgeException(BridgeProtocol.NO_CERT, code = BridgeProtocol.CODE_TLS)
            return leaf.encoded
        } catch (e: BridgeException) {
            throw e
        } catch (e: Exception) {
            throw BridgeProtocol.transportError(e)
        } finally {
            try {
                socket?.close()
            } catch (_: Exception) {
                // Closing a half-open socket after a handshake failure: ignore.
            }
        }
    }

    private companion object {
        const val USER_AGENT = "SmsBridgeClient-Android/1.0"
    }
}
