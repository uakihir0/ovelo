# AOT tier-2 — invoke/field-access compilation design sketch

Status: DESIGN SKETCH — the capstone performance project (5-10x lever
per cont.7840/7832). Prerequisite chain: unified invoke-plan cache
(the compilation unit registry) and dense object layout (makes compiled
field access a memory load instead of a callback).

## Why tier-1 is not enough (cont.8077 anatomy)

Tier-1 compiles only pure-arithmetic leaf methods: no field access, no
arrays, no invokes, no try/catch, must end in return. Census shows the
real cost lives exactly in the excluded families — invoke is 12% of
instructions but ~55-65% of time; iget+iput is 20% of count. A compiler
that excludes both accelerates almost nothing real.

## Core design decisions (to resolve at implementation time)

1. **Runtime service ABI.** Compiled code needs: invoke resolution and
   dispatch, field access fallback, allocation, type checks, exception
   raising. Shape: a service function pointer table (one per service,
   stable addresses for the VM lifetime) whose pointer is either passed
   as a hidden first argument to every compiled method or held in a
   thread-local the compiled prologue loads once. The thread-local is
   faster but requires compiled methods never migrate across host
   threads without re-anchoring — the coroutine migration machinery
   (cont.7860/7861) makes the explicit-argument shape safer.
2. **Register representation.** Keep the slot ABI (i64 lanes) — compiled
   code already treats V as opaque slots. Reference/scalar tagging
   happens at the interpreter boundary and at runtime-service crossings.
   No per-instruction tagging inside compiled arithmetic.
3. **Field access.** Two tiers: monomorphic-ish fast path — with dense
   layout, compiled iget is guard(class matches compile-time resolved
   class) + load slot at constant offset; on guard failure call the
   runtime service (subtype or unexpected object). Without dense layout
   every field access is a service call — still correct, less fast.
   This is why layout lands first.
4. **Invoke compilation.** Compiled invoke = call the invoke-plan's
   dispatch through a service trampoline. Eventually: direct compilation
   of the callee into the same module when statically resolvable
   (static/direct invokes, final methods) — the real win, eliminating
   the dispatch scaffolding entirely for the monomorphic majority.
5. **Deopt model.** Method-level bail, not per-instruction: if a compiled
   method hits an unsupported shape (unexpected object type, unresolved
   call), it throws a builtin DeoptException internally and the whole
   activation restarts in the interpreter. Per-frame restart is sound
   because dex frames are side-effect-restartable only at invoke
   boundaries — NO, they are not: restarting re-executes completed
   side effects. Correct model: deopt must resume at the CURRENT pc with
   register state marshalled back — the compiled method keeps a
   resumption table mapping bailout points to dex pcs and spills live
   registers before every service call that can deopt. This is the
   expensive part of the design; start with service calls that cannot
   deopt (resolution failures throw real Java exceptions instead —
   semantically correct as-is).
6. **try/catch.** Compiled methods with try regions stay interpreted
   (tier-1 rule) until the exception table mapping exists — phase 2.

## Sequencing

1. unified invoke-plan cache — the registry compiled units plug into
2. dense object layout — the field-access enabler
3. tier-2a: compile invoke-containing methods with service-call invokes
   and deopt-free service semantics — measure on real apps
4. tier-2b: direct mono morphic inlining, exception tables, array ops

## Expected magnitudes

Interpreter step ~36 cycles; cranelift-compiled arithmetic/field code
runs at near-native — the residual cost is service crossings. If invoke
dispatch shrinks from 464ns to trampoline+service ~50-100ns for the
monomorphic majority, the invoke-dominated time share roughly halves;
compounding with field-load compilation the aggregate 2-4x on real apps
is plausible before any inlining. Tier-2b is where 5-10x lives.

## Implementation milestones (cont.8265 addendum — post-census replan)

Measured context the original sketch predates: invoke scaffolding is now
252-279ns (not 464); tier-1 coverage is 3.2% of methods on feeder boot;
dense layout step-2 landed but the interpreter dense READ measured
negative — slots remain valuable for tier-2 however, because compiled
code cannot afford hashbrown lookups at all: a slot load at constant
offset is the ONLY way to compile field access. The dense negative result
does not weaken the tier-2 case; it changes nothing about the compiled
field-access design.

### Milestone T2a-0: interpreter-trampoline compilation of invoke-free
### methods WITH field access (smallest real step)

Scope: compile methods whose bodies use the tier-1 whitelist PLUS
iget/iput/sget — but still no invokes, no try, no arrays. Runtime
services needed: exactly one (field-access fallback); the fast path is
a slot load at constant offset guarded by class match.

ABI sketch: extend the tier-1 ABI with a service pointer arg:
`fn(regs, trap, svc) -> i64` where svc is `*const` to a pinned struct of
service function pointers (heap_get_slot, heap_put_slot, throw_npe…).
The Vm owns the struct for process lifetime — no thread-local anchoring
needed, coroutine-migration-safe by construction.

Compile-time requirements: the iget's field ref must resolve at compile
time to a slot position — positions are hierarchy-stable (cont.8226), so
the guard is `class_idx == compile-time canonical declaring class` and
the offset constant. Guards fail → service call → interpreter semantics.

Expected win: unknown until measured — these are leaf accessors
(getters/setters), which the simple_getter fast path already covers
partially. HONEST ASSESSMENT: small. The real tier-2 win needs invokes.

### Milestone T2a-1: invoke-containing methods with trampoline invokes

The true capstone first step. Compiled invoke = marshal out-args into a
service buffer, call `svc.invoke_trampoline(midx, kind, args_ptr, n)`,
which runs the EXISTING interpreter invoke path wholesale (resolution,
host fast paths, exec_frame). The compiled caller saves/restores its
register window around the service call — the dex register file IS the
regs array, so spill is free: registers already live in memory.

Deopt: NOT needed for the trampoline design — resolution failures and
host paths are interpreter semantics already, exceptions propagate as
the tramp out-param. The compiled method only bails on shapes the
compiler rejects AT COMPILE TIME, never at runtime.

Cost model per compiled invoke: ~30-60ns service crossing vs ~250ns
interpreter opcode+invoke — saves most of the dispatch scaffolding for
compiled→anything calls. For compiled→compiled callees the trampoline
itself can later learn the direct code pointer (inline cache in the
tramp — zero compiler complexity).

What makes this milestone heavy: correct inverse-register mapping
(widths, move-result writeback), branches across invoke sites,
cranelift regalloc fidelity for the i64 slot array (memory-backed, so
mostly straightforward), and the compilation-unit invalidation story
(none needed — methods are immutable).

### Ordering decision

T2a-1 skips T2a-0: methods that contain BOTH invokes and field accesses
dominate real code; a compiler that handles invokes subsumes the field
fast path. Field-access compilation is a follow-on increment inside the
same trampoline architecture (service call first, slot-load fast path
when positions are compile-time stable). Estimated implementation:
service ABI + trampoline + compiler extensions ≈ multi-day; validation
via the existing bench lanes + gate suite + real-app boots.

## Register-spill correction (cont.8265 — from reading build_function)

The sketch claims "the dex register file IS the regs array, so spill is
free: registers already live in memory" — WRONG for the tier-1 compiler
as built: dex registers are cranelift SSA `Variable`s. Incoming args are
loaded from the regs array ONCE at entry; moves and arithmetic never
write back. Therefore compiled invoke sites MUST:

1. spill every live dex register to the regs array at constant offsets
   before the service call (nregs stores — the array is the same one the
   trampoline hands the interpreter invoke machinery),
2. call the trampoline,
3. reload/def_var every register the continuation reads (cranelift's
   optimizer coalesces redundant reloads; simple-minded full reload is
   the correct starting point — values are memory-image exact).

Cost per compiled invoke: ~nregs stores + reloads (~5-15ns for typical
4-16 register methods) + service crossing — still far under the ~250ns
interpreted invoke. move-result: the trampoline's return value is the
result slot; the move-result instruction def_vars it directly.

The alternative — compiling with memory-backed registers throughout —
would make every arithmetic op a load-op-store chain and is strictly
worse; SSA-with-spills-at-calls is the right shape (it is what real
JITs do at deopt points).
