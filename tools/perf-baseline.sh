#!/bin/bash
# perf-baseline.sh — interpreter throughput regression gate (cont.8082 era).
# Runs the three lane benchmarks and compares against recorded baselines
# with a noise tolerance. NOT part of run-all-gates.sh yet — wire in after
# the post-gates measurement validates stability on an idle machine.
# Baselines (2026-12-16, post env-memo+fasthash, dev profile opt-level=2):
#   dense 85.0M insn/s, iget 35.1M insn/s, invoke 464 ns/invoke
# Tolerance: -15% throughput / +20% ns-invoke before failing — benches are
# noisy across machine load but regressions worth catching are 2x-class.
set -u
cd "$(dirname "$0")/.."
CARGO=/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo
[ -x "$CARGO" ] || CARGO=cargo

out=$("$CARGO" test -p ovelo-dexrt --lib interp_ -- --ignored --nocapture 2>/dev/null | grep '\[bench\]')
dense=$(echo "$out" | grep 'sum(' | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
iget=$(echo "$out" | grep 'iget-loop' | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
inv=$(echo "$out" | grep 'invoke-loop' | grep -o '[0-9]* ns/invoke' | grep -o '^[0-9]*')
echo "measured: dense=${dense}M iget=${iget}M invoke=${inv}ns"
fail=""
awk_check() { awk -v m="$1" -v b="$2" -v t="$3" 'BEGIN{exit !(m+0 < b*t)}'; }
if [ -n "$dense" ] && awk_check "$dense" 85.0 0.85; then fail="$fail dense(${dense}M<72.2M)"; fi
if [ -n "$iget" ] && awk_check "$iget" 35.1 0.85; then fail="$fail iget(${iget}M<29.8M)"; fi
if [ -n "$inv" ] && [ "$inv" -gt 557 ]; then fail="$fail invoke(${inv}ns>557ns)"; fi
if [ -z "$dense" ] || [ -z "$iget" ] || [ -z "$inv" ]; then fail="$fail missing-bench-output"; fi
if [ -n "$fail" ]; then echo "PERF REGRESSION:$fail"; exit 1; fi
echo "perf baselines hold"
