package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.SimInfo
import com.tinyandr.smsbridge.client.model.SmsRow
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.security.cert.CertificateException
import javax.net.ssl.SSLException
import javax.net.ssl.SSLHandshakeException

/**
 * Pins the wire format down against the values the phone `Auth.kt`, the JS
 * client, the Python client and `windows-rust/src/smsbridge.rs` all agree on.
 *
 * If one of these fails, the reader would get 401 on every request instead of
 * showing the user their SMS, so the vectors are copied verbatim from the Rust
 * test module (`smsbridge.rs`, `mod tests`).
 */
class BridgeProtocolTest {

    // ------------------------------------------------------------------ signing

    @Test
    fun `canonical string joins with newlines in the documented order`() {
        assertEquals(
            "GET\n/v1/sms\nbox=all&limit=200\n1700000000000\nabcdef0123456789abcdef01",
            BridgeProtocol.canonical("GET", "/v1/sms", "box=all&limit=200", "1700000000000", "abcdef0123456789abcdef01"),
        )
        // An empty query still produces the empty line, not a dropped one.
        assertEquals("GET\n/v1/health\n\n1\nab", BridgeProtocol.canonical("GET", "/v1/health", "", "1", "ab"))
    }

    @Test
    fun `signature matches the known vector shared by js python rust and the phone`() {
        val canonical = BridgeProtocol.canonical(
            "GET",
            "/v1/sms",
            "box=all&limit=200",
            "1700000000000",
            "abcdef0123456789abcdef01",
        )
        assertEquals(
            "c7a8060e17b23ce662603b8c050af5fce4871b548ab026d8bb1620c06a80531c",
            BridgeProtocol.sign("test-token", canonical),
        )
    }

    @Test
    fun `signature is lowercase hex of 32 bytes and depends on the token`() {
        val canonical = "GET\n/v1/whoami\n\n1\nab"
        val signature = BridgeProtocol.sign("token-a", canonical)
        assertEquals(64, signature.length)
        assertTrue(signature.all { it in "0123456789abcdef" })
        assertNotEquals(signature, BridgeProtocol.sign("token-b", canonical))
    }

    @Test
    fun `nonce is 24 lowercase hex chars and does not repeat`() {
        val first = BridgeProtocol.randomNonce()
        val second = BridgeProtocol.randomNonce()
        assertEquals(24, first.length)
        assertTrue(first.all { it in "0123456789abcdef" })
        assertNotEquals(first, second)
    }

    // ------------------------------------------------------------------ address

    @Test
    fun `normalizeBase follows the rust client`() {
        assertEquals("https://192.168.1.5:8787", BridgeProtocol.normalizeBase("http://192.168.1.5:8787/"))
        assertEquals("https://192.168.1.5:8787", BridgeProtocol.normalizeBase("192.168.1.5"))
        assertEquals("https://192.168.1.5:8787", BridgeProtocol.normalizeBase(" https://192.168.1.5 "))
        assertEquals("https://192.168.1.5:8787", BridgeProtocol.normalizeBase("https://192.168.1.5:8787///"))
    }

    @Test
    fun `normalizeBase keeps an explicit port and drops path and query`() {
        assertEquals("https://phone.local:9443", BridgeProtocol.normalizeBase("HTTPS://Phone.Local:9443"))
        assertEquals("https://192.168.1.5:9999", BridgeProtocol.normalizeBase("https://192.168.1.5:9999/v1/sms?days=3"))
        assertEquals("https://[::1]:8787", BridgeProtocol.normalizeBase("[::1]"))
        assertEquals("https://[fe80::1]:9000", BridgeProtocol.normalizeBase("https://[FE80::1]:9000"))
    }

    @Test
    fun `normalizeBase rejects empty malformed and out of range input`() {
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("   ") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("ftp://192.168.1.5") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("192.168.1.5:abc") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("192.168.1.5:0") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("192.168.1.5:70000") }
        assertThrows(BridgeException::class.java) { BridgeProtocol.normalizeBase("https://user:pw@192.168.1.5") }
    }

    @Test
    fun `host and port round trip from a normalized base`() {
        assertEquals("192.168.1.5", BridgeProtocol.hostOf("https://192.168.1.5:8787"))
        assertEquals(8787, BridgeProtocol.portOf("https://192.168.1.5:8787"))
        assertEquals("::1", BridgeProtocol.hostOf("https://[::1]:9000"))
        assertEquals(9000, BridgeProtocol.portOf("https://[::1]:9000"))
    }

    // -------------------------------------------------------------------- query

    @Test
    fun `component encoding matches urlsearchparams`() {
        assertEquals("a+b", BridgeProtocol.encodeComponent("a b"))
        assertEquals("%E4%B8%AD%E5%9B%BD", BridgeProtocol.encodeComponent("中国"))
        assertEquals("*-._", BridgeProtocol.encodeComponent("*-._"))
        // Only a space becomes '+', a literal plus is percent-encoded.
        assertEquals("%2B", BridgeProtocol.encodeComponent("+"))
        assertEquals("%26%3D%25%23", BridgeProtocol.encodeComponent("&=%#"))
        assertEquals("%2F%3F", BridgeProtocol.encodeComponent("/?"))
    }

    @Test
    fun `sms query is built in the documented order`() {
        val query = BridgeProtocol.queryOf(
            SmsQuery(
                box = "all",
                limit = 200,
                days = 30,
                address = "10086,95588",
                slot = 1,
                offset = 400,
                sinceId = 99,
                q = "验证 码",
                purpose = "full",
            ),
        )
        assertEquals(
            "box=all&limit=200&days=30&address=10086%2C95588&slot=1&offset=400" +
                "&since_id=99&q=%E9%AA%8C%E8%AF%81+%E7%A0%81&purpose=full",
            query,
        )
    }

    @Test
    fun `sms query skips empty optional values but always sends box and limit`() {
        assertEquals("box=inbox&limit=50", BridgeProtocol.queryOf(SmsQuery()))
        assertEquals("box=all&limit=200", BridgeProtocol.queryOf(SmsQuery(box = "all", limit = 200)))
        assertEquals(
            "box=all&limit=200&since_id=1234",
            BridgeProtocol.queryOf(SmsQuery(box = "all", limit = 200, sinceId = 1234L)),
        )
        assertEquals(
            "box=all&limit=200&days=7",
            BridgeProtocol.queryOf(SmsQuery(box = "all", limit = 200, days = 7, address = "", q = "")),
        )
    }

    // ------------------------------------------------------------- fingerprints

    @Test
    fun `fingerprint helpers match the rust vectors`() {
        assertEquals(
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
            BridgeProtocol.fingerprintOf("hello".toByteArray()),
        )
        assertEquals("1D 96 B0 E7", BridgeProtocol.prettyFingerprint("1d96b0e7"))
        assertEquals(95, BridgeProtocol.prettyFingerprint("a".repeat(64)).length)
        assertEquals("1d96b0e7", BridgeProtocol.normalizeFingerprint("1D:96:B0:E7"))
        assertEquals("1d96b0e7", BridgeProtocol.normalizeFingerprint("1D 96 B0 E7"))
        assertEquals("1d96b0e7", BridgeProtocol.normalizeFingerprint("1d96b0e7"))
    }

    @Test
    fun `requireFingerprint refuses to fall back to trusting anything`() {
        assertEquals("a".repeat(64), BridgeProtocol.requireFingerprint("AA ".repeat(32)))
        val error = assertThrows(BridgeException::class.java) { BridgeProtocol.requireFingerprint("") }
        assertEquals("tls", error.code)
        assertEquals("tls", assertThrows(BridgeException::class.java) { BridgeProtocol.requireFingerprint("abcd") }.code)
    }

    @Test
    fun `pem and der round trip`() {
        val der = ByteArray(100) { it.toByte() }
        val pem = BridgeProtocol.derToPem(der)
        assertTrue(pem.startsWith("-----BEGIN CERTIFICATE-----\n"))
        assertTrue(pem.endsWith("\n-----END CERTIFICATE-----\n"))
        // 100 DER bytes are 136 base64 chars: two full 64-char lines, then a short one.
        assertEquals(2, pem.lineSequence().count { it.length == 64 })
        assertTrue(BridgeProtocol.pemToDer(pem).contentEquals(der))
        val tiny = "hello".toByteArray()
        assertTrue(BridgeProtocol.pemToDer(BridgeProtocol.derToPem(tiny)).contentEquals(tiny))
    }

    @Test
    fun `pem decoding tolerates a certificate wrapped at a different width`() {
        val der = ByteArray(150) { it.toByte() }
        val pem = BridgeProtocol.derToPem(der)
        val rewrapped = pem.lines()
            .filter { !it.startsWith("-----") && it.isNotEmpty() }
            .joinToString("\n")
        assertTrue(BridgeProtocol.pemToDer(rewrapped).contentEquals(der))
    }

    // --------------------------------------------------------------------- json

    @Test
    fun `health parses every field including sims`() {
        val json = JSONObject(
            """
            {"ok":true,"app":"SmsBridge","version":"1.0.0","android":"16","sdk":36,
             "model":"Pixel 9","battery":87,"charging":true,"uptime_s":1234,
             "paired_clients":1,"pending_events":3,"latest_seq":12,
             "server_time":1762345678901,"verification_code_blocked":true,
             "sims":[{"slot":0,"sub_id":1,"carrier":"中国电信","number":"+8613800000000"},
                     {"slot":1,"sub_id":2,"carrier":"中国移动","number":""}]}
            """.trimIndent(),
        )
        val health = BridgeProtocol.parseHealth(json, now = 42L)
        assertEquals("Pixel 9", health.model)
        assertEquals("16", health.android)
        assertEquals(36, health.sdk)
        assertEquals("1.0.0", health.appVersion)
        assertEquals(87, health.battery)
        assertTrue(health.charging)
        assertEquals(1234L, health.uptimeS)
        assertEquals(1, health.pairedClients)
        assertEquals(3, health.pendingEvents)
        assertEquals(12L, health.latestSeq)
        assertEquals(1762345678901L, health.serverTime)
        assertTrue(health.verificationCodeBlocked)
        assertEquals(42L, health.fetchedAt)
        assertEquals(
            listOf(
                SimInfo(slot = 0, subId = 1, carrier = "中国电信", number = "+8613800000000"),
                SimInfo(slot = 1, subId = 2, carrier = "中国移动", number = ""),
            ),
            health.sims,
        )
    }

    @Test
    fun `health defaults every missing field`() {
        val health = BridgeProtocol.parseHealth(JSONObject("{}"), now = 7L)
        assertEquals(HealthInfo(fetchedAt = 7L), health)
        assertEquals(-1, health.battery)
        assertEquals(0L, health.serverTime)
        assertTrue(health.sims.isEmpty())
        // A sim entry without fields must not blow up the whole response.
        val partial = BridgeProtocol.parseHealth(JSONObject("""{"sims":[{"slot":1},null]}"""), now = 1L)
        assertEquals(1, partial.sims.size)
        assertEquals(SimInfo(slot = 1, subId = 0, carrier = "", number = ""), partial.sims[0])
    }

    @Test
    fun `sms rows parse with defaults for a row that omit fields`() {
        val json = JSONObject(
            """
            {"ok":true,"count":2,"messages":[
              {"id":12345,"address":"10086","date":1762345600000,"type":"inbox",
               "slot":0,"sub_id":1,"carrier":"中国电信","sim_number":"+8613800000000",
               "read":true,"body":"【中国电信】您的验证码是 836291"},
              {"id":2}
            ]}
            """.trimIndent(),
        )
        val rows = BridgeProtocol.parseSmsRows(json)
        assertEquals(2, rows.size)
        assertEquals(
            SmsRow(
                id = 12345L,
                address = "10086",
                body = "【中国电信】您的验证码是 836291",
                date = 1762345600000L,
                type = "inbox",
                slot = 0,
                subId = 1,
                carrier = "中国电信",
                simNumber = "+8613800000000",
                read = true,
            ),
            rows[0],
        )
        assertEquals(SmsRow(2L, "", "", 0L, "", 0, 0, "", "", false), rows[1])
    }

    @Test
    fun `sms rows fall back to masked_body and to an empty list`() {
        val otp = JSONObject(
            """{"messages":[{"id":1,"masked_body":"验证码 ****","otp":"123456"}]}""",
        )
        assertEquals("验证码 ****", BridgeProtocol.parseSmsRows(otp)[0].body)
        assertTrue(BridgeProtocol.parseSmsRows(JSONObject("{\"ok\":true}")).isEmpty())
        assertTrue(BridgeProtocol.parseSmsRows(JSONObject("{\"messages\":[]}")).isEmpty())
    }

    // ------------------------------------------------------------------- errors

    @Test
    fun `error body is mapped onto the exception`() {
        val error = BridgeProtocol.fail(
            401,
            """{"ok":false,"error":{"code":"unauthorized","message":"bad signature"}}""",
            fallback = "手机端返回错误",
        )
        assertEquals("bad signature", error.message)
        assertEquals("unauthorized", error.code)
        assertEquals(401, error.status)
        assertTrue(error.isUnauthorized)
        assertTrue(error.payload!!.contains("unauthorized"))
    }

    @Test
    fun `errors without a json body fall back to http status and caller text`() {
        val http = BridgeProtocol.fail(500, "<html>boom</html>", fallback = "")
        assertEquals("http_500", http.code)
        assertEquals("HTTP 500", http.message)
        assertEquals(500, http.status)

        val emptyBody = BridgeProtocol.fail(0, "", fallback = "网络错误")
        assertEquals("network", emptyBody.code)
        assertEquals("网络错误", emptyBody.message)

        val noErrorObject = BridgeProtocol.fail(403, """{"ok":false}""", fallback = "手机端返回错误")
        assertEquals("http_403", noErrorObject.code)
        assertEquals("手机端返回错误", noErrorObject.message)
    }

    @Test
    fun `a 401 from pairing becomes the human readable pairing code message`() {
        val error = BridgeProtocol.fail(
            401,
            """{"ok":false,"error":{"code":"pair_failed","message":"wrong or expired code"}}""",
            fallback = "配对失败",
        )
        val friendly = BridgeProtocol.unauthorizedPair(error)
        assertEquals("配对码错误或已过期（5 分钟有效、一次性）", friendly.message)
        assertEquals("pair_failed", friendly.code)
        assertEquals(401, friendly.status)

        // A non-401 keeps its own message.
        val other = BridgeProtocol.fail(500, "boom", fallback = "配对失败")
        assertEquals("配对失败", BridgeProtocol.unauthorizedPair(other).message)
    }

    @Test
    fun `transport failures become actionable chinese messages with a code`() {
        val pinned = BridgeProtocol.transportError(
            SSLHandshakeException("certificate pinned mismatch: the phone's certificate changed"),
        )
        assertEquals(
            "tls",
            BridgeProtocol.transportError(
                SSLHandshakeException("javax.net.ssl.SSLHandshakeException: certificate pinned mismatch: changed"),
            ).code,
        )
        assertEquals(
            "tls",
            BridgeProtocol.transportError(
                SSLHandshakeException("PKIX path building failed: unable to find valid certification path"),
            ).code,
        )
        assertEquals("timeout", BridgeProtocol.transportError(SocketTimeoutException("Read timed out")).code)
        assertEquals("network", BridgeProtocol.transportError(ConnectException("Connection refused: connect")).code)
        assertEquals(
            "protocol",
            BridgeProtocol.transportError(SSLException("Unrecognized SSL message, plaintext connection?")).code,
        )
        // Unknown failures keep their message instead of a generic one.
        assertEquals("weird", BridgeProtocol.transportError(Exception("weird")).message)
        assertEquals("network", BridgeProtocol.transportError(Exception("weird")).code)
        // The pinned-check message is the one the user has to act on.
        assertTrue(pinned.message!!.contains("请重新配对"))
        assertTrue(
            BridgeProtocol.transportError(ConnectException("Connection refused")).message!!
                .contains("连接被拒绝"),
        )
    }

    @Test
    fun `certificate causes hidden under a wrapper are still detected`() {
        val wrapped = SSLHandshakeException("handshake failed").apply {
            initCause(CertificateException("certificate pinned mismatch"))
        }
        assertEquals("tls", BridgeProtocol.transportError(wrapped).code)
        assertTrue(BridgeProtocol.describe(wrapped).contains("pinned mismatch"))
    }
}
