package com.tinyandr.smsbridge.updater

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import androidx.core.content.FileProvider
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Static-manifest updater shared by the Android server and reader apps. It has
 * the same behaviour as the Windows client's updater:
 *
 *  - read `releases/latest/download/latest.json` (not the GitHub REST API),
 *    every launch, with no persistent throttle;
 *  - read only this app's own entry ([AndroidApp.entryKey]) and require the
 *    APK name to equal the exact canonical release asset name derived from
 *    the shared identity and the entry's version;
 *  - fail closed when the entry has no usable SHA-256 or size;
 *  - download from GitHub first, then the mainland mirrors, and verify both
 *    the exact size and SHA-256 before handing the APK to the installer.
 */
class UpdateManager(
    private val context: Context,
    private val currentVersion: String,
    private val app: AndroidApp,
) {
    private fun dir(): File = File(context.filesDir, "updates").apply { mkdirs() }

    /** Query the static manifest. Never throttled: call once per app launch. */
    fun check(): UpdateOutcome {
        return try {
            val body = http(UpdateManifest.URL, 8000)
            UpdateManifest.parse(body, currentVersion, app)
        } catch (t: Throwable) {
            Log.w(TAG, "check failed: ${t.message}")
            UpdateOutcome(null, t.message ?: "检查更新失败")
        }
    }

    /** Downloads [asset], trying every mirror in turn. Returns the verified file. */
    fun download(asset: UpdateAsset, onProgress: (Int, Int) -> Unit): File {
        val target = File(dir(), "update.apk")
        // Fail closed before touching the network.
        if (!asset.isVerifiable()) {
            throw IllegalStateException(UpdateManifest.missingDigestMessage(asset.name))
        }
        if (asset.size <= 0L) {
            throw IllegalStateException(UpdateManifest.missingSizeMessage(asset.name))
        }
        var lastError: Throwable? = null
        for (prefix in SOURCES) {
            val url = prefix + asset.url
            try {
                if (target.exists()) target.delete()
                val conn = (URL(url).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8000
                    readTimeout = 15000
                    instanceFollowRedirects = true
                    setRequestProperty("User-Agent", UA)
                }
                if (conn.responseCode !in 200..299) {
                    throw IllegalStateException("HTTP ${conn.responseCode}")
                }
                val total = conn.contentLengthLong.takeIf { it > 0 } ?: asset.size
                conn.inputStream.use { input ->
                    target.outputStream().use { output ->
                        val buf = ByteArray(64 * 1024)
                        var done = 0L
                        while (true) {
                            val n = input.read(buf)
                            if (n <= 0) break
                            output.write(buf, 0, n)
                            done += n
                            onProgress((done / 1024).toInt(), (total / 1024).toInt())
                        }
                    }
                }
                if (target.length() != asset.size) {
                    throw IllegalStateException("大小不符 ${target.length()}/${asset.size}")
                }
                if (!asset.isVerifiable()) {
                    throw IllegalStateException(UpdateManifest.missingDigestMessage(asset.name))
                }
                if (!sha256(target).equals(asset.sha256, ignoreCase = true)) {
                    throw IllegalStateException("SHA-256 不匹配")
                }
                return target
            } catch (t: Throwable) {
                Log.w(TAG, "download via ${prefix.ifEmpty { "github" }} failed: ${t.message}")
                lastError = t
                runCatching { if (target.exists()) target.delete() }
            }
        }
        throw IllegalStateException(lastError?.message ?: "下载失败")
    }

    fun canInstall(): Boolean =
        context.packageManager.canRequestPackageInstalls()

    /** Opens the system installer. The user still has to tap "install" (no root). */
    fun install(file: File) {
        val uri: Uri = FileProvider.getUriForFile(
            context, "${context.packageName}.fileprovider", file
        )
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }

    fun clear() {
        dir().listFiles()?.forEach { it.delete() }
    }

    private fun http(url: String, timeout: Int): String {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = timeout
            readTimeout = timeout
            setRequestProperty("User-Agent", UA)
            setRequestProperty("Accept", "application/json")
        }
        return try {
            if (conn.responseCode !in 200..299) throw IllegalStateException("HTTP ${conn.responseCode}")
            conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }

    private fun sha256(file: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    companion object {
        private const val TAG = "UpdateManager"
        private const val UA = "SmsBridge-Android"

        /** Empty prefix = GitHub direct; the rest are public mainland mirrors. */
        private val SOURCES = listOf(
            "",
            "https://ghfast.top/",
            "https://gh-proxy.com/",
            "https://ghproxy.net/",
            "https://ghproxy.site/"
        )
    }
}
