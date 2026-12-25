#!/usr/bin/env bash
# The self update on a running emulator: builds A (installed), B (newer, same
# key), C (newer, another key), a debug build (another package) and two nightly
# builds NA and NB (the nightly package, their own key), all made by the
# workflow with throwaway keys. A local server plays GitHub's releases, and its errors.
#
#   update-test.sh A.apk B.apk C.apk DEBUG.apk NIGHTLY_A.apk NIGHTLY_B.apk
#
# Expected: C, the debug build, the nightly build and an old build are all
# refused and the installed version stays; B is installed without anyone
# touching the screen. Then the nightly build, installed beside the normal app:
# it refuses the normal APK and a nightly release that is not a pre-release,
# and updates from NA to NB. Before that, every reason an update can fail
# for: the log names it and the Version row in Settings says it.
set -euo pipefail
A=$1; B=$2; C=$3; D=$4; NA=$5; NB=$6
normal=id.sentrixgroup.srsendd
nightly=id.sentrixgroup.srsendd.nightly
# The app under test: the normal one first, the nightly build later.
pkg=$normal
here=$(mktemp -d)
serve="$here/serve"; mkdir -p "$serve"
port=8765

# Whether exactly this package is installed. The list is read whole first: a
# grep that stops at the first match would end the pipe early, which pipefail
# counts as a failure.
has_package() {
  local list
  list=$(adb shell pm list packages | tr -d '\r')
  printf '%s\n' "$list" | grep -x "package:$1" > /dev/null
}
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

# What GitHub's "release by tag" says for the nightly release: one fixed APK
# name, and nightly.json with the versionCode, both in SHA256SUMS.
publish_nightly() { # versionCode file [prerelease]
  local code=$1 file=$2 pre=${3:-true} name=srsendd-nightly-android.apk
  cp "$file" "$serve/$name"
  printf '{"versionCode": %s, "versionName": "0.1.0-nightly.%s+abc1234", "commit": "abc1234"}\n' "$code" "$code" > "$serve/nightly.json"
  (cd "$serve" && sha256sum "$name" nightly.json > SHA256SUMS)
  cat > "$serve/nightly-release.json" <<JSON
{"tag_name":"nightly","draft":false,"prerelease":$pre,"assets":[
 {"name":"$name","browser_download_url":"http://10.0.2.2:$port/$name"},
 {"name":"nightly.json","browser_download_url":"http://10.0.2.2:$port/nightly.json"},
 {"name":"SHA256SUMS","browser_download_url":"http://10.0.2.2:$port/SHA256SUMS"}]}
JSON
}

python3 "$(dirname "$0")/update-server.py" "$port" "$serve" > "$here/http.log" 2>&1 &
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
setup() { # file, the release information it reads
  adb install -r "$1" > /dev/null
  adb install -r -i "$pkg" "$1" > /dev/null
  [ -n "$(adb shell dumpsys package "$pkg" | grep "installerPackageName=$pkg")" ] || fail "the test setup did not make the app its own installer"
  adb shell appops set "$pkg" REQUEST_INSTALL_PACKAGES allow
  adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
  start=$(code_of)
  echo "installed $pkg versionCode $start"
  adb shell "run-as $pkg sh -c 'mkdir -p files && echo http://10.0.2.2:$port/$2 > files/update-endpoint.txt'"
}

# How the local server answers: nothing for the files, "status 500" for an error
# on every request, "fail 2 503" for an error on the next two.
mode() { printf '%s\n' "$*" > "$serve/.mode"; }
# Whether the app's update log has this line since the last check began.
logged() { [ -n "$(adb logcat -d -s srsendd-update:V | grep "$1" || true)" ]; }
wait_log() { # line, tries of 2 s
  for _ in $(seq "$2"); do
    logged "$1" && return 0
    sleep 2
  done
  return 1
}
screen() { adb shell uiautomator dump /sdcard/srsendd-ui.xml > /dev/null 2>&1 || true; adb shell cat /sdcard/srsendd-ui.xml 2> /dev/null || true; }
# Whether Settings shows this text: opens the Settings tab and looks down the page.
shown() {
  local at ui
  for _ in $(seq 12); do
    ui=$(screen)
    case "$ui" in *"text=\"$1\""*) return 0 ;; esac
    at=$(printf '%s' "$ui" | python3 -c '
import re, sys
m = re.search(r"text=\"Settings\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"", sys.stdin.read())
print("%d %d" % ((int(m[1]) + int(m[3])) // 2, (int(m[2]) + int(m[4])) // 2) if m else "")')
    # shellcheck disable=SC2086
    if [ -n "$at" ]; then adb shell input tap $at; sleep 1; fi
    adb shell input swipe 540 1700 540 500 300
    sleep 2
  done
  echo "--- what the screen says"
  printf '%s' "$ui" | grep -o 'text="[^"]\{1,\}"' | tr '\n' ' ' || true
  echo
  return 1
}

check() { # starts the app, which turns updates on and checks at once
  adb logcat -c
  adb shell am force-stop "$pkg"
  local out pid=""
  out=$(adb shell am start -W -n "$pkg/$normal.MainActivity" --ez srsendd.update_test true 2>&1 | tr -d '\r') || fail "am start failed: $out"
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
  expect_refusal "$1" "$4"
}
expect_refusal() { # label reason, after something was published
  check
  for _ in $(seq 60); do
    adb logcat -d -s srsendd-update:V | grep -q "refused: $2" && break
    sleep 2
  done
  adb logcat -d -s srsendd-update:V | grep -q "refused: $2" || fail "$1: no refusal ($2)"
  [ "$(code_of)" = "$start" ] || fail "$1: the installed version changed"
  echo "ok   $1 was refused ($2), versionCode still $start"
}

# ---- An install the person does not allow. The system installs an update of an
# app by itself without asking, but not twice in a short time: after one such
# update, with that time made long, it asks, and Back says no.
adb install -r "$A" > /dev/null
adb shell appops set "$pkg" REQUEST_INSTALL_PACKAGES allow
adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
start=$(code_of)
adb shell "run-as $pkg sh -c 'mkdir -p files && echo http://10.0.2.2:$port/latest.json > files/update-endpoint.txt'"
adb shell pm set-silent-updates-policy --throttle-time 3600 > /dev/null
mode ""
publish 0.1.1 "$B"
check
for _ in $(seq 90); do
  [ "$(code_of)" != "$start" ] && break
  sleep 2
done
[ "$(code_of)" != "$start" ] || fail "before the cancelled install: the first update was not installed"
adb install -r -d "$A" > /dev/null || fail "before the cancelled install: cannot go back to the first build"
[ "$(code_of)" = "$start" ] || fail "before the cancelled install: the first build is not installed again"
check
wait_log "installer says -1" 60 || fail "an install by an app that is not its own installer: the system did not ask"
for _ in $(seq 6); do
  sleep 4
  logged "failed: NotInstalled" && break
  adb shell input keyevent KEYCODE_BACK
done
logged "failed: NotInstalled" || fail "a cancelled install: the log does not say NotInstalled"
[ "$(code_of)" = "$start" ] || fail "a cancelled install changed the installed version"
shown "The install was refused or cancelled" || fail "a cancelled install: Settings does not say so"
echo "ok   a cancelled install: nothing installed, and Settings says so"
adb shell pm set-silent-updates-policy --reset > /dev/null

setup "$A" latest.json

# One reason: what the log names it, and what Settings says. Nothing is installed.
reason() { # label, name in the log, text in Settings
  check
  wait_log "failed: $2" 60 || fail "$1: the log does not say $2"
  [ "$(code_of)" = "$start" ] || fail "$1: the installed version changed"
  shown "$3" || fail "$1: Settings does not say \"$3\""
  echo "ok   $1: $2, and Settings says \"$3\""
}
publish 0.1.1 "$B"
# No connection: nothing listens on the next port.
adb shell "run-as $pkg sh -c 'echo http://10.0.2.2:$((port + 1))/latest.json > files/update-endpoint.txt'"
reason "no connection" NoConnection "No connection. It will try again"
logged "trying again (3 of 3)" || fail "no connection: it was not tried three more times"
echo "ok   no connection was tried again three times first"
adb shell "run-as $pkg sh -c 'echo http://10.0.2.2:$port/latest.json > files/update-endpoint.txt'"
mode status 500
reason "GitHub does not answer (HTTP 500)" NoAnswer "GitHub did not answer. It will try again"
logged "trying again (3 of 3)" || fail "HTTP 500: it was not tried three more times"
echo "ok   HTTP 500 was tried again three times first"
for status in 403 429; do
  mode status "$status"
  reason "too many requests (HTTP $status)" TooMany "Too many requests to GitHub. Try again later"
  if logged "trying again"; then fail "HTTP $status was tried again"; fi
done
# Two errors, then an answer: the check goes on and finds nothing newer.
publish 0.1.0 "$A"
mode fail 2 503
check
wait_log "nothing newer" 60 || fail "two errors and then an answer: the check did not go on"
logged "trying again (2 of 3)" || fail "two errors and then an answer: it was not tried again twice"
if logged "failed:"; then fail "two errors and then an answer: it said failed"; fi
echo "ok   two errors of the server, then an answer: the check went on"
mode ""
# The download is not the file the checksum list names.
publish 0.1.1 "$B"
sed -i 's/^[0-9a-f]\{64\}/0000000000000000000000000000000000000000000000000000000000000000/' "$serve/SHA256SUMS"
reason "a download that does not match" NoMatch "The file did not match. Nothing was installed"

# Other signer: the right package and a newer code, signed with another key.
refused "another signer" 0.1.1 "$C" OtherSigner
# Another package: the debug build is a different application.
refused "another package" 0.1.2 "$D" OtherPackage
# Not what the release says: version 0.1.2 announced, an older APK delivered.
refused "an older build" 0.1.2 "$A" 'Not\|Wrong'

# The nightly build is another application, with another key: not for the normal app.
refused "the nightly build" 0.1.1 "$NB" OtherPackage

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
normal_code=$now

# ---- The nightly build, beside the normal app.
pkg=$nightly
setup "$NA" nightly-release.json
[ "$(pkg=$normal; code_of)" = "$normal_code" ] || fail "installing the nightly build changed the normal app"
has_package "$normal" || fail "the normal app is gone"
has_package "$nightly" || fail "the nightly build is not installed"
echo "ok   the normal app ($normal_code) and the nightly build ($start) are installed side by side"

# The normal APK is another application: not for the nightly build, even from the nightly release.
publish_nightly 2 "$B"
expect_refusal "the normal APK" OtherPackage

# The nightly release has to be marked as a pre-release.
publish_nightly 2 "$NB" false
check
for _ in $(seq 60); do
  adb logcat -d -s srsendd-update:V | grep -q "failed: Other: .*not a release for this app" && break
  sleep 2
done
adb logcat -d -s srsendd-update:V | grep -q "failed: Other: .*not a release for this app" || fail "a nightly release that is not a pre-release was not refused"
[ "$(code_of)" = "$start" ] || fail "a nightly release that is not a pre-release was installed"
echo "ok   a nightly release that is not a pre-release was refused, versionCode still $start"

# Not the build nightly.json names: versionCode 3 announced, NB (2) delivered.
publish_nightly 3 "$NB"
expect_refusal "a build nightly.json does not name" WrongVersion

# The real nightly update: NA to NB.
publish_nightly 2 "$NB"
check
for _ in $(seq 90); do
  [ "$(code_of)" != "$start" ] && break
  sleep 2
done
now=$(code_of)
[ "$now" = 2 ] || fail "the nightly versionCode is $now, wanted 2"
echo "ok   the nightly build updated from $start to $now with no one touching the screen"
[ "$(pkg=$normal; code_of)" = "$normal_code" ] || fail "the nightly update changed the normal app"
has_package "$normal" || fail "the normal app is gone"
has_package "$nightly" || fail "the nightly build is gone"
echo "ok   both are still installed: $normal $normal_code, $nightly $now"
echo "update test passed"
