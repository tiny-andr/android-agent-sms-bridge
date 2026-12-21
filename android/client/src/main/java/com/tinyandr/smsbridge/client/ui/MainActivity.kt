package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.PopupMenu
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.recyclerview.widget.LinearLayoutManager
import com.google.android.material.bottomsheet.BottomSheetDialog
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.SyncSummary
import com.tinyandr.smsbridge.client.databinding.ActivityMainBinding
import com.tinyandr.smsbridge.client.databinding.ItemDeviceChipBinding
import com.tinyandr.smsbridge.client.databinding.ItemSheetActionBinding
import com.tinyandr.smsbridge.client.databinding.SheetDeviceBinding
import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.ThemeMode
import kotlinx.coroutines.launch

/**
 * Conversation overview: device rail, view filters, SIM rail, search and the
 * aggregated conversation list. Every action here ends up in an
 * [com.tinyandr.smsbridge.client.AppRepository] call through [MainViewModel].
 */
class MainActivity : AppCompatActivity() {

    private lateinit var binding: ActivityMainBinding
    private val viewModel: MainViewModel by viewModels()
    private lateinit var adapter: ConversationAdapter

    private var appliedTheme: ThemeMode = ThemeMode.DARK
    private var appliedLang: LangMode = LangMode.AUTO
    private var state: MainUiState = MainUiState()
    private var deviceSignature: String = ""
    private var simSignature: String = ""
    private var autoSyncDone = false
    private lateinit var updateUi: UpdateUi
    private val filterChips = LinkedHashMap<MsgFilter, TextView>()

    private val pairLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        if (result.resultCode == RESULT_OK) {
            // A successful pairing means: pull messages right away.
            viewModel.syncAll { toastSync(it) }
        }
    }

    private val csvLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("text/csv"),
    ) { uri -> if (uri != null) writeAllCsv(uri) }

    /** First-launch notification permission prompt; the answer is only recorded. */
    private val notifyPermission = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { /* granted or not: stay silent; the Settings switch still reflects it */ }

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(LocaleHelper.wrap(newBase, LocaleHelper.current(newBase)))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        appliedTheme = ThemeManager.current(this)
        setTheme(ThemeManager.themeRes(appliedTheme))
        appliedLang = LocaleHelper.current(this)
        super.onCreate(savedInstanceState)

        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)
        applySystemBarPadding(binding.root)
        updateUi = UpdateUi(this)

        adapter = ConversationAdapter { conversation -> openThread(conversation) }
        binding.rvConversations.layoutManager = LinearLayoutManager(this)
        binding.rvConversations.adapter = adapter

        binding.btnSync.setOnClickListener { startSync() }
        binding.btnMore.setOnClickListener { showOverflow() }
        binding.vcBanner.setOnClickListener { showVerificationHelp() }
        binding.btnEmptyAction.setOnClickListener {
            if (viewModel.state.value.phones.isEmpty()) {
                pairLauncher.launch(PairActivity.intent(this, null))
            } else {
                startSync()
            }
        }
        binding.btnClearSearch.setOnClickListener {
            binding.etSearch.setText("")
            viewModel.setQuery("")
        }
        binding.etSearch.doAfterTextChanged { text ->
            val query = text?.toString().orEmpty()
            if (query != state.view.query) viewModel.setQuery(query)
            binding.btnClearSearch.visibility = if (query.isEmpty()) View.GONE else View.VISIBLE
        }

        buildFilterChips()

        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                viewModel.state.collect { render(it) }
            }
        }

        viewModel.load {
            askNotificationPermissionOnce()
            if (autoSyncDone) return@load
            autoSyncDone = true
            val current = viewModel.state.value
            if (current.settings.syncOnOpen && current.phones.isNotEmpty()) startSync()
        }
    }

    /**
     * A fresh install defaults to `notifyNew = true`, but Android 13+ keeps
     * POST_NOTIFICATIONS denied until it is asked for — without this request the
     * app would silently never notify. Asked once, then remembered either way.
     */
    private fun askNotificationPermissionOnce() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (!viewModel.state.value.settings.notifyNew) return
        val prefs = getSharedPreferences(PREFS_UI, Context.MODE_PRIVATE)
        if (prefs.getBoolean(KEY_NOTIFY_ASKED, false)) return
        prefs.edit().putBoolean(KEY_NOTIFY_ASKED, true).apply()
        val granted = ContextCompat.checkSelfPermission(
            this,
            android.Manifest.permission.POST_NOTIFICATIONS,
        ) == PackageManager.PERMISSION_GRANTED
        if (!granted && !NotificationManagerCompat.from(this).areNotificationsEnabled()) {
            notifyPermission.launch(android.Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    override fun onResume() {
        super.onResume()
        val theme = ThemeManager.current(this)
        val lang = LocaleHelper.current(this)
        if (theme != appliedTheme || lang != appliedLang) {
            appliedTheme = theme
            appliedLang = lang
            recreate()
            return
        }
        // Same as the Windows client: every launch reads the static manifest.
        updateUi.check(silent = true)
    }

    /* ───────────────────────────── rendering ───────────────────────────── */

    private fun render(snapshot: MainUiState) {
        state = snapshot

        binding.btnSync.visibility = if (snapshot.sync.running) View.INVISIBLE else View.VISIBLE
        binding.btnSync.isEnabled = !snapshot.sync.running
        binding.pbSync.visibility = if (snapshot.sync.running) View.VISIBLE else View.GONE

        if (binding.etSearch.text?.toString().orEmpty() != snapshot.view.query) {
            binding.etSearch.setText(snapshot.view.query)
            binding.etSearch.setSelection(snapshot.view.query.length)
        }
        binding.btnClearSearch.visibility =
            if (snapshot.view.query.isEmpty()) View.GONE else View.VISIBLE

        renderDevices(snapshot)
        binding.vcBanner.visibility =
            if (MsgLogic.verificationBlocked(snapshot.phones)) View.VISIBLE else View.GONE
        renderFilters(snapshot)
        renderSims(snapshot)
        renderSyncStatus(snapshot)
        renderEmpty(snapshot)

        adapter.phones = snapshot.phones.associateBy { it.id }
        adapter.simNumbers = snapshot.simNumbers
        adapter.showDeviceChip = snapshot.phones.size > 1 && snapshot.view.phoneId == null
        adapter.simScoped = snapshot.view.simKey != null
        adapter.now = snapshot.now
        adapter.submitList(snapshot.conversations)
    }

    private fun renderDevices(snapshot: MainUiState) {
        val signature = buildString {
            snapshot.phones.forEach {
                append(it.id).append(':').append(it.name).append(':').append(it.lastSyncAt)
                    .append(':').append(it.authError).append(':')
                    .append(it.health?.fetchedAt ?: 0L).append(':')
                    .append(it.health?.battery ?: -1).append('|')
            }
            append("scope=").append(snapshot.view.phoneId)
            // the meta line and the dots age, so refresh them with the ticker
            append("tick=").append(snapshot.now / 30_000L)
        }
        if (signature == deviceSignature) return
        deviceSignature = signature

        binding.llDevices.removeAllViews()
        if (snapshot.phones.isEmpty()) {
            val hint = TextView(this).apply {
                text = getString(R.string.devices_empty_hint)
                setTextColor(Render.themeColor(this@MainActivity, R.attr.textTertiary))
                textSize = 12f
            }
            val pad = Render.dp(this, 6f)
            hint.setPadding(0, pad, pad, pad)
            binding.llDevices.addView(hint)
            return
        }

        if (snapshot.phones.size > 1) {
            val all = Render.chip(
                this,
                getString(
                    R.string.chip_with_count,
                    getString(R.string.device_all),
                    snapshot.phones.size,
                ),
                snapshot.view.phoneId == null,
            )
            all.setOnClickListener { viewModel.setPhone(null) }
            binding.llDevices.addView(all)
        }

        for (phone in snapshot.phones) {
            val row = ItemDeviceChipBinding.inflate(layoutInflater, binding.llDevices, false)
            val selected = snapshot.phones.size == 1 || snapshot.view.phoneId == phone.id
            row.tvName.text = phone.name.ifEmpty { phone.url }
            row.tvMeta.text = deviceMeta(phone, snapshot.now)
            row.dot.setBackgroundResource(Render.dotRes(phone, snapshot.now))
            Render.styleChipContainer(row.chipRoot, row.tvName, row.tvMeta, selected)
            // One tap opens the actions; the device scope is switched from the sheet,
            // so the menu is discoverable without knowing about long-press.
            row.chipRoot.setOnClickListener { openDeviceSheet(phone) }
            row.chipRoot.setOnLongClickListener {
                openDeviceSheet(phone)
                true
            }
            binding.llDevices.addView(row.root)
        }
    }

    private fun deviceMeta(phone: PhoneDevice, now: Long): String {
        if (phone.authError) return getString(R.string.device_re_pair)
        val synced =
            if (phone.lastSyncAt > 0L) agoText(phone.lastSyncAt, now) else getString(R.string.device_not_synced)
        val battery = phone.health?.battery ?: -1
        return if (battery >= 0) joinMeta(getString(R.string.device_battery, battery), synced) else synced
    }

    private fun buildFilterChips() {
        val modes = listOf(
            MsgFilter.ALL to R.string.filter_all,
            MsgFilter.INBOX to R.string.filter_inbox,
            MsgFilter.SENT to R.string.filter_sent,
            MsgFilter.UNREAD to R.string.filter_unread,
        )
        binding.llFilters.removeAllViews()
        filterChips.clear()
        for ((mode, labelRes) in modes) {
            val chip = Render.chip(this, getString(labelRes), false)
            chip.setOnClickListener { viewModel.setFilter(mode) }
            binding.llFilters.addView(chip)
            filterChips[mode] = chip
        }
    }

    private fun renderFilters(snapshot: MainUiState) {
        for ((mode, chip) in filterChips) {
            val labelRes = when (mode) {
                MsgFilter.ALL -> R.string.filter_all
                MsgFilter.INBOX -> R.string.filter_inbox
                MsgFilter.SENT -> R.string.filter_sent
                MsgFilter.UNREAD -> R.string.filter_unread
            }
            val label = getString(labelRes)
            val count = snapshot.counts.of(mode)
            chip.text = if (count > 0) getString(R.string.chip_with_count, label, count) else label
            Render.styleChip(chip, snapshot.view.mode == mode)
        }
    }

    private fun renderSims(snapshot: MainUiState) {
        val show = snapshot.sims.size >= 2
        binding.svSims.visibility = if (show) View.VISIBLE else View.GONE
        if (!show) {
            binding.llSims.removeAllViews()
            simSignature = ""
            return
        }
        val signature = snapshot.sims.joinToString("|") { "${it.key}:${it.count}:${it.number}" } +
            "|sel=" + snapshot.view.simKey
        if (signature == simSignature) return
        simSignature = signature

        binding.llSims.removeAllViews()
        val all = Render.chip(this, getString(R.string.sim_all), snapshot.view.simKey == null)
        all.setOnClickListener { viewModel.setSim(null) }
        binding.llSims.addView(all)

        for (sim in snapshot.sims) {
            val base = simLabelText(sim.slot, sim.number)
                .ifEmpty { getString(R.string.sim_slot, sim.slot + 1) }
            val label = if (sim.count > 0) getString(R.string.chip_with_count, base, sim.count) else base
            val selected = snapshot.view.simKey == sim.key
            val chip = Render.chip(this, label, selected)
            chip.setOnClickListener { viewModel.setSim(if (selected) null else sim.key) }
            binding.llSims.addView(chip)
        }
    }

    private fun renderSyncStatus(snapshot: MainUiState) {
        binding.tvSyncStatus.text = if (snapshot.sync.running) {
            getString(R.string.syncing)
        } else {
            joinMeta(
                agoText(snapshot.latestSyncAt, snapshot.now),
                syncIntervalText(snapshot.settings.syncIntervalMin),
            )
        }
        val error = snapshot.sync.error
        binding.tvSyncError.visibility = if (error.isNullOrEmpty()) View.GONE else View.VISIBLE
        binding.tvSyncError.text = getString(R.string.sync_last_error, error.orEmpty())
    }

    private fun renderEmpty(snapshot: MainUiState) {
        val show = snapshot.conversations.isEmpty()
        binding.emptyState.visibility = if (show) View.VISIBLE else View.GONE
        binding.rvConversations.visibility = if (show) View.INVISIBLE else View.VISIBLE
        if (!show) return

        var title = R.string.empty_loading
        var desc = ""
        var action: Int? = null
        when {
            !snapshot.loaded -> title = R.string.empty_loading
            snapshot.phones.isEmpty() -> {
                title = R.string.empty_not_paired_title
                desc = getString(R.string.empty_not_paired_desc)
                action = R.string.pair_phone
            }
            snapshot.view.query.isNotBlank() -> {
                title = R.string.empty_no_match_title
                desc = getString(R.string.empty_no_match_desc)
            }
            snapshot.messageCount == 0 -> {
                title = R.string.empty_no_messages_title
                desc = getString(R.string.empty_no_messages_desc)
                action = R.string.sync_now
            }
            else -> {
                title = R.string.empty_view_title
                desc = getString(R.string.empty_view_desc)
            }
        }
        binding.tvEmptyTitle.text = getString(title)
        binding.tvEmptyDesc.text = desc
        if (action != null) {
            binding.btnEmptyAction.visibility = View.VISIBLE
            binding.btnEmptyAction.text = getString(action)
        } else {
            binding.btnEmptyAction.visibility = View.GONE
        }
    }

    /* ───────────────────────────── actions ───────────────────────────── */

    private fun startSync() {
        if (viewModel.state.value.sync.running) return
        viewModel.syncAll { toastSync(it) }
    }

    private fun toastSync(result: Result<SyncSummary>) {
        result.fold(
            onSuccess = { summary ->
                Render.toast(
                    this,
                    if (summary.added > 0) {
                        getString(R.string.sync_done_added, summary.added)
                    } else {
                        getString(R.string.sync_done_none)
                    },
                )
            },
            onFailure = { Render.toast(this, getString(R.string.sync_last_error, Render.errorText(it))) },
        )
    }

    private fun openThread(conversation: Conversation) {
        startActivity(ThreadActivity.intent(this, conversation.address, viewModel.state.value.view.phoneId))
    }

    private fun showOverflow() {
        val popup = PopupMenu(this, binding.btnMore)
        popup.menuInflater.inflate(R.menu.menu_main, popup.menu)
        popup.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                R.id.action_pair -> pairLauncher.launch(PairActivity.intent(this, null))
                R.id.action_settings -> startActivity(SettingsActivity.intent(this))
                R.id.action_about -> AboutDialog.show(this)
                R.id.action_mark_all_seen -> viewModel.markAllSeen {
                    Render.toast(this, getString(R.string.mark_all_seen_done))
                }
                R.id.action_export -> csvLauncher.launch(CsvExport.fileName("sms-export"))
                R.id.action_clear -> confirmClear()
                else -> return@setOnMenuItemClickListener false
            }
            true
        }
        popup.show()
    }

    /** The phone hides OTP messages from every third-party reader; explain how to turn it off. */
    private fun showVerificationHelp() {
        MaterialAlertDialogBuilder(this)
            .setTitle(R.string.vc_blocked_dialog_title)
            .setMessage(R.string.vc_blocked_body)
            .setPositiveButton(R.string.vc_got_it, null)
            .show()
    }

    private fun confirmClear() {
        MaterialAlertDialogBuilder(this)
            .setTitle(R.string.clear_confirm_title)
            .setMessage(R.string.clear_confirm_msg)
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.confirm) { _, _ ->
                viewModel.clearMessages {
                    Render.toast(this, getString(R.string.cleared))
                }
            }
            .show()
    }

    private fun writeAllCsv(uri: Uri) {
        lifecycleScope.launch {
            try {
                val csv = viewModel.renderCsv(null, null)
                CsvExport.write(this@MainActivity, uri, csv)
                Render.toast(this@MainActivity, getString(R.string.export_done, CsvExport.rowCount(csv)))
            } catch (t: Throwable) {
                Render.toast(
                    this@MainActivity,
                    getString(R.string.export_failed, Render.errorText(t)),
                )
            }
        }
    }

    /* ───────────────────────── device bottom sheet ───────────────────────── */

    private data class SheetAction(
        val icon: Int,
        val label: String,
        val dangerous: Boolean = false,
        val run: () -> Unit,
    )

    private fun openDeviceSheet(phone: PhoneDevice) {
        val sheet = BottomSheetDialog(this)
        val sheetBinding = SheetDeviceBinding.inflate(layoutInflater)
        sheetBinding.tvSheetTitle.text = phone.name.ifEmpty { phone.url }
        sheetBinding.tvSheetUrl.text = phone.url

        val snapshot = viewModel.state.value
        val actions = ArrayList<SheetAction>(7)
        if (snapshot.phones.size > 1) {
            // Only meaningful with several servers: widen or narrow the list scope.
            val scoped = snapshot.view.phoneId != null
            actions.add(
                SheetAction(
                    R.drawable.ic_phone,
                    getString(if (scoped) R.string.server_show_all else R.string.server_only_this),
                ) { viewModel.setPhone(if (scoped) null else phone.id) },
            )
        }
        actions.add(
            SheetAction(R.drawable.ic_sync, getString(R.string.sync_this_phone)) {
                viewModel.syncOne(phone.id) { toastSync(it) }
            },
        )
        actions.add(
            SheetAction(R.drawable.ic_info, getString(R.string.check_connection)) {
                checkConnection(phone)
            },
        )
        actions.add(
            SheetAction(R.drawable.ic_settings, getString(R.string.rename)) {
                promptRename(phone)
            },
        )
        actions.add(
            SheetAction(R.drawable.ic_phone, getString(R.string.device_re_pair_action)) {
                pairLauncher.launch(PairActivity.intent(this, phone.id))
            },
        )
        actions.add(
            SheetAction(R.drawable.ic_export, getString(R.string.copy_address)) {
                Render.copy(this, getString(R.string.copy_address), phone.url)
                Render.toast(this, getString(R.string.copy_done))
            },
        )
        actions.add(
            SheetAction(R.drawable.ic_delete, getString(R.string.delete), dangerous = true) {
                confirmRemove(phone)
            },
        )

        for (action in actions) {
            val row = ItemSheetActionBinding.inflate(layoutInflater, sheetBinding.llActions, false)
            row.ivIcon.setImageResource(action.icon)
            row.tvLabel.text = action.label
            if (action.dangerous) {
                row.tvLabel.setTextColor(Render.themeColor(this, R.attr.dangerText))
                row.ivIcon.setColorFilter(Render.themeColor(this, R.attr.dangerText))
            }
            row.row.setOnClickListener {
                sheet.dismiss()
                action.run()
            }
            sheetBinding.llActions.addView(row.root)
        }

        sheet.setContentView(sheetBinding.root)
        // The window/decor only exist once the sheet is shown, so drop the default
        // sheet surface there and let the glass drawable in sheet_device.xml show.
        sheet.setOnShowListener {
            sheet.window?.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            sheet.findViewById<View>(com.google.android.material.R.id.design_bottom_sheet)
                ?.setBackgroundColor(Color.TRANSPARENT)
        }
        sheet.show()
    }

    private fun checkConnection(phone: PhoneDevice) {
        viewModel.refreshHealth(phone.id) { health ->
            val latest = viewModel.state.value.phones.firstOrNull { it.id == phone.id }
            if (health == null || latest?.authError == true) {
                val reason = latest?.lastError.orEmpty().ifEmpty { getString(R.string.sync_done_fail) }
                Render.toast(this, getString(R.string.connection_failed, reason))
            } else if (health.battery >= 0) {
                Render.toast(this, getString(R.string.connection_ok, health.battery))
            } else {
                Render.toast(this, getString(R.string.connection_ok_plain))
            }
        }
    }

    private fun promptRename(phone: PhoneDevice) {
        val input = EditText(this).apply {
            setText(phone.name)
            setSingleLine()
            setSelection(text?.length ?: 0)
            hint = getString(R.string.pair_name)
            setTextColor(Render.themeColor(this@MainActivity, R.attr.textPrimary))
            setHintTextColor(Render.themeColor(this@MainActivity, R.attr.textTertiary))
        }
        val container = FrameLayout(this).apply {
            setPadding(Render.dp(this@MainActivity, 20f), Render.dp(this@MainActivity, 8f), Render.dp(this@MainActivity, 20f), 0)
            addView(input, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }
        MaterialAlertDialogBuilder(this)
            .setTitle(R.string.rename_title)
            .setView(container)
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.ok) { _, _ ->
                val name = input.text?.toString()?.trim().orEmpty()
                if (name.isNotEmpty()) {
                    viewModel.renamePhone(phone.id, name)
                    Render.toast(this, getString(R.string.renamed))
                }
            }
            .show()
    }

    private fun confirmRemove(phone: PhoneDevice) {
        val label = phone.name.ifEmpty { phone.url }
        MaterialAlertDialogBuilder(this)
            .setTitle(R.string.delete)
            .setMessage(getString(R.string.remove_device_confirm, label))
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.delete) { _, _ ->
                viewModel.removePhone(phone.id)
                Render.toast(this, getString(R.string.device_removed, label))
            }
            .show()
    }

    private companion object {
        const val PREFS_UI = "ui"
        const val KEY_NOTIFY_ASKED = "notify_permission_asked"
    }
}
