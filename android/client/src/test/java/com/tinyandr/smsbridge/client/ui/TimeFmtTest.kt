package com.tinyandr.smsbridge.client.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId

/** Time rules must match `windows-rust/web/ui/app.js` (fmtListTime/fmtDayLabel/fmtAgo). */
class TimeFmtTest {

    private val zone: ZoneId = ZoneId.of("Asia/Shanghai")

    private fun at(year: Int, month: Int, day: Int, hour: Int = 12, minute: Int = 0): Long =
        LocalDateTime.of(year, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    private val now = at(2026, 3, 5, 18, 30)

    @Test
    fun `clock is zero padded`() {
        assertEquals("09:07", TimeFmt.clock(at(2026, 3, 5, 9, 7), zone))
        assertEquals("23:59", TimeFmt.clock(at(2026, 3, 5, 23, 59), zone))
    }

    @Test
    fun `list stamp today shows hh mm`() {
        val stamp = TimeFmt.listStamp(at(2026, 3, 5, 9, 7), now, zone)
        assertEquals(ListStamp.Clock("09", "07"), stamp)
    }

    @Test
    fun `list stamp yesterday is a word`() {
        assertEquals(ListStamp.Yesterday, TimeFmt.listStamp(at(2026, 3, 4, 23, 59), now, zone))
    }

    @Test
    fun `list stamp older day in same year shows month day`() {
        assertEquals(ListStamp.MonthDay(1, 15), TimeFmt.listStamp(at(2026, 1, 15, 8, 0), now, zone))
    }

    @Test
    fun `list stamp previous year shows full date`() {
        assertEquals(
            ListStamp.YearMonthDay(2024, 12, 31),
            TimeFmt.listStamp(at(2024, 12, 31, 8, 0), now, zone),
        )
    }

    @Test
    fun `day stamp uses today yesterday then dates`() {
        assertEquals(DayStamp.Today, TimeFmt.dayStamp(at(2026, 3, 5, 1, 0), now, zone))
        assertEquals(DayStamp.Yesterday, TimeFmt.dayStamp(at(2026, 3, 4, 1, 0), now, zone))
        assertEquals(DayStamp.MonthDay(2, 28), TimeFmt.dayStamp(at(2026, 2, 28, 1, 0), now, zone))
        assertEquals(DayStamp.YearMonthDay(2025, 2, 28), TimeFmt.dayStamp(at(2025, 2, 28, 1, 0), now, zone))
    }

    @Test
    fun `ago buckets`() {
        assertEquals(Ago(AgoUnit.JUST_NOW), TimeFmt.ago(now - 30_000L, now))
        assertEquals(Ago(AgoUnit.MINUTES, 5), TimeFmt.ago(now - 5 * 60_000L, now))
        assertEquals(Ago(AgoUnit.HOURS, 3), TimeFmt.ago(now - 3 * 3_600_000L, now))
        assertEquals(Ago(AgoUnit.DAYS, 2), TimeFmt.ago(now - 2 * 86_400_000L, now))
    }

    @Test
    fun `ago without timestamp is null`() {
        assertNull(TimeFmt.ago(0L, now))
        assertNull(TimeFmt.ago(-1L, now))
    }

    @Test
    fun `timestamp in the future does not go negative`() {
        assertEquals(Ago(AgoUnit.JUST_NOW), TimeFmt.ago(now + 10_000L, now))
    }
}
