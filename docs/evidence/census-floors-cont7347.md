# Census floors — cont.7347 refresh

All alloc floors verified on the current post-merge tree through four
full rotations (cont.7300-cont.7347). Methodology: each census runs
ALONE in its own process (one-census-bench-at-a-time rule); evidence
gzips verified non-empty before commit.

| lane | floor | latest latency | evidence |
| --- | --- | --- | --- |
| virtual scalar dispatch | 4.00 allocs/call | 687-847 ns | scalar-confirm-cont7346.log.gz |
| virtual ref dispatch | 8.00 allocs/call | 749-1068 ns | ref-dispatch-confirm-cont7347.log.gz |
| exception deep-chain throw | 7.02 allocs/throw | 2102-2145 ns | deep-throw-confirm-cont7339.log.gz |
| exception shallow throw | 5.02 allocs/throw | 1137-1523 ns | shallow-throw-confirm-cont7340.log.gz |
| instantiate bare | 0.01 allocs/call | 217-280 ns | instantiate-confirm-cont7342.log.gz |

## Data-backed rejects (closed, do not re-litigate)

- cont.2086 shallow-throw closure: 4.02 construct-only vs 5.02 throw =
  1.00 throw-mechanism alloc — the throw mechanism itself is NOT free
  but fully accounted; no further optimization surface in this lane.
- cont.7302 parallel-segv rescope: production never drops NativeLibs
  (vm.natives retains all for VM lifetime) — the GLOBAL_SYMS cross-
  binding unmap race is test-infrastructure-scoped only, mitigated by
  ELF_TEST_LOCK serialization. Refcounting redesign NOT warranted.

## Measured optimizations landed historically

- virtual dispatch -56%, exception deep-chain -22%, instantiate -67%
  (floors above reflect post-optimization state).
