package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.widget.PopupMenu
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import androidx.recyclerview.widget.LinearLayoutManager
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.AppRepository
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.ActivityThreadBinding
import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.ThemeMode
import kotlinx.coroutines.launch
import java.time.LocalDate

/**
 * One conversation: day separators, incoming bubbles on the left, sent bubbles
 * on the right, multi-SIM footnotes. Opening the screen marks the thread seen.
 */
class ThreadActivity : AppCompatActivity() {

    private lateinit var binding: ActivityThreadBinding
    private lateinit var repo: AppRepository
    private val adapter = MessageAdapter()

    private var address: String = ""
    private var phoneId: String? = null
    private var messages: List<SmsMessage> = emptyList()
    private var simNumbers: Map<Int, String> = emptyMap()
    private var appliedTheme: ThemeMode = ThemeMode.DARK
    private var appliedLang: LangMode = LangMode.AUTO

    private val csvLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("text/csv"),
    ) { uri -> if (uri != null) writeCsv(uri) }

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(LocaleHelper.wrap(newBase, LocaleHelper.current(newBase)))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        appliedTheme = ThemeManager.current(this)
        setTheme(ThemeManager.themeRes(appliedTheme))
        appliedLang = LocaleHelper.current(this)
        super.onCreate(savedInstanceState)

        binding = ActivityThreadBinding.inflate(layoutInflater)
        setContentView(binding.root)
        applySystemBarPadding(binding.root)

        address = intent.getStringExtra(EXTRA_ADDRESS).orEmpty()
        phoneId = intent.getStringExtra(EXTRA_PHONE_ID)
        repo = AppContainer.repository(this)

        binding.rvMessages.layoutManager = LinearLayoutManager(this)
        binding.rvMessages.adapter = adapter
        binding.btnBack.setOnClickListener { finish() }
        binding.btnMore.setOnClickListener { showOverflow() }
        binding.btnMore.isEnabled = false

        binding.tvTitle.text = addressText(address)
        binding.tvAvatar.text = PhoneFmt.initials(address)
        binding.tvAvatar.background = Render.avatarBackground(this)

        loadThread()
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

    private fun loadThread() {
        lifecycleScope.launch {
            val loaded = runCatching { repo.thread(phoneId, address) }.getOrNull().orEmpty()
            messages = loaded.sortedWith(compareBy({ it.date }, { it.id }))
            render()
            // Local-only: the phone is read-only, so `seen` never leaves this app.
            runCatching { repo.markSeen(phoneId, address) }
        }
    }

    private fun render() {
        val now = System.currentTimeMillis()
        if (messages.isEmpty()) {
            binding.emptyState.visibility = View.VISIBLE
            binding.rvMessages.visibility = View.INVISIBLE
            binding.llChips.removeAllViews()
            return
        }
        binding.emptyState.visibility = View.GONE
        binding.rvMessages.visibility = View.VISIBLE

        val simKeys = messages.map { MsgLogic.simKey(it) }.filter { it.isNotEmpty() }.distinct()
        val last = messages.last()
        val healthSims = repo.phones.value
            .firstOrNull { it.id == last.phoneId }?.health?.sims.orEmpty()
        simNumbers = HashMap<Int, String>().apply {
            healthSims.forEach { if (it.number.isNotEmpty()) put(it.slot, it.number) }
            messages.forEach { m ->
                if (m.slot >= 0 && m.simNumber.isNotEmpty() && !containsKey(m.slot)) {
                    put(m.slot, m.simNumber)
                }
            }
        }

        adapter.multiSim = simKeys.size > 1
        adapter.simNumbers = simNumbers
        adapter.now = now
        adapter.submitList(buildRows())
        binding.btnMore.isEnabled = true

        renderHeaderChips(now, simKeys, last)
        binding.rvMessages.post {
            if (adapter.itemCount > 0) binding.rvMessages.scrollToPosition(adapter.itemCount - 1)
        }
    }

    private fun buildRows(): List<ThreadRow> {
        val rows = ArrayList<ThreadRow>(messages.size + 8)
        var lastDay: LocalDate? = null
        for (m in messages) {
            val day = TimeFmt.localDate(m.date)
            if (day != lastDay) {
                rows.add(ThreadRow.Day(m.date))
                lastDay = day
            }
            rows.add(ThreadRow.Msg(m))
        }
        return rows
    }

    private fun renderHeaderChips(now: Long, simKeys: List<String>, last: SmsMessage) {
        val chips = ArrayList<String>(4)
        val phone = repo.phones.value.firstOrNull { it.id == last.phoneId }
        if (phone != null) chips.add(phone.name.ifEmpty { phone.url })
        if (last.carrier.isNotEmpty()) chips.add(last.carrier)

        when {
            simKeys.size == 1 -> {
                val msg = messages.firstOrNull { MsgLogic.simKey(it).isNotEmpty() }
                if (msg != null) {
                    val number = msg.simNumber.ifEmpty { simNumbers[msg.slot] ?: "" }
                    val label = simLabelText(msg.slot, number)
                    if (label.isNotEmpty()) {
                        chips.add(if (number.isEmpty()) label else joinMeta(label, PhoneFmt.fmtPhone(number)))
                    }
                }
            }
            simKeys.size > 1 -> chips.add(getString(R.string.conv_sims, simKeys.size))
        }
        chips.add(getString(R.string.thread_meta, messages.size, agoText(last.date, now)))
        Render.fillChipRow(binding.llChips, chips)
    }

    private fun showOverflow() {
        val popup = PopupMenu(this, binding.btnMore)
        popup.menuInflater.inflate(R.menu.menu_thread, popup.menu)
        popup.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                R.id.action_copy_number -> {
                    Render.copy(this, addressText(address), address)
                    Render.toast(this, getString(R.string.thread_copied))
                }
                R.id.action_export_thread -> {
                    if (messages.isEmpty()) {
                        Render.toast(this, getString(R.string.empty_view_title))
                    } else {
                        csvLauncher.launch(CsvExport.fileName("thread"))
                    }
                }
                else -> return@setOnMenuItemClickListener false
            }
            true
        }
        popup.show()
    }

    private fun writeCsv(uri: Uri) {
        lifecycleScope.launch {
            try {
                val csv = repo.renderCsv(phoneId, address)
                CsvExport.write(this@ThreadActivity, uri, csv)
                Render.toast(this@ThreadActivity, getString(R.string.export_done, CsvExport.rowCount(csv)))
            } catch (t: Throwable) {
                Render.toast(
                    this@ThreadActivity,
                    getString(R.string.export_failed, Render.errorText(t)),
                )
            }
        }
    }

    companion object {
        private const val EXTRA_ADDRESS = "extra_address"
        private const val EXTRA_PHONE_ID = "extra_phone_id"

        fun intent(context: Context, address: String, phoneId: String?): Intent =
            Intent(context, ThreadActivity::class.java)
                .putExtra(EXTRA_ADDRESS, address)
                .putExtra(EXTRA_PHONE_ID, phoneId)
    }
}
