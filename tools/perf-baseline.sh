#!/bin/bash
# perf-baseline.sh — interpreter throughput regression gate (cont.8082 era).
# Runs the lane benchmarks and compares against recorded baselines
# with a noise tolerance. NOT part of run-all-gates.sh yet — wire in after
# the post-gates measurement validates stability on an idle machine.
# Baselines (2026-12-17, post native-lane pooling + write centralization,
# dev profile opt-level=2):
#   dense 94.0M insn/s, iget 82.0M insn/s, invoke 255 ns/invoke,
#   interpreted-frame invoke 214 ns/invoke. Benches run SEQUENTIALLY:
#   cargo test otherwise executes ignored throughput benches in parallel
#   and the lanes distort each other by up to 2x.
# Tolerance: -15% throughput / +20% ns-invoke before failing — benches are
# noisy across machine load but regressions worth catching are 2x-class.
set -u
cd "$(dirname "$0")/.."
CARGO=/Users/devin/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo
[ -x "$CARGO" ] || CARGO=cargo

bench() { "$CARGO" test -p ovelo-dexrt --lib "$1" -- --ignored --nocapture 2>&1 | grep '\[bench\]'; }
dense=$(bench interp_dense_loop_throughput | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
iget=$(bench interp_iget_loop_throughput | grep -o '[0-9.]*M insn/s' | grep -o '^[0-9.]*')
inv=$(bench interp_invoke_loop_throughput | grep -o '[0-9]* ns/invoke' | grep -o '^[0-9]*')
frame=$(bench interp_invoke_frame_lane_throughput | grep -o '[0-9]* ns/invoke' | grep -o '^[0-9]*')
echo "measured: dense=${dense}M iget=${iget}M invoke=${inv}ns frame=${frame}ns"
fail=""
awk_check() { awk -v m="$1" -v b="$2" -v t="$3" 'BEGIN{exit !(m+0 < b*t)}'; }
if [ -n "$dense" ] && awk_check "$dense" 94.0 0.85; then fail="$fail dense(${dense}M<79.9M)"; fi
if [ -n "$iget" ] && awk_check "$iget" 82.0 0.85; then fail="$fail iget(${iget}M<69.7M)"; fi
if [ -n "$inv" ] && [ "$inv" -gt 306 ]; then fail="$fail invoke(${inv}ns>306ns)"; fi
if [ -n "$frame" ] && [ "$frame" -gt 257 ]; then fail="$fail frame(${frame}ns>257ns)"; fi
if [ -z "$dense" ] || [ -z "$iget" ] || [ -z "$inv" ] || [ -z "$frame" ]; then fail="$fail missing-bench-output"; fi
if [ -n "$fail" ]; then echo "PERF REGRESSION:$fail"; exit 1; fi
echo "perf baselines hold"
