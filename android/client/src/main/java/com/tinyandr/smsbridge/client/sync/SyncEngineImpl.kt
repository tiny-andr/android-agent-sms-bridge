package com.tinyandr.smsbridge.client.sync

import com.tinyandr.smsbridge.client.data.ClientStore
import com.tinyandr.smsbridge.client.data.SmsNormalizer
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.SmsRow
import com.tinyandr.smsbridge.client.net.BridgeApi
import com.tinyandr.smsbridge.client.net.BridgeCreds
import com.tinyandr.smsbridge.client.net.BridgeException
import com.tinyandr.smsbridge.client.net.SmsQuery

/**
 * Port of `windows-rust/src/sync.rs`.
 *
 * First sync (or a manual deep sync) asks for `days=pullDays`; every later run
 * asks only for `_id > lastSmsId`. Paging is `box=all`, `limit=200`, at most 20
 * pages, and stops on the first short page. On failure the last cursor and
 * timestamp stay untouched (only `lastError` / `authError` are written), so a
 * transient network error can never skip messages.
 */
class SyncEngineImpl(
    private val store: ClientStore,
    private val api: BridgeApi,
    private val clock: () -> Long = System::currentTimeMillis,
) : SyncEngine {

    override fun syncPhone(
        phoneId: String,
        full: Boolean,
        onProgress: (SyncProgress) -> Unit,
    ): SyncResult {
        val phone = store.getPhone(phoneId)
            ?: throw BridgeException("手机不存在，请刷新设备列表", code = "not_found")
        val token = store.tokenOf(phoneId)
        if (token.isEmpty()) {
            throw BridgeException("这台手机还没有配对凭据，请重新配对", code = "unauthorized", status = 401)
        }

        val sinceId = phone.lastSmsId
        val mode = if (full || sinceId == 0L) "full" else "incremental"
        val days = if (mode == "full") {
            val configured = store.settings().pullDays
            if (configured <= 0) DEFAULT_PULL_DAYS else configured
        } else {
            null
        }
        val creds = BridgeCreds(phone.clientId, token)

        onProgress(SyncProgress(phoneId = phoneId, mode = mode, fetched = 0))

        val fetchedRows = ArrayList<SmsRow>(PAGE_SIZE)
        try {
            for (page in 0 until MAX_PAGES) {
                val query = SmsQuery(
                    box = "all",
                    limit = PAGE_SIZE,
                    days = days,
                    offset = page * PAGE_SIZE,
                    sinceId = if (mode == "incremental") sinceId else null,
                )
                val pageRows = api.sms(phone.url, phone.fingerprint, creds, query)
                fetchedRows += pageRows
                onProgress(
                    SyncProgress(
                        phoneId = phoneId,
                        mode = mode,
                        fetched = fetchedRows.size,
                    ),
                )
                if (pageRows.size < PAGE_SIZE) break
            }
        } catch (err: BridgeException) {
            store.setSyncResult(
                id = phoneId,
                lastSmsId = phone.lastSmsId,
                lastSyncAt = phone.lastSyncAt,
                lastError = err.message ?: "同步失败",
                authError = err.isUnauthorized,
            )
            throw err
        } catch (err: Exception) {
            store.setSyncResult(
                id = phoneId,
                lastSmsId = phone.lastSmsId,
                lastSyncAt = phone.lastSyncAt,
                lastError = err.message ?: "同步失败",
                authError = false,
            )
            throw BridgeException("同步失败：${err.message ?: err.javaClass.simpleName}", cause = err)
        }

        val normalized: List<SmsMessage> = SmsNormalizer.normalize(phoneId, fetchedRows)
        val result = store.upsertMessages(phoneId, normalized)
        val maxId = (normalized.maxOfOrNull { it.id } ?: sinceId).coerceAtLeast(sinceId)
        store.setSyncResult(
            id = phoneId,
            lastSmsId = maxId,
            lastSyncAt = clock(),
            lastError = "",
            authError = false,
        )
        onProgress(
            SyncProgress(
                phoneId = phoneId,
                mode = mode,
                fetched = normalized.size,
                done = true,
                added = result.added,
                updated = result.updated,
                total = result.total,
            ),
        )
        return SyncResult(
            added = result.added,
            updated = result.updated,
            total = result.total,
            fetched = normalized.size,
            lastSmsId = maxId,
            mode = mode,
        )
    }

    companion object {
        const val PAGE_SIZE = 200
        const val MAX_PAGES = 20
        const val DEFAULT_PULL_DAYS = 30
    }
}
