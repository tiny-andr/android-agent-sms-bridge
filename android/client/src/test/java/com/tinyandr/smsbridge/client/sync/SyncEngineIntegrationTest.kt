package com.tinyandr.smsbridge.client.sync

import com.tinyandr.smsbridge.client.harness.CertFixtures
import com.tinyandr.smsbridge.client.harness.FakeBridgeServer
import com.tinyandr.smsbridge.client.harness.FakeClientStore
import com.tinyandr.smsbridge.client.harness.FakeSms
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.net.BridgeApiImpl
import com.tinyandr.smsbridge.client.net.BridgeCreds
import com.tinyandr.smsbridge.client.net.BridgeException
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * [SyncEngineImpl] against the fake phone: does it pick the right mode, page
 * through everything, send `days`/`since_id` as the protocol expects, and keep
 * the cache honest when the phone says 401?
 */
class SyncEngineIntegrationTest {

    private lateinit var server: FakeBridgeServer
    private lateinit var store: FakeClientStore
    private lateinit var engine: SyncEngineImpl
    private lateinit var creds: BridgeCreds

    private val phoneId = "phone-1"

    @Before
    fun setUp() {
        server = FakeBridgeServer()
        server.addMessages(rows(3))
        val api = BridgeApiImpl()
        store = FakeClientStore(Settings(pullDays = 7))
        engine = SyncEngineImpl(store, api)
        val pair = api.pair(server.baseUrl, "123456", "DSH-Test")
        creds = BridgeCreds(pair.clientId, pair.token)
        store.savePhone(
            PhoneDevice(
                id = phoneId,
                name = "测试手机",
                url = server.baseUrl,
                clientId = creds.clientId,
                fingerprint = CertFixtures.MAIN_FINGERPRINT,
                lastSmsId = 0,
                lastSyncAt = 0,
                lastError = "",
                authError = false,
                createdAt = 0,
            ),
            token = creds.token,
        )
    }

    @After
    fun tearDown() {
        server.close()
    }

    @Test
    fun firstSyncIsFullAndWalksEveryPage() {
        server.addMessages(rows(450, fromId = 4))

        val result = engine.syncPhone(phoneId)

        assertEquals("full", result.mode)
        assertEquals(453, result.added)
        assertEquals(453, result.fetched)
        assertEquals(453, result.total)
        assertEquals(453L, result.lastSmsId)
        assertEquals(453, store.messageCount(phoneId))
        assertEquals(453L, store.getPhone(phoneId)!!.lastSmsId)
        assertTrue("lastSyncAt must be written", store.getPhone(phoneId)!!.lastSyncAt > 0)

        val pages = server.requestsTo("/v1/sms")
        assertEquals("453 rows at limit=200 must be three pages", 3, pages.size)
        // offset=0 is omitted by the client (same meaning); later pages must be explicit.
        assertEquals(listOf("0", "200", "400"), pages.map { it.params()["offset"] ?: "0" })
        assertTrue("full sync must ask box=all", pages.all { it.params()["box"] == "all" })
        assertTrue("paging must use limit=200", pages.all { it.params()["limit"] == "200" })
        assertEquals(
            "full sync must send the pullDays window",
            listOf("7", "7", "7"),
            pages.map { it.params()["days"] },
        )
        assertTrue("no page may send since_id in full mode", pages.none { it.params().containsKey("since_id") })
    }

    @Test
    fun fullSyncHonoursPullDays() {
        val tenDaysAgo = System.currentTimeMillis() - 10L * 86_400_000L
        server.addMessage(
            FakeSms(id = 900, address = "10086", body = "十天前的旧短信", date = tenDaysAgo)
        )

        val result = engine.syncPhone(phoneId)

        assertEquals("the pullDays=7 window must exclude a 10-day-old row", 3, result.added)
        assertEquals(3, store.messageCount(phoneId))
        assertEquals("7", server.requestsTo("/v1/sms").first().params()["days"])
    }

    @Test
    fun secondSyncIsIncrementalAndAsksOnlyForNewerIds() {
        val first = engine.syncPhone(phoneId)
        assertEquals(3L, first.lastSmsId)

        server.addMessages(rows(2, fromId = 4))
        val second = engine.syncPhone(phoneId)

        assertEquals("incremental", second.mode)
        assertEquals(2, second.added)
        assertEquals(0, second.updated)
        assertEquals(5L, second.lastSmsId)
        assertEquals(5, store.messageCount(phoneId))

        val incremental = server.requestsTo("/v1/sms").last()
        assertEquals("3", incremental.params()["since_id"])
        assertFalse(
            "incremental sync must not send a days window",
            incremental.params().containsKey("days"),
        )
        assertEquals("200", incremental.params()["limit"])
        assertEquals("0", incremental.params()["offset"] ?: "0")
    }

    @Test
    fun repeatedFullSyncReportsUpdatesInsteadOfDuplicates() {
        engine.syncPhone(phoneId)
        val second = engine.syncPhone(phoneId, full = true)

        assertEquals("full", second.mode)
        assertEquals(0, second.added)
        assertEquals(3, second.updated)
        assertEquals(3, second.total)
        assertEquals("rows must be keyed by (phone, id), not appended", 3, store.messageCount(phoneId))
    }

    @Test
    fun unauthorizedSyncBubblesUpAndKeepsTheCache() {
        store.savePhone(store.getPhone(phoneId)!!, token = "definitely-wrong-token")

        val error = assertThrows(BridgeException::class.java) {
            engine.syncPhone(phoneId)
        }

        assertTrue("a 401 during sync must be recognisable", error.isUnauthorized)
        assertEquals("no rows may be cached after a failed first page", 0, store.messageCount(phoneId))
        assertEquals(0L, store.getPhone(phoneId)!!.lastSmsId)
        assertTrue("no upsert may happen at all", store.upsertCalls.isEmpty())
    }

    @Test
    fun progressEndsWithATerminalEvent() {
        server.addMessages(rows(3, fromId = 4))
        val events = mutableListOf<SyncProgress>()

        engine.syncPhone(phoneId) { events += it }

        assertTrue("progress callbacks must be emitted", events.isNotEmpty())
        val last = events.last()
        assertTrue("the last progress event must be the done event", last.done)
        assertEquals(6, last.added)
        assertEquals(6, last.total)
        assertEquals(phoneId, last.phoneId)
        assertEquals("full", last.mode)
    }

    /** `count` rows with ascending ids and dates, all inside the pullDays window. */
    private fun rows(count: Int, fromId: Long = 1): List<FakeSms> {
        val now = System.currentTimeMillis()
        return (0 until count).map { index ->
            val id = fromId + index
            FakeSms(
                id = id,
                address = if (index % 3 == 0) "10086" else "95588",
                body = "批量短信 #$id 验证码 8362$id",
                date = now - (count - index) * 60_000L,
                type = if (index % 5 == 0) "sent" else "inbox",
                slot = index % 2,
                subId = (index % 2) + 1,
                carrier = if (index % 2 == 0) "中国电信" else "中国联通",
                simNumber = if (index % 2 == 0) "+8613800000000" else "",
                read = index % 2 == 0,
            )
        }
    }
}
