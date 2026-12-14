package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsMessage
import java.time.Instant
import java.time.ZoneId

/**
 * CSV rendering, ported from `windows-rust/src/export.rs` so a file exported on
 * the phone looks like one exported by the Windows client:
 *
 *  · UTF-8 BOM, lines joined with CRLF, **no trailing newline**;
 *  · the header line is *not* quoted and is translated (zh / en / ja);
 *  · every body field is double-quoted, inner `"` doubled, newlines kept raw;
 *  · a cell a spreadsheet would evaluate (`=`, `+`, `-`, `@`, optionally behind
 *    whitespace / control characters) gets a leading apostrophe;
 *  · direction is `收`/`发` (zh), `In`/`Out` (en), `受`/`送` (ja);
 *  · timestamps follow Node's `toLocaleString`: `yyyy/M/d HH:mm:ss` (zh),
 *    `M/d/yyyy, h:mm:ss AM/PM` (en), `yyyy/M/d H:mm:ss` (ja).
 *
 * Pure Kotlin (java.time, minSdk 26) so all of it is unit-testable.
 */
object CsvExport {
    const val BOM = "\uFEFF"

    private val ZH_HEADER = listOf("时间", "号码", "方向", "卡槽", "运营商", "内容")
    private val EN_HEADER = listOf("Date", "Number", "Direction", "Slot", "Carrier", "Message")
    private val JA_HEADER = listOf("日時", "番号", "方向", "スロット", "通信事業者", "本文")

    private const val CRLF = "\r\n"

    fun header(lang: String): String = headerFields(lang).joinToString(",")

    fun headerFields(lang: String): List<String> = when (normalizeLang(lang)) {
        "zh" -> ZH_HEADER
        "ja" -> JA_HEADER
        else -> EN_HEADER
    }

    /** `zh` / `en` / `ja`; anything unknown is rendered as English. */
    fun normalizeLang(lang: String?): String {
        val value = lang?.lowercase() ?: return "en"
        return when {
            value.startsWith("zh") -> "zh"
            value.startsWith("ja") -> "ja"
            else -> "en"
        }
    }

    fun direction(type: String, lang: String): String {
        val incoming = type == "inbox"
        return when (normalizeLang(lang)) {
            "zh" -> if (incoming) "收" else "发"
            "ja" -> if (incoming) "受" else "送"
            else -> if (incoming) "In" else "Out"
        }
    }

    /** Renders the whole file. [messages] is exported in the order given. */
    fun render(
        messages: List<SmsMessage>,
        lang: String,
        zone: ZoneId = ZoneId.systemDefault(),
    ): String {
        val lines = ArrayList<String>(messages.size + 1)
        lines += header(lang)
        for (message in messages) {
            val fields = listOf(
                formatTimestamp(message.date, lang, zone),
                message.address,
                direction(message.type, lang),
                message.slot.toString(),
                message.carrier,
                message.body,
            )
            lines += fields.joinToString(",") { quote(guardFormula(it)) }
        }
        return BOM + lines.joinToString(CRLF)
    }

    /** Node's `Date#toLocaleString` for the three locales the Windows client used. */
    fun formatTimestamp(ms: Long, lang: String, zone: ZoneId): String {
        val dt = try {
            Instant.ofEpochMilli(ms).atZone(zone)
        } catch (_: Exception) {
            return "Invalid Date"
        }
        val year = dt.year
        val month = dt.monthValue
        val day = dt.dayOfMonth
        val hour = dt.hour
        val minute = dt.minute
        val second = dt.second
        return when (normalizeLang(lang)) {
            "zh" -> "$year/$month/$day ${pad2(hour)}:${pad2(minute)}:${pad2(second)}"
            "ja" -> "$year/$month/$day $hour:${pad2(minute)}:${pad2(second)}"
            else -> {
                val hour12 = when {
                    hour == 0 -> 12
                    hour > 12 -> hour - 12
                    else -> hour
                }
                val meridiem = if (hour < 12) "AM" else "PM"
                "$month/$day/$year, $hour12:${pad2(minute)}:${pad2(second)} $meridiem"
            }
        }
    }

    /** `esc(v)`: wrap in quotes and double every inner quote. */
    fun quote(value: String): String = "\"" + value.replace("\"", "\"\"") + "\""

    fun looksLikeFormula(value: String): Boolean {
        if (value.isEmpty()) return false
        if (value[0] == '\t' || value[0] == '\r' || value[0] == '\n') return true
        val rest = value.trimStart { it.isWhitespace() || it.isISOControl() }
        return rest.isNotEmpty() && rest[0] in "=+-@"
    }

    fun guardFormula(value: String): String = if (looksLikeFormula(value)) "'$value" else value

    private fun pad2(value: Int): String = value.toString().padStart(2, '0')
}
