package com.tinyandr.smsbridge.client.sync

data class SyncResult(
    val added: Int,
    val updated: Int,
    val total: Int,
    val fetched: Int,
    val lastSmsId: Long,
    val mode: String,
)

data class SyncProgress(
    val phoneId: String,
    val mode: String,
    val fetched: Int,
    val done: Boolean = false,
    val added: Int = 0,
    val updated: Int = 0,
    val total: Int = 0,
)

/**
 * Pulls SMS from one paired phone into the local cache — the port of
 * `windows-rust/src/sync.rs`.
 *
 * Two modes: `full` re-reads the last `pullDays` days (first sync / manual deep
 * sync) and `incremental` only asks for `_id > lastSmsId` (cheap, the default).
 * The phone clamps days/limit and allows 60 requests/minute, so paging uses
 * limit=200 and stops at 20 pages.
 */
interface SyncEngine {
    fun syncPhone(
        phoneId: String,
        full: Boolean = false,
        onProgress: (SyncProgress) -> Unit = {},
    ): SyncResult
}
