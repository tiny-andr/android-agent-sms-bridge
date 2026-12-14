package com.tinyandr.smsbridge.client.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Color
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.util.TypedValue
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.ContextCompat
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.model.PhoneDevice

/**
 * Small view-decoration helpers shared by the Activities and adapters.
 *
 * Chips and avatars are drawn here instead of in XML so one helper can resolve
 * `?attr/…` for whichever of the three themes is active.
 */
object Render {

    fun dp(context: Context, value: Float): Int =
        (value * context.resources.displayMetrics.density).toInt()

    /** Resolve a theme attribute to a concrete colour. */
    fun themeColor(context: Context, attrRes: Int): Int {
        val value = TypedValue()
        if (!context.theme.resolveAttribute(attrRes, value, true)) return Color.GRAY
        return if (value.resourceId != 0) ContextCompat.getColor(context, value.resourceId) else value.data
    }

    /** Resolve a theme attribute that points at a drawable (bubbles, sheets). */
    fun themeDrawable(context: Context, attrRes: Int): Drawable? {
        val value = TypedValue()
        if (!context.theme.resolveAttribute(attrRes, value, true)) return null
        if (value.resourceId == 0) return null
        return ContextCompat.getDrawable(context, value.resourceId)
    }

    /** Filter / SIM / device chip surface. */
    fun chipBackground(context: Context, selected: Boolean): Drawable {
        val radius = dp(context, 18f).toFloat()
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = radius
            setColor(themeColor(context, if (selected) R.attr.chipFillSelected else R.attr.chipFill))
            setStroke(
                dp(context, 1f),
                themeColor(context, if (selected) R.attr.chipStrokeSelected else R.attr.chipStroke),
            )
        }
    }

    /** Muted glass tile behind an avatar letter pair. */
    fun avatarBackground(context: Context): Drawable = GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        setColor(themeColor(context, R.attr.avatarFill))
        setStroke(dp(context, 1f), themeColor(context, R.attr.glassStroke))
    }

    /** Unread counter pill. */
    fun badgeBackground(context: Context): Drawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(context, 11f).toFloat()
        setColor(themeColor(context, R.attr.primaryAction))
    }

    /** Theme a chip TextView (used for the chips that are created in code). */
    fun styleChip(view: TextView, selected: Boolean, small: Boolean = false) {
        val ctx = view.context
        view.background = chipBackground(ctx, selected)
        view.setTextColor(
            themeColor(ctx, if (selected) R.attr.chipTextSelected else R.attr.textPrimary),
        )
        view.isSelected = selected
        if (small) {
            view.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            view.setPadding(dp(ctx, 8f), dp(ctx, 3f), dp(ctx, 8f), dp(ctx, 3f))
        } else {
            view.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            view.setPadding(dp(ctx, 14f), dp(ctx, 8f), dp(ctx, 14f), dp(ctx, 8f))
        }
        view.includeFontPadding = false
        view.isClickable = true
        view.isFocusable = true
        view.gravity = android.view.Gravity.CENTER_VERTICAL
    }

    /**
     * Chip whose content is a small layout (status dot + name + meta, as used by
     * the device rail): tints the container and both text rows together.
     */
    fun styleChipContainer(root: android.view.View, title: TextView, meta: TextView, selected: Boolean) {
        val ctx = root.context
        root.background = chipBackground(ctx, selected)
        title.setTextColor(themeColor(ctx, if (selected) R.attr.chipTextSelected else R.attr.textPrimary))
        meta.setTextColor(
            themeColor(ctx, if (selected) R.attr.chipTextSelected else R.attr.textSecondary),
        )
    }

    /** A ready-to-add chip. */
    fun chip(context: Context, text: CharSequence, selected: Boolean, small: Boolean = false): TextView =
        TextView(context).apply {
            this.text = text
            styleChip(this, selected, small)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ).apply { marginEnd = dp(context, 8f) }
        }

    /** Replace the content of a chip row with [texts]. */
    fun fillChipRow(container: LinearLayout, texts: List<CharSequence>, small: Boolean = false) {
        container.removeAllViews()
        val context = container.context
        for (t in texts) {
            if (t.isEmpty()) continue
            container.addView(chip(context, t, selected = false, small = small))
        }
        container.visibility = if (container.childCount == 0) android.view.View.GONE else android.view.View.VISIBLE
    }

    /** Status dot: auth error → warn, no health → offline, fresh health → online. */
    fun dotRes(phone: PhoneDevice, now: Long): Int {
        if (phone.authError) return R.drawable.bg_dot_warn
        val health = phone.health ?: return R.drawable.bg_dot_offline
        val fresh = health.fetchedAt > 0 && now - health.fetchedAt < 180_000L
        return if (fresh) R.drawable.bg_dot_online else R.drawable.bg_dot_warn
    }

    fun toast(context: Context, message: CharSequence?) {
        if (message.isNullOrEmpty()) return
        Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
    }

    fun copy(context: Context, label: CharSequence, text: String) {
        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
        manager.setPrimaryClip(ClipData.newPlainText(label, text))
    }

    /** Human readable error for a toast: strips the exception class prefix. */
    fun errorText(t: Throwable): String {
        val raw = t.message?.trim().orEmpty()
        if (raw.isNotEmpty()) return raw
        return t::class.java.simpleName
    }
}
