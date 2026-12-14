package com.tinyandr.smsbridge.client.model

/**
 * One paired phone — in this app "phone" always means *the phone that runs the
 * SMS Bridge server*, never the device you are holding. Field names follow the
 * Windows client (`windows-rust/src/store.rs`) so behaviour stays comparable.
 */
data class PhoneDevice(
    val id: String,
    val name: String,
    val url: String,
    val clientId: String,
    /** lowercase SHA-256 of the pinned certificate's DER bytes */
    val fingerprint: String,
    val lastSmsId: Long,
    val lastSyncAt: Long,
    val lastError: String,
    val authError: Boolean,
    val createdAt: Long,
    val health: HealthInfo? = null,
)

/** One `/v1/sms` row, exactly as the phone returns it (no local phone id yet). */
data class SmsRow(
    val id: Long,
    val address: String,
    val body: String,
    val date: Long,
    val type: String,
    val slot: Int,
    val subId: Int,
    val carrier: String,
    val simNumber: String,
    val read: Boolean,
)

/** One cached message. [seen] is local-only: the phone can never be written to. */
data class SmsMessage(
    val phoneId: String,
    val id: Long,
    val address: String,
    val body: String,
    val date: Long,
    val type: String,
    val slot: Int,
    val subId: Int,
    val carrier: String,
    val simNumber: String,
    val read: Boolean,
    val seen: Boolean = false,
) {
    val isInbox: Boolean get() = type == "inbox"

    fun forPhone(phoneId: String): SmsMessage = copy(phoneId = phoneId)
}

data class SimInfo(
    val slot: Int,
    val subId: Int,
    val carrier: String,
    val number: String,
)

/** Parsed `GET /v1/health`. */
data class HealthInfo(
    val model: String = "",
    val android: String = "",
    val sdk: Int = 0,
    val appVersion: String = "",
    val battery: Int = -1,
    val charging: Boolean = false,
    val uptimeS: Long = 0,
    val pairedClients: Int = 0,
    val pendingEvents: Int = 0,
    val latestSeq: Long = 0,
    val serverTime: Long = 0,
    /** true = the phone hides verification codes from every third-party reader */
    val verificationCodeBlocked: Boolean = false,
    val sims: List<SimInfo> = emptyList(),
    val fetchedAt: Long = 0,
)

enum class ThemeMode { DARK, LIGHT, PAPER }

enum class LangMode { AUTO, ZH, EN, JA }

/**
 * Reader settings. The Windows client's `autoStart` / `startHidden` /
 * `closeToTray` / `uiScale` have no Android equivalent and are intentionally
 * absent; background sync is WorkManager's job and survives reboots on its own.
 */
data class Settings(
    val theme: ThemeMode = ThemeMode.DARK,
    val lang: LangMode = LangMode.AUTO,
    /** 0 = off; WorkManager's minimum is 15 minutes */
    val syncIntervalMin: Int = 15,
    val syncOnOpen: Boolean = true,
    val notifyNew: Boolean = true,
    /** how many days a full sync re-reads (the phone clamps this itself) */
    val pullDays: Int = 30,
    /** 0 = keep forever */
    val keepDays: Int = 0,
)
