package com.tinyandr.smsbridge.updater

import org.json.JSONObject
import java.net.URL

/** One installable package described by a `latest.json` entry. */
data class UpdateAsset(
    val name: String,
    val size: Long,
    val sha256: String,
    val url: String,
) {
    /**
     * A usable digest is exactly 64 hex digits (the optional `sha256:` prefix
     * is stripped while parsing). Anything else leaves nothing to verify the
     * downloaded bytes against.
     */
    fun isVerifiable(): Boolean =
        sha256.length == 64 && sha256.all { it.isDigit() || it in 'a'..'f' || it in 'A'..'F' }
}

data class UpdateRelease(
    val version: String,
    val notes: String,
    val asset: UpdateAsset,
)

data class UpdateOutcome(
    val release: UpdateRelease?,
    val error: String?,
)

/**
 * Pure manifest parsing shared by both Android apps. No Android imports here,
 * so the JVM unit tests exercise the exact code that runs on the phones.
 */
object UpdateManifest {
    const val URL =
        "https://github.com/tiny-andr/android-agent-sms-bridge/releases/latest/download/latest.json"
    const val RELEASES_PAGE =
        "https://github.com/tiny-andr/android-agent-sms-bridge/releases"
    private const val RELEASE_DOWNLOAD_PREFIX =
        "/tiny-andr/android-agent-sms-bridge/releases/download/"

    fun missingDigestMessage(version: String): String =
        "已暂缓更新到 $version：该版本没有发布 SHA-256 摘要，无法确认下载内容未被替换。请到 $RELEASES_PAGE 手动下载。"

    fun missingSizeMessage(version: String): String =
        "已暂缓更新到 $version：该版本没有发布安装包大小，无法确认下载完整。请到 $RELEASES_PAGE 手动下载。"

    /**
     * Parse the static manifest and return the entry for [app] when it is
     * newer than [currentVersion]. Returns `UpdateOutcome(null, null)` when the
     * installed version is already current.
     *
     * The manifest names a release-channel artifact by its full canonical name
     * (`<product>-v<entryVersion>-<platform>-<architecture>.<extension>`),
     * derived from the shared identity in [AndroidApp]. [currentVersion] is
     * the installed build's version name and may carry the debug build's
     * `-debug` suffix; the asset name always comes from the manifest entry's
     * plain numeric release version.
     */
    fun parse(
        text: String,
        currentVersion: String,
        app: AndroidApp,
    ): UpdateOutcome {
        val json = try {
            JSONObject(text)
        } catch (t: Throwable) {
            return UpdateOutcome(null, "更新清单不是有效 JSON")
        }
        val entryKey = app.entryKey
        val entry = json.optJSONObject(entryKey)
            ?: return UpdateOutcome(null, "更新清单缺少 $entryKey 条目")
        val version = if (entry.has("version") && !entry.isNull("version")) {
            entry.optString("version").trim()
        } else {
            ""
        }.removePrefix("v")
        if (version.isEmpty()) return UpdateOutcome(null, "发布信息不完整")
        if (!isReleaseVersion(version)) {
            return UpdateOutcome(null, "更新清单的版本号不是发布版数字格式")
        }
        // Exact, case-sensitive match against the only name this app's
        // release channel can publish for that version. Legacy names,
        // misses such as a missing `v` or architecture, toolchain aliases,
        // debug-suffixed assets and another version's asset are all refused.
        val expectedName = app.assetName(version)
        val name = entry.optString("name")
        if (name != expectedName) {
            return UpdateOutcome(null, "更新清单的 APK 名称不合法")
        }
        val url = entry.optString("url").trim()
        if (!isReleaseDownloadUrl(url, expectedName)) {
            return UpdateOutcome(null, "更新清单的 APK 地址不合法")
        }
        if (compareVersions(version, currentVersion) <= 0) {
            return UpdateOutcome(null, null)
        }

        val rawDigest = entry.optString("sha256").trim()
        val digest = rawDigest.removePrefix("sha256:")
        val asset = UpdateAsset(
            name = name,
            size = entry.optLong("size", 0L),
            sha256 = digest,
            url = url,
        )
        if (!asset.isVerifiable()) {
            return UpdateOutcome(null, missingDigestMessage(version))
        }
        if (asset.size <= 0L) {
            return UpdateOutcome(null, missingSizeMessage(version))
        }
        val entryNotes = entry.optString("notes", "").trim()
        val notes = entryNotes.ifEmpty { json.optString("notes", "").trim() }
        return UpdateOutcome(UpdateRelease(version, notes, asset), null)
    }

    /** Dotted numeric compare, missing parts are 0; returns 1 when a > b. */
    fun compareVersions(a: String, b: String): Int {
        val pa = a.split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val pb = b.split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        for (i in 0 until maxOf(pa.size, pb.size)) {
            val x = pa.getOrElse(i) { 0 }
            val y = pb.getOrElse(i) { 0 }
            if (x != y) return x.compareTo(y)
        }
        return 0
    }

    /**
     * Release versions used in artifact names are exactly three numeric
     * groups (x.y.z). Debug builds append `-debug` to the *installed*
     * versionName, never to a published asset, so prerelease/build-suffixed
     * or otherwise decorated manifest versions are not release assets.
     */
    private fun isReleaseVersion(version: String): Boolean =
        version.matches(Regex("[0-9]+\\.[0-9]+\\.[0-9]+"))

    private fun isReleaseDownloadUrl(url: String, expectedName: String): Boolean {
        return try {
            val u = URL(url)
            u.protocol.equals("https", ignoreCase = true) &&
                u.host.equals("github.com", ignoreCase = true) &&
                (u.port == -1 || u.port == 443) &&
                u.userInfo == null &&
                u.path.startsWith(RELEASE_DOWNLOAD_PREFIX) &&
                u.path.length > RELEASE_DOWNLOAD_PREFIX.length &&
                u.path.endsWith("/$expectedName")
        } catch (t: Throwable) {
            false
        }
    }
}
