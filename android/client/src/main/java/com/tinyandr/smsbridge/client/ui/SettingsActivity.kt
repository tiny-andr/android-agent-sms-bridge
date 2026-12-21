package com.tinyandr.smsbridge.client.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.View
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.AppRepository
import com.tinyandr.smsbridge.client.BuildConfig
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.ActivitySettingsBinding
import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.ThemeMode
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * Appearance (theme + language, both recreate the Activity immediately), sync
 * cadence, local data and the About card. Every control writes through
 * [AppRepository.updateSettings], so the repository stays the single source of
 * truth.
 */
class SettingsActivity : AppCompatActivity() {

    private lateinit var binding: ActivitySettingsBinding
    private lateinit var repo: AppRepository
    private lateinit var updateUi: UpdateUi

    private var current: Settings = Settings()
    private var rendering = false
    private var appliedTheme: ThemeMode = ThemeMode.DARK
    private var appliedLang: LangMode = LangMode.AUTO

    private val intervalValues = intArrayOf(0, 15, 30, 60)
    private val pullDayValues = intArrayOf(1, 3, 7, 30)
    private val keepDayValues = intArrayOf(0, 30, 90, 365)

    private val csvLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("text/csv"),
    ) { uri -> if (uri != null) exportCsv(uri) }

    private val notifyPermission = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            persist { it.copy(notifyNew = true) }
        } else {
            Render.toast(this, getString(R.string.notify_denied))
        }
    }

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(LocaleHelper.wrap(newBase, LocaleHelper.current(newBase)))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        appliedTheme = ThemeManager.current(this)
        setTheme(ThemeManager.themeRes(appliedTheme))
        appliedLang = LocaleHelper.current(this)
        super.onCreate(savedInstanceState)

        binding = ActivitySettingsBinding.inflate(layoutInflater)
        setContentView(binding.root)
        applySystemBarPadding(binding.root)

        repo = AppContainer.repository(this)
        updateUi = UpdateUi(this)
        binding.btnBack.setOnClickListener { finish() }
        binding.tvVersion.text = getString(R.string.about_version, BuildConfig.VERSION_NAME)
        binding.btnCheckUpdate.setOnClickListener {
            Render.toast(this, getString(R.string.update_checking))
            updateUi.check(silent = false)
        }
        binding.btnRepo.setOnClickListener { AboutDialog.openRepo(this) }
        binding.btnExport.setOnClickListener { csvLauncher.launch(CsvExport.fileName("sms-export")) }
        binding.btnClear.setOnClickListener { confirmClear() }

        bindTheme()
        bindLanguage()
        bindDropdowns()
        bindSwitches()

        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                repo.settings.collect { settings ->
                    current = settings
                    renderSettings(settings)
                }
            }
        }
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                combine(repo.messages, repo.phones) { messages, phones -> messages to phones }
                    .collect { (messages, phones) -> renderStats(messages, phones) }
            }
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
        }
    }

    /* ───────────────────────────── appearance ───────────────────────────── */

    private fun bindTheme() {
        binding.tgTheme.addOnButtonCheckedListener { _, checkedId, isChecked ->
            if (!isChecked || rendering) return@addOnButtonCheckedListener
            val mode = when (checkedId) {
                R.id.btnThemeDark -> ThemeMode.DARK
                R.id.btnThemeLight -> ThemeMode.LIGHT
                R.id.btnThemePaper -> ThemeMode.PAPER
                else -> return@addOnButtonCheckedListener
            }
            if (mode == current.theme) return@addOnButtonCheckedListener
            lifecycleScope.launch {
                val updated = runCatching { repo.updateSettings { it.copy(theme = mode) } }
                    .getOrNull() ?: return@launch
                current = updated
                appliedTheme = updated.theme
                recreate()
            }
        }
    }

    private fun bindLanguage() {
        binding.tgLang.addOnButtonCheckedListener { _, checkedId, isChecked ->
            if (!isChecked || rendering) return@addOnButtonCheckedListener
            val mode = when (checkedId) {
                R.id.btnLangAuto -> LangMode.AUTO
                R.id.btnLangZh -> LangMode.ZH
                R.id.btnLangEn -> LangMode.EN
                R.id.btnLangJa -> LangMode.JA
                else -> return@addOnButtonCheckedListener
            }
            if (mode == current.lang) return@addOnButtonCheckedListener
            lifecycleScope.launch {
                val updated = runCatching { repo.updateSettings { it.copy(lang = mode) } }
                    .getOrNull() ?: return@launch
                current = updated
                appliedLang = updated.lang
                recreate()
            }
        }
    }

    /* ───────────────────────────── sync options ───────────────────────────── */

    private fun bindDropdowns() {
        binding.etInterval.setOnItemClickListener { _, _, position, _ ->
            val value = intervalValues.getOrElse(position) { 15 }
            persist { it.copy(syncIntervalMin = value) }
        }
        binding.etPullDays.setOnItemClickListener { _, _, position, _ ->
            val value = pullDayValues.getOrElse(position) { 30 }
            persist { it.copy(pullDays = value) }
        }
        binding.etKeepDays.setOnItemClickListener { _, _, position, _ ->
            val value = keepDayValues.getOrElse(position) { 0 }
            persist { it.copy(keepDays = value) }
        }
    }

    private fun bindSwitches() {
        binding.swSyncOnOpen.setOnCheckedChangeListener { _, checked ->
            if (rendering) return@setOnCheckedChangeListener
            persist { it.copy(syncOnOpen = checked) }
        }
        binding.swNotify.setOnCheckedChangeListener { _, checked ->
            if (rendering) return@setOnCheckedChangeListener
            if (checked && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !hasNotificationPermission()) {
                // Ask first, then follow the answer; the switch flips back on deny.
                rendering = true
                binding.swNotify.isChecked = false
                rendering = false
                notifyPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
                return@setOnCheckedChangeListener
            }
            persist { it.copy(notifyNew = checked) }
        }
    }

    private fun hasNotificationPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED

    private fun persist(transform: (Settings) -> Settings) {
        lifecycleScope.launch { runCatching { repo.updateSettings(transform) } }
    }

    private fun renderSettings(settings: Settings) {
        rendering = true
        try {
            val themeId = when (settings.theme) {
                ThemeMode.DARK -> R.id.btnThemeDark
                ThemeMode.LIGHT -> R.id.btnThemeLight
                ThemeMode.PAPER -> R.id.btnThemePaper
            }
            if (binding.tgTheme.checkedButtonId != themeId) binding.tgTheme.check(themeId)

            val langId = when (settings.lang) {
                LangMode.AUTO -> R.id.btnLangAuto
                LangMode.ZH -> R.id.btnLangZh
                LangMode.EN -> R.id.btnLangEn
                LangMode.JA -> R.id.btnLangJa
            }
            if (binding.tgLang.checkedButtonId != langId) binding.tgLang.check(langId)

            binding.swSyncOnOpen.isChecked = settings.syncOnOpen
            binding.swNotify.isChecked = settings.notifyNew

            applyInterval(settings.syncIntervalMin)
            applyPullDays(settings.pullDays)
            applyKeepDays(settings.keepDays)
        } finally {
            rendering = false
        }
    }

    private fun intervalLabel(value: Int): String =
        if (value <= 0) getString(R.string.interval_off) else getString(R.string.minutes_value, value)

    private fun dayLabel(value: Int): String =
        if (value <= 0) getString(R.string.keep_forever) else getString(R.string.days_value, value)

    private fun applyInterval(value: Int) {
        val labels = intervalValues.map { intervalLabel(it) }
        binding.etInterval.setSimpleItems(labels.toTypedArray())
        val index = intervalValues.indexOf(value).let { if (it < 0) 1 else it }
        binding.etInterval.setText(labels[index], false)
    }

    private fun applyPullDays(value: Int) {
        val labels = pullDayValues.map { getString(R.string.days_value, it) }
        binding.etPullDays.setSimpleItems(labels.toTypedArray())
        val index = pullDayValues.indexOf(value).let { if (it < 0) pullDayValues.lastIndex else it }
        binding.etPullDays.setText(labels[index], false)
    }

    private fun applyKeepDays(value: Int) {
        val labels = keepDayValues.map { dayLabel(it) }
        binding.etKeepDays.setSimpleItems(labels.toTypedArray())
        val index = keepDayValues.indexOf(value).let { if (it < 0) 0 else it }
        binding.etKeepDays.setText(labels[index], false)
    }

    /* ───────────────────────────── data ───────────────────────────── */

    private fun renderStats(messages: List<SmsMessage>, phones: List<PhoneDevice>) {
        val total = messages.count { it.type != "draft" }
        val unread = messages.count { MsgLogic.isUnread(it) }
        val latest = phones.map { it.lastSyncAt }.maxOrNull() ?: 0L
        val format = java.text.NumberFormat.getIntegerInstance()
        binding.tvStatMessages.text = format.format(total.toLong())
        binding.tvStatUnread.text = format.format(unread.toLong())
        binding.tvStatSync.text = agoText(latest, System.currentTimeMillis())
    }

    private fun exportCsv(androidUri: android.net.Uri) {
        lifecycleScope.launch {
            try {
                val csv = repo.renderCsv(null, null)
                CsvExport.write(this@SettingsActivity, androidUri, csv)
                Render.toast(this@SettingsActivity, getString(R.string.export_done, CsvExport.rowCount(csv)))
            } catch (t: Throwable) {
                Render.toast(
                    this@SettingsActivity,
                    getString(R.string.export_failed, Render.errorText(t)),
                )
            }
        }
    }

    private fun confirmClear() {
        MaterialAlertDialogBuilder(this)
            .setTitle(R.string.clear_confirm_title)
            .setMessage(R.string.clear_confirm_msg)
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.confirm) { _, _ ->
                lifecycleScope.launch {
                    runCatching { repo.clearMessages(null) }
                    Render.toast(this@SettingsActivity, getString(R.string.cleared))
                }
            }
            .show()
    }

    companion object {
        fun intent(context: Context): android.content.Intent =
            android.content.Intent(context, SettingsActivity::class.java)
    }
}
