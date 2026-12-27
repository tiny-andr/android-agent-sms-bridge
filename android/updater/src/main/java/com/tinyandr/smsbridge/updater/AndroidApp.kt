package com.tinyandr.smsbridge.updater

/**
 * The two Android apps that share this updater module. Every filename token
 * comes from `android/release-identity.json` through generated [BuildConfig]
 * fields, so callers choose an app and never hand-write a filename prefix.
 */
enum class AndroidApp(
    /** Key of this app's object in `latest.json`. */
    val entryKey: String,
    val product: String,
    val platform: String,
    val architecture: String,
    val extension: String,
) {
    /** `android/app`: serves the SMS API (manifest entry `android`). */
    SERVER(
        BuildConfig.ANDROID_SERVER_ENTRY_KEY,
        BuildConfig.ANDROID_SERVER_PRODUCT,
        BuildConfig.ANDROID_SERVER_PLATFORM,
        BuildConfig.ANDROID_SERVER_ARCHITECTURE,
        BuildConfig.ANDROID_SERVER_EXTENSION,
    ),

    /** `android/client`: reader app (manifest entry `androidClient`). */
    CLIENT(
        BuildConfig.ANDROID_CLIENT_ENTRY_KEY,
        BuildConfig.ANDROID_CLIENT_PRODUCT,
        BuildConfig.ANDROID_CLIENT_PLATFORM,
        BuildConfig.ANDROID_CLIENT_ARCHITECTURE,
        BuildConfig.ANDROID_CLIENT_EXTENSION,
    );

    /**
     * Canonical release asset name for [version] (plain numeric x.y.z), e.g.
     * `SMSBridge-Server-v2.2.6-android-universal.apk`.
     */
    fun assetName(version: String): String =
        "$product-v$version-$platform-$architecture.$extension"
}
