#!/usr/bin/env bash
# The tests that need no other side, on a running emulator: the screens, the
# summary reader, the URI rules. Pulls the pictures of the screens to the
# directory given.
#
#   device-tests.sh <directory for the screenshots>
set -euo pipefail

out=$(realpath -m "$1")
pkg=id.sentrixgroup.srsendd.debug
runner=$pkg.test/androidx.test.runner.AndroidJUnitRunner
log=$(mktemp)
trap 'rm -f "$log"' EXIT

adb shell rm -rf "/sdcard/Android/data/$pkg/files/screens" || true
adb shell am instrument -w "$runner" >"$log" 2>&1 || true
cat "$log" | grep -vE '^INSTRUMENTATION_(STATUS|STATUS_CODE)' | tail -n 40
mkdir -p "$out"
adb pull "/sdcard/Android/data/$pkg/files/screens/." "$out" >/dev/null || true
echo "screenshots: $(find "$out" -name '*.png' | wc -l)"
grep -qE '^OK \([0-9]+ tests?\)' "$log" || { echo "FAIL: device tests"; exit 1; }
echo "PASS: device tests"
