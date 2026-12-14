package com.tinyandr.smsbridge.client.net

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/**
 * Behaviour that must happen *before* any socket is opened: an unpinned phone is
 * never contacted, and a caller cannot accidentally downgrade to "trust
 * anything" by passing an empty fingerprint.
 *
 * Everything here fails fast (no server is started), so it also documents that
 * the failure is a [BridgeException] the UI can show, not an IOException.
 */
class BridgeApiImplTest {

    private val api = BridgeApiImpl()

    @Test
    fun `constructs with no arguments and with an explicit timeout`() {
        assertEquals(12000, BridgeApiImpl().timeoutMs)
        assertEquals(3000, BridgeApiImpl(3000).timeoutMs)
    }

    @Test
    fun `signed calls refuse an empty fingerprint instead of trusting anything`() {
        val sms = assertThrows(BridgeException::class.java) {
            api.sms("192.168.1.5", "", BridgeCreds("cid", "token"), SmsQuery())
        }
        assertEquals("tls", sms.code)
        assertEquals(BridgeProtocol.NOT_PINNED, sms.message)

        val whoami = assertThrows(BridgeException::class.java) {
            api.whoami("192.168.1.5", "", BridgeCreds("cid", "token"))
        }
        assertEquals("tls", whoami.code)

        val revoke = assertThrows(BridgeException::class.java) {
            api.revokeSelf("192.168.1.5", "", BridgeCreds("cid", "token"))
        }
        assertEquals("tls", revoke.code)
    }

    @Test
    fun `health without trustAny needs a usable pin`() {
        val empty = assertThrows(BridgeException::class.java) { api.health("192.168.1.5", "") }
        assertEquals("tls", empty.code)

        val rubbish = assertThrows(BridgeException::class.java) { api.health("192.168.1.5", "zzzz") }
        assertEquals("tls", rubbish.code)
    }

    @Test
    fun `pairing with a malformed expected fingerprint never dials`() {
        val error = assertThrows(BridgeException::class.java) {
            api.pair("192.168.1.5", "123456", "reader", expectedFingerprint = "not-a-fingerprint")
        }
        assertEquals("tls", error.code)
        assertEquals(BridgeProtocol.CERT_PIN_INVALID, error.message)
    }

    @Test
    fun `a blank or malformed address is rejected everywhere`() {
        assertThrows(BridgeException::class.java) { api.probe("   ") }
        assertThrows(BridgeException::class.java) { api.probe("ftp://192.168.1.5") }
        assertThrows(BridgeException::class.java) {
            api.sms("192.168.1.5:abc", "a".repeat(64), BridgeCreds("cid", "token"), SmsQuery())
        }
    }

    @Test
    fun `pair body trims the code and defaults an empty name`() {
        val body = JSONObject(BridgeProtocol.pairBody(" 123456 ", "   "))
        assertEquals("123456", body.getString("code"))
        assertEquals(BridgeProtocol.DEFAULT_CLIENT_NAME, body.getString("name"))

        val named = JSONObject(BridgeProtocol.pairBody("654321", "备用机"))
        assertEquals("654321", named.getString("code"))
        assertEquals("备用机", named.getString("name"))
    }

    @Test
    fun `an unusable pin surfaces as a tls BridgeException without a payload`() {
        val error = assertThrows(BridgeException::class.java) { api.health("192.168.1.5", "short") }
        assertEquals("tls", error.code)
        assertEquals(null, error.payload)
    }
}
