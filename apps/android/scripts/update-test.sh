#!/usr/bin/env bash
# The update check on a running emulator: builds A (installed) and B (newer) of
# the normal app and two nightly builds NA and NB, made by the workflow with
# throwaway keys. A local server plays GitHub's releases, and its errors.
#
#   update-test.sh A.apk B.apk NIGHTLY_A.apk NIGHTLY_B.apk
#
# Expected: a check says that the newer version is out and downloads nothing,
# and "Update" opens the APK of that version in the browser. The installed
# version never changes. Before that, the reasons a check can fail for: the
# log names each and the Version row in Settings says it. Then the same for
# the nightly build, which also refuses a nightly release that is not a
# pre-release.
set -euo pipefail
A=$1; B=$2; NA=$3; NB=$4
# The version of the builds, and the one after it for the release made up here.
cur=$(python3 "$(dirname "$0")/version.py" name)
next=${cur%.*}.$((${cur##*.} + 1))
normal=id.sentrixgroup.srsendd
nightly=id.sentrixgroup.srsendd.nightly
# The app under test: the normal one first, the nightly build later.
pkg=$normal
here=$(mktemp -d)
serve="$here/serve"; mkdir -p "$serve"
port=8765

code_of() { adb shell dumpsys package "$pkg" | sed -n 's/.*versionCode=\([0-9]*\).*/\1/p' | head -1; }
fail() {
  echo "FAIL: $*"
  adb logcat -d -s srsendd-update:V | tail -20
  echo "--- the app's own log"
  local pid
  pid=$(adb shell pidof "$pkg" 2>/dev/null | tr -d '\r' || true)
  if [ -n "$pid" ]; then adb logcat -d --pid="$pid" | tail -40 || true; else echo "(the app is not running)"; fi
  echo "--- background jobs of the app"
  adb shell dumpsys jobscheduler 2>/dev/null | grep -B1 -A12 "$pkg" | head -60 || true
  echo "--- the local server's log"
  tail -20 "$here/http.log" 2>/dev/null || true
  echo "--- crashes"
  adb logcat -d | grep -E 'AndroidRuntime' | tail -30 || true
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
  printf '{"versionCode": %s, "versionName": "'"$cur"'-nightly.%s+abc1234", "commit": "abc1234"}\n' "$code" "$code" > "$serve/nightly.json"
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

setup() { # file, the release information it reads
  adb install -r "$1" > /dev/null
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

check() { # starts the app, which turns the check on and checks at once
  # Stop it first: the run before may still be trying again, and its line
  # would land in the log after it was emptied.
  adb shell am force-stop "$pkg"
  adb logcat -c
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
# The check found a newer version: the log and Settings say so.
out() { # label, the line in Settings
  wait_log "a newer version is out" 60 || fail "$1: the check did not say that a newer version is out"
  shown "$2" || fail "$1: Settings does not say \"$2\""
  echo "ok   $1: \"$2\""
}
# "Update" opens the APK of that version, also after the app was closed.
# Nothing is downloaded or installed. The browser it opened is closed again.
opened() { # label, the address
  adb shell am force-stop "$pkg"
  adb logcat -c
  adb shell am start -W -n "$pkg/$normal.MainActivity" --ez srsendd.update_test true --ez srsendd.update_open true > /dev/null 2>&1 || fail "$1: the app did not start"
  wait_log "opening $2" 30 || fail "$1: Update did not open $2"
  local kept browser
  # The folder is not there when nothing was ever downloaded: ls then fails.
  kept=$(adb shell "run-as $pkg sh -c 'ls cache/updates 2>/dev/null'" | tr -d '\r' || true)
  [ -z "$kept" ] || fail "$1: something was downloaded: $kept"
  [ "$(code_of)" = "$start" ] || fail "$1: the installed version changed"
  adb shell input keyevent KEYCODE_HOME || true
  browser=$(adb shell cmd package resolve-activity --brief -a android.intent.action.VIEW -d https://github.com/ 2>/dev/null | tr -d '\r' | tail -1 | cut -d/ -f1 || true)
  case "$browser" in *.*) adb shell am force-stop "$browser" || true ;; esac
  echo "ok   $1: Update opens $2"
}

setup "$A" latest.json

# One reason: what the log names it, and what Settings says. Nothing is installed.
reason() { # label, name in the log, text in Settings
  check
  wait_log "failed: $2" 60 || fail "$1: the log does not say $2"
  [ "$(code_of)" = "$start" ] || fail "$1: the installed version changed"
  shown "$3" || fail "$1: Settings does not say \"$3\""
  echo "ok   $1: $2, and Settings says \"$3\""
}
publish "$next" "$B"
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
publish "$cur" "$A"
mode fail 2 503
check
wait_log "nothing newer" 60 || fail "two errors and then an answer: the check did not go on"
# Two errors make two more tries, whichever check met them.
again=$(adb logcat -d -s srsendd-update:V | grep -c "trying again" || true)
[ "$again" -ge 2 ] || fail "two errors and then an answer: tried again $again times, not twice"
if logged "failed:"; then fail "two errors and then an answer: it said failed"; fi
echo "ok   two errors of the server, then an answer: the check went on"
mode ""
publish "$next" "$B"
check
out "the normal app" "srsendd $next is out"
normal_code=$start

# ---- The nightly build, beside the normal app.
pkg=$nightly
setup "$NA" nightly-release.json
[ "$(pkg=$normal; code_of)" = "$normal_code" ] || fail "installing the nightly build changed the normal app"
echo "ok   the normal app ($normal_code) and the nightly build ($start) are installed side by side"

# The nightly release has to be marked as a pre-release.
publish_nightly 2 "$NB" false
check
wait_log "failed: Other: .*not a release for this app" 60 || fail "a nightly release that is not a pre-release was not refused"
echo "ok   a nightly release that is not a pre-release was refused"

# nightly.json has to be the file the checksum list names.
publish_nightly 2 "$NB"
sed -i '/nightly.json/s/^[0-9a-f]\{64\}/0000000000000000000000000000000000000000000000000000000000000000/' "$serve/SHA256SUMS"
reason "a nightly.json that does not match" NoMatch "The file did not match. Try again later"

publish_nightly 2 "$NB"
check
out "the nightly build" "srsendd $cur-nightly.2+abc1234 is out"

# Update, last: it puts a browser on the screen.
downloads=https://github.com/Sentrix-Group/srsendd/releases/download
opened "the nightly build" "$downloads/nightly/srsendd-nightly-android.apk"
pkg=$normal
start=$normal_code
opened "the normal app" "$downloads/v$next/srsendd-$next-android.apk"

# The normal app has nothing to tell any more, for the tests after this one.
publish "$cur" "$A"
check
wait_log "nothing newer" 60 || fail "the normal app did not check again"
echo "update test passed"
