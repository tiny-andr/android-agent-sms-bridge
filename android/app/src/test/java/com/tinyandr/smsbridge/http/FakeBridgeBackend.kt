package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.data.AuditEntry
import com.tinyandr.smsbridge.data.PairedClient
import com.tinyandr.smsbridge.data.SmsEvent
import com.tinyandr.smsbridge.data.SmsMessage
import com.tinyandr.smsbridge.data.SmsQuery
import com.tinyandr.smsbridge.data.SmsRepository
import com.tinyandr.smsbridge.util.Crypto
import java.util.UUID

/**
 * In-memory [BridgeBackend] for plain JVM protocol tests.
 *
 * Records every mutating call (consume / pair / touch / revoke / audit / rate)
 * and serves fixed data. Authentication runs through a real
 * [RequestAuthenticator] with a controllable clock so the full signing pipeline
 * is exercised without Android storage, a device or a network port.
 */
class FakeBridgeBackend : BridgeBackend {

    var now: Long = 1_700_000_000_000L
    var deviceInfo: DeviceInfo = DeviceInfo(
        android = "16",
        sdk = 36,
        model = "Pixel 9",
        battery = 87,
        charging = false,
        startedAtMs = 1_699_999_000_000L
    )
    var apiSettings: ApiSettings = ApiSettings(
        maxDays = 30,
        maxLimit = 200,
        rateLimitPerMin = 60,
        otpModeAllowed = true
    )

    // ---- authentication -----------------------------------------------------
    val clients = LinkedHashMap<String, PairedClient>()
    val authenticator = RequestAuthenticator(lookup = { id -> clients[id] }, nowMs = { now })

    /** When set, `authenticate` returns this outcome instead of verifying. */
    var authOverride: AuthOutcome? = null

    // ---- pairing ------------------------------------------------------------
    val validPairCodes = mutableSetOf<String>()
    val consumeCalls = mutableListOf<Pair<String, String>>()
    val pairCalls = mutableListOf<Pair<String, String>>()
    var pairResult: PairedResult = PairedResult(
        PairedResultClient,
        "paired-token-0123456789abcdef"
    )
    /** Optional hook invoked inside pairClient to record additional side effects. */
    var onPair: ((String, String) -> Pair<PairedClient, String>)? = null

    // ---- clients ------------------------------------------------------------
    val touchCalls = mutableListOf<Pair<String, String>>()
    val revokeCalls = mutableListOf<String>()
    var activeClientCount: Int = 0

    // ---- rate limiting ------------------------------------------------------
    val rateCalls = mutableListOf<Pair<String, Int>>()
    var ratePolicy: (String, Int) -> Boolean = { _, _ -> true }

    // ---- audit --------------------------------------------------------------
    val auditEntries = mutableListOf<AuditEntry>()

    // ---- SMS / SIM ----------------------------------------------------------
    val smsQueries = mutableListOf<SmsQuery>()
    var smsRows: List<SmsMessage> = emptyList()
    var smsFailure: (() -> Nothing)? = null
    var simList: List<SmsRepository.SimInfo> = emptyList()
    val simsCalls = mutableListOf<Boolean>()
    var verificationBlocked = false

    // ---- events -------------------------------------------------------------
    var events: MutableList<SmsEvent> = mutableListOf()
    var pollEventsCalls = 0
    var pollEventsResult = 0
    val sinceCalls = mutableListOf<Long>()

    // ---- failure injection --------------------------------------------------
    var failure: Throwable? = null
    private fun maybeFail() {
        failure?.let { throw it }
    }

    fun addClient(
        id: String = "client-1",
        name: String = "Test Agent",
        token: String = "client-token-1",
        revoked: Boolean = false
    ): PairedClient {
        val client = PairedClient(
            id = id,
            name = name,
            token = token,
            createdAt = 1_600_000_000_000L,
            lastActiveAt = 0L,
            lastIp = "",
            requestCount = 0L,
            revoked = revoked
        )
        clients[id] = client
        activeClientCount = clients.values.count { !it.revoked }
        return client
    }

    fun lastAudit(): AuditEntry = auditEntries.last()

    override fun nowMs(): Long = now

    override fun device(): DeviceInfo {
        maybeFail()
        return deviceInfo
    }

    override fun settings(): ApiSettings {
        maybeFail()
        return apiSettings
    }

    override fun authenticate(
        method: String,
        path: String,
        rawQuery: String,
        headers: Map<String, String>
    ): AuthOutcome {
        maybeFail()
        authOverride?.let { return it }
        return authenticator.verify(
            method = method,
            path = path,
            rawQuery = rawQuery,
            clientId = headers["x-client-id"],
            timestamp = headers["x-timestamp"],
            nonce = headers["x-nonce"],
            signature = headers["x-signature"]
        )
    }

    override fun consumePairCode(code: String, ip: String): Boolean {
        maybeFail()
        consumeCalls.add(code to ip)
        return validPairCodes.remove(code)
    }

    override fun pairClient(name: String, ip: String): PairedResult {
        maybeFail()
        pairCalls.add(name to ip)
        onPair?.let { factory ->
            val (client, token) = factory(name, ip)
            return PairedResult(client, token)
        }
        return pairResult
    }

    override fun touchClient(id: String, ip: String) {
        maybeFail()
        touchCalls.add(id to ip)
    }

    override fun revokeClient(id: String) {
        maybeFail()
        revokeCalls.add(id)
    }

    override fun countActiveClients(): Int {
        maybeFail()
        return activeClientCount
    }

    override fun querySms(query: SmsQuery): List<SmsMessage> {
        maybeFail()
        smsQueries.add(query)
        smsFailure?.invoke()
        return smsRows
    }

    override fun sims(force: Boolean): List<SmsRepository.SimInfo> {
        maybeFail()
        simsCalls.add(force)
        return simList
    }

    override fun verificationCodeBlocked(): Boolean {
        maybeFail()
        return verificationBlocked
    }

    override fun pollEvents(): Int {
        maybeFail()
        pollEventsCalls++
        return pollEventsResult
    }

    override fun eventsSince(seq: Long): List<SmsEvent> {
        maybeFail()
        sinceCalls.add(seq)
        return events.filter { it.seq > seq }
    }

    override fun eventCount(): Int {
        maybeFail()
        return events.size
    }

    override fun latestEventSeq(): Long {
        maybeFail()
        return events.maxOfOrNull { it.seq } ?: 0L
    }

    override fun appendAudit(entry: AuditEntry) {
        maybeFail()
        auditEntries.add(entry)
    }

    override fun allowRate(clientId: String, perMinute: Int): Boolean {
        maybeFail()
        rateCalls.add(clientId to perMinute)
        return ratePolicy(clientId, perMinute)
    }

    companion object {
        val PairedResultClient = PairedClient(
            id = "paired-client-id",
            name = "DSH-PC",
            token = "paired-token-0123456789abcdef",
            createdAt = 1_700_000_000_000L,
            lastActiveAt = 0L,
            lastIp = "192.168.1.50",
            requestCount = 0L,
            revoked = false
        )
    }
}

/** Build a correctly HMAC-signed authenticated request for [fake]. */
fun signedRequest(
    fake: FakeBridgeBackend,
    method: String,
    path: String,
    rawQuery: String = "",
    body: String = "",
    client: PairedClient = fake.clients.values.first(),
    timestamp: Long = fake.now,
    nonce: String = UUID.randomUUID().toString(),
    ip: String = "192.168.1.50",
    extraHeaders: Map<String, String> = emptyMap()
): ApiRequest {
    val signature = Crypto.hmacSha256Hex(
        client.token,
        "$method\n$path\n$rawQuery\n$timestamp\n$nonce"
    )
    val headers = linkedMapOf(
        "x-client-id" to client.id,
        "x-timestamp" to timestamp.toString(),
        "x-nonce" to nonce,
        "x-signature" to signature,
        "content-type" to "application/json"
    )
    headers.putAll(extraHeaders)
    return ApiRequest(
        method = method,
        path = path,
        rawQuery = rawQuery,
        remoteIp = ip,
        headers = headers,
        body = body
    )
}

/** Plain (usually unauthenticated or public) request helper. */
fun plainRequest(
    method: String,
    path: String,
    rawQuery: String = "",
    body: String = "",
    headers: Map<String, String> = emptyMap(),
    ip: String = "192.168.1.50"
): ApiRequest = ApiRequest(
    method = method,
    path = path,
    rawQuery = rawQuery,
    remoteIp = ip,
    headers = headers,
    body = body
)
