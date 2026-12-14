package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.SimInfo
import com.tinyandr.smsbridge.client.model.SmsRow
import org.json.JSONArray
import org.json.JSONObject
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.Base64
import java.util.Locale
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import javax.net.ssl.X509TrustManager

/**
 * Everything in the client protocol that does not need a socket: address
 * normalisation, percent-encoding, the HMAC canonical string, fingerprints,
 * JSON parsing and error mapping.
 *
 * Ported line by line from `windows-rust/src/smsbridge.rs` so the two clients
 * sign byte-identical requests; the signature covers the raw query string, so a
 * single stray re-encoding would mean a 401 on the phone.
 *
 * Public functions are `internal` on purpose: this is not API for the UI layer,
 * it only exists so the unit tests can pin the wire format down without a server.
 */
internal object BridgeProtocol {

    const val DEFAULT_PORT = 8787
    const val DEFAULT_TIMEOUT_MS = 12000

    // ------------------------------------------------------------- user messages
    //
    // The phone is a LAN device the user can see; every failure has to be
    // actionable in one sentence (the Windows client shows the same text).

    const val ADDRESS_REQUIRED = "请填写手机地址"
    const val ADDRESS_INVALID = "地址格式不正确，例如 https://192.168.1.5:8787"
    const val CERT_CHANGED = "手机证书校验失败：可能重装过 App，请重新配对"
    const val CERT_PIN_INVALID = "证书指纹格式不正确，请重新配对"
    const val NOT_HTTPS = "手机端的服务不是 HTTPS：请把手机 App 更新到 1.0.1 及以上"
    const val TLS_HANDSHAKE = "TLS 握手失败：手机端可能还是只支持 HTTP 的旧版本，请更新 App"
    const val NOT_PINNED = "这台手机的证书还没有被信任：请重新配对，配对时会记录并固定它的证书"
    const val NO_CERT = "手机没有提供 TLS 证书"
    const val TIMEOUT = "手机没有响应（超时）。确认两台手机在同一 Wi-Fi、App 服务已启动、省电模式已关闭"
    const val REFUSED = "连接被拒绝：另一台手机上的短信桥服务可能未启动"
    const val UNREACHABLE = "网络不可达：请确认两台手机在同一局域网"
    const val RESET = "连接被重置：手机端可能被系统冻结"
    const val PAIR_FAILED = "配对失败"
    const val PAIR_CODE = "配对码错误或已过期（5 分钟有效、一次性）"
    const val PAIR_NO_CREDS = "配对响应缺少凭据"
    const val HEALTH_FAILED = "手机端健康检查失败"
    const val BAD_RESPONSE = "手机端返回错误"
    const val NOT_JSON = "手机端返回的响应不是 JSON"

    /** A default label when the user leaves the reader's name empty. */
    const val DEFAULT_CLIENT_NAME = "SMS Bridge Reader"

    // ------------------------------------------------------------------ address

    /**
     * `"192.168.1.5"`, `"http://192.168.1.5:8787/"` → `"https://192.168.1.5:8787"`.
     *
     * http is silently upgraded: the phone never speaks plaintext and
     * `usesCleartextTraffic=false` would refuse it anyway.
     */
    fun normalizeBase(url: String): String {
        var u = url.trim()
        if (u.isEmpty()) throw BridgeException(ADDRESS_REQUIRED)
        if (u.length >= 7 && u.regionMatches(0, "http://", 0, 7, ignoreCase = true)) {
            u = "https://" + u.substring(7)
        }
        if (!u.regionMatches(0, "https://", 0, 8, ignoreCase = true)) {
            u = "https://$u"
        }
        while (u.endsWith("/")) u = u.dropLast(1)

        // Everything after the scheme is authority[/path][?query]; only the
        // authority is kept (the Rust client drops the path the same way).
        val rest = u.substring(8)
        val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#')
        if (authority.isEmpty() || authority.contains('@')) throw BridgeException(ADDRESS_INVALID)

        val host: String
        var port = DEFAULT_PORT
        if (authority.startsWith('[')) {
            val end = authority.indexOf(']')
            if (end < 0) throw BridgeException(ADDRESS_INVALID)
            val bare = authority.substring(1, end)
            if (bare.isEmpty()) throw BridgeException(ADDRESS_INVALID)
            val tail = authority.substring(end + 1)
            if (tail.isNotEmpty()) {
                if (!tail.startsWith(':')) throw BridgeException(ADDRESS_INVALID)
                port = parsePort(tail.substring(1))
            }
            host = "[${bare.lowercase(Locale.ROOT)}]"
        } else {
            val colon = authority.lastIndexOf(':')
            val name = if (colon >= 0) authority.substring(0, colon) else authority
            if (colon >= 0) port = parsePort(authority.substring(colon + 1))
            if (name.isEmpty() || name.contains(':')) throw BridgeException(ADDRESS_INVALID)
            if (name.any { it.isWhitespace() || it == '\\' || it == '"' || it == '<' || it == '>' }) {
                throw BridgeException(ADDRESS_INVALID)
            }
            // DNS is case-insensitive; lowercasing matches what the Rust client
            // stores (url::Url lowercases the host) so records compare equal.
            host = name.lowercase(Locale.ROOT)
        }
        return "https://$host:$port"
    }

    private fun parsePort(raw: String): Int {
        val port = raw.toIntOrNull() ?: throw BridgeException(ADDRESS_INVALID)
        if (port !in 1..65535) throw BridgeException(ADDRESS_INVALID)
        return port
    }

    /** `POST /v1/pair` body — the phone reads exactly `code` and `name`. */
    fun pairBody(code: String, name: String): String = JSONObject()
        .put("code", code.trim())
        .put("name", name.trim().ifEmpty { DEFAULT_CLIENT_NAME })
        .toString()

    /** Host part of a [normalizeBase] result, brackets stripped (usable for DNS). */
    fun hostOf(base: String): String {
        val authority = base.removePrefix("https://").substringBefore('/')
        return if (authority.startsWith('[')) {
            authority.substringAfter('[').substringBefore(']')
        } else {
            authority.substringBeforeLast(':', authority)
        }
    }

    /** Port part of a [normalizeBase] result. */
    fun portOf(base: String): Int {
        val authority = base.removePrefix("https://").substringBefore('/')
        val tail = if (authority.startsWith('[')) authority.substringAfter(']') else authority
        return tail.substringAfterLast(':', "").toIntOrNull() ?: DEFAULT_PORT
    }

    // ------------------------------------------------------------------- query

    /**
     * `application/x-www-form-urlencoded` component encoding, i.e. exactly what
     * `URLSearchParams.toString()` / `encodeURIComponent` produce: alphanumerics
     * and `*-._` stay, space becomes `+`, everything else is `%XX` uppercase.
     *
     * The signature covers the raw query, so this must never drift.
     */
    fun encodeComponent(value: String): String {
        val out = StringBuilder(value.length + 8)
        for (byte in value.toByteArray(Charsets.UTF_8)) {
            val c = byte.toInt() and 0xFF
            when {
                c in 'A'.code..'Z'.code || c in 'a'.code..'z'.code || c in '0'.code..'9'.code ->
                    out.append(c.toChar())
                c == '*'.code || c == '-'.code || c == '.'.code || c == '_'.code -> out.append(c.toChar())
                c == ' '.code -> out.append('+')
                else -> {
                    out.append('%')
                    out.append(HEX_UPPER[c ushr 4])
                    out.append(HEX_UPPER[c and 0x0F])
                }
            }
        }
        return out.toString()
    }

    fun encodeQuery(params: List<Pair<String, String>>): String {
        val out = StringBuilder()
        for ((key, value) in params) {
            if (value.isEmpty()) continue
            if (out.isNotEmpty()) out.append('&')
            out.append(encodeComponent(key)).append('=').append(encodeComponent(value))
        }
        return out.toString()
    }

    /**
     * `GET /v1/sms` query string in the exact order the phone expects. Order is
     * part of the contract, not a style choice.
     */
    fun queryOf(query: SmsQuery): String {
        val params = ArrayList<Pair<String, String>>(9)
        params += "box" to query.box
        params += "limit" to query.limit.toString()
        query.days?.let { params += "days" to it.toString() }
        query.address?.takeIf { it.isNotEmpty() }?.let { params += "address" to it }
        query.slot?.let { params += "slot" to it.toString() }
        if (query.offset != 0) params += "offset" to query.offset.toString()
        query.sinceId?.let { params += "since_id" to it.toString() }
        query.q?.takeIf { it.isNotEmpty() }?.let { params += "q" to it }
        query.purpose?.takeIf { it.isNotEmpty() }?.let { params += "purpose" to it }
        return encodeQuery(params)
    }

    // ----------------------------------------------------------- fingerprints

    /** SHA-256 of a certificate's DER bytes, lowercase hex — the pinned value. */
    fun fingerprintOf(der: ByteArray): String =
        hexLower(MessageDigest.getInstance("SHA-256").digest(der))

    /** Human form, e.g. `"1D 96 B0 E7 …"`, same as the phone's pairing screen. */
    fun prettyFingerprint(hex: String): String {
        val upper = hex.uppercase(Locale.ROOT)
        val out = StringBuilder(upper.length + upper.length / 2)
        upper.forEachIndexed { index, ch ->
            if (index > 0 && index % 2 == 0) out.append(' ')
            out.append(ch)
        }
        return out.toString()
    }

    /**
     * Accepts what the user may paste — `"1D 96 B0 E7"`, `"aa:bb:cc"`, plain
     * lowercase — and returns the canonical 64-char lowercase hex.
     */
    fun normalizeFingerprint(raw: String): String {
        val out = StringBuilder(64)
        for (ch in raw) {
            when (ch) {
                in '0'..'9', in 'a'..'f' -> out.append(ch)
                in 'A'..'F' -> out.append(ch.lowercaseChar())
            }
        }
        return out.toString()
    }

    /** Validates a pinned fingerprint, refusing to fall back to "trust anything". */
    fun requireFingerprint(raw: String): String {
        val hex = normalizeFingerprint(raw)
        if (hex.length != 64) throw BridgeException(NOT_PINNED, code = CODE_TLS)
        return hex
    }

    fun derToPem(der: ByteArray): String {
        val base64 = Base64.getEncoder().encodeToString(der)
        val out = StringBuilder("-----BEGIN CERTIFICATE-----\n")
        var index = 0
        while (index < base64.length) {
            val end = minOf(index + 64, base64.length)
            out.append(base64, index, end).append('\n')
            index = end
        }
        return out.append("-----END CERTIFICATE-----\n").toString()
    }

    fun pemToDer(pem: String): ByteArray {
        val body = pem.lineSequence()
            .filter { !it.startsWith("-----") }
            .joinToString("")
            .trim()
        return try {
            Base64.getMimeDecoder().decode(body)
        } catch (e: IllegalArgumentException) {
            throw BridgeException("invalid PEM certificate: ${e.message}", code = CODE_TLS, cause = e)
        }
    }

    // ----------------------------------------------------------------- signing

    /** canonical = METHOD \n PATH \n RAW_QUERY \n TIMESTAMP_MS \n NONCE */
    fun canonical(method: String, path: String, query: String, timestamp: String, nonce: String): String =
        "$method\n$path\n$query\n$timestamp\n$nonce"

    /** hex(HMAC-SHA256(token, canonical)); the token is used as its UTF-8 bytes. */
    fun sign(token: String, canonical: String): String {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(token.toByteArray(Charsets.UTF_8), "HmacSHA256"))
        return hexLower(mac.doFinal(canonical.toByteArray(Charsets.UTF_8)))
    }

    /** 12 random bytes, hex — 24 chars, matching the JS/Python/Rust clients. */
    fun randomNonce(): String {
        val bytes = ByteArray(12)
        RANDOM.nextBytes(bytes)
        return hexLower(bytes)
    }

    fun hexLower(bytes: ByteArray): String {
        val out = CharArray(bytes.size * 2)
        bytes.forEachIndexed { index, byte ->
            val value = byte.toInt() and 0xFF
            out[index * 2] = HEX_LOWER[value ushr 4]
            out[index * 2 + 1] = HEX_LOWER[value and 0x0F]
        }
        return String(out)
    }

    // -------------------------------------------------------------------- json

    fun parseObject(text: String): JSONObject? = try {
        if (text.isBlank()) null else JSONObject(text)
    } catch (_: Exception) {
        null
    }

    /**
     * One `/v1/health` body. Every field has a default: the reader must not
     * crash on an older phone build that forgot one.
     */
    fun parseHealth(json: JSONObject, now: Long): HealthInfo {
        val sims = ArrayList<SimInfo>()
        val array = json.optJSONArray("sims")
        if (array != null) {
            for (index in 0 until array.length()) {
                val entry = array.optJSONObject(index) ?: continue
                sims += SimInfo(
                    slot = entry.optInt("slot", 0),
                    subId = entry.optInt("sub_id", 0),
                    carrier = entry.optString("carrier", ""),
                    number = entry.optString("number", ""),
                )
            }
        }
        return HealthInfo(
            model = json.optString("model", ""),
            android = json.optString("android", ""),
            sdk = json.optInt("sdk", 0),
            appVersion = json.optString("version", ""),
            battery = json.optInt("battery", -1),
            charging = json.optBoolean("charging", false),
            uptimeS = json.optLong("uptime_s", 0),
            pairedClients = json.optInt("paired_clients", 0),
            pendingEvents = json.optInt("pending_events", 0),
            latestSeq = json.optLong("latest_seq", 0),
            serverTime = json.optLong("server_time", 0),
            verificationCodeBlocked = json.optBoolean("verification_code_blocked", false),
            sims = sims,
            fetchedAt = now,
        )
    }

    fun parseSmsRows(json: JSONObject): List<SmsRow> {
        val array: JSONArray = json.optJSONArray("messages") ?: return emptyList()
        val rows = ArrayList<SmsRow>(array.length())
        for (index in 0 until array.length()) {
            val entry = array.optJSONObject(index) ?: continue
            rows += parseSmsRow(entry)
        }
        return rows
    }

    /** In `purpose=otp` mode the phone sends `masked_body` instead of `body`. */
    fun parseSmsRow(json: JSONObject): SmsRow = SmsRow(
        id = json.optLong("id", 0),
        address = json.optString("address", ""),
        body = json.optString("body", "").ifEmpty { json.optString("masked_body", "") },
        date = json.optLong("date", 0),
        type = json.optString("type", ""),
        slot = json.optInt("slot", 0),
        subId = json.optInt("sub_id", 0),
        carrier = json.optString("carrier", ""),
        simNumber = json.optString("sim_number", ""),
        read = json.optBoolean("read", false),
    )

    // ------------------------------------------------------------------ errors

    /**
     * Maps a non-success HTTP answer onto the phone's `{"ok":false,"error":…}`
     * shape, falling back to `http_<status>` / the caller's message.
     *
     * Never includes the token: the payload is the phone's own body.
     */
    fun fail(status: Int, text: String, fallback: String): BridgeException {
        val json = parseObject(text)
        val error = json?.optJSONObject("error")
        val code = error?.optString("code", "")?.takeIf { it.isNotEmpty() }
            ?: if (status == 0) CODE_NETWORK else "http_$status"
        val message = error?.optString("message", "")?.takeIf { it.isNotEmpty() }
            ?: fallback.ifEmpty { "HTTP $status" }
        return BridgeException(message, code = code, status = status, payload = json?.toString())
    }

    fun unauthorizedPair(error: BridgeException): BridgeException =
        if (error.status == 401) {
            BridgeException(PAIR_CODE, code = error.code, status = error.status, payload = error.payload)
        } else {
            error
        }

    /**
     * Transport-level failure → one actionable Chinese sentence. The whole cause
     * chain is inspected because Java hides the interesting part ("pinned
     * mismatch") one or two levels under an `SSLHandshakeException`.
     */
    fun transportError(error: Throwable): BridgeException {
        val raw = describe(error)
        val lower = raw.lowercase(Locale.ROOT)
        return when {
            lower.contains("pinned mismatch") || lower.contains("certificate pinned") ->
                BridgeException(CERT_CHANGED, code = CODE_TLS, cause = error)

            lower.contains("unrecognized ssl message") || lower.contains("plaintext connection") ||
                lower.contains("record layer") || lower.contains("not an ssl") ->
                BridgeException(NOT_HTTPS, code = CODE_PROTOCOL, cause = error)

            // Any other certificate problem means exactly one thing for the user:
            // the phone is not the phone we paired with.
            lower.contains("certificate") || lower.contains("certpath") || lower.contains("pkix") ->
                BridgeException(CERT_CHANGED, code = CODE_TLS, cause = error)

            error is SocketTimeoutException || lower.contains("timed out") || lower.contains("timeout") ->
                BridgeException(TIMEOUT, code = CODE_TIMEOUT, cause = error)

            lower.contains("refused") -> BridgeException(REFUSED, code = CODE_NETWORK, cause = error)

            error is NoRouteToHostException || lower.contains("unreachable") ||
                lower.contains("no route to host") || lower.contains("unknownhost") ||
                lower.contains("unable to resolve") ->
                BridgeException(UNREACHABLE, code = CODE_NETWORK, cause = error)

            lower.contains("reset") || lower.contains("broken pipe") || lower.contains("closed") ->
                BridgeException(RESET, code = CODE_NETWORK, cause = error)

            lower.contains("handshake") || lower.contains("ssl") || lower.contains("tls") ->
                BridgeException(TLS_HANDSHAKE, code = CODE_PROTOCOL, cause = error)

            else -> BridgeException(
                error.message?.takeIf { it.isNotBlank() } ?: error.javaClass.simpleName,
                code = CODE_NETWORK,
                cause = error,
            )
        }
    }

    fun describe(error: Throwable): String {
        val out = StringBuilder()
        var current: Throwable? = error
        var depth = 0
        while (current != null && depth < 8) {
            out.append(current.javaClass.simpleName).append(": ").append(current.message ?: "").append(" | ")
            current = current.cause
            depth++
        }
        return out.toString()
    }

    // ------------------------------------------------------------ error codes

    const val CODE_TLS = "tls"
    const val CODE_PROTOCOL = "protocol"
    const val CODE_TIMEOUT = "timeout"
    const val CODE_NETWORK = "network"

    // ------------------------------------------------------------------ crypto

    private val RANDOM = SecureRandom()
    private const val HEX_LOWER = "0123456789abcdef"
    private const val HEX_UPPER = "0123456789ABCDEF"
}

/**
 * Accepts whatever the phone presents and records the leaf certificate, so the
 * first connection can be pinned (TOFU). Only ever used before pairing or while
 * probing — every later request goes through [PinnedTrustManager].
 */
internal class TrustAnyManager(
    private val onCapture: ((ByteArray) -> Unit)? = null,
) : X509TrustManager {

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not accepted")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("server presented no certificate")
        onCapture?.invoke(leaf.encoded)
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

/**
 * Accepts exactly one certificate — the one whose SHA-256 is [expectedHex].
 *
 * The check runs inside the TLS handshake, before the request (and therefore
 * before a pairing code) is written, so a host that changed its certificate
 * never sees the code.
 */
internal class PinnedTrustManager(
    private val expectedHex: String,
    private val onCapture: ((ByteArray) -> Unit)? = null,
) : X509TrustManager {

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not accepted")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("server presented no certificate")
        val der = leaf.encoded
        val actual = BridgeProtocol.fingerprintOf(der)
        if (actual != expectedHex) {
            throw CertificateException(
                "certificate pinned mismatch: the phone's certificate changed " +
                    "(expected $expectedHex, got $actual)"
            )
        }
        onCapture?.invoke(der)
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}
