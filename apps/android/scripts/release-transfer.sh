#!/usr/bin/env bash
# Real transfers with a release build on the emulator, the build R8 has shrunk.
# The device tests run on debug builds, so without this nothing would notice a
# release that R8 broke.
#
#   release-transfer.sh <srsendd binary> receive send
#       the release build that is installed: the command line sends it a small
#       file, then the app sends one to the command line. The hashes must match.
#   release-transfer.sh <srsendd binary> --published APK receive
#       installs the APK as people get it (arm64 only, not debuggable) first.
#       Ends with code 3 and a note when the emulator runs no arm64 code.
#
# The app is driven from outside, as a person would: a link that is tapped, a
# file that is shared, taps on the screen. The ticket is never printed.
set -euo pipefail
set +x
here=$(cd "$(dirname "$0")" && pwd)
bin=$(realpath "$1"); shift
pkg=id.sentrixgroup.srsendd
main=$pkg/id.sentrixgroup.srsendd.MainActivity
work=$(mktemp -d)
sender=
trap '[ -n "$sender" ] && kill "$sender" 2>/dev/null; rm -rf "$work"' EXIT

screen() {
  adb shell rm -f /sdcard/srsendd-ui.xml > /dev/null 2>&1 || true
  adb shell uiautomator dump /sdcard/srsendd-ui.xml > /dev/null 2>&1 || true
  adb shell cat /sdcard/srsendd-ui.xml 2> /dev/null || true
}
scrub() { sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g'; }
fail() {
  echo "FAIL: $*"
  echo "--- what the screen says"
  screen | grep -o 'text="[^"]\{1,\}"' | tr '\n' ' ' | scrub || true
  echo
  echo "--- the app's log (it never logs a ticket)"
  adb logcat -d 2>/dev/null | grep -E 'AndroidRuntime|FATAL|UnsatisfiedLink|NoSuchMethod|ClassNotFound|srsendd' | grep -v 'dat=' | scrub | tail -40 || true
  echo "--- the emulator's network"
  adb shell ip route get 10.0.2.2 2> /dev/null | head -n1 | sed -E 's/([0-9]{1,3}\.){3}[0-9]{1,3}/<ip>/g' || true
  echo "--- the command line"
  cat "$work"/*.err "$work"/recv.out 2>/dev/null | grep -v '"ticket"' | scrub | tail -15 || true
  exit 1
}
# Taps the middle of the thing with exactly this text, if the screen has it.
tap() { # text, screen
  local at
  at=$(printf '%s' "$2" | python3 -c '
import re, sys
m = re.search(r"text=\"" + re.escape(sys.argv[1]) + r"\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"", sys.stdin.read())
print("%d %d" % ((int(m[1]) + int(m[3])) // 2, (int(m[2]) + int(m[4])) // 2) if m else "")' "$1")
  [ -n "$at" ] || return 1
  # shellcheck disable=SC2086
  adb shell input tap $at
}
# Waits for a text on the screen. On the way it answers what stands before it:
# the question about updates of a first start (also its older words), the question about mobile data
# when the emulator falls off Wi-Fi, and the texts given after the first.
wait_for() { # text, tries of about 3 s, texts to tap...
  local want=$1 tries=$2 ui t
  shift 2
  for _ in $(seq "$tries"); do
    ui=$(screen)
    case "$ui" in *"text=\"$want\""*) return 0 ;; esac
    for t in "Not now" "No, not now" "Continue on mobile data" "$@"; do
      tap "$t" "$ui" && break
    done
    sleep 2
  done
  return 1
}
start() { # the rest of an "am start" line
  adb shell am force-stop "$pkg"
  adb logcat -c
  adb shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS > /dev/null 2>&1 || true
  adb shell "am start -W $1 -n $main" > /dev/null 2>&1 || fail "the app did not start"
}
a_ticket() { case "$1" in ''|*[!A-Za-z0-9]*) return 1 ;; esac; }

# The command line sends, the app receives. With "keep" the file stays, for send.
# The app puts it into the folder of the day, whatever day the phone has.
kept=
kept_sum=
receive() {
  local name="r8-receive-$$.bin" want got="" ticket=""
  head -c 300000 /dev/urandom > "$work/$name"
  want=$(sha256sum "$work/$name" | cut -d' ' -f1)
  adb shell "rm -f /sdcard/Download/srsendd/*/$name" > /dev/null 2>&1 || true
  "$bin" --json send "$work/$name" > "$work/send.jsonl" 2> "$work/send.err" &
  sender=$!
  for _ in $(seq 60); do
    ticket=$(grep -o '"ticket":"[^"]*"' "$work/send.jsonl" | head -n1 | cut -d'"' -f4 || true)
    [ -n "$ticket" ] && break
    sleep 1
  done
  a_ticket "$ticket" || fail "the command line printed no ticket"
  # As a tapped link gives it: the link is in the field of the Paste page.
  start "-a android.intent.action.VIEW -d 'https://srsendd.com/r/#$ticket'"
  # "Open" asks the sender what it offers, "Receive" accepts it.
  # The page that waits for the sender is called "Receive" too: only the offer has "Decline".
  wait_for "Decline" 30 "Open" || fail "receive: no offer on the screen"
  wait_for "Complete and undamaged." 60 "Receive" || fail "receive: the app did not say the transfer is complete"
  for _ in $(seq 30); do
    got=$(adb exec-out "cat /sdcard/Download/srsendd/*/$name" 2> /dev/null | sha256sum | cut -d' ' -f1)
    [ "$got" = "$want" ] && break
    sleep 2
  done
  [ "$got" = "$want" ] || fail "receive: the saved file is not the file that was sent"
  kill "$sender" 2> /dev/null || true
  sender=
  if [ "${1:-}" = keep ]; then
    kept=$name
    kept_sum=$want
  else
    adb shell "rm -f /sdcard/Download/srsendd/*/$name" > /dev/null 2>&1 || true
  fi
  echo "ok   the release build received a file from the command line, the hash matches"
}

# The app sends, the command line receives.
send() {
  local name want got id="" listed="" link ticket zxing
  # The app shares a file it received itself: that one it may read. The shell
  # cannot give it leave to read a file of another owner.
  receive keep
  name=$kept
  want=$kept_sum
  for _ in $(seq 30); do
    listed=$(adb shell "content query --uri content://media/external/downloads --projection _id:_display_name" 2>&1 | tr -d '\r' || true)
    id=$(printf '%s\n' "$listed" | grep -F "_display_name=$name" | sed -n 's/.*_id=\([0-9][0-9]*\).*/\1/p' | head -n1 || true)
    [ -n "$id" ] && break
    sleep 1
  done
  [ -n "$id" ] || printf '%s\n' "--- what the system lists" "$listed" | tail -n 20
  [ -n "$id" ] || fail "send: the system does not list the file to share"
  start "-a android.intent.action.SEND -t application/octet-stream --eu android.intent.extra.STREAM content://media/external/downloads/$id"
  # The list of devices nearby comes first, the QR code is behind its button.
  wait_for "Waiting for the receiver" 30 "Show QR and link" || fail "send: the app did not offer the file"
  # The link is not text on the screen, the QR code is: read it from a picture of the screen.
  zxing=$(find "$HOME/.gradle/caches" -path '*com.google.zxing*' -name 'core-*.jar' | head -n1)
  [ -n "$zxing" ] || fail "send: no zxing library to read the QR code with"
  link=
  for _ in $(seq 20); do
    adb exec-out screencap -p > "$work/screen.png"
    link=$(java -cp "$zxing" "$here/QrOf.java" "$work/screen.png" 2> /dev/null || true)
    [ -n "$link" ] && break
    sleep 2
  done
  [ -n "$link" ] || fail "send: no QR code in the picture of the screen"
  ticket=${link##*#}
  a_ticket "$ticket" || fail "send: the QR code holds no ticket"
  mkdir -p "$work/got"
  "$bin" recv "$ticket" --out "$work/got" --yes > "$work/recv.out" 2>&1 || fail "send: the command line did not receive"
  got=$(sha256sum "$work/got/$name" 2> /dev/null | cut -d' ' -f1)
  [ "$got" = "$want" ] || fail "send: the received file is not the file the app sent"
  adb shell "rm -f /sdcard/Download/srsendd/*/$name" > /dev/null 2>&1 || true
  echo "ok   the release build sent a file to the command line, the hash matches"
}

if [ "${1:-}" = --published ]; then
  apk=$2; shift 2
  abis=$(adb shell getprop ro.product.cpu.abilist | tr -d '\r')
  case ",$abis," in
    *,arm64-v8a,*) ;;
    *) echo "NOTE: this emulator runs no arm64 code (it has $abis). The APK as people get it was NOT tested."; exit 3 ;;
  esac
  got=$(unzip -Z1 "$apk" 'lib/*' | cut -d/ -f2 | sort -u | tr '\n' ' ')
  [ "${got% }" = arm64-v8a ] || fail "the APK is for \"${got% }\", not for arm64-v8a alone"
  adb uninstall "$pkg" > /dev/null 2>&1 || true
  adb install "$apk" > /dev/null || fail "the emulator did not install the arm64 APK"
  flags=$(adb shell dumpsys package "$pkg" | tr -d '\r')
  case "$flags" in *primaryCpuAbi=arm64-v8a*) ;; *) fail "the installed app does not run as arm64" ;; esac
  # Only a debuggable app lets the shell in.
  if adb shell run-as "$pkg" true > /dev/null 2>&1; then fail "the installed app is debuggable"; fi
  echo "ok   installed the APK as people get it: arm64 only, not debuggable (the emulator has $abis)"
fi
[ $# -gt 0 ] || { echo "nothing to do: give receive, send or both"; exit 1; }
for way in "$@"; do
  case "$way" in
    receive) receive ;;
    send) send ;;
    *) echo "unknown: $way"; exit 1 ;;
  esac
done
