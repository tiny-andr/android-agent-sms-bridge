package com.tinyandr.smsbridge.client.harness

import java.net.URI
import java.net.URLDecoder
import java.security.SecureRandom
import java.security.cert.X509Certificate
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

/**
 * An independent implementation of the request signing recipe from `API.md`
 * (`METHOD \\n PATH \\n RAW_QUERY \\n TIMESTAMP \\n NONCE`, HMAC-SHA256 hex).
 *
 * Deliberately *not* production code: the fake server and a few tests need to
 * build valid (and deliberately invalid) requests without depending on the code
 * under test, otherwise a signing bug would cancel itself out.
 */
object Signing {
    fun canonical(
        method: String,
        path: String,
        rawQuery: String,
        timestampMs: Long,
        nonce: String,
    ): String = "$method\n$path\n$rawQuery\n$timestampMs\n$nonce"

    fun hmacHex(token: String, canonical: String): String {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(token.toByteArray(Charsets.UTF_8), "HmacSHA256"))
        return CertFixtures.hex(mac.doFinal(canonical.toByteArray(Charsets.UTF_8)))
    }

    fun headers(
        clientId: String,
        token: String,
        method: String,
        path: String,
        rawQuery: String = "",
        timestampMs: Long = System.currentTimeMillis(),
        nonce: String = randomNonce(),
    ): Map<String, String> {
        val signature = hmacHex(token, canonical(method, path, rawQuery, timestampMs, nonce))
        return mapOf(
            "X-Client-Id" to clientId,
            "X-Timestamp" to timestampMs.toString(),
            "X-Nonce" to nonce,
            "X-Signature" to signature,
        )
    }

    fun randomNonce(): String =
        ByteArray(12).also { SecureRandom().nextBytes(it) }.let(CertFixtures::hex)

    /** `application/x-www-form-urlencoded` query → map (space handled as `+`). */
    fun parseQuery(raw: String): Map<String, String> =
        raw.split('&')
            .filter { it.isNotEmpty() }
            .associate { part ->
                val eq = part.indexOf('=')
                val key = if (eq < 0) part else part.substring(0, eq)
                val value = if (eq < 0) "" else part.substring(eq + 1)
                URLDecoder.decode(key, "UTF-8") to URLDecoder.decode(value, "UTF-8")
            }
}

/**
 * Minimal HTTPS client that trusts anything, so tests can talk to
 * [FakeBridgeServer] without going through the code under test.
 */
object TlsTestClient {
    data class Response(val status: Int, val body: String)

    fun trustAllContext(): SSLContext {
        val trustAll = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
            override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        return SSLContext.getInstance("TLS").apply {
            init(null, arrayOf<TrustManager>(trustAll), SecureRandom())
        }
    }

    fun request(
        url: String,
        method: String = "GET",
        headers: Map<String, String> = emptyMap(),
        body: String? = null,
    ): Response {
        val connection = URI.create(url).toURL().openConnection() as HttpsURLConnection
        connection.sslSocketFactory = trustAllContext().socketFactory
        connection.hostnameVerifier = HostnameVerifier { _, _ -> true }
        connection.requestMethod = method
        connection.connectTimeout = 5_000
        connection.readTimeout = 5_000
        headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
        if (body != null) {
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json; charset=utf-8")
            connection.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
        }
        val status = connection.responseCode
        val stream = if (status >= 400) connection.errorStream else connection.inputStream
        val text = stream?.use { it.readBytes().toString(Charsets.UTF_8) } ?: ""
        connection.disconnect()
        return Response(status, text)
    }
}
