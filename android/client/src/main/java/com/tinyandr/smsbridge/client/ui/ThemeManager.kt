package com.tinyandr.smsbridge.client.ui

import android.app.Activity
import android.content.Context
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.model.ThemeMode

/**
 * Picks the style resource for the stored theme **before** `super.onCreate`
 * runs, so the whole Activity is created with the right ramp. Switching the
 * theme in Settings recreates the Activities (see `MainActivity.onResume`).
 */
object ThemeManager {

    fun themeRes(mode: ThemeMode): Int = when (mode) {
        ThemeMode.DARK -> R.style.Theme_SmsBridgeClient
        ThemeMode.LIGHT -> R.style.Theme_SmsBridgeClient_Light
        ThemeMode.PAPER -> R.style.Theme_SmsBridgeClient_Paper
    }

    /** Stored theme, or dark while the repository is still warming up. */
    fun current(context: Context): ThemeMode = runCatching {
        AppContainer.repository(context).settings.value.theme
    }.getOrDefault(ThemeMode.DARK)

    fun apply(activity: Activity): ThemeMode {
        val mode = current(activity)
        activity.setTheme(themeRes(mode))
        return mode
    }
}
