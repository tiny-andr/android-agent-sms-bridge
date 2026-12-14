package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.content.res.Configuration
import android.os.LocaleList
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.model.LangMode
import java.util.Locale

/**
 * Wraps the Activity base context with the stored language. `AUTO` leaves the
 * system locale alone (Android then resolves values-zh / values-ja from the
 * device configuration on its own).
 *
 * Each Activity overrides `attachBaseContext` with [wrap] and compares the
 * applied value in `onResume`, so a language switch recreates the screens just
 * like a theme switch does.
 */
object LocaleHelper {

    fun tag(mode: LangMode): String? = when (mode) {
        LangMode.AUTO -> null
        LangMode.ZH -> "zh-CN"
        LangMode.EN -> "en"
        LangMode.JA -> "ja"
    }

    fun current(context: Context): LangMode = runCatching {
        AppContainer.repository(context).settings.value.lang
    }.getOrDefault(LangMode.AUTO)

    fun wrap(base: Context, mode: LangMode): Context {
        val tag = tag(mode) ?: return base
        val locale = Locale.forLanguageTag(tag)
        val config = Configuration(base.resources.configuration)
        config.setLocale(locale)
        config.setLocales(LocaleList(locale))
        return base.createConfigurationContext(config)
    }
}
