import groovy.json.JsonSlurper
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

// Release artifact identity (product token, platform, architecture, extension
// and latest.json entry key) lives only in android/release-identity.json.
// scripts/release-artifacts.ps1 reads the same file for APK staging and the
// update manifest; here it becomes BuildConfig strings for Manifest.kt, which
// accepts only the exact canonical asset name derived from them.
val releaseIdentity = JsonSlurper().parse(rootProject.file("release-identity.json")) as Map<*, *>

fun identitySection(section: String): Map<String, String> {
    val entry = releaseIdentity[section] as? Map<*, *>
        ?: throw GradleException("android/release-identity.json is missing section `$section`")
    val fields = listOf("entryKey", "product", "platform", "architecture", "extension")
    return fields.associateWith { field ->
        (entry[field] as? String)?.takeIf { it.isNotBlank() }
            ?: throw GradleException("android/release-identity.json section `$section` is missing string field `$field`")
    }
}

val serverIdentity = identitySection("server")
val clientIdentity = identitySection("client")

android {
    namespace = "com.tinyandr.smsbridge.updater"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
        buildConfigField("String", "ANDROID_SERVER_ENTRY_KEY", "\"${serverIdentity.getValue("entryKey")}\"")
        buildConfigField("String", "ANDROID_SERVER_PRODUCT", "\"${serverIdentity.getValue("product")}\"")
        buildConfigField("String", "ANDROID_SERVER_PLATFORM", "\"${serverIdentity.getValue("platform")}\"")
        buildConfigField("String", "ANDROID_SERVER_ARCHITECTURE", "\"${serverIdentity.getValue("architecture")}\"")
        buildConfigField("String", "ANDROID_SERVER_EXTENSION", "\"${serverIdentity.getValue("extension")}\"")
        buildConfigField("String", "ANDROID_CLIENT_ENTRY_KEY", "\"${clientIdentity.getValue("entryKey")}\"")
        buildConfigField("String", "ANDROID_CLIENT_PRODUCT", "\"${clientIdentity.getValue("product")}\"")
        buildConfigField("String", "ANDROID_CLIENT_PLATFORM", "\"${clientIdentity.getValue("platform")}\"")
        buildConfigField("String", "ANDROID_CLIENT_ARCHITECTURE", "\"${clientIdentity.getValue("architecture")}\"")
        buildConfigField("String", "ANDROID_CLIENT_EXTENSION", "\"${clientIdentity.getValue("extension")}\"")
    }

    buildFeatures {
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlin {
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_17)
        }
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
