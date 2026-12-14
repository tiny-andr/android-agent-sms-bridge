package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsMessage
import java.time.LocalDateTime
import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CsvExportTest {

    private val zone: ZoneId = ZoneId.of("Asia/Shanghai")

    private fun ms(year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int): Long =
        LocalDateTime.of(year, month, day, hour, minute, second)
            .atZone(zone)
            .toInstant()
            .toEpochMilli()

    private fun message(
        id: Long = 1,
        address: String = "10086",
        body: String = "验证码 123456",
        date: Long = ms(2026, 11, 4, 10, 46, 40),
        type: String = "inbox",
        slot: Int = 0,
        carrier: String = "中国电信",
    ) = SmsMessage(
        phoneId = "p",
        id = id,
        address = address,
        body = body,
        date = date,
        type = type,
        slot = slot,
        subId = 1,
        carrier = carrier,
        simNumber = "",
        read = true,
    )

    private fun body(csv: String): String {
        assertTrue("CSV must start with a BOM", csv.startsWith(CsvExport.BOM))
        return csv.removePrefix(CsvExport.BOM)
    }

    private fun lines(csv: String): List<String> = body(csv).split("\r\n")

    // ---------------------------------------------------------------- headers

    @Test
    fun headerIsTranslatedAndUnquoted() {
        assertEquals("时间,号码,方向,卡槽,运营商,内容", CsvExport.header("zh"))
        assertEquals("Date,Number,Direction,Slot,Carrier,Message", CsvExport.header("en"))
        assertEquals("日時,番号,方向,スロット,通信事業者,本文", CsvExport.header("ja"))
        assertEquals("Date,Number,Direction,Slot,Carrier,Message", CsvExport.header("de"))
        assertFalse(lines(CsvExport.render(emptyList(), "zh"))[0].contains('"'))
    }

    @Test
    fun emptyExportIsJustTheHeader() {
        assertEquals(
            CsvExport.BOM + "Date,Number,Direction,Slot,Carrier,Message",
            CsvExport.render(emptyList(), "en"),
        )
    }

    // ------------------------------------------------------------- timestamps

    @Test
    fun timestampsMatchNodeLocaleStrings() {
        val midnight = ms(2024, 1, 2, 0, 5, 0)
        assertEquals("2024/1/2 00:05:00", CsvExport.formatTimestamp(midnight, "zh", zone))
        assertEquals("2024/1/2 0:05:00", CsvExport.formatTimestamp(midnight, "ja", zone))
        assertEquals("1/2/2024, 12:05:00 AM", CsvExport.formatTimestamp(midnight, "en", zone))

        val morning = ms(2026, 11, 4, 10, 46, 40)
        assertEquals("2026/11/4 10:46:40", CsvExport.formatTimestamp(morning, "zh", zone))
        assertEquals("2026/11/4 10:46:40", CsvExport.formatTimestamp(morning, "ja", zone))
        assertEquals("11/4/2026, 10:46:40 AM", CsvExport.formatTimestamp(morning, "en", zone))

        val noon = ms(2026, 11, 4, 12, 0, 0)
        assertEquals("11/4/2026, 12:00:00 PM", CsvExport.formatTimestamp(noon, "en", zone))

        val afternoon = ms(2026, 11, 4, 13, 3, 4)
        assertEquals("11/4/2026, 1:03:04 PM", CsvExport.formatTimestamp(afternoon, "en", zone))
        assertEquals("2026/11/4 13:03:04", CsvExport.formatTimestamp(afternoon, "zh", zone))
        assertEquals("2026/11/4 13:03:04", CsvExport.formatTimestamp(afternoon, "ja", zone))
    }

    // ------------------------------------------------------------ row content

    @Test
    fun rowOrderMatchesTheWindowsClient() {
        val csv = CsvExport.render(listOf(message()), "zh", zone)
        assertEquals(
            "\"2026/11/4 10:46:40\",\"10086\",\"收\",\"0\",\"中国电信\",\"验证码 123456\"",
            lines(csv)[1],
        )
    }

    @Test
    fun directionIsTranslatedPerLanguage() {
        assertEquals("收", CsvExport.direction("inbox", "zh"))
        assertEquals("发", CsvExport.direction("sent", "zh"))
        assertEquals("In", CsvExport.direction("inbox", "en"))
        assertEquals("Out", CsvExport.direction("sent", "en"))
        assertEquals("受", CsvExport.direction("inbox", "ja"))
        assertEquals("送", CsvExport.direction("sent", "ja"))
        assertEquals("Out", CsvExport.direction("unknown", "en"))
        assertEquals("发", CsvExport.direction("", "zh"))
    }

    @Test
    fun everyFieldIsQuotedAndInnerQuotesAreDoubled() {
        val csv = CsvExport.render(
            listOf(message(body = "a\"b", carrier = "carrier \"X\"")),
            "en",
            zone,
        )
        val row = lines(csv)[1]
        assertTrue(row, row.contains("\"a\"\"b\""))
        assertTrue(row, row.contains("\"carrier \"\"X\"\"\""))
        assertTrue("newlines stay raw inside quotes", row.endsWith("\"a\"\"b\""))
    }

    @Test
    fun newlinesInsideTheBodySurvive() {
        val csv = CsvExport.render(listOf(message(body = "line1\nline2")), "en", zone)
        assertTrue(lines(csv)[1].endsWith("\"line1\nline2\""))
    }

    @Test
    fun emptyFieldsBecomeEmptyQuotedStrings() {
        val csv = CsvExport.render(
            listOf(message(address = "", carrier = "", body = "", slot = -1)),
            "en",
            zone,
        )
        // slot -1 is a formula-looking cell too, so the guard prefixes an "'"
        // exactly like the Windows client's export does.
        assertTrue(lines(csv)[1].endsWith(",\"\",\"In\",\"'-1\",\"\",\"\""))
    }

    // ------------------------------------------------------- formula guard

    @Test
    fun formulaLookingCellsGetAnApostrophe() {
        for (payload in listOf("=1+1", "+cmd|' /C calc'!A0", "-2+3", "@SUM(1+1)")) {
            val csv = CsvExport.render(listOf(message(body = payload)), "en", zone)
            assertTrue(
                "$payload must be guarded: ${lines(csv)[1]}",
                lines(csv)[1].contains("\"'$payload\""),
            )
        }
    }

    @Test
    fun guardAppliesAfterLeadingWhitespaceAndControlCharacters() {
        for (payload in listOf("  =1+1", "\u000b=1+1", "\t=1+1", "\tfoo", "\r=1+1")) {
            val csv = CsvExport.render(listOf(message(body = payload)), "en", zone)
            val cell = lines(csv)[1].substringAfterLast("\",\"").removeSuffix("\"")
            assertTrue("$payload must be guarded", cell.startsWith("'"))
        }
    }

    @Test
    fun internationalNumbersAreGuardedButPlainTextIsNot() {
        val guarded = lines(
            CsvExport.render(listOf(message(address = "+8613800138000")), "en", zone),
        )[1]
        assertTrue(guarded, guarded.contains("\"'+8613800138000\""))

        val plain = lines(
            CsvExport.render(listOf(message(address = "10086", body = "hello")), "en", zone),
        )[1]
        assertTrue(plain, plain.contains("\"10086\""))
        assertFalse(plain, plain.contains("'"))
    }

    @Test
    fun formulaCheckItself() {
        for (value in listOf("=1", "+1", "-1", "@x", " =1", "\t=1", "\r=1", "\u0001=1")) {
            assertTrue("$value must look like a formula", CsvExport.looksLikeFormula(value))
        }
        for (value in listOf("", "1", "abc", "10086", "验证码 123456", "(=1)", "a=b", "less + more")) {
            assertFalse("$value must not look like a formula", CsvExport.looksLikeFormula(value))
        }
    }

    // ------------------------------------------------------------- envelope

    @Test
    fun fileHasBomCrlfAndNoTrailingNewline() {
        val csv = CsvExport.render(
            listOf(message(id = 1), message(id = 2, date = ms(2026, 11, 5, 1, 2, 3))),
            "en",
            zone,
        )
        assertTrue(csv.startsWith(CsvExport.BOM))
        assertEquals(2, body(csv).split("\r\n").size - 1)
        assertFalse(csv.endsWith("\r\n"))
        assertFalse(csv.endsWith("\n"))
        val withoutSeparators = body(csv).replace("\r\n", "")
        assertFalse(withoutSeparators.contains('\r'))
        assertFalse(withoutSeparators.contains('\n'))
    }
}
