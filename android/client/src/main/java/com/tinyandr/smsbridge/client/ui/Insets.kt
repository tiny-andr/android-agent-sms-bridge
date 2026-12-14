package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.view.View
import androidx.core.view.WindowInsetsControllerCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * The themes draw edge to edge (transparent status/nav bar, gradient page
 * background), so every Activity must pad its root by the system insets or the
 * title ends up under the status bar. The original padding is captured once so
 * repeated inset callbacks do not accumulate.
 */
fun applySystemBarPadding(root: View) {
    val baseLeft = root.paddingLeft
    val baseTop = root.paddingTop
    val baseRight = root.paddingRight
    val baseBottom = root.paddingBottom
    if (root is android.widget.ScrollView) {
        root.clipToPadding = false
    } else if (root is androidx.recyclerview.widget.RecyclerView) {
        root.clipToPadding = false
    }
    ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
        val bars = insets.getInsets(
            WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
        )
        v.setPadding(
            baseLeft + bars.left,
            baseTop + bars.top,
            baseRight + bars.right,
            baseBottom + bars.bottom,
        )
        insets
    }
    // Ask for an immediate pass so the padding is right on the first frame.
    ViewCompat.requestApplyInsets(root)
}

/** Screen width in dp, used to keep long labels readable on small phones. */
fun Context.screenWidthDp(): Int = resources.configuration.screenWidthDp

/**
 * Status/nav bar icons follow the theme. `windowLightNavigationBar` needs API
 * 27, so the navigation half is set here instead of in themes.xml (minSdk 26).
 */
fun applyBarIconTheme(activity: android.app.Activity, lightIcons: Boolean) {
    val controller = WindowInsetsControllerCompat(activity.window, activity.window.decorView)
    controller.isAppearanceLightStatusBars = lightIcons
    controller.isAppearanceLightNavigationBars = lightIcons
}
