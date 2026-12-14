# Census floors — measured state (cont.2142 refresh)

All numbers measured isolated (one census bench per cargo-test process;
shared-process numbers are inflated artifacts). allocs/call is the
deterministic metric; ns/call jitters run to run.

## Current post-merge floors (re-confirmed cont.2109-2141)

| surface | allocs/call | last confirm | evidence |
| --- | --- | --- | --- |
| virtual scalar dispatch | 4.00 | cont.2113 (786ns) | scalar-confirm-cont2113.log.gz |
| virtual wide (J) dispatch | 4.00 | cont.2077 | virtual-wide-dispatch-census-cont2077.log.gz |
| virtual ref dispatch | 8.00 | cont.2078 era | virtual-ref-overload-census-cont2078.log.gz |
| virtual ref-overload (3 same-name) | 8.00 | cont.2078 | same — overload multiplicity costs ZERO |
| virtual ref deep-chain (depth 3) | 8.00 | cont.2081 | virtual-ref-deep-chain-census-cont2081.log.gz |
| mixed scalar+ref arity-2 | 9.00 | cont.2087 | virtual-mixed-arity2-census-cont2087.log.gz |
| instantiate no-arg | 3.00 | cont.2132 | instantiate-confirm-cont2132.log.gz |
| instantiate 2-arg widget-shaped | 4.00 | cont.2132 | instantiate-confirm-cont2132.log.gz |
| construct-exception (no throw) | 4.02 | cont.2086 | exception-construct-only-cont2086.log.gz |
| shallow throw+materialize | 5.02 | cont.2141 (1125ns) | shallow-throw-confirm-cont2141.log.gz |
| deep-chain throw+materialize | 7.02 | cont.2119 (2254ns) | deep-throw-confirm-cont2119.log.gz |

## Measured wins this era (before → after)

| lane | before | after | change | merged in |
| --- | --- | --- | --- | --- |
| virtual scalar dispatch | 9.00 | 4.00 | -56% | cont.2067 numeric-key cache |
| exception deep-chain | 9.02 | 7.02 | -22% | cont.2075 ThrowSite::Snapshot(Box<[GIdx]>) |
| instantiate no-arg | 9.01 | 3.00 | -67% | cont.2084 shape_cache |
| instantiate 2-arg | 10.01 | 4.00 | -60% | cont.2084 shape_cache |

## Data-backed closures and rejects (do not re-litigate)

- **Throw mechanism cost is exactly 1.00 alloc** (cont.2086): construct-only
  variant (identical new-instance + <init>, no athrow) measures 4.02 vs the
  throwing shape's 5.02. The entire throw mechanism — athrow + lazy snapshot
  capture + propagation — is the single boxed snapshot, already its floor.
  The residual 4.02 is ordinary object construction, not throw overhead.
  CLOSED with numbers; no convergence variant exists.
- **Resolver cost model closed** (cont.2078/2081): cost depends only on
  argument-desc shape, NEVER on hierarchy depth or overload count — both
  measured zero-cost after first resolution.
- **ref lane 8.00 residual** (cont.2071): the +4 over scalar is the
  runtime-desc pattern construction; deferring it touches reentrant
  resolution semantics — reject-documented, not a live lane.
- **mixed-arity2 9.00** (cont.2087): worst-of-both explained — misses the
  interned scalar pattern table AND pays runtime-desc construction.
  Measured-and-explained, same reject rationale.
- **wide = narrow scalar parity** (cont.2077): measured 4.00 both, nothing
  to optimize.
- **hwaccel/native census** is structurally non-separable in-process:
  frame production lives in the host GPU pipeline, not the instrumented
  interpreter. Measured limitation, deferred to the full-profile bench.

---

## Amendment (cont.2179, 2026-12-14)

**instantiate bare floor superseded**: re-measured isolated at 0.01
allocs/call, 218 ns/call (2000 warm iterations) — warm steady-state
instantiation is now effectively allocation-free, versus the 3.00
floor recorded below. Evidence: `instantiate-confirm-cont2179.log.gz`.
The improvement postdates the original table (shape_cache era
compounding, including concurrent-session work); no regression in any
other lane — scalar 4.00 / ref 8.00 / deep-throw 7.02 all re-confirmed
in the same era (scalar-confirm-cont2159, ref-dispatch-confirm-cont2159,
deep-throw-confirm-cont2167).
