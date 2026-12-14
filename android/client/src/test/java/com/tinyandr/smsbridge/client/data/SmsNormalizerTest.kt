package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SmsNormalizerTest {

    private fun row(
        id: Long = 7,
        address: String = "10086",
        body: String = "hi",
        date: Long = 1_700_000_000_000L,
        type: String = "inbox",
        slot: Int = 1,
        subId: Int = 2,
        carrier: String = "中国电信",
        simNumber: String = "+8613800000000",
        read: Boolean = true,
    ) = SmsRow(id, address, body, date, type, slot, subId, carrier, simNumber, read)

    @Test
    fun copiesEveryWireField() {
        val message = SmsNormalizer.normalize("phone-1", row())
        assertEquals("phone-1", message.phoneId)
        assertEquals(7L, message.id)
        assertEquals("10086", message.address)
        assertEquals("hi", message.body)
        assertEquals(1_700_000_000_000L, message.date)
        assertEquals("inbox", message.type)
        assertEquals(1, message.slot)
        assertEquals(2, message.subId)
        assertEquals("中国电信", message.carrier)
        assertEquals("+8613800000000", message.simNumber)
        assertTrue(message.read)
        assertFalse("seen is local-only and starts false", message.seen)
    }

    @Test
    fun blankTypeBecomesInbox() {
        assertEquals("inbox", SmsNormalizer.normalize("p", row(type = "")).type)
        assertEquals("inbox", SmsNormalizer.normalize("p", row(type = "   ")).type)
        assertEquals("sent", SmsNormalizer.normalize("p", row(type = "sent")).type)
    }

    @Test
    fun unknownSlotAndSubIdAreKept() {
        // The wire maps a non-numeric slot to -1 and a missing sub_id to 0; the
        // normalizer must not "repair" them further.
        val message = SmsNormalizer.normalize("p", row(slot = -1, subId = 0))
        assertEquals(-1, message.slot)
        assertEquals(0, message.subId)
    }

    @Test
    fun emptyTextsStayEmpty() {
        val message = SmsNormalizer.normalize(
            "p",
            row(address = "", body = "", carrier = "", simNumber = ""),
        )
        assertEquals("", message.address)
        assertEquals("", message.body)
        assertEquals("", message.carrier)
        assertEquals("", message.simNumber)
    }

    @Test
    fun normalizesAListWithTheSamePhoneId() {
        val messages = SmsNormalizer.normalize("p", listOf(row(id = 1), row(id = 2)))
        assertEquals(listOf("p", "p"), messages.map { it.phoneId })
        assertEquals(listOf(1L, 2L), messages.map { it.id })
    }

    @Test
    fun forPhoneKeepsEverythingElse() {
        val message = SmsNormalizer.normalize("old", row())
        val moved = message.forPhone("new")
        assertEquals("new", moved.phoneId)
        assertEquals(message.copy(phoneId = "new"), moved)
    }
}
