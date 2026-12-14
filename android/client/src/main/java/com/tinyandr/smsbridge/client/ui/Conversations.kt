package com.tinyandr.smsbridge.client.ui

import com.tinyandr.smsbridge.client.model.SimInfo
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.PhoneDevice

/** The four list filters of the Windows client. */
enum class MsgFilter { ALL, INBOX, SENT, UNREAD }

/**
 * What the list currently shows: filter + device scope + SIM scope + search.
 * All of it is plain data so [MsgLogic] can be unit tested.
 */
data class ViewFilter(
    val mode: MsgFilter = MsgFilter.ALL,
    val phoneId: String? = null,
    val simKey: String? = null,
    val query: String = "",
)

data class ViewCounts(
    val all: Int = 0,
    val inbox: Int = 0,
    val sent: Int = 0,
    val unread: Int = 0,
) {
    fun of(mode: MsgFilter): Int = when (mode) {
        MsgFilter.ALL -> all
        MsgFilter.INBOX -> inbox
        MsgFilter.SENT -> sent
        MsgFilter.UNREAD -> unread
    }
}

/** One card of the SIM chip row. [slot] is -1 when the row predates simNumber. */
data class SimOption(
    val key: String,
    val slot: Int,
    val number: String,
    val count: Int,
)

/**
 * One conversation, aggregated from the cached messages exactly like
 * `buildConversations()` in `windows-rust/web/ui/app.js`: keyed by address, so
 * several paired phones merge into one thread (the Windows behaviour).
 */
data class Conversation(
    val address: String,
    val last: SmsMessage,
    val count: Int,
    val unread: Int,
    val simKeys: List<String>,
    val lastSimSlot: Int,
    val lastSimNumber: String,
)

object MsgLogic {

    /**
     * True when any paired phone reports that the system hides verification
     * codes from third-party readers — sync silently misses those messages.
     */
    fun verificationBlocked(phones: List<PhoneDevice>): Boolean =
        phones.any { it.health?.verificationCodeBlocked == true }

    fun isUnread(m: SmsMessage): Boolean = m.isInbox && !m.read && !m.seen

    /**
     * Stable grouping key for the receiving SIM: the physical slot (rows cached
     * before 1.1.0 carry the slot but not the number), else the number.
     */
    fun simKey(m: SmsMessage): String = when {
        m.slot >= 0 -> "slot:${m.slot}"
        m.simNumber.isNotEmpty() -> "num:${PhoneFmt.simDigits(m.simNumber)}"
        else -> ""
    }

    fun matchesMode(m: SmsMessage, mode: MsgFilter): Boolean = when (mode) {
        MsgFilter.ALL -> true
        MsgFilter.INBOX -> m.type == "inbox"
        MsgFilter.SENT -> m.type == "sent"
        MsgFilter.UNREAD -> isUnread(m)
    }

    fun matches(m: SmsMessage, view: ViewFilter): Boolean {
        if (m.type == "draft") return false
        if (view.phoneId != null && m.phoneId != view.phoneId) return false
        if (view.simKey != null && simKey(m) != view.simKey) return false
        if (!matchesMode(m, view.mode)) return false
        val q = view.query.trim().lowercase()
        if (q.isNotEmpty()) {
            val hit = m.address.lowercase().contains(q) || m.body.lowercase().contains(q)
            if (!hit) return false
        }
        return true
    }

    fun counts(messages: List<SmsMessage>, view: ViewFilter): ViewCounts {
        var all = 0
        var inbox = 0
        var sent = 0
        var unread = 0
        for (m in messages) {
            if (m.type == "draft") continue
            if (view.phoneId != null && m.phoneId != view.phoneId) continue
            if (view.simKey != null && simKey(m) != view.simKey) continue
            all++
            if (m.type == "inbox") inbox++
            if (m.type == "sent") sent++
            if (isUnread(m)) unread++
        }
        return ViewCounts(all, inbox, sent, unread)
    }

    /**
     * SIM chips of the current device scope, merged from the phone's health
     * snapshot and the cache. The caller passes the health SIMs of that one
     * phone (or an empty list while browsing all devices).
     */
    fun sims(
        messages: List<SmsMessage>,
        view: ViewFilter,
        healthSims: List<SimInfo>,
    ): List<SimOption> {
        val byKey = LinkedHashMap<String, SimOption>()
        for (s in healthSims) {
            byKey["slot:${s.slot}"] = SimOption("slot:${s.slot}", s.slot, s.number, 0)
        }
        for (m in messages) {
            if (view.phoneId != null && m.phoneId != view.phoneId) continue
            // A card only shows up for the current view when it has messages in it;
            // the phone's health snapshot still contributes every physical card.
            if (m.type == "draft" || !matchesMode(m, view.mode)) continue
            val key = simKey(m)
            if (key.isEmpty()) continue
            val known = byKey[key]
            val number = m.simNumber.ifEmpty { known?.number ?: "" }
            val slot = if (m.slot >= 0) m.slot else known?.slot ?: -1
            byKey[key] = SimOption(key, slot, number, (known?.count ?: 0) + 1)
        }
        return byKey.values.filter { it.slot >= 0 }.sortedBy { it.slot }
    }

    fun build(messages: List<SmsMessage>, view: ViewFilter): List<Conversation> {
        val byAddress = LinkedHashMap<String, MutableList<SmsMessage>>()
        for (m in messages) {
            if (!matches(m, view)) continue
            byAddress.getOrPut(m.address) { ArrayList() }.add(m)
        }
        val out = ArrayList<Conversation>(byAddress.size)
        for ((address, list) in byAddress) {
            list.sortByDescending { it.date }
            val last = list.first()
            var unread = 0
            val simKeys = LinkedHashSet<String>()
            for (m in list) {
                if (isUnread(m)) unread++
                val k = simKey(m)
                if (k.isNotEmpty()) simKeys.add(k)
            }
            out.add(
                Conversation(
                    address = address,
                    last = last,
                    count = list.size,
                    unread = unread,
                    simKeys = simKeys.toList(),
                    lastSimSlot = last.slot,
                    lastSimNumber = last.simNumber,
                ),
            )
        }
        out.sortByDescending { it.last.date }
        return out
    }
}
