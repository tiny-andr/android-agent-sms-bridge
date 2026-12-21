import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The reader app is installed on a *second* phone and talks to the SMS Bridge
// server app over its pinned HTTPS API. It is deliberately a separate
// applicationId: both apps can live on the same phone (useful for testing over
// 127.0.0.1) and a user never mistakes one for the other.
//
// Release signing reuses the repository-wide key, generated once by
// android/tools/gen_signing.py, so an installed copy accepts updates in place.
val releaseKeystore = rootProject.file("keystore/release.p12")
val releaseProps = rootProject.file("keystore/release.properties")
val releaseSigning = Properties().apply {
    if (releaseProps.exists()) releaseProps.inputStream().use { load(it) }
}

android {
    namespace = "com.tinyandr.smsbridge.client"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.tinyandr.smsbridge.client"
        // The reader is installed on whatever spare phone the user has, which is
        // often older than the phone running the server, so it starts lower.
        minSdk = 26
        targetSdk = 36
        // The client follows the repository release version, so one release
        // tag carries all three artifacts (power-of-ten versionCode).
        versionCode = 225
        versionName = "2.2.5"
    }

    signingConfigs {
        create("release") {
            if (releaseKeystore.exists()) {
                storeFile = releaseKeystore
                storePassword = releaseSigning.getProperty("storePassword")
                keyAlias = releaseSigning.getProperty("keyAlias")
                keyPassword = releaseSigning.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        // A debug build installs next to the released app (…client.debug) so a
        // test copy never touches the user's real pairings.
        debug {
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
        }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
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

    buildFeatures {
        viewBinding = true
        buildConfig = true
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }

    // release.p12 is git-ignored: fail loudly instead of shipping an APK that
    // cannot be installed over the previous release.
    tasks.register("checkReleaseKeystore") {
        doFirst {
            if (!releaseKeystore.exists() || !releaseProps.exists()) {
                throw GradleException(
                    "Missing keystore/release.p12 or keystore/release.properties.\n" +
                        "Run: python tools/gen_signing.py"
                )
            }
        }
    }

    tasks.matching { it.name == "preReleaseBuild" }.configureEach {
        dependsOn("checkReleaseKeystore")
    }
}

dependencies {
    implementation(project(":updater"))
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.constraintlayout:constraintlayout:2.2.1")
    implementation("androidx.activity:activity-ktx:1.10.0")
    implementation("androidx.recyclerview:recyclerview:1.4.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-ktx:2.8.7")
    implementation("androidx.work:work-runtime-ktx:2.10.5")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.1")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.1")
}
