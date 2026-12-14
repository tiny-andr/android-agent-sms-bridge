package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsMessage

/** One conversation, aggregated the way the Windows client's list does. */
data class Conversation(
    val address: String,
    val count: Int,
    /** Unseen inbox messages only — sent messages are never "unread". */
    val unread: Int,
    val lastDate: Long,
    val lastBody: String,
    val lastType: String,
    val phoneIds: List<String>,
    val carriers: List<String>,
    val latest: SmsMessage,
)

/**
 * Groups cached messages by sender/recipient. The Windows client aggregates by
 * `address` across paired phones, so the same number is one row even when two
 * phones cached it; ordering is newest conversation first.
 */
object Conversations {
    fun aggregate(messages: List<SmsMessage>): List<Conversation> {
        val groups = LinkedHashMap<String, MutableList<SmsMessage>>()
        for (message in messages) {
            groups.getOrPut(message.address) { mutableListOf() } += message
        }
        return groups.map { (address, rows) ->
            val latest = rows.maxWithOrNull(compareBy({ it.date }, { it.id })) ?: rows.first()
            Conversation(
                address = address,
                count = rows.size,
                unread = rows.count { it.isInbox && !it.seen },
                lastDate = latest.date,
                lastBody = latest.body,
                lastType = latest.type,
                phoneIds = rows.map { it.phoneId }.distinct(),
                carriers = rows.map { it.carrier }.filter { it.isNotEmpty() }.distinct(),
                latest = latest,
            )
        }.sortedByDescending { it.lastDate }
    }
}
