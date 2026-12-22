package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.data.PairedClient
import com.tinyandr.smsbridge.data.SmsRepository
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BridgeApiPublicTest {

    private fun api(fake: FakeBridgeBackend, version: String = "9.9.9-test") = BridgeApi(fake, version)

    @Test
    fun root_returns_app_version_hint() {
        val fake = FakeBridgeBackend()
        val response = api(fake, "2.2.5").handle(plainRequest("GET", "/"))
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals("SmsBridge", body.getString("app"))
        assertEquals("2.2.5", body.getString("version"))
        assertTrue(body.getString("hint").contains("POST /v1/pair"))
        // Public: no auth, rate limit, touch or audit.
        assertTrue(fake.touchCalls.isEmpty())
        assertTrue(fake.rateCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())
    }

    @Test
    fun health_is_public_and_matches_json_shape() {
        val fake = FakeBridgeBackend()
        fake.now = 1_700_000_100_000L
        fake.deviceInfo = DeviceInfo("16", 36, "Pixel 9", 87, true, 1_699_999_000_000L)
        fake.simList = listOf(
            SmsRepository.SimInfo(1, 0, "China Mobile", "+8613800000000"),
            SmsRepository.SimInfo(2, 1, "China Unicom", "")
        )
        fake.activeClientCount = 3
        fake.events.add(com.tinyandr.smsbridge.data.SmsEvent(1, 10, "10086", 1L, 1, 1, "hi"))
        fake.events.add(com.tinyandr.smsbridge.data.SmsEvent(2, 11, "10010", 2L, 1, 1, "yo"))
        fake.verificationBlocked = true

        val response = api(fake, "2.2.5").handle(plainRequest("GET", "/v1/health"))
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals("SmsBridge", body.getString("app"))
        assertEquals("2.2.5", body.getString("version"))
        assertEquals("16", body.getString("android"))
        assertEquals(36, body.getInt("sdk"))
        assertEquals("Pixel 9", body.getString("model"))
        assertEquals(87, body.getInt("battery"))
        assertTrue(body.getBoolean("charging"))
        assertEquals((1_700_000_100_000L - 1_699_999_000_000L) / 1000, body.getLong("uptime_s"))
        assertEquals(3, body.getInt("paired_clients"))
        assertEquals(2, body.getInt("pending_events"))
        assertEquals(2L, body.getLong("latest_seq"))
        assertEquals(1_700_000_100_000L, body.getLong("server_time"))
        assertTrue(body.getBoolean("verification_code_blocked"))
        val sims = body.getJSONArray("sims")
        assertEquals(2, sims.length())
        val first = sims.getJSONObject(0)
        assertEquals(0, first.getInt("slot"))
        assertEquals(1, first.getInt("sub_id"))
        assertEquals("China Mobile", first.getString("carrier"))
        assertEquals("+8613800000000", first.getString("number"))
        assertEquals("", sims.getJSONObject(1).getString("number"))
        assertEquals(listOf(true), fake.simsCalls)
        // Public: no auth side effects.
        assertTrue(fake.touchCalls.isEmpty())
        assertTrue(fake.rateCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())
    }

    @Test
    fun auth_failure_is_401_before_rate_limit() {
        val fake = FakeBridgeBackend()
        fake.addClient()
        val response = api(fake).handle(plainRequest("GET", "/v1/sms"))
        assertEquals(401, response.status)
        val body = response.json
        assertFalse(body.getBoolean("ok"))
        assertEquals("unauthorized", body.getJSONObject("error").getString("code"))
        assertEquals("missing X-Client-Id", body.getJSONObject("error").getString("message"))
        assertEquals("POST /v1/pair first", body.getString("hint"))
        assertTrue(fake.rateCalls.isEmpty())
        assertTrue(fake.touchCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())

        // Bad signature / unknown client / revoked client are all 401 and never
        // reach the rate limiter, touch or audit.
        val client = fake.clients.values.first()
        val badSig = signedRequest(fake, "GET", "/v1/sms").copy(
            headers = signedRequest(fake, "GET", "/v1/sms").headers + ("x-nonce" to "other-nonce")
        )
        val rejected = api(fake).handle(badSig)
        assertEquals(401, rejected.status)
        assertEquals("unauthorized", rejected.json.getJSONObject("error").getString("code"))
        assertEquals("bad signature", rejected.json.getJSONObject("error").getString("message"))
        assertNotNull(client)
        assertTrue(fake.rateCalls.isEmpty())
        assertTrue(fake.touchCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())
    }

    @Test
    fun rate_limited_is_429_and_does_not_touch_client() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = fake.apiSettings.copy(rateLimitPerMin = 17)
        fake.ratePolicy = { _, _ -> false }
        val response = api(fake).handle(signedRequest(fake, "GET", "/v1/sms", rawQuery = "days=3", client = client))
        assertEquals(429, response.status)
        val body = response.json
        assertFalse(body.getBoolean("ok"))
        assertEquals("rate_limited", body.getJSONObject("error").getString("code"))
        assertEquals("slow down", body.getJSONObject("error").getString("message"))
        assertEquals(listOf(client.id to 17), fake.rateCalls)
        assertTrue(fake.touchCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())

        // Allowed by the limiter: touch happens once with the client's IP.
        fake.ratePolicy = { _, _ -> true }
        val ok = api(fake).handle(
            signedRequest(fake, "GET", "/v1/unknown", rawQuery = "x=1", client = client, ip = "10.0.0.9")
        )
        assertEquals(404, ok.status)
        assertEquals(listOf(client.id to "10.0.0.9"), fake.touchCalls)
        assertEquals(2, fake.rateCalls.size)
    }

    @Test
    fun unknown_authenticated_route_is_404_and_audited() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        val response = api(fake).handle(
            signedRequest(
                fake,
                "GET",
                "/v1/nope",
                rawQuery = "a=1&b=2",
                client = client,
                ip = "192.168.1.77"
            )
        )
        assertEquals(404, response.status)
        val body = response.json
        assertFalse(body.getBoolean("ok"))
        assertEquals("not_found", body.getJSONObject("error").getString("code"))
        assertEquals("not found", body.getJSONObject("error").getString("message"))
        // The 404 body does not echo the requested path.
        assertFalse(response.body.toString().contains("/v1/nope"))

        assertEquals(listOf(client.id to "192.168.1.77"), fake.touchCalls)
        assertEquals(1, fake.auditEntries.size)
        val audit = fake.lastAudit()
        assertEquals(fake.now, audit.ts)
        assertEquals(client.name, audit.clientName)
        assertEquals(client.id, audit.clientId)
        assertEquals("/v1/nope", audit.path)
        assertEquals("a=1&b=2", audit.query)
        assertEquals("192.168.1.77", audit.ip)
        assertEquals(404, audit.status)
        assertEquals(0, audit.count)
    }

    @Test
    fun pair_malformed_json_400_and_wrong_code_401_pair_failed() {
        val fake = FakeBridgeBackend()
        for (bad in listOf("", "{", "not json", "[]", "\"str\"", "123")) {
            val response = api(fake).handle(
                plainRequest("POST", "/v1/pair", body = bad, headers = mapOf("content-type" to "application/json"))
            )
            assertEquals("body $bad", 400, response.status)
            assertEquals("bad_request", response.json.getJSONObject("error").getString("code"))
            assertEquals("body must be JSON", response.json.getJSONObject("error").getString("message"))
        }
        assertTrue(fake.consumeCalls.isEmpty())
        assertTrue(fake.pairCalls.isEmpty())

        val wrong = api(fake).handle(
            plainRequest("POST", "/v1/pair", body = """{"code":"000000","name":"Agent"}""", ip = "192.168.1.50")
        )
        assertEquals(401, wrong.status)
        assertFalse(wrong.json.getBoolean("ok"))
        assertEquals("pair_failed", wrong.json.getJSONObject("error").getString("code"))
        assertEquals("wrong or expired code", wrong.json.getJSONObject("error").getString("message"))
        assertEquals(listOf("000000" to "192.168.1.50"), fake.consumeCalls)
        assertTrue(fake.pairCalls.isEmpty())
        assertTrue(fake.auditEntries.isEmpty())
    }

    @Test
    fun pair_success_returns_token_once_and_consumes_code() {
        val fake = FakeBridgeBackend()
        fake.validPairCodes.add("123456")
        fake.pairResult = PairedResult(
            PairedClient(
                id = "new-client-id",
                name = "DSH-PC",
                token = "new-client-token",
                createdAt = fake.now,
                lastActiveAt = 0L,
                lastIp = "192.168.1.50",
                requestCount = 0L,
                revoked = false
            ),
            "new-client-token"
        )
        val ip = "192.168.1.50"
        val response = api(fake).handle(
            plainRequest(
                "POST",
                "/v1/pair",
                body = """{"code":"123456","name":"DSH-PC"}""",
                headers = mapOf("content-type" to "application/json"),
                ip = ip
            )
        )
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals("new-client-id", body.getString("client_id"))
        assertEquals("DSH-PC", body.getString("client_name"))
        assertEquals("new-client-token", body.getString("token"))
        assertEquals(
            "store the token on the agent side; the phone never shows it again",
            body.getString("note")
        )
        assertEquals(listOf("123456" to ip), fake.consumeCalls)
        assertEquals(listOf("DSH-PC" to ip), fake.pairCalls)

        // The code is one-shot: the second attempt fails and never pairs again.
        val again = api(fake).handle(
            plainRequest(
                "POST",
                "/v1/pair",
                body = """{"code":"123456","name":"DSH-PC"}""",
                headers = mapOf("content-type" to "application/json"),
                ip = ip
            )
        )
        assertEquals(401, again.status)
        assertEquals("pair_failed", again.json.getJSONObject("error").getString("code"))
        assertEquals(1, fake.pairCalls.size)

        // Missing name defaults to "agent"; surrounding whitespace in the body is fine.
        fake.validPairCodes.add("654321")
        val unnamed = api(fake).handle(
            plainRequest(
                "POST",
                "/v1/pair",
                body = "  {\"code\":\"654321\"}  ",
                headers = mapOf("content-type" to "application/json"),
                ip = ip
            )
        )
        assertEquals(200, unnamed.status)
        assertEquals("agent", fake.pairCalls.last().first)
        assertNull(unnamed.json.optJSONObject("error"))
    }
}
