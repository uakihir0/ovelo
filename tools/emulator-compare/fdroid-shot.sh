#!/bin/bash
# fdroid-shot.sh — download an app's official screenshots from the F-Droid
# package page (real-device ground truth) into /tmp/fdref_<pkg>_N.png.
#
# usage: fdroid-shot.sh <package> [max-shots]
# exit 0 with paths on stdout, one per line; empty when the package page
# or its screenshots are unavailable.

set -e
PKG="$1"
MAX="${2:-3}"
UA='Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)'
PAGE=$(curl -s --max-time 20 -A "$UA" "https://f-droid.org/en/packages/$PKG/")
[ -z "$PAGE" ] && exit 0
echo "$PAGE" | grep -oE 'https://f-droid.org/repo/[^"]*phoneScreenshots/[^"]*\.png' | awk '!seen[$0]++' | head -"$MAX" | while read -r url; do
    base=$(basename "$url" .png | tr -cd 'a-zA-Z0-9_')
    out="/tmp/fdref_${PKG}_${base:-x}.png"
    curl -s --max-time 20 -A "$UA" -o "$out" "$url"
    [ -s "$out" ] && echo "$out"
done
exit 0
