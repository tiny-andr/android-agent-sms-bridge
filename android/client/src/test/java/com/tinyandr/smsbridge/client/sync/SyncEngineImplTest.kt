package com.tinyandr.smsbridge.client.sync

import com.tinyandr.smsbridge.client.data.ClientStore
import com.tinyandr.smsbridge.client.data.UpsertResult
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.SmsRow
import com.tinyandr.smsbridge.client.net.BridgeApi
import com.tinyandr.smsbridge.client.net.BridgeCreds
import com.tinyandr.smsbridge.client.net.BridgeException
import com.tinyandr.smsbridge.client.net.PairCredentials
import com.tinyandr.smsbridge.client.net.ProbeResult
import com.tinyandr.smsbridge.client.net.SmsQuery
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SyncEngineImplTest {

    /** In-memory store: the same semantics the SQLite implementation promises. */
    private class FakeStore(
        phone: PhoneDevice?,
        var currentSettings: Settings = Settings(),
        private val token: String = "token-abc",
    ) : ClientStore {
        private val phones = LinkedHashMap<String, PhoneDevice>()
        private val messages = LinkedHashMap<String, MutableList<SmsMessage>>()
        private val tokens = HashMap<String, String>()

        init {
            if (phone != null) {
                phones[phone.id] = phone
                if (token.isNotEmpty()) tokens[phone.id] = token
            }
        }

        override fun listPhones(): List<PhoneDevice> = phones.values.toList()
        override fun getPhone(id: String): PhoneDevice? = phones[id]

        override fun savePhone(phone: PhoneDevice, token: String?) {
            phones[phone.id] = phone
            if (token != null) tokens[phone.id] = token
        }

        override fun removePhone(id: String) {
            phones.remove(id)
            messages.remove(id)
            tokens.remove(id)
        }

        override fun tokenOf(id: String): String = tokens[id].orEmpty()

        override fun setHealth(id: String, health: HealthInfo?) {
            phones[id]?.let { phones[id] = it.copy(health = health) }
        }

        override fun setSyncResult(
            id: String,
            lastSmsId: Long,
            lastSyncAt: Long,
            lastError: String,
            authError: Boolean,
        ) {
            phones[id]?.let {
                phones[id] = it.copy(
                    lastSmsId = lastSmsId,
                    lastSyncAt = lastSyncAt,
                    lastError = lastError,
                    authError = authError,
                )
            }
        }

        override fun upsertMessages(phoneId: String, rows: List<SmsMessage>): UpsertResult {
            val bucket = messages.getOrPut(phoneId) { mutableListOf() }
            var added = 0
            var updated = 0
            for (row in rows) {
                val index = bucket.indexOfFirst { it.id == row.id }
                if (index < 0) {
                    bucket += row
                    added++
                } else if (bucket[index].copy(seen = false) != row.copy(seen = false)) {
                    bucket[index] = row.copy(seen = bucket[index].seen)
                    updated++
                }
            }
            bucket.sortByDescending { it.date }
            return UpsertResult(added, updated, bucket.size)
        }

        override fun messages(phoneId: String?, limit: Int): List<SmsMessage> {
            val all = messages.entries
                .filter { phoneId == null || it.key == phoneId }
                .flatMap { it.value }
                .sortedWith(compareByDescending<SmsMessage> { it.date }.thenByDescending { it.id })
            return if (limit > 0) all.take(limit) else all
        }

        override fun messagesFor(phoneId: String?, address: String, limit: Int): List<SmsMessage> {
            val rows = messages.entries
                .filter { phoneId == null || it.key == phoneId }
                .flatMap { it.value }
                .filter { it.address == address }
                .sortedWith(compareBy<SmsMessage> { it.date }.thenBy { it.id })
            return if (limit > 0) rows.takeLast(limit) else rows
        }

        override fun markSeen(phoneId: String?, address: String): Int {
            var changed = 0
            for ((id, bucket) in messages) {
                if (phoneId != null && id != phoneId) continue
                for (i in bucket.indices) {
                    val message = bucket[i]
                    if (message.address == address && !message.seen) {
                        bucket[i] = message.copy(seen = true)
                        changed++
                    }
                }
            }
            return changed
        }

        override fun markAllSeen(phoneId: String?): Int {
            var changed = 0
            for ((id, bucket) in messages) {
                if (phoneId != null && id != phoneId) continue
                for (i in bucket.indices) {
                    val message = bucket[i]
                    if (!message.seen) {
                        bucket[i] = message.copy(seen = true)
                        changed++
                    }
                }
            }
            return changed
        }

        override fun clearMessages(phoneId: String?) {
            if (phoneId == null) messages.clear() else messages.remove(phoneId)
        }

        override fun prune(keepDays: Int): Int = 0

        override fun settings(): Settings = currentSettings

        override fun saveSettings(settings: Settings) {
            currentSettings = settings
        }

        override fun messageCount(): Int = messages.values.sumOf { it.size }
    }

    /** Serves pre-built pages; records every query it was asked. */
    private class FakeApi(
        private val responder: (SmsQuery) -> List<SmsRow>,
    ) : BridgeApi {
        val queries = mutableListOf<SmsQuery>()

        override fun sms(
            url: String,
            fingerprint: String,
            creds: BridgeCreds,
            query: SmsQuery,
        ): List<SmsRow> {
            queries += query
            return responder(query)
        }

        override fun probe(url: String): ProbeResult = throw UnsupportedOperationException("probe")

        override fun pair(
            url: String,
            code: String,
            name: String,
            expectedFingerprint: String?,
        ): PairCredentials = throw UnsupportedOperationException("pair")

        override fun health(url: String, fingerprint: String, trustAny: Boolean): HealthInfo =
            throw UnsupportedOperationException("health")

        override fun whoami(url: String, fingerprint: String, creds: BridgeCreds): String =
            throw UnsupportedOperationException("whoami")

        override fun revokeSelf(url: String, fingerprint: String, creds: BridgeCreds) =
            throw UnsupportedOperationException("revokeSelf")
    }

    private fun phone(lastSmsId: Long = 0L, lastSyncAt: Long = 111L) = PhoneDevice(
        id = "p1",
        name = "手机",
        url = "https://192.168.1.5:8787",
        clientId = "cid",
        fingerprint = "fp",
        lastSmsId = lastSmsId,
        lastSyncAt = lastSyncAt,
        lastError = "",
        authError = false,
        createdAt = 1L,
    )

    private fun row(id: Long, address: String = "10086", type: String = "inbox") = SmsRow(
        id = id,
        address = address,
        body = "body-$id",
        date = 1_700_000_000_000L + id,
        type = type,
        slot = 0,
        subId = 1,
        carrier = "电信",
        simNumber = "",
        read = false,
    )

    private fun rows(ids: LongRange, address: String = "10086"): List<SmsRow> =
        ids.map { row(it, address) }

    @Test
    fun firstSyncIsFullAndUsesPullDays() {
        val store = FakeStore(phone(lastSmsId = 0), Settings(pullDays = 7))
        val api = FakeApi { rows(1L..3L) }
        val progress = mutableListOf<SyncProgress>()
        val result = SyncEngineImpl(store, api) { 999L }
            .syncPhone("p1", onProgress = { progress += it })

        assertEquals("full", result.mode)
        assertEquals(1, api.queries.size)
        val query = api.queries.single()
        assertEquals("all", query.box)
        assertEquals(200, query.limit)
        assertEquals(7, query.days)
        assertNull("a full sync never sends since_id", query.sinceId)
        assertEquals(0, query.offset)

        assertEquals(3, result.added)
        assertEquals(0, result.updated)
        assertEquals(3, result.fetched)
        assertEquals(3, result.total)
        assertEquals(3L, result.lastSmsId)

        val stored = store.getPhone("p1")!!
        assertEquals(3L, stored.lastSmsId)
        assertEquals(999L, stored.lastSyncAt)
        assertEquals("", stored.lastError)
        assertEquals(3, store.messageCount())

        assertTrue("progress is reported before the first page", progress.isNotEmpty())
        assertEquals("full", progress.first().mode)
        assertTrue(progress.last().done)
        assertEquals(3, progress.last().added)
    }

    @Test
    fun pullDaysZeroMeansThirty() {
        val store = FakeStore(phone(lastSmsId = 0), Settings(pullDays = 0))
        val api = FakeApi { emptyList() }
        SyncEngineImpl(store, api) { 1L }.syncPhone("p1")
        assertEquals(30, api.queries.single().days)
    }

    @Test
    fun laterSyncsAreIncrementalWithSinceId() {
        val store = FakeStore(phone(lastSmsId = 50))
        val api = FakeApi { query -> if (query.offset == 0) rows(51L..52L) else emptyList() }
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1")

        assertEquals("incremental", result.mode)
        val query = api.queries.single()
        assertEquals(50L, query.sinceId)
        assertNull("incremental must not send days", query.days)
        assertEquals("all", query.box)
        assertEquals(200, query.limit)
        assertEquals(2, result.added)
        assertEquals(52L, result.lastSmsId)
        assertEquals(52L, store.getPhone("p1")!!.lastSmsId)
    }

    @Test
    fun manualFullSyncOnAnExistingPhoneStillUsesDays() {
        val store = FakeStore(phone(lastSmsId = 50))
        val api = FakeApi { rows(1L..2L) }
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1", full = true)
        assertEquals("full", result.mode)
        assertEquals(30, api.queries.single().days)
        assertNull(api.queries.single().sinceId)
    }

    @Test
    fun pagingStopsOnTheFirstShortPage() {
        val api = FakeApi { query ->
            if (query.offset < 400) {
                rows(query.offset + 1L..query.offset + 200L)
            } else {
                rows(401L..405L)
            }
        }
        val store = FakeStore(phone(lastSmsId = 0), Settings(pullDays = 30))
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1")

        assertEquals(listOf(0, 200, 400), api.queries.map { it.offset })
        assertEquals(405, result.fetched)
        assertEquals(405, store.messageCount())
        assertEquals(405L, result.lastSmsId)
        assertEquals(405, result.added)
    }

    @Test
    fun pagingIsCappedAtTwentyPages() {
        val api = FakeApi { query -> rows(query.offset + 1L..query.offset + 200L) }
        val store = FakeStore(phone(lastSmsId = 0))
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1")

        assertEquals(SyncEngineImpl.MAX_PAGES, api.queries.size)
        assertEquals(200, api.queries.first().limit)
        assertEquals(200 * 20, result.fetched)
        assertEquals(4000L, result.lastSmsId)
        assertEquals((20 - 1) * 200, api.queries.last().offset)
    }

    @Test
    fun lastSmsIdNeverGoesBackwards() {
        val store = FakeStore(phone(lastSmsId = 100))
        val api = FakeApi { rows(90L..95L) }
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1")
        assertEquals(100L, result.lastSmsId)
        assertEquals(100L, store.getPhone("p1")!!.lastSmsId)
    }

    @Test
    fun failedSyncKeepsCursorAndRecordsTheError() {
        val store = FakeStore(phone(lastSmsId = 42, lastSyncAt = 111L))
        val api = FakeApi { throw BridgeException("boom", code = "unauthorized", status = 401) }
        val engine = SyncEngineImpl(store, api) { 999L }

        val thrown = runCatching { engine.syncPhone("p1") }.exceptionOrNull()
        assertTrue(thrown is BridgeException)
        assertTrue((thrown as BridgeException).isUnauthorized)

        val stored = store.getPhone("p1")!!
        assertEquals("cursor must survive a failed page", 42L, stored.lastSmsId)
        assertEquals("timestamp must not move on failure", 111L, stored.lastSyncAt)
        assertEquals("boom", stored.lastError)
        assertEquals(true, stored.authError)
        assertEquals(0, store.messageCount())
    }

    @Test
    fun missingTokenFailsWithoutTouchingTheNetwork() {
        val store = FakeStore(phone(), token = "")
        val api = FakeApi { emptyList() }
        val thrown = runCatching { SyncEngineImpl(store, api) { 1L }.syncPhone("p1") }
            .exceptionOrNull()
        assertTrue(thrown is BridgeException)
        assertEquals("unauthorized", (thrown as BridgeException).code)
        assertTrue(api.queries.isEmpty())
    }

    @Test
    fun unknownPhoneFailsFast() {
        val store = FakeStore(phone())
        val api = FakeApi { emptyList() }
        val thrown = runCatching { SyncEngineImpl(store, api) { 1L }.syncPhone("nope") }
            .exceptionOrNull()
        assertTrue(thrown is BridgeException)
        assertEquals("not_found", (thrown as BridgeException).code)
        assertTrue(api.queries.isEmpty())
    }

    @Test
    fun emptyFullSyncLeavesCursorAtZero() {
        val store = FakeStore(phone(lastSmsId = 0))
        val api = FakeApi { emptyList() }
        val result = SyncEngineImpl(store, api) { 1L }.syncPhone("p1")
        assertEquals(0L, result.lastSmsId)
        assertEquals("", store.getPhone("p1")!!.lastError)
        assertNotNull(store.getPhone("p1"))
    }
}
