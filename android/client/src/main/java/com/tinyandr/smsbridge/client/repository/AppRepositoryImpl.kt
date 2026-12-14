package com.tinyandr.smsbridge.client.repository

import android.content.Context
import com.tinyandr.smsbridge.client.AppRepository
import com.tinyandr.smsbridge.client.SyncSummary
import com.tinyandr.smsbridge.client.SyncUiState
import com.tinyandr.smsbridge.client.data.CsvExport
import com.tinyandr.smsbridge.client.data.SettingsCodec
import com.tinyandr.smsbridge.client.data.StoreImpl
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.net.BridgeApi
import com.tinyandr.smsbridge.client.net.BridgeApiImpl
import com.tinyandr.smsbridge.client.net.BridgeException
import com.tinyandr.smsbridge.client.net.ProbeResult
import com.tinyandr.smsbridge.client.notify.NewSmsNotifier
import com.tinyandr.smsbridge.client.sync.SyncEngineImpl
import com.tinyandr.smsbridge.client.sync.SyncScheduler
import java.util.Locale
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * The single façade the UI talks to: store + sync engine + WorkManager +
 * notifications, with every write serialised through a [Mutex].
 *
 * The state flows are snapshots refreshed after each mutation; the store remains
 * the source of truth so a process death never leaves the UI ahead of the disk.
 */
class AppRepositoryImpl(context: Context) : AppRepository {

    private val appContext = context.applicationContext
    private val store: StoreImpl = StoreImpl(appContext)
    private val api: BridgeApi = BridgeApiImpl()
    private val engine = SyncEngineImpl(store, api)
    private val notifier = NewSmsNotifier(appContext)
    private val scheduler = SyncScheduler(appContext)
    private val mutex = Mutex()

    private val _phones = MutableStateFlow<List<PhoneDevice>>(emptyList())
    private val _settings = MutableStateFlow(store.settings())
    private val _messages = MutableStateFlow<List<SmsMessage>>(emptyList())
    private val _syncState = MutableStateFlow(SyncUiState())
    private val _loaded = MutableStateFlow(false)

    override val phones: StateFlow<List<PhoneDevice>> = _phones.asStateFlow()
    override val settings: StateFlow<Settings> = _settings.asStateFlow()
    override val messages: StateFlow<List<SmsMessage>> = _messages.asStateFlow()
    override val syncState: StateFlow<SyncUiState> = _syncState.asStateFlow()
    override val loaded: StateFlow<Boolean> = _loaded.asStateFlow()

    init {
        // The job must exist before the first UI frame even if load() is late.
        scheduler.apply(_settings.value.syncIntervalMin)
        notifier.ensureChannel(resolvedLang(_settings.value))
    }

    override suspend fun load() = withContext(Dispatchers.IO) {
        mutex.withLock {
            val current = store.settings()
            store.prune(current.keepDays)
            _settings.value = current
            scheduler.apply(current.syncIntervalMin)
            refreshLocked()
            _loaded.value = true
        }
    }

    override suspend fun probe(url: String): ProbeResult = withContext(Dispatchers.IO) {
        api.probe(url)
    }

    override suspend fun pair(
        name: String,
        url: String,
        code: String,
        existingId: String?,
    ): PhoneDevice = withContext(Dispatchers.IO) {
        val existing = existingId?.let { store.getPhone(it) }
        // TOFU: read the presented certificate first, then only send the pairing
        // code to that exact certificate (same order as windows-rust app::pair).
        val probed = api.probe(url)
        val creds = api.pair(
            url = probed.baseUrl,
            code = code,
            // The phone's pairing list is about *clients*, so introduce this
            // device by its own model — like the Windows client sends its
            // COMPUTERNAME. The typed name is a local label for the server and
            // must never be sent (the field's helper text promises that).
            name = thisDeviceName(),
            expectedFingerprint = probed.fingerprint,
        )
        val now = System.currentTimeMillis()
        val phone = PhoneDevice(
            id = existing?.id ?: UUID.randomUUID().toString(),
            name = name.ifBlank { existing?.name ?: defaultName(probed.health) },
            url = probed.baseUrl,
            clientId = creds.clientId,
            fingerprint = creds.fingerprint.ifBlank { probed.fingerprint },
            lastSmsId = existing?.lastSmsId ?: 0L,
            lastSyncAt = existing?.lastSyncAt ?: 0L,
            lastError = "",
            authError = false,
            createdAt = existing?.createdAt ?: now,
            health = probed.health,
        )
        store.savePhone(phone, creds.token)
        mutex.withLock { refreshLocked() }
        // Pairing is only useful once there is something to read, but a failed
        // first sync must never lose the pairing: it is recorded as lastError.
        try {
            engine.syncPhone(phone.id, full = true)
        } catch (err: BridgeException) {
            store.setSyncResult(
                id = phone.id,
                lastSmsId = phone.lastSmsId,
                lastSyncAt = phone.lastSyncAt,
                lastError = err.message ?: "同步失败",
                authError = err.isUnauthorized,
            )
        }
        mutex.withLock { refreshLocked() }
        store.getPhone(phone.id) ?: phone
    }

    override suspend fun importCredentials(
        name: String,
        url: String,
        clientId: String,
        token: String,
    ): PhoneDevice = withContext(Dispatchers.IO) {
        val probed = api.probe(url)
        val phone = PhoneDevice(
            id = UUID.randomUUID().toString(),
            name = name.ifBlank { defaultName(probed.health) },
            url = probed.baseUrl,
            clientId = clientId,
            fingerprint = probed.fingerprint,
            lastSmsId = 0L,
            lastSyncAt = 0L,
            lastError = "",
            authError = false,
            createdAt = System.currentTimeMillis(),
            health = probed.health,
        )
        store.savePhone(phone, token)
        mutex.withLock { refreshLocked() }
        try {
            engine.syncPhone(phone.id, full = true)
        } catch (err: BridgeException) {
            store.setSyncResult(
                id = phone.id,
                lastSmsId = phone.lastSmsId,
                lastSyncAt = phone.lastSyncAt,
                lastError = err.message ?: "同步失败",
                authError = err.isUnauthorized,
            )
        }
        mutex.withLock { refreshLocked() }
        store.getPhone(phone.id) ?: phone
    }

    override suspend fun removePhone(id: String) = withContext(Dispatchers.IO) {
        mutex.withLock {
            store.removePhone(id)
            refreshLocked()
        }
    }

    override suspend fun renamePhone(id: String, name: String) = withContext(Dispatchers.IO) {
        mutex.withLock {
            store.getPhone(id)?.let { store.savePhone(it.copy(name = name.trim()), token = null) }
            refreshLocked()
        }
    }

    override suspend fun refreshHealth(id: String): HealthInfo? = withContext(Dispatchers.IO) {
        val phone = store.getPhone(id) ?: return@withContext null
        try {
            val health = api.health(phone.url, phone.fingerprint)
            store.setHealth(id, health)
            mutex.withLock { refreshLocked() }
            health
        } catch (err: BridgeException) {
            store.setHealth(id, null)
            store.setSyncResult(
                id = id,
                lastSmsId = phone.lastSmsId,
                lastSyncAt = phone.lastSyncAt,
                lastError = err.message ?: "连接失败",
                authError = err.isUnauthorized,
            )
            mutex.withLock { refreshLocked() }
            null
        }
    }

    override suspend fun syncOne(id: String): SyncSummary = withContext(Dispatchers.IO) {
        _syncState.value = SyncUiState(running = true)
        try {
            val result = engine.syncPhone(id)
            val phoneName = store.getPhone(id)?.name.orEmpty()
            if (result.added > 0) {
                maybeNotify(result.added, phoneName)
            }
            mutex.withLock { refreshLocked() }
            _syncState.value = SyncUiState(
                running = false,
                lastAt = System.currentTimeMillis(),
                lastAdded = result.added,
            )
            SyncSummary(
                phones = 1,
                added = result.added,
                updated = result.updated,
                total = result.total,
                fetched = result.fetched,
            )
        } catch (err: BridgeException) {
            mutex.withLock { refreshLocked() }
            _syncState.value = SyncUiState(
                running = false,
                lastAt = System.currentTimeMillis(),
                error = err.message ?: "同步失败",
            )
            SyncSummary()
        }
    }

    override suspend fun syncAll(): SyncSummary = withContext(Dispatchers.IO) {
        _syncState.value = SyncUiState(running = true)
        var added = 0
        var updated = 0
        var total = 0
        var fetched = 0
        var phonesDone = 0
        var lastError: String? = null
        val targets = store.listPhones()
        for (phone in targets) {
            try {
                val result = engine.syncPhone(phone.id)
                phonesDone++
                added += result.added
                updated += result.updated
                total += result.total
                fetched += result.fetched
            } catch (err: BridgeException) {
                lastError = err.message ?: "同步失败"
            }
        }
        if (added > 0) {
            maybeNotify(added, targets.firstOrNull()?.name.orEmpty())
        }
        mutex.withLock {
            store.prune(store.settings().keepDays)
            refreshLocked()
        }
        _syncState.value = SyncUiState(
            running = false,
            lastAt = System.currentTimeMillis(),
            lastAdded = added,
            error = lastError,
        )
        SyncSummary(
            phones = phonesDone,
            added = added,
            updated = updated,
            total = total,
            fetched = fetched,
        )
    }

    override suspend fun markSeen(phoneId: String?, address: String) =
        withContext(Dispatchers.IO) {
            mutex.withLock {
                store.markSeen(phoneId, address)
                refreshLocked()
            }
        }

    override suspend fun markAllSeen() = withContext(Dispatchers.IO) {
        mutex.withLock {
            store.markAllSeen(null)
            refreshLocked()
        }
    }

    override suspend fun thread(
        phoneId: String?,
        address: String,
        limit: Int,
    ): List<SmsMessage> = withContext(Dispatchers.IO) {
        store.messagesFor(phoneId, address, limit)
    }

    override suspend fun updateSettings(transform: (Settings) -> Settings): Settings =
        withContext(Dispatchers.IO) {
            mutex.withLock {
                val before = store.settings()
                val next = transform(before)
                store.saveSettings(next)
                _settings.value = store.settings()
                if (next.syncIntervalMin != before.syncIntervalMin) {
                    scheduler.apply(next.syncIntervalMin)
                }
                if (next.keepDays != before.keepDays) {
                    store.prune(next.keepDays)
                }
                refreshLocked()
                _settings.value
            }
        }

    override suspend fun clearMessages(phoneId: String?) = withContext(Dispatchers.IO) {
        mutex.withLock {
            store.clearMessages(phoneId)
            refreshLocked()
        }
    }

    override suspend fun renderCsv(phoneId: String?, address: String?): String =
        withContext(Dispatchers.IO) {
            val lang = resolvedLang(store.settings())
            val rows = if (address.isNullOrBlank()) {
                store.messages(phoneId, EXPORT_LIMIT)
            } else {
                store.messagesFor(phoneId, address, EXPORT_LIMIT)
            }
            CsvExport.render(rows, lang)
        }

    // ------------------------------------------------------------------ helpers

    private fun refreshLocked() {
        _phones.value = store.listPhones()
        _settings.value = store.settings()
        _messages.value = store.messages(null, FLOW_MESSAGE_LIMIT)
    }

    private fun resolvedLang(settings: Settings): String =
        SettingsCodec.resolveLang(settings.lang, Locale.getDefault().language)

    private fun maybeNotify(added: Int, phoneName: String) {
        val settings = store.settings()
        if (!settings.notifyNew) return
        val recent = store.messages(null, added.coerceAtMost(NOTIFICATION_SAMPLE))
        notifier.notifyNew(
            added = added,
            messages = recent,
            lang = resolvedLang(settings),
            phoneName = if (store.listPhones().size > 1) phoneName else "",
        )
    }

    private fun defaultName(health: HealthInfo): String =
        health.model.ifBlank { DEFAULT_PHONE_NAME }

    /** Name this client shows up under in the server's pairing list. */
    private fun thisDeviceName(): String {
        val manufacturer = android.os.Build.MANUFACTURER?.trim().orEmpty()
        val model = android.os.Build.MODEL?.trim().orEmpty()
        return when {
            model.isEmpty() -> DEFAULT_CLIENT_NAME
            manufacturer.isEmpty() || model.startsWith(manufacturer, ignoreCase = true) -> model
            else -> "$manufacturer $model"
        }
    }

    private companion object {
        /** Cap for the `messages` flow; the UI only derives conversations from it. */
        const val FLOW_MESSAGE_LIMIT = 20_000
        /** Hard cap for a CSV export (whole cache for one/all phones). */
        const val EXPORT_LIMIT = 100_000
        const val NOTIFICATION_SAMPLE = 5
        const val DEFAULT_PHONE_NAME = "我的手机"
        const val DEFAULT_CLIENT_NAME = "Android Reader"
    }
}
