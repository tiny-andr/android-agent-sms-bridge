package com.tinyandr.smsbridge.updater

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class UpdateManifestTest {

    private val sha = "a".repeat(64)
    private val baseUrl =
        "https://github.com/tiny-andr/android-agent-sms-bridge/releases/download/v2.2.6/"

    private fun canonicalServerName(version: String): String =
        "SMSBridge-Server-v${version.trim().removePrefix("v")}-android-universal.apk"

    private fun canonicalClientName(version: String): String =
        "SMSBridge-Client-v${version.trim().removePrefix("v")}-android-universal.apk"

    /**
     * Mirrors the manifest staged for the 2.2.6 release: top-level Windows
     * 2.2.6 plus `android` / `androidClient` entries that each carry their own
     * version, currently also 2.2.6. [serverVersion] and [clientVersion] can be
     * varied independently to prove the entry version is what drives the
     * expected asset name.
     */
    private fun manifest(
        serverVersion: String = "2.2.6",
        clientVersion: String = "2.2.6",
        windowsVersion: String = "2.2.6",
        shaValue: String = this.sha,
        size: Long = 12_345_678,
        includeClient: Boolean = true,
        serverName: String = canonicalServerName(serverVersion),
        clientName: String = canonicalClientName(clientVersion),
        serverUrl: String = "$baseUrl$serverName",
        clientUrl: String = "$baseUrl$clientName",
    ): String {
        val windowsName = "Windows-SMSBridge-Client-Setup-v$windowsVersion-win-x64.exe"
        val clientEntry = if (includeClient) {
            """
            ,
            "androidClient": {
              "version": "$clientVersion",
              "name": "$clientName",
              "size": $size,
              "sha256": "$shaValue",
              "url": "$clientUrl"
            }
            """.trimIndent()
        } else {
            ""
        }
        return """
        {
          "version": "$windowsVersion",
          "notes": "windows notes",
          "asset": {
            "name": "$windowsName",
            "size": 4534906,
            "sha256": "$sha",
            "url": "${baseUrl}Windows-SMSBridge-Client-Setup-v$windowsVersion-win-x64.exe"
          },
          "android": {
            "version": "$serverVersion",
            "notes": "server notes",
            "name": "$serverName",
            "size": $size,
            "sha256": "$shaValue",
            "url": "$serverUrl"
          }$clientEntry
        }
        """.trimIndent()
    }

    @Test
    fun sharedIdentityDerivesCanonicalReleaseAssetNames() {
        assertEquals("android", AndroidApp.SERVER.entryKey)
        assertEquals("SMSBridge-Server", AndroidApp.SERVER.product)
        assertEquals("android", AndroidApp.SERVER.platform)
        assertEquals("universal", AndroidApp.SERVER.architecture)
        assertEquals("apk", AndroidApp.SERVER.extension)
        assertEquals("androidClient", AndroidApp.CLIENT.entryKey)
        assertEquals("SMSBridge-Client", AndroidApp.CLIENT.product)
        assertEquals("android", AndroidApp.CLIENT.platform)
        assertEquals("universal", AndroidApp.CLIENT.architecture)
        assertEquals("apk", AndroidApp.CLIENT.extension)

        assertEquals(
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            AndroidApp.SERVER.assetName("2.2.6"),
        )
        assertEquals(
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            AndroidApp.CLIENT.assetName("2.2.6"),
        )
        assertNotEquals(
            AndroidApp.SERVER.assetName("2.2.6"),
            AndroidApp.CLIENT.assetName("2.2.6"),
        )
    }

    @Test
    fun eachAppReadsOnlyItsOwnEntry() {
        val server = UpdateManifest.parse(manifest(), "2.2.5", AndroidApp.SERVER)
        assertNull(server.error)
        val serverRelease = server.release
        assertNotNull(serverRelease)
        assertEquals("2.2.6", serverRelease!!.version)
        assertEquals(
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            serverRelease.asset.name,
        )
        assertEquals(12_345_678L, serverRelease.asset.size)
        assertEquals(sha, serverRelease.asset.sha256)
        assertEquals(
            "${baseUrl}SMSBridge-Server-v2.2.6-android-universal.apk",
            serverRelease.asset.url,
        )
        assertEquals("server notes", serverRelease.notes)

        val reader = UpdateManifest.parse(manifest(), "2.2.5", AndroidApp.CLIENT)
        assertNull(reader.error)
        val readerRelease = reader.release
        assertNotNull(readerRelease)
        assertEquals("2.2.6", readerRelease!!.version)
        assertEquals(
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            readerRelease.asset.name,
        )
        assertEquals(12_345_678L, readerRelease.asset.size)
        assertEquals(sha, readerRelease.asset.sha256)
        assertEquals(
            "${baseUrl}SMSBridge-Client-v2.2.6-android-universal.apk",
            readerRelease.asset.url,
        )
        // Reader entry has no notes, so the top-level notes are the fallback.
        assertEquals("windows notes", readerRelease.notes)

        // A malformed entry for the other app is ignored: each app validates
        // only its own object.
        val serverIgnoresBrokenClient = UpdateManifest.parse(
            manifest(clientName = "SMSBridge-Client-Android-2.2.6.apk"),
            "2.2.5",
            AndroidApp.SERVER,
        )
        assertNotNull(serverIgnoresBrokenClient.release)
        assertNull(serverIgnoresBrokenClient.error)
        val clientIgnoresBrokenServer = UpdateManifest.parse(
            manifest(serverName = "SMSBridge-Server-Android-2.2.6.apk"),
            "2.2.5",
            AndroidApp.CLIENT,
        )
        assertNotNull(clientIgnoresBrokenServer.release)
        assertNull(clientIgnoresBrokenServer.error)
    }

    @Test
    fun assetNameIsDerivedFromTheEntryVersionNotHardcoded() {
        val next = UpdateManifest.parse(
            manifest(serverVersion = "2.2.10", clientVersion = "3.0.0"),
            "2.2.6",
            AndroidApp.CLIENT,
        )
        assertNull(next.error)
        assertEquals("3.0.0", next.release!!.version)
        assertEquals(
            "SMSBridge-Client-v3.0.0-android-universal.apk",
            next.release!!.asset.name,
        )
        assertEquals(
            "${baseUrl}SMSBridge-Client-v3.0.0-android-universal.apk",
            next.release!!.asset.url,
        )

        val serverNext = UpdateManifest.parse(
            manifest(serverVersion = "2.2.10", clientVersion = "3.0.0"),
            "2.2.6",
            AndroidApp.SERVER,
        )
        assertEquals(
            "SMSBridge-Server-v2.2.10-android-universal.apk",
            serverNext.release!!.asset.name,
        )

        // The entry's own version and canonical name win even when the
        // top-level Windows version moves ahead (generator still supports lag).
        val lagging = UpdateManifest.parse(
            manifest(serverVersion = "2.2.6", clientVersion = "2.2.6", windowsVersion = "2.2.7"),
            "2.2.5",
            AndroidApp.CLIENT,
        )
        assertNull(lagging.error)
        assertEquals("2.2.6", lagging.release!!.version)
        assertEquals(
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            lagging.release!!.asset.name,
        )
    }

    @Test
    fun upToDateVersionReturnsNoReleaseAndNoError() {
        for (app in AndroidApp.values()) {
            val current = UpdateManifest.parse(manifest(), "2.2.6", app)
            assertNull(current.release)
            assertNull(current.error)
        }
    }

    @Test
    fun releaseAndDebugBuildsMatchTheSameExactReleaseAssetNames() {
        // Debug builds install versionName "x.y.z-debug". A debug install from
        // 2.2.5 still compares against numeric release versions and selects the
        // canonical 2.2.6 release-channel artifacts.
        val serverDebug = UpdateManifest.parse(manifest(), "2.2.5-debug", AndroidApp.SERVER)
        assertNull(serverDebug.error)
        assertEquals("2.2.6", serverDebug.release!!.version)
        assertEquals(
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            serverDebug.release!!.asset.name,
        )
        val clientDebug = UpdateManifest.parse(manifest(), "2.2.5-debug", AndroidApp.CLIENT)
        assertNull(clientDebug.error)
        assertEquals("2.2.6", clientDebug.release!!.version)
        assertEquals(
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            clientDebug.release!!.asset.name,
        )

        // A debug build of the latest release is already current.
        for (app in AndroidApp.values()) {
            val current = UpdateManifest.parse(manifest(), "2.2.6-debug", app)
            assertNull(current.release)
            assertNull(current.error)
        }

        val newerForDebug = UpdateManifest.parse(
            manifest(serverVersion = "2.2.7", clientVersion = "2.2.7", windowsVersion = "2.2.7"),
            "2.2.6-debug",
            AndroidApp.SERVER,
        )
        assertNull(newerForDebug.error)
        assertEquals("2.2.7", newerForDebug.release!!.version)
        assertEquals(
            "SMSBridge-Server-v2.2.7-android-universal.apk",
            newerForDebug.release!!.asset.name,
        )
    }

    @Test
    fun missingEntryIsAnError() {
        val withoutClient = manifest(includeClient = false)
        val outcome = UpdateManifest.parse(withoutClient, "2.2.5", AndroidApp.CLIENT)
        assertNull(outcome.release)
        assertNotNull(outcome.error)

        val serverStillWorks = UpdateManifest.parse(withoutClient, "2.2.5", AndroidApp.SERVER)
        assertNotNull(serverStillWorks.release)
    }

    @Test
    fun missingDigestRefusesUpdate() {
        val outcome = UpdateManifest.parse(
            manifest(shaValue = ""),
            "2.2.5",
            AndroidApp.SERVER,
        )
        assertNull(outcome.release)
        assertNotNull(outcome.error)
    }

    @Test
    fun missingSizeRefusesUpdate() {
        val outcome = UpdateManifest.parse(
            manifest(size = 0L),
            "2.2.5",
            AndroidApp.CLIENT,
        )
        assertNull(outcome.release)
        assertNotNull(outcome.error)
    }

    @Test
    fun onlyExactCanonicalReleaseAssetNamesAreAccepted() {
        val badServerNames = listOf(
            // Released legacy scheme (through 2.2.5) and its would-be 2.2.6 form.
            "SMSBridge-Server-Android-2.2.5.apk",
            "SMSBridge-Server-Android-2.2.6.apk",
            // Missing or misplaced tokens.
            "SMSBridge-Server-2.2.6-android-universal.apk",
            "SMSBridge-Server-v2.2.6-Android-universal.apk",
            "SMSBridge-Server-v2.2.6-android-Universal.apk",
            "SMSBridge-Server-Android-v2.2.6-universal.apk",
            "SMSBridge-Server-v2.2.6-Universal-Android.apk",
            "SMSBridge-Server-v2.2.6-android.apk",
            "SMSBridge-Server-v2.2.6-universal.apk",
            "SMSBridge-Server-v2.2.6-android-universal",
            // Wrong architecture, ABI aliases and wrong package format.
            "SMSBridge-Server-v2.2.6-android-arm64.apk",
            "SMSBridge-Server-v2.2.6-android-armv7.apk",
            "SMSBridge-Server-v2.2.6-android-x64.apk",
            "SMSBridge-Server-v2.2.6-android-arm64-v8a.apk",
            "SMSBridge-Server-v2.2.6-android-universal-debug.apk",
            "SMSBridge-Server-v2.2.6-android-universal.aab",
            "SMSBridge-Server-v2.2.6-android-universal.Apk",
            "SMSBridge-Server-v2.2.6-win-x64.apk",
            // Version decorations and mismatches, including the superseded
            // canonical 2.2.5 name and the next version's asset.
            "SMSBridge-Server-v2.2.5-android-universal.apk",
            "SMSBridge-Server-v2.2.7-android-universal.apk",
            "SMSBridge-Server-vv2.2.6-android-universal.apk",
            "SMSBridge-Server-V2.2.6-android-universal.apk",
            "SMSBridge-Server-v2.2.6.0-android-universal.apk",
            "SMSBridge-Server-v2.2-android-universal.apk",
            "SMSBridge-Server-v2.2.6-android-universal-beta.apk",
            // Other product / other app / case / padding / suffix / traversal.
            "SMSBridge-Client-v2.2.6-android-universal.apk",
            "smsbridge-server-v2.2.6-android-universal.apk",
            "XSMSBridge-Server-v2.2.6-android-universal.apk",
            " SMSBridge-Server-v2.2.6-android-universal.apk",
            "SMSBridge-Server-v2.2.6-android-universal.apk ",
            "SMSBridge-Server-v2.2.6-android-universal.apk.part",
            "SMSBridge-Server-v2.2.6-android-universal.apk:ads",
            "../SMSBridge-Server-v2.2.6-android-universal.apk",
            "sub/SMSBridge-Server-v2.2.6-android-universal.apk",
        )
        for (bad in badServerNames) {
            val outcome = UpdateManifest.parse(
                manifest(serverName = bad, serverUrl = "$baseUrl$bad"),
                "2.2.5",
                AndroidApp.SERVER,
            )
            assertNull("server accepted non-canonical name: $bad", outcome.release)
            assertNotNull("server gave no error for: $bad", outcome.error)
        }

        val badClientNames = listOf(
            "SMSBridge-Client-Android-2.2.5.apk",
            "SMSBridge-Client-Android-2.2.6.apk",
            "SMSBridge-Client-2.2.6-android-universal.apk",
            "SMSBridge-Client-v2.2.6-Android-universal.apk",
            "SMSBridge-Client-v2.2.6-android-UniversaL.apk",
            "SMSBridge-Client-Android-v2.2.6-universal.apk",
            "SMSBridge-Client-v2.2.6-android.apk",
            "SMSBridge-Client-v2.2.6-android-arm64.apk",
            "SMSBridge-Client-v2.2.6-android-universal-debug.apk",
            "SMSBridge-Client-v2.2.6-android-universal.aab",
            "SMSBridge-Client-v2.2.6-android-universal",
            // Previous canonical release and a different (future) version.
            "SMSBridge-Client-v2.2.5-android-universal.apk",
            "SMSBridge-Client-v2.2.7-android-universal.apk",
            "SMSBridge-Client-vv2.2.6-android-universal.apk",
            "SMSBridge-Client-v2.2.6-android-universal.apk.part",
            "SMSBridge-Client-v2.2.6-android-universal.apk ",
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            "smsbridge-client-v2.2.6-android-universal.apk",
            "../SMSBridge-Client-v2.2.6-android-universal.apk",
        )
        for (bad in badClientNames) {
            val outcome = UpdateManifest.parse(
                manifest(clientName = bad, clientUrl = "$baseUrl$bad"),
                "2.2.5",
                AndroidApp.CLIENT,
            )
            assertNull("client accepted non-canonical name: $bad", outcome.release)
            assertNotNull("client gave no error for: $bad", outcome.error)
        }
    }

    @Test
    fun wrongUrlIsRejectedEvenWithACanonicalName() {
        val evilHost = manifest().replace(
            "https://github.com/tiny-andr/",
            "http://evil.example/tiny-andr/",
        )
        assertNull(UpdateManifest.parse(evilHost, "2.2.5", AndroidApp.SERVER).release)
        assertNull(UpdateManifest.parse(evilHost, "2.2.5", AndroidApp.CLIENT).release)

        // Right host, but the download address names a different artifact.
        val otherAsset = manifest(
            serverUrl = "${baseUrl}SMSBridge-Client-v2.2.6-android-universal.apk",
        )
        assertNull(UpdateManifest.parse(otherAsset, "2.2.5", AndroidApp.SERVER).release)

        val legacyAsset = manifest(
            clientUrl = "${baseUrl}SMSBridge-Client-Android-2.2.5.apk",
        )
        assertNull(UpdateManifest.parse(legacyAsset, "2.2.5", AndroidApp.CLIENT).release)

        val previousAsset = manifest(
            serverUrl = "${baseUrl}SMSBridge-Server-v2.2.5-android-universal.apk",
        )
        assertNull(UpdateManifest.parse(previousAsset, "2.2.5", AndroidApp.SERVER).release)

        val nextAsset = manifest(
            serverUrl = "${baseUrl}SMSBridge-Server-v2.2.7-android-universal.apk",
        )
        assertNull(UpdateManifest.parse(nextAsset, "2.2.5", AndroidApp.SERVER).release)

        val releasePage = manifest(
            serverUrl = "https://github.com/tiny-andr/android-agent-sms-bridge/releases",
        )
        assertNull(UpdateManifest.parse(releasePage, "2.2.5", AndroidApp.SERVER).release)
    }

    @Test
    fun nonReleaseManifestVersionsAreRejectedForBothApps() {
        for (badVersion in listOf(
            "",
            "2.2",
            "2.2.6.0",
            "2.2.6-debug",
            "2.2.6-beta",
            "v2.2.6-debug",
            "V2.2.6",
            "2.2.6+build",
            "2.2.x",
        )) {
            val server = UpdateManifest.parse(
                manifest(serverVersion = badVersion),
                "2.2.5",
                AndroidApp.SERVER,
            )
            assertNull("server accepted manifest version: $badVersion", server.release)
            assertNotNull("server gave no error for manifest version: $badVersion", server.error)

            val client = UpdateManifest.parse(
                manifest(clientVersion = badVersion),
                "2.2.5",
                AndroidApp.CLIENT,
            )
            assertNull("client accepted manifest version: $badVersion", client.release)
            assertNotNull("client gave no error for manifest version: $badVersion", client.error)
        }
    }

    @Test
    fun sha256PrefixAndLeadingVAreTolerated() {
        val text = manifest(serverVersion = "v2.2.6", shaValue = "sha256:$sha")
        val outcome = UpdateManifest.parse(text, "2.2.5", AndroidApp.SERVER)
        assertNull(outcome.error)
        assertNotNull(outcome.release)
        assertEquals("2.2.6", outcome.release!!.version)
        // Normalization happens before deriving the name: exactly one `v`.
        assertEquals(
            "SMSBridge-Server-v2.2.6-android-universal.apk",
            outcome.release!!.asset.name,
        )
        assertEquals(sha, outcome.release!!.asset.sha256)
    }

    @Test
    fun versionCompareHandlesDottedNumbers() {
        assertEquals(1, UpdateManifest.compareVersions("2.2.10", "2.2.9"))
        assertEquals(0, UpdateManifest.compareVersions("2.2.6-debug", "2.2.6"))
        assertEquals(-1, UpdateManifest.compareVersions("2.2.5", "2.2.6"))
    }
}
