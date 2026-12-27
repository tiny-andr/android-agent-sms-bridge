package com.tinyandr.smsbridge.client.ui

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.appcompat.app.AppCompatActivity
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.tinyandr.smsbridge.client.BuildConfig
import com.tinyandr.smsbridge.client.R
import com.tinyandr.smsbridge.updater.AndroidApp
import com.tinyandr.smsbridge.updater.UpdateManager
import com.tinyandr.smsbridge.updater.UpdateRelease

/**
 * Reader-app update prompt. Same updater core as the server APK and Windows
 * client: the check runs on every launch, the download is verified against the
 * manifest's size and SHA-256, then handed to the system installer.
 */
class UpdateUi(private val activity: AppCompatActivity) {

    private val manager = UpdateManager(
        activity,
        BuildConfig.VERSION_NAME,
        AndroidApp.CLIENT
    )
    private var checking = false
    private var promptOpen = false

    /** [silent] startup checks stay quiet on errors/up-to-date; manual checks report both. */
    fun check(silent: Boolean) {
        if (checking || promptOpen) return
        checking = true
        Thread {
            val outcome = manager.check()
            activity.runOnUiThread {
                checking = false
                if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
                val release = outcome.release
                if (release != null) {
                    showAvailable(release)
                } else if (!silent) {
                    Render.toast(
                        activity,
                        outcome.error ?: activity.getString(R.string.update_latest)
                    )
                }
            }
        }.start()
    }

    private fun showAvailable(release: UpdateRelease) {
        val notes = release.notes.trim()
        val message = notes.ifEmpty {
            activity.getString(
                R.string.update_size,
                (release.asset.size / 1024 / 1024).toInt().coerceAtLeast(1)
            )
        }
        promptOpen = true
        MaterialAlertDialogBuilder(activity)
            .setTitle(activity.getString(R.string.update_found, release.version))
            .setMessage(message)
            .setNegativeButton(R.string.update_later, null)
            .setPositiveButton(R.string.update_action) { _, _ -> startDownload(release) }
            .setOnDismissListener { promptOpen = false }
            .show()
    }

    private fun startDownload(release: UpdateRelease) {
        if (checking) return
        if (!manager.canInstall()) {
            Render.toast(activity, activity.getString(R.string.update_allow_install))
            runCatching {
                activity.startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${activity.packageName}")
                    )
                )
            }
            return
        }
        checking = true
        val progress = MaterialAlertDialogBuilder(activity)
            .setTitle(activity.getString(R.string.update_found, release.version))
            .setMessage(activity.getString(R.string.update_downloading, 0))
            .setCancelable(false)
            .show()
        Thread {
            try {
                val file = manager.download(release.asset) { done, total ->
                    activity.runOnUiThread {
                        if (!activity.isFinishing && !activity.isDestroyed) {
                            val text = if (total > 0) {
                                activity.getString(
                                    R.string.update_downloading,
                                    (done * 100 / total).coerceIn(0, 100)
                                )
                            } else {
                                activity.getString(R.string.update_downloaded_kb, done)
                            }
                            progress.setMessage(text)
                        }
                    }
                }
                activity.runOnUiThread {
                    checking = false
                    if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
                    progress.dismiss()
                    Render.toast(activity, activity.getString(R.string.update_opening_installer))
                    runCatching { manager.install(file) }.onFailure {
                        Render.toast(
                            activity,
                            activity.getString(R.string.update_failed, Render.errorText(it))
                        )
                    }
                }
            } catch (t: Throwable) {
                activity.runOnUiThread {
                    checking = false
                    if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
                    progress.dismiss()
                    showFailed(release, t)
                }
            }
        }.start()
    }

    private fun showFailed(release: UpdateRelease, error: Throwable) {
        promptOpen = true
        MaterialAlertDialogBuilder(activity)
            .setMessage(activity.getString(R.string.update_failed, Render.errorText(error)))
            .setNegativeButton(R.string.cancel, null)
            .setPositiveButton(R.string.update_retry) { _, _ -> startDownload(release) }
            .setOnDismissListener { promptOpen = false }
            .show()
    }
}
