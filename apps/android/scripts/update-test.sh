#!/usr/bin/env bash
# The self update on a running emulator: builds A (installed), B (newer, same
# key), C (newer, another key) and a debug build (another package), all made by
# the workflow with throwaway keys. A local server plays GitHub's releases.
#
#   update-test.sh A.apk B.apk C.apk DEBUG.apk
#
# Expected: C, the debug build and an old build are all refused and the
# installed version stays; B is installed without anyone touching the screen.
set -euo pipefail
A=$1; B=$2; C=$3; D=$4
pkg=id.sentrixgroup.srsendd
here=$(mktemp -d)
serve="$here/serve"; mkdir -p "$serve"
port=8765

code_of() { adb shell dumpsys package "$pkg" | sed -n 's/.*versionCode=\([0-9]*\).*/\1/p' | head -1; }
fail() {
  echo "FAIL: $*"
  adb logcat -d -s srsendd-update:V | tail -20
  echo "--- what the system knows about the install"
  adb shell dumpsys package "$pkg" | grep -E 'installerPackageName|installInitiatingPackageName|firstInstallTime|lastUpdateTime|versionCode=' | head -8 || true
  adb shell dumpsys notification --noredact 2>/dev/null | grep -iE 'pkg=id.sentrixgroup|updates_ready|Update ready' | head -4 || true
  echo "--- the app's own log"
  local pid
  pid=$(adb shell pidof "$pkg" 2>/dev/null | tr -d '\r' || true)
  if [ -n "$pid" ]; then adb logcat -d --pid="$pid" | tail -40 || true; else echo "(the app is not running)"; fi
  echo "--- background jobs of the app"
  adb shell dumpsys jobscheduler 2>/dev/null | grep -B1 -A12 "$pkg" | head -60 || true
  echo "--- the local server's log"
  tail -20 "$here/http.log" 2>/dev/null || true
  echo "--- the installer and crashes"
  adb logcat -d | grep -E 'PackageInstaller|AndroidRuntime|InstallInstalling|PackageManager.*(srsendd|Failure)' | tail -30 || true
  exit 1
}

# What GitHub's "latest release" says for a given version and file.
publish() { # version file
  local version=$1 file=$2 name="srsendd-$1-android.apk"
  cp "$file" "$serve/$name"
  (cd "$serve" && sha256sum "$name" > SHA256SUMS)
  cat > "$serve/latest.json" <<JSON
{"tag_name":"v$version","draft":false,"prerelease":false,"assets":[
 {"name":"$name","browser_download_url":"http://10.0.2.2:$port/$name"},
 {"name":"SHA256SUMS","browser_download_url":"http://10.0.2.2:$port/SHA256SUMS"}]}
JSON
}

(cd "$serve" && python3 -m http.server "$port" --bind 0.0.0.0 > "$here/http.log" 2>&1) &
server=$!
trap 'kill $server 2>/dev/null || true' EXIT

# A fresh emulator says it has booted before it is ready: the user may still be
# locked (the app's own storage is not there yet) and the system is busy. Wait
# until the system answers and has been quiet for a few polls, and fail loudly
# if that takes too long.
wait_ready() {
  local calm=0 boot anim unlocked pm
  for _ in $(seq 120); do
    boot=$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)
    anim=$(adb shell getprop init.svc.bootanim 2>/dev/null | tr -d '\r' || true)
    unlocked=$(adb shell dumpsys user 2>/dev/null | grep -c 'State: RUNNING_UNLOCKED' || true)
    pm=$(adb shell pm path android 2>/dev/null | tr -d '\r' || true)
    if [ "$boot" = 1 ] && [ "$anim" != running ] && [ "${unlocked:-0}" -ge 1 ] && [ -n "$pm" ]; then
      calm=$((calm + 1))
    else
      calm=0
    fi
    [ "$calm" -ge 5 ] && { echo "the emulator is ready (booted, unlocked, quiet)"; return 0; }
    sleep 2
  done
  fail "the emulator was not ready after 240 s (boot=$boot anim=$anim unlocked=$unlocked)"
}
wait_ready

# The app is installed as if by the GitHub build's own installer, and may
# install packages (the one-time "install unknown apps" permission). The system
# only takes a name as the installer when that package exists, so the app is
# installed once and then installed again with its own name: this is the state
# after its first update, the only one in which no tap is needed.
adb install -r "$A" > /dev/null
adb install -r -i "$pkg" "$A" > /dev/null
[ -n "$(adb shell dumpsys package "$pkg" | grep "installerPackageName=$pkg")" ] || fail "the test setup did not make the app its own installer"
adb shell appops set "$pkg" REQUEST_INSTALL_PACKAGES allow
adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
start=$(code_of)
echo "installed versionCode $start"
adb shell "run-as $pkg sh -c 'mkdir -p files && echo http://10.0.2.2:$port/latest.json > files/update-endpoint.txt'"

check() { # starts the app, which turns updates on and checks at once
  adb logcat -c
  adb shell am force-stop "$pkg"
  local out pid=""
  out=$(adb shell am start -W -n "$pkg/.MainActivity" --ez srsendd.update_test true 2>&1 | tr -d '\r') || fail "am start failed: $out"
  case "$out" in
    *"Status: ok"*) ;;
    *) fail "the app did not start: $out" ;;
  esac
  for _ in $(seq 10); do
    pid=$(adb shell pidof "$pkg" 2>/dev/null | tr -d '\r' || true)
    [ -n "$pid" ] && break
    sleep 1
  done
  [ -n "$pid" ] || fail "the app started and is not running"
  # The app says so when a check begins: if it never does, nothing below can be refused.
  for _ in $(seq 45); do
    [ -n "$(adb logcat -d -s srsendd-update:V | grep 'check started')" ] && return 0
    sleep 2
  done
  fail "the app did not begin a check within 90 s"
}
refused() { # label version file reason
  publish "$2" "$3"
  check
  for _ in $(seq 60); do
    adb logcat -d -s srsendd-update:V | grep -q "refused: $4" && break
    sleep 2
  done
  adb logcat -d -s srsendd-update:V | grep -q "refused: $4" || fail "$1: no refusal ($4)"
  [ "$(code_of)" = "$start" ] || fail "$1: the installed version changed"
  echo "ok   $1 was refused ($4), versionCode still $start"
}

# Other signer: the right package and a newer code, signed with another key.
refused "another signer" 0.1.1 "$C" OtherSigner
# Another package: the debug build is a different application.
refused "another package" 0.1.2 "$D" OtherPackage
# Not what the release says: version 0.1.2 announced, an older APK delivered.
refused "an older build" 0.1.2 "$A" 'Not\|Wrong'

# The real update: same package, same key, newer.
publish 0.1.1 "$B"
check
for _ in $(seq 90); do
  [ "$(code_of)" != "$start" ] && break
  sleep 2
done
now=$(code_of)
[ "$now" != "$start" ] || fail "the update was not installed"
want=$(( start + 100 ))
[ "$now" = "$want" ] || fail "versionCode is $now, wanted $want"
echo "ok   updated from $start to $now with no one touching the screen"
# The app is still ours, with the same data folder and signer.
[ -n "$(adb shell dumpsys package "$pkg" | grep "installerPackageName=$pkg")" ] && echo "ok   still installed by itself"
adb shell "run-as $pkg ls files" > /dev/null && echo "ok   the app data is still there"
echo "update test passed"
