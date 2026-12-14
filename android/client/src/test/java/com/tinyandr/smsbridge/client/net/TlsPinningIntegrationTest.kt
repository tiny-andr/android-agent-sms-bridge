package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.harness.CertFixtures
import com.tinyandr.smsbridge.client.harness.FakeBridgeServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The "证书变了" scenario: a host answers at the same address but presents a
 * different certificate than the one pinned at pairing time.
 *
 * The pairing code and the token must never reach such a host, so these tests
 * assert both the error code (`tls`) and, for pairing, that the fake phone
 * received *zero* HTTP requests — a failed TLS handshake happens before any
 * request line, which is what makes the check useful.
 */
class TlsPinningIntegrationTest {

    private lateinit var api: BridgeApiImpl

    @Before
    fun setUp() {
        api = BridgeApiImpl()
    }

    @Test
    fun probeReportsWhateverCertificateTheHostPresents() {
        val alt = FakeBridgeServer(p12Resource = CertFixtures.ALT_P12)
        try {
            val probe = api.probe(alt.baseUrl)

            assertEquals(CertFixtures.ALT_FINGERPRINT, probe.fingerprint)
            assertEquals(CertFixtures.pretty(CertFixtures.ALT_FINGERPRINT), probe.prettyFingerprint)
            assertFalse(probe.prettyFingerprint == CertFixtures.pretty(CertFixtures.MAIN_FINGERPRINT))
        } finally {
            alt.close()
        }
    }

    @Test
    fun pairNeverSendsTheCodeToAChangedCertificate() {
        val alt = FakeBridgeServer(p12Resource = CertFixtures.ALT_P12)
        try {
            val error = assertThrows(BridgeException::class.java) {
                api.pair(
                    alt.baseUrl,
                    "123456",
                    "DSH-Test",
                    expectedFingerprint = CertFixtures.MAIN_FINGERPRINT,
                )
            }

            assertEquals("tls", error.code)
            assertReadableCertificateMessage(error)
            assertEquals(
                "the pairing code must not reach a host whose certificate does not match",
                0,
                alt.pairAttempts(),
            )
            assertTrue(
                "no HTTP request may be made to an unverified host, got: ${alt.requests}",
                alt.requests.isEmpty(),
            )
        } finally {
            alt.close()
        }
    }

    @Test
    fun pairSucceedsWhenThePinnedFingerprintMatches() {
        val alt = FakeBridgeServer(p12Resource = CertFixtures.ALT_P12)
        try {
            val creds = api.pair(
                alt.baseUrl,
                "123456",
                "DSH-Test",
                expectedFingerprint = CertFixtures.ALT_FINGERPRINT,
            )

            assertEquals(CertFixtures.ALT_FINGERPRINT, creds.fingerprint)
            assertTrue(creds.token.isNotEmpty())
            assertEquals(1, alt.pairAttempts())
        } finally {
            alt.close()
        }
    }

    @Test
    fun healthAgainstAChangedCertificateIsATlsError() {
        val alt = FakeBridgeServer(p12Resource = CertFixtures.ALT_P12)
        try {
            val error = assertThrows(BridgeException::class.java) {
                api.health(alt.baseUrl, CertFixtures.MAIN_FINGERPRINT)
            }

            assertEquals("tls", error.code)
            assertReadableCertificateMessage(error)
        } finally {
            alt.close()
        }
    }

    @Test
    fun smsAgainstAChangedCertificateIsATlsError() {
        val alt = FakeBridgeServer(p12Resource = CertFixtures.ALT_P12)
        try {
            val error = assertThrows(BridgeException::class.java) {
                api.sms(
                    alt.baseUrl,
                    CertFixtures.MAIN_FINGERPRINT,
                    BridgeCreds("client-1", "irrelevant-token"),
                    SmsQuery(box = "all", limit = 10),
                )
            }

            assertEquals("tls", error.code)
            assertReadableCertificateMessage(error)
            assertTrue(
                "the token must not be sent to a host with the wrong certificate",
                alt.requests.isEmpty(),
            )
        } finally {
            alt.close()
        }
    }

    /**
     * "Readable" means a human can act on it: it names the certificate problem
     * and it does not leak the token. The exact wording is the implementation's
     * choice (the app ships three languages), so both Chinese and English are
     * accepted.
     */
    private fun assertReadableCertificateMessage(error: BridgeException) {
        val message = error.message.orEmpty()
        assertTrue("certificate error needs a message, was blank", message.isNotBlank())
        val mentionsCertificate = message.contains("证书") ||
            message.contains("指纹") ||
            message.contains("不匹配") ||
            message.contains("certificate", ignoreCase = true) ||
            message.contains("fingerprint", ignoreCase = true)
        assertTrue("message should explain the certificate changed, was: $message", mentionsCertificate)
        assertFalse("message must not leak a token, was: $message", message.contains("irrelevant-token"))
    }
}
