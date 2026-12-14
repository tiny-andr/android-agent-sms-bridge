package com.tinyandr.smsbridge.client.ui

import android.view.Gravity
import android.view.LayoutInflater
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.ListAdapter
import androidx.recyclerview.widget.RecyclerView
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.ItemDayBinding
import com.tinyandr.smsbridge.client.databinding.ItemMessageBinding
import com.tinyandr.smsbridge.client.model.SmsMessage

/** A thread row: either a day separator or one message bubble. */
sealed interface ThreadRow {
    data class Day(val at: Long) : ThreadRow
    data class Msg(val message: SmsMessage) : ThreadRow
}

/**
 * Message bubbles: incoming on the left, sent on the right, day separators
 * between days. Multi-SIM threads prefix every stamp with the receiving card,
 * exactly like the Windows client does.
 */
class MessageAdapter : ListAdapter<ThreadRow, RecyclerView.ViewHolder>(DIFF) {

    var now: Long = System.currentTimeMillis()
    var multiSim: Boolean = false
    var simNumbers: Map<Int, String> = emptyMap()

    override fun getItemViewType(position: Int): Int = when (getItem(position)) {
        is ThreadRow.Day -> TYPE_DAY
        is ThreadRow.Msg -> TYPE_MSG
    }

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder {
        val inflater = LayoutInflater.from(parent.context)
        return if (viewType == TYPE_DAY) {
            DayHolder(ItemDayBinding.inflate(inflater, parent, false))
        } else {
            MsgHolder(ItemMessageBinding.inflate(inflater, parent, false))
        }
    }

    override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
        when (val row = getItem(position)) {
            is ThreadRow.Day -> (holder as DayHolder).bind(row)
            is ThreadRow.Msg -> (holder as MsgHolder).bind(row.message)
        }
    }

    inner class DayHolder(private val b: ItemDayBinding) : RecyclerView.ViewHolder(b.root) {
        fun bind(row: ThreadRow.Day) {
            b.tvDay.text = b.root.context.dayStampText(row.at, now)
        }
    }

    inner class MsgHolder(private val b: ItemMessageBinding) : RecyclerView.ViewHolder(b.root) {
        fun bind(m: SmsMessage) {
            val ctx = b.root.context
            val sent = m.type == "sent"

            val bubble = b.bubble
            val lp = bubble.layoutParams as FrameLayout.LayoutParams
            lp.gravity = if (sent) Gravity.END else Gravity.START
            if (sent) {
                lp.marginStart = Render.dp(ctx, 56f)
                lp.marginEnd = 0
            } else {
                lp.marginStart = 0
                lp.marginEnd = Render.dp(ctx, 56f)
            }
            bubble.layoutParams = lp
            bubble.setBackground(Render.themeDrawable(ctx, if (sent) R.attr.bubbleOut else R.attr.bubbleIn))
            b.tvBody.setTextColor(
                Render.themeColor(ctx, if (sent) R.attr.bubbleOutText else R.attr.bubbleInText),
            )
            b.tvStamp.setTextColor(Render.themeColor(ctx, R.attr.bubbleStamp))

            val body = m.body.trimEnd().replace(MANY_NEWLINES, "\n\n")
            b.tvBody.text = body.ifEmpty { ctx.getString(R.string.conv_empty_sms) }

            val clock = TimeFmt.clock(m.date)
            var stamp = clock
            if (multiSim) {
                val number = m.simNumber.ifEmpty { simNumbers[m.slot] ?: "" }
                val label = ctx.simLabelText(m.slot, number)
                if (label.isNotEmpty()) stamp = ctx.joinMeta(label, clock)
            }
            if (sent) stamp = ctx.getString(R.string.stamp_sent, stamp)
            b.tvStamp.text = stamp
        }
    }

    companion object {
        private const val TYPE_DAY = 0
        private const val TYPE_MSG = 1
        private val MANY_NEWLINES = Regex("\n{3,}")

        private val DIFF = object : DiffUtil.ItemCallback<ThreadRow>() {
            override fun areItemsTheSame(oldItem: ThreadRow, newItem: ThreadRow): Boolean =
                when {
                    oldItem is ThreadRow.Day && newItem is ThreadRow.Day -> oldItem.at == newItem.at
                    oldItem is ThreadRow.Msg && newItem is ThreadRow.Msg ->
                        oldItem.message.phoneId == newItem.message.phoneId &&
                            oldItem.message.id == newItem.message.id
                    else -> false
                }

            override fun areContentsTheSame(oldItem: ThreadRow, newItem: ThreadRow): Boolean =
                oldItem == newItem
        }
    }
}
