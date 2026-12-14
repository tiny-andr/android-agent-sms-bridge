package com.tinyandr.smsbridge.client.harness

import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.X509Certificate

/**
 * The two self-signed certificates checked into `src/test/resources`.
 *
 * Both are throwaway PKCS#12 files generated once with the JDK's keytool (the
 * exact command is in `docs/android-client.md`). [MAIN_FINGERPRINT] and
 * [ALT_FINGERPRINT] are the SHA-256 of each certificate's DER bytes in lowercase
 * hex — the same value a real phone shows on its pairing screen. If a fixture is
 * ever regenerated, update the constants or the tests will fail on purpose: the
 * point of these numbers is that they were captured from a *real* certificate,
 * not computed from the one under test.
 */
object CertFixtures {
    const val MAIN_P12 = "test-server.p12"
    const val ALT_P12 = "test-server-alt.p12"
    const val STORE_PASS = "testpass"
    const val ALIAS = "server"

    /** `test-server.p12` — CN=test-server, SAN=IP:127.0.0.1 */
    const val MAIN_FINGERPRINT =
        "23e2637fe9acf3c2c12886fec7953eb366bd554a61debe0205d49a8d383dd4d3"

    /** `test-server-alt.p12` — a second, unrelated certificate ("证书变了" case). */
    const val ALT_FINGERPRINT =
        "28968ee37b50d5181dcc651e692a971f98f81c4a4c14cd3fb2c3dcda743f3d2b"

    fun loadKeyStore(resource: String = MAIN_P12): KeyStore {
        val stream = CertFixtures::class.java.classLoader.getResourceAsStream(resource)
            ?: error(
                "missing test fixture $resource — regenerate it into " +
                    "android/client/src/test/resources/ (see docs/android-client.md)"
            )
        return KeyStore.getInstance("PKCS12").apply {
            stream.use { load(it, STORE_PASS.toCharArray()) }
        }
    }

    fun certificate(resource: String = MAIN_P12): X509Certificate =
        loadKeyStore(resource).getCertificate(ALIAS) as X509Certificate

    /** Lowercase hex SHA-256 of the certificate actually stored in [resource]. */
    fun fingerprintOf(resource: String = MAIN_P12): String = fingerprintOf(certificate(resource))

    fun fingerprintOf(cert: X509Certificate): String =
        hex(MessageDigest.getInstance("SHA-256").digest(cert.encoded))

    /** Windows-client style human form: `23 E2 63 ...` (uppercase pairs, spaces). */
    fun pretty(fingerprint: String): String =
        fingerprint.uppercase().chunked(2).joinToString(" ")

    fun hex(bytes: ByteArray): String = bytes.joinToString("") { byte ->
        ((byte.toInt() and 0xff) + 0x100).toString(16).substring(1)
    }
}
