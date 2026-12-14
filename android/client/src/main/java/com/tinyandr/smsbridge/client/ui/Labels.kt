package com.tinyandr.smsbridge.client.ui

import android.content.Context
import com.tinyandr.smsbridge.client.R

/**
 * Turns the pure values of [TimeFmt]/[PhoneFmt] into localised text. Every
 * label goes through a string resource — nothing here is hard-coded copy.
 */

fun Context.listStampText(at: Long, now: Long): String = when (val s = TimeFmt.listStamp(at, now)) {
    is ListStamp.Clock -> "${s.hh}:${s.mm}"
    ListStamp.Yesterday -> getString(R.string.day_yesterday)
    is ListStamp.MonthDay -> getString(R.string.day_md, s.month, s.day)
    is ListStamp.YearMonthDay -> getString(R.string.day_ymd, s.year, s.month, s.day)
}

fun Context.dayStampText(at: Long, now: Long): String = when (val s = TimeFmt.dayStamp(at, now)) {
    DayStamp.Today -> getString(R.string.day_today)
    DayStamp.Yesterday -> getString(R.string.day_yesterday)
    is DayStamp.MonthDay -> getString(R.string.day_md, s.month, s.day)
    is DayStamp.YearMonthDay -> getString(R.string.day_ymd, s.year, s.month, s.day)
}

/** "just now" / "5 min ago" / "never synced" when there is no timestamp. */
fun Context.agoText(at: Long, now: Long): String = when (val a = TimeFmt.ago(at, now)) {
    null -> getString(R.string.never_synced)
    else -> when (a.unit) {
        AgoUnit.JUST_NOW -> getString(R.string.ago_just_now)
        AgoUnit.MINUTES -> getString(R.string.ago_minutes, a.n)
        AgoUnit.HOURS -> getString(R.string.ago_hours, a.n)
        AgoUnit.DAYS -> getString(R.string.ago_days, a.n)
    }
}

/** Scheduled interval label: off / every N minutes. */
fun Context.syncIntervalText(minutes: Int): String =
    if (minutes <= 0) getString(R.string.sync_interval_off)
    else getString(R.string.sync_interval_every, minutes)

/**
 * "SIM 1 · 2132" / "SIM 1" / "ending 2132" — the same fallbacks as the Windows
 * client, because rows cached by older versions have no simNumber.
 */
fun Context.simLabelText(slot: Int, number: String): String {
    val hasSlot = slot >= 0
    val tail = PhoneFmt.simTail(number)
    return when {
        hasSlot && tail.isNotEmpty() -> getString(R.string.sim_slot_tail, slot + 1, tail)
        hasSlot -> getString(R.string.sim_slot, slot + 1)
        tail.isNotEmpty() -> getString(R.string.sim_tail, tail)
        else -> ""
    }
}

/** Address for display, with the localised placeholder for empty senders. */
fun Context.addressText(address: String): String {
    val short = PhoneFmt.shortAddress(address)
    return short.ifEmpty { getString(R.string.unknown_number) }
}

fun Context.joinMeta(a: String, b: String): String = getString(R.string.meta_join, a, b)
