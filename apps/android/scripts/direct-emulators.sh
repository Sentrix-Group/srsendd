#!/usr/bin/env bash
# Installs the stable emulator and one image, and starts two of them in one job.
#
#   direct-emulators.sh <api> <log folder> [again]
#
# again: both are there already and only start anew, with what is installed on them.
#
# Two emulators of one user share their simulated Wi-Fi. That is what this is about.
set -euo pipefail
api=$1; logs=$2; again=${3:-}
# One place for both tools: on the runner they look in different ones.
export ANDROID_AVD_HOME="$HOME/.android/avd"
mkdir -p "$logs" "$ANDROID_AVD_HOME"
image="system-images;android-$api;google_apis;x86_64"
tools="$ANDROID_HOME/cmdline-tools/latest/bin"
# "yes" ends with an error when nobody reads on; that is not one.
if [ -z "$again" ]; then
(yes || true) | "$tools/sdkmanager" --install emulator platform-tools "$image" > "$logs/sdk.txt"
"$ANDROID_HOME/emulator/emulator" -version | head -n1
for n in a b; do
  echo no | "$tools/avdmanager" create avd --force --name "$n" --package "$image" --device pixel_5 > /dev/null
done
else
  adb -s emulator-5554 emu kill || true
  adb -s emulator-5556 emu kill || true
  sleep 30
  pkill -9 -f qemu-system || true
  pkill -9 netsimd || true
  sleep 5
  rm -rf "$ANDROID_AVD_HOME"/*.avd/*.lock
  for n in a b; do mv "$logs/emulator-$n.txt" "$logs/emulator-$n-before-$(date +%s).txt"; done
fi
adb start-server
port=5554
# The simulated Wi-Fi driver of this version (mac80211_hwsim) can bring its kernel
# down in a large transfer. The log then says so.
kernel=; [ "$api" = 32 ] && kernel=-show-kernel
for n in a b; do
  nohup "$ANDROID_HOME/emulator/emulator" -avd "$n" -port "$port" -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect -memory 4096 -cores 2 $kernel > "$logs/emulator-$n.txt" 2>&1 &
  port=$((port + 2))
done
sleep 10
if [ "$(jobs -rp | wc -l)" != 2 ]; then
  tail -n 20 "$logs"/emulator-*.txt
  exit 1
fi
for serial in emulator-5554 emulator-5556; do
  timeout 600 bash -c "until [ \"\$(adb -s $serial shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')\" = 1 ]; do sleep 3; done"
  for scale in window_animation_scale transition_animation_scale animator_duration_scale; do
    adb -s "$serial" shell settings put global "$scale" 0
  done
  echo "$serial is up"
done
