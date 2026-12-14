package com.tinyandr.smsbridge.client.ui

import android.view.LayoutInflater
import android.view.ViewGroup
import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.ListAdapter
import androidx.recyclerview.widget.RecyclerView
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.ItemConversationBinding
import com.tinyandr.smsbridge.client.model.PhoneDevice

/**
 * Conversation list. Chips below the preview mirror the Windows renderer:
 * device (only while browsing all devices), SIM (unless a SIM is already
 * selected) and message count.
 */
class ConversationAdapter(
    private val onClick: (Conversation) -> Unit,
) : ListAdapter<Conversation, ConversationAdapter.Holder>(DIFF) {

    var phones: Map<String, PhoneDevice> = emptyMap()
    var simNumbers: Map<Int, String> = emptyMap()
    var showDeviceChip: Boolean = false
    var simScoped: Boolean = false
    var now: Long = System.currentTimeMillis()

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
        val binding = ItemConversationBinding.inflate(LayoutInflater.from(parent.context), parent, false)
        return Holder(binding)
    }

    override fun onBindViewHolder(holder: Holder, position: Int) = holder.bind(getItem(position))

    inner class Holder(private val b: ItemConversationBinding) : RecyclerView.ViewHolder(b.root) {

        fun bind(conv: Conversation) {
            val ctx = b.root.context
            val unknown = ctx.getString(R.string.unknown_number)
            val address = PhoneFmt.shortAddress(conv.address).ifEmpty { unknown }

            b.tvName.text = address
            b.tvTime.text = ctx.listStampText(conv.last.date, now)

            val body = conv.last.body.replace(WHITESPACE, " ").trim()
            val content = body.ifEmpty { ctx.getString(R.string.conv_empty_sms) }
            b.tvPreview.text = if (conv.last.isInbox) {
                content
            } else {
                ctx.getString(R.string.conv_sent_prefix, content)
            }

            b.tvAvatar.text = PhoneFmt.initials(conv.address)
            b.tvAvatar.background = Render.avatarBackground(ctx)

            if (conv.unread > 0) {
                b.tvUnread.visibility = android.view.View.VISIBLE
                b.tvUnread.text = if (conv.unread > 999) "999+" else conv.unread.toString()
                b.tvUnread.background = Render.badgeBackground(ctx)
                b.tvUnread.contentDescription = ctx.getString(R.string.conv_unread_desc, conv.unread)
            } else {
                b.tvUnread.visibility = android.view.View.GONE
            }

            val chips = ArrayList<CharSequence>(3)
            if (showDeviceChip) {
                phones[conv.last.phoneId]?.let { chips.add(it.name) }
            }
            if (!simScoped) {
                when {
                    conv.simKeys.size > 1 -> chips.add(ctx.getString(R.string.conv_sims, conv.simKeys.size))
                    conv.simKeys.size == 1 -> {
                        val number = conv.lastSimNumber.ifEmpty { simNumbers[conv.lastSimSlot] ?: "" }
                        val label = ctx.simLabelText(conv.lastSimSlot, number)
                        if (label.isNotEmpty()) chips.add(label)
                    }
                }
            }
            if (conv.count > 1) chips.add(ctx.getString(R.string.conv_msgs, conv.count))
            Render.fillChipRow(b.llChips, chips, small = true)

            b.card.setOnClickListener { onClick(conv) }
        }
    }

    companion object {
        private val WHITESPACE = Regex("\\s+")

        private val DIFF = object : DiffUtil.ItemCallback<Conversation>() {
            override fun areItemsTheSame(oldItem: Conversation, newItem: Conversation): Boolean =
                oldItem.address == newItem.address

            override fun areContentsTheSame(oldItem: Conversation, newItem: Conversation): Boolean =
                oldItem == newItem
        }
    }
}
