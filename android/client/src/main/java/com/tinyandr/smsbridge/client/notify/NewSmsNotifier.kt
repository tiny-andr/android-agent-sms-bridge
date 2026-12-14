package com.tinyandr.smsbridge.client.notify

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.tinyandr.smsbridge.client.model.SmsMessage

/**
 * "N new SMS" notification (`new_sms` channel) with up to three senders and a
 * body preview; tapping opens the reader's main screen.
 *
 * Only fires when the user kept `notifyNew` on and the POST_NOTIFICATIONS
 * permission is actually granted. The same notification id is reused, so
 * repeated syncs replace the banner instead of stacking, and an unchanged
 * summary within a minute is dropped entirely ("不重复刷屏").
 */
class NewSmsNotifier(private val context: Context) {

    private val manager = NotificationManagerCompat.from(context)

    @Volatile
    private var lastSignature: String = ""

    @Volatile
    private var lastNotifiedAt: Long = 0

    /**
     * Posts the summary for [added] messages that just arrived. [lang] is one of
     * `zh` / `en` / `ja`; [phoneName] is prefixed when more than one phone is
     * paired (the caller passes "" otherwise).
     */
    @Synchronized
    // canPost() already gates on POST_NOTIFICATIONS and the app-level switch;
    // lint cannot follow that helper, so the notify call is exempted here.
    @SuppressLint("MissingPermission")
    fun notifyNew(added: Int, messages: List<SmsMessage>, lang: String, phoneName: String = "") {
        if (added <= 0) return
        if (!canPost()) return

        val signature = "$phoneName|$added|" + messages.take(5).joinToString(",") { it.id.toString() }
        val now = System.currentTimeMillis()
        if (signature == lastSignature && now - lastNotifiedAt < DEDUPE_WINDOW_MS) return
        lastSignature = signature
        lastNotifiedAt = now

        ensureChannel(lang)
        val texts = Texts.forLang(lang)
        val title = texts.title(added)
        val lines = messages.take(3).map { "${senderOf(it)}${texts.separator}${previewOf(it.body)}" }
        val body = when {
            lines.isEmpty() -> texts.genericBody
            phoneName.isBlank() -> lines.joinToString("\n")
            else -> (listOf(phoneName) + lines).joinToString("\n")
        }

        val builder = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(title)
            .setContentText(lines.firstOrNull() ?: texts.genericBody)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setAutoCancel(true)
            .setOnlyAlertOnce(false)
            .setContentIntent(openMainIntent())
        try {
            manager.notify(NOTIFICATION_ID, builder.build())
        } catch (_: SecurityException) {
            // Permission revoked between canPost() and notify(): drop it quietly.
        }
    }

    fun ensureChannel(lang: String = "en") {
        val system = context.getSystemService(NotificationManager::class.java) ?: return
        if (system.getNotificationChannel(CHANNEL_ID) != null) return
        val texts = Texts.forLang(lang)
        system.createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                texts.channelName,
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply { description = texts.channelDescription },
        )
    }

    private fun canPost(): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return false
        }
        return NotificationManagerCompat.from(context).areNotificationsEnabled()
    }

    /**
     * Resolved by class name instead of `MainActivity::class.java` so this layer
     * does not compile against the UI package; a missing activity just makes the
     * tap a no-op instead of crashing the sync worker.
     */
    private fun openMainIntent(): PendingIntent {
        val intent = Intent(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER)
            .setClassName(context, MAIN_ACTIVITY)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        return PendingIntent.getActivity(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun senderOf(message: SmsMessage): String =
        message.address.ifBlank { message.simNumber.ifBlank { "?" } }

    private fun previewOf(body: String): String {
        val flat = body.replace('\n', ' ').replace('\r', ' ').trim()
        return if (flat.length <= PREVIEW_CHARS) flat else flat.take(PREVIEW_CHARS) + "…"
    }

    private class Texts(
        val channelName: String,
        val channelDescription: String,
        val genericBody: String,
        val separator: String,
        private val titleFormat: (Int) -> String,
    ) {
        fun title(added: Int): String = titleFormat(added)

        companion object {
            fun forLang(lang: String): Texts = when {
                lang.startsWith("zh") -> Texts(
                    channelName = "新短信",
                    channelDescription = "同步到新短信时的提醒",
                    genericBody = "有新的短信",
                    separator = "：",
                    titleFormat = { "收到 $it 条新短信" },
                )
                lang.startsWith("ja") -> Texts(
                    channelName = "新着SMS",
                    channelDescription = "新しいSMSを同期したときの通知",
                    genericBody = "新しいSMSがあります",
                    separator = "：",
                    titleFormat = { "$it 件の新着SMS" },
                )
                else -> Texts(
                    channelName = "New SMS",
                    channelDescription = "Alerts when new messages are synced",
                    genericBody = "New messages",
                    separator = ": ",
                    titleFormat = { if (it == 1) "1 new SMS" else "$it new SMS" },
                )
            }
        }
    }

    companion object {
        const val CHANNEL_ID = "new_sms"
        const val NOTIFICATION_ID = 0x534D
        private const val MAIN_ACTIVITY = "com.tinyandr.smsbridge.client.ui.MainActivity"
        private const val PREVIEW_CHARS = 48
        private const val DEDUPE_WINDOW_MS = 60_000L
    }
}
