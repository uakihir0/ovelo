#!/bin/sh
# pushback-verify.sh — java.io.PushbackReader unread regression gate
# (cont.7503). Boots the reflectrepro fixture, whose probes exercise
# unread(int) and unread(char[],off,len) plus the downstream consumers:
# tagsoup's HTML scanner peeks at the first input char and unreads it —
# with unread broken the input lost its leading '<', the first tag
# leaked into the plaintext output as literal garbage, and the first
# text character vanished (feeder article titles/snippets, e.g.
# "2.26.0 released" rendered as ".16.0"-style corruption).
#
# Asserts: unread(int) round-trips (r2 re-reads the pushed-back char),
# array unread round-trips, the tagsoup conversion strips tags with no
# leaked tag interiors, and plaintext keeps its leading character.
#
# exit 0 = all probes correct; exit 1 = regression; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@"* >/dev/null 2>&1; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/pushback-verify.log 2>&1 &)
# the probes run on boot; 60s absorbs interpreter contention.
sleep 60
pkill -f "ovelo run" 2>/dev/null || true
ok=1
if ! grep -q "cc pushback => r1=97 r2=97 r3=98" /tmp/pushback-verify.log 2>/dev/null; then
    echo "FAIL: unread(int) did not round-trip (missing 'r1=97 r2=97 r3=98')"
    ok=0
fi
if ! grep -q "cc pbarr => n=3 after-unread-first=97" /tmp/pushback-verify.log 2>/dev/null; then
    echo "FAIL: unread(char[],off,len) did not round-trip"
    ok=0
fi
if ! grep -q 'cc tagsoup => \[X\* one\* two\]' /tmp/pushback-verify.log 2>/dev/null; then
    echo "FAIL: tagsoup plaintext conversion leaked tag content or dropped text"
    ok=0
fi
if ! grep -q 'cc tsplain => \[2.26.0 released\] len=15' /tmp/pushback-verify.log 2>/dev/null; then
    echo "FAIL: plaintext leading character lost"
    ok=0
fi
[ $ok -eq 1 ] && { echo "PASS: PushbackReader unread + tagsoup plaintext conversion correct"; exit 0; }
exit 1
