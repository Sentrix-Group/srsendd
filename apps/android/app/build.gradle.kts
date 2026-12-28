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
    // Only the update test adds to it, to make a newer build of the same version.
    val extra = (project.findProperty("versionCodeExtra") as String?)?.toInt() ?: 0
    major.toInt() * 1_000_000 + minor.toInt() * 10_000 + patch.toInt() * 100 + extra
}


// A nightly build has its own numbers, given by the nightly workflow: the
// versionCode is the run number of that workflow, which rises by itself, and
// the versionName says which build of which commit it is. The numbers of the
// normal app above do not change.
val nightlyRun: Int = (project.findProperty("nightlyRun") as String?)?.toInt() ?: 1
val nightlyCommit: String = (project.findProperty("nightlyCommit") as String?) ?: "local"
val nightlyVersion = "$releaseVersion-nightly.$nightlyRun+$nightlyCommit"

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
        // Plain HTTP is allowed to the emulator host only in the update test build.
        manifestPlaceholders["networkSecurityConfig"] =
            if (project.hasProperty("updateTest")) "@xml/network_security_config_test" else "@xml/network_security_config"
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
            // The phone and the emulator.
            ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        }
        release {
            // What people download is for 64-bit ARM phones only. The update test
            // runs on an emulator, so its build carries x86_64 too.
            ndk {
                abiFilters += "arm64-v8a"
                if (project.hasProperty("updateTest")) abiFilters += "x86_64"
            }
            // R8 leaves out the code and the resources nothing uses.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Only the update test (a throwaway key, never the release workflow) makes a
            // release build debuggable, so that it can read a test endpoint. release-apk.sh
            // refuses a debuggable APK unless it is told this is the test.
            if (project.hasProperty("updateTest")) isDebuggable = true
            if (!keystore.isNullOrEmpty()) signingConfig = signingConfigs.getByName("release")
        }
        // The build of develop that the nightly workflow publishes: the release build
        // under another application id, so that it installs beside the normal app,
        // with its own name, icon colour, version and key (the nightly workflow gives
        // its own key through the same environment variables). Never debuggable,
        // except in the update test, like release.
        create("nightly") {
            initWith(getByName("release"))
            applicationIdSuffix = ".nightly"
            matchingFallbacks += "release"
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
        // The screen tests run on the JVM too (Robolectric) and need the resources.
        unitTests.isIncludeAndroidResources = true
    }

    // Screen tests that need no real device: written once, run by the local unit
    // tests of the store build (Robolectric) and by the emulators.
    sourceSets {
        getByName("testStore").kotlin.srcDir("src/sharedTest/kotlin")
        getByName("androidTest").kotlin.srcDir("src/sharedTest/kotlin")
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
    }
}

androidComponents {
    // Nightly exists only as the GitHub build: it updates itself from the nightly release.
    beforeVariants(selector().withBuildType("nightly")) { variant ->
        if (variant.productFlavors.any { it.second == "store" }) variant.enable = false
    }
    onVariants(selector().withBuildType("nightly")) { variant ->
        variant.outputs.forEach { output ->
            output.versionCode.set(nightlyRun)
            output.versionName.set(nightlyVersion)
        }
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
    "testStoreImplementation"("org.robolectric:robolectric:4.18.1")
    "testStoreImplementation"(platform("androidx.compose:compose-bom:2026.12.00"))
    "testStoreImplementation"("androidx.compose.ui:ui-test-junit4")
    "testStoreImplementation"("androidx.test.ext:junit:1.3.0")
    "testStoreImplementation"("androidx.test:rules:1.7.0")

    androidTestImplementation(platform("androidx.compose:compose-bom:2026.12.00"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test:rules:1.7.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.4.1")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
