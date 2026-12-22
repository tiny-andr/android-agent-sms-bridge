package com.tinyandr.smsbridge.http

import android.content.Context
import android.os.BatteryManager
import android.os.Build
import com.tinyandr.smsbridge.SmsBridge
import com.tinyandr.smsbridge.data.AuditEntry
import com.tinyandr.smsbridge.data.SmsEvent
import com.tinyandr.smsbridge.data.SmsMessage
import com.tinyandr.smsbridge.data.SmsQuery
import com.tinyandr.smsbridge.data.SmsRepository

/**
 * Production [BridgeBackend]: wraps the [SmsBridge] service locator (settings,
 * clients, pair codes, repository, events, audit) plus a per-instance rate
 * limiter and a per-instance [RequestAuthenticator].
 *
 * Used only from [BridgeServer] inside the real HTTPS service. There is no
 * test switch, debug port or extra component in the APK; unit tests use the
 * in-memory fake instead.
 */
class AndroidBridgeBackend(
    private val ctx: Context,
    private val startedAtMs: Long = System.currentTimeMillis()
) : BridgeBackend {

    private val rateLimiter = RateLimiter()

    private val authenticator = RequestAuthenticator(
        lookup = { id -> SmsBridge.clients.find(id) },
        nowMs = { System.currentTimeMillis() }
    )

    override fun nowMs(): Long = System.currentTimeMillis()

    override fun device(): DeviceInfo {
        var level = -1
        var plugged = false
        try {
            val bm = ctx.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
            if (bm != null) {
                level = bm.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
                plugged = bm.isCharging
            }
        } catch (t: Throwable) {
            // Battery info is advisory; never fail /v1/health because of it.
        }
        return DeviceInfo(
            android = Build.VERSION.RELEASE ?: "",
            sdk = Build.VERSION.SDK_INT,
            model = Build.MODEL ?: "",
            battery = level,
            charging = plugged,
            startedAtMs = startedAtMs
        )
    }

    override fun settings(): ApiSettings {
        val s = SmsBridge.settings
        return ApiSettings(
            maxDays = s.maxDays,
            maxLimit = s.maxLimit,
            rateLimitPerMin = s.rateLimitPerMin,
            otpModeAllowed = s.otpModeAllowed
        )
    }

    override fun authenticate(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>
    ): AuthOutcome = authenticator.verify(
        method = method,
        path = path,
        rawQuery = rawQuery,
        clientId = headers["x-client-id"],
        timestamp = headers["x-timestamp"],
        nonce = headers["x-nonce"],
        signature = headers["x-signature"]
    )

    override fun consumePairCode(code: String, ip: String): Boolean =
        SmsBridge.pairCodes.consume(code, ip)

    override fun pairClient(name: String, ip: String): PairedResult {
        val (client, token) = SmsBridge.clients.pair(name, ip)
        return PairedResult(client, token)
    }

    override fun touchClient(id: String, ip: String) {
        SmsBridge.clients.touch(id, ip)
    }

    override fun revokeClient(id: String) {
        SmsBridge.clients.revoke(id)
    }

    override fun countActiveClients(): Int = SmsBridge.clients.countActive()

    override fun querySms(query: SmsQuery): List<SmsMessage> = SmsBridge.repo.query(query)

    override fun sims(force: Boolean): List<SmsRepository.SimInfo> = SmsBridge.repo.sims(force)

    override fun verificationCodeBlocked(): Boolean = SmsBridge.repo.verificationCodeBlocked()

    override fun pollEvents(): Int = SmsBridge.events.poll()

    override fun eventsSince(seq: Long): List<SmsEvent> = SmsBridge.events.since(seq)

    override fun eventCount(): Int = SmsBridge.events.count()

    override fun latestEventSeq(): Long = SmsBridge.events.latestSeq()

    override fun appendAudit(entry: AuditEntry) {
        SmsBridge.audit.append(entry)
    }

    override fun allowRate(clientId: String, perMinute: Int): Boolean =
        rateLimiter.allow(clientId, perMinute)

    /** Per-server-instance sliding one-minute window. 0 or less = unlimited. */
    private class RateLimiter {
        private val map = HashMap<String, ArrayDeque<Long>>()

        @Synchronized
        fun allow(clientId: String, perMinute: Int): Boolean {
            if (perMinute <= 0) return true
            val now = System.currentTimeMillis()
            val dq = map.getOrPut(clientId) { ArrayDeque() }
            while (dq.isNotEmpty() && now - dq.first() > 60_000L) dq.removeFirst()
            if (dq.size >= perMinute) return false
            dq.addLast(now)
            return true
        }
    }
}
