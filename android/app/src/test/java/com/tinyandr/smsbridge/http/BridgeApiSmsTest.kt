package com.tinyandr.smsbridge.http

import com.tinyandr.smsbridge.data.SmsEvent
import com.tinyandr.smsbridge.data.SmsMessage
import com.tinyandr.smsbridge.data.SmsQuery
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BridgeApiSmsTest {

    private fun api(fake: FakeBridgeBackend, version: String = "9.9.9-test") = BridgeApi(fake, version)

    private fun inbox(
        id: Long,
        address: String = "10086",
        body: String,
        date: Long = 1_700_000_000_000L,
        type: Int = 1,
        subId: Int = 1,
        slot: Int = 0,
        carrier: String = "China Mobile",
        simNumber: String = "+8613800000000",
        read: Boolean = true
    ) = SmsMessage(
        id = id,
        address = address,
        body = body,
        date = date,
        type = type,
        subId = subId,
        slot = slot,
        carrier = carrier,
        simNumber = simNumber,
        read = read
    )

    private fun event(
        seq: Long,
        smsId: Long = seq * 10,
        address: String = "10086",
        date: Long = 1_700_000_000_000L + seq,
        type: Int = 1,
        subId: Int = 1,
        preview: String = "preview-$seq"
    ) = SmsEvent(seq, smsId, address, date, type, subId, preview)

    @Test
    fun sms_full_mode_returns_body_and_clamped_query() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = ApiSettings(maxDays = 7, maxLimit = 5, rateLimitPerMin = 60, otpModeAllowed = true)
        val msg1 = inbox(101, "10086", "【中国移动】您本月套餐内流量已使用 80%，回复 CXLL 查询。")
        val msg2 = inbox(100, "+8610010", "已发送的消息", type = 2, subId = 2, slot = 1, carrier = "China Unicom", simNumber = "", read = false)
        fake.smsRows = listOf(msg1, msg2)

        val rawQuery =
            "days=30&limit=999&offset=-3&box=INBOX&slot=1&since_id=42&q=%E9%AA%8C%E8%AF%81%E7%A0%81&address=10086,%2010010,,&purpose=full"
        val response = api(fake).handle(signedRequest(fake, "GET", "/v1/sms", rawQuery = rawQuery, client = client))
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))

        // Request parameters were decoded and mapped onto SmsQuery with clamps.
        assertEquals(1, fake.smsQueries.size)
        val q = fake.smsQueries.single()
        assertEquals(7, q.days) // min(30, maxDays=7)
        assertEquals(5, q.limit) // 999.coerceIn(1, maxLimit=5)
        assertEquals(0, q.offset) // -3.coerceAtLeast(0)
        assertEquals("inbox", q.box) // lowercased
        assertEquals(1, q.slot)
        assertEquals(42L, q.sinceId)
        assertEquals("验证码", q.search)
        assertEquals(listOf("10086", "10010"), q.addresses)
        assertFalse(q.otpOnly)

        val query = body.getJSONObject("query")
        assertEquals(7, query.getInt("days"))
        assertEquals("inbox", query.getString("box"))
        assertEquals(JSONArray(listOf("10086", "10010")).toString(), query.getJSONArray("address").toString())
        assertEquals(1, query.getInt("slot"))
        assertEquals(5, query.getInt("limit"))
        assertEquals(0, query.getInt("offset"))
        assertEquals("full", query.getString("purpose"))

        assertEquals(2, body.getInt("count"))
        val messages = body.getJSONArray("messages")
        assertEquals(2, messages.length())
        val m1 = messages.getJSONObject(0)
        assertEquals(101L, m1.getLong("id"))
        assertEquals("10086", m1.getString("address"))
        assertEquals(msg1.date, m1.getLong("date"))
        assertTrue(m1.getString("date_iso").matches(Regex("\\d{4}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2}")))
        assertEquals("inbox", m1.getString("type"))
        assertEquals(0, m1.getInt("slot"))
        assertEquals(1, m1.getInt("sub_id"))
        assertEquals("China Mobile", m1.getString("carrier"))
        assertEquals("+8613800000000", m1.getString("sim_number"))
        assertTrue(m1.getBoolean("read"))
        assertEquals(msg1.body, m1.getString("body"))
        assertFalse(m1.has("otp"))
        assertFalse(m1.has("masked_body"))
        assertFalse(m1.has("matched_by"))
        val m2 = messages.getJSONObject(1)
        assertEquals("sent", m2.getString("type"))
        assertEquals("", m2.getString("sim_number"))
        assertFalse(m2.getBoolean("read"))
        assertEquals(msg2.body, m2.getString("body"))

        // Audit entry reflects the route, query, status and message count.
        val audit = fake.lastAudit()
        assertEquals("/v1/sms", audit.path)
        assertEquals(rawQuery, audit.query)
        assertEquals(200, audit.status)
        assertEquals(2, audit.count)

        // No params: days defaults to maxDays, limit to 50 (here clamped to maxLimit=5), optional fields null.
        fake.smsRows = emptyList()
        val defaults = api(fake).handle(signedRequest(fake, "GET", "/v1/sms", client = client))
        assertEquals(200, defaults.status)
        val dq = fake.smsQueries.last()
        assertEquals(7, dq.days)
        assertEquals(5, dq.limit)
        assertEquals(0, dq.offset)
        assertEquals("inbox", dq.box)
        assertEquals(emptyList<String>(), dq.addresses)
        assertEquals(null, dq.slot)
        assertEquals(null, dq.sinceId)
        assertEquals(null, dq.search)
        val dbody = defaults.json.getJSONObject("query")
        assertEquals(JSONObject.NULL, dbody.get("address"))
        assertEquals(JSONObject.NULL, dbody.get("slot"))
        assertEquals("full", dbody.getString("purpose"))
        assertEquals(0, defaults.json.getInt("count"))

        // maxDays=0 means no cap; limit below 1 is coerced up to 1.
        fake.apiSettings = ApiSettings(maxDays = 0, maxLimit = 5, rateLimitPerMin = 60, otpModeAllowed = true)
        val uncapped = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "days=30&limit=0", client = client)
        )
        assertEquals(200, uncapped.status)
        assertEquals(30, fake.smsQueries.last().days)
        assertEquals(1, fake.smsQueries.last().limit)
        assertEquals(30, uncapped.json.getJSONObject("query").getInt("days"))
        assertEquals(1, uncapped.json.getJSONObject("query").getInt("limit"))

        // days below maxDays is kept as requested.
        val requested = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "days=3", client = client)
        )
        assertEquals(3, fake.smsQueries.last().days)
        assertEquals(3, requested.json.getJSONObject("query").getInt("days"))
    }

    @Test
    fun otp_disabled_403_otp_mode_disabled() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = fake.apiSettings.copy(otpModeAllowed = false)
        fake.smsRows = listOf(inbox(1, body = "验证码 836291"))

        for (purpose in listOf("otp", "OTP", "Otp")) {
            val response = api(fake).handle(
                signedRequest(fake, "GET", "/v1/sms", rawQuery = "purpose=$purpose", client = client)
            )
            assertEquals(403, response.status)
            val body = response.json
            assertFalse(body.getBoolean("ok"))
            assertEquals("otp_mode_disabled", body.getJSONObject("error").getString("code"))
            assertEquals("OTP mode is disabled on the phone", body.getJSONObject("error").getString("message"))
            assertFalse(body.has("messages"))
        }
        // Rejected before touching the SMS repository.
        assertTrue(fake.smsQueries.isEmpty())
        assertEquals(3, fake.auditEntries.size)
        assertTrue(fake.auditEntries.all { it.status == 403 && it.count == 0 })
        assertTrue(fake.auditEntries.all { it.path == "/v1/sms" && it.query == "purpose=otp" || it.query.startsWith("purpose=O") })
    }

    @Test
    fun otp_mode_returns_only_otp_and_masked_body_without_full_body() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = fake.apiSettings.copy(otpModeAllowed = true)
        val raw = "【中国移动】验证码 836291，订单号 123456789012 请勿泄露，尾号 8888"
        fake.smsRows = listOf(inbox(7, "10086", raw))

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "purpose=otp", client = client)
        )
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertTrue(fake.smsQueries.single().otpOnly)
        assertEquals("otp", body.getJSONObject("query").getString("purpose"))
        assertEquals(1, body.getInt("count"))
        val msg = body.getJSONArray("messages").getJSONObject(0)
        assertEquals(7L, msg.getLong("id"))
        assertEquals("836291", msg.getString("otp"))
        assertEquals("验证码", msg.getString("matched_by"))
        assertEquals("【中国移动】验证码 836291，订单号 ******** 请勿泄露，尾号 ****", msg.getString("masked_body"))
        // The full body key must not exist in OTP mode, and raw other digits never leak.
        assertFalse(msg.has("body"))
        val rawJson = response.bodyText
        assertFalse(rawJson.contains("123456789012"))
        assertFalse(rawJson.contains("8888"))
        assertFalse(rawJson.contains(raw))
        assertFalse(rawJson.contains("\"body\""))
        assertEquals(1, fake.lastAudit().count)
    }

    @Test
    fun otp_skips_rows_without_code_and_masks_other_digit_runs() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = fake.apiSettings.copy(otpModeAllowed = true)
        val noCode = inbox(1, "10086", "您的快递已到驿站，请及时取件。")
        val withCode = inbox(2, "95588", "您的登录验证码为 4829，客服电话 4008123456，有效期10分钟。")
        val digitsButNoKeyword = inbox(3, "10010", "订单 12345678 已发货")
        val secondCode = inbox(4, "10086", "验证码：739104，请勿告知他人。")
        fake.smsRows = listOf(noCode, withCode, digitsButNoKeyword, secondCode)

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "purpose=otp", client = client)
        )
        assertEquals(200, response.status)
        val body = response.json
        assertEquals(2, body.getInt("count"))
        val messages = body.getJSONArray("messages")
        assertEquals(2, messages.length())

        val m1 = messages.getJSONObject(0)
        assertEquals(2L, m1.getLong("id"))
        assertEquals("4829", m1.getString("otp"))
        assertEquals("验证码", m1.getString("matched_by"))
        assertEquals("您的登录验证码为 4829，客服电话 ********，有效期10分钟。", m1.getString("masked_body"))
        assertFalse(m1.has("body"))

        val m2 = messages.getJSONObject(1)
        assertEquals(4L, m2.getLong("id"))
        assertEquals("739104", m2.getString("otp"))
        assertEquals("验证码：739104，请勿告知他人。", m2.getString("masked_body"))
        assertFalse(m2.has("body"))

        // Rows without a code are skipped entirely.
        val rawJson = response.bodyText
        assertFalse(rawJson.contains("驿站"))
        assertFalse(rawJson.contains("12345678"))
        assertFalse(rawJson.contains("4008123456"))
        assertTrue(fake.smsQueries.single().otpOnly)

        // Full mode on the same rows returns all four with bodies and no OTP keys.
        val full = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "purpose=full", client = client)
        )
        assertEquals(200, full.status)
        assertEquals(4, full.json.getInt("count"))
        val fullMsgs = full.json.getJSONArray("messages")
        for (i in 0 until fullMsgs.length()) {
            val m = fullMsgs.getJSONObject(i)
            assertTrue(m.has("body"))
            assertFalse(m.has("otp"))
            assertFalse(m.has("masked_body"))
        }
        assertEquals("验证码：739104，请勿告知他人。", fullMsgs.getJSONObject(3).getString("body"))
    }

    @Test
    fun events_basic_since_seq_returns_newer_events() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.events.addAll(
            listOf(
                event(1, smsId = 11, address = "10086", type = 1, subId = 1, preview = "first"),
                event(2, smsId = 12, address = "10010", type = 1, subId = 2, preview = "second"),
                event(3, smsId = 13, address = "95588", type = 2, subId = 1, preview = "third")
            )
        )
        fake.pollEventsResult = 2

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/events", rawQuery = "since_seq=1", client = client)
        )
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals(1, fake.pollEventsCalls)
        assertEquals(listOf(1L), fake.sinceCalls)
        assertEquals(1L, body.getLong("since_seq"))
        assertEquals(3L, body.getLong("latest_seq"))
        assertEquals(2, body.getInt("count"))
        val events = body.getJSONArray("events")
        assertEquals(2, events.length())
        val e2 = events.getJSONObject(0)
        assertEquals(2L, e2.getLong("seq"))
        assertEquals(12L, e2.getLong("sms_id"))
        assertEquals("10010", e2.getString("address"))
        assertEquals(1_700_000_000_002L, e2.getLong("date"))
        assertTrue(e2.getString("date_iso").matches(Regex("\\d{4}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2}")))
        assertEquals("inbox", e2.getString("type"))
        assertEquals(2, e2.getInt("sub_id"))
        assertEquals("second", e2.getString("preview"))
        val e3 = events.getJSONObject(1)
        assertEquals(3L, e3.getLong("seq"))
        assertEquals("other", e3.getString("type"))
        val audit = fake.lastAudit()
        assertEquals("/v1/events", audit.path)
        assertEquals("since_seq=1", audit.query)
        assertEquals(200, audit.status)
        assertEquals(2, audit.count)

        // Missing since_seq means 0: every event is returned and echoed as 0.
        val all = api(fake).handle(signedRequest(fake, "GET", "/v1/events", client = client))
        assertEquals(200, all.status)
        assertEquals(2, fake.pollEventsCalls)
        assertEquals(listOf(1L, 0L), fake.sinceCalls)
        assertEquals(0L, all.json.getLong("since_seq"))
        assertEquals(3L, all.json.getLong("latest_seq"))
        assertEquals(3, all.json.getInt("count"))
        assertEquals(3, all.json.getJSONArray("events").length())

        // seq beyond the latest returns an empty list but still echoes latest_seq.
        val empty = api(fake).handle(
            signedRequest(fake, "GET", "/v1/events", rawQuery = "since_seq=99", client = client)
        )
        assertEquals(200, empty.status)
        assertEquals(99L, empty.json.getLong("since_seq"))
        assertEquals(3L, empty.json.getLong("latest_seq"))
        assertEquals(0, empty.json.getInt("count"))
        assertEquals(0, empty.json.getJSONArray("events").length())
        assertEquals(3, fake.pollEventsCalls)
    }

    @Test
    fun stats_groups_by_address_and_clamps_days() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        fake.apiSettings = ApiSettings(maxDays = 7, maxLimit = 300, rateLimitPerMin = 60, otpModeAllowed = true)
        fake.smsRows = listOf(
            inbox(1, "10086", "a", date = 100L),
            inbox(2, "10010", "b", date = 200L),
            inbox(3, "10086", "c", date = 300L),
            inbox(4, "95588", "d", date = 250L)
        )

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/stats", rawQuery = "days=30", client = client)
        )
        assertEquals(200, response.status)
        val q = fake.smsQueries.single()
        assertEquals(7, q.days) // clamped to maxDays
        assertEquals("all", q.box)
        assertEquals(300, q.limit) // min(maxLimit, 500)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals(7, body.getInt("days"))
        assertEquals(4, body.getInt("total"))
        val addrs = body.getJSONArray("addresses")
        assertEquals(3, addrs.length())
        // Sorted by message count descending.
        val first = addrs.getJSONObject(0)
        assertEquals("10086", first.getString("address"))
        assertEquals(2, first.getInt("count"))
        assertEquals(300L, first.getLong("last_date"))
        assertTrue(first.getString("last_date_iso").matches(Regex("\\d{4}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2}")))
        val byAddr = (0 until addrs.length()).map { addrs.getJSONObject(it) }.associateBy { it.getString("address") }
        assertEquals(1, byAddr["10010"]!!.getInt("count"))
        assertEquals(200L, byAddr["10010"]!!.getLong("last_date"))
        assertEquals(1, byAddr["95588"]!!.getInt("count"))
        assertEquals(250L, byAddr["95588"]!!.getLong("last_date"))
        val audit = fake.lastAudit()
        assertEquals("/v1/stats", audit.path)
        assertEquals("days=30", audit.query)
        assertEquals(200, audit.status)

        // Missing days defaults to 7 then clamps to maxDays; limit capped at 500.
        fake.apiSettings = fake.apiSettings.copy(maxDays = 3, maxLimit = 1000)
        fake.smsRows = emptyList()
        val defaults = api(fake).handle(signedRequest(fake, "GET", "/v1/stats", client = client))
        assertEquals(200, defaults.status)
        assertEquals(3, defaults.json.getInt("days"))
        assertEquals(3, fake.smsQueries.last().days)
        assertEquals(500, fake.smsQueries.last().limit)
        assertEquals(0, defaults.json.getInt("total"))
        assertEquals(0, defaults.json.getJSONArray("addresses").length())

        // maxDays=0 disables the cap; non-numeric days falls back to 7.
        fake.apiSettings = fake.apiSettings.copy(maxDays = 0, maxLimit = 100)
        val requested = api(fake).handle(
            signedRequest(fake, "GET", "/v1/stats", rawQuery = "days=14", client = client)
        )
        assertEquals(14, requested.json.getInt("days"))
        val fallback = api(fake).handle(
            signedRequest(fake, "GET", "/v1/stats", rawQuery = "days=abc", client = client)
        )
        assertEquals(7, fallback.json.getInt("days"))
        assertEquals(100, fake.smsQueries.last().limit)
    }

    @Test
    fun whoami_returns_authenticated_client_fields() {
        val fake = FakeBridgeBackend()
        val client = com.tinyandr.smsbridge.data.PairedClient(
            id = "c-7",
            name = "DSH-PC",
            token = "token-7",
            createdAt = 1_600_000_000_000L,
            lastActiveAt = 1_700_000_000_123L,
            lastIp = "192.168.1.9",
            requestCount = 42L,
            revoked = false
        )
        fake.clients[client.id] = client
        fake.activeClientCount = 1

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/whoami", client = client, ip = "192.168.1.9")
        )
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals("c-7", body.getString("client_id"))
        assertEquals("DSH-PC", body.getString("name"))
        assertEquals(1_600_000_000_000L, body.getLong("created_at"))
        assertEquals(1_700_000_000_123L, body.getLong("last_active_at"))
        assertEquals(42L, body.getLong("request_count"))
        assertEquals("Pixel 9", body.getString("phone_model"))
        assertFalse(body.has("token"))
        assertFalse(body.has("error"))
        assertEquals(listOf("c-7" to "192.168.1.9"), fake.touchCalls)
        val audit = fake.lastAudit()
        assertEquals("/v1/whoami", audit.path)
        assertEquals("", audit.query)
        assertEquals("DSH-PC", audit.clientName)
        assertEquals(200, audit.status)
        assertEquals(0, audit.count)
    }

    @Test
    fun revoke_self_calls_backend_and_is_audited() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient(id = "c-revoke", name = "Agent")
        val response = api(fake).handle(
            signedRequest(fake, "POST", "/v1/revoke-self", client = client, ip = "10.1.2.3")
        )
        assertEquals(200, response.status)
        val body = response.json
        assertTrue(body.getBoolean("ok"))
        assertEquals("c-revoke", body.getString("revoked"))
        assertFalse(body.has("token"))
        assertEquals(listOf("c-revoke"), fake.revokeCalls)
        assertEquals(listOf("c-revoke" to "10.1.2.3"), fake.touchCalls)
        val audit = fake.lastAudit()
        assertEquals("/v1/revoke-self", audit.path)
        assertEquals("c-revoke", audit.clientId)
        assertEquals("10.1.2.3", audit.ip)
        assertEquals(200, audit.status)
        assertEquals(0, audit.count)
    }

    @Test
    fun backend_exception_becomes_500_internal_error_without_detail_leak() {
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        val secret = "SECRET-EXCEPTION /data/user/0/com.tinyandr.smsbridge 836291"
        fake.failure = IllegalStateException(secret)

        val response = api(fake).handle(
            signedRequest(fake, "GET", "/v1/sms", rawQuery = "q=836291", client = client)
        )
        assertEquals(500, response.status)
        val body = response.json
        assertFalse(body.getBoolean("ok"))
        assertEquals("internal_error", body.getJSONObject("error").getString("code"))
        assertEquals("internal error", body.getJSONObject("error").getString("message"))
        val raw = response.bodyText
        assertFalse(raw.contains("SECRET"))
        assertFalse(raw.contains("/data/user"))
        assertFalse(raw.contains("836291"))
        assertFalse(raw.contains("Exception"))
        assertFalse(raw.contains("IllegalState"))

        // Failure only at the SMS query step (after auth/rate/touch).
        fake.failure = null
        fake.smsFailure = { throw RuntimeException(secret) }
        val sms = api(fake).handle(signedRequest(fake, "GET", "/v1/sms", client = client))
        assertEquals(500, sms.status)
        assertEquals("internal_error", sms.json.getJSONObject("error").getString("code"))
        assertEquals("internal error", sms.json.getJSONObject("error").getString("message"))
        assertFalse(sms.bodyText.contains("SECRET"))
        assertTrue(fake.touchCalls.isNotEmpty())

        // Failure inside audit also collapses into the fixed 500 body.
        val failingAudit = object : BridgeBackend by fake {
            override fun appendAudit(entry: com.tinyandr.smsbridge.data.AuditEntry) {
                throw IllegalStateException("SECRET-AUDIT-DETAIL 836291")
            }
        }
        val auditFail = BridgeApi(failingAudit, "9.9.9-test").handle(
            signedRequest(fake, "GET", "/v1/whoami", client = client)
        )
        assertEquals(500, auditFail.status)
        assertEquals("internal_error", auditFail.json.getJSONObject("error").getString("code"))
        assertFalse(auditFail.bodyText.contains("SECRET-AUDIT"))
        assertFalse(auditFail.bodyText.contains("836291"))

        // Public /v1/health failure is also a fixed 500.
        fake.smsFailure = null
        fake.failure = RuntimeException(secret)
        val health = api(fake).handle(plainRequest("GET", "/v1/health"))
        assertEquals(500, health.status)
        assertEquals("internal_error", health.json.getJSONObject("error").getString("code"))
        assertEquals("internal error", health.json.getJSONObject("error").getString("message"))
        assertFalse(health.bodyText.contains("SECRET"))
    }

    @Test
    fun adapter_preserves_raw_query_and_lowercase_headers() {
        val rawQuery = "q=%E9%AA%8C%E8%AF%81%E7%A0%81&days=3&address=10086,%2010010"
        val req = buildApiRequest(
            method = "GET",
            path = "/v1/sms",
            rawQuery = rawQuery,
            ip = "192.168.1.50",
            headers = mapOf(
                "X-Client-Id" to "c1",
                "X-Timestamp" to "123",
                "X-Nonce" to "n1",
                "X-SIGNATURE" to "ABC",
                "Content-Type" to "application/json"
            ),
            body = ""
        )
        assertEquals("GET", req.method)
        assertEquals("/v1/sms", req.path)
        assertEquals(rawQuery, req.rawQuery) // untouched: not decoded, not reordered
        assertEquals("192.168.1.50", req.remoteIp)
        assertEquals("", req.body)
        assertEquals(
            setOf("x-client-id", "x-timestamp", "x-nonce", "x-signature", "content-type"),
            req.headers.keys
        )
        assertEquals("c1", req.headers["x-client-id"])
        assertEquals("123", req.headers["x-timestamp"])
        assertEquals("n1", req.headers["x-nonce"])
        assertEquals("ABC", req.headers["x-signature"]) // values verbatim
        assertEquals("application/json", req.headers["content-type"])

        // Null/blank adapter inputs get safe defaults.
        val empty = buildApiRequest("GET", null, null, null, null, "")
        assertEquals("/", empty.path)
        assertEquals("", empty.rawQuery)
        assertEquals("", empty.remoteIp)
        assertEquals("", empty.body)
        assertTrue(empty.headers.isEmpty())

        // Full adapter -> BridgeApi pipeline: headers that arrived in Mixed-Case
        // from NanoHTTPD are lowered, and the signature over the raw query passes.
        val fake = FakeBridgeBackend()
        val client = fake.addClient()
        val signed = signedRequest(fake, "GET", "/v1/sms", rawQuery = rawQuery, client = client)
        val mixedCaseHeaders = signed.headers.mapKeys { it.key.uppercase() }
        val adapted = buildApiRequest(
            "GET", "/v1/sms", rawQuery, signed.remoteIp, mixedCaseHeaders, ""
        )
        val viaAdapter = api(fake).handle(adapted)
        assertEquals(200, viaAdapter.status)
        val q = fake.smsQueries.single()
        assertEquals("验证码", q.search)
        assertEquals(3, q.days)
        assertEquals(listOf("10086", "10010"), q.addresses)

        // POST body passes through the adapter unchanged for pairing.
        val body = """{"code":"123456","name":"Agent"}"""
        val pairReq = buildApiRequest(
            "POST", "/v1/pair", null, "10.0.0.5", mapOf("Content-Type" to "application/json"), body
        )
        assertEquals("", pairReq.rawQuery)
        assertEquals("10.0.0.5", pairReq.remoteIp)
        assertEquals(body, pairReq.body)
        assertEquals("application/json", pairReq.headers["content-type"])
    }
}
