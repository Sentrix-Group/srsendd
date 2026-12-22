#!/usr/bin/env bash
# The app on an emulator against the Linux command line, in both directions.
#
#   interop.sh <srsendd binary> [size in MiB of the big file]
#
# Needs a running emulator, adb, and the debug and test APKs installed. Tickets
# go through files, never through arguments that are printed or logs.
set -euo pipefail
set +x

bin=$(realpath "$1")
mib=${2:-20}
pkg=id.sentrixgroup.srsendd.debug
runner=$pkg.test/androidx.test.runner.AndroidJUnitRunner
cls=id.sentrixgroup.srsendd.InteropTest
work=$(mktemp -d)
pids=()
cleanup() {
  for p in "${pids[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done
  adb shell rm -f /data/local/tmp/srsendd-ticket /data/local/tmp/srsendd-expect \
    /data/local/tmp/srsendd-send /data/local/tmp/srsendd-send-text >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

# What went wrong on the phone, when it did. The app never logs a ticket.
phone_log() { adb logcat -d 2>/dev/null | grep -iE 'srsendd|FATAL|ANR in|ActivityTaskManager|AndroidRuntime|MediaProvider.*(denied|Denied)|SecurityException' | tail -n 80 || true; }

ticket_of() { grep -o '"ticket":"[^"]*"' "$1" | head -n1 | cut -d'"' -f4; }

instrument() { # test name -> output file
  adb shell am instrument -w -e class "$cls#$1" "$runner" >"$2" 2>&1 || true
}
passed() { grep -q '^OK (1 test)' "$1"; }

echo "== CLI sends, the app receives ($mib MiB)"
mkdir -p "$work/pack/sub"
printf 'hello from the command line\n' >"$work/pack/small.txt"
head -c $((mib * 1048576)) /dev/urandom >"$work/pack/big.bin"
head -c 123457 /dev/urandom >"$work/pack/sub/odd.bin"
(cd "$work/pack" && find . -type f -printf '%P\n' | sort | while read -r f; do
  echo "$(sha256sum "$f" | cut -d' ' -f1)  $(basename "$f")"
done) >"$work/expect"
"$bin" --json send "$work/pack" >"$work/send.jsonl" 2>"$work/send.err" &
pids+=($!)
for _ in $(seq 60); do [ -n "$(ticket_of "$work/send.jsonl")" ] && break; sleep 1; done
[ -n "$(ticket_of "$work/send.jsonl")" ] || { echo "the CLI printed no ticket"; cat "$work/send.err"; exit 1; }
ticket_of "$work/send.jsonl" >"$work/ticket"
adb push "$work/ticket" /data/local/tmp/srsendd-ticket >/dev/null
adb push "$work/expect" /data/local/tmp/srsendd-expect >/dev/null
adb shell chmod 644 /data/local/tmp/srsendd-ticket /data/local/tmp/srsendd-expect
instrument receivesFromTheCommandLine "$work/recv.out"
adb shell rm -f /data/local/tmp/srsendd-ticket /data/local/tmp/srsendd-expect
passed "$work/recv.out" || { cat "$work/recv.out"; echo "FAIL: the app did not receive intact"; exit 1; }
echo "PASS: app received 3 files, hashes match"
kill "${pids[0]}" 2>/dev/null || true; pids=()

echo "== the app sends files, the CLI receives"
adb shell "touch /data/local/tmp/srsendd-send && chmod 644 /data/local/tmp/srsendd-send"
adb shell "rm -f /sdcard/Android/data/$pkg/files/ticket" || true
instrument sendsToTheCommandLine "$work/send.out" &
pids+=($!)
for _ in $(seq 120); do
  adb shell "[ -s /sdcard/Android/data/$pkg/files/ticket ] && cat /sdcard/Android/data/$pkg/files/ticket" >"$work/link" 2>/dev/null || true
  [ -s "$work/link" ] && break
  sleep 1
done
[ -s "$work/link" ] || { echo "the app wrote no link"; cat "$work/send.out"; phone_log; exit 1; }
mkdir -p "$work/got"
"$bin" recv "$(tr -d '\r\n' <"$work/link" | sed 's/.*#//')" --out "$work/got" --yes >"$work/recv-cli.out" 2>&1 || { cat "$work/recv-cli.out"; echo "FAIL: CLI receive"; exit 1; }
wait "${pids[0]}" || true; pids=()
adb shell rm -f /data/local/tmp/srsendd-send
passed "$work/send.out" || { cat "$work/send.out"; echo "FAIL: the app did not finish"; exit 1; }
adb shell cat "/sdcard/Android/data/$pkg/files/sent.sha256" | tr -d '\r' | sort >"$work/sent"
(cd "$work/got" && find . -type f -printf '%P\n' | while read -r f; do
  echo "$(sha256sum "$f" | cut -d' ' -f1)  $(basename "$f")"
done | sort) >"$work/gotsum"
diff "$work/sent" "$work/gotsum" || { echo "FAIL: hashes differ"; exit 1; }
echo "PASS: CLI received 3 files from the app, hashes match"

echo "== the app sends a text, the CLI receives"
adb shell "touch /data/local/tmp/srsendd-send-text && chmod 644 /data/local/tmp/srsendd-send-text"
adb shell "rm -f /sdcard/Android/data/$pkg/files/ticket" || true
: >"$work/link"
instrument sendsATextToTheCommandLine "$work/text.out" &
pids+=($!)
for _ in $(seq 120); do
  adb shell "[ -s /sdcard/Android/data/$pkg/files/ticket ] && cat /sdcard/Android/data/$pkg/files/ticket" >"$work/link" 2>/dev/null || true
  [ -s "$work/link" ] && break
  sleep 1
done
[ -s "$work/link" ] || { echo "the app wrote no link"; cat "$work/text.out"; phone_log; exit 1; }
"$bin" recv "$(tr -d '\r\n' <"$work/link" | sed 's/.*#//')" --out "$work/got" --yes >"$work/text-cli.out" 2>&1 || { cat "$work/text-cli.out"; echo "FAIL: CLI receive text"; exit 1; }
wait "${pids[0]}" || true; pids=()
adb shell rm -f /data/local/tmp/srsendd-send-text
grep -q 'a text from the phone' "$work/text-cli.out" || { echo "FAIL: the text did not arrive"; exit 1; }
passed "$work/text.out" || { cat "$work/text.out"; echo "FAIL: the app did not finish"; exit 1; }
echo "PASS: text arrived"
