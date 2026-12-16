#!/bin/sh
# run-all-gates.sh — every deterministic end-to-end regression gate in
# sequence (cont.318). Run on an otherwise-idle machine: the canonical
# sweep is wall-clock sensitive (cont.306 addendum). Expect 35-50 minutes
# (19 gates as of cont.7405; machine contention stretches it further).
#
# usage: tools/run-all-gates.sh
# exit nonzero if any gate fails; prints a summary at the end
cd "$(dirname "$0")/.."
# Stale-binary guard (cont.838): canonical-sweep does not build, so a sweep
# after source edits can silently test a stale binary. Build once up front —
# the per-gate scripts' own builds become no-ops after this.
cargo build -q -p ovelo-cli 2>/dev/null
ls -l target/debug/ovelo | awk '{print "binary timestamp:", $6, $7, $8}' 1>&2
# OCR harness (cont.804): the editing gates read field text via Vision OCR.
# Precompile the helper once — the swift-script fallback costs ~30-60s per
# invocation. The binary is gitignored (platform-specific).
if [ ! -x tools/input-harness/ocr-bin ]; then
    swiftc -O tools/input-harness/ocr.swift -o tools/input-harness/ocr-bin 2>/dev/null || true
fi
results=""
run() {
    name="$1"; shift
    if "$@" > /tmp/gate-out.txt 2>&1; then
        results="$results\nPASS $name"
    else
        first="$(tail -1 /tmp/gate-out.txt)"
        # Cold-boot/recomposition-timing discriminator (cont.510): every
        # gate is wall-clock sensitive — navigation races boot completion
        # and captures can land before the delayed recomposition paints
        # (cont.507/508). One retry separates flake from regression; a
        # pass on retry is reported distinctly, matching the per-script
        # discriminators.
        sleep 2
        if "$@" > /tmp/gate-out.txt 2>&1; then
            results="$results\nPASS $name (on retry — first failure was timing flake: $first)"
        else
            results="$results\nFAIL $name ($(tail -1 /tmp/gate-out.txt))"
        fi
    fi
}
run canonical-sweep bash tools/canonical-sweep.sh
run typing bash tools/typing-verify.sh
run del bash tools/del-verify.sh
run backspace bash tools/backspace-verify.sh
run selection bash tools/sel-verify.sh
run caret bash tools/caret-verify.sh
run dpad bash tools/dpad-verify.sh
run longpress bash tools/longpress-verify.sh
run selhandle bash tools/selhandle-verify.sh
run notes-typing bash tools/notes-typing-verify.sh
run notes-persist bash tools/notes-persist-verify.sh
run voicerecorder bash tools/voicerecorder-verify.sh
# tasks.org interactive depth (cont.6983): the write path (create+type+persist)
# and the firstboot FAB navigation — both self-contained harnesses. firstboot
# runs last because it wipe/restores the org.tasks store fixture.
run tasks-create bash tools/tasks-create-verify.sh
run calendar-write bash tools/calendar-write-verify.sh
run tasks-firstboot bash tools/tasks-firstboot-verify.sh
run reviewer bash tools/reviewer-verify.sh
# kotlinx-serialization stream-decode exactness (cont.7320 blind-spot
# closure): corruption in the lexer refill machinery passes every UI gate
# but breaks real JSON parsing — exact-content assertion required.
run kser-stream bash tools/kser-stream-verify.sh
# kotlin-reflect primitive typeOf + Kodein lazy resolution (cont.7444):
# the ClassLoader identity-singleton fix — a fresh object per call made
# moduleByClassLoader never hit, re-parsing builtins per lookup.
run primtypeof bash tools/primtypeof-verify.sh
# idle-executor Condition.await suspension (cont.7746): the wedge that
# froze feeder post-sync — workers must suspend out of queue.take() waits.
run execwedge bash tools/execwedge-verify.sh
# Uri.getQueryParameters plural implementation (cont.7789): query-arg
# deep-link matching — type-safe compose navigation (K-9 onboarding).
run tsnav bash tools/tsnav-verify.sh
run pushback bash tools/pushback-verify.sh
run coroshapes bash tools/coroshapes-verify.sh
run fossbrowser bash tools/fossbrowser-verify.sh
# vm_lock migration leak (cont.7860/7861): dispatcher-held levels once
# migrated with suspended coroutines and EPERM-leaked the pthread
# recursion count to the 65535 EAGAIN ceiling — the status-134 family.
run vmlock bash tools/vmlock-verify.sh
echo "=== gate summary ==="
printf "%b\n" "$results"
printf "%b\n" "$results" | grep -q FAIL && exit 1
exit 0
