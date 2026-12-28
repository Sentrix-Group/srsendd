# srsendd for Android

A native Kotlin and Jetpack Compose app on top of `srsendd-core`. The Rust side
is `crates/srsendd-android`, a thin JNI bridge.

## Build

The app needs the Android SDK (platform 37.1, build tools 36.0.0) and the NDK.
CI does this on every pull request, see the `android-build` job in
`.github/workflows/ci.yml`. Release builds come from the release workflow, see
[docs/releasing.md](../../docs/releasing.md). By hand:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
# with $NDK pointing at an NDK and the SDK at $ANDROID_HOME:
cargo build --release -p srsendd-android --target aarch64-linux-android
cargo build --release -p srsendd-android --target x86_64-linux-android
mkdir -p app/src/main/jniLibs/arm64-v8a app/src/main/jniLibs/x86_64
cp ../../target/aarch64-linux-android/release/libsrsendd_android.so app/src/main/jniLibs/arm64-v8a/
cp ../../target/x86_64-linux-android/release/libsrsendd_android.so app/src/main/jniLibs/x86_64/
./gradlew assembleGithubDebug   # or assembleStoreDebug
```

Debug builds only. There is no signing key in this repository.

## Tests

`./gradlew testStoreDebugUnitTest` runs the unit tests and the screen tests in
`app/src/sharedTest` on the JVM, with no device (Robolectric). The same screen
tests also run on a device. Tests that need a real camera, a transfer, a
notification or a file from the system are in `app/src/androidTest`.

`./gradlew connectedStoreDebugAndroidTest` runs on a device or emulator. The interop
tests need a Linux `srsendd` binary on the other side; `scripts/interop.sh`
starts it and runs them in both directions.

## The logo

The arrow is drawn once, as `LOGO` in `web/site-gen/src/art.rs`. The header
sprite, the status bar icon, the adaptive launcher icon (foreground and
monochrome layer) and the SVGs in `assets/brand/` are written from it. After a
change to `LOGO`, from the repository root:

```sh
cargo run -p site-gen -- brand
```

and commit the result. `cargo test -p site-gen` fails when a committed file
differs from what the generator writes, and CI runs it.

