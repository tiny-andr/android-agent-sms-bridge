package com.tinyandr.smsbridge.client.ui

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/**
 * Time / phone formatting logic with **no Android dependencies**, so it can be
 * unit tested on the JVM. The Activity side turns these values into localised
 * text (see `Labels.kt`); the rules mirror `windows-rust/web/ui/app.js`:
 *
 *   list:  today → HH:mm · yesterday → "Yesterday" · this year → M/d · else Y/M/d
 *   day:   today / yesterday / M月d日 / yyyy年M月d日
 */
sealed interface ListStamp {
    /** today → `HH:mm` */
    data class Clock(val hh: String, val mm: String) : ListStamp
    data object Yesterday : ListStamp
    data class MonthDay(val month: Int, val day: Int) : ListStamp
    data class YearMonthDay(val year: Int, val month: Int, val day: Int) : ListStamp
}

/** Day separator inside a thread. */
sealed interface DayStamp {
    data object Today : DayStamp
    data object Yesterday : DayStamp
    data class MonthDay(val month: Int, val day: Int) : DayStamp
    data class YearMonthDay(val year: Int, val month: Int, val day: Int) : DayStamp
}

enum class AgoUnit { JUST_NOW, MINUTES, HOURS, DAYS }

/** "just now" / "5 min ago" / "3 h ago" / "2 d ago". */
data class Ago(val unit: AgoUnit, val n: Int = 0)

object TimeFmt {

    fun localDate(at: Long, zone: ZoneId = ZoneId.systemDefault()): LocalDate =
        Instant.ofEpochMilli(at).atZone(zone).toLocalDate()

    fun clock(at: Long, zone: ZoneId = ZoneId.systemDefault()): String {
        val t = Instant.ofEpochMilli(at).atZone(zone)
        return pad(t.hour) + ":" + pad(t.minute)
    }

    fun listStamp(
        at: Long,
        now: Long,
        zone: ZoneId = ZoneId.systemDefault(),
    ): ListStamp {
        val date = localDate(at, zone)
        val today = localDate(now, zone)
        if (date == today) return ListStamp.Clock(pad(Instant.ofEpochMilli(at).atZone(zone).hour), pad(Instant.ofEpochMilli(at).atZone(zone).minute))
        if (date == today.minusDays(1)) return ListStamp.Yesterday
        return if (date.year == today.year) {
            ListStamp.MonthDay(date.monthValue, date.dayOfMonth)
        } else {
            ListStamp.YearMonthDay(date.year, date.monthValue, date.dayOfMonth)
        }
    }

    fun dayStamp(
        at: Long,
        now: Long,
        zone: ZoneId = ZoneId.systemDefault(),
    ): DayStamp {
        val date = localDate(at, zone)
        val today = localDate(now, zone)
        if (date == today) return DayStamp.Today
        if (date == today.minusDays(1)) return DayStamp.Yesterday
        return if (date.year == today.year) {
            DayStamp.MonthDay(date.monthValue, date.dayOfMonth)
        } else {
            DayStamp.YearMonthDay(date.year, date.monthValue, date.dayOfMonth)
        }
    }

    /** null when there is no timestamp at all (`never synced`). */
    fun ago(at: Long, now: Long): Ago? {
        if (at <= 0L) return null
        val diff = (now - at).coerceAtLeast(0L)
        return when {
            diff < 60_000L -> Ago(AgoUnit.JUST_NOW)
            diff < 3_600_000L -> Ago(AgoUnit.MINUTES, Math.round(diff / 60_000.0).toInt())
            diff < 86_400_000L -> Ago(AgoUnit.HOURS, Math.round(diff / 3_600_000.0).toInt())
            else -> Ago(AgoUnit.DAYS, Math.round(diff / 86_400_000.0).toInt())
        }
    }

    private fun pad(v: Int): String = if (v < 10) "0$v" else v.toString()
}

object PhoneFmt {

    fun digits(value: String?): String = (value ?: "").filter { it.isDigit() }

    /** Digits of a SIM number with the `+86` country code removed. */
    fun simDigits(value: String?): String {
        val d = digits(value)
        return if (d.length == 13 && d.startsWith("86") && d[2] == '1') d.substring(2) else d
    }

    fun simTail(value: String?): String = simDigits(value).takeLast(4)

    /** 19973712132 → "199 7371 2132"; anything else is returned as raw digits. */
    fun fmtPhone(value: String?): String {
        val d = simDigits(value)
        return if (d.length == 11) {
            d.substring(0, 3) + " " + d.substring(3, 7) + " " + d.substring(7)
        } else {
            d
        }
    }

    /** Two characters for the avatar tile: last two digits, or the first two. */
    fun initials(address: String?): String {
        val a = (address ?: "").trim()
        if (a.isEmpty()) return "?"
        val d = digits(a)
        if (d.length >= 5) return d.takeLast(2)
        if (a[0] == '+' || a[0].isDigit()) return a.take(2)
        return a.take(2).uppercase()
    }

    /** Mainland numbers lose the `+86` so the list stays compact. */
    fun shortAddress(address: String?): String {
        val a = (address ?: "").trim()
        val d = digits(a)
        if (d.length == 13 && d.startsWith("86")) return d.substring(2)
        return a
    }

    fun isMainlandMobile(address: String?): Boolean {
        val d = simDigits(address)
        return d.length == 11 && d[0] == '1' && d[1] in '3'..'9'
    }
}
