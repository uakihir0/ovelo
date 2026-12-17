# Performance lane roadmap — consolidated analysis (2026-12-16)

Static-analysis-driven ordering of the interpreter/runtime performance
work. Every item here is analysis-complete or analysis-ready; the
census run (OVELO_OPCENSUS, already instrumented) supplies the final
evidence for the structural investments.

## Ordered levers (payoff per unit risk)

### 1. snapfast env-walk removal — READY TO APPLY, biggest known win
`lib.rs:13612`: `std::env::var_os("OVELO_SNAPFAST")` evaluates on EVERY
non-static invoke when the vm flag is off (production default). Environ
walks cost hundreds of ns; simple dex steps cost tens of ns. At a
representative invoke share this is plausibly 30-50% of total
interpreter wall time in real apps. Fix is 3 lines (OnceLock memo —
exact diff in ~/ovelo-work/perf-patch/snapfast-fix.diff). Verified
unfixed upstream at 8222c44cf. Zero semantic risk: env is
process-launch state. Analysis: cont.8079.

### 2. fast-hasher swap — READY TO APPLY, broad moderate win
SipHash-1-3 on every hot u64-keyed map: per-object fields (hit by guest
iget AND all host pseudo access), statics, canon_field_cache,
insn_cache, compact_plan_cache, simple_getter_cache. hashbrown 0.15
(foldhash) is already a dependency. Iteration-order audit clean
(cont.8076). Plan in ~/ovelo-work/perf-patch/fasthash-plan.md including
the iget-loop benchmark for before/after measurement.

### 3. GC tuning — measurement needed, known 42% lane
GC cost measured at 42% of wall on the K-9 focus workload (cont.200).
The headroom knob exists (OVELO_GCMULT, default 1.5x growth). Work:
measure collection frequency/scan cost across representative apps,
tune the growth factor or make it adaptive, consider incremental
marking if scan pauses dominate. This is possibly larger than items 1-2
combined on allocation-heavy workloads but needs measurement first.

### 4. dense object layout — design complete, census-gated
Full design: docs/investigations/2026-12-16-dense-object-layout.
Replaces per-object HashMap field access with class-assigned dense
slots + permanent overflow (pseudo keys force the hybrid). Pays in BOTH
interpreter and AOT lanes — compiled iget becomes an inline memory load
without runtime callbacks. The structural prerequisite for serious AOT
tier-2. Open question 1 resolved with one flagged edge (explicit-null
vs never-written stub lane). Multi-day migration, high blast radius —
gate on census iget+iput share.

### 5. AOT tier-2 (invoke callbacks) — largest project
Tier-1 compiles only pure-arithmetic leaf methods: no field access, no
arrays, no invokes, no try/catch (cont.8077 coverage anatomy). Real
application hot paths all contain invokes. Design needed: compiled-code
→ runtime callback ABI for invokes/field access, object layout (item 4)
interaction, deopt/on-stack-replacement story. Multi-week.

## Measurement infrastructure (existing)

- `interp_dense_loop_throughput` — arithmetic baseline, `--ignored`
- OVELO_OPCENSUS — per-opcode-class bucket census every 4M steps
- OVELO_MEMDBG — GC scan cost per collection
- [aot] native-dispatch hits / interp-dispatch misses counters
- planned: iget-loop benchmark (in fasthash-plan.md)

## Protocol discipline

- measure before/after with matching profiles (both debug or both release)
- never apply perf patches during gate suite runs (crates/ freeze)
- every perf change: full lib suite + one app boot smoke + gate suite
  if the change touches central machinery

### 2.5 frame register-allocation pooling — analysis complete, medium value
Every dex invoke heap-allocates its register Vec (Frame.regs, lib.rs:17331)
and frees it at return — a malloc/free pair (~50-150ns) on top of every
invoke, comparable to the snapfast env-walk. No pooling exists. Frames
nest strictly LIFO within a coroutine activation (suspension preserves
the whole stack, so no lifetime hazard), making a simple capacity-class
free-list sound. Design note: measure first — the allocator may already
be fast for hot size classes; the iget/invoke benchmarks will show
whether frame setup dominates after items 1-2 land. If it does, pool
register vectors keyed by rounded capacity; correct fallback is plain
allocation on pool miss. Add resolution: resolve_cache (tuple keys) and
str_const_cache join the item-2 fasthash swap list.

### 2.7 unified invoke-plan cache — design insight from the invoke bench
The measured invoke-loop baseline: 496 ns/invoke BEFORE, 464 after
env-memo+fasthash (reg pooling already existed). Cost anatomy of one
invoke: ~5-6 separate memoized lookups EACH with RefCell borrow+hash —
resolve_cache, hosts, simple_getter_cache, compact_plan_cache,
insn_cache, pcmap_cache — plus frame scaffolding and the dex execution
itself. Even at fasthash speed the layered lookups total ~100-150ns.
The consolidation design: ONE per-midx invoke-plan entry holding
everything the dispatch needs (resolution outcome, host-ness, getter
shape, arg-compaction plan, code item, insn table, pcmap) behind a
single lookup — the method-handle pattern. Invalidation is trivial
(classes immutable post-load; host overrides register at known times).
This is the natural stepping stone to tier-2: the plan entry is where a
compiled-code pointer would eventually live. Est. payoff 100-200ns/invoke
(~20-40% of invoke overhead) — implement after the layout decision,
measure on the invoke bench.

## Open measurement questions (post-gates profiling queue)

1. **iget cost anatomy mismatch**: fasthash predicted ~20% lane gain,
   measured 3.8% — hashing is NOT the dominant iget cost. Blended bench
   math isolates ~95ns per iget execution vs ~45-50ns accounted for by
   the visible lookups (canon cache hit + heap vec index + fields hit +
   width canon). Missing ~45ns candidates: RefCell borrow overhead
   compounding, cache-line effects across the heap Vec, the step
   scaffolding share misattribution. Method: `sample` the bench binary
   during a long run (harness sketched at /tmp/invbench_loop.sh) or
   bisect by ablation (comment-out experiments). Feeds directly into
   dense-layout payoff accuracy — if the missing cost is memory traffic
   the dense layout wins MORE than projected (slots are cache-local).
2. invoke residual after env-memo: 464ns with reg pooling already in —
   the unified plan cache targets the layered lookups; profiling same
   method validates the anatomy before implementation.

## iget handler anatomy read (cont.8101-era followup, static)

Per-execution cost inventory of the 0x52..=0x58 lane: refv register read,
canon_field cache hit (~15-20ns: RefCell borrow + hashbrown hit),
heap.get vec index (~5ns), fields hashbrown hit (~15ns), width-canon
match, register write. Accounted ~40-45ns vs ~83ns excess isolated by
the blended bench math — the missing half is invisible to static reading
(RefCell borrow-flag traffic? branch-miss cost on the Obj enum match?
cache-line spreading across heap Vec + two hashbrown tables?). PROFILING
IS THE NEXT GATE — no further iget-lane investment before the sample
profile lands. Method: copy crate to /tmp, patch bench iterations to
200M (~90s run), build+sample there (crates/ freeze does not apply to
copies, but machine load does — post-gates only).

## Decode-time canonicalization idea (parked)

canon_field's result is invariant per instruction SITE but recomputed
per execution. The decoded insn table is immutable per method — field
refs could be rewritten to canonical GIdx once after decode, eliminating
the canon lookup from the hot lane entirely (~15-20ns/iget+iput).
Hazard: hierarchy resolution can change when a NEW dex loads mid-run
(lazy class introduction) — needs either invalidation versioning or
restriction to dex-final contexts. Parked behind the profiling answer:
if the canon hit is confirmed as a major cost this is the cheap
alternative to dense layout for part of the win.

## Progress log (updated continuously)

- 2026-12-16 cont.8079-8081: env-walk family memoized + fasthash — invoke
  496→464, iget +3.8%, dense +2.8% (commit 05bf92a6f, gates r48 24/24)
- 2026-12-16 cont.8101: nine invoke fast-path memos consolidated into one
  fp_cache — invoke 449→416 (commit eb7bcbccd, gates r49 24/24)
- 2026-12-16 cont.8102: sample profiling found dbg_flag at 7% leaf time;
  66 hot-lane sites moved to process-lifetime HotFlags struct — invoke
  416→324 (sub-350 target met), dense 85→90.5M, iget 35.1→36.3M
  (gates r50 in flight). Cumulative invoke: 496→324ns (-35%).
- 2026-12-16 cont.8226: table_cache unification + hotflags sweep of the
  jdk modules (690 sites, 128 new flags) — dense 90.5→92.9M, iget
  36.3→38.0M, invoke 324→319ns. Cumulative invoke: 496→319 (-36%).
  perf-baseline.sh baselines updated (gates r51 in flight).
- 2026-12-16 cont.8227: REAL-APP EFFECT confirmed — feeder reader
  time-to-content minutes → 2-4 SECONDS end-to-end. The env-walk+hotflags
  lanes (measure memoization, JSON lexer, choreographer) were the actual
  app-level churn cost, not microbench artifacts.
- anatomy update (static, pre-r51): invoke 319ns residuals are the probe
  gauntlet in exec_frame entry (10+ OnceLock gates, ~20-40ns — master-gate
  fix prepped), STEPFL OnceLock re-read per instruction (hoist prepped),
  one raw OVELO_INVDBG env scan per invoke, plus resolution+plan cache
  hits (~50-70ns — full invoke-plan consolidation). 72 raw env presence
  checks survive in jdk modules (FRAGDBG x14, KSER family x15) — extended
  sweep prepped.
- next: frame-probe master gate, stepfl hoist, rawenv sweep, then the
  dense-layout step-1 shadow write per the implementation anchors. The
  invoke anatomy is thin enough now that tier-2 compilation is the
  structural jump after dense layout.

## Progress log (cont.8258-8265 — dense line closed, invoke lane surgery)

- **Dense object layout: CLOSED at step 2, read-path negative.** Step 1
  shadow-write + step 2 authoritative read + step 2b per-callsite cache
  all landed (flag-gated OFF). Honest measurement: dense read is
  consistently ~15% SLOWER than the legacy canon+fields 2-hit path
  (62.7-69.4 vs 76.7-78.3M insn/s, dev AND release profiles). The
  per-callsite cache did not rescue it. Step 3 (legacy elimination)
  deprioritized — it would force the slower read for memory savings
  only. Infrastructure remains as correctness scaffolding. The iget
  lane is closed to further optimization — the win was never there.
- **Bench validity lesson**: interp_iget_loop_throughput measured the
  never-written miss chain (36M) not the iget lane; corrected fixture
  (write the field once) reads 76.75M. Baselines in perf-baseline.sh
  updated; stderr-swallow bug in the script fixed (it never measured).
- **Opcode census (feeder boot)**: invoke = 12% of instructions but
  ~75-80% of TIME; iget+iput 21% of count but ~5% of time. The census
  retroactively explains the dense-negative result: the iget lane was
  never worth optimizing.
- **AOT tier-1 coverage measured**: 3.2% of feeder boot methods compile
  (1799 vs 54k rejects — rejects are exactly the invoke/field/new
  families). Tier-2 trampoline design updated with milestones and the
  register-spill correction (SSA vars are NOT memory-backed).
- **Invoke lane surgery landed**: args Vec pooling (malloc/free per
  invoke removed) + MCode unified cache (2 hits+3 clones → 1 hit+1
  clone per frame). New bench interp_invoke_frame_lane_throughput
  measures the interpreted-frame lane (252ns first reading) — the lane
  ~97% of real methods take.
- **Cost floors measured**: pthread recursive lock+unlock = 6.9ns —
  vm_lock elision schemes not worth the soundness risk.
- Post-gates queue: native-lane fat (vec![0i64] malloc + code reparse +
  unconditional describe_method per compiled dispatch), INVOKE_PROBES
  master gate (~20+ probe gates per invoke, est. 4-8% total), straggler
  write migration completion, GC tuning sweep. All patches prepped in
  ~/ovelo-work/perf-patch/.
- 2026-12-17 cont.8274: native dispatch lane slimmed (nreg pooling,
  args recycling, lazy trap-site formatting) + write centralization
  completed. Sequential bench methodology fixed — cargo runs ignored
  benches in parallel by default, which inflated frame readings up to
  2x. Current: compiled invoke 255-267ns, interpreted-frame invoke
  223-232ns. perf-baseline.sh now measures sequentially and gates the
  frame lane too. Gates r53 24/24 green.
- 2026-12-17 cont.8275: invoke probe gauntlet consolidated under one
  process-lifetime master gate, including the outer invoke() wrapper
  probes that the first sweep missed. Controlled pre/post binary A/B
  (7 alternating runs each): compiled invoke 263→246ns median,
  interpreted-frame invoke 227→212ns median. Positive probe behavior
  verified. This closes the mechanical invoke-prefix cleanup; remaining
  invoke cost is resolution/frame semantics and tier-2 territory.

## Progress log (cont.8462-8463 — AOT lane batch and allocation lane)

- Tier-2 exact-service lattice landed and validated: arithmetic/control in
  Cranelift, heap/type/allocation/throw/monitor/invoke through exact runtime
  services. Feeder static census reached 61,533/61,533 opcode-compilable;
  sampled emission is 100% after terminal-athrow and switch-alignment fixes.
- Tier-3 invoke lanes landed incrementally: static/direct lane, receiver-class
  keyed virtual/interface lane, and constructor lane. Negative lane decisions
  cache only permanent structural/interception states; temporary resolution,
  clinit, compilation, depth-cap, and pseudo-receiver states stay exact.
  Conditional rooting removes register-range registration for service-free
  compiled frames; leaf scaffold elision removes Java-frame/TLS scaffolding
  when no service edge exists.
- Controlled microbench points after the batch: simple static lane about
  9.7ns/invoke; typed trampoline about 114-119ns; wide-register lane about
  8-9ns after register-file reuse; constructor-loop lane about 97-112ns/iter
  versus interpreted 315-339ns/iter after allocation metadata caching.
- Allocation path reductions: process-lifetime heap env probes, dense-write
  skip when the dense experiment is disabled, allocation metadata caching,
  metadata reuse across allocation sub-steps (cont.8480), and clinit success
  bitsets (cont.8481). Constructor-loop lane now ~88-94ns/iter versus
  interpreted ~300-330ns/iter. HeapConfig consolidation measured neutral
  (sites already memoized) and was discarded; caller-class lazy scoping in
  the typed trampoline likewise measured neutral and was discarded — only
  its compiled invoke-super regression pin was kept.
- Owner-filter expansion completed the evidence-driven frontier: jsoup
  (2,609/2,609 emission), non-coroutines kotlinx (2,981/2,981), and
  selective androidx.collection (573/573 emission; +2,571 laneish K-9
  invoke sites; Sparse* stays filtered for sparse_call interception). The
  dynamic lanecensus then validated the collection narrowing in production
  shape: MutableScatterMap.get is the #1 lane hit in K-9. Everything still
  filtered is host-canonicalized, coroutines-coupled, or host-integrated
  framework code — the frontier is closed.
- Real-app validation: Secuso Sudoku's former compute-bound generation wall
  materially broke on the r65 binary — nonzero level counts materialized and
  GameActivity started within a 180s probe. Feeder reader time-to-content had
  already improved from minutes to seconds during the interpreter-lane batch.
- Outstanding frontier after dynamic lanecensus: (A) fastpath lane — the
  dominant miss volume is fastpath-covered methods (Object.getClass,
  Object.<init>, String.charAt, collection accessors) paying full typed
  trampoline scaffolding before the fastpath early-return inside invoke();
  a lean gate-side fastpath route is the largest remaining real-app
  optimization. (B) compose-runtime narrowing — K-9 misses are dominated
  by dex-pure snapshot/slot-table machinery, a larger and riskier audit
  surface. (C) Obj enum stride — Vec<Obj> elements pay HostState's largest
  variant size for every allocation including plain instances; measurement
  first, then possibly per-variant boxing.
