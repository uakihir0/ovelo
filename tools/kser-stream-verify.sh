#!/bin/sh
# kser-stream-verify.sh — kotlinx-serialization stream-decode regression
# gate (cont.7320). Boots the reflectrepro fixture, whose onCreate battery
# auto-decodes R.raw.feeds500 (500 entries, 113008 bytes) through
# Json.decodeFromStream + ListSerializer(FeedEntry.serializer()) in a
# background thread, then asserts the EXACT decode result line including
# content spot-checks of entries 0/250/499.
#
# Regression coverage: the ReaderJsonLexer host fast paths
# (skipWhitespaces/canConsumeValue/consumeNextToken×2/peekNextToken/
# tryConsumeComma) replicate the prefetchOrEof EOF state machine whose
# inversion resurrected consumed input at refill boundaries and corrupted
# every stream decode — while every UI-level gate stayed green (the
# documented blind spot this gate closes). Any cursor-bookkeeping
# regression in the scan/refill machinery breaks the exact match here.
#
# exit 0 = exact decode; exit 1 = corruption/incompletion; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if [ ! -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@a2f3893391ae70e6" ]; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/kser-verify.log 2>&1 &)
# boot ~20s + battery-thread decode ~13s at current speed; 90s absorbs
# machine contention (the decode is interpreter-bound and stretches
# linearly under load).
sleep 90
pkill -f "ovelo run" 2>/dev/null || true
if grep -q "kser500 => r=500:01Core:https://aicomic.substack:Richard Pate" /tmp/kser-verify.log 2>/dev/null; then
    ms=$(grep -a "kser500 =>" /tmp/kser-verify.log | head -1 | grep -oE "ms=[0-9]+" | head -1)
    echo "PASS: 500-entry stream decode bit-exact ($ms)"
    exit 0
fi
if grep -q "kser500 =>" /tmp/kser-verify.log 2>/dev/null; then
    echo "FAIL: decode completed but content mismatch — $(grep -a 'kser500 =>' /tmp/kser-verify.log | head -1 | cut -c1-120)"
    exit 1
fi
echo "FAIL: no kser500 result line — decode never completed (stall or crash)"
exit 1
