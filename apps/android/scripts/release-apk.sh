#!/usr/bin/env bash
# Builds the signed APK of the GitHub build and checks it: the release, or the
# nightly build when SRSENDD_NIGHTLY_RUN is set.
#
#   SRSENDD_KEYSTORE=... SRSENDD_KEYSTORE_PASSWORD=... SRSENDD_KEY_ALIAS=... \
#   SRSENDD_KEY_PASSWORD=... apps/android/scripts/release-apk.sh OUT_DIR [VERSION_CODE_OFFSET]
#
# Nightly: SRSENDD_NIGHTLY_RUN is the versionCode (the run number of the nightly
# workflow) and SRSENDD_NIGHTLY_COMMIT the short commit. The package is then
# id.sentrixgroup.srsendd.nightly, the versionName VERSION-nightly.RUN+COMMIT and
# the file srsendd-nightly-android.apk. Each kind is checked against its own
# package, versionCode and versionName, and nothing else passes.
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
if [ -n "${SRSENDD_NIGHTLY_RUN:-}" ]; then
  kind=nightly
  case "$SRSENDD_NIGHTLY_RUN" in ''|*[!0-9]*|0*) echo "SRSENDD_NIGHTLY_RUN is not a whole number above zero"; exit 1 ;; esac
  commit=${SRSENDD_NIGHTLY_COMMIT:?no commit for the nightly build}
  case "$commit" in *[!0-9a-f]*) echo "SRSENDD_NIGHTLY_COMMIT is not a short commit"; exit 1 ;; esac
  [ "$extra" = 0 ] || { echo "a nightly build takes no versionCode offset"; exit 1; }
  package=id.sentrixgroup.srsendd.nightly
  code=$SRSENDD_NIGHTLY_RUN
  name="$version-nightly.$code+$commit"
  file=srsendd-nightly-android.apk
  gradle_args=(-PnightlyRun="$code" -PnightlyCommit="$commit")
  task=assembleGithubNightly
  # The library says the same version as the app.
  export SRSENDD_VERSION="$name"
else
  kind=release
  package=id.sentrixgroup.srsendd
  code=$(python3 "$root/apps/android/scripts/version.py" code)
  code=$((code + extra))
  name=$version
  file="srsendd-$version-android.apk"
  gradle_args=(-PversionCodeExtra="$extra")
  task=assembleGithubRelease
  # A release never carries another version text than its own.
  unset SRSENDD_VERSION
fi

# What people download is for 64-bit ARM phones. Only the update test, which
# runs on an emulator, gets x86_64 too.
pairs=(aarch64-linux-android:arm64-v8a)
abis="arm64-v8a"
if [ "${SRSENDD_UPDATE_TEST:-}" = 1 ]; then
  pairs+=(x86_64-linux-android:x86_64)
  abis="arm64-v8a x86_64"
fi

bin="$ANDROID_NDK_LATEST_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export AR="$bin/llvm-ar"
jni="$root/apps/android/app/src/main/jniLibs"
# Nothing left over from another build gets in.
rm -rf "$jni"
for pair in "${pairs[@]}"; do
  triple=${pair%%:*}; abi=${pair##*:}; up=$(echo "$triple" | tr 'a-z-' 'A-Z_')
  export "CC_${triple//-/_}=$bin/${triple}29-clang"
  export "AR_${triple//-/_}=$bin/llvm-ar"
  export "CARGO_TARGET_${up}_LINKER=$bin/${triple}29-clang"
  (cd "$root" && cargo build --locked --release -p srsendd-android --target "$triple")
  mkdir -p "$jni/$abi"
  # Without the table of names that only a debugger reads. What the app calls stays.
  "$bin/llvm-strip" --strip-unneeded -o "$jni/$abi/libsrsendd_android.so" "$root/target/$triple/release/libsrsendd_android.so"
  if "$bin/llvm-readelf" -S "$jni/$abi/libsrsendd_android.so" | grep -qE '\.symtab|\.debug_'; then
    echo "the $abi library is not stripped"; exit 1
  fi
done
# The functions of the library, by the names the app calls them.
natives=$("$bin/llvm-nm" -D --defined-only "$jni/arm64-v8a/libsrsendd_android.so" | sed -n 's/.* Java_id_sentrixgroup_srsendd_Native_//p' | sort -u)
[ -n "$natives" ] || { echo "the library exports no function for the app"; exit 1; }

# Only the update test builds a debuggable release (see build.gradle.kts).
test_flag=()
[ "${SRSENDD_UPDATE_TEST:-}" = 1 ] && test_flag=(-PupdateTest=true)
(cd "$root/apps/android" && ./gradlew --no-daemon "${gradle_args[@]}" "${test_flag[@]}" "$task")
apk="$root/apps/android/app/build/outputs/apk/github/$kind/app-github-$kind.apk"
[ -f "$apk" ] || { echo "no $kind APK was built (unsigned?)"; exit 1; }

# The signature is valid, v2 or later, and there is exactly one signer.
apksigner=$(ls "$sdk"/build-tools/*/apksigner | sort -V | tail -1)
"$apksigner" verify --verbose --print-certs "$apk" | grep -E 'Verifies|Number of signers|SHA-256 digest|v[0-9] scheme' | sed 's/^/apksigner: /'
"$apksigner" verify "$apk" > /dev/null
signers=$("$apksigner" verify --verbose "$apk" | sed -n 's/^Number of signers: //p')
[ "$signers" = 1 ] || { echo "expected one signer, got $signers"; exit 1; }

# The package and the version inside the APK are the ones of this kind: the
# whole value between the quotes is compared, so the nightly package does not
# pass for the release and the release does not pass for the nightly.
aapt2=$(ls "$sdk"/build-tools/*/aapt2 | sort -V | tail -1)
badge=$("$aapt2" dump badging "$apk" | sed -n "s/^package: //p")
echo "$badge" | grep -qF "name='$package'" || { echo "wrong package, wanted $package: $badge"; exit 1; }
echo "$badge" | grep -qF "versionCode='$code'" || { echo "wrong versionCode, wanted $code: $badge"; exit 1; }
echo "$badge" | grep -qF "versionName='$name'" || { echo "wrong versionName, wanted $name: $badge"; exit 1; }

# A build for people is never debuggable.
if [ "${SRSENDD_UPDATE_TEST:-}" != 1 ] && "$aapt2" dump badging "$apk" | grep -q "application-debuggable"; then
  echo "the $kind APK is debuggable"; exit 1
fi

# Exactly the wanted kinds of processor, no more and no fewer.
got=$(unzip -Z1 "$apk" 'lib/*' | cut -d/ -f2 | sort -u | tr '\n' ' ')
[ "${got% }" = "$abis" ] || { echo "the $kind APK is for \"${got% }\", wanted \"$abis\""; exit 1; }

# R8 kept what the Rust library calls by name, and the functions the app calls in it.
dexdump=$(ls "$sdk"/build-tools/*/dexdump | sort -V | tail -1)
# shellcheck disable=SC2086
python3 "$root/apps/android/scripts/dex-check.py" "$dexdump" "$apk" $natives

# The self update is in this build and the GitHub permission with it.
"$aapt2" dump permissions "$apk" | grep -q REQUEST_INSTALL_PACKAGES || { echo "the github build lacks the install permission"; exit 1; }
# Android asks the person before every update: the permission to skip that must not come back.
case "$("$aapt2" dump permissions "$apk")" in
  *UPDATE_PACKAGES_WITHOUT_USER_ACTION*) echo "the APK may update without asking the person"; exit 1 ;;
esac

mkdir -p "$out"
cp "$apk" "$out/$file"
echo "built $out/$file ($package, versionName $name, versionCode $code)"
