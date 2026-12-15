#!/bin/sh
# primtypeof-verify.sh — primitive-class typeOf + Kodein resolution
# regression gate (cont.7444). Boots the reflectrepro fixture, whose
# composition launches two verification coroutines: a sequential
# kotlin.reflect.typeOf battery over String/Any/Double/Boolean/Int and a
# Kodein `by instance()` lazy resolution (feeder's FeedParser shape).
#
# Regression coverage: Class.getClassLoader (and the Thread/Context/
# WebView variants) once returned a FRESH host object per call — the JVM
# returns the same ClassLoader instance, and kotlin-reflect's
# moduleByClassLoader map keys RuntimeModuleData on that identity via
# WeakClassLoaderBox. Every lookup missed, a fresh RuntimeModuleData +
# JvmBuiltIns re-parsed the whole kotlin_builtins bundle (~20K proto
# parses, 85s+ interpreted), and Kodein's type-token resolution —
# typeOf() over primitive classes — appeared to grind forever. That is
# what stalled feeder's feedParser resolution and its feed search.
#
# Asserts both completion lines: the primitive typeOf chain finishes
# (int-ok is last) and the Kodein lazy resolution returns its binding.
#
# exit 0 = both resolved; exit 1 = regression; exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@"* >/dev/null 2>&1; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/primtypeof-verify.log 2>&1 &)
# boot ~20s + builtins first-parse path; the singleton fix makes the whole
# ttseq+kodein chain complete in well under a minute. 120s absorbs
# machine contention (interpreter-bound work stretches under load).
sleep 120
pkill -f "ovelo run" 2>/dev/null || true
ok=1
if ! grep -q "cc ttseq => int-ok" /tmp/primtypeof-verify.log 2>/dev/null; then
    echo "FAIL: primitive typeOf chain did not complete (missing 'cc ttseq => int-ok')"
    ok=0
fi
if ! grep -q "cc kodeinResolve => client=kodein-ok" /tmp/primtypeof-verify.log 2>/dev/null; then
    echo "FAIL: Kodein lazy instance() resolution did not complete"
    ok=0
fi
[ $ok -eq 1 ] && { echo "PASS: primitive typeOf + Kodein resolution complete"; exit 0; }
exit 1
