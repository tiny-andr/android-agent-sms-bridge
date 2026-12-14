package com.tinyandr.smsbridge.client.harness

import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * Checks the harness itself, so a green integration suite cannot be green by
 * accident. If the fake phone accepted unsigned requests, ignored nonce replay
 * or skipped signature verification, every client test would trivially pass.
 */
class FakeBridgeServerSelfTest {

    private lateinit var server: FakeBridgeServer

    @Before
    fun setUp() {
        server = FakeBridgeServer()
        server.addMessage(
            FakeSms(id = 1, address = "10086", body = "验证码 836291", date = System.currentTimeMillis())
        )
    }

    @After
    fun tearDown() {
        server.close()
    }

    @Test
    fun fixtureFingerprintsMatchTheCheckedInCertificates() {
        assertEquals(
            "test-server.p12 changed — update CertFixtures.MAIN_FINGERPRINT",
            CertFixtures.MAIN_FINGERPRINT,
            CertFixtures.fingerprintOf(CertFixtures.MAIN_P12),
        )
        assertEquals(
            "test-server-alt.p12 changed — update CertFixtures.ALT_FINGERPRINT",
            CertFixtures.ALT_FINGERPRINT,
            CertFixtures.fingerprintOf(CertFixtures.ALT_P12),
        )
        assertEquals(64, CertFixtures.MAIN_FINGERPRINT.length)
    }

    @Test
    fun healthNeedsNoSignature() {
        val response = TlsTestClient.request("${server.baseUrl}/v1/health")
        assertEquals(200, response.status)
        val json = JSONObject(response.body)
        assertTrue(json.getBoolean("ok"))
        assertEquals("Pixel 9 (test)", json.getString("model"))
        assertEquals("SmsBridge", json.getString("app"))
        assertEquals(2, json.getJSONArray("sims").length())
    }

    @Test
    fun unsignedRequestIsRejected() {
        val response = TlsTestClient.request("${server.baseUrl}/v1/sms?box=all&limit=10")
        assertEquals(401, response.status)
        val error = JSONObject(response.body).getJSONObject("error")
        assertEquals("unauthorized", error.getString("code"))
    }

    @Test
    fun validSignatureIsAccepted() {
        val token = pairWithRawClient()
        val response = TlsTestClient.request(
            "${server.baseUrl}/v1/sms?box=all&limit=10",
            headers = Signing.headers("client-1", token, "GET", "/v1/sms", "box=all&limit=10"),
        )
        assertEquals(200, response.status)
        val json = JSONObject(response.body)
        assertEquals(1, json.getInt("count"))
        assertEquals("验证码 836291", json.getJSONArray("messages").getJSONObject(0).getString("body"))
    }

    @Test
    fun replayedNonceIsRejected() {
        val token = pairWithRawClient()
        val headers = Signing.headers("client-1", token, "GET", "/v1/sms", "limit=10")
        val first = TlsTestClient.request("${server.baseUrl}/v1/sms?limit=10", headers = headers)
        assertEquals(200, first.status)
        val second = TlsTestClient.request("${server.baseUrl}/v1/sms?limit=10", headers = headers)
        assertEquals(401, second.status)
        assertEquals(
            "nonce replay",
            JSONObject(second.body).getJSONObject("error").getString("message"),
        )
        assertTrue(JSONObject(second.body).getJSONObject("error").getString("message").contains("nonce"))
    }

    @Test
    fun staleTimestampIsRejected() {
        val token = pairWithRawClient()
        val stale = System.currentTimeMillis() - 10 * 60 * 1000L
        val response = TlsTestClient.request(
            "${server.baseUrl}/v1/sms?limit=10",
            headers = Signing.headers(
                "client-1", token, "GET", "/v1/sms", "limit=10",
                timestampMs = stale, nonce = Signing.randomNonce(),
            ),
        )
        assertEquals(401, response.status)
        assertEquals(
            "clock skew",
            JSONObject(response.body).getJSONObject("error").getString("message"),
        )
    }

    @Test
    fun tamperedSignatureIsRejected() {
        val token = pairWithRawClient()
        val headers = Signing.headers("client-1", token, "GET", "/v1/sms", "limit=10")
            .toMutableMap()
            .also { it["X-Signature"] = "0".repeat(64) }
        val response = TlsTestClient.request("${server.baseUrl}/v1/sms?limit=10", headers = headers)
        assertEquals(401, response.status)
        assertEquals(
            "bad signature",
            JSONObject(response.body).getJSONObject("error").getString("message"),
        )
    }

    @Test
    fun wrongPairCodeFailsAndTheCodeIsSingleUse() {
        val wrong = TlsTestClient.request(
            "${server.baseUrl}/v1/pair",
            method = "POST",
            headers = mapOf("Content-Type" to "application/json"),
            body = """{"code":"000000","name":"agent"}""",
        )
        assertEquals(401, wrong.status)
        assertEquals(
            "pair_failed",
            JSONObject(wrong.body).getJSONObject("error").getString("code"),
        )

        pairWithRawClient()
        val reuse = TlsTestClient.request(
            "${server.baseUrl}/v1/pair",
            method = "POST",
            headers = mapOf("Content-Type" to "application/json"),
            body = """{"code":"123456","name":"agent"}""",
        )
        assertEquals(401, reuse.status)
        assertFalse(server.requestsTo("/v1/pair").isEmpty())
    }

    /** Pairs as `client-1` and returns the issued token. */
    private fun pairWithRawClient(): String {
        val response = TlsTestClient.request(
            "${server.baseUrl}/v1/pair",
            method = "POST",
            headers = mapOf("Content-Type" to "application/json"),
            body = """{"code":"123456","name":"raw-client"}""",
        )
        assertEquals(200, response.status)
        val json = JSONObject(response.body)
        assertEquals("client-1", json.getString("client_id"))
        assertEquals("raw-client", json.getString("client_name"))
        return json.getString("token")
    }
}
