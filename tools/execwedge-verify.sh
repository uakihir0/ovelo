#!/bin/sh
# execwedge-verify.sh — idle-executor Condition.await suspension
# regression gate (cont.7746). Boots the reflectrepro fixture, whose
# ExecutorProbe creates a fixedThreadPool(1), runs one short task (so the
# worker spawns and then goes IDLE in blocking-queue take()), and emits
# heartbeat ticks from the main side before submitting a late task.
#
# Regression coverage: the Lock/Condition await implementation host-spun
# in 1ms sleeps inside the executing scheduler activation. Once the
# executor first went idle, the spinning worker wedged the cooperative
# scheduler — the host tick never returned, so frames, input dispatch and
# all non-nested work died (the feeder post-sync freeze). Workers must
# suspend out of the wait; if the suspension regresses, the heartbeats
# stall and the late task never runs.
#
# Asserts: at least 6 heartbeat ticks AFTER the pool went idle, the late
# task completion, and the probe end marker.
#
# exit 0 = scheduler survives executor idling; exit 1 = regression;
# exit 2 = harness issue
set -e
cd "$(dirname "$0")/.."
cargo build -q -p ovelo-cli 2>/dev/null
pkill -f "ovelo run" 2>/dev/null || true
sleep 1
if ! ls -d "$HOME/.ovelo/store/apps/io.apkrun.fixture.reflectrepro@"* >/dev/null 2>&1; then
    echo "HARNESS: reflectrepro fixture not installed in the store"
    exit 2
fi
(OVELO_PICKER_CANCEL=1 ./target/debug/ovelo run io.apkrun.fixture.reflectrepro > /tmp/execwedge-verify.log 2>&1 &)
# boot ~20s + probe: 2s initial delay + 12 ticks at 1.5s + 4s to the
# late task — ~25s of probe time, but interpreter-bound work stretches
# under machine contention; 180s absorbs it.
sleep 180
pkill -f "ovelo run" 2>/dev/null || true
ok=1
ticks=$(grep -c "cc execw => tick" /tmp/execwedge-verify.log 2>/dev/null | head -1); ticks=${ticks:-0}
if [ "$ticks" -lt 6 ]; then
    echo "FAIL: heartbeat stalled after executor idle (only $ticks ticks — wedge regression)"
    ok=0
fi
if ! grep -q "cc execw => late task ran" /tmp/execwedge-verify.log 2>/dev/null; then
    echo "FAIL: late task never ran — executor permanently wedged"
    ok=0
fi
if ! grep -q "cc execw => probe end marker lateRan=true" /tmp/execwedge-verify.log 2>/dev/null; then
    echo "FAIL: probe end marker missing"
    ok=0
fi
[ $ok -eq 1 ] && { echo "PASS: scheduler survives executor idling ($ticks ticks + late task)"; exit 0; }
exit 1
