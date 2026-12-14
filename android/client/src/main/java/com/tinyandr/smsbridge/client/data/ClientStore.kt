package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage

data class UpsertResult(val added: Int, val updated: Int, val total: Int)

/**
 * Local persistence: SQLite for phones/messages, SharedPreferences for settings.
 *
 * The pairing token never lands in the database in the clear — [savePhone] takes
 * it and keeps the encrypted blob in the app's private storage (Android
 * Keystore, the equivalent of the Windows client's DPAPI). Everything is
 * synchronous and called from a background dispatcher.
 */
interface ClientStore {
    fun listPhones(): List<PhoneDevice>
    fun getPhone(id: String): PhoneDevice?

    /** Insert or update; a non-null [token] replaces the sealed token for [phone]. */
    fun savePhone(phone: PhoneDevice, token: String? = null)
    fun removePhone(id: String)
    fun tokenOf(id: String): String

    fun setHealth(id: String, health: HealthInfo?)

    fun setSyncResult(
        id: String,
        lastSmsId: Long,
        lastSyncAt: Long,
        lastError: String = "",
        authError: Boolean = false,
    )

    fun upsertMessages(phoneId: String, rows: List<SmsMessage>): UpsertResult

    /** Newest first; [phoneId] null = every paired phone. */
    fun messages(phoneId: String?, limit: Int): List<SmsMessage>
    fun messagesFor(phoneId: String?, address: String, limit: Int): List<SmsMessage>

    fun markSeen(phoneId: String?, address: String): Int

    /** Mark every cached message as seen (local only); returns the rows changed. */
    fun markAllSeen(phoneId: String?): Int

    fun clearMessages(phoneId: String?)

    /** Delete cached rows older than [keepDays] days; 0 keeps everything. */
    fun prune(keepDays: Int): Int

    fun settings(): Settings
    fun saveSettings(settings: Settings)

    fun messageCount(): Int
}
