plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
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
        versionCode = 1
        versionName = "0.0.0"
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

    // The release key is never in this repository. The release workflow (and the
    // update test, with a throwaway key) gives the file and its passwords through
    // the environment; with no environment there is simply no release signing, and
    // an unsigned release APK is what comes out.
    val keystore = System.getenv("SRSENDD_KEYSTORE")
    if (!keystore.isNullOrEmpty()) {
        signingConfigs {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("SRSENDD_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("SRSENDD_KEY_ALIAS")
                keyPassword = System.getenv("SRSENDD_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = false
            if (!keystore.isNullOrEmpty()) signingConfig = signingConfigs.getByName("release")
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
    // The daily update check exists only in the GitHub build.
    "githubImplementation"("androidx.work:work-runtime:2.12.0")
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
