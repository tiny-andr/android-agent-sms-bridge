package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.BuildConfig
import com.tinyandr.smsbridge.data.AuditEntry
import com.tinyandr.smsbridge.data.PairedClient
import com.tinyandr.smsbridge.data.SmsEvent
import com.tinyandr.smsbridge.data.SmsMessage
import com.tinyandr.smsbridge.data.SmsQuery
import com.tinyandr.smsbridge.data.SmsRepository
import com.tinyandr.smsbridge.util.OtpExtractor
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLDecoder
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * Pure JVM request/response contract of the phone-side HTTPS API.
 *
 * Everything the protocol needs from Android lives behind [BridgeBackend]
 * (storage, clock, device info, rate limiter, request authentication). The
 * production APK reaches this class only through [BridgeServer]'s TLS adapter;
 * unit tests use `FakeBridgeBackend` in `src/test` and never open a port, read
 * the real SMS database or start `BridgeService`.
 */
data class ApiRequest(
    val method: String,
    val path: String,
    val rawQuery: String,
    val remoteIp: String,
    /** Header names MUST be lowercase; values are passed through verbatim. */
    val headers: Map<String, String>,
    val body: String
)

data class ApiResponse(val status: Int, val body: JSONObject) {
    /** Body serialized once, as sent on the wire. */
    val json: JSONObject get() = body
    val bodyText: String get() = body.toString()
}

data class DeviceInfo(
    val android: String,
    val sdk: Int,
    val model: String,
    val battery: Int,
    val charging: Boolean,
    val startedAtMs: Long
)

data class ApiSettings(
    val maxDays: Int,
    val maxLimit: Int,
    val rateLimitPerMin: Int,
    val otpModeAllowed: Boolean
)

data class PairedResult(val client: PairedClient, val token: String)

/** Ports the pure API needs from the Android app. */
interface BridgeBackend {
    fun nowMs(): Long
    fun device(): DeviceInfo
    fun settings(): ApiSettings
    fun authenticate(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>
    ): AuthOutcome

    fun consumePairCode(code: String, ip: String): Boolean
    fun pairClient(name: String, ip: String): PairedResult
    fun touchClient(id: String, ip: String)
    fun revokeClient(id: String)
    fun countActiveClients(): Int
    fun querySms(query: SmsQuery): List<SmsMessage>
    fun sims(force: Boolean): List<SmsRepository.SimInfo>
    fun verificationCodeBlocked(): Boolean
    fun pollEvents(): Int
    fun eventsSince(seq: Long): List<SmsEvent>
    fun eventCount(): Int
    fun latestEventSeq(): Long
    fun appendAudit(entry: AuditEntry)
    fun allowRate(clientId: String, perMinute: Int): Boolean
}

class BridgeApi(
    private val backend: BridgeBackend,
    private val appVersion: String = BuildConfig.VERSION_NAME
) {
    /**
     * Handle one request. All unexpected exceptions are mapped to a fixed
     * `500 internal_error` body; exception text never reaches the client.
     */
    fun handle(request: ApiRequest): ApiResponse = try {
        route(request)
    } catch (t: Throwable) {
        error(500, "internal_error", "internal error")
    }

    private fun route(request: ApiRequest): ApiResponse {
        val method = request.method
        val path = request.path
        val rawQuery = request.rawQuery
        val ip = request.remoteIp
        val headers = request.headers

        // ---------- public (no signature, no rate limit, no audit) ----------
        if (path == "/") {
            return ok(
                JSONObject()
                    .put("app", "SmsBridge")
                    .put("version", appVersion)
                    .put(
                        "hint",
                        "POST /v1/pair with a code from the phone, then sign every request with HMAC-SHA256"
                    )
            )
        }
        if (path == "/v1/health") {
            return handleHealth()
        }
        if (method == "POST" && path == "/v1/pair") {
            return handlePair(request)
        }

        // ---------- authenticated: 401 -> 429 -> touch -> route -> audit ----------
        val auth = backend.authenticate(method, path, rawQuery, headers)
        val client = auth.client
        if (!auth.ok || client == null) {
            val unauthorized = error(401, "unauthorized", auth.reason ?: "denied")
            unauthorized.body.put("hint", "POST /v1/pair first")
            return unauthorized
        }

        val rate = backend.settings().rateLimitPerMin
        if (!backend.allowRate(client.id, rate)) {
            return error(429, "rate_limited", "slow down")
        }
        backend.touchClient(client.id, ip)

        val response = when (path) {
            "/v1/sms" -> handleSms(request)
            "/v1/events" -> handleEvents(request)
            "/v1/stats" -> handleStats(request)
            "/v1/whoami" -> handleWhoami(client)
            "/v1/revoke-self" -> handleRevokeSelf(client)
            else -> error(404, "not_found", "not found")
        }

        backend.appendAudit(
            AuditEntry(
                ts = backend.nowMs(),
                clientName = client.name,
                clientId = client.id,
                path = path,
                query = rawQuery,
                ip = ip,
                status = response.status,
                count = response.body.optInt("count", 0)
            )
        )
        return response
    }

    private fun handleHealth(): ApiResponse {
        val device = backend.device()
        val now = backend.nowMs()
        val sims = org.json.JSONArray()
        backend.sims(force = true).forEach {
            sims.put(
                JSONObject()
                    .put("slot", it.slot)
                    .put("sub_id", it.subId)
                    .put("carrier", it.carrier)
                    .put("number", it.number)
            )
        }
        return ok(
            JSONObject()
                .put("app", "SmsBridge")
                .put("version", appVersion)
                .put("android", device.android)
                .put("sdk", device.sdk)
                .put("model", device.model)
                .put("battery", device.battery)
                .put("charging", device.charging)
                .put("uptime_s", (now - device.startedAtMs) / 1000)
                .put("paired_clients", backend.countActiveClients())
                .put("pending_events", backend.eventCount())
                .put("latest_seq", backend.latestEventSeq())
                .put("server_time", now)
                .put("verification_code_blocked", backend.verificationCodeBlocked())
                .put("sims", sims)
        )
    }

    private fun handlePair(request: ApiRequest): ApiResponse {
        val obj = try {
            JSONObject(request.body)
        } catch (t: Throwable) {
            return error(400, "bad_request", "body must be JSON")
        }
        val code = obj.optString("code", "")
        val name = obj.optString("name", "agent")

        if (!backend.consumePairCode(code, request.remoteIp)) {
            return error(401, "pair_failed", "wrong or expired code")
        }
        val result = backend.pairClient(name, request.remoteIp)
        return ok(
            JSONObject()
                .put("client_id", result.client.id)
                .put("client_name", result.client.name)
                .put("token", result.token)
                .put("note", "store the token on the agent side; the phone never shows it again")
        )
    }

    // ------------------------------------------------------------- SMS / OTP

    private fun handleSms(request: ApiRequest): ApiResponse {
        val params = parseQueryParams(request.rawQuery)
        fun p(name: String): String? = params[name]
        val s = backend.settings()

        val otpMode = p("purpose")?.lowercase() == "otp"
        if (otpMode && !s.otpModeAllowed) {
            return error(403, "otp_mode_disabled", "OTP mode is disabled on the phone")
        }

        var days = p("days")?.toIntOrNull()
        if (s.maxDays > 0) {
            days = if (days == null) s.maxDays else minOf(days, s.maxDays)
        }
        var limit = p("limit")?.toIntOrNull() ?: 50
        limit = limit.coerceIn(1, s.maxLimit)
        val offset = (p("offset")?.toIntOrNull() ?: 0).coerceAtLeast(0)
        val box = p("box")?.lowercase() ?: "inbox"
        val slot = p("slot")?.toIntOrNull()
        val sinceId = p("since_id")?.toLongOrNull()
        val search = p("q")
        val addresses = p("address")
            ?.split(',')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            ?: emptyList()

        val query = SmsQuery(
            days = days,
            addresses = addresses,
            slot = slot,
            box = box,
            limit = limit,
            offset = offset,
            sinceId = sinceId,
            search = search,
            otpOnly = otpMode
        )
        val rows = backend.querySms(query)

        val arr = JSONArray()
        for (m in rows) {
            val o = JSONObject()
                .put("id", m.id)
                .put("address", m.address)
                .put("date", m.date)
                .put("date_iso", iso(m.date))
                .put("type", if (m.isInbox) "inbox" else "sent")
                .put("slot", m.slot)
                .put("sub_id", m.subId)
                .put("carrier", m.carrier)
                .put("sim_number", m.simNumber)
                .put("read", m.read)
            if (otpMode) {
                val hit = OtpExtractor.extract(m.body) ?: continue
                o.put("otp", hit.code)
                o.put("matched_by", hit.matchedBy)
                o.put("masked_body", maskBody(m.body, hit.code))
            } else {
                o.put("body", m.body)
            }
            arr.put(o)
        }

        return ok(
            JSONObject()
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
                        .put("purpose", if (otpMode) "otp" else "full")
                )
                .put("count", arr.length())
                .put("messages", arr)
        )
    }

    private fun handleEvents(request: ApiRequest): ApiResponse {
        val params = parseQueryParams(request.rawQuery)
        val sinceSeq = params["since_seq"]?.toLongOrNull() ?: 0L
        backend.pollEvents()
        val events = backend.eventsSince(sinceSeq)
        val arr = JSONArray()
        events.forEach { e ->
            arr.put(
                JSONObject()
                    .put("seq", e.seq)
                    .put("sms_id", e.smsId)
                    .put("address", e.address)
                    .put("date", e.date)
                    .put("date_iso", iso(e.date))
                    .put("type", if (e.type == 1) "inbox" else "other")
                    .put("sub_id", e.subId)
                    .put("preview", e.preview)
            )
        }
        return ok(
            JSONObject()
                .put("since_seq", sinceSeq)
                .put("latest_seq", backend.latestEventSeq())
                .put("count", arr.length())
                .put("events", arr)
        )
    }

    // ------------------------------------------------------- stats / identity

    private fun handleStats(request: ApiRequest): ApiResponse {
        val params = parseQueryParams(request.rawQuery)
        val s = backend.settings()
        var days = params["days"]?.toIntOrNull() ?: 7
        if (s.maxDays > 0) days = minOf(days, s.maxDays)

        val rows = backend.querySms(
            SmsQuery(days = days, box = "all", limit = minOf(s.maxLimit, 500))
        )
        val grouped = rows.groupBy { it.address }
        val arr = JSONArray()
        grouped.entries.sortedByDescending { it.value.size }.forEach { (addr, list) ->
            val lastDate = list.maxOf { it.date }
            arr.put(
                JSONObject()
                    .put("address", addr)
                    .put("count", list.size)
                    .put("last_date", lastDate)
                    .put("last_date_iso", iso(lastDate))
            )
        }
        return ok(
            JSONObject()
                .put("days", days)
                .put("total", rows.size)
                .put("addresses", arr)
        )
    }

    private fun handleWhoami(client: PairedClient): ApiResponse =
        ok(
            JSONObject()
                .put("client_id", client.id)
                .put("name", client.name)
                .put("created_at", client.createdAt)
                .put("last_active_at", client.lastActiveAt)
                .put("request_count", client.requestCount)
                .put("phone_model", backend.device().model)
        )

    private fun handleRevokeSelf(client: PairedClient): ApiResponse {
        backend.revokeClient(client.id)
        return ok(JSONObject().put("revoked", client.id))
    }

    // ---------------------------------------------------------------- helpers

    /**
     * Keep only the matched OTP digit run; mask every other `[0-9]{4,}` run
     * (at most 8 asterisks). Same rule as the previous BridgeServer.maskBody.
     */
    private fun maskBody(body: String, code: String): String {
        var kept = false
        return Regex("[0-9]{4,}").replace(body) { m ->
            if (!kept && m.value == code) {
                kept = true
                m.value
            } else {
                "*".repeat(minOf(m.value.length, 8))
            }
        }
    }

    /** Decode the raw query string into parameters without touching the raw text. */
    private fun parseQueryParams(rawQuery: String): Map<String, String> {
        if (rawQuery.isEmpty()) return emptyMap()
        val out = LinkedHashMap<String, String>()
        for (part in rawQuery.split('&')) {
            if (part.isEmpty()) continue
            val idx = part.indexOf('=')
            val rawName = if (idx >= 0) part.substring(0, idx) else part
            val rawValue = if (idx >= 0) part.substring(idx + 1) else ""
            val name = decodeComponent(rawName)
            val value = decodeComponent(rawValue)
            if (name.isNotEmpty()) out[name] = value
        }
        return out
    }

    private fun decodeComponent(raw: String): String = try {
        URLDecoder.decode(raw, "UTF-8")
    } catch (t: Throwable) {
        raw
    }

    private fun iso(ms: Long): String =
        Instant.ofEpochMilli(ms)
            .atZone(ZoneId.systemDefault())
            .format(ISO_FORMATTER)

    private fun ok(fields: JSONObject): ApiResponse {
        val out = JSONObject().put("ok", true)
        val keys = fields.keys()
        while (keys.hasNext()) {
            val key = keys.next()
            out.put(key, fields.get(key))
        }
        return ApiResponse(200, out)
    }

    private fun error(status: Int, code: String, message: String): ApiResponse =
        ApiResponse(
            status,
            JSONObject()
                .put("ok", false)
                .put("error", JSONObject().put("code", code).put("message", message))
        )

    private companion object {
        val ISO_FORMATTER: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss")
    }
}
