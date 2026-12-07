#!/bin/sh
# run-all-gates.sh — every deterministic end-to-end regression gate in
# sequence (cont.318). Run on an otherwise-idle machine: the canonical
# sweep is wall-clock sensitive (cont.306 addendum). Expect 4-6 minutes.
#
# usage: tools/run-all-gates.sh
# exit nonzero if any gate fails; prints a summary at the end
cd "$(dirname "$0")/.."
results=""
run() {
    name="$1"; shift
    if "$@" > /tmp/gate-out.txt 2>&1; then
        results="$results\nPASS $name"
    else
        results="$results\nFAIL $name ($(tail -1 /tmp/gate-out.txt))"
    fi
}
run canonical-sweep bash tools/canonical-sweep.sh
run typing bash tools/typing-verify.sh
run del bash tools/del-verify.sh
run backspace bash tools/backspace-verify.sh
run selection bash tools/sel-verify.sh
run notes-typing bash tools/notes-typing-verify.sh
run notes-persist bash tools/notes-persist-verify.sh
echo "=== gate summary ==="
echo "$results"
echo "$results" | grep -q FAIL && exit 1
exit 0
