package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.data.PairedClient
import com.tinyandr.smsbridge.util.Crypto
import java.util.LinkedHashMap
import kotlin.math.abs

data class AuthOutcome(val ok: Boolean, val client: PairedClient?, val reason: String?)

/**
 * HMAC-SHA256 request authentication.
 *
 * Canonical signing string:
 *   METHOD \n PATH \n RAW_QUERY_STRING \n TIMESTAMP_MS \n NONCE
 *
 * The client lookup, clock and HMAC implementation are injected so the whole
 * check (including the nonce table) can be exercised in plain JVM unit tests
 * without Android storage. Production wires it to `SmsBridge.clients.find` and
 * the system clock; nonce state is per instance, never global.
 *
 * Check order (kept identical to the previous global `Auth` object):
 *   missing headers -> unknown/revoked client -> timestamp window (inclusive
 *   ±5 min) -> nonce stored (replay) -> HMAC compared (bad signature still
 *   consumes the nonce, because the nonce is stored before the HMAC check).
 */
class RequestAuthenticator(
    private val lookup: (String) -> PairedClient?,
    private val nowMs: () -> Long,
    private val windowMs: Long = DEFAULT_WINDOW_MS,
    private val hmac: (token: String, signing: String) -> String = { token, signing ->
        Crypto.hmacSha256Hex(token, signing)
    },
) {
    private val nonces = LinkedHashMap<String, Long>()

    @Synchronized
    fun verify(
        method: String,
        path: String,
        rawQuery: String,
        clientId: String?,
        timestamp: String?,
        nonce: String?,
        signature: String?
    ): AuthOutcome {
        if (clientId.isNullOrBlank()) return AuthOutcome(false, null, "missing X-Client-Id")
        if (timestamp.isNullOrBlank()) return AuthOutcome(false, null, "missing X-Timestamp")
        if (nonce.isNullOrBlank()) return AuthOutcome(false, null, "missing X-Nonce")
        if (signature.isNullOrBlank()) return AuthOutcome(false, null, "missing X-Signature")

        val client = lookup(clientId)
            ?: return AuthOutcome(false, null, "unknown client")
        if (client.revoked) return AuthOutcome(false, null, "client revoked")

        val ts = timestamp.toLongOrNull() ?: return AuthOutcome(false, null, "bad timestamp")
        val now = nowMs()
        if (abs(now - ts) > windowMs) return AuthOutcome(false, null, "timestamp out of window")
        if (!storeNonce(nonce, now)) return AuthOutcome(false, null, "nonce replayed")

        val signing = signingString(method, path, rawQuery, timestamp, nonce)
        val expected = hmac(client.token, signing)
        if (!Crypto.constantTimeEquals(expected, signature.lowercase())) {
            return AuthOutcome(false, null, "bad signature")
        }
        return AuthOutcome(true, client, null)
    }

    private fun storeNonce(nonce: String, now: Long): Boolean {
        val it = nonces.entries.iterator()
        while (it.hasNext()) {
            val e = it.next()
            if (now - e.value > windowMs) it.remove() else break
        }
        if (nonces.containsKey(nonce)) return false
        nonces[nonce] = now
        while (nonces.size > MAX_NONCES) {
            nonces.remove(nonces.keys.first())
        }
        return true
    }

    companion object {
        const val DEFAULT_WINDOW_MS = 5 * 60_000L
        private const val MAX_NONCES = 4000

        fun signingString(
            method: String,
            path: String,
            rawQuery: String,
            timestamp: String,
            nonce: String
        ): String = "$method\n$path\n$rawQuery\n$timestamp\n$nonce"
    }
}
