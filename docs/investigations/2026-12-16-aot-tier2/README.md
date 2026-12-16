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
