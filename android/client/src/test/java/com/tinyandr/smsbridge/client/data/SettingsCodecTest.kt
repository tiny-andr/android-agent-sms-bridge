package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Test

class SettingsCodecTest {

    @Test
    fun emptyStoreYieldsDocumentedDefaults() {
        assertEquals(Settings(), SettingsCodec.decode(emptyMap()))
    }

    @Test
    fun partialMapOverridesOnlyWhatExists() {
        val settings = SettingsCodec.decode(
            mapOf(
                "theme" to "light",
                "lang" to "ja",
                "syncIntervalMin" to 0,
                "syncOnOpen" to false,
                "notifyNew" to false,
                "pullDays" to 7,
                "keepDays" to 90,
            ),
        )
        assertEquals(ThemeMode.LIGHT, settings.theme)
        assertEquals(LangMode.JA, settings.lang)
        assertEquals(0, settings.syncIntervalMin)
        assertEquals(false, settings.syncOnOpen)
        assertEquals(false, settings.notifyNew)
        assertEquals(7, settings.pullDays)
        assertEquals(90, settings.keepDays)
    }

    @Test
    fun unknownThemeAndLanguageFallBackToDefaults() {
        val settings = SettingsCodec.decode(mapOf("theme" to "neon", "lang" to "fr"))
        assertEquals(ThemeMode.DARK, settings.theme)
        assertEquals(LangMode.AUTO, settings.lang)
    }

    @Test
    fun numbersAreClampedToWhatTheUiCanOffer() {
        assertEquals(0, SettingsCodec.decode(mapOf("syncIntervalMin" to -5)).syncIntervalMin)
        assertEquals(15, SettingsCodec.decode(mapOf("syncIntervalMin" to "abc")).syncIntervalMin)
        assertEquals(30, SettingsCodec.decode(mapOf("pullDays" to 0)).pullDays)
        assertEquals(30, SettingsCodec.decode(mapOf("pullDays" to -1)).pullDays)
        assertEquals(3650, SettingsCodec.decode(mapOf("pullDays" to 99_999)).pullDays)
        assertEquals(0, SettingsCodec.decode(mapOf("keepDays" to -1)).keepDays)
        assertEquals(3650, SettingsCodec.decode(mapOf("keepDays" to 99_999)).keepDays)
    }

    @Test
    fun looseBooleanStringsAreUnderstood() {
        assertEquals(true, SettingsCodec.decode(mapOf("notifyNew" to "true")).notifyNew)
        assertEquals(false, SettingsCodec.decode(mapOf("notifyNew" to "0")).notifyNew)
        assertEquals(false, SettingsCodec.decode(mapOf("notifyNew" to 0)).notifyNew)
    }

    @Test
    fun encodeDecodeRoundTrips() {
        val original = Settings(
            theme = ThemeMode.PAPER,
            lang = LangMode.EN,
            syncIntervalMin = 30,
            syncOnOpen = false,
            notifyNew = true,
            pullDays = 3,
            keepDays = 30,
        )
        assertEquals(original, SettingsCodec.decode(SettingsCodec.encode(original)))
        assertEquals("paper", SettingsCodec.encode(original)["theme"])
        assertEquals("en", SettingsCodec.encode(original)["lang"])
    }

    @Test
    fun languageResolutionFollowsAutoAndExplicitModes() {
        assertEquals("zh", SettingsCodec.resolveLang(LangMode.AUTO, "zh-CN"))
        assertEquals("ja", SettingsCodec.resolveLang(LangMode.AUTO, "ja-JP"))
        assertEquals("en", SettingsCodec.resolveLang(LangMode.AUTO, "en-US"))
        assertEquals("en", SettingsCodec.resolveLang(LangMode.AUTO, "de-DE"))
        assertEquals("zh", SettingsCodec.resolveLang(LangMode.ZH, "en-US"))
        assertEquals("en", SettingsCodec.resolveLang(LangMode.EN, "zh-CN"))
        assertEquals("ja", SettingsCodec.resolveLang(LangMode.JA, "de-DE"))
    }
}
