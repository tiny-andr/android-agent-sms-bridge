package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsMessage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ConversationsTest {

    private fun message(
        phoneId: String = "p1",
        id: Long,
        address: String,
        date: Long,
        type: String = "inbox",
        seen: Boolean = false,
        body: String = "body-$id",
        carrier: String = "电信",
    ) = SmsMessage(
        phoneId = phoneId,
        id = id,
        address = address,
        body = body,
        date = date,
        type = type,
        slot = 0,
        subId = 1,
        carrier = carrier,
        simNumber = "",
        read = false,
        seen = seen,
    )

    @Test
    fun groupsByAddressAndSortsNewestFirst() {
        val conversations = Conversations.aggregate(
            listOf(
                message(id = 1, address = "10086", date = 100),
                message(id = 2, address = "95588", date = 300),
                message(id = 3, address = "10086", date = 200),
            ),
        )
        assertEquals(listOf("95588", "10086"), conversations.map { it.address })
        assertEquals(2, conversations[1].count)
        assertEquals(200L, conversations[1].lastDate)
        assertEquals(3L, conversations[1].latest.id)
        assertEquals("body-3", conversations[1].lastBody)
    }

    @Test
    fun unreadCountsOnlyUnseenInboxMessages() {
        val conversation = Conversations.aggregate(
            listOf(
                message(id = 1, address = "a", date = 10, seen = false),
                message(id = 2, address = "a", date = 20, seen = true),
                message(id = 3, address = "a", date = 30, type = "sent", seen = false),
            ),
        ).single()
        assertEquals(3, conversation.count)
        assertEquals(1, conversation.unread)
        assertEquals(setOf("p1"), conversation.phoneIds.toSet())
    }

    @Test
    fun multiPhoneAggregationKeepsDistinctPhonesAndCarriers() {
        val conversation = Conversations.aggregate(
            listOf(
                message(phoneId = "p1", id = 1, address = "a", date = 10, carrier = "电信"),
                message(phoneId = "p2", id = 2, address = "a", date = 20, carrier = "移动"),
            ),
        ).single()
        assertEquals(listOf("p1", "p2"), conversation.phoneIds)
        assertEquals(listOf("电信", "移动"), conversation.carriers)
    }

    @Test
    fun emptyInputProducesNoConversations() {
        assertTrue(Conversations.aggregate(emptyList()).isEmpty())
        assertFalse(
            Conversations.aggregate(listOf(message(id = 1, address = "a", date = 1))).isEmpty(),
        )
    }
}
