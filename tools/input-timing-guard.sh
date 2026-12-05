#!/bin/sh
# input-timing-guard.sh — integration regression guard for input starvation.
#
# Boots org.fossify.math with a single scripted digit tap, captures the
# window at a fixed delay, and compares against the pinned post-tap md5.
# The scenario is byte-deterministic (verified across repeated boots —
# compat.md cont.218/219). If input starvation regresses (dex frames
# starve the input pump), the tap never lands and the capture stays at
# the boot canonical instead — failing the comparison.
#
# usage: tools/input-timing-guard.sh   (from the repo root, debug build)
set -e
BOOT_CANONICAL=0dcd863582459fe8135cb34a9169532d
POST_TAP_PINNED=b44532845d6e0a7852f75ffdf0255177
SCRIPT_FILE=/tmp/ovelo-itg-script.txt
CAPTURE=/tmp/ovelo-itg-capture.png

printf '12000 tap 44 430\n' > "$SCRIPT_FILE"
rm -f "$CAPTURE"
OVELO_INPUT_SCRIPT="$SCRIPT_FILE" ./target/debug/ovelo run org.fossify.math >/tmp/ovelo-itg.log 2>&1 &
PID=$!
sleep 30
WID=$(swift tools/input-harness/cap.swift list 2>/dev/null | head -1)
[ -n "$WID" ] && screencapture -x -l"$WID" "$CAPTURE"
kill "$PID" 2>/dev/null || true
pkill -f "ovelo run" 2>/dev/null || true
[ -f "$CAPTURE" ] || { echo "FAIL: no capture produced"; exit 1; }
MD5=$(md5 -q "$CAPTURE")
echo "capture md5: $MD5"
if [ "$MD5" = "$BOOT_CANONICAL" ]; then
    echo "FAIL: capture matches boot canonical — the scripted tap was never processed (input starvation regression)"
    exit 1
fi
if [ "$MD5" != "$POST_TAP_PINNED" ]; then
    echo "FAIL: capture matches neither boot canonical nor the pinned post-tap state — rendering or input behavior changed"
    exit 1
fi
echo "PASS: tap processed and post-tap rendering is byte-identical to the pinned state"
