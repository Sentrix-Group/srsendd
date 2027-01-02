#!/usr/bin/env bash
# Gives the system process of the API 29 emulator the memory it was started for.
#
# That image starts Android before it knows its heap size, and Android then takes
# 16 MB. The system process died of it in the middle of tests. Starting Android
# once more, without the kernel, uses the size that is known by now.
set -euo pipefail

[ "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" = 29 ] || exit 0

# The most the system process may use, in MB. Empty when it cannot be read.
most() {
  adb shell 'debuggerd -j $(pidof system_server)' 2>/dev/null | tr -d '\r' |
    sed -n 's/^Max memory \([0-9]*\)MB$/\1/p' | head -n1 || true
}

adb root
adb wait-for-device
echo "heap size known to the emulator: $(adb shell getprop dalvik.vm.heapsize | tr -d '\r')"
before=$(most)
echo "the system process may use ${before:-?} MB"
if [ "${before:-0}" -lt 128 ]; then
  adb shell 'stop; setprop sys.boot_completed 0; start'
  for _ in $(seq 120); do
    [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ] && break
    sleep 1
  done
  adb shell input keyevent 82 || true
  after=$(most)
  echo "after a restart of Android it may use ${after:-?} MB"
  # Not readable is said above and no reason to stop; too little is.
  [ "${after:-128}" -ge 128 ] || { echo "FAIL: the emulator's system process still has too little memory"; exit 1; }
fi
adb unroot
adb wait-for-device
