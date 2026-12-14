package com.tinyandr.smsbridge.client.ui

import com.tinyandr.smsbridge.client.model.SimInfo
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Conversation aggregation + filtering, ported from the Windows renderer. */
class MsgLogicTest {

    private fun msg(
        id: Long = 1L,
        phoneId: String = "p1",
        address: String = "13912345678",
        body: String = "hello",
        date: Long = 1_000L,
        type: String = "inbox",
        slot: Int = 0,
        simNumber: String = "",
        read: Boolean = true,
        seen: Boolean = false,
    ): SmsMessage = SmsMessage(
        phoneId = phoneId,
        id = id,
        address = address,
        body = body,
        date = date,
        type = type,
        slot = slot,
        subId = 0,
        carrier = "CMCC",
        simNumber = simNumber,
        read = read,
        seen = seen,
    )

    @Test
    fun `unread means inbox and neither read nor seen`() {
        assertTrue(MsgLogic.isUnread(msg(read = false, seen = false)))
        assertFalse(MsgLogic.isUnread(msg(read = true, seen = false)))
        assertFalse(MsgLogic.isUnread(msg(read = false, seen = true)))
        assertFalse(MsgLogic.isUnread(msg(type = "sent", read = false)))
    }

    @Test
    fun `counts honour the view mode and the device scope`() {
        val messages = listOf(
            msg(id = 1, type = "inbox", read = false),
            msg(id = 2, type = "inbox", read = true),
            msg(id = 3, type = "sent", read = true),
            msg(id = 4, phoneId = "p2", type = "inbox", read = false),
            msg(id = 5, type = "draft", read = false),
        )
        val scoped = ViewFilter(phoneId = "p1")
        assertEquals(ViewCounts(all = 3, inbox = 2, sent = 1, unread = 1), MsgLogic.counts(messages, scoped))
        assertEquals(ViewCounts(all = 4, inbox = 3, sent = 1, unread = 2), MsgLogic.counts(messages, ViewFilter()))
        // drafts never show up, so the scoped count is 3 and not 4
        assertEquals(3, MsgLogic.counts(messages, ViewFilter(phoneId = "p1")).all)
    }

    @Test
    fun `search matches number or body case insensitively`() {
        val m = msg(address = "10086", body = "Your Code is 1234", type = "inbox")
        assertTrue(MsgLogic.matches(m, ViewFilter(query = "code")))
        assertTrue(MsgLogic.matches(m, ViewFilter(query = "10086")))
        assertFalse(MsgLogic.matches(m, ViewFilter(query = "139")))
        assertTrue(MsgLogic.matches(m, ViewFilter(query = "  CODE  ")))
    }

    @Test
    fun `drafts are never listed`() {
        assertFalse(MsgLogic.matches(msg(type = "draft"), ViewFilter()))
    }

    @Test
    fun `conversations group by address newest first`() {
        val messages = listOf(
            msg(id = 1, address = "A", date = 100, read = true),
            msg(id = 2, address = "A", date = 300, read = false),
            msg(id = 3, address = "B", date = 200, read = true, type = "sent"),
        )
        val conversations = MsgLogic.build(messages, ViewFilter())
        assertEquals(2, conversations.size)
        assertEquals("A", conversations[0].address)
        assertEquals(300L, conversations[0].last.date)
        assertEquals(2, conversations[0].count)
        assertEquals(1, conversations[0].unread)
        assertEquals("B", conversations[1].address)
        assertEquals(0, conversations[1].unread)
    }

    @Test
    fun `sim key prefers the slot then the number`() {
        assertEquals("slot:1", MsgLogic.simKey(msg(slot = 1)))
        assertEquals("num:19973712132", MsgLogic.simKey(msg(slot = -1, simNumber = "+8619973712132")))
        assertEquals("", MsgLogic.simKey(msg(slot = -1, simNumber = "")))
    }

    @Test
    fun `sim options merge health and cache sorted by slot`() {
        val health = listOf(SimInfo(slot = 0, subId = 1, carrier = "CMCC", number = "13912345678"))
        val messages = listOf(
            msg(id = 1, slot = 0),
            msg(id = 2, slot = 1, simNumber = "19973712132"),
            msg(id = 3, slot = 1, simNumber = "19973712132", type = "sent"),
        )
        val sims = MsgLogic.sims(messages, ViewFilter(phoneId = "p1"), health)
        assertEquals(2, sims.size)
        assertEquals(0, sims[0].slot)
        assertEquals("13912345678", sims[0].number)
        assertEquals(1, sims[0].count)
        assertEquals(1, sims[1].slot)
        assertEquals(2, sims[1].count)
    }

    @Test
    fun `sim option counts follow the active mode`() {
        val messages = listOf(
            msg(id = 1, slot = 0, type = "inbox"),
            msg(id = 2, slot = 1, type = "sent"),
        )
        val sims = MsgLogic.sims(messages, ViewFilter(mode = MsgFilter.SENT), emptyList())
        assertEquals(1, sims.size)
        assertEquals(1, sims[0].slot)
        assertEquals(1, sims[0].count)
    }

    @Test
    fun `verification-code protection shows when any phone reports it`() {
        fun phone(id: String, blocked: Boolean?) = PhoneDevice(
            id = id,
            name = id,
            url = "https://127.0.0.1:8787",
            clientId = "c-$id",
            fingerprint = "f",
            lastSmsId = 0L,
            lastSyncAt = 0L,
            lastError = "",
            authError = false,
            createdAt = 0L,
            health = blocked?.let { HealthInfo(verificationCodeBlocked = it) },
        )

        assertFalse(MsgLogic.verificationBlocked(emptyList()))
        assertFalse(MsgLogic.verificationBlocked(listOf(phone("a", null), phone("b", false))))
        assertTrue(MsgLogic.verificationBlocked(listOf(phone("a", false), phone("b", true))))
    }
}
