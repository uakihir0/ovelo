# Census floors — cont.7369 refresh

All alloc floors verified on the current post-merge tree through seven
full rotations (cont.7300-cont.7369). Methodology: each census runs
ALONE in its own process (one-census-bench-at-a-time rule); evidence
gzips verified non-empty before commit.

| lane | floor | latest latency | evidence |
| --- | --- | --- | --- |
| virtual scalar dispatch | 4.00 allocs/call | 666-854 ns | scalar-confirm-cont7369.log.gz |
| virtual ref dispatch | 8.00 allocs/call | 750-1068 ns | ref-confirm-cont7365.log.gz |
| exception deep-chain throw | 7.02 allocs/throw | 1762-2145 ns | deep-throw-confirm-cont7366.log.gz |
| exception shallow throw | 5.02 allocs/throw | 1064-1523 ns | shallow-throw-confirm-cont7367.log.gz |
| instantiate bare | 0.01 allocs/call | 206-280 ns | instantiate-confirm-cont7368.log.gz |

## Data-backed rejects (closed, do not re-litigate)

- cont.2086 shallow-throw closure: 4.02 construct-only vs 5.02 throw =
  1.00 throw-mechanism alloc — the throw mechanism itself is NOT free
  but fully accounted; no further optimization surface in this lane.
- cont.7302 parallel-segv rescope: production never drops NativeLibs
  (vm.natives retains all for VM lifetime) — the GLOBAL_SYMS cross-
  binding unmap race is test-infrastructure-scoped only, mitigated by
  ELF_TEST_LOCK serialization. Refcounting redesign NOT warranted.
- cont.7362 extreme-subnormal float formatting divergence: ovelo prints
  rust-shortest "5.0E-324"/"1.0E-45" where java prints "4.9E-324"/"1.4E-45"
  — java emits correctly-rounded digits of the exact binary value at the
  shortest roundtripping length. Proper fix = java-exact digit generation;
  deferred as cold-edge (values below 1e-300 essentially never reach
  app-visible formatting).

## Measured optimizations landed historically

- virtual dispatch -56%, exception deep-chain -22%, instantiate -67%
  (floors above reflect post-optimization state).

## Correctness-defect tally this era (cont.7338-cont.7367)

11 real defects fixed with failing-first pins: JsonParser latin-1
mangling + surrogate pairs, UTF-16 family x6 (line offsets, hit-testing
both directions, StaticLayout slicing, TextView length, getTrimmedLength,
TextUtils getChars/copy), word-wrap trim boundary, JsonReader depth-cap
stack exhaustion, HmacMD5 getInstance rejection.
