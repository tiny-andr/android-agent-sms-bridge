package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.harness.CertFixtures
import com.tinyandr.smsbridge.client.harness.FakeBridgeServer
import com.tinyandr.smsbridge.client.harness.FakeSms
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * End-to-end tests of [BridgeApiImpl] against [FakeBridgeServer]: a real HTTPS
 * listener whose certificate comes from a checked-in fixture, with the signing
 * rules from `API.md` enforced server side.
 *
 * These tests prove the transport rather than the parsing: the fake phone
 * rejects anything that is not signed over the *raw* query string, so a wrong
 * canonical string, missing headers or a decoded-query signature all fail here.
 */
class ApiIntegrationTest {

    private lateinit var server: FakeBridgeServer
    private lateinit var api: BridgeApiImpl

    @Before
    fun setUp() {
        server = FakeBridgeServer()
        api = BridgeApiImpl()
    }

    @After
    fun tearDown() {
        server.close()
    }

    @Test
    fun probeReportsTheFixtureCertificateAndHealth() {
        val probe = api.probe(server.baseUrl)

        assertEquals(server.baseUrl, probe.baseUrl)
        assertEquals(CertFixtures.MAIN_FINGERPRINT, probe.fingerprint)
        assertEquals(CertFixtures.pretty(CertFixtures.MAIN_FINGERPRINT), probe.prettyFingerprint)
        assertTrue(
            "pretty fingerprint must be uppercase pairs separated by spaces, was: ${probe.prettyFingerprint}",
            Regex("[0-9A-F]{2}( [0-9A-F]{2}){31}").matches(probe.prettyFingerprint),
        )

        val health = probe.health
        assertEquals("Pixel 9 (test)", health.model)
        assertEquals("1.0.0", health.appVersion)
        assertEquals("16", health.android)
        assertEquals(36, health.sdk)
        assertEquals(87, health.battery)
        assertFalse(health.verificationCodeBlocked)
        assertEquals(2, health.sims.size)
        assertEquals("中国电信", health.sims[0].carrier)
        assertEquals(1, health.sims[0].subId)
        assertEquals("", health.sims[1].number)
        assertTrue("fetchedAt should be stamped by the client", health.fetchedAt > 0)
    }

    @Test
    fun probeAcceptsABareHostAndPortAndNormalisesIt() {
        val probe = api.probe("127.0.0.1:${server.port}/")

        assertEquals(server.baseUrl, probe.baseUrl)
        assertEquals(CertFixtures.MAIN_FINGERPRINT, probe.fingerprint)
    }

    @Test
    fun pairReturnsUsableCredentials() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")

        assertTrue(creds.clientId.isNotEmpty())
        assertTrue(creds.token.isNotEmpty())
        assertEquals("DSH-Test", creds.clientName)
        assertEquals(CertFixtures.MAIN_FINGERPRINT, creds.fingerprint)
        assertEquals(1, server.pairAttempts())
    }

    @Test
    fun pairWithWrongCodeFailsWithThePhonesErrorCode() {
        val error = assertThrows(BridgeException::class.java) {
            api.pair(server.baseUrl, "000000", "DSH-Test")
        }

        assertEquals("pair_failed", error.code)
        assertEquals(401, error.status)
        val message = error.message.orEmpty()
        assertTrue("pair failure needs a readable message, was: $message", message.isNotBlank())
        assertTrue(
            "the message should tell the user the code is wrong/expired, was: $message",
            message.contains("配对码") || message.contains("过期") ||
                message.contains("pair", ignoreCase = true),
        )
        assertTrue(
            "no token may leak into the error, was: ${error.message}",
            !message.contains("token"),
        )
    }

    @Test
    fun healthIsParsedWhenTheFingerprintMatches() {
        val health = api.health(server.baseUrl, CertFixtures.MAIN_FINGERPRINT)

        assertEquals("Pixel 9 (test)", health.model)
        assertEquals(2, health.sims.size)
        assertEquals("中国电信", health.sims[0].carrier)
    }

    @Test
    fun signedSmsRequestIsAcceptedAndRowsAreParsed() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")
        val now = System.currentTimeMillis()
        server.addMessages(
            listOf(
                FakeSms(
                    id = 101,
                    address = "10086",
                    body = "【中国电信】您的验证码是 836291，5 分钟内有效。",
                    date = now - 60_000,
                    type = "inbox",
                    slot = 0,
                    subId = 1,
                    carrier = "中国电信",
                    simNumber = "+8613800000000",
                    read = false,
                ),
                FakeSms(
                    id = 102,
                    address = "+8613800138000",
                    body = "第二条中文短信",
                    date = now - 120_000,
                    type = "sent",
                    slot = 1,
                    subId = 2,
                    carrier = "中国联通",
                    simNumber = "",
                    read = true,
                ),
            )
        )

        val rows = api.sms(
            server.baseUrl,
            CertFixtures.MAIN_FINGERPRINT,
            BridgeCreds(creds.clientId, creds.token),
            SmsQuery(box = "all", limit = 200, offset = 0),
        )

        assertEquals(2, rows.size)
        assertEquals(listOf(101L, 102L), rows.map { it.id })

        val inbox = rows.first { it.id == 101L }
        assertEquals("10086", inbox.address)
        assertEquals("【中国电信】您的验证码是 836291，5 分钟内有效。", inbox.body)
        assertEquals(now - 60_000, inbox.date)
        assertEquals("inbox", inbox.type)
        assertEquals(0, inbox.slot)
        assertEquals(1, inbox.subId)
        assertEquals("中国电信", inbox.carrier)
        assertEquals("+8613800000000", inbox.simNumber)
        assertFalse(inbox.read)

        val sent = rows.first { it.id == 102L }
        assertEquals("sent", sent.type)
        assertEquals(1, sent.slot)
        assertEquals(2, sent.subId)
        assertEquals("", sent.simNumber)
        assertTrue(sent.read)

        val recorded = server.requestsTo("/v1/sms").single()
        assertEquals(200, recorded.status)
        assertNotNull("X-Client-Id missing", recorded.clientId)
        assertNotNull("X-Nonce missing", recorded.nonce)
        assertTrue(
            "signature must be 64 hex chars",
            recorded.signature.orEmpty().matches(Regex("[0-9a-fA-F]{64}")),
        )
        assertEquals("all", recorded.params()["box"])
        assertEquals("200", recorded.params()["limit"])
        // offset=0 may be omitted (it means the same); the phone defaults it to 0.
        assertEquals("0", recorded.params()["offset"] ?: "0")
    }

    @Test
    fun chineseSearchTermIsEncodedAndSignedOverTheRawQuery() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")
        val now = System.currentTimeMillis()
        server.addMessages(
            listOf(
                FakeSms(id = 201, address = "10086", body = "验证码 836291", date = now - 1_000),
                FakeSms(id = 202, address = "95588", body = "余额变动 -12.00", date = now - 2_000),
            )
        )

        val rows = api.sms(
            server.baseUrl,
            CertFixtures.MAIN_FINGERPRINT,
            BridgeCreds(creds.clientId, creds.token),
            SmsQuery(box = "all", limit = 50, q = "验证码"),
        )

        assertEquals(1, rows.size)
        assertEquals(201L, rows.single().id)
        val rawQuery = server.requestsTo("/v1/sms").last().rawQuery
        assertTrue(
            "Chinese must be percent-encoded (uppercase hex) before signing, was: $rawQuery",
            rawQuery.contains("%E9%AA%8C%E8%AF%81%E7%A0%81"),
        )
        assertTrue(rawQuery.contains("box=all"))
    }

    @Test
    fun whoamiReturnsThePairedClientName() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")

        val name = api.whoami(
            server.baseUrl,
            CertFixtures.MAIN_FINGERPRINT,
            BridgeCreds(creds.clientId, creds.token),
        )

        assertEquals("DSH-Test", name)
    }

    @Test
    fun wrongTokenIsReportedAsUnauthorized() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")

        val error = assertThrows(BridgeException::class.java) {
            api.sms(
                server.baseUrl,
                CertFixtures.MAIN_FINGERPRINT,
                BridgeCreds(creds.clientId, "not-the-issued-token"),
                SmsQuery(box = "all", limit = 10),
            )
        }

        assertTrue("a revoked/wrong token must be recognised by the UI", error.isUnauthorized)
        assertEquals(401, error.status)
    }

    @Test
    fun revokeSelfKillsTheTokenImmediately() {
        val creds = api.pair(server.baseUrl, "123456", "DSH-Test")
        val bridgeCreds = BridgeCreds(creds.clientId, creds.token)

        api.revokeSelf(server.baseUrl, CertFixtures.MAIN_FINGERPRINT, bridgeCreds)

        val error = assertThrows(BridgeException::class.java) {
            api.sms(server.baseUrl, CertFixtures.MAIN_FINGERPRINT, bridgeCreds, SmsQuery(box = "all"))
        }
        assertTrue(error.isUnauthorized)
        assertEquals(1, server.revokedCount())
    }
}
