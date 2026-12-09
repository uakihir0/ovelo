#!/bin/sh
# voicerecorder-verify.sh — recording finalize regression gate (cont.527).
# Boots fossify voicerecorder, taps the mic button, waits through a live
# session, taps confirm, then asserts a NEW non-zero .m4a landed in the
# shared Music/Recordings folder. Filesystem-level, no pixel detection.
#
# Regression coverage: getBackground inflation materialization (cont.526 —
# without it RecorderFragment NPEs before any recording logic), the
# notification modal-touch hijack (cont.527 — without it the confirm tap
# is consumed by the foreground-service notification popup and stop never
# fires), and the afconvert finalize path.
#
# exit 0 = real recording finalized; exit 1 = chain broken; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
RECDIR="$HOME/.ovelo/store/shared-storage/emulated/0/Music/Recordings"
mkdir -p "$RECDIR"
before=$(ls "$RECDIR"/*.m4a 2>/dev/null | wc -l | tr -d ' ')
# mic at logical (180,636); confirm at (260,587) — recalibrated cont.841 from the 2026-12-09 main-screen capture (mic centered x=0.5w y=0.815h) and the recording-screen capture (confirm x=0.72w y=0.75h) — 30s session so the
# finalize writes a long-enough file to be unambiguous.
printf "15000 waitidle 2000\n500 tap 180 636\n30000 tap 286 635\n10000 tap 286 635\n10000 tap 286 635\n10000 tap 286 635\n10000 waitidle 1500\n" > /tmp/vr-verify-script.txt
(OVELO_INPUT_SCRIPT=/tmp/vr-verify-script.txt ./target/debug/ovelo run org.fossify.voicerecorder > /tmp/vr-verify.log 2>&1 &)
sleep 115
pkill -f "ovelo run" 2>/dev/null || true
after=$(ls "$RECDIR"/*.m4a 2>/dev/null | wc -l | tr -d ' ')
if [ "$after" -le "$before" ]; then
    echo "FAIL: no new recording file (before=$before after=$after) — session never started or never confirmed"
    exit 1
fi
newest=$(ls -t "$RECDIR"/*.m4a 2>/dev/null | head -1)
size=$(stat -f%z "$newest" 2>/dev/null || echo 0)
if [ "$size" -gt 1000 ]; then
    echo "PASS: recording finalized — $(basename "$newest") ${size}B"
    exit 0
fi
echo "FAIL: newest recording is ${size}B — finalize never wrote content (pre-cont.527 zero-byte symptom)"
exit 1
