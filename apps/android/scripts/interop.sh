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
via=
# How the emulator reaches the host: "wlan0" while its Wi-Fi is up.
route() { adb shell ip route get 10.0.2.2 2>/dev/null | tr -d '\r' | head -n1 || true; }
cleanup() {
  code=$?
  if [ "$code" != 0 ] && [ "$(route | cut -d' ' -f3)" != "$via" ]; then
    echo "NOTE: the emulator changed its network during the tests (was $via, now: $(route)). That is the emulator, not srsendd."
  fi
  for p in "${pids[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done
  adb shell rm -f /data/local/tmp/srsendd-ticket /data/local/tmp/srsendd-expect \
    /data/local/tmp/srsendd-send /data/local/tmp/srsendd-send-text >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

# Its Wi-Fi may come up some time after the boot. The tests begin once it has
# been there for three seconds, or after a minute without it.
up=0
for _ in $(seq 60); do
  if [ "$(route | cut -d' ' -f3)" = wlan0 ]; then up=$((up + 1)); else up=0; fi
  [ "$up" -ge 3 ] && break
  sleep 1
done
echo "== the emulator's network before the tests: $(route)"
via=$(route | cut -d' ' -f3)

# What went wrong on the phone, when it did. The app never logs a ticket.
phone_log() { adb logcat -d 2>/dev/null | grep -v 'GC freed' | grep -iE 'srsendd|FATAL|ANR in|ActivityTaskManager|AndroidRuntime|MediaProvider.*(denied|Denied)|SecurityException' | tail -n 80 || true; }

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
adb shell run-as "$pkg" rm -f files/out/ticket || true
instrument sendsToTheCommandLine "$work/send.out" &
pids+=($!)
for _ in $(seq 120); do
  adb shell run-as "$pkg" sh -c "'[ -s files/out/ticket ] && cat files/out/ticket'" >"$work/link" 2>/dev/null || true
  [ -s "$work/link" ] && break
  sleep 1
done
[ -s "$work/link" ] || { echo "the app wrote no link"; cat "$work/send.out"; phone_log; exit 1; }
mkdir -p "$work/got"
"$bin" -v recv "$(tr -d '\r\n' <"$work/link" | sed 's/.*#//')" --out "$work/got" --yes >"$work/recv-cli.out" 2>&1 || { cat "$work/recv-cli.out"; echo "--- the app's side"; cat "$work/send.out"; phone_log; echo "FAIL: CLI receive"; exit 1; }
wait "${pids[0]}" || true; pids=()
adb shell rm -f /data/local/tmp/srsendd-send
# When the app did not finish, the receiver's side is needed to tell who stopped first: it
# exited with success here, so show what it saw (no ticket is in its output).
passed "$work/send.out" || { echo "--- the CLI receiver finished with exit 0 and said:"; sed -E 's/srs2?endpoint[a-z0-9]+/<ticket>/g' "$work/recv-cli.out" | tail -n 60; cat "$work/send.out"; echo "FAIL: the app did not finish"; exit 1; }
adb shell run-as "$pkg" cat files/out/sent.sha256 | tr -d '\r' | sort >"$work/sent"
(cd "$work/got" && find . -type f -printf '%P\n' | while read -r f; do
  echo "$(sha256sum "$f" | cut -d' ' -f1)  $(basename "$f")"
done | sort) >"$work/gotsum"
diff "$work/sent" "$work/gotsum" || { echo "FAIL: hashes differ"; exit 1; }
echo "PASS: CLI received 3 files from the app, hashes match"

echo "== the app sends a text, the CLI receives"
adb shell "touch /data/local/tmp/srsendd-send-text && chmod 644 /data/local/tmp/srsendd-send-text"
adb shell run-as "$pkg" rm -f files/out/ticket || true
: >"$work/link"
instrument sendsATextToTheCommandLine "$work/text.out" &
pids+=($!)
for _ in $(seq 120); do
  adb shell run-as "$pkg" sh -c "'[ -s files/out/ticket ] && cat files/out/ticket'" >"$work/link" 2>/dev/null || true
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

# ---- scenarios where the CLI offers and the app is the receiver ---------------------

# cli_offer <name> <path>...: starts the CLI as sender, hands its ticket to the app.
cli_offer() {
  local name=$1; shift
  "$bin" --json send "$@" >"$work/$name.jsonl" 2>"$work/$name.err" &
  CLI_PID=$!
  pids+=($CLI_PID)
  for _ in $(seq 60); do [ -n "$(ticket_of "$work/$name.jsonl")" ] && break; sleep 1; done
  [ -n "$(ticket_of "$work/$name.jsonl")" ] || { echo "the CLI printed no ticket"; cat "$work/$name.err"; exit 1; }
  ticket_of "$work/$name.jsonl" >"$work/ticket-$name"
  adb push "$work/ticket-$name" /data/local/tmp/srsendd-ticket >/dev/null
  adb shell chmod 644 /data/local/tmp/srsendd-ticket
}
expect_of() { # expect_of <dir> -> hash  name lines
  (cd "$1" && find . -type f -printf '%P\n' | sort | while read -r f; do echo "$(sha256sum "$f" | cut -d' ' -f1)  $(basename "$f")"; done)
}
flag() { adb shell "touch /data/local/tmp/srsendd-$1 && chmod 644 /data/local/tmp/srsendd-$1"; }
unflag() { adb shell rm -f "/data/local/tmp/srsendd-$1" /data/local/tmp/srsendd-ticket /data/local/tmp/srsendd-expect /data/local/tmp/srsendd-phase; }
# What every CLI sender in this run said, with the tickets taken out, so that a
# failed check shows both sides.
cli_log() {
  local f
  for f in "$work"/*.jsonl "$work"/*.err; do
    [ -s "$f" ] || continue
    echo "--- the CLI side: $(basename "$f")"
    sed 's/"ticket":"[^"]*"/"ticket":"<removed>"/g' "$f" | tail -n 60
  done
}
check() { # check <label> <test> <out>
  passed "$3" || { cat "$3"; cli_log; phone_log; echo "FAIL: $1"; exit 1; }
  echo "PASS: $1"
}

echo "== the app declines an offer"
mkdir -p "$work/small"; head -c 300000 /dev/urandom >"$work/small/a.bin"
cli_offer decline "$work/small"
flag decline
instrument declinesAnOfferAndWritesNothing "$work/decline.out"
unflag decline
check "decline wrote nothing" x "$work/decline.out"
for _ in $(seq 20); do kill -0 "$CLI_PID" 2>/dev/null || break; sleep 1; done
if wait "$CLI_PID"; then echo "FAIL: the CLI sender succeeded after a decline"; exit 1; else echo "PASS: the CLI sender saw the decline"; fi

echo "== the app cancels while receiving"
mkdir -p "$work/cancelme"; head -c $((300 * 1048576)) /dev/urandom >"$work/cancelme/big.bin"
cli_offer cancel "$work/cancelme"
flag cancel
instrument cancelsWhileReceivingAndKeepsNothingPublished "$work/cancel.out"
unflag cancel
check "cancel kept nothing" x "$work/cancel.out"
kill "$CLI_PID" 2>/dev/null || true

echo "== an offer larger than the free space"
mkdir -p "$work/huge"; truncate -s 40G "$work/huge/huge.bin"
cli_offer full "$work/huge"
flag full
instrument anOfferThatDoesNotFitIsToldBeforeAnythingIsWritten "$work/full.out"
unflag full
check "full storage told before writing" x "$work/full.out"
kill "$CLI_PID" 2>/dev/null || true
rm -rf "$work/huge"

echo "== the app goes to the background mid transfer"
mkdir -p "$work/bg"; head -c $((150 * 1048576)) /dev/urandom >"$work/bg/bg.bin"
expect_of "$work/bg" >"$work/bg.expect"
cli_offer background "$work/bg"
adb push "$work/bg.expect" /data/local/tmp/srsendd-expect >/dev/null; adb shell chmod 644 /data/local/tmp/srsendd-expect
flag background
instrument aTransferRunsOnInTheBackground "$work/background.out"
unflag background
check "background transfer finished intact" x "$work/background.out"
kill "$CLI_PID" 2>/dev/null || true

echo "== kill the app mid transfer, then resume"
mkdir -p "$work/res"; head -c $((900 * 1048576)) /dev/urandom >"$work/res/res.bin"
expect_of "$work/res" >"$work/res.expect"
cli_offer resume "$work/res"
adb push "$work/res.expect" /data/local/tmp/srsendd-expect >/dev/null; adb shell chmod 644 /data/local/tmp/srsendd-expect
flag resume
adb shell "echo first > /data/local/tmp/srsendd-phase && chmod 644 /data/local/tmp/srsendd-phase"
adb shell run-as "$pkg" rm -f files/out/progress || true
instrument aTransferResumesAfterTheAppIsKilled "$work/resume1.out" &
FIRST=$!
pids+=($FIRST)
# Past several checkpoints (the app records resume state every 64 MiB written, and the
# disk side runs behind the network by up to a few chunks): killing at 8 percent of 900 MiB
# could land before the first one, and then there is rightly nothing to resume from.
percent=0
for _ in $(seq 240); do
  percent=$(adb shell run-as "$pkg" cat files/out/progress 2>/dev/null | tr -d '\r\n ' || true)
  [ "${percent:-0}" -ge 20 ] 2>/dev/null && break
  sleep 1
done
echo "killing the app at ${percent:-0}%"
[ "${percent:-0}" -ge 20 ] 2>/dev/null || { echo "FAIL: no progress to kill at"; phone_log; exit 1; }
adb shell am force-stop "$pkg"
kill "$FIRST" 2>/dev/null || true
sleep 3
adb shell "echo second > /data/local/tmp/srsendd-phase"
instrument aTransferResumesAfterTheAppIsKilled "$work/resume2.out"
unflag resume
passed "$work/resume2.out" || { echo "--- the first run of the app (killed)"; cat "$work/resume1.out"; }
check "resumed after the app was killed, hashes match" x "$work/resume2.out"
echo "resumed from $(adb shell run-as "$pkg" cat files/out/resumed-from | tr -d '\r') bytes"
kill "$CLI_PID" 2>/dev/null || true
