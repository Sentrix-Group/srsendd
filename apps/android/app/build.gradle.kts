plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// One version for everything: [workspace.package] in the root Cargo.toml. The
// versionCode is derived from it (see apps/android/scripts/version.py, which the
// release workflow uses to check the APK): major * 1,000,000 + minor * 10,000 +
// patch * 100, so it rises with every release without anyone bumping it.
val releaseVersion: String = run {
    val manifest = rootProject.projectDir.resolve("../../Cargo.toml").readText()
    val block = manifest.substringAfter("[workspace.package]").substringBefore("\n[")
    Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(block)!!.groupValues[1]
}
val releaseCode: Int = run {
    val (major, minor, patch) = Regex("""(\d+)\.(\d+)\.(\d+)""").matchEntire(releaseVersion)!!.destructured
    major.toInt() * 1_000_000 + minor.toInt() * 10_000 + patch.toInt() * 100
}

android {
    namespace = "id.sentrixgroup.srsendd"
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }

    defaultConfig {
        applicationId = "id.sentrixgroup.srsendd"
        minSdk = 29
        targetSdk = 36
        versionCode = releaseCode
        versionName = releaseVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // Debug builds carry the emulator ABI too; arm64-v8a is the phone.
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    // The same app in two builds. "github" is the APK published on GitHub: it can
    // update itself (asks once, can be turned off). "store" has no updater code at
    // all, for a place that updates apps itself. Both are the same application id.
    flavorDimensions += "dist"
    productFlavors {
        create("store") {
            dimension = "dist"
        }
        create("github") {
            dimension = "dist"
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            // No signing key lives in this repository. A release is signed
            // elsewhere, by whoever publishes it.
            isMinifyEnabled = false
        }
    }

    buildFeatures {
        compose = true
    }

    packaging {
        jniLibs {
            // The library is stored page-aligned and mapped from the APK.
            useLegacyPackaging = false
        }
    }

    testOptions {
        // Handler and SystemClock stay empty in plain JVM tests.
        unitTests.isReturnDefaultValues = true
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.documentfile:documentfile:1.1.0")
    implementation("androidx.camera:camera-core:1.7.0")
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.6.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")

    testImplementation("junit:junit:4.13.2")

    androidTestImplementation(platform("androidx.compose:compose-bom:2026.12.00"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test:rules:1.7.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.4.1")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
