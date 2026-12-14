package com.tinyandr.smsbridge.client.harness

import com.tinyandr.smsbridge.client.data.ClientStore
import com.tinyandr.smsbridge.client.data.UpsertResult
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage

/**
 * In-memory [ClientStore] for JVM tests. It records what the sync engine asked
 * for ([upsertCalls], [syncResultCalls]) so a test can assert on the traffic and
 * on the resulting cache without a SQLite database.
 *
 * Deliberately a plain class in the harness package (not production code): the
 * real `StoreImpl` needs Android's SQLiteOpenHelper and Keystore, neither of
 * which exists in a JVM unit test.
 */
class FakeClientStore(
    initialSettings: Settings = Settings(),
) : ClientStore {

    private val phones = LinkedHashMap<String, PhoneDevice>()
    private val tokens = HashMap<String, String>()
    private val storedRows = HashMap<Pair<String, Long>, SmsMessage>()
    private var currentSettings = initialSettings

    /** One entry per [upsertMessages] call: (phoneId, rows offered). */
    val upsertCalls = mutableListOf<Pair<String, List<SmsMessage>>>()

    /** One entry per [setSyncResult] call. */
    val syncResultCalls = mutableListOf<SyncResultCall>()

    data class SyncResultCall(
        val id: String,
        val lastSmsId: Long,
        val lastSyncAt: Long,
        val lastError: String,
        val authError: Boolean,
    )

    override fun listPhones(): List<PhoneDevice> = phones.values.toList()

    override fun getPhone(id: String): PhoneDevice? = phones[id]

    override fun savePhone(phone: PhoneDevice, token: String?) {
        phones[phone.id] = phone
        if (token != null) tokens[phone.id] = token
    }

    override fun removePhone(id: String) {
        phones.remove(id)
        tokens.remove(id)
        storedRows.keys.removeIf { (phoneId, _) -> phoneId == id }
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
        syncResultCalls += SyncResultCall(id, lastSmsId, lastSyncAt, lastError, authError)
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
        upsertCalls += phoneId to rows
        var added = 0
        var updated = 0
        rows.forEach { row ->
            val key = phoneId to row.id
            val existing = storedRows[key]
            if (existing == null) {
                added++
                storedRows[key] = row.copy(phoneId = phoneId)
            } else {
                updated++
                // `seen` is local-only and survives an update, like the SQLite store.
                storedRows[key] = row.copy(phoneId = phoneId, seen = existing.seen)
            }
        }
        return UpsertResult(added, updated, messageCount(phoneId))
    }

    override fun messages(phoneId: String?, limit: Int): List<SmsMessage> =
        storedRows.values
            .filter { phoneId == null || it.phoneId == phoneId }
            .sortedByDescending { it.date }
            .take(limit)

    override fun messagesFor(phoneId: String?, address: String, limit: Int): List<SmsMessage> =
        storedRows.values
            .filter { (phoneId == null || it.phoneId == phoneId) && it.address == address }
            .sortedBy { it.date }
            .take(limit)

    override fun markSeen(phoneId: String?, address: String): Int {
        var changed = 0
        storedRows.entries.forEach { (key, message) ->
            val matches = (phoneId == null || key.first == phoneId) && message.address == address
            if (matches && !message.seen) {
                storedRows[key] = message.copy(seen = true)
                changed++
            }
        }
        return changed
    }

    override fun markAllSeen(phoneId: String?): Int {
        var changed = 0
        storedRows.entries.forEach { (key, message) ->
            val matches = phoneId == null || key.first == phoneId
            if (matches && !message.seen) {
                storedRows[key] = message.copy(seen = true)
                changed++
            }
        }
        return changed
    }

    override fun clearMessages(phoneId: String?) {
        if (phoneId == null) {
            storedRows.clear()
        } else {
            storedRows.keys.removeIf { (storedPhoneId, _) -> storedPhoneId == phoneId }
        }
    }

    override fun prune(keepDays: Int): Int {
        if (keepDays <= 0) return 0
        val cutoff = System.currentTimeMillis() - keepDays.toLong() * 86_400_000L
        val stale = storedRows.filterValues { it.date < cutoff }.keys
        stale.forEach { storedRows.remove(it) }
        return stale.size
    }

    override fun settings(): Settings = currentSettings

    override fun saveSettings(settings: Settings) {
        currentSettings = settings
    }

    override fun messageCount(): Int = storedRows.size

    fun messageCount(phoneId: String): Int =
        storedRows.keys.count { (storedPhoneId, _) -> storedPhoneId == phoneId }

    fun cached(phoneId: String? = null): List<SmsMessage> =
        storedRows.values.filter { phoneId == null || it.phoneId == phoneId }
}
