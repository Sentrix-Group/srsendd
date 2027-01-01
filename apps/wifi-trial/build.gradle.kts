plugins {
    id("com.android.application") version "9.5.3"
    // Not used: it brings the Kotlin of the real app, which is the one that is there offline.
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0" apply false
}

android {
    namespace = "id.sentrixgroup.srsendd.trial"
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }

    defaultConfig {
        applicationId = "id.sentrixgroup.srsendd.trial"
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "trial-1"
        // Only the emulator test (-PemulatorTest) builds with its door open: see TestDoor.
        val test = project.hasProperty("emulatorTest")
        buildConfigField("boolean", "EMULATOR_TEST", "$test")
        ndk { abiFilters += if (test) listOf("x86_64") else listOf("arm64-v8a", "armeabi-v7a") }
    }

    buildFeatures {
        buildConfig = true
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }

    lint {
        abortOnError = true
        // A throwaway: one language, texts in the code, no icon of its own.
        disable += listOf("HardcodedText", "SetTextI18n", "MissingApplicationIcon")
    }
}

dependencies {
    // Only for the scanner, which is the one of the app.
    implementation("androidx.activity:activity:1.13.1")
    implementation("androidx.camera:camera-core:1.7.0")
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.6.0")

    // The versions the real app ends up with, so that both build from the same files.
    constraints {
        file("pinned.txt").readLines().filter { it.isNotBlank() }.forEach { implementation(it) }
    }

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
}
