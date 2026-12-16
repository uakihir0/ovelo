# Unified invoke-plan cache — implementation design (post-gates work)

Census-driven priority (cont.8082): invoke is 12% of instructions but
~55-65% of interpreter time at 464ns/call. The layered-lookup anatomy:
each invoke does 5-6 independent memoized lookups (resolve, hosts,
getter-shape, arg-plan, insns, pcmap), each a RefCell borrow + hash hit
even after the fasthash swap. Consolidating them behind ONE lookup is
the largest single microarchitectural lever below tier-2 compilation.

## Design

```
struct InvokePlan {
    host: Option<HostCall>,           // registered override, if any
    getter: Option<GIdx>,             // simple-getter field shape
    arg_plan: Option<Rc<Vec<String>>>,// compaction plan (param type descs)
    code: Option<Rc<CodeItem>>,
    table: Option<Rc<Vec<Insn>>>,
    pcmap: Option<Rc<Vec<u32>>>,
}
invoke_plans: RefCell<hashbrown::HashMap<GIdx, Rc<InvokePlan>>>
```

Keyed by the RESOLVED midx (loc.midx): virtual resolution is receiver-
dependent and stays a separate cache upstream; everything downstream of
resolution is fixed per method. Dispatch order is unchanged (snapfast
special-case → host override → null check → getter fast path → dex
execution) — the plan only consolidates the static facts the branches
read. The snapfast lane is receiver-dependent and stays outside.

## Invalidation

- Classes immutable post-load → no method-shape invalidation needed
- register_host after a plan exists must invalidate that midx's plan
  (or insert the host arm directly). Host registration happens
  overwhelmingly at VM/framework setup before app code runs, so the
  invalidation path is cold.
- The legacy individual caches can remain as the plan-fill sources on
  first build; once the plan exists they are bypassed entirely.

## Measurement

invoke-loop bench (interp_invoke_loop_throughput): before any of this
work 496 ns/invoke; after env-memo+fasthash 464. Target: sub-350
(~25% overhead reduction). Verify no regression on iget/dense benches.
Correctness: full lib suite + gate suite (invoke dispatch is THE most
central machinery — a plan-cache bug breaks everything everywhere).

## Interaction with tier-2

The plan entry is where an eventual compiled-code pointer lives —
building this consolidation first means tier-2 slots into one place
instead of re-touching every dispatch branch.
