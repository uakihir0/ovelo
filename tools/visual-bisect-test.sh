#!/bin/bash
# visual-bisect-test.sh — OCR-driven visual-regression test for `git bisect run`.
# Boots an app with an input script, captures the window, and greps the OCR
# text for an expected pattern. Exit 0 = pattern present (good), 1 = missing
# (bad), 125 = build/harness error (bisect skips the commit).
#
# Proven in the tasks.org editor regression bisect (cont.7791/7792): 103
# revisions bisected unattended to the subList read-through commit.
#
# usage (env):
#   VB_PKG=org.tasks          package to run (required)
#   VB_SCRIPT='12000 tap 164 689'   input script content (optional)
#   VB_WAIT=32                seconds from boot to capture
#   VB_PATTERN='task name'    case-insensitive OCR grep pattern (required)
# example:
#   git bisect run env VB_PKG=org.tasks VB_PATTERN='task name' \
#       VB_SCRIPT='12000 tap 164 689' sh tools/visual-bisect-test.sh
#
# Requires: /tmp/capbin (compile once: swiftc tools/input-harness/cap.swift
# -o /tmp/capbin) and tools/input-harness/ocr-bin (run-all-gates builds it).
set -u
cd "$(dirname "$0")/.." || exit 125
/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo build -q -p ovelo-cli 2>/dev/null || exit 125
pkill -f 'ovelo run' 2>/dev/null; sleep 1
printf '%s\n' "${VB_SCRIPT:-}" > /tmp/vb-script.txt
(OVELO_PICKER_CANCEL=1 OVELO_INPUT_SCRIPT=/tmp/vb-script.txt ./target/debug/ovelo run "${VB_PKG:?set VB_PKG}" > /tmp/vb-run.log 2>&1 &)
sleep "${VB_WAIT:-32}"
WID=$(/tmp/capbin 2>/dev/null | head -1)
if [ -z "$WID" ]; then pkill -f 'ovelo run' 2>/dev/null; exit 125; fi
# capture BEFORE pkill — a dead window captures black/empty
screencapture -l "$WID" -x /tmp/vb-capture.png 2>/dev/null
pkill -f 'ovelo run' 2>/dev/null
sleep 1
if tools/input-harness/ocr-bin /tmp/vb-capture.png 2>/dev/null | grep -qi "${VB_PATTERN:?set VB_PATTERN}"; then
    exit 0
fi
exit 1
