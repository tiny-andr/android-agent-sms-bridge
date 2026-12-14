package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.text.InputFilter
import android.view.View
import android.view.inputmethod.EditorInfo
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import com.tinyandr.smsbridge.client.AppContainer
import com.tinyandr.smsbridge.client.AppRepository
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.client.databinding.ActivityPairBinding
import com.tinyandr.smsbridge.client.model.LangMode
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.ThemeMode
import com.tinyandr.smsbridge.client.net.BridgeException
import kotlinx.coroutines.launch
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import javax.net.ssl.SSLException

/**
 * Two ways in: a 6-digit pairing code, or credentials copied from another
 * machine. "Test connection" runs the unsigned TOFU probe and shows the
 * certificate fingerprint the user can compare with the phone.
 */
class PairActivity : AppCompatActivity() {

    private lateinit var binding: ActivityPairBinding
    private lateinit var repo: AppRepository

    private var repairId: String? = null
    private var repairDevice: PhoneDevice? = null
    private var importing = false
    private var busy = false
    private var appliedTheme: ThemeMode = ThemeMode.DARK
    private var appliedLang: LangMode = LangMode.AUTO

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(LocaleHelper.wrap(newBase, LocaleHelper.current(newBase)))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        appliedTheme = ThemeManager.current(this)
        setTheme(ThemeManager.themeRes(appliedTheme))
        appliedLang = LocaleHelper.current(this)
        super.onCreate(savedInstanceState)

        binding = ActivityPairBinding.inflate(layoutInflater)
        setContentView(binding.root)
        applySystemBarPadding(binding.root)

        repo = AppContainer.repository(this)
        repairId = intent.getStringExtra(EXTRA_PHONE_ID)
        repairDevice = repairId?.let { id -> repo.phones.value.firstOrNull { it.id == id } }

        // Only prefill when the address is actually known (re-pair / an existing
        // server). A fresh pair starts empty so a sample value never looks saved.
        val seedUrl = repairDevice?.url?.ifEmpty { null }
            ?: repo.phones.value.firstOrNull()?.url?.ifEmpty { null }
        if (!seedUrl.isNullOrEmpty()) {
            // The scheme is a fixed prefix on the field; only host:port is typed.
            val hostPort = seedUrl
                .replaceFirst(Regex("^https?://", RegexOption.IGNORE_CASE), "")
                .trimEnd('/')
            binding.etUrl.setText(hostPort)
            binding.etImportUrl.setText(hostPort)
        }
        repairDevice?.let { binding.etName.setText(it.name) }

        binding.btnBack.setOnClickListener { finish() }
        binding.btnTest.setOnClickListener { probe() }
        binding.btnSubmit.setOnClickListener { submit() }
        binding.tvFingerprint.setOnLongClickListener {
            copyFingerprint()
            true
        }
        binding.etCode.filters = arrayOf(digitsOnly, InputFilter.LengthFilter(6))
        binding.etCode.setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_DONE) {
                submit()
                true
            } else {
                false
            }
        }

        binding.tgMode.addOnButtonCheckedListener { _, checkedId, isChecked ->
            if (!isChecked || repairId != null) return@addOnButtonCheckedListener
            switchPane(checkedId == R.id.btnTabCode)
        }
        binding.tgMode.check(R.id.btnTabCode)

        applyMode()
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

    /* ───────────────────────────── mode ───────────────────────────── */

    private fun applyMode() {
        val repairing = repairId != null
        binding.tgMode.visibility = if (repairing) View.GONE else View.VISIBLE
        binding.tvTitle.setText(if (repairing) R.string.pair_repair_title else R.string.pair_title)
        binding.tvSubtitle.text = if (repairing) {
            getString(R.string.pair_repair_subtitle, repairDevice?.name.orEmpty())
        } else {
            getString(R.string.pair_subtitle)
        }
        if (repairing) {
            importing = false
            binding.paneCode.visibility = View.VISIBLE
            binding.paneImport.visibility = View.GONE
            binding.etName.isEnabled = false
            binding.tilName.helperText = getString(R.string.pair_name_locked)
            binding.tvRepairNote.visibility = View.VISIBLE
            updateSubmitLabel()
        } else {
            binding.tvRepairNote.visibility = View.GONE
            switchPane(true)
        }
    }

    private fun switchPane(code: Boolean) {
        importing = !code
        binding.paneCode.visibility = if (code) View.VISIBLE else View.GONE
        binding.paneImport.visibility = if (code) View.GONE else View.VISIBLE
        updateSubmitLabel()
    }

    private fun updateSubmitLabel() {
        binding.btnSubmit.setText(
            when {
                busy -> R.string.pair_working
                importing -> R.string.pair_import_submit
                else -> R.string.pair_submit
            },
        )
    }

    private fun setBusy(value: Boolean) {
        busy = value
        binding.btnSubmit.isEnabled = !value
        binding.btnTest.isEnabled = !value
        binding.progress.visibility = if (value) View.VISIBLE else View.GONE
        updateSubmitLabel()
    }

    private fun showError(message: String?) {
        binding.tvError.visibility = if (message.isNullOrEmpty()) View.GONE else View.VISIBLE
        binding.tvError.text = message.orEmpty()
    }

    /* ───────────────────────────── test ───────────────────────────── */

    private fun probe() {
        if (busy) return
        val raw = urlField()
        if (raw.isBlank()) {
            showError(getString(R.string.pair_err_url_empty))
            return
        }
        val url = normalizedUrl(raw)
        if (url == null) {
            showError(getString(R.string.pair_err_url))
            return
        }
        showError(null)
        setBusy(true)
        binding.tvFingerprint.visibility = View.GONE
        binding.tvProbe.visibility = View.VISIBLE
        binding.tvProbe.setTextColor(Render.themeColor(this, R.attr.textSecondary))
        binding.tvProbe.text = getString(R.string.pair_testing)

        lifecycleScope.launch {
            try {
                val result = repo.probe(url)
                val health = result.health
                val unknown = getString(R.string.not_available)
                binding.tvProbe.setTextColor(Render.themeColor(this@PairActivity, R.attr.successText))
                binding.tvProbe.text = getString(
                    R.string.pair_probe_ok,
                    health.model.ifEmpty { unknown },
                    health.android.ifEmpty { unknown },
                    health.battery.coerceAtLeast(0),
                    health.pairedClients,
                )
                binding.tvFingerprint.visibility = View.VISIBLE
                binding.tvFingerprint.text = getString(
                    R.string.pair_fingerprint,
                    result.prettyFingerprint.ifEmpty { result.fingerprint },
                )
                if (health.model.isNotEmpty()) {
                    if (!importing && binding.etName.text.isNullOrBlank()) binding.etName.setText(health.model)
                    if (importing && binding.etImportName.text.isNullOrBlank()) {
                        binding.etImportName.setText(health.model)
                    }
                }
            } catch (t: Throwable) {
                binding.tvProbe.visibility = View.GONE
                showError(readableError(t))
            } finally {
                setBusy(false)
            }
        }
    }

    private fun copyFingerprint() {
        val text = binding.tvFingerprint.text?.toString().orEmpty()
        if (text.isEmpty()) return
        Render.copy(this, getString(R.string.pair_fingerprint, ""), text)
        Render.toast(this, getString(R.string.pair_fingerprint_copied))
    }

    /* ───────────────────────────── submit ───────────────────────────── */

    private fun submit() {
        if (busy) return
        if (importing) submitImport() else submitCode()
    }

    private fun submitCode() {
        val typedUrl = binding.etUrl.text?.toString().orEmpty()
        if (typedUrl.isBlank()) {
            showError(getString(R.string.pair_err_url_empty))
            return
        }
        val url = normalizedUrl(typedUrl)
        if (url == null) {
            showError(getString(R.string.pair_err_url))
            return
        }
        val typedName = binding.etName.text?.toString()?.trim().orEmpty()
        val name = if (repairId != null) repairDevice?.name.orEmpty() else typedName
        if (name.isEmpty()) {
            showError(getString(R.string.pair_err_name))
            return
        }
        val code = binding.etCode.text?.toString()?.trim().orEmpty()
        if (code.length != 6) {
            showError(getString(R.string.pair_err_code_len))
            return
        }
        showError(null)
        setBusy(true)
        lifecycleScope.launch {
            try {
                val phone = repo.pair(name, url, code, repairId)
                paired(phone, imported = false)
            } catch (t: Throwable) {
                showError(readableError(t))
                setBusy(false)
            }
        }
    }

    private fun submitImport() {
        val typedUrl = binding.etImportUrl.text?.toString().orEmpty()
        if (typedUrl.isBlank()) {
            showError(getString(R.string.pair_err_url_empty))
            return
        }
        val url = normalizedUrl(typedUrl)
        if (url == null) {
            showError(getString(R.string.pair_err_url))
            return
        }
        val name = binding.etImportName.text?.toString()?.trim().orEmpty()
        if (name.isEmpty()) {
            showError(getString(R.string.pair_err_name))
            return
        }
        val clientId = binding.etImportClient.text?.toString()?.trim().orEmpty()
        val token = binding.etImportToken.text?.toString()?.trim().orEmpty()
        if (clientId.isEmpty() || token.isEmpty()) {
            showError(getString(R.string.pair_err_creds))
            return
        }
        showError(null)
        setBusy(true)
        lifecycleScope.launch {
            try {
                val phone = repo.importCredentials(name, url, clientId, token)
                paired(phone, imported = true)
            } catch (t: Throwable) {
                showError(readableError(t))
                setBusy(false)
            }
        }
    }

    private fun paired(phone: PhoneDevice, imported: Boolean) {
        Render.toast(
            this,
            getString(if (imported) R.string.pair_import_success else R.string.pair_success, phone.name),
        )
        setResult(RESULT_OK)
        finish()
    }

    /* ───────────────────────────── helpers ───────────────────────────── */

    private fun urlField(): String =
        if (importing) binding.etImportUrl.text?.toString().orEmpty() else binding.etUrl.text?.toString().orEmpty()

    /**
     * The reader refuses cleartext (manifest `usesCleartextTraffic=false`), so a
     * bare host is upgraded to https and `http://` is rejected outright.
     */
    private fun normalizedUrl(raw: String?): String? {
        var url = raw?.trim().orEmpty()
        if (url.isEmpty()) return null
        if (url.startsWith("http://", ignoreCase = true)) return null
        // The field shows a fixed https:// prefix; tolerate a pasted scheme too.
        url = url.replaceFirst(Regex("^https://", RegexOption.IGNORE_CASE), "")
        if (url.isEmpty()) return null
        return "https://" + url.trimEnd('/')
    }

    private fun readableError(t: Throwable): String {
        val bridge = t as? BridgeException
        val code = bridge?.code?.lowercase().orEmpty()
        val text = "$code ${t.message.orEmpty().lowercase()}"
        return when {
            bridge != null && bridge.isUnauthorized -> getString(R.string.pair_err_auth)
            t is SSLException -> getString(R.string.pair_err_cert)
            text.contains("cert") &&
                (text.contains("chang") || text.contains("mismatch") || text.contains("pin")) ->
                getString(R.string.pair_err_cert)
            text.contains("expired") || text.contains("bad_code") || text.contains("invalid_code") ||
                text.contains("wrong code") || text.contains("code_not_found") ->
                getString(R.string.pair_err_bad_code)
            t is SocketTimeoutException || text.contains("timeout") || text.contains("timed out") ->
                getString(R.string.pair_err_timeout)
            t is UnknownHostException || t is ConnectException || t is NoRouteToHostException ->
                getString(R.string.pair_err_unreachable)
            text.contains("refused") || text.contains("unreachable") || text.contains("failed to connect") ->
                getString(R.string.pair_err_unreachable)
            else -> getString(R.string.pair_err_unknown, Render.errorText(t))
        }
    }

    companion object {
        private const val EXTRA_PHONE_ID = "extra_phone_id"
        private val digitsOnly = InputFilter { source, start, end, _, _, _ ->
            val kept = source.subSequence(start, end).filter { it.isDigit() }
            if (kept.length == end - start) null else kept
        }

        fun intent(context: Context, phoneId: String?): Intent =
            Intent(context, PairActivity::class.java).putExtra(EXTRA_PHONE_ID, phoneId)
    }
}
