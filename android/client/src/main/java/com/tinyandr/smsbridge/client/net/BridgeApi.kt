package com.tinyandr.smsbridge.client.net

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.SmsRow

/**
 * Everything the reader needs from the phone's REST API (`API.md`).
 *
 * Calls are blocking and are always made off the main thread (the repository
 * wraps them in `Dispatchers.IO`). Transport is HTTPS only; the phone's
 * self-signed certificate is pinned by its SHA-256 fingerprint — the same
 * security property the Windows client gets from its rustls verifier.
 */
class BridgeException(
    message: String,
    val code: String = "error",
    val status: Int = 0,
    val payload: String? = null,
    cause: Throwable? = null,
) : Exception(message, cause) {
    /** A revoked / stale token is not a network problem: the UI offers re-pair. */
    val isUnauthorized: Boolean
        get() = status == 401 || code == "unauthorized" ||
            listOf("unknown client", "bad signature", "revoked")
                .any { message?.lowercase()?.contains(it) == true }
}

/** `client_id` + token bought by one pairing code. */
data class BridgeCreds(val clientId: String, val token: String)

/**
 * Parameters of `GET /v1/sms` in the exact order the client sends them, because
 * the signature covers the raw query string (order included).
 */
data class SmsQuery(
    val box: String = "inbox",
    val limit: Int = 50,
    val days: Int? = null,
    val address: String? = null,
    val slot: Int? = null,
    val offset: Int = 0,
    val sinceId: Long? = null,
    val q: String? = null,
    val purpose: String? = null,
)

/** Result of the unsigned TOFU probe: which certificate the phone presented. */
data class ProbeResult(
    val baseUrl: String,
    val fingerprint: String,
    val prettyFingerprint: String,
    val health: HealthInfo,
)

data class PairCredentials(
    val clientId: String,
    val token: String,
    val clientName: String,
    val fingerprint: String,
)

interface BridgeApi {
    /**
     * Fetch the certificate the phone presents without trusting it (TOFU), then
     * call the unsigned `/v1/health` over it. Returns the fingerprint the user
     * can compare with the phone's pairing screen.
     */
    fun probe(url: String): ProbeResult

    /**
     * `POST /v1/pair`. When [expectedFingerprint] is set the pairing code is only
     * sent to a host presenting exactly that certificate; passing null trusts
     * whatever answers (only used after [probe] was shown to the user).
     */
    fun pair(
        url: String,
        code: String,
        name: String,
        expectedFingerprint: String? = null,
    ): PairCredentials

    /** `GET /v1/health`; [trustAny] is only for the pre-pairing probe. */
    fun health(url: String, fingerprint: String, trustAny: Boolean = false): HealthInfo

    /** `GET /v1/sms` — signed. */
    fun sms(
        url: String,
        fingerprint: String,
        creds: BridgeCreds,
        query: SmsQuery,
    ): List<SmsRow>

    /** `GET /v1/whoami` — signed; returns the client name gathered by the phone. */
    fun whoami(url: String, fingerprint: String, creds: BridgeCreds): String

    /** `POST /v1/revoke-self` — signed; the token dies immediately. */
    fun revokeSelf(url: String, fingerprint: String, creds: BridgeCreds)
}
