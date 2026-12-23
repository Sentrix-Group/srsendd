#!/usr/bin/env bash
# Builds the signed release APK of the GitHub build and checks it.
#
#   SRSENDD_KEYSTORE=... SRSENDD_KEYSTORE_PASSWORD=... SRSENDD_KEY_ALIAS=... \
#   SRSENDD_KEY_PASSWORD=... apps/android/scripts/release-apk.sh OUT_DIR [VERSION_CODE_OFFSET]
#
# The key comes only from the environment: the release workflow gets it from
# secrets of a protected environment, the update test from a throwaway key made
# on the spot. Nothing here prints it. The second argument (default 0) is added
# to the versionCode, which only the update test uses, to make a newer build of
# the same version.
set -euo pipefail
out=${1:?output directory}
extra=${2:-0}
root=$(cd "$(dirname "$0")/../../.." && pwd)
: "${SRSENDD_KEYSTORE:?no keystore}" "${SRSENDD_KEYSTORE_PASSWORD:?}" "${SRSENDD_KEY_ALIAS:?}" "${SRSENDD_KEY_PASSWORD:?}"
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:?no Android SDK}}

version=$(python3 "$root/apps/android/scripts/version.py" name)
code=$(python3 "$root/apps/android/scripts/version.py" code)
code=$((code + extra))

bin="$ANDROID_NDK_LATEST_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export AR="$bin/llvm-ar"
for pair in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
  triple=${pair%%:*}; abi=${pair##*:}; up=$(echo "$triple" | tr 'a-z-' 'A-Z_')
  export "CC_${triple//-/_}=$bin/${triple}29-clang"
  export "AR_${triple//-/_}=$bin/llvm-ar"
  export "CARGO_TARGET_${up}_LINKER=$bin/${triple}29-clang"
  (cd "$root" && cargo build --locked --release -p srsendd-android --target "$triple")
  mkdir -p "$root/apps/android/app/src/main/jniLibs/$abi"
  cp "$root/target/$triple/release/libsrsendd_android.so" "$root/apps/android/app/src/main/jniLibs/$abi/"
done

# Only the update test builds a debuggable release (see build.gradle.kts).
test_flag=()
[ "${SRSENDD_UPDATE_TEST:-}" = 1 ] && test_flag=(-PupdateTest=true)
(cd "$root/apps/android" && ./gradlew --no-daemon -PversionCodeExtra="$extra" "${test_flag[@]}" assembleGithubRelease)
apk="$root/apps/android/app/build/outputs/apk/github/release/app-github-release.apk"
[ -f "$apk" ] || { echo "no release APK was built (unsigned?)"; exit 1; }

# The signature is valid, v2 or later, and there is exactly one signer.
apksigner=$(ls "$sdk"/build-tools/*/apksigner | sort -V | tail -1)
"$apksigner" verify --verbose --print-certs "$apk" | grep -E 'Verifies|Number of signers|SHA-256 digest|v[0-9] scheme' | sed 's/^/apksigner: /'
"$apksigner" verify "$apk" > /dev/null
signers=$("$apksigner" verify --verbose "$apk" | sed -n 's/^Number of signers: //p')
[ "$signers" = 1 ] || { echo "expected one signer, got $signers"; exit 1; }

# The version inside the APK is the one of the workspace.
aapt2=$(ls "$sdk"/build-tools/*/aapt2 | sort -V | tail -1)
badge=$("$aapt2" dump badging "$apk" | sed -n "s/^package: //p")
echo "$badge" | grep -q "name='id.sentrixgroup.srsendd'" || { echo "wrong package: $badge"; exit 1; }
echo "$badge" | grep -q "versionCode='$code'" || { echo "wrong versionCode, wanted $code: $badge"; exit 1; }
echo "$badge" | grep -q "versionName='$version'" || { echo "wrong versionName, wanted $version: $badge"; exit 1; }

# A release for people is never debuggable.
if [ "${SRSENDD_UPDATE_TEST:-}" != 1 ] && "$aapt2" dump badging "$apk" | grep -q "application-debuggable"; then
  echo "the release APK is debuggable"; exit 1
fi

# The self update is in this build and the GitHub permission with it.
"$aapt2" dump permissions "$apk" | grep -q REQUEST_INSTALL_PACKAGES || { echo "the github build lacks the install permission"; exit 1; }

mkdir -p "$out"
cp "$apk" "$out/srsendd-$version-android.apk"
echo "built $out/srsendd-$version-android.apk (versionCode $code)"
