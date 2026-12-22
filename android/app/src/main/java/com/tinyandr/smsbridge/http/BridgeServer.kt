package com.tinyandr.smsbridge.http

import android.content.Context
import fi.iki.elonen.NanoHTTPD
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.Locale

/**
 * Adapter between NanoHTTPD's TLS [IHTTPSession] and the pure JVM [BridgeApi].
 *
 * This class only translates transport details:
 *   - method / path / raw query string / remote IP
 *   - header names lowered to match the API contract
 *   - request body text obtained through NanoHTTPD's `parseBody`
 *   - [ApiResponse] written back as a fixed-length JSON response
 *
 * All protocol logic (public routes, pairing, HMAC auth, rate limiting, SMS,
 * OTP masking, events, stats, audit) lives in [BridgeApi] and is covered by
 * plain JVM unit tests. There is no test switch, debug port or extra component
 * in the APK; the production request path is exactly this thin adapter.
 */
class BridgeServer(private val ctx: Context, port: Int) : NanoHTTPD(port) {

    private val startedAt = System.currentTimeMillis()
    private val backend = AndroidBridgeBackend(ctx, startedAt)
    private val api = BridgeApi(backend)

    init {
        // TLS is mandatory: the API carries SMS bodies and pairing tokens.
        val sc = TlsServer.sslContext(ctx)
        makeSecure(sc.serverSocketFactory, null)
    }

    override fun serve(session: IHTTPSession): Response {
        return try {
            val method = session.method?.name ?: "GET"
            val path = session.uri ?: "/"
            val rawQuery = session.queryParameterString ?: ""
            val ip = session.remoteIpAddress ?: ""
            val body = readRequestBody(session)
            val request = buildApiRequest(
                method = method,
                path = path,
                rawQuery = rawQuery,
                ip = ip,
                headers = session.headers,
                body = body
            )
            val response = api.handle(request)
            json(response.status, response.body)
        } catch (t: Throwable) {
            // BridgeApi.handle already maps handler exceptions to a fixed
            // internal_error body; this guards the adapter itself and never
            // echoes exception text.
            json(500, internalErrorBody())
        }
    }

    private fun readRequestBody(session: IHTTPSession): String {
        return try {
            val files = HashMap<String, String>()
            session.parseBody(files)
            files["postData"] ?: ""
        } catch (t: Throwable) {
            ""
        }
    }

    private fun json(status: Int, body: JSONObject): Response {
        val bytes = body.toString().toByteArray(Charsets.UTF_8)
        return newFixedLengthResponse(
            statusFor(status),
            "application/json; charset=utf-8",
            ByteArrayInputStream(bytes),
            bytes.size.toLong()
        )
    }

    private fun statusFor(code: Int): Response.IStatus = object : Response.IStatus {
        override fun getDescription(): String = "$code ${reasonPhrase(code)}"
        override fun getRequestStatus(): Int = code
    }

    private fun reasonPhrase(code: Int): String = when (code) {
        200 -> "OK"
        400 -> "Bad Request"
        401 -> "Unauthorized"
        403 -> "Forbidden"
        404 -> "Not Found"
        405 -> "Method Not Allowed"
        413 -> "Payload Too Large"
        415 -> "Unsupported Media Type"
        429 -> "Too Many Requests"
        500 -> "Internal Server Error"
        else -> "Error"
    }

    companion object {
        internal fun internalErrorBody(): JSONObject =
            JSONObject()
                .put("ok", false)
                .put(
                    "error",
                    JSONObject().put("code", "internal_error").put("message", "internal error")
                )
    }
}

/**
 * Lower-case every header name so `BridgeApi` can look up `x-client-id`,
 * `x-timestamp`, `x-nonce`, `x-signature` regardless of how the client cased
 * them on the wire. Values are preserved verbatim.
 */
internal fun lowercaseHeaderMap(headers: Map<String, String>?): Map<String, String> {
    if (headers == null) return emptyMap()
    val out = LinkedHashMap<String, String>(headers.size)
    for ((name, value) in headers) {
        out[name.lowercase(Locale.ROOT)] = value ?: ""
    }
    return out
}

/**
 * Pure translation from adapter inputs to an [ApiRequest]. Kept top-level so
 * JVM tests can verify raw-query preservation and header lowering without
 * constructing a NanoHTTPD session or loading Android classes.
 */
internal fun buildApiRequest(
    method: String,
    path: String?,
    rawQuery: String?,
    ip: String?,
    headers: Map<String, String>?,
    body: String
): ApiRequest = ApiRequest(
    method = method,
    path = path?.takeIf { it.isNotEmpty() } ?: "/",
    rawQuery = rawQuery ?: "",
    remoteIp = ip ?: "",
    headers = lowercaseHeaderMap(headers),
    body = body
)
