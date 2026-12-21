package com.tinyandr.smsbridge.updater

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class UpdateManifestTest {

    private val sha = "a".repeat(64)
    private val baseUrl =
        "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v2.2.4/"

    private fun manifest(
        serverVersion: String = "2.2.4",
        readerVersion: String = "2.2.4",
        sha: String = this.sha,
        shaValue: String = this.sha,
        size: Long = 11_347_432,
    ): String = """
        {
          "version": "2.2.4",
          "notes": "windows notes",
          "asset": {
            "name": "Windows-SMSBridge-Client-Setup-2.2.4.exe",
            "size": 2498822,
            "sha256": "$sha",
            "url": "${baseUrl}Windows-SMSBridge-Client-Setup-2.2.4.exe"
          },
          "android": {
            "version": "$serverVersion",
            "notes": "server notes",
            "name": "SMSBridge-Server-Android-$serverVersion.apk",
            "size": $size,
            "sha256": "$shaValue",
            "url": "${baseUrl}SMSBridge-Server-Android-$serverVersion.apk"
          },
          "androidClient": {
            "version": "$readerVersion",
            "name": "SMSBridge-Client-Android-$readerVersion.apk",
            "size": $size,
            "sha256": "$shaValue",
            "url": "${baseUrl}SMSBridge-Client-Android-$readerVersion.apk"
          }
        }
    """.trimIndent()

    @Test
    fun eachAppReadsOnlyItsOwnEntry() {
        val server = UpdateManifest.parse(manifest(), "2.2.3", "android", "SMSBridge-Server-Android-")
        assertNotNull(server.release)
        assertEquals("SMSBridge-Server-Android-2.2.4.apk", server.release!!.asset.name)
        assertEquals("server notes", server.release!!.notes)

        val reader = UpdateManifest.parse(manifest(), "2.2.3", "androidClient", "SMSBridge-Client-Android-")
        assertNotNull(reader.release)
        assertEquals("SMSBridge-Client-Android-2.2.4.apk", reader.release!!.asset.name)
        // Reader entry has no notes, so the top-level notes are the fallback.
        assertEquals("windows notes", reader.release!!.notes)
    }

    @Test
    fun upToDateVersionReturnsNoReleaseAndNoError() {
        val outcome = UpdateManifest.parse(manifest(), "2.2.4", "android", "SMSBridge-Server-Android-")
        assertNull(outcome.release)
        assertNull(outcome.error)
    }

    @Test
    fun missingEntryIsAnError() {
        val outcome = UpdateManifest.parse(manifest(), "2.2.3", "android", "SMSBridge-Client-Android-")
        assertNull(outcome.release)
        assertNotNull(outcome.error)
    }

    @Test
    fun missingDigestRefusesUpdate() {
        val outcome = UpdateManifest.parse(
            manifest(shaValue = ""),
            "2.2.3",
            "android",
            "SMSBridge-Server-Android-",
        )
        assertNull(outcome.release)
        assertNotNull(outcome.error)
    }

    @Test
    fun missingSizeRefusesUpdate() {
        val outcome = UpdateManifest.parse(
            manifest(size = 0L),
            "2.2.3",
            "androidClient",
            "SMSBridge-Client-Android-",
        )
        assertNull(outcome.release)
        assertNotNull(outcome.error)
    }

    @Test
    fun wrongAssetNameOrUrlIsRejected() {
        val wrongName = manifest().replace("SMSBridge-Client-Android-2.2.4.apk", "SMSBridge-Server-Android-2.2.4.apk")
        assertNull(
            UpdateManifest.parse(wrongName, "2.2.3", "androidClient", "SMSBridge-Client-Android-").release
        )
        val wrongUrl = manifest().replace(
            "https://github.com/tiny-andr/",
            "http://evil.example/tiny-andr/",
        )
        assertNull(
            UpdateManifest.parse(wrongUrl, "2.2.3", "android", "SMSBridge-Server-Android-").release
        )
    }

    @Test
    fun sha256PrefixAndLeadingVAreTolerated() {
        val text = manifest(serverVersion = "v2.2.4", shaValue = "sha256:$sha")
        val outcome = UpdateManifest.parse(text, "2.2.3", "android", "SMSBridge-Server-Android-")
        assertNotNull(outcome.release)
        assertEquals("2.2.4", outcome.release!!.version)
    }

    @Test
    fun versionCompareHandlesDottedNumbers() {
        assertEquals(1, UpdateManifest.compareVersions("2.2.10", "2.2.9"))
        assertEquals(0, UpdateManifest.compareVersions("2.2.4-debug", "2.2.4"))
        assertEquals(-1, UpdateManifest.compareVersions("2.2.3", "2.2.4"))
    }
}
