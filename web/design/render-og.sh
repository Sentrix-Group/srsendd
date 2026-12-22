#!/bin/sh
# Renders og-image.html to ../static/og.png with Chrome or Chromium.
set -e
cd "$(dirname "$0")"
browser=${BROWSER:-google-chrome}
"$browser" --headless=new --no-sandbox --hide-scrollbars --force-device-scale-factor=1 \
    --window-size=1200,630 --virtual-time-budget=3000 \
    --screenshot="$PWD/../static/og.png" "file://$PWD/og-image.html" >/dev/null 2>&1
