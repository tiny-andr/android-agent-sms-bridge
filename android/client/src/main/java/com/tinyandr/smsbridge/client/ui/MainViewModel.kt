package com.tinyandr.smsbridge.client.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.AppRepository
import com.tinyandr.smsbridge.client.SyncSummary
import com.tinyandr.smsbridge.client.SyncUiState
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Everything MainActivity renders in one immutable snapshot. */
data class MainUiState(
    val loaded: Boolean = false,
    val phones: List<PhoneDevice> = emptyList(),
    val conversations: List<Conversation> = emptyList(),
    val counts: ViewCounts = ViewCounts(),
    val sims: List<SimOption> = emptyList(),
    val view: ViewFilter = ViewFilter(),
    val sync: SyncUiState = SyncUiState(),
    val settings: Settings = Settings(),
    /** every cached message, drafts excluded */
    val messageCount: Int = 0,
    val unreadCount: Int = 0,
    val latestSyncAt: Long = 0,
    /** slot → live SIM number from the phone's health snapshot */
    val simNumbers: Map<Int, String> = emptyMap(),
    val now: Long = System.currentTimeMillis(),
)

/**
 * Holds the [AppRepository] for the whole session and folds its flows into one
 * UI snapshot. All disk/network calls are the repository's suspend functions —
 * nothing here blocks the main thread.
 */
class MainViewModel(app: Application) : AndroidViewModel(app) {

    private val repo: AppRepository = AppContainer.repository(app)
    private val filters = MutableStateFlow(ViewFilter())

    /** Re-renders "5 min ago" and the device dots every half minute. */
    private val ticker = flow {
        while (true) {
            emit(System.currentTimeMillis())
            delay(30_000L)
        }
    }

    val state: StateFlow<MainUiState> = combine(
        combine(repo.phones, repo.messages) { phones, messages -> phones to messages },
        combine(repo.settings, repo.syncState) { settings, sync -> settings to sync },
        repo.loaded,
        filters,
        ticker,
    ) { phonesAndMessages, settingsAndSync, loaded, view, now ->
        build(phonesAndMessages.first, phonesAndMessages.second, settingsAndSync.first, settingsAndSync.second, loaded, view, now)
    }.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000L),
        initialValue = MainUiState(now = System.currentTimeMillis()),
    )

    private fun build(
        phones: List<PhoneDevice>,
        messages: List<com.tinyandr.smsbridge.client.model.SmsMessage>,
        settings: Settings,
        sync: SyncUiState,
        loaded: Boolean,
        view: ViewFilter,
        now: Long,
    ): MainUiState {
        val scopeId = view.phoneId ?: phones.singleOrNull()?.id
        val scopePhone = phones.firstOrNull { it.id == scopeId }
        val healthSims = scopePhone?.health?.sims ?: emptyList()

        // The SIM filter only exists once a single device has 2+ cards.
        val sims = if (scopeId == null) emptyList() else MsgLogic.sims(messages, view, healthSims)
        val simKey = if (sims.size >= 2) view.simKey else null
        val effective = view.copy(simKey = simKey)

        val counts = MsgLogic.counts(messages, effective)
        val conversations = MsgLogic.build(messages, effective)

        val simNumbers = HashMap<Int, String>()
        for (s in healthSims) if (s.number.isNotEmpty()) simNumbers[s.slot] = s.number
        for (m in messages) {
            if (scopeId != null && m.phoneId != scopeId) continue
            if (m.slot >= 0 && m.simNumber.isNotEmpty() && !simNumbers.containsKey(m.slot)) {
                simNumbers[m.slot] = m.simNumber
            }
        }

        val latestSyncAt = phones.map { it.lastSyncAt }.maxOrNull() ?: 0L
        val unread = messages.count { MsgLogic.isUnread(it) }

        return MainUiState(
            loaded = loaded,
            phones = phones,
            conversations = conversations,
            counts = counts,
            sims = sims,
            view = effective,
            sync = sync,
            settings = settings,
            messageCount = messages.count { it.type != "draft" },
            unreadCount = unread,
            latestSyncAt = latestSyncAt,
            simNumbers = simNumbers,
            now = now,
        )
    }

    fun load(onDone: (() -> Unit)? = null) {
        viewModelScope.launch {
            runCatching { repo.load() }
            onDone?.invoke()
        }
    }

    fun setFilter(mode: MsgFilter) = filters.update { it.copy(mode = mode) }

    fun setPhone(phoneId: String?) = filters.update { it.copy(phoneId = phoneId, simKey = null) }

    fun setSim(simKey: String?) = filters.update { it.copy(simKey = simKey) }

    fun setQuery(query: String) = filters.update { it.copy(query = query) }

    fun syncAll(onDone: ((Result<SyncSummary>) -> Unit)? = null) {
        if (state.value.sync.running) return
        viewModelScope.launch {
            val result = runCatching { repo.syncAll() }
            onDone?.invoke(result)
        }
    }

    fun syncOne(phoneId: String, onDone: ((Result<SyncSummary>) -> Unit)? = null) {
        if (state.value.sync.running) return
        viewModelScope.launch {
            val result = runCatching { repo.syncOne(phoneId) }
            onDone?.invoke(result)
        }
    }

    fun renamePhone(phoneId: String, name: String) {
        viewModelScope.launch { runCatching { repo.renamePhone(phoneId, name) } }
    }

    fun removePhone(phoneId: String) {
        viewModelScope.launch { runCatching { repo.removePhone(phoneId) } }
    }

    fun clearMessages(onDone: (() -> Unit)? = null) {
        viewModelScope.launch {
            runCatching { repo.clearMessages(null) }
            onDone?.invoke()
        }
    }

    fun markAllSeen(onDone: (() -> Unit)? = null) {
        viewModelScope.launch {
            runCatching { repo.markAllSeen() }
            onDone?.invoke()
        }
    }

    /** Re-probe the phone's certificate/health without re-pairing. */
    fun refreshHealth(phoneId: String, onDone: (HealthInfo?) -> Unit) {
        viewModelScope.launch {
            val health = runCatching { repo.refreshHealth(phoneId) }.getOrNull()
            onDone(health)
        }
    }

    fun phone(phoneId: String?): PhoneDevice? = state.value.phones.firstOrNull { it.id == phoneId }

    /** CSV text for the export dialog; the repository renders BOM + CRLF. */
    suspend fun renderCsv(phoneId: String? = null, address: String? = null): String =
        repo.renderCsv(phoneId, address)
}
