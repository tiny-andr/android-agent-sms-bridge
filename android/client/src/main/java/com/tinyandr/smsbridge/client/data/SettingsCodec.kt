package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.ThemeMode

/**
 * Defaults and merging for [Settings], independent of `SharedPreferences` so the
 * rules can be tested on the JVM.
 *
 * Storage is a loose key/value map: a missing key means "use the default", and an
 * unreadable value falls back the same way instead of crashing the app. Values
 * are clamped to what the UI can actually offer.
 */
object SettingsCodec {
    private const val MAX_INTERVAL_MIN = 24 * 60
    private const val MAX_DAYS = 3650

    fun defaults(): Settings = Settings()

    /** [raw] is `SharedPreferences#getAll()`; values may be String/Int/Boolean. */
    fun decode(raw: Map<String, Any?>): Settings {
        val base = defaults()
        return Settings(
            theme = themeOf(asString(raw["theme"])) ?: base.theme,
            lang = langOf(asString(raw["lang"])) ?: base.lang,
            syncIntervalMin = asInt(raw["syncIntervalMin"])
                ?.coerceIn(0, MAX_INTERVAL_MIN) ?: base.syncIntervalMin,
            syncOnOpen = asBool(raw["syncOnOpen"]) ?: base.syncOnOpen,
            notifyNew = asBool(raw["notifyNew"]) ?: base.notifyNew,
            pullDays = asInt(raw["pullDays"])
                ?.let { if (it <= 0) 30 else it.coerceAtMost(MAX_DAYS) } ?: base.pullDays,
            keepDays = asInt(raw["keepDays"])
                ?.coerceIn(0, MAX_DAYS) ?: base.keepDays,
        )
    }

    fun encode(settings: Settings): Map<String, Any> = mapOf(
        "theme" to themeId(settings.theme),
        "lang" to langId(settings.lang),
        "syncIntervalMin" to settings.syncIntervalMin,
        "syncOnOpen" to settings.syncOnOpen,
        "notifyNew" to settings.notifyNew,
        "pullDays" to settings.pullDays,
        "keepDays" to settings.keepDays,
    )

    fun themeId(theme: ThemeMode): String = when (theme) {
        ThemeMode.DARK -> "dark"
        ThemeMode.LIGHT -> "light"
        ThemeMode.PAPER -> "paper"
    }

    fun themeOf(value: String?): ThemeMode? = when (value?.lowercase()) {
        "dark" -> ThemeMode.DARK
        "light" -> ThemeMode.LIGHT
        "paper" -> ThemeMode.PAPER
        else -> null
    }

    fun langId(lang: LangMode): String = when (lang) {
        LangMode.AUTO -> "auto"
        LangMode.ZH -> "zh"
        LangMode.EN -> "en"
        LangMode.JA -> "ja"
    }

    fun langOf(value: String?): LangMode? = when (value?.lowercase()) {
        "auto" -> LangMode.AUTO
        "zh" -> LangMode.ZH
        "en" -> LangMode.EN
        "ja" -> LangMode.JA
        else -> null
    }

    /**
     * Resolves [lang] to one of the three UI languages (`zh` / `en` / `ja`);
     * [systemLanguage] is a BCP-47 tag or bare code such as `zh-CN`.
     */
    fun resolveLang(lang: LangMode, systemLanguage: String): String = when (lang) {
        LangMode.ZH -> "zh"
        LangMode.EN -> "en"
        LangMode.JA -> "ja"
        LangMode.AUTO -> when {
            systemLanguage.lowercase().startsWith("zh") -> "zh"
            systemLanguage.lowercase().startsWith("ja") -> "ja"
            else -> "en"
        }
    }

    private fun asString(value: Any?): String? = when (value) {
        null -> null
        is String -> value
        else -> value.toString()
    }

    private fun asInt(value: Any?): Int? = when (value) {
        is Int -> value
        is Long -> value.toInt()
        is Number -> value.toInt()
        is String -> value.trim().toIntOrNull()
        else -> null
    }

    private fun asBool(value: Any?): Boolean? = when (value) {
        is Boolean -> value
        is Number -> value.toInt() != 0
        is String -> when (value.lowercase()) {
            "true", "1", "yes" -> true
            "false", "0", "no", "" -> false
            else -> null
        }
        else -> null
    }
}
