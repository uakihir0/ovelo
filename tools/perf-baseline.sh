#!/bin/bash
# perf-baseline.sh — interpreter throughput regression gate (cont.8082 era).
# Runs the three lane benchmarks and compares against recorded baselines
# with a noise tolerance. NOT part of run-all-gates.sh yet — wire in after
# the post-gates measurement validates stability on an idle machine.
# Baselines (2026-12-16, post fp_cache+hotflags+table-cache, dev profile opt-level=2):
#   dense 92.9M insn/s, iget 76.7M insn/s (cont.8258 corrected bench —
#   the pre-8258 38.0M measured the never-written miss chain, not the
#   iget lane), invoke 279 ns/invoke
# Tolerance: -15% throughput / +20% ns-invoke before failing — benches are
# noisy across machine load but regressions worth catching are 2x-class.
set -u
cd "$(dirname "$0")/.."
CARGO=/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo
[ -x "$CARGO" ] || CARGO=cargo

out=$("$CARGO" test -p ovelo-dexrt --lib interp_ -- --ignored --nocapture 2>&1 | grep '\[bench\]')
dense=$(echo "$out" | grep 'sum(' | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
iget=$(echo "$out" | grep 'iget-loop' | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
inv=$(echo "$out" | grep 'invoke-loop' | grep -o '[0-9]* ns/invoke' | grep -o '^[0-9]*')
echo "measured: dense=${dense}M iget=${iget}M invoke=${inv}ns"
fail=""
awk_check() { awk -v m="$1" -v b="$2" -v t="$3" 'BEGIN{exit !(m+0 < b*t)}'; }
if [ -n "$dense" ] && awk_check "$dense" 92.9 0.85; then fail="$fail dense(${dense}M<79.0M)"; fi
if [ -n "$iget" ] && awk_check "$iget" 76.7 0.85; then fail="$fail iget(${iget}M<65.2M)"; fi
if [ -n "$inv" ] && [ "$inv" -gt 335 ]; then fail="$fail invoke(${inv}ns>335ns)"; fi
if [ -z "$dense" ] || [ -z "$iget" ] || [ -z "$inv" ]; then fail="$fail missing-bench-output"; fi
if [ -n "$fail" ]; then echo "PERF REGRESSION:$fail"; exit 1; fi
echo "perf baselines hold"
