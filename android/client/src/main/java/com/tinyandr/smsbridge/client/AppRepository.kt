package com.tinyandr.smsbridge.client

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.net.ProbeResult
import kotlinx.coroutines.flow.StateFlow

data class SyncUiState(
    val running: Boolean = false,
    val lastAt: Long = 0,
    val lastAdded: Int = 0,
    val message: String = "",
    val error: String? = null,
)

data class SyncSummary(
    val phones: Int = 0,
    val added: Int = 0,
    val updated: Int = 0,
    val total: Int = 0,
    val fetched: Int = 0,
)

/**
 * The single façade the UI talks to. Implemented by `AppRepositoryImpl`
 * (`repository/`), which wires the store, the sync engine, the WorkManager
 * scheduler and new-SMS notifications together.
 *
 * Everything that touches disk or network is a suspend function on IO.
 */
interface AppRepository {
    val phones: StateFlow<List<PhoneDevice>>
    val settings: StateFlow<Settings>

    /** Cached messages, newest first, capped (the UI derives conversations). */
    val messages: StateFlow<List<SmsMessage>>
    val syncState: StateFlow<SyncUiState>
    val loaded: StateFlow<Boolean>

    /** Read the whole cache into the flows; idempotent. */
    suspend fun load()

    /** TOFU probe: certificate fingerprint + health. Does not pair. */
    suspend fun probe(url: String): ProbeResult

    /** Pair with a 6-digit code. [existingId] re-pairs a known phone (keeps its cache). */
    suspend fun pair(name: String, url: String, code: String, existingId: String? = null): PhoneDevice

    /** Import a client_id/token copied from another machine's credentials file. */
    suspend fun importCredentials(name: String, url: String, clientId: String, token: String): PhoneDevice

    suspend fun removePhone(id: String)
    suspend fun renamePhone(id: String, name: String)
    suspend fun refreshHealth(id: String): HealthInfo?

    suspend fun syncOne(id: String): SyncSummary
    suspend fun syncAll(): SyncSummary

    /** Mark every message of [address] as seen (local only). */
    suspend fun markSeen(phoneId: String?, address: String)

    /** Mark every cached message of every paired server as seen (local only). */
    suspend fun markAllSeen()

    suspend fun thread(phoneId: String?, address: String, limit: Int = 2000): List<SmsMessage>

    suspend fun updateSettings(transform: (Settings) -> Settings): Settings

    suspend fun clearMessages(phoneId: String?)

    /** CSV text (BOM + CRLF, same columns as the Windows client's export). */
    suspend fun renderCsv(phoneId: String?, address: String?): String
}
