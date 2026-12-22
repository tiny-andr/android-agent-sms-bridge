package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.data.PairedClient
import com.tinyandr.smsbridge.util.Crypto
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RequestAuthenticatorTest {

    private val now = 1_700_000_000_000L
    private val windowMs = 5 * 60_000L

    private fun client(
        id: String = "client-1",
        token: String = "test-token-abc123",
        revoked: Boolean = false
    ) = PairedClient(
        id = id,
        name = "Test Agent",
        token = token,
        createdAt = 1_600_000_000_000L,
        lastActiveAt = 0L,
        lastIp = "",
        requestCount = 0L,
        revoked = revoked
    )

    private fun sign(
        token: String,
        method: String,
        path: String,
        rawQuery: String,
        timestamp: String,
        nonce: String
    ): String = Crypto.hmacSha256Hex(token, "$method\n$path\n$rawQuery\n$timestamp\n$nonce")

    private fun authenticator(
        paired: PairedClient? = client(),
        clock: () -> Long = { now }
    ) = RequestAuthenticator(
        lookup = { id -> if (paired != null && id == paired.id) paired else null },
        nowMs = clock
    )

    private fun verifyValid(
        auth: RequestAuthenticator,
        paired: PairedClient = client(),
        method: String = "GET",
        path: String = "/v1/sms",
        rawQuery: String = "days=3&limit=20",
        timestamp: String = now.toString(),
        nonce: String = "nonce-0123456789abcdef",
    ): AuthOutcome {
        val sig = sign(paired.token, method, path, rawQuery, timestamp, nonce)
        return auth.verify(method, path, rawQuery, paired.id, timestamp, nonce, sig)
    }

    @Test
    fun validRequestAccepted() {
        val paired = client()
        val auth = authenticator(paired)
        val outcome = verifyValid(auth, paired)
        assertTrue(outcome.ok)
        assertEquals("client-1", outcome.client?.id)
        assertNull(outcome.reason)
    }

    @Test
    fun uppercaseSignatureHexIsAccepted() {
        val paired = client()
        val auth = authenticator(paired)
        val nonce = "nonce-upper-0001"
        val sig = sign(paired.token, "GET", "/v1/health", "", now.toString(), nonce)
        val outcome = auth.verify(
            "GET", "/v1/health", "", paired.id, now.toString(), nonce, sig.uppercase()
        )
        assertTrue(outcome.ok)
        assertEquals(paired.id, outcome.client?.id)
    }

    @Test
    fun rawQueryMustMatchExactly() {
        val paired = client()
        val auth = authenticator(paired)
        val rawQuery = "q=%E9%AA%8C%E8%AF%81%E7%A0%81&days=3"
        val decoded = "q=验证码&days=3"

        // Signature computed over the decoded query must NOT be accepted.
        val nonce1 = "nonce-raw-0001"
        val decodedSig = sign(paired.token, "GET", "/v1/sms", decoded, now.toString(), nonce1)
        val rejected = auth.verify(
            "GET", "/v1/sms", rawQuery, paired.id, now.toString(), nonce1, decodedSig
        )
        assertFalse(rejected.ok)
        assertEquals("bad signature", rejected.reason)

        // Signature over the exact raw query bytes is accepted.
        val nonce2 = "nonce-raw-0002"
        val rawSig = sign(paired.token, "GET", "/v1/sms", rawQuery, now.toString(), nonce2)
        val accepted = auth.verify(
            "GET", "/v1/sms", rawQuery, paired.id, now.toString(), nonce2, rawSig
        )
        assertTrue(accepted.ok)

        // Reordering query parameters changes the canonical string.
        val nonce3 = "nonce-raw-0003"
        val originalSig = sign(paired.token, "GET", "/v1/sms", "a=1&b=2", now.toString(), nonce3)
        val reordered = auth.verify(
            "GET", "/v1/sms", "b=2&a=1", paired.id, now.toString(), nonce3, originalSig
        )
        assertFalse(reordered.ok)
        assertEquals("bad signature", reordered.reason)
    }

    @Test
    fun methodAndPathArePartOfTheSignature() {
        val paired = client()
        val sig = sign(paired.token, "GET", "/v1/sms", "", now.toString(), "nonce-mp-0001")
        // Same signature replayed as POST or on another path is rejected.
        val wrongMethod = authenticator(paired).verify(
            "POST", "/v1/sms", "", paired.id, now.toString(), "nonce-mp-0001", sig
        )
        assertEquals("bad signature", wrongMethod.reason)
        val wrongPath = authenticator(paired).verify(
            "GET", "/v1/stats", "", paired.id, now.toString(), "nonce-mp-0002", sig
        )
        assertEquals("bad signature", wrongPath.reason)
    }

    @Test
    fun timestampBoundaryIsFiveMinutesInclusive() {
        val paired = client()
        val token = paired.token
        fun at(timestamp: Long, nonce: String): AuthOutcome {
            val auth = authenticator(paired)
            val sig = sign(token, "GET", "/v1/sms", "", timestamp.toString(), nonce)
            return auth.verify("GET", "/v1/sms", "", paired.id, timestamp.toString(), nonce, sig)
        }
        // Exactly -5 minutes and +5 minutes are inside the window.
        assertTrue(at(now - windowMs, "nonce-ts-0001").ok)
        assertTrue(at(now + windowMs, "nonce-ts-0002").ok)
        // One millisecond beyond either side is rejected.
        assertEquals("timestamp out of window", at(now - windowMs - 1, "nonce-ts-0003").reason)
        assertEquals("timestamp out of window", at(now + windowMs + 1, "nonce-ts-0004").reason)
        // Non-numeric timestamp is rejected without consulting the nonce table.
        val auth = authenticator(paired)
        val bad = auth.verify("GET", "/v1/sms", "", paired.id, "not-a-number", "nonce-ts-0005", "deadbeef")
        assertFalse(bad.ok)
        assertEquals("bad timestamp", bad.reason)
    }

    @Test
    fun nonceReplayRejected() {
        val paired = client()
        val auth = authenticator(paired)
        val nonce = "nonce-replay-0001"
        assertTrue(verifyValid(auth, paired, nonce = nonce).ok)
        val replay = verifyValid(auth, paired, timestamp = (now + 1000).toString(), nonce = nonce)
        assertFalse(replay.ok)
        assertEquals("nonce replayed", replay.reason)
        assertNull(replay.client)

        // Nonce state is per-instance: a fresh authenticator accepts the same nonce.
        val fresh = authenticator(paired)
        assertTrue(verifyValid(fresh, paired, nonce = nonce).ok)
    }

    @Test
    fun nonceExpiresAfterWindow() {
        val paired = client()
        var clock = now
        val auth = RequestAuthenticator(
            lookup = { client() },
            nowMs = { clock }
        )
        assertTrue(verifyValid(auth, paired, timestamp = now.toString(), nonce = "nonce-exp-0001").ok)
        // Still inside the window: replay rejected.
        clock = now + windowMs
        assertFalse(verifyValid(auth, paired, timestamp = clock.toString(), nonce = "nonce-exp-0001").ok)
        // One millisecond past the window the old nonce is purged and can be used again.
        clock = now + windowMs + 1
        assertTrue(verifyValid(auth, paired, timestamp = clock.toString(), nonce = "nonce-exp-0001").ok)
    }

    @Test
    fun badSignatureConsumesNonceLikeBefore() {
        val paired = client()
        val auth = authenticator(paired)
        val nonce = "nonce-badsig-0001"
        val ts = now.toString()
        val bad = auth.verify("GET", "/v1/sms", "", paired.id, ts, nonce, "00" + "ff".repeat(31))
        assertFalse(bad.ok)
        assertEquals("bad signature", bad.reason)

        // The nonce was stored before the HMAC check, exactly like the old Auth.verify:
        // retrying the same nonce with the correct signature is a replay.
        val goodSig = sign(paired.token, "GET", "/v1/sms", "", ts, nonce)
        val retry = auth.verify("GET", "/v1/sms", "", paired.id, ts, nonce, goodSig)
        assertFalse(retry.ok)
        assertEquals("nonce replayed", retry.reason)
    }

    @Test
    fun revokedOrUnknownClientRejected() {
        val nonce = "nonce-client-0001"
        val ts = now.toString()
        val revoked = client(revoked = true)
        val revokedSig = sign(revoked.token, "GET", "/v1/sms", "", ts, nonce)
        val revokedOutcome = authenticator(revoked).verify("GET", "/v1/sms", "", revoked.id, ts, nonce, revokedSig)
        assertFalse(revokedOutcome.ok)
        assertEquals("client revoked", revokedOutcome.reason)
        assertNull(revokedOutcome.client)

        val unknownOutcome = authenticator(revoked).verify("GET", "/v1/sms", "", "no-such-client", ts, nonce, revokedSig)
        assertFalse(unknownOutcome.ok)
        assertEquals("unknown client", unknownOutcome.reason)
        assertNull(unknownOutcome.client)

        val nullLookup = authenticator(null).verify("GET", "/v1/sms", "", "client-1", ts, nonce, revokedSig)
        assertFalse(nullLookup.ok)
        assertEquals("unknown client", nullLookup.reason)
    }

    @Test
    fun missingHeadersUseFixedReasons() {
        val paired = client()
        val auth = authenticator(paired)
        val ts = now.toString()
        val nonce = "nonce-missing-0001"
        val sig = sign(paired.token, "GET", "/v1/sms", "", ts, nonce)

        fun reason(
            clientId: String?,
            timestamp: String?,
            nonceValue: String?,
            signature: String?
        ): String? = auth.verify("GET", "/v1/sms", "", clientId, timestamp, nonceValue, signature).also {
            assertFalse(it.ok)
            assertNull(it.client)
        }.reason

        assertEquals("missing X-Client-Id", reason(null, ts, nonce, sig))
        assertEquals("missing X-Client-Id", reason("  ", ts, nonce, sig))
        assertEquals("missing X-Timestamp", reason(paired.id, null, nonce, sig))
        assertEquals("missing X-Timestamp", reason(paired.id, "", nonce, sig))
        assertEquals("missing X-Nonce", reason(paired.id, ts, null, sig))
        assertEquals("missing X-Nonce", reason(paired.id, ts, " ", sig))
        assertEquals("missing X-Signature", reason(paired.id, ts, nonce, null))
        assertEquals("missing X-Signature", reason(paired.id, ts, nonce, ""))

        // Missing headers are rejected before the nonce is consumed: the valid
        // request with the same nonce still succeeds afterwards.
        assertTrue(verifyValid(auth, paired, nonce = nonce).ok)
    }

    @Test
    fun nonceTableIsBoundedAt4000() {
        var clock = now
        val paired = client()
        val auth = RequestAuthenticator(lookup = { paired }, nowMs = { clock })
        val ts = now.toString()
        // 4000 distinct nonces fill the table.
        for (i in 0 until 4000) {
            val nonce = "nonce-cap-%05d".format(i)
            val sig = sign(paired.token, "GET", "/v1/health", "", ts, nonce)
            assertTrue(auth.verify("GET", "/v1/health", "", paired.id, ts, nonce, sig).ok)
        }
        // One more evicts the oldest entry; the newest 4000 are still tracked.
        val extra = "nonce-cap-extra"
        val extraSig = sign(paired.token, "GET", "/v1/health", "", ts, extra)
        assertTrue(auth.verify("GET", "/v1/health", "", paired.id, ts, extra, extraSig).ok)
        val newest = "nonce-cap-03999"
        val newestSig = sign(paired.token, "GET", "/v1/health", "", ts, newest)
        assertEquals(
            "nonce replayed",
            auth.verify("GET", "/v1/health", "", paired.id, ts, newest, newestSig).reason
        )
        val oldest = "nonce-cap-00000"
        val oldestSig = sign(paired.token, "GET", "/v1/health", "", ts, oldest)
        assertTrue(auth.verify("GET", "/v1/health", "", paired.id, ts, oldest, oldestSig).ok)
        clock += 1
    }

    @Test
    fun hmacFunctionIsInjectable() {
        val paired = client()
        var calls = 0
        var captured: String? = null
        val auth = RequestAuthenticator(
            lookup = { paired },
            nowMs = { now },
            hmac = { _token, signing ->
                calls++
                captured = signing
                "ab".repeat(32)
            }
        )
        val outcome = auth.verify(
            "GET", "/v1/sms", "days=3", paired.id, now.toString(), "nonce-inject-0001", "AB".repeat(32)
        )
        assertTrue(outcome.ok)
        assertNotNull(outcome.client)
        assertEquals(1, calls)
        assertEquals("GET\n/v1/sms\ndays=3\n$now\nnonce-inject-0001", captured)
    }
}
