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

adb shell run-as "$pkg" rm -rf files/out/screens || true
adb shell am instrument -w "$runner" >"$log" 2>&1 || true
grep -vE '^INSTRUMENTATION_(STATUS|STATUS_CODE)' "$log" | sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g' | tail -n 40 || true
# Every failure with its whole stack: all from the first failure on. No ticket is printed.
sed -n '/^1) /,$p' "$log" | grep -vE '^INSTRUMENTATION_(STATUS|STATUS_CODE)' |
    sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g' || true
mkdir -p "$out"
adb exec-out run-as "$pkg" tar -c -C files/out/screens . | tar -x -C "$out" || true
adb shell run-as "$pkg" cat files/out/directwrite.txt 2>/dev/null | tr -d '\r' || true
adb shell run-as "$pkg" cat files/out/publish.txt 2>/dev/null | tr -d '\r' || true
adb shell run-as "$pkg" cat files/out/openfolder.txt 2>/dev/null | tr -d '\r' || true
echo "screenshots: $(find "$out" -name '*.png' | wc -l)"
grep -qE '^OK \([0-9]+ tests?\)' "$log" || { echo "FAIL: device tests"; exit 1; }
echo "PASS: device tests"
