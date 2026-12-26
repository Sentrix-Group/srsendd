#!/usr/bin/env bash
# What the GitHub build says after the system installer answered, on a running
# emulator: the device test InstallAnswerTest alone, in the debug build.
#
#   install-answer-test.sh APP_DEBUG.apk TEST_DEBUG.apk
set -euo pipefail
app=$1; tests=$2
pkg=id.sentrixgroup.srsendd.debug
log=$(mktemp)
trap 'rm -f "$log"' EXIT

adb install -r "$app" > /dev/null
adb install -r "$tests" > /dev/null
adb shell am instrument -w -e class id.sentrixgroup.srsendd.InstallAnswerTest \
  "$pkg.test/androidx.test.runner.AndroidJUnitRunner" > "$log" 2>&1 || true
grep -vE '^INSTRUMENTATION_(STATUS|STATUS_CODE)' "$log" | tail -n 40 || true
grep -qE '^OK \(2 tests\)' "$log" || { echo "FAIL: what the app says after the installer answered"; exit 1; }
echo "PASS: what the app says after the installer answered"
