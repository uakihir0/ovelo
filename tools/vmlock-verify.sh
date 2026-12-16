#!/bin/sh
# vmlock-verify.sh — coroutine-migration recursion-leak regression gate
# (cont.7860/7861). Boots feeder for 90s and asserts the vm_lock
# diagnostics never fire.
#
# Regression coverage: macOS recursive pthread mutexes fail
# pthread_mutex_lock with EAGAIN at recursion depth exactly 65535.
# Coroutines holding vm_lock levels suspend and resume on DIFFERENT host
# pthreads; when the dispatcher itself held levels while resuming, the
# suspend-time release walked the coroutine's AND the dispatcher's
# levels together onto whatever thread resumed it next — the dispatcher
# host stack's guards then dropped against a mutex owned by another
# thread (EPERM no-op), leaking the recursion count at ~9055/minute
# under compose boot churn until the mutex hit the ceiling and aborted
# (the status-134 vm_lock crash family: minutes-long sessions died,
# short gates survived). The fix releases the dispatcher's levels across
# co.resume() so only the coroutine's own levels travel with it.
#
# Pre-fix signal: ~9055 "[vmlock] guard-drop unlock FAILED rc=1" lines
# within the first minute of a feeder boot. Post-fix: zero vmlock
# failure lines of any kind.
#
# exit 0 = no vmlock failure lines; exit 1 = regression; exit 2 = harness
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/com.nononsenseapps.feeder@"* >/dev/null 2>&1; then
    echo "HARNESS: feeder not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run com.nononsenseapps.feeder > /tmp/vmlock-verify.log 2>&1 &)
# The leak signature appears within 45s of boot on a broken build; 90s
# absorbs machine contention while keeping the gate cheap.
sleep 90
pkill -f "ovelo run" 2>/dev/null || true
fails=$(grep -c '\[vmlock\].*FAILED' /tmp/vmlock-verify.log 2>/dev/null | head -1)
fails=${fails:-0}
if [ "$fails" -gt 0 ]; then
    echo "FAIL: $fails vmlock failure lines — coroutine-migration recursion leak is back"
    grep '\[vmlock\].*FAILED' /tmp/vmlock-verify.log | head -3
    exit 1
fi
# Positive liveness check: the boot must actually progress through the
# activity lifecycle, or the absence of failures proves nothing.
if ! grep -q 'callback onStart' /tmp/vmlock-verify.log 2>/dev/null; then
    echo "HARNESS: boot did not reach onStart — no churn, no signal"
    exit 2
fi
echo "PASS: zero vmlock failures across a live feeder boot"
exit 0
