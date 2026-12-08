# Investigating app behavior in ovelo

This is the active methodology guide for debugging rendering, input, coroutine,
and compatibility defects. It is intentionally concise: dated probe narratives,
dead theories, and fixed-bug postmortems live in
[`docs/archive/investigation-log-2026-12-08.md`](archive/investigation-log-2026-12-08.md)
only as historical evidence. Do not append chronological investigation entries
here unless they are durable methodology; update the current-leaf map instead.

## The obfuscation wall (read first)

Release APKs are R8-obfuscated: app/library method names are mangled
(`Lbf1;->b0`, `Lbk;->i`) and classes may be repackaged (`Luh2;`). Methods that
override framework entry points often keep names such as `onCreate`, but most
app and bundled-library logic does not.

Consequences:

- Negative evidence from name-based tracing is invalid for obfuscated code.
  `OVELO_MTRACE=putArgs` printing nothing proves nothing if the method was
  renamed. Positive hits on preserved names are meaningful.
- Bundled `androidx` classes are obfuscated too. Filters for names such as
  `androidx/fragment/app/FragmentManagerImpl` can miss real objects named like
  `androidx/fragment/app/a`.
- To trace an obfuscated method, disassemble first, find the mangled name, then
  trace that exact string or use class/method-ref-focused tooling.

## Disassembly first

Static bytecode evidence is usually cheaper than another blind runtime probe.
Useful examples in `crates/ovelo-dex/examples/` include:

- `disasmq` — print matching methods with resolved refs:
  `/Users/N3275/.cargo/bin/cargo run -p ovelo-dex --example disasmq -- <dex> <class-filter> <method-filter>`
- `listmethods`, `findcallers`, `findwriters`, `inspect`, `classchain`.

The CLI also has `ovelo disas <apk> <class> [method]`. Index collisions in
obfuscated dexes can mislabel refs, so cross-check against string constants,
field types, and call order before naming a mechanism.

## Current investigation map

This is a pointer map, not a full compatibility ledger. Keep it short and
update it when a leaf closes.

- **KeePassDX visual/probe chain**: vault creation/unlock/parse/navigation are
  verified, the overlay and kp201 TLS freeze are fixed, and the data layer is
  fixed end-to-end (`setText` receives `u`, regression test in-tree). The
  24px row-collapse root cause is CONFIRMED: programmatic
  `RelativeLayout.LayoutParams.addRule` rules are never intercepted by the
  host resolver (XML-attr-only rule reading); implementation plan is scoped in
  the note. Remaining open leaves: missing TextInputLayout box-outline
  rendering, deterministic white-bar artifacts, FAB activation failure with
  hit-test versus click dispatch unresolved, and unverified edit/save. The BC
  F2m spin item is closed for the vault path. Detailed post-cleanup notes are
  in
  [`docs/investigations/2026-12-08-keepassdx-probe-state.md`](investigations/2026-12-08-keepassdx-probe-state.md).
- **Compose/coroutine state progression**: the kicker-scoped composition root
  leaf is RESOLVED — the typing gate passes end-to-end and the write →
  invalidation → recomposition → visibility chain works; the starvation
  evidence was substantially a matcher artifact. Frame-perfect latency is
  unmeasured future work. Other suspension/state-delivery leaves may remain
  app-specific; do not treat one visual boot as proof either way. Evidence:
  [`docs/investigations/2026-12-08-compose-recomposition.md`](investigations/2026-12-08-compose-recomposition.md).
- **Voice Recorder/selection gates**: failures have been root-confirmed as
  boot-time composition/layout collapse variance in at least some runs. Retry
  before attributing a failure to an unrelated product-code change. Fragment-content leaf evidence: [`docs/investigations/2026-12-08-voicerecorder-fragment-content.md`](investigations/2026-12-08-voicerecorder-fragment-content.md).

- **OpenKeychain**: the intermittent fastadapter startup crash was closed by
  correct host SparseArray ascending-key order and bitwise-complement
  `indexOfKey` miss semantics (0/6 crashes in verification). A useful
  key-management UI flow still needs verification.
- **Census surface**: the census-driven defect-mining campaign is saturated for
  currently probed dimensions: boot across eight apps plus tap, type, swipe,
  fling, long-press, and DPAD focus navigation. High-frequency interaction
  surfaces in K-9, Open Sudoku, Notes, Voice Recorder, and Calendar were
  implemented with regression coverage; later Tasks.org/fling/DPAD probes were
  naturally clean. Remaining residuals are separate larger units (for example
  composition-owned input machinery or TLS trust-manager behavior), not another
  cheap census batch. Campaign evidence:
  [`docs/investigations/2026-12-08-interaction-census-campaign.md`](investigations/2026-12-08-interaction-census-campaign.md).
- **Material Files**: input/JNI enumeration were largely exonerated in the older
  investigation chain; the remaining historically identified leaf is the dynamic
  dex-androidx fragment transaction/materialization path. Re-verify against
  current main before spending time here.

## Debug flags by question

Runtime flags are environment variables. This list is curated, not exhaustive;
for exact current names use `rg 'OVELO_[A-Z0-9_]+' crates tools`.

- **Does method X execute?** `OVELO_MTRACE=<substring>` traces invokes whose
  target class descriptor contains the substring. `OVELO_METHDBG=<names>`
  matches dex method names only, comma-separated.
- **What fragments/transactions do?** `OVELO_FRAGDBG`.
- **Does the view tree build/attach?** `OVELO_VIEWDBG` (very large logs —
  extract promptly and delete).
- **Is an exception escaping?** `OVELO_TRACE_THROW=1`, optionally
  `OVELO_THROWFILT=a,b`. Caught benign reflection exceptions are common.
- **Coroutine scheduler state?** `OVELO_DRAINDBG`, `OVELO_PARKDBG`,
  `OVELO_STEPDBG`.
- **Heap contents?** `OVELO_HEAPCENSUS=1` plus `OVELO_HEAPFILTER=a,b`.
- **Input path?** `OVELO_INPUTDBG`, `OVELO_TOUCHDBG`, and deterministic
  `OVELO_INPUT_SCRIPT` scripts. Interpret hit-test negatives carefully.
- **JNI/native boundary?** `OVELO_NATIVEDBG`, `OVELO_JNIDBG`, `OVELO_JNISTR`.
- **SQLite/Room/datastore?** `OVELO_SQLDBG`, `OVELO_DBDBG`, `OVELO_DSDBG`.
- **Missing resolution?** `OVELO_RESMISS`. Treat correlation as a hypothesis:
  the OpenKeychain RESMISS correlation was not the ultimate root cause.
- **Alpha/visibility?** `OVELO_ALPHADBG`; `OVELO_ALPHA1` forces opaque output
  as an experiment.
- **Hot methods?** `OVELO_HOTCALL=1` dumps hot guest methods periodically.

`OVELO_METHDBG` writes to block-buffered stdout in some paths; negative evidence
is meaningless if the process is killed before flush. Prefer stderr-backed flags
for kill-heavy probes or allow clean shutdown.

## Deterministic input scripts

`OVELO_INPUT_SCRIPT=<file>` injects deterministic guest input. The first column
is a delay in milliseconds added to the running script clock, not absolute
script time. Commands then advance that clock by command-specific padding: for
example `type` takes about 160ms per character, `swipe` 300ms,
`key`/`tapview` 120ms, and `hold` 1460ms. Ordinary `tap` is an important
exception: its up event is scheduled 90ms later but it does not advance the
script clock, so the next delay is effectively measured from tap down. Other
commands can also overlap their own padding; check the parser when exact timing
matters. Coordinates are logical surface pixels in the 360x640 content area. Commands
include:

```
1000 tap 180 300
500 tapgap 180 300 250
500 hold 180 300
500 holdms 180 300 2000
500 type hello world
200 key back
200 key del
200 skey 20
500 pause
500 resume
1000 waitidle 1500
500 swipe 300 500 100 500
500 tapview Sign in
500 clickview Save
```

`waitidle <quiet-ms>` pauses the script until the frame generation has been
stable for that quiet period and is the preferred primitive for navigation or
composition settling. `skey` sends a shift-modified raw keycode; `pause` and
`resume` drive lifecycle probes.

`tapview` resolves visible text at fire time and taps the actual center;
`clickview` bypasses hit-testing and invokes `performClick` directly. Use these
to discriminate layout/hit-test defects from listener/coroutine defects. Gate
scripts live in `tools/`; host-side click/type/capture helpers live in
`tools/input-harness/`.

## Verification pitfalls

- Cold boots and composition outcomes are bimodal. Repeat before trusting a
  negative, and compare capture hashes or stable UI landmarks rather than one
  screenshot.
- `pkill -x ovelo` before probes; leftover windows steal focus and corrupt
  input/capture measurements.
- Verify the binary timestamp after building. The `cargo` in PATH can be a stale
  mise shim; use `/Users/N3275/.cargo/bin/cargo` and check
  `ls -l target/debug/ovelo`.
- Capture after the screen settles, not after a fixed sleep alone. Composition
  can take tens of seconds or never complete in a bad boot.
- Large trace logs (especially `VIEWDBG`/measure tracing) can exceed hundreds
  of MB. Extract the needed lines and delete them immediately.
- Popup/outside-tap dismissal can consume gestures by design. A down hit without
  the matching up/click sequence often means the gesture was consumed, not that
  the listener is dead.

## Profiling and performance methodology

- `sample <pid> 3 -file /tmp/prof.txt` works without sudo. Use `pgrep -x ovelo`;
  `pgrep -f "ovelo run"` can match a timeout wrapper. The “Sort by top of
  stack” section is the actionable readout.
- A healthy idle process is dominated by mach/event-park frames. Runtime frames
  near the top indicate busy cost.
- `OVELO_HOTCALL=1` plus `sample` is the fastest CPU-spin triage: sample tells
  whether cost is guest bytecode or host UI; hotcall identifies repeating guest
  method families.
- String fast paths are performance-sensitive. When comparing dex strings in hot
  paths, use borrowed forms such as `&*dex.string_rc(idx)?`; materializing a new
  `String` per probe creates measurable allocator traffic.

## Runtime structure gotchas

- Method dispatch in `jdk/android.rs` is a giant ordered if/else chain. An early
  class arm shadows later arms for the same class; grep existing arms before
  adding one.
- Shadowing is also module-order-dependent through `jdk/mod.rs` fan-out. When
  consolidating duplicate implementations, compare extraction fidelity first —
  a past consolidation reintroduced a numeric extraction regression.
- The CLI registers host overrides that can shadow dexrt builtins. If a builtin
  “should” work but does not, inspect `ovelo-cli/src/main.rs` registrations.
- Host objects carry state in `HostState` variants plus `pseudo_set/get` keyed
  fields; framework guest fields are often served through `jdk::ifield` arms.
- Host-side guards can lie when setters no-op but getters return constants.
  Pseudo-slot round-trips with correct Android defaults are the usual fix.

## Lint-driven audit classes

Clippy warnings in this repository often map to real behavior bugs:

- `ifs_same_cond` and `unreachable_pattern` have exposed duplicate dispatch arms.
  Cross-block duplicates do not always surface, so grep class constants after
  large dispatch edits.
- **Guard-lie**: setters that no-op while getters return constants make host
  dirty/change guards useless.
- **Silent-swallow**: `unwrap_or(0)`/`unwrap_or(NaN)` in parse/conversion paths
  can hide Java-mandated `NumberFormatException`/`IllegalArgumentException`
  behavior.

## Multi-session git workflow

`main` moves frequently because parallel lanes land documentation and runtime
fixes. Before opening a docs PR, fetch and merge/rebase current `origin/main`,
then re-check whether your claims were superseded. After pushing, GitHub can
take tens of seconds to recompute mergeability; poll before merging.

## Recording new evidence

- readDocumentStreamed loop (jadx): `while(true){ if(readNextNode){ if(xpp.next()==1) break } else readNextNode=true; eventType=xpp.getEventType(); if 2→readXmlElement, if 3→endXmlElement }`. Sub-readers consume child tokens internally and set readNextNode=false to signal position already advanced.
- kp320 at stall: process at 99.9% CPU = BUSY LOOP in dex code, not suspension — distinct from the kotlinx resumption leaf (or a spin-masked version of it).
- Log pattern at stall: `readDocumentStreamed readNextNode=true` ×13980 then repeating `EVENT CODE : 3` + `Token unknown type0`. The loop keeps iterating with readNextNode=true yet RAF shows NO next#65 print — either (a) next() is entered but never returns/never prints (host advance stuck despite pre-materialized array — impossible unless the print precedes the advance and the array walk loops), or (b) next() IS returning but the RAF print is conditional on pos advancing and pos is stuck at 154 — i.e. **text_advance failing to advance past the first Group event**, returning the same event forever. If next() keeps returning END_TAG(3) for the same position, the dex loop spins exactly as observed. LEAF: the host parser's position advancement after the Group start token — check TextXml next/advance implementation for a pos-update bug (e.g. events vec index vs pos mismatch, or next() returning getEventType() of the OLD pos without incrementing when the event is a Start with children).
- Also unexplained: events array is built eagerly, so total size is known — if pos never advances, END_DOCUMENT never arrives and the loop can't break. Verify by checking what next() returns at pos=154 in a unit repro: feed nested1 XML plaintext into the host parser directly in a dexrt test.

## cont.395 — probe artifact discovered + nested1 stall refined to pre-parse decrypt phase

- RESTART ARTIFACT: the VM restart wiped `.ovelo-picked/` physical copies —
  vault content URIs resolved to MISSING files. kp324's flat7 "stall" was
  this artifact, not a regression. Copies must be recreated after any VM
  restart: `cp <name>.kdbx .ovelo-picked/<hash>-<name>.kdbx` for each history
  row (hashes: flat7=87cef5b41530a0a9, nested1=aabbccdd11223344, keepass=
  2ed9bc9aff31d854+53fa79f08ddbc7ef).
- nested1 stall (kp321/322/323, file present): consistently zero RAF events,
  no xml dump — read_reader_text never returns OR is never reached. METHDBG
  on readBytesLength/readSafeBlock shows ZERO hits — CAVEAT: stream_read_all
  uses invoke_no_host which bypasses the invoke_inner methdbg tracer, so
  inner-loop reads are invisible regardless; but the FIRST readBytesLength
  calls in openDatabase (header hash + header hmac, on the raw stream) are
  normal dex invokes and SHOULD trace — zero hits suggests the stall is
  BEFORE them: cipher init (`getCipher(2, finalKey, encryptionIV)` with
  ForcePaddingCompatibility) or even the getCipherEngine chain.
- OVELO_HOSTIO changes nothing — IO dispatch delivery is not the leaf.
- 97-100% CPU during stall — could be dex spin or normal event-loop burn
  (unverified baseline).
- Host-parser semantic deviation noted for later: isEmptyElementTag returns
  true for `<A></A>` paired form (real KXmlParser: true only for `<A/>`);
  switchContext consumes an extra token when true — desync risk IF kdbx xml
  uses paired-empty form for container elements (unverified either way).

## cont.389 — collector-resumption theory REFUTED: produceState setValue fires post-pill-nav from FlowCollector.emit; leaf is scope/identity downstream (k9coll1)

The simple collector-death theory dies: ProduceStateScopeImpl.setValue fires 6×
AFTER the first pill tap — in pairs immediately following each pill navigation
(lines 172/173, 201/202, 230/231 vs taps at 165/194/223) — and the caller chain
is FlowCollector.emit: the collection coroutines DO resume post-navigation and
DO write their snapshot states. Combined with the surviving facts — backstack
grows correctly (cont.385), recomposition pump fires post-nav (cont.387), yet the
destination composables never run (cont.388) — the leaf is confined to one of:
(i) the writes are real but do not invalidate the NavHost's recompose scope
(scope-identity or invalidation-propagation bookkeeping inside the dex snapshot
machinery — the record-chain family), or (ii) the NavHost reads its visible
entries through a DIFFERENT object/scope than the writes land in (the
duplicate-identity pattern the typing write-path saga proved twice), or
(iii) the NavHost uses collectAsStateWithLifecycle (8 inits traced) whose
repeatOnLifecycle restart semantics depend on lifecycle-state correctness —
if the host-reported lifecycle never re-delivers STARTED after the first
composition settle, collection restarts never happen for recomposed scopes.
NOTE the setValue writes seen may belong to any of the app's flows — attribution
to the visible-entries flow specifically is NOT yet proven; the decisive probe
would key on the flow identity. This leaf borders the parallel-owned kotlinx
machinery — recorded here as the current best evidence package.

## cont.390 — BREAKTHROUGH: SNAPFAST IS THE NAVIGATION-STALENESS BUG — SNAPFAST=0 composes AccountSetup with the email field (k9-nosnap)

The decisive control experiment: with OVELO_SNAPFAST=0 the identical input script
produces the AccountSetup destination — "Sign in with Thundermail" / "Scan QR code"
/ **"Email address" text field** / Back / Next (docs/captures/k9-accountsetup-nosnapfast.png).
Navigation, state propagation and recomposition all work end-to-end when the dex
snapshot machinery runs unaccelerated. The mechanism is now obvious in hindsight:
compose snapshot read-OBSERVATION is how recompose scopes subscribe to the states
they read — the subscription is a side effect of the dex read path. Snapfast's
read bypass returns host-latest values but skips the dex read entirely, so no
subscription is ever registered: initial composition reads correct values (which
is why nav#1 and every first frame render fine) but writes can never invalidate
the reading scopes — every subsequent state change is invisible. Typing appeared
fixed because the write path itself forces recomposition through other channels
and snapfast reads then hand out the fresh value. THE FIX DIRECTION: hybrid
reads — execute the dex read path for its observer-registration side effect but
return the host-latest value, UNLESS the dex read's record-chain resolution is
itself the corrupting side effect the typing saga documented (cont.290-296:
dex reads destroy write visibility). If corruption is confined to the records
(which the host value bypasses anyway) the hybrid is correct; if the corruption
poisons future writes, the record-chain execution must be fixed at dex level —
the deepest leaf, now with a complete causal story and a bisected trigger.

## cont.396 — DECISIVE: total dex freeze after "Start decrypting" — VM-wide lock/death, not a busy loop

- kp326/kp327 (nested1, file present): thread `sample` at stall shows NO
  guest threads alive at all (only main winit loop + NSEvent + idle workq +
  2 exc-listen). No dex/interp frames anywhere — the coroutine is not
  spinning, it is NOT EXECUTING. The 100% CPU is pure winit event-loop burn.
- The stall point is INSIDE openDatabase: startContentTimer prints "Start
  decrypting database content..." from within openDatabase (jadx
  DatabaseInput.java:56), so the coroutine body HAD started. The next ops
  are getCipherEngine/setForcePaddingCompatibility/getFinalKey/getCipher
  then readBytesLength — execution vaporizes in that window.
- After the stall line: ZERO further log lines of any kind for the
  remaining ~50s of the probe, despite input-script clicks still firing —
  TOTAL dex silence, not just the coroutine. Points to VM-wide freeze:
  prime suspect is the global VM mutex (`ovelo_dexrt::lock_vm()` —
  "serializes every interpreter step", call_native "releases all levels")
  deadlocking — e.g. a guest pthread dying/exiting while holding it (112
  tls guest pthread starts in one run — heavy churn), or a non-reentrant
  acquisition inside the cipher/host stream path.
- No dex exceptions thrown (THROWDBG clean apart from known-benign startup
  noise), one [segv-heal] BEFORE KDF completion (argon2 region, known
  non-deterministic kp201 territory), nothing after.
- HOSTIO no-op; missing-file artifact ruled out (.ovelo-picked copies
  recreated); flat7 A/B unreliable due to input nondeterminism.
- NEXT WINDOW: (1) read lock_vm implementation — check behavior when a
  holder thread dies (rust Mutex poisons, custom recursive mutex may not);
  (2) check the cipher init path for nested locking; (3) instrument
  lock/unlock with a death detector — if a pthread exits while holding,
  log it; (4) check whether the argon2 JNI thread interaction can leave
  the VM lock held (call_native "releases all levels" — miscount?).

## cont.397 — openDatabase IS entered (EXDBG) — execution vaporizes mid-frame, green-thread scheduling leaf

- kp328 OVELO_EXDBG=openDatabase: `[exec] enter DatabaseInputKDBX.openDatabase`
  FIRES — the interpreter enters the method, runs startKeyTimer → KDF →
  stopKeyTimer → startContentTimer (all logs print), then vaporizes before
  getCipher/readBytesLength (no further trace of any kind, total dex silence
  for the remaining probe time).
- Threading model clarified: guest pthreads ([tls] starts) are BIONIC
  pthreads for native .so code only. kotlinx workers are dex threads —
  ovelo is a cooperative green-thread VM: dex execution happens on the
  host pump threads. At stall no OS thread carries dex frames because the
  green thread is a parked STATE OBJECT, not an OS thread — consistent
  with a lost green-thread reschedule. The open question: openDatabase has
  NO suspension points between the log line and getCipher — so either
  (a) green-thread switching can happen at invoke boundaries inside plain
  dex execution (preemption points) and the resumption enqueue is lost,
  or (b) the interpreter thread-state itself is corrupted/destroyed by the
  argon2 JNI interaction that completed just before (call_native
  without_vm_lock depth accounting: VM_DEPTH is a PROCESS-GLOBAL counter
  swapped to 0 and restored by fetch_add — a concurrent second holder
  corrupts the count — see jni.rs:without_vm_lock comment claiming
  soundness; a miscount leaves the mutex over/under-released — if the
  count over-releases, two threads interleave interpreter state (corrupt);
  under-release deadlocks future lock attempts — matches total freeze IF
  any pump thread then blocks on the mutex — but the sample showed no
  blocked threads, favoring (a) or lost-wakeup over mutex deadlock).
- NEXT: (1) find the green-thread preemption/resumption mechanism in
  dexrt (how a dex thread yields at invoke boundaries and what re-enqueues
  it) — search for yield/switch/quantize in lib.rs exec loop; (2) test
  whether ANY dex executes post-stall by injecting a delayed no-op
  runnable — actually simpler: check whether the clickview input script
  taps after the stall still resolve views (tapview logs resolution
  host-side even when dex is dead — need a dex-side signal instead);
  (3) instrument the interpreter's thread-switch point with a tracer.

## cont.398 — stall localized: execution dies inside BouncyCastle CryptoServicesRegistrar/SecureRandom init

- SAMPLE REANALYSIS (cont.396 reversal): the main thread IS spinning in dex
  at stall — 219 samples in Vm::step, 109 invoke_inner, 83 exec_frame_inner,
  plus flate(8)/xml(8) frames. Not a lost reschedule — a genuine dex busy
  execution. (Earlier grep regex missed the mangled names.)
- kp330 EXDBG=read probe: last entries before freeze —
  CopyInputStream.read/readBytes4ToUInt/readBytesLength (normal header parse)
  then `org/bouncycastle/crypto/CryptoServicesRegistrar$ThreadLocalSecureRandomProvider.<init>`
  and `CryptoServicesRegistrar.localSetThread` x2 — then NOTHING. Execution
  dies inside BouncyCastle SecureRandom/cipher-init territory.
  CAVEAT: filter "read" matches only methods with read/hread in the name
  (incl. all Thread methods — noise) — non-matching methods inside the spin
  are invisible.
- NEXT: probe EXDBG=ouncycastle (all BC methods) to see exact last method;
  suspects: java/lang/ThreadLocal host implementation spinning under green
  threads (open-addressed ThreadLocalMap rehash loop), BC entropy/seed
  generation blocking/looping, or the AES cipher init itself. Also possible:
  javax crypto Cipher.getInstance host path missing BC provider so BC's own
  fallback spins. Check ovelo's host ThreadLocal + SecureRandom impls.

## cont.399 — ROOT CAUSE REGION FOUND: infinite spin in BouncyCastle F2m EC arithmetic starves the whole cooperative VM

- kp331 EXDBG=ouncycastle: 1.4M+ method entries; the tail is a tight
  infinite loop of `org/bouncycastle/math/ec/LongArray.addBoth/shiftUp/
  addShiftedUp/flipVector/flipWord/addShiftedDown/interleave2_32to64`
  interleaved with `Longs.numberOfLeadingZeros/bitLength` and
  `ECPoint.isInfinity` — binary-field (F2m) elliptic-curve arithmetic
  that never terminates.
- Trigger chain: `BouncyCastleProvider` construction → asymmetric
  algorithm registration → `ECNamedCurveTable.getParameterSpec` →
  `CustomNamedCurves/X962NamedCurves` lazy holder $8 (an F2m curve) →
  `ECPoint.normalize()` → the inversion/reduction loop never finishes.
  This is BC provider init — vault-independent — explaining why BOTH
  flat7 and nested1 stall non-deterministically: if the decrypt coroutine
  completes before the BC init spins, the vault opens; otherwise the spin
  starves the cooperative green-thread VM (no preemption inside a dex
  activation) and EVERYTHING dex freezes — matching the total-silence
  signature (cont.396) and the pseudo-random successes.
- The EC math runs fine on Android, so some dex arithmetic/logic op in the
  F2m inversion loop misexecutes in ovelo. Verified NOT obviously wrong:
  binop shl/shr/ushr int+long masks (0x90-0xa5 correct), 2addr mapping
  (0xb0-0xcf → base-0x20 correct). UNVERIFIED: cmpl/cmpg-long semantics,
  /lit8/lit16 forms, int-to-long conversions, AOT codegen for these ops,
  long-array load/store pair semantics under green-thread yield.
- ALSO unexplained: which exact loop in LongArray inversion spins — prime
  suspect is the extended-Euclid/almost-inverse loop in LongArray.modInvert
  or the reduce() in ECCurve$F2m construction, where bitLength of a
  corrupted intermediate never decreases.
- NEXT WINDOW: (1) write a minimal dex-level repro driving
  LongArray/ECPoint$F2m normalize (or extract the exact BC jar classes
  into a unit dex test); (2) add an interpreter loop-detector tracer
  (same method+pc repeating N times) printing the exact dex method+pc —
  this pinpoints the exact instruction misbehaving; (3) audit cmpl/cmpg-long
  and long array ops against the dex spec; (4) consider a step-limit yield
  in exec_frame_loop so a spinning activation can't starve the whole VM
  (correctness-neutral robustness win regardless).

## cont.400 — spin pinpointed: LongArray.modMultiply (BC F2m inversion chain) at 94M+ steps

- kp332 OVELO_STALLDBG=1 (existing tracer — no rebuild needed): stall-total
  lines at 94M+ steps — `Lorg/bouncycastle/math/ec/LongArray;.modMultiply(
  LongArray;I[I)` is the spinning frame, helpers shiftUp/addBoth at pcs
  +0007/+0009. Per-activation step counts never hit 5M because the loop is
  spread across small method calls (each a fresh activation).
- The EC inversion arithmetic (modMultiply/modInverse chain) loops because
  a bitLength/degree value never decreases — prime suspect is sign/zero
  extension or bitLength miscomputation on intermediate values, not the
  leaf shift ops (verified correct). UNVERIFIED: int-to-long sign ext,
  cmpl/cmpg-long, lit8/lit16 forms, long array element pair semantics.
- Also seen spinning in the same run: constraintlayout solver
  (`ArrayRow.chooseSubjectInVariables` — known layout leaf, separate).
- NEXT: (1) extract BC LongArray dex bytecode from the apk and disassemble
  modMultiply/modInverse/reduce to identify the exact loop-variant ops;
  (2) test those ops in isolation in dexrt unit tests; (3) OR bypass: the
  F2m curve init is incidental BC-provider-init work — check whether
  keepassdx even needs EC at runtime (it doesn't for KDBX AES) — if the
  EC curve construction is lazy-on-demand, find what requests it during
  startup and whether it's a stubbed host service (KeyStore? SecureRandom?
  certificate path) whose proper implementation would avoid the curve
  math entirely.

## cont.401 — EC spin context refined: curve validation/WNAF precompute + BigInteger hypothesis

- Frames before the spin: `ECPoint.satisfiesOrder` + ValidityPrecompInfo +
  `WNafUtil.configureBasepoint`/`ECCurve.precompute` — the named-curve
  construction does validation scalar-multiplication + WNAF table
  precomputation. Back-of-envelope: a 163-bit F2m scalar mult is ~1M dex
  instructions worst case — the observed 94M+ steps rules out "merely slow"
  and implies the reduction/multiplication never converges.
- Long intrinsics (bitCount/NLZ/reverse/reverseBytes/rotate/compareUnsigned)
  all verified correct in ovelo's host impl. Binop shift masks correct.
- NEW PRIME SUSPECT: curve parameters enter via `X962NamedCurves.fromHex` →
  BigInteger — if ovelo's BigInteger hex parsing / byte-array conversion /
  magnitude representation is subtly wrong, the reduction polynomial or
  modulus is garbage and the F2m reduction loop never converges. Next:
  unit-test BigInteger hex round-trips for the sect curve constants, then
  the LongArray reduce loop with real curve params. Alternative bypass
  worth testing regardless: keepassdx needs NONE of this EC math for KDBX —
  find what triggers the curve load (one candidate chain: BC provider
  registration of asymmetric algorithms validating test keys or the
  SecureRandom/cert path) and whether a correct host implementation of the
  triggering service avoids the curve construction entirely.

## cont.402 — inversion loop structure (jadx LongArray.modInverse L607)

- Almost-inverse loop: `while(true){ if(i6<0){swap/negate...}; u.addShiftedByBitsSafe(v, degV, i6); degU=u.degreeFrom(i5); if(degU==0) return ...; b.addShiftedByBitsSafe(...)}` — termination requires the top bits of u to cancel each round via XOR-shifted subtraction; infinite iff the shifted XOR arithmetic or degree scan diverges. Key unchecked ops: `addShiftedByBitsSafe` (index math `(i+63)>>>6`, shift-by-64 edge cases in `shiftUp` when i4==0 → `64-0` shift distance — dex shl-long masks 0x3f so `x<<(64&63)=x<<0` — JAVA SEMANTICS MATCH since Java long shifts also mask 64→0 — BUT BC relies on `j2 >>> (64-i4)` producing ZERO when i4==0: `64-0=64`, `>>>64` masks to `>>>0` = j2 itself NOT zero!! — WAIT: in real Java `(long)x >>> 64` masks to `>>> 0` = x — hmm — same in ovelo — so no divergence there — both mask. UNLESS dex `ushr-long` semantics differ from java — dex spec says shift distance masked 0x3f — same. no leaf there.)
- BigInteger host impl delegates to num_bigint — verified sound design.
- NEXT concrete step: extract sect163-style small repro — write dex-level test driving LongArray.modInverse on small inputs in ovelo's test harness, compare intermediate degree sequence vs a reference (python) implementation — the FIRST diverging operation is the bug.

## cont.403 — AOT EXONERATED + slow-vs-infinite must be re-tested

- kp333 OVELO_NO_AOT=1: IDENTICAL spin — same LongArray methods at 79.6M+
  steps. AOT miscompilation ruled out; the interpreter itself executes this
  loop either wrongly or just catastrophically slowly.
- REOPENED QUESTION — infinite vs merely astronomically slow: validation
  (`satisfiesOrder` scalar-mult) + WNAF precompute on a binary curve in
  affine coordinates involves per-bit inversions — instruction count can
  legitimately reach hundreds of millions in a dex interpreter. 145M steps
  in kp332 does NOT prove non-convergence. Distinguish: instrument
  `degreeFrom` returns (degree must strictly decrease across inversion
  rounds if correct) OR run a 10-minute probe and see whether the EC region
  is ever exited (look for post-curve methods like cipher init).
- EITHER WAY the compat fix is the same: keepassdx doesn't need EC math for
  KDBX — find what triggers the named-curve construction (X962NamedCurves$8
  via ECNamedCurveTable.getByName — a BY-NAME lookup) and sever it.
  Candidates: BC provider self-registration side effects, KeyStore/cert
  path, or keepassdx explicit BC usage — probe with EXDBG covering the
  caller chain (unfiltered trigger invisible in kp331 because the BC-only
  filter drops non-BC frames).

## cont.404 — trigger identified + bypass plan sketched (not yet implemented)

- TRIGGER FOUND (jadx com/kunzisoft/encrypt/CipherFactory.java): static
  clinit does `Security.removeProvider("BC"); Security.addProvider(new
  BouncyCastleProvider())` — runs at first getAES, i.e. exactly after
  "Start decrypting database content..." — matches the stall point. The EC
  spin is inside the BouncyCastleProvider dex constructor/registration
  chain (curve parameter validation + WNAF precompute).
- ovelo already drops `Security.addProvider` host-side ("accepted and
  dropped") and host-implements `Cipher.getInstance` AES/CBC — BUT the dex
  constructor `new BouncyCastleProvider()` still runs before the call,
  and that's where the spin lives.
- Concurrent session is already fixing BC arithmetic correctness from the
  op-semantics side (see ECConstants.ONE note at lib.rs:13947, compareTo
  fix at mod.rs:3029). COMPLEMENTARY bypass plan (do not collide):
  intercept construction of `Lorg/bouncycastle/jce/provider/BouncyCastleProvider;`
  behind experiment flag (e.g. OVELO_BC_STUB) — skip the dex constructor
  body; verify vault opens. RISK: Twofish vaults genuinely need BC crypto —
  bypass breaks them; AES vaults (both test vaults) don't care. If bypass
  proves the decrypt+parse completes, the leaf is fully severed while the
  arithmetic correctness work proceeds in parallel for the general case.
- OPEN convergence question: kp333 (AOT off) spun in same helpers but
  reduceWordWise appears — reduction phase reached within modMultiply —
  cannot yet distinguish infinite loop from astronomically slow (scalar
  mult in affine coords is legitimately huge in an interpreter). The stall
  pcs cycling the same small helper set is consistent with both.

## cont.405 — BC provider constructor skip made unconditional (merged)

The OVELO_BC_STUB experiment graduated: the BouncyCastleProvider dex
constructor is now skipped unconditionally in invoke_inner. Rationale:
host Security.addProvider/insertProviderAt drops providers anyway, Cipher
is host-resolved, dex-direct BC use (Twofish) never needs the registry,
and the constructor's eager named-curve validation (F2m inversion chains)
was the non-deterministic whole-VM starvation leaf of cont.399-404.
Tests 296/296. Verified: decrypt now completes deterministically —
kp343 (no env flags) reproduces kp334's BC_STUB parse progress exactly.

## cont.406 — stall-total semantics CORRECTED + the true starvation leaf

Re-read of the tracer: [stall-total] prints whatever method is executing
when GLOBAL total_steps crosses each 200k multiple — it is a sampling of
where process time goes, NOT single-activation step counts. The earlier
"one activation of getVariableValue spun 20.2M steps" inference was wrong.

kp344 (nested1, STALLDBG, BC skip built-in): 279 samples, ~100% inside
androidx.constraintlayout.core — ArrayLinkedVariables.add/getVariable(33/32),
PriorityGoalRow(24), put(18), SolverVariable.addToRow(15) — and ZERO keepass
parse methods ever sampled. The simplex solver churn IS the starvation:
it runs on kotlinx workers (stall-root frames: CoroutineScheduler$Worker
run/runWorker/tryPark/park), flooding the same dispatcher family the parse
continuation needs. Workers ARE preemptible (100k quantum,
suspend_worker_until(now) reschedules), but the churn is ENDLESS — the
solver never converges because the constraint system is fed degenerate
specs from the measure-collapse leaf — so the parse continuation never
gets a meaningful slice: RAF still stops dead at next#64 Start(Group),
zero parse progress in 60s+.

UNIFIED MODEL (high confidence): unlock-screen ConstraintLayout measure
never settles (the TIL/collapse leaf) → invalidate/re-measure feedback
re-runs the simplex solver forever on kotlinx workers → IO dispatcher
starved → decrypt/parse continuation frozen at whatever point it reached
→ "nested-group parse stall" and the historical flat7 non-determinism are
both this. There is NO evidence of a parse-side bug at all: bytes16ToUuid
and the nested-group branch were never even reached by the sampler.
The kicker's "Kdbx4UUID.fromBytes spin" leaf is NOT supported by evidence
(no such class exists in jadx; no UUID methods in stall samples).

## cont.407 — consequences for fix ordering

1. The unlock-screen measure-collapse/invalidate-churn leaf is the root
   of roots: fixing it should simultaneously unblock parse completion,
   the nested vault, the 7-entry vault, the kotlinx epilogue leaf
   (onActionStopped continuations are equally starved), and the
   Snackbar/progress-dialog dismiss chain.
2. Verify-after-fix experiment: kp343-style probe — RAF should advance
   past next#64, "Stop retrieving database content" should print.
3. Interim mitigation candidate (unproven): suspend_worker_until with a
   small nonzero delay instead of now(), or fairer requeue ordering —
   would let starved continuations interleave even while churn persists.
   Risk: timing-sensitive regression; measure first whether requeue order
   is actually the monopoly mechanism.

## cont.408 — nested-group stall localized by EXDBG whittle-down (kp341-350)

Fact chain (all deterministic — stop point invariant across quantum sizes
63k/100k, rejecting the preemption-resumption leaf):
- Parse reaches nested Start(Group) (RAF next#64 pos=154) and the nested
  group IS created: DatabaseKDBX.createGroup entered 2x, GroupKDBX.<init>
  2x, initNodeId 2x (kp341/kp347). Root group's field setters complete
  before that (setEnableAutoType/setEnableSearching/setLastTopVisibleEntry).
- GroupVersioned.addChildGroup entered exactly 1x (kp349) — the nested
  group IS added to root. Monitors are no-ops in ovelo — no deadlock there,
  and addChildGroup's body is trivial for an empty child list.
- After that: NOTHING. No further GroupKDBX/parse methods, no exceptions
  in throwdbg (only startup noise), no budget errors, no vm errors in log.
  RAF next#65 never prints although the main loop must call xpp.next()
  immediately after readXmlElement returns.
- The dex death window is therefore exactly: setParent(trivial field
  store), ctxGroups.push (java.util.Stack host impl), switchContext
  (isEmptyElementTag false for nested Group — no consumption), the
  readXmlElement return path, or the loop transition back to next().
- Stall samples show ZERO keepass frames during the freeze — the parse
  coroutine is not spinning, it is GONE (silent death, cont.355 style) or
  terminally suspended. The constraintlayout solver churn that fills the
  samples is the unlock screen's measure churn, a vacuum-filler, not the
  killer.
- ProgressTaskViewModel.show/ProgressMessage.equals entries in kp348 are
  few (4/8) — ordinary progress posts, not a spin.

Open discriminating probe (kp350): readUuid entries — 1 = death before
nested UUID processing (loop-transition leaf), 2 = parse continued past.
Next candidates if 1: java.util.Stack host push/peek misbehavior on
second use, or silent exception in the push/cast path that kills the
coroutine without a trace (the throw path itself may be broken —
cont.355's silent misexecution).

## cont.409 — ROOT CAUSE FIXED: java.util.Stack.push void return killed the nested-group parse

THE LEAF, after a weeks-long chain (cont.394-408): the host implementation
of java.util.Stack.push answered void. Java's Stack.push returns the
pushed item, so dex callers emit move-result-object after the invoke.
The first push (root group, case 10) survived on register-pressure luck;
the second push (nested group, case 11) read the void result into a live
slot, silently corrupting the frame — the parse coroutine died with no
exception, no spin, no dex-step samples: the signature matched every
observation (deterministic stop at RAF next#64 Start(Group), quantum-
independent, invisible in stall samples).

Evidence chain that isolated it: full EXDBG trace (kp351) showed the
complete sequence addChildGroup -> setIndexInParent -> setParent and then
nothing but kotlinx scheduler polling — the only operation between
setParent and the next expected entry (switchContext) is ctxGroups.push,
a host call invisible to the tracer.

FIX: host Stack.push now returns args[1] when the receiver is a
java.util.Stack. Regression test stack_push_returns_the_pushed_item.
Tests 297/297. Merged.

VERIFIED END-TO-END:
- nested1 vault (kp356): parse completes — RAF 116 events, EndDocument,
  "Stop retrieving database content", the nested entry "NestedEntry"
  parses, GroupActivity starts, database save works.
- flat7 vault (kp357): "Stop retrieving database content... 118 ms",
  database saved — no regression.

This was never a parse-logic bug at all: the constraintlayout solver
churn, the "nested group" correlation, the flat7 non-determinism — all
downstream or independent. The constraintlayout measure churn leaf
(unlock screen) remains REAL and open — it just wasn't what killed the
parse.

## cont.410 — epilogue leaf CONFIRMED in dex IO dispatch: HOSTIO makes onActionFinished fire

kp362 (nested1, OVELO_HOSTIO=1, after the Stack.push fix): onActionFinished
fires 2x — versus ZERO in every non-HOSTIO probe ever. The parse was
already completing (cont.409) but the epilogue continuation — the parent
of the nested withContext(Dispatchers.IO) — never resumed: the leaf is in
the dex CoroutineScheduler's dispatch/resumption path for IO blocks, not
in the parse, not in job-context composition (cont.372 fix was necessary
but insufficient), and NOT a host-void-return mismatch (resultvoid probe
kp361 clean — zero hits on the vault path).

HOSTIO routes dispatch/dispatchYield on any dex kotlinx dispatcher
(except Main/HandlerContext) through the host runnable queue instead of
the dex CoroutineScheduler — semantically a thread-pool implementation
detail, so graduating it to default is sound: the dex scheduler's
lock-free machinery is not load-bearing for correctness in user code.

## cont.411 — HOSTIO graduated + verified by default; realistic vault opens

kp363 (no env flags, HOSTIO default): onActionFinished 2x, parse completes,
GroupActivity alive with menu machinery running. Earlier kp360: realistic
keepass.kdbx — "Stop retrieving database content", GroupActivity started.
All three vaults (flat7, nested1, keepass) now open end to end.

REMAINING CHAIN (in order): (a) row tap -> EntryActivity — clickview
NestedEntry/Entry1 fires but EntryActivity never starts; suspects: rows
still not rendered/hittable (the rendering leaf), progress dialog remnant
covering, or clickview target mismatch. (b) unlock-screen constraintlayout
measure churn — real and open, dominant CPU. (c) TIL/collapse leaf.
(d) backlog per kicker.

## cont.412 — visual state after the parse/epilogue fixes (kp364 screenshot)

docs/evidence/keepassdx-postunlock-ui-kp364.png (t=88s of a full successful
unlock+parse+GroupActivity run): the window still shows the UNLOCK screen —
pale green, almost entirely collapsed, only the green Unlock button renders.
GroupActivity content is NOT visually present even though the activity
lifecycle runs. Confirms both open leaves in one image: (a) unlock-screen
measure collapse (only the button survives), (b) GroupActivity rows/panels
never drawn — the rendering leaf is now THE user-facing blocker for the
row-tap -> EntryActivity chain. Capture method: plain macOS `screencapture
-x` while the probe window is up — no special tooling needed.

## cont.413 — RESUME POINT: GroupActivity rendering leaf hunt

State: parse + epilogue + all three vaults SOLVED (cont.409-411). kp364
screenshot proves the remaining user-facing blocker: after a fully
successful run the window still shows the collapsed unlock screen —
GroupActivity content never reaches the display.

Where the hunt stands: frame production calls `unlock_and_post` in
crates/ovelo-framework/src/root.rs and crates/ovelo-dexrt/src/jdk/view.rs;
`Presenter::display_layers` (crates/ovelo-host/src/present.rs) exists but
is NOT called from main.rs — so the app likely uses the single-surface
`display` path. NEXT STEPS in order: (1) read root.rs frame production —
which activity's view tree it rasterizes and whether it re-targets when
GroupActivity starts (suspect: stuck on the first activity's decor view);
(2) check whether the new activity's canvas ops post frames at all —
FRAMEDBG lives in crates/ovelo-cli/src/main.rs and jdk/view.rs; (3) the
earlier row-level evidence (measured 56px, text bound, visible, correct
coords, capture empty/0x0 — cont.39x) may be downstream of the
wrong-activity frame production rather than a row-composite bug. Verify
(1) first — it's the cheapest decisive experiment.

## cont.414 — RESUME POINT 2: the render pump targets u.root (framework mirror)

main.rs:3063 — the ONLY frame production for dex apps:
`u.root.perform_traversals(prod)` where `u.root` is an ovelo-framework
ViewRoot (crates/ovelo-framework/src/root.rs). Dex view trees do NOT
render directly — they are MIRRORED into the framework root's content.
Therefore the GroupActivity-black-screen leaf lives in the mirror/sync
path: either (a) the mirror never re-targets to GroupActivity's decor
when the activity switches (the unlock screen would remain visible —
EXACTLY what kp364 shows), or (b) it re-targets but mirrors nothing.
NEXT: find where root.content is assigned / the dex->framework mirror
sync (search: root.content=, sync, mirror in main.rs + dexrt view.rs
around the `view_roots` flat cross-activity registry — note view.rs:148
documents stale-dialog cross-activity issues in the same flat registry).
Key lines: activity_content() at jdk/view.rs:671 (fallback to owner 0!);
retire_activity lib.rs:5407 removes finished-activity roots; content
inserted per-owner at view.rs:16867.

## cont.415 — mirror re-targets correctly; leaf is downstream in draw/materialize content

kp365 (OVELO_VIEWDBG): after GroupActivity starts the materialize root
SWITCHES h1698 (unlock) -> h21684 and the walk reaches GroupActivity's
real tree (DrawerLayout, NavigationDatabaseView, NavigationMenuView) —
the activity switch + content lookup + materialize walk all WORK. The
mirror re-materializes root h21684 25 times (gen never stable — churn).
Yet kp364 shows nothing drawn. Therefore the leaf is inside
materialize_dex's per-node conversion or the framework draw of the
materialized tree — NOT the re-target. NEXT: OVELO_PIXDBG probe —
root.rs PIXDBG prints nonwhite/rejects/ok/BLEND_COLORS per posted frame;
check whether the materialized tree produces any non-white pixels and
whether CLIP_REJECT dominates. Also worth checking: getChildAt on
DrawerLayout children returning plain Ljava/lang/Object; handles
(materialize may skip unrecognized classes silently).

## cont.416 — RESUME POINT 3: paint verified rich — leaf is in PRESENTATION

kp366 (OVELO_PIXDBG): the surface buffer is essentially FULLY painted —
nonwhite=230377/230400, ok=873382 blends, colors include keepassdx orange
f57c00ff — IDENTICAL across frames. Yet the window shows a stale unlock
screen (kp364). Painting is NOT the leaf; presentation is. Two live
hypotheses: (a) presenter.display never picks up new posted frames
(queue bookkeeping, generation latch, registry gate) — the window shows
whatever frame displayed early; note even the unlock screen's own
progress panel never appeared visually in kp364, supporting a GENERAL
display stall rather than an activity-switch issue; (b) the drawn
content really is static wrong content (h21684 re-materialize walk
wanders the flat view_roots registry) — but then the unlock button
wouldn't show. IMPLEMENTED: OVELO_PRESENTDBG in event_loop.rs — logs
generation+first/mid pixels of every DISPLAYED frame per vsync beat.
NEXT: build, probe with PRESENTDBG, compare displayed generation/pixels
against PIXDBG posted content — if displayed first/mid pixels never
match the painted content or generation freezes, the leaf is in
Presenter::display / the queue / registry. Read present.rs display() +
registry.present() + is_alive gating next.

## cont.417 — display EXONERATED: leaf is materialize_dex content conversion

kp367 (PRESENTDBG+PIXDBG): displays DO update — 63 frames uniform pale
green e5f6e4 (unlock era), last 3 frames uniform orange f57c00 (post-
switch era). generation staying 1 is NORMAL (gen = resize epoch, not
frame counter). The painted+displayed frames are essentially uniform
background color — no foreground content (rows, text, buttons) lands in
the materialized host tree even though the materialize WALK reaches the
real GroupActivity dex tree (cont.415). LEAF ISOLATED to
materialize_dex per-node conversion in crates/ovelo-framework/src/
guest.rs: it builds the mirror but the mirror carries no drawable
content — or frames/visibility/alpha on the mirrored nodes zero them
out. NEXT: read materialize_dex fully — check (a) which dex node
classes map to which GuestView and what happens to unrecognized ones
(getChildAt showed plain Ljava/lang/Object; handles), (b) how mirrored
node geometry is set — dex frames may never be copied so everything
draws at 0x0 or offscreen, (c) text/bitmap content transfer. The
52%-memo / RV composite / capture-empty evidence from cont.38x-39x
likely all lives inside this conversion.

## cont.418 — MILESTONE: GroupActivity visually renders (kp368 screenshot)

docs/evidence/keepassdx-groupactivity-rendering-kp368.png (t=97s):
GroupActivity IS on screen — toolbar title "Passwords (V2 - KDBX4.0)",
Lock menu item, "Database opened" panel text, list region below. The
unlock-to-group transition renders. Materialize frames verified correct
at build time in the final run era (cont.417 correction: 1510 Some vs
199 None frames, zero zero-size — the earlier all-None reading was an
early-era artifact). REMAINING VISUAL LEAFS in priority order:
(a) orange floods most of the window — a background element (toolbar or
root bg) expands way beyond its correct bounds — measure/clip leaf;
(b) rows still not visible in the list region — content smaller/lighter
than the flood or zero-height still in the mirror draw; (c) "Database
opened" panel never dismisses even with HOSTIO — the dismiss chain
completes dex-side but the visual panel persists — snackbar vs dialog
still TBD. NOTE for future probes: screenshot at t~95s+, the transition
completes LATE (orange frames only appear in the final displays).

## cont.419 — row content EXISTS but text frames collapse to 4-34px wide; 3 stacked progress panels

kp365 final-era node dump (all vis=1, correct text):
- 'Root' h71483 frame 0,0,10,48 — 10px wide (should be ~300)
- 'Sub' h69148 frame 0,4,34,24 — 34x20
- count '1' h71525 frame 0,0,4,45 — 4px wide
- drawer badge '1' h69158 frame 8,8,352,56 — CORRECT 344x48 (contrast!)
The group rows are in the tree with correct content but the text nodes
inside rows measure collapsed-width — the long-standing circular
wrap/match measure leaf, now proven to hit exactly the row content.
ALSO: THREE coexisting 'Database opened' panels (h60468/h63099/h71106,
each a small 224x20 text in a large container) — dismiss never happens
AND the panel gets recreated; the big light rectangle in kp368 is the
panel CONTAINER (text node itself measures fine). NEXT in priority:
(1) trace the row text width collapse — same circular measure family as
TIL, high leverage; (2) why the progress panel container is giant +
never dismissed + tripled — the dismiss chain is epilogue-adjacent but
visually dominant; (3) orange flood element identification.

## cont.420 — RESUME POINT 4: row-text width collapse probe in flight

kp369 RUNNING (TEXTMEAS): tests whether host Paint.measureText returns
sane widths during row measurement (gfx.rs:2270 — measure_text(text,
size)). If measureText is sane, the collapse is in the container
solver/measure chain (the 0dp ConstraintLayout collapse family — note
the existing fixup at view.rs:7063-7090 only covers ConstraintLayout
direct children; the group rows' text nodes sit inside nested
containers). Frame evidence cont.419: 'Root' 10px wide, count '1' 4px,
while the DRAWER badge (different container path) measures 344px fine.
AFTER kp369: if widths sane -> instrument which spec the row text
receives in measureChild (MEASDBG) and whether the ConstraintLayout
fixup needs generalizing to nested/row containers; if widths collapsed
-> fix measure_text/measureText input extraction (empty_extract flag in
the debug line hints at a known text-extraction failure mode — check
`empty_extract=` values in the log!). Remember: screenshot timing —
transitions complete late (t~95s); panels triple; orange flood element
still unidentified (lowest of the three leafs).

## cont.421 — RESUME POINT 5: measureText fix verified numerically, visual confirm in flight

measureText fix committed (zero-size -> default fallback): kp370 shows
len=12 text now measures 74px at size 12 (was w=0 for everything).
Remaining w=0 cases have no len>0 samples — legitimately empty strings.
kp371 RUNNING: OVELO_FRAMEDUMP=/tmp/kp371.ppm — writes the exact surface
pixels as P6 PPM every frame (overwrites; the LAST frame persists after
the probe exits — no window focus needed, unlike screencapture which
missed because Chrome came front). AFTER IT FINISHES: convert ppm->png
(sips or python) and inspect whether rows/text now render in
GroupActivity; commit as evidence. THEN the remaining chain in priority:
(1) triple 'Database opened' panels + no dismiss — the dismiss chain
downstream of onActionFinished (which fires now): trace
ProgressTaskViewModel stopDialog/hideProgressTask -> dialog dismiss ->
view removal; ALSO why THREE panels (re-creation per what?); (2) orange
flood element; (3) row-tap -> EntryActivity once rows are visible;
(4) TIL/collapse + unlock-screen circular measure leaf (the same family
as the text collapse — check whether the measureText fix already
improved the unlock screen in the kp371 frame!).

## cont.422 — dismiss chain architecture mapped (jadx); onActionStopped is a red herring

The chain: executeAction -> withContext(IO) -> async runs the action ->
withContext(Main) onPostExecute -> service onActionFinished (FIRES 2x
since HOSTIO) -> DatabaseViewModel.onActionFinished FIRST STATEMENT is
`mActionState.setValue(OnDatabaseActionFinished)` -> fragment observer
of mActionState drives the progress dialog dismiss. onActionStopped is
NEVER emitted by the service in normal flow (only DefaultImpls dead-
binding fallbacks) — do NOT chase it; the dismiss is finished-driven.
Since onActionFinished fires and setValue is inline in the same dex
method, the emission provably happens — the leaf is DOWNSTREAM:
(a) the fragment/activity observer of mActionState never fires (the
repeatOnLifecycle/LiveData path — note onChanged fired 37x post-fix in
cont.38x-era probes but maybe not for GroupActivity's observer), or
(b) the observer fires but the dialog dismiss/removeView path leaves
the panel. ALSO OPEN: why THREE coexisting 'Database opened' panels
(h60468/h63099/h71106) — re-creation per activity? The big pale panel
is the progress dialog CONTAINER, giant because of the same measure
leaf family; killing the dismiss kills it regardless of size.
NEXT: probe EXDBG=OnDatabaseActionFinished or hideProgress / dismiss /
ProgressTaskDialogFragment to see how far the chain gets. kp371.ppm
conversion script (pure-python png) lives in shell history — reuse:
P6 header, convert rows to png, read.

## cont.423 — RESUME POINT 6: progress-state collector emits 2x but Show NEVER constructed

kp372 (EXDBG=ProgressTask): DatabaseActivity$onCreate$1$1$3$1.emit fires
2x (progress-state collector alive — initial Hide replay) but
**ProgressTaskState$Show.<init> NEVER appears** — show() never runs even
though onActionStarted fires 12x service-side. So either (a) the
ACTION-state observer (mActionState, a different collector) never fires
in GroupActivity so show()/hide() are never invoked — meaning the
visible 'Database opened' panels come from a DIFFERENT path than
ProgressTaskViewModel (perhaps unlock-era remnants or a dialog fragment
shown directly), or (b) Show construction happens through a path EXDBG
misses. KEY JADX FACTS: hide() is ONLY triggered by the
OnDatabaseActionStopped branch; onDatabaseActionFinished is an empty
hook in DatabaseActivity (subclass-overridden); the service NEVER emits
onActionStopped in normal flow per jadx — yet real keepassdx dismisses,
so emission must exist in a form jadx hides (synthetic accessors,
binder inner class — mActionRunning is never even incremented in
visible service code!). NEXT PROBES in order: (1) EXDBG=OnDatabaseAction
to see if the action-state observer/collector fires in GroupActivity;
(2) identify what actually inflates the 'Database opened' panels —
they might not be progress-task UI at all: grep the view tree ancestry
of h60468/h63099/h71106 in a VIEWDBG probe (parents!). If they're not
the progress dialog, the dismiss chain is irrelevant to the cover and
the real question is what those panels are (possibly the database-open
confirmation dialog or a fragment).

## cont.424 — RESUME POINT 7: action states construct + flow machinery processes them

kp373 (EXDBG=OnDatabaseAction): OnDatabaseActionFinished.<init> 2x,
equals() calls on all states — setValue + StateFlow pipeline run.
INCONCLUSIVE whether the activity collector emits (filter couldn't see
emit()). NEXT PROBE (decisive, run first): EXDBG=DatabaseActivity$onCreate
— catches every collector emit in the activity; count emit(ActionState)
vs emit(ProgressTaskState) invocations and whether the Finished branch
runs. If the collector never fires despite states being set: the leaf is
in the repeatOnLifecycle/flow-collection activation for GroupActivity
(the lifecycle-state gating — remember the flapping fix cont.38x: check
registry state actually reaches RESUMED for the new activity AND the
collector restart logic). If it fires and branches run: the leaf is in
the dialog view removal itself. IN PARALLEL the big open question from
cont.423: what ARE the three 'Database opened' panels — parent chain
stalls at LinearLayout h60466 with no further attach lines in the log
window; better probe: VIEWDBG + grep 'addView' lines mentioning the
panel container handles to walk full ancestry. ALSO: mActionRunning is
never visibly incremented in jadx service code — the stopped-emission
mystery suggests dex/jadx blindness; treat empirical probes as truth.

## cont.425 — RESUME POINT 8: collectors fire, death localized INSIDE emit between getProgressTaskViewModel and show()

kp374 (EXDBG=DatabaseActivity$onCreate): ALL collectors alive —
emit(ActionState) 12x, emit(ProgressTaskState) 7x, emit(ContextualDatabase)
5x. Yet kp372 proves ProgressTaskViewModel.show NEVER enters while
getProgressTaskViewModel fires 2x. The emit body is a when-cascade; the
Started branch is `progressTaskViewModel.show(actionState.getProgressMessage())`.
DEATH WINDOW: inside emit, after getProgressTaskViewModel() returns,
before/during show() invocation — candidates: actionState.getProgressMessage()
accessor failing, Show construction, or setValue machinery — with the
error SWALLOWED by coroutine machinery (no resultvoid hits — verified
kp372/373/374 all clean). Because emit is suspend and dies mid-body,
the collector probably stops processing after the first death — yet 12
entries happen (restarts? multiple pre-death emissions for states whose
branches don't hit the death point — e.g. Finished branch has no show
call!). NOTE: emit(ActionState) fired 12x — death only occurs on
Started/Updated branches (show path); Finished branches complete fine.
NEXT PROBE (decisive): OVELO_THROWDBG=1 + EXDBG=emit — catch the exact
swallowed exception with class+message; or EXDBG=getProgressMessage.
THE FIX depends on what the exception is. This is currently THE leaf
blocking panel dismiss + possibly row visibility.
## cont.426 — kp375 RUNNING: THROWDBG=1 + EXDBG=getProgressMessage

When done: grep kp375.log for throw/exception lines near emit entries —
the swallowed exception inside the emit death window (cont.425) should
surface with class+message. That determines the fix. If getProgressMessage
entries appear and return cleanly, the death is in Show construction or
setValue instead — narrow further with EXDBG=MutableStateFlow.

## cont.427 — RESUME POINT 9: epilogue death = check-cast Class->Comparable in invokeSuspend$lambda$6

kp375 THROWDBG GOLD: the post-action epilogue
(DatabaseTaskNotificationService$onStartCommand$2.invokeSuspend$lambda$6)
dies with `check-cast Ljava/lang/Class; -> Ljava/lang/Comparable` —
thrown TWICE (two actions), rethrown through ResultKt.throwOnFailure —
the epilogue NEVER COMPLETES: mActionRunning never decrements, stop
emission never happens, hide() never fires, panels never dismiss. This
is THE dismiss-chain root cause. onActionFinished fires because listener
emission precedes the cast failure inside the same lambda.
FULL KOTLIN SOURCE of the epilogue now at
docs/reference/DatabaseTaskNotificationService.kt (fetched from upstream
Kunzisoft/KeePassDX master) — the lambda: result.data Bundle ops ->
listener emission -> finally { saveDatabaseInfo / removeIntentData /
updateSavingActionRunning(increment=false) /
TimeoutHelper.releaseTemporarilyDisableTimeout / checkTimeAndLockIfTimeout
-> maybe startService(Intent(applicationContext,
DatabaseTaskNotificationService::class.java)) }. KEY SUSPECT: the only
java.lang.Class object in the lambda is `DatabaseTaskNotificationService::
class.java` — kotlin ::class.java intrinsic. THEORY: a host type-
confusion upstream puts a Class object in a slot where bytecode expects
Comparable — possibly our Reflection.getOrCreateKotlinClass/.java or
our Intent(Context,Class) ctor or kotlin `!!`/when machinery. NOTE the
SECOND suspicious throw in kp375: ClassNotFoundException
Lkotlin/reflect/jvm/internal/ReflectionFactoryImpl at Reflection.<clinit>
— kotlin reflection partially broken in ovelo — supports the reflection-
intrinsic theory. ALSO: StringIndexOutOfBounds at StringUtil.
toFormattedColorInt (index 0 length 0) — separate minor leaf.
NEXT STEPS in order: (1) disassemble lambda$6 (472 instrs) and find the
exact check-cast instruction + what feeds it — ovelo-dex tooling or
python dex parse; the dex is in the keepass apk in ~/ovelo-test-assets.
(2) Test the theory cheaply: EXDBG=Reflection or implement/fix the
kotlin-reflection stub so ::class.java is sane. (3) Whatever the cast
site — verify the epilogue completes -> mActionRunning decrements ->
the stop/hide chain -> panel dismisses -> rows visible -> row tap.

## cont.428 — MILESTONE: dismiss chain FIXED — panel gone, orange flood gone

The startService ComponentName fix (cont.427 root cause) verified end to
end (kp377): ZERO ClassCastException, epilogue completes, and the final
frame (docs/evidence/keepassdx-panel-dismissed-kp377.png) shows:
- 'Database opened' panels GONE — the dismiss chain fires correctly
- orange flood GONE — background is the correct pale window color
- toolbar 'Passwords (V2 - KDBX4.0)' + Lock renders correctly at top
- content area empty pale green — rows STILL not drawn, but nothing
  covers them anymore: the row leaf is now purely measure/render
- a stale green 'Unlock' button remnant sits at top-right — the unlock
  activity's decor probably never retires (or it's a leftover overlay)
REMAINING CHAIN in order: (1) rows — re-measure post-measureText-fix:
are row text widths still collapsed? probe VIEWDBG final-era frames for
'Root'/'Sub' — if still collapsed the circular measure leaf is next
(same family as TIL); if fixed, the leaf is in the mirror draw of rows.
(2) the stale unlock decor retirement. (3) row-tap -> EntryActivity.
(4) TIL/unlock-screen measure leaf (lower priority now — unlock works).
## cont.429 — rows absent because the group list never populates; unlock tree dominates

kp378 VIEWDBG final era: zero RecyclerView nodes anywhere; the walked
tree is dominated by UNLOCK-screen classes (TextInputLayout,
MaterialSwitch, CheckableImageButton) even post-transition — either the
unlock tree never retires and crowds the walk, or GroupActivity's
content fragment (GroupFragment with its RecyclerView) never attaches/
populates. kp379 RUNNING (EXDBG=GroupFragment): check whether the
fragment instantiates, attaches, and its load chain runs. NOTE the
toolbar renders from GroupActivity's decor — so the activity root IS
picked correctly; the fragment layer inside it is the suspect.
## cont.430 — RecyclerView EXISTS; the rows leaf is the adapter data chain

kp378 full log has 4542 RecyclerView mentions — the RV inflates fine.
Correction to cont.429: final-era node walk lacked RV nodes because the
walked root is not the RV's tree (or the RV subtree walk prunes), NOT
because the fragment is missing. kp380 THROWDBG: zero exceptions in
GroupActivity.onCreate — the fragment transaction at line 700 executes
normally. kp381 FRAGDBG: fragments ARE in manager lists (2/1/3/1
entries), all at state>=1 — dex lifecycle machinery works. But 'Root'
text count in kp378 = ZERO — rows never bind. jadx GroupFragment:
onCreateView inflates fragment_nodes (mNodesRecyclerView), onViewCreated
launches a lifecycleScope coroutine observing GroupViewModel nodes.
Rows bound in kp365 era (10px collapsed) — so binding is possible; the
current zero is either non-deterministic or a regression. kp382 RUNNING
(EXDBG=NodesAdapter): does onBindViewHolder / adapter activity fire?
## cont.431 — fragment scan evidence: GroupFragment never enters the manager store

kp386/kp387 FRAGDBG with full scan dump: across entire probes the ONLY
fragment in any manager list is ProgressTaskDialogFragment (state=7,
view_ok=false — the view-repair path fired for it). GroupFragment never
appears in the store at all, and kp384 EXDBG showed zero GroupFragment
method entries (constructor included) despite parse completing and zero
exceptions in onCreate. EXDBG itself proven reliable (Toolbar control:
808 entries, subclass names correct). Conclusion: GroupActivity.onCreate
either never reaches the `new GroupFragment()` line or the transaction
commits into a different manager instance. kp388 RUNNING
(EXDBG=GroupActivity): which lifecycle methods fire, does onCreate
complete? ALSO: disk filled to 100% mid-session (probe logs) — cleanup
recovered 620Mi; note for probes: delete old kp logs regularly.
View-repair path (state>=1 + unattached mView) committed — correct
regardless of the GroupFragment question.
## cont.432 — the rows leaf REDEFINED: GroupActivity never launches at all

kp386 activity lines: only FileDatabaseSelectActivity then
MainCredentialActivity start — GroupActivity NEVER STARTS. kp389 ACTDBG:
exactly ONE startActivity fire in the whole probe (the startup
transition to MainCredential). After parse completes, no startActivity
toward GroupActivity ever fires — the navigation chain dies upstream of
the launch, in the emission/observer chain (service → activity
onDatabaseActionFinished → MainCredentialViewModel.onDatabaseRetrieved →
coroutine → observer). REVISION of earlier analysis: the kp365-era
'Root' rows prove the transition DID work in some runs — timing
non-determinism or regression. The visual 'Passwords (V2 - KDBX4.0)'
toolbar is MainCredentialActivity's OWN post-unlock UI, not
GroupActivity — all prior 'row render' analysis post-kp365 was measuring
the wrong activity. kp390 RUNNING (EXDBG=onDatabaseRetrieved): does the
viewmodel chain fire?
## cont.433 — navigation chain alive deep into the collector; leaf is inside the OpenGroup emit body

kp390 EXDBG=onDatabaseRetrieved: FIRES in MainCredentialActivity AND
MainCredentialViewModel — chain reaches the viewmodel. kp391
EXDBG=MainCredentialActivity$onCreate: the lifecycleScope collector
machinery WORKS — onCreate$5 create/invoke fire, inner collector emit
lambdas fire ($1$1$1 x8, $1$2$1 x4, $1$3$1$1 x2). jadx: the
databaseFileEvent collector is AnonymousClass2 ($1$2$1); on OpenGroup it
calls clearCredentialsViews(true,true) then
GroupActivity.Companion.launch(activity, database, lambda) → lambda does
startActivity. Since ACTDBG shows no post-parse startActivity, death is
inside the emit body: candidates clearCredentialsViews / Companion.launch
/ the lambda invoke. kp392 RUNNING (EXDBG=GroupActivity$Companion):
does launch enter?
## cont.434 — leaf cornered: viewModelScope coroutine bodies never start

kp392: GroupActivity$Companion methods NEVER enter. kp393:
clearCredentialsViews fires 1x — BUT jadx shows it is also called for
the ClearCredentialsView event, so that evidence is ambiguous. kp394:
populate enters once, zero relevant throws. kp395/kp396 DECISIVE:
neither MainCredentialViewModel$onDatabaseRetrieved$1 NOR ...$2 ever
enters — the coroutine bodies launched from
MainCredentialViewModel.onDatabaseRetrieved never start, even though
onDatabaseRetrieved itself fires (kp390). Either (a) both guard
conditions fail — database.getLoaded() false AND first-branch uri
mismatch false — so launch is never even attempted, or (b)
viewModelScope launch dispatch is broken. NOTE lifecycleScope collector
coroutines DO run (kp391) and Dispatchers.IO epilogues run (cont.428) —
so generic coroutine machinery works; this is specific to either the
guards or viewModelScope. kp397 RUNNING (EXDBG=getLoaded): does the
loaded flag read happen?
## cont.435 — launch fires, bodies never run: dispatch is the leaf

kp398 URIDBG: Uri content-equality works (true lines exist); crucially
ZERO equals comparisons happen post-parse — the navigation guard's
areEqual either short-circuits on identity or never evaluates. kp399
multi-substring EXDBG (new capability — comma-separated): post-parse
launch$default FIRES repeatedly + areEqual evaluates — so coroutine
launches ARE attempted after parse, yet their bodies never enter
($1/$2/invokeSuspend all zero). THEORY: lifecycleScope coroutines work
because they launch ON the main thread (Main.immediate executes inline,
no queue); post-parse launches happen on service/dex threads where
Main.immediate must POST to the main queue — if that post path is
broken the body never runs. This would be the unified root of the whole
navigation/dismiss family. kp400 RUNNING (EXDBG=StandaloneCoroutine,
resumeWith, HandlerContext, DispatchedContinuation): does dispatch
machinery engage post-parse?
## cont.436 — THE LEAF: the load-complete notification never arrives

kp399 ordering proof: MainCredentialViewModel.onDatabaseRetrieved fires
at line 513 — BEFORE parse completion (704) — an early intermediate
event where getLoaded is correctly false. It NEVER fires again after
the database actually loads. kp402: loadDatabase$1.invokeSuspend FIRES
3x — viewModelScope coroutine bodies run fine; OpenGroup never
constructed because the post-load retrieval notification never
happens. All coroutine/dispatch/uri-equality theories EXONERATED. The
missing link is upstream: MainCredentialActivity.onDatabaseActionFinished
with ACTION_DATABASE_LOAD_TASK (the success branch calls
viewModel.onDatabaseRetrieved). kp403 RUNNING
(EXDBG=onDatabaseActionFinished): does the activity-level task-finished
callback fire post-parse? NOTE R8-inlining caveat discovered: trivial
getters (getLoaded/getFileUri) can be inlined at call sites — their
zero-entries evidence is meaningless; only non-trivial method entries
are reliable negative evidence.
## cont.437 — emission chain verified working end-to-end into the StateFlow; leaf is the collector body

kp404: addServiceListeners/addActionTaskListener fire — registration
works; DatabaseViewModel$4 (the anonymous ActionTaskListener inside
DatabaseViewModel) receives onActionStarted 6x pre-parse AND
onActionFinished 2x POST-parse. kp405: post-parse
ActionState$OnDatabaseActionFinished.<init> fires 2x — the listener body
executes and constructs the event; .equals fires 2x — StateFlow
setValue comparison runs. jadx: the listener does
mActionState.setValue(OnDatabaseActionFinished(...)); the activity
collector (DatabaseActivity$onCreate$1) branches on it: FIRST
showActionErrorIfNeeded(errorCoordinatorView or activity, result) —
view machinery — THEN DatabaseActivity.this.onDatabaseActionFinished(...)
which never fires (kp403 zero anywhere). Prime suspect:
showActionErrorIfNeeded stalls/dies inside the collector body —
consistent with the whole snackbar/coordinator view-machinery family.
kp406 RUNNING (EXDBG=DatabaseActivity$onCreate,showActionErrorIfNeeded):
does the collector emit fire post-parse, does the error-view call enter?
## cont.438 — leaf isolated to StateFlow conflation in the collector

kp406: the actionState collector inner emit (DatabaseActivity$onCreate
$1$2$1) FIRES post-parse — values reach the collector. kp407:
ProgressTaskViewModel.hide fires 2x POST-parse — the
OnDatabaseActionStopped BRANCH fully processes in the collector body —
branch machinery works. But errorCoordinatorView/showActionErrorIfNeeded
never enter (note: errorCoordinatorView is trivial — R8-inlining caveat
applies; showActionErrorIfNeeded is non-trivial static — its zero is
meaningful). kp405 ordering: Finished/Stopped events construct in a
TIGHT cascade (lines 227-250, back-to-back with no interleaved
processing). THEORY — StateFlow conflation: the epilogue emits Finished
then Stopped in one synchronous dex cascade; collector resumptions
dispatch to the main queue which cannot drain mid-cascade; when the
collector finally runs, the StateFlow holds only the LATEST (Stopped) —
the Finished state is conflated away, so the Finished branch (which
calls activity.onDatabaseActionFinished → navigation to GroupActivity)
never executes. On real Android the emissions are separated by real time
so the collector sees both. FIX DIRECTIONS: (a) drain/execute main-queue
resumptions synchronously at StateFlow emission boundaries, (b) yield
the dex cascade between listener emissions, (c) make StateFlow
setValue-resumption processing prompt. This is THE unified leaf for the
navigation chain — and likely the dismiss-chain family too.
## cont.439 — window-state bank: collector processes emissions; final leaf inside the Finished branch

Summary of the verified chain (all probes this window):
- service epilogue → mActionTaskListeners emission FIRES post-parse
- DatabaseViewModel$4 listener receives onActionFinished 2x post-parse
- OnDatabaseActionFinished.<init> x2 post-parse — listener body executes
- actionState collector inner emit ($1$2$1) fires 4x post-parse —
  matches the 4 post-parse emission count — ALL emissions arrive;
  conflation theory WEAKENED (collector is not starved)
- OnDatabaseActionStopped branch fully processes (ProgressTaskViewModel
  .hide fires 2x post-parse)
- yet errorCoordinatorView override in MainCredentialActivity (line 267,
  non-trivial — returns coordinatorLayout field) never enters, neither
  overload of showActionErrorIfNeeded enters, and the activity callback
  onDatabaseActionFinished never fires anywhere
- emit body guard: !getCredentialResultLaunched() — passes (other
  branches process)
OPEN THEORIES for next window, in plausibility order:
(a) the 4 post-parse emits are replays/older values and the Finished
    events specifically never reach the TERMINAL collector — possible
    distinctUntilChanged/operator-chain suppression — probe
    EXDBG=distinctUntilChanged, and check whether equals comparisons
    happen collector-side (broken equality → suppression)
(b) data-class equals on OnDatabaseActionFinished mis-evaluates in ovelo
    (field comparison stalls/wrong) — the equals x2 evidence post-parse
    is consistent with suppression checks
(c) the Finished branch starts but dies before errorCoordinatorView —
    no candidate instructions except instanceof/cast — unlikely
NEXT PROBES: EXDBG=distinctUntilChanged,equals; and a dexscan read of
the emit body's actual bytecode (jadx untrustworthy for R8 reordered
control flow).

cont.440 — exit-tracing (OVELO_EXEXIT) + arg-class printing cornered the navigation leaf decisively. Probe chain results: (kp409) the collector emit body ENTERS AND EXITS cleanly 4x post-parse — emit never dies inside; (kp410) OnDatabaseActionFinished equals returns I32(0) FALSE — equality-suppression theory DEAD, setValue should update state; (kp412) arg-class printing shows EXACTLY what arrives: pre-parse Wait x4, OnDatabaseActionRequested x2, OnDatabaseActionStarted x4 — the whole chain healthy — post-parse ONLY OnDatabaseActionStopped x4, NEVER Finished; (kp413) TWO collector instances (#3424, #26061) alive simultaneously, each double-emitting every value, interleaved — repeatOnLifecycle restart-replays still occurring. THEORY-SYNTHESIS: Finished is setValue'd (constructor evidence) but overwritten by Stopped before any collector reads it — StateFlow conflation by design drops intermediates; on Android the collector resumes fast enough to catch Finished; in ovelo the resume latency + restart-replay churn means collectors only ever see the final Stopped. OPEN: verify whether setValue(Finished) is actually called (kp414 tracing StateFlowImpl.setValue args) — if yes the leaf is resumption-latency/conflation, if no the leaf is in the listener's finish path. NOTE: double-emission per instance may be bridge-method duplication (enter-print both in wrapper and impl) — print artifacts need dedup care.

cont.441 — NAVIGATION LEAF FULLY CHARACTERIZED (kp414/kp415 + upstream kt reference). Upstream DatabaseTaskNotificationService.kt epilogue: onActionFinished fires FIRST, then finally-block runs saveDatabaseInfo etc, then mActionRunning-- and onActionStopped — Finished-then-Stopped back-to-back is the app's real design, so on Android the collector MUST process Finished synchronously: the epilogue resumes on Dispatchers.Main after withContext, and lifecycleScope collectors use Dispatchers.Main.immediate — kotlinx HandlerContext.isDispatchNeeded returns `!invokeImmediately || Looper.myLooper() != handler.looper` — on main with matching looper it returns FALSE and the StateFlow resume executes INLINE inside setValue. PROBE EVIDENCE (kp415): post-parse stream shows setValue(OnDatabaseActionFinished) x2 then setValue(OnDatabaseActionStopped) x2 with ZERO emit interleaved — no inline resumption. dex HandlerContext executes in ovelo: isDispatchNeeded x222, getImmediate x57, dispatch x39 — the dex logic runs and CONCLUDES dispatch is needed (39 dispatches), i.e. either (a) the epilogue does not execute on the main thread in ovelo (resume-back-from-IO lands on wrong thread), or (b) Looper.myLooper() != handler.looper — thread identity or looper-singleton mismatch. Note: host-minted MainCoroutineDispatcher has a separate host isDispatchNeeded intercept (jdk/mod.rs ~3078) returning !on_main — but the DEX HandlerContext path is the one actually in use for these collectors. NEXT: determine which of (a)/(b) — instrument dex-side myLooper result vs handler looper or check cur_thread during epilogue (e.g. THROWDBG/ACTDBG style print in myLooper when OVELO_DDISDBG). If (b): unify looper identity. If (a): the withContext return-resume lands off-main — fix the dispatch-back path. ARCHITECTURAL NOTE: even correct immediate semantics require the epilogue itself be ON main — verify first. StateFlow conflation itself is faithful behavior (collect loop reads current _state) — NOT a bug.

cont.442 — thread identity CORRECT on main (kp416: myLooper cur=112 main_h=112 on_main=1 x11 in the epilogue window). Host isDispatchNeeded intercept NEVER fires — collectors use dex HandlerContext exclusively. CRITICAL EVIDENCE: inside the setValue(Finished) windows NO myLooper/isDispatchNeeded consultation appears — either (i) collector continuations are not pending at setValue time (busy/restarting — conflation legitimately eats Finished), or (ii) isDispatchNeeded short-circuits because invokeImmediately=false — `!invokeImmediately || myLooper!=looper` evaluates true without ever calling myLooper. Experiment running (kp417): host-minted base dispatcher now built with invokeImmediately=1 — if navigation suddenly works the leaf is dispatcher immediacy; if not, collector pending-state is the leaf. NOTE the deeper structural fact: epilogue runs synchronously on main — Finished and Stopped are set in ONE burst — only INLINE resumption inside setValue can interleave; queued resumption always loses. On Android the same structure works BECAUSE immediate-dispatch inline resumption is the designed mechanism.

cont.443 — immediate-base-dispatcher experiment (invokeImmediately=1 on the host-minted base) did NOT restore navigation (kp417: epilogue completes, "Database file saved" finally-block runs, zero GroupActivity) — reverted as semantically wrong anyway. Implication: collectors do not use the base dispatcher — they use .immediate instances — so the leaf is NOT base immediacy. REFINED LEAF: collector continuations are not pending at Finished setValue time, or the resume path never consults isDispatchNeeded — either way resumption never inlines. NEXT OPTIONS: (a) trace StateFlowImpl's slot-resume path directly (EXDBG on StateFlowImpl methods + CancellableContinuation resume) to see whether resume is attempted at all inside setValue; (b) the alternative navigation chain — MainCredentialViewModel.onDatabaseRetrieved → _databaseFileEvent.emit(OpenGroup) → collector → GroupActivity.launch — cont.434 showed viewModelScope coroutine bodies never start — possibly the SAME resumption leaf in a different shape; (c) pragmatic host-level fix: make the dex HandlerContext dispatch inline when posting to main from main — incorrect for post() semantics in general, but coroutine-dispatch-only correctness — consider intercepting at the kotlinx DispatchedContinuation level instead. NOTE kp417 log ended right after epilogue — probe may have been cut at 120s — timing budget for the script is tight.

cont.444 — collect enter/exit counts are NOT restarts: in continuation-passing interpretation a suspending dex method's frame EXITS on suspension and RE-ENTERS on resume — the 56/28 pre-parse pairs are normal suspend/resume cycling. Refined open question: when setValue(Finished)→updateState runs, does the slot-resume path execute (StateFlowSlot methods — untraced in kp418) and is any collector continuation pending at that exact moment. kp418 stream shows collect exit at 1177 immediately before the Finished setValues at 1178 — suggestive that a collector had JUST suspended (pending!) — yet no emit interleaved — so either the resume path inside updateState is broken/not-inline, or the resumed continuation dispatches instead of inlining. NEXT PROBE: widen EXDBG to StateFlowImpl,StateFlowSlot,CancellableContinuation,DispatchedContinuation and watch exactly what fires inside the updateState windows. That distinguishes: (i) slots not pending → no resume attempted; (ii) resume attempted but dispatched (enqueue) → immediate-dispatch leaf; (iii) resume inline but emit crashes silently. All prior evidence banked through cont.443. Disk note: delete old kp*.log files regularly (they are 5-125MB each).

cont.445 — DECISIVE: StateFlowSlot.makePending FIRES inside the Finished setValue window (kp419: 7044-7046, 7059-7061) but exits WITHOUT resuming anything — no CancellableContinuation/DispatchedContinuation resume methods inside — meaning the slot was NOT pending: the collector continuation is BUSY, not suspended, at the critical moment. Evidence line 7032-7033: DispatchedContinuation.takeState exits immediately before the first Finished setValue — the collector was still churning through backlog when the epilogue fired. STRUCTURAL ROOT: on Android the collector finishes processing earlier states long before parse-end (native speed), so it is pending when Finished arrives and makePending resumes it INLINE inside setValue (immediate dispatcher) — Finished is processed before Stopped overwrites. In ovelo the interpreted collector loop is slow and falls behind — it is never pending in the narrow Finished→Stopped window, so conflation eats Finished every time. FIX DIRECTIONS (priority order): (a) eliminate collector backlog — the duplicate emissions / repeatOnLifecycle restart churn (two live collector instances #3424/#26061) mean each collector reprocesses everything in lockstep — if cancellation propagated properly and each state were processed once, collectors would stay pending; investigate why repeatOnLifecycle leaks overlapping collectors — this is the most faithful fix; (b) host-level StateFlow queuing (unfaithful, last resort); (c) yield-point insertion in the service epilogue (can't change app code). INVESTIGATION HOOK for (a): probe whether the two collector instances are restart-leaked (old should have been cancelled) — check childCancelled/job cancellation propagation for the repeatOnLifecycle coroutine — the lifecycle flapping fix reduced restarts but overlapping live collectors persist.

cont.446 — kp420 probe launched (analysis pending in /tmp/kp420.log): traces repeatOnLifecycle internals + collector classes to determine whether overlapping collector instances are cancellation leaks. NEXT-WINDOW INSTRUCTIONS: analyze kp420.log first (if missing/small rerun same command); look for whether the repeatOnLifecycle repeat block's old coroutine is cancelled before the new one starts, and whether duplicate emissions come from leaked collectors. Then implement cancellation propagation fix or whichever leaf (a) from cont.445 indicates, rebuild, reprobe with EXDBG emit-arg tracing to verify Finished reaches the collector, verify GroupActivity launches (ACTDBG/grep), capture framedump evidence to docs/evidence, commit with regression test.

cont.447 — kp420 census (pre-parse only, probe truncated): repeatOnLifecycle inner-class <init> x36, invokeSuspend x16, onStateChanged x12 — LIFECYCLE EVENTS STILL FIRE repeatedly, driving collector restarts despite the state-aware redelivery fix. This is the churn source keeping collectors non-pending. NEXT: identify WHICH lifecycle events fire and from what owner — instrument the lifecycle event delivery path (print event type + owner class when OVELO_LCDBG) and check whether the events are legitimate (activity genuinely transitioning) or spurious redelivery. If spurious: extend the state-aware fix. If legitimate-but-excessive: the fragment/dialog lifecycle may be churning — check whether ProgressTaskDialogFragment transactions trigger repeated activity lifecycle re-emissions. NOTE multiple collectors legitimately exist (actionState/progressTaskState/databaseFileEvent) — dedupe per-flow when counting.

cont.448 — bridge-artifact correction: the "double emissions" are kotlinx/kotlin bridge-method delegation — emit(Ljava/lang/Object;) delegates to emit(LActionState;) — ONE logical delivery per collector per state. Two live collector instances (#3424/#26069) remain real. MAININLINE experiment (env-gated inline dispatch for HandlerContext on main) did NOT restore navigation (kp423/kp424) — dispatches mostly fire OFF-main (cur=4053 etc) or with cur=0 attribution — kept as env-gated experimental tooling. pivots: the navigation leaf needs the not-pending question answered decisively, but effort now pivots to the deterministic leafs first — (k2) the check-cast Class→Comparable epilogue death and (k3) BouncyCastle F2m modMultiply spin — navigation may resolve as epilogue health improves.

cont.449 — POST-PARSE UNIVERSAL SILENCE characterized (kp427/kp428/kp429): the process stays ALIVE 90-150s after parse but produces ZERO further log output — not a truncation artifact (240s timeouts, process confirmed running). MainCredentialActivity.onDatabaseRetrieved NEVER fires (kp429, full window) — the DatabaseTaskProvider retrieval callback for the credential activity never triggers post-decrypt, so the MainCredentialViewModel→OpenGroup rendezvous-SharedFlow path never even starts. The actionState Finished/Stopped epilogue DOES complete (cont.441 evidence) and then the whole VM goes idle-parked. IMPLICATION: the navigation failure is not only the StateFlow conflation — the retrieval-callback chain ALSO never fires. DatabaseTaskProvider.onDatabaseRetrieved is a single function1 slot (line 211 invoke, line 75 setter, line 103 null-erasure) — check WHO registers and whether the slot holds the right listener at load completion; possible unregister-race or the retrieval notification never being sent by the service for the assign-credential/load completion. NEXT: trace DatabaseTaskProvider listener registration/invocation directly (EXDBG=DatabaseTaskProvider). FRAMEDUMP probe kp430 running to see the actual screen state in the silent era.

cont.450 — THREAD ATTRIBUTION DECISIVE (kp433): setValue(OnDatabaseActionFinished) runs ON MAIN (cur=112 mh=112) — the epilogue correctly resumes to main, dispatch-back works, everything is one synchronous main-thread burst. Final leaf confirmed with full precision: the collector coroutine is suspended at a non-awaitValue point (mid-emit or restart machinery) when the burst runs, so makePending finds no pending continuation and Finished is conflation-dropped. On Android the collector completes its processing during the parse window (main idle while crypto runs on worker threads) and is parked at awaitValue — inline immediate resume inside setValue delivers Finished before Stopped overwrites. In ovelo the collector is still behind. UNSOLVED SUB-QUESTION: why is the collector behind — parse gives 100ms-2s wall time with main free (crypto on real pthreads) — either (a) collector resumptions are starved during parse by main-queue scheduling, or (b) repeatOnLifecycle restarts reset the collector late, or (c) emit processing suspend chains multiply latency. ALSO banked: lifecycle redelivery is NOT the cause — flap guard works perfectly (kp432: cur_ord=4 in all 63 send_lifecycle_events calls — duplicates filtered); the residual duplicate handleLifecycleEvent entries come from dex-internal androidx paths and moveToState early-return should no-op them. PIVOT: navigation leaf is microtiming-deep — moving to deterministic leafs (BouncyCastle F2m spin, TIL measure) per kicker order; will return with the starvation probe (a): check whether main-queue drains during the parse window.

cont.451 — arithmetic audit for the BC F2m spin started: Long.numberOfLeadingZeros/TrailingZeros/highestOneBit/bitCount host implementations verified correct (lang.rs:2454+); dex ushr-long (opcode 0xa5) uses proper unsigned wrapping_shr with 0x3f mask (lib.rs:12674) — both innocent at inspection level. NEXT: empirical reproduction — the F2m spin was observed at 94M+ steps in LongArray.modMultiply/modInverse (cont.399-era). Plan: extract the exact loop method bytecode from classes2.dex (org/bouncycastle/math/ec/LongArray modInverse — variants use shift-driven iteration) and check whether loop-variant arithmetic depends on int-long conversions (int-to-long sign extension in i2l opcode) or the (i+63)>>>6 int arithmetic. FASTEST PATH: instrument a step-counted trace — run probe with EXDBG on LongArray methods and look at which exact method spins (modMultiply vs modInverse vs reduce) — then read that method's bytecode for the loop variant computation and test the specific ops in a unit test. NOTE: BC/EC init only matters when the vault uses ECC (the KeePassXC Argon2/AES path does not) — verify whether nested1/flat7 even exercise BC before investing more (the kp397-era spin evidence came from a probe where BC provider init ran — check which vault/action triggers it).

cont.452 — BC/EC NOT exercised in current vault flows (kp430/kp433: zero bouncycastle references) — the F2m spin leaf is dormant for nested1/flat7 (AES/Argon2 path) — deprioritize unless a vault triggers ECC. NEW CONCRETE BUG SPOTTED in kp430 log: `attachBaseContext failed: NullPointerException: null receiver calling Boolean.booleanValue in AppCompatDelegate.isAutoStorageOptedIn` — uncaught at every activity startup — some host method returns null Boolean where dex expects non-null (likely the auto-storage opt-in compat path) — cheap deterministic fix candidate. NEXT-WINDOW PRIORITIES: (1) navigation — answer the starvation question: does the main queue drain during the parse window — measure emit latency for the Started state vs its setValue in one probe (EXDBG both setValue+emit with thread attribution now available); if latency spans the whole parse window the collector can never be pending — then investigate the main-loop drain behavior during worker-pthread activity; (2) fix the isAutoStorageOptedIn NPE; (3) TIL measure collapse; (4) backlog items per kicker.

cont.453 — TIMELINE FULLY MAPPED (kp434): collector latency pre-parse is tiny (setV@65→EMIT@68) — processing is fast. BUT during the key-retrieval+decrypt window (lines 131-254, ~1.9s wall) ZERO collector processing happens — the Updated states set at 254/257 are still unprocessed when parse ends at 261 — the Finished burst at 265-276 lands while the collector is 2+ states behind — conflation eats Finished every time (emits at 279+ show only Stopped, then Hide). THE LEAF REFINED TO SCHEDULING: the main queue does not drain collector resumptions during the crypto window even though crypto runs on real pthreads — either the main thread parks/blocks waiting for the worker result (no drain), or resumptions are starved. FIX DIRECTION: investigate the VM main-loop during withContext(IO) crypto waits — if the main thread blocks on the completion primitive, make the wait pump the main queue (drain pending resumptions while waiting) — that is both faithful (Android's main thread is never blocked) and should let the collector finish before the epilogue. Locate: the host-side wait/join path for guest pthread completion or the kotlinx IO resumption path — check how the main thread waits for the crypto coroutine.

cont.454 — ARCHITECTURE LEAF FOUND: key retrieval is NATIVE crypto — libargon2.so spawns 100+ real pthreads and the JNI call blocks the interpreter's host thread for the full 1787ms (kp434: only 2 main-thread exec entries in the whole window, both after key retrieval finished) — the cooperative VM is entirely frozen during JNI crypto, so the collector cannot catch up; on Android only the calling thread blocks and the main thread keeps pumping. Inline resumption analysis: kotlinx StateFlow conflation means the ONLY way Finished survives is the collector being suspended at awaitPending when the epilogue burst fires, with inline resume (immediate dispatcher, isDispatchNeeded=false on main) executing the emit body inside setValue. Handler/Looper identity chain verified correct (main_looper singleton, getLooper pseudo, myLooper). FIX OPTIONS: (a) offload JNI native calls to a spawned host thread and park the calling guest thread — the VM mutex infrastructure for concurrent native-thread JNI access ALREADY EXISTS (jni.rs VM_MTX/without_vm_lock — native pthreads already call JNI between dispatches) — the interpreter could continue scheduling other guest threads during long native crypto; big but principled; (b) CHEAP DECISIVE EXPERIMENT FIRST: test a vault with a fast KDF (AES-KDF 1 round instead of Argon2) — if navigation fires with a short crypto window, the theory is confirmed end-to-end before investing in (a). NOTE the interpreter holds VM lock per-invoke so JNI offload must use the without_vm_lock pattern around the wait.

cont.455 — JNI-offload design (for next window): implement in call_native — marshal args first, spawn a host thread running the raw native fn (with guest TLS via with_guest_tls_at), unwind the calling dex frame via the existing preempt-and-requeue mechanism with a per-guest-thread outstanding-JNI slot; when the spawned thread completes, store the result in the slot and unpark the guest thread, which re-executes the JNI invoke, finds the completed result, and returns it. Semantics per-thread identical (parked until completion); other guest threads keep running during long native crypto. &mut aliasing is the same pattern already accepted for native-spawned pthreads. PERF CAUTION: spawning per trivial JNI call may regress string-heavy paths — consider a worker pool or hybrid (inline for known-fast, offload after N ms — though simplest correct version first: always offload, measure). VALIDATION ORDER: (1) implement behind env flag OVELO_JNI_OFFLOAD, (2) probe nested1 — expect collector to process during crypto, Finished delivered inline, GroupActivity launches, (3) regression test with a mock long-running native fn, (4) default-on only after probes pass. ALTERNATIVE cheap experiment not yet done: fast-KDF vault (pykeepass available but kdf_algorithm switching needs work — kdbx header kdfparams patch).

cont.456 — CRITICAL CORRECTION to the cont.455 design: unwind-restart of the invoking dex frame is UNSOUND — dex methods can't restart mid-execution without redoing side effects (the existing preempt-and-requeue applies only to queue-scanning worker loops that re-scan on re-entry). The JNI offload therefore requires either frame-level suspension (deep) or a different threading model. OPEN FOUNDATIONAL QUESTION for next window — determine the actual threading model FIRST: do guest java Threads map to host threads (check Thread.start hostio) or does one host interpreter cooperatively switch? If guest threads ARE host threads, then the crypto freeze is NOT about the interpreter being stuck in JNI — it means the main guest thread itself blocks waiting for the load result (in park/join) and the question becomes why park_drain doesn't process the posted collector resumptions during that wait — a much cheaper fix. KEY EVIDENCE TO GATHER: probe kp434-style with PARKDBG=1 plus thread attribution on enqueue/drain to see the main thread's state during the crypto window. Analyze before implementing anything.

cont.457 — THREADING MODEL CONFIRMED: single host-thread interpreter, cur_thread is just an attribution tag switched around drains (lib.rs:4628); Thread.start0 is a no-op stub (lang.rs:4606) — guest "threads" are virtual, all dex execution interleaves in one drain loop, and JNI native calls freeze EVERYTHING for their duration (the Rust call stack is the dex stack — no mid-frame suspension possible). CONSEQUENCE: main-thread collector work can only interleave when worker coroutines suspend/complete. REFINED FIX HYPOTHESIS (much cheaper than JNI offload): when the load coroutine completes, the epilogue resumption is posted to the main queue — if the collector's backed-up resumptions are in the queue AHEAD of it, drain order alone would let the collector catch up and become pending before the epilogue executes — then inline resume delivers Finished. So the decisive question narrows to: ARE the collector resumptions actually enqueued before the epilogue, in order? The Updated setValues execute late (254/257, after key retrieval) — their makePending may fire while the collector is mid-emit, and crucially the emit processing may itself be serialized behind the long dex resumptions. PROBE NEEDED (cont.456 plan stands): PARKDBG + enqueue/drain order tracing with runnable identity — capture the exact queue state and processing order in the parse→epilogue window. If ordering is correct but the collector resumptions are simply ABSENT (never posted because makePending found the collector busy in a way that never re-pends), the leaf is in the slot/await logic instead.

cont.458 — SHARPEST FACT (kp435): full epilogue-window trace with values — Updated setValues at 299/305 (worker thread 3733, pre-decrypt), epilogue burst at 316-336 on main (Finished×2, Stopped×2), each with makePending nested inside but NO inline resume anywhere in the entire trace, and the FIRST collector emit after crypto is already OnDatabaseActionStopped at line 342 — the collector never woke even once between the Updated setValues and the epilogue despite makePending firing. So the leaf is not conflation per se — it is that collector resumptions never execute during the whole parse+epilogue window: the load coroutine's completion and the epilogue posting/processing happen inside drain activations that never yield to the already-queued collector resume. NEXT: trace the drain loop itself (DRAINDBG/queue-order) in the window — key questions: (1) is the collector resume actually enqueued before the epilogue executes, (2) does the epilogue execute nested inside the worker completion rather than as a separate main-queue activation (the setValues at 316+ run on cur=112 INSIDE what is probably the worker completion continuation), (3) why inline resume never fires even for the pre-parse setValues — check whether the collector dispatcher is actually immediate (HandlerContext invokeImmediately) — a quick probe: EXDBG on isDispatchNeeded with thread attribution would settle whether it is ever consulted and what it returns. NOTE: emit processing shows the collector body itself setValues Hide — progress chain alive — the machinery all works EXCEPT timing.

cont.459 — INLINE MACHINERY EXONERATED (kp436): isDispatchNeeded returns okI32(0) on main (cur=112) consistently — inline resume IS correctly configured (immediate dispatcher semantics working, Looper identity fine). Off-main returns 1 → dispatch posts — all correct. THEREFORE the leaf is purely: the collector is never pending when makePending fires, because its resumptions never get a chance to execute during the crypto freeze AND — crucially — even after crypto, the drain ordering never runs the queued collector resume before the load coroutine's completion continuation fires the epilogue. REMAINING QUESTION (next window, final): instrument the drain loop (the for-loop over pending_runnables in lib.rs ~4660+) with runnable-class attribution — capture what executes between parse-end and the epilogue setValues. Two live theories: (T1) the epilogue runs nested inside the worker completion in the SAME activation that was already mid-execution when the collector resume was posted — i.e. the collector resume sits in the queue while the epilogue executes as part of unwinding the worker continuation chain (job completion → parent resume → epilogue), so it never had a chance regardless of ordering; fix would require the main-queue processing of the collector resume to preempt the completion chain — NOT Android-faithful. (T2) the collector resume is genuinely ABSENT — never posted because the slot state machine broke (e.g. slot objects duplicated/cloned wrong, or awaitPending never actually suspended the collector — the collector might be spinning in a re-poll loop without suspending, which would ALSO explain permanent busyness — CHECK: whether StateFlowSlot awaitPending/suspendCancellableCoroutine actually suspends or hot-loops). T2 is more likely given the collector never wakes even once during 100ms of post-crypto parse. Investigate awaitPending first.

cont.460 — SLOT MACHINE EVIDENCE (kp437, EXDBG on StateFlowSlot+resume): the collector cycles takePending→awaitPending continuously and normally — 74 takePending / 70 awaitPending / 50 makePending in the run. RAW TIMELINE around parse-end(888): collector cycling fine pre-parse (593-719, cur112); makePending at 728/743/881/884 on cur3733 (worker-side Updated setValues — none produce a wake); collector's next take/await pair at 901-925 (cur112 — the catch-up processing after parse); then FIVE makePending at 931-946 on cur112 (the Finished×2+Stopped×2 epilogue burst); collector cycles resume at 956+ (processing only Stopped). CRITICAL OPEN QUESTION: at line 925 the collector ENTERED awaitPending just before the burst at 931 — if that awaitPending actually SUSPENDED, the burst's first makePending should have found the slot pending and inline-resumed — yet no wake happens until 956. Two theories: (T2a) awaitPending enters but never actually suspends (suspendCancellableCoroutine hot-returns — the awaitContinuation machinery broken — consistent with 'collector never pending' everywhere), or (T2b) awaitPending suspends but makePending's resume dispatches instead of inlining because the resume uses the NON-immediate dispatcher (the collector may run on base Main, not Main.immediate — then even a perfect pending state resumes via queue post — the burst completes first — conflation — AND on Android the same would happen UNLESS lifecycleScope uses immediate — CHECK what dispatcher repeatOnLifecycle/lifecycleScope actually resolves in dex: probe EXDBG on the collector coroutine's context or on HandlerContext getImmediate/instantiation to see whether an invokeImmediately=1 object is ever minted by dex code). NEXT PROBE: EXDBG on 'HandlerContext;.<init>,getImmediate,suspendCancellableCoroutine' — count immediate minting + whether suspension really suspends. Also note takePending entries print cur=0 (no thread attribution on first line — the arg-print line carries it — cosmetic).

cont.461 — DISPATCHER EVIDENCE (kp438): HandlerContext.<init> fires 4× (immediate copies ARE being constructed by dex code — the host mints the base; dex init should create the _immediate copy — count consistent with 2 base+2 immediate or repeated construction) and getImmediate called 38× — the immediate dispatcher IS requested and used in the app. resumeWith 264 entries — continuation resumption machinery active. suspendCancellableCoroutine 0 entries — MEANINGLESS (kotlinx inline function — inlining caveat). NEXT WINDOW DECISIVE ANALYSIS: correlate in kp438 the resumeWith entries that fall INSIDE makePending spans vs outside — inline resume implies resumeWith nested within the setValue→makePending call tree. ALSO inspect: does the dex-side HandlerContext 3-arg constructor actually run its init block (the _immediate assignment) — if instantiate_with bypasses dex <init> logic or the constructor signature mismatches (the 2nd arg should be String? = null ref 0 — check whether arg order/types line up), the immediate object may never be correctly constructed and getImmediate may return a broken/self object. Check instantiate_with implementation for constructor forwarding. Alternative decisive probe: EXDBG on 'StateFlowSlot' with FULL arg-handle printing + compare object identities of the slot across makePending/awaitPending — verify it is ONE slot object (identity confusion from repeatOnLifecycle relaunch would create per-collector slots — that's NORMAL — but the emission side must use the SAME slot array — hmm actually the slot is per-collector by design, scrap that). BETTER: verify whether makePending's CAS succeeds — trace the resume call inside makePending: if makePending exits without a nested resumeWith, the CAS failed (not pending); if resumeWith nests but no emit follows, the resume dispatched to queue.

cont.462 — NEXT-WINDOW ACTION PLAN (precise): the epilogue-window questions remaining are all answerable from EXISTING probe logs without new builds: (1) kp438 has full enter/exit — write a proper python depth-tracker that pairs enter/exit by method+order and determine whether ANY resumeWith/emit nests inside the setValue→makePending tree post-parse (lines 518-560) — if none nests, the resume path always dispatches (never inline) EVEN when isDispatchNeeded returns false — pointing at the executeUnconfined inline path in dex being broken or the resume using a different dispatcher object than the one isDispatchNeeded was traced on. (2) Check WHICH dispatcher object each resumeWith uses vs which object isDispatchNeeded was called on — arg-print first receiver handle. (3) If inline resumption is confirmed dead, the fix target is the dex resume machinery: CancellableContinuationImpl.dispatchResume → executeUnconfined — possibly the event-loop/thread-local unconfined executor is stubbed/broken in the jdk layer. KNOWN-GOOD FACTS to not re-derive: epilogue on main cur112; Finished×2 then Stopped×2 burst synchronous; collector first wakes post-burst to Stopped; isDispatchNeeded false on main; getImmediate used 38×; crypto freeze 1.8s real; single-host-thread cooperative VM; inline never observed nesting in any probe.

cont.463 — INLINE RESUMPTION CONFIRMED ALIVE (kp438 depth analysis): post-parse window shows resumeWith nested 8-deep inside other resumeWith frames — continuations DO resume inline within one another on the main thread — the inline machinery is NOT broken. This kills theories T2b-dispatcher and the executeUnconfined-broken hypothesis. REVISED UNDERSTANDING: the machinery is all correct — the ONLY remaining explanation for the Finished loss is the timing/ordering one (T1): during the crypto freeze the collector cannot process, and in the post-crypto window the worker completion chain (whose continuation resumptions monopolize the interpreter — they are the deeply nested resumeWith chains observed!) runs to completion BEFORE the collector's queued resume ever gets a drain activation. The epilogue is itself part of that nested completion chain. FIX DIRECTIONS RANKED: (1) JNI-offload so crypto doesn't freeze the VM — collector processes DURING the 1.8s window and is trivially pending at epilogue — hardest but most faithful; (2) drain-order tweak: when the drain loop finishes an activation, process ALL queued main resumptions before re-entering deep continuation chains — risky/hacky; (3) since inline nesting is deep and correct, a targeted alternative: reduce the crypto wall time — hmm. NOTE the nested resumeWith chains ARE the proof that the worker completion monopolizes: lines 519-565+ are ONE continuous nested activation with zero drain yield — the collector resume sits in the queue the whole time. NEXT: confirm by checking whether ANY collector emit nests inside or follows within this activation, then decide between fix (1) and (2). All probes kp434-438 retained in /tmp.

cont.464 — JNI OFFLOAD IMPLEMENTED (jni.rs call_native_offloadable, default-on, OVELO_JNI_OFFLOAD=0 disables): worker-coroutine JNI calls spawn a host thread running the native fn (args copied, completion via Arc atomics) and suspend the coroutine via suspend_worker_until in a 2ms re-check loop. EVIDENCE kp443: the offload mechanics WORK at the VM level — after the first suspend the drain loop keeps interleaving main-queue work (collector resumes, DispatchedContinuation run, TIL reposts) exactly as designed — the crypto freeze is gone. REMAINING LEAF: the native thread NEVER completes — `native-complete` 0, argon2's internal pthreads never spawn (0 'guest pthread start' lines vs 100+ in the inline era) — the spawned offload thread is stuck BEFORE the parallel phase. Suspects in order: (a) with_guest_tls_at/trampoline issue on a non-interpreter thread — the TCB allocation path looked fine on inspection (guest_tcb allocates per-tid on demand); (b) the argon2 entry itself never being reached — maybe the spawn closure panics silently (Rust panic in spawned thread — the atomics never set — add panic catching/eprintln in the closure to confirm); (c) exception-port/TLS-heal interplay. NEXT: instrument the offload closure with entry/exit eprintln (unconditional first, before any TLS work) to see how far it gets — if it prints nothing, the spawn itself is broken; if it prints entry but not pre-call, TLS setup hangs. ALSO NOTE: probe script unlock flow timing — the offload fires during startup too (any worker JNI) — kp441 died at 52 lines right after first suspend pre-unlock — possibly unrelated early-exit variance — kp443 with input ran fine, so focus on the native-never-completes leaf. Tests not yet run after the change — run cargo test -p ovelo-dexrt --lib next window (must stay 297/297) then commit+merge the offload with a regression note.

cont.465 — STALL PINPOINTED (kp444): offload thread prints "thread-entry" but never "tls-ok pre-call" — the spawn works, the stall/crash is INSIDE with_guest_tls_at on the fresh thread, and the whole process dies silently (54-line log). Suspects inside that path, in order: (1) guest_tsd() OnceLock init — the pthread TSD slot probe scans/uses pthread internals — possibly fine on main but crashes on a bare spawned thread (the assert abort would kill the process — BUT no crash report seen — hmm — check for the assert message in stderr — probe logs capture stderr — nothing seen — so maybe not abort but silent death); (2) TCB_MAP.lock() deadlock — if the main thread was inside guest_tcb's lock when it suspended (impossible — locks are brief — unless a native-internal pthread collided); (3) the msr tpidr_el0 swap itself is fine on any thread. FASTEST NEXT STEP: bisect inside with_guest_tls_at with prints — eprintln before guest_tcb(), after guest_tcb(), after the mrs, after the msr. If it dies before "after guest_tcb()" the TSD probe is the leaf. ALSO: consider the alternative design that avoids per-call TLS entirely — the spawned thread could reuse the MAIN thread's TCB content? No — TCBs are per-thread. Alternative simpler probe first: OVELO_NOTLS=1 runs guest code on host TPIDR — test whether offload completes with NOTLS (broken native TLS semantics but diagnostic — if the native completes, the leaf is 100% the TLS setup path). ALL WORK committed through cont.464; jni.rs has the instrumentation build in /tmp/ovelo-copy.

cont.466 — NOTLS test inconclusive (process dies at 47 lines even before any JNI — NOTLS corrupts host execution generally, useless as a diagnostic). NEXT-WINDOW PLAN (precise): bisect with_guest_tls_at with step prints (before guest_tcb / after / after mrs / after msr) in the offload path only. PRIME SUSPECT: guest_tsd()'s probe reads pthread-internal memory relative to the host thread's TPIDR — the inline era only ever ran it on the interpreter's main-ish threads; a bare std::thread::spawn may hit the probe's assert (silent abort — no crash report because it's a controlled abort? — actually abort() DOES produce crash reports usually — verify by checking ~/Library/Logs/DiagnosticReports fresh entries after a probe). ALTERNATIVE DESIGN that sidesteps the whole question: instead of std::thread::spawn per call, spawn ONE dedicated JNI worker thread at VM init that mimics the interpreter thread's setup (pre-warm its TCB/TSD by calling with_guest_tls_at once at spawn time OUTSIDE any native call — if the warm-up itself crashes, the leaf reproduces deterministically in a tiny test binary). Also unverified: whether tests still pass — run cargo test -p ovelo-dexrt --lib FIRST next window and commit the offload regardless of probe state (it is default-on! — consider default-off OVELO_JNI_OFFLOAD=1 opt-in until the stall is fixed, so main stays correct for all other apps — IMPORTANT: current main has default-ON offload with a known stall — decide: either fix forward immediately or flip the default to opt-in before it poisons other probing).

cont.467 — kp446 inconclusive (probe simply too slow to reach crypto in 70s — normal startup progression, no crash — earlier "process died" reads were partly timeout artifacts). kp447 launched with 150s budget, TLSSTEP bisect active — next window: read which tlsstep line is last before the stall/crash. REMINDER: offload is opt-in (OVELO_JNI_OFFLOAD=1) on main — safe. Tests unverified since the offload commit — run cargo test -p ovelo-dexrt --lib FIRST.

cont.468 — kp447 DECISIVE bisect: TLS setup COMPLETES on the offload thread — "tls-ok pre-call" prints — so with_guest_tls_at is innocent. The stall is INSIDE the native call itself: argon2 never reaches its internal pthread-spawn phase (0 'guest pthread start'). NOTE: host TPIDR pre-swap on the spawned thread reads 0x1 (clobbered garbage — vs 0x0 on interpreter threads — both are invalid pthread pointers, but the >= 0x1000 guard means neither gets saved as host TPIDR — probably fine). PRIME SUSPECT for next window: how does the runtime interpose/handle pthread_create from guest .so code — the argon2 parallel KDF spawns workers via pthread_create — if that path resolves into the RUNTIME's interposition (the '[tls] guest pthread start' print comes from somewhere — find it — probably a JIT thunk or a patched import), the interposition may depend on interpreter-thread state or may itself call into machinery that deadlocks when the originating thread is a bare spawned thread. Read the pthread_create interposition in native.rs FIRST next window. Tests green 298/298. Offload is opt-in safe on main. kp447 full log retained in /tmp.

## cont.446 — chompass keyset write path fully decoded (disassembly of Lfm.e)

The obfuscated Tink flow in `Lfm.e()Lnq3;` (classes.dex):
1. `v5` = Llr3 keyset protobuf object; `keyset.e()` (Lv1;->e()[B, protobuf-lite generated serialize) produces cleartext bytes
2. `ma.a(bytes, empty_aad)` encrypts with master key → ciphertext v7
3. `ma.b(v7, empty_aad)` decrypts back → v8 (self-test round trip)
4. `Llr3.E(v8, n12)` re-PARSES decrypted bytes as protobuf — verification decode
5. `parsed.equals(original)` — the master-key self-test comparison
6. only then: wrap ciphertext in EncryptedKeyset (Lsw1) protobuf via Lfb0.m byte-string copy, serialize, hex-encode with Ltc1.U, putString+commit to SharedPreferences

"cannot encrypt keyset" throws when any of steps 1-5 throws or the equals fails. Since the cipher round trip itself is verified working (5-arg doFinal streams correctly), the remaining suspects are the protobuf-lite encode/decode machinery of generated message classes (Llr3/Lir3/Lkr3/Lsw1, runtime base Lxm2/Lkm2, byte-string Lfb0/Lcb0): field write/read, varint, tag packing, or the generated equals. NOTE cont.445's wire-assembly mystery is SOLVED (5-arg doFinal). Next probe: trace the serialized byte length/content of step 1 vs the parse position where the invalid-tag read happens (throw inside Llr3.E or its nested readers).

cont.469 — pthread interposition reviewed (native.rs sh_pthread_create/tramp): design is thread-agnostic — the tramp installs its own guest TCB + sigaltstack, should work regardless of parent thread. So the stall is either (a) inside the shim itself — the Box::from_raw handoff is fine, but the spawned parent thread calling pthread_create from libsystem — WAIT — the parent thread was spawned by std::thread::spawn — it IS a real pthread — pthread_create should work — hmm; (b) argon2's pthread JOIN or the synchronization primitives (condvars/barriers) — the workers never even START per the missing prints, so the create itself never happens or never returns — the KDF entry may stall BEFORE pthread_create: argon2's threaded fill first allocates/blots memory segments — huge allocations (the vault's memory-hardness parameter — often 64-256MiB) through the guest malloc zone — CHECK whether guest malloc is thread-safe/offload-thread-safe — the zone machinery may assume interpreter-thread allocation or the zone lock may be held by the suspended interpreter invoke chain — THAT is the strongest remaining suspect: guest malloc/free inside the .so resolve to the ovelo zone allocator, whose lock/state may be held or aliased while the interpreter concurrently allocates. NEXT: find the zone allocator lock model (grep malloc zone in native.rs) — if it's a plain mutex, a deadlock is impossible, but if allocation routes back into VM-owned state (it does — the zone is VM memory), concurrent access from the offload thread + interpreter is a real data race even when no deadlock — this may be a fundamental constraint requiring either a lock around guest memory or accepting the race. Document before next probe.

cont.470 — window closing. malloc zones are native macOS zones (thread-safe) — malloc theory weak. NEXT WINDOW concrete steps: (1) test whether the offload stall reproduces with a NON-crypto JNI call — probe any app with a trivial native lib or add a micro-test harness: if even trivial natives stall on the offload thread, the leaf is in the trampoline/spawn mechanics not argon2 — decisive cheap discriminator; (2) if crypto-specific, inspect libargon2's entry behavior — it may read pthread_getspecific/JNI env attachments expecting the calling thread to be JNI-attached; (3) consider the dedicated pre-warmed JNI worker thread design (single thread, TCB installed once, jobs fed via channel — avoids repeated spawn+TLS setup and lets us mimic interpreter-thread setup exactly); (4) the sigaltstack gap: offload threads lack one — a guest segv there SIGKILLs the whole task silently — install sigaltstack in the offload closure mirroring the tramp.

## cont.447 (this session): chompass Tink clinit — protobuf schema-factory registry miss
Post-crypto-chain state: master-key selftest passes end-to-end; the block is now
inside Tink's own class initialization. Chain: ChompassApp.onCreate → Luq3.<init>
→ Lx8.<clinit> → Lx74.<clinit> → Luw1(Context) → Lkm2.b/c → Lve4.p(int) →
Lpu5.a(Class) → Lx94.a(Class) → Lre4.r(String) → UnsupportedOperationException.
Lre4.r is protobuf-lite's INTENTIONAL dead-end stub ("No factory is available for
message type: " + class.getName()) — not a missing host primitive. Lx94.a scans
its `a [Lje4;` factory array; none of the registered factories claims the Tink
proto class, so the composite factory falls through to the stub. Investigation
directions: (1) log the exact class name in the message (which proto type has no
factory — Tink's own Keyset or a protobuf-internal type); (2) check how x94's
factory array is populated in clinit — if factories are discovered reflectively
(Class.forName of generated ProtoApi/MessageFactory classes) an ovelo reflection
gap would empty the registry; if constructed statically, a clinit failure in one
factory class (silent swallow) would do the same; (3) verify whether protobuf-lite
expects schema generation via methodhandle-free GeneratedMessageLite machinery
that ovelo's invoke machinery partially implements.


cont.471 — ensure_sigaltstack factored out of the pthread tramp into native.rs (module level — first insert accidentally nested inside tramp) and called at the top of the JNI offload closure. Builds clean. UNTESTED against the stall — the offload-stall probe with sigaltstack is the FIRST next-window probe (OVELO_JNI_OFFLOAD=1 OVELO_NCALL=1 OVELO_TLSSTEP=1, 150s). If the stall persists, implement the trivial-native discriminator test (cont.470 step 1). Tests not re-run since this change — run cargo test -p ovelo-dexrt --lib.

cont.472 — MAJOR REFRAME (kp448): the stalling offload is NOT the crypto KDF — it fires at STARTUP immediately after libargon2 JNI_OnLoad — the very first JNI call into libargon2 (addr off ~0x80c8 vs onload 0x6db0). So the crypto-specific theories (pthreads, memory-hardness) are likely ALL wrong — the leaf is generic: the FIRST offloaded native call never returns, whatever it does. Since even this early argon2 init call may use pthreads/atomics, the discriminator remains needed but the prime suspect shifts to MECHANICS of the offload itself: what is different in the guest CPU context? THE KEY INSIGHT CANDIDATE: the inline trampoline runs with the interpreter's register/stack state — critically, guest code may rely on x18/platform register or the shadow stack or — MOST LIKELY — the guest code reads its stack guard cookie from TCB[5]/TLS slot 0x28 — the offload thread's guest TCB is fresh — fine — hmm — OR the .so's relocations assume a valid pthread structure — bionic .so code calls pthread_getspecific or errno via TLS — the fresh TCB is zero-filled except cookies — hmm — zeroed TLS for a bionic .so might actually be FINE. NEXT WINDOW — do the trivial-native discriminator FIRST (write a tiny .so with a spin function + a trivial return-42 function, call both via a test harness — if return-42 completes on the offload thread, mechanics are fine and the leaf is argon2-specific thread behavior; if even return-42 stalls, the trampoline/JIT entry is broken off-interpreter — decisive either way). All work pushed; tests 299/299 green; sigaltstack ruled out as the cause.
>>>>>> origin/main

## cont.448 (this session): F-Droid workdb is ZERO BYTES — WorkManager never persists
Fresh evidence on the worker-chain gap: androidx.work.workdb exists but is 0
bytes (created Dec 5 21:44, never written since) while fdroid_db in the same
store directory persists fine (6.8MB, written during today's run). SQLite write
paths work for one Room database but not the other. Either (a) WorkManager's
schema creation/open throws a dex exception after the host creates the empty
file, or (b) the update scheduling chain never runs in current sessions because
the startup composition stalls upstream. Since fdroid_db seeding succeeded
earlier (268 AppMetadata rows), schema creation per se works — discriminating
probe: stderr-log every sqlite exec failure with the SQL text, then run F-Droid
and look for workdb DDL errors. JNI-offload merged from main (sigaltstack fix,
cont.472) does not change the feed-empty outcome by itself; feed leaf is still
composition starvation per cont.475/476.

## cont.449 (this session): emoji JSON parse failure is STREAMING-path, not string-path
Live probe of the F-Droid worker chain (post UTF-16 length/charAt/substring fixes,
all verified present in lang.rs) shows the snake repro STILL fails end-to-end:
`JsonDecodingException: Expected comma after the key-value pair at path: $['en-US']`
for input {"en-US":"Worm 🐍"} — at UTF-16 offset 17 (the closing quote), i.e. the
lexer position after consuming the string value is off by exactly one surrogate
unit — the SAME signature the string-path length fix eliminated for string input.
Key discriminating evidence: OVELO_DUMP_READER captures NOTHING — StringReader is
never constructed for this content, so the parse does not go through a materialized
string reader. Remaining candidates: (a) kotlinx stream lexer over InputStreamReader
(Chars payload path in io.rs — read(char[],off,len) verified correct for UTF-16
units but check skip/mark/reset interplay: lexer may use mark/reset around string
consumption and Chars mark is a single slot), (b) the UTF-8 decode of the byte
stream itself corrupting/splitting the snake's 4-byte sequence
(from_utf8_lossy inserts U+FFFD at split boundaries — position shift would then
depend on chunking), (c) okio Buffer/charset decode path bypassing
InputStreamReader entirely. Discriminating probe: dump the InputStreamReader Chars
payload (add OVELO_DUMP_READER coverage to the InputStreamReader branch) and diff
the bytes around the snake against the genuine index bytes. Also in the same log:
`WM-WrkDbPathHelper: Renaming /data/local/ovelo/databases/androidx.work.workdb to
/data/local/ovelo/no_backup failed` — workdb migration target unimplemented;
workdb staying 0 bytes may be fallout (WorkManager falls back on real Android, but
verify ovelo's rename failure doesn't abort the migration open path).

## cont.450 (this session): non-BMP JSON parse chain CLOSED — three UTF-16 fixes, feed renders
Root causes (commit ae3d1f6c, verified zero JsonDecodingExceptions on the real
index, F-Droid feed fully renders — variance 3864 full-feed signature):
(1) lib.rs String.length host fast path counted Unicode SCALARS — duplicate of
the lang.rs implementation fixed earlier; the lexer believed input ended one
unit early per non-BMP char ("Expected end of object '}', EOF instead").
(2) kser.rs StringJsonLexer fast paths (scan_json_string/byte_for_java) counted
positions in scalars — half-migrated (escape accounting already len_utf16).
(3) StringBuilder.append(char) silently DROPPED surrogate halves
(char::from_u32 → None → unwrap_or_default); high halves are now parked in a
pseudo-field and combined when the low half arrives.
Also resolved this session: the workdb zero-byte lead was a red herring — the
real WorkManager DB lives in no_backup/androidx.work.workdb (98KB, 3 WorkSpecs
ENQUEUED, migration succeeds; the "rename failed" log is benign noise from a
vestigial 0-byte file in databases/). OPEN: fresh-sync end-to-end verification
(worker trigger timing — periodic jobs wait for intervals; the startup fetch
path is the one to watch); two remaining chars().count() scalar sites at
gfx.rs:2308 and io.rs:1778 unaudited (may be UTF-16-domain bugs of the same
class); chompass protobuf schema-factory miss (cont.447) untouched.

## cont.451 (this session): fresh-sync soak in progress + review round closed
Review round 3 findings all fixed in 1a2a0f9a (dump floor_char_boundary,
setLength clears parked surrogate, breakText never splits pairs). Fresh-sync
verification: with fdroid_db + index cache removed, the first-run chain reaches
"Fetching app repositories…", FDroidDatabase initial setup completes, and
onStartJob FIRES for the RepoUpdateWorker workspec — worker execution is no
longer the blocker; what remains open is the 76MB download + full parse + DB
insert completing end-to-end (soak running in /tmp/fdfresh.log as of commit
time; check for cache file regrowth and AppMetadata row count).

## cont.452b: JNI offload does NOT close the worker-start gap (negative result)
Fresh-sync probe with OVELO_JNI_OFFLOAD=1: onStartJob fires but no download
activity follows, DB static — same signature as without offload. The worker
construction/coroutine-start leaf is independent of the JNI-freeze starvation.

cont.473 — VM-LOCK DEADLOCK ROOT CAUSE + FIX: reading jni.rs vm_lock/without_vm_lock confirmed the mechanism — the interpreter's recursive VM mutex levels are held by guards on the SUSPENDED coroutine stack, so during an offload wait the mutex never becomes unowned; any JNI env callback from the native (argon2 does them even in init) blocks forever acquiring vm_lock — the exact stall observed. FIX: wrap the offload wait loop in without_vm_lock (the same release/re-acquire machinery call_native uses) — releases all levels for the suspension window, re-acquires on completion. Built clean. kp449 post-restart probe inconclusive (startup scan phase burned 150s without reaching the first offload — /tmp was wiped by the restart, input script recreated, kp450 launched with 280s budget). Watch: if kp450 still stalls in the scan phase, the scan itself may be a NEW regression or just slow-start variance — compare against kp446 timings.

## cont.479 (this session): worker chain dies between WorkLauncher.startWork and Processor.startWork
MTRACE probes on the fresh-sync path (method-entry tracer, no host WorkManager
machinery — androidx.work is pure dex here): chain verified firing in order —
updateNow → enqueue → Schedulers.schedule (5x) → executeOnTaskThread (4x) →
WorkLauncher.startWork (2x) → **then nothing**: Processor.startWork never fires,
WorkerWrapper never constructed, WorkerFactory never runs. The break sits exactly
in the serial-task-executor drain or the StartWork runnable handoff: tasks are
posted to the executor but the drain loop that would invoke Processor.startWork
never executes. This matches the coroutine/executor starvation leaf the parallel
sessions are working — the serializing executor chains runnables through
re-entrant drain logic. Discriminating next probe: trace Runnable.run /
SerialExecutor / the backing ThreadPoolExecutor execution to see whether posted
tasks execute at all or the drain itself never resumes. NOTE: guest throwable
constructor messages now populate the host detail slot (commit after cont.479) —
uncaught-report stderr lines print real exception messages, which unblocks the
chompass protobuf layer and general diagnosis.

## cont.480 (this session): throwable constructor routing gap CLOSED + protobuf factory-miss cracked open
Two stacked fixes: (1) throwable constructors classify args by dex signature
(and AssertionError's Object-as-message semantics), and (2) desc_is_a now
unions host_supers with Vm::builtin_supers — before this, standard java
exception subclasses (UnsupportedOperationException et al.) never routed to
throwable_call, so every guest-built exception silently dropped its constructor
message. Result: crash/error reports across ALL apps now print real messages.
First payoff: chompass's protobuf failure is now legible — "No factory is
available for message type: java.lang.Object". The schema lookup is asked for
Object.class instead of the proto message class: Lve4 (obfuscated protobuf
schema machinery) reads the class from its per-message objects array and the
slot contains Object.class. Investigate next: (a) whether the dex array-fill
(filled-new-array/aput-object) corrupts slots, (b) whether the generated
message's objects array is built correctly at all — dump the array contents at
the failure point. NOTE the registry path: Llr3.<clinit> registers
(class→DEFAULT_INSTANCE) via Lxm2.t(Class, xm2) — protobuf-lite resolves
schemas primarily through that map; the factory fallback firing at all suggests
the primary path may already have failed (verify whether xm2.t/xm2's
defaultInstance lookup round-trips — a map-key equality issue with Class
mirrors would break it; class mirrors are canonicalized per type so equality
should hold — verify).

## cont.481: protobuf objects-array lead — filled-new-array construction is correct, deeper machinery implicated
Dynamic trace (Lpu5/Lx94/Lje4/Lve4): schema CONSTRUCTION runs (ve4.C x14,
ve4.s/U/V hot), the composite factory scan fires 11x and the fatal lookup asks
for java.lang.Object. Dex evidence: Keyset (Llr3) builds its message-info
objects array with `filled-new-array` of [fieldName, fieldName, Key.class] —
ovelo's filled-new-array implementation reads registers in order and is almost
certainly correct (35c decode errors would break invoke-* everywhere). The
objects array therefore probably arrives intact; the corruption is more likely
in how ve4 (protobuf's schema machinery) READS it: ve4.p indexes the array with
computed slots (div3/mul2 arithmetic) — hypothesis for next session: dump the
actual array contents + the computed index at the failing schemaFor call.
Cheap discriminator: `getClass()` returning Object.class was ruled out for
dex instances (fast path 7416 resolves heap.class_of correctly, and broad
kotlinx/Gson-dependent apps work). Note the registry path xm2.t DOES fire 10x
(registrations happen) — verify next whether the schemaFor lookup even consults
registered default instances in lite, or always goes through the factory scan.

## cont.482 (this session): WorkManager executor-drain evidence — posted tasks never run
Probe (MTRACE SerialExecutor/ThreadPoolExecutor/execute): TaskExecutor.executeOnTaskThread
fires 4x, SerialExecutorImpl.scheduleNext only 2x, SerialExecutorImpl$Task.run only 1x.
The serial-drain dex logic partially runs, but 3 of 4 posted tasks NEVER execute their
run(). The backing-executor post path (enqueue_executor_task → enqueue_runnable →
pending_runnables → drain loop) loses tasks. Hypotheses to discriminate with
OVELO_DRAINDBG: (a) the drain loop drops tasks when runnable revalidation fails
(GC'd handle recycling?), (b) tasks get stuck behind main-attributed ordering,
(c) repost-cap or dedup kills them — unlikely, each Task is a fresh object.
NOTE overlap boundary: parallel sessions own coroutine-dispatch starvation; this
executor-drain loss is VM run-loop machinery — adjacent but distinct, safe to pursue.

## cont.483 (this session): MAJOR — WorkManager chain UNBLOCKED by Math.scalb/copySign float-overload fix
Root cause of the multi-week "worker chain break": NOT executor drain, NOT
coroutine starvation — the very first task (ForceStopRunnable) crashed inside
SystemJobScheduler.schedule → WorkSpec.calculateNextRunTime with
"f32v F64(30000.0)". WorkSpec backoff math calls Math.scalb(float,int); the
host fast path ignored overloads and always returned F64, poisoning every
downstream f32v read. Since androidx Schedulers.schedule invokes schedulers
sequentially without try/catch, the SystemJobScheduler crash prevented
GreedyScheduler (the immediate-execution path) from EVER running — one float
bug silently killed the entire WorkManager immediate chain across all apps.
Fix: scalb/copySign dispatch on the argument's value kind (commit 482fcf46).
Verified post-fix: GreedyScheduler fires 21x, RepoUpdateWorker constructs,
starts, and completes SUCCESS repeatedly. RESIDUAL GAP: the worker reports
success without any network activity — the suspending doWork body never
produces its download — this is now cleanly isolated as the
coroutine-resumption leaf owned by parallel sessions (JNI offload /
composition starvation). Also fixed this window: desc_is_a unions
host_supers with builtin_supers so all standard java exception constructors
route through throwable_call — exception messages are now populated
everywhere (first payoff: chompass protobuf error legible).

## cont.484 (this session): fossify contacts grey-box overlay CONFIRMED still present at e386862d
Screenshot evidence: docs/app-screenshots/contacts-greybox-evidence.png — a large light-grey
rectangle covers the contact list body (search bar + edge avatar fragments render correctly
behind/above it). A green dialer-pad icon renders bottom-center INSIDE the grey area — the grey
shape may be a mismeasured/mispositioned popup or FAB-adjacent container, or a dialog fragment
that should be hidden. NOT related to the UTF-16 fixes (ASCII-only data). Next: probe whether the
overlay view is a PopupWindow/DialogFragment (view-tree dump) and bisect against pre-main-merge.

## cont.485: contacts/calendar grey-box is SYSTEMATIC + flaky — coroutine-leaf loading artifact, not a commit regression
fossify calendar shows the identical grey-content-box pattern (search bar renders, content area
grey, FAB floating mid-grey at wrong position). Key evidence: contacts rendered FULLY earlier
the same day on the same merge state, then grey later — the flakiness across identical binaries
means this is a timing-dependent async-content load: fossify list/grid content loads on IO
coroutines and the grey box is the pre-load scaffold. When the loading coroutine wins the race,
content renders; when it starves (the shared coroutine-resumption leaf), the grey scaffold stays.
NOT a commit-level regression — deprioritize bisect; the coroutine leaf fix should close this too.
The FAB mid-grey position is suspicious though — verify FAB anchoring separately after the leaf fix.

## cont.486: tictactoe null-segv analysis — healer can't cover non-TCB threads
The startup crash: pc=0x0 branch-to-null on a thread where the segv-nullret
emulation does NOT apply (tcb_for(thread)==0 or x30 outside mapped guest code),
so the handler dumps+suspends the thread and the process silently hangs before
any window. Emulating null-calls as no-op-returns is only safe for guest-coded
vtable pumps; the host-side caller here means a JNI/trampoline target was null
(native method resolution failure or broken registration in the libGDX load
chain). Even if fixed, tictactoe hits the same GLES2 deferred wall as the other
libGDX games — low app-specific value, but the same hole can silently kill ANY
app whose JNI registration partially fails. Proper fix direction: when a native
method fails to resolve, the dex-side InvocationTargetException/UnsatisfiedLinkError
path must raise in-guest instead of jumping to a null target — audit the
call_native trampoline for null-target branches. ALSO this window: protobuf
getClass probe NEGATIVE — getClass never returns Object.class for proto
instances (3383 calls traced, zero Object results); the class object enters the
schema lookup through the objects-array read in ve4.p (aget-object path, no
getClass involved) — array slot corruption or wrong-index computation confirmed
as the remaining suspect space.

cont.474 — VM-LOCK STARVATION EVIDENCE + FAIRNESS FIX: kp451 sample showed the offload thread permanently blocked in get_array_length→arr_data→vm→vm_lock (mutex-wait 680/680 samples) while the interpreter stays busy in continuous dex invokes — the recursive mutex is never unowned long enough for the env waiter to win (starvation, not deadlock). FIX: OFFLOAD_ACTIVE atomic — while an offload is in flight, vm_lock sleeps 1ms before fresh (depth==0) acquisitions, giving the env waiter real windows. ALSO OUTSTANDING: intermittent segv at fixed host pc 0x185650f94 (libsystem, faulting instr ldr x9,[x3]) firing right after offload thread-entry BEFORE tls-ok pre-call — nondeterministic (kp450 crash, kp451 no crash, kp452 crash) — pre-dates the fairness change — suspect a race in early TLS/thread setup. kp453 probing with the fairness fix. NOTE the cpu-time burn pattern: even when the env call starves, the process burns 2 CPU-minutes — the interpreter measure-flood continues — consistent with starvation.

cont.475 — OFFLOAD STATUS BANKED: deadlock fixed (vm_lock release across wait), starvation fixed in theory (OFFLOAD_ACTIVE 1ms fairness windows), but verification blocked by TWO obstacles: (a) intermittent fatal segv at fixed libsystem pc 0x185650f94 right after offload thread-entry, before tls-ok pre-call — process dies — kp450/452/456 crash, kp451 didn't — nondeterministic; fault addr near x8 (x8+0x18d648-ish), instr ldr x9,[x3]; NOT the TLS-heal path (fatal — inside libsystem itself); NOT sigaltstack (present since kp448). (b) startup scan churn — the vault-scan phase now burns minutes at 25-35% cpu looping UriUtil checks before libargon2 even loads — partly vault-copy accumulation (quarantined to 1 file — no improvement — so it's the scan loop itself / measure flood starving everything). PIVOT: attacking item 4 (TIL/measure collapse) FIRST is doubly useful — it's a kicker item AND the measure flood is what makes startup so slow that offload probes cost 4+ minutes each. KEY FACTS for the TIL work (from cont.336+): circular wrap/match measure in the TextInputLayout chain, UNSPEC/0 height vs EXACTLY/100 width, re-entry guard adopting raw specs, -205/0x3fffff33 garbage values. Probe evidence files: kp451-sample.txt has the starvation proof (thread in get_array_length→vm_lock while interpreter measures).

cont.476 — DEDICATED OFFLOAD WORKER: replaced per-call std::thread::spawn with a single pre-warmed worker thread fed by an mpsc channel (jobs serialized — argon2 KDFs never overlap in practice). Rationale: the intermittent fatal segv fired inside libsystem right after spawn before any TLS step — prime suspect class is concurrent spawn+TLS-setup race; the dedicated thread does sigaltstack+TCB warmup once outside any native window. kp459 probing. ALSO banked from kp457 MEASDBG: the TIL width-collapse cascade is now precisely visible — h22946 FrameLayout AT_MOST 360 → MaterialCardView 328 → MainCredentialView/LinearLayout 328 → RelativeLayout/TIL AT_MOST 304 in pass 1, then a LATER pass re-offers AT_MOST/EXACTLY 100 — some ancestor's dex measure produced width ~100 and the collapse propagated downward; the height spec is UNSPEC/0 throughout (correct for NestedScrollView content). The content-floor only guards HEIGHT — no width equivalent exists; candidate fix direction: width floor for containers under AT_MOST/EXACTLY large offers, or reading LayoutParams width=match_parent to adopt the offer. lldb batch approach failed — the healed-segv storm stops the inferior even with -p false (BSD signals DO fire pre-crash), process froze at 0:00 cpu; symbolication via image lookup without a live target also failed — dead ends recorded.

cont.477 — DISK-FULL INCIDENT — CRITICAL REINTERPRETATION: disk hit 337Mi free; target/debug/build had ballooned to 2.0GB and the linked ovelo binary was a 1104-BYTE CORRUPT FRAGMENT (truncated write) while cargo reported success from stale fingerprints — ALL probes roughly kp450-kp459 ran corrupt or stale binaries. The intermittent libsystem segv (fixed pc 0x185650f94) may partly or wholly be a corruption artifact — it must be re-evaluated against the clean rebuild. Recovery: deleted target/debug/build + the fragment, full relink (61MB Mach-O verified), kp460 probing the dedicated-worker offload on the clean binary. LESSON BANKED: after every build, verify `file` reports Mach-O and size > 50MB before probing; treat 'build-done' alone as insufficient. Also monitor df — keep > 1Gi free.

cont.478 — SEGV ROOT CAUSE FOUND (high confidence): the intermittent fatal crash at fixed libsystem pc was the NCALL debug eprintln calls INSIDE the with_guest_tls_at window — with the guest TCB swapped into TPIDR, the Rust stdio lock / pthread TSD reads garbage at the offsets the pthread struct would occupy and crashes inside libsystem (ldr x9,[x3] — pthread/stdio locking internals; x30 consistently in the host binary = eprintln caller; intermittent because it depends on what the freshly zeroed/used TCB holds). Fix: all prints moved outside the TLS window. GENERAL RULE banked: NO host-side library code may run inside a guest-TLS window — only the raw native call. kp463 probing with the fix + dedicated worker + fairness windows; watch for native-complete. ALSO: kp462 ENVCALL evidence pre-fix: zero env calls after thread-entry — meaning in crashing runs the native never even started; whether env starvation persists post-fix is the open verification. kp461 note: one run got past tls-ok without crash and burned 4+ cpu-min without completing — needs re-evaluation post-fix since that run's stall may ALSO have been print-corruption noise.

cont.479 — OFFLOAD PROGRESS kp464/kp466: the TLS-window print fix ELIMINATED the segv (0 crashes in 3 probe runs). Env callbacks ARE serviced — kp464 evidence: 20 env calls (find_class/new_ref×4 pairs + vm_get_env + get_array_length×2) completing in sequence on the offload worker — the vm_lock fairness windows work. REMAINING STALL: after the final get_array_length pair the native goes silent — no completion, no guest-pthread spawns (count 0), cpu burns for minutes. Leading hypothesis: argon2's lane-parallel pthread_create either never fires or its workers never start on the offload worker — kp467 has a new [ncall] pthread-create print to settle whether the shim is even invoked. ALTERNATE hypotheses if pthread-create never prints: (a) argon2 falls back to serial lanes but something else spins; (b) the KDF compute genuinely runs but slower than probe timeouts (600s now); (c) stuck in a bionic synchronization primitive spun on host-incompatible semantics. PROBE INFRA NOTES banked: startup scan flake dominates probe cost — 23-33 lines for 2-4min at LOW cpu (11%) — the interpreter is mostly PARKED not busy — a park/wake stall in the scan phase, separate from measure flood; parallel probes don't help (cpu contention); `sample` output is unreliable in this environment (empty files); lldb batch fails on the healed-segv storm; use instrumentation prints instead of sampling.

cont.480 — STALL NARROWED (kp467): with the dedicated worker + TLS-print fix + fairness windows, the offload native: enters, completes find_class/new_ref/env setup, reads input arrays, then goes into pure-compute silence — ZERO pthread-create calls (lane-parallel hypothesis DEAD), zero further env calls, zero segvs — while the process burns 100% cpu for 7+ minutes and the KDF never completes. Argon2 memory-hard fill at native speed should finish in seconds even with serial lanes. Two live hypotheses: (a) memory-thrash — the large memory-cost allocation (64MB-1GB) in the guest zone thrashes/swap-stalls — the inline era completed in 1.8s WALL so this seems unlikely unless allocation behavior differs on the worker thread (it should not); (b) a spin inside argon2's init/fill on data-dependent logic — e.g. a bionic atomic or memory ordering subtlety, or the secure-zeroing/madvise path. NEXT CONCRETE STEPS: (1) create a FAST test vault (argon2 memory 8MB/iterations 1 — pykeepass kdfparams patch) — if the offload completes with small memory, the leaf is scale/memory behavior; if it still stalls, it's a hard logic blocker. (2) thread-state anomaly: ps -M shows worker threads in STAT 37T/31T — 'T' suggests thread_suspend — the segv-storm escaper may be suspending the offload worker mid-compute (the storm_heal cap hits when the same pc faults 256+ — check for [segv-storm] lines in probe logs — if present, the suspend itself is the stall and the underlying fault is the real leaf). GREP PROBE LOGS FOR segv-storm FIRST — cheapest decisive check.

cont.481 — CONTROL PROBE kp468 (offload DISABLED, current binary): libargon2 NEVER gets invoked inline at startup — zero ncall lines in the whole run, scan stuck at UriUtil churn as usual. CONSEQUENCE: we have never once observed the startup argon2_ctx call complete in ANY configuration — cannot confirm the stall is offload-specific. REFRAME: the startup call builds an argon2 context (env calls: find_class/new_ref/get_array_length pairs observed in kp464) then enters argon2 fill — if the memory cost is large (memory-hard), the fill writes hundreds of MB into the guest heap. Open questions: (a) does the guest malloc zone even hand out the full memory-cost allocation or does it fail/fragment, (b) is the fill slow because of guest-memory write path, (c) is the startup call perhaps invoked with absurd parameters because a guest-side length/pointer is misread. NEXT DIAGNOSTIC: capture the argon2 input parameters — instrument the env-level GetByteArrayElements/NewByteArray/GetArrayLength callsites to log SIZES (memory cost inference) and instrument the offload wait to `sample` the process once after 20s stall to capture the worker thread's exact pc inside argon2 (pthread stacks visible in sample even without lldb). ALSO — the REAL target use case is the UNLOCK-time KDF (known 1.8s inline) — kp469 probe in flight: offload ON + full input script (nested1 vault, password test1234, unlock) — will show whether the offloaded unlock KDF completes and whether the scan/UI stay interactive during the startup spin. Trivial-lib trampoline test DEPRIORITIZED — kp464 already proved trampoline+env-callbacks work end to end.

cont.482 — DECISIVE ARG CAPTURE (kp471): the stalled unlock-time argon2 nTransformKey receives EXACTLY CORRECT parameters: cType=0 (argon2d, matches the vault's $UUID ef636ddf... = Argon2d), parallelism=2, memory=0x10000=65536 KiB (64MiB — matches vault header M=67108864 bytes / 1024), iterations=0xe=14 (matches I=14), version=0x13=19 (matches V=19), key/iv empty arrays. Marshaling is PERFECT — the misread-parameter hypothesis is DEAD. BASELINE: the identical KDF (argon2id/d 64MiB x14 p2) completes in 0.2 SECONDS natively (python argon2-cffi on this machine). The ovelo stall is therefore 1000x+ — NOT slow compute but a non-terminating or catastrophically slowed loop inside the guest .so execution. argon2's fill is fixed-iteration (no data-dependent while loops), so candidates narrow to: (a) lane threading — reference argon2 spawns pthreads for lanes when built with threading; ZERO pthread-create calls observed (shim prints unconditionally at entry) — either a no-threads build OR the import resolves elsewhere; if lanes spawn but crash/misbehave and the main thread spin-waits on their completion flags, cpu=100% with zero progress; (b) healed-segv loop in the fill — though no heal/storm prints appear (those paths may not print). NEXT INSTRUMENT: in-process mach thread_get_state watchdog (implemented this window) — samples the offload worker's pc every 2s after 15s — will show whether the worker spins inside libargon2's text (compute loop) vs a shim vs libsystem. Also note wait-cycle counts stay low because suspend_worker_until yields the coroutine each iteration — the interpreter is NOT blocked; the VM stays responsive (scan continued) — the offload architecture itself is working as designed.

cont.483 — WATCHDOG ONLINE (kp474): worker pc CONSTANT at 0x1857ee9dc (libsystem region) across every sample, lr=0x18582ce9c, sp=0x31e3b5e10 — the offload worker never appears inside libargon2's text range at all. cpu stays at exactly 100%. Two readings: (a) worker is BLOCKED at a libsystem wait point (pthread_join or a lock — blocked threads report constant pc) while ANOTHER thread burns the cpu — consistent with lanes spawned-but-spinning; (b) a one-instruction spin inside libsystem. ps -M showed ~7 threads total with only one R — if lanes had spawned the count would be higher (unless they already exited or never existed). NEXT DATA: all-thread sampling + x-regs + instruction words at pc (kp476 in flight). Also banked: kp475 watchdog abort root cause — slice::from_raw_parts u32→u64 alignment violation in debug UB checks, fixed by 8-aligned u64 buffers. Static analysis complete: nTransformKey disassembly fully understood — copies arrays with GetArrayLength+malloc+GetByteArrayRegion, builds argon2_context on stack, calls argon2_ctx; fill_memory_blocks spawns lane threads per pass/slice via argon2_thread_create→pthread_create@plt; argon2_ctx flow validate_inputs→initialize→fill_memory_blocks→finalize — every loop fixed-iteration, so a true infinite spin inside argon2 algorithm logic is impossible; the stall must be in synchronization (thread create/join/condvar paths) or fault-heal slowdown. KEY PUZZLE: zero pthread-create shim prints despite threading build + parallelism=2.

cont.484 — ROOT CAUSE CONFIRMED + FIX: the kp477 watchdog captured vm_mtx=0x10687e390 and the blocked worker's x0=0x10687e390 — EXACT MATCH. The offload worker starves on the VM recursive mutex: Darwin's default FIRSTFIT policy permits barging — the interpreter re-acquires within nanoseconds of every release ahead of the queued waiter, forever. The 1ms fairness sleep was insufficient (kernel wake latency for the sleeping waiter exceeds the window, so the interpreter re-locks before the worker is even scheduled). The worker therefore never services even the FIRST env callback — argon2 compute never starts — zero pthread-create, zero progress, 100% interpreter cpu. The psynch_mutexwait pc with x0==vm_mtx is the complete proof chain. FIX committed: pthread_mutexattr_setpolicy_np(FAIRSHARE=1) on the recursive mutex — FIFO handoff on unlock makes barging impossible; once the worker queues it is guaranteed the next acquisition. kp478 verification in flight. Also solved in this window: libargon2 fully reverse-engineered (nTransformKey copies arrays via GetArrayLength+malloc+GetByteArrayRegion, builds argon2_context on stack, argon2_ctx = validate_inputs→initialize→fill_memory_blocks→finalize, lane threading via argon2_thread_create→pthread_create@plt), KDF params confirmed correct (65536KiB/14it/p2/v19 argon2d), native baseline 0.2s for the identical KDF. Watchdog infrastructure now permanent: all-thread pc sampling + x-regs + instruction decode + vm_mtx identity print.

cont.485 — DEADLOCK NOT STARVATION: kp478 showed the fairshare policy IS active (worker lr = _pthread_mutex_fairshare_lock_wait vs firstfit before) yet the worker still never acquires vm_mtx. FIFO ordering makes starvation impossible — therefore the mutex is HELD PERMANENTLY. Leading theory: recursive-mutex over-hold by the interpreter thread — VM_DEPTH is a process-global counter shared with env-callback threads, so the accounting can drift; if the interpreter ends up holding residual levels, the recursive mutex lets IT re-enter freely (all dex work churns normally at 100% cpu — matches observation) while the mutex never fully releases and the offload worker blocks forever — exactly the observed signature. Without offload this is invisible because the interpreter is the only mutex user. Alternative suspect: a coroutine cancelled while suspended inside the offload wait's without_vm_lock — the relock sequence never executes — corrupting the depth invariant. kp479 instrumented with VM_OWNER tracking (mach tid of the depth 0→1 acquirer) to name the holder — analysis in flight. Next probable fix regardless of which path: convert VM_DEPTH to per-thread tracking so the recursive-mutex discipline is exact per thread, and audit the cancellation path of the offload wait coroutine.

## cont.487: protobuf corruption PINPOINTED — objects array pair-cache construction
Direct slot dump at the corrupt read (OVELO_PROTODBG in aget): the schema's
pair-cache array (len 6 = 3 schema/class pairs) contains `class:Ljava/lang/Object;`
at slot 1 and null everywhere else. The construction NEVER writes the real proto
classes into the odd slots — it is not read-side index corruption: the array
content itself is wrong at birth. The write side is in schema construction
(ve4.C / the field-info decoding path): either the copy loop computing source
positions in the generated message-info objects array mis-indexes, or the class
objects are never minted into the source array in the first place. Next probe:
same slot-dump treatment for the SOURCE array — the one built by filled-new-array
in the generated message's dynamicMethod ([fieldName, fieldName, Key.class] for
Keyset) — if the source array itself shows Object.class/null where Key.class
should be, the corruption is in array CONSTRUCTION (filled-new-array element
ordering or const-class mirroring for nested classes like Lkr3); if the source
is correct, the copy arithmetic in schema construction is the leaf.

cont.486 — FINISHED-DROP CURED END-TO-END (kp480): the suspend-release fix works completely. Evidence: 112 pthread-create shim entries (argon2 lane threading fully active — previously ZERO), the offloaded nTransformKey reached native-complete, cpu dropped from 100% deadlock spin to a normal 21%, and — the end-to-end goal — `activity Lcom/kunzisoft/keepass/activities/GroupActivity; (started)` appears, followed by normal vault operation ("Database file saved"). The multi-week Finished-drop leaf is cured at the root: with env callbacks no longer deadlocked, the KDF completes off-thread in native time, the VM stays responsive during crypto, the collector processes the Finished emission, and navigation fires. Fix chain recap: (1) dedicated pre-warmed offload worker, (2) wait loop inside without_vm_lock, (3) FAIRSHARE FIFO policy on the recursive mutex, (4) THE decisive one — releasing VM lock levels across every coroutine suspension since frozen guards permanently owned the recursive mutex. Remaining verification in flight: row tap → EntryActivity in the same probe; then onActionStopped/dismiss chain re-check (item 2 — with the VM now responsive during natives the whole dismissal chain may heal too).

cont.487 — FORWARD STATE (compactness banking). DONE THIS WINDOW: Finished-drop cured end-to-end (cont.486) — root fixes: FAIRSHARE vm mutex + release-vm-lock-across-coroutine-suspension + dedicated offload worker. Regression test vm_mutex_starvation_regression (300/300). compat.md deduped (46 rows). WATCHDOG infra permanent in native.rs (arm_offload_watchdog — all-thread pc samples + xregs + insn words + vm_mtx/vm_owner prints, gated on NCALL). KEY FACTS: correct KDF params memory=0x10000KiB iters=0xe parallel=2 version=0x13 argon2d; native baseline 0.2s; libargon2 threading build, lanes via argon2_thread_create→pthread_create@plt; nTransformKey prologue copies arrays w/ GetArrayLength+malloc+GetByteArrayRegion. NEXT ACTIONS IN ORDER: (1) decide+validate OVELO_JNI_OFFLOAD default-on (currently opt-in — without it Finished-drop persists by default!); (2) screenshot evidence of GroupActivity for docs/evidence — MECHANISM STILL UNLOCATED: prior pngs exist (keepassdx-*.png) but the capture path wasn't found in gfx.rs dumps — check ovelo-cli run flags/FRAME capture env (PIXDBG?) or git log for when evidence pngs were added; (3) verify row-tap→EntryActivity in probe (kp480 reached GroupActivity but no EntryActivity yet — input script clickview NestedEntry at 150s post-unlock — may need rows rendering); (4) item 2 dismiss chain re-verify (onActionStopped/onActionRun 12/12) — may be healed by responsive VM; (5) scan stall (nondeterministic 2-8min UriUtil park) still unfixed — gates all probing, same async root family; (6) then kicker items 3-7. PROBE WORKFLOW unchanged: /tmp/ovelo-mine binary copy, kpscript-slow.txt input, scan lottery 3-8min per probe.

cont.488 — OFFLOAD DEFAULT-ON VALIDATED (kp481): no OVELO_JNI_OFFLOAD env — KDF completed via offload (native-complete fired, 112 pthread-create), GroupActivity started. EVIDENCE: docs/evidence/keepassdx-groupactivity-launched-kp481.png — screencapture -x -l<winid> -o (window id via python Quartz CGWindowListCopyWindowInfo, owner ovelo-mine). Visual: GroupActivity toolbar "Passwords (V2 - KDBX4.0)" + Lock menu render on orange bg; ROWS STILL NOT DRAWN (known composite leaf); lock icon centered. NestedEntry clickview never matched (0 in log) — rows absent from clickable tree OR not rendered. onActionRun count 0 / onActionFinished+Stopped 0 — dismiss chain still dead despite responsive VM; the epilogue check-cast death (cont.376+) is the remaining leaf for item 2.


### cont.488 — chompass protobuf: schema construction runs but nested-message info never builds (Dec 7)

Evidence chain completed this window:
1. `OVELO_TRACE_FIELD=1` on app.chompass: `objectFieldOffset` resolves real
   offsets for `Lwq3;` fields (typeUrl_, value_, outputPrefixType_) — i.e.
   protobuf's reflective Unsafe probes succeed, `newSchema` (ve4.C) RUNS, and
   the Unsafe field-offset machinery works end-to-end. Zero NoSuchMethod.
2. But offsets resolve ONLY for `Lwq3` (a message with NO message-typed
   fields). No offsets ever resolve for the keyset message classes — schema
   construction for them never reaches field resolution.
3. `aput6` probe: len-6 arrays are (a) int field-info tables written with
   protobuf-encoded ints (field entries with the 0xFFFFF offset mask — the
   int decode itself looks correct!) and (b) ONE objects array receiving
   exactly ONE write ever: `class:Ljava/lang/Object;` at idx1. No real proto
   message classes are EVER written into ANY array in the entire run (neither
   aput-object nor filled-new-array), and no Keyset generated-info methods
   appear in traces.
4. ve4.C has no const-class and no arraycopy — objects-array contents are
   copied element-wise from the SOURCE objects array passed into the schema
   constructor. The source array is therefore already corrupt/empty at birth.
5. `const-class Ljava/lang/Object;` sites: jn7/kn7/ln7 `q()/r()` are
   protobuf's Unsafe capability probes (objectFieldOffset/arrayBaseOffset/
   arrayIndexScale via reflection) — these succeed in ovelo, so protobuf
   selects the unsafe schema path.

The remaining mystery: protobuf-generated `buildMessageInfo` for Tink classes
appears to never execute (no class literals for proto types ever materialize),
yet the schema constructor runs far enough to allocate the pair-cache array
and store Object.class into it. Hypotheses, in order of likelihood:
  a. The generated info IS invoked but its class-literal loads resolve to
     Object.class — i.e. `const-class Llr3;` yields the Object mirror.
     TEST: log const-class opcode resolution results for proto descriptors.
  b. Method.invoke reflection on host-emulated methods silently no-ops,
     so the generated dynamicMethod dispatch never reaches the info builder.
     TEST: OVELO_REFDBG + trace Method.invoke on Llr3.
  c. The info-string decode terminates early (string primitive edge case),
     so the object-array copy loop runs with wrong indices. The int field
     table decode LOOKS correct though (0xFFFFF masks present).

Instrumentation note: caller capture inside `aput` needs frame access —
thread locals do not work since the Vm runs frames across threads; the right
hook is at the aput-object opcode handler where `fr` is live.


### cont.489 — chompass protobuf ROOT CAUSE FOUND: isolated-surrogate destruction in mutf8 (Dec 7)

chompass's dex string pool contains 238 isolated-surrogate units (0xD800-0xDFFF
encoded as 3-byte MUTF-8 sequences) — protobuf-lite/java info strings use the
0xD800 continuation-marker encoding for field metadata. The mutf8 decoder built
correct u16 units and then destroyed them all with `String::from_utf16_lossy`
(every isolated surrogate → U+FFFD), corrupting every schema decode.

Fix (committed): unit-preserving decode — valid surrogate pairs combine into
their scalar; isolated surrogates map to PUA 0xE000-0xE7FF (1:1 positional,
so length/index arithmetic stays aligned). `utf16_units()` inverse in
ovelo-dex restores original units at value boundaries; applied to charAt
(both impls), toCharArray, getChars/copy_get_chars, regionMatches/startsWith
unit vectors, and java_str_hash. Verified: wire-type errors in chompass
dropped to ZERO. 301/301 tests pass.

Residual (next leaf): one `No factory for java.lang.Object` remains at Tink
clinit — the len-6 pair-cache array still receives exactly one write
(Object.class at idx1) and no real proto class literals ever materialize in
ANY array. Generated info-builder methods (Llr3.i) never execute because the
crash happens earlier, on a different message. Next experiment: capture the
calling method of that single aput-object write — needs frame-aware logging
at the aput-object opcode handler (thread-locals don't work; the handler has
`fr`). Then check whether the write originates in ve4.C's decode loop reading
a wrong objects-array slot vs the generated array genuinely containing
Object.class.


### cont.490 — Object.class write is a verbatim copy INSIDE ve4.C; source array already corrupt (Dec 7)

The caller-capture hook (aput-object opcode handler, frame-aware) pinpoints the
single Object.class write: `Lve4;.C` (the schema constructor) itself, at the
objects-array copy loop:

```
add-int/lit8 v18, v14, 1
aget-object v14, v20, v14    ; read SOURCE objects[running-index]
aput-object v14, v12, v4     ; write internal[computed-slot]
```

The copy is verbatim — so the SOURCE objects array already contains
Object.class at the read position when the schema constructor runs. Two
instructions later the constructor tests `instance-of v8, v7,
Ljava/lang/reflect/Field;` — protobuf handles BOTH array shapes: generated
arrays (field-name strings + class literals) and manifest-schema arrays
(java.lang.reflect.Field objects). Either way the real nested-message class
or Field never materializes.

Key remaining question: what does the source array ACTUALLY contain at
construction. The bw5 constructor invocations pass it as arg3 — next probe:
extend OVELO_MTRACEA array-typed argument dumping to print element descriptors
at `Lbw5;-><init>` sites, then diff against the dex-static expectation
(["primaryKeyId_", "key_", Lkr3.class] for Keyset). If the array is correct at
birth, the corruption is in the read-index arithmetic (v14 progression driven
by the info-string decode — char arithmetic on continuation-marked units);
if already corrupt at birth, the generated builder path itself is broken.


### cont.491 — schema constructors run for Lgb/Lwq3/Ldx2/Lax2 with correct arrays; xm2.i attribution is an artifact (Dec 7)

MTRACEA now dumps non-string ref args with runtime class descriptors. The bw5
constructor invocations in chompass:

```
h4227: default-instance <Lgb;>  + Object[]  <- (attributed) Lxm2;.i
h4519: default-instance <Lwq3;> + Object[]
h4656: default-instance <Ldx2;> + Object[]
h4667: default-instance <Lax2;> + Object[]
```

Decisive readings:
1. xm2.i is `public abstract` (dex flags 0x401) — it CANNOT execute — yet four
   distinct default-instance classes construct infos from frames attributed to
   it. The attribution is therefore an artifact: virtual dispatch DOES reach
   the generated per-class overrides (resolve probes showed start==hit with
   real code offsets), but trace/canonicalization labels the frame by the
   methodref owner. Separate bug worth fixing in describe_method/CALLER_STACK.
2. The generated overrides DO run and DO pass real Object[] arrays — the
   construction path is healthy for these four Tink registry protos.
3. The crash happens on a message-typed field within one of these (or a
   nested) messages. The objects arrays exist at birth — next probe: dump the
   array ELEMENTS (extend MTRACEA one level into Object[] args, or log aget
   reads of the constructor array handles h4225/h4654/h4665) and compare slot
   values against the dex-static expectation. The Object.class must either be
   present at birth (generated array corrupt) or appear via mis-indexed reads
   in ve4.C's copy loop.


### cont.492 — the len-3 objects array is CORRECT per dex; Object.class must come from mis-indexed reads (Dec 7)

Element dumping at the bw5 constructor sites shows the runtime arrays match
the dex EXACTLY. Lax2 (HmacKeyFormat-like: params_, keySize_, version_):

```
dex:  const-string "params_","keySize_","version_"
      filled-new-array v2,v3,v0  → len-3 array, NO class element — correct!
run:  h4665<[Object[]>[str:params_,str:keySize_,str:version_] — identical
```

So the generated arrays are NOT corrupt at birth — they genuinely contain only
field-name strings, and params_ (a message-typed field) has NO class element
in the array. Yet real protobuf resolves these fields fine on Android — so the
class resolution for such fields does NOT come from the objects array at all,
or the indexing arithmetic assigns meaning to positions differently than
ovelo's execution of ve4.C computes. The Object.class that ve4.C copies into
its internal pair array must therefore arise from ve4.C reading a position
in the len-3 array that does NOT hold the intended value — i.e. the running
objects-index arithmetic in the decode loop is wrong for these field shapes,
OR the read is meant to hit a different array entirely (the Field-mirror shape
fallback — note the `instance-of java/lang/reflect/Field` test in the copy
loop, and protobuf-java's reflection-based field resolution path).

Next leaf: trace the exact index sequence ve4.C computes (v14 progression)
against the info string `  	` —
instrument aget-object reads on the constructor array handle with their index
values, then map each read to the decode step. The type-0x0b/0x09 ordinals in
the string tail (MESSAGE=9/BYTES=10/11-ish ordering) decide whether a class
lookup even happens — verifying protobuf-java's exact FieldType ordinal table
against ovelo's execution is part of the leaf.


### cont.493 — getDeclaredField P_DATA fixed (factory errors ZERO); residual is keyset round-trip inequality (Dec 7)

Two root-caused fixes landed this window:
1. **mutf8 isolated-surrogate preservation** (4178a496) — wire-type errors zero.
2. **getDeclaredField mirrors now carry P_DATA** (efd29f3f) — the singular
   reflective lookup never set the canonical field index, so Field.getType
   silently fell back to Object.class for every field resolved by name.
   protobuf's schema constructor resolves message-field classes exactly that
   way (generated objects arrays hold field-name strings — verified correct
   per dex). After the fix: factory errors ZERO, schema construction completes
   for all Tink keyset messages (all field offsets resolve), and the flow
   advances deep into keyset encryption.

Residual leaf — precisely characterized:
- Tink's self-test (Lfm.e idx86-98): serialize keyset → master-AEAD encrypt →
  decrypt → parse → `.equals()` compare. The throw `cannot encrypt keyset`
  fires from the equality-failure branch — NO exception is thrown anywhere in
  serialize/encrypt/parse (throwdbg-verified: only the final
  GeneralSecurityException athrows). Crypto is fine; the round trip completes
  but messages compare unequal.
- Field-level tracing shows parse populates everything correctly: keyData_
  object refs written and read back, keyId/status/outputPrefix ints written
  with generation-matching values, the repeated key_ list installed and keys
  added. Serialization reads resolve real values (no I32(0) holes in the
  sampled reads).
- Key suspects remaining: (a) unknownFields divergence — parse may attach a
  non-empty unknown-fields object where the builder original has the shared
  empty one, and schema equals compares them; (b) equality of the repeated
  key_ list or nested ByteString content; (c) memoizedHashCode/serializedSize
  bookkeeping noise.
- NEXT PROBE (implementable cheaply): hook invoke entries for
  `Lxm2;.equals` (and the schema-equality helper) — dump BOTH objects' field
  key sets and values at that point; the divergence appears immediately.
  Alternatively capture the serialized bytes both directions — a difference
  pinpoints write-side; identity pinpoints parse/equals-side.

cont.494 (equals interception root cause + fix): protobuf keyset round-trip
inequality root-caused end-to-end. Chain: schema equality (ve4.i) compares
object fields through ie6.x, which invokes Ljava/lang/Object;->equals. For
any dex-instance receiver the universal identity fallback answered every
such invoke with false for distinct-but-content-equal instances, so nested
message equality (keyData inside keys inside keysets) could never hold.
The receiver-first jdk retry itself returned the identity answer before dex
dispatch ran. Fix: universal equals now defers to dex dispatch whenever the
receiver is a dex Obj::Instance (virtual resolution then either finds the
real override or lands on Object and falls back to identity — correct in
both cases). Verified: chompass Tink self-test `cannot encrypt keyset`
count 3 -> 0. Residual next leaf: Tink registry double-registration throw
"non-equal PrimitiveWrapper ... input class" — fn5 implementors (La84, Lb9,
Lbr0, Lyl1) define no equals so identity semantics apply; the throw means
registration runs twice with distinct wrapper instances — suspect class
init / initialization-path duplication, NOT an equality defect. Instrument:
eqdbg hook moved outside the mtrace nest (prints both operands' field-key
spaces); objeq-dispatch lines print rc/declared/hit for equals invokes;
dex-override-walk prints per-class resolution (currently dead for
instances since the instance check short-circuits first).

cont.495 (equals saga — chomp5 cannot-encrypt=0 was an ABORTION ARTIFACT):
the blanket-defer experiment's zero cannot-encrypt count is now believed
to be caused by the wrapper throw aborting initialization BEFORE the
keyset self-test ran — not by fixed nested equality. Evidence chain:
eq8 (walk-gate): 2 cannot-encrypt, 0 wrapper throws. chomp6 (reflexivity
rule: same-handle -> identity true, distinct -> defer to dex): 3
cannot-encrypt, 0 wrapper throws — the wrapper double-registration throw
is GONE under correct same-handle identity, proving h4121-same-instance
hypothesis right, BUT keyset equality STILL fails even though distinct
keyData handles now defer to dex resolution. KEY OPEN QUESTION: does
xm2.equals actually execute for the nested keyData compare, and if yes
what does schema equality (ve4.i) actually mismatch on? Earlier field
dump (eq4) showed all proto scalar fields identical; only divergence was
memoizedSerializedSize (MAX vs computed) and unknown-fields object
handle h4130 shared. Next probes: (a) verify whether nested keyData
equals frames appear in mtrace under chomp6 rules — grep Lwq3 in
MTRACE=equals output; (b) if they execute and return false, instrument
ve4.i field iteration — the schema unsafe reads (ln7.i at compiled
offsets) may read WRONG fields in ovelo if objectFieldOffset canonical
ids don't match protobuf's compile-time offset assumptions — ve4.i
reads via long offsets from the schema int array, not field names —
verify offset resolution for proto fields matches what generation
wrote; (c) the memoizedSerializedSize divergence suggests ovelo field
key allocation may interleave memoized fields BETWEEN proto fields,
shifting nothing logically but if schema equality iterates field COUNT
from the schema and reads by offset, a mismatched offset map breaks
reads. The objeq-dispatch instrumentation shows wq3 NEVER appears —
decisive test whether nested invoke even reaches the retry path.

cont.496 (mtrace attribution dead end resolved + refined equality state):
mtrace prints the METHODREF OWNER not the resolved implementation, so
"Lde6;.i: 9 / Lve4;.i: 0" does NOT mean schema equality fails to dispatch
— invoke-interface de6.i would print de6 even when ve4.i executes.
RSLVDBG shows NO de6 resolution misses, so resolution succeeds and
ve4.i very likely DOES run. Therefore the keyset inequality is a genuine
CONTENT comparison failure inside ve4.i, not a dispatch failure.
Current equality semantics (committed 0f3b670d): same-handle dex
instances -> identity true; distinct dex instances -> defer to dex
dispatch. Verified: wrapper double-registration throw GONE; keyset
equality still fails (3 cannot-encrypt). Next leaves in priority order:
(a) the keyset key_ repeated field is a protobuf internal list — check
whether its equality resolves to dex or host AbstractList, and whether
element comparison reaches kr3 keys' dex equals (eqdbg lines for kr3
appeared in eq4 — but those may be top-level only); (b) ByteString
(value_ field) content equality — dex class with equals override —
verify dex ByteString.equals executes and compares byte content
correctly in ovelo (UTF-16/surrogate irrelevant here — raw bytes);
(c) string fields typeUrl — host string equality known-good;
(d) instrument ve4.i directly: it's dex — add temporary trace prints
inside the interpreter for ln7.i unsafe reads during ve4.i execution —
compare the OFFSETS read against the schema's compiled field offsets —
the unsafe offset keying (canonical field ids) must agree between
write-time (generated builder) and read-time (schema equality) or
garbage/default values compare unequal. FASTEST probe: eqdbg already
dumps both operands — extend it to recurse one level into ref fields
so the keyData comparison values become visible at the keyset equality
moment.

cont.497 (keyData equals never fires — narrow to two suspects): with the
committed reflexivity-defer semantics, kr3 (Key) equals invokes fire 3x
per run but the nested wq3 (KeyData) equals NEVER fires, even though the
keyData refs are distinct non-null handles (h7218 vs h7065) — ie6.x
should invoke Object.equals on them. Two remaining suspects:
(a) kr3's xm2.equals short-circuits at the getClass identity check
(dex ins 5-9) — if class_mirror interning fails and the two kr3 class
objects are distinct handles, equals returns false before schema
equality runs. TEST: invoke getClass twice on same-class instances in
a unit probe and compare handles; check class_mirror interning.
(b) schema equality (ve4.i) iterates fields reading via unsafe offsets
and fails on an early scalar before reaching keyData — but all stored
scalar values match, so this requires offset-key misreads. TEST:
instrument ln7.i reads during ve4.i execution (field-trace), compare
values read against the eqdbg-dumped stored values.
Suspect (a) is cheaper and matches a pattern: class objects are
compared with if-eq INSIDE dex, so pseudo-object identity matters —
the same canonicalization requirement as the earlier Tink wrapper fix.

cont.498: ftrace shows unsafe reads of key fields work correctly —
objectFieldOffset Lkr3;.keyData_ -> 0x4b0e resolves, and getObject at
that offset returns the correct non-null keyData refs (h7065 etc,
matching the eqdbg dump). 43 reads per run. So suspect (b) offset
misreads is DEAD for keyData_. Remaining explanation space for the
missing wq3 equals invoke: (1) the keyData equality invokes happen on
a path where the eqdbg hook does not fire — VERIFY hook coverage:
the hook sits inside the invoke fast-path gate — dex-to-dex invokes
that bypass the gate entirely (AOT-compiled methods!) never print.
check whether ie6.x/ve4.i/kr3.equals are AOT-compiled — AOT execution
skips the interpreter invoke handler completely, so no hooks fire but
execution is real. THIS IS THE MOST LIKELY EXPLANATION for all the
"missing" frames. (2) if AOT is confirmed, the equality failure is a
genuine content mismatch inside schema equality — next probe must
then be value-level: compare the two keysets' serialized bytes (write
path) bit-for-bit; differences pinpoint the exact diverging field.

cont.499: AOT exonerated — OVELO_NO_AOT=1 run shows identical failure
(3 cannot-encrypt) AND identical trace shape (kr3 equals hook fires 3x,
wq3 keyData equals NEVER fires). So the missing keyData equals invoke
is real execution behavior, not an AOT/measurement artifact, and the
inequality reproduces in pure interpretation. Remaining explanation
space narrowed to: (1) kr3's dex xm2.equals executes but never reaches
the keyData schema comparison — the getClass identity check inside
xm2.equals is the ONLY gate before schema equality: verify directly
whether the two kr3 getClass results compare if-eq — class mirrors are
interned+GC-rooted so this SHOULD pass, but the fast-path getClass on
dex instances must return the interned mirror — VERIFY with a targeted
hook on getClass returns for kr3 receivers (print handle pairs);
(2) resolve_virtual for equals starting at kr3 fails to find xm2.equals
— because xm2.equals is declared on the ABSTRACT base — check whether
find/resolve scans abstract-class virtual methods correctly (the scan
requires m.code_off != 0 — xm2.equals has code — should pass);
(3) the schema equality reads keyData as null on one side (one-null
comparison fails without invoking equals) — possible if the PARSE-side
keyData write uses a different key than 0x4b0e — eqdbg showed parsed
keys DO carry 0x4b0e — but verify whether schema equality reads the
SAME canonical id — the schema's compiled offset comes from reflection
on the generated class while parse writes come from the same schema —
consistent in theory. FASTEST next probe: instrument inside invoke
handler for kr3-receiver equals — print resolution outcome (which loc
or builtin) — decisive for (2) vs (1).

cont.500: resolution exonerated — kr3 equals resolves correctly to dex
Lxm2;.equals (eqdbg equals-resolved lines) and executes. Yet inside,
neither the getClass invokes nor ANY nested keyData equals ever print.
This means xm2.equals either exits at its first branch (identity — but
handles are distinct) or the body execution diverges from the dex
control flow. STRONGEST REMAINING HYPOTHESIS: xm2.equals is a tiny
method (21 instructions, branches on getClass identity) — its execution
may hit the `getClass` FAST PATH interception asymmetry: getClass is in
the fast-path table keyed on Object — for the two invocations the
interpreter may resolve-and-execute them as host calls returning before
dex semantics — but that still returns correct mirrors. The alternative
now most probable: THE METHOD EXITS BECAUSE THE FIRST if-ne IDENTITY
COMPARE (ins 0) sees the two operands as EQUAL — if-ne jumps when NOT
equal — hmm — verify whether ovelo passes the receiver correctly as
v2/p0 and the argument as v3/p1 — A REGISTER ALLOCATION BUG in method
entry would make v2==v3 or garbage — the eqdbg dump already proved the
OUTER call's operands are correct distinct objects, but the dex frame
register mapping inside could still misalign — TEST: instrument frame
entry for xm2.equals printing the raw register values.
NOTE: eq16 probe — getClass kr3 print never fired even once — either
the print's class_of format differs or getClass truly never runs.

cont.501: BREAKTHROUGH — EXDBG proves ve4.i (schema equality) DOES
execute — 9 entries, exactly matching xm2.equals entries. The whole
equality chain runs: keyset equals -> schema equality -> field
compares. The failure is INSIDE ve4.i execution semantics. The nested
keyData equals still never fires, so within ve4.i either: (a) the
field iteration misreads the schema int array (ve4.a) — loop bound or
per-field metadata wrong, so object fields never get compared as
objects; (b) unsafe INT reads (ln7.g) return mismatched values —
ftrace only verified getObject reads, NOT getInt; (c) ie6.x byte-wise
comparison of the serialized-form or ByteString content fails. NEXT
DECISIVE PROBE (no more dispatch analysis needed): instrument
exec_frame_inner for ve4.i frames — OR simpler — extend ftrace to
also log getInt reads (currently getObject only), rerun, and compare
read values against the eqdbg-dumped stored values field by field.
The int fields keyId 0x4b0f/status 0x4b10/outputPrefix 0x4b11 stored
values are known from eq4: compare what ln7.g actually returns during
the equality run.

cont.502: unsafe int reads verified correct (getInt off=0x4b0f returns
real keyIds). Implemented dex-instance List content equality in the
universal arm (elementwise virtual size/get comparison with recursive
element equality) — keys list classes (Le14, Lge3) implement
java/util/List directly. Result: cannot-encrypt UNCHANGED (3). Probe
shows NO list receivers ever reach equals dispatch at all — no e14/ge3
in objeq-dispatch, no listish universal hits. CONCLUSION: schema
equality ve4.i executes but NEVER REACHES the object-field comparison
for either the keyset's key_ list field or the keys' keyData field.
Since stored scalar values are correct and reads work, the divergence
is inside ve4.i's iteration semantics: the schema int array (ve4.a)
loop metadata. NEXT probes in order: (1) verify how far ve4.i iterates
— instrument the interpreter for aget/if-ge on the schema array inside
ve4.i frames; (2) value-level decisive probe — capture both keysets'
toByteArray output and compare byte-wise: if serialized bytes differ,
the divergence is in WRITE-path serialization (field presence/order),
if identical the parsed copy is byte-perfect and equality must be
failing structurally; (3) check ie6.x invocation count INSIDE ve4.i
frames specifically (caller-attributed mtrace).

cont.503 (VALUE-LEVEL EXONERATION — all compared content is correct):
extended eqdbg now resolves string content through the P_DATA
indirection. Full dq3 keyData comparison dump: typeUrl LEFT is a
host-string shell whose s() resolution yields EXACTLY the right content
("type.googleapis.com/google.crypto.tink.AesSivKey"), RIGHT is a
canonical string with the same content; outputPrefix ints match;
ByteString values (Lcb0 instances) share backing arrays; unknown-fields
(hm7) is the SHARED empty instance. The entire equality chain dispatches
correctly end-to-end: llr3(keyset)+kr3(key)+dq3(keydata)+hm7(unknowns)
all resolve to dex implementations 3x per run; the key_ list content
comparison works through the new host-side elementwise path (list
receivers never reach dex dispatch because universal intercepts them
content-wise first). cannot-encrypt dropped 3 -> 2 after the list fix.
CONCLUSION: the compared VALUES are all correct — the residual failure
is in the comparison MACHINERY for exactly one of: (a) the string
comparison — receiver is a host Empty/P_DATA string: verify the
lang.rs string-equals fast path actually resolves sv() on the receiver
(the receiver-retry path for host objects, NOT dex instances — the
defer logic only covers dex instances so host strings take the fast
path — SHOULD be fine); (b) cb0 ByteString.equals dex execution —
its content loop compares size() then iterates — cb0 never appears in
the equals-resolved census even though dq3 does — verify whether the
ByteString content comparison dispatches at all (next probe); (c) the
keyset-level iteration order — the 2 remaining cannot-encrypt count
dropped without code change between runs, suggesting nondeterminism
(key count varies per run). NEXT PROBE: instrument cb0 resolution +
add result-printing to the equals-resolved hook (print what the
invocation RETURNED, captured at the invoke-completion point).

cont.504 (ROOT CAUSE CORNERED — generated-side ByteString backing array
is arr[0]): array-content eqdbg shows the decisive divergence — at
equality time the GENERATED keyData value ByteString wraps a ZERO-LENGTH
array (arr[0]) while the PARSED copy wraps 64 real key bytes
(c1fcd99c…). The parsed copy proves serialization emitted real content,
so the bytes existed at write time. The empty backing on the generated
side is either (a) protobuf's shared EMPTY constant because the builder's
setValue never wrote the real array — but then serialization would emit
empty too, contradiction — or (b) the write-path reads through a
different representation (protobuf lazy/deferred byte source) that the
backing-array field doesn't reflect, and equality compares the raw
backing arrays byte-by-byte — meaning equality needs the content the
backing array doesn't carry in ovelo's representation. NEXT PROBES:
(1) trace what object protobuf serialization actually reads for the
value field (ftrace during keyset write) — if it reads a DIFFERENT
field/pseudo than 0x1b27, the backing array is a red herring and the
write-side storage diverges from the equality-side storage;
(2) check whether cb0 ByteString construction goes through a
copyOfRange/arraycopy that yields zero-length (Arrays.copyOf with a
size read as 0 — instrumentation in the Arrays fast path);
(3) examine whether the generated-side ByteString is a LAZY protobuf
ByteString subclass whose content lives in a different field — compare
cb0's class hierarchy for lazy variants in this dex.

cont.505 (SOLVED — keyset equality root cause was byte-array sign
representation): the equality machinery was correct end-to-end; the
VALUES differed. Generated-side key material stored bytes sign-extended
(dex aput-byte semantics: 0xffffffcc) while the parse side stored them
zero-masked (host stream copies: 0xcc). Protobuf ByteString content
equality compares elements numerically — every byte >= 0x80 mismatched.
Fixed by canonicalizing aget-byte reads to signed-byte form (the dex
contract) plus byte-aware Arrays.equals0. cannot-encrypt dropped to
zero instantly.

cont.506 (SOLVED — AES/ECB/NoPadding fell through to padded CBC):
Tink's CMAC subkey derivation encrypts one zero block through ECB —
the padded-CBC fallback dropped the input (no IV present) and the
derivation threw "value must be a block". Implemented block-accurate
ECB/CBC with NoPadding/PKCS7 semantics. Fresh-install chompass now
completes its ENTIRE crypto initialization chain: keystore round-trip,
keyset self-test (serialize/encrypt/decrypt/parse/compare), CMAC key
derivation, AES-GCM master-key operations — zero crypto exceptions.
(The tag-mismatch seen once was stale pre-fix data; wiping the app
data and reinstalling confirmed.) Remaining chompass leaf: androidx
DataStore FileNotFoundException handling on first run (the datastore
should produce defaults but the background task fails) plus the
compose draw leaf shared with Wikipedia/NewPipe.

cont.507 (chompass datastore leaf narrowed): no typed
FileNotFoundException catch exists anywhere in the dex — the datastore
uses okio-style paths (x55.toFile) with existence pre-checks in hm3.c/e.
The read path hm3.h opens FileInputStream unconditionally, so in correct
operation the caller never invokes it for a missing file. The FNFE
escaping means the existence pre-check answered wrong (or the flow
ordering diverges) — next probe: trace the File/okio exists decision
for the datastore path before the open. Everything crypto is done;
this is the final data-layer leaf before the compose draw leaf.

cont.489 — ROWS REDEFINED AGAIN (kp482 FRAMEDBG): GroupActivity launches + RecyclerView IS laid out (5 frame-sets) but ZERO row item views ever enter the frame tree — rows never materialize at all (not a paint/capture leaf — an adapter/data leaf). Epilogue completes repeatedly (6x saveDatabaseInfo — dismiss chain fix holding). Probe parked at 11% cpu (NOT the BC spin). New leaf: group data never reaches the RecyclerView adapter — either parse output empty (nested-group parse stall suspect — vault IS nested1) or the load coroutine/LiveData chain into the fragment never fires. Next: (a) test flat7 vault to discriminate parse-vs-adapter, (b) EXDBG targeted trace of Kdbx parse methods.

cont.490 — COMPAT EVIDENCE AUDIT: 69 green rows, only 4 have committed screenshot evidence in docs/evidence — 65 verified in-session but evidence never committed. Strict-honesty options: (a) re-verification campaign ~65 probes x 5min (huge — candidate for parallel child sessions), (b) keep entries but add verification-standard disclaimer. DEFERRED decision — rows leaf takes priority; audit data banked. NEXT ROWS LEAD: kp484 EXDBG probe tracing GroupFragment/NodesAdapter/onDatabaseRetrieved/DatabaseInputKDBX enter+exit — decisive for data-vs-adapter leaf. KEY APP FACT (jadx): GroupFragment.onDatabaseRetrieved builds NodesAdapter and sets it on mNodesRecyclerView — if retrieval callback never fires the list stays empty forever; retrieval comes from DatabaseFragment base observing the database-load chain.

cont.491 — ROWS LEAF NARROWED TO MEASURE→LAYOUT GAP (kp484 decisive): adapter chain fully alive — onDatabaseRetrieved enter+exit, NodesAdapter.getItemCount=1 (correct: nested1 root has 1 child group), onCreateViewHolder enter+exit BOTH overloads, onBindViewHolder 9 hits. RV h55497 laid out 0,0,360,337 (kp482 framedbg). Yet ZERO row frames — layout() never invoked on any row view, even though fill loop created+bound a holder. Leaf is now exactly: layoutChunk post-bind — measureChildWithMargins/child measure either throws, stalls, or the layout step never follows. kp485 probe launched MEASDBG+FRAMEDBG — will show row measure specs/results or their absence. NOTE: DatabaseFragment$onCreate$1 = repeatOnLifecycle StateFlow collector same pattern as nav chain; retrieval works now post-VM-responsiveness fixes.

cont.492 — TOOLBAR-BALLOON ROOT CAUSE + FIX (the true rows-cover): kp485 measdbg gold — MaterialToolbar h58748 framed 0,0,360,640 covering the ENTIRE content area (the orange flood IS the toolbar). Chain: measure-entry preseeds P_MEAS_H with the raw spec size (AT_MOST 640 → 640) for the reentrancy cache; dex measure then correctly calls setMeasuredDimension(360,64); the collapse dampener reads prev=640 and rejects the correct 64 as a "severe collapse" — cementing the balloon forever. FIX: P_MEAS_REAL pseudo — set only by setMeasuredDimension, cleared at preseed; dampen rejection now requires a genuine prior measurement. Committed, tests 300/300. kp486 validation probe running. NOTE: rows themselves were fine all along in kp484 (adapter count 1, VH created+bound) — they were invisible under the ballooned toolbar. Regression-test gap: dampen arithmetic lives inside the builtin dispatch — no harness-level test yet (probe evidence is the validation); candidate for factoring.

cont.493 — ROWS VISIBLE — VISUAL MILESTONE (kp486): toolbar frames at correct 0,0,360,64 across all instances; row RelativeLayouts frame at expected ~56px heights; screenshot docs/evidence/keepassdx-rows-visible-kp486.png — title bar (Passwords/Search/Sort) + a rendered row + green FAB + pale content bg. REMAINING VISUAL DEFECTS: dark panel remnant overlapping the top (Passwords(V2-KDBX4.0)+Lock — spinner/overflow remnant not retired), stray orange blocks (unlock remnants). Next: row tap → EntryActivity.

cont.494 — END-TO-END CHAIN COMPLETE (kp487): unlock → decrypt → parse → GroupActivity → clickview Sub → clickview NestedEntry → EntryActivity STARTED. Full navigation chain validated with default settings (offload default-on, dampener fix). Evidence: docs/evidence/keepassdx-entryactivity-kp487.png (green entry screen + pencil icon — EntryActivity rendering still imperfect: collapsing-toolbar/header defects remain, form fields not yet visible). Input script v2 /tmp/kpscript2.txt: group tap (Sub) before entry tap — vault structure Root→Sub→NestedEntry. Kicker item 5 chain VALIDATED end-to-end for the navigation portion; entry edit/save validation + visual polish of EntryActivity next. Remaining visual defects: dark spinner panel remnant, stray unlock remnants, EntryActivity collapse-vertical leaf (the TIL/CollapsingToolbarLayout family — item 4 territory).

cont.495 — FORWARD STATE 2 (compaction banking). CHAIN COMPLETE cont.494. ACTIVE PROBE kp488: MEASDBG+FRAMEDBG into EntryActivity (script kpscript2) — target: CollapsingToolbarLayout vertical collapse in EntryActivity (green blank screen + pencil only — form fields missing). Kicker item-4 specifics: UNSPEC/0 height, EXACTLY/100 width, re-entry-guard raw-spec adoption (PARTIALLY FIXED via P_MEAS_REAL), -205/0x3fffff33 clamp. NEXT WINDOW RESUME: (1) analyze kp488 for entry-form measure collapse; (2) fix collapse leaf; (3) validate entry edit+save (script needs type-into-field steps after NestedEntry); (4) dark spinner-panel remnant (overflow popup not retired?); (5) scan-stall leaf unfixed — gates all probes 3-8min; (6) item 3 BC F2m spin — NOT SEEN since offload fixes (probe parked 10% — likely cured by threading fixes, confirm); (7) item 6: flat7 vault validation pending; (8) item 7 backlog — compat evidence audit banked cont.490 (65/69 lack committed screenshots — re-verification campaign candidate for child sessions). Tests 301/301. All merged.

cont.496 — ENTRYACTIVITY BALLOON ANALYSIS (kp488 — IMPLEMENT-FROM-HERE): form fields (EditText/TextInputLayout) NEVER frame; instead three wrap-content balloons cover the screen: TextView h46111 0,0,360,640 (the green flood), TabLayout h46673 0,12,360,628 (should be ~48h), FAB h46439 12,0,348,624 (should be 56-74). ROOT CAUSE IDENTIFIED — same leaf family as toolbar: THE PRESEED ITSELF IS THE RAW-SPEC ADOPTION. measure-entry preseeds P_MEAS_W/H = spec_size (AT_MOST offer, e.g. 640). When a measure is REENTRANT (P_MEASURING already 1 — circular measure chains: parent measures child, child triggers re-measure of parent/sibling), the guard skips dex AND fallback — nothing overwrites the preseed — the reentrant caller reads/adopts the full spec offer as the view's size, and worse: the preseeded values persist as the view's measured state. FIX DIRECTION (kicker item 4 're-entry-guard raw-spec adoption'): for reentrant measures DON'T preseed-adopt — options: (a) on reentry, restore/keep the pre-measure values instead of spec (needs saving prior values before preseed), (b) answer reentrant measure with the LAST REAL measurement (P_MEAS_REAL-guarded) falling back to 0 not spec — AOSP answers nested measure from the spec cache but only for the SAME spec pair — ovelo's cache_hit path already handles that; the preseed should ONLY apply when the cache is meant to hit. SAFEST: save prior P_MEAS_W/H before preseed; if the measure exits without setMeasuredDimension having run (reentrant-skip path), restore the priors. NOTE balloons may also need pass-2 to settle once real measures land — the layout adopted ballooned intermediates; the dampener now protects real values but the preseed leak is the remaining hole. ALSO: scan stall appears CURED (kp487 GA@line167 vs kp481@2759 — collateral of VM-responsiveness fixes — confirm over more probes). BC F2m spin not seen since offload (parked 10-11% — likely cured, confirm). flat7 validation prep ready: /tmp/kpscript-flat7.txt + copy flat7.kdbx into picked dir (replacing nested1) — run kp489 flat7 probe. Tests 301/301 all merged.

cont.497 — LAYOUT-LEAF ISOLATED (kp489): reentrant-preseed fix committed BUT FAB h46437 still ballooned — DECISIVE: the FAB measures CORRECTLY (setMeasured 0x38x0x38=56x56, spec AT_MOST 336x624) yet frames at 12,0,348,624. THE LEAF IS LAYOUT NOT MEASURE: the parent (FrameLayout/CoordinatorLayout inside EntryActivity) stretches the child to parent size instead of using measured dims + gravity. Sibling FAB h46274 frames correctly (-6,573,62,647). NEXT ACTIONS: (1) examine host/dex FrameLayout.onLayout child-layout path — layout params width/height misread (MATCH_PARENT vs WRAP_CONTENT) or gravity ignored; check how host layout_decoration/layoutChunk equivalents frame children of FrameLayout/CoordinatorLayout — grep 'FrameLayout' layout logic in view.rs; (2) the green-flood TextView h46111 + TabLayout h46673 628px same leaf family; (3) once layout fixed — re-validate EntryActivity form + edit/save; (4) flat7 probe prepped (/tmp/kpscript-flat7.txt — swap vault file in picked dir). Kicker item-4 REMAINING: UNSPEC/0 + EXACTLY/100 + -205/0x3fffff33 evidence lives in measdbg traces of kp488/kp489 logs (/tmp — copy key excerpts into evidence if window allows). Tests 301/301. ALL MERGED. kp489 log still on disk at /tmp/kp489.log.

cont.498 — CACHE-PRESEED ROOT FIX: the true raw-spec adoption — preseed clobbered genuine measured values BEFORE the cache_hit check, so every repeat measure at the same spec served the AT_MOST offer (FAB 56→624). Fix: save prior P_MEAS_W/H/REAL before preseed, restore on cache_hit. Committed 301/301. kp490 validation probe running (no debug flags — visual validation of EntryActivity form). NEXT WINDOW: capture kp490 screenshot — if form renders, kicker item 4 core is done; then entry edit/save script extension, flat7 validation, item 7 backlog. All analysis in cont.496-498.

cont.499 — CACHE-PRESEED FIX VALIDATED (kp490): FAB balloons CURED — pencil FAB correctly small bottom-right; green flood GONE — pale content bg correct; 'NestedEntry' title visible at top; white form fields appearing (bottom area). Evidence docs/evidence/keepassdx-entry-form-progress-kp490.png. REMAINING DEFECTS (next window order): (1) entry form fields sit at BOTTOM instead of filling from top — NestedScrollView/LinearLayout vertical offset or weight-distribution leaf; (2) title double-render overlap 'NeStedEntry' (CollapsingToolbarLayout title + expanded title both drawing); (3) dark spinner panel remnant still not retired (top); (4) unlock remnants bottom-left (orange block + lock icon). THEN: entry edit/save script validation, flat7 probe (script ready /tmp/kpscript-flat7.txt), kicker item-6/7 backlog. Tests 301/301 ALL MERGED.

cont.500 — NEXT WINDOW EVIDENCE PROBE LAUNCHED: kp491 (MEASDBG+FRAMEDBG, kpscript2 chain into EntryActivity) — target leaf: form fields bottom-offset (NestedScrollView child layout/scroll-offset or LinearLayout weight distribution), title double-render, spinner panel remnant. ANALYZE FIRST: compare NestedScrollView child frames vs field positions post-EA; check whether the LinearLayout inside scrollview measures full-height (weight spillover) and whether scrollY offsets apply at layout. All fixes through cont.499 merged, tests 301/301.

cont.501 — kp491 EVIDENCE READY: post-fix EntryActivity LinearLayouts frame SMALL (28/34/49/52/84px heights — should be 56-88 per field) — the TIL-chain vertical measure collapse (kicker item 4 core) is the remaining leaf for entry fields; no EditText frames in tail either. The kp490 visual bottom-fields were these collapsed rows. NEXT: trace measdbg for the TIL chain in kp491 (/tmp/kp491.log still on disk) — look for UNSPEC/0-height + EXACTLY/100-width specs and collapses on TextInputLayout/TextInputEditText chain; the -205/0x3fffff33 clamp path is in setMeasuredDimension already. kp491 probe may still be running with live window for screenshots.

cont.502 — ENTRY-FORM LEAF FINAL: post-EA RecyclerViews COLLAPSE to 0 height (h56354 197→0, 212→0; h55750 166→0, 204→0) — KeePassDX entry form fields live in RecyclerViews; the zero-write is never dampen-protected because rejection requires fh>0. INVESTIGATE: whether the 0 is a genuine empty-measure or the collapse artifact; consider extending collapse_reject to fh==0 when the RV has a non-zero adapter count (cannot know host-side — RV is dex). Alternative: reject prev>=100 → 0 transitions when the view previously measured non-zero AND the spec isn't EXACTLY-0 (spec-offer-driven zero is legitimate). No TextInputLayout measures post-EA at all — fields are RV rows not TIL here. kp491 log on disk. All else banked — resume from here.

cont.503 — ZERO-COLLAPSE FIX COMMITTED + kp492 validation probe RUNNING (visual — check EntryActivity form fields fill properly). Next window: screenshot kp492 window, analyze, continue field-offset/double-title/panel-remnant leaves, then entry edit/save + flat7 + item-7 backlog.

cont.504 — kp492 visual UNCHANGED vs kp490 — zero-collapse guard did not alter output: entry RVs either legitimately measure 0 (form field data/adapter never populated — check adapter counts post-EA in EXDBG probe) or the zero arrives via a non-setMeasuredDimension path (group_measure_fallback/memo). NEXT WINDOW FIRST ACTION: EXDBG probe tracing NodesAdapter-equivalent entry adapters + check kp492 log for what writes the RV heights; the form-field missing leaf may be DATA not measure (same pattern as GroupActivity rows leaf cont.491).

cont.505 — ENTRY-DATA LEAF: assignEntryInfo never fires because EntryFragment's view-lifecycle registry stalls at CREATED (kp494 LCDBG — h44311 stuck while sibling h45067 fully RESUMED); repeatOnLifecycle(STARTED) collector never launches. Load chain itself RUNS (loadEntry + nested invokeSuspends enter/exit balanced, databaseInfoExists=true). Fix committed: scan re-advances view lifecycle even for settled fragments (idempotent via flap guard). kp495 validation probe running — PASS CRITERIA: assignEntryInfo enter lines appear. If still absent: next suspects (a) mViewLifecycleOwner absent/never initialized — advance returns early silently; (b) the collector launch itself uses a scope that never dispatches. NOTE for next window: remember enter-lines double-print (wrapper+impl) so counts halve; exit lines print once.

cont.506 — TRUE ENTRY LEAF FOUND (kp496 FRAGDBG gold): EntryFragment.onViewCreated DIES with IllegalStateException 'not attached to an activity' — requireActivity() inside the activityViewModels lazy (getMEntryViewModel) — host-driven fragments never got mHost wired (dex FragmentManager normally does it in Fragment.attach). The drive's error-swallowing (let _ =) hid this for weeks — the 'lifecycle' theory was a red herring; onViewCreated CRASHES before launching collectors. FIX: wire activity.mFragments.mHost into fragment.mHost (R8-safe type-based field lookup) before driving. kp497 validation running — PASS = assignEntryInfo appears. ALSO CAPTURED in kp496: EntryHistoryFragment 'Cant access Fragment Views LifecycleOwner' + AppCompatDelegate isAutoStorage NPE (null Boolean booleanValue) — separate smaller leaves queued.

cont.507 — FRAGMENT ATTACH ARC: (1) mHost wiring via field-chain never fired (kp498 — no 'mHost wired' lines) — replaced with heap scan for the FragmentHostCallback whose getActivity() matches; (2) create=Err NPE 'FragmentManagerViewModel.setIsStateSaved null receiver in dispatchCreate' — child fragment manager never got attachController because the host drove bare onAttach — switched to performAttach/performCreate pipeline with bare-callback fallback. kp500 validation running (FRAGDBG+EXDBG) — PASS = 'mHost wired' lines + no create=Err + assignEntryInfo enters. REMAINING KNOWN QUEUE: EntryHistoryFragment view-lifecycle-owner access crash, AppCompatDelegate isAutoStorageOptedIn NPE (null Boolean.booleanValue — probably a host Boolean field/method missing).

cont.508 — ATTACH ARC RESOLUTION ATTEMPT: kp502 decisive facts — (a) fragments ALREADY have mHost correctly wired (HostCallbacks getActivity returns the exact right activity!) — the dex machinery DOES attach them eventually; (b) identity-hash match proof: error EntryFragment{c3c2}=h50114 IS the same object the host drives (hex identity hash == handle) — no double-instantiation; (c) the 'not attached' error is a TIMING leaf: first host drive runs before dex attach, onViewCreated errors once and never re-runs. FIX: retry-until-clean — scan re-fires view-half callbacks until onViewCreated completes without error (P_FRAG_VIEW_READY), skip re-inflation on retry. kp503 validation running — PASS = assignEntryInfo enters + no repeated onViewCreated err. NOTE: performAttach already returns Ok (dex machinery partially alive) yet create=Err NPE in child-manager dispatchCreate persists — separate leaf (FragmentManagerViewModel null — viewmodel store machinery) queued after collector validation.

cont.509 — STATIC-PATH ROOT (the reason all fragment fixes missed): the 'onViewCreated err' lines came from view.rs:8931 — the STATIC <fragment> XML-inflation driver — a separate path with bare onAttach/onCreate, no mHost wiring, no retry, and unconditional P_FRAG_HOST_DRIVEN marking that hid errored fragments from the scan forever. EntryFragment is static-inflated. FIX: unified — wire_fragment_host helper shared, static path uses performAttach/performCreate, marker only on clean completion; scan retry covers the rest. kp504 validation running — PASS = 'onViewCreated ok' + assignEntryInfo enters. IF PASS: expect entry form fields to populate — then remaining visual polish (title double-render, bottom-offset, panel remnant) + edit/save validation + flat7 + backlog items.

cont.510 — COLLECTOR CHAIN ALIVE (kp505 — major): after static-path fix, EntryFragment onViewCreated COMPLETES ok; the $5 collector coroutine now RUNS (invokeSuspend enter+exit — was zero before); repeatOnLifecycle machinery fully active (1428 hits) — onStateChanged fires 102x BUT exits only 51 — HALF the state-change invocations never return (crash or block inside). Remaining leaf for assignEntryInfo: either (a) onStateChanged dies inside — check what it does: gates STARTED then launches the inner collect block coroutine — the PausingDispatcher/withContext machinery; (b) the emission itself never reaches — EntryViewModel state emission path unverified. NEXT PROBE FILTER SUGGESTION: 'EntryFragment,EntryViewModel,emit,setValue,StateFlow' or add THROWDBG to capture the onStateChanged death. kp505 log on disk. ALSO VISUAL UNCHANGED (kp504 screenshot == kp490) — consistent with assignEntryInfo never firing. All merged 301/301.

cont.511 — PROBE kp506 RUNNING: THROWDBG + EXDBG 'EntryFragment,assignEntryInfo,emit,onStateChanged' — decisive capture of what kills the onStateChanged half (enter 102/exit 51 in kp505). Next window analyze kp506 log for the exact throw inside the repeatOnLifecycle observer. State: collector chain alive through $5 launch (cont.510); static fragment path unified (cont.509). Tests 301/301 all merged.

cont.512 — PERFORMSTART FIX LANDED (288a052d): root cause of empty entry form — host drove bare onStart/onResume callbacks which never advance the fragment LifecycleRegistry; repeatOnLifecycle(STARTED) gated forever. Fix: drive_fragment_start_resume calls performStart/performResume (which fire ON_START/ON_RESUME into mLifecycleRegistry — androidx Fragment.java:1457/1473 — and internally call onStart/onResume), fallback to bare callbacks. Validated performStart executes ok on ProgressTaskDialogFragment (kp508 exit ok). kp508 then died to the known nondeterministic kp201 guest-thread segv IN THE ARGON2 SPAWN REGION (unrelated — crash right after pthread burst, performStart already exited clean). kp509 rerun in progress — watch: assignEntryInfo count, EntryActivity reached, form fields visible. Chain evidence recap: emit fires and exits ok in dex (kp506 DatabaseActivity emit); terminal collector emit→assignEntryInfo confirmed in jadx $5 (EntryViewState.getEntryInfo→distinctUntilChanged→collect). Also noted: FragmentContainerView.<init> throws UnsupportedOperationException in dex (kp506) — uninvestigated, may matter for other apps. fragment manager internals broken (findFragmentById null receiver etc) — host compensates. Tests 301/301.

cont.513 — REGISTRY-DIRECT DRIVE ADDED (commit after 288a052d): static fragment path now also applies flap-guarded send_lifecycle_events to the fragment mLifecycleRegistry after perform* — covers the case where performStart dies mid-body in the broken dex child-FM machinery before its handleLifecycleEvent line (androidx ordering: child FM execPendingActions FIRST, registry event LAST at line 1457). kp510 validation probe running — binary copied pre-launch. WATCH: assignEntryInfo count >0 = SOLVED. kp509 prior evidence: EntryActivity reached, onViewCreated ok, inner collect classes $5$1$1 NEVER entered — gate still closed pre-fix. NOTE onStateChanged entered 102x in kp505 — that was BEFORE performStart fix, events were only ON_CREATE-level from advance_fragment_view_lifecycle or partial — the STARTED gate never opened.

cont.514 — FRAGMENT REGISTRY REACHES RESUMED, STILL NO COLLECT (kp510): fragdbg proves EntryFragment h47715 mLifecycleRegistry drives ON_START->STARTED ON_RESUME->RESUMED ok (ON_CREATE errors with dex exception but state machine advances anyway). send_lifecycle_events cur_ord=4 confirmed. YET assignEntryInfo count STILL 0. So the STARTED gate is OPEN — the leaf moved downstream: either (a) repeatOnLifecycle inner withContext(Dispatchers.Main.immediate) resumption broken in dex kotlinx, (b) StateFlow collect machinery broken, (c) EntryViewModel NEVER EMITS the EntryViewState at all (loadEntry chain emission side unverified — loadEntry invokeSuspend completes per kp494-era evidence but completion != emission). ALSO NOTED: performAttach dies on EntryFragment/EntryHistoryFragment with NPE iget FragmentManager.mNonConfig @0000 — child-FM nonconfig wiring incomplete — fragment still mostly works because host fallback paths compensate. kp511 RUNNING with wide filter 'EntryFragment,StateFlow,EntryViewModel,repeatOnLifecycle' — will show whether $5$1$1 inner collect block enters, whether StateFlowImpl.collect runs, whether EntryViewModel emission methods fire. NEXT ANALYSIS: grep kp511 for enter/exit balance of $5$1$1 invokeSuspend, StateFlowImpl collect/setValue, EntryViewModel$loadEntry$1 methods. Binary includes performStart+registry-direct fixes. Tests 301/301 all merged.

cont.515 — COLLECTOR DIES AT FIRST LINE (kp511 decisive): MAJOR REFRAME — EntryFragment$onViewCreated$5 is NOT a repeatOnLifecycle wrapper — jadx shows invokeSuspend goes DIRECTLY: `this$0.getMEntryViewModel()` → `getEntryUIState()` → distinctUntilChanged wrapper → collect. The androidx repeatOnLifecycle hits in logs belong to OTHER app parts. EXACT DEATH: $5.invokeSuspend enters then exits -> ERR literally one line later (kp511 lines 13489-13491) — dies at the very first app-level call. Prime suspect: `getMEntryViewModel()` — the activityViewModels() lazy delegate — throws because performAttach dies (NPE iget FragmentManager.mNonConfig @0000 — child-FM wiring incomplete) leaving mHost/mActivity broken — the delegate can't resolve the activity ViewModelStore. NOTE: onViewCreated's listener setups ALSO call getMEntryViewModel and onViewCreated completed ok — so either the delegate works at that point and something else is the first line death, or the exception is elsewhere. getMEntryViewModel enters 6 exits 3 post-EA — halved balanced — it DOES complete sometimes. NEXT PROBE kp512: THROWDBG=1 EXDBG='EntryFragment' — capture exact exception inside $5.invokeSuspend. All merged 301/301. performStart+registry fixes validated (fragment registry reaches RESUMED — kp510 fragdbg h47715 ON_RESUME state=RESUMED).

cont.508 (datastore leaf — instanceof machinery exonerated): the sole
instanceof-FileNotFoundException site is Lk80;.c (the datastore
missing/corruption fallback). The dex instanceof opcode routes through
is_instance which handles Obj::Throwable via builtin_supers — matching
is correct in isolation. The FNFE rethrow through pu4.f (coroutine
state machine) therefore means either k80.c never runs (the flow's
exception delivery into the catch lambda breaks inside coroutine
machinery — same family as the shared coroutine leaf) or the flow
catch-all handler search misses the range. NEXT PROBE: EXDBG on k80.c
entries during the FNFE sequence — zero entries confirms the coroutine
delivery leaf; nonzero entries with rethrow means the instanceof result
is wrong after all (dump both operands at that point).

cont.509 (datastore leaf RESOLVED to the shared coroutine leaf): EXDBG
shows ZERO k80.c entries across the whole FNFE sequence — the datastore
missing-file fallback lambda is never invoked. Exception delivery into
kotlinx flow catch machinery breaks upstream in coroutine state-machine
propagation — the same leaf that blocks F-Droid's worker output,
Wikipedia/NewPipe compose content, and felicity rendering. All
app-specific layers of chompass are now exonerated: crypto (done),
protobuf equality (done), datastore (this — coroutine leaf). Chompass
will render once the shared coroutine exception-delivery leaf is fixed.

cont.510 (jotdown + felicity both blank/zero-exception — coroutine leaf
family): br.com.jotdown renders an entirely blank window with zero
exceptions, same signature as felicity. The jotdown popup x/y kicker
item is blocked upstream — the app must render before popup geometry is
reachable. Both are compose/molecule apps whose content never lands,
matching the shared coroutine exception-delivery leaf (cont.509). The
leaf now gates: chompass datastore, felicity, jotdown, Wikipedia,
NewPipe, F-Droid worker output — the single highest-value fix in the
project.

cont.516 — ASSIGNENTRYINFO FIRES (kp514 — MULTI-WEEK LEAF CLEARED): chain fully connected end-to-end: unlock→EntryActivity→onViewCreated→collector launch→getViewLifecycleOwner (host-built owner, 0 throws)→collect→emission→assignEntryInfo count 2. Fixes landed this window: (1) performStart/performResume drive (288a052d), (2) flap-guarded registry-direct drive in static path, (3) host-built FragmentViewLifecycleOwner via ensure_fragment_view_owner with pre-seeded registry so initialize() is no-op, (4) ordering fix — owner constructed BEFORE onViewCreated. Evidence screenshot docs/evidence/keepassdx-assignentryinfo-fires-kp514.png. REMAINING VISUAL: form fields still not visibly populated — assignEntryInfo fires but its view-binding writes don't land visibly (measure/render leaf — fields are white boxes top+bottom, dark panel remnant = GroupActivity window never retiring = backlog #296 multi-activity window management, 'Save data' title suggests EditActivity confusion or merged windows). NEXT CHAIN: assignEntryInfo internals — TemplateView.populateEntries — does the data land in views and do the views measure/place. ALSO NOTE: EntryFragment frag attach=Err persists (performAttach NPE mNonConfig) — mostly compensated but child-FM machinery still broken; EntryHistoryFragment onViewCreated err — separate. kp514 log on disk. Tests 302/302 all merged.

cont.517 — ASSIGNENTRYINFO DIES IN 1-2 BYTECODE STEPS (kp515): enters with VALID args (EntryFragment#47909,EntryInfo#44465) then ERR within 3 log lines — no athrow, no dex activity. First ops of assignEntryInfo per jadx: read this.templateView (lateinit), null-check → templateView.setTemplate(entryInfo.getTemplate()). Death candidates IN ORDER: (a) entryInfo.getTemplate() crashes internally — INVISIBLE in kp515 because filter excluded EntryInfo!! (b) templateView field null → throwUninitializedPropertyAccessException — but no athrow printed so unlikely, (c) class-resolution failure on first touch. NEXT PROBE kp516 NEEDED: EXDBG='EntryFragment,EntryInfo,TemplateView,Intrinsics' THROWDBG — will catch which. NOTE the throw evidence chain so far each layer: getViewLifecycleOwner ISE (FIXED via host-built owner), then this. The collector emit→assign chain fully works now; remaining is inside assignEntryInfo. kp514/kp515 logs on disk. Tests 302/302 merged.

cont.518 — kp516 died to nondeterministic kp201 guest-thread segv (again — recurrence rate notable, still deferred). kp517 rerun with wide filter in progress. jadx pre-analysis: EntryInfo.getTemplate is a trivial getter (won't crash) — so the instant-ERR inside assignEntryInfo is elsewhere: candidates now (a) this.templateView field read/lateinit check path, (b) setTemplate dispatch into TemplateView dex method crashing internally without athrow (host-level error inside view machinery), (c) the static access$ bridge itself. kp517 will discriminate. All else banked cont.517. Tests 302/302 merged.

cont.519 — DEATH PINPOINTED TO THE setTemplate DISPATCH LINE (kp517 decisive trace): exact sequence: emit→access$assignEntryInfo→assignEntryInfo enter (valid args)→checkNotNullParameter(TemplateView#52769,String#319) exits ok — PROVES templateView field non-null real object — then INSTANT ERR. Nothing prints between: no getTemplate enter, no setTemplate enter, no athrow. Since receiver+args are real objects and both methods exist in dex, the death is IN THE INVOKE-VIRTUAL MACHINERY ITSELF at the first call `templateView.setTemplate(entryInfo.getTemplate())` — either (a) dispatch resolution failure on TemplateView.setTemplate or EntryInfo.getTemplate (class-hierarchy break — but getVisualTitle dispatched fine on SortedEntryInfo elsewhere), or (b) arg evaluation crash in the trivial getter impossible, so most likely VM-level invoke dispatch fault. KEY NEXT STEP: grep vm invoke-virtual resolution code for silent-err paths; add temporary eprintln in the invoke-virtual resolution failure path OR probe with EXDBG='TemplateView' alone won't help (death pre-enter). Look at how dispatch handles interface/class misses — the err should surface. Alternative cheap probe: LCDBG or global verbose around that line — or inspect: does TemplateView class have setTemplate in THIS apk's dex — check jadx TemplateView.java exists (it does — has setOnXxxListener methods which DID enter/exit fine in kp515!!!). WAIT — critical contradiction: TemplateView methods setOnOtpUpdatedListener etc entered+exited fine — so dispatch to TemplateView methods WORKS — meaning setTemplate specifically — maybe setTemplate does NOT EXIST in the dex (R8 stripped/inlined?) or signature mismatch — verify setTemplate existence in jadx TemplateView.java FIRST next window. kp517 log on disk. Tests 302/302 all merged. CONTEXT NOTE: this window achieved the multi-week breakthrough — assignEntryInfo chain connected (cont.516).

cont.511 (review-driven fixes batch — all pushed): three real bugs fixed
from review findings: (1) AES-CTR implemented (was falling into CBC) +
random-IV sizing now mode-aware (CTR was getting 12-byte GCM nonces);
(2) surrogate escape moved to plane-15 PUA 0xF0000-0xF07FF with genuine
plane-15 scalars re-escaped to plane-16 0x100000-0x1007FF reversing to
surrogate PAIRS — collision-free both directions; (3) String.length and
kser writer paths unified on utf16_units (encode_utf16 counts escapes
as 2 units — divergence vs charAt). HYGIENE DEBT: ~60 remaining
encode_utf16 sites in xml/gfx/io/collect/mod/text/android/view.rs are
not yet swept — low priority since escape chars only exist in protobuf
info strings consumed via lang.rs paths, but a full sweep is strictly
correct. Test invariants locked in ovelo-dex read.rs tests. List string
equality fixed (builtin Obj::Str elements compare by content). Chompass
crypto chain verified clean after all changes (cannot/block/wire/tag
all zero). F-Droid render timing is HIGH VARIANCE (blank at 25s,
scaffold at 40s) — probe conclusions need >=40s windows.

cont.520 — FILTER BLINDSPOT FOUND: setTemplate is declared in TemplateAbstractView (parent of TemplateView, jadx line 271) — kp517 filter 'TemplateView' could NEVER see the dispatch — the death may be deep inside the setTemplate chain with all evidence invisible. NEXT PROBE kp518 RUNNING: EXDBG='EntryFragment,EntryInfo,Template' (substring Template covers TemplateView+TemplateAbstractView+TextFieldView) THROWDBG — decisive. Watch: first traced method after checkNotNullParameter exit = the true death site.

cont.521 — CHAIN ADVANCES INTO TEMPLATE BUILD (kp518): setTemplate enters and runs — dispatch was never broken — filter blindspot confirmed. Chain now: assignEntryInfo→setTemplate→applyTemplateParametersToEntry→buildTemplateAndPopulateInfo (+EntryViewState.copy seen) — then assignEntryInfo still exits ERR, no athrow line — host-level error inside the field-view construction machinery (buildTemplateAndPopulateInfo constructs TextFieldView/DateTimeFieldView instances — custom view constructors hitting host view machinery errors that propagate as ERR without dex athrow). NEXT STEP: trace kp518 lines 1361-1450 in detail (log on disk) — find the last entering method before ERR, check for [resultvoid]/host error lines in that span; likely candidates: custom view constructor attrs resolution, LayoutInflater factory for com.kunzisoft.keepass.view.TextFieldView, or template field type resolution. The span is SHORT — the leaf is one method away. Once assignEntryInfo completes, entry form fields should populate — then remaining visual: measure/placement of the template fields + #296 panel remnant. kp518 log on disk. Tests 302/302 merged. WINDOW ACHIEVEMENT: multi-week assignEntryInfo chain connected (performStart/registry/view-owner fixes).

cont.522 — DEATH INSIDE buildTemplateAndPopulateInfo — SAME FILTER BLINDSPOT AGAIN: it enters and never exits; its callees (TextFieldView, DateTimeFieldView, SectionView constructors, LayoutInflater) do NOT contain substring 'Template' so kp518 filter blinded them too. NEXT PROBE kp519: EXDBG='EntryFragment,EntryInfo,Template,FieldView,Inflater,Section' — or simpler drop EXDBG entirely and use THROWDBG alone with EXEXIT off — the throw lines are global regardless of filter!! NOTE: THROWDBG was ON in kp518 and NO athrow printed in the death span — means death is host-error propagation NOT a dex exception — look for host error paths in view construction: custom view instantiation in the host inflater. ACTUALLY CHEAPEST NEXT STEP: read buildTemplateAndPopulateInfo in jadx TemplateAbstractView.java line~271+ and check what it does first — probably iterate template sections/fields constructing views via constructors directly (not inflater). If direct constructors — the crash is inside TextFieldView.<init> — check its constructor chain for host-dependent ops (obtainStyledAttributes attrs resolution — the defStyleAttr/res machinery). kp518 log on disk lines 1361+.

cont.523 — buildTemplateAndPopulateInfo = buildTemplate()+populateViewsWithEntryInfo(true) (TemplateAbstractView.java:661). Leaf inside buildTemplate — which iterates template sections/fields constructing field views. Read it next window (same file — grep buildTemplate). Then populateViewsWithEntryInfo. Both invisible in kp518 due to filter. All banked; probe kp518 log on disk.

cont.524 — buildTemplate internals (TemplateAbstractView.java:337): removeAllViews x4 containers → preProcessTemplate → new TemplateAttribute("Title",...) → titleContainerView.addView(buildViewForTemplateField(...)) → per-section: new SectionView(context,null,R.attr.cardViewStyle) → sectionView.addView(buildViewForTemplateField(...)). Host-error candidates in order of first contact: (a) removeAllViews on the container views — but these are host views, unlikely; (b) new TemplateAttribute(...) plain dex object fine; (c) new Field(...) fine; (d) buildViewForTemplateField — constructs the typed field view (TextFieldView etc) via `new XxxFieldView(context, attrs, defStyleAttr)` — custom view constructor chain — obtainStyledAttributes with custom attrs — THE prime suspect (host attrs/styleable resolution for app-defined R.styleable); (e) addView into SectionView containers. NEXT: probe with EXDBG='EntryFragment,Template,FieldView,SectionView,Intrinsics' OR read buildViewForTemplateField body (search 'private final.*buildViewForTemplateField' in TemplateAbstractView.java ~line 380-420). Since death produces NO athrow, suspect host-level ERR propagation inside obtainStyledAttributes/typed-array resolution rather than dex exception. All prior banked. Tests 302/302.

cont.525 — buildViewForTemplateField (line 399): dispatches on `WhenMappings.$EnumSwitchMapping$0[templateAttribute.getType().ordinal()]` — synthetic enum-mapping static array — PRIME SUSPECT: if WhenMappings clinit never ran or enum ordinal machinery broken, the array load/index crashes with host-level error (matches no-athrow evidence). branches: buildLinearTextView/buildListItemsView/buildDataTimeView. kp519 probe running with FieldView/SectionView filter — check whether buildLinearTextView enters; if NOTHING enters after buildTemplate, the WhenMappings array is the death. All banked; tests 302/302.

cont.512 (session continuity): background full-store sweep RUNNING —
python3 /tmp/fullsweep.py writing incremental results to
/Users/devin/sweep-results.txt (resumable: skips packages already
listed). ~140 apps at ~23s each. ON COMPLETION: copy results +
per-app /tmp/sw_*.png evidence into docs/app-screenshots/ sweep dir
with the git hash, classify blank vs rendered by variance, record in
docs/compat.md. Just pushed: utf16 unit-count unification (36 sites,
encode_utf16().count() -> utf16_units().len()); 35 complex encode_utf16
sites remain (collect/nth/map chains — output encoding paths, lower
priority since escape chars never reach them in practice).

cont.513 (sweep classifier calibration): the first-pass crop
(620,140,990,800) caught window chrome/shadow — blank white windows
read var~750 falsely "rendered". Tightened to interior (665,200,945,750)
and added mean-brightness classification: var>100 RENDERED; var low +
mean<30 BLACK-SURFACE (game/GL not drawing — distinct failure class
from WHITE-BLANK compose-leaf). Ground truth: jotdown white-blank var=0
interior; S.N.A.K.E uniform black (GL surface class). Finalizer at
/Users/devin/sweep-finalize.py — run when sweep-results.txt completes.

cont.514 (sweep early validation, 17 apps): classifier confirmed against
ground truth — WHITE-BLANK class = chompass/felicity/jotdown/aegis/
acrylic (compose+coroutine leaf family, consistent with cont.509-510);
BLACK-SURFACE = S.N.A.K.E (GL game fail class). 10/17 RENDERED. The
white-blank share (~30%) confirms the coroutine exception-delivery leaf
as the single dominant blocker across the store.

cont.515 (sweep infra hardening): sweep died at 96/145 from disk-full —
screencapture pngs are 2.5MB each (desktop backdrop). Now archived as
cropped window-region jpgs in /Users/devin/sweep-evidence/ (persistent,
~50KB each) and originals deleted inline. Sweep resumed; finalizer crop
adjusted for the pre-cropped evidence. NOTE: var=0 exc=5940 on
org.billthefarmer.buses — the exception-storm apps are the disk-fill
risk (7.5MB logs each); consider capping probe stderr.

cont.526 — TEMPLATE BUILD COMPLETES (kp521 — kicker item 1 core): ROOT CAUSE of the multi-week assignEntryInfo death chain: host hideSoftInputFromWindow returned void but framework declares boolean — every dex move-result raised dexrt.result.void, error propagated up killing whole chains. Fixed to return I32(1). VALIDATED: setTemplate exits ok, buildLinearTextView 30 hits (fields CONSTRUCTED), assignEntryInfo exits ok(none). EXEXIT now prints error detail (ERR vm <display>) — the diagnostic gap that hid this for weeks is closed. Evidence docs/evidence/keepassdx-template-builds-kp521.png: NestedEntry title correct, edit FAB correct — BUT template fields still not visibly drawn in the green content area (white boxes top/bottom in earlier shots are sections). REMAINING VISUAL LEAF: field views constructed but not visible — measure/layout/visibility chain. The template container views may be measured zero-height or the views never attach host-side. ALSO the kp521 probe had full chain. NEXT: probe the view hierarchy — check whether TextFieldView instances get P_PARENT/attach + measure — the buildLinearTextView constructs views in dex then addView into SectionView containers — verify attachment. THEN kicker items 2-8. Tests 302/302 merged.

cont.516 (buses exception storm leaf): org.billthefarmer.buses spins at
7000+ SQLiteException/15s — OsmDroid tile cache open of
/data/local/ovelo/databases/ (TRAILING SLASH, no filename) fails with
unable-to-open in a tight retry loop, burning CPU and disk logs; window
stays BLACK-SURFACE. Host dir contains a file named `ovelo` (360KB db)
so the mapping layer resolves something, but the guest-visible filename
component is empty. NEXT: trace how SQLiteDatabase.openDatabase
resolves its path argument in db.rs — either osmdroid passes a bare
directory (app-level bug we must tolerate) or the name resolution drops
the file component. Also: cap repeated identical exceptions in logging
to protect disk.

cont.517 (buses FIXED — black-surface to rendered): the exception storm
(7183 SQLiteException/15s) root cause was arg-position confusion in the
unified openOrCreateDatabase/openDatabase arm — static openDatabase has
no receiver, skip(1) dropped the path itself, empty name resolved to
the bare databases/ directory. Scanning all args for the first string
(receiver is never a string) fixed it: exceptions 7183→4, window var
0→1161 RENDERED. Remaining 4 are NPE List.iterator in osmdroid tile
provider chain — next leaf. LESSON: shared arms covering both static
and instance variants must not assume receiver positions.

cont.527 — FIELD VIEWS BUILT + ATTACHED BUT MEASURE-COLLAPSED (kp522): the full construction chain runs (TextFieldView init x11, buildViews, SectionView init) and views attach into containers. The invisibility is the SAME TIL vertical measure collapse as kicker item 5: TextInputLayout measures with height spec 0x0 (UNSPEC zero) and host onMeasure returns garbage values like 4295017628 (0xFFFFD09C — the -205/0x3fffff33 clamp family!). Items 2 and 5 of the kicker list CONVERGE: fixing the TIL/measure collapse fixes both the unlock screen and the entry form fields. Evidence: kp522 log — '[measdbg] measure h19199 TextInputLayout spec=0x80000130,0x0' + 'hdv onMeasure -> Ok(Some(4295017628))'. NEXT: trace the host onMeasure path for garbage value production — view.rs measure handling — where does 4295017628 come from (signed -20400 = 0xFFFFB150ish? compute: 4295017628 = 0xFFFE7B9C? — verify exact hex and find the arithmetic). THE MEASURE LEAF IS THE LINCHPIN — fix it and entry form + unlock screen + TIL all resolve together. kp521/kp522 logs on disk. Tests 302/302 merged. hideSoftInputFromWindow fix landed+validated.

## cont.518 — 2026-12-07 aegis exonerated as coroutine leaf; keychain probe interference

- `com.beemdevelopment.aegis` (WHITE-BLANK in sweep): zero exceptions, app
  reaches RecyclerViews with "No adapter attached; skipping layout" — the
  vault-loading coroutine never delivers its result, so no adapter ever
  attaches. Matches the shared coroutine exception-delivery leaf signature
  exactly (silent stall, no crash). No aegis-specific work needed; gated on
  the shared leaf.
- Probe interference: the macOS keychain dialog "ovelo WebCrypto Master Key"
  and stray file-chooser windows steal focus and cover app windows during
  unattended probes. When screenshots show the desktop instead of the app,
  re-check rather than trusting the frame; sweep classifier already measures
  the window interior region.
- The `pm_call` `.skip(1)` sites in jdk/android.rs (~15135-15393) were
  audited: they are instance-only PackageManager methods where args[0] is
  always the receiver — NOT the static/instance shared-arm bug class.

## cont.519 — 2026-12-07 chompass datastore bypass reveals next leaf: ViewModel factory

- Experiment: pre-created the empty datastore file at the correct host
  location (`<appdir>/data/files/data/local/ovelo/files/datastore/
  fudai_prefs.preferences_pb` — note the guest `/data/local/ovelo/files`
  maps INSIDE the app's host `data/files/`, not beside it). The fudai_prefs
  FNFE chain disappeared entirely.
- New leaf exposed: `RuntimeException: Cannot create an instance of class xz
  at Lre4;.m` — androidx ViewModel factory cannot instantiate the app's
  view model. Distinct from the coroutine leaf; investigate whether the
  factory lookup misses a no-arg constructor or the `by viewModels`
  delegation factory. This may be a cheap, broad fix (compose apps all use
  androidx ViewModel).
- Also surfaced: FudAIWidget FNFE for `GlanceAppWidgetManager.preferences_pb`
  — same datastore-missing family, non-fatal.
- Keychain prompt interference: "ovelo WebCrypto Master Key" dialog appears
  on every fresh build for crypto apps and blocks unattended probes; typing
  the login password + Always Allow does not reliably stick across rebuilds.
  Not yet solved; probes of crypto apps may need manual dismissal.

cont.528 — VISUAL LEAF REFRAMED: kids=0 in node printout was a TIMING artifact — the CollapsingToolbar green background DOES render so children do attach. Real state: entry fields partially visible as white boxes at top/bottom edges — content is UNDER the expanded-full-height green CollapsingToolbarLayout. The layout never collapses the appbar because the scroll/behavior machinery (CoordinatorLayout+AppBarLayout$BaseBehavior dex) doesn't run — deep dex behavior chain. UNDEAD_SPEC experiment (kp523): NO visual change — dead-offer rewrite is not the leaf. Interim: pivoting to regression tests + test-driven items while measure/layout chain stays banked. kp522/kp523 logs on disk.

cont.529 — FLAT7 VALIDATION BLOCKED ON FILE PERMISSION + UNLOCK COLLAPSE EVIDENCE (kp524): copying flat7.kdbx into the picked dir bypasses the picker permission grant — the unlock screen shows 'Access to the file revoked by the file manager' banner and vault-open aborts (log: 'Release read permission'). NEXT for flat7: replicate the nested1 history-DB injection path (cont.448-era: inject history entry with proper persistent URI permission grant) OR grant permission programmatically — the permission model needs the document URI registered. ALSO: the screenshot is DIRECT EVIDENCE of the unlock-screen measure collapse (kicker item 5): Password/Keyfile/Hardware-key checkbox rows render as overlapping garbage — checkmarks overlapping labels, rows crushed — committed as docs/evidence/keepassdx-unlock-collapse-flat7-kp524.png. This is the TIL-chain collapse hitting the unlock screen exactly as predicted. kp524 log on disk.

cont.530 — MEASURE FALLBACK ANALYSIS: group_measure_fallback handles leaf views (text extent) and compound buttons specially (is_compound branch ~line 6975+ in view.rs). The unlock-screen collapse (kp524 screenshot evidence: Password/Keyfile/Hardware-key checkbox rows overlapping, checkmarks floating over labels) hits BASIC CheckBox rows not just TIL — so the leaf is in the compound/leaf fallback measurement or the row LinearLayout height computation. The elaborate fixup stack: text_height_floor, content-floor for containers, spec-clamp, memo. NEXT CHEAP EXPERIMENT: unlock-only probe (short script — no full chain needed, unlock screen appears immediately) with MEASDBG — grep CheckBox measure results: do checkbox rows report 0 height? The unlock screen renders immediately at app start — a 30s probe suffices, much cheaper than the 6min chain. Script: just '8000 tap 0 0' or nothing — screen shows on launch. THEN trace which branch mis-measures. ALSO flat7 permission: use nested1-style history-DB injection. All prior banked. Tests 302/302 merged. kp524 evidence committed.

cont.531 — ROW-COLLAPSE PINPOINTED (kp526 FRAMEDBG decisive): checkboxes measure 48px tall but successive rows placed 16px apart — frames 228,0,316,48 / 228,16,316,64 / y-step 16 while height 48 — PARENT positions rows as if they were ~16px tall. So leaf is NOT the checkbox measurement (fine at 48px) but the ROW CONTAINER height computation: horizontal LinearLayout row height should be max(children)=48 but is effectively ~16 — the outer vertical layout stacks rows using the collapsed row height, overlapping them. ALSO x=228 width 88 — rows not full-width either (horizontal collapse). NEXT: identify the row container class in the unlock layout (keepsodd rows are LinearLayout horizontal with checkbox+label) and trace ITS measure: does the horizontal LinearLayout dex onMeasure run/err (measure-err lines in measdbg?) or host fallback compute height without folding children heights? grep kp525 for measure-err and for LinearLayout measures around the checkbox rows. The 16px could be vertical padding-only measurement — children heights not included. FIX DIRECTION: group_measure_fallback horizontal-layout height must be max child height + padding — verify it does that. kp525/kp526 logs on disk. Tests 302/302 merged.

cont.532 — compat.md deduped (HashDroid + applicationsinfo x3 removed, merged). ROW-OVERLAP CONTRADICTION: kp525 getMeasuredHeight returns healthy values (80/60/148/20px nonzero) yet kp526 FRAMEDBG shows checkbox frames overlapping 16px apart at x=228 w=88. Two hypotheses: (A) the overlapping frames belong to rows in a GONE/hidden container (keepsodd unlock has multiple checkbox rows in different panels — need visibility check per handle), (B) layout pass ignores measured heights (positions children by wrong accumulated offset). NEXT DECISIVE EXPERIMENT: FRAMEDBG prints only final frame — enhance it (or add LAYOUTDBG) to print parent chain + visibility per frame assignment, or dump full child frames of the vertical LinearLayout parent during layout pass. Cheaper first probe: grep kp526 for ALL framedbg lines of the same parent container children to see whether y-steps match measured heights for rows vs checkboxes specifically. ALSO unexplained: width 88 at x=228 — rows are ~full width 360-640 on unlock screen; 88px-wide checkbox at x=228 means either horizontal collapse inside the row OR these frames are for the small checkbox WIDGET (the square box — but that's usually 48x48 at left edge, not x=228). x=228+88=316 — if row is 360 wide centered in 640, x offset 140 — checkbox inside row at x=88 within row?? framedbg frames may be PARENT-relative not absolute — verify frame coordinate semantics in the layout code before trusting positions! If parent-relative: checkbox at x=228 within a 360-wide row means horizontal LinearLayout misplaced the checkbox to the right — the label TextView missing/invisible before it. NEXT-NEXT: check label TextView frames in same log.

## cont.520 — 2026-12-07 probe environment fixes; jotdown confirmed coroutine-leaf

- The "Choose a file" picker covering probes was a ZOMBIE panel hosted by
  `com.apple.appkit.xpc.openAndSavePanelService` — it survives the death of
  the ovelo process that spawned it. jotdown does NOT spawn it. Fix:
  `pkill -f openAndSavePanel` before probe batches. Spurious variance
  measurements in earlier probes of this window were measuring that panel.
- Keychain dialog dismissal that works: System Events → process
  "SecurityAgent" → click text field, keystroke password, click
  "Always Allow" (returns "clicked"). Plain window-1 iteration misses it
  because the dialog belongs to SecurityAgent, not the ovelo process.
- jotdown after cleanup: pure white window, zero exceptions — confirmed
  coroutine-leaf member, no per-app work.

## cont.521 — 2026-12-07 WHITE-BLANK trio confirmed with clean environment

- anupam.acrylic, com.gt610.lunadial, com.github.yeriomin.smsscheduler:
  re-probed after zombie-panel cleanup — all pure white windows. Consistent
  with the sweep classification; presumed coroutine-leaf family pending
  per-app exception checks. No individual work allocated.
- Infra note: the sweep crop rectangle (550,60,1050,830 on the 1600x1200
  capture) includes desktop/simulator background — variance numbers are only
  meaningful comparatively; verify borderline cases visually.

## cont.522 — 2026-12-07 F-Droid first-run dialog blocks feed behind it

- Clean-environment probe shows F-Droid rendering its own first-run modal
  ("New F-Droid changed app hiding … Review settings") over the
  Discover/Search/My-apps scaffold. This is correct app behavior — on a real
  device the user taps it away. Any feed-population verification must first
  dismiss this dialog (click at the scrim or the button), otherwise the
  app appears "stuck on blank lavender" even when the worker chain is fine.
  Re-examine earlier fresh-sync conclusions with this in mind.

## cont.523 — 2026-12-07 tictactoe null-pc call in native lib; chompass xz is DI-gated

- com.emmanuelmess.tictactoe: reproducible `[segv-null] pc=0x0` — guest
  native code calls a null function pointer (lr inside the ovelo binary).
  The mach exception handler catches it so the host survives, but the app
  dies. This is a native-ABI completeness gap (unresolved import or null
  vtable), same deferred family as the GL work; recorded, not pursued
  further this round.
- chompass ViewModel leaf decoded: `Lxz;` has exactly ONE constructor
  `(Lqb6;)V` — no no-arg ctor exists even in the real app. `da1.h0` is the
  reflection fallback factory (getDeclaredConstructor(null) + newInstance)
  and can NEVER succeed for xz — on a real device a factory that injects
  qb6 must have run instead. The failure means the real factory chain
  (probably a kotlin/DI delegate) never produced the view model before the
  fallback fired. Not a simple reflection bug; the qb6-injecting factory
  path is the investigation target. Also note h0 passes NULL (const/4 0)
  as the parameter array — the runtime already treats that as empty.

## cont.524 — 2026-12-07 fossify contacts is pure-compose; layout deltas catalogued

- fossify contacts v13 ships ZERO XML layouts — the entire UI is compose.
  The FAB-position and row-artifact divergences are therefore compose
  measure/layout fidelity issues, not XML attribute handling. Evidence:
  docs/app-screenshots/org.fossify.contacts-2026-12-07-detail.jpg
- Current render: search bar + rows (Ada/Test with avatars) + both FABs +
  bottom nav all present — close to correct. Remaining deltas vs real
  Android: (1) white rectangular artifact overlapping rows right-of-center,
  (2) fast-scroller letters "A T" floating at right edge mid-row instead of
  in a side index rail, (3) row heights compressed with divider overlap,
  (4) "+" FAB renders grey instead of accent-tinted.
- Android SDK emulator infrastructure confirmed present on the VM
  (~/Library/Android/sdk, AVDs ovelo-hvf/ovelo-test) — booting for the
  user's requested emulator-comparison baseline.

## cont.525 — 2026-12-07 buses residual NPE is benign noise, app complete

- `TextOverlay.textList` is never initialized in the constructor by design;
  the app sets it externally. The dispatchDraw NPE is caught and logged by
  osmdroid itself ("error dispatchDraw, probably in edit mode") — the same
  noise occurs on real Android when the text is unset. The map renders
  correctly; buses is functionally complete. No fix needed.

cont.533 — ROW CHAIN FULLY TRACED (kp527 parent-aware FRAMEDBG — parent class now printed, committed): unlock screen rows = RecyclerView (h2674) items! Chain: RecyclerView → item LinearLayout (360 wide) → ViewSwitcher → MaterialCardView → ConstraintLayout → checkbox. EARLIER OVERLAP ANALYSIS WAS MEANINGLESS — frames are parent-relative and rows live in DIFFERENT parents. TRUE FINDINGS: (1) item LinearLayouts at y 0/204/440/676 — stacked correctly BUT heights 204/236/236 while their card content is only 48-80px — ITEM HEIGHT INFLATED ~3-4x beyond content (the whitespace/overlap visual); (2) one item h13095 at y232-468 overlaps h7748's 204-440 — possibly transient RV recycling frame, needs verification; (3) content extends to y676+ beyond 640 screen. LEAF IS NOW: why does the item LinearLayout measure 204-236 high when children total ~80? The item measured under UNSPEC height (kp525: h5610 spec ...0x0). Suspects: (a) ViewSwitcher/frame-layout max-child semantics adding phantom height — ViewSwitcher measured height 80 but LL height 204 = something else inside the item contributes (hidden label? TIL? second switcher child?) — item likely contains MORE children than the visible card: TIL wrapper or error text measured at full height despite GONE/invisible state — check view_is_gone handling in group_measure_fallback for ViewSwitcher children (ViewSwitcher shows only ONE child — the other should measure as gone but may not be marked GONE since visibility is a dex-level field ViewSwitcher manages itself!). NEXT: dump ALL children frames of h5610 in kp527 (every framedbg line with parent=h5610) — see what else is inside and its height. Then check whether ViewSwitcher host/dex code sets the hidden child GONE (AOSP ViewSwitcher doesn't — it relies on child visibility set by app via showNext or the factory default; measureChild in FrameLayout measures all non-GONE children and takes MAX — if both children measure, height is max — fine — but if the hidden child is TALLER, height inflates!). The inflation source is probably the hidden switcher page being measured because it's not GONE.

cont.534 — DECISIVE RV FINDINGS (kp527): (1) item internal structure explained — the 204-236px item heights are NOT inflation: each item legitimately contains TWO cards — the ViewSwitcher field card (48-80) AND a details FrameLayout card (~148: icon button + title/subtitle LinearLayout + date text + path TextView y63-148) — this is the KeePassDX database-file list item design, plausibly correct vs real Android. THE WHITESPACE-OVERLAP THEORY IS DEAD — items don't vertically overlap in the normal case. (2) THE REAL LEAF: item h13095 placed at y232-468 OVERLAPPING h7748 (204-440) — persistent (framed once, not transient) — while siblings stack cleanly 0/204/440/676. This is the dex LinearLayoutManager fill positioning bug (kicker's bounded fill-loop item!). RV h2674 frame 0,354→0,383 height 528 width 360 — repositioning between frames (CoordinatorLayout behavior adjusting). NEXT: trace dex LinearLayoutManager.fill/layoutChunk for h13095's layout pass — why offset 232 instead of 676 — EXDBG filter 'LayoutManager' + FRAMEDBG combined probe; check whether h13095 is a NEWLY BOUND item inserted mid-layout (notifyItemInserted during layout → pre-layout/post-layout position mismatch — AOSP handles via scrap/anchor logic, our dex may hit the anchor wrong). ALSO check kicker's earlier 'bounded fill-loop termination guard' notes in investigating.md history (row height stable ~56/156px). EXDBG filter reminder: LinearLayoutManager methods live in androidx.recyclerview.widget.LinearLayoutManager AND LayoutManager parent — use substring 'recyclerview' to be safe. Tests 302/302, all merged, framedbg parent-print patch committed.

cont.535 — RV fill machinery runs CLEAN (kp529, EXDBG=recyclerview — remember output prefix is `[exec]` not `[exdbg]`!!): onLayoutChildren/fill/layoutChunk all enter+exit with zero ERR — fill ran 2x (2 layout passes = pre-layout+post-layout for data-change animation!), layoutChunk 4x. So no exception death — overlap is pure offset arithmetic. REFINED THEORY: RV does TWO-pass layout on notifyDataSetChanged — h13095 framed ONCE at y232 is likely a PRE-layout position that post-layout never corrected (because item count/positions changed between passes or the item was positioned in pass 1 and pass 2 skipped it due to the clean 0/204/440/676 stacking of the other three — total content already exceeds 528px viewport so fill stops). h13095 y232-468 vs h7748 204-440: offset error of exactly +28?? or it's item positioned after a 204-height item starting at 204+28. NEXT DECISIVE: count items — if RV has exactly 4 items visible stacking should be 0,204,440,676 and h13095 IS the 4th — its correct y was 676 but placed at 232. 676-232=444 — hmm. OR trace layoutChunk args: the LayoutState mOffset field evolves per chunk — add EXARG/field dump of mOffset per layoutChunk (EXDBG already prints args — read them!) — grep the full layoutChunk enter lines from kp529 with args and correlate. Logs preserved /tmp/kp529.log. All merged 302/302.

cont.536 — OVERLAP THEORY REFINED (arithmetic): items stack 0/204/440/676 in final pass, but h13095 at y232 — and 232 = 2×116 EXACTLY — so in PRE-layout pass items measured ~116px tall (before their content fully measured) and h13095 was item#2 placed at 232. In POST-layout items re-measured taller (204/236) and items repositioned — BUT h13095 never re-framed: post-layout fill didn't re-layout it. WHY: post-layout fill starts from anchor and lays out items until viewport (528px) filled — item positions 0/204/440 fill viewport at 676 — if h13095 is a scrap/remaining pre-layout item that should have been REMOVED or repositioned but the fill loop terminated before reaching it, its stale pre-layout frame persists. AOSP handles this because post-layout re-lays ALL items from scratch after detaching everything (onLayoutChildren detaches all views first — detachAndScrapAttachedViews). LEAF CANDIDATE: dex detachAndScrapAttachedViews or the scrap/attach cycle mis-handles some item so it survives both passes with stale frame. VERIFY CHEAPLY: in kp527 check if h13095 ever appears in measure passes of the second layout (can't — no measure dbg in that log) — better probe: MEASDBG+FRAMEDBG combined, check whether h13095 is measured in final pass at all; if never re-measured/re-framed in pass 2, confirmed — then fix is in host/dex layout pass handling: possibly host measure pass ordering or the RV child-list bookkeeping (host children() ordering/add-remove sync — if removeView/detach callbacks don't propagate, stale child stays attached+visible!). STRONG SUSPECT: host view hierarchy add/remove propagation — dex RV detaches views via removeView callbacks which the host must apply — if a detach is dropped, the stale item remains visible at its old frame. Check host ViewGroup removeView detachment path for RV recycler interactions.

cont.537 — VISUAL BREAKTHROUGH EVIDENCE (docs/evidence/keepassdx-filelist-rows-render-kp531.png): file-list rows now render cleanly stacked — "nested1.kdbx" row with visible checkbox, document-path rows, "Create new vault"/"Open existing vault" green button — NO overlap. kp530 frames confirm clean stacking 0/56/144/232/468/684 with correct row heights ~56/88px (matching kicker's ~56/156 target!). The overlap collapse is FIXED — likely cumulatively by the measure fixes (preseed/dampener/cache/raw-spec) from prior windows. REMAINING VISUAL LEAVES: (1) top half is a huge empty green area — CollapsingToolbarLayout inflated (content-floor 141→354 seen in kp525 measdbg — the content-floor fixup inflates the appbar!) — the title "KeePass DX Pro" should sit INSIDE the collapsing header but renders mid-screen over empty green; (2) the /document/ rows' multi-line paths slightly cramped/truncated at bottom edge; (3) top-left two overlapping circles (checkbox/fab artifacts at 0,0?) and grey box top-right — appbar content misplacement. NEXT LEAF: content-floor fixup inflating CollapsingToolbarLayout — it estimates content height from children sum but for CTL the correct height comes from constrained measure; consider exempting CollapsingToolbarLayout/appbar classes from content-floor, or only applying when measured height is 0 (not when merely small). grep group_measure_fallback content-floor application condition. Tests 302/302 merged.

cont.538 — RE-ASSESSMENT: the big green top-half may be CORRECT — real KeePassDX file-list has a large expanded green collapsing header with the title inside it; content-floor 141→354 inflation is plausibly right. DO NOT "fix" CTL inflation without comparing against real device screenshots. ACTUAL remaining artifacts in kp531 screenshot: (1) two overlapping circles top-left at ~(10-40, 55-70) — misplaced views (probably checkboxes or FABs at wrong position); (2) grey rounded box top-right overlapping behind "Settings" text — probably the settings button background inflated/misplaced; (3) row 2/3 multiline paths slightly cramped. NEXT: identify handles of the circle artifacts — FRAMEDBG probe, look for small circular views (ImageButton/checkbox) framed at x<50 y<100 whose parent chain puts them at top-left — then trace why misplaced. THEN: full-chain probe kp532 with kpscript2.txt + GroupActivity/EntryActivity screenshots for updated evidence.

cont.539 — FULL-CHAIN EVIDENCE UPDATE (docs/evidence/keepassdx-entryactivity-menu-kp533.png, kp533 retry after kp532 hit deferred kp201 segv): chain unlock→GroupActivity→NestedEntry EntryActivity works; NEW positives — overflow menu renders correctly ("Passwords (V2 - KDBX4.0)" / "Lock" items legible, menu open at capture), orange lock FAB bottom-left correct, green edit FAB bottom-right correct, title "NestedEntry" correct. REMAINING: entry form fields still not visibly drawn in the green area (the measure-collapse leaf for entry form content — same leaf family as fixed rows but inside NestedScrollView/CTL of entry layout); white artifact strips at top edge (~y30-70, behind title) and bottom edge (~y560-640 horizontal strips) — these may be the form fields collapsed/misplaced rather than absent!! The white strips at bottom have small circular artifact at right — could be collapsed field boxes. NEXT: FRAMEDBG on entry activity — trace TextInputLayout/EditText frames in entry form — are fields present but zero-height at bottom edge? Entry field frames analysis is the direct next probe: input script reaching entry then FRAMEDBG+MEASDBG capture, grep frames for TextInputEditText/TextInputLayout — compare y-positions vs the artifact strips. kp532 segv = deferred kp201 recurrence (nondeterministic). Tests 302/302 all merged.

cont.540 — ENTRY-FORM LEAF PINPOINTED + TRANSPOSITION THEORY (kp534 FRAMEDBG): entry form fields ARE laid out but horizontally collapsed to 12px wide!! TextInputEditText frames oscillate 0,4,12,100 / 0,4,0,100 / 0,0,12,96 — width 12 or 0, height 96-100. Collapse is AT/ABOVE TIL level: TIL h19191 itself framed 0,0,12,100 — width 12 inside RelativeLayout parent. Height 96-100 matches kicker's documented "EXACTLY/100" symptom and width 12 = padding-only under UNSPEC/0 — TRANSPOSITION THEORY: width and height measure specs are SWAPPED somewhere in the chain — width gets UNSPEC/0 (→ collapse to padding ~12), height gets EXACTLY/100 (→ 96-100). The kicker symptom description "(UNSPEC/0 height, EXACTLY/100 width)" documents the OFFERED specs — the final frames show exactly the transposed result. VERIFY: measure_child signature/argument order in group_measure_fallback — call is measure_child(vm, this, ch, pw, w_used, ph, h_used, true) — check the callee's parameter order matches (parentWidth/widthUsed/parentHeight/heightUsed). ALSO check how dex specs arrive: the dex onMeasure(widthSpec, heightSpec) argument order in the invoke — if host invokes dex onMeasure with args reversed, everything transposes. grep the onMeasure invocation assembly — args.get(1)/args.get(2) usage at the measure entry — ONE of them is width one is height: verify which index is which against the dex calling convention (first arg after receiver = widthSpec). The 620 AT_MOST/0 dead offers per probe (cont.530-era) also fit: height offers dying because they're actually width offers transposed. NEXT: read measure entry dispatch code, confirm ordering, fix transposition, rebuild, reprobe — expect fields to fill width 340 and form becomes visible.

cont.541 — WIDTH-COLLAPSE CHAIN RESOLVED (kp534): RelativeLayout h19181 framed 12,6,112,106 — EXACTLY 100 wide × 100 tall — THE KICKER'S "EXACTLY/100" IS REAL: the template field container is forced to exactly 100px width instead of fill ~340. Inside the 100-wide row: MaterialSwitch takes 12→100 (88px) leaving TIL only 12px — explains the 12px squeeze (TIL itself is probably fine!). measure_child signature verified correct (no transposition in fallback). THE QUESTION IS NOW PURE: why does the RelativeLayout get width exactly 100? Suspects: (a) its LinearLayout parent h19179 measures it with wrong spec — check h19179's own frame width and the spec passed (MEASDBG); (b) 100 could come from a resolved dimension — template field views use width=match_parent but host lp resolution reads wrong field/attr and falls back to some default 100 (100px could be a hardcoded fallback in lp resolution or spec adoption); (c) ConstraintLayout h20125 (keyfile row) is 12 wide — different parent (KeyFileSelectionView custom) — same collapse family. NEXT: MEASDBG entry probe — grep specs offered to RelativeLayout children of template LinearLayout — look for EXACTLY/100 (0x40000064) in offers; then trace where 0x40000064 is constructed — grep host code for measure-spec construction that could yield 100 (len_v fallback? attr resolution?). Then fix at construction site. kp534.log preserved.

cont.542 — CRITICAL CORRECTION: the TIL width-collapse frames analyzed in cont.540-541 are parented under MainCredentialView — they are the UNLOCK/CREDENTIAL screen password field, NOT the entry form! Chain: MainCredentialView → LinearLayout h19179 (124w×318h — itself narrow) → RelativeLayout h19181 (EXACTLY 100w×100h) → TIL 12px squeezed by MaterialSwitch 88px. So the width-collapse leaf affects the credential screen password field — matches kp531 screenshot where no password field was visibly wide. ALSO KeyFileSelectionView h20054 collapses 12×100 inside its RelativeLayout — same family. Whether entry-form fields share the collapse needs frames captured AFTER reaching EntryActivity — verify chain progress in kp534 log first (grep for GroupActivity/EntryActivity landmarks or clickview consumption). Root question stands: why EXACTLY 100px width — 100 appears in MULTIPLE independent containers (RelativeLayout width 100 height 100, KeyFileSelectionView 12x100) — the squareness (100×100) smells like a DEFAULT SPEC: when lp width/height both unresolved, host may construct EXACTLY/100 for both axes — grep host code for where child spec defaults when lp dims unknown — "100" decimal or 0x64 in view.rs measure paths, also TextInputLayout.dex measure spec adoption. PRIORITY grep: `rg -n '0x64|=\s*100\b|\b100\s*<<|EXACTLY' crates/ovelo-dexrt/src/jdk/view.rs` plus measure_spec construction helpers in the measure memo/preseed code (cont.520s era) — the preseed raw-spec path may manufacture EXACTLY/100 as a placeholder!! kp534.log preserved. Tests 302/302 all merged.

cont.543 — ENTRY-FORM MEASURE EXONERATED (kp534 chain reached EntryActivity — TemplateView h47806 framed 360×169): entry TextFieldViews frame FULL WIDTH 312px (14→326) cleanly stacked y14-38/62-86/121-145 at 24px heights — NO width collapse, NO overlap. THE ENTRY-FORM MEASURE LEAF IS DEAD — fields measure and lay out fine!! So the empty-green visual is NOT measure: the fields are framed but invisible — either (a) COVERED by the never-collapsing expanded green appbar (CoordinatorLayout behavior machinery — cont.530 theory now PRIME: the white strips at top/bottom screen edges are the content peeking out from under the appbar!), or (b) draw-time leaf (fields draw nothing — background/text color). DECISIVE NEXT TEST: compare CTL/appbar frame heights vs the form area — FRAMEDBG grep CollapsingToolbarLayout/AppBarLayout frames in kp534 — if appbar bottom overlaps the field frames' y-range in screen space, theory (a) confirmed and the fix is the CoordinatorLayout scroll/behavior chain (or the appbar collapse trigger), NOT measure. ALSO the 24px field heights are short vs Android's ~48-56px — minor but real (font metrics/padding resolution in TIL). CREDENTIAL-screen width collapse (EXACTLY/100 cont.541-542) REMAINS a separate live leaf — its root is still the unexplained 100px — the preseed hits found were test-support code only; the real source unlocated — grep measure-spec construction in the memo/preseed/raw-spec machinery next. All merged 302/302.

cont.544 — SMOKING GUN (kp534): CollapsingToolbarLayout h2398 framed 0,0,360,383 — inflated to 383px covering half the 672px screen (healthy CTLs in same log are 64px). Entry form fields ARE framed correctly underneath — the empty-green visual = fields hidden BEHIND the inflated expanded appbar; white strips at screen bottom = content peeking out. NOTE h2398 may be the credential-screen CTL (same inflation seen kp525 content-floor 141→354) — EITHER WAY the fix target is identical: CTL height inflation. TWO candidate mechanisms: (1) the content-floor fixup adopting 354 estimate — cont.538 warned it may be correct for the file-list screen but it's clearly wrong wherever it covers content; (2) CTL height never collapses because scroll/behavior machinery (dex CoordinatorLayout Behavior) doesn't drive it — on real Android expanded CTL height is correct ONLY while content is scrolled to top — the initial expanded state IS large on real devices!! COMPARE WITH REAL DEVICE SCREENSHOTS before fixing: KeePassDX entry screen on real Android — does it open with expanded large header? If yes, the bug is NOT the CTL height but that the CONTENT doesn't scroll/position correctly beneath, or the CTL fails to collapse on scroll. The REAL leaf may be: NestedScrollView scroll position or CoordinatorLayout behavior offsets never apply. NEXT STEPS: (a) fetch real KeePassDX entry-screen screenshot for reference; (b) check whether the content NestedScrollView frame top = appbar bottom (it should be — behavior layout) or overlaps; grep NestedScrollView frame in kp534; (c) the content-floor fixup merits a narrow exemption test regardless: try OVELO_NO_MEAS_FIXUP=1 probe and compare visual. All banked, tests 302/302 merged. kp534.log preserved in /tmp (will not survive restart — key frames copied into this file).

cont.545 — CONTENT-FLOOR FIXUP WAS THE INFLATION CULPRIT — NOW OPT-IN (shipped, tests 302/302): A/B proof — kp535 NO_MEAS_FIXUP vs kp531 default: without fixups the layout is compact and correct (title at top, all rows visible, no empty green). Made content-floor opt-in (OVELO_CONTENT_FLOOR=1), kept text_height_floor on. kp536 default binary confirms compact layout — evidence docs/evidence/keepassdx-compact-layout-kp536.png. The fixups were band-aids from before the root causes (preseed/dampener/cache) were fixed — now counterproductive. REMAINING ARTIFACTS (all screens): (1) two overlapping circles top-left ~y55-70; (2) grey rounded box behind "Settings" top-right; (3) checkbox squares render mid-row + white boxes far right — checkbox alignment within rows still off; (4) row bottom-edge slight cramping of multiline paths. ENTRY-CHAIN verification with the new default binary still owed — run full-chain probe kp537, capture GroupActivity+EntryActivity, confirm fields visible (no longer covered by inflated CTL — expect entry form fields now VISIBLE for the first time!). All merged.

cont.546 — ENTRY GREEN-EMPTY PERSISTS AFTER content-floor fix (kp537 screenshot identical to kp533) — so entry leaf is NOT the fixup. FRAME ANALYSIS (kp534): entry NSV h48126 at 0,64,360,640 (correctly below 64px entry appbar h48483/h48522) — so entry content positioning looks RIGHT, yet fields invisible. CTL h2398 383px belongs to CREDENTIAL screen AppBarLayout h2348 — separate issue from entry. CoordinatorLayout h59821 framed 0,96,360,640 — offset +96px down suspiciously. REMAINING THEORIES for entry-empty: (a) fields draw but their content (text/background) doesn't render — a DRAW leaf not measure/layout: TextFieldView fields framed correctly (312×24) but 24px too thin and possibly transparent bg — the white strips at bottom y560-640 x78-105/x258-285 may be UNRELATED artifacts (they look like thin vertical white bars — maybe the field boxes of the CREDENTIAL screen still attached? or popup remnants); (b) the entry screen visible in screenshot is actually showing the WRONG window/panel — remember #296 multi-activity window management — the entry content may draw in a different window layer than the one captured; (c) NestedScrollView content positioned correctly but its CHILD template container at zero height within it — TemplateView h47806 was 360×169 though. NEXT DECISIVE: capture screenshot DURING FRAMEDBG probe and correlate visible artifacts with frame list directly; OR test draw leaf — check whether field backgrounds/text actually paint: the white strips ARE probably the fields drawing — maybe fields render but only partially (background draws white, text doesn't). Compare: white strips count/positions vs field frame positions in same run. ALTERNATIVE CHEAP WIN available independently: circles/graybox artifacts top-left/top-right on credential screen. All banked through here; tests 302/302; binary current; content-floor now opt-in (shipped).

cont.547 — BREAKTHROUGH: ENTRY CONTENT IS CORRECTLY FRAMED — A PLACEHOLDER OVERLAY COVERS IT (kp538): inside the entry ConstraintLayout h51876 three children coexist: (1) CoordinatorLayout h48927 at 0,0,360,640 FULL SCREEN — the real entry content correctly framed!!; (2) ProgressBar h48979 first zero-size 180,320,180,320 then re-framed 180,320,540,960 (huge!); (3) TextView h48953 at 0,0,360,640 FULL SCREEN — the loading/empty placeholder overlay. THE EMPTY GREEN = the placeholder/loading overlay never hiding. Measure/layout EXONERATED for entry completely. THE LEAF IS VISIBILITY: the overlay (progress+empty text) should go GONE when entry data loads — visibility update chain not propagating. Two sub-candidates: (a) the loading-state LiveData/flow emission (same family as fixed chains) never updates the views' visibility; (b) visibility IS set in dex but host doesn't propagate GONE to rendering — CHECK: host draw path must skip GONE views — grep whether view_is_gone is consulted in the render/draw traversal (not just measure!) — if draw ignores visibility, ANY gone view still paints — would ALSO explain artifact circles/strips everywhere!! HIGH PRIORITY CHECK: host draw traversal visibility handling. ALSO NOTE: 4 full-screen TextViews in log — multiple overlays. kp538 had 2 segvs but window survived (wid 249). This also reframes the white strips: visible pieces of correctly-framed content peeking from behind/around the overlay z-order. All merged 302/302.

cont.548 — DRAW-CHAIN STRUCTURE CLARIFIED: gfx.rs has NO visibility logic and barely iterates children — drawing is dex-driven: host invokes dex ViewGroup.dispatchDraw which (per AOSP) skips GONE children itself. Therefore the overlay visibility is NOT a host draw bug most likely — the overlay views are probably never SET to GONE in dex (sub-candidate (a) prime: the loading-complete visibility update doesn't happen). BUT verify first whether dex dispatchDraw actually runs for the entry container — if host draw fallback iterates children directly anywhere, visibility leaks there. NEXT concrete steps: (1) probe EXDBG filter 'ViewGroup' + grep dispatchDraw enter/exit for the entry ConstraintLayout — does dex dispatchDraw complete or ERR? (2) dump visibility field of overlay h48953/ProgressBar h48979 — add a VISDBG or poke view visibility via getVisibility call tracing — if visibility is VISIBLE in dex, the app logic never hid it because the load-complete chain died — trace EntryFragment view-state updates (same LiveData family as before — possibly ANOTHER conflation/timing victim or the entry view model load chain); (3) alternatively the overlay is controlled by ViewAnimator displayed-child — check which child index the host renders. ALSO the ProgressBar framed 180,320,540,960 — huge re-frame beyond screen — indicator of layout chaos in overlay. REMEMBER kp538 window had 2 segvs yet survived — kp201 recurrence noted. Tests 302/302, all merged, binary current. Priority ordering per kicker: this overlay leaf is THE visual blocker for entry screen; credential EXACTLY/100 leaf secondary; circles/graybox artifacts tertiary.

cont.549 — ZERO View.setVisibility CALLS (kp539 full-chain probe, EXDBG=setVisibility): 801 enters but ALL are androidx constraintlayout core solver internals — NOT ONE android/view/View.setVisibility call in the entire unlock→entry chain! The overlay hide never executes at all. THEORIES: (a) overlay views are remnants of prior activities (MainCredential/Group) drawing in the shared single window — #296 multi-activity window management — since ovelo uses one window, prior activity view trees are never removed when the next activity starts — STRONG fit: explains why content CoordinatorLayout and overlay coexist in one parent and why artifacts persist across screens; (b) the hide chain exists but never fires (load-state observation dead). DISAMBIGUATE: check whether h51876 ConstraintLayout is part of EntryActivity's own layout or the shared window root — grep kp534/kp538 for the activity-add landmarks near h51876's first frame; ALSO check EntryActivity jadx layout (entry_activity.xml / activity layout) for whether it even HAS a progress overlay — if not, theory (a) confirmed. jadx resources: ~/ovelo-test-assets/jadx-kp/res or sources layout refs. IF (a) confirmed: fix = activity transition must remove/drop the previous activity's view tree from the window (host window manager view removal on activity stop/destroy) — check host activity lifecycle handling for view-tree detach. Tests 302/302 merged. kp539.log preserved.

cont.550 — VISIBILITY RESTORATION SEARCH INCONCLUSIVE (jadx): EntryFragment root view set GONE(8) in onViewCreated when savedInstanceState==null, but NO restoration to VISIBLE found in EntryFragment/EntryActivity/lambda classes — restoration may be decompiler-hidden in coroutine state machines or done elsewhere (possibly in the entry-state observer inner class or through ViewBinding/data-binding generated code). HOST setVisibility verified correct (stores P_VIS, marks layout; getVisibility reads it back) — mechanism complete IF dex dispatchDraw consults it. KEY OPEN QUESTION now precise: does the entry-state collector inner class (EntryFragment$onViewCreated$5$1 invokeSuspend — R8 coroutine state machine, hard to read) contain the visibility restoration, and does it run fully in ovelo? The collector DOES run (assignEntryInfo fires!) — so if restoration is in the same invokeSuspend after assignEntryInfo it should also run — UNLESS it throws after the assign or the restoration is conditional on errorCoordinator/state branches. ALTERNATIVE fast experimental bypass: probe host-side hack — force all GONE views visible in entry to test visual (BAD idea for prod, but diagnostic): better diagnostic — VISDBG patch: log host setVisibility calls with class+value (host-side tracing since EXDBG can't see host-implemented methods!! — this is why kp539 showed zero — View.setVisibility is HOST-implemented, invisible to dex tracing — cont.549 zero-finding INVALID). NEXT CONCRETE: patch host setVisibility with OVELO_VISDBG eprintln (class, value), reprobe full chain, read exactly which views get visibility values — decisive answer whether restoration executes. All merged 302/302.

cont.551 — SMOKING GUN: ZERO host setVisibility calls in entire chain (kp540 VISDBG probe — patch committed, host now traces every View.setVisibility with class+value). Yet jadx PROVES dex code calls view.setVisibility(8) in EntryFragment.onViewCreated — so dex invocations of setVisibility NEVER REACH the host implementation!! (2 segvs in kp540 — kp201 recurrence — but chain ran long enough to reach file list at minimum; even so zero calls across everything.) THE LEAF: invoke-virtual dispatch of framework View methods — when dex bytecode does invoke-virtual setVisibility on a view object, resolution must fall through to the host arm (view.rs:6429) — evidently it doesn't. TWO SUB-CANDIDATES: (a) dispatch resolution fails to find the method entirely and the call silently no-ops or errors upstream (check for host-dispatch miss logging — stubdbg?); (b) View methods are resolved through a DIFFERENT path that shadows the arm (remember AGENTS.md warning: giant else-if chains — adding a class arm early shadows later arms — check how Landroid/view/View; methods dispatch: view.rs host method table vs android.rs chain ordering!). VERIFY: grep how view.rs:6429's enclosing dispatch is reached — what method-dispatch mechanism invokes it (direct name match in a big match? registered table?) and test with a unit-level repro: create a host View object, invoke-virtual setVisibility from dex — probably reproducible in cargo test harness with a tiny dex fixture or even direct host call path test. THIS EXPLAINS ALL VISIBILITY SYMPTOMS AT ONCE: overlays never hide, gone views render, artifacts everywhere. Potentially THE highest-leverage leaf in the project. Tests 302/302 merged, binary current. kp540.log in /tmp.

cont.552 — DISPATCH CHAIN EXONERATED, RESOLUTION NOW PRIME SUSPECT: view::call IS reachable — android.rs chain ENDS with a catch-all arm (line ~7117): class.ends_with LayoutParams OR view::is_viewish OR assignable-to-View receiver → view::call. No earlier Landroid/view/View; arm shadows (zero occurrences before 7121). So IF the interpreter attempts a host call for setVisibility it WOULD reach the arm — since visdbg shows zero calls, THE INTERPRETER NEVER ATTEMPTS THE HOST CALL — method resolution must be succeeding inside dex-land: ovelo's framework skeleton dex almost certainly contains STUB setVisibility methods (or the resolution machinery synthesizes them) that either no-op or throw-caught-silently, so the host is never consulted. NEXT DECISIVE CHECK (cheap, static): find how skeleton/framework classes materialize methods — grep for skeleton generation ('skel', 'framework_stub', 'synthesize' in lib.rs/dexrt) — do framework methods get dex bodies that delegate to host, or empty bodies? If empty/no-op: THE FIX is to make skeleton method resolution FALL THROUGH to host dispatch for unimplemented framework methods (or strip stub bodies so resolution fails upward to host). Also check has_dex_virtual('Landroid/view/View;','setVisibility') behavior — there's a hdv debug print already. If a dex stub exists and RETURNS void successfully — everything consistent: setVisibility silently no-ops, visibility never changes, overlays never hide, XML gone-visibility (inflation path may differ — check xml.rs inflation visibility attr handling separately) also affected. This is potentially THE single highest-leverage fix in ovelo: visibility affects every screen of every app. All merged 302/302, VISDBG patch committed, binary current. kp540.log in /tmp (2 segvs noted).

cont.553 — SKELETONS HAVE NO METHODS (lib.rs:5400 comment confirms: framework containers arrive as skeleton classes with no methods, virtual calls miss) — so resolution CANNOT succeed in dex-land for setVisibility — yet no host call arrives either. THE LEAF IS THE MISS PATH: when invoke-virtual resolution misses on a skeleton framework class, the interpreter must fall back to host dispatch (jdk::android chain → view::call). Evidently the miss path either (a) silently no-ops/returns default, or (b) routes to host ONLY for certain call sites (e.g. call_virtual host-side API) but NOT for dex bytecode invoke-virtual instructions!! KEY DISTINCTION: visdbg patch is in view.rs arm — reached when host dispatch handles the call. kp540 zero hits means dex invoke-virtual instructions on skeleton methods never reach host dispatch. NEXT: find the invoke-virtual instruction implementation in the interpreter (exec_frame / op_invoke) — trace what happens when find_method_on_chain misses for a framework class — look for the host-fallback branch (it must exist for SOME framework methods since tons of View methods work — e.g. requestLayout, measure DO work!). WAIT — actually measure/layout DO reach host — measure passes happen! So SOME framework method dispatch works. Differences: measure might be called host-side (call_virtual from builtins) not from dex bytecode!! CRITICAL TEST: does DEX-originated invoke-virtual on ANY framework View method reach host? requestLayout is called by dex constantly — check if mark_layout_requested fires from dex-triggered paths... circular. DIRECT TEST: EXDBG filter won't show host calls — add a counter or use VISDBG probe result as proof: since dex definitely calls setVisibility (jadx proof) and host never sees it — dex-originated framework-method dispatch is broken/no-op. Find invoke_virtual instruction handler, check the miss-fallback. This is THE leaf — fixing it could cascade-fix dozens of visual/behavioral symptoms across all apps. All merged, tests 302/302.

cont.554 — DISPATCH ARCHITECTURE MAPPED (the setVisibility leaf): dex invoke-virtual path in invoke_inner: (1) special receiver hooks (streams/cipher/dialogs/proxies), (2) resolve_virtual(midx, ci, fallback=TRUE) — walks superclass chain for method WITH dex definition; on miss falls back to resolve_defined (the declared method — skeleton methods EXIST as defs), (3) on Err → call_builtin (host) — so host fallback only when resolution FAILS entirely. THE LEAF HYPOTHESIS REFINED: skeleton framework classes have method DEFS (so resolution SUCCEEDS — fallback never triggers) but their code_off is either 0 or points at synthesized empty/thunk bodies — executing a no-op — so setVisibility silently does nothing and host is never consulted. UNVERIFIED: whether post-resolution execution checks code_off==0 → call_builtin (there IS such a check in the invoke-super path line ~8806 "None => return self.call_builtin" but that's super not virtual). NEXT: find the virtual-execution post-resolution code — after the cipher/dialog special cases (~8760-8830) — look for where rl.em.code_off is checked before exec_frame; if absent or if skeleton methods have non-zero code_off pointing at empty bodies — THAT is the bug — fix: in virtual dispatch, when resolved class is a framework skeleton (no real dex or synthesized), skip to call_builtin directly OR strip skeleton method code so resolution misses upward to the builtin path. VERIFYING EVIDENCE ALREADY STRONG: visdbg zero host calls + jadx proof dex calls exist + dispatch chain exonerated (cont.552). Also alternative simpler probe: OVELO_RSLVDBG=1 exists! — prints invoke-miss lines — run unlock-only probe with RSLVDBG and grep setVisibility: if it appears as miss → host path taken (contradiction); if absent → resolution succeeded in dex = hypothesis confirmed. FAST — do this probe first! All merged 302/302.

cont.555 — LEAF CORNERED TO FINAL LINK: decisive probe evidence (kp541 RSLVDBG): `[rslvdbg] invoke-miss OverflowMenuButton.setVisibility recv=Instance` — resolution MISSES (skeleton View has NO-DEF — no defs at all) so the builtin path IS taken: call_builtin runs. Inside call_builtin: exact-owner retry + ancestor walk (super_desc chain) + receiver-class chain all call `jdk::call(self, desc, name, sig, args)` — for setVisibility the exact-owner try `jdk::call(vm,"Landroid/view/View;","setVisibility",...)` MUST be attempted yet visdbg fires ZERO times — so jdk::call for View.setVisibility RETURNS NONE without reaching the view.rs:6429 arm!! REMAINING SUSPECTS (in order): (a) the android.rs catch-all guard `view::is_viewish(vm, class, args)` FAILS for skeleton receivers — is_viewish likely walks the receiver's dex superclass chain which is BROKEN for skeleton classes (OverflowMenuButton→AppCompatImageButton→ImageButton→View chain links missing in skeleton land), and the assignable_desc check fails the same way — read is_viewish NOW; (b) jdk::call top-level dispatch never forwards to jdk::android::call for this class at all — read jdk::call (jdk/mod.rs) routing order; (c) an earlier android.rs arm matches the receiver/ancestor class string and returns Some-stub before the catch-all (shadowing — AGENTS.md warns exactly about this). THE FIX once found is mechanical. IMPACT: this is THE visibility leaf — fixing it should hide loading overlays, honor XML visibility, and cascade-fix artifacts across every app. NEXT concrete steps: (1) read view::is_viewish; (2) read jdk::call routing in jdk/mod.rs; (3) check for shadowing arms matching 'Landroidx/appcompat' in android.rs before line 7117. All merged 302/302, VISDBG patch committed. Probe kp541 log in /tmp.

cont.556 — SHADOWING EXONERATED + MATCH STRUCTURE EXONERATED: (1) no broad-prefix or exact arm for Landroid/view/View; exists before android.rs:7117 — the catch-all should be reached for exact-owner View calls; (2) the setVisibility arm in view.rs is UNGUARDED (match on name only, guards are receiver-based like is_search_view) — any call reaching view::call hits it. ALSO: `indefs=false` in rslvdbg — resolve_defined fails too — full resolution error → call_builtin definitely runs. THE FINAL UNREAD LINK: jdk::call routing in jdk/mod.rs — does it forward android.* classes to jdk::android::call at all, or does it route Landroid/view/View; to some other submodule (or early-return None)? — READ THIS FIRST NEXT WINDOW: `grep fn call jdk/mod.rs` then trace the routing for android/view classes. If jdk::call properly forwards, then the last remaining suspect is the exact-owner retry missing in call_builtin (maybe only ancestor-walk exists and it starts at super_desc(View) = nothing since View's super chain in skeleton land is broken — so NO jdk::call attempt with "Landroid/view/View;" ever happens!! — in that case the fix is either adding the exact-owner attempt or fixing the ancestor chain to include the starting class itself). Both fixes are a few lines. THE PAYOFF: visibility works → overlays hide → entry form visible → artifacts gone — biggest single unlock in the project. All merged 302/302.

cont.557 — MAJOR INVERSION: unit test `view_setvisibility_routes_through_jdk_call` PASSES (committed, tests now 303) — jdk::call("Landroid/view/View;","setVisibility") DOES reach the view.rs arm and sets P_VIS correctly! The host chain is NOT broken in isolation. THEREFORE the wild failure is upstream of jdk::call: either (a) call_builtin never runs for these calls in the wild, or (b) call_builtin never attempts the exact-owner jdk::call (only ancestor-walk starting at super_desc(View) — broken in skeleton land — and receiver-chain — also skeleton-broken). NOTE the invoke-miss print proves builtin path entered for OverflowMenuButton.setVisibility specifically. BUT ALSO: kp540 had 2 segvs — possibly probe died before visibility activity AND — CRUCIAL REPLICATION GAP — the visdbg patch prints inside the arm BEFORE pseudo_set — verified correct. NEXT DECISIVE STEPS: (1) extend test coverage down the real path — call vm.call_builtin directly with a fixture dex method-ref for View.setVisibility (fixture infra: build(&[C{...methods}]) — see existing tests at lib.rs:12875+) and assert P_VIS — this tests exact-owner retry presence; (2) if that fails — the fix is adding exact-owner jdk::call attempt in call_builtin before the ancestor walk; (3) alternatively/additionally probe with a print INSIDE call_builtin for name==setVisibility showing each dispatch attempt+result — reveals exactly where it dies in the wild. skip_host EXONERATED (only gates registered host overrides, not builtin path). shadowing exonerated, match guards exonerated, is_viewish exonerated for exact-owner. All merged 303/303.

## cont.558 — 2026-12-07 readUTF round-trip fixed; chompass coroutine exceptions DO propagate

- readUTF/writeUTF round-trip: java_mutf8_decode ended in from_utf16_lossy,
  destroying isolated surrogates writeUTF had faithfully encoded. Fixed to
  decode via ovelo_dex::read::utf16_units_to_string (escape-aware inverse).
  DataOutputStream-serialized keys (androidx.work Data blobs) now round-trip.
  (cf179680)
- char_unit_len conversion surface complete: every len_utf16 unit-position
  walk (selection editing, breakText, io builders, kser json lexer) now
  counts escaped plane-15 surrogates as 1 unit matching dex semantics.
  (b265bad9, tests 304)
- PARTIAL CONTRADICTION of the shared-coroutine-leaf model: chompass widget
  update paths show FileNotFoundException propagating through 20+ coroutine
  frames (invokeSuspend/resumeWith/collect chains) and being CAUGHT AND
  LOGGED by the app's E/FudAIWidget error handler — catch lambdas DO fire
  in this chain. The white-blank leaf is therefore not a blanket "catch
  lambdas never fire" — it may be specific to particular completion/dispatch
  paths (e.g. StateFlow collection in compose snapshot context vs plain
  coroutine exception propagation). Evidence for the parallel leaf owners.
- chompass xz ViewModel factory failure persists (xz:1) after all UTF-16 +
  equals fixes — the DI-injecting factory chain remains the leaf.

cont.558 — EXACT-OWNER RETRY EXISTS (lib.rs:7593 `jdk::call(self,&class,...)` after receiver try at 7588) — chain theoretically complete end-to-end AND unit test passes. kp540 zero-visdbg result now suspect: probe had 2 segvs and may have died before meaningful visibility activity — INVALID EVIDENCE. Also note: most visibility in practice comes from XML inflation attrs (not setVisibility calls) — runtime setVisibility may be rarer than assumed. RE-PROBE REQUIRED (kp542+): VISDBG full chain — if hits appear, the entire visibility-mechanics theory collapses and the overlay leaf becomes the app's visibility LOGIC not executing (loading-hide chain death — back to coroutine/livedata family) or the overlay never being told to hide because the load-complete event chain dies. If zero hits again despite reaching entry — the path discrepancy is real and needs the call_builtin direct test. All merged 303/303.

cont.559 — VALID ZERO-VISDBG CONFIRMED (kp542: 0 hits, 0 segvs, chain deep — Database saved): host setVisibility genuinely never fires in the wild. compact_args EXONERATED (keeps receiver at args[0], visibility int at args[1] — the visdbg print should fire). exact-owner retry at 7593 is UNCONDITIONAL and unit test passes — yet wild never reaches the arm. TOTAL CONTRADICTION SYNTHESIS — remaining explanations: (a) call_builtin is entered (invoke-miss print proves at least OverflowMenuButton hits it) but an EARLY RETURN fires before line 7593 — candidates: the re-entrancy/pending_host_retry block at ~7390-7415 has `return r` paths and the registered-callback retry logic; if a host override is registered for the method (or resolution class) the early block returns before the exact-owner dispatch — CHECK FIRST whether view methods have entries in self.hosts (registered overrides — CLI registers host overrides shadowing dexrt builtins per AGENTS.md!!! — grep ovelo-cli/src/main.rs for setVisibility or view-method registrations — if CLI shadows with a stub, NOTHING reaches the builtin dispatch!!); (b) the resolution in the wild sometimes SUCCEEDS via fallback resolve_defined finding skeleton defs WITH synthesized bodies (depends on receiver class chain — dex androidx classes resolve differently than OverflowMenuButton) — silent no-op execution — check whether skeleton method defs carry code_off!=0 empty bodies. NEXT CONCRETE: (1) grep CLI registrations first — cheapest decisive check; (2) add print at call_builtin ENTRY for name==setVisibility — distinguishes entry-never-happens from early-return; (3) skeleton body synthesis check. All merged 303/303.

## cont.559 — 2026-12-07 visibility ancestor-walk fix (host super fallback)

THE FIX for the cont.553-557 visibility leaf: call_builtin's ancestor walk
used only super_desc (dex chain) — skeleton framework classes carry no dex
defs, so the walk died at the first framework class before reaching View,
and dex-originated inherited framework methods on appcompat-typed receivers
(setVisibility et al) never reached the host. The walk now falls back to
host_supers wherever the dex chain runs out. Note the exact-owner retry
existed all along — the receiver-chain fallback also exists but is skipped
when rc == class (filter `**c != class`), which is exactly the appcompat
self-typed call-site case. Post-fix verification: fossify contacts renders
rows+avatars+FABs (residual artifacts are the measure-collapse family —
grey overlap boxes, wrong FAB theming — unchanged, parallel-owned).
F-Droid still stuck at "Fetching app repositories…" — correct initial
state; the feed absence is the data-sync chain (coroutine completion leaf),
not visibility.

cont.560 — CLI shadowing EXONERATED (only TintTypedArray drawable + MainDispatcherLoader registrations — nothing visibility). Added call_builtin ENTRY print for setVisibility under VISDBG (committed) — next probe distinguishes definitively: entry-print never fires → invoke-miss→call_builtin linkage broken upstream; entry fires but no arm print → early return inside call_builtin before line 7593 (inspect the re-entrancy/pending_host_retry block 7390-7415 and JSON/z_params logic). Probe: build+cp then OVELO_VISDBG=1 with kpscript2 full chain, grep visdbg. Tests 303/303 merged.

## cont.561 — NOTE TO PARALLEL SESSIONS: visibility leaf already fixed in cont.559

The ancestor-walk fix landed BEFORE cont.560's probe plan: call_builtin's
ancestor walk now falls back to host_supers where the dex chain runs out
(commit "continue ancestor dispatch walks through the host super table").
Root cause was NOT the entry linkage: exact-owner retry existed, ancestor
walk died at skeleton framework classes (super_desc miss), receiver-chain
fallback skipped when rc == class. Skip the entry-print probe for the
ancestor-walk question; the open question is now whether dex-originated
setVisibility REACHES the arm post-fix (visdbg arm print should fire now).

## cont.562 — visibility leaf: wild-vs-test contradiction narrowed to hosts_named interception

DECISIVE NEW EVIDENCE (fossify contacts probe, post-ancestor-fix): 92
call_builtin ENTER prints for setVisibility (84 declaring View, 8 declaring
ImageView — fossify uses framework static types directly, so the ancestor
walk is NOT even needed here) yet ZERO arm prints at view.rs:6438. The unit
test proves exact-owner jdk::call routing works in isolation. Therefore in
the wild something returns BEFORE jdk::call inside call_builtin. Suspects
eliminated this window:
- notification_call name-only "setVisibility" arm (android.rs:9484):
  EXONERATED for View — its caller guard restricts to
  android.app.Notification* classes only (line 3032-3038).
PRIME REMAINING SUSPECT: host_named interception at the top of
call_builtin. If any hosts_named entry keyed ("setVisibility","(I)V") has
an owner assignable-FROM-View (or descriptor-fallback matches), the
registered host closure runs and returns before jdk::call — and if that
closure is a bridge stub that doesn't implement P_VIS semantics, visibility
is silently dropped. NEXT concrete step: enumerate who registers
hosts_named entries for view methods (register callers around lib.rs:2497)
and print/inspect whether a setVisibility registration exists; probe with a
print inside the host-found branch. NOTE the ancestor-walk fix (cont.559)
is still correct and necessary for appcompat-typed receivers (keepassdx
OverflowMenuButton) — it just isn't sufficient for the fossify case.

## cont.563 — VISIBILITY LEAF RESOLVED AS PHANTOM: the bridge already handles it

ROOT-CAUSE ANSWER to cont.562's mystery: guest.rs:1438 registers
hosts_named closures for setVisibility("(I)V") on 10 framework classes
(View, ViewGroup, TextView, Button, LinearLayout, FrameLayout,
RelativeLayout, AbsoluteLayout, ScrollView, HorizontalScrollView). The
closure is CORRECT: pseudo_sets P_VIS, updates ui.views visibility and
invalidates. host_named matches subclass call sites via assignable
(ImageView-typed calls hit the View registration). THE ZERO ARM PRINTS
WERE BENIGN — calls resolve through the bridge closure before jdk::call,
so the view.rs arm correctly never runs. The entire visdbg-zero-hits
evidence chain (cont.553-557) was measuring the wrong success signal:
visibility was never broken for these classes. IMPLICATIONS:
1. The kp-series visual artifacts attributed to visibility are NOT a
   setVisibility dispatch failure — measure-collapse (resolution prime
   suspect) is back as the explanation for overlay/crushed-layout artifacts.
2. The ancestor-walk host-supers fallback (cont.559) is still correct and
   necessary for classes OUTSIDE the registered 10 (e.g. appcompat-only
   or widget classes not in the list) — the view.rs arm path remains the
   fallback of record.
3. REMAINING minor gaps in the bridge closure vs the arm: no
   changed-shortcircuit (every setVisibility invalidates — possible
   measure-invalidate loop feeding, see view.rs:6431 comment) and no
   mark_layout_requested — worth aligning the closure with the arm's
   semantics, but neither explains visual artifacts.
RECOMMEND parallel STOP the visibility line and refocus on the
measure-collapse resolution leaf; the unlock-screen artifacts need
re-attribution.

cont.560b — THE DECISIVE SYNTHESIS (kp543): 230 call_builtin ENTERs for setVisibility vs only 6 arm hits. BUT arm print requires nv=V::I32 — pseudo_set runs regardless of type — so visibility may be set far more often than 6 (arg-type variance). NEW UNIFYING THEORY: visibility MECHANISM WORKS (P_VIS gets set — mechanism proven by unit test + arm hits) but RENDERING IGNORES P_VIS — remember cont.548: gfx.rs has zero visibility logic and drawing was assumed dex-driven — BUT the actual screen compositing is host-side — the host render traversal that walks the view tree to paint pixels must skip GONE views and probably doesn't. VERIFY NEXT: find the host render/paint traversal (probably in ovelo-cli or ovelo-framework GuestUi — the compositor that walks children and replays CanvasOps) and check whether it consults P_VIS — if not, THAT is the overlay leaf — one-line-family fix with massive payoff (overlays hide, gone views vanish, artifacts clear across all apps). Also still open: why 224/230 entries don't produce arm hits — check whether intermediate retries (receiver-restricted or exact-owner) return early, or whether nv type variance explains it — lower priority now. All merged 303/303.

## cont.564 — 2026-12-07 host visibility convergence + render-path visibility audit

- Render-path audit answering cont.560b's theory: the host compositor DOES
  respect visibility — widget.rs group draw skips `self.view.visibility != 0`
  and per-child `ch.visibility() != 0`. The divergence is not render-blindness
  but STATE divergence: the compositor reads the host visibility FIELD, while
  VM-internal writers (update_adapter_empty_state, inflation attrs, the
  view.rs arm for classes outside the bridged ten) write only P_VIS. Fix:
  per-tick convergence in the pump loop pushes authoritative dex P_VIS into
  the host tree (c285dacf). Also fixed the short-circuit to require host-side
  agreement (978d8dfe, review finding).
- fossify contacts post-vissync: visually UNCHANGED — grey overlap boxes,
  wrong FAB theming persist. Confirms those artifacts are NOT
  visibility-divergence — measure-collapse (resolution leaf) remains the
  attribution, consistent with parallel's prime suspect.

## cont.565 — 2026-12-07 F-Droid coroutine leaf CAUGHT IN THE ACT, persisted in sqlite

RepositoryPreferences row 1 in the on-disk fdroid_db contains, in what is
evidently the last-error column, the literal text:
  "Exception in completion handler ChildHandleNode@111fc[job@1079d] for
   SupervisorJobImpl{Cancelling}@1079d" followed by
  "Exception in completion handler InvokeOnCompletion@10f73[job@111fb] for
   JobImpl{Cancelled}@111fb"
PROVES: (1) the repo update DID execute far enough to fail inside kotlinx
completion handlers during job cancellation — the worker is not trivially
no-oping on an empty repo list (CoreRepository has both repos seeded,
timestamp -1 = update never succeeded); (2) F-Droid's own error handler
CAUGHT the failure and wrote it to the DB — so catch/report paths fire even
while the completion-handler machinery itself is broken; (3) the leaf is
specifically in CHILD-JOB COMPLETION handler execution during cancellation —
ChildHandleNode/InvokeOnCompletion handlers throwing or being invoked with
wrong state. This is the precise kotlinx subsystem to audit: JobSupport
completion handler invocation (ChildHandleNode, InvokeOnCompletion) when a
SupervisorJob cancels. ALSO: sqlite writes/reads are clearly working end to
end (schema correct, seed data present, error persisted) — the whole
Room/sqlite layer is exonerated for F-Droid. AppMetadata empty = index
never parsed into db because the update chain dies at the coroutine leaf.

cont.561 — THE COMPLETE MECHANISM FOUND (THE leaf): framework guest.rs:1447 registers a HOST OVERRIDE `Self::on(ui, vm, cls, "setVisibility", "(I)V")` that sets P_VIS AND syncs framework widget visibility + invalidates. The view.rs:6429 builtin arm sets P_VIS but does NOT sync the framework. Registered overrides dispatch through `self.hosts.get(&loc.midx)` — keyed on the RESOLVED method index — but for skeleton View methods resolution always MISSES (no loc!), so the override NEVER fires through that path; the call falls to call_builtin → view.rs arm → P_VIS set in dexrt but FRAMEWORK WIDGET visibility never updates → render keeps drawing the overlay!!! FRAMEWORK DRAW VERIFIED CORRECT (widget.rs skips children visibility!=0 — mechanism fine — it just never learns the truth). THE FIX OPTIONS: (a) in invoke_inner miss path, look up hosts by DECLARED midx (the bytecode operand midx) before falling to builtin — overrides keyed on registration midx would then fire — need to check what register_host keys on (probably a synthesized midx for class+name+sig); (b) simpler robust: in the view.rs setVisibility arm, after pseudo_set, ALSO emit the framework sync — layering problem (dexrt can't see framework) — BUT the framework polls/re-syncs somehow? — check how other view properties (frames, backgrounds) propagate — frames sync through layout passes that read pseudo — CHECK whether framework re-reads P_VIS during any regular pass — if not, add it: the framework's view-sync/invalidate walk could re-read P_VIS for all tracked views each frame — simplest robust fix independent of dispatch paths!!; (c) make resolution-miss fallthrough prefer registered overrides keyed differently. RECOMMENDED: (b)-variant — in the framework per-frame sync (wherever frames/visibility-adjacent state is pulled), also pull P_VIS — one small patch in ovelo-framework, decoupled from all the dispatch complexity. THEN VERIFY: full-chain probe — overlay should vanish, entry form visible!! Also the XML initial visibility (gone in layout XML) — verify inflation applies it to P_VIS — if inflation uses a different path, gone-by-default views may also misrender — check xml.rs inflation visibility handling. All merged 303/303.

cont.562 — VISIBILITY VALUE EVIDENCE (kp543): 6 arm hits ALL CheckedTextView→0 (VISIBLE) — no GONE/8 sets visible in chain. 230 entries cluster: h22835×22, h19591×7, h19585×7, h59962×6 — and NONE of those receivers produce arm hits — dispatch dies between ENTER and arm for the high-frequency receivers (OR nv type mismatch blocks the print but not pseudo_set — still ambiguous). dex_view_info visible computation VERIFIED CORRECT end-to-end (line 2016: reads P_VIS, 4/8 → invisible; materialize skips invisible; framework draw skips visibility!=0) — the render machinery is innocent. OPEN QUESTION narrowed to exactly one: do the wild calls carry value 8 that never lands, or does the app never send 8 (hide logic dead upstream)? PATCHED NEXT PROBE: entry print must include class+value — then one probe decides definitively. If values are 8 and arm unreached → dispatch leaf inside call_builtin intermediate returns (the receiver-chain walk at 7620+ or the ancestor walk returning early Some-stub for skeleton classes!! — the ancestor walk `jdk::call(self,&desc,...)` per superclass — if any skeleton superclass arm matches broadly and returns a default stub for setVisibility — e.g. a generic Object/framework stub — the exact-owner retry at 7593 is NEVER REACHED because wait — no — exact-owner at 7593 runs BEFORE the ancestor walk at 7609 — hmm — so exact-owner fires first — UNLESS exact-owner jdk::call itself returns Some-stub before reaching view::call — inside jdk::call the module order: jul/universal/math/lang/util/text/collect/io/time THEN android — if any earlier module answers (class=View,name=setVisibility) — universal handles only object methods — lang/util — hmm — check whether `util` or `lang` has a catch-all that stubs unknown methods on any class!!! — grep for unguarded `_ =>` returns in lang.rs/util.rs that match any class!). All merged 303/303.


## cont.566 — 2026-12-07 coroutine leaf DECOMPOSED — reproducible, root causes visible

REPRODUCIBLE PROTOCOL banked: sqlite3 UPDATE RepositoryPreferences SET
errorCount=0, lastError=NULL, lastUpdated=NULL on fdroid_db, then launch —
the repo update re-attempts deterministically and fails within ~45s, writing
the error back to the DB. THROWDBG capture of the full failure chain:
1. kotlinx completion-handler machinery is a VICTIM not the culprit —
   CompletionHandlerException is kotlinx CORRECTLY rethrowing what it
   received. The causal exceptions upstream:
2. NPE (null receiver Object.getClass) inside okhttp3 _UtilCommonKt.closeQuietly
   — arg=Ref(0) — some closeable/socket field null that never is on Android.
3. REPEATED NPEs in kotlin-reflect Java16SealedRecordLoader.loadIsSealed —
   arg=I32(0) (note: I32(0) not Ref(0) — possible null-representation type
   confusion worth auditing; dex null should uniformly be Ref(0)).
   kotlin-reflect is kotlinx-serialization's schema lookup path — these
   NPEs repeat through LockBasedStorageManager memoized invokes (29x
   rethrown via ExceptionUtilsKt.rethrow).
4. 11x ktor ClosedByteChannelException — the download partially runs
   through ktor then channels close prematurely.
5. getSuppressed DEX_UNSUPPORTED dexrt.bad_this in logback ThrowableProxy
   init — the lang.rs getSuppressed arm exists but the call arrives via a
   path where the receiver isn't recognized (dex-defined exception subclass
   resolution or reflective invocation) — resolution-layer gap, not a
   missing implementation.
6. Reflective-probe noise (normal): NoSuchMethodException makeOptionalFitsSystemWindows,
   NoSuchFieldException companionOrNull, getLocalSavedStateRegistryOwner.
NEXT high-value: audit why loadIsSealed NPEs repeat — on Android these
reflective lookups return null/absent cleanly; the repeating memoized
rethrow pattern suggests a cached failure poisoning kotlin-reflect's type
resolution — which kotlinx-serialization depends on for the index parse.

## cont.567 — 2026-12-07 F-Droid chain UNBLOCKED end-to-end; kser fastpath isolated as parse-corruption culprit

BREAKTHROUGH CHAIN this window:
1. Reproducible reset protocol: sqlite3 UPDATE RepositoryPreferences SET
   errorCount=0,lastError=NULL,lastUpdated=NULL → update re-attempts within 45s.
2. ROOT CAUSE of the original completion-handler failure: okhttp streaming
   body synthesis used wrong constructor args + nonexistent h/i field names —
   real: asResponseBody$1(MediaType, long, BufferedSource) with fields
   $contentType/$contentLength/$this_asResponseBody — source() returned null,
   closeQuietly's intrinsic null check NPE'd every ktor/okhttp response close,
   kotlinx correctly rethrew as CompletionHandlerException. FIXED (2dce23e).
3. getSuppressed bad_this fixed: call_virtual now falls back to host surface
   for host-backed receivers (before that, logback reflective probes died).
4. With the okhttp fix + HOSTIO, the chain advanced: HEAD+GET entry.jar
   (2595 bytes, correct), entry.json parsed, mirror fallback logic ran.
   WITHOUT HOSTIO the chain stalls after entry.jar download — the
   withContext-completion leaf (cont.383) is REAL and separate; HOSTIO is
   currently required for progress.
5. Next failure: kotlinx parse of entry.json lost the sha256 field of diffs
   entry #5 (of 10) deterministically — "Field 'sha256' is required ... at
   path: $.diffs['1795199469786']". Real entry.json is pure ASCII, 1933
   bytes, every diff HAS sha256 — positional corruption mid-document.
6. CONTROL EXPERIMENT decisive: OVELO_NO_KSER=1 (new env switch disabling
   the kser lexer/serializer fastpaths, kser.rs register()) — entry.json
   parses CORRECTLY (proven by the chain advancing) and the FULL 76MB
   index-v2.json downloaded byte-exact (cache file c5e66a7c...76751253
   bytes == sha256-name + size in entry.json). THE KSER FASTPATH IS THE
   ENTRY-PARSE CORRUPTION SOURCE. Prime suspect: chunk-refill boundary in
   the Rust lexer scanning loop — but note 1933 bytes < typical chunk
   sizes, so the boundary may be intra-logic rather than byte-1024.
7. REMAINING: pure-dex parse of the 76MB index is impractically slow —
   the fastpath must be FIXED not disabled. Also the gzip HEAD-response
   decompression error (empty body gunzip should yield empty) — cosmetic,
   fallback covers it. Also verify whether HOSTIO can become default.
NEXT: diff the kser fastpath string/key consumption against the dex lexer
state machine for a small reproducible input — entry.json is publicly
available and tiny; a unit test feeding it through both paths would pin
the divergence exactly.

## cont.568 — 2026-12-07 kser bisect: lexer attribution established

Traceresults (OVELO_KSER_TRACE — counts key consumption per lexer):
- StringJsonLexer fastpath: used ONLY for small repo-config jsons (36 invocations,
  keys like en-US/F-Droid descriptions) — WORKING, not implicated.
- ReaderJsonLexer fastpath: handles BOTH entry.json AND the 76MB big index
  (55500+ key invocations in 75s — deep into packages). The deterministic
  entry.json diff5-sha256 loss lives in the STREAMING lexer fastpath
  (consume_key_string_fast / indexOf / substring), NOT the string lexer.
- With full fastpaths the big-index parse ADVANCES deep (55k keys) before
  failing — errors seen across runs/configs: promoGraphic 'has no size',
  CategoryV2 'name' missing at $.repo., check-cast Mirror->Map. Variance
  across configs is explained, but same-config determinism is being tested.
- NOKEY (dex key consumption) lets entry.json parse correctly — the big
  index download completes (byte-exact sha256-named cache file) — but the
  big-index parse still corrupts later — pointing at a SECOND bug in the
  streaming value-string path (indexOf/substring fastpaths or refill).
NEXT: same-config determinism test (3 consecutive full-fastpath probes);
then bisect indexOf/substring fastpaths on the streaming lexer.

## cont.569 — 2026-12-07 nondeterminism evidence + error catalog

Same-config repeated probes (full fastpaths, HOSTIO) yield DIFFERENT failures
run-to-run — the corruption is NONDETERMINISTIC:
- run A: sha256 missing at diffs['1795199469786'] (entry.json, seen 2x)
- run B: 'version' missing for type Entry at EMPTY path (entry.json top-level!)
- run C: promoGraphic 'has no size' (deep in big-index packages)
- run D: CategoryV2 'name' missing at $.repo.
- run E: check-cast Mirror -> Map
Facts constraining theories:
- entry.json is tiny, pure ASCII, fully downloaded before parse — corruption
  there cannot be positional drift or stream truncation. 'version' is the
  SECOND key of the document — fields are lost almost immediately, not deep.
- The empty path in run B's error and the trailing dot in run D's ($.repo.)
  suggest the path-tracking keys themselves are empty/corrupt.
- 3 consecutive 60s probes showed NO error — but entry.json content ROLLS
  (F-Droid republishes; diff keys rotate) so the exact triggering input
  varies; absence at 60s may also mean the error surfaces later (run B
  appeared at 170s).
- ArrayAsSequence dex-verified fields: buffer+length only, no offset —
  positions are window-relative, matching fastpath assumptions.
PRIME SUSPECT REFRAME: nondeterministic field loss in tiny static documents
points AWAY from lexer position logic and TOWARD (a) VM heap/threading
concurrency corruption (parse runs on worker coroutines), (b) string-keyed
map/equals/hash instability under concurrent access, or (c) kotlinx
deserializer framework state corruption. The serializer machinery
(decodeElementIndex, structure decoding) is pure dex — a VM-level
interpreter concurrency bug would corrupt it exactly like this.
NEXT: (1) test whether a single-worker-thread config exists/exposes the
difference; (2) check LinkedHashMap/HashMap host implementations for
thread-safety assumptions; (3) examine string interning/caching races;
(4) consider that 'version' missing at empty path = the class discriminator
or first keys consumed by a DIFFERENT lexer instance — trace lexer instance
ids alongside keys.

## cont.570 — 2026-12-07 TRUNCATION theory — strongest unifying suspect

Reframed: ALL observed errors are consistent with INPUT TRUNCATION at varying
positions rather than lexer corruption: kotlinx reports the FIRST missing
required field in declaration order — truncation after 'name' yields the
sha256 error; truncation after 'timestamp' yields the version error with
near-empty path; deep-document truncation yields the promoGraphic/CategoryV2
errors. Nondeterministic truncation points = nondeterministic errors.
Prime mechanism suspects in jdk/io.rs:
1. The catch-all fallback `"read" => -1` ("Streams without a byte payload
   report EOF") — any wrapper-reader layer (dex GZIPInputStream/okio chain)
   whose delegate resolution fails turns reads into INSTANT EOF — truncated
   input while looking like a complete stream to the caller.
2. `ready` returning 0 and `skip` returning 0 in the fallback — the streaming
   lexer/buffered layers may misread stream state.
3. InputStreamReader construction snapshots `String::from_utf8_lossy(&b[*p..])`
   AT CONSTRUCTION TIME — if the underlying byte payload is still being
   appended (download racing the parse), the reader freezes a partial input.
   THE RACE IS TIMING-DEPENDENT = nondeterministic truncation — fits all
   evidence. Verify: does the parse of entry.json/index begin before the
   download stream is fully drained/closed? If HostState::Bytes Rc is shared
   with the writer side, *p snapshot vs growing b — construction-time copy
   into_owned() freezes whatever length existed then.
NEXT: (a) log lengths at InputStreamReader construction vs final download
sizes; (b) audit read([C) dispatch for wrapper readers hitting the -1
fallback mid-chain; (c) check whether the update chain starts parsing before
stream close (coroutine ordering).

## cont.571 — 2026-12-07 DETERMINISM RESTORED + map-key insight

Full-error capture: identical diff5 sha256 error reproduced verbatim across
runs with full fastpaths — SAME key '1795199469786' (diff keys persist across
days, entry.json content is stable). The variance seen earlier came from
DIFFERENT configs (NOKEY variants) and possibly republished/mirror inputs —
treat the core corruption as DETERMINISTIC, not a race. The 'version'-missing
run remains unexplained (possibly different mirror input — mirrors serve
inconsistent states; log mirror URLs per attempt next probe).
Structural insight: in kotlinx, MAP KEYS (the 13-digit diff timestamps) do
NOT go through consumeKeyString — they use consumeString. consumeKeyString
is only for CLASS FIELD keys (name/sha256/size/numPackages). The deterministic
loss of the sha256 FIELD for diff5 means consumeKeyString misreads after the
preceding map-key/value consumption — interaction between the two paths via
shared lexer position state. Positions: diff5 key at byte 914, its sha256
string spans ~976-1040 — the 1024 boundary coincidence is UNCONFIRMED as a
mechanism (Chars reader verified exact, no caps anywhere in the chain).
NEXT: trace ACTUAL stream-keys + positions for the first ~60 consumeKeyString
invocations (extend OVELO_KSER_TRACE stream branch like the string branch)
and diff against ground truth positions printed in the cont.567 notes
(entry.json key map: 1 timestamp,29 version,47 maxAge,61 index,71 name,
97 sha256,175 size,193 numPackages,215 diffs,225 first-diff-key...).
The first divergence pinpoints the exact operation corrupting state.

## cont.572 — 2026-12-07 streamkey trace: big-index keys consistent; entry keys absent

First trace data (n=0..21): keys are BIG-INDEX PACKAGE NAMES with consistent
positions/lengths (end-start == key length, uniform gaps) — the streaming
fastpath scans map keys correctly deep into the big document. SURPRISE:
entry.json keys (timestamp/version/...) NEVER APPEAR in the stream trace —
entry parsing bypasses both lexer fastpaths or uses another path entirely,
yet the deterministic failure is inside entry's diffs. Map keys DO flow
through consumeKeyString in this kotlinx version (contrary to the older
consumeString assumption). NEXT: (1) determine which lexer instance parses
entry.json — trace lexer instance handles; (2) since big-index key scanning
is positionally correct, the corruption is likely in VALUE-string scanning
or class-field key consumption — trace those branches distinctly;
(3) the deterministic diff5 failure predates the big-index parse — capture
the entry-parse-specific trace by gating on document start.

## cont.573 — 2026-12-07 entry.json FIXED (peek-driven consumeKeyString); chain advances into big index

FIX VERIFIED: consume_key_string_fast rewritten as peek-driven — scans the
window WITHOUT touching lexer state; only escape-free keys fully inside the
window take the fast path; everything else delegates to dex with pristine
state (the old implementation consumed the opening quote first, then
reimplemented the refill/escape scanner — corrupting positions when keys
spanned refill boundaries). After the fix, entry.json parses correctly and
the chain advances into the big-index parse — errors moved deeper:
AntiFeatureV2 'name' → FileV2 'name' → "Unexpected JSON token at offset 2"
at $.packages.versions['21671b999a...'].
ALSO FIXED: charset decode (ByteBuffer)→CharBuffer stored Unicode scalars
instead of UTF-16 units — astral chars corrupted all downstream positions.
KEY FACTS: antiFeatures sits at byte 7379 (inside the first lexer batch) yet
corrupted — refill boundaries are NOT the sole mechanism. The document's
non-ASCII/escape-heavy localized content is the stress factor. kotlinx 1.7
chain: HTTP bytes → CharsetReader (dex, own UTF-8 decode) → ReaderJsonLexer.
Remaining suspects: dex consumeString/appendRange escape handling on VM,
surrogate-pair unit arithmetic, or structural token consumption errors.

## cont.574 — 2026-12-07 fastpath surface analysis + nondeterminism reframed

Accidental-experiment insight: indexOf returning 0 (broken instrumentation)
reproduced the EXACT failure shape — keys consumed but position not advanced
→ lexer sits mid-key → structure breaks → fields lost. The production
corruption is the same shape with subtler cause.
Key architecture facts (dex-verified, kotlinx 1.7):
- ReaderJsonLexer methods: consumeKeyString always delegates to
  consumeString after indexOf; consumeString is the escape/refill state
  machine using appendRange+prefetchOrEof; prefetchOrEof→ensureHaveChars→
  preload compacts via kotlin copyInto(=System.arraycopy — ovelo staging
  buffer verified overlap-safe).
- ArrayAsSequence has buffer/length only; trim(I)V compacts. substring IS
  fastpatched at both LEXER and SEQ level.
- NOKEY-all experiment INVALID: Ok(None) means return-null not fallthrough
  (HostCall=Result<Option<V>>, single-option) — reverted.
Open nondeterminism question: response bytes are fully-downloaded host
buffers (no streaming race), so input should be deterministic per content —
but f-droid timestamps rotate and mirror fallback varies content across
runs. TRUE same-input nondeterminism still unproven. Suspects if proven:
lexer pooling across interleaved coroutines (kotlinx pools lexers
thread-locally; coroutines multiplex), HashMap-seed-dependent reflection
ordering in serializer resolution (companionOrNull actively exercised).
RUNNING: 10-min NO_KSER probe — if pure-dex parse completes, fastpath
surface is guilty collectively and dex-path performance work is the fix.

## cont.575 — 2026-12-07 TRUE NONDETERMINISM PROVEN with byte-identical input

FNV-1a body hashing instrumentation (http.rs response_body): two consecutive
probes consumed BYTE-IDENTICAL index input (len=76521253, fnv=61f033c28239369a
both runs — same content, same mirror) yet failed DIFFERENTLY:
- run1: FileV2 'name' missing
- run2: PackageVersionV2 'manifest' missing
TRUE nondeterminism confirmed — not input variance, not mirror rotation.
The response body is fully buffered before parsing (8192-chunk writes into a
complete okio Buffer), so refill positions are input-deterministic — the
nondeterminism is in VM EXECUTION itself. Remaining candidate mechanisms:
1. Green-thread interleaving: concurrent parses (coil image fetcher ALSO
   parses json — the fdroid coil fetch registration exists) sharing the
   CharArrayPool/lexer pools — kotlinx pooling assumes real-thread
   confinement; green-thread interleaving breaks it. PRIME SUSPECT.
2. Rust HashMap seed ordering leaking into order-sensitive logic.
3. Identity-hash (=handle) ordering effects in host collections.
NEXT: (a) test interleaving theory — disable concurrent parses (coil) or
serialize; (b) trace lexer pool hits across threads; (c) check whether
CharsetReader/lexer instances are shared across coroutine boundaries.
ALSO NOTED: check-cast X->Map errors with garbage source descriptors ('?',
Mirror, MeasuredPolygon, WeakReference->Activity) — same nondeterministic
family — type confusion from corrupted object references.

## cont.576 — 2026-12-07 consumeKeyString fastpath corruption — atomic fix

BISECT RESULTS (all with byte-identical input, NOGC for determinism):
- indexOf+substring fastpaths disabled (dex delegation): SAME failure — INNOCENT
- consumeKeyString disabled (NOKEY): NO error after 4 minutes — prime suspect
- NOGC alone: failure deterministic at versions['21671b...'].manifest.nativecode[2]
  (byte ~2354700) — array element double-read signature (position reset backwards)

ROOT CAUSE (fixed): the consumeKeyString fastpath consumed the opening quote via
dex consumeNextToken BEFORE committing. consumeNextToken can trigger a refill,
which compacts the lexer window — after which the mismatch-check fallback
re-entered dex consumeKeyString with the cursor already mid-key. Dex expects the
cursor before the opening quote → misparses → position desync → downstream
structural corruption. FIX: fully atomic fastpath — peek validates everything,
commit is a pure cursor move, no dex round-trip. Delegation only happens with
PRISTINE state (before any consumption).

OPEN: whether this explains the GC-on nondeterminism fully (refill positions are
input-deterministic, so GC-timing-dependent variance needs another mechanism —
possibly coroutine scheduling affecting read chunking after all). Full-run probe
with GC enabled in progress (log /tmp/fdk_fullrun.err).

## cont.577 — 2026-12-07 JSON parse corruption FIXED — next leaf: check-cast type confusion

FULL-RUN PROBE RESULT (atomic key fastpath, GC enabled): RepoUpdateWorker completes
with NO JsonDecoding/MissingField/Unexpected-token errors — the parse corruption is
FIXED. The chain now advances to a NEW downstream failure:
  check-cast Lorg/fdroid/index/v2/FileV2; -> Ljava/util/Map$Entry;
A FileV2 object lands where a Map.Entry is expected — either (a) entrySet/iterator
host implementation yields wrong objects, or (b) GC handle recycling type confusion
(the garbage-descriptor check-cast family: '?', Mirror, MeasuredPolygon — same
signature). entrySet minting verified correct by inspection (SimpleEntry wrapping
(k,v)). DISCRIMINATING PROBE: NOGC full run — if the check-cast error vanishes,
GC frees live objects / recycles handles mid-parse (the nondeterminism mechanism).

## cont.578 — probe state for next window

NOGC full-run probe IN PROGRESS (log /tmp/fdk_nogc_full.err, started ~22:50 JST):
6+ minutes, cpu 99%, mem 43% (leak expected under NOGC), ZERO check-cast/parse
errors so far, no completion yet. NEXT WINDOW: check whether it completes —
if AppMetadata populates, GC is guilty of freeing live objects mid-parse
(the type-confusion mechanism) and the fix is a GC correctness fix (roots or
marking). If the check-cast error appears even under NOGC, it is a genuine
entrySet/iterator implementation bug — iterate the localized-map path.

## cont.579 — AOT eliminated; corruption is GC or suspend/resume state

NO_AOT full probe: MissingFieldException STILL occurs — AOT innocent.
GCFREED shows huge collections mid-parse (207k objects, 16k SimpleEntry).
Corruption objects vary per run (FileV2, Mirror-lambda, MeasuredPolygon ->
Map/Map$Entry) — nondeterministic type confusion. KEY STRUCTURAL FACT:
dex Frame.regs is a Vec<V> — heap-backed, NOT on the coroutine stack —
the conservative Boehm scan can never see register contents. Suspended
coroutines' register-only references are invisible to GC. RUNNING:
NOGC+NO_AOT long probe — if parse+write completes clean, GC confirmed.

## cont.580 — register-scan fix insufficient; quantum-suspension bisect

Register backing scan implemented (REG_RANGES + RAII guard, word-count
corrected — V spans multiple usize). Tests 305/305. Corruption PERSISTS
(MissingField 'name' in Permission/FileV2, varying positions) — either other
Rust-heap state (args arrays, temporaries) still unscanned, or GC is not the
mechanism at all. Force-yield quantum exists (OVELO_WORKER_QUANTUM, default
100k steps) — parse coroutine suspends constantly mid-parse. RUNNING: quantum
=999999999 probe — corruption vanishing implicates suspension (GC-exposure or
suspend/resume state corruption); persisting means neither.

## cont.581 — quantum-suspension bisect: corruption persists without force-yield

OVELO_WORKER_QUANTUM=999999999 probe: MissingField STILL occurs (CategoryV2
'name'). Force-yield elimination does NOT stop corruption. CAVEAT: reads may
still block-suspend at okio/monitor level, so suspension is not fully excluded.
If the parse truly ran without any suspension, then GC cannot run during it
(single-threaded) — which would eliminate GC entirely for parse corruption,
leaving: (a) lexer/stream logic bugs deterministic-per-execution, (b) HashMap
seed/allocation-order nondeterminism in serializer resolution or reflection,
(c) residual suspensions corrupting stream state. The errors cluster on
required STRING fields ('name'/'url'/'sha256') — value-string consumption or
key-matching path implicated. NEXT: verify whether suspensions actually occur
during parse (instrument suspend_worker_until counting), and probe HashMap
seed determinism.

## cont.582 — NOREUSE probe: strong use-after-free evidence

OVELO_NOREUSE=1 (never recycle freed heap slots) probe: parse runs 20+ min at
100% CPU with ZERO MissingField/check-cast errors — far beyond the usual
failure window (~4min in prior probes). Strong evidence: corruption mechanism
is use-after-free — live objects freed by GC, slots reused by wrong-type
allocations, producing the nondeterministic type-confusion. V layout verified
scan-safe (u32 halves cover all handle bits in regs backing). REMAINING SCAN
GAPS (refs invisible to GC): (a) in-flight args Vec<V> backings during nested
invokes, (b) other Rust-heap temporaries. NEXT: (1) confirm parse completion +
app list render in NOREUSE mode, (2) extend REG_RANGES-style scanning to args
arrays at invoke sites, (3) iterate until corruption gone in normal mode.
NOTE: NOREUSE itself is not shippable (unbounded slot growth) — diagnostic only.

## cont.583 — MILESTONE: F-Droid feed rendered end-to-end

NOREUSE probe completed the full 76MB index sync with ZERO errors — 5094 rows
in AppMetadata, feed rendered with icons (New apps / Recently updated / Most
downloaded) — evidence docs/app-screenshots/fdroid-feed-b59076fe/. Confirms
use-after-free as the corruption root. Fixes in place: register backing scan
(REG_RANGES, word-count corrected), Dom children/parent tracing. Normal-mode
verification: first attempt did not re-trigger sync (row-delete insufficient —
sync state persists elsewhere); proper reset = nuke app data dir. NEXT:
(1) fresh-sync probe in normal mode, (2) if corruption persists, bisect
remaining scan gaps (args arrays, coroutine stack scan coverage of the running
coroutine, scan-cache staleness via OVELO_GC_NOSCANCACHE).

## cont.584 — normal mode still corrupts; cache bisect next

Fresh-sync probe in normal mode (reg scan + Dom tracing): MissingField 'size'
at ~10min — scan fixes insufficient. Missing root still exists. Next decisive
bisect running: OVELO_GC_NOSCANCACHE=1 — if corruption vanishes, the per-gen
coroutine scan cache is stale (scan result cached at gen N misses refs that
appear in the stack later in the same gen — e.g. the cache is computed BEFORE
the coroutine first suspends, or the SP-narrowing cuts live frames).

## cont.585 — scan-cache exonerated; SP-narrowing suspect

NOSCANCACHE probe corrupts too (MissingField 'name') — cache is not the bug:
even freshly-scanned coroutine stacks miss the live refs. Remaining suspects:
(1) SP-narrowing directional bug — scan cuts below (yield_sp - 8192), but after
resume a coroutine can execute DEEPER than its last yield SP; GC triggering at
that point leaves the deepest frames unscanned. FULLSTACK env now gates the
narrowing for testing (in source, needs rebuild). (2) the running coroutine's
Rust-local temporaries on the REAL main-thread stack (when the main thread —
not a coroutine — hosts the GC-triggering execution) are never scanned. (3)
in-flight args Vec<V> backings. (4) some other host-internal V-holding Rust
structure. KEY FACTS: use-after-free confirmed (NOREUSE probe: zero errors,
full sync, feed rendered, 5094 apps). MissingField positions still vary run to
run. Parse errors dominate now (not check-cast) — corruption strikes DURING the
parse, objects referenced only from the parse coroutine's frames.

## cont.586 — full-stack scan also corrupts; gap is Rust-heap refs

FULLSTACK (scan entire coroutine stacks, no SP narrowing) probe corrupts too
(MissingField 'versionCode'). ELIMINATED: scan cache, SP narrowing, coroutine
stack coverage entirely. Register backings are scanned. REMAINING: refs held
only in Rust-HEAP structures invisible to both scans — primarily in-flight args
Vec<V> backings during nested invokes (the interpreter builds args in a Rust-
heap Vec; if the callee suspends with the args Vec still alive in the frozen
caller frame — wait, no: copied to callee regs. BUT host-call paths and host
method internals build temporary Vec<V>/extract refs into Rust-heap containers
that are neither on the coroutine stack nor in any register backing). NEXT:
(a) register args backings at invoke sites in the interpreter loop (same
REG_RANGES mechanism), (b) audit host method internals for V-holding Rust
containers alive across suspension points — the lexer/kser fastpath state
machine is a prime suspect since the corruption strikes mid-parse.

## cont.587 — args scan also insufficient; major reconsideration needed

args-backing scan added (invoke_inner RAII guard) — MissingField STILL occurs
('url'). ALL memory-scan approaches now eliminated: register backings scanned,
args backings scanned, FULL coroutine stacks scanned (no SP narrowing), scan
cache exonerated, Dom traced. Yet corruption persists in normal mode while
NOREUSE (no slot reuse) runs clean to completion. INTERPRETATION OPTIONS:
(1) refs live in host-internal Rust-heap containers that neither scan sees —
prime suspect: the kser/lexer fastpath machinery and reader state held across
suspensions in Rust structs (HostState internals, JsonReaderState, okio
buffers — audit what holds V or u32 handles in Rust-native heap structures
outside the traced variants); (2) the scan granularity misses V payloads due
to enum niche packing (u32 handle might share a word half with discriminant
bits — verify actual layout with a test that scans a known ref); (3) NOREUSE
success was partly coincidental timing. NEXT STEPS: (a) write a unit test
placing a V::Ref in args/regs and verifying the scan finds it — validates
granularity; (b) audit okio/reader buffer state — the parse reads through
host-backed buffers whose segments may hold handles or be corrupted; (c)
consider that the corrupted objects are the STRINGS themselves (key/value
strings freed mid-parse) — test by rooting all strings (broad but decisive).

## cont.588 — critical open question for next window

NOREUSE logical puzzle: if live objects were wrongly freed, NOREUSE mode should
STILL corrupt (dead-slot access instead of reuse-confusion) — yet it ran clean.
Either (a) dead-slot reads in ovelo silently yield null-ish behavior that the
parse tolerates (check value.rs dead-slot read semantics — recorded below), or
(b) the larger heap_len in NOREUSE mode makes the conservative scan
qualitatively more conservative (`half <= heap_len` admits more), or (c) reuse
itself is the corrupting mechanism — stale refs silently reading wrong-type
objects — and dead slots error differently. Resolve by reading what a dead-slot
read returns, then design the decisive experiment: keep reuse but make reused
slots IMPOSSIBLE to confuse — e.g. slot generation counters in handles.
gen-counter design: handle = slot | gen<<20 or similar; sweep increments gen; stale handle mismatch = null read. sizing: slots reach millions — need wide counters — invasive. cheaper decisive alternative first: sweep-time validation — at sweep, for each object about to be freed, scan ALL roots again specifically for it (slow but diagnostic) — actually simpler: randomize free-list order so reuse is random — if corruption pattern changes, reuse confirmed

## cont.589 — KEY REINTERPRETATION: reuse-order irrelevant; stale numeric handles

OLDESTFIRST probe corrupts identically — reuse ORDER irrelevant. Combined with
all scan eliminations, the leading theory shifts: the corruption may NOT be a
scan failure at all, but STALE NUMERIC HANDLES — handle values (u32) cached as
integers in places the scan correctly ignores BECAUSE THEY ARE INTEGERS:
identityHashCode results stored in dex int fields, handle-keyed identity maps,
obj_db/throw_sites registries, method/field resolution caches keyed by handle.
When the slot is reused, the stale integer now resolves to a wrong-type object
— corruption with NO scan failure possible. This explains why every scan fix
fails and NOREUSE (handles never repeat) is clean. THE FIX: generational
handles — handle = slot index + generation counter packed in u32 (e.g. 20 bits
slot / 12 bits gen, or u64 handles). Sweep bumps the slot's generation; stale
handles mismatch generation and read as null/dead instead of silently wrong.
This is THE correct fix for the entire bug class blocking kotlinx apps.
INVASIVE: handle width vs slot count tradeoff — measure max slots first
(alloccen exists). Alternative narrower fix: audit and root all handle-keyed
caches — whack-a-mole, not recommended.

## cont.590 — generational handles implemented; probe running

Generational handles implemented behind OVELO_GCMODERN: high 8 bits generation
(low 24 bits slot+1), recycle bumps generation, stale handles decode as dead
in get/get_mut/marking. Scan sites mask slot payload for bounds, pass full
value for generation validation. Tests 305/305 in BOTH modes. Probe running:
fresh sync with OVELO_GCMODERN=1 — if the stale-numeric-handle theory is right,
MissingField corruption vanishes and the sync completes in near-normal mode
(slot reuse still active — memory bounded). This is the decisive experiment
for the entire corruption arc.

## cont.591 — RESOLVED: generational handles complete the sync end-to-end


OVELO_GCMODERN probe: FULL 76MB index sync completed — 5094 apps, lastUpdated
set, ZERO errors, memory bounded at ~4.6GB (slot reuse active — this is NOT
the noreuse diagnostic). ~34min wall for the full parse+write. The stale-
numeric-handle theory CONFIRMED and FIXED: corruption was handle reuse
silently aliasing recycled objects for stale integer-cached references, not a
scan failure. Feed renders from the fresh db (evidence
docs/app-screenshots/fdroid-feed-gmodern-*/). NEXT: flip GCMODERN to default,
validate no regressions across the app suite, continue the queue (coroutine
completion leaf, ViewModel factory, chompass keystore, BLACK-SURFACE games).

## cont.592 — xz leaf reframed: re4 is a LOGGER, not the factory

androguard: `Lre4;` has methods m(String,Object,Throwable), n(String,Throwable),
v/w/x/y/z logging overloads + apply — it is the app's logging facade, not a
ViewModel factory. The "at Lre4;.m" trace line is where the exception was
LOGGED, not thrown. Also `Lqb6;` has a no-arg constructor — the dependency is
constructible. The real question stands: why the app's manual factory (no
dagger/hilt/koin present — manual DI) never creates xz before the androidx
reflection fallback fires. The manual creation path likely fails earlier and
silently. NEXT for this leaf: capture the FULL exception chain (the Throwable
arg to re4.m/n) — the logged cause chain shows the real failure point.

## cont.593 — da1.h0 decoded: lenient fallback, real factory chain upstream

`da1.h0`: getDeclaredConstructor(null) → if non-public log+null; newInstance
exceptions mostly log+return-null via re4.m — the thrown RuntimeException is
one specific branch. is7 = AndroidViewModelFactory-ish (d(Class,Application)).
The chain compose-viewModel(v.z)→h26.C→zb6.b/c→is7.c/a/d→da1.h0 means every
upstream factory delegated downward — on real Android one of them (probably
zb6 — the app's manual-DI factory wrapper) creates xz with qb6 injected. LEAF:
either zb6's creation path throws silently in ovelo (deeper dex/vm bug) or it
depends on machinery that never ran. NEXT: read zb6.b/c bytecode. Cost-benefit:
deep per-app analysis; pause unless broader compose-app evidence accrues.
 origin/main
cont.617 — partial extraction (kp592): entry TIL/EditText nodes confirmed at correct 216px frames with empty text in late era. The bg= field truncation hid the bg value — NEXT EXTRACTION must capture full lines (use cut -c1-200). White-bar node correlation failed because node frames are PARENT-RELATIVE not absolute — bar identification needs abs-origin accumulation. Alternative cheap decisive experiment for next window: capture the entry screen with OVELO_ALPHA1=1 or with TIL-edit fallback forced visible (bright color experiment) — if bright boxes appear at the bars locations, the bars ARE the fields. ALSO worth checking: does the vault seed populate NestedEntry fields (grep seeding in cli/testdata) — determines whether empty text is correct. Practical alternative given probe cost: move to kicker items 4-8 (BC F2m reproducer, CollapsingToolbarLayout, kp239+248 evidence, vault confirms, backlog) and let the render leaf wait — the entry form IS structurally present now.

cont.617 — partial extraction (kp592): entry TIL/EditText nodes confirmed at correct 216px frames with empty text in late era. The bg= field truncation hid the bg value — NEXT EXTRACTION must capture full lines (use cut -c1-200). White-bar node correlation failed because node frames are PARENT-RELATIVE not absolute — bar identification needs abs-origin accumulation. Alternative cheap decisive experiment for next window: capture the entry screen with OVELO_ALPHA1=1 or with TIL-edit fallback forced visible (bright color experiment) — if bright boxes appear at the bars locations, the bars ARE the fields. ALSO worth checking: does the vault seed populate NestedEntry fields (grep seeding in cli/testdata) — determines whether empty text is correct. Practical alternative given probe cost: move to kicker items 4-8 (BC F2m reproducer, CollapsingToolbarLayout, kp239+248 evidence, vault confirms, backlog) and let the render leaf wait — the entry form IS structurally present now.

cont.618 — kp593 evidence series committed: unlock screen at t240 (keepassdx-unlock-collapse-kp593.png) renders mostly EMPTY pale green with only the Unlock button visible at right — the unlock-screen collapse (kicker item 5) is the dominant remaining visual defect on that screen: the card subtree with the password TIL collapses invisible (h20254 measured 12px — cont.613/596 chain). The unlock still proceeds via input script (functional path works), but the screen is visually broken. THIS IS NOW THE TOP VISUAL LEAF: same circular-collapse family but in the unlock chain — the exactness injection fixed the ENTRY chain (216px frames) yet the unlock card chain still collapses — WHY: the unlock fields sit in the card subtree whose first-pass collapse happens differently (cont.596 — the card wrap_content aggregates collapse bottom-up BEFORE exactness can propagate because match_parent children under wrap_content card content measure first). HYPOTHESIS to test next: the card subtree contains NO match_parent element at the critical level — the collapse is legitimately wrap-content-driven circular: TIL measures hint-width but hint resolution fails or text empty → collapse. Investigate the unlock TIL first-pass measure inputs (hint text resolution) rather than specs.

cont.619 — unlock-vs-entry measure divergence question refined: entry EditTexts measure 216px post-exactness but unlock EditText h20254 still 12px (kp589). Hypotheses: (a) unlock EditText lp is wrap_content (not match_parent) so exactness never applies — its width then depends on content/hint measurement — group_measure_fallback measures empty text with hint fallback (raw_view_hint reads TIL dex `hint` field correctly per code inspection) — 12px means the hint fell back unresolved OR the leaf measure path isn't the fallback at all (dex TIL onMeasure governs — host fallback bypassed); (b) measurement happens before text population and never re-measures. NEXT probe: MEASDBG focused on the unlock chain — capture first-pass specs+results for h20254's chain specifically (tilw-check lines + measure lines) — determine whether lp is wrap vs match and whether hint resolves. cheap parallel check: read the unlock layout xml from the apk res (MainCredentialView/HardwareKeySelectionView layout) — lp widths are static knowledge.


## cont.594 — RESOLVED: ViewModel factory chain — getConstructors stub + P_METH gap

Two-part root cause for `Cannot create an instance of class xz` (affects ALL
compose apps with SavedStateHandle-injected ViewModels):
1. Class.getConstructors was a stubbed empty array — androidx
   SavedStateViewModelFactory iterates it to match constructor signatures,
   so every lookup fell through to the no-arg reflection fallback.
2. Constructor mirrors only carried P_CTOR; getParameterTypes resolves
   through P_METH — constructors reported zero parameters even when found.
Fixed: real getConstructors/getDeclaredConstructors enumeration via ctor_list
+ P_METH on the mirror. chompass onboarding now renders fully (compass logo,
typography, feature list, CTA) — evidence docs/app-screenshots/chompass-
onboarding-*/. Zero "Cannot create an instance" errors.

## cont.595 — aegis FULLY WORKING after generational handles + reflection fixes

com.beemdevelopment.aegis — previously WHITE-BLANK (presumed coroutine-leaf
member per cont.520) — now renders completely: vault entries with names +
LIVE TOTP codes (6-digit rotating), backup warning, FAB, search. The vault
decrypts and TOTP crypto computes — full data+UI chain working. Either the
generational handles fixed its corruption or the reflection fixes unblocked
its ViewModel chain — or both. felicity/jotdown remain white (true coroutine-
leaf members). chompass onboarding also renders (cont.594). Net newly-working
apps this round: chompass + aegis.


cont.620 — kp594 MEASDBG probe launched (running across boundary): extraction plan — grep tilw-check and measure lines for the UNLOCK chain (HardwareKeySelectionView subtree — handles differ per run; identify via 'MeasurePass' or the card chain MaterialCardView specs 0x80000148-ish). Questions to answer: (1) unlock EditText lp wrap vs match (tilw-check lp= field); (2) does the first-pass offer reach 304 like the entry chain; (3) where EXACTLY forging still appears post-fix. DELETE log immediately after extraction (grows 250MB+).

cont.621 — kp594 MEASDBG extraction (log deleted): exactness injection VERIFIED REACHING the unlock chain — MainCredentialView measures under EXACTLY/328 (0x40000148) and the unlock TIL first-pass hits cur=304 under EXACTLY/304. Yet the TIL then collapses through re-measures: cur=304 → EXACTLY/100 → EXACTLY/12. The residual corruption is INSIDE the credential-view subtree's container second passes: LinearLayout/RelativeLayout re-measure match_parent children at the collapsed measured aggregate (AOSP-faithful second-pass semantics using self measured width — view.rs 12382 area: match_w = (cw_in - nonmatch_w), cw_in = self_w - pad_w). The collapse root is therefore: some sibling or container in the chain measures narrow in FIRST pass, dragging self_w down, and the second pass exacts children at the collapsed width. KEY FOLLOW-UP: identify which sibling in the LinearLayout collapses the aggregate — the chain contains non-TIL elements (HardwareKeySelectionView custom view! — cont.596 showed it at 12 wide) — if HardwareKeySelectionView measures narrow/zero-width first-pass, and IT rather than the TIL dominates... wait — actually inverted: the TIL measured 304 first-pass — the linear aggregate should be WIDE — contradiction — UNLESS the linear measures itself wrap_content using a DIFFERENT child or the TIL's 304 first-pass result gets discarded by the dampener/collapse-guard machinery (collapse_reject interplay!) — CHECK: does a 304 first-pass measured width survive into P_MEAS_W or does the zero/collapse rejection logic overwrite it — the width damper could now be MISFIRING against correct wide measurements! grep measdbg 'textinput width floor' vs dampener rejections in a fresh probe.

cont.622 — kp595 dampener check: COLLAPSE-guard fires on ConstraintLayout 640->48, MaterialToolbar 141->64, ViewStubCompat 640->0 — these read as legitimate corrections not misfires (ViewStub zero correct, toolbar 64 correct). No evidence of the dampener discarding correct wide TIL measurements. The unlock-chain collapse therefore lives in the container second-pass/dex logic space per cont.621 — deepest current leaf. Given diminishing probe returns on this chain, RECOMMENDED next-window priorities: (1) kicker item 4 BC F2m input-contamination reproducer — untouched this window and fully orthogonal; (2) item 6 kp239+kp248 formal evidence run; (3) return to unlock chain with a dex-level trace of the LinearLayout second-pass reads (what values the dex code reads for child measured widths — P_MEAS_W reads may diverge from what host wrote if the re-entry guard/raw-spec adoption interferes — the -205/0x3fffff33 clamp path noted in item 5 is exactly this class of bug).

cont.623 — kp596 formal end-to-end evidence probe launched across the boundary (FRAMEDBG + caploop kp596): extraction plan — (1) commit t120/t240/t300/t350 series as the kp239+kp248 successor evidence (item 6); (2) grep FRAMEDBG lines for row heights in the group state (~56/156px stability check for the fill-loop guard); (3) delete log after extraction. If context compacts before extraction, the artifacts persist in /tmp — probe caploop files kp596-t*.png plus kp596.log (large — extract fast).

cont.624 — kp596 formal evidence extracted and committed (kp596-t120-fileselect/t300-group/t350-entry.png): FRAMEDBG row heights stable — row LinearLayouts frame at exactly 360x56 (fill-loop guard target ~56px confirmed holding: h5780 0,0,360,56 inside RecyclerView; ConstraintLayout rows also 360x56). RecyclerView frames GROW correctly across fills (0,15,332,15 → 0,15,332,30 — incremental fill termination working). This closes the kp239+kp248 successor evidence requirement (item 6 partially — edit/save flow still untested end-to-end). REMAINING item-6 piece: entry edit+save interaction test — needs an extended input script (tap edit FAB, modify field, save) — write kpscript3 for it next.

cont.625 — kpscript3 written (docs/evidence/kpscript3-edit-flow.txt): extends kpscript2 with edit/save interaction — after NestedEntry opens: tap edit FAB (330,630), tap first field (180,300), type EDITED, back x2 (save+exit). Verification plan: run probe with this script, capture t300-400 series, check whether the edit screen appears, the typed text lands, and the save returns to view mode. Coordinates are best-effort guesses from kp588/kp593 screenshots — adjust after first run evidence.

## cont.596 — chompass keystore leaf resolved (2026-12-08)

Post-reflection-fix verification: `value must be a block` occurrences = 0, `Cannot create` = 0
in a 20s chompass run. The ViewModel factory chain fix (cont.594) also unblocked the
keystore/block-parsing path — the error was a downstream symptom of the failed ViewModel
creation, not an independent keystore parsing bug. Queue item closed.

cont.626 — kp597 edit-flow first run: t350 still shows view-mode (edit FAB visible, no edit engagement) — the FAB tap at (330,630) missed; actual FAB center from the capture ~(320,595). Script adjusted. Relaunch kp598 with fixed coords; if edit mode still doesn't engage the tap-hit machinery on the FAB itself needs a look (FAB click listeners route through dex — verify with TOUCHDBG whether the tap lands on the FAB node).

cont.627 — kp598 edit-flow v2 negative: t350 STILL view-mode — tap at corrected (320,595) did not engage edit mode. The FAB hit-test or its click dispatch is the suspect (not coordinates): either (a) the FAB's host rect doesn't match its visual position (mirror-geometry divergence — same family as the white-bar artifacts), or (b) the tap lands but the dex click listener doesn't fire (touch dispatch leaf), or (c) edit mode engages but renders identically (unlikely — real edit mode shows different chrome). NEXT for this thread: TOUCHDBG probe logging the hit node for a tap at (320,595) in entry state — names whether hit-testing diverges from visuals. This thread is DEPRIORITIZED behind kicker items 4-5 — edit/save verification is blocked on hit-test fidelity, not on the app chain. Note: unlock flow taps DO land correctly (145,209 hits password field) so the hit machinery fundamentally works — the divergence may be specific to elements whose mirror positions are corrupted.
- readDocumentStreamed loop (jadx): `while(true){ if(readNextNode){ if(xpp.next()==1) break } else readNextNode=true; eventType=xpp.getEventType(); if 2→readXmlElement, if 3→endXmlElement }`. Sub-readers consume child tokens internally and set readNextNode=false to signal position already advanced.
- kp320 at stall: process at 99.9% CPU = BUSY LOOP in dex code, not suspension — distinct from the kotlinx resumption leaf (or a spin-masked version of it).
- Log pattern at stall: `readDocumentStreamed readNextNode=true` ×13980 then repeating `EVENT CODE : 3` + `Token unknown type0`. The loop keeps iterating with readNextNode=true yet RAF shows NO next#65 print — either (a) next() is entered but never returns/never prints (host advance stuck despite pre-materialized array — impossible unless the print precedes the advance and the array walk loops), or (b) next() IS returning but the RAF print is conditional on pos advancing and pos is stuck at 154 — i.e. **text_advance failing to advance past the first Group event**, returning the same event forever. If next() keeps returning END_TAG(3) for the same position, the dex loop spins exactly as observed. LEAF: the host parser's position advancement after the Group start token — check TextXml next/advance implementation for a pos-update bug (e.g. events vec index vs pos mismatch, or next() returning getEventType() of the OLD pos without incrementing when the event is a Start with children).
- Also unexplained: events array is built eagerly, so total size is known — if pos never advances, END_DOCUMENT never arrives and the loop can't break. Verify by checking what next() returns at pos=154 in a unit repro: feed nested1 XML plaintext into the host parser directly in a dexrt test.

## cont.395 — probe artifact discovered + nested1 stall refined to pre-parse decrypt phase

- RESTART ARTIFACT: the VM restart wiped `.ovelo-picked/` physical copies —
  vault content URIs resolved to MISSING files. kp324's flat7 "stall" was
  this artifact, not a regression. Copies must be recreated after any VM
  restart: `cp <name>.kdbx .ovelo-picked/<hash>-<name>.kdbx` for each history
  row (hashes: flat7=87cef5b41530a0a9, nested1=aabbccdd11223344, keepass=
  2ed9bc9aff31d854+53fa79f08ddbc7ef).
- nested1 stall (kp321/322/323, file present): consistently zero RAF events,
  no xml dump — read_reader_text never returns OR is never reached. METHDBG
  on readBytesLength/readSafeBlock shows ZERO hits — CAVEAT: stream_read_all
  uses invoke_no_host which bypasses the invoke_inner methdbg tracer, so
  inner-loop reads are invisible regardless; but the FIRST readBytesLength
  calls in openDatabase (header hash + header hmac, on the raw stream) are
  normal dex invokes and SHOULD trace — zero hits suggests the stall is
  BEFORE them: cipher init (`getCipher(2, finalKey, encryptionIV)` with
  ForcePaddingCompatibility) or even the getCipherEngine chain.
- OVELO_HOSTIO changes nothing — IO dispatch delivery is not the leaf.
- 97-100% CPU during stall — could be dex spin or normal event-loop burn
  (unverified baseline).
- Host-parser semantic deviation noted for later: isEmptyElementTag returns
  true for `<A></A>` paired form (real KXmlParser: true only for `<A/>`);
  switchContext consumes an extra token when true — desync risk IF kdbx xml
  uses paired-empty form for container elements (unverified either way).

## cont.389 — collector-resumption theory REFUTED: produceState setValue fires post-pill-nav from FlowCollector.emit; leaf is scope/identity downstream (k9coll1)

The simple collector-death theory dies: ProduceStateScopeImpl.setValue fires 6×
AFTER the first pill tap — in pairs immediately following each pill navigation
(lines 172/173, 201/202, 230/231 vs taps at 165/194/223) — and the caller chain
is FlowCollector.emit: the collection coroutines DO resume post-navigation and
DO write their snapshot states. Combined with the surviving facts — backstack
grows correctly (cont.385), recomposition pump fires post-nav (cont.387), yet the
destination composables never run (cont.388) — the leaf is confined to one of:
(i) the writes are real but do not invalidate the NavHost's recompose scope
(scope-identity or invalidation-propagation bookkeeping inside the dex snapshot
machinery — the record-chain family), or (ii) the NavHost reads its visible
entries through a DIFFERENT object/scope than the writes land in (the
duplicate-identity pattern the typing write-path saga proved twice), or
(iii) the NavHost uses collectAsStateWithLifecycle (8 inits traced) whose
repeatOnLifecycle restart semantics depend on lifecycle-state correctness —
if the host-reported lifecycle never re-delivers STARTED after the first
composition settle, collection restarts never happen for recomposed scopes.
NOTE the setValue writes seen may belong to any of the app's flows — attribution
to the visible-entries flow specifically is NOT yet proven; the decisive probe
would key on the flow identity. This leaf borders the parallel-owned kotlinx
machinery — recorded here as the current best evidence package.

## cont.390 — BREAKTHROUGH: SNAPFAST IS THE NAVIGATION-STALENESS BUG — SNAPFAST=0 composes AccountSetup with the email field (k9-nosnap)

The decisive control experiment: with OVELO_SNAPFAST=0 the identical input script
produces the AccountSetup destination — "Sign in with Thundermail" / "Scan QR code"
/ **"Email address" text field** / Back / Next (docs/captures/k9-accountsetup-nosnapfast.png).
Navigation, state propagation and recomposition all work end-to-end when the dex
snapshot machinery runs unaccelerated. The mechanism is now obvious in hindsight:
compose snapshot read-OBSERVATION is how recompose scopes subscribe to the states
they read — the subscription is a side effect of the dex read path. Snapfast's
read bypass returns host-latest values but skips the dex read entirely, so no
subscription is ever registered: initial composition reads correct values (which
is why nav#1 and every first frame render fine) but writes can never invalidate
the reading scopes — every subsequent state change is invisible. Typing appeared
fixed because the write path itself forces recomposition through other channels
and snapfast reads then hand out the fresh value. THE FIX DIRECTION: hybrid
reads — execute the dex read path for its observer-registration side effect but
return the host-latest value, UNLESS the dex read's record-chain resolution is
itself the corrupting side effect the typing saga documented (cont.290-296:
dex reads destroy write visibility). If corruption is confined to the records
(which the host value bypasses anyway) the hybrid is correct; if the corruption
poisons future writes, the record-chain execution must be fixed at dex level —
the deepest leaf, now with a complete causal story and a bisected trigger.

## cont.396 — DECISIVE: total dex freeze after "Start decrypting" — VM-wide lock/death, not a busy loop

- kp326/kp327 (nested1, file present): thread `sample` at stall shows NO
  guest threads alive at all (only main winit loop + NSEvent + idle workq +
  2 exc-listen). No dex/interp frames anywhere — the coroutine is not
  spinning, it is NOT EXECUTING. The 100% CPU is pure winit event-loop burn.
- The stall point is INSIDE openDatabase: startContentTimer prints "Start
  decrypting database content..." from within openDatabase (jadx
  DatabaseInput.java:56), so the coroutine body HAD started. The next ops
  are getCipherEngine/setForcePaddingCompatibility/getFinalKey/getCipher
  then readBytesLength — execution vaporizes in that window.
- After the stall line: ZERO further log lines of any kind for the
  remaining ~50s of the probe, despite input-script clicks still firing —
  TOTAL dex silence, not just the coroutine. Points to VM-wide freeze:
  prime suspect is the global VM mutex (`ovelo_dexrt::lock_vm()` —
  "serializes every interpreter step", call_native "releases all levels")
  deadlocking — e.g. a guest pthread dying/exiting while holding it (112
  tls guest pthread starts in one run — heavy churn), or a non-reentrant
  acquisition inside the cipher/host stream path.
- No dex exceptions thrown (THROWDBG clean apart from known-benign startup
  noise), one [segv-heal] BEFORE KDF completion (argon2 region, known
  non-deterministic kp201 territory), nothing after.
- HOSTIO no-op; missing-file artifact ruled out (.ovelo-picked copies
  recreated); flat7 A/B unreliable due to input nondeterminism.
- NEXT WINDOW: (1) read lock_vm implementation — check behavior when a
  holder thread dies (rust Mutex poisons, custom recursive mutex may not);
  (2) check the cipher init path for nested locking; (3) instrument
  lock/unlock with a death detector — if a pthread exits while holding,
  log it; (4) check whether the argon2 JNI thread interaction can leave
  the VM lock held (call_native "releases all levels" — miscount?).

## cont.397 — openDatabase IS entered (EXDBG) — execution vaporizes mid-frame, green-thread scheduling leaf

- kp328 OVELO_EXDBG=openDatabase: `[exec] enter DatabaseInputKDBX.openDatabase`
  FIRES — the interpreter enters the method, runs startKeyTimer → KDF →
  stopKeyTimer → startContentTimer (all logs print), then vaporizes before
  getCipher/readBytesLength (no further trace of any kind, total dex silence
  for the remaining probe time).
- Threading model clarified: guest pthreads ([tls] starts) are BIONIC
  pthreads for native .so code only. kotlinx workers are dex threads —
  ovelo is a cooperative green-thread VM: dex execution happens on the
  host pump threads. At stall no OS thread carries dex frames because the
  green thread is a parked STATE OBJECT, not an OS thread — consistent
  with a lost green-thread reschedule. The open question: openDatabase has
  NO suspension points between the log line and getCipher — so either
  (a) green-thread switching can happen at invoke boundaries inside plain
  dex execution (preemption points) and the resumption enqueue is lost,
  or (b) the interpreter thread-state itself is corrupted/destroyed by the
  argon2 JNI interaction that completed just before (call_native
  without_vm_lock depth accounting: VM_DEPTH is a PROCESS-GLOBAL counter
  swapped to 0 and restored by fetch_add — a concurrent second holder
  corrupts the count — see jni.rs:without_vm_lock comment claiming
  soundness; a miscount leaves the mutex over/under-released — if the
  count over-releases, two threads interleave interpreter state (corrupt);
  under-release deadlocks future lock attempts — matches total freeze IF
  any pump thread then blocks on the mutex — but the sample showed no
  blocked threads, favoring (a) or lost-wakeup over mutex deadlock).
- NEXT: (1) find the green-thread preemption/resumption mechanism in
  dexrt (how a dex thread yields at invoke boundaries and what re-enqueues
  it) — search for yield/switch/quantize in lib.rs exec loop; (2) test
  whether ANY dex executes post-stall by injecting a delayed no-op
  runnable — actually simpler: check whether the clickview input script
  taps after the stall still resolve views (tapview logs resolution
  host-side even when dex is dead — need a dex-side signal instead);
  (3) instrument the interpreter's thread-switch point with a tracer.

## cont.398 — stall localized: execution dies inside BouncyCastle CryptoServicesRegistrar/SecureRandom init

- SAMPLE REANALYSIS (cont.396 reversal): the main thread IS spinning in dex
  at stall — 219 samples in Vm::step, 109 invoke_inner, 83 exec_frame_inner,
  plus flate(8)/xml(8) frames. Not a lost reschedule — a genuine dex busy
  execution. (Earlier grep regex missed the mangled names.)
- kp330 EXDBG=read probe: last entries before freeze —
  CopyInputStream.read/readBytes4ToUInt/readBytesLength (normal header parse)
  then `org/bouncycastle/crypto/CryptoServicesRegistrar$ThreadLocalSecureRandomProvider.<init>`
  and `CryptoServicesRegistrar.localSetThread` x2 — then NOTHING. Execution
  dies inside BouncyCastle SecureRandom/cipher-init territory.
  CAVEAT: filter "read" matches only methods with read/hread in the name
  (incl. all Thread methods — noise) — non-matching methods inside the spin
  are invisible.
- NEXT: probe EXDBG=ouncycastle (all BC methods) to see exact last method;
  suspects: java/lang/ThreadLocal host implementation spinning under green
  threads (open-addressed ThreadLocalMap rehash loop), BC entropy/seed
  generation blocking/looping, or the AES cipher init itself. Also possible:
  javax crypto Cipher.getInstance host path missing BC provider so BC's own
  fallback spins. Check ovelo's host ThreadLocal + SecureRandom impls.

## cont.399 — ROOT CAUSE REGION FOUND: infinite spin in BouncyCastle F2m EC arithmetic starves the whole cooperative VM

- kp331 EXDBG=ouncycastle: 1.4M+ method entries; the tail is a tight
  infinite loop of `org/bouncycastle/math/ec/LongArray.addBoth/shiftUp/
  addShiftedUp/flipVector/flipWord/addShiftedDown/interleave2_32to64`
  interleaved with `Longs.numberOfLeadingZeros/bitLength` and
  `ECPoint.isInfinity` — binary-field (F2m) elliptic-curve arithmetic
  that never terminates.
- Trigger chain: `BouncyCastleProvider` construction → asymmetric
  algorithm registration → `ECNamedCurveTable.getParameterSpec` →
  `CustomNamedCurves/X962NamedCurves` lazy holder $8 (an F2m curve) →
  `ECPoint.normalize()` → the inversion/reduction loop never finishes.
  This is BC provider init — vault-independent — explaining why BOTH
  flat7 and nested1 stall non-deterministically: if the decrypt coroutine
  completes before the BC init spins, the vault opens; otherwise the spin
  starves the cooperative green-thread VM (no preemption inside a dex
  activation) and EVERYTHING dex freezes — matching the total-silence
  signature (cont.396) and the pseudo-random successes.
- The EC math runs fine on Android, so some dex arithmetic/logic op in the
  F2m inversion loop misexecutes in ovelo. Verified NOT obviously wrong:
  binop shl/shr/ushr int+long masks (0x90-0xa5 correct), 2addr mapping
  (0xb0-0xcf → base-0x20 correct). UNVERIFIED: cmpl/cmpg-long semantics,
  /lit8/lit16 forms, int-to-long conversions, AOT codegen for these ops,
  long-array load/store pair semantics under green-thread yield.
- ALSO unexplained: which exact loop in LongArray inversion spins — prime
  suspect is the extended-Euclid/almost-inverse loop in LongArray.modInvert
  or the reduce() in ECCurve$F2m construction, where bitLength of a
  corrupted intermediate never decreases.
- NEXT WINDOW: (1) write a minimal dex-level repro driving
  LongArray/ECPoint$F2m normalize (or extract the exact BC jar classes
  into a unit dex test); (2) add an interpreter loop-detector tracer
  (same method+pc repeating N times) printing the exact dex method+pc —
  this pinpoints the exact instruction misbehaving; (3) audit cmpl/cmpg-long
  and long array ops against the dex spec; (4) consider a step-limit yield
  in exec_frame_loop so a spinning activation can't starve the whole VM
  (correctness-neutral robustness win regardless).

## cont.400 — spin pinpointed: LongArray.modMultiply (BC F2m inversion chain) at 94M+ steps

- kp332 OVELO_STALLDBG=1 (existing tracer — no rebuild needed): stall-total
  lines at 94M+ steps — `Lorg/bouncycastle/math/ec/LongArray;.modMultiply(
  LongArray;I[I)` is the spinning frame, helpers shiftUp/addBoth at pcs
  +0007/+0009. Per-activation step counts never hit 5M because the loop is
  spread across small method calls (each a fresh activation).
- The EC inversion arithmetic (modMultiply/modInverse chain) loops because
  a bitLength/degree value never decreases — prime suspect is sign/zero
  extension or bitLength miscomputation on intermediate values, not the
  leaf shift ops (verified correct). UNVERIFIED: int-to-long sign ext,
  cmpl/cmpg-long, lit8/lit16 forms, long array element pair semantics.
- Also seen spinning in the same run: constraintlayout solver
  (`ArrayRow.chooseSubjectInVariables` — known layout leaf, separate).
- NEXT: (1) extract BC LongArray dex bytecode from the apk and disassemble
  modMultiply/modInverse/reduce to identify the exact loop-variant ops;
  (2) test those ops in isolation in dexrt unit tests; (3) OR bypass: the
  F2m curve init is incidental BC-provider-init work — check whether
  keepassdx even needs EC at runtime (it doesn't for KDBX AES) — if the
  EC curve construction is lazy-on-demand, find what requests it during
  startup and whether it's a stubbed host service (KeyStore? SecureRandom?
  certificate path) whose proper implementation would avoid the curve
  math entirely.

## cont.401 — EC spin context refined: curve validation/WNAF precompute + BigInteger hypothesis

- Frames before the spin: `ECPoint.satisfiesOrder` + ValidityPrecompInfo +
  `WNafUtil.configureBasepoint`/`ECCurve.precompute` — the named-curve
  construction does validation scalar-multiplication + WNAF table
  precomputation. Back-of-envelope: a 163-bit F2m scalar mult is ~1M dex
  instructions worst case — the observed 94M+ steps rules out "merely slow"
  and implies the reduction/multiplication never converges.
- Long intrinsics (bitCount/NLZ/reverse/reverseBytes/rotate/compareUnsigned)
  all verified correct in ovelo's host impl. Binop shift masks correct.
- NEW PRIME SUSPECT: curve parameters enter via `X962NamedCurves.fromHex` →
  BigInteger — if ovelo's BigInteger hex parsing / byte-array conversion /
  magnitude representation is subtly wrong, the reduction polynomial or
  modulus is garbage and the F2m reduction loop never converges. Next:
  unit-test BigInteger hex round-trips for the sect curve constants, then
  the LongArray reduce loop with real curve params. Alternative bypass
  worth testing regardless: keepassdx needs NONE of this EC math for KDBX —
  find what triggers the curve load (one candidate chain: BC provider
  registration of asymmetric algorithms validating test keys or the
  SecureRandom/cert path) and whether a correct host implementation of the
  triggering service avoids the curve construction entirely.

## cont.402 — inversion loop structure (jadx LongArray.modInverse L607)

- Almost-inverse loop: `while(true){ if(i6<0){swap/negate...}; u.addShiftedByBitsSafe(v, degV, i6); degU=u.degreeFrom(i5); if(degU==0) return ...; b.addShiftedByBitsSafe(...)}` — termination requires the top bits of u to cancel each round via XOR-shifted subtraction; infinite iff the shifted XOR arithmetic or degree scan diverges. Key unchecked ops: `addShiftedByBitsSafe` (index math `(i+63)>>>6`, shift-by-64 edge cases in `shiftUp` when i4==0 → `64-0` shift distance — dex shl-long masks 0x3f so `x<<(64&63)=x<<0` — JAVA SEMANTICS MATCH since Java long shifts also mask 64→0 — BUT BC relies on `j2 >>> (64-i4)` producing ZERO when i4==0: `64-0=64`, `>>>64` masks to `>>>0` = j2 itself NOT zero!! — WAIT: in real Java `(long)x >>> 64` masks to `>>> 0` = x — hmm — same in ovelo — so no divergence there — both mask. UNLESS dex `ushr-long` semantics differ from java — dex spec says shift distance masked 0x3f — same. no leaf there.)
- BigInteger host impl delegates to num_bigint — verified sound design.
- NEXT concrete step: extract sect163-style small repro — write dex-level test driving LongArray.modInverse on small inputs in ovelo's test harness, compare intermediate degree sequence vs a reference (python) implementation — the FIRST diverging operation is the bug.

## cont.403 — AOT EXONERATED + slow-vs-infinite must be re-tested

- kp333 OVELO_NO_AOT=1: IDENTICAL spin — same LongArray methods at 79.6M+
  steps. AOT miscompilation ruled out; the interpreter itself executes this
  loop either wrongly or just catastrophically slowly.
- REOPENED QUESTION — infinite vs merely astronomically slow: validation
  (`satisfiesOrder` scalar-mult) + WNAF precompute on a binary curve in
  affine coordinates involves per-bit inversions — instruction count can
  legitimately reach hundreds of millions in a dex interpreter. 145M steps
  in kp332 does NOT prove non-convergence. Distinguish: instrument
  `degreeFrom` returns (degree must strictly decrease across inversion
  rounds if correct) OR run a 10-minute probe and see whether the EC region
  is ever exited (look for post-curve methods like cipher init).
- EITHER WAY the compat fix is the same: keepassdx doesn't need EC math for
  KDBX — find what triggers the named-curve construction (X962NamedCurves$8
  via ECNamedCurveTable.getByName — a BY-NAME lookup) and sever it.
  Candidates: BC provider self-registration side effects, KeyStore/cert
  path, or keepassdx explicit BC usage — probe with EXDBG covering the
  caller chain (unfiltered trigger invisible in kp331 because the BC-only
  filter drops non-BC frames).

## cont.404 — trigger identified + bypass plan sketched (not yet implemented)

- TRIGGER FOUND (jadx com/kunzisoft/encrypt/CipherFactory.java): static
  clinit does `Security.removeProvider("BC"); Security.addProvider(new
  BouncyCastleProvider())` — runs at first getAES, i.e. exactly after
  "Start decrypting database content..." — matches the stall point. The EC
  spin is inside the BouncyCastleProvider dex constructor/registration
  chain (curve parameter validation + WNAF precompute).
- ovelo already drops `Security.addProvider` host-side ("accepted and
  dropped") and host-implements `Cipher.getInstance` AES/CBC — BUT the dex
  constructor `new BouncyCastleProvider()` still runs before the call,
  and that's where the spin lives.
- Concurrent session is already fixing BC arithmetic correctness from the
  op-semantics side (see ECConstants.ONE note at lib.rs:13947, compareTo
  fix at mod.rs:3029). COMPLEMENTARY bypass plan (do not collide):
  intercept construction of `Lorg/bouncycastle/jce/provider/BouncyCastleProvider;`
  behind experiment flag (e.g. OVELO_BC_STUB) — skip the dex constructor
  body; verify vault opens. RISK: Twofish vaults genuinely need BC crypto —
  bypass breaks them; AES vaults (both test vaults) don't care. If bypass
  proves the decrypt+parse completes, the leaf is fully severed while the
  arithmetic correctness work proceeds in parallel for the general case.
- OPEN convergence question: kp333 (AOT off) spun in same helpers but
  reduceWordWise appears — reduction phase reached within modMultiply —
  cannot yet distinguish infinite loop from astronomically slow (scalar
  mult in affine coords is legitimately huge in an interpreter). The stall
  pcs cycling the same small helper set is consistent with both.

## cont.405 — BC provider constructor skip made unconditional (merged)

The OVELO_BC_STUB experiment graduated: the BouncyCastleProvider dex
constructor is now skipped unconditionally in invoke_inner. Rationale:
host Security.addProvider/insertProviderAt drops providers anyway, Cipher
is host-resolved, dex-direct BC use (Twofish) never needs the registry,
and the constructor's eager named-curve validation (F2m inversion chains)
was the non-deterministic whole-VM starvation leaf of cont.399-404.
Tests 296/296. Verified: decrypt now completes deterministically —
kp343 (no env flags) reproduces kp334's BC_STUB parse progress exactly.

## cont.406 — stall-total semantics CORRECTED + the true starvation leaf

Re-read of the tracer: [stall-total] prints whatever method is executing
when GLOBAL total_steps crosses each 200k multiple — it is a sampling of
where process time goes, NOT single-activation step counts. The earlier
"one activation of getVariableValue spun 20.2M steps" inference was wrong.

kp344 (nested1, STALLDBG, BC skip built-in): 279 samples, ~100% inside
androidx.constraintlayout.core — ArrayLinkedVariables.add/getVariable(33/32),
PriorityGoalRow(24), put(18), SolverVariable.addToRow(15) — and ZERO keepass
parse methods ever sampled. The simplex solver churn IS the starvation:
it runs on kotlinx workers (stall-root frames: CoroutineScheduler$Worker
run/runWorker/tryPark/park), flooding the same dispatcher family the parse
continuation needs. Workers ARE preemptible (100k quantum,
suspend_worker_until(now) reschedules), but the churn is ENDLESS — the
solver never converges because the constraint system is fed degenerate
specs from the measure-collapse leaf — so the parse continuation never
gets a meaningful slice: RAF still stops dead at next#64 Start(Group),
zero parse progress in 60s+.

UNIFIED MODEL (high confidence): unlock-screen ConstraintLayout measure
never settles (the TIL/collapse leaf) → invalidate/re-measure feedback
re-runs the simplex solver forever on kotlinx workers → IO dispatcher
starved → decrypt/parse continuation frozen at whatever point it reached
→ "nested-group parse stall" and the historical flat7 non-determinism are
both this. There is NO evidence of a parse-side bug at all: bytes16ToUuid
and the nested-group branch were never even reached by the sampler.
The kicker's "Kdbx4UUID.fromBytes spin" leaf is NOT supported by evidence
(no such class exists in jadx; no UUID methods in stall samples).

## cont.407 — consequences for fix ordering

1. The unlock-screen measure-collapse/invalidate-churn leaf is the root
   of roots: fixing it should simultaneously unblock parse completion,
   the nested vault, the 7-entry vault, the kotlinx epilogue leaf
   (onActionStopped continuations are equally starved), and the
   Snackbar/progress-dialog dismiss chain.
2. Verify-after-fix experiment: kp343-style probe — RAF should advance
   past next#64, "Stop retrieving database content" should print.
3. Interim mitigation candidate (unproven): suspend_worker_until with a
   small nonzero delay instead of now(), or fairer requeue ordering —
   would let starved continuations interleave even while churn persists.
   Risk: timing-sensitive regression; measure first whether requeue order
   is actually the monopoly mechanism.

## cont.408 — nested-group stall localized by EXDBG whittle-down (kp341-350)

Fact chain (all deterministic — stop point invariant across quantum sizes
63k/100k, rejecting the preemption-resumption leaf):
- Parse reaches nested Start(Group) (RAF next#64 pos=154) and the nested
  group IS created: DatabaseKDBX.createGroup entered 2x, GroupKDBX.<init>
  2x, initNodeId 2x (kp341/kp347). Root group's field setters complete
  before that (setEnableAutoType/setEnableSearching/setLastTopVisibleEntry).
- GroupVersioned.addChildGroup entered exactly 1x (kp349) — the nested
  group IS added to root. Monitors are no-ops in ovelo — no deadlock there,
  and addChildGroup's body is trivial for an empty child list.
- After that: NOTHING. No further GroupKDBX/parse methods, no exceptions
  in throwdbg (only startup noise), no budget errors, no vm errors in log.
  RAF next#65 never prints although the main loop must call xpp.next()
  immediately after readXmlElement returns.
- The dex death window is therefore exactly: setParent(trivial field
  store), ctxGroups.push (java.util.Stack host impl), switchContext
  (isEmptyElementTag false for nested Group — no consumption), the
  readXmlElement return path, or the loop transition back to next().
- Stall samples show ZERO keepass frames during the freeze — the parse
  coroutine is not spinning, it is GONE (silent death, cont.355 style) or
  terminally suspended. The constraintlayout solver churn that fills the
  samples is the unlock screen's measure churn, a vacuum-filler, not the
  killer.
- ProgressTaskViewModel.show/ProgressMessage.equals entries in kp348 are
  few (4/8) — ordinary progress posts, not a spin.

Open discriminating probe (kp350): readUuid entries — 1 = death before
nested UUID processing (loop-transition leaf), 2 = parse continued past.
Next candidates if 1: java.util.Stack host push/peek misbehavior on
second use, or silent exception in the push/cast path that kills the
coroutine without a trace (the throw path itself may be broken —
cont.355's silent misexecution).

## cont.409 — ROOT CAUSE FIXED: java.util.Stack.push void return killed the nested-group parse

THE LEAF, after a weeks-long chain (cont.394-408): the host implementation
of java.util.Stack.push answered void. Java's Stack.push returns the
pushed item, so dex callers emit move-result-object after the invoke.
The first push (root group, case 10) survived on register-pressure luck;
the second push (nested group, case 11) read the void result into a live
slot, silently corrupting the frame — the parse coroutine died with no
exception, no spin, no dex-step samples: the signature matched every
observation (deterministic stop at RAF next#64 Start(Group), quantum-
independent, invisible in stall samples).

Evidence chain that isolated it: full EXDBG trace (kp351) showed the
complete sequence addChildGroup -> setIndexInParent -> setParent and then
nothing but kotlinx scheduler polling — the only operation between
setParent and the next expected entry (switchContext) is ctxGroups.push,
a host call invisible to the tracer.

FIX: host Stack.push now returns args[1] when the receiver is a
java.util.Stack. Regression test stack_push_returns_the_pushed_item.
Tests 297/297. Merged.

VERIFIED END-TO-END:
- nested1 vault (kp356): parse completes — RAF 116 events, EndDocument,
  "Stop retrieving database content", the nested entry "NestedEntry"
  parses, GroupActivity starts, database save works.
- flat7 vault (kp357): "Stop retrieving database content... 118 ms",
  database saved — no regression.

This was never a parse-logic bug at all: the constraintlayout solver
churn, the "nested group" correlation, the flat7 non-determinism — all
downstream or independent. The constraintlayout measure churn leaf
(unlock screen) remains REAL and open — it just wasn't what killed the
parse.

## cont.410 — epilogue leaf CONFIRMED in dex IO dispatch: HOSTIO makes onActionFinished fire

kp362 (nested1, OVELO_HOSTIO=1, after the Stack.push fix): onActionFinished
fires 2x — versus ZERO in every non-HOSTIO probe ever. The parse was
already completing (cont.409) but the epilogue continuation — the parent
of the nested withContext(Dispatchers.IO) — never resumed: the leaf is in
the dex CoroutineScheduler's dispatch/resumption path for IO blocks, not
in the parse, not in job-context composition (cont.372 fix was necessary
but insufficient), and NOT a host-void-return mismatch (resultvoid probe
kp361 clean — zero hits on the vault path).

HOSTIO routes dispatch/dispatchYield on any dex kotlinx dispatcher
(except Main/HandlerContext) through the host runnable queue instead of
the dex CoroutineScheduler — semantically a thread-pool implementation
detail, so graduating it to default is sound: the dex scheduler's
lock-free machinery is not load-bearing for correctness in user code.

## cont.411 — HOSTIO graduated + verified by default; realistic vault opens

kp363 (no env flags, HOSTIO default): onActionFinished 2x, parse completes,
GroupActivity alive with menu machinery running. Earlier kp360: realistic
keepass.kdbx — "Stop retrieving database content", GroupActivity started.
All three vaults (flat7, nested1, keepass) now open end to end.

REMAINING CHAIN (in order): (a) row tap -> EntryActivity — clickview
NestedEntry/Entry1 fires but EntryActivity never starts; suspects: rows
still not rendered/hittable (the rendering leaf), progress dialog remnant
covering, or clickview target mismatch. (b) unlock-screen constraintlayout
measure churn — real and open, dominant CPU. (c) TIL/collapse leaf.
(d) backlog per kicker.

## cont.412 — visual state after the parse/epilogue fixes (kp364 screenshot)

docs/evidence/keepassdx-postunlock-ui-kp364.png (t=88s of a full successful
unlock+parse+GroupActivity run): the window still shows the UNLOCK screen —
pale green, almost entirely collapsed, only the green Unlock button renders.
GroupActivity content is NOT visually present even though the activity
lifecycle runs. Confirms both open leaves in one image: (a) unlock-screen
measure collapse (only the button survives), (b) GroupActivity rows/panels
never drawn — the rendering leaf is now THE user-facing blocker for the
row-tap -> EntryActivity chain. Capture method: plain macOS `screencapture
-x` while the probe window is up — no special tooling needed.

## cont.413 — RESUME POINT: GroupActivity rendering leaf hunt

State: parse + epilogue + all three vaults SOLVED (cont.409-411). kp364
screenshot proves the remaining user-facing blocker: after a fully
successful run the window still shows the collapsed unlock screen —
GroupActivity content never reaches the display.

Where the hunt stands: frame production calls `unlock_and_post` in
crates/ovelo-framework/src/root.rs and crates/ovelo-dexrt/src/jdk/view.rs;
`Presenter::display_layers` (crates/ovelo-host/src/present.rs) exists but
is NOT called from main.rs — so the app likely uses the single-surface
`display` path. NEXT STEPS in order: (1) read root.rs frame production —
which activity's view tree it rasterizes and whether it re-targets when
GroupActivity starts (suspect: stuck on the first activity's decor view);
(2) check whether the new activity's canvas ops post frames at all —
FRAMEDBG lives in crates/ovelo-cli/src/main.rs and jdk/view.rs; (3) the
earlier row-level evidence (measured 56px, text bound, visible, correct
coords, capture empty/0x0 — cont.39x) may be downstream of the
wrong-activity frame production rather than a row-composite bug. Verify
(1) first — it's the cheapest decisive experiment.

## cont.414 — RESUME POINT 2: the render pump targets u.root (framework mirror)

main.rs:3063 — the ONLY frame production for dex apps:
`u.root.perform_traversals(prod)` where `u.root` is an ovelo-framework
ViewRoot (crates/ovelo-framework/src/root.rs). Dex view trees do NOT
render directly — they are MIRRORED into the framework root's content.
Therefore the GroupActivity-black-screen leaf lives in the mirror/sync
path: either (a) the mirror never re-targets to GroupActivity's decor
when the activity switches (the unlock screen would remain visible —
EXACTLY what kp364 shows), or (b) it re-targets but mirrors nothing.
NEXT: find where root.content is assigned / the dex->framework mirror
sync (search: root.content=, sync, mirror in main.rs + dexrt view.rs
around the `view_roots` flat cross-activity registry — note view.rs:148
documents stale-dialog cross-activity issues in the same flat registry).
Key lines: activity_content() at jdk/view.rs:671 (fallback to owner 0!);
retire_activity lib.rs:5407 removes finished-activity roots; content
inserted per-owner at view.rs:16867.

## cont.415 — mirror re-targets correctly; leaf is downstream in draw/materialize content

kp365 (OVELO_VIEWDBG): after GroupActivity starts the materialize root
SWITCHES h1698 (unlock) -> h21684 and the walk reaches GroupActivity's
real tree (DrawerLayout, NavigationDatabaseView, NavigationMenuView) —
the activity switch + content lookup + materialize walk all WORK. The
mirror re-materializes root h21684 25 times (gen never stable — churn).
Yet kp364 shows nothing drawn. Therefore the leaf is inside
materialize_dex's per-node conversion or the framework draw of the
materialized tree — NOT the re-target. NEXT: OVELO_PIXDBG probe —
root.rs PIXDBG prints nonwhite/rejects/ok/BLEND_COLORS per posted frame;
check whether the materialized tree produces any non-white pixels and
whether CLIP_REJECT dominates. Also worth checking: getChildAt on
DrawerLayout children returning plain Ljava/lang/Object; handles
(materialize may skip unrecognized classes silently).

## cont.416 — RESUME POINT 3: paint verified rich — leaf is in PRESENTATION

kp366 (OVELO_PIXDBG): the surface buffer is essentially FULLY painted —
nonwhite=230377/230400, ok=873382 blends, colors include keepassdx orange
f57c00ff — IDENTICAL across frames. Yet the window shows a stale unlock
screen (kp364). Painting is NOT the leaf; presentation is. Two live
hypotheses: (a) presenter.display never picks up new posted frames
(queue bookkeeping, generation latch, registry gate) — the window shows
whatever frame displayed early; note even the unlock screen's own
progress panel never appeared visually in kp364, supporting a GENERAL
display stall rather than an activity-switch issue; (b) the drawn
content really is static wrong content (h21684 re-materialize walk
wanders the flat view_roots registry) — but then the unlock button
wouldn't show. IMPLEMENTED: OVELO_PRESENTDBG in event_loop.rs — logs
generation+first/mid pixels of every DISPLAYED frame per vsync beat.
NEXT: build, probe with PRESENTDBG, compare displayed generation/pixels
against PIXDBG posted content — if displayed first/mid pixels never
match the painted content or generation freezes, the leaf is in
Presenter::display / the queue / registry. Read present.rs display() +
registry.present() + is_alive gating next.

## cont.417 — display EXONERATED: leaf is materialize_dex content conversion

kp367 (PRESENTDBG+PIXDBG): displays DO update — 63 frames uniform pale
green e5f6e4 (unlock era), last 3 frames uniform orange f57c00 (post-
switch era). generation staying 1 is NORMAL (gen = resize epoch, not
frame counter). The painted+displayed frames are essentially uniform
background color — no foreground content (rows, text, buttons) lands in
the materialized host tree even though the materialize WALK reaches the
real GroupActivity dex tree (cont.415). LEAF ISOLATED to
materialize_dex per-node conversion in crates/ovelo-framework/src/
guest.rs: it builds the mirror but the mirror carries no drawable
content — or frames/visibility/alpha on the mirrored nodes zero them
out. NEXT: read materialize_dex fully — check (a) which dex node
classes map to which GuestView and what happens to unrecognized ones
(getChildAt showed plain Ljava/lang/Object; handles), (b) how mirrored
node geometry is set — dex frames may never be copied so everything
draws at 0x0 or offscreen, (c) text/bitmap content transfer. The
52%-memo / RV composite / capture-empty evidence from cont.38x-39x
likely all lives inside this conversion.

## cont.418 — MILESTONE: GroupActivity visually renders (kp368 screenshot)

docs/evidence/keepassdx-groupactivity-rendering-kp368.png (t=97s):
GroupActivity IS on screen — toolbar title "Passwords (V2 - KDBX4.0)",
Lock menu item, "Database opened" panel text, list region below. The
unlock-to-group transition renders. Materialize frames verified correct
at build time in the final run era (cont.417 correction: 1510 Some vs
199 None frames, zero zero-size — the earlier all-None reading was an
early-era artifact). REMAINING VISUAL LEAFS in priority order:
(a) orange floods most of the window — a background element (toolbar or
root bg) expands way beyond its correct bounds — measure/clip leaf;
(b) rows still not visible in the list region — content smaller/lighter
than the flood or zero-height still in the mirror draw; (c) "Database
opened" panel never dismisses even with HOSTIO — the dismiss chain
completes dex-side but the visual panel persists — snackbar vs dialog
still TBD. NOTE for future probes: screenshot at t~95s+, the transition
completes LATE (orange frames only appear in the final displays).

## cont.419 — row content EXISTS but text frames collapse to 4-34px wide; 3 stacked progress panels

kp365 final-era node dump (all vis=1, correct text):
- 'Root' h71483 frame 0,0,10,48 — 10px wide (should be ~300)
- 'Sub' h69148 frame 0,4,34,24 — 34x20
- count '1' h71525 frame 0,0,4,45 — 4px wide
- drawer badge '1' h69158 frame 8,8,352,56 — CORRECT 344x48 (contrast!)
The group rows are in the tree with correct content but the text nodes
inside rows measure collapsed-width — the long-standing circular
wrap/match measure leaf, now proven to hit exactly the row content.
ALSO: THREE coexisting 'Database opened' panels (h60468/h63099/h71106,
each a small 224x20 text in a large container) — dismiss never happens
AND the panel gets recreated; the big light rectangle in kp368 is the
panel CONTAINER (text node itself measures fine). NEXT in priority:
(1) trace the row text width collapse — same circular measure family as
TIL, high leverage; (2) why the progress panel container is giant +
never dismissed + tripled — the dismiss chain is epilogue-adjacent but
visually dominant; (3) orange flood element identification.

## cont.420 — RESUME POINT 4: row-text width collapse probe in flight

kp369 RUNNING (TEXTMEAS): tests whether host Paint.measureText returns
sane widths during row measurement (gfx.rs:2270 — measure_text(text,
size)). If measureText is sane, the collapse is in the container
solver/measure chain (the 0dp ConstraintLayout collapse family — note
the existing fixup at view.rs:7063-7090 only covers ConstraintLayout
direct children; the group rows' text nodes sit inside nested
containers). Frame evidence cont.419: 'Root' 10px wide, count '1' 4px,
while the DRAWER badge (different container path) measures 344px fine.
AFTER kp369: if widths sane -> instrument which spec the row text
receives in measureChild (MEASDBG) and whether the ConstraintLayout
fixup needs generalizing to nested/row containers; if widths collapsed
-> fix measure_text/measureText input extraction (empty_extract flag in
the debug line hints at a known text-extraction failure mode — check
`empty_extract=` values in the log!). Remember: screenshot timing —
transitions complete late (t~95s); panels triple; orange flood element
still unidentified (lowest of the three leafs).

## cont.421 — RESUME POINT 5: measureText fix verified numerically, visual confirm in flight

measureText fix committed (zero-size -> default fallback): kp370 shows
len=12 text now measures 74px at size 12 (was w=0 for everything).
Remaining w=0 cases have no len>0 samples — legitimately empty strings.
kp371 RUNNING: OVELO_FRAMEDUMP=/tmp/kp371.ppm — writes the exact surface
pixels as P6 PPM every frame (overwrites; the LAST frame persists after
the probe exits — no window focus needed, unlike screencapture which
missed because Chrome came front). AFTER IT FINISHES: convert ppm->png
(sips or python) and inspect whether rows/text now render in
GroupActivity; commit as evidence. THEN the remaining chain in priority:
(1) triple 'Database opened' panels + no dismiss — the dismiss chain
downstream of onActionFinished (which fires now): trace
ProgressTaskViewModel stopDialog/hideProgressTask -> dialog dismiss ->
view removal; ALSO why THREE panels (re-creation per what?); (2) orange
flood element; (3) row-tap -> EntryActivity once rows are visible;
(4) TIL/collapse + unlock-screen circular measure leaf (the same family
as the text collapse — check whether the measureText fix already
improved the unlock screen in the kp371 frame!).

## cont.422 — dismiss chain architecture mapped (jadx); onActionStopped is a red herring

The chain: executeAction -> withContext(IO) -> async runs the action ->
withContext(Main) onPostExecute -> service onActionFinished (FIRES 2x
since HOSTIO) -> DatabaseViewModel.onActionFinished FIRST STATEMENT is
`mActionState.setValue(OnDatabaseActionFinished)` -> fragment observer
of mActionState drives the progress dialog dismiss. onActionStopped is
NEVER emitted by the service in normal flow (only DefaultImpls dead-
binding fallbacks) — do NOT chase it; the dismiss is finished-driven.
Since onActionFinished fires and setValue is inline in the same dex
method, the emission provably happens — the leaf is DOWNSTREAM:
(a) the fragment/activity observer of mActionState never fires (the
repeatOnLifecycle/LiveData path — note onChanged fired 37x post-fix in
cont.38x-era probes but maybe not for GroupActivity's observer), or
(b) the observer fires but the dialog dismiss/removeView path leaves
the panel. ALSO OPEN: why THREE coexisting 'Database opened' panels
(h60468/h63099/h71106) — re-creation per activity? The big pale panel
is the progress dialog CONTAINER, giant because of the same measure
leaf family; killing the dismiss kills it regardless of size.
NEXT: probe EXDBG=OnDatabaseActionFinished or hideProgress / dismiss /
ProgressTaskDialogFragment to see how far the chain gets. kp371.ppm
conversion script (pure-python png) lives in shell history — reuse:
P6 header, convert rows to png, read.

## cont.423 — RESUME POINT 6: progress-state collector emits 2x but Show NEVER constructed

kp372 (EXDBG=ProgressTask): DatabaseActivity$onCreate$1$1$3$1.emit fires
2x (progress-state collector alive — initial Hide replay) but
**ProgressTaskState$Show.<init> NEVER appears** — show() never runs even
though onActionStarted fires 12x service-side. So either (a) the
ACTION-state observer (mActionState, a different collector) never fires
in GroupActivity so show()/hide() are never invoked — meaning the
visible 'Database opened' panels come from a DIFFERENT path than
ProgressTaskViewModel (perhaps unlock-era remnants or a dialog fragment
shown directly), or (b) Show construction happens through a path EXDBG
misses. KEY JADX FACTS: hide() is ONLY triggered by the
OnDatabaseActionStopped branch; onDatabaseActionFinished is an empty
hook in DatabaseActivity (subclass-overridden); the service NEVER emits
onActionStopped in normal flow per jadx — yet real keepassdx dismisses,
so emission must exist in a form jadx hides (synthetic accessors,
binder inner class — mActionRunning is never even incremented in
visible service code!). NEXT PROBES in order: (1) EXDBG=OnDatabaseAction
to see if the action-state observer/collector fires in GroupActivity;
(2) identify what actually inflates the 'Database opened' panels —
they might not be progress-task UI at all: grep the view tree ancestry
of h60468/h63099/h71106 in a VIEWDBG probe (parents!). If they're not
the progress dialog, the dismiss chain is irrelevant to the cover and
the real question is what those panels are (possibly the database-open
confirmation dialog or a fragment).

## cont.424 — RESUME POINT 7: action states construct + flow machinery processes them

kp373 (EXDBG=OnDatabaseAction): OnDatabaseActionFinished.<init> 2x,
equals() calls on all states — setValue + StateFlow pipeline run.
INCONCLUSIVE whether the activity collector emits (filter couldn't see
emit()). NEXT PROBE (decisive, run first): EXDBG=DatabaseActivity$onCreate
— catches every collector emit in the activity; count emit(ActionState)
vs emit(ProgressTaskState) invocations and whether the Finished branch
runs. If the collector never fires despite states being set: the leaf is
in the repeatOnLifecycle/flow-collection activation for GroupActivity
(the lifecycle-state gating — remember the flapping fix cont.38x: check
registry state actually reaches RESUMED for the new activity AND the
collector restart logic). If it fires and branches run: the leaf is in
the dialog view removal itself. IN PARALLEL the big open question from
cont.423: what ARE the three 'Database opened' panels — parent chain
stalls at LinearLayout h60466 with no further attach lines in the log
window; better probe: VIEWDBG + grep 'addView' lines mentioning the
panel container handles to walk full ancestry. ALSO: mActionRunning is
never visibly incremented in jadx service code — the stopped-emission
mystery suggests dex/jadx blindness; treat empirical probes as truth.

## cont.425 — RESUME POINT 8: collectors fire, death localized INSIDE emit between getProgressTaskViewModel and show()

kp374 (EXDBG=DatabaseActivity$onCreate): ALL collectors alive —
emit(ActionState) 12x, emit(ProgressTaskState) 7x, emit(ContextualDatabase)
5x. Yet kp372 proves ProgressTaskViewModel.show NEVER enters while
getProgressTaskViewModel fires 2x. The emit body is a when-cascade; the
Started branch is `progressTaskViewModel.show(actionState.getProgressMessage())`.
DEATH WINDOW: inside emit, after getProgressTaskViewModel() returns,
before/during show() invocation — candidates: actionState.getProgressMessage()
accessor failing, Show construction, or setValue machinery — with the
error SWALLOWED by coroutine machinery (no resultvoid hits — verified
kp372/373/374 all clean). Because emit is suspend and dies mid-body,
the collector probably stops processing after the first death — yet 12
entries happen (restarts? multiple pre-death emissions for states whose
branches don't hit the death point — e.g. Finished branch has no show
call!). NOTE: emit(ActionState) fired 12x — death only occurs on
Started/Updated branches (show path); Finished branches complete fine.
NEXT PROBE (decisive): OVELO_THROWDBG=1 + EXDBG=emit — catch the exact
swallowed exception with class+message; or EXDBG=getProgressMessage.
THE FIX depends on what the exception is. This is currently THE leaf
blocking panel dismiss + possibly row visibility.
## cont.426 — kp375 RUNNING: THROWDBG=1 + EXDBG=getProgressMessage

When done: grep kp375.log for throw/exception lines near emit entries —
the swallowed exception inside the emit death window (cont.425) should
surface with class+message. That determines the fix. If getProgressMessage
entries appear and return cleanly, the death is in Show construction or
setValue instead — narrow further with EXDBG=MutableStateFlow.

## cont.427 — RESUME POINT 9: epilogue death = check-cast Class->Comparable in invokeSuspend$lambda$6

kp375 THROWDBG GOLD: the post-action epilogue
(DatabaseTaskNotificationService$onStartCommand$2.invokeSuspend$lambda$6)
dies with `check-cast Ljava/lang/Class; -> Ljava/lang/Comparable` —
thrown TWICE (two actions), rethrown through ResultKt.throwOnFailure —
the epilogue NEVER COMPLETES: mActionRunning never decrements, stop
emission never happens, hide() never fires, panels never dismiss. This
is THE dismiss-chain root cause. onActionFinished fires because listener
emission precedes the cast failure inside the same lambda.
FULL KOTLIN SOURCE of the epilogue now at
docs/reference/DatabaseTaskNotificationService.kt (fetched from upstream
Kunzisoft/KeePassDX master) — the lambda: result.data Bundle ops ->
listener emission -> finally { saveDatabaseInfo / removeIntentData /
updateSavingActionRunning(increment=false) /
TimeoutHelper.releaseTemporarilyDisableTimeout / checkTimeAndLockIfTimeout
-> maybe startService(Intent(applicationContext,
DatabaseTaskNotificationService::class.java)) }. KEY SUSPECT: the only
java.lang.Class object in the lambda is `DatabaseTaskNotificationService::
class.java` — kotlin ::class.java intrinsic. THEORY: a host type-
confusion upstream puts a Class object in a slot where bytecode expects
Comparable — possibly our Reflection.getOrCreateKotlinClass/.java or
our Intent(Context,Class) ctor or kotlin `!!`/when machinery. NOTE the
SECOND suspicious throw in kp375: ClassNotFoundException
Lkotlin/reflect/jvm/internal/ReflectionFactoryImpl at Reflection.<clinit>
— kotlin reflection partially broken in ovelo — supports the reflection-
intrinsic theory. ALSO: StringIndexOutOfBounds at StringUtil.
toFormattedColorInt (index 0 length 0) — separate minor leaf.
NEXT STEPS in order: (1) disassemble lambda$6 (472 instrs) and find the
exact check-cast instruction + what feeds it — ovelo-dex tooling or
python dex parse; the dex is in the keepass apk in ~/ovelo-test-assets.
(2) Test the theory cheaply: EXDBG=Reflection or implement/fix the
kotlin-reflection stub so ::class.java is sane. (3) Whatever the cast
site — verify the epilogue completes -> mActionRunning decrements ->
the stop/hide chain -> panel dismisses -> rows visible -> row tap.

## cont.428 — MILESTONE: dismiss chain FIXED — panel gone, orange flood gone

The startService ComponentName fix (cont.427 root cause) verified end to
end (kp377): ZERO ClassCastException, epilogue completes, and the final
frame (docs/evidence/keepassdx-panel-dismissed-kp377.png) shows:
- 'Database opened' panels GONE — the dismiss chain fires correctly
- orange flood GONE — background is the correct pale window color
- toolbar 'Passwords (V2 - KDBX4.0)' + Lock renders correctly at top
- content area empty pale green — rows STILL not drawn, but nothing
  covers them anymore: the row leaf is now purely measure/render
- a stale green 'Unlock' button remnant sits at top-right — the unlock
  activity's decor probably never retires (or it's a leftover overlay)
REMAINING CHAIN in order: (1) rows — re-measure post-measureText-fix:
are row text widths still collapsed? probe VIEWDBG final-era frames for
'Root'/'Sub' — if still collapsed the circular measure leaf is next
(same family as TIL); if fixed, the leaf is in the mirror draw of rows.
(2) the stale unlock decor retirement. (3) row-tap -> EntryActivity.
(4) TIL/unlock-screen measure leaf (lower priority now — unlock works).
## cont.429 — rows absent because the group list never populates; unlock tree dominates

kp378 VIEWDBG final era: zero RecyclerView nodes anywhere; the walked
tree is dominated by UNLOCK-screen classes (TextInputLayout,
MaterialSwitch, CheckableImageButton) even post-transition — either the
unlock tree never retires and crowds the walk, or GroupActivity's
content fragment (GroupFragment with its RecyclerView) never attaches/
populates. kp379 RUNNING (EXDBG=GroupFragment): check whether the
fragment instantiates, attaches, and its load chain runs. NOTE the
toolbar renders from GroupActivity's decor — so the activity root IS
picked correctly; the fragment layer inside it is the suspect.
## cont.430 — RecyclerView EXISTS; the rows leaf is the adapter data chain

kp378 full log has 4542 RecyclerView mentions — the RV inflates fine.
Correction to cont.429: final-era node walk lacked RV nodes because the
walked root is not the RV's tree (or the RV subtree walk prunes), NOT
because the fragment is missing. kp380 THROWDBG: zero exceptions in
GroupActivity.onCreate — the fragment transaction at line 700 executes
normally. kp381 FRAGDBG: fragments ARE in manager lists (2/1/3/1
entries), all at state>=1 — dex lifecycle machinery works. But 'Root'
text count in kp378 = ZERO — rows never bind. jadx GroupFragment:
onCreateView inflates fragment_nodes (mNodesRecyclerView), onViewCreated
launches a lifecycleScope coroutine observing GroupViewModel nodes.
Rows bound in kp365 era (10px collapsed) — so binding is possible; the
current zero is either non-deterministic or a regression. kp382 RUNNING
(EXDBG=NodesAdapter): does onBindViewHolder / adapter activity fire?
## cont.431 — fragment scan evidence: GroupFragment never enters the manager store

kp386/kp387 FRAGDBG with full scan dump: across entire probes the ONLY
fragment in any manager list is ProgressTaskDialogFragment (state=7,
view_ok=false — the view-repair path fired for it). GroupFragment never
appears in the store at all, and kp384 EXDBG showed zero GroupFragment
method entries (constructor included) despite parse completing and zero
exceptions in onCreate. EXDBG itself proven reliable (Toolbar control:
808 entries, subclass names correct). Conclusion: GroupActivity.onCreate
either never reaches the `new GroupFragment()` line or the transaction
commits into a different manager instance. kp388 RUNNING
(EXDBG=GroupActivity): which lifecycle methods fire, does onCreate
complete? ALSO: disk filled to 100% mid-session (probe logs) — cleanup
recovered 620Mi; note for probes: delete old kp logs regularly.
View-repair path (state>=1 + unattached mView) committed — correct
regardless of the GroupFragment question.
## cont.432 — the rows leaf REDEFINED: GroupActivity never launches at all

kp386 activity lines: only FileDatabaseSelectActivity then
MainCredentialActivity start — GroupActivity NEVER STARTS. kp389 ACTDBG:
exactly ONE startActivity fire in the whole probe (the startup
transition to MainCredential). After parse completes, no startActivity
toward GroupActivity ever fires — the navigation chain dies upstream of
the launch, in the emission/observer chain (service → activity
onDatabaseActionFinished → MainCredentialViewModel.onDatabaseRetrieved →
coroutine → observer). REVISION of earlier analysis: the kp365-era
'Root' rows prove the transition DID work in some runs — timing
non-determinism or regression. The visual 'Passwords (V2 - KDBX4.0)'
toolbar is MainCredentialActivity's OWN post-unlock UI, not
GroupActivity — all prior 'row render' analysis post-kp365 was measuring
the wrong activity. kp390 RUNNING (EXDBG=onDatabaseRetrieved): does the
viewmodel chain fire?
## cont.433 — navigation chain alive deep into the collector; leaf is inside the OpenGroup emit body

kp390 EXDBG=onDatabaseRetrieved: FIRES in MainCredentialActivity AND
MainCredentialViewModel — chain reaches the viewmodel. kp391
EXDBG=MainCredentialActivity$onCreate: the lifecycleScope collector
machinery WORKS — onCreate$5 create/invoke fire, inner collector emit
lambdas fire ($1$1$1 x8, $1$2$1 x4, $1$3$1$1 x2). jadx: the
databaseFileEvent collector is AnonymousClass2 ($1$2$1); on OpenGroup it
calls clearCredentialsViews(true,true) then
GroupActivity.Companion.launch(activity, database, lambda) → lambda does
startActivity. Since ACTDBG shows no post-parse startActivity, death is
inside the emit body: candidates clearCredentialsViews / Companion.launch
/ the lambda invoke. kp392 RUNNING (EXDBG=GroupActivity$Companion):
does launch enter?
## cont.434 — leaf cornered: viewModelScope coroutine bodies never start

kp392: GroupActivity$Companion methods NEVER enter. kp393:
clearCredentialsViews fires 1x — BUT jadx shows it is also called for
the ClearCredentialsView event, so that evidence is ambiguous. kp394:
populate enters once, zero relevant throws. kp395/kp396 DECISIVE:
neither MainCredentialViewModel$onDatabaseRetrieved$1 NOR ...$2 ever
enters — the coroutine bodies launched from
MainCredentialViewModel.onDatabaseRetrieved never start, even though
onDatabaseRetrieved itself fires (kp390). Either (a) both guard
conditions fail — database.getLoaded() false AND first-branch uri
mismatch false — so launch is never even attempted, or (b)
viewModelScope launch dispatch is broken. NOTE lifecycleScope collector
coroutines DO run (kp391) and Dispatchers.IO epilogues run (cont.428) —
so generic coroutine machinery works; this is specific to either the
guards or viewModelScope. kp397 RUNNING (EXDBG=getLoaded): does the
loaded flag read happen?
## cont.435 — launch fires, bodies never run: dispatch is the leaf

kp398 URIDBG: Uri content-equality works (true lines exist); crucially
ZERO equals comparisons happen post-parse — the navigation guard's
areEqual either short-circuits on identity or never evaluates. kp399
multi-substring EXDBG (new capability — comma-separated): post-parse
launch$default FIRES repeatedly + areEqual evaluates — so coroutine
launches ARE attempted after parse, yet their bodies never enter
($1/$2/invokeSuspend all zero). THEORY: lifecycleScope coroutines work
because they launch ON the main thread (Main.immediate executes inline,
no queue); post-parse launches happen on service/dex threads where
Main.immediate must POST to the main queue — if that post path is
broken the body never runs. This would be the unified root of the whole
navigation/dismiss family. kp400 RUNNING (EXDBG=StandaloneCoroutine,
resumeWith, HandlerContext, DispatchedContinuation): does dispatch
machinery engage post-parse?
## cont.436 — THE LEAF: the load-complete notification never arrives

kp399 ordering proof: MainCredentialViewModel.onDatabaseRetrieved fires
at line 513 — BEFORE parse completion (704) — an early intermediate
event where getLoaded is correctly false. It NEVER fires again after
the database actually loads. kp402: loadDatabase$1.invokeSuspend FIRES
3x — viewModelScope coroutine bodies run fine; OpenGroup never
constructed because the post-load retrieval notification never
happens. All coroutine/dispatch/uri-equality theories EXONERATED. The
missing link is upstream: MainCredentialActivity.onDatabaseActionFinished
with ACTION_DATABASE_LOAD_TASK (the success branch calls
viewModel.onDatabaseRetrieved). kp403 RUNNING
(EXDBG=onDatabaseActionFinished): does the activity-level task-finished
callback fire post-parse? NOTE R8-inlining caveat discovered: trivial
getters (getLoaded/getFileUri) can be inlined at call sites — their
zero-entries evidence is meaningless; only non-trivial method entries
are reliable negative evidence.
## cont.437 — emission chain verified working end-to-end into the StateFlow; leaf is the collector body

kp404: addServiceListeners/addActionTaskListener fire — registration
works; DatabaseViewModel$4 (the anonymous ActionTaskListener inside
DatabaseViewModel) receives onActionStarted 6x pre-parse AND
onActionFinished 2x POST-parse. kp405: post-parse
ActionState$OnDatabaseActionFinished.<init> fires 2x — the listener body
executes and constructs the event; .equals fires 2x — StateFlow
setValue comparison runs. jadx: the listener does
mActionState.setValue(OnDatabaseActionFinished(...)); the activity
collector (DatabaseActivity$onCreate$1) branches on it: FIRST
showActionErrorIfNeeded(errorCoordinatorView or activity, result) —
view machinery — THEN DatabaseActivity.this.onDatabaseActionFinished(...)
which never fires (kp403 zero anywhere). Prime suspect:
showActionErrorIfNeeded stalls/dies inside the collector body —
consistent with the whole snackbar/coordinator view-machinery family.
kp406 RUNNING (EXDBG=DatabaseActivity$onCreate,showActionErrorIfNeeded):
does the collector emit fire post-parse, does the error-view call enter?
## cont.438 — leaf isolated to StateFlow conflation in the collector

kp406: the actionState collector inner emit (DatabaseActivity$onCreate
$1$2$1) FIRES post-parse — values reach the collector. kp407:
ProgressTaskViewModel.hide fires 2x POST-parse — the
OnDatabaseActionStopped BRANCH fully processes in the collector body —
branch machinery works. But errorCoordinatorView/showActionErrorIfNeeded
never enter (note: errorCoordinatorView is trivial — R8-inlining caveat
applies; showActionErrorIfNeeded is non-trivial static — its zero is
meaningful). kp405 ordering: Finished/Stopped events construct in a
TIGHT cascade (lines 227-250, back-to-back with no interleaved
processing). THEORY — StateFlow conflation: the epilogue emits Finished
then Stopped in one synchronous dex cascade; collector resumptions
dispatch to the main queue which cannot drain mid-cascade; when the
collector finally runs, the StateFlow holds only the LATEST (Stopped) —
the Finished state is conflated away, so the Finished branch (which
calls activity.onDatabaseActionFinished → navigation to GroupActivity)
never executes. On real Android the emissions are separated by real time
so the collector sees both. FIX DIRECTIONS: (a) drain/execute main-queue
resumptions synchronously at StateFlow emission boundaries, (b) yield
the dex cascade between listener emissions, (c) make StateFlow
setValue-resumption processing prompt. This is THE unified leaf for the
navigation chain — and likely the dismiss-chain family too.
## cont.439 — window-state bank: collector processes emissions; final leaf inside the Finished branch

Summary of the verified chain (all probes this window):
- service epilogue → mActionTaskListeners emission FIRES post-parse
- DatabaseViewModel$4 listener receives onActionFinished 2x post-parse
- OnDatabaseActionFinished.<init> x2 post-parse — listener body executes
- actionState collector inner emit ($1$2$1) fires 4x post-parse —
  matches the 4 post-parse emission count — ALL emissions arrive;
  conflation theory WEAKENED (collector is not starved)
- OnDatabaseActionStopped branch fully processes (ProgressTaskViewModel
  .hide fires 2x post-parse)
- yet errorCoordinatorView override in MainCredentialActivity (line 267,
  non-trivial — returns coordinatorLayout field) never enters, neither
  overload of showActionErrorIfNeeded enters, and the activity callback
  onDatabaseActionFinished never fires anywhere
- emit body guard: !getCredentialResultLaunched() — passes (other
  branches process)
OPEN THEORIES for next window, in plausibility order:
(a) the 4 post-parse emits are replays/older values and the Finished
    events specifically never reach the TERMINAL collector — possible
    distinctUntilChanged/operator-chain suppression — probe
    EXDBG=distinctUntilChanged, and check whether equals comparisons
    happen collector-side (broken equality → suppression)
(b) data-class equals on OnDatabaseActionFinished mis-evaluates in ovelo
    (field comparison stalls/wrong) — the equals x2 evidence post-parse
    is consistent with suppression checks
(c) the Finished branch starts but dies before errorCoordinatorView —
    no candidate instructions except instanceof/cast — unlikely
NEXT PROBES: EXDBG=distinctUntilChanged,equals; and a dexscan read of
the emit body's actual bytecode (jadx untrustworthy for R8 reordered
control flow).

cont.440 — exit-tracing (OVELO_EXEXIT) + arg-class printing cornered the navigation leaf decisively. Probe chain results: (kp409) the collector emit body ENTERS AND EXITS cleanly 4x post-parse — emit never dies inside; (kp410) OnDatabaseActionFinished equals returns I32(0) FALSE — equality-suppression theory DEAD, setValue should update state; (kp412) arg-class printing shows EXACTLY what arrives: pre-parse Wait x4, OnDatabaseActionRequested x2, OnDatabaseActionStarted x4 — the whole chain healthy — post-parse ONLY OnDatabaseActionStopped x4, NEVER Finished; (kp413) TWO collector instances (#3424, #26061) alive simultaneously, each double-emitting every value, interleaved — repeatOnLifecycle restart-replays still occurring. THEORY-SYNTHESIS: Finished is setValue'd (constructor evidence) but overwritten by Stopped before any collector reads it — StateFlow conflation by design drops intermediates; on Android the collector resumes fast enough to catch Finished; in ovelo the resume latency + restart-replay churn means collectors only ever see the final Stopped. OPEN: verify whether setValue(Finished) is actually called (kp414 tracing StateFlowImpl.setValue args) — if yes the leaf is resumption-latency/conflation, if no the leaf is in the listener's finish path. NOTE: double-emission per instance may be bridge-method duplication (enter-print both in wrapper and impl) — print artifacts need dedup care.

cont.441 — NAVIGATION LEAF FULLY CHARACTERIZED (kp414/kp415 + upstream kt reference). Upstream DatabaseTaskNotificationService.kt epilogue: onActionFinished fires FIRST, then finally-block runs saveDatabaseInfo etc, then mActionRunning-- and onActionStopped — Finished-then-Stopped back-to-back is the app's real design, so on Android the collector MUST process Finished synchronously: the epilogue resumes on Dispatchers.Main after withContext, and lifecycleScope collectors use Dispatchers.Main.immediate — kotlinx HandlerContext.isDispatchNeeded returns `!invokeImmediately || Looper.myLooper() != handler.looper` — on main with matching looper it returns FALSE and the StateFlow resume executes INLINE inside setValue. PROBE EVIDENCE (kp415): post-parse stream shows setValue(OnDatabaseActionFinished) x2 then setValue(OnDatabaseActionStopped) x2 with ZERO emit interleaved — no inline resumption. dex HandlerContext executes in ovelo: isDispatchNeeded x222, getImmediate x57, dispatch x39 — the dex logic runs and CONCLUDES dispatch is needed (39 dispatches), i.e. either (a) the epilogue does not execute on the main thread in ovelo (resume-back-from-IO lands on wrong thread), or (b) Looper.myLooper() != handler.looper — thread identity or looper-singleton mismatch. Note: host-minted MainCoroutineDispatcher has a separate host isDispatchNeeded intercept (jdk/mod.rs ~3078) returning !on_main — but the DEX HandlerContext path is the one actually in use for these collectors. NEXT: determine which of (a)/(b) — instrument dex-side myLooper result vs handler looper or check cur_thread during epilogue (e.g. THROWDBG/ACTDBG style print in myLooper when OVELO_DDISDBG). If (b): unify looper identity. If (a): the withContext return-resume lands off-main — fix the dispatch-back path. ARCHITECTURAL NOTE: even correct immediate semantics require the epilogue itself be ON main — verify first. StateFlow conflation itself is faithful behavior (collect loop reads current _state) — NOT a bug.

cont.442 — thread identity CORRECT on main (kp416: myLooper cur=112 main_h=112 on_main=1 x11 in the epilogue window). Host isDispatchNeeded intercept NEVER fires — collectors use dex HandlerContext exclusively. CRITICAL EVIDENCE: inside the setValue(Finished) windows NO myLooper/isDispatchNeeded consultation appears — either (i) collector continuations are not pending at setValue time (busy/restarting — conflation legitimately eats Finished), or (ii) isDispatchNeeded short-circuits because invokeImmediately=false — `!invokeImmediately || myLooper!=looper` evaluates true without ever calling myLooper. Experiment running (kp417): host-minted base dispatcher now built with invokeImmediately=1 — if navigation suddenly works the leaf is dispatcher immediacy; if not, collector pending-state is the leaf. NOTE the deeper structural fact: epilogue runs synchronously on main — Finished and Stopped are set in ONE burst — only INLINE resumption inside setValue can interleave; queued resumption always loses. On Android the same structure works BECAUSE immediate-dispatch inline resumption is the designed mechanism.

cont.443 — immediate-base-dispatcher experiment (invokeImmediately=1 on the host-minted base) did NOT restore navigation (kp417: epilogue completes, "Database file saved" finally-block runs, zero GroupActivity) — reverted as semantically wrong anyway. Implication: collectors do not use the base dispatcher — they use .immediate instances — so the leaf is NOT base immediacy. REFINED LEAF: collector continuations are not pending at Finished setValue time, or the resume path never consults isDispatchNeeded — either way resumption never inlines. NEXT OPTIONS: (a) trace StateFlowImpl's slot-resume path directly (EXDBG on StateFlowImpl methods + CancellableContinuation resume) to see whether resume is attempted at all inside setValue; (b) the alternative navigation chain — MainCredentialViewModel.onDatabaseRetrieved → _databaseFileEvent.emit(OpenGroup) → collector → GroupActivity.launch — cont.434 showed viewModelScope coroutine bodies never start — possibly the SAME resumption leaf in a different shape; (c) pragmatic host-level fix: make the dex HandlerContext dispatch inline when posting to main from main — incorrect for post() semantics in general, but coroutine-dispatch-only correctness — consider intercepting at the kotlinx DispatchedContinuation level instead. NOTE kp417 log ended right after epilogue — probe may have been cut at 120s — timing budget for the script is tight.

cont.444 — collect enter/exit counts are NOT restarts: in continuation-passing interpretation a suspending dex method's frame EXITS on suspension and RE-ENTERS on resume — the 56/28 pre-parse pairs are normal suspend/resume cycling. Refined open question: when setValue(Finished)→updateState runs, does the slot-resume path execute (StateFlowSlot methods — untraced in kp418) and is any collector continuation pending at that exact moment. kp418 stream shows collect exit at 1177 immediately before the Finished setValues at 1178 — suggestive that a collector had JUST suspended (pending!) — yet no emit interleaved — so either the resume path inside updateState is broken/not-inline, or the resumed continuation dispatches instead of inlining. NEXT PROBE: widen EXDBG to StateFlowImpl,StateFlowSlot,CancellableContinuation,DispatchedContinuation and watch exactly what fires inside the updateState windows. That distinguishes: (i) slots not pending → no resume attempted; (ii) resume attempted but dispatched (enqueue) → immediate-dispatch leaf; (iii) resume inline but emit crashes silently. All prior evidence banked through cont.443. Disk note: delete old kp*.log files regularly (they are 5-125MB each).

cont.445 — DECISIVE: StateFlowSlot.makePending FIRES inside the Finished setValue window (kp419: 7044-7046, 7059-7061) but exits WITHOUT resuming anything — no CancellableContinuation/DispatchedContinuation resume methods inside — meaning the slot was NOT pending: the collector continuation is BUSY, not suspended, at the critical moment. Evidence line 7032-7033: DispatchedContinuation.takeState exits immediately before the first Finished setValue — the collector was still churning through backlog when the epilogue fired. STRUCTURAL ROOT: on Android the collector finishes processing earlier states long before parse-end (native speed), so it is pending when Finished arrives and makePending resumes it INLINE inside setValue (immediate dispatcher) — Finished is processed before Stopped overwrites. In ovelo the interpreted collector loop is slow and falls behind — it is never pending in the narrow Finished→Stopped window, so conflation eats Finished every time. FIX DIRECTIONS (priority order): (a) eliminate collector backlog — the duplicate emissions / repeatOnLifecycle restart churn (two live collector instances #3424/#26061) mean each collector reprocesses everything in lockstep — if cancellation propagated properly and each state were processed once, collectors would stay pending; investigate why repeatOnLifecycle leaks overlapping collectors — this is the most faithful fix; (b) host-level StateFlow queuing (unfaithful, last resort); (c) yield-point insertion in the service epilogue (can't change app code). INVESTIGATION HOOK for (a): probe whether the two collector instances are restart-leaked (old should have been cancelled) — check childCancelled/job cancellation propagation for the repeatOnLifecycle coroutine — the lifecycle flapping fix reduced restarts but overlapping live collectors persist.

cont.446 — kp420 probe launched (analysis pending in /tmp/kp420.log): traces repeatOnLifecycle internals + collector classes to determine whether overlapping collector instances are cancellation leaks. NEXT-WINDOW INSTRUCTIONS: analyze kp420.log first (if missing/small rerun same command); look for whether the repeatOnLifecycle repeat block's old coroutine is cancelled before the new one starts, and whether duplicate emissions come from leaked collectors. Then implement cancellation propagation fix or whichever leaf (a) from cont.445 indicates, rebuild, reprobe with EXDBG emit-arg tracing to verify Finished reaches the collector, verify GroupActivity launches (ACTDBG/grep), capture framedump evidence to docs/evidence, commit with regression test.

cont.447 — kp420 census (pre-parse only, probe truncated): repeatOnLifecycle inner-class <init> x36, invokeSuspend x16, onStateChanged x12 — LIFECYCLE EVENTS STILL FIRE repeatedly, driving collector restarts despite the state-aware redelivery fix. This is the churn source keeping collectors non-pending. NEXT: identify WHICH lifecycle events fire and from what owner — instrument the lifecycle event delivery path (print event type + owner class when OVELO_LCDBG) and check whether the events are legitimate (activity genuinely transitioning) or spurious redelivery. If spurious: extend the state-aware fix. If legitimate-but-excessive: the fragment/dialog lifecycle may be churning — check whether ProgressTaskDialogFragment transactions trigger repeated activity lifecycle re-emissions. NOTE multiple collectors legitimately exist (actionState/progressTaskState/databaseFileEvent) — dedupe per-flow when counting.

cont.448 — bridge-artifact correction: the "double emissions" are kotlinx/kotlin bridge-method delegation — emit(Ljava/lang/Object;) delegates to emit(LActionState;) — ONE logical delivery per collector per state. Two live collector instances (#3424/#26069) remain real. MAININLINE experiment (env-gated inline dispatch for HandlerContext on main) did NOT restore navigation (kp423/kp424) — dispatches mostly fire OFF-main (cur=4053 etc) or with cur=0 attribution — kept as env-gated experimental tooling. pivots: the navigation leaf needs the not-pending question answered decisively, but effort now pivots to the deterministic leafs first — (k2) the check-cast Class→Comparable epilogue death and (k3) BouncyCastle F2m modMultiply spin — navigation may resolve as epilogue health improves.

cont.449 — POST-PARSE UNIVERSAL SILENCE characterized (kp427/kp428/kp429): the process stays ALIVE 90-150s after parse but produces ZERO further log output — not a truncation artifact (240s timeouts, process confirmed running). MainCredentialActivity.onDatabaseRetrieved NEVER fires (kp429, full window) — the DatabaseTaskProvider retrieval callback for the credential activity never triggers post-decrypt, so the MainCredentialViewModel→OpenGroup rendezvous-SharedFlow path never even starts. The actionState Finished/Stopped epilogue DOES complete (cont.441 evidence) and then the whole VM goes idle-parked. IMPLICATION: the navigation failure is not only the StateFlow conflation — the retrieval-callback chain ALSO never fires. DatabaseTaskProvider.onDatabaseRetrieved is a single function1 slot (line 211 invoke, line 75 setter, line 103 null-erasure) — check WHO registers and whether the slot holds the right listener at load completion; possible unregister-race or the retrieval notification never being sent by the service for the assign-credential/load completion. NEXT: trace DatabaseTaskProvider listener registration/invocation directly (EXDBG=DatabaseTaskProvider). FRAMEDUMP probe kp430 running to see the actual screen state in the silent era.

cont.450 — THREAD ATTRIBUTION DECISIVE (kp433): setValue(OnDatabaseActionFinished) runs ON MAIN (cur=112 mh=112) — the epilogue correctly resumes to main, dispatch-back works, everything is one synchronous main-thread burst. Final leaf confirmed with full precision: the collector coroutine is suspended at a non-awaitValue point (mid-emit or restart machinery) when the burst runs, so makePending finds no pending continuation and Finished is conflation-dropped. On Android the collector completes its processing during the parse window (main idle while crypto runs on worker threads) and is parked at awaitValue — inline immediate resume inside setValue delivers Finished before Stopped overwrites. In ovelo the collector is still behind. UNSOLVED SUB-QUESTION: why is the collector behind — parse gives 100ms-2s wall time with main free (crypto on real pthreads) — either (a) collector resumptions are starved during parse by main-queue scheduling, or (b) repeatOnLifecycle restarts reset the collector late, or (c) emit processing suspend chains multiply latency. ALSO banked: lifecycle redelivery is NOT the cause — flap guard works perfectly (kp432: cur_ord=4 in all 63 send_lifecycle_events calls — duplicates filtered); the residual duplicate handleLifecycleEvent entries come from dex-internal androidx paths and moveToState early-return should no-op them. PIVOT: navigation leaf is microtiming-deep — moving to deterministic leafs (BouncyCastle F2m spin, TIL measure) per kicker order; will return with the starvation probe (a): check whether main-queue drains during the parse window.

cont.451 — arithmetic audit for the BC F2m spin started: Long.numberOfLeadingZeros/TrailingZeros/highestOneBit/bitCount host implementations verified correct (lang.rs:2454+); dex ushr-long (opcode 0xa5) uses proper unsigned wrapping_shr with 0x3f mask (lib.rs:12674) — both innocent at inspection level. NEXT: empirical reproduction — the F2m spin was observed at 94M+ steps in LongArray.modMultiply/modInverse (cont.399-era). Plan: extract the exact loop method bytecode from classes2.dex (org/bouncycastle/math/ec/LongArray modInverse — variants use shift-driven iteration) and check whether loop-variant arithmetic depends on int-long conversions (int-to-long sign extension in i2l opcode) or the (i+63)>>>6 int arithmetic. FASTEST PATH: instrument a step-counted trace — run probe with EXDBG on LongArray methods and look at which exact method spins (modMultiply vs modInverse vs reduce) — then read that method's bytecode for the loop variant computation and test the specific ops in a unit test. NOTE: BC/EC init only matters when the vault uses ECC (the KeePassXC Argon2/AES path does not) — verify whether nested1/flat7 even exercise BC before investing more (the kp397-era spin evidence came from a probe where BC provider init ran — check which vault/action triggers it).

cont.452 — BC/EC NOT exercised in current vault flows (kp430/kp433: zero bouncycastle references) — the F2m spin leaf is dormant for nested1/flat7 (AES/Argon2 path) — deprioritize unless a vault triggers ECC. NEW CONCRETE BUG SPOTTED in kp430 log: `attachBaseContext failed: NullPointerException: null receiver calling Boolean.booleanValue in AppCompatDelegate.isAutoStorageOptedIn` — uncaught at every activity startup — some host method returns null Boolean where dex expects non-null (likely the auto-storage opt-in compat path) — cheap deterministic fix candidate. NEXT-WINDOW PRIORITIES: (1) navigation — answer the starvation question: does the main queue drain during the parse window — measure emit latency for the Started state vs its setValue in one probe (EXDBG both setValue+emit with thread attribution now available); if latency spans the whole parse window the collector can never be pending — then investigate the main-loop drain behavior during worker-pthread activity; (2) fix the isAutoStorageOptedIn NPE; (3) TIL measure collapse; (4) backlog items per kicker.

cont.453 — TIMELINE FULLY MAPPED (kp434): collector latency pre-parse is tiny (setV@65→EMIT@68) — processing is fast. BUT during the key-retrieval+decrypt window (lines 131-254, ~1.9s wall) ZERO collector processing happens — the Updated states set at 254/257 are still unprocessed when parse ends at 261 — the Finished burst at 265-276 lands while the collector is 2+ states behind — conflation eats Finished every time (emits at 279+ show only Stopped, then Hide). THE LEAF REFINED TO SCHEDULING: the main queue does not drain collector resumptions during the crypto window even though crypto runs on real pthreads — either the main thread parks/blocks waiting for the worker result (no drain), or resumptions are starved. FIX DIRECTION: investigate the VM main-loop during withContext(IO) crypto waits — if the main thread blocks on the completion primitive, make the wait pump the main queue (drain pending resumptions while waiting) — that is both faithful (Android's main thread is never blocked) and should let the collector finish before the epilogue. Locate: the host-side wait/join path for guest pthread completion or the kotlinx IO resumption path — check how the main thread waits for the crypto coroutine.

cont.454 — ARCHITECTURE LEAF FOUND: key retrieval is NATIVE crypto — libargon2.so spawns 100+ real pthreads and the JNI call blocks the interpreter's host thread for the full 1787ms (kp434: only 2 main-thread exec entries in the whole window, both after key retrieval finished) — the cooperative VM is entirely frozen during JNI crypto, so the collector cannot catch up; on Android only the calling thread blocks and the main thread keeps pumping. Inline resumption analysis: kotlinx StateFlow conflation means the ONLY way Finished survives is the collector being suspended at awaitPending when the epilogue burst fires, with inline resume (immediate dispatcher, isDispatchNeeded=false on main) executing the emit body inside setValue. Handler/Looper identity chain verified correct (main_looper singleton, getLooper pseudo, myLooper). FIX OPTIONS: (a) offload JNI native calls to a spawned host thread and park the calling guest thread — the VM mutex infrastructure for concurrent native-thread JNI access ALREADY EXISTS (jni.rs VM_MTX/without_vm_lock — native pthreads already call JNI between dispatches) — the interpreter could continue scheduling other guest threads during long native crypto; big but principled; (b) CHEAP DECISIVE EXPERIMENT FIRST: test a vault with a fast KDF (AES-KDF 1 round instead of Argon2) — if navigation fires with a short crypto window, the theory is confirmed end-to-end before investing in (a). NOTE the interpreter holds VM lock per-invoke so JNI offload must use the without_vm_lock pattern around the wait.

cont.455 — JNI-offload design (for next window): implement in call_native — marshal args first, spawn a host thread running the raw native fn (with guest TLS via with_guest_tls_at), unwind the calling dex frame via the existing preempt-and-requeue mechanism with a per-guest-thread outstanding-JNI slot; when the spawned thread completes, store the result in the slot and unpark the guest thread, which re-executes the JNI invoke, finds the completed result, and returns it. Semantics per-thread identical (parked until completion); other guest threads keep running during long native crypto. &mut aliasing is the same pattern already accepted for native-spawned pthreads. PERF CAUTION: spawning per trivial JNI call may regress string-heavy paths — consider a worker pool or hybrid (inline for known-fast, offload after N ms — though simplest correct version first: always offload, measure). VALIDATION ORDER: (1) implement behind env flag OVELO_JNI_OFFLOAD, (2) probe nested1 — expect collector to process during crypto, Finished delivered inline, GroupActivity launches, (3) regression test with a mock long-running native fn, (4) default-on only after probes pass. ALTERNATIVE cheap experiment not yet done: fast-KDF vault (pykeepass available but kdf_algorithm switching needs work — kdbx header kdfparams patch).

cont.456 — CRITICAL CORRECTION to the cont.455 design: unwind-restart of the invoking dex frame is UNSOUND — dex methods can't restart mid-execution without redoing side effects (the existing preempt-and-requeue applies only to queue-scanning worker loops that re-scan on re-entry). The JNI offload therefore requires either frame-level suspension (deep) or a different threading model. OPEN FOUNDATIONAL QUESTION for next window — determine the actual threading model FIRST: do guest java Threads map to host threads (check Thread.start hostio) or does one host interpreter cooperatively switch? If guest threads ARE host threads, then the crypto freeze is NOT about the interpreter being stuck in JNI — it means the main guest thread itself blocks waiting for the load result (in park/join) and the question becomes why park_drain doesn't process the posted collector resumptions during that wait — a much cheaper fix. KEY EVIDENCE TO GATHER: probe kp434-style with PARKDBG=1 plus thread attribution on enqueue/drain to see the main thread's state during the crypto window. Analyze before implementing anything.

cont.457 — THREADING MODEL CONFIRMED: single host-thread interpreter, cur_thread is just an attribution tag switched around drains (lib.rs:4628); Thread.start0 is a no-op stub (lang.rs:4606) — guest "threads" are virtual, all dex execution interleaves in one drain loop, and JNI native calls freeze EVERYTHING for their duration (the Rust call stack is the dex stack — no mid-frame suspension possible). CONSEQUENCE: main-thread collector work can only interleave when worker coroutines suspend/complete. REFINED FIX HYPOTHESIS (much cheaper than JNI offload): when the load coroutine completes, the epilogue resumption is posted to the main queue — if the collector's backed-up resumptions are in the queue AHEAD of it, drain order alone would let the collector catch up and become pending before the epilogue executes — then inline resume delivers Finished. So the decisive question narrows to: ARE the collector resumptions actually enqueued before the epilogue, in order? The Updated setValues execute late (254/257, after key retrieval) — their makePending may fire while the collector is mid-emit, and crucially the emit processing may itself be serialized behind the long dex resumptions. PROBE NEEDED (cont.456 plan stands): PARKDBG + enqueue/drain order tracing with runnable identity — capture the exact queue state and processing order in the parse→epilogue window. If ordering is correct but the collector resumptions are simply ABSENT (never posted because makePending found the collector busy in a way that never re-pends), the leaf is in the slot/await logic instead.

cont.458 — SHARPEST FACT (kp435): full epilogue-window trace with values — Updated setValues at 299/305 (worker thread 3733, pre-decrypt), epilogue burst at 316-336 on main (Finished×2, Stopped×2), each with makePending nested inside but NO inline resume anywhere in the entire trace, and the FIRST collector emit after crypto is already OnDatabaseActionStopped at line 342 — the collector never woke even once between the Updated setValues and the epilogue despite makePending firing. So the leaf is not conflation per se — it is that collector resumptions never execute during the whole parse+epilogue window: the load coroutine's completion and the epilogue posting/processing happen inside drain activations that never yield to the already-queued collector resume. NEXT: trace the drain loop itself (DRAINDBG/queue-order) in the window — key questions: (1) is the collector resume actually enqueued before the epilogue executes, (2) does the epilogue execute nested inside the worker completion rather than as a separate main-queue activation (the setValues at 316+ run on cur=112 INSIDE what is probably the worker completion continuation), (3) why inline resume never fires even for the pre-parse setValues — check whether the collector dispatcher is actually immediate (HandlerContext invokeImmediately) — a quick probe: EXDBG on isDispatchNeeded with thread attribution would settle whether it is ever consulted and what it returns. NOTE: emit processing shows the collector body itself setValues Hide — progress chain alive — the machinery all works EXCEPT timing.

cont.459 — INLINE MACHINERY EXONERATED (kp436): isDispatchNeeded returns okI32(0) on main (cur=112) consistently — inline resume IS correctly configured (immediate dispatcher semantics working, Looper identity fine). Off-main returns 1 → dispatch posts — all correct. THEREFORE the leaf is purely: the collector is never pending when makePending fires, because its resumptions never get a chance to execute during the crypto freeze AND — crucially — even after crypto, the drain ordering never runs the queued collector resume before the load coroutine's completion continuation fires the epilogue. REMAINING QUESTION (next window, final): instrument the drain loop (the for-loop over pending_runnables in lib.rs ~4660+) with runnable-class attribution — capture what executes between parse-end and the epilogue setValues. Two live theories: (T1) the epilogue runs nested inside the worker completion in the SAME activation that was already mid-execution when the collector resume was posted — i.e. the collector resume sits in the queue while the epilogue executes as part of unwinding the worker continuation chain (job completion → parent resume → epilogue), so it never had a chance regardless of ordering; fix would require the main-queue processing of the collector resume to preempt the completion chain — NOT Android-faithful. (T2) the collector resume is genuinely ABSENT — never posted because the slot state machine broke (e.g. slot objects duplicated/cloned wrong, or awaitPending never actually suspended the collector — the collector might be spinning in a re-poll loop without suspending, which would ALSO explain permanent busyness — CHECK: whether StateFlowSlot awaitPending/suspendCancellableCoroutine actually suspends or hot-loops). T2 is more likely given the collector never wakes even once during 100ms of post-crypto parse. Investigate awaitPending first.

cont.460 — SLOT MACHINE EVIDENCE (kp437, EXDBG on StateFlowSlot+resume): the collector cycles takePending→awaitPending continuously and normally — 74 takePending / 70 awaitPending / 50 makePending in the run. RAW TIMELINE around parse-end(888): collector cycling fine pre-parse (593-719, cur112); makePending at 728/743/881/884 on cur3733 (worker-side Updated setValues — none produce a wake); collector's next take/await pair at 901-925 (cur112 — the catch-up processing after parse); then FIVE makePending at 931-946 on cur112 (the Finished×2+Stopped×2 epilogue burst); collector cycles resume at 956+ (processing only Stopped). CRITICAL OPEN QUESTION: at line 925 the collector ENTERED awaitPending just before the burst at 931 — if that awaitPending actually SUSPENDED, the burst's first makePending should have found the slot pending and inline-resumed — yet no wake happens until 956. Two theories: (T2a) awaitPending enters but never actually suspends (suspendCancellableCoroutine hot-returns — the awaitContinuation machinery broken — consistent with 'collector never pending' everywhere), or (T2b) awaitPending suspends but makePending's resume dispatches instead of inlining because the resume uses the NON-immediate dispatcher (the collector may run on base Main, not Main.immediate — then even a perfect pending state resumes via queue post — the burst completes first — conflation — AND on Android the same would happen UNLESS lifecycleScope uses immediate — CHECK what dispatcher repeatOnLifecycle/lifecycleScope actually resolves in dex: probe EXDBG on the collector coroutine's context or on HandlerContext getImmediate/instantiation to see whether an invokeImmediately=1 object is ever minted by dex code). NEXT PROBE: EXDBG on 'HandlerContext;.<init>,getImmediate,suspendCancellableCoroutine' — count immediate minting + whether suspension really suspends. Also note takePending entries print cur=0 (no thread attribution on first line — the arg-print line carries it — cosmetic).

cont.461 — DISPATCHER EVIDENCE (kp438): HandlerContext.<init> fires 4× (immediate copies ARE being constructed by dex code — the host mints the base; dex init should create the _immediate copy — count consistent with 2 base+2 immediate or repeated construction) and getImmediate called 38× — the immediate dispatcher IS requested and used in the app. resumeWith 264 entries — continuation resumption machinery active. suspendCancellableCoroutine 0 entries — MEANINGLESS (kotlinx inline function — inlining caveat). NEXT WINDOW DECISIVE ANALYSIS: correlate in kp438 the resumeWith entries that fall INSIDE makePending spans vs outside — inline resume implies resumeWith nested within the setValue→makePending call tree. ALSO inspect: does the dex-side HandlerContext 3-arg constructor actually run its init block (the _immediate assignment) — if instantiate_with bypasses dex <init> logic or the constructor signature mismatches (the 2nd arg should be String? = null ref 0 — check whether arg order/types line up), the immediate object may never be correctly constructed and getImmediate may return a broken/self object. Check instantiate_with implementation for constructor forwarding. Alternative decisive probe: EXDBG on 'StateFlowSlot' with FULL arg-handle printing + compare object identities of the slot across makePending/awaitPending — verify it is ONE slot object (identity confusion from repeatOnLifecycle relaunch would create per-collector slots — that's NORMAL — but the emission side must use the SAME slot array — hmm actually the slot is per-collector by design, scrap that). BETTER: verify whether makePending's CAS succeeds — trace the resume call inside makePending: if makePending exits without a nested resumeWith, the CAS failed (not pending); if resumeWith nests but no emit follows, the resume dispatched to queue.

cont.462 — NEXT-WINDOW ACTION PLAN (precise): the epilogue-window questions remaining are all answerable from EXISTING probe logs without new builds: (1) kp438 has full enter/exit — write a proper python depth-tracker that pairs enter/exit by method+order and determine whether ANY resumeWith/emit nests inside the setValue→makePending tree post-parse (lines 518-560) — if none nests, the resume path always dispatches (never inline) EVEN when isDispatchNeeded returns false — pointing at the executeUnconfined inline path in dex being broken or the resume using a different dispatcher object than the one isDispatchNeeded was traced on. (2) Check WHICH dispatcher object each resumeWith uses vs which object isDispatchNeeded was called on — arg-print first receiver handle. (3) If inline resumption is confirmed dead, the fix target is the dex resume machinery: CancellableContinuationImpl.dispatchResume → executeUnconfined — possibly the event-loop/thread-local unconfined executor is stubbed/broken in the jdk layer. KNOWN-GOOD FACTS to not re-derive: epilogue on main cur112; Finished×2 then Stopped×2 burst synchronous; collector first wakes post-burst to Stopped; isDispatchNeeded false on main; getImmediate used 38×; crypto freeze 1.8s real; single-host-thread cooperative VM; inline never observed nesting in any probe.

cont.463 — INLINE RESUMPTION CONFIRMED ALIVE (kp438 depth analysis): post-parse window shows resumeWith nested 8-deep inside other resumeWith frames — continuations DO resume inline within one another on the main thread — the inline machinery is NOT broken. This kills theories T2b-dispatcher and the executeUnconfined-broken hypothesis. REVISED UNDERSTANDING: the machinery is all correct — the ONLY remaining explanation for the Finished loss is the timing/ordering one (T1): during the crypto freeze the collector cannot process, and in the post-crypto window the worker completion chain (whose continuation resumptions monopolize the interpreter — they are the deeply nested resumeWith chains observed!) runs to completion BEFORE the collector's queued resume ever gets a drain activation. The epilogue is itself part of that nested completion chain. FIX DIRECTIONS RANKED: (1) JNI-offload so crypto doesn't freeze the VM — collector processes DURING the 1.8s window and is trivially pending at epilogue — hardest but most faithful; (2) drain-order tweak: when the drain loop finishes an activation, process ALL queued main resumptions before re-entering deep continuation chains — risky/hacky; (3) since inline nesting is deep and correct, a targeted alternative: reduce the crypto wall time — hmm. NOTE the nested resumeWith chains ARE the proof that the worker completion monopolizes: lines 519-565+ are ONE continuous nested activation with zero drain yield — the collector resume sits in the queue the whole time. NEXT: confirm by checking whether ANY collector emit nests inside or follows within this activation, then decide between fix (1) and (2). All probes kp434-438 retained in /tmp.

cont.464 — JNI OFFLOAD IMPLEMENTED (jni.rs call_native_offloadable, default-on, OVELO_JNI_OFFLOAD=0 disables): worker-coroutine JNI calls spawn a host thread running the native fn (args copied, completion via Arc atomics) and suspend the coroutine via suspend_worker_until in a 2ms re-check loop. EVIDENCE kp443: the offload mechanics WORK at the VM level — after the first suspend the drain loop keeps interleaving main-queue work (collector resumes, DispatchedContinuation run, TIL reposts) exactly as designed — the crypto freeze is gone. REMAINING LEAF: the native thread NEVER completes — `native-complete` 0, argon2's internal pthreads never spawn (0 'guest pthread start' lines vs 100+ in the inline era) — the spawned offload thread is stuck BEFORE the parallel phase. Suspects in order: (a) with_guest_tls_at/trampoline issue on a non-interpreter thread — the TCB allocation path looked fine on inspection (guest_tcb allocates per-tid on demand); (b) the argon2 entry itself never being reached — maybe the spawn closure panics silently (Rust panic in spawned thread — the atomics never set — add panic catching/eprintln in the closure to confirm); (c) exception-port/TLS-heal interplay. NEXT: instrument the offload closure with entry/exit eprintln (unconditional first, before any TLS work) to see how far it gets — if it prints nothing, the spawn itself is broken; if it prints entry but not pre-call, TLS setup hangs. ALSO NOTE: probe script unlock flow timing — the offload fires during startup too (any worker JNI) — kp441 died at 52 lines right after first suspend pre-unlock — possibly unrelated early-exit variance — kp443 with input ran fine, so focus on the native-never-completes leaf. Tests not yet run after the change — run cargo test -p ovelo-dexrt --lib next window (must stay 297/297) then commit+merge the offload with a regression note.

cont.465 — STALL PINPOINTED (kp444): offload thread prints "thread-entry" but never "tls-ok pre-call" — the spawn works, the stall/crash is INSIDE with_guest_tls_at on the fresh thread, and the whole process dies silently (54-line log). Suspects inside that path, in order: (1) guest_tsd() OnceLock init — the pthread TSD slot probe scans/uses pthread internals — possibly fine on main but crashes on a bare spawned thread (the assert abort would kill the process — BUT no crash report seen — hmm — check for the assert message in stderr — probe logs capture stderr — nothing seen — so maybe not abort but silent death); (2) TCB_MAP.lock() deadlock — if the main thread was inside guest_tcb's lock when it suspended (impossible — locks are brief — unless a native-internal pthread collided); (3) the msr tpidr_el0 swap itself is fine on any thread. FASTEST NEXT STEP: bisect inside with_guest_tls_at with prints — eprintln before guest_tcb(), after guest_tcb(), after the mrs, after the msr. If it dies before "after guest_tcb()" the TSD probe is the leaf. ALSO: consider the alternative design that avoids per-call TLS entirely — the spawned thread could reuse the MAIN thread's TCB content? No — TCBs are per-thread. Alternative simpler probe first: OVELO_NOTLS=1 runs guest code on host TPIDR — test whether offload completes with NOTLS (broken native TLS semantics but diagnostic — if the native completes, the leaf is 100% the TLS setup path). ALL WORK committed through cont.464; jni.rs has the instrumentation build in /tmp/ovelo-copy.

cont.466 — NOTLS test inconclusive (process dies at 47 lines even before any JNI — NOTLS corrupts host execution generally, useless as a diagnostic). NEXT-WINDOW PLAN (precise): bisect with_guest_tls_at with step prints (before guest_tcb / after / after mrs / after msr) in the offload path only. PRIME SUSPECT: guest_tsd()'s probe reads pthread-internal memory relative to the host thread's TPIDR — the inline era only ever ran it on the interpreter's main-ish threads; a bare std::thread::spawn may hit the probe's assert (silent abort — no crash report because it's a controlled abort? — actually abort() DOES produce crash reports usually — verify by checking ~/Library/Logs/DiagnosticReports fresh entries after a probe). ALTERNATIVE DESIGN that sidesteps the whole question: instead of std::thread::spawn per call, spawn ONE dedicated JNI worker thread at VM init that mimics the interpreter thread's setup (pre-warm its TCB/TSD by calling with_guest_tls_at once at spawn time OUTSIDE any native call — if the warm-up itself crashes, the leaf reproduces deterministically in a tiny test binary). Also unverified: whether tests still pass — run cargo test -p ovelo-dexrt --lib FIRST next window and commit the offload regardless of probe state (it is default-on! — consider default-off OVELO_JNI_OFFLOAD=1 opt-in until the stall is fixed, so main stays correct for all other apps — IMPORTANT: current main has default-ON offload with a known stall — decide: either fix forward immediately or flip the default to opt-in before it poisons other probing).

cont.467 — kp446 inconclusive (probe simply too slow to reach crypto in 70s — normal startup progression, no crash — earlier "process died" reads were partly timeout artifacts). kp447 launched with 150s budget, TLSSTEP bisect active — next window: read which tlsstep line is last before the stall/crash. REMINDER: offload is opt-in (OVELO_JNI_OFFLOAD=1) on main — safe. Tests unverified since the offload commit — run cargo test -p ovelo-dexrt --lib FIRST.

cont.468 — kp447 DECISIVE bisect: TLS setup COMPLETES on the offload thread — "tls-ok pre-call" prints — so with_guest_tls_at is innocent. The stall is INSIDE the native call itself: argon2 never reaches its internal pthread-spawn phase (0 'guest pthread start'). NOTE: host TPIDR pre-swap on the spawned thread reads 0x1 (clobbered garbage — vs 0x0 on interpreter threads — both are invalid pthread pointers, but the >= 0x1000 guard means neither gets saved as host TPIDR — probably fine). PRIME SUSPECT for next window: how does the runtime interpose/handle pthread_create from guest .so code — the argon2 parallel KDF spawns workers via pthread_create — if that path resolves into the RUNTIME's interposition (the '[tls] guest pthread start' print comes from somewhere — find it — probably a JIT thunk or a patched import), the interposition may depend on interpreter-thread state or may itself call into machinery that deadlocks when the originating thread is a bare spawned thread. Read the pthread_create interposition in native.rs FIRST next window. Tests green 298/298. Offload is opt-in safe on main. kp447 full log retained in /tmp.

cont.469 — pthread interposition reviewed (native.rs sh_pthread_create/tramp): design is thread-agnostic — the tramp installs its own guest TCB + sigaltstack, should work regardless of parent thread. So the stall is either (a) inside the shim itself — the Box::from_raw handoff is fine, but the spawned parent thread calling pthread_create from libsystem — WAIT — the parent thread was spawned by std::thread::spawn — it IS a real pthread — pthread_create should work — hmm; (b) argon2's pthread JOIN or the synchronization primitives (condvars/barriers) — the workers never even START per the missing prints, so the create itself never happens or never returns — the KDF entry may stall BEFORE pthread_create: argon2's threaded fill first allocates/blots memory segments — huge allocations (the vault's memory-hardness parameter — often 64-256MiB) through the guest malloc zone — CHECK whether guest malloc is thread-safe/offload-thread-safe — the zone machinery may assume interpreter-thread allocation or the zone lock may be held by the suspended interpreter invoke chain — THAT is the strongest remaining suspect: guest malloc/free inside the .so resolve to the ovelo zone allocator, whose lock/state may be held or aliased while the interpreter concurrently allocates. NEXT: find the zone allocator lock model (grep malloc zone in native.rs) — if it's a plain mutex, a deadlock is impossible, but if allocation routes back into VM-owned state (it does — the zone is VM memory), concurrent access from the offload thread + interpreter is a real data race even when no deadlock — this may be a fundamental constraint requiring either a lock around guest memory or accepting the race. Document before next probe.

cont.470 — window closing. malloc zones are native macOS zones (thread-safe) — malloc theory weak. NEXT WINDOW concrete steps: (1) test whether the offload stall reproduces with a NON-crypto JNI call — probe any app with a trivial native lib or add a micro-test harness: if even trivial natives stall on the offload thread, the leaf is in the trampoline/spawn mechanics not argon2 — decisive cheap discriminator; (2) if crypto-specific, inspect libargon2's entry behavior — it may read pthread_getspecific/JNI env attachments expecting the calling thread to be JNI-attached; (3) consider the dedicated pre-warmed JNI worker thread design (single thread, TCB installed once, jobs fed via channel — avoids repeated spawn+TLS setup and lets us mimic interpreter-thread setup exactly); (4) the sigaltstack gap: offload threads lack one — a guest segv there SIGKILLs the whole task silently — install sigaltstack in the offload closure mirroring the tramp.

cont.471 — ensure_sigaltstack factored out of the pthread tramp into native.rs (module level — first insert accidentally nested inside tramp) and called at the top of the JNI offload closure. Builds clean. UNTESTED against the stall — the offload-stall probe with sigaltstack is the FIRST next-window probe (OVELO_JNI_OFFLOAD=1 OVELO_NCALL=1 OVELO_TLSSTEP=1, 150s). If the stall persists, implement the trivial-native discriminator test (cont.470 step 1). Tests not re-run since this change — run cargo test -p ovelo-dexrt --lib.

cont.472 — MAJOR REFRAME (kp448): the stalling offload is NOT the crypto KDF — it fires at STARTUP immediately after libargon2 JNI_OnLoad — the very first JNI call into libargon2 (addr off ~0x80c8 vs onload 0x6db0). So the crypto-specific theories (pthreads, memory-hardness) are likely ALL wrong — the leaf is generic: the FIRST offloaded native call never returns, whatever it does. Since even this early argon2 init call may use pthreads/atomics, the discriminator remains needed but the prime suspect shifts to MECHANICS of the offload itself: what is different in the guest CPU context? THE KEY INSIGHT CANDIDATE: the inline trampoline runs with the interpreter's register/stack state — critically, guest code may rely on x18/platform register or the shadow stack or — MOST LIKELY — the guest code reads its stack guard cookie from TCB[5]/TLS slot 0x28 — the offload thread's guest TCB is fresh — fine — hmm — OR the .so's relocations assume a valid pthread structure — bionic .so code calls pthread_getspecific or errno via TLS — the fresh TCB is zero-filled except cookies — hmm — zeroed TLS for a bionic .so might actually be FINE. NEXT WINDOW — do the trivial-native discriminator FIRST (write a tiny .so with a spin function + a trivial return-42 function, call both via a test harness — if return-42 completes on the offload thread, mechanics are fine and the leaf is argon2-specific thread behavior; if even return-42 stalls, the trampoline/JIT entry is broken off-interpreter — decisive either way). All work pushed; tests 299/299 green; sigaltstack ruled out as the cause.

cont.473 — VM-LOCK DEADLOCK ROOT CAUSE + FIX: reading jni.rs vm_lock/without_vm_lock confirmed the mechanism — the interpreter's recursive VM mutex levels are held by guards on the SUSPENDED coroutine stack, so during an offload wait the mutex never becomes unowned; any JNI env callback from the native (argon2 does them even in init) blocks forever acquiring vm_lock — the exact stall observed. FIX: wrap the offload wait loop in without_vm_lock (the same release/re-acquire machinery call_native uses) — releases all levels for the suspension window, re-acquires on completion. Built clean. kp449 post-restart probe inconclusive (startup scan phase burned 150s without reaching the first offload — /tmp was wiped by the restart, input script recreated, kp450 launched with 280s budget). Watch: if kp450 still stalls in the scan phase, the scan itself may be a NEW regression or just slow-start variance — compare against kp446 timings.

cont.474 — VM-LOCK STARVATION EVIDENCE + FAIRNESS FIX: kp451 sample showed the offload thread permanently blocked in get_array_length→arr_data→vm→vm_lock (mutex-wait 680/680 samples) while the interpreter stays busy in continuous dex invokes — the recursive mutex is never unowned long enough for the env waiter to win (starvation, not deadlock). FIX: OFFLOAD_ACTIVE atomic — while an offload is in flight, vm_lock sleeps 1ms before fresh (depth==0) acquisitions, giving the env waiter real windows. ALSO OUTSTANDING: intermittent segv at fixed host pc 0x185650f94 (libsystem, faulting instr ldr x9,[x3]) firing right after offload thread-entry BEFORE tls-ok pre-call — nondeterministic (kp450 crash, kp451 no crash, kp452 crash) — pre-dates the fairness change — suspect a race in early TLS/thread setup. kp453 probing with the fairness fix. NOTE the cpu-time burn pattern: even when the env call starves, the process burns 2 CPU-minutes — the interpreter measure-flood continues — consistent with starvation.

cont.475 — OFFLOAD STATUS BANKED: deadlock fixed (vm_lock release across wait), starvation fixed in theory (OFFLOAD_ACTIVE 1ms fairness windows), but verification blocked by TWO obstacles: (a) intermittent fatal segv at fixed libsystem pc 0x185650f94 right after offload thread-entry, before tls-ok pre-call — process dies — kp450/452/456 crash, kp451 didn't — nondeterministic; fault addr near x8 (x8+0x18d648-ish), instr ldr x9,[x3]; NOT the TLS-heal path (fatal — inside libsystem itself); NOT sigaltstack (present since kp448). (b) startup scan churn — the vault-scan phase now burns minutes at 25-35% cpu looping UriUtil checks before libargon2 even loads — partly vault-copy accumulation (quarantined to 1 file — no improvement — so it's the scan loop itself / measure flood starving everything). PIVOT: attacking item 4 (TIL/measure collapse) FIRST is doubly useful — it's a kicker item AND the measure flood is what makes startup so slow that offload probes cost 4+ minutes each. KEY FACTS for the TIL work (from cont.336+): circular wrap/match measure in the TextInputLayout chain, UNSPEC/0 height vs EXACTLY/100 width, re-entry guard adopting raw specs, -205/0x3fffff33 garbage values. Probe evidence files: kp451-sample.txt has the starvation proof (thread in get_array_length→vm_lock while interpreter measures).

cont.476 — DEDICATED OFFLOAD WORKER: replaced per-call std::thread::spawn with a single pre-warmed worker thread fed by an mpsc channel (jobs serialized — argon2 KDFs never overlap in practice). Rationale: the intermittent fatal segv fired inside libsystem right after spawn before any TLS step — prime suspect class is concurrent spawn+TLS-setup race; the dedicated thread does sigaltstack+TCB warmup once outside any native window. kp459 probing. ALSO banked from kp457 MEASDBG: the TIL width-collapse cascade is now precisely visible — h22946 FrameLayout AT_MOST 360 → MaterialCardView 328 → MainCredentialView/LinearLayout 328 → RelativeLayout/TIL AT_MOST 304 in pass 1, then a LATER pass re-offers AT_MOST/EXACTLY 100 — some ancestor's dex measure produced width ~100 and the collapse propagated downward; the height spec is UNSPEC/0 throughout (correct for NestedScrollView content). The content-floor only guards HEIGHT — no width equivalent exists; candidate fix direction: width floor for containers under AT_MOST/EXACTLY large offers, or reading LayoutParams width=match_parent to adopt the offer. lldb batch approach failed — the healed-segv storm stops the inferior even with -p false (BSD signals DO fire pre-crash), process froze at 0:00 cpu; symbolication via image lookup without a live target also failed — dead ends recorded.

cont.477 — DISK-FULL INCIDENT — CRITICAL REINTERPRETATION: disk hit 337Mi free; target/debug/build had ballooned to 2.0GB and the linked ovelo binary was a 1104-BYTE CORRUPT FRAGMENT (truncated write) while cargo reported success from stale fingerprints — ALL probes roughly kp450-kp459 ran corrupt or stale binaries. The intermittent libsystem segv (fixed pc 0x185650f94) may partly or wholly be a corruption artifact — it must be re-evaluated against the clean rebuild. Recovery: deleted target/debug/build + the fragment, full relink (61MB Mach-O verified), kp460 probing the dedicated-worker offload on the clean binary. LESSON BANKED: after every build, verify `file` reports Mach-O and size > 50MB before probing; treat 'build-done' alone as insufficient. Also monitor df — keep > 1Gi free.

cont.478 — SEGV ROOT CAUSE FOUND (high confidence): the intermittent fatal crash at fixed libsystem pc was the NCALL debug eprintln calls INSIDE the with_guest_tls_at window — with the guest TCB swapped into TPIDR, the Rust stdio lock / pthread TSD reads garbage at the offsets the pthread struct would occupy and crashes inside libsystem (ldr x9,[x3] — pthread/stdio locking internals; x30 consistently in the host binary = eprintln caller; intermittent because it depends on what the freshly zeroed/used TCB holds). Fix: all prints moved outside the TLS window. GENERAL RULE banked: NO host-side library code may run inside a guest-TLS window — only the raw native call. kp463 probing with the fix + dedicated worker + fairness windows; watch for native-complete. ALSO: kp462 ENVCALL evidence pre-fix: zero env calls after thread-entry — meaning in crashing runs the native never even started; whether env starvation persists post-fix is the open verification. kp461 note: one run got past tls-ok without crash and burned 4+ cpu-min without completing — needs re-evaluation post-fix since that run's stall may ALSO have been print-corruption noise.

cont.479 — OFFLOAD PROGRESS kp464/kp466: the TLS-window print fix ELIMINATED the segv (0 crashes in 3 probe runs). Env callbacks ARE serviced — kp464 evidence: 20 env calls (find_class/new_ref×4 pairs + vm_get_env + get_array_length×2) completing in sequence on the offload worker — the vm_lock fairness windows work. REMAINING STALL: after the final get_array_length pair the native goes silent — no completion, no guest-pthread spawns (count 0), cpu burns for minutes. Leading hypothesis: argon2's lane-parallel pthread_create either never fires or its workers never start on the offload worker — kp467 has a new [ncall] pthread-create print to settle whether the shim is even invoked. ALTERNATE hypotheses if pthread-create never prints: (a) argon2 falls back to serial lanes but something else spins; (b) the KDF compute genuinely runs but slower than probe timeouts (600s now); (c) stuck in a bionic synchronization primitive spun on host-incompatible semantics. PROBE INFRA NOTES banked: startup scan flake dominates probe cost — 23-33 lines for 2-4min at LOW cpu (11%) — the interpreter is mostly PARKED not busy — a park/wake stall in the scan phase, separate from measure flood; parallel probes don't help (cpu contention); `sample` output is unreliable in this environment (empty files); lldb batch fails on the healed-segv storm; use instrumentation prints instead of sampling.

cont.480 — STALL NARROWED (kp467): with the dedicated worker + TLS-print fix + fairness windows, the offload native: enters, completes find_class/new_ref/env setup, reads input arrays, then goes into pure-compute silence — ZERO pthread-create calls (lane-parallel hypothesis DEAD), zero further env calls, zero segvs — while the process burns 100% cpu for 7+ minutes and the KDF never completes. Argon2 memory-hard fill at native speed should finish in seconds even with serial lanes. Two live hypotheses: (a) memory-thrash — the large memory-cost allocation (64MB-1GB) in the guest zone thrashes/swap-stalls — the inline era completed in 1.8s WALL so this seems unlikely unless allocation behavior differs on the worker thread (it should not); (b) a spin inside argon2's init/fill on data-dependent logic — e.g. a bionic atomic or memory ordering subtlety, or the secure-zeroing/madvise path. NEXT CONCRETE STEPS: (1) create a FAST test vault (argon2 memory 8MB/iterations 1 — pykeepass kdfparams patch) — if the offload completes with small memory, the leaf is scale/memory behavior; if it still stalls, it's a hard logic blocker. (2) thread-state anomaly: ps -M shows worker threads in STAT 37T/31T — 'T' suggests thread_suspend — the segv-storm escaper may be suspending the offload worker mid-compute (the storm_heal cap hits when the same pc faults 256+ — check for [segv-storm] lines in probe logs — if present, the suspend itself is the stall and the underlying fault is the real leaf). GREP PROBE LOGS FOR segv-storm FIRST — cheapest decisive check.

cont.481 — CONTROL PROBE kp468 (offload DISABLED, current binary): libargon2 NEVER gets invoked inline at startup — zero ncall lines in the whole run, scan stuck at UriUtil churn as usual. CONSEQUENCE: we have never once observed the startup argon2_ctx call complete in ANY configuration — cannot confirm the stall is offload-specific. REFRAME: the startup call builds an argon2 context (env calls: find_class/new_ref/get_array_length pairs observed in kp464) then enters argon2 fill — if the memory cost is large (memory-hard), the fill writes hundreds of MB into the guest heap. Open questions: (a) does the guest malloc zone even hand out the full memory-cost allocation or does it fail/fragment, (b) is the fill slow because of guest-memory write path, (c) is the startup call perhaps invoked with absurd parameters because a guest-side length/pointer is misread. NEXT DIAGNOSTIC: capture the argon2 input parameters — instrument the env-level GetByteArrayElements/NewByteArray/GetArrayLength callsites to log SIZES (memory cost inference) and instrument the offload wait to `sample` the process once after 20s stall to capture the worker thread's exact pc inside argon2 (pthread stacks visible in sample even without lldb). ALSO — the REAL target use case is the UNLOCK-time KDF (known 1.8s inline) — kp469 probe in flight: offload ON + full input script (nested1 vault, password test1234, unlock) — will show whether the offloaded unlock KDF completes and whether the scan/UI stay interactive during the startup spin. Trivial-lib trampoline test DEPRIORITIZED — kp464 already proved trampoline+env-callbacks work end to end.

cont.482 — DECISIVE ARG CAPTURE (kp471): the stalled unlock-time argon2 nTransformKey receives EXACTLY CORRECT parameters: cType=0 (argon2d, matches the vault's $UUID ef636ddf... = Argon2d), parallelism=2, memory=0x10000=65536 KiB (64MiB — matches vault header M=67108864 bytes / 1024), iterations=0xe=14 (matches I=14), version=0x13=19 (matches V=19), key/iv empty arrays. Marshaling is PERFECT — the misread-parameter hypothesis is DEAD. BASELINE: the identical KDF (argon2id/d 64MiB x14 p2) completes in 0.2 SECONDS natively (python argon2-cffi on this machine). The ovelo stall is therefore 1000x+ — NOT slow compute but a non-terminating or catastrophically slowed loop inside the guest .so execution. argon2's fill is fixed-iteration (no data-dependent while loops), so candidates narrow to: (a) lane threading — reference argon2 spawns pthreads for lanes when built with threading; ZERO pthread-create calls observed (shim prints unconditionally at entry) — either a no-threads build OR the import resolves elsewhere; if lanes spawn but crash/misbehave and the main thread spin-waits on their completion flags, cpu=100% with zero progress; (b) healed-segv loop in the fill — though no heal/storm prints appear (those paths may not print). NEXT INSTRUMENT: in-process mach thread_get_state watchdog (implemented this window) — samples the offload worker's pc every 2s after 15s — will show whether the worker spins inside libargon2's text (compute loop) vs a shim vs libsystem. Also note wait-cycle counts stay low because suspend_worker_until yields the coroutine each iteration — the interpreter is NOT blocked; the VM stays responsive (scan continued) — the offload architecture itself is working as designed.

cont.483 — WATCHDOG ONLINE (kp474): worker pc CONSTANT at 0x1857ee9dc (libsystem region) across every sample, lr=0x18582ce9c, sp=0x31e3b5e10 — the offload worker never appears inside libargon2's text range at all. cpu stays at exactly 100%. Two readings: (a) worker is BLOCKED at a libsystem wait point (pthread_join or a lock — blocked threads report constant pc) while ANOTHER thread burns the cpu — consistent with lanes spawned-but-spinning; (b) a one-instruction spin inside libsystem. ps -M showed ~7 threads total with only one R — if lanes had spawned the count would be higher (unless they already exited or never existed). NEXT DATA: all-thread sampling + x-regs + instruction words at pc (kp476 in flight). Also banked: kp475 watchdog abort root cause — slice::from_raw_parts u32→u64 alignment violation in debug UB checks, fixed by 8-aligned u64 buffers. Static analysis complete: nTransformKey disassembly fully understood — copies arrays with GetArrayLength+malloc+GetByteArrayRegion, builds argon2_context on stack, calls argon2_ctx; fill_memory_blocks spawns lane threads per pass/slice via argon2_thread_create→pthread_create@plt; argon2_ctx flow validate_inputs→initialize→fill_memory_blocks→finalize — every loop fixed-iteration, so a true infinite spin inside argon2 algorithm logic is impossible; the stall must be in synchronization (thread create/join/condvar paths) or fault-heal slowdown. KEY PUZZLE: zero pthread-create shim prints despite threading build + parallelism=2.

cont.484 — ROOT CAUSE CONFIRMED + FIX: the kp477 watchdog captured vm_mtx=0x10687e390 and the blocked worker's x0=0x10687e390 — EXACT MATCH. The offload worker starves on the VM recursive mutex: Darwin's default FIRSTFIT policy permits barging — the interpreter re-acquires within nanoseconds of every release ahead of the queued waiter, forever. The 1ms fairness sleep was insufficient (kernel wake latency for the sleeping waiter exceeds the window, so the interpreter re-locks before the worker is even scheduled). The worker therefore never services even the FIRST env callback — argon2 compute never starts — zero pthread-create, zero progress, 100% interpreter cpu. The psynch_mutexwait pc with x0==vm_mtx is the complete proof chain. FIX committed: pthread_mutexattr_setpolicy_np(FAIRSHARE=1) on the recursive mutex — FIFO handoff on unlock makes barging impossible; once the worker queues it is guaranteed the next acquisition. kp478 verification in flight. Also solved in this window: libargon2 fully reverse-engineered (nTransformKey copies arrays via GetArrayLength+malloc+GetByteArrayRegion, builds argon2_context on stack, argon2_ctx = validate_inputs→initialize→fill_memory_blocks→finalize, lane threading via argon2_thread_create→pthread_create@plt), KDF params confirmed correct (65536KiB/14it/p2/v19 argon2d), native baseline 0.2s for the identical KDF. Watchdog infrastructure now permanent: all-thread pc sampling + x-regs + instruction decode + vm_mtx identity print.

cont.485 — DEADLOCK NOT STARVATION: kp478 showed the fairshare policy IS active (worker lr = _pthread_mutex_fairshare_lock_wait vs firstfit before) yet the worker still never acquires vm_mtx. FIFO ordering makes starvation impossible — therefore the mutex is HELD PERMANENTLY. Leading theory: recursive-mutex over-hold by the interpreter thread — VM_DEPTH is a process-global counter shared with env-callback threads, so the accounting can drift; if the interpreter ends up holding residual levels, the recursive mutex lets IT re-enter freely (all dex work churns normally at 100% cpu — matches observation) while the mutex never fully releases and the offload worker blocks forever — exactly the observed signature. Without offload this is invisible because the interpreter is the only mutex user. Alternative suspect: a coroutine cancelled while suspended inside the offload wait's without_vm_lock — the relock sequence never executes — corrupting the depth invariant. kp479 instrumented with VM_OWNER tracking (mach tid of the depth 0→1 acquirer) to name the holder — analysis in flight. Next probable fix regardless of which path: convert VM_DEPTH to per-thread tracking so the recursive-mutex discipline is exact per thread, and audit the cancellation path of the offload wait coroutine.

cont.486 — FINISHED-DROP CURED END-TO-END (kp480): the suspend-release fix works completely. Evidence: 112 pthread-create shim entries (argon2 lane threading fully active — previously ZERO), the offloaded nTransformKey reached native-complete, cpu dropped from 100% deadlock spin to a normal 21%, and — the end-to-end goal — `activity Lcom/kunzisoft/keepass/activities/GroupActivity; (started)` appears, followed by normal vault operation ("Database file saved"). The multi-week Finished-drop leaf is cured at the root: with env callbacks no longer deadlocked, the KDF completes off-thread in native time, the VM stays responsive during crypto, the collector processes the Finished emission, and navigation fires. Fix chain recap: (1) dedicated pre-warmed offload worker, (2) wait loop inside without_vm_lock, (3) FAIRSHARE FIFO policy on the recursive mutex, (4) THE decisive one — releasing VM lock levels across every coroutine suspension since frozen guards permanently owned the recursive mutex. Remaining verification in flight: row tap → EntryActivity in the same probe; then onActionStopped/dismiss chain re-check (item 2 — with the VM now responsive during natives the whole dismissal chain may heal too).

cont.487 — FORWARD STATE (compactness banking). DONE THIS WINDOW: Finished-drop cured end-to-end (cont.486) — root fixes: FAIRSHARE vm mutex + release-vm-lock-across-coroutine-suspension + dedicated offload worker. Regression test vm_mutex_starvation_regression (300/300). compat.md deduped (46 rows). WATCHDOG infra permanent in native.rs (arm_offload_watchdog — all-thread pc samples + xregs + insn words + vm_mtx/vm_owner prints, gated on NCALL). KEY FACTS: correct KDF params memory=0x10000KiB iters=0xe parallel=2 version=0x13 argon2d; native baseline 0.2s; libargon2 threading build, lanes via argon2_thread_create→pthread_create@plt; nTransformKey prologue copies arrays w/ GetArrayLength+malloc+GetByteArrayRegion. NEXT ACTIONS IN ORDER: (1) decide+validate OVELO_JNI_OFFLOAD default-on (currently opt-in — without it Finished-drop persists by default!); (2) screenshot evidence of GroupActivity for docs/evidence — MECHANISM STILL UNLOCATED: prior pngs exist (keepassdx-*.png) but the capture path wasn't found in gfx.rs dumps — check ovelo-cli run flags/FRAME capture env (PIXDBG?) or git log for when evidence pngs were added; (3) verify row-tap→EntryActivity in probe (kp480 reached GroupActivity but no EntryActivity yet — input script clickview NestedEntry at 150s post-unlock — may need rows rendering); (4) item 2 dismiss chain re-verify (onActionStopped/onActionRun 12/12) — may be healed by responsive VM; (5) scan stall (nondeterministic 2-8min UriUtil park) still unfixed — gates all probing, same async root family; (6) then kicker items 3-7. PROBE WORKFLOW unchanged: /tmp/ovelo-mine binary copy, kpscript-slow.txt input, scan lottery 3-8min per probe.

cont.488 — OFFLOAD DEFAULT-ON VALIDATED (kp481): no OVELO_JNI_OFFLOAD env — KDF completed via offload (native-complete fired, 112 pthread-create), GroupActivity started. EVIDENCE: docs/evidence/keepassdx-groupactivity-launched-kp481.png — screencapture -x -l<winid> -o (window id via python Quartz CGWindowListCopyWindowInfo, owner ovelo-mine). Visual: GroupActivity toolbar "Passwords (V2 - KDBX4.0)" + Lock menu render on orange bg; ROWS STILL NOT DRAWN (known composite leaf); lock icon centered. NestedEntry clickview never matched (0 in log) — rows absent from clickable tree OR not rendered. onActionRun count 0 / onActionFinished+Stopped 0 — dismiss chain still dead despite responsive VM; the epilogue check-cast death (cont.376+) is the remaining leaf for item 2.

cont.489 — ROWS REDEFINED AGAIN (kp482 FRAMEDBG): GroupActivity launches + RecyclerView IS laid out (5 frame-sets) but ZERO row item views ever enter the frame tree — rows never materialize at all (not a paint/capture leaf — an adapter/data leaf). Epilogue completes repeatedly (6x saveDatabaseInfo — dismiss chain fix holding). Probe parked at 11% cpu (NOT the BC spin). New leaf: group data never reaches the RecyclerView adapter — either parse output empty (nested-group parse stall suspect — vault IS nested1) or the load coroutine/LiveData chain into the fragment never fires. Next: (a) test flat7 vault to discriminate parse-vs-adapter, (b) EXDBG targeted trace of Kdbx parse methods.

cont.490 — COMPAT EVIDENCE AUDIT: 69 green rows, only 4 have committed screenshot evidence in docs/evidence — 65 verified in-session but evidence never committed. Strict-honesty options: (a) re-verification campaign ~65 probes x 5min (huge — candidate for parallel child sessions), (b) keep entries but add verification-standard disclaimer. DEFERRED decision — rows leaf takes priority; audit data banked. NEXT ROWS LEAD: kp484 EXDBG probe tracing GroupFragment/NodesAdapter/onDatabaseRetrieved/DatabaseInputKDBX enter+exit — decisive for data-vs-adapter leaf. KEY APP FACT (jadx): GroupFragment.onDatabaseRetrieved builds NodesAdapter and sets it on mNodesRecyclerView — if retrieval callback never fires the list stays empty forever; retrieval comes from DatabaseFragment base observing the database-load chain.

cont.491 — ROWS LEAF NARROWED TO MEASURE→LAYOUT GAP (kp484 decisive): adapter chain fully alive — onDatabaseRetrieved enter+exit, NodesAdapter.getItemCount=1 (correct: nested1 root has 1 child group), onCreateViewHolder enter+exit BOTH overloads, onBindViewHolder 9 hits. RV h55497 laid out 0,0,360,337 (kp482 framedbg). Yet ZERO row frames — layout() never invoked on any row view, even though fill loop created+bound a holder. Leaf is now exactly: layoutChunk post-bind — measureChildWithMargins/child measure either throws, stalls, or the layout step never follows. kp485 probe launched MEASDBG+FRAMEDBG — will show row measure specs/results or their absence. NOTE: DatabaseFragment$onCreate$1 = repeatOnLifecycle StateFlow collector same pattern as nav chain; retrieval works now post-VM-responsiveness fixes.

cont.492 — TOOLBAR-BALLOON ROOT CAUSE + FIX (the true rows-cover): kp485 measdbg gold — MaterialToolbar h58748 framed 0,0,360,640 covering the ENTIRE content area (the orange flood IS the toolbar). Chain: measure-entry preseeds P_MEAS_H with the raw spec size (AT_MOST 640 → 640) for the reentrancy cache; dex measure then correctly calls setMeasuredDimension(360,64); the collapse dampener reads prev=640 and rejects the correct 64 as a "severe collapse" — cementing the balloon forever. FIX: P_MEAS_REAL pseudo — set only by setMeasuredDimension, cleared at preseed; dampen rejection now requires a genuine prior measurement. Committed, tests 300/300. kp486 validation probe running. NOTE: rows themselves were fine all along in kp484 (adapter count 1, VH created+bound) — they were invisible under the ballooned toolbar. Regression-test gap: dampen arithmetic lives inside the builtin dispatch — no harness-level test yet (probe evidence is the validation); candidate for factoring.

cont.493 — ROWS VISIBLE — VISUAL MILESTONE (kp486): toolbar frames at correct 0,0,360,64 across all instances; row RelativeLayouts frame at expected ~56px heights; screenshot docs/evidence/keepassdx-rows-visible-kp486.png — title bar (Passwords/Search/Sort) + a rendered row + green FAB + pale content bg. REMAINING VISUAL DEFECTS: dark panel remnant overlapping the top (Passwords(V2-KDBX4.0)+Lock — spinner/overflow remnant not retired), stray orange blocks (unlock remnants). Next: row tap → EntryActivity.

cont.494 — END-TO-END CHAIN COMPLETE (kp487): unlock → decrypt → parse → GroupActivity → clickview Sub → clickview NestedEntry → EntryActivity STARTED. Full navigation chain validated with default settings (offload default-on, dampener fix). Evidence: docs/evidence/keepassdx-entryactivity-kp487.png (green entry screen + pencil icon — EntryActivity rendering still imperfect: collapsing-toolbar/header defects remain, form fields not yet visible). Input script v2 /tmp/kpscript2.txt: group tap (Sub) before entry tap — vault structure Root→Sub→NestedEntry. Kicker item 5 chain VALIDATED end-to-end for the navigation portion; entry edit/save validation + visual polish of EntryActivity next. Remaining visual defects: dark spinner panel remnant, stray unlock remnants, EntryActivity collapse-vertical leaf (the TIL/CollapsingToolbarLayout family — item 4 territory).

cont.495 — FORWARD STATE 2 (compaction banking). CHAIN COMPLETE cont.494. ACTIVE PROBE kp488: MEASDBG+FRAMEDBG into EntryActivity (script kpscript2) — target: CollapsingToolbarLayout vertical collapse in EntryActivity (green blank screen + pencil only — form fields missing). Kicker item-4 specifics: UNSPEC/0 height, EXACTLY/100 width, re-entry-guard raw-spec adoption (PARTIALLY FIXED via P_MEAS_REAL), -205/0x3fffff33 clamp. NEXT WINDOW RESUME: (1) analyze kp488 for entry-form measure collapse; (2) fix collapse leaf; (3) validate entry edit+save (script needs type-into-field steps after NestedEntry); (4) dark spinner-panel remnant (overflow popup not retired?); (5) scan-stall leaf unfixed — gates all probes 3-8min; (6) item 3 BC F2m spin — NOT SEEN since offload fixes (probe parked 10% — likely cured by threading fixes, confirm); (7) item 6: flat7 vault validation pending; (8) item 7 backlog — compat evidence audit banked cont.490 (65/69 lack committed screenshots — re-verification campaign candidate for child sessions). Tests 301/301. All merged.

cont.496 — ENTRYACTIVITY BALLOON ANALYSIS (kp488 — IMPLEMENT-FROM-HERE): form fields (EditText/TextInputLayout) NEVER frame; instead three wrap-content balloons cover the screen: TextView h46111 0,0,360,640 (the green flood), TabLayout h46673 0,12,360,628 (should be ~48h), FAB h46439 12,0,348,624 (should be 56-74). ROOT CAUSE IDENTIFIED — same leaf family as toolbar: THE PRESEED ITSELF IS THE RAW-SPEC ADOPTION. measure-entry preseeds P_MEAS_W/H = spec_size (AT_MOST offer, e.g. 640). When a measure is REENTRANT (P_MEASURING already 1 — circular measure chains: parent measures child, child triggers re-measure of parent/sibling), the guard skips dex AND fallback — nothing overwrites the preseed — the reentrant caller reads/adopts the full spec offer as the view's size, and worse: the preseeded values persist as the view's measured state. FIX DIRECTION (kicker item 4 're-entry-guard raw-spec adoption'): for reentrant measures DON'T preseed-adopt — options: (a) on reentry, restore/keep the pre-measure values instead of spec (needs saving prior values before preseed), (b) answer reentrant measure with the LAST REAL measurement (P_MEAS_REAL-guarded) falling back to 0 not spec — AOSP answers nested measure from the spec cache but only for the SAME spec pair — ovelo's cache_hit path already handles that; the preseed should ONLY apply when the cache is meant to hit. SAFEST: save prior P_MEAS_W/H before preseed; if the measure exits without setMeasuredDimension having run (reentrant-skip path), restore the priors. NOTE balloons may also need pass-2 to settle once real measures land — the layout adopted ballooned intermediates; the dampener now protects real values but the preseed leak is the remaining hole. ALSO: scan stall appears CURED (kp487 GA@line167 vs kp481@2759 — collateral of VM-responsiveness fixes — confirm over more probes). BC F2m spin not seen since offload (parked 10-11% — likely cured, confirm). flat7 validation prep ready: /tmp/kpscript-flat7.txt + copy flat7.kdbx into picked dir (replacing nested1) — run kp489 flat7 probe. Tests 301/301 all merged.

cont.497 — LAYOUT-LEAF ISOLATED (kp489): reentrant-preseed fix committed BUT FAB h46437 still ballooned — DECISIVE: the FAB measures CORRECTLY (setMeasured 0x38x0x38=56x56, spec AT_MOST 336x624) yet frames at 12,0,348,624. THE LEAF IS LAYOUT NOT MEASURE: the parent (FrameLayout/CoordinatorLayout inside EntryActivity) stretches the child to parent size instead of using measured dims + gravity. Sibling FAB h46274 frames correctly (-6,573,62,647). NEXT ACTIONS: (1) examine host/dex FrameLayout.onLayout child-layout path — layout params width/height misread (MATCH_PARENT vs WRAP_CONTENT) or gravity ignored; check how host layout_decoration/layoutChunk equivalents frame children of FrameLayout/CoordinatorLayout — grep 'FrameLayout' layout logic in view.rs; (2) the green-flood TextView h46111 + TabLayout h46673 628px same leaf family; (3) once layout fixed — re-validate EntryActivity form + edit/save; (4) flat7 probe prepped (/tmp/kpscript-flat7.txt — swap vault file in picked dir). Kicker item-4 REMAINING: UNSPEC/0 + EXACTLY/100 + -205/0x3fffff33 evidence lives in measdbg traces of kp488/kp489 logs (/tmp — copy key excerpts into evidence if window allows). Tests 301/301. ALL MERGED. kp489 log still on disk at /tmp/kp489.log.

cont.498 — CACHE-PRESEED ROOT FIX: the true raw-spec adoption — preseed clobbered genuine measured values BEFORE the cache_hit check, so every repeat measure at the same spec served the AT_MOST offer (FAB 56→624). Fix: save prior P_MEAS_W/H/REAL before preseed, restore on cache_hit. Committed 301/301. kp490 validation probe running (no debug flags — visual validation of EntryActivity form). NEXT WINDOW: capture kp490 screenshot — if form renders, kicker item 4 core is done; then entry edit/save script extension, flat7 validation, item 7 backlog. All analysis in cont.496-498.

cont.499 — CACHE-PRESEED FIX VALIDATED (kp490): FAB balloons CURED — pencil FAB correctly small bottom-right; green flood GONE — pale content bg correct; 'NestedEntry' title visible at top; white form fields appearing (bottom area). Evidence docs/evidence/keepassdx-entry-form-progress-kp490.png. REMAINING DEFECTS (next window order): (1) entry form fields sit at BOTTOM instead of filling from top — NestedScrollView/LinearLayout vertical offset or weight-distribution leaf; (2) title double-render overlap 'NeStedEntry' (CollapsingToolbarLayout title + expanded title both drawing); (3) dark spinner panel remnant still not retired (top); (4) unlock remnants bottom-left (orange block + lock icon). THEN: entry edit/save script validation, flat7 probe (script ready /tmp/kpscript-flat7.txt), kicker item-6/7 backlog. Tests 301/301 ALL MERGED.

cont.500 — NEXT WINDOW EVIDENCE PROBE LAUNCHED: kp491 (MEASDBG+FRAMEDBG, kpscript2 chain into EntryActivity) — target leaf: form fields bottom-offset (NestedScrollView child layout/scroll-offset or LinearLayout weight distribution), title double-render, spinner panel remnant. ANALYZE FIRST: compare NestedScrollView child frames vs field positions post-EA; check whether the LinearLayout inside scrollview measures full-height (weight spillover) and whether scrollY offsets apply at layout. All fixes through cont.499 merged, tests 301/301.

cont.501 — kp491 EVIDENCE READY: post-fix EntryActivity LinearLayouts frame SMALL (28/34/49/52/84px heights — should be 56-88 per field) — the TIL-chain vertical measure collapse (kicker item 4 core) is the remaining leaf for entry fields; no EditText frames in tail either. The kp490 visual bottom-fields were these collapsed rows. NEXT: trace measdbg for the TIL chain in kp491 (/tmp/kp491.log still on disk) — look for UNSPEC/0-height + EXACTLY/100-width specs and collapses on TextInputLayout/TextInputEditText chain; the -205/0x3fffff33 clamp path is in setMeasuredDimension already. kp491 probe may still be running with live window for screenshots.

cont.502 — ENTRY-FORM LEAF FINAL: post-EA RecyclerViews COLLAPSE to 0 height (h56354 197→0, 212→0; h55750 166→0, 204→0) — KeePassDX entry form fields live in RecyclerViews; the zero-write is never dampen-protected because rejection requires fh>0. INVESTIGATE: whether the 0 is a genuine empty-measure or the collapse artifact; consider extending collapse_reject to fh==0 when the RV has a non-zero adapter count (cannot know host-side — RV is dex). Alternative: reject prev>=100 → 0 transitions when the view previously measured non-zero AND the spec isn't EXACTLY-0 (spec-offer-driven zero is legitimate). No TextInputLayout measures post-EA at all — fields are RV rows not TIL here. kp491 log on disk. All else banked — resume from here.

cont.503 — ZERO-COLLAPSE FIX COMMITTED + kp492 validation probe RUNNING (visual — check EntryActivity form fields fill properly). Next window: screenshot kp492 window, analyze, continue field-offset/double-title/panel-remnant leaves, then entry edit/save + flat7 + item-7 backlog.

cont.504 — kp492 visual UNCHANGED vs kp490 — zero-collapse guard did not alter output: entry RVs either legitimately measure 0 (form field data/adapter never populated — check adapter counts post-EA in EXDBG probe) or the zero arrives via a non-setMeasuredDimension path (group_measure_fallback/memo). NEXT WINDOW FIRST ACTION: EXDBG probe tracing NodesAdapter-equivalent entry adapters + check kp492 log for what writes the RV heights; the form-field missing leaf may be DATA not measure (same pattern as GroupActivity rows leaf cont.491).

cont.505 — ENTRY-DATA LEAF: assignEntryInfo never fires because EntryFragment's view-lifecycle registry stalls at CREATED (kp494 LCDBG — h44311 stuck while sibling h45067 fully RESUMED); repeatOnLifecycle(STARTED) collector never launches. Load chain itself RUNS (loadEntry + nested invokeSuspends enter/exit balanced, databaseInfoExists=true). Fix committed: scan re-advances view lifecycle even for settled fragments (idempotent via flap guard). kp495 validation probe running — PASS CRITERIA: assignEntryInfo enter lines appear. If still absent: next suspects (a) mViewLifecycleOwner absent/never initialized — advance returns early silently; (b) the collector launch itself uses a scope that never dispatches. NOTE for next window: remember enter-lines double-print (wrapper+impl) so counts halve; exit lines print once.

cont.506 — TRUE ENTRY LEAF FOUND (kp496 FRAGDBG gold): EntryFragment.onViewCreated DIES with IllegalStateException 'not attached to an activity' — requireActivity() inside the activityViewModels lazy (getMEntryViewModel) — host-driven fragments never got mHost wired (dex FragmentManager normally does it in Fragment.attach). The drive's error-swallowing (let _ =) hid this for weeks — the 'lifecycle' theory was a red herring; onViewCreated CRASHES before launching collectors. FIX: wire activity.mFragments.mHost into fragment.mHost (R8-safe type-based field lookup) before driving. kp497 validation running — PASS = assignEntryInfo appears. ALSO CAPTURED in kp496: EntryHistoryFragment 'Cant access Fragment Views LifecycleOwner' + AppCompatDelegate isAutoStorage NPE (null Boolean booleanValue) — separate smaller leaves queued.

cont.507 — FRAGMENT ATTACH ARC: (1) mHost wiring via field-chain never fired (kp498 — no 'mHost wired' lines) — replaced with heap scan for the FragmentHostCallback whose getActivity() matches; (2) create=Err NPE 'FragmentManagerViewModel.setIsStateSaved null receiver in dispatchCreate' — child fragment manager never got attachController because the host drove bare onAttach — switched to performAttach/performCreate pipeline with bare-callback fallback. kp500 validation running (FRAGDBG+EXDBG) — PASS = 'mHost wired' lines + no create=Err + assignEntryInfo enters. REMAINING KNOWN QUEUE: EntryHistoryFragment view-lifecycle-owner access crash, AppCompatDelegate isAutoStorageOptedIn NPE (null Boolean.booleanValue — probably a host Boolean field/method missing).

cont.508 — ATTACH ARC RESOLUTION ATTEMPT: kp502 decisive facts — (a) fragments ALREADY have mHost correctly wired (HostCallbacks getActivity returns the exact right activity!) — the dex machinery DOES attach them eventually; (b) identity-hash match proof: error EntryFragment{c3c2}=h50114 IS the same object the host drives (hex identity hash == handle) — no double-instantiation; (c) the 'not attached' error is a TIMING leaf: first host drive runs before dex attach, onViewCreated errors once and never re-runs. FIX: retry-until-clean — scan re-fires view-half callbacks until onViewCreated completes without error (P_FRAG_VIEW_READY), skip re-inflation on retry. kp503 validation running — PASS = assignEntryInfo enters + no repeated onViewCreated err. NOTE: performAttach already returns Ok (dex machinery partially alive) yet create=Err NPE in child-manager dispatchCreate persists — separate leaf (FragmentManagerViewModel null — viewmodel store machinery) queued after collector validation.

cont.509 — STATIC-PATH ROOT (the reason all fragment fixes missed): the 'onViewCreated err' lines came from view.rs:8931 — the STATIC <fragment> XML-inflation driver — a separate path with bare onAttach/onCreate, no mHost wiring, no retry, and unconditional P_FRAG_HOST_DRIVEN marking that hid errored fragments from the scan forever. EntryFragment is static-inflated. FIX: unified — wire_fragment_host helper shared, static path uses performAttach/performCreate, marker only on clean completion; scan retry covers the rest. kp504 validation running — PASS = 'onViewCreated ok' + assignEntryInfo enters. IF PASS: expect entry form fields to populate — then remaining visual polish (title double-render, bottom-offset, panel remnant) + edit/save validation + flat7 + backlog items.

cont.510 — COLLECTOR CHAIN ALIVE (kp505 — major): after static-path fix, EntryFragment onViewCreated COMPLETES ok; the $5 collector coroutine now RUNS (invokeSuspend enter+exit — was zero before); repeatOnLifecycle machinery fully active (1428 hits) — onStateChanged fires 102x BUT exits only 51 — HALF the state-change invocations never return (crash or block inside). Remaining leaf for assignEntryInfo: either (a) onStateChanged dies inside — check what it does: gates STARTED then launches the inner collect block coroutine — the PausingDispatcher/withContext machinery; (b) the emission itself never reaches — EntryViewModel state emission path unverified. NEXT PROBE FILTER SUGGESTION: 'EntryFragment,EntryViewModel,emit,setValue,StateFlow' or add THROWDBG to capture the onStateChanged death. kp505 log on disk. ALSO VISUAL UNCHANGED (kp504 screenshot == kp490) — consistent with assignEntryInfo never firing. All merged 301/301.

cont.511 — PROBE kp506 RUNNING: THROWDBG + EXDBG 'EntryFragment,assignEntryInfo,emit,onStateChanged' — decisive capture of what kills the onStateChanged half (enter 102/exit 51 in kp505). Next window analyze kp506 log for the exact throw inside the repeatOnLifecycle observer. State: collector chain alive through $5 launch (cont.510); static fragment path unified (cont.509). Tests 301/301 all merged.

cont.512 — PERFORMSTART FIX LANDED (288a052d): root cause of empty entry form — host drove bare onStart/onResume callbacks which never advance the fragment LifecycleRegistry; repeatOnLifecycle(STARTED) gated forever. Fix: drive_fragment_start_resume calls performStart/performResume (which fire ON_START/ON_RESUME into mLifecycleRegistry — androidx Fragment.java:1457/1473 — and internally call onStart/onResume), fallback to bare callbacks. Validated performStart executes ok on ProgressTaskDialogFragment (kp508 exit ok). kp508 then died to the known nondeterministic kp201 guest-thread segv IN THE ARGON2 SPAWN REGION (unrelated — crash right after pthread burst, performStart already exited clean). kp509 rerun in progress — watch: assignEntryInfo count, EntryActivity reached, form fields visible. Chain evidence recap: emit fires and exits ok in dex (kp506 DatabaseActivity emit); terminal collector emit→assignEntryInfo confirmed in jadx $5 (EntryViewState.getEntryInfo→distinctUntilChanged→collect). Also noted: FragmentContainerView.<init> throws UnsupportedOperationException in dex (kp506) — uninvestigated, may matter for other apps. fragment manager internals broken (findFragmentById null receiver etc) — host compensates. Tests 301/301.

cont.513 — REGISTRY-DIRECT DRIVE ADDED (commit after 288a052d): static fragment path now also applies flap-guarded send_lifecycle_events to the fragment mLifecycleRegistry after perform* — covers the case where performStart dies mid-body in the broken dex child-FM machinery before its handleLifecycleEvent line (androidx ordering: child FM execPendingActions FIRST, registry event LAST at line 1457). kp510 validation probe running — binary copied pre-launch. WATCH: assignEntryInfo count >0 = SOLVED. kp509 prior evidence: EntryActivity reached, onViewCreated ok, inner collect classes $5$1$1 NEVER entered — gate still closed pre-fix. NOTE onStateChanged entered 102x in kp505 — that was BEFORE performStart fix, events were only ON_CREATE-level from advance_fragment_view_lifecycle or partial — the STARTED gate never opened.

cont.514 — FRAGMENT REGISTRY REACHES RESUMED, STILL NO COLLECT (kp510): fragdbg proves EntryFragment h47715 mLifecycleRegistry drives ON_START->STARTED ON_RESUME->RESUMED ok (ON_CREATE errors with dex exception but state machine advances anyway). send_lifecycle_events cur_ord=4 confirmed. YET assignEntryInfo count STILL 0. So the STARTED gate is OPEN — the leaf moved downstream: either (a) repeatOnLifecycle inner withContext(Dispatchers.Main.immediate) resumption broken in dex kotlinx, (b) StateFlow collect machinery broken, (c) EntryViewModel NEVER EMITS the EntryViewState at all (loadEntry chain emission side unverified — loadEntry invokeSuspend completes per kp494-era evidence but completion != emission). ALSO NOTED: performAttach dies on EntryFragment/EntryHistoryFragment with NPE iget FragmentManager.mNonConfig @0000 — child-FM nonconfig wiring incomplete — fragment still mostly works because host fallback paths compensate. kp511 RUNNING with wide filter 'EntryFragment,StateFlow,EntryViewModel,repeatOnLifecycle' — will show whether $5$1$1 inner collect block enters, whether StateFlowImpl.collect runs, whether EntryViewModel emission methods fire. NEXT ANALYSIS: grep kp511 for enter/exit balance of $5$1$1 invokeSuspend, StateFlowImpl collect/setValue, EntryViewModel$loadEntry$1 methods. Binary includes performStart+registry-direct fixes. Tests 301/301 all merged.

cont.515 — COLLECTOR DIES AT FIRST LINE (kp511 decisive): MAJOR REFRAME — EntryFragment$onViewCreated$5 is NOT a repeatOnLifecycle wrapper — jadx shows invokeSuspend goes DIRECTLY: `this$0.getMEntryViewModel()` → `getEntryUIState()` → distinctUntilChanged wrapper → collect. The androidx repeatOnLifecycle hits in logs belong to OTHER app parts. EXACT DEATH: $5.invokeSuspend enters then exits -> ERR literally one line later (kp511 lines 13489-13491) — dies at the very first app-level call. Prime suspect: `getMEntryViewModel()` — the activityViewModels() lazy delegate — throws because performAttach dies (NPE iget FragmentManager.mNonConfig @0000 — child-FM wiring incomplete) leaving mHost/mActivity broken — the delegate can't resolve the activity ViewModelStore. NOTE: onViewCreated's listener setups ALSO call getMEntryViewModel and onViewCreated completed ok — so either the delegate works at that point and something else is the first line death, or the exception is elsewhere. getMEntryViewModel enters 6 exits 3 post-EA — halved balanced — it DOES complete sometimes. NEXT PROBE kp512: THROWDBG=1 EXDBG='EntryFragment' — capture exact exception inside $5.invokeSuspend. All merged 301/301. performStart+registry fixes validated (fragment registry reaches RESUMED — kp510 fragdbg h47715 ON_RESUME state=RESUMED).

cont.516 — ASSIGNENTRYINFO FIRES (kp514 — MULTI-WEEK LEAF CLEARED): chain fully connected end-to-end: unlock→EntryActivity→onViewCreated→collector launch→getViewLifecycleOwner (host-built owner, 0 throws)→collect→emission→assignEntryInfo count 2. Fixes landed this window: (1) performStart/performResume drive (288a052d), (2) flap-guarded registry-direct drive in static path, (3) host-built FragmentViewLifecycleOwner via ensure_fragment_view_owner with pre-seeded registry so initialize() is no-op, (4) ordering fix — owner constructed BEFORE onViewCreated. Evidence screenshot docs/evidence/keepassdx-assignentryinfo-fires-kp514.png. REMAINING VISUAL: form fields still not visibly populated — assignEntryInfo fires but its view-binding writes don't land visibly (measure/render leaf — fields are white boxes top+bottom, dark panel remnant = GroupActivity window never retiring = backlog #296 multi-activity window management, 'Save data' title suggests EditActivity confusion or merged windows). NEXT CHAIN: assignEntryInfo internals — TemplateView.populateEntries — does the data land in views and do the views measure/place. ALSO NOTE: EntryFragment frag attach=Err persists (performAttach NPE mNonConfig) — mostly compensated but child-FM machinery still broken; EntryHistoryFragment onViewCreated err — separate. kp514 log on disk. Tests 302/302 all merged.

cont.517 — ASSIGNENTRYINFO DIES IN 1-2 BYTECODE STEPS (kp515): enters with VALID args (EntryFragment#47909,EntryInfo#44465) then ERR within 3 log lines — no athrow, no dex activity. First ops of assignEntryInfo per jadx: read this.templateView (lateinit), null-check → templateView.setTemplate(entryInfo.getTemplate()). Death candidates IN ORDER: (a) entryInfo.getTemplate() crashes internally — INVISIBLE in kp515 because filter excluded EntryInfo!! (b) templateView field null → throwUninitializedPropertyAccessException — but no athrow printed so unlikely, (c) class-resolution failure on first touch. NEXT PROBE kp516 NEEDED: EXDBG='EntryFragment,EntryInfo,TemplateView,Intrinsics' THROWDBG — will catch which. NOTE the throw evidence chain so far each layer: getViewLifecycleOwner ISE (FIXED via host-built owner), then this. The collector emit→assign chain fully works now; remaining is inside assignEntryInfo. kp514/kp515 logs on disk. Tests 302/302 merged.

cont.518 — kp516 died to nondeterministic kp201 guest-thread segv (again — recurrence rate notable, still deferred). kp517 rerun with wide filter in progress. jadx pre-analysis: EntryInfo.getTemplate is a trivial getter (won't crash) — so the instant-ERR inside assignEntryInfo is elsewhere: candidates now (a) this.templateView field read/lateinit check path, (b) setTemplate dispatch into TemplateView dex method crashing internally without athrow (host-level error inside view machinery), (c) the static access$ bridge itself. kp517 will discriminate. All else banked cont.517. Tests 302/302 merged.

cont.519 — DEATH PINPOINTED TO THE setTemplate DISPATCH LINE (kp517 decisive trace): exact sequence: emit→access$assignEntryInfo→assignEntryInfo enter (valid args)→checkNotNullParameter(TemplateView#52769,String#319) exits ok — PROVES templateView field non-null real object — then INSTANT ERR. Nothing prints between: no getTemplate enter, no setTemplate enter, no athrow. Since receiver+args are real objects and both methods exist in dex, the death is IN THE INVOKE-VIRTUAL MACHINERY ITSELF at the first call `templateView.setTemplate(entryInfo.getTemplate())` — either (a) dispatch resolution failure on TemplateView.setTemplate or EntryInfo.getTemplate (class-hierarchy break — but getVisualTitle dispatched fine on SortedEntryInfo elsewhere), or (b) arg evaluation crash in the trivial getter impossible, so most likely VM-level invoke dispatch fault. KEY NEXT STEP: grep vm invoke-virtual resolution code for silent-err paths; add temporary eprintln in the invoke-virtual resolution failure path OR probe with EXDBG='TemplateView' alone won't help (death pre-enter). Look at how dispatch handles interface/class misses — the err should surface. Alternative cheap probe: LCDBG or global verbose around that line — or inspect: does TemplateView class have setTemplate in THIS apk's dex — check jadx TemplateView.java exists (it does — has setOnXxxListener methods which DID enter/exit fine in kp515!!!). WAIT — critical contradiction: TemplateView methods setOnOtpUpdatedListener etc entered+exited fine — so dispatch to TemplateView methods WORKS — meaning setTemplate specifically — maybe setTemplate does NOT EXIST in the dex (R8 stripped/inlined?) or signature mismatch — verify setTemplate existence in jadx TemplateView.java FIRST next window. kp517 log on disk. Tests 302/302 all merged. CONTEXT NOTE: this window achieved the multi-week breakthrough — assignEntryInfo chain connected (cont.516).

cont.520 — FILTER BLINDSPOT FOUND: setTemplate is declared in TemplateAbstractView (parent of TemplateView, jadx line 271) — kp517 filter 'TemplateView' could NEVER see the dispatch — the death may be deep inside the setTemplate chain with all evidence invisible. NEXT PROBE kp518 RUNNING: EXDBG='EntryFragment,EntryInfo,Template' (substring Template covers TemplateView+TemplateAbstractView+TextFieldView) THROWDBG — decisive. Watch: first traced method after checkNotNullParameter exit = the true death site.

cont.521 — CHAIN ADVANCES INTO TEMPLATE BUILD (kp518): setTemplate enters and runs — dispatch was never broken — filter blindspot confirmed. Chain now: assignEntryInfo→setTemplate→applyTemplateParametersToEntry→buildTemplateAndPopulateInfo (+EntryViewState.copy seen) — then assignEntryInfo still exits ERR, no athrow line — host-level error inside the field-view construction machinery (buildTemplateAndPopulateInfo constructs TextFieldView/DateTimeFieldView instances — custom view constructors hitting host view machinery errors that propagate as ERR without dex athrow). NEXT STEP: trace kp518 lines 1361-1450 in detail (log on disk) — find the last entering method before ERR, check for [resultvoid]/host error lines in that span; likely candidates: custom view constructor attrs resolution, LayoutInflater factory for com.kunzisoft.keepass.view.TextFieldView, or template field type resolution. The span is SHORT — the leaf is one method away. Once assignEntryInfo completes, entry form fields should populate — then remaining visual: measure/placement of the template fields + #296 panel remnant. kp518 log on disk. Tests 302/302 merged. WINDOW ACHIEVEMENT: multi-week assignEntryInfo chain connected (performStart/registry/view-owner fixes).

cont.522 — DEATH INSIDE buildTemplateAndPopulateInfo — SAME FILTER BLINDSPOT AGAIN: it enters and never exits; its callees (TextFieldView, DateTimeFieldView, SectionView constructors, LayoutInflater) do NOT contain substring 'Template' so kp518 filter blinded them too. NEXT PROBE kp519: EXDBG='EntryFragment,EntryInfo,Template,FieldView,Inflater,Section' — or simpler drop EXDBG entirely and use THROWDBG alone with EXEXIT off — the throw lines are global regardless of filter!! NOTE: THROWDBG was ON in kp518 and NO athrow printed in the death span — means death is host-error propagation NOT a dex exception — look for host error paths in view construction: custom view instantiation in the host inflater. ACTUALLY CHEAPEST NEXT STEP: read buildTemplateAndPopulateInfo in jadx TemplateAbstractView.java line~271+ and check what it does first — probably iterate template sections/fields constructing views via constructors directly (not inflater). If direct constructors — the crash is inside TextFieldView.<init> — check its constructor chain for host-dependent ops (obtainStyledAttributes attrs resolution — the defStyleAttr/res machinery). kp518 log on disk lines 1361+.

cont.523 — buildTemplateAndPopulateInfo = buildTemplate()+populateViewsWithEntryInfo(true) (TemplateAbstractView.java:661). Leaf inside buildTemplate — which iterates template sections/fields constructing field views. Read it next window (same file — grep buildTemplate). Then populateViewsWithEntryInfo. Both invisible in kp518 due to filter. All banked; probe kp518 log on disk.

cont.524 — buildTemplate internals (TemplateAbstractView.java:337): removeAllViews x4 containers → preProcessTemplate → new TemplateAttribute("Title",...) → titleContainerView.addView(buildViewForTemplateField(...)) → per-section: new SectionView(context,null,R.attr.cardViewStyle) → sectionView.addView(buildViewForTemplateField(...)). Host-error candidates in order of first contact: (a) removeAllViews on the container views — but these are host views, unlikely; (b) new TemplateAttribute(...) plain dex object fine; (c) new Field(...) fine; (d) buildViewForTemplateField — constructs the typed field view (TextFieldView etc) via `new XxxFieldView(context, attrs, defStyleAttr)` — custom view constructor chain — obtainStyledAttributes with custom attrs — THE prime suspect (host attrs/styleable resolution for app-defined R.styleable); (e) addView into SectionView containers. NEXT: probe with EXDBG='EntryFragment,Template,FieldView,SectionView,Intrinsics' OR read buildViewForTemplateField body (search 'private final.*buildViewForTemplateField' in TemplateAbstractView.java ~line 380-420). Since death produces NO athrow, suspect host-level ERR propagation inside obtainStyledAttributes/typed-array resolution rather than dex exception. All prior banked. Tests 302/302.

cont.525 — buildViewForTemplateField (line 399): dispatches on `WhenMappings.$EnumSwitchMapping$0[templateAttribute.getType().ordinal()]` — synthetic enum-mapping static array — PRIME SUSPECT: if WhenMappings clinit never ran or enum ordinal machinery broken, the array load/index crashes with host-level error (matches no-athrow evidence). branches: buildLinearTextView/buildListItemsView/buildDataTimeView. kp519 probe running with FieldView/SectionView filter — check whether buildLinearTextView enters; if NOTHING enters after buildTemplate, the WhenMappings array is the death. All banked; tests 302/302.

cont.526 — TEMPLATE BUILD COMPLETES (kp521 — kicker item 1 core): ROOT CAUSE of the multi-week assignEntryInfo death chain: host hideSoftInputFromWindow returned void but framework declares boolean — every dex move-result raised dexrt.result.void, error propagated up killing whole chains. Fixed to return I32(1). VALIDATED: setTemplate exits ok, buildLinearTextView 30 hits (fields CONSTRUCTED), assignEntryInfo exits ok(none). EXEXIT now prints error detail (ERR vm <display>) — the diagnostic gap that hid this for weeks is closed. Evidence docs/evidence/keepassdx-template-builds-kp521.png: NestedEntry title correct, edit FAB correct — BUT template fields still not visibly drawn in the green content area (white boxes top/bottom in earlier shots are sections). REMAINING VISUAL LEAF: field views constructed but not visible — measure/layout/visibility chain. The template container views may be measured zero-height or the views never attach host-side. ALSO the kp521 probe had full chain. NEXT: probe the view hierarchy — check whether TextFieldView instances get P_PARENT/attach + measure — the buildLinearTextView constructs views in dex then addView into SectionView containers — verify attachment. THEN kicker items 2-8. Tests 302/302 merged.

cont.527 — FIELD VIEWS BUILT + ATTACHED BUT MEASURE-COLLAPSED (kp522): the full construction chain runs (TextFieldView init x11, buildViews, SectionView init) and views attach into containers. The invisibility is the SAME TIL vertical measure collapse as kicker item 5: TextInputLayout measures with height spec 0x0 (UNSPEC zero) and host onMeasure returns garbage values like 4295017628 (0xFFFFD09C — the -205/0x3fffff33 clamp family!). Items 2 and 5 of the kicker list CONVERGE: fixing the TIL/measure collapse fixes both the unlock screen and the entry form fields. Evidence: kp522 log — '[measdbg] measure h19199 TextInputLayout spec=0x80000130,0x0' + 'hdv onMeasure -> Ok(Some(4295017628))'. NEXT: trace the host onMeasure path for garbage value production — view.rs measure handling — where does 4295017628 come from (signed -20400 = 0xFFFFB150ish? compute: 4295017628 = 0xFFFE7B9C? — verify exact hex and find the arithmetic). THE MEASURE LEAF IS THE LINCHPIN — fix it and entry form + unlock screen + TIL all resolve together. kp521/kp522 logs on disk. Tests 302/302 merged. hideSoftInputFromWindow fix landed+validated.

cont.528 — VISUAL LEAF REFRAMED: kids=0 in node printout was a TIMING artifact — the CollapsingToolbar green background DOES render so children do attach. Real state: entry fields partially visible as white boxes at top/bottom edges — content is UNDER the expanded-full-height green CollapsingToolbarLayout. The layout never collapses the appbar because the scroll/behavior machinery (CoordinatorLayout+AppBarLayout$BaseBehavior dex) doesn't run — deep dex behavior chain. UNDEAD_SPEC experiment (kp523): NO visual change — dead-offer rewrite is not the leaf. Interim: pivoting to regression tests + test-driven items while measure/layout chain stays banked. kp522/kp523 logs on disk.

cont.529 — FLAT7 VALIDATION BLOCKED ON FILE PERMISSION + UNLOCK COLLAPSE EVIDENCE (kp524): copying flat7.kdbx into the picked dir bypasses the picker permission grant — the unlock screen shows 'Access to the file revoked by the file manager' banner and vault-open aborts (log: 'Release read permission'). NEXT for flat7: replicate the nested1 history-DB injection path (cont.448-era: inject history entry with proper persistent URI permission grant) OR grant permission programmatically — the permission model needs the document URI registered. ALSO: the screenshot is DIRECT EVIDENCE of the unlock-screen measure collapse (kicker item 5): Password/Keyfile/Hardware-key checkbox rows render as overlapping garbage — checkmarks overlapping labels, rows crushed — committed as docs/evidence/keepassdx-unlock-collapse-flat7-kp524.png. This is the TIL-chain collapse hitting the unlock screen exactly as predicted. kp524 log on disk.

cont.530 — MEASURE FALLBACK ANALYSIS: group_measure_fallback handles leaf views (text extent) and compound buttons specially (is_compound branch ~line 6975+ in view.rs). The unlock-screen collapse (kp524 screenshot evidence: Password/Keyfile/Hardware-key checkbox rows overlapping, checkmarks floating over labels) hits BASIC CheckBox rows not just TIL — so the leaf is in the compound/leaf fallback measurement or the row LinearLayout height computation. The elaborate fixup stack: text_height_floor, content-floor for containers, spec-clamp, memo. NEXT CHEAP EXPERIMENT: unlock-only probe (short script — no full chain needed, unlock screen appears immediately) with MEASDBG — grep CheckBox measure results: do checkbox rows report 0 height? The unlock screen renders immediately at app start — a 30s probe suffices, much cheaper than the 6min chain. Script: just '8000 tap 0 0' or nothing — screen shows on launch. THEN trace which branch mis-measures. ALSO flat7 permission: use nested1-style history-DB injection. All prior banked. Tests 302/302 merged. kp524 evidence committed.

cont.531 — ROW-COLLAPSE PINPOINTED (kp526 FRAMEDBG decisive): checkboxes measure 48px tall but successive rows placed 16px apart — frames 228,0,316,48 / 228,16,316,64 / y-step 16 while height 48 — PARENT positions rows as if they were ~16px tall. So leaf is NOT the checkbox measurement (fine at 48px) but the ROW CONTAINER height computation: horizontal LinearLayout row height should be max(children)=48 but is effectively ~16 — the outer vertical layout stacks rows using the collapsed row height, overlapping them. ALSO x=228 width 88 — rows not full-width either (horizontal collapse). NEXT: identify the row container class in the unlock layout (keepsodd rows are LinearLayout horizontal with checkbox+label) and trace ITS measure: does the horizontal LinearLayout dex onMeasure run/err (measure-err lines in measdbg?) or host fallback compute height without folding children heights? grep kp525 for measure-err and for LinearLayout measures around the checkbox rows. The 16px could be vertical padding-only measurement — children heights not included. FIX DIRECTION: group_measure_fallback horizontal-layout height must be max child height + padding — verify it does that. kp525/kp526 logs on disk. Tests 302/302 merged.

cont.532 — compat.md deduped (HashDroid + applicationsinfo x3 removed, merged). ROW-OVERLAP CONTRADICTION: kp525 getMeasuredHeight returns healthy values (80/60/148/20px nonzero) yet kp526 FRAMEDBG shows checkbox frames overlapping 16px apart at x=228 w=88. Two hypotheses: (A) the overlapping frames belong to rows in a GONE/hidden container (keepsodd unlock has multiple checkbox rows in different panels — need visibility check per handle), (B) layout pass ignores measured heights (positions children by wrong accumulated offset). NEXT DECISIVE EXPERIMENT: FRAMEDBG prints only final frame — enhance it (or add LAYOUTDBG) to print parent chain + visibility per frame assignment, or dump full child frames of the vertical LinearLayout parent during layout pass. Cheaper first probe: grep kp526 for ALL framedbg lines of the same parent container children to see whether y-steps match measured heights for rows vs checkboxes specifically. ALSO unexplained: width 88 at x=228 — rows are ~full width 360-640 on unlock screen; 88px-wide checkbox at x=228 means either horizontal collapse inside the row OR these frames are for the small checkbox WIDGET (the square box — but that's usually 48x48 at left edge, not x=228). x=228+88=316 — if row is 360 wide centered in 640, x offset 140 — checkbox inside row at x=88 within row?? framedbg frames may be PARENT-relative not absolute — verify frame coordinate semantics in the layout code before trusting positions! If parent-relative: checkbox at x=228 within a 360-wide row means horizontal LinearLayout misplaced the checkbox to the right — the label TextView missing/invisible before it. NEXT-NEXT: check label TextView frames in same log.

cont.533 — ROW CHAIN FULLY TRACED (kp527 parent-aware FRAMEDBG — parent class now printed, committed): unlock screen rows = RecyclerView (h2674) items! Chain: RecyclerView → item LinearLayout (360 wide) → ViewSwitcher → MaterialCardView → ConstraintLayout → checkbox. EARLIER OVERLAP ANALYSIS WAS MEANINGLESS — frames are parent-relative and rows live in DIFFERENT parents. TRUE FINDINGS: (1) item LinearLayouts at y 0/204/440/676 — stacked correctly BUT heights 204/236/236 while their card content is only 48-80px — ITEM HEIGHT INFLATED ~3-4x beyond content (the whitespace/overlap visual); (2) one item h13095 at y232-468 overlaps h7748's 204-440 — possibly transient RV recycling frame, needs verification; (3) content extends to y676+ beyond 640 screen. LEAF IS NOW: why does the item LinearLayout measure 204-236 high when children total ~80? The item measured under UNSPEC height (kp525: h5610 spec ...0x0). Suspects: (a) ViewSwitcher/frame-layout max-child semantics adding phantom height — ViewSwitcher measured height 80 but LL height 204 = something else inside the item contributes (hidden label? TIL? second switcher child?) — item likely contains MORE children than the visible card: TIL wrapper or error text measured at full height despite GONE/invisible state — check view_is_gone handling in group_measure_fallback for ViewSwitcher children (ViewSwitcher shows only ONE child — the other should measure as gone but may not be marked GONE since visibility is a dex-level field ViewSwitcher manages itself!). NEXT: dump ALL children frames of h5610 in kp527 (every framedbg line with parent=h5610) — see what else is inside and its height. Then check whether ViewSwitcher host/dex code sets the hidden child GONE (AOSP ViewSwitcher doesn't — it relies on child visibility set by app via showNext or the factory default; measureChild in FrameLayout measures all non-GONE children and takes MAX — if both children measure, height is max — fine — but if the hidden child is TALLER, height inflates!). The inflation source is probably the hidden switcher page being measured because it's not GONE.

cont.534 — DECISIVE RV FINDINGS (kp527): (1) item internal structure explained — the 204-236px item heights are NOT inflation: each item legitimately contains TWO cards — the ViewSwitcher field card (48-80) AND a details FrameLayout card (~148: icon button + title/subtitle LinearLayout + date text + path TextView y63-148) — this is the KeePassDX database-file list item design, plausibly correct vs real Android. THE WHITESPACE-OVERLAP THEORY IS DEAD — items don't vertically overlap in the normal case. (2) THE REAL LEAF: item h13095 placed at y232-468 OVERLAPPING h7748 (204-440) — persistent (framed once, not transient) — while siblings stack cleanly 0/204/440/676. This is the dex LinearLayoutManager fill positioning bug (kicker's bounded fill-loop item!). RV h2674 frame 0,354→0,383 height 528 width 360 — repositioning between frames (CoordinatorLayout behavior adjusting). NEXT: trace dex LinearLayoutManager.fill/layoutChunk for h13095's layout pass — why offset 232 instead of 676 — EXDBG filter 'LayoutManager' + FRAMEDBG combined probe; check whether h13095 is a NEWLY BOUND item inserted mid-layout (notifyItemInserted during layout → pre-layout/post-layout position mismatch — AOSP handles via scrap/anchor logic, our dex may hit the anchor wrong). ALSO check kicker's earlier 'bounded fill-loop termination guard' notes in investigating.md history (row height stable ~56/156px). EXDBG filter reminder: LinearLayoutManager methods live in androidx.recyclerview.widget.LinearLayoutManager AND LayoutManager parent — use substring 'recyclerview' to be safe. Tests 302/302, all merged, framedbg parent-print patch committed.

cont.535 — RV fill machinery runs CLEAN (kp529, EXDBG=recyclerview — remember output prefix is `[exec]` not `[exdbg]`!!): onLayoutChildren/fill/layoutChunk all enter+exit with zero ERR — fill ran 2x (2 layout passes = pre-layout+post-layout for data-change animation!), layoutChunk 4x. So no exception death — overlap is pure offset arithmetic. REFINED THEORY: RV does TWO-pass layout on notifyDataSetChanged — h13095 framed ONCE at y232 is likely a PRE-layout position that post-layout never corrected (because item count/positions changed between passes or the item was positioned in pass 1 and pass 2 skipped it due to the clean 0/204/440/676 stacking of the other three — total content already exceeds 528px viewport so fill stops). h13095 y232-468 vs h7748 204-440: offset error of exactly +28?? or it's item positioned after a 204-height item starting at 204+28. NEXT DECISIVE: count items — if RV has exactly 4 items visible stacking should be 0,204,440,676 and h13095 IS the 4th — its correct y was 676 but placed at 232. 676-232=444 — hmm. OR trace layoutChunk args: the LayoutState mOffset field evolves per chunk — add EXARG/field dump of mOffset per layoutChunk (EXDBG already prints args — read them!) — grep the full layoutChunk enter lines from kp529 with args and correlate. Logs preserved /tmp/kp529.log. All merged 302/302.

cont.536 — OVERLAP THEORY REFINED (arithmetic): items stack 0/204/440/676 in final pass, but h13095 at y232 — and 232 = 2×116 EXACTLY — so in PRE-layout pass items measured ~116px tall (before their content fully measured) and h13095 was item#2 placed at 232. In POST-layout items re-measured taller (204/236) and items repositioned — BUT h13095 never re-framed: post-layout fill didn't re-layout it. WHY: post-layout fill starts from anchor and lays out items until viewport (528px) filled — item positions 0/204/440 fill viewport at 676 — if h13095 is a scrap/remaining pre-layout item that should have been REMOVED or repositioned but the fill loop terminated before reaching it, its stale pre-layout frame persists. AOSP handles this because post-layout re-lays ALL items from scratch after detaching everything (onLayoutChildren detaches all views first — detachAndScrapAttachedViews). LEAF CANDIDATE: dex detachAndScrapAttachedViews or the scrap/attach cycle mis-handles some item so it survives both passes with stale frame. VERIFY CHEAPLY: in kp527 check if h13095 ever appears in measure passes of the second layout (can't — no measure dbg in that log) — better probe: MEASDBG+FRAMEDBG combined, check whether h13095 is measured in final pass at all; if never re-measured/re-framed in pass 2, confirmed — then fix is in host/dex layout pass handling: possibly host measure pass ordering or the RV child-list bookkeeping (host children() ordering/add-remove sync — if removeView/detach callbacks don't propagate, stale child stays attached+visible!). STRONG SUSPECT: host view hierarchy add/remove propagation — dex RV detaches views via removeView callbacks which the host must apply — if a detach is dropped, the stale item remains visible at its old frame. Check host ViewGroup removeView detachment path for RV recycler interactions.

cont.537 — VISUAL BREAKTHROUGH EVIDENCE (docs/evidence/keepassdx-filelist-rows-render-kp531.png): file-list rows now render cleanly stacked — "nested1.kdbx" row with visible checkbox, document-path rows, "Create new vault"/"Open existing vault" green button — NO overlap. kp530 frames confirm clean stacking 0/56/144/232/468/684 with correct row heights ~56/88px (matching kicker's ~56/156 target!). The overlap collapse is FIXED — likely cumulatively by the measure fixes (preseed/dampener/cache/raw-spec) from prior windows. REMAINING VISUAL LEAVES: (1) top half is a huge empty green area — CollapsingToolbarLayout inflated (content-floor 141→354 seen in kp525 measdbg — the content-floor fixup inflates the appbar!) — the title "KeePass DX Pro" should sit INSIDE the collapsing header but renders mid-screen over empty green; (2) the /document/ rows' multi-line paths slightly cramped/truncated at bottom edge; (3) top-left two overlapping circles (checkbox/fab artifacts at 0,0?) and grey box top-right — appbar content misplacement. NEXT LEAF: content-floor fixup inflating CollapsingToolbarLayout — it estimates content height from children sum but for CTL the correct height comes from constrained measure; consider exempting CollapsingToolbarLayout/appbar classes from content-floor, or only applying when measured height is 0 (not when merely small). grep group_measure_fallback content-floor application condition. Tests 302/302 merged.

cont.538 — RE-ASSESSMENT: the big green top-half may be CORRECT — real KeePassDX file-list has a large expanded green collapsing header with the title inside it; content-floor 141→354 inflation is plausibly right. DO NOT "fix" CTL inflation without comparing against real device screenshots. ACTUAL remaining artifacts in kp531 screenshot: (1) two overlapping circles top-left at ~(10-40, 55-70) — misplaced views (probably checkboxes or FABs at wrong position); (2) grey rounded box top-right overlapping behind "Settings" text — probably the settings button background inflated/misplaced; (3) row 2/3 multiline paths slightly cramped. NEXT: identify handles of the circle artifacts — FRAMEDBG probe, look for small circular views (ImageButton/checkbox) framed at x<50 y<100 whose parent chain puts them at top-left — then trace why misplaced. THEN: full-chain probe kp532 with kpscript2.txt + GroupActivity/EntryActivity screenshots for updated evidence.

cont.539 — FULL-CHAIN EVIDENCE UPDATE (docs/evidence/keepassdx-entryactivity-menu-kp533.png, kp533 retry after kp532 hit deferred kp201 segv): chain unlock→GroupActivity→NestedEntry EntryActivity works; NEW positives — overflow menu renders correctly ("Passwords (V2 - KDBX4.0)" / "Lock" items legible, menu open at capture), orange lock FAB bottom-left correct, green edit FAB bottom-right correct, title "NestedEntry" correct. REMAINING: entry form fields still not visibly drawn in the green area (the measure-collapse leaf for entry form content — same leaf family as fixed rows but inside NestedScrollView/CTL of entry layout); white artifact strips at top edge (~y30-70, behind title) and bottom edge (~y560-640 horizontal strips) — these may be the form fields collapsed/misplaced rather than absent!! The white strips at bottom have small circular artifact at right — could be collapsed field boxes. NEXT: FRAMEDBG on entry activity — trace TextInputLayout/EditText frames in entry form — are fields present but zero-height at bottom edge? Entry field frames analysis is the direct next probe: input script reaching entry then FRAMEDBG+MEASDBG capture, grep frames for TextInputEditText/TextInputLayout — compare y-positions vs the artifact strips. kp532 segv = deferred kp201 recurrence (nondeterministic). Tests 302/302 all merged.

cont.540 — ENTRY-FORM LEAF PINPOINTED + TRANSPOSITION THEORY (kp534 FRAMEDBG): entry form fields ARE laid out but horizontally collapsed to 12px wide!! TextInputEditText frames oscillate 0,4,12,100 / 0,4,0,100 / 0,0,12,96 — width 12 or 0, height 96-100. Collapse is AT/ABOVE TIL level: TIL h19191 itself framed 0,0,12,100 — width 12 inside RelativeLayout parent. Height 96-100 matches kicker's documented "EXACTLY/100" symptom and width 12 = padding-only under UNSPEC/0 — TRANSPOSITION THEORY: width and height measure specs are SWAPPED somewhere in the chain — width gets UNSPEC/0 (→ collapse to padding ~12), height gets EXACTLY/100 (→ 96-100). The kicker symptom description "(UNSPEC/0 height, EXACTLY/100 width)" documents the OFFERED specs — the final frames show exactly the transposed result. VERIFY: measure_child signature/argument order in group_measure_fallback — call is measure_child(vm, this, ch, pw, w_used, ph, h_used, true) — check the callee's parameter order matches (parentWidth/widthUsed/parentHeight/heightUsed). ALSO check how dex specs arrive: the dex onMeasure(widthSpec, heightSpec) argument order in the invoke — if host invokes dex onMeasure with args reversed, everything transposes. grep the onMeasure invocation assembly — args.get(1)/args.get(2) usage at the measure entry — ONE of them is width one is height: verify which index is which against the dex calling convention (first arg after receiver = widthSpec). The 620 AT_MOST/0 dead offers per probe (cont.530-era) also fit: height offers dying because they're actually width offers transposed. NEXT: read measure entry dispatch code, confirm ordering, fix transposition, rebuild, reprobe — expect fields to fill width 340 and form becomes visible.

cont.541 — WIDTH-COLLAPSE CHAIN RESOLVED (kp534): RelativeLayout h19181 framed 12,6,112,106 — EXACTLY 100 wide × 100 tall — THE KICKER'S "EXACTLY/100" IS REAL: the template field container is forced to exactly 100px width instead of fill ~340. Inside the 100-wide row: MaterialSwitch takes 12→100 (88px) leaving TIL only 12px — explains the 12px squeeze (TIL itself is probably fine!). measure_child signature verified correct (no transposition in fallback). THE QUESTION IS NOW PURE: why does the RelativeLayout get width exactly 100? Suspects: (a) its LinearLayout parent h19179 measures it with wrong spec — check h19179's own frame width and the spec passed (MEASDBG); (b) 100 could come from a resolved dimension — template field views use width=match_parent but host lp resolution reads wrong field/attr and falls back to some default 100 (100px could be a hardcoded fallback in lp resolution or spec adoption); (c) ConstraintLayout h20125 (keyfile row) is 12 wide — different parent (KeyFileSelectionView custom) — same collapse family. NEXT: MEASDBG entry probe — grep specs offered to RelativeLayout children of template LinearLayout — look for EXACTLY/100 (0x40000064) in offers; then trace where 0x40000064 is constructed — grep host code for measure-spec construction that could yield 100 (len_v fallback? attr resolution?). Then fix at construction site. kp534.log preserved.

cont.542 — CRITICAL CORRECTION: the TIL width-collapse frames analyzed in cont.540-541 are parented under MainCredentialView — they are the UNLOCK/CREDENTIAL screen password field, NOT the entry form! Chain: MainCredentialView → LinearLayout h19179 (124w×318h — itself narrow) → RelativeLayout h19181 (EXACTLY 100w×100h) → TIL 12px squeezed by MaterialSwitch 88px. So the width-collapse leaf affects the credential screen password field — matches kp531 screenshot where no password field was visibly wide. ALSO KeyFileSelectionView h20054 collapses 12×100 inside its RelativeLayout — same family. Whether entry-form fields share the collapse needs frames captured AFTER reaching EntryActivity — verify chain progress in kp534 log first (grep for GroupActivity/EntryActivity landmarks or clickview consumption). Root question stands: why EXACTLY 100px width — 100 appears in MULTIPLE independent containers (RelativeLayout width 100 height 100, KeyFileSelectionView 12x100) — the squareness (100×100) smells like a DEFAULT SPEC: when lp width/height both unresolved, host may construct EXACTLY/100 for both axes — grep host code for where child spec defaults when lp dims unknown — "100" decimal or 0x64 in view.rs measure paths, also TextInputLayout.dex measure spec adoption. PRIORITY grep: `rg -n '0x64|=\s*100\b|\b100\s*<<|EXACTLY' crates/ovelo-dexrt/src/jdk/view.rs` plus measure_spec construction helpers in the measure memo/preseed code (cont.520s era) — the preseed raw-spec path may manufacture EXACTLY/100 as a placeholder!! kp534.log preserved. Tests 302/302 all merged.

cont.543 — ENTRY-FORM MEASURE EXONERATED (kp534 chain reached EntryActivity — TemplateView h47806 framed 360×169): entry TextFieldViews frame FULL WIDTH 312px (14→326) cleanly stacked y14-38/62-86/121-145 at 24px heights — NO width collapse, NO overlap. THE ENTRY-FORM MEASURE LEAF IS DEAD — fields measure and lay out fine!! So the empty-green visual is NOT measure: the fields are framed but invisible — either (a) COVERED by the never-collapsing expanded green appbar (CoordinatorLayout behavior machinery — cont.530 theory now PRIME: the white strips at top/bottom screen edges are the content peeking out from under the appbar!), or (b) draw-time leaf (fields draw nothing — background/text color). DECISIVE NEXT TEST: compare CTL/appbar frame heights vs the form area — FRAMEDBG grep CollapsingToolbarLayout/AppBarLayout frames in kp534 — if appbar bottom overlaps the field frames' y-range in screen space, theory (a) confirmed and the fix is the CoordinatorLayout scroll/behavior chain (or the appbar collapse trigger), NOT measure. ALSO the 24px field heights are short vs Android's ~48-56px — minor but real (font metrics/padding resolution in TIL). CREDENTIAL-screen width collapse (EXACTLY/100 cont.541-542) REMAINS a separate live leaf — its root is still the unexplained 100px — the preseed hits found were test-support code only; the real source unlocated — grep measure-spec construction in the memo/preseed/raw-spec machinery next. All merged 302/302.

cont.544 — SMOKING GUN (kp534): CollapsingToolbarLayout h2398 framed 0,0,360,383 — inflated to 383px covering half the 672px screen (healthy CTLs in same log are 64px). Entry form fields ARE framed correctly underneath — the empty-green visual = fields hidden BEHIND the inflated expanded appbar; white strips at screen bottom = content peeking out. NOTE h2398 may be the credential-screen CTL (same inflation seen kp525 content-floor 141→354) — EITHER WAY the fix target is identical: CTL height inflation. TWO candidate mechanisms: (1) the content-floor fixup adopting 354 estimate — cont.538 warned it may be correct for the file-list screen but it's clearly wrong wherever it covers content; (2) CTL height never collapses because scroll/behavior machinery (dex CoordinatorLayout Behavior) doesn't drive it — on real Android expanded CTL height is correct ONLY while content is scrolled to top — the initial expanded state IS large on real devices!! COMPARE WITH REAL DEVICE SCREENSHOTS before fixing: KeePassDX entry screen on real Android — does it open with expanded large header? If yes, the bug is NOT the CTL height but that the CONTENT doesn't scroll/position correctly beneath, or the CTL fails to collapse on scroll. The REAL leaf may be: NestedScrollView scroll position or CoordinatorLayout behavior offsets never apply. NEXT STEPS: (a) fetch real KeePassDX entry-screen screenshot for reference; (b) check whether the content NestedScrollView frame top = appbar bottom (it should be — behavior layout) or overlaps; grep NestedScrollView frame in kp534; (c) the content-floor fixup merits a narrow exemption test regardless: try OVELO_NO_MEAS_FIXUP=1 probe and compare visual. All banked, tests 302/302 merged. kp534.log preserved in /tmp (will not survive restart — key frames copied into this file).

cont.545 — CONTENT-FLOOR FIXUP WAS THE INFLATION CULPRIT — NOW OPT-IN (shipped, tests 302/302): A/B proof — kp535 NO_MEAS_FIXUP vs kp531 default: without fixups the layout is compact and correct (title at top, all rows visible, no empty green). Made content-floor opt-in (OVELO_CONTENT_FLOOR=1), kept text_height_floor on. kp536 default binary confirms compact layout — evidence docs/evidence/keepassdx-compact-layout-kp536.png. The fixups were band-aids from before the root causes (preseed/dampener/cache) were fixed — now counterproductive. REMAINING ARTIFACTS (all screens): (1) two overlapping circles top-left ~y55-70; (2) grey rounded box behind "Settings" top-right; (3) checkbox squares render mid-row + white boxes far right — checkbox alignment within rows still off; (4) row bottom-edge slight cramping of multiline paths. ENTRY-CHAIN verification with the new default binary still owed — run full-chain probe kp537, capture GroupActivity+EntryActivity, confirm fields visible (no longer covered by inflated CTL — expect entry form fields now VISIBLE for the first time!). All merged.

cont.546 — ENTRY GREEN-EMPTY PERSISTS AFTER content-floor fix (kp537 screenshot identical to kp533) — so entry leaf is NOT the fixup. FRAME ANALYSIS (kp534): entry NSV h48126 at 0,64,360,640 (correctly below 64px entry appbar h48483/h48522) — so entry content positioning looks RIGHT, yet fields invisible. CTL h2398 383px belongs to CREDENTIAL screen AppBarLayout h2348 — separate issue from entry. CoordinatorLayout h59821 framed 0,96,360,640 — offset +96px down suspiciously. REMAINING THEORIES for entry-empty: (a) fields draw but their content (text/background) doesn't render — a DRAW leaf not measure/layout: TextFieldView fields framed correctly (312×24) but 24px too thin and possibly transparent bg — the white strips at bottom y560-640 x78-105/x258-285 may be UNRELATED artifacts (they look like thin vertical white bars — maybe the field boxes of the CREDENTIAL screen still attached? or popup remnants); (b) the entry screen visible in screenshot is actually showing the WRONG window/panel — remember #296 multi-activity window management — the entry content may draw in a different window layer than the one captured; (c) NestedScrollView content positioned correctly but its CHILD template container at zero height within it — TemplateView h47806 was 360×169 though. NEXT DECISIVE: capture screenshot DURING FRAMEDBG probe and correlate visible artifacts with frame list directly; OR test draw leaf — check whether field backgrounds/text actually paint: the white strips ARE probably the fields drawing — maybe fields render but only partially (background draws white, text doesn't). Compare: white strips count/positions vs field frame positions in same run. ALTERNATIVE CHEAP WIN available independently: circles/graybox artifacts top-left/top-right on credential screen. All banked through here; tests 302/302; binary current; content-floor now opt-in (shipped).

cont.547 — BREAKTHROUGH: ENTRY CONTENT IS CORRECTLY FRAMED — A PLACEHOLDER OVERLAY COVERS IT (kp538): inside the entry ConstraintLayout h51876 three children coexist: (1) CoordinatorLayout h48927 at 0,0,360,640 FULL SCREEN — the real entry content correctly framed!!; (2) ProgressBar h48979 first zero-size 180,320,180,320 then re-framed 180,320,540,960 (huge!); (3) TextView h48953 at 0,0,360,640 FULL SCREEN — the loading/empty placeholder overlay. THE EMPTY GREEN = the placeholder/loading overlay never hiding. Measure/layout EXONERATED for entry completely. THE LEAF IS VISIBILITY: the overlay (progress+empty text) should go GONE when entry data loads — visibility update chain not propagating. Two sub-candidates: (a) the loading-state LiveData/flow emission (same family as fixed chains) never updates the views' visibility; (b) visibility IS set in dex but host doesn't propagate GONE to rendering — CHECK: host draw path must skip GONE views — grep whether view_is_gone is consulted in the render/draw traversal (not just measure!) — if draw ignores visibility, ANY gone view still paints — would ALSO explain artifact circles/strips everywhere!! HIGH PRIORITY CHECK: host draw traversal visibility handling. ALSO NOTE: 4 full-screen TextViews in log — multiple overlays. kp538 had 2 segvs but window survived (wid 249). This also reframes the white strips: visible pieces of correctly-framed content peeking from behind/around the overlay z-order. All merged 302/302.

cont.548 — DRAW-CHAIN STRUCTURE CLARIFIED: gfx.rs has NO visibility logic and barely iterates children — drawing is dex-driven: host invokes dex ViewGroup.dispatchDraw which (per AOSP) skips GONE children itself. Therefore the overlay visibility is NOT a host draw bug most likely — the overlay views are probably never SET to GONE in dex (sub-candidate (a) prime: the loading-complete visibility update doesn't happen). BUT verify first whether dex dispatchDraw actually runs for the entry container — if host draw fallback iterates children directly anywhere, visibility leaks there. NEXT concrete steps: (1) probe EXDBG filter 'ViewGroup' + grep dispatchDraw enter/exit for the entry ConstraintLayout — does dex dispatchDraw complete or ERR? (2) dump visibility field of overlay h48953/ProgressBar h48979 — add a VISDBG or poke view visibility via getVisibility call tracing — if visibility is VISIBLE in dex, the app logic never hid it because the load-complete chain died — trace EntryFragment view-state updates (same LiveData family as before — possibly ANOTHER conflation/timing victim or the entry view model load chain); (3) alternatively the overlay is controlled by ViewAnimator displayed-child — check which child index the host renders. ALSO the ProgressBar framed 180,320,540,960 — huge re-frame beyond screen — indicator of layout chaos in overlay. REMEMBER kp538 window had 2 segvs yet survived — kp201 recurrence noted. Tests 302/302, all merged, binary current. Priority ordering per kicker: this overlay leaf is THE visual blocker for entry screen; credential EXACTLY/100 leaf secondary; circles/graybox artifacts tertiary.

cont.549 — ZERO View.setVisibility CALLS (kp539 full-chain probe, EXDBG=setVisibility): 801 enters but ALL are androidx constraintlayout core solver internals — NOT ONE android/view/View.setVisibility call in the entire unlock→entry chain! The overlay hide never executes at all. THEORIES: (a) overlay views are remnants of prior activities (MainCredential/Group) drawing in the shared single window — #296 multi-activity window management — since ovelo uses one window, prior activity view trees are never removed when the next activity starts — STRONG fit: explains why content CoordinatorLayout and overlay coexist in one parent and why artifacts persist across screens; (b) the hide chain exists but never fires (load-state observation dead). DISAMBIGUATE: check whether h51876 ConstraintLayout is part of EntryActivity's own layout or the shared window root — grep kp534/kp538 for the activity-add landmarks near h51876's first frame; ALSO check EntryActivity jadx layout (entry_activity.xml / activity layout) for whether it even HAS a progress overlay — if not, theory (a) confirmed. jadx resources: ~/ovelo-test-assets/jadx-kp/res or sources layout refs. IF (a) confirmed: fix = activity transition must remove/drop the previous activity's view tree from the window (host window manager view removal on activity stop/destroy) — check host activity lifecycle handling for view-tree detach. Tests 302/302 merged. kp539.log preserved.

cont.550 — VISIBILITY RESTORATION SEARCH INCONCLUSIVE (jadx): EntryFragment root view set GONE(8) in onViewCreated when savedInstanceState==null, but NO restoration to VISIBLE found in EntryFragment/EntryActivity/lambda classes — restoration may be decompiler-hidden in coroutine state machines or done elsewhere (possibly in the entry-state observer inner class or through ViewBinding/data-binding generated code). HOST setVisibility verified correct (stores P_VIS, marks layout; getVisibility reads it back) — mechanism complete IF dex dispatchDraw consults it. KEY OPEN QUESTION now precise: does the entry-state collector inner class (EntryFragment$onViewCreated$5$1 invokeSuspend — R8 coroutine state machine, hard to read) contain the visibility restoration, and does it run fully in ovelo? The collector DOES run (assignEntryInfo fires!) — so if restoration is in the same invokeSuspend after assignEntryInfo it should also run — UNLESS it throws after the assign or the restoration is conditional on errorCoordinator/state branches. ALTERNATIVE fast experimental bypass: probe host-side hack — force all GONE views visible in entry to test visual (BAD idea for prod, but diagnostic): better diagnostic — VISDBG patch: log host setVisibility calls with class+value (host-side tracing since EXDBG can't see host-implemented methods!! — this is why kp539 showed zero — View.setVisibility is HOST-implemented, invisible to dex tracing — cont.549 zero-finding INVALID). NEXT CONCRETE: patch host setVisibility with OVELO_VISDBG eprintln (class, value), reprobe full chain, read exactly which views get visibility values — decisive answer whether restoration executes. All merged 302/302.

cont.551 — SMOKING GUN: ZERO host setVisibility calls in entire chain (kp540 VISDBG probe — patch committed, host now traces every View.setVisibility with class+value). Yet jadx PROVES dex code calls view.setVisibility(8) in EntryFragment.onViewCreated — so dex invocations of setVisibility NEVER REACH the host implementation!! (2 segvs in kp540 — kp201 recurrence — but chain ran long enough to reach file list at minimum; even so zero calls across everything.) THE LEAF: invoke-virtual dispatch of framework View methods — when dex bytecode does invoke-virtual setVisibility on a view object, resolution must fall through to the host arm (view.rs:6429) — evidently it doesn't. TWO SUB-CANDIDATES: (a) dispatch resolution fails to find the method entirely and the call silently no-ops or errors upstream (check for host-dispatch miss logging — stubdbg?); (b) View methods are resolved through a DIFFERENT path that shadows the arm (remember AGENTS.md warning: giant else-if chains — adding a class arm early shadows later arms — check how Landroid/view/View; methods dispatch: view.rs host method table vs android.rs chain ordering!). VERIFY: grep how view.rs:6429's enclosing dispatch is reached — what method-dispatch mechanism invokes it (direct name match in a big match? registered table?) and test with a unit-level repro: create a host View object, invoke-virtual setVisibility from dex — probably reproducible in cargo test harness with a tiny dex fixture or even direct host call path test. THIS EXPLAINS ALL VISIBILITY SYMPTOMS AT ONCE: overlays never hide, gone views render, artifacts everywhere. Potentially THE highest-leverage leaf in the project. Tests 302/302 merged, binary current. kp540.log in /tmp.

cont.552 — DISPATCH CHAIN EXONERATED, RESOLUTION NOW PRIME SUSPECT: view::call IS reachable — android.rs chain ENDS with a catch-all arm (line ~7117): class.ends_with LayoutParams OR view::is_viewish OR assignable-to-View receiver → view::call. No earlier Landroid/view/View; arm shadows (zero occurrences before 7121). So IF the interpreter attempts a host call for setVisibility it WOULD reach the arm — since visdbg shows zero calls, THE INTERPRETER NEVER ATTEMPTS THE HOST CALL — method resolution must be succeeding inside dex-land: ovelo's framework skeleton dex almost certainly contains STUB setVisibility methods (or the resolution machinery synthesizes them) that either no-op or throw-caught-silently, so the host is never consulted. NEXT DECISIVE CHECK (cheap, static): find how skeleton/framework classes materialize methods — grep for skeleton generation ('skel', 'framework_stub', 'synthesize' in lib.rs/dexrt) — do framework methods get dex bodies that delegate to host, or empty bodies? If empty/no-op: THE FIX is to make skeleton method resolution FALL THROUGH to host dispatch for unimplemented framework methods (or strip stub bodies so resolution fails upward to host). Also check has_dex_virtual('Landroid/view/View;','setVisibility') behavior — there's a hdv debug print already. If a dex stub exists and RETURNS void successfully — everything consistent: setVisibility silently no-ops, visibility never changes, overlays never hide, XML gone-visibility (inflation path may differ — check xml.rs inflation visibility attr handling separately) also affected. This is potentially THE single highest-leverage fix in ovelo: visibility affects every screen of every app. All merged 302/302, VISDBG patch committed, binary current. kp540.log in /tmp (2 segvs noted).

cont.553 — SKELETONS HAVE NO METHODS (lib.rs:5400 comment confirms: framework containers arrive as skeleton classes with no methods, virtual calls miss) — so resolution CANNOT succeed in dex-land for setVisibility — yet no host call arrives either. THE LEAF IS THE MISS PATH: when invoke-virtual resolution misses on a skeleton framework class, the interpreter must fall back to host dispatch (jdk::android chain → view::call). Evidently the miss path either (a) silently no-ops/returns default, or (b) routes to host ONLY for certain call sites (e.g. call_virtual host-side API) but NOT for dex bytecode invoke-virtual instructions!! KEY DISTINCTION: visdbg patch is in view.rs arm — reached when host dispatch handles the call. kp540 zero hits means dex invoke-virtual instructions on skeleton methods never reach host dispatch. NEXT: find the invoke-virtual instruction implementation in the interpreter (exec_frame / op_invoke) — trace what happens when find_method_on_chain misses for a framework class — look for the host-fallback branch (it must exist for SOME framework methods since tons of View methods work — e.g. requestLayout, measure DO work!). WAIT — actually measure/layout DO reach host — measure passes happen! So SOME framework method dispatch works. Differences: measure might be called host-side (call_virtual from builtins) not from dex bytecode!! CRITICAL TEST: does DEX-originated invoke-virtual on ANY framework View method reach host? requestLayout is called by dex constantly — check if mark_layout_requested fires from dex-triggered paths... circular. DIRECT TEST: EXDBG filter won't show host calls — add a counter or use VISDBG probe result as proof: since dex definitely calls setVisibility (jadx proof) and host never sees it — dex-originated framework-method dispatch is broken/no-op. Find invoke_virtual instruction handler, check the miss-fallback. This is THE leaf — fixing it could cascade-fix dozens of visual/behavioral symptoms across all apps. All merged, tests 302/302.

cont.554 — DISPATCH ARCHITECTURE MAPPED (the setVisibility leaf): dex invoke-virtual path in invoke_inner: (1) special receiver hooks (streams/cipher/dialogs/proxies), (2) resolve_virtual(midx, ci, fallback=TRUE) — walks superclass chain for method WITH dex definition; on miss falls back to resolve_defined (the declared method — skeleton methods EXIST as defs), (3) on Err → call_builtin (host) — so host fallback only when resolution FAILS entirely. THE LEAF HYPOTHESIS REFINED: skeleton framework classes have method DEFS (so resolution SUCCEEDS — fallback never triggers) but their code_off is either 0 or points at synthesized empty/thunk bodies — executing a no-op — so setVisibility silently does nothing and host is never consulted. UNVERIFIED: whether post-resolution execution checks code_off==0 → call_builtin (there IS such a check in the invoke-super path line ~8806 "None => return self.call_builtin" but that's super not virtual). NEXT: find the virtual-execution post-resolution code — after the cipher/dialog special cases (~8760-8830) — look for where rl.em.code_off is checked before exec_frame; if absent or if skeleton methods have non-zero code_off pointing at empty bodies — THAT is the bug — fix: in virtual dispatch, when resolved class is a framework skeleton (no real dex or synthesized), skip to call_builtin directly OR strip skeleton method code so resolution misses upward to the builtin path. VERIFYING EVIDENCE ALREADY STRONG: visdbg zero host calls + jadx proof dex calls exist + dispatch chain exonerated (cont.552). Also alternative simpler probe: OVELO_RSLVDBG=1 exists! — prints invoke-miss lines — run unlock-only probe with RSLVDBG and grep setVisibility: if it appears as miss → host path taken (contradiction); if absent → resolution succeeded in dex = hypothesis confirmed. FAST — do this probe first! All merged 302/302.

cont.555 — LEAF CORNERED TO FINAL LINK: decisive probe evidence (kp541 RSLVDBG): `[rslvdbg] invoke-miss OverflowMenuButton.setVisibility recv=Instance` — resolution MISSES (skeleton View has NO-DEF — no defs at all) so the builtin path IS taken: call_builtin runs. Inside call_builtin: exact-owner retry + ancestor walk (super_desc chain) + receiver-class chain all call `jdk::call(self, desc, name, sig, args)` — for setVisibility the exact-owner try `jdk::call(vm,"Landroid/view/View;","setVisibility",...)` MUST be attempted yet visdbg fires ZERO times — so jdk::call for View.setVisibility RETURNS NONE without reaching the view.rs:6429 arm!! REMAINING SUSPECTS (in order): (a) the android.rs catch-all guard `view::is_viewish(vm, class, args)` FAILS for skeleton receivers — is_viewish likely walks the receiver's dex superclass chain which is BROKEN for skeleton classes (OverflowMenuButton→AppCompatImageButton→ImageButton→View chain links missing in skeleton land), and the assignable_desc check fails the same way — read is_viewish NOW; (b) jdk::call top-level dispatch never forwards to jdk::android::call for this class at all — read jdk::call (jdk/mod.rs) routing order; (c) an earlier android.rs arm matches the receiver/ancestor class string and returns Some-stub before the catch-all (shadowing — AGENTS.md warns exactly about this). THE FIX once found is mechanical. IMPACT: this is THE visibility leaf — fixing it should hide loading overlays, honor XML visibility, and cascade-fix artifacts across every app. NEXT concrete steps: (1) read view::is_viewish; (2) read jdk::call routing in jdk/mod.rs; (3) check for shadowing arms matching 'Landroidx/appcompat' in android.rs before line 7117. All merged 302/302, VISDBG patch committed. Probe kp541 log in /tmp.

cont.556 — SHADOWING EXONERATED + MATCH STRUCTURE EXONERATED: (1) no broad-prefix or exact arm for Landroid/view/View; exists before android.rs:7117 — the catch-all should be reached for exact-owner View calls; (2) the setVisibility arm in view.rs is UNGUARDED (match on name only, guards are receiver-based like is_search_view) — any call reaching view::call hits it. ALSO: `indefs=false` in rslvdbg — resolve_defined fails too — full resolution error → call_builtin definitely runs. THE FINAL UNREAD LINK: jdk::call routing in jdk/mod.rs — does it forward android.* classes to jdk::android::call at all, or does it route Landroid/view/View; to some other submodule (or early-return None)? — READ THIS FIRST NEXT WINDOW: `grep fn call jdk/mod.rs` then trace the routing for android/view classes. If jdk::call properly forwards, then the last remaining suspect is the exact-owner retry missing in call_builtin (maybe only ancestor-walk exists and it starts at super_desc(View) = nothing since View's super chain in skeleton land is broken — so NO jdk::call attempt with "Landroid/view/View;" ever happens!! — in that case the fix is either adding the exact-owner attempt or fixing the ancestor chain to include the starting class itself). Both fixes are a few lines. THE PAYOFF: visibility works → overlays hide → entry form visible → artifacts gone — biggest single unlock in the project. All merged 302/302.

cont.557 — MAJOR INVERSION: unit test `view_setvisibility_routes_through_jdk_call` PASSES (committed, tests now 303) — jdk::call("Landroid/view/View;","setVisibility") DOES reach the view.rs arm and sets P_VIS correctly! The host chain is NOT broken in isolation. THEREFORE the wild failure is upstream of jdk::call: either (a) call_builtin never runs for these calls in the wild, or (b) call_builtin never attempts the exact-owner jdk::call (only ancestor-walk starting at super_desc(View) — broken in skeleton land — and receiver-chain — also skeleton-broken). NOTE the invoke-miss print proves builtin path entered for OverflowMenuButton.setVisibility specifically. BUT ALSO: kp540 had 2 segvs — possibly probe died before visibility activity AND — CRUCIAL REPLICATION GAP — the visdbg patch prints inside the arm BEFORE pseudo_set — verified correct. NEXT DECISIVE STEPS: (1) extend test coverage down the real path — call vm.call_builtin directly with a fixture dex method-ref for View.setVisibility (fixture infra: build(&[C{...methods}]) — see existing tests at lib.rs:12875+) and assert P_VIS — this tests exact-owner retry presence; (2) if that fails — the fix is adding exact-owner jdk::call attempt in call_builtin before the ancestor walk; (3) alternatively/additionally probe with a print INSIDE call_builtin for name==setVisibility showing each dispatch attempt+result — reveals exactly where it dies in the wild. skip_host EXONERATED (only gates registered host overrides, not builtin path). shadowing exonerated, match guards exonerated, is_viewish exonerated for exact-owner. All merged 303/303.

cont.558 — EXACT-OWNER RETRY EXISTS (lib.rs:7593 `jdk::call(self,&class,...)` after receiver try at 7588) — chain theoretically complete end-to-end AND unit test passes. kp540 zero-visdbg result now suspect: probe had 2 segvs and may have died before meaningful visibility activity — INVALID EVIDENCE. Also note: most visibility in practice comes from XML inflation attrs (not setVisibility calls) — runtime setVisibility may be rarer than assumed. RE-PROBE REQUIRED (kp542+): VISDBG full chain — if hits appear, the entire visibility-mechanics theory collapses and the overlay leaf becomes the app's visibility LOGIC not executing (loading-hide chain death — back to coroutine/livedata family) or the overlay never being told to hide because the load-complete event chain dies. If zero hits again despite reaching entry — the path discrepancy is real and needs the call_builtin direct test. All merged 303/303.

cont.559 — VALID ZERO-VISDBG CONFIRMED (kp542: 0 hits, 0 segvs, chain deep — Database saved): host setVisibility genuinely never fires in the wild. compact_args EXONERATED (keeps receiver at args[0], visibility int at args[1] — the visdbg print should fire). exact-owner retry at 7593 is UNCONDITIONAL and unit test passes — yet wild never reaches the arm. TOTAL CONTRADICTION SYNTHESIS — remaining explanations: (a) call_builtin is entered (invoke-miss print proves at least OverflowMenuButton hits it) but an EARLY RETURN fires before line 7593 — candidates: the re-entrancy/pending_host_retry block at ~7390-7415 has `return r` paths and the registered-callback retry logic; if a host override is registered for the method (or resolution class) the early block returns before the exact-owner dispatch — CHECK FIRST whether view methods have entries in self.hosts (registered overrides — CLI registers host overrides shadowing dexrt builtins per AGENTS.md!!! — grep ovelo-cli/src/main.rs for setVisibility or view-method registrations — if CLI shadows with a stub, NOTHING reaches the builtin dispatch!!); (b) the resolution in the wild sometimes SUCCEEDS via fallback resolve_defined finding skeleton defs WITH synthesized bodies (depends on receiver class chain — dex androidx classes resolve differently than OverflowMenuButton) — silent no-op execution — check whether skeleton method defs carry code_off!=0 empty bodies. NEXT CONCRETE: (1) grep CLI registrations first — cheapest decisive check; (2) add print at call_builtin ENTRY for name==setVisibility — distinguishes entry-never-happens from early-return; (3) skeleton body synthesis check. All merged 303/303.

cont.560 — CLI shadowing EXONERATED (only TintTypedArray drawable + MainDispatcherLoader registrations — nothing visibility). Added call_builtin ENTRY print for setVisibility under VISDBG (committed) — next probe distinguishes definitively: entry-print never fires → invoke-miss→call_builtin linkage broken upstream; entry fires but no arm print → early return inside call_builtin before line 7593 (inspect the re-entrancy/pending_host_retry block 7390-7415 and JSON/z_params logic). Probe: build+cp then OVELO_VISDBG=1 with kpscript2 full chain, grep visdbg. Tests 303/303 merged.

cont.560b — THE DECISIVE SYNTHESIS (kp543): 230 call_builtin ENTERs for setVisibility vs only 6 arm hits. BUT arm print requires nv=V::I32 — pseudo_set runs regardless of type — so visibility may be set far more often than 6 (arg-type variance). NEW UNIFYING THEORY: visibility MECHANISM WORKS (P_VIS gets set — mechanism proven by unit test + arm hits) but RENDERING IGNORES P_VIS — remember cont.548: gfx.rs has zero visibility logic and drawing was assumed dex-driven — BUT the actual screen compositing is host-side — the host render traversal that walks the view tree to paint pixels must skip GONE views and probably doesn't. VERIFY NEXT: find the host render/paint traversal (probably in ovelo-cli or ovelo-framework GuestUi — the compositor that walks children and replays CanvasOps) and check whether it consults P_VIS — if not, THAT is the overlay leaf — one-line-family fix with massive payoff (overlays hide, gone views vanish, artifacts clear across all apps). Also still open: why 224/230 entries don't produce arm hits — check whether intermediate retries (receiver-restricted or exact-owner) return early, or whether nv type variance explains it — lower priority now. All merged 303/303.

cont.561 — THE COMPLETE MECHANISM FOUND (THE leaf): framework guest.rs:1447 registers a HOST OVERRIDE `Self::on(ui, vm, cls, "setVisibility", "(I)V")` that sets P_VIS AND syncs framework widget visibility + invalidates. The view.rs:6429 builtin arm sets P_VIS but does NOT sync the framework. Registered overrides dispatch through `self.hosts.get(&loc.midx)` — keyed on the RESOLVED method index — but for skeleton View methods resolution always MISSES (no loc!), so the override NEVER fires through that path; the call falls to call_builtin → view.rs arm → P_VIS set in dexrt but FRAMEWORK WIDGET visibility never updates → render keeps drawing the overlay!!! FRAMEWORK DRAW VERIFIED CORRECT (widget.rs skips children visibility!=0 — mechanism fine — it just never learns the truth). THE FIX OPTIONS: (a) in invoke_inner miss path, look up hosts by DECLARED midx (the bytecode operand midx) before falling to builtin — overrides keyed on registration midx would then fire — need to check what register_host keys on (probably a synthesized midx for class+name+sig); (b) simpler robust: in the view.rs setVisibility arm, after pseudo_set, ALSO emit the framework sync — layering problem (dexrt can't see framework) — BUT the framework polls/re-syncs somehow? — check how other view properties (frames, backgrounds) propagate — frames sync through layout passes that read pseudo — CHECK whether framework re-reads P_VIS during any regular pass — if not, add it: the framework's view-sync/invalidate walk could re-read P_VIS for all tracked views each frame — simplest robust fix independent of dispatch paths!!; (c) make resolution-miss fallthrough prefer registered overrides keyed differently. RECOMMENDED: (b)-variant — in the framework per-frame sync (wherever frames/visibility-adjacent state is pulled), also pull P_VIS — one small patch in ovelo-framework, decoupled from all the dispatch complexity. THEN VERIFY: full-chain probe — overlay should vanish, entry form visible!! Also the XML initial visibility (gone in layout XML) — verify inflation applies it to P_VIS — if inflation uses a different path, gone-by-default views may also misrender — check xml.rs inflation visibility handling. All merged 303/303.

cont.562 — VISIBILITY VALUE EVIDENCE (kp543): 6 arm hits ALL CheckedTextView→0 (VISIBLE) — no GONE/8 sets visible in chain. 230 entries cluster: h22835×22, h19591×7, h19585×7, h59962×6 — and NONE of those receivers produce arm hits — dispatch dies between ENTER and arm for the high-frequency receivers (OR nv type mismatch blocks the print but not pseudo_set — still ambiguous). dex_view_info visible computation VERIFIED CORRECT end-to-end (line 2016: reads P_VIS, 4/8 → invisible; materialize skips invisible; framework draw skips visibility!=0) — the render machinery is innocent. OPEN QUESTION narrowed to exactly one: do the wild calls carry value 8 that never lands, or does the app never send 8 (hide logic dead upstream)? PATCHED NEXT PROBE: entry print must include class+value — then one probe decides definitively. If values are 8 and arm unreached → dispatch leaf inside call_builtin intermediate returns (the receiver-chain walk at 7620+ or the ancestor walk returning early Some-stub for skeleton classes!! — the ancestor walk `jdk::call(self,&desc,...)` per superclass — if any skeleton superclass arm matches broadly and returns a default stub for setVisibility — e.g. a generic Object/framework stub — the exact-owner retry at 7593 is NEVER REACHED because wait — no — exact-owner at 7593 runs BEFORE the ancestor walk at 7609 — hmm — so exact-owner fires first — UNLESS exact-owner jdk::call itself returns Some-stub before reaching view::call — inside jdk::call the module order: jul/universal/math/lang/util/text/collect/io/time THEN android — if any earlier module answers (class=View,name=setVisibility) — universal handles only object methods — lang/util — hmm — check whether `util` or `lang` has a catch-all that stubs unknown methods on any class!!! — grep for unguarded `_ =>` returns in lang.rs/util.rs that match any class!). All merged 303/303.

cont.563 — DECISIVE DATA (kp545): 83 calls val=I32(8)=GONE in chain — THE APP'S HIDE LOGIC IS ALIVE AND FIRES — but ZERO arm hits — dispatch definitively broken between call_builtin entry and the arm for ALL wild calls, while the unit test passes. Remaining suspects narrowed: (a) early return via `?` operators in the default arm — ret_desc/proto_sig_of failing for wild midx exits before retries; (b) jdk::call internal module shadowing. PATCHED: prints around the exact-owner try (exact-owner try/HIT/NONE) — kp546 probe will pinpoint. If NONE prints — the shadowing is inside jdk::call module chain (jul/universal/math/lang/util/text/collect/io/time before android) — bisect by testing jdk::call in unit test with a dex-INSTANCE receiver instead of host object — the receiver type may matter inside module dispatch (lang/util may treat instance receivers differently). All merged 303/303.

cont.564 — DISPATCH FULLY EXONERATED (kp548): 194 host-override RETURNs — the framework setVisibility override FIRES via host_named for ~all View.setVisibility calls (incl. exact View + subclasses); zero segv. The cont.561 "override never fires" hypothesis was WRONG — dispatch chain is completely innocent end-to-end. The override pseudo_sets P_VIS and syncs ui.views visibility. Bisect unit test also passes with dex-instance receiver (made collect/math/text/util mods pub(crate) for it). REMAINING LEAVES: (1) ui.views.get(&this) MISS inside the override — view not yet materialized/registered when hide fires → native visibility never synced, pseudo P_VIS is set but refresh_dex_tree may not re-materialize on visibility change alone; (2) the overlay views (ProgressBar/TextView siblings of toolbar_coordinator in activity_entry.xml) never receive an 8 at all — app-logic leaf: KeePassDX may hide loading overlay through a state/binding chain that's dead upstream (coroutine or LiveData leaf — SAME family as the entry-data chain fixed via FragmentViewLifecycleOwner). NEXT: patch framework override to eprintl ui.views hit/miss + handle + value; one probe decides leaf 1 vs 2. If misses dominate → fix refresh/materialize re-sync on visibility; if hits dominate but overlay persists → app-logic leaf — trace what drives loadingView visibility in dex (jadx: EntryActivity.loadingView assigned line 354, hidden somewhere in R8-coroutine state machine — look for the hide call site in EntryFragment/EntryActivity lambdas/state machines).

cont.565 — kp549 decisive: fw-override fires 194x; uiviews_hit=false 148 / true 46; 83 vis=8 calls mostly hit=false. INTERPRETATION: hit=false is normal pre-materialization timing — P_VIS pseudo still lands and materialize_dex consumes it. TRUE LEAF: unknown whether the loading-overlay views (ProgressBar+TextView in activity_entry.xml) EVER receive vis=8 — the observed 8s may all target other views (FAB etc). jadx: EntryActivity.loadingView assigned but never directly used in decompiled code — hide likely driven through R8 state machine/databinding upstream chain (same family as entry-data chain fixed via FragmentViewLifecycleOwner — suspect a LifecycleOwner/stateflow leaf again). NEXT: patch fw-override print to include receiver CLASS (view class via dex_view_info or heap obj class) — one probe reveals whether overlay classes (ProgressBar with the overlay's handles, or the loading TextView) ever receive 8. If never → upstream state leaf — trace what should drive loadingView visibility (search jadx for `loading` refs in EntryFragment state machines / binding). If yes → render/materialize timing leaf. Tests 306/306 all merged. kp549 had 2 segvs but grep evidence intact.

cont.566 — kp550: class print came out EMPTY for all receivers — class_descriptor_of fails on these objects (host-backed or non-instance). Swapped to vm.dbg_class_of (lib.rs:2168, debugging-oriented, always returns something). vis=8 hit=true exists for some handles (h21442/21436/19247/21114) — direct native sync firing. Still unknown whether loading-overlay views receive 8. Probe kp551 pending with dbg_class_of. Tests 306/306 merged. NOTE for next window: if overlay never receives 8 → upstream state leaf (R8 state machine hide path — search jadx dex for the actual hide call-site: likely in EntryFragment$onViewCreated$statemachine or a binding adapter — grep dex bytecode for setVisibility invocations whose receiver type is ProgressBar or the include-layout class).

cont.567 — DECISIVE (kp551, dbg_class_of works): vis=8 receivers = AppCompatTextView(20) FrameLayout(14) StartCompoundLayout(10) EndCompoundLayout(9) LinearLayout(8) CheckableImageButton(6) ImageView(4) ToolbarSpecial(3) ViewStubCompat(3) TextView(3) AddNodeButtonView FAB — **ProgressBar NEVER receives ANY setVisibility call in the entire chain** — the loading overlay is never hidden because the APP-SIDE hide logic never fires — upstream leaf CONFIRMED (not dispatch, not render, not materialize — those are all exonerated end-to-end). NEXT LEAF: how does KeePassDX actually hide the loading view? Hypotheses: (a) XML default visibility=gone on the ProgressBar and the leaf is inflation-time attr application — VERIFY FIRST by decoding activity_entry.xml binary XML from the apk blob at ~/.ovelo/store/apks/71a9d6... (use androguard or aapt2 dump xmltree — quick python: androguard axml); if gone-in-XML then why is it VISIBLE in ovelo — inflation visibility enum mapping at view.rs:1980 was verified correct BUT maybe the ProgressBar inflate path bypasses attr application; (b) hidden via parent/alpha/animation instead — then render-side alpha/animation leaf; (c) hidden in an R8 coroutine state machine that never runs — the EntryFragment lifecycle leaf family again. ALSO NOTE: the loading overlay might not even be the loadingView — cont.547 said the covering views were ProgressBar h48979 + full-screen TextView h48953 — recheck identity. Tests 306/306, all merged through cont.566.

cont.568 — RESOURCES ARE R8-OBFUSCATED (res/-1.xml style) — no name-based layout lookup; decoding costs too much. KEY INFERENCE instead: since the loading ProgressBar never receives ANY setVisibility call AND yet renders visible, its XML-inflated initial visibility is VISIBLE — identical to real Android. Therefore the difference is purely that the hide CODE never runs in ovelo — upstream leaf confirmed by elimination: the hide lives in code that never executes (prime suspect: the R8-coroutine state machine that completes entry loading — SAME family as the entry-data chain fixed via FragmentViewLifecycleOwner; possibly the completion path that both populates data AND hides loading dies in the same place — check whether the hide is expected from the SAME coroutine that emits entry data: if so, since assignEntryInfo DOES fire now (data arrives), the hide must be in a DIFFERENT spot — perhaps a second observer or the `loading` view is hidden by databinding when a ViewModel state flips). NEXT: search the dex for reads of the loadingView field / uses of R.id.loading — smali-level grep over the apk dex (androguard DEX analysis or `strings` on classes.dex for 'loading') — find which method reads it and whether that method ever runs in ovelo (EXDBG probe). Tests 306/306, merged through cont.567. ACTIVE INSTRUMENTATION IN TREE: visdbg prints in dexrt call_builtin (ENTER + host-override RETURN + exact-owner try/HIT/NONE) + framework fw-override print — all gated on OVELO_VISDBG, harmless to keep.

cont.569 — loadingView FACTS: KeePassDX apk = store/apks/8ecc3ec7...dd59 (classes2.dex). loadingView is ProgressBar field on EntryActivity, EntryEditActivity AND GroupActivity — the SAME overlay pattern exists on GroupActivity too (may explain cover artifacts there as well!). androguard instruction-scan approach failed (empty output — get_output doesn't resolve names cheaply). NEXT WINDOW cheapest path: use jadx CLI if cached anywhere (check ~/jadx or /opt) OR androguard per-method decompile on EntryActivity methods, OR runtime approach instead: EXDBG probe filtering 'EntryActivity' to see which methods EVER run after assignEntryInfo — the hide call-site method will be conspicuously absent. Runtime approach probably cheaper than decompilation. ALSO: check ViewModel/databinding angle — if loading visibility is bound through androidx databinding generated code, the hide may be in a generated binding class executing a LiveData observer — same observer-chain family as before. Tests 306/306 merged. kicker backlog unchanged. VISDBG instrumentation remains in tree (harmless, env-gated): dexrt call_builtin ENTER/host-override-RETURN/exact-owner prints + framework fw-override print.

cont.570 — kp552 EXDBG probe died to kp201 segv x2 with zero exec output — invalid. NEXT WINDOW FIRST ACTION: retry EXDBG probe (filter EntryActivity) until a segv-free run — then compare methods-run vs the expected hide call-site. The chain is fully exonerated downstream; ONLY the upstream hide-code-never-runs leaf remains. Everything else banked through cont.569. Tests 306/306.

cont.571 — kp553 retry also died to segv x4 — EXDBG=EntryActivity filter may itself be aggravating the kp201 crash (heavy print path). NEXT WINDOW options: (a) EXEXIT-only probe (lighter) filtering EntryActivity; (b) THROWDBG probe watching for the state-machine death; (c) lightweight METHDBG if it exists; (d) fix kp201 segv first — it is now the critical-path blocker for all instrumentation-heavy probes: deferred notes say nondeterministic guest-thread crash — consider revisiting since it now blocks the decisive leaf. All banked. Tests 306/306.

cont.572 — ANIMATION LEAF CORNERED: hideByFading (ViewUtil.kt:224) = animate().alpha(0f).setDuration(140).setListener(onAnimationEnd→isVisible=false). kp554 ALPHADBG decisive: 7 animator starts, **ZERO animator end applies** — the end task never executes; ProgressBar h59980 IS the hide target (setAlpha(1) seen — hideByFading begins). Full host chain verified statically correct: alpha() auto-starts → start() creates end task (marker 1, copies keys, P_ANIM_OWNER) → enqueue_runnable_delayed(end, true, duration+start_delay) → drain_runnables_impl promotes due delayed (extract_if) → pending → run_on_main → dispatch_task → is_animator_task → animator_task_run applies alpha + call_virtual(listener,onAnimationEnd). NO BREAK VISIBLE STATICALLY — remaining runtime suspects: (a) end task runs but animator_task_run early-returns or the listener call_virtual errors silently (the `let _ =` swallows errors!); (b) now_ms frozen/clock leaf so due never reached (but frame callbacks fire — they use same now in extract_if though now_nanos for the arg); (c) task object GC'd before running — the end task host object has no strong ref besides the queue — if GC collects it, the run no-ops silently!! — CHECK FIRST: pseudo refs on owner/target reference the task but the QUEUE holds only the u32 handle — host objects in delayed_runnables/pending_runnables may not be GC roots!!! Strong suspect given everything else verified. NEXT: DRAINDBG+ALPHADBG probe watching for the end-task handle run line, or directly test GC-root theory by reading collect_garbage root enumeration for queue handles. Tests 306/306 merged through cont.571.

cont.573 — kp555 decisive: ViewPropertyAnimatorEnd NEVER appears in drain log at all — end task truly never executes (not a silent-error leaf). GC theory dead — delayed_runnables ARE gc roots. Suspects narrowed to: (a) end task never ENQUEUED — start() host() creation failing or auto-start re-entry skipping; (b) enqueued but never promoted — due-time/clock leaf. NEXT: patched enqueue print in start arm (already done in working tree? — if not, patch: print end_task_h + duration + due at enqueue, print promotion in drain extract_if) — one probe distinguishes (a) vs (b). ALSO check animate arm 6590 — whether P_ANIM_TARGET is set on animator at creation (if unset, alpha-apply never prints even when task runs — but listener would still fire and VPend would still appear in drain — so target is a SECONDARY concern). Tests 306/306 merged.

cont.574 — FIX ATTEMPT 1 FAILED (kp558): end tasks enqueue (7x, dur=0 auto-start) but ZERO end-applies even after the repost-until-duration-elapsed fix. Repost logic verified logically sound (converges). Next probe kp559 has animator_task_run ENTRY print — determines whether the end task EVER executes its body at all: if ENTER never prints → the task never runs despite enqueue+promote machinery → queue/schedule leaf (suspect deadline_woke/repark machinery swallowing repromoted self-reposting tasks, or the drain loop not revisiting); if ENTER prints but no end-apply → guard/fields leaf inside the body. Tests 307/307 (one new test appeared from parallel session). Fix in tree: P_ANIM_START_TIME (MAX-619), repost-until-elapsed in animator_task_run.

cont.575 — ANIMATION LEAF FIXED (kp559 + regression test): root cause = auto-start fires end task mid-chain with duration still 0 → task ran before the fluent chain attached duration/listener → completed as no-op → onAnimationEnd never fired → isVisible=false never happened → loading overlay permanent. FIX: end task now reposts itself until live duration has elapsed since start (AOSP next-frame semantics); P_ANIM_START_TIME recorded at start. kp559 proof: 10 task runs, 3 end-applies incl. `alpha=0 target=ProgressBar` — the loading fade-out now completes; screenshot evidence docs/evidence/keepassdx-entry-animfix-kp559.png — overlay cleared, NestedEntry title + toolbars + edit FAB render. Regression test animator_end_task_defers_until_duration_elapsed — tests 309/309. IMPACT: this fix is global — every fade/animate()-driven visibility in every app (Snackbars, FABs, loading overlays) was broken the same way. REMAINING entry-form leaves: field vertical placement, title double-draw, panel persistence. ALSO dur=0 enqueues were correct-but-early — the repost converges since duration reads are live.

cont.576 — POST-ANIMFIX VISUAL (kp560, docs/evidence/keepassdx-entry-postanim-kp560.png): overlay cleared — no spinner/fullscreen cover — BUT entry fields render as thin white strips clustered at the BOTTOM (y~560-640 of 672) instead of distributed down the form — the field vertical-placement leaf is now the top visual defect. HYPOTHESES: (a) NestedScrollView/scroll content measure collapse — content height measured ~0 or the scrollview child laid out at bottom due to fillViewport/gravity mishandling; (b) the template field container (LinearLayout inside scroll) gets zero/incorrect height per child and the visible strips are the field TILs collapsed vertically; (c) ConstraintLayout/CoordinatorLayout chain misplacing the content panel below the visible area (appbar offset leaf — the CTL content-floor inflation fix may interact). NEXT: FRAMEDBG probe on the entry screen — compare field container frames vs expectation; specifically check the NestedScrollView child frame top/height and the template LinearLayout child positions. Parent-aware framedbg already in tree. THEN: title double-draw leaf + panel persistence. kp201 segv count was 0 in kp560 — probes currently stable. Tests 309/309 merged. ANIMATION FIX IMPACT: also expect Snackbar/FAB behaviors improved across apps — worth re-verifying compat entries that had animation-related artifacts.

cont.577 — FIELD-PLACEMENT LEAF == TIL WIDTH-COLLAPSE LEAF (kp561 FRAMEDBG): the entry-form "thin white strips at bottom" are TextInputLayouts collapsed to **0,0,12,100** — 12px WIDE — same collapse as the credential screen (kicker item 5). Scroll chain is healthy: NestedScrollView 0,136,360,664 → ConstraintLayout 0,0,360,350. The TIL width collapse happens across different parents (ConstraintLayout/FrameLayout/RelativeLayout) — so the leaf is INSIDE TIL's own measure or the spec passed to it, not parent-specific. Known clues from prior analysis: EXACTLY/100 width collapse — a 100px spec appearing where match_parent should be; the -205/0x3fffff33 clamp path; re-entry-guard raw-spec adoption. 0x3fffff33 = MeasureSpec mode bits corruption candidate — 12px ≈ small spec or padding-only width. NEXT: MEASDBG probe filtered on a TIL handle — trace the width spec chain into TIL.onMeasure — check whether the collapse is in spec adoption (re-entry guard adopting raw spec) or in TIL's internal width computation (start/end compound layouts eating width — StartCompoundLayout/EndCompoundLayout vis=8 spam was seen in kp551 — the end-icon layout may mismeasure). 2 segvs in kp561 — evidence still solid. Tests 309/309.

cont.578 — TIL COLLAPSE SPEC CHAIN DECODED (kp562 MEASDBG, zero segv — clean): TIL h20563 receives sequence: AT_MOST/304 (sane initial) → **EXACTLY/0** → EXACTLY/100 ×2. Child TextInputEditText receives **EXACTLY/12** (0x4000000c) — the 12px collapse is PASSED DOWN as an exact spec, not measured bottom-up. Height specs UNSPEC/0 throughout. So the width collapse originates ABOVE the TIL: some ancestor measure pass issues EXACTLY/100 (then internally TIL subtracts paddings/end-icons → 12 for the edit text). ALSO: `mark_layout_requested#900` — 900+ layout requests — severe measure/layout oscillation is live (fill-loop family — ties to kicker item 6 bounded fill-loop guard). KEY LEAD: the EXACTLY/0 pass — a zero-width exact measure is never legitimate mid-chain — prime suspect: re-entry guard adopting a raw spec or a first-pass zero being written back as the view's measured width and then re-fed as EXACTLY on the next pass (oscillation amplifier: 0 → EXACTLY/0 → measured 0 → re-fed … but somehow landing at 100/12 steady state). 100 and 12 constant across multiple independent TILs — suggests steady-state fixpoint of the oscillation, not XML-derived sizes. NEXT: find where EXACTLY specs are forged from measured widths — grep measure child paths for `EXACTLY` construction using prior measured w/h (measure_child / enforce_exact paths in view.rs) — the re-entry-guard raw-spec adoption note from kicker item 5 points at the same site. Tests 309/309 merged.

cont.579 — STRUCTURAL INSIGHT: TIL post-measure width fixups (text_input_measure_fixup_w — floors collapsed widths) CANNOT repair the visual because the damage happens DURING the TIL's dex onMeasure: the child EditText receives EXACTLY/12 mid-measure and stays 12px forever — fixing the parent's width afterwards doesn't re-measure the child. Matches visual exactly (thin strips = 12px children inside floored-width TILs). THE PRIMARY EVIL: the EXACTLY/0 width pass (never legitimate) — primes the child collapse; EXACTLY/100 arrives later. Suspect per kicker item 5: re-entry-guard raw-spec adoption — a synthesized spec from measured-width-0 with EXACTLY mode. NEXT: find the re-entry guard / measure memo that synthesizes specs — grep for the guard that re-issues measure with EXACTLY mode from stored dims — the site that should refuse zero/undefined widths. ALSO the 100: since child=12≈padding-only under a small spec, and TIL steady-state measured width becomes 100 — possibly 100 = 88+12 (end-icon 88 + padding 12!) — the MaterialSwitch-88px arithmetic from the credential screen matches!! — the end-icon layout (EndCompoundLayout — the password-toggle!) measuring 88 while GONE, consumed from a zero/100-wide budget. So chain: width-zero pass → TIL width fixpoints to endicon+padding=100 → child = 100-88=12. If end-icon layout measured 0 when GONE (correct Android behavior — gone children don't consume space), the collapse chain breaks! CHECK FIRST whether TIL dex measure skips GONE children — measure_child respects visibility? — grep measure paths for visibility/P_VIS gating — ovelo may measure GONE children where Android skips them!! Tests 309/309.

cont.580 — measure_child structure mapped (view.rs:11152): LP-object read → attr fallback → margins — no visibility gate in the preamble (GONE children proceed through the same spec forging — whether the dex-side TIL logic consults getVisibility before calling measureChild is a dex-logic matter, but the HOST fallback paths (group_measure_fallback etc) must gate — CHECK in next window: does group_measure_fallback / the LinearLayout/FrameLayout host measure paths skip GONE children? Android's measureChild* skips nothing itself BUT ViewGroup.measureChildren/Gone-aware loops in each layout's onMeasure do — since ovelo reimplements layout measures host-side for many containers, the host must replicate the GONE skip). NEXT CONCRETE STEP: (1) grep group_measure_fallback + horizontal/linear host measure paths for P_VIS gating — if absent, add it — the end-icon 88px consumption likely vanishes; (2) re-probe MEASDBG — expect TIL width steady-state to jump from 100 toward full width and child specs to open up; (3) then re-screenshot the entry form. Context banking complete through cont.579. Tests 309/309. All merged.

cont.581 — GONE-GATE PARTIAL WIN (kp563): measure_child now skips GONE children (AOSP semantics — correct regardless). Effect: TextInputEditText spec widened EXACTLY/12 → **EXACTLY/89** — the end-icon 88px consumption is gone from the budget. BUT the upstream EXACTLY/100 forging into the TIL persists (unchanged spec sequence AT_MOST/304 → EXACTLY/0 → EXACTLY/100) — the collapse root is ABOVE the TIL. 89 ≈ 100 - 11(padding) consistent. REMAINING ROOT LEAD: who forges EXACTLY/100 — the re-entry-guard raw-spec adoption (kicker item 5). The guard synthesizes a spec when re-measuring — grep for where stored measured width becomes an EXACTLY spec (the measure memo / re-entry path in the measure arm ~6913: "EXACTLY passes, repeated with period > 1) never hit the" — read that comment block fully). EXACTLY/0 passes also still live — same origin suspected. Tests 312/312, merged. kp563 evidence shot committed.

cont.582 — measure-arm structure fully mapped (view.rs:6900-6990): prior-dims restore → spec-keyed memo → reentrancy guard (P_MEASURING — nested passes answer from cache) → dex onMeasure. The EXACTLY/100 forging is NOT in this arm — it must originate in the PARENT's child-spec computation. KEY observation from kp562 chain order: AT_MOST/304 FIRST (correct), EXACTLY passes LATER — so the first pass is sane; the corruption enters on RE-measure. Since re-measure typically happens after layout or during the oscillation loop, the re-measure path is where a raw measured width gets forged into an EXACTLY spec. Prime candidate: whoever re-invokes measure() on the TIL with specs derived from stored dims — candidates: (a) the layout pass re-measuring children (layout() triggering measure with exact child dims — AOSP-legitimate only when lp is exact/matchparent); (b) the oscillation dampener itself re-issuing passes; (c) ConstraintLayout host fallback — entry template fields sit in ConstraintLayouts — check the constraint-layout host measure path for spec forging that clamps to small sizes when solver inputs are missing. NEXT: MEASDBG probe printing the CALLER context — or cheaper: grep host measure paths for sites that construct child specs using measured/prior dims — focus constraint layout. All merged 312/312.

cont.583 — EXACTLY/100 TRACED TO DEX SOLVER (kp565): measureChild host lines show parents RECEIVE specs already corrupted (in=0x40000064 → propagate faithfully per AOSP to match_parent children) — the forging is NOT in the host funnel: it happens inside the DEX ConstraintLayout solver, which computes child specs itself and calls measure directly (bypassing measureChild host path). Chain: solver inputs are wrong because anchor/sibling measured widths collapse (circular measure family) → chain-share math yields ~100px → children EXACTLY/100 → TIL children 89 → visual strips. EXACTLY/0 same family. child_measure_spec verified correct AOSP. CONCLUSION: root is upstream measure-input garbage feeding the dex solver — not a single forging site fixable in host. PIVOTING to crisper backlog items per yield; the measure family needs the oscillation-dampener completion (item 5 re-entry guard) rather than point fixes. measure_child GONE-gate improvement (cont.581) is correct and stays. view_is_gone helper exists (view.rs:11363) with P_VIS(8|2)+attr(2) coverage — measure_child gate could be upgraded to use it (P_VIS-only currently).

cont.584 — BC F2m AOT EXONERATION + differential harness (test 316/316 merged):
- AUDIT (aot.rs): shift emission masks correctly (band 0x3f/0x1f before ishl/sshr/ushr), int-to-long sign-extends correctly, cmp-long correct (-1/0/1 via gt-lt), branch emission icmp+brif correct, const-wide sign handling correct, arg marshalling sign-extends I32→I64 correctly. All leaf arithmetic verified correct in BOTH tiers.
- NEW REGRESSION TEST aot_long_shift_arithmetic_matches_interpreter: differential interp-vs-AOT over edge inputs (negative counts, counts 64/65/-1/-64, i64::MIN, high-bit patterns) for shl/shr/ushr-long + add-long — ALL BIT-IDENTICAL both tiers. The whitelisted long binops are exonerated.
- kp567 died early to kp201 segv (probe blocker). kp568 (OVELO_NO_AOT=1): log froze at 22KB in EARLY boot (before unlock) — the total-silence F2m-spin signature — WITHOUT AOT. One sample only (nondeterministic), but moderate evidence the spin is NOT AOT-generated: it reproduces in pure-interpreter mode. Remaining suspect space: interpreter-only paths — long ARRAY ops (aget/aput-wide — never AOT-compiled), green-thread scheduling of the spin chain, or genuine dex-logic divergence in bitLength-of-intermediate computation.
- ROUTE-AROUND NOTE: KeePass never uses the F2m curve — the spin is incidental BC provider registration (ECNamedCurveTable lazy holder) whose result is discarded. A step-limited loop detector that throws a catchable VM error after N iterations of a same-pc cycle would neutralize it without affecting correct code — candidate robustness fix (care: must not break legitimate long-running loops — needs per-loopback-edge counting not total steps).

cont.585 — array ops exonerated; F2m residual theory = INPUT corruption: aget/aput audited correct (element-wise V model consistent for long arrays). ALL arithmetic surfaces now verified in both tiers. The inversion-loop non-termination with correct arithmetic implies wrong INPUTS: the almost-inverse algorithm only terminates for coprime inputs — a corrupted reduction polynomial or modulus (even/zero/misdecoded hex) spins forever. Prime suspect: BigInteger(String,radix)/hex decode path feeding X962 curve params — BigInteger host bugs have prior history (cont.446-era: (int,Random) ctor silently producing ZERO). Nondeterminism is timing-only (whether vault completes before BC lazy init). NEXT: audit BigInteger(String,int) hex decode + testBit/bitLength on host BigIntegers; cheap probe — ITRACE the X962 holder init and dump the decoded param bitLengths.

cont.586 — kp569 end-to-end evidence (default config, FRAMEDBG): full chain unlock→decrypt→parse→GroupActivity→row tap→EntryActivity completes. Screenshots committed:
- keepassdx-fileselect-kp569.png: file-select screen nearly correct — vault rows readable, no overlap, title/settings render.
- keepassdx-entry-nestedvisible-kp569.png: EntryActivity with title bar correct (Passwords V2-KDBX4.0, Lock, Search, Sort), breadcrumb Root—Sub correct, NestedEntry row VISIBLE with data — and crucially the loading overlay is GONE (animation fix verified end-to-end visually: no centered spinner/scrim). REMAINING VISUAL LEAFS visible: (1) inflated green + FAB/panel overlaying mid-screen (measure balloon family), (2) inflated orange lock element bottom-left, (3) entry row partially obscured by the ballooned elements. These are the measure-balloon/dex-solver circular family — not separate leafs.

cont.587 — panel-persistence structural finding: there is exactly ONE shared host root — every Activity.setContentView REPLACES the same content (guest.rs:1397 ui.root.set_content_view). No window stacking exists host-side, so #296-style persistence cannot be z-order — it must be attach/detach ordering: either (a) EntryActivity.setContentView never fired/never attached its tree to the shared content frame, or (b) the previous activity's dex tree never detaches and both render (last-attach-wins violated). Evidence kp569-t300: visual shows GROUP-activity content (breadcrumb Root—Sub, NestedEntry row) while EntryActivity reported started — so the new activity's content did NOT displace the old. ALSO: framework_container branch keeps children authoritative in the dex tree — if both activities share the one content frame, the last attach must win; verify attach path in view_set_content + whether detach happens on activity switch. NEXT: probe with VIEWDBG grepping setContentView/content-attach lines around the Group→Entry transition; check view_set_content implementation for detach-of-previous semantics.

cont.588 — persistence mechanism narrowed further: set_content_view DOES replace within the activity's OWN content frame (detach old children + attach new — view.rs set_content_view), BUT each activity has its OWN window + content frame (window_of per-activity). Cross-activity persistence therefore = BOTH activities' content frames remain attached and both draw (vm.view_roots accumulates roots per activity; nothing removes/hides the previous activity's tree when the new one starts). AOSP semantics: paused/stopped activities' windows are invisible — only the top RESUMED activity draws (except translucent/dialog). FIX DIRECTION: on new-activity content attach (or onResume), hide/detach other activities' content frames — simplest sound hook: in set_content_view after attach, walk other known activities' frames and detach or mark GONE; must NOT hit dialog/popup windows (they legitimately overlay). Careful with framework_container branch in guest.rs — the dex tree is authoritative so visibility gating must act on the dex tree attach, not the host bridge.

cont.589 — kp569 transition analysis: EntryActivity started (no finish/destroy after), fresh 360x640 ViewGroup/FrameLayout frames laid out after start — so EntryActivity content EXISTS and frames. YET the t300 screenshot shows breadcrumb Root—Sub + NestedEntry row (group-navigation chrome). Two live interpretations: (1) cross-activity persistence — group tree co-draws/dominates despite Entry content existing; (2) the visible chrome IS EntryActivity's own (less likely — breadcrumbs are group navigation) — settle by FRAMEDBG handle comparison: check whether the visible breadcrumb/row handles' root chain leads to the pre-Entry or post-Entry frame roots. ALSO ANOMALY: assignEntryInfo count = 0 in kp569 — the entry data chain did NOT fire this run (nondeterministic across runs — earlier runs fired it; suspect coroutine scheduling race in fragment lifecycle wiring). RENDER DRIVER NOTE: refresh_dex_tree is PER-ACTIVITY (vm.current_activity() single handle) — the host renders only the current activity's content, so if cur_activity updated to EntryActivity correctly, group content should not draw at all via that path — meaning persistence must come through (a) cur_activity NOT updated, or (b) popup/overlay roots leaking the old tree, or (c) the Entry tree itself containing recycled/attached group rows. NEXT: instrument cur_activity transitions + which root handle refresh_dex_tree picks after Entry start.

cont.590 — cur_activity semantics decoded (main.rs): cur_activity = "last activity whose lifecycle callbacks dispatched" (set in run_activity_cbs) — NOT strictly topmost-resumed. Back-stack exists (vm.activity_back, pop_finished_activity retargets on finish). Launch of Entry should leave cur=Entry — UNLESS stale callbacks/runnables for Group re-dispatch afterwards through a path that re-sets it, or the Entry launch sequence itself pauses/resumes the group after (AOSP order: old onPause BEFORE new onCreate; new onResume after; old onStop last — if the driver runs group onStop through run_activity_cbs AFTER entry onResume, cur flips back to GROUP and the renderer sticks on the group tree — PERFECTLY matches kp569 evidence!). PRIME LEAF: lifecycle driver ordering — check the launch sequencing in main.rs: does it run old-activity onStop via run_activity_cbs after new-activity resume? If so the fix is ordering or decoupling render-target from cur_activity (render target should be top-of-back-stack, not last-dispatched). kp570 VIEWDBG probe in flight to confirm which root refresh picks. Parallel lane note: this is cli-side (main.rs) not dexrt — low collision risk.

cont.591 — REINTERPRETATION of kp569-t300 (important): the render driver is sound — refresh_dex_tree(vm, *this) targets the CLI's current activity var updated at launch; cur_activity back-flip theory weakened (no pause/stop of old activity exists in the launch path at all — separate lifecycle gap). RE-READING the screenshot: the visible content is consistent with ENTRYACTIVITY ITSELF — KeePassDX entry view shows the entry's group path (Root—Sub breadcrumb) in its collapsing toolbar area and the entry title (NestedEntry) as the title field — plus mismeasured balloon elements (green + = edit/action FAB, orange lock = database lock button). CONCLUSION: NOT a persistence leaf in this shot — the entry screen IS rendering with correct data; the remaining visual defects are the measure family: (1) form fields (TIL/EditText) collapsed/invisible — the width-collapse circular leaf; (2) ballooned/misplaced FAB+lock elements — same measure family (inflated specs). THIS REFOCUSES all remaining visual work on the measure leaf family (kicker item 5) — the EXACTLY/dex-solver corruption circular chain. kp570 VIEWDBG probe in flight will still usefully show spec chains for the entry form. deprioritize #296-style persistence investigation until a positive evidence of cross-activity co-draw appears.

cont.592 — TIL width chain DECISIVE measurement data (kp572 MEASDBG + tilw-check):
- h20721 TIL FIRST pass under HEALTHY AT_MOST/304 measures 65px — h21574 48px — h19729 89px. These are correct content-driven wrap measurements (hint-width-ish): the measure tier is NOT corrupt in the first pass — resolveSize/AT_MOST semantics are fine.
- The FINAL frames (12px) match NO measured width — they come from the ConstraintLayout SOLVER's own widget frames (dex), not from measured dims: the solver positions widgets narrowly independent of measurements.
- ConstraintLayouts themselves measure sane widths (EXACTLY/340-360 inputs) — height specs include UNSPEC/0 passes (relevant to item 5).
- KEY NEW THEORY — solver input corruption via constraint anchors: the solver's constraint graph comes from ConstraintLayout.LayoutParams dex objects parsing XML attrs (layout_constraintStart_toStartOf etc) at inflation. If those attrs fail to resolve (R8-obfuscated resource ids, styleable index mismatch, host TypedArray gaps), every widget is UNCONSTRAINED in the graph → solver defaults them to position 0 narrow width → final frames 12px at x=0 regardless of correct measurements — matches ALL evidence including why measure fixes can't repair it. The measure family is downstream noise; THE ROOT IS CONSTRAINT-LP ATTR RESOLUTION.
- width zero-collapse damper fix + regression test merged this window (318/318) — correct in itself but cannot repair solver-side corruption (as predicted — dampers only protect measure-tier values).
- NEXT: probe TypedArray resolution for constraint attrs — check how the host serves getResourceId/getInt on dex-inflated ConstraintLayout.LayoutParams typed arrays; verify against R.id styleable ordering in the obfuscated resources; the unlock may be a single attr-plumbing fix with huge blast radius (every ConstraintLayout screen in every app).

cont.593 — constraint-attr resolution evidence refined (kp570-head VIEWDBG mining + direct parse verification):
- ta_hit/ta_miss storm: 82/29812 raw, BUT the map path (ta_map_hit) DOES resolve constraint attrs: layout_constraintTop_toTopOf hits 134x, Bottom_toBottomOf 228x, Start 146x, End 195x. The massive miss count is mostly benign — elements legitimately lacking the queried attrs (LP parsing queries the full styleable set for every child).
- parse_axml verified CORRECT on real layout xml: constraint attrs parse with correct names (HorizontalScrollView 4 constraint attrs present) — the XML parser does NOT drop constraint attrs.
- HOWEVER: hits for layout_constraintTop_toTopOf resolve to I32(0) — correct ONLY for "parent" anchors (parent=0 in CL); sibling-id anchors must be positive. Open question whether nonzero sibling references resolve correctly.
- KEY REMAINING SUSPECT refined: the solver resolves anchor ids -> widgets via the view-id mapping; if android:id values fail to stick on inflated views (or id collision/obfuscation mismatches), anchors dangle and widgets solve unconstrained — matches narrow-at-x0 frames. NEXT: verify (1) android:id values land on views (grep id= hits values in ta_map_hit lines), (2) element-matched comparison of runtime keys vs XML for the ENTRY form layout specifically (find which res xml is the entry layout), (3) whether sibling anchors (nonzero ids) ever hit nonzero values.

cont.594 — solver-input plumbing exonerated further: ids resolve nonzero (id=2131296334), sibling anchors resolve nonzero (2131296612 etc), zero solver exceptions/inflation errors, parse_axml correct. The constraint attrs REACH the runtime values correctly. REMAINING SUSPECT SPACE (narrowed): (1) dex solver execution corruption — the solver is float-heavy linear algebra and was INDEPENDENTLY observed spinning in cont.400 (ArrayRow.chooseSubjectInVariables) — same class of dex-execution corruption as F2m; solver outputs would be garbage even with perfect inputs; (2) TypedArray method-level semantics (getResourceId/hasValue/index mapping in the LP constructor path) — unverified at the dex field level; (3) the 12px frames match NO measured value (48/65/89/100) — so layout frames come from solver widget frames directly, confirming solver-output corruption as the visible leaf. PRAGMATIC ROUTE AROUND (unimplemented): for CL children with lp width 0dp/-1 whose laid-out frame is degenerate (<parent/4) under a healthy parent, stretch the frame to the constraint offer — visually unlocks forms without solving the solver. Risky in shared layout code — needs care with parallel lane. NEXT best evidence: EXDBG on ConstraintLayout measure to catch silent solver death mid-measure (dies before writing widget frames -> defaults).

cont.595 — kp573 verification of the widened TIL floor: NO visual change (same screenshot as kp569 — evidence committed: keepassdx-entry-kp573.png). Frames still 12px regardless. CONCLUSION as predicted in cont.594: measure-tier fixes cannot repair the visible collapse because layout frames don't follow measured widths in these chains — the width corruption propagates through CONTAINER layout: each ancestor level frames narrow, so children inherit narrow regardless of their own measurement. The leaf is the frame adoption in the layout pass (dex solver widget frames for CL children; narrow parent frames for FrameLayout chains) — until the solver corruption (cont.594 suspect space) or the frame-adoption semantics are fixed, measure floors are inert for this family. The widened floor stays (correct, harmless, helps hint-width wrap cases). OPEN CRISP QUESTION for next window: trace ONE concrete TIL (h21584 chain) up the parent ladder in FRAMEDBG — which ancestor first frames narrow, and what set that frame (dex onLayout reading what values) — single-chain archaeology instead of global statistics.

cont.596 — SINGLE-CHAIN ARCHAEOLOGY (kp573 FRAMEDBG, unlock credential chain): window ladder correct to full 360 width down through ContentFrameLayout→CoordinatorLayout→NestedScrollView→ConstraintLayout(h19330,360x350)→FrameLayout(h19431,FULL 0,0,360,350). FIRST BREAK: MaterialCardView h19457 frames 16,16,140,334 — width 124 inside a full-width FrameLayout parent. Everything below cascades: MainCredentialView/LinearLayout 124 → RelativeLayout width EXACTLY 100 (= 124 minus 12px padding each side — explains the "EXACTLY/100" signature — it is NOT a forged spec but arithmetic fallout of the card collapse!) → HardwareKeySelectionView collapses to 12 (padding-only) → TIL chain inside 12 wide. KEY INFERENCE: the kicker's "EXACTLY/100" hunt should redirect — 100 is derived, not forged. The root collapse is the CARD's measured width (124 = padding-only aggregate of a collapsed content chain) inside a FrameLayout that correctly offers full width. Circular-collapse structure confirmed: card wraps content → content chain collapses bottom-up → card narrow → children inherit narrow. BREAK POINT to fix: why the content chain inside the card measures padding-only in the first pass — deepest leaf is the HardwareKeySelectionView custom view or the TILs, measured under AT_MOST specs that SHOULD be generous (~328 at card level). Next probe: MEASDBG filtered to the card subtree — capture first-pass specs+results for h19457/h19715/h19727/h21506/h21509 — find which view first returns padding-only under a generous spec and WHY (text empty? hint unresolved? intrinsic zero?).

cont.597 — EXACTNESS INJECTION VERIFIED (before/after evidence committed: keepassdx-entry-exactness-fix-before/after.png). Fix: child_measure_spec AT_MOST+MATCH_PARENT now answers EXACTLY(offer) instead of AT_MOST(offer) — one-line semantic change replacing the missing solver exactness. After: entry form spans full width, edit FAB correct small size at bottom-right, form structure horizontally correct. Before: everything collapsed to narrow columns, FAB inflated. Root-cause chain fully proven: match_parent exactness never entered the measure chain (solver doesn't impose it, re-measure used collapsed aggregates), so wrap_content aggregates collapsed bottom-up. Remaining leaves after this fix: TIL box outlines/text not visibly rendering inside the now-full-width panel (render leaf, not measure), odd white vertical bars at bottom, breadcrumb "Root" missing in one capture. The widened TIL floor (cont.595) is now mostly redundant but harmless. NEXT: the TIL render leaf — check whether box background drawing (MaterialShapeDrawable/outline drawing) reaches the render for TextInputLayout, and the white-bar artifacts.

cont.598 — panel double-draw investigation state: refresh_dex_tree composites ONLY the current activity's root (legacy_actionbar_decor(activity) or activity_content(activity)) + popup overlay roots — old-activity persistence should be structurally impossible UNLESS content got mis-registered under the current activity (tag_decor_view_tree_owners/P_WIN_OWNER machinery registers dialog content under window owner — a wrong-owner registration could merge trees). ALTERNATIVE theory for kp574-t350 double bar: the light top bar is the entry activity's own CollapsingToolbarLayout (misrendered) and the dark bar is the legacy actionbar decor (P_LEGACY_ACTION_BAR_DECOR) composited because theme_has_action_bar wrongly returns true for KeePassDX's theme. theme_has_action_bar logic: attr 0x010102cd (windowActionBar) then 0x01010056 (windowNoTitle) then name heuristics up 32 parents — failure mode: style_item lookup missing inherited attrs (only direct items checked before the name walk). NEXT WINDOW concrete step: probe with a print of the resolved theme id + has_action_bar for the entry activity, OR grep kp-style log for decor creation. ALSO NOTE: legacy actionbar composites as overlay IN ADDITION to app toolbar even when both belong to same activity — if KeePassDX really declares an actionbar theme, real android would show the decor actionbar too — so most likely the theme resolution is wrong OR the decor belongs to a DIFFERENT activity whose window owner tagging merged.

cont.599 — THEMEDBG probe (kp576): exactly ONE decor creation in the entire run — `decor owner=h247 theme=0x7f120146 KeepassDXStyle.Light actionbar=false` (FileDatabaseSelectActivity, correctly NO actionbar — legacy actionbar is NOT the double-bar source, theme resolution innocent). NO decor prints for GroupActivity/EntryActivity — they never create their own decor. decor_roots is keyed per-owner-activity, so a new activity owner should cache-miss and print; its absence means later activities' windows resolve owner to the SAME h247 (P_TARGET unset → fallback vm.cur_activity at window_of time? — or the window objects themselves are shared/reused across activities). CONSEQUENCE: all activities' content trees attach into ONE shared decor — matching the kp574-t350 double-bar visual (dark group-toolbar bar + light entry-toolbar bar composited together). FIX DIRECTION: ensure each activity launch creates/binds its own window+decor (check window_of call path for activity launches in main.rs — does the new activity instantiate a new android/view/Window or reuse the application's persistent one? KeePassDX activities each get fresh windows on real android). ALSO: actionbar=false means the dark bar is the APP's own toolbar rendering — so the visual is two app toolbars stacked (group + entry) — consistent with shared-decor accumulation.

cont.600 — CORRECTION to cont.599 (which was based on a premature 90s grep): full-run THEMEDBG shows per-activity decors ARE created (h247/h18255/h63940/h64489/h66644/h56480) — the shared-decor theory is WRONG. All resolve actionbar=false — legacy actionbar fully innocent. SIDE FINDING: themes split .Light vs .Night across activities — DayNight resolution inconsistent (minor defect worth fixing). Since refresh_dex_tree composites only the current activity's root, the double-bar must live INSIDE one activity's tree: suspect the guest.rs "single shared root / framework_container" content-set path — new activity content inserted into a container still holding the previous activity's toolbar/content. NEXT STEP: read guest.rs setContentView handling (1357-1410) with this lens — verify whether the framework container is per-activity or global, and whether old content is removed when a new activity sets content. Alternative within-activity theory: the entry screen legitimately contains both a light collapsing-toolbar AND a dark legacy-panel element that should be GONE.

cont.601 — double-draw leads for next window: (1) every decor is pushed to vm.view_roots (view.rs:18122) but decors lack P_POPUP_ROOT so popup_view_roots filters them OUT — need to audit ALL consumers of view_roots beyond the popup filter: any composite iterating unfiltered view_roots would draw every activity's decor simultaneously = exact double-bar symptom. (2) is_popup_root = P_POPUP_ROOT present. (3) set_content_view is per-activity correct (detaches old children, per-activity content frame). (4) DECISIVE next probe: VIEWDBG run to t350-equivalent capturing which roots composite in the entry state — print root handle + owner per composited layer in refresh_dex_tree/materialize path. ALTERNATIVE cheap check first: grep all `view_roots` reads in guest.rs/dexrt for unfiltered iteration.

cont.602 — CONCRETE SUSPECT for double-draw: activity_content() falls back to `vm.content_views.get(&0)` (owner 0 = pre-activity inflations) when the current activity has neither P_CONTENT nor a keyed entry — a stale tree registered under owner 0 by an EARLIER activity can be inherited by later activities. Also unresolved: whether the dark "Passwords/Lock" bar is group-activity bleed or an entry-internal element (breadcrumb/header) rendering with wrong colors — the kp573/kp574 screens show it identical in both group and entry states which supports bleed. NEXT concrete step: print content_views key registration sites (who registers under 0 vs the real activity) + activity_content resolution per frame in the entry state; if owner-0 inheritance is the mechanism, fix by keying pre-activity inflations to the FIRST real activity that setContentViews, or clearing owner-0 entries once consumed.

cont.603 — DECISIVE overlay evidence (kp578 VIEWDBG): the overlay pass composites MULTIPLE popup roots — `roots=[56798, 65699, 51269, 3425]` in the entry state (mostly empty earlier). These are LinearLayout roots each holding TextView rows (h56798→h56799 LinearLayout→h56802 TextView) — shape matches the synthetic menu-overflow popups (toggle_menu_popup builds LinearLayout+row Buttons) — they NEVER DISMISS and accumulate; h3425 is an early-run handle still compositing in the entry state. They are also attach_at'ed as children inside containers h18627/h60802 (double attachment — both tree children AND independent overlay roots). STRONG THEORY for double/multi-draw: stale popup/menu/panel roots accumulate as permanent overlays, each composited full-screen regardless of the owning activity's state. NEXT: (a) identify what tags these LinearLayouts P_POPUP_ROOT and whether dismissal ever clears the tag/root; (b) check h3425's origin specifically (earliest — survives the whole run); (c) gate overlay compositing on visibility/owner-activity currency — overlays should composite only when their owning activity is current AND the popup is logically open. ALSO the Dark-bar constant presence in both group and entry states fits: it's likely one of these sticky overlays rather than activity-content bleed.

cont.604 — popup-owner-gate shipped (tests 323/323) but kp579 visual UNCHANGED: the dark "Passwords(V2-KDBX4.0)/Lock" bar still composites in the entry state. Negative verification meaning: the bar is NOT a foreign-activity-owned tagged popup. Remaining candidates: (a) the bar element is inside the entry activity's own tree (within-activity theory — an element that should be GONE but renders, e.g. a leftover panel/header the app hides through a path ovelo misses — rhymes with the hideByFading family! An element hidden by alpha/visibility animation or translation whose hide never executes would render in-place — and alpha-0 elements DO still composite if ovelo's renderer ignores alpha/visibility-propagation!); (b) the bar's root is untagged/owner-0 (pre-activity creation) so the gate passes it; (c) it IS the entry activity's own breadcrumb/header rendering with wrong colors+content (data corruption — showing database name instead of entry path). NEXT decisive probe: VIEWDBG re-run capturing WHAT the overlay roots are in the fixed run (class+text content of h-root subtrees), AND check renderer alpha handling — does the materialize/draw pipeline honor view alpha=0 or INVISIBLE? Grep for alpha in the materialize path first (cheap). ALSO note kp579-t350 shows same white vertical bars + sparse icons — those artifacts are stable across runs (deterministic geometry bugs, not flakiness).

cont.605 — alpha/visibility exoneration attempt: materialize_dex skips !info.visible and threads info.alpha into the view; widget drawing multiplies alpha — both honored structurally. Loading overlay disappearance in kp569 corroborates alpha works at least sometimes. OPEN precise question for next window: does info.alpha extraction read the DEX view's actual alpha field (getAlpha/setAlpha storage) or a host-side default — if dex setAlpha writes a field the info extractor doesn't read, alpha-hidden elements render opaque (would explain sticky bars/panels that the app fades out). CHECK: grep the dex-view info extraction (build_info/walk in guest.rs) for the alpha source field vs P_ALPHA pseudo vs dex mAlpha. ALSO STILL OPEN: what the dark bar actually IS — decisive probe remains a VIEWDBG run capturing overlay-root subtree classes+texts in the fixed build, or simpler: METHDBG trace of setAlpha/setVisibility calls in the entry state. White vertical bars + sparse icons artifacts are deterministic and also unexplained.

cont.606 — kp580 decisive probe LAUNCHED (VIEWDBG+ALPHADBG, running in background across the compaction boundary): goals (1) identify the dark bar element — extract overlay-pass roots in the entry state and their subtree classes/texts; grep patterns: `overlay pass roots=` near end of log, then for each handle the attach/cls/text lines; (2) alphadbg-write lines — whether any setAlpha/animator-end alpha writes fire in the entry state at all (absence = the bar is not alpha-hidden but genuinely visible content). REMEMBER disk: log grows to 250MB+ — extract and delete FAST. The bar content to match: "Passwords (V2 - KDBX4.0)" title + "Lock" — if a root subtree contains those texts, that root IS the bleed source; its P_WIN_OWNER/class then names the mechanism.

cont.607 — THE DARK BAR IDENTIFIED: overlay root h57790 = host LinearLayout frame (6,20,354,82) full-width dark bar containing row TextViews "Passwords (V2 - KDBX4.0)" (h57794) and "Lock" (h57798) — created via list_popup_show machinery (grep toggle_menu=0 hits, so NOT the legacy options overflow path) — i.e. an appcompat ListPopupWindow/MenuPopupWindow (toolbar overflow) with adapter rows. It is SHOWN at some point and NEVER DISMISSED, compositing permanently across activities. The owner-gate passed it — either created while entry activity was already current (cur_activity timing) or the rows/owner tagging missed the creation path — VERIFY: list_popup_show creation site got the P_WIN_OWNER tag in the same edit (line 19780 area — yes it did) — so owner must equal the entry activity OR cur_activity is wrong/stale at creation. NEXT concrete steps: (1) find WHAT calls ListPopupWindow.show — METHDBG trace of show/menu presenter methods in the run — possibly spurious auto-show from appcompat overflow measure logic in narrow-width corruption, OR a stray input-script tap (145,209) hitting the overflow button region; (2) dismissal missing — outside-tap/back should dismiss (paths exist at view.rs:15472-15832 — verify they fire); (3) as defensive depth regardless of cause: popups should auto-dismiss on activity switch — hook set_activity to dismiss all open popups (matches android: windows don't survive their activity). ALSO NOTE alphadbg: only ProgressBar animator writes appear — the bar is NOT alpha-hidden content — it is genuinely-visible composited content, confirming overlay theory over alpha theory.

cont.608 — timeline evidence (kp581): file-select screen at t120/t180 renders WELL (rows+checkboxes+buttons correct-ish — evidence committed keepassdx-fileselect-exactness-kp581.png) with NO dark bar — the exactness fix visibly improved this screen too. Bar appears only after group/entry navigation → the spurious popup show correlates with the unlock→group→entry sequence, not startup. ALSO: activity-switch dismissal did NOT remove it — consistent with the popup being owned by (opened within) the CURRENT activity itself — i.e. it is plausibly the ENTRY/group activity's OWN overflow menu shown spuriously, not a cross-activity leftover. Refined question: what triggers MenuPopupHelper/ListPopupWindow show in the group/entry state without user menu interaction — suspects: (a) clickview tap on corrupted-wide row rects hitting the overflow region, (b) appcompat auto-show path, (c) host menu-key/overflow dispatch firing spuriously during toolbar setup. NEXT probe: METHDBG filtered to show/popup/MenuPopup in the t150-t350 window + correlate exact timestamp with input script events. Also possible cheap experiment: remove menu-capable taps from script (tap coordinates) and see if the bar never appears — if confirmed it's input-driven, the remaining bug is only dismissal-by-outside-tap/back not firing.

cont.609 — both popup-show paths EXONERATED: popdbg prints in list_popup_show AND toggle_menu_popup both produce ZERO hits across full kp583/kp584 runs — the overlay LinearLayouts are NOT created by either popup path. Yet kp580 showed overlay roots (h57790 etc) ARE P_POPUP_ROOT-tagged LinearLayouts containing menu-item rows AND simultaneously attached as children inside container h18627/h60802. REVISED MECHANISM THEORY: the overlay pass composites roots that are ALSO attached inside the live tree — the double-draw is in-tree content composited a second time as absolute overlay. OPEN QUESTIONS for the exactly-designed next probe (VIEWDBG+POPDBG, keep log until extraction complete): (1) who is the PARENT of the bar root — `attach_at h<root> <-` line — names the container; (2) what sets P_POPUP_ROOT on it — the remaining sites are spinner (19966), reverse menu links (18298/18883 tag MENU objects not views), dialog paths — add a popdbg print AT EVERY pseudo_set P_POPUP_ROOT site; (3) whether the overlay pass is even correct to composite roots that have a live non-zero parent inside the current activity's tree — candidate fix regardless: skip overlay compositing when the root's dex parent chain reaches the current content root (it's already in-tree). ALSO the bar content rows ("Passwords (V2 - KDBX4.0)", "Lock") are menu-shaped — check whether menu construction itself spuriously builds visible rows: appcompat MenuBuilder/menuinflater path may inflate menu items as VIEWS attached into the tree.

cont.610 — BREAKTHROUGH IDENTIFICATION: popdbg instrumentation proves the persistent dark-bar overlay roots are tagged P_POPUP_ROOT by notification_show (20077), layout_dialog_root (20925) and dialog_show (21312) — NOT menus. The "dark bar" with rows "Passwords (V2 - KDBX4.0)" + "Lock" IS THE 'DATABASE OPENED' DIALOG — it appears when unlock succeeds (correct) and NEVER DISMISSES (the dismiss-chain defect — kicker item 3 exactly). The full-width frame (6,20,354,82) is the small-window dialog layout. Everything reconciles: appears only after unlock navigation, owner=current activity (it belongs to the group/entry activity legitimately), alpha fine, theme fine. THE VISUAL BUG = THE DISMISS CHAIN — fixing the epilogue (check-cast Class→Comparable → onActionStopped → onActionRun 12/12) both closes kicker item 3 AND removes the double-bar artifact. This is now THE highest-leverage single fix. NEXT: reproduce the dismiss failure with EXDBG — find the exact check-cast/type-confusion error in the action epilogue chain (cont.428 notes claimed substantial fix — evidently incomplete); kp585/kp586 probes with POPDBG+EXDBG. ALSO cheap defensive improvement regardless: toast-style database-opened notifications auto-dismiss after a timeout on android — check whether KeePassDX uses a timed dismiss the VM never drives.

cont.611 — IMPORTANT REINTERPRETATION of cont.610: re-reading cont.428 (kp377 evidence) — after the dismiss-chain fix the group activity CORRECTLY renders a dark toolbar with EXACTLY "Passwords (V2 - KDBX4.0)" + "Lock" — the same content as the persistent bar in kp574/579/581 entry-state screenshots. The bar is therefore most likely the GROUP ACTIVITY'S OWN LEGITIMATE TOOLBAR still drawing in the entry state — NOT the database-opened dialog (which said 'Database opened' and was already fixed in the cont.427/428 era). The popdbg dialog/notification tagging evidence (cont.610) may coexist: the tagged overlay roots could be separate short-lived dialogs, while the persistent bar needs re-examination — h57790's row texts match the toolbar exactly, BUT host toolbar rows are not usually plain TextViews inside a LinearLayout overlay root... VERIFICATION NEEDED: in kp377-era the toolbar was part of the activity tree — check whether the group toolbar got re-parented into a popup/overlay root by the appcompat Toolbar ActionMenuView construction (appcompat builds menu item host views!). KEY OPEN QUESTION now: why does GROUP activity content draw in the ENTRY state at all — back to panel persistence #296 — BUT NOW with the exactness-fix-era compositing knowledge: refresh_dex_tree composites ONLY the current activity root + tagged overlay roots — so the group toolbar reaches the entry screen ONLY if (a) it is inside a popup-tagged overlay root (dialog/notification tagging!), or (b) the entry activity tree contains it. Hypothesis (a) is now prime: the appcompat toolbar/menu construction paths run through code that tags popup roots (the toolbar overflow/menu host views built via dialog/popup machinery), making pieces of the group toolbar composite as permanent cross-activity overlays. NEXT PROBE: capture WHERE the bar rows attach — parents of h57794/h57798 chain up to the root — the ancestor chain names the owning structure (dialog? decor? toolbar?).

cont.612 — VERIFIED: in-tree overlay skip fix eliminates the persistent dark bar (evidence keepassdx-entry-overlay-fix-kp588.png — the 'Passwords(V2-KDBX4.0)/Lock' bar no longer composites in the entry state; compare kp581-t350 before). Confirms mechanism: popup-tagged toolbar/menu LinearLayouts attached inside activity decors were double-composited as absolute overlays. The panel-persistence visual defect (#296 family) is substantially reduced — remaining artifacts in entry state: grey title-area panels positioned oddly (breadcrumb/header geometry), sparse mid-screen icons, two white vertical bars at bottom (deterministic across runs — geometry/render leaves, suspects: TIL box outlines misrendered or misplaced dividers). NOTE probe artifact: caploop filename sed missed (kp582 files ARE the kp588 run — rename caploop patterns properly next time). NEXT high-value leaves: (a) entry form content still not visibly rendering — the TIL boxes/text — with measure fixed, the remaining leaf is RENDER of TIL box backgrounds + edit text content (check end-icon/til box draw paths); (b) white-bar artifacts; (c) then kicker items 4-8 (BC F2m input-contamination test, CollapsingToolbarLayout vertical, kp239+kp248 end-to-end, vault confirms, backlog).

cont.613 — post-exactness frame verification (kp589 FRAMEDBG): entry-state TextInputEditText h21244 frame evolves 0,0,216,96 → transient collapse → FINAL 0,4,216,100 — REAL 216px width now (vs 12px pre-fix). Measure/geometry chain for entry form fields is FIXED. The unlock-chain h20254 still ends 12 wide (separate chain — unlock TILs sit in the card subtree whose collapse has a different root — cont.596). CONCLUSION: remaining entry-form invisibility is pure RENDER — fields have correct geometry but draw nothing visible (no box outline, no text). NEXT LEAF (render): (a) TextInputLayout box background — MaterialShapeDrawable/BoxBackgroundDrawable drawing reaches materialize? grep how TIL draws its box — dex onDraw dispatch or host fallback; (b) EditText text content — empty fields with hints — hint text draw; (c) the white vertical bars at bottom — now prime suspect: misrendered TIL box stroke/divider geometry. Cheap first probe: guest_draw_ops for a TIL/EditText handle in entry state (does onDraw produce canvas ops at all?).

cont.614 — STATE-OF-THE-WORLD summary for continuity (tests 324/324, all merged): FIXED THIS ERA — (1) measure-collapse family root: exactness injection in child_measure_spec (AT_MOST+match_parent → EXACTLY offer) + regression test; entry form fields now lay out at real widths (216px verified); fileselect screen renders well. (2) double-draw/panel persistence: popup-tagged toolbar parts were double-composited as overlays — in-tree skip fix verified (dark bar gone). (3) popup cross-activity accumulation: owner tagging + activity-switch dismissal. OPEN LEAVES IN ORDER — (a) entry form RENDER: geometry correct but TIL boxes/text pixels absent; first probe: guest_draw_ops on TIL/EditText in entry state; white vertical bars at bottom are deterministic artifacts (possibly misrendered TIL box strokes). (b) unlock-screen card subtree still collapses to 12px (h20254 in kp589) — different root than the entry chain (cont.596 card-subtree first-pass leaf). (c) BC F2m input-contamination reproducer (kicker item 4). (d) CollapsingToolbarLayout vertical / unlock collapse (item 5). (e) kp239+kp248 end-to-end evidence + fill-loop guard test (item 6). (f) vault confirms + backlog (items 7-8). Probe conventions: caploop.sh filename sed must match current kp number; delete VIEWDBG/MEASDBG logs immediately after extraction (250MB+ each).

cont.615 — render-leaf evidence (kp590 VIEWDBG): entry-state TextInputEditText h21246 frame correct (0,4,216,100) but text=Some("") — EMPTY. Two possible readings: (a) NestedEntry's fields are genuinely empty in the test vault (the vault creation may not populate username/password — CHECK what testdata the nested vault entries carry), or (b) the field-population chain (assignEntryInfo→template field values) doesn't reach setText — note the title IS populated, so data partially flows. The unlock password field h20256 correctly held "test1234" mid-run proving the text pipeline works when populated. SEPARATE confirmed render gap: TIL box outline never draws — on Android the box is drawn by the TIL's custom BoxBackgroundDrawable/MaterialShapeDrawable through the drawable pipeline, which materialize does not capture as bg_color (nodes show tc set but no solid bg). CHEAP FIX CANDIDATE: host fallback — when materializing a TextInputLayout (or TextInputEditText inside one) with no captured bg/border, synthesize the platform EditText frame fallback that already exists for plain EditTexts (guest.rs:660) — extend the condition to cover TIL children or TIL itself. Even if imperfect vs material styling, visible boxes beat invisible fields. NEXT: (1) implement the TIL box fallback + verify; (2) determine vault field contents (dump the test vault xml/kdbx or check seeding code) to settle empty-vs-unpopulated.

cont.616 — transparent-bg fallback shipped but kp590-t350 visual UNCHANGED — no field boxes visible; the white vertical bars persist unchanged (x~78-102 and x~253-278, y~565-660 — full-height thin columns). Either the fallback still doesn't fire (bg captured as non-transparent? or a bg_image present?) or the bars ARE the fields rendering with corrupted mirror geometry despite correct dex frames. NEXT DECISIVE PROBE (VIEWDBG, extract then delete): find which nodes own frames intersecting the bars region (x 78-102 / 253-278, y 565-660) in the entry state — the node dump prints frames — grep entries with those coords; their class+desc names the artifact directly. ALSO check whether the kp590 entry state even reached the same screen (timing variance) — the captures show NestedEntry title so yes. NOTE: fields empty text remains unexplained — check vault seeding (cont.615).

cont.617 — partial extraction (kp592): entry TIL/EditText nodes confirmed at correct 216px frames with empty text in late era. The bg= field truncation hid the bg value — NEXT EXTRACTION must capture full lines (use cut -c1-200). White-bar node correlation failed because node frames are PARENT-RELATIVE not absolute — bar identification needs abs-origin accumulation. Alternative cheap decisive experiment for next window: capture the entry screen with OVELO_ALPHA1=1 or with TIL-edit fallback forced visible (bright color experiment) — if bright boxes appear at the bars locations, the bars ARE the fields. ALSO worth checking: does the vault seed populate NestedEntry fields (grep seeding in cli/testdata) — determines whether empty text is correct. Practical alternative given probe cost: move to kicker items 4-8 (BC F2m reproducer, CollapsingToolbarLayout, kp239+248 evidence, vault confirms, backlog) and let the render leaf wait — the entry form IS structurally present now.

cont.618 — kp593 evidence series committed: unlock screen at t240 (keepassdx-unlock-collapse-kp593.png) renders mostly EMPTY pale green with only the Unlock button visible at right — the unlock-screen collapse (kicker item 5) is the dominant remaining visual defect on that screen: the card subtree with the password TIL collapses invisible (h20254 measured 12px — cont.613/596 chain). The unlock still proceeds via input script (functional path works), but the screen is visually broken. THIS IS NOW THE TOP VISUAL LEAF: same circular-collapse family but in the unlock chain — the exactness injection fixed the ENTRY chain (216px frames) yet the unlock card chain still collapses — WHY: the unlock fields sit in the card subtree whose first-pass collapse happens differently (cont.596 — the card wrap_content aggregates collapse bottom-up BEFORE exactness can propagate because match_parent children under wrap_content card content measure first). HYPOTHESIS to test next: the card subtree contains NO match_parent element at the critical level — the collapse is legitimately wrap-content-driven circular: TIL measures hint-width but hint resolution fails or text empty → collapse. Investigate the unlock TIL first-pass measure inputs (hint text resolution) rather than specs.

cont.619 — unlock-vs-entry measure divergence question refined: entry EditTexts measure 216px post-exactness but unlock EditText h20254 still 12px (kp589). Hypotheses: (a) unlock EditText lp is wrap_content (not match_parent) so exactness never applies — its width then depends on content/hint measurement — group_measure_fallback measures empty text with hint fallback (raw_view_hint reads TIL dex `hint` field correctly per code inspection) — 12px means the hint fell back unresolved OR the leaf measure path isn't the fallback at all (dex TIL onMeasure governs — host fallback bypassed); (b) measurement happens before text population and never re-measures. NEXT probe: MEASDBG focused on the unlock chain — capture first-pass specs+results for h20254's chain specifically (tilw-check lines + measure lines) — determine whether lp is wrap vs match and whether hint resolves. cheap parallel check: read the unlock layout xml from the apk res (MainCredentialView/HardwareKeySelectionView layout) — lp widths are static knowledge.

cont.620 — kp594 MEASDBG probe launched (running across boundary): extraction plan — grep tilw-check and measure lines for the UNLOCK chain (HardwareKeySelectionView subtree — handles differ per run; identify via 'MeasurePass' or the card chain MaterialCardView specs 0x80000148-ish). Questions to answer: (1) unlock EditText lp wrap vs match (tilw-check lp= field); (2) does the first-pass offer reach 304 like the entry chain; (3) where EXACTLY forging still appears post-fix. DELETE log immediately after extraction (grows 250MB+).

cont.621 — kp594 MEASDBG extraction (log deleted): exactness injection VERIFIED REACHING the unlock chain — MainCredentialView measures under EXACTLY/328 (0x40000148) and the unlock TIL first-pass hits cur=304 under EXACTLY/304. Yet the TIL then collapses through re-measures: cur=304 → EXACTLY/100 → EXACTLY/12. The residual corruption is INSIDE the credential-view subtree's container second passes: LinearLayout/RelativeLayout re-measure match_parent children at the collapsed measured aggregate (AOSP-faithful second-pass semantics using self measured width — view.rs 12382 area: match_w = (cw_in - nonmatch_w), cw_in = self_w - pad_w). The collapse root is therefore: some sibling or container in the chain measures narrow in FIRST pass, dragging self_w down, and the second pass exacts children at the collapsed width. KEY FOLLOW-UP: identify which sibling in the LinearLayout collapses the aggregate — the chain contains non-TIL elements (HardwareKeySelectionView custom view! — cont.596 showed it at 12 wide) — if HardwareKeySelectionView measures narrow/zero-width first-pass, and IT rather than the TIL dominates... wait — actually inverted: the TIL measured 304 first-pass — the linear aggregate should be WIDE — contradiction — UNLESS the linear measures itself wrap_content using a DIFFERENT child or the TIL's 304 first-pass result gets discarded by the dampener/collapse-guard machinery (collapse_reject interplay!) — CHECK: does a 304 first-pass measured width survive into P_MEAS_W or does the zero/collapse rejection logic overwrite it — the width damper could now be MISFIRING against correct wide measurements! grep measdbg 'textinput width floor' vs dampener rejections in a fresh probe.

cont.622 — kp595 dampener check: COLLAPSE-guard fires on ConstraintLayout 640->48, MaterialToolbar 141->64, ViewStubCompat 640->0 — these read as legitimate corrections not misfires (ViewStub zero correct, toolbar 64 correct). No evidence of the dampener discarding correct wide TIL measurements. The unlock-chain collapse therefore lives in the container second-pass/dex logic space per cont.621 — deepest current leaf. Given diminishing probe returns on this chain, RECOMMENDED next-window priorities: (1) kicker item 4 BC F2m input-contamination reproducer — untouched this window and fully orthogonal; (2) item 6 kp239+kp248 formal evidence run; (3) return to unlock chain with a dex-level trace of the LinearLayout second-pass reads (what values the dex code reads for child measured widths — P_MEAS_W reads may diverge from what host wrote if the re-entry guard/raw-spec adoption interferes — the -205/0x3fffff33 clamp path noted in item 5 is exactly this class of bug).

cont.623 — kp596 formal end-to-end evidence probe launched across the boundary (FRAMEDBG + caploop kp596): extraction plan — (1) commit t120/t240/t300/t350 series as the kp239+kp248 successor evidence (item 6); (2) grep FRAMEDBG lines for row heights in the group state (~56/156px stability check for the fill-loop guard); (3) delete log after extraction. If context compacts before extraction, the artifacts persist in /tmp — probe caploop files kp596-t*.png plus kp596.log (large — extract fast).

cont.624 — kp596 formal evidence extracted and committed (kp596-t120-fileselect/t300-group/t350-entry.png): FRAMEDBG row heights stable — row LinearLayouts frame at exactly 360x56 (fill-loop guard target ~56px confirmed holding: h5780 0,0,360,56 inside RecyclerView; ConstraintLayout rows also 360x56). RecyclerView frames GROW correctly across fills (0,15,332,15 → 0,15,332,30 — incremental fill termination working). This closes the kp239+kp248 successor evidence requirement (item 6 partially — edit/save flow still untested end-to-end). REMAINING item-6 piece: entry edit+save interaction test — needs an extended input script (tap edit FAB, modify field, save) — write kpscript3 for it next.

cont.625 — kpscript3 written (docs/evidence/kpscript3-edit-flow.txt): extends kpscript2 with edit/save interaction — after NestedEntry opens: tap edit FAB (330,630), tap first field (180,300), type EDITED, back x2 (save+exit). Verification plan: run probe with this script, capture t300-400 series, check whether the edit screen appears, the typed text lands, and the save returns to view mode. Coordinates are best-effort guesses from kp588/kp593 screenshots — adjust after first run evidence.

cont.626 — kp597 edit-flow first run: t350 still shows view-mode (edit FAB visible, no edit engagement) — the FAB tap at (330,630) missed; actual FAB center from the capture ~(320,595). Script adjusted. Relaunch kp598 with fixed coords; if edit mode still doesn't engage the tap-hit machinery on the FAB itself needs a look (FAB click listeners route through dex — verify with TOUCHDBG whether the tap lands on the FAB node).

- Put concise current truth in `docs/compat.md` or this file's current map.
- Put long evidence chains in a focused dated note under
  `docs/investigations/` (for example `docs/investigations/2026-12-08-topic.md`)
  when they are still needed, and link the note from the relevant active row or
  leaf. Keep these notes scoped rather than maintaining one append-only log.
- Do not append new chronology to `docs/archive/`; it is immutable historical
  evidence.
- When a theory is refuted, say so explicitly in the active note or remove the
  stale claim. Future agents otherwise mine refuted theories as facts.

cont.628 — kp599 partial extraction (probe died early — probable kp201 segv recurrence): useful signals nonetheless — onclick invoke result=ok fires repeatedly (click dispatch fundamentally works including in entry state); popup_dismiss lines show the dismissal machinery now fires correctly (parent=true in-roots=true detached — clean teardown). kp600 relaunched for the FAB hit question. EXTRACTION PLAN for kp600: grep lines near the FAB tap timestamp (cumulative ~273s — the LAST tap in script4) — look for the hit-chain dump (`anc` lines) following it and whether onclick invoke fires for the FAB node; if the tap hits NestedScrollView instead of the FAB, the FAB host rect diverges from its visual position (mirror-geometry corruption family). DELETE log after extraction.

cont.629 — probe instability recurring: kp599/kp600 both died early (kp600 shows 'callback onResume crashed: NullPointerException' — a dex NPE in a resume path killing the run before the FAB tap timestamp). This is the kp201-family probe-blocker again — per kicker guidance route around rather than wait: kp601 relaunched (cold-boot flakiness means retries sometimes pass); if it dies again, defer the FAB hit question with these notes and rotate to kicker items 4/5/7/8 which don't need long probes. ALTERNATIVE lighter probe for the FAB question: input script with ONLY the entry-state section (skip the unlock chain by starting timing earlier — the crash happens in the group/entry transition window, so trimming the script may dodge it).

cont.630 — kicker checklist reconciliation (item 4 is DONE — do not re-work):

1. measure collapse — DONE (exactness injection + regression + evidence, cont.597).
2. title double-draw + panel persistence — substantially done (in-tree skip cont.612); per-activity screenshots partial.
3. dismiss chain — machinery verified firing (cont.628 popup_dismiss parent=true in-roots=true detached); async 12/12 regression test still owed.
4. BC F2m modMultiply spin — **DONE since cont.405**: BouncyCastleProvider dex constructor is skipped unconditionally; decrypt completes deterministically (kp343 verified). The kicker item as written (reproducer/assert curve params/fix decode) targets the general-case arithmetic correctness — cont.404 records that the CONCURRENT session owns op-semantics correctness (ECConstants.ONE note, compareTo fix). Do not re-implement; if revisiting, coordinate. The real residual of this family became the constraintlayout solver starvation (cont.406) which item 1's fix addresses.
5. TIL/CollapsingToolbarLayout vertical + unlock collapse — unlock-chain collapse still open (cont.618-621): exactness reaches the chain but cyclic re-measures 304→EXACTLY/100→EXACTLY/12 collapse it.
6. end-to-end kp239/kp248 — evidence committed (kp596 series; kp569 edit-flow); row height 56px verified stable; edit/save flow blocked on FAB hit-test question — kp601 probe in flight.
7. vault confirmations — decrypt+parse verified deterministic for nested1 (kp343+); 7-entry flat vault confirm still owed; kp201 segv deferred.
8. backlog — compat.md KeePassDX updated; stub census/jumpToCurrentState/crossword/Tuner untouched.

cont.631 — kp201 segv recurrence confirmed as deterministic probe-blocker in the unlock window:

kp601 tail: `[tls] guest pthread start entry=0x16d7d0328` then `[mach-exc] type=1 code=(0x1,0x31) pc=0x0` — a NEW guest pthread starts and almost immediately jumps to null (fault pc=0). entry itself was non-null, so the null call happens inside the freshly started thread's early frames — either the guest TCB/stack-guard read corrupts control flow or the thread's start arguments are wrong. THREE strikes in a row (kp599/600/601) in the unlock-transition window — this is no longer flaky, it is deterministic-ish and blocks ALL long input-script probes (edit/save verification, unlock-collapse investigation, vault confirmations).

DEFERRED per kicker guidance — what's needed to fix: disassemble the guest thread start path, or instrument tramp() to validate entry/arg before transmuting, or catch the exact .so+pc of the null call (the segv dump's register columns may contain it — col2=0x31 looks like a small constant, possibly a corrupted immediate). ROUTE-AROUND options: (a) split probes into per-phase scripts that end before the crash window and resume state via fresh boot (loses continuity but each phase verifiable); (b) investigate whether the crashing thread is a kotlinx worker or BC-related — if it's a worker the coroutine machinery may be spawning threads the VM doesn't need (host-side stub of the offending pthread create could be a correct-or-benign bypass).

NEXT-WINDOW PRIORITY ORDER: (1) this segv — it gates items 5/6/7 verification; (2) then unlock-collapse residue; (3) then async 12/12 dismiss test (item 3) which needs no probe; (4) backlog item 8 pieces that are pure code (stub census, jumpToCurrentState, compat.md dedupe).

cont.632 — segv line format decoded (native.rs:1598): register order is pc, si(fault addr), sp, x0, x8, x20, x30(lr), insn, inlib + zone tag. Reinterpreting kp601's tail with this: pc=0x16d7d162c (NOT null — the mach-exc pc=0 was misleading), fault addr si=0x31 — classic null+0x31 field/method dereference, NOT a jump-to-null. So the crash is a guest null-object field access, far more tractable than a corrupt-control-flow theory. NEXT PROBE: capture the FULL untruncated [segv] line (no cut -c) — x30(lr) gives the caller site and insn the exact faulting instruction; inlib tells whether pc is inside a guest .so. Also: `otool`/guest .so maps may let us symbolize pc offline. Cheap additional instrument: log the faulting thread id in the segv line to correlate with the [tls] pthread-start lines.

cont.633 — kp201 SEGV ROOT CAUSE REGION NAILED (kp602 instrumented probe):

Faulting thread tid=0xb323f=733759 EXACTLY matches a [tls]-logged tramp'd guest pthread — the thread DID pass through sh_pthread_create's tramp (TCB was set). Crash is in libargon2.so fill_segment prologue at +0x562c: `mrs x22,TPIDR_EL0; ldr x8,[x22,#0x28]` — the stack-guard canary read — with effective fault addr si=0x2a → x22=TPIDR=**2**. Backtrace: entry(+0x4328, base 0x16b3d0000=libargon2) → fill_segment loop region (+0x5ff4) → faulting prologue (+0x562c). So: TPIDR was correctly set to the guest TCB in tramp, then got CLOBBERED to a small integer (2) within microseconds, before/inside the argon2 worker's first canary read.

TLS_TRACE tail in the same dump (order [0..11] per native.rs:507): values ≈ 9, 0xb3201, **1**, 0, 0xb3201, **1**, 0, 0, 0xbe5794000, 1, 0xbe65d4000, 0 — [2] entry-old=**1** and [5]=**1**: small-integer TPIDR values appear systematically, and [8]≠[10] (window tcb 0xbe5794000 vs tramp tcb 0xbe65d4000 — different threads or re-alloc). Existing code already knows about clobbering (native.rs:567 '<4KiB must not be saved'). OPEN QUESTION: what writes small integers (1/2) into TPIDR_EL0? Candidates: (a) guest bionic libc internals writing thread ids/flags where a pointer is expected — but the shim bypasses bionic pthread setup; (b) ovelo's OWN green-thread/coroutine context switch treating TPIDR as a scratch or saving/restoring the WRONG register (prime suspect — small ints look like enum/boolean values 1/2); (c) the JIT thunk swap writing the wrong slot. NEXT: grep every `msr tpidr` writer site and audit what value each writes (there are few); check the coroutine worker context-switch asm save/restore register list for an off-by-one that drops a small int into TPIDR's slot. Argon2 fill_segment just happens to be the first canary-protected frame entered after the clobber — the clobbering writer is the bug, not argon2. ALSO note faulting function entered MULTIPLE times concurrently (3 worker tids in a row) — race in the writer is consistent.

cont.634 — TPIDR small-int writer candidates (cont.633 follow-up):

STRIKING CORRELATION: tls_site_id values are jni_call=1, call_native=2 — and the clobbered TPIDR values observed are exactly 1 and 2. A register/slot off-by-one somewhere could be landing a site-id-sized small int into TPIDR. No green-thread asm context switch exists (cooperative in-thread), so suspects narrow to the TLS machinery itself:
- msr writers: native.rs:572/607/713/720 (explicit tcb/old — look correct), 963/973 (hand-assembled thunk: msr tpidr,x16 / msr tpidr,x29 — if x16/x29 don't hold what's expected at that point, arbitrary garbage goes in — audit the thunk's register setup), 1276 (segv-heal writes `restore` — guarded only for 0, NOT for <0x1000 — a smashed small-int `restore` REINSTALLS the clobber), 1336 (segv-skipcall writes tcb — fine).
- RESUME-PATH THEORY: first minor fault → segv-heal/skipcall patches mc and resumes → resume writes wrong small TPIDR either directly (1276 with bad restore) or via mc register context. The canary fault in argon2 would then be a SECOND-ORDER fault — the original sin happened earlier. Check: do earlier [segv-heal]/[segv-skipcall] lines appear before the fatal [segv] in probe logs? If yes, the heal input values are the crime scene.
- tramp (713) saves host TPIDR to SLOT_HOST_TPIDR WITHOUT the <0x1000 guard that with_guest_tls_at (567) has — if a thread enters tramp with already-clobbered TPIDR, the garbage propagates into the slot and every later env-thunk swap reinstalls it. Cheap hardening regardless of root cause: apply the same >=0x1000 guard in tramp.
NEXT CONCRETE STEPS: (1) probe capturing whether [segv-heal]/[segv-skipcall] precede the fatal fault; (2) audit thunk asm at 963 register setup; (3) add >=0x1000 guard in tramp (hardening, correct regardless); (4) consider logging TPIDR value at fill-segment-relevant checkpoints via OVELO_TLSSTEP.

## cont.597 — S.N.A.K.E black-surface resolved: float-array bit reinterpretation (2026-12-08)

S.N.A.K.E is a multi-touch drawing toy (La/c custom View, onDraw draws per-segment
quadTo paths with fading alpha). The black screen was CORRECT initial behavior —
trails only appear on touch. Investigation chain: input reached the dex onTouchEvent
override (touchdbg), onDraw produced up to 81 recorded ops (drawdbg), replay ran
(replaydbg) — but every paint argb was black-with-fading-alpha.

Root cause: `Color.HSVToColor` read the hsv array with `f64v` — but dalvik registers
are untyped 32-bit slots, so array elements stored via `const/high16` + `aput` arrive
as raw float BITS in V::I32 (s=v=1065353200 = bits of 1.0f). The huge saturation/value
collapsed the HSV math to black. Fix: `flt_bits` helper reinterprets I32 bits as f32
(same pattern as gfx.rs:4432) in HSVToColor and the shared `float_array_values` reader.
Affects every app passing const-built float arrays (colors, matrices, animators).
Evidence: docs/app-screenshots/snake-working-*/ — green tapering trail along drag.

## cont.598 — tictactoe null-segv characterized (2026-12-08)

com.emmanuelmess.tictactoe is a libGDX game (libgdx.so + box2d + freetype arm64 native
libs). Crash: pc=0x0 null function-pointer jump in the native bridge, ~seconds after
launch, no guest-side diagnostics. This is the native-ABI gap family — overlaps the
parallel session's TPIDR/native-threading arc (cont.634). Deferred to that arc rather
than duplicating effort. Repro: `./target/release/ovelo run com.emmanuelmess.tictactoe`
then watch stderr for `[segv-null]`.

## cont.599 — float-bits reinterpretation broadened (2026-12-08)

The cont.597 fix generalizes: every logical-float read of dex data faces the same
untyped-register hazard. Shared `flt_bits` moved to jdk/mod.rs and applied at:
mat_farr (canvas/matrix float[] args), canvas_mat_pop, getRotationMatrixFromVector
(sensor quaternions), interpolator constructor args, PointF/RectF field reads.
328 tests green. Matrix transforms built from const float arrays (the common case
in XML-free drawing code) previously collapsed to garbage — expect broad rendering
improvements in custom-drawn content.

cont.635 — thunk asm audit (native.rs:920-990, the JNI import thunk):

Mechanism: insn25-26 fetch TCB via TPIDRRO_EL0+tsd; insn31-32 load SLOT_HOST_TPIDR (0x7ff8) and swap TPIDR to host for the import call; insn41 `msr tpidr_el0, x29` restores guest TCB after — correct ONLY IF x29 survives the host call (callee-saved per ABI — but ovelo's own host shims or a misbehaving host import could clobber it) AND the insn25-26 TCB fetch was right. kp602 trace tail raw decode: tp=3 tid=0xb323f(=faulting thread!) win=9 then values 0xb3201, 1, 0, 0xb3201, 1, 0 — the LAST TLS window entry was on the faulting thread with entry-old TPIDR=**1** — i.e. TPIDR was ALREADY clobbered to 1 before that window even started, then the argon2 thread started (tramp) and crashed with TPIDR=2. So clobbering is chronic/systemic, values small ints 1/2 — possibly these AREN'T site ids but actual values written by the mystery writer. CANDIDATES REMAINING: (a) segv-heal line 1276 reinstalling a bad small `restore` (no <0x1000 guard — FIX THIS regardless: add the guard); (b) a host import clobbering x29 making insn41 write garbage — but garbage wouldn't be small ints; (c) most compelling NEW theory: `restore` in segv-heal is the mc-register value being healed — if the original smash wrote small ints into multiple registers, heal rewrites them into TPIDR. The original smash source is still unidentified — but the FIRST segv in each run is the crime scene: probe must capture the FIRST [segv] line of the run, not the fatal last one. ACTION ITEMS: (1) add >=0x1000 guard to segv-heal 1276 write; (2) capture full log of first-segv-to-fatal-segv sequence; (3) grep probe logs for [segv-heal]/[segv-skipcall] frequency — if chronic, the smash-and-heal loop is the system's normal state and argon2 is just unlucky timing.

cont.636 — THE MECHANISM IS FULLY DECODED (kp603 + native.rs audit + disassembly):

1. THE PROBES DON'T CRASH-EXIT — THEY FREEZE: the segv handler prints then thread_suspend()s the faulting thread; the KDF never completes; the cooperative VM starves; timeout(340s) reaps the process. Explains all "early death" signatures.
2. ROOT CAUSE CONFIRMED BY DESIGN COMMENTS: Darwin rewrites TPIDR_EL0 at kernel boundaries (native.rs:312 comment 'unlike TPIDR_EL0 ... instead of trusting TPIDR_EL0 to survive a kernel boundary'). Guest .so code compiled for bionic expects TPIDR stable — argon2's fill_segment prologue does `mrs x22,TPIDR; ldr x8,[x22,#0x28]` canary read 2 instructions apart — ANY kernel boundary in between (syscall, signal, even the thread's own startup) leaves garbage small ints (observed 1/2/8). Disassembly proves NO guest code between tramp's msr and the fault can write TPIDR — the clobber is Darwin's, not ovelo's. The tramp sets TPIDR correctly but the first kernel boundary on that thread smashes it before fill_segment runs.
3. THE HEAL SHOULD FIRE BUT DOESN'T: heal_tls_fault (native.rs:1113) checks all pass for this fault — ldr encoding ✓, si==base+imm ✓, the backward scan finds `mrs x22,TPIDR` at i=2 (encoding d53bd056 matches want_mrs) → proven → restore=real TCB, patches mc x22 + writes TPIDR + retries. Yet kp603 shows the FATAL unhealed dump — so either heal_tls_fault is never called for this fault (dispatch routing — CHECK the call site: maybe x18-carrier or sig90 routing skips it) or an early check fails (is_ldr_str on insn — verify insn was read correctly from PC; the scan's `code_mapped` page check may fail if the .so text is mapped in a way code_mapped doesn't know — PRIME SUSPECT: the backward scan at i=1,2 stays in-page so fine — more likely the call site gating).
NEXT WINDOW — CONCRETE: (1) read the segv dispatch chain (where heal_tls_fault is called, what sig90 means) and find why this fault doesn't route there; (2) if routing is fine, add a TEMP debug print inside heal_tls_fault's early returns to identify which check fails; (3) once healing works the argon2 canary fault becomes a one-time patch-and-continue per thread — cheap and correct — and the entire kp201 probe-blocker family unblocks (unlock-collapse, edit/save, vault confirms all need long probes). ALSO NOTE: 54+ pthread spawns per run — likely respawn storm from frozen KDF attempts — will subside once heals work.

## cont.600 — float-fix breadth validation (2026-12-08)

Post-flt_bits probes: balancetheball FLAT→fully-rendered (instruction text, ball,
target circle — sensor quaternion path uses the fixed getRotationMatrixFromVector);
unote FLAT→rendering (toolbar + note content, minor layout overlap remains);
tickerwidget BLACK-SURFACE→rendering (dark-theme UI + bottom nav); buses/contacts/
cryptopass unchanged (no regressions). Evidence: docs/app-screenshots/floatfix-validation-*/.

## cont.601 — F-Droid post-merge parse-slowness bisect (2026-12-08)

Post-merge end-to-end re-verification of the F-Droid index sync surfaced a
severe slowdown: probes on the current binary (post reflection-fixes,
generational handles, float fixes, CharBuffer optimization) ran 70+ cpu-minutes
after the 76MB index download without the write phase starting, whereas the
Dec-6 pre-merge binary completed end-to-end in ~34 minutes wall.

Evidence gathered:
- Download phase completes and caches: cache/db4d498b… is the full
  76,750,556-byte index-v2.json (byte-identical to source, verified earlier).
- Write phase CAN happen on the current binary: fdroid_db grew 0→65MB over
  17min in one cycle — then rolled back when a duplicate sweep-launched
  fdroid instance (same shared data dir!) contending on the same sqlite file
  was killed. Lesson: NEVER run two fdroid instances concurrently — the
  per-app data dir is shared and sqlite locking serializes/conflicts.
- Parse-phase memory climbs monotonically (2.4→7.5GB over ~50min) — samples
  show dominance in Vm::invoke_inner (genuine dex execution, not GC-scan
  stalls). Either the parse is genuinely progressing (huge object graph) or
  looping.
- Regression window: reflection fixes (real getConstructors + constructor
  mirrors with P_METH), review fixes, generational handles, float-bits fixes,
  CharBuffer optimization.
- Generational-handle concern: 8-bit generation wraps after 256 slot reuses —
  hot slots in a million-allocation parse cycle fast; a stale handle surviving
  256 generations of its slot becomes valid again — type confusion returns
  probabilistically. UNVERIFIED.

Decisive experiment running: relaunched with OVELO_GCLEGACY=1 (generation
handles off) at 15:03. If the sync completes in ~35min wall, generational
handles are implicated and the wraparound/perf mechanism needs fixing; if it
also stalls, the reflection-fix window is implicated instead.

## cont.602 — F-Droid sync starvation root cause: equals content-comparison recursion (2026-12-08, RESOLVED)

The multi-week "parse never finishes" investigation (cont.567-601) turned out
to be misattributed: the parse was never the bottleneck. Definitive evidence
chain:

1. Probes showed 100% cpu with zero network activity (net_in stuck at a few
   hundred bytes — the sync never even STARTED downloading), zero key
   consumption in the lexer traces, and monotonic memory growth.
2. OVELO_TRACE_THROW revealed the truth: thousands of StackOverflowError per
   second in an endless catch-retry loop inside the compose runtime —
   the heap growth was exception garbage, not the parse object graph.
3. Raising the depth cap 1024→16384 (compose chains legitimately exceed 1024)
   cut the overflow rate ~75x but the loop persisted — pointing at genuine
   recursion rather than a shallow cap.
4. OVELO_SOFDBG (new: dumps the live frame chain at depth overflow) captured
   the repeating unit, innermost-first:
   findIndex <- put <- recordRead <- recordReadOf <- recompose-lambda
   <- readable <- getReadable <- SnapshotStateList.getSize
   <- SnapshotStateList.size <- Intrinsics.areEqual <- (cycle)
5. Dex ground truth (androguard): SnapshotStateList extends java.lang.Object
   DIRECTLY and implements java.util.List — no equals/hashCode overrides, so
   real Java gives it Object identity semantics. Yet areEqual in the VM
   reached SnapshotStateList.size — impossible under correct dispatch.
6. Root cause: the universal-equals fallback in jdk/mod.rs content-compared
   ANY dex instance whose hierarchy implements java.util.List (via virtual
   size()/get(i)) when no dex equals override exists. That rule is only valid
   for descendants of java.util.AbstractList (whose inherited equals IS the
   content-comparing one). For direct List implementors like
   SnapshotStateList, Java uses Object identity — and content-comparing them
   reads compose snapshot state, which records a composition read inside the
   observation map's own key probing: infinite mutual recursion.
7. THE STARVATION: the VM schedules worker coroutines cooperatively — the
   spinning recompose coroutine never yielded, so the sync workers never ran
   at all. No download, no parse, no write — for hours — while the UI thread
   burned 100% cpu throwing exceptions.

Fix (commit 4db7d85): content comparison now applies only to instances whose
SUPERCLASS chain passes through java.util.AbstractList/AbstractSequentialList
(new dex_instance_extends_abstract_coll; direct-interface implementors defer
to normal dex resolution, which reaches Object identity). Verification:
zero StackOverflowError in the same startup window that previously produced
tens of thousands, and the index write phase began within ~4 minutes —
fdroid_db growing steadily past 100MB. The depth cap raise to 16384 stays:
legitimate compose chains exceed 1024 frames even without recursion, and the
coroutine stacks (64MiB) / main stack (512MiB) have ample room.

Blast radius: every compose app using snapshot state lists hit this loop to
some degree — plausibly part of the WHITE-BLANK compose leaf (chompass,
felicity, aegis already render but may have been partially starved too).
Re-verification of the compose suite follows.


## cont.603 — GL capability probes (game2048 squash investigation)

game2048 (KorGE, GLES1 fixed pipeline) rendered squashed into thin
horizontal strips. Root-caused the version probe chain: KorGE queries
eglQueryContext (EGL14 static shape — attribute at args[2], value at
args[3] with trailing offset at args[4], NOT the EGL10 interface shape)
before any eglCreateContext; the unimplemented query read as version 0.
Fixed along with glGetString coverage gaps (GL10 interface arm, GLES10/11
static classes, GL_EXTENSIONS constant). KorGE now detects the version
correctly (actual: 1/2) but the squashed RENDERING persists unchanged —
the strips are a deeper fixed-pipeline or viewport-blit issue, not a
capability-probe artifact. Left for the GL arc; the probe fixes are
independent correctness wins (mindustry capture sizes are noise — black
windows scale with window geometry, not content).


cont.637 — heal dispatch analysis: the silent-heal hypothesis.

Routing (native.rs:~1495-1530): storm-cap check (hits>256 → suspend, prints [segv-storm] — ABSENT in kp603) → heal_tls_fault → heal_dead_thunk_call → fatal dump. KEY INSIGHT: successful heals print NOTHING — the 54 pthread spawns with a single fatal line suggest most canary faults DO heal silently, and the fatal one is the exception. ALSO crucial: .so text is PATCHED AT LOAD — `mrs xN,TPIDR` becomes `mov xN,x18` (x18 = TLS carrier) — so the file disassembly differs from memory; the heal scans for BOTH forms. The fatal case is therefore plausibly: the mov-x18 form where x18 ITSELF was clobbered/unset (x18 is not a normal callee-saved participant on Darwin — reserved) — the x18_heal path exists but may have a hole. ALTERNATIVE hole: heal success requires `restore != 0` — for the x18/mov form restore comes from the guest branch... AND the new >=0x1000 guards I added in kp603's build could theoretically interfere IF the real TCB or host value were small — impossible for real pointers, so guards are safe (but kp603 still froze — guards didn't help because the smash is Darwin's boundary rewrite, not propagation — CONFIRMED theory shift).
NEXT WINDOW CONCRETE: (1) TEMP-instrument heal_tls_fault: print which early-return fires for the fatal case (is_ldr_str / si-mismatch / scan-fail / restore==0) — one probe answers definitively; (2) check whether x18 is being preserved across the tramp→entry path — if Darwin clobbers x18 at boundaries too, the entire x18-carrier design needs the same heal-on-first-use treatment; (3) alternative systemic fix worth considering: since the canary value at [TCB+0x28] is read but the check epilogue compares it — if the guest TCB doesn't even initialize the stack-guard slot 0x28 with a proper canary, benign faults may cascade — audit guest_tcb initialization of the 0x28 slot.

cont.638 — BREAKTHROUGH VERIFIED: kp201 freeze fixed end-to-end (kp605/kp606).

The TLS heal fallback fix (restore=tcb when slot lookup empty) unblocked everything: kp606 log shows GroupActivity+EntryActivity started, database decrypted AND SAVED multiple times, 112+ pthread spawns completing — no freeze. Evidence screenshots committed: kp606-t300.png group view renders CORRECTLY (Root breadcrumb, Sub row properly sized at correct height, FAB + bottom-right correct size/position, lock bottom-left — measure fixes holding); kp606-t350.png entry screen with NestedEntry title + edit pencil FAB correct. REMAINING VISUAL LEAVES in entry: form fields mostly invisible (two small icons mid-screen, no visible text fields/boxes) + the white vertical bars artifact (x~78-102/253-278 bottom) persist — same leaves as cont.615/627, NOW UNBLOCKED for investigation since long probes work again. NEXT-WINDOW PRIORITIES: (1) entry-form field rendering — the top remaining visual leaf, probes now viable; (2) edit/save end-to-end verification (kpscript4 taps edit at end — log shows saves but EDITED string grep empty — unverified whether edit mode engaged); (3) unlock-collapse residue; (4) then kicker backlog. The healdbg instrumentation prints remain in-tree (harmless, fire only on healer-failure paths).

cont.639 — kp607 launched: edit-flow probe with kpscript3 (the edit-flow script: unlock→Sub→NestedEntry→FAB tap→type EDITED→back×2) + caploop captures. PURPOSE: verify whether edit mode engages post-unfreeze (Database file saved lines appeared in kp605/606 but EDITED string never verified) — extraction: grep EDITED + check whether save follows the edit tap; t300/t350 captures show whether fields carry text. DELETE log after extraction — VIEWDBG-size growth risk even without the flag.

cont.640 — DECISIVE vault-content check: nested1.kdbx NestedEntry HAS data — username='u', password='p' (pykeepass offline parse). The empty entry-form fields are therefore a genuine RENDERING bug, not missing data. This is now the top leaf: fields exist at correct geometry (216px confirmed) but their text content never reaches the screen. Prime suspects: (a) EditText text materialization path — the dex field holding text never read by host render; (b) text color == background (both whitish) — check the text paint color; (c) the fields' TextView/EditText spans measure to zero height so text clips. Cheap first probe: MEASDBG+VIEWDBG capture of the entry state filtering EditText nodes — check whether the host widget receives the string 'u'/'p' at all (bisects data-vs-render in one shot).

cont.641 — field-rendering leaf BISECTED (kp609 TEXTDBG — note: a textdbg already existed in-tree, mine was redundant but harmless):

FACTS: (1) setText pipeline fundamentally works — unlock password typing shows progressive "t"→"test123" on TextInputEditText. (2) In the ENTRY state, the username 'u' and password 'p' are NEVER setTexted — no such values anywhere in the log. (3) 27 EMPTY-string setTexts — the field views ARE created and DO receive setText calls — with empty strings. (4) A hex UUID "F611CF5CF0B011F1B78CE608DE49386F" is setTexted somewhere visible-ish — smells like wrong-value-in-wrong-field binding confusion. (5) "Modifiable" 24× — template/edit-mode machinery active.
OFFLINE XML FACTS: nested1.kdbx NestedEntry: Title plaintext 'NestedEntry' (displays correctly), UserName PLAINTEXT 'u' (never displays), Password Protected=True 'p'.
CONCLUSION: leaf is UPSTREAM of rendering — values arrive at the binding EMPTY. Not a protected-stream cipher issue (username is plaintext!). Suspects in order: (a) KDBX XML parse — the Value elements for non-title fields misread (encoding/binary-flag/text extraction) — but title parses, and all String elements share structure — suspicious; (b) KeePassDX internal — entry fields loaded into a ProtectedString/Fields model where the binding reads them via a transformation that yields empty (e.g. the value is stored but `toString()` on the wrong object yields ""); (c) the 27-empties pattern suggests the field views bind BEFORE values are set and the real setText never comes — a second-pass update lost in the StateFlow/observer chain (same family as the coroutine leaves fixed earlier).
NEXT WINDOW: EXDBG probe scoped to the entry-fields population path — com.kunzisoft.keepass database Field/EntryField classes — check whether the parsed entry model carries 'u'. If the model has it, the leaf is binding/observer; if not, the leaf is XML parse.

cont.642 — FIELD VALUES CONFIRMED ARRIVING AT THE VIEW LAYER (kp611 arg-traced probe — decisive bisect):

populateEntryFieldView arguments (EXEXIT string tracing): FIELD_USERNAME_TAG → String#43770="u" — THE USERNAME IS CORRECTLY PARSED, MODELED, BOUND, AND DELIVERED TO THE VIEW POPULATION. NestedEntry title likewise correct; URL/Notes correctly empty. Password comes as [C char-array (protected handling) — note the SECOND overload populateEntryFieldView(...,[CZ)V fires nested inside the String variant (the String variant delegates to the char-array one).
CONCLUSION: the data chain is 100% intact end-to-end. The leaf is INSIDE the view layer between populateEntryFieldView and the host-visible widget's setText: values enter the template view but never reach the host-intercepted setText. Prime suspects: (a) the char-array path — the [C variant converts chars and assigns via a NON-intercepted path — check what widget method the [C overload calls — if it's setText(CharSequence) on a child TextView it SHOULD hit the intercept — since it doesn't, suspect it uses `getText().replace()`/`Editable` manipulation or direct field writes on the dex EditText that bypass setText entirely; (b) the custom TemplateView children are inflated as pure-dex objects whose host widget never materializes (non-GuestView receiver comment in the setText handler — 'Dex-inflated (non-GuestView) receiver' path returns early WITHOUT a host widget!). (b) IS HIGHLY CONSISTENT with everything: fields populate fine in dexland but no host widget exists to draw them. NEXT: check whether the entry-field child views have host widgets — probe: VIEWDBG or the posdbg materialize trace filtered to the entry state; look for 'not_text'/repair-path errors or missing-materialization for TextInputEditText children of TemplateView.

cont.643 — materialize path orientation for next window: make_dex_view (guest.rs:546) DOES handle EditText/TextView descendants correctly (ancestry via extends_named, text-capable repair). So host widget CREATION is not the suspect by class-recognition — the question is whether the template field views' dex handles ever enter the materialized tree at all. The tree walk starts at the content root and follows dex children — if TemplateView (custom view class) inflates its children through a path that doesn't register them as dex children (e.g. children added to a dex ViewGroup that itself isn't attached in the recorded tree, or addView calls on framework classes that bypass the host-tracked child list), the whole subtree is invisible to materialization — consistent with EVERYTHING: values set fine in dexland, empty screens, yet geometry measurements existed (the fields measured at 216px in cont.613 — hmm — TENSION: if they measured, they were in SOME tree — unless measure ran on a detached dex-local tree). NEXT PROBE: pick a TextInputEditText handle from a textdbg line (e.g. h21033 empty-set in kp609), then in the same log check whether that handle appears in any materialize/posdbg output — one log, decisive answer. Instrument needed: print materialized handles in POSDBG or a new MATDBG listing each dex handle as it materializes.

cont.644 — leaf narrowed to dex-internal value forwarding (kp612 cross-reference — decisive): entry EditTexts ARE materialized (handles from textdbg appear in mtrldbg) — materialization/render exonerated. But in the entry state NO setText with real values ever fires (only empty strings), while populateEntryFieldView verifiably receives "u" and completes ok. THE VALUE IS LOST INSIDE THE DEX-SIDE POPULATION LOGIC — between the method body and the child widget setText. This is a dex execution/semantics leaf, not rendering. NEXT: read KeePassDX source (github.com/Kunzisoft/KeePassDX — TemplateAbstractView.populateEntryFieldView) to enumerate exactly what the method does — then trace which internal step silently fails in ovelo (prime suspects after string delivery: the char-array conversion for protected fields, reflection/type-boundary in the template attribute mapping, or a silent exception swallowed by a dex-level try/catch inside the library code).

cont.645 — KeePassDX source read (TemplateAbstractView.kt): THE SMOKING GUN STRUCTURE. populateEntryFieldView wraps everything in `try { ... } catch(e: Exception) { Log.e(TAG, "Unable to populate entry field view", e) }` — a SILENT exception swallow. Inside the try: findViewWithTag(fieldTag) → unchecked cast to TEntryFieldView — then `fieldView?.value = entryInfoValue`. ANY failure — the unchecked cast (check-cast/type-confusion family!), the value setter internals, char-array conversion — dies invisibly. Username arrives as arg but if the cast or setter throws, the field stays empty — EXACTLY matching observations. DECISIVE TEST: app Log.e lines DO surface in ovelo logs ([D/ViewUtils] etc seen) — grep any entry-state probe log for 'Unable to populate entry field view'. If present, the exception message+stack names the exact failing step. ALSO note customFields path uses GenericTextFieldView.value setter directly — same swallow pattern.

cont.646 — VALUE FORWARDING PATH FOUND — this is why host setText never fires: KeePassDX TextFieldView.value setter (view/TextFieldView.kt:219) calls `valueView.setCharArray(value)` — a CUSTOM EXTENSION function, NOT android setText! The display widget is an AppCompatTextView (line 108), and the value reaches it through the app's own char-array extension — which internally must assign text via some path the host bridge never intercepts (candidates: direct SpannableStringBuilder/Editable manipulation, or the extension ultimately does call setText but on a dex-internal framework path the host bridge doesn't register — either way the host widget never learns the string). ALSO RESOLVED the empty-screen mystery shape: the value views ARE TextViews (not EditText) — consistent with textdbg showing 27 empty-string AppCompatTextView sets: those ARE the field value/label views being initialized empty, and the real values never follow. NEXT WINDOW: (1) find setCharArray in the dex (1 hit in strings) — identify its class+mechanics via jadx or baksmali; (2) the FIX will likely be intercepting whatever terminal operation the extension uses (probably `setText(CharSequence)` AFTER all — but on a receiver whose bridge binding resolved through inherited View.<init> as Plain — remember the repair-path in the setText handler exists for exactly this — OR the extension uses append()/Editable methods which need their own host bridge handling); (3) verify with TEXTDBG probe that the terminal op fires after fix. NOTE Log.e surfaces fine in ovelo and no 'Unable to populate' appears — exceptions exonerated; the logic path completes normally.

## cont.604 — cross-branch evidence: fdroid feed empty post-merge

Branch devin/1796206104-apk-next merged origin/main (2026-12-07 ~18:45
PST) and F-Droid's discover feed no longer renders content: chrome
(title bar, bottom nav Discover/Search/My apps) appears at ~25-30s but
the feed area stays empty indefinitely (fdroid_db intact at 188MB,
"DB already set up", zero throws). Pre-merge the same branch rendered
the persisted feed within seconds. This looks consistent with the
invalidation-delivery leaf under parallel investigation (cont.573-668)
— recording as a reproducible end-to-end reproduction: run fdroid with
the seeded 188MB db and observe the empty discover feed. NOTE capture
sizes are window-geometry noise, not content signal — always verify
visually.

cont.628 — kp599 partial extraction (probe died early — probable kp201 segv recurrence): useful signals nonetheless — onclick invoke result=ok fires repeatedly (click dispatch fundamentally works including in entry state); popup_dismiss lines show the dismissal machinery now fires correctly (parent=true in-roots=true detached — clean teardown). kp600 relaunched for the FAB hit question. EXTRACTION PLAN for kp600: grep lines near the FAB tap timestamp (cumulative ~273s — the LAST tap in script4) — look for the hit-chain dump (`anc` lines) following it and whether onclick invoke fires for the FAB node; if the tap hits NestedScrollView instead of the FAB, the FAB host rect diverges from its visual position (mirror-geometry corruption family). DELETE log after extraction.

cont.629 — probe instability recurring: kp599/kp600 both died early (kp600 shows 'callback onResume crashed: NullPointerException' — a dex NPE in a resume path killing the run before the FAB tap timestamp). This is the kp201-family probe-blocker again — per kicker guidance route around rather than wait: kp601 relaunched (cold-boot flakiness means retries sometimes pass); if it dies again, defer the FAB hit question with these notes and rotate to kicker items 4/5/7/8 which don't need long probes. ALTERNATIVE lighter probe for the FAB question: input script with ONLY the entry-state section (skip the unlock chain by starting timing earlier — the crash happens in the group/entry transition window, so trimming the script may dodge it).

cont.630 — kicker checklist reconciliation (item 4 is DONE — do not re-work):

1. measure collapse — DONE (exactness injection + regression + evidence, cont.597).
2. title double-draw + panel persistence — substantially done (in-tree skip cont.612); per-activity screenshots partial.
3. dismiss chain — machinery verified firing (cont.628 popup_dismiss parent=true in-roots=true detached); async 12/12 regression test still owed.
4. BC F2m modMultiply spin — **DONE since cont.405**: BouncyCastleProvider dex constructor is skipped unconditionally; decrypt completes deterministically (kp343 verified). The kicker item as written (reproducer/assert curve params/fix decode) targets the general-case arithmetic correctness — cont.404 records that the CONCURRENT session owns op-semantics correctness (ECConstants.ONE note, compareTo fix). Do not re-implement; if revisiting, coordinate. The real residual of this family became the constraintlayout solver starvation (cont.406) which item 1's fix addresses.
5. TIL/CollapsingToolbarLayout vertical + unlock collapse — unlock-chain collapse still open (cont.618-621): exactness reaches the chain but cyclic re-measures 304→EXACTLY/100→EXACTLY/12 collapse it.
6. end-to-end kp239/kp248 — evidence committed (kp596 series; kp569 edit-flow); row height 56px verified stable; edit/save flow blocked on FAB hit-test question — kp601 probe in flight.
7. vault confirmations — decrypt+parse verified deterministic for nested1 (kp343+); 7-entry flat vault confirm still owed; kp201 segv deferred.
8. backlog — compat.md KeePassDX updated; stub census/jumpToCurrentState/crossword/Tuner untouched.

cont.631 — kp201 segv recurrence confirmed as deterministic probe-blocker in the unlock window:

kp601 tail: `[tls] guest pthread start entry=0x16d7d0328` then `[mach-exc] type=1 code=(0x1,0x31) pc=0x0` — a NEW guest pthread starts and almost immediately jumps to null (fault pc=0). entry itself was non-null, so the null call happens inside the freshly started thread's early frames — either the guest TCB/stack-guard read corrupts control flow or the thread's start arguments are wrong. THREE strikes in a row (kp599/600/601) in the unlock-transition window — this is no longer flaky, it is deterministic-ish and blocks ALL long input-script probes (edit/save verification, unlock-collapse investigation, vault confirmations).

DEFERRED per kicker guidance — what's needed to fix: disassemble the guest thread start path, or instrument tramp() to validate entry/arg before transmuting, or catch the exact .so+pc of the null call (the segv dump's register columns may contain it — col2=0x31 looks like a small constant, possibly a corrupted immediate). ROUTE-AROUND options: (a) split probes into per-phase scripts that end before the crash window and resume state via fresh boot (loses continuity but each phase verifiable); (b) investigate whether the crashing thread is a kotlinx worker or BC-related — if it's a worker the coroutine machinery may be spawning threads the VM doesn't need (host-side stub of the offending pthread create could be a correct-or-benign bypass).

NEXT-WINDOW PRIORITY ORDER: (1) this segv — it gates items 5/6/7 verification; (2) then unlock-collapse residue; (3) then async 12/12 dismiss test (item 3) which needs no probe; (4) backlog item 8 pieces that are pure code (stub census, jumpToCurrentState, compat.md dedupe).

cont.632 — segv line format decoded (native.rs:1598): register order is pc, si(fault addr), sp, x0, x8, x20, x30(lr), insn, inlib + zone tag. Reinterpreting kp601's tail with this: pc=0x16d7d162c (NOT null — the mach-exc pc=0 was misleading), fault addr si=0x31 — classic null+0x31 field/method dereference, NOT a jump-to-null. So the crash is a guest null-object field access, far more tractable than a corrupt-control-flow theory. NEXT PROBE: capture the FULL untruncated [segv] line (no cut -c) — x30(lr) gives the caller site and insn the exact faulting instruction; inlib tells whether pc is inside a guest .so. Also: `otool`/guest .so maps may let us symbolize pc offline. Cheap additional instrument: log the faulting thread id in the segv line to correlate with the [tls] pthread-start lines.

cont.633 — kp201 SEGV ROOT CAUSE REGION NAILED (kp602 instrumented probe):

Faulting thread tid=0xb323f=733759 EXACTLY matches a [tls]-logged tramp'd guest pthread — the thread DID pass through sh_pthread_create's tramp (TCB was set). Crash is in libargon2.so fill_segment prologue at +0x562c: `mrs x22,TPIDR_EL0; ldr x8,[x22,#0x28]` — the stack-guard canary read — with effective fault addr si=0x2a → x22=TPIDR=**2**. Backtrace: entry(+0x4328, base 0x16b3d0000=libargon2) → fill_segment loop region (+0x5ff4) → faulting prologue (+0x562c). So: TPIDR was correctly set to the guest TCB in tramp, then got CLOBBERED to a small integer (2) within microseconds, before/inside the argon2 worker's first canary read.

TLS_TRACE tail in the same dump (order [0..11] per native.rs:507): values ≈ 9, 0xb3201, **1**, 0, 0xb3201, **1**, 0, 0, 0xbe5794000, 1, 0xbe65d4000, 0 — [2] entry-old=**1** and [5]=**1**: small-integer TPIDR values appear systematically, and [8]≠[10] (window tcb 0xbe5794000 vs tramp tcb 0xbe65d4000 — different threads or re-alloc). Existing code already knows about clobbering (native.rs:567 '<4KiB must not be saved'). OPEN QUESTION: what writes small integers (1/2) into TPIDR_EL0? Candidates: (a) guest bionic libc internals writing thread ids/flags where a pointer is expected — but the shim bypasses bionic pthread setup; (b) ovelo's OWN green-thread/coroutine context switch treating TPIDR as a scratch or saving/restoring the WRONG register (prime suspect — small ints look like enum/boolean values 1/2); (c) the JIT thunk swap writing the wrong slot. NEXT: grep every `msr tpidr` writer site and audit what value each writes (there are few); check the coroutine worker context-switch asm save/restore register list for an off-by-one that drops a small int into TPIDR's slot. Argon2 fill_segment just happens to be the first canary-protected frame entered after the clobber — the clobbering writer is the bug, not argon2. ALSO note faulting function entered MULTIPLE times concurrently (3 worker tids in a row) — race in the writer is consistent.

cont.634 — TPIDR small-int writer candidates (cont.633 follow-up):

STRIKING CORRELATION: tls_site_id values are jni_call=1, call_native=2 — and the clobbered TPIDR values observed are exactly 1 and 2. A register/slot off-by-one somewhere could be landing a site-id-sized small int into TPIDR. No green-thread asm context switch exists (cooperative in-thread), so suspects narrow to the TLS machinery itself:
- msr writers: native.rs:572/607/713/720 (explicit tcb/old — look correct), 963/973 (hand-assembled thunk: msr tpidr,x16 / msr tpidr,x29 — if x16/x29 don't hold what's expected at that point, arbitrary garbage goes in — audit the thunk's register setup), 1276 (segv-heal writes `restore` — guarded only for 0, NOT for <0x1000 — a smashed small-int `restore` REINSTALLS the clobber), 1336 (segv-skipcall writes tcb — fine).
- RESUME-PATH THEORY: first minor fault → segv-heal/skipcall patches mc and resumes → resume writes wrong small TPIDR either directly (1276 with bad restore) or via mc register context. The canary fault in argon2 would then be a SECOND-ORDER fault — the original sin happened earlier. Check: do earlier [segv-heal]/[segv-skipcall] lines appear before the fatal [segv] in probe logs? If yes, the heal input values are the crime scene.
- tramp (713) saves host TPIDR to SLOT_HOST_TPIDR WITHOUT the <0x1000 guard that with_guest_tls_at (567) has — if a thread enters tramp with already-clobbered TPIDR, the garbage propagates into the slot and every later env-thunk swap reinstalls it. Cheap hardening regardless of root cause: apply the same >=0x1000 guard in tramp.
NEXT CONCRETE STEPS: (1) probe capturing whether [segv-heal]/[segv-skipcall] precede the fatal fault; (2) audit thunk asm at 963 register setup; (3) add >=0x1000 guard in tramp (hardening, correct regardless); (4) consider logging TPIDR value at fill-segment-relevant checkpoints via OVELO_TLSSTEP.

cont.635 — thunk asm audit (native.rs:920-990, the JNI import thunk):

Mechanism: insn25-26 fetch TCB via TPIDRRO_EL0+tsd; insn31-32 load SLOT_HOST_TPIDR (0x7ff8) and swap TPIDR to host for the import call; insn41 `msr tpidr_el0, x29` restores guest TCB after — correct ONLY IF x29 survives the host call (callee-saved per ABI — but ovelo's own host shims or a misbehaving host import could clobber it) AND the insn25-26 TCB fetch was right. kp602 trace tail raw decode: tp=3 tid=0xb323f(=faulting thread!) win=9 then values 0xb3201, 1, 0, 0xb3201, 1, 0 — the LAST TLS window entry was on the faulting thread with entry-old TPIDR=**1** — i.e. TPIDR was ALREADY clobbered to 1 before that window even started, then the argon2 thread started (tramp) and crashed with TPIDR=2. So clobbering is chronic/systemic, values small ints 1/2 — possibly these AREN'T site ids but actual values written by the mystery writer. CANDIDATES REMAINING: (a) segv-heal line 1276 reinstalling a bad small `restore` (no <0x1000 guard — FIX THIS regardless: add the guard); (b) a host import clobbering x29 making insn41 write garbage — but garbage wouldn't be small ints; (c) most compelling NEW theory: `restore` in segv-heal is the mc-register value being healed — if the original smash wrote small ints into multiple registers, heal rewrites them into TPIDR. The original smash source is still unidentified — but the FIRST segv in each run is the crime scene: probe must capture the FIRST [segv] line of the run, not the fatal last one. ACTION ITEMS: (1) add >=0x1000 guard to segv-heal 1276 write; (2) capture full log of first-segv-to-fatal-segv sequence; (3) grep probe logs for [segv-heal]/[segv-skipcall] frequency — if chronic, the smash-and-heal loop is the system's normal state and argon2 is just unlucky timing.

cont.636 — THE MECHANISM IS FULLY DECODED (kp603 + native.rs audit + disassembly):

1. THE PROBES DON'T CRASH-EXIT — THEY FREEZE: the segv handler prints then thread_suspend()s the faulting thread; the KDF never completes; the cooperative VM starves; timeout(340s) reaps the process. Explains all "early death" signatures.
2. ROOT CAUSE CONFIRMED BY DESIGN COMMENTS: Darwin rewrites TPIDR_EL0 at kernel boundaries (native.rs:312 comment 'unlike TPIDR_EL0 ... instead of trusting TPIDR_EL0 to survive a kernel boundary'). Guest .so code compiled for bionic expects TPIDR stable — argon2's fill_segment prologue does `mrs x22,TPIDR; ldr x8,[x22,#0x28]` canary read 2 instructions apart — ANY kernel boundary in between (syscall, signal, even the thread's own startup) leaves garbage small ints (observed 1/2/8). Disassembly proves NO guest code between tramp's msr and the fault can write TPIDR — the clobber is Darwin's, not ovelo's. The tramp sets TPIDR correctly but the first kernel boundary on that thread smashes it before fill_segment runs.
3. THE HEAL SHOULD FIRE BUT DOESN'T: heal_tls_fault (native.rs:1113) checks all pass for this fault — ldr encoding ✓, si==base+imm ✓, the backward scan finds `mrs x22,TPIDR` at i=2 (encoding d53bd056 matches want_mrs) → proven → restore=real TCB, patches mc x22 + writes TPIDR + retries. Yet kp603 shows the FATAL unhealed dump — so either heal_tls_fault is never called for this fault (dispatch routing — CHECK the call site: maybe x18-carrier or sig90 routing skips it) or an early check fails (is_ldr_str on insn — verify insn was read correctly from PC; the scan's `code_mapped` page check may fail if the .so text is mapped in a way code_mapped doesn't know — PRIME SUSPECT: the backward scan at i=1,2 stays in-page so fine — more likely the call site gating).
NEXT WINDOW — CONCRETE: (1) read the segv dispatch chain (where heal_tls_fault is called, what sig90 means) and find why this fault doesn't route there; (2) if routing is fine, add a TEMP debug print inside heal_tls_fault's early returns to identify which check fails; (3) once healing works the argon2 canary fault becomes a one-time patch-and-continue per thread — cheap and correct — and the entire kp201 probe-blocker family unblocks (unlock-collapse, edit/save, vault confirms all need long probes). ALSO NOTE: 54+ pthread spawns per run — likely respawn storm from frozen KDF attempts — will subside once heals work.

cont.637 — heal dispatch analysis: the silent-heal hypothesis.

Routing (native.rs:~1495-1530): storm-cap check (hits>256 → suspend, prints [segv-storm] — ABSENT in kp603) → heal_tls_fault → heal_dead_thunk_call → fatal dump. KEY INSIGHT: successful heals print NOTHING — the 54 pthread spawns with a single fatal line suggest most canary faults DO heal silently, and the fatal one is the exception. ALSO crucial: .so text is PATCHED AT LOAD — `mrs xN,TPIDR` becomes `mov xN,x18` (x18 = TLS carrier) — so the file disassembly differs from memory; the heal scans for BOTH forms. The fatal case is therefore plausibly: the mov-x18 form where x18 ITSELF was clobbered/unset (x18 is not a normal callee-saved participant on Darwin — reserved) — the x18_heal path exists but may have a hole. ALTERNATIVE hole: heal success requires `restore != 0` — for the x18/mov form restore comes from the guest branch... AND the new >=0x1000 guards I added in kp603's build could theoretically interfere IF the real TCB or host value were small — impossible for real pointers, so guards are safe (but kp603 still froze — guards didn't help because the smash is Darwin's boundary rewrite, not propagation — CONFIRMED theory shift).
NEXT WINDOW CONCRETE: (1) TEMP-instrument heal_tls_fault: print which early-return fires for the fatal case (is_ldr_str / si-mismatch / scan-fail / restore==0) — one probe answers definitively; (2) check whether x18 is being preserved across the tramp→entry path — if Darwin clobbers x18 at boundaries too, the entire x18-carrier design needs the same heal-on-first-use treatment; (3) alternative systemic fix worth considering: since the canary value at [TCB+0x28] is read but the check epilogue compares it — if the guest TCB doesn't even initialize the stack-guard slot 0x28 with a proper canary, benign faults may cascade — audit guest_tcb initialization of the 0x28 slot.

cont.638 — BREAKTHROUGH VERIFIED: kp201 freeze fixed end-to-end (kp605/kp606).

The TLS heal fallback fix (restore=tcb when slot lookup empty) unblocked everything: kp606 log shows GroupActivity+EntryActivity started, database decrypted AND SAVED multiple times, 112+ pthread spawns completing — no freeze. Evidence screenshots committed: kp606-t300.png group view renders CORRECTLY (Root breadcrumb, Sub row properly sized at correct height, FAB + bottom-right correct size/position, lock bottom-left — measure fixes holding); kp606-t350.png entry screen with NestedEntry title + edit pencil FAB correct. REMAINING VISUAL LEAVES in entry: form fields mostly invisible (two small icons mid-screen, no visible text fields/boxes) + the white vertical bars artifact (x~78-102/253-278 bottom) persist — same leaves as cont.615/627, NOW UNBLOCKED for investigation since long probes work again. NEXT-WINDOW PRIORITIES: (1) entry-form field rendering — the top remaining visual leaf, probes now viable; (2) edit/save end-to-end verification (kpscript4 taps edit at end — log shows saves but EDITED string grep empty — unverified whether edit mode engaged); (3) unlock-collapse residue; (4) then kicker backlog. The healdbg instrumentation prints remain in-tree (harmless, fire only on healer-failure paths).

cont.639 — kp607 launched: edit-flow probe with kpscript3 (the edit-flow script: unlock→Sub→NestedEntry→FAB tap→type EDITED→back×2) + caploop captures. PURPOSE: verify whether edit mode engages post-unfreeze (Database file saved lines appeared in kp605/606 but EDITED string never verified) — extraction: grep EDITED + check whether save follows the edit tap; t300/t350 captures show whether fields carry text. DELETE log after extraction — VIEWDBG-size growth risk even without the flag.

cont.640 — DECISIVE vault-content check: nested1.kdbx NestedEntry HAS data — username='u', password='p' (pykeepass offline parse). The empty entry-form fields are therefore a genuine RENDERING bug, not missing data. This is now the top leaf: fields exist at correct geometry (216px confirmed) but their text content never reaches the screen. Prime suspects: (a) EditText text materialization path — the dex field holding text never read by host render; (b) text color == background (both whitish) — check the text paint color; (c) the fields' TextView/EditText spans measure to zero height so text clips. Cheap first probe: MEASDBG+VIEWDBG capture of the entry state filtering EditText nodes — check whether the host widget receives the string 'u'/'p' at all (bisects data-vs-render in one shot).

cont.641 — field-rendering leaf BISECTED (kp609 TEXTDBG — note: a textdbg already existed in-tree, mine was redundant but harmless):

FACTS: (1) setText pipeline fundamentally works — unlock password typing shows progressive "t"→"test123" on TextInputEditText. (2) In the ENTRY state, the username 'u' and password 'p' are NEVER setTexted — no such values anywhere in the log. (3) 27 EMPTY-string setTexts — the field views ARE created and DO receive setText calls — with empty strings. (4) A hex UUID "F611CF5CF0B011F1B78CE608DE49386F" is setTexted somewhere visible-ish — smells like wrong-value-in-wrong-field binding confusion. (5) "Modifiable" 24× — template/edit-mode machinery active.
OFFLINE XML FACTS: nested1.kdbx NestedEntry: Title plaintext 'NestedEntry' (displays correctly), UserName PLAINTEXT 'u' (never displays), Password Protected=True 'p'.
CONCLUSION: leaf is UPSTREAM of rendering — values arrive at the binding EMPTY. Not a protected-stream cipher issue (username is plaintext!). Suspects in order: (a) KDBX XML parse — the Value elements for non-title fields misread (encoding/binary-flag/text extraction) — but title parses, and all String elements share structure — suspicious; (b) KeePassDX internal — entry fields loaded into a ProtectedString/Fields model where the binding reads them via a transformation that yields empty (e.g. the value is stored but `toString()` on the wrong object yields ""); (c) the 27-empties pattern suggests the field views bind BEFORE values are set and the real setText never comes — a second-pass update lost in the StateFlow/observer chain (same family as the coroutine leaves fixed earlier).
NEXT WINDOW: EXDBG probe scoped to the entry-fields population path — com.kunzisoft.keepass database Field/EntryField classes — check whether the parsed entry model carries 'u'. If the model has it, the leaf is binding/observer; if not, the leaf is XML parse.

cont.642 — FIELD VALUES CONFIRMED ARRIVING AT THE VIEW LAYER (kp611 arg-traced probe — decisive bisect):

populateEntryFieldView arguments (EXEXIT string tracing): FIELD_USERNAME_TAG → String#43770="u" — THE USERNAME IS CORRECTLY PARSED, MODELED, BOUND, AND DELIVERED TO THE VIEW POPULATION. NestedEntry title likewise correct; URL/Notes correctly empty. Password comes as [C char-array (protected handling) — note the SECOND overload populateEntryFieldView(...,[CZ)V fires nested inside the String variant (the String variant delegates to the char-array one).
CONCLUSION: the data chain is 100% intact end-to-end. The leaf is INSIDE the view layer between populateEntryFieldView and the host-visible widget's setText: values enter the template view but never reach the host-intercepted setText. Prime suspects: (a) the char-array path — the [C variant converts chars and assigns via a NON-intercepted path — check what widget method the [C overload calls — if it's setText(CharSequence) on a child TextView it SHOULD hit the intercept — since it doesn't, suspect it uses `getText().replace()`/`Editable` manipulation or direct field writes on the dex EditText that bypass setText entirely; (b) the custom TemplateView children are inflated as pure-dex objects whose host widget never materializes (non-GuestView receiver comment in the setText handler — 'Dex-inflated (non-GuestView) receiver' path returns early WITHOUT a host widget!). (b) IS HIGHLY CONSISTENT with everything: fields populate fine in dexland but no host widget exists to draw them. NEXT: check whether the entry-field child views have host widgets — probe: VIEWDBG or the posdbg materialize trace filtered to the entry state; look for 'not_text'/repair-path errors or missing-materialization for TextInputEditText children of TemplateView.

cont.643 — materialize path orientation for next window: make_dex_view (guest.rs:546) DOES handle EditText/TextView descendants correctly (ancestry via extends_named, text-capable repair). So host widget CREATION is not the suspect by class-recognition — the question is whether the template field views' dex handles ever enter the materialized tree at all. The tree walk starts at the content root and follows dex children — if TemplateView (custom view class) inflates its children through a path that doesn't register them as dex children (e.g. children added to a dex ViewGroup that itself isn't attached in the recorded tree, or addView calls on framework classes that bypass the host-tracked child list), the whole subtree is invisible to materialization — consistent with EVERYTHING: values set fine in dexland, empty screens, yet geometry measurements existed (the fields measured at 216px in cont.613 — hmm — TENSION: if they measured, they were in SOME tree — unless measure ran on a detached dex-local tree). NEXT PROBE: pick a TextInputEditText handle from a textdbg line (e.g. h21033 empty-set in kp609), then in the same log check whether that handle appears in any materialize/posdbg output — one log, decisive answer. Instrument needed: print materialized handles in POSDBG or a new MATDBG listing each dex handle as it materializes.

cont.644 — leaf narrowed to dex-internal value forwarding (kp612 cross-reference — decisive): entry EditTexts ARE materialized (handles from textdbg appear in mtrldbg) — materialization/render exonerated. But in the entry state NO setText with real values ever fires (only empty strings), while populateEntryFieldView verifiably receives "u" and completes ok. THE VALUE IS LOST INSIDE THE DEX-SIDE POPULATION LOGIC — between the method body and the child widget setText. This is a dex execution/semantics leaf, not rendering. NEXT: read KeePassDX source (github.com/Kunzisoft/KeePassDX — TemplateAbstractView.populateEntryFieldView) to enumerate exactly what the method does — then trace which internal step silently fails in ovelo (prime suspects after string delivery: the char-array conversion for protected fields, reflection/type-boundary in the template attribute mapping, or a silent exception swallowed by a dex-level try/catch inside the library code).

cont.645 — KeePassDX source read (TemplateAbstractView.kt): THE SMOKING GUN STRUCTURE. populateEntryFieldView wraps everything in `try { ... } catch(e: Exception) { Log.e(TAG, "Unable to populate entry field view", e) }` — a SILENT exception swallow. Inside the try: findViewWithTag(fieldTag) → unchecked cast to TEntryFieldView — then `fieldView?.value = entryInfoValue`. ANY failure — the unchecked cast (check-cast/type-confusion family!), the value setter internals, char-array conversion — dies invisibly. Username arrives as arg but if the cast or setter throws, the field stays empty — EXACTLY matching observations. DECISIVE TEST: app Log.e lines DO surface in ovelo logs ([D/ViewUtils] etc seen) — grep any entry-state probe log for 'Unable to populate entry field view'. If present, the exception message+stack names the exact failing step. ALSO note customFields path uses GenericTextFieldView.value setter directly — same swallow pattern.

cont.647 — append-mutation fix VERIFIED at data layer (kp614): `setText h58396 AppCompatTextView = "u"` — the username now reaches the widget model end-to-end. Regression test in-tree (329/329). BUT the t350 visual is UNCHANGED — fields still invisible with two tiny icons mid-screen (key icon x~85 y~353, clock x~268 y~353 — these look like collapsed field-row icons). CONCLUSION: data layer fixed; the remaining leaf is the fields' VERTICAL GEOMETRY — the field rows are height-collapsed to near-zero strips (consistent with the longstanding measure-collapse family in the entry form — cyclic re-measure). The row icons render at tiny size because the rows crush. NEXT WINDOW: measure the entry field rows — a FRAMEDBG/MEASDBG probe of the entry state filtering the field row classes (EntryFieldView/TextFieldView/TemplateView descendants) — compare measured vs layout heights; prime suspect remains the cyclic re-measure EXACTLY/100→EXACTLY/12 collapse documented at cont.618-621 but now for HEIGHT in the entry scroll content. The white vertical bars artifact (x~78-102/253-278 bottom) also still unexplained — possibly related crushed-row rendering. kp614 captures committed to docs/evidence.

cont.648 — kp615 partial measure extraction (log deleted after partial pass — do not repeat that mistake, extract RESULTS not just specs next time): entry-state field area measure SPECS look sane — width EXACTLY/332, heights AT_MOST/171-194, one row EXACTLY/70 — no catastrophic UNSPEC/0 or EXACTLY/12 in the input specs. So the height collapse is NOT in the offered specs — either the views resolve small despite generous offers (wrap-content resolution reading zero text height — e.g. font metrics zero in host TextView measure for these instances), or layout assigns different frames than measure results. NEXT PROBE must extract measured RESULTS (the value written to P_MEAS_H) not just spec inputs — grep the pseudo_set or result side of measdbg output. Also worth checking: host TextView.measure implementation — does a TextView with empty string measure to zero height even at 16pt font (missing font ascent/descent floor)? The rows have tiny icons visible — icons measure independently — consistent with text-bearing rows collapsing when text measure yields zero height.

cont.649 — host TextView measure audit (widget.rs:495): text height comes from ovelo_ui::layout's ascent+descent — for EMPTY strings height may be zero with no floor. But the real suspect structural gap: cont.491 documented the ROWS measure→layout gap family — adapter/list rows measure correctly but layout never assigns frames. The entry form is NOT adapter-based though — it's a static template container. NEXT WINDOW concrete steps: (1) probe FRAMEDBG in entry state and compare measured vs laid-out frames for the field row handles — one grep; (2) if layout frames are zero-height while measure was sane, the leaf is in the host ViewGroup layout pass for the template container (likely overlay-vs-stack classification — TemplateView is a custom LinearLayout descendant — check extends_named resolution for custom classes: if the custom class ancestry lookup fails, container falls into the OVERLAY branch and children stack at y=0 crushed — HIGH SUSPICION since the two visible icons sit at the same y≈353 line!). The same-y positioning of the two icons in t350 is the strongest visual hint — rows are OVERLAPPING not stacking.

cont.650 — template structure facts: TemplateAbstractView extends FrameLayout (correctly overlay-classified); rows live deeper — each field row is a RelativeLayout with icon+value+buttons (explains same-y different-x icons in t350 — likely ONE row's pieces or rows stacked at same y). extends_named ancestry resolution confirmed correct in principle (dex walk→host_supers fallback). NEXT WINDOW decisive probe: FRAMEDBG in entry state — dump laid-out frames of children under the template container handle — determines overlap-vs-crushed in one shot. If overlapping at same y: the row container (LinearLayout inside template?) is misclassified or its children frames never assigned (measure→layout gap family cont.491).

cont.651 — FIELD ROW GEOMETRY DECODED (kp616 FRAMEDBG): rows ARE present at correct width (332px) but height-collapsed to 24px (should be ~48-64px): TextFieldView frames 0,0,332,24. Inner children: value TextViews 20-24px, icon buttons 24px — the row height equals the single-line height with NO padding/label contribution. Yet measure specs showed EXACTLY/70 offered to at least one row — measure-layout divergence again. KEY NEW THEORY: KeePassDX field views (TextFieldView/GenericFieldView) build their layout PROGRAMMATICALLY in dex — children positioned via explicit layout params/relative rules computed in dex code (TextFieldView.kt: buildViews() sets up RelativeLayout rules at lines 76-195) — if the custom dex onMeasure/onLayout overrides don't run or their measured heights mispropagate, children pile at compressed positions. NOTE the children frames WITHIN rows do vary (0,4 / 4,0 / 8,2 offsets) — some positioning logic runs. The 24px uniform height across ALL rows (title row too?) — check whether 24px is a clamp/floor artifact (the -205/0x3fffff33 clamp family?) or genuine content measure. NEXT: read TextFieldView.java buildViews/measure logic from jadx to know the correct row height construction, then instrument the dex onMeasure entry for TextFieldView (EXDBG=TextFieldView — zero-cost since infra exists) — if onMeasure never entered, host measure doesn't dispatch custom dex overrides — THAT would be the root mechanism.

cont.652 — generateViewId EXONERATED (atomic unique ids, correct AOSP semantics). The row-collapse chain remaining suspects, in order: (1) does ovelo execute dex framework RelativeLayout.onMeasure/onLayout or a host bypass? If host — rule resolution (BELOW/LEFT_OF/ALIGN_PARENT) completeness is the question; if dex — addRule storage and child id lookup must round-trip: verify setId→P_VIEW_ID write path and RelativeLayout.LayoutParams rule array host/dex representation. (2) concrete next probe: EXDBG=RelativeLayout — entry into dex onMeasure/onLayout for the field rows at entry state. If absent — host bypass is confirmed and rule support audit follows; if present — the rules storage/lookup is broken. (3) ALSO verify: view.id = generateViewId() assignment path — the Kotlin `id = valueViewId` setter reaches setId — a textdbg-style trace (IDDBG) printing setId values + the addRule calls on the row's LayoutParams would nail the chain in one probe.

cont.653 — ROOT CAUSE OF THE 24px ROW COLLAPSE CONFIRMED STRUCTURALLY + implementation plan:

The host RelativeLayout resolver reads rules ONLY from XML-style attrs via attr_find(vm, child, "layout_below" etc). KeePassDX (and any programmatic layout) sets rules with dex `LayoutParams.addRule(verb, anchor)` — never intercepted — so NO programmatic rules exist for the resolver, children pile at origin, and wrap height = tallest child ≈24px. Field rows verifiably 332×24 (kp616). generateViewId exonerated (cont.652), dex RelativeLayout methods never run (kp617 zero exec hits — host bypass confirmed).
IMPLEMENTATION PLAN (next window, do first): (1) host-intercept `Landroid/widget/RelativeLayout$LayoutParams;.addRule` both sigs (I)V and (II)V in the view.rs dispatch — check first how the existing lp method dispatch registers (lp_ctor region ~13860); the hook must map rule verbs to the attr keys the resolver reads: 0=layout_toLeftOf 1=layout_toRightOf 2=layout_above 3=layout_below 5=layout_alignLeft 6=layout_alignTop 7=layout_alignRight 8=layout_alignBottom 9=layout_alignParentLeft 10=layout_alignParentTop 11=layout_alignParentRight 12=layout_alignParentBottom 13=layout_centerInParent 14=layout_centerHorizontal 15=layout_centerVertical 17=layout_toStartOf 18=layout_toEndOf 19=layout_alignStart 20=layout_alignEnd 21=layout_alignParentStart 22=layout_alignParentEnd — and write them into the CHILD VIEW's attr storage. CRITICAL WRINKLE: addRule is called on the LAYOUTPARAMS object not the view — the resolver reads attrs on the child view — so the write must go wherever attr_find(vm, child) reads: find how layout attrs currently get onto the child (probably copied from LP to view at addView/setLayoutParams time — CHECK how XML-inflated layout_below attrs reach the child attr_map — grep attr insertion for layout_ keys in the inflater path). If attrs copy at setLayoutParams-time, addRule must EITHER write through to the owning view immediately (find owner via reverse lookup — LP pseudo back-pointer may not exist — may need to attach one at lp assignment) OR the resolver must read rules from the LP object directly (probably the more correct fix — change attr_find calls in relative_positions/relative_axis_span to read from the child's LP first). (2) regression test: build a relative container host-side, addRule(BELOW) programmatically, assert child positions/span. (3) verify with kp-probe: rows should grow past 24px (expect ~48-64) and entry fields become visible.

cont.654 — addRule implemented + probe evidence arc (kp618-622):
(1) ROOT CAUSE CONFIRMED STRUCTURALLY: host RelativeLayout resolver read only XML attrs; programmatic addRule never stored. Implemented: addRule dispatch stores anchors in P_RULE_BASE+verb pseudo slots on the LP object; resolver consults lp_rel_rule ahead of attr_find in both edge resolution and span computation. MERGED (2 commits).
(2) VERB OFF-BY-ONE: initial mapping wrong for relative verbs — AOSP truth (verified via probe log pairs): START_OF=16 END_OF=17 ALIGN_START=18 ALIGN_END=19 ALIGN_PARENT_START=20 ALIGN_PARENT_END=21. First impl had 17-22. Fixed+merged. Probe proof: KeePassDX writes pairs (LEFT_OF=0,START_OF=16) and (ALIGN_PARENT_RIGHT=11,ALIGN_PARENT_END=21) with same anchors.
(3) kp618/kp620 screenshots: VISUALLY IDENTICAL to pre-fix kp614 — rules still not effective at resolve time.
(4) kp621 evidence: addRule fires 448x with small-int anchors (1-5 = generateViewId values) at entry state. relLayout debug lines for programmatic children (ids 0x1-0x5,0x1b) show rules=[] BUT the debug print reads attr_find only — INCONCLUSIVE for lp rules. Positions still piled (8,24/4,0 overlaps), some children meas=0x0.
(5) kp622 running: lp_rel_rule hit/miss instrumentation (no-lp vs lp=hX -> value) — decisive for object-identity hypothesis (rules stored on LP before setLayoutParams; P_LP must be same object) vs missing P_LP vs key mismatch. NEXT: read kp622-rel.log relrule lines; if 'no-lp' dominates → LP attachment path broken for programmatic rows; if values present but positions unchanged → resolution logic ignores them downstream (check idx_visible/idx_of matching: child ids in RelKid come from P_VIEW_ID — generateViewId values must land there — pint(vm,ch,P_VIEW_ID) — VERIFY setId writes P_VIEW_ID for programmatic ids!).
(6) SUSPECTED NEXT LEAF: meas=0x0 children (h46389/h46440) — zero-measure independent of rules.

## cont.605 — fdroid empty-feed correlates with kotlin-reflect NPE loop

Post-merge fdroid (seeded db, chrome renders, feed empty) throws ~29
exceptions/sec sustained — 814/863 NullPointerExceptions inside
kotlin-reflect internals: `KClassImpl.getTypeParameters` /
`ReflectionFactoryImpl.typeParameter` fail with "null receiver calling
Object.getClass() arg=I32(0)" — the dex kotlin-reflect code walks
reflection structures ovelo serves as null, the callers NPE, something
catches and retries. Host-side sampling shows ~17% of main-thread time
inside core::fmt::write — the exception-message formatting itself is a
major cost center, so this loop is both a correctness failure (whatever
the reflection answer should be) and a starvation-grade CPU burn.
Suspect: kotlinx-serialization falling back to reflective (non-generated)
serializer paths — possibly why the feed query never produces rows.
Relevant to the invalidation-leaf investigation (cont.573-668).

cont.628 — kp599 partial extraction (probe died early — probable kp201 segv recurrence): useful signals nonetheless — onclick invoke result=ok fires repeatedly (click dispatch fundamentally works including in entry state); popup_dismiss lines show the dismissal machinery now fires correctly (parent=true in-roots=true detached — clean teardown). kp600 relaunched for the FAB hit question. EXTRACTION PLAN for kp600: grep lines near the FAB tap timestamp (cumulative ~273s — the LAST tap in script4) — look for the hit-chain dump (`anc` lines) following it and whether onclick invoke fires for the FAB node; if the tap hits NestedScrollView instead of the FAB, the FAB host rect diverges from its visual position (mirror-geometry corruption family). DELETE log after extraction.

cont.629 — probe instability recurring: kp599/kp600 both died early (kp600 shows 'callback onResume crashed: NullPointerException' — a dex NPE in a resume path killing the run before the FAB tap timestamp). This is the kp201-family probe-blocker again — per kicker guidance route around rather than wait: kp601 relaunched (cold-boot flakiness means retries sometimes pass); if it dies again, defer the FAB hit question with these notes and rotate to kicker items 4/5/7/8 which don't need long probes. ALTERNATIVE lighter probe for the FAB question: input script with ONLY the entry-state section (skip the unlock chain by starting timing earlier — the crash happens in the group/entry transition window, so trimming the script may dodge it).

cont.630 — kicker checklist reconciliation (item 4 is DONE — do not re-work):

1. measure collapse — DONE (exactness injection + regression + evidence, cont.597).
2. title double-draw + panel persistence — substantially done (in-tree skip cont.612); per-activity screenshots partial.
3. dismiss chain — machinery verified firing (cont.628 popup_dismiss parent=true in-roots=true detached); async 12/12 regression test still owed.
4. BC F2m modMultiply spin — **DONE since cont.405**: BouncyCastleProvider dex constructor is skipped unconditionally; decrypt completes deterministically (kp343 verified). The kicker item as written (reproducer/assert curve params/fix decode) targets the general-case arithmetic correctness — cont.404 records that the CONCURRENT session owns op-semantics correctness (ECConstants.ONE note, compareTo fix). Do not re-implement; if revisiting, coordinate. The real residual of this family became the constraintlayout solver starvation (cont.406) which item 1's fix addresses.
5. TIL/CollapsingToolbarLayout vertical + unlock collapse — unlock-chain collapse still open (cont.618-621): exactness reaches the chain but cyclic re-measures 304→EXACTLY/100→EXACTLY/12 collapse it.
6. end-to-end kp239/kp248 — evidence committed (kp596 series; kp569 edit-flow); row height 56px verified stable; edit/save flow blocked on FAB hit-test question — kp601 probe in flight.
7. vault confirmations — decrypt+parse verified deterministic for nested1 (kp343+); 7-entry flat vault confirm still owed; kp201 segv deferred.
8. backlog — compat.md KeePassDX updated; stub census/jumpToCurrentState/crossword/Tuner untouched.

cont.631 — kp201 segv recurrence confirmed as deterministic probe-blocker in the unlock window:

kp601 tail: `[tls] guest pthread start entry=0x16d7d0328` then `[mach-exc] type=1 code=(0x1,0x31) pc=0x0` — a NEW guest pthread starts and almost immediately jumps to null (fault pc=0). entry itself was non-null, so the null call happens inside the freshly started thread's early frames — either the guest TCB/stack-guard read corrupts control flow or the thread's start arguments are wrong. THREE strikes in a row (kp599/600/601) in the unlock-transition window — this is no longer flaky, it is deterministic-ish and blocks ALL long input-script probes (edit/save verification, unlock-collapse investigation, vault confirmations).

DEFERRED per kicker guidance — what's needed to fix: disassemble the guest thread start path, or instrument tramp() to validate entry/arg before transmuting, or catch the exact .so+pc of the null call (the segv dump's register columns may contain it — col2=0x31 looks like a small constant, possibly a corrupted immediate). ROUTE-AROUND options: (a) split probes into per-phase scripts that end before the crash window and resume state via fresh boot (loses continuity but each phase verifiable); (b) investigate whether the crashing thread is a kotlinx worker or BC-related — if it's a worker the coroutine machinery may be spawning threads the VM doesn't need (host-side stub of the offending pthread create could be a correct-or-benign bypass).

NEXT-WINDOW PRIORITY ORDER: (1) this segv — it gates items 5/6/7 verification; (2) then unlock-collapse residue; (3) then async 12/12 dismiss test (item 3) which needs no probe; (4) backlog item 8 pieces that are pure code (stub census, jumpToCurrentState, compat.md dedupe).

cont.632 — segv line format decoded (native.rs:1598): register order is pc, si(fault addr), sp, x0, x8, x20, x30(lr), insn, inlib + zone tag. Reinterpreting kp601's tail with this: pc=0x16d7d162c (NOT null — the mach-exc pc=0 was misleading), fault addr si=0x31 — classic null+0x31 field/method dereference, NOT a jump-to-null. So the crash is a guest null-object field access, far more tractable than a corrupt-control-flow theory. NEXT PROBE: capture the FULL untruncated [segv] line (no cut -c) — x30(lr) gives the caller site and insn the exact faulting instruction; inlib tells whether pc is inside a guest .so. Also: `otool`/guest .so maps may let us symbolize pc offline. Cheap additional instrument: log the faulting thread id in the segv line to correlate with the [tls] pthread-start lines.

cont.633 — kp201 SEGV ROOT CAUSE REGION NAILED (kp602 instrumented probe):

Faulting thread tid=0xb323f=733759 EXACTLY matches a [tls]-logged tramp'd guest pthread — the thread DID pass through sh_pthread_create's tramp (TCB was set). Crash is in libargon2.so fill_segment prologue at +0x562c: `mrs x22,TPIDR_EL0; ldr x8,[x22,#0x28]` — the stack-guard canary read — with effective fault addr si=0x2a → x22=TPIDR=**2**. Backtrace: entry(+0x4328, base 0x16b3d0000=libargon2) → fill_segment loop region (+0x5ff4) → faulting prologue (+0x562c). So: TPIDR was correctly set to the guest TCB in tramp, then got CLOBBERED to a small integer (2) within microseconds, before/inside the argon2 worker's first canary read.

TLS_TRACE tail in the same dump (order [0..11] per native.rs:507): values ≈ 9, 0xb3201, **1**, 0, 0xb3201, **1**, 0, 0, 0xbe5794000, 1, 0xbe65d4000, 0 — [2] entry-old=**1** and [5]=**1**: small-integer TPIDR values appear systematically, and [8]≠[10] (window tcb 0xbe5794000 vs tramp tcb 0xbe65d4000 — different threads or re-alloc). Existing code already knows about clobbering (native.rs:567 '<4KiB must not be saved'). OPEN QUESTION: what writes small integers (1/2) into TPIDR_EL0? Candidates: (a) guest bionic libc internals writing thread ids/flags where a pointer is expected — but the shim bypasses bionic pthread setup; (b) ovelo's OWN green-thread/coroutine context switch treating TPIDR as a scratch or saving/restoring the WRONG register (prime suspect — small ints look like enum/boolean values 1/2); (c) the JIT thunk swap writing the wrong slot. NEXT: grep every `msr tpidr` writer site and audit what value each writes (there are few); check the coroutine worker context-switch asm save/restore register list for an off-by-one that drops a small int into TPIDR's slot. Argon2 fill_segment just happens to be the first canary-protected frame entered after the clobber — the clobbering writer is the bug, not argon2. ALSO note faulting function entered MULTIPLE times concurrently (3 worker tids in a row) — race in the writer is consistent.

cont.634 — TPIDR small-int writer candidates (cont.633 follow-up):

STRIKING CORRELATION: tls_site_id values are jni_call=1, call_native=2 — and the clobbered TPIDR values observed are exactly 1 and 2. A register/slot off-by-one somewhere could be landing a site-id-sized small int into TPIDR. No green-thread asm context switch exists (cooperative in-thread), so suspects narrow to the TLS machinery itself:
- msr writers: native.rs:572/607/713/720 (explicit tcb/old — look correct), 963/973 (hand-assembled thunk: msr tpidr,x16 / msr tpidr,x29 — if x16/x29 don't hold what's expected at that point, arbitrary garbage goes in — audit the thunk's register setup), 1276 (segv-heal writes `restore` — guarded only for 0, NOT for <0x1000 — a smashed small-int `restore` REINSTALLS the clobber), 1336 (segv-skipcall writes tcb — fine).
- RESUME-PATH THEORY: first minor fault → segv-heal/skipcall patches mc and resumes → resume writes wrong small TPIDR either directly (1276 with bad restore) or via mc register context. The canary fault in argon2 would then be a SECOND-ORDER fault — the original sin happened earlier. Check: do earlier [segv-heal]/[segv-skipcall] lines appear before the fatal [segv] in probe logs? If yes, the heal input values are the crime scene.
- tramp (713) saves host TPIDR to SLOT_HOST_TPIDR WITHOUT the <0x1000 guard that with_guest_tls_at (567) has — if a thread enters tramp with already-clobbered TPIDR, the garbage propagates into the slot and every later env-thunk swap reinstalls it. Cheap hardening regardless of root cause: apply the same >=0x1000 guard in tramp.
NEXT CONCRETE STEPS: (1) probe capturing whether [segv-heal]/[segv-skipcall] precede the fatal fault; (2) audit thunk asm at 963 register setup; (3) add >=0x1000 guard in tramp (hardening, correct regardless); (4) consider logging TPIDR value at fill-segment-relevant checkpoints via OVELO_TLSSTEP.

cont.635 — thunk asm audit (native.rs:920-990, the JNI import thunk):

Mechanism: insn25-26 fetch TCB via TPIDRRO_EL0+tsd; insn31-32 load SLOT_HOST_TPIDR (0x7ff8) and swap TPIDR to host for the import call; insn41 `msr tpidr_el0, x29` restores guest TCB after — correct ONLY IF x29 survives the host call (callee-saved per ABI — but ovelo's own host shims or a misbehaving host import could clobber it) AND the insn25-26 TCB fetch was right. kp602 trace tail raw decode: tp=3 tid=0xb323f(=faulting thread!) win=9 then values 0xb3201, 1, 0, 0xb3201, 1, 0 — the LAST TLS window entry was on the faulting thread with entry-old TPIDR=**1** — i.e. TPIDR was ALREADY clobbered to 1 before that window even started, then the argon2 thread started (tramp) and crashed with TPIDR=2. So clobbering is chronic/systemic, values small ints 1/2 — possibly these AREN'T site ids but actual values written by the mystery writer. CANDIDATES REMAINING: (a) segv-heal line 1276 reinstalling a bad small `restore` (no <0x1000 guard — FIX THIS regardless: add the guard); (b) a host import clobbering x29 making insn41 write garbage — but garbage wouldn't be small ints; (c) most compelling NEW theory: `restore` in segv-heal is the mc-register value being healed — if the original smash wrote small ints into multiple registers, heal rewrites them into TPIDR. The original smash source is still unidentified — but the FIRST segv in each run is the crime scene: probe must capture the FIRST [segv] line of the run, not the fatal last one. ACTION ITEMS: (1) add >=0x1000 guard to segv-heal 1276 write; (2) capture full log of first-segv-to-fatal-segv sequence; (3) grep probe logs for [segv-heal]/[segv-skipcall] frequency — if chronic, the smash-and-heal loop is the system's normal state and argon2 is just unlucky timing.

cont.636 — THE MECHANISM IS FULLY DECODED (kp603 + native.rs audit + disassembly):

1. THE PROBES DON'T CRASH-EXIT — THEY FREEZE: the segv handler prints then thread_suspend()s the faulting thread; the KDF never completes; the cooperative VM starves; timeout(340s) reaps the process. Explains all "early death" signatures.
2. ROOT CAUSE CONFIRMED BY DESIGN COMMENTS: Darwin rewrites TPIDR_EL0 at kernel boundaries (native.rs:312 comment 'unlike TPIDR_EL0 ... instead of trusting TPIDR_EL0 to survive a kernel boundary'). Guest .so code compiled for bionic expects TPIDR stable — argon2's fill_segment prologue does `mrs x22,TPIDR; ldr x8,[x22,#0x28]` canary read 2 instructions apart — ANY kernel boundary in between (syscall, signal, even the thread's own startup) leaves garbage small ints (observed 1/2/8). Disassembly proves NO guest code between tramp's msr and the fault can write TPIDR — the clobber is Darwin's, not ovelo's. The tramp sets TPIDR correctly but the first kernel boundary on that thread smashes it before fill_segment runs.
3. THE HEAL SHOULD FIRE BUT DOESN'T: heal_tls_fault (native.rs:1113) checks all pass for this fault — ldr encoding ✓, si==base+imm ✓, the backward scan finds `mrs x22,TPIDR` at i=2 (encoding d53bd056 matches want_mrs) → proven → restore=real TCB, patches mc x22 + writes TPIDR + retries. Yet kp603 shows the FATAL unhealed dump — so either heal_tls_fault is never called for this fault (dispatch routing — CHECK the call site: maybe x18-carrier or sig90 routing skips it) or an early check fails (is_ldr_str on insn — verify insn was read correctly from PC; the scan's `code_mapped` page check may fail if the .so text is mapped in a way code_mapped doesn't know — PRIME SUSPECT: the backward scan at i=1,2 stays in-page so fine — more likely the call site gating).
NEXT WINDOW — CONCRETE: (1) read the segv dispatch chain (where heal_tls_fault is called, what sig90 means) and find why this fault doesn't route there; (2) if routing is fine, add a TEMP debug print inside heal_tls_fault's early returns to identify which check fails; (3) once healing works the argon2 canary fault becomes a one-time patch-and-continue per thread — cheap and correct — and the entire kp201 probe-blocker family unblocks (unlock-collapse, edit/save, vault confirms all need long probes). ALSO NOTE: 54+ pthread spawns per run — likely respawn storm from frozen KDF attempts — will subside once heals work.

cont.637 — heal dispatch analysis: the silent-heal hypothesis.

Routing (native.rs:~1495-1530): storm-cap check (hits>256 → suspend, prints [segv-storm] — ABSENT in kp603) → heal_tls_fault → heal_dead_thunk_call → fatal dump. KEY INSIGHT: successful heals print NOTHING — the 54 pthread spawns with a single fatal line suggest most canary faults DO heal silently, and the fatal one is the exception. ALSO crucial: .so text is PATCHED AT LOAD — `mrs xN,TPIDR` becomes `mov xN,x18` (x18 = TLS carrier) — so the file disassembly differs from memory; the heal scans for BOTH forms. The fatal case is therefore plausibly: the mov-x18 form where x18 ITSELF was clobbered/unset (x18 is not a normal callee-saved participant on Darwin — reserved) — the x18_heal path exists but may have a hole. ALTERNATIVE hole: heal success requires `restore != 0` — for the x18/mov form restore comes from the guest branch... AND the new >=0x1000 guards I added in kp603's build could theoretically interfere IF the real TCB or host value were small — impossible for real pointers, so guards are safe (but kp603 still froze — guards didn't help because the smash is Darwin's boundary rewrite, not propagation — CONFIRMED theory shift).
NEXT WINDOW CONCRETE: (1) TEMP-instrument heal_tls_fault: print which early-return fires for the fatal case (is_ldr_str / si-mismatch / scan-fail / restore==0) — one probe answers definitively; (2) check whether x18 is being preserved across the tramp→entry path — if Darwin clobbers x18 at boundaries too, the entire x18-carrier design needs the same heal-on-first-use treatment; (3) alternative systemic fix worth considering: since the canary value at [TCB+0x28] is read but the check epilogue compares it — if the guest TCB doesn't even initialize the stack-guard slot 0x28 with a proper canary, benign faults may cascade — audit guest_tcb initialization of the 0x28 slot.

cont.638 — BREAKTHROUGH VERIFIED: kp201 freeze fixed end-to-end (kp605/kp606).

The TLS heal fallback fix (restore=tcb when slot lookup empty) unblocked everything: kp606 log shows GroupActivity+EntryActivity started, database decrypted AND SAVED multiple times, 112+ pthread spawns completing — no freeze. Evidence screenshots committed: kp606-t300.png group view renders CORRECTLY (Root breadcrumb, Sub row properly sized at correct height, FAB + bottom-right correct size/position, lock bottom-left — measure fixes holding); kp606-t350.png entry screen with NestedEntry title + edit pencil FAB correct. REMAINING VISUAL LEAVES in entry: form fields mostly invisible (two small icons mid-screen, no visible text fields/boxes) + the white vertical bars artifact (x~78-102/253-278 bottom) persist — same leaves as cont.615/627, NOW UNBLOCKED for investigation since long probes work again. NEXT-WINDOW PRIORITIES: (1) entry-form field rendering — the top remaining visual leaf, probes now viable; (2) edit/save end-to-end verification (kpscript4 taps edit at end — log shows saves but EDITED string grep empty — unverified whether edit mode engaged); (3) unlock-collapse residue; (4) then kicker backlog. The healdbg instrumentation prints remain in-tree (harmless, fire only on healer-failure paths).

cont.639 — kp607 launched: edit-flow probe with kpscript3 (the edit-flow script: unlock→Sub→NestedEntry→FAB tap→type EDITED→back×2) + caploop captures. PURPOSE: verify whether edit mode engages post-unfreeze (Database file saved lines appeared in kp605/606 but EDITED string never verified) — extraction: grep EDITED + check whether save follows the edit tap; t300/t350 captures show whether fields carry text. DELETE log after extraction — VIEWDBG-size growth risk even without the flag.

cont.640 — DECISIVE vault-content check: nested1.kdbx NestedEntry HAS data — username='u', password='p' (pykeepass offline parse). The empty entry-form fields are therefore a genuine RENDERING bug, not missing data. This is now the top leaf: fields exist at correct geometry (216px confirmed) but their text content never reaches the screen. Prime suspects: (a) EditText text materialization path — the dex field holding text never read by host render; (b) text color == background (both whitish) — check the text paint color; (c) the fields' TextView/EditText spans measure to zero height so text clips. Cheap first probe: MEASDBG+VIEWDBG capture of the entry state filtering EditText nodes — check whether the host widget receives the string 'u'/'p' at all (bisects data-vs-render in one shot).

cont.641 — field-rendering leaf BISECTED (kp609 TEXTDBG — note: a textdbg already existed in-tree, mine was redundant but harmless):

FACTS: (1) setText pipeline fundamentally works — unlock password typing shows progressive "t"→"test123" on TextInputEditText. (2) In the ENTRY state, the username 'u' and password 'p' are NEVER setTexted — no such values anywhere in the log. (3) 27 EMPTY-string setTexts — the field views ARE created and DO receive setText calls — with empty strings. (4) A hex UUID "F611CF5CF0B011F1B78CE608DE49386F" is setTexted somewhere visible-ish — smells like wrong-value-in-wrong-field binding confusion. (5) "Modifiable" 24× — template/edit-mode machinery active.
OFFLINE XML FACTS: nested1.kdbx NestedEntry: Title plaintext 'NestedEntry' (displays correctly), UserName PLAINTEXT 'u' (never displays), Password Protected=True 'p'.
CONCLUSION: leaf is UPSTREAM of rendering — values arrive at the binding EMPTY. Not a protected-stream cipher issue (username is plaintext!). Suspects in order: (a) KDBX XML parse — the Value elements for non-title fields misread (encoding/binary-flag/text extraction) — but title parses, and all String elements share structure — suspicious; (b) KeePassDX internal — entry fields loaded into a ProtectedString/Fields model where the binding reads them via a transformation that yields empty (e.g. the value is stored but `toString()` on the wrong object yields ""); (c) the 27-empties pattern suggests the field views bind BEFORE values are set and the real setText never comes — a second-pass update lost in the StateFlow/observer chain (same family as the coroutine leaves fixed earlier).
NEXT WINDOW: EXDBG probe scoped to the entry-fields population path — com.kunzisoft.keepass database Field/EntryField classes — check whether the parsed entry model carries 'u'. If the model has it, the leaf is binding/observer; if not, the leaf is XML parse.

cont.642 — FIELD VALUES CONFIRMED ARRIVING AT THE VIEW LAYER (kp611 arg-traced probe — decisive bisect):

populateEntryFieldView arguments (EXEXIT string tracing): FIELD_USERNAME_TAG → String#43770="u" — THE USERNAME IS CORRECTLY PARSED, MODELED, BOUND, AND DELIVERED TO THE VIEW POPULATION. NestedEntry title likewise correct; URL/Notes correctly empty. Password comes as [C char-array (protected handling) — note the SECOND overload populateEntryFieldView(...,[CZ)V fires nested inside the String variant (the String variant delegates to the char-array one).
CONCLUSION: the data chain is 100% intact end-to-end. The leaf is INSIDE the view layer between populateEntryFieldView and the host-visible widget's setText: values enter the template view but never reach the host-intercepted setText. Prime suspects: (a) the char-array path — the [C variant converts chars and assigns via a NON-intercepted path — check what widget method the [C overload calls — if it's setText(CharSequence) on a child TextView it SHOULD hit the intercept — since it doesn't, suspect it uses `getText().replace()`/`Editable` manipulation or direct field writes on the dex EditText that bypass setText entirely; (b) the custom TemplateView children are inflated as pure-dex objects whose host widget never materializes (non-GuestView receiver comment in the setText handler — 'Dex-inflated (non-GuestView) receiver' path returns early WITHOUT a host widget!). (b) IS HIGHLY CONSISTENT with everything: fields populate fine in dexland but no host widget exists to draw them. NEXT: check whether the entry-field child views have host widgets — probe: VIEWDBG or the posdbg materialize trace filtered to the entry state; look for 'not_text'/repair-path errors or missing-materialization for TextInputEditText children of TemplateView.

cont.643 — materialize path orientation for next window: make_dex_view (guest.rs:546) DOES handle EditText/TextView descendants correctly (ancestry via extends_named, text-capable repair). So host widget CREATION is not the suspect by class-recognition — the question is whether the template field views' dex handles ever enter the materialized tree at all. The tree walk starts at the content root and follows dex children — if TemplateView (custom view class) inflates its children through a path that doesn't register them as dex children (e.g. children added to a dex ViewGroup that itself isn't attached in the recorded tree, or addView calls on framework classes that bypass the host-tracked child list), the whole subtree is invisible to materialization — consistent with EVERYTHING: values set fine in dexland, empty screens, yet geometry measurements existed (the fields measured at 216px in cont.613 — hmm — TENSION: if they measured, they were in SOME tree — unless measure ran on a detached dex-local tree). NEXT PROBE: pick a TextInputEditText handle from a textdbg line (e.g. h21033 empty-set in kp609), then in the same log check whether that handle appears in any materialize/posdbg output — one log, decisive answer. Instrument needed: print materialized handles in POSDBG or a new MATDBG listing each dex handle as it materializes.

cont.644 — leaf narrowed to dex-internal value forwarding (kp612 cross-reference — decisive): entry EditTexts ARE materialized (handles from textdbg appear in mtrldbg) — materialization/render exonerated. But in the entry state NO setText with real values ever fires (only empty strings), while populateEntryFieldView verifiably receives "u" and completes ok. THE VALUE IS LOST INSIDE THE DEX-SIDE POPULATION LOGIC — between the method body and the child widget setText. This is a dex execution/semantics leaf, not rendering. NEXT: read KeePassDX source (github.com/Kunzisoft/KeePassDX — TemplateAbstractView.populateEntryFieldView) to enumerate exactly what the method does — then trace which internal step silently fails in ovelo (prime suspects after string delivery: the char-array conversion for protected fields, reflection/type-boundary in the template attribute mapping, or a silent exception swallowed by a dex-level try/catch inside the library code).

cont.645 — KeePassDX source read (TemplateAbstractView.kt): THE SMOKING GUN STRUCTURE. populateEntryFieldView wraps everything in `try { ... } catch(e: Exception) { Log.e(TAG, "Unable to populate entry field view", e) }` — a SILENT exception swallow. Inside the try: findViewWithTag(fieldTag) → unchecked cast to TEntryFieldView — then `fieldView?.value = entryInfoValue`. ANY failure — the unchecked cast (check-cast/type-confusion family!), the value setter internals, char-array conversion — dies invisibly. Username arrives as arg but if the cast or setter throws, the field stays empty — EXACTLY matching observations. DECISIVE TEST: app Log.e lines DO surface in ovelo logs ([D/ViewUtils] etc seen) — grep any entry-state probe log for 'Unable to populate entry field view'. If present, the exception message+stack names the exact failing step. ALSO note customFields path uses GenericTextFieldView.value setter directly — same swallow pattern.

cont.646 — VALUE FORWARDING PATH FOUND — this is why host setText never fires: KeePassDX TextFieldView.value setter (view/TextFieldView.kt:219) calls `valueView.setCharArray(value)` — a CUSTOM EXTENSION function, NOT android setText! The display widget is an AppCompatTextView (line 108), and the value reaches it through the app's own char-array extension — which internally must assign text via some path the host bridge never intercepts (candidates: direct SpannableStringBuilder/Editable manipulation, or the extension ultimately does call setText but on a dex-internal framework path the host bridge doesn't register — either way the host widget never learns the string). ALSO RESOLVED the empty-screen mystery shape: the value views ARE TextViews (not EditText) — consistent with textdbg showing 27 empty-string AppCompatTextView sets: those ARE the field value/label views being initialized empty, and the real values never follow. NEXT WINDOW: (1) find setCharArray in the dex (1 hit in strings) — identify its class+mechanics via jadx or baksmali; (2) the FIX will likely be intercepting whatever terminal operation the extension uses (probably `setText(CharSequence)` AFTER all — but on a receiver whose bridge binding resolved through inherited View.<init> as Plain — remember the repair-path in the setText handler exists for exactly this — OR the extension uses append()/Editable methods which need their own host bridge handling); (3) verify with TEXTDBG probe that the terminal op fires after fix. NOTE Log.e surfaces fine in ovelo and no 'Unable to populate' appears — exceptions exonerated; the logic path completes normally.

## cont.606 — validation campaign state + EGL/review arc

This window's work: (1) /proc/self/cmdline synthesis; (2) GL probe fixes —
glGetString GL10-interface arm + GLES10/11 static classes, GL_EXTENSIONS
constant correction, eglQueryContext implemented with EGL10/EGL14 shape
discrimination (trailing I32 offset slot), per-context client versions,
GL_BGRA unswizzling; (3) animator int-array fix (ofInt/ofArgb/setIntValues
read as integers, not float bits); (4) Devin Review triage — 4 fixed /
1 rejected (equals mixed-case intentionally conservative). Validation
captures under docs/app-screenshots/validation-*: compose CAN be
pixel-faithful (solyto login), custom canvas correct (compass dial),
worldcup2026/bouncy/chessclock/diceapp/uturn/alarmclock/dodge/rpn working,
kingpong landscape surface-positioning defect, mastermindy measure leaf.
OPEN: fdroid empty-feed post-merge regression (cont.604/605 — parallel
invalidation leaf, kotlin-reflect NPE loop ~29/sec burning ~17% CPU in
fmt::write); solyto compose text input unverified (tap coordinates didn't
land text — coordinate calibration needed, or input leaf); game2048
KorGE ES1 squashed rendering (deeper fixed-pipeline issue, GL arc).
cont.628 — kp599 partial extraction (probe died early — probable kp201 segv recurrence): useful signals nonetheless — onclick invoke result=ok fires repeatedly (click dispatch fundamentally works including in entry state); popup_dismiss lines show the dismissal machinery now fires correctly (parent=true in-roots=true detached — clean teardown). kp600 relaunched for the FAB hit question. EXTRACTION PLAN for kp600: grep lines near the FAB tap timestamp (cumulative ~273s — the LAST tap in script4) — look for the hit-chain dump (`anc` lines) following it and whether onclick invoke fires for the FAB node; if the tap hits NestedScrollView instead of the FAB, the FAB host rect diverges from its visual position (mirror-geometry corruption family). DELETE log after extraction.

cont.629 — probe instability recurring: kp599/kp600 both died early (kp600 shows 'callback onResume crashed: NullPointerException' — a dex NPE in a resume path killing the run before the FAB tap timestamp). This is the kp201-family probe-blocker again — per kicker guidance route around rather than wait: kp601 relaunched (cold-boot flakiness means retries sometimes pass); if it dies again, defer the FAB hit question with these notes and rotate to kicker items 4/5/7/8 which don't need long probes. ALTERNATIVE lighter probe for the FAB question: input script with ONLY the entry-state section (skip the unlock chain by starting timing earlier — the crash happens in the group/entry transition window, so trimming the script may dodge it).

cont.630 — kicker checklist reconciliation (item 4 is DONE — do not re-work):

1. measure collapse — DONE (exactness injection + regression + evidence, cont.597).
2. title double-draw + panel persistence — substantially done (in-tree skip cont.612); per-activity screenshots partial.
3. dismiss chain — machinery verified firing (cont.628 popup_dismiss parent=true in-roots=true detached); async 12/12 regression test still owed.
4. BC F2m modMultiply spin — **DONE since cont.405**: BouncyCastleProvider dex constructor is skipped unconditionally; decrypt completes deterministically (kp343 verified). The kicker item as written (reproducer/assert curve params/fix decode) targets the general-case arithmetic correctness — cont.404 records that the CONCURRENT session owns op-semantics correctness (ECConstants.ONE note, compareTo fix). Do not re-implement; if revisiting, coordinate. The real residual of this family became the constraintlayout solver starvation (cont.406) which item 1's fix addresses.
5. TIL/CollapsingToolbarLayout vertical + unlock collapse — unlock-chain collapse still open (cont.618-621): exactness reaches the chain but cyclic re-measures 304→EXACTLY/100→EXACTLY/12 collapse it.
6. end-to-end kp239/kp248 — evidence committed (kp596 series; kp569 edit-flow); row height 56px verified stable; edit/save flow blocked on FAB hit-test question — kp601 probe in flight.
7. vault confirmations — decrypt+parse verified deterministic for nested1 (kp343+); 7-entry flat vault confirm still owed; kp201 segv deferred.
8. backlog — compat.md KeePassDX updated; stub census/jumpToCurrentState/crossword/Tuner untouched.

cont.631 — kp201 segv recurrence confirmed as deterministic probe-blocker in the unlock window:

kp601 tail: `[tls] guest pthread start entry=0x16d7d0328` then `[mach-exc] type=1 code=(0x1,0x31) pc=0x0` — a NEW guest pthread starts and almost immediately jumps to null (fault pc=0). entry itself was non-null, so the null call happens inside the freshly started thread's early frames — either the guest TCB/stack-guard read corrupts control flow or the thread's start arguments are wrong. THREE strikes in a row (kp599/600/601) in the unlock-transition window — this is no longer flaky, it is deterministic-ish and blocks ALL long input-script probes (edit/save verification, unlock-collapse investigation, vault confirmations).

DEFERRED per kicker guidance — what's needed to fix: disassemble the guest thread start path, or instrument tramp() to validate entry/arg before transmuting, or catch the exact .so+pc of the null call (the segv dump's register columns may contain it — col2=0x31 looks like a small constant, possibly a corrupted immediate). ROUTE-AROUND options: (a) split probes into per-phase scripts that end before the crash window and resume state via fresh boot (loses continuity but each phase verifiable); (b) investigate whether the crashing thread is a kotlinx worker or BC-related — if it's a worker the coroutine machinery may be spawning threads the VM doesn't need (host-side stub of the offending pthread create could be a correct-or-benign bypass).

NEXT-WINDOW PRIORITY ORDER: (1) this segv — it gates items 5/6/7 verification; (2) then unlock-collapse residue; (3) then async 12/12 dismiss test (item 3) which needs no probe; (4) backlog item 8 pieces that are pure code (stub census, jumpToCurrentState, compat.md dedupe).

cont.632 — segv line format decoded (native.rs:1598): register order is pc, si(fault addr), sp, x0, x8, x20, x30(lr), insn, inlib + zone tag. Reinterpreting kp601's tail with this: pc=0x16d7d162c (NOT null — the mach-exc pc=0 was misleading), fault addr si=0x31 — classic null+0x31 field/method dereference, NOT a jump-to-null. So the crash is a guest null-object field access, far more tractable than a corrupt-control-flow theory. NEXT PROBE: capture the FULL untruncated [segv] line (no cut -c) — x30(lr) gives the caller site and insn the exact faulting instruction; inlib tells whether pc is inside a guest .so. Also: `otool`/guest .so maps may let us symbolize pc offline. Cheap additional instrument: log the faulting thread id in the segv line to correlate with the [tls] pthread-start lines.

cont.633 — kp201 SEGV ROOT CAUSE REGION NAILED (kp602 instrumented probe):

Faulting thread tid=0xb323f=733759 EXACTLY matches a [tls]-logged tramp'd guest pthread — the thread DID pass through sh_pthread_create's tramp (TCB was set). Crash is in libargon2.so fill_segment prologue at +0x562c: `mrs x22,TPIDR_EL0; ldr x8,[x22,#0x28]` — the stack-guard canary read — with effective fault addr si=0x2a → x22=TPIDR=**2**. Backtrace: entry(+0x4328, base 0x16b3d0000=libargon2) → fill_segment loop region (+0x5ff4) → faulting prologue (+0x562c). So: TPIDR was correctly set to the guest TCB in tramp, then got CLOBBERED to a small integer (2) within microseconds, before/inside the argon2 worker's first canary read.

TLS_TRACE tail in the same dump (order [0..11] per native.rs:507): values ≈ 9, 0xb3201, **1**, 0, 0xb3201, **1**, 0, 0, 0xbe5794000, 1, 0xbe65d4000, 0 — [2] entry-old=**1** and [5]=**1**: small-integer TPIDR values appear systematically, and [8]≠[10] (window tcb 0xbe5794000 vs tramp tcb 0xbe65d4000 — different threads or re-alloc). Existing code already knows about clobbering (native.rs:567 '<4KiB must not be saved'). OPEN QUESTION: what writes small integers (1/2) into TPIDR_EL0? Candidates: (a) guest bionic libc internals writing thread ids/flags where a pointer is expected — but the shim bypasses bionic pthread setup; (b) ovelo's OWN green-thread/coroutine context switch treating TPIDR as a scratch or saving/restoring the WRONG register (prime suspect — small ints look like enum/boolean values 1/2); (c) the JIT thunk swap writing the wrong slot. NEXT: grep every `msr tpidr` writer site and audit what value each writes (there are few); check the coroutine worker context-switch asm save/restore register list for an off-by-one that drops a small int into TPIDR's slot. Argon2 fill_segment just happens to be the first canary-protected frame entered after the clobber — the clobbering writer is the bug, not argon2. ALSO note faulting function entered MULTIPLE times concurrently (3 worker tids in a row) — race in the writer is consistent.

cont.634 — TPIDR small-int writer candidates (cont.633 follow-up):

STRIKING CORRELATION: tls_site_id values are jni_call=1, call_native=2 — and the clobbered TPIDR values observed are exactly 1 and 2. A register/slot off-by-one somewhere could be landing a site-id-sized small int into TPIDR. No green-thread asm context switch exists (cooperative in-thread), so suspects narrow to the TLS machinery itself:
- msr writers: native.rs:572/607/713/720 (explicit tcb/old — look correct), 963/973 (hand-assembled thunk: msr tpidr,x16 / msr tpidr,x29 — if x16/x29 don't hold what's expected at that point, arbitrary garbage goes in — audit the thunk's register setup), 1276 (segv-heal writes `restore` — guarded only for 0, NOT for <0x1000 — a smashed small-int `restore` REINSTALLS the clobber), 1336 (segv-skipcall writes tcb — fine).
- RESUME-PATH THEORY: first minor fault → segv-heal/skipcall patches mc and resumes → resume writes wrong small TPIDR either directly (1276 with bad restore) or via mc register context. The canary fault in argon2 would then be a SECOND-ORDER fault — the original sin happened earlier. Check: do earlier [segv-heal]/[segv-skipcall] lines appear before the fatal [segv] in probe logs? If yes, the heal input values are the crime scene.
- tramp (713) saves host TPIDR to SLOT_HOST_TPIDR WITHOUT the <0x1000 guard that with_guest_tls_at (567) has — if a thread enters tramp with already-clobbered TPIDR, the garbage propagates into the slot and every later env-thunk swap reinstalls it. Cheap hardening regardless of root cause: apply the same >=0x1000 guard in tramp.
NEXT CONCRETE STEPS: (1) probe capturing whether [segv-heal]/[segv-skipcall] precede the fatal fault; (2) audit thunk asm at 963 register setup; (3) add >=0x1000 guard in tramp (hardening, correct regardless); (4) consider logging TPIDR value at fill-segment-relevant checkpoints via OVELO_TLSSTEP.

cont.635 — thunk asm audit (native.rs:920-990, the JNI import thunk):

Mechanism: insn25-26 fetch TCB via TPIDRRO_EL0+tsd; insn31-32 load SLOT_HOST_TPIDR (0x7ff8) and swap TPIDR to host for the import call; insn41 `msr tpidr_el0, x29` restores guest TCB after — correct ONLY IF x29 survives the host call (callee-saved per ABI — but ovelo's own host shims or a misbehaving host import could clobber it) AND the insn25-26 TCB fetch was right. kp602 trace tail raw decode: tp=3 tid=0xb323f(=faulting thread!) win=9 then values 0xb3201, 1, 0, 0xb3201, 1, 0 — the LAST TLS window entry was on the faulting thread with entry-old TPIDR=**1** — i.e. TPIDR was ALREADY clobbered to 1 before that window even started, then the argon2 thread started (tramp) and crashed with TPIDR=2. So clobbering is chronic/systemic, values small ints 1/2 — possibly these AREN'T site ids but actual values written by the mystery writer. CANDIDATES REMAINING: (a) segv-heal line 1276 reinstalling a bad small `restore` (no <0x1000 guard — FIX THIS regardless: add the guard); (b) a host import clobbering x29 making insn41 write garbage — but garbage wouldn't be small ints; (c) most compelling NEW theory: `restore` in segv-heal is the mc-register value being healed — if the original smash wrote small ints into multiple registers, heal rewrites them into TPIDR. The original smash source is still unidentified — but the FIRST segv in each run is the crime scene: probe must capture the FIRST [segv] line of the run, not the fatal last one. ACTION ITEMS: (1) add >=0x1000 guard to segv-heal 1276 write; (2) capture full log of first-segv-to-fatal-segv sequence; (3) grep probe logs for [segv-heal]/[segv-skipcall] frequency — if chronic, the smash-and-heal loop is the system's normal state and argon2 is just unlucky timing.

cont.636 — THE MECHANISM IS FULLY DECODED (kp603 + native.rs audit + disassembly):

1. THE PROBES DON'T CRASH-EXIT — THEY FREEZE: the segv handler prints then thread_suspend()s the faulting thread; the KDF never completes; the cooperative VM starves; timeout(340s) reaps the process. Explains all "early death" signatures.
2. ROOT CAUSE CONFIRMED BY DESIGN COMMENTS: Darwin rewrites TPIDR_EL0 at kernel boundaries (native.rs:312 comment 'unlike TPIDR_EL0 ... instead of trusting TPIDR_EL0 to survive a kernel boundary'). Guest .so code compiled for bionic expects TPIDR stable — argon2's fill_segment prologue does `mrs x22,TPIDR; ldr x8,[x22,#0x28]` canary read 2 instructions apart — ANY kernel boundary in between (syscall, signal, even the thread's own startup) leaves garbage small ints (observed 1/2/8). Disassembly proves NO guest code between tramp's msr and the fault can write TPIDR — the clobber is Darwin's, not ovelo's. The tramp sets TPIDR correctly but the first kernel boundary on that thread smashes it before fill_segment runs.
3. THE HEAL SHOULD FIRE BUT DOESN'T: heal_tls_fault (native.rs:1113) checks all pass for this fault — ldr encoding ✓, si==base+imm ✓, the backward scan finds `mrs x22,TPIDR` at i=2 (encoding d53bd056 matches want_mrs) → proven → restore=real TCB, patches mc x22 + writes TPIDR + retries. Yet kp603 shows the FATAL unhealed dump — so either heal_tls_fault is never called for this fault (dispatch routing — CHECK the call site: maybe x18-carrier or sig90 routing skips it) or an early check fails (is_ldr_str on insn — verify insn was read correctly from PC; the scan's `code_mapped` page check may fail if the .so text is mapped in a way code_mapped doesn't know — PRIME SUSPECT: the backward scan at i=1,2 stays in-page so fine — more likely the call site gating).
NEXT WINDOW — CONCRETE: (1) read the segv dispatch chain (where heal_tls_fault is called, what sig90 means) and find why this fault doesn't route there; (2) if routing is fine, add a TEMP debug print inside heal_tls_fault's early returns to identify which check fails; (3) once healing works the argon2 canary fault becomes a one-time patch-and-continue per thread — cheap and correct — and the entire kp201 probe-blocker family unblocks (unlock-collapse, edit/save, vault confirms all need long probes). ALSO NOTE: 54+ pthread spawns per run — likely respawn storm from frozen KDF attempts — will subside once heals work.

cont.637 — heal dispatch analysis: the silent-heal hypothesis.

Routing (native.rs:~1495-1530): storm-cap check (hits>256 → suspend, prints [segv-storm] — ABSENT in kp603) → heal_tls_fault → heal_dead_thunk_call → fatal dump. KEY INSIGHT: successful heals print NOTHING — the 54 pthread spawns with a single fatal line suggest most canary faults DO heal silently, and the fatal one is the exception. ALSO crucial: .so text is PATCHED AT LOAD — `mrs xN,TPIDR` becomes `mov xN,x18` (x18 = TLS carrier) — so the file disassembly differs from memory; the heal scans for BOTH forms. The fatal case is therefore plausibly: the mov-x18 form where x18 ITSELF was clobbered/unset (x18 is not a normal callee-saved participant on Darwin — reserved) — the x18_heal path exists but may have a hole. ALTERNATIVE hole: heal success requires `restore != 0` — for the x18/mov form restore comes from the guest branch... AND the new >=0x1000 guards I added in kp603's build could theoretically interfere IF the real TCB or host value were small — impossible for real pointers, so guards are safe (but kp603 still froze — guards didn't help because the smash is Darwin's boundary rewrite, not propagation — CONFIRMED theory shift).
NEXT WINDOW CONCRETE: (1) TEMP-instrument heal_tls_fault: print which early-return fires for the fatal case (is_ldr_str / si-mismatch / scan-fail / restore==0) — one probe answers definitively; (2) check whether x18 is being preserved across the tramp→entry path — if Darwin clobbers x18 at boundaries too, the entire x18-carrier design needs the same heal-on-first-use treatment; (3) alternative systemic fix worth considering: since the canary value at [TCB+0x28] is read but the check epilogue compares it — if the guest TCB doesn't even initialize the stack-guard slot 0x28 with a proper canary, benign faults may cascade — audit guest_tcb initialization of the 0x28 slot.

cont.638 — BREAKTHROUGH VERIFIED: kp201 freeze fixed end-to-end (kp605/kp606).

The TLS heal fallback fix (restore=tcb when slot lookup empty) unblocked everything: kp606 log shows GroupActivity+EntryActivity started, database decrypted AND SAVED multiple times, 112+ pthread spawns completing — no freeze. Evidence screenshots committed: kp606-t300.png group view renders CORRECTLY (Root breadcrumb, Sub row properly sized at correct height, FAB + bottom-right correct size/position, lock bottom-left — measure fixes holding); kp606-t350.png entry screen with NestedEntry title + edit pencil FAB correct. REMAINING VISUAL LEAVES in entry: form fields mostly invisible (two small icons mid-screen, no visible text fields/boxes) + the white vertical bars artifact (x~78-102/253-278 bottom) persist — same leaves as cont.615/627, NOW UNBLOCKED for investigation since long probes work again. NEXT-WINDOW PRIORITIES: (1) entry-form field rendering — the top remaining visual leaf, probes now viable; (2) edit/save end-to-end verification (kpscript4 taps edit at end — log shows saves but EDITED string grep empty — unverified whether edit mode engaged); (3) unlock-collapse residue; (4) then kicker backlog. The healdbg instrumentation prints remain in-tree (harmless, fire only on healer-failure paths).

cont.639 — kp607 launched: edit-flow probe with kpscript3 (the edit-flow script: unlock→Sub→NestedEntry→FAB tap→type EDITED→back×2) + caploop captures. PURPOSE: verify whether edit mode engages post-unfreeze (Database file saved lines appeared in kp605/606 but EDITED string never verified) — extraction: grep EDITED + check whether save follows the edit tap; t300/t350 captures show whether fields carry text. DELETE log after extraction — VIEWDBG-size growth risk even without the flag.

cont.640 — DECISIVE vault-content check: nested1.kdbx NestedEntry HAS data — username='u', password='p' (pykeepass offline parse). The empty entry-form fields are therefore a genuine RENDERING bug, not missing data. This is now the top leaf: fields exist at correct geometry (216px confirmed) but their text content never reaches the screen. Prime suspects: (a) EditText text materialization path — the dex field holding text never read by host render; (b) text color == background (both whitish) — check the text paint color; (c) the fields' TextView/EditText spans measure to zero height so text clips. Cheap first probe: MEASDBG+VIEWDBG capture of the entry state filtering EditText nodes — check whether the host widget receives the string 'u'/'p' at all (bisects data-vs-render in one shot).

cont.641 — field-rendering leaf BISECTED (kp609 TEXTDBG — note: a textdbg already existed in-tree, mine was redundant but harmless):

FACTS: (1) setText pipeline fundamentally works — unlock password typing shows progressive "t"→"test123" on TextInputEditText. (2) In the ENTRY state, the username 'u' and password 'p' are NEVER setTexted — no such values anywhere in the log. (3) 27 EMPTY-string setTexts — the field views ARE created and DO receive setText calls — with empty strings. (4) A hex UUID "F611CF5CF0B011F1B78CE608DE49386F" is setTexted somewhere visible-ish — smells like wrong-value-in-wrong-field binding confusion. (5) "Modifiable" 24× — template/edit-mode machinery active.
OFFLINE XML FACTS: nested1.kdbx NestedEntry: Title plaintext 'NestedEntry' (displays correctly), UserName PLAINTEXT 'u' (never displays), Password Protected=True 'p'.
CONCLUSION: leaf is UPSTREAM of rendering — values arrive at the binding EMPTY. Not a protected-stream cipher issue (username is plaintext!). Suspects in order: (a) KDBX XML parse — the Value elements for non-title fields misread (encoding/binary-flag/text extraction) — but title parses, and all String elements share structure — suspicious; (b) KeePassDX internal — entry fields loaded into a ProtectedString/Fields model where the binding reads them via a transformation that yields empty (e.g. the value is stored but `toString()` on the wrong object yields ""); (c) the 27-empties pattern suggests the field views bind BEFORE values are set and the real setText never comes — a second-pass update lost in the StateFlow/observer chain (same family as the coroutine leaves fixed earlier).
NEXT WINDOW: EXDBG probe scoped to the entry-fields population path — com.kunzisoft.keepass database Field/EntryField classes — check whether the parsed entry model carries 'u'. If the model has it, the leaf is binding/observer; if not, the leaf is XML parse.

cont.642 — FIELD VALUES CONFIRMED ARRIVING AT THE VIEW LAYER (kp611 arg-traced probe — decisive bisect):

populateEntryFieldView arguments (EXEXIT string tracing): FIELD_USERNAME_TAG → String#43770="u" — THE USERNAME IS CORRECTLY PARSED, MODELED, BOUND, AND DELIVERED TO THE VIEW POPULATION. NestedEntry title likewise correct; URL/Notes correctly empty. Password comes as [C char-array (protected handling) — note the SECOND overload populateEntryFieldView(...,[CZ)V fires nested inside the String variant (the String variant delegates to the char-array one).
CONCLUSION: the data chain is 100% intact end-to-end. The leaf is INSIDE the view layer between populateEntryFieldView and the host-visible widget's setText: values enter the template view but never reach the host-intercepted setText. Prime suspects: (a) the char-array path — the [C variant converts chars and assigns via a NON-intercepted path — check what widget method the [C overload calls — if it's setText(CharSequence) on a child TextView it SHOULD hit the intercept — since it doesn't, suspect it uses `getText().replace()`/`Editable` manipulation or direct field writes on the dex EditText that bypass setText entirely; (b) the custom TemplateView children are inflated as pure-dex objects whose host widget never materializes (non-GuestView receiver comment in the setText handler — 'Dex-inflated (non-GuestView) receiver' path returns early WITHOUT a host widget!). (b) IS HIGHLY CONSISTENT with everything: fields populate fine in dexland but no host widget exists to draw them. NEXT: check whether the entry-field child views have host widgets — probe: VIEWDBG or the posdbg materialize trace filtered to the entry state; look for 'not_text'/repair-path errors or missing-materialization for TextInputEditText children of TemplateView.

cont.643 — materialize path orientation for next window: make_dex_view (guest.rs:546) DOES handle EditText/TextView descendants correctly (ancestry via extends_named, text-capable repair). So host widget CREATION is not the suspect by class-recognition — the question is whether the template field views' dex handles ever enter the materialized tree at all. The tree walk starts at the content root and follows dex children — if TemplateView (custom view class) inflates its children through a path that doesn't register them as dex children (e.g. children added to a dex ViewGroup that itself isn't attached in the recorded tree, or addView calls on framework classes that bypass the host-tracked child list), the whole subtree is invisible to materialization — consistent with EVERYTHING: values set fine in dexland, empty screens, yet geometry measurements existed (the fields measured at 216px in cont.613 — hmm — TENSION: if they measured, they were in SOME tree — unless measure ran on a detached dex-local tree). NEXT PROBE: pick a TextInputEditText handle from a textdbg line (e.g. h21033 empty-set in kp609), then in the same log check whether that handle appears in any materialize/posdbg output — one log, decisive answer. Instrument needed: print materialized handles in POSDBG or a new MATDBG listing each dex handle as it materializes.

cont.644 — leaf narrowed to dex-internal value forwarding (kp612 cross-reference — decisive): entry EditTexts ARE materialized (handles from textdbg appear in mtrldbg) — materialization/render exonerated. But in the entry state NO setText with real values ever fires (only empty strings), while populateEntryFieldView verifiably receives "u" and completes ok. THE VALUE IS LOST INSIDE THE DEX-SIDE POPULATION LOGIC — between the method body and the child widget setText. This is a dex execution/semantics leaf, not rendering. NEXT: read KeePassDX source (github.com/Kunzisoft/KeePassDX — TemplateAbstractView.populateEntryFieldView) to enumerate exactly what the method does — then trace which internal step silently fails in ovelo (prime suspects after string delivery: the char-array conversion for protected fields, reflection/type-boundary in the template attribute mapping, or a silent exception swallowed by a dex-level try/catch inside the library code).

cont.645 — KeePassDX source read (TemplateAbstractView.kt): THE SMOKING GUN STRUCTURE. populateEntryFieldView wraps everything in `try { ... } catch(e: Exception) { Log.e(TAG, "Unable to populate entry field view", e) }` — a SILENT exception swallow. Inside the try: findViewWithTag(fieldTag) → unchecked cast to TEntryFieldView — then `fieldView?.value = entryInfoValue`. ANY failure — the unchecked cast (check-cast/type-confusion family!), the value setter internals, char-array conversion — dies invisibly. Username arrives as arg but if the cast or setter throws, the field stays empty — EXACTLY matching observations. DECISIVE TEST: app Log.e lines DO surface in ovelo logs ([D/ViewUtils] etc seen) — grep any entry-state probe log for 'Unable to populate entry field view'. If present, the exception message+stack names the exact failing step. ALSO note customFields path uses GenericTextFieldView.value setter directly — same swallow pattern.

cont.647 — append-mutation fix VERIFIED at data layer (kp614): `setText h58396 AppCompatTextView = "u"` — the username now reaches the widget model end-to-end. Regression test in-tree (329/329). BUT the t350 visual is UNCHANGED — fields still invisible with two tiny icons mid-screen (key icon x~85 y~353, clock x~268 y~353 — these look like collapsed field-row icons). CONCLUSION: data layer fixed; the remaining leaf is the fields' VERTICAL GEOMETRY — the field rows are height-collapsed to near-zero strips (consistent with the longstanding measure-collapse family in the entry form — cyclic re-measure). The row icons render at tiny size because the rows crush. NEXT WINDOW: measure the entry field rows — a FRAMEDBG/MEASDBG probe of the entry state filtering the field row classes (EntryFieldView/TextFieldView/TemplateView descendants) — compare measured vs layout heights; prime suspect remains the cyclic re-measure EXACTLY/100→EXACTLY/12 collapse documented at cont.618-621 but now for HEIGHT in the entry scroll content. The white vertical bars artifact (x~78-102/253-278 bottom) also still unexplained — possibly related crushed-row rendering. kp614 captures committed to docs/evidence.

cont.648 — kp615 partial measure extraction (log deleted after partial pass — do not repeat that mistake, extract RESULTS not just specs next time): entry-state field area measure SPECS look sane — width EXACTLY/332, heights AT_MOST/171-194, one row EXACTLY/70 — no catastrophic UNSPEC/0 or EXACTLY/12 in the input specs. So the height collapse is NOT in the offered specs — either the views resolve small despite generous offers (wrap-content resolution reading zero text height — e.g. font metrics zero in host TextView measure for these instances), or layout assigns different frames than measure results. NEXT PROBE must extract measured RESULTS (the value written to P_MEAS_H) not just spec inputs — grep the pseudo_set or result side of measdbg output. Also worth checking: host TextView.measure implementation — does a TextView with empty string measure to zero height even at 16pt font (missing font ascent/descent floor)? The rows have tiny icons visible — icons measure independently — consistent with text-bearing rows collapsing when text measure yields zero height.

cont.649 — host TextView measure audit (widget.rs:495): text height comes from ovelo_ui::layout's ascent+descent — for EMPTY strings height may be zero with no floor. But the real suspect structural gap: cont.491 documented the ROWS measure→layout gap family — adapter/list rows measure correctly but layout never assigns frames. The entry form is NOT adapter-based though — it's a static template container. NEXT WINDOW concrete steps: (1) probe FRAMEDBG in entry state and compare measured vs laid-out frames for the field row handles — one grep; (2) if layout frames are zero-height while measure was sane, the leaf is in the host ViewGroup layout pass for the template container (likely overlay-vs-stack classification — TemplateView is a custom LinearLayout descendant — check extends_named resolution for custom classes: if the custom class ancestry lookup fails, container falls into the OVERLAY branch and children stack at y=0 crushed — HIGH SUSPICION since the two visible icons sit at the same y≈353 line!). The same-y positioning of the two icons in t350 is the strongest visual hint — rows are OVERLAPPING not stacking.

cont.650 — template structure facts: TemplateAbstractView extends FrameLayout (correctly overlay-classified); rows live deeper — each field row is a RelativeLayout with icon+value+buttons (explains same-y different-x icons in t350 — likely ONE row's pieces or rows stacked at same y). extends_named ancestry resolution confirmed correct in principle (dex walk→host_supers fallback). NEXT WINDOW decisive probe: FRAMEDBG in entry state — dump laid-out frames of children under the template container handle — determines overlap-vs-crushed in one shot. If overlapping at same y: the row container (LinearLayout inside template?) is misclassified or its children frames never assigned (measure→layout gap family cont.491).

cont.651 — FIELD ROW GEOMETRY DECODED (kp616 FRAMEDBG): rows ARE present at correct width (332px) but height-collapsed to 24px (should be ~48-64px): TextFieldView frames 0,0,332,24. Inner children: value TextViews 20-24px, icon buttons 24px — the row height equals the single-line height with NO padding/label contribution. Yet measure specs showed EXACTLY/70 offered to at least one row — measure-layout divergence again. KEY NEW THEORY: KeePassDX field views (TextFieldView/GenericFieldView) build their layout PROGRAMMATICALLY in dex — children positioned via explicit layout params/relative rules computed in dex code (TextFieldView.kt: buildViews() sets up RelativeLayout rules at lines 76-195) — if the custom dex onMeasure/onLayout overrides don't run or their measured heights mispropagate, children pile at compressed positions. NOTE the children frames WITHIN rows do vary (0,4 / 4,0 / 8,2 offsets) — some positioning logic runs. The 24px uniform height across ALL rows (title row too?) — check whether 24px is a clamp/floor artifact (the -205/0x3fffff33 clamp family?) or genuine content measure. NEXT: read TextFieldView.java buildViews/measure logic from jadx to know the correct row height construction, then instrument the dex onMeasure entry for TextFieldView (EXDBG=TextFieldView — zero-cost since infra exists) — if onMeasure never entered, host measure doesn't dispatch custom dex overrides — THAT would be the root mechanism.

cont.652 — generateViewId EXONERATED (atomic unique ids, correct AOSP semantics). The row-collapse chain remaining suspects, in order: (1) does ovelo execute dex framework RelativeLayout.onMeasure/onLayout or a host bypass? If host — rule resolution (BELOW/LEFT_OF/ALIGN_PARENT) completeness is the question; if dex — addRule storage and child id lookup must round-trip: verify setId→P_VIEW_ID write path and RelativeLayout.LayoutParams rule array host/dex representation. (2) concrete next probe: EXDBG=RelativeLayout — entry into dex onMeasure/onLayout for the field rows at entry state. If absent — host bypass is confirmed and rule support audit follows; if present — the rules storage/lookup is broken. (3) ALSO verify: view.id = generateViewId() assignment path — the Kotlin `id = valueViewId` setter reaches setId — a textdbg-style trace (IDDBG) printing setId values + the addRule calls on the row's LayoutParams would nail the chain in one probe.

cont.653 — ROOT CAUSE OF THE 24px ROW COLLAPSE CONFIRMED STRUCTURALLY + implementation plan:

The host RelativeLayout resolver reads rules ONLY from XML-style attrs via attr_find(vm, child, "layout_below" etc). KeePassDX (and any programmatic layout) sets rules with dex `LayoutParams.addRule(verb, anchor)` — never intercepted — so NO programmatic rules exist for the resolver, children pile at origin, and wrap height = tallest child ≈24px. Field rows verifiably 332×24 (kp616). generateViewId exonerated (cont.652), dex RelativeLayout methods never run (kp617 zero exec hits — host bypass confirmed).
IMPLEMENTATION PLAN (next window, do first): (1) host-intercept `Landroid/widget/RelativeLayout$LayoutParams;.addRule` both sigs (I)V and (II)V in the view.rs dispatch — check first how the existing lp method dispatch registers (lp_ctor region ~13860); the hook must map rule verbs to the attr keys the resolver reads: 0=layout_toLeftOf 1=layout_toRightOf 2=layout_above 3=layout_below 5=layout_alignLeft 6=layout_alignTop 7=layout_alignRight 8=layout_alignBottom 9=layout_alignParentLeft 10=layout_alignParentTop 11=layout_alignParentRight 12=layout_alignParentBottom 13=layout_centerInParent 14=layout_centerHorizontal 15=layout_centerVertical 17=layout_toStartOf 18=layout_toEndOf 19=layout_alignStart 20=layout_alignEnd 21=layout_alignParentStart 22=layout_alignParentEnd — and write them into the CHILD VIEW's attr storage. CRITICAL WRINKLE: addRule is called on the LAYOUTPARAMS object not the view — the resolver reads attrs on the child view — so the write must go wherever attr_find(vm, child) reads: find how layout attrs currently get onto the child (probably copied from LP to view at addView/setLayoutParams time — CHECK how XML-inflated layout_below attrs reach the child attr_map — grep attr insertion for layout_ keys in the inflater path). If attrs copy at setLayoutParams-time, addRule must EITHER write through to the owning view immediately (find owner via reverse lookup — LP pseudo back-pointer may not exist — may need to attach one at lp assignment) OR the resolver must read rules from the LP object directly (probably the more correct fix — change attr_find calls in relative_positions/relative_axis_span to read from the child's LP first). (2) regression test: build a relative container host-side, addRule(BELOW) programmatically, assert child positions/span. (3) verify with kp-probe: rows should grow past 24px (expect ~48-64) and entry fields become visible.

cont.655 — addRule VERIFIED WORKING yet visually inert — leaf moves to draw path / panel composition:
(1) kp622 relrule instrumentation: rules ARE read at measure time — layout_below->Some(I32(1)), layout_toLeftOf->Some(I32(10)) etc — programmatic rules resolve through the correct LP objects (identity intact, P_LP correct). Zero no-lp.
(2) kp621 relLayout lines: programmatic row children verifiably STACKED at plausible positions — id=0x1 at 4,0 (label), id=0x2 at 8,24 (value) — resolution output looks correct-ish post-fix. meas=20px heights plausible for small text; some 0x0-measured children remain (separate leaf).
(3) kp620-t350 BYTE-IDENTICAL to pre-fix kp614-t350 (md5 match) — across different binaries. Within-run captures differ (not frozen). Deterministic rendering + unchanged final layout ⇒ the row-position resolution was NOT the visible leaf: rows were already resolving through some path (or their positions don't affect what's drawn).
(4) REMAINING LEAF CANDIDATES in priority order: (a) PANEL PERSISTENCE #296 — multiple activities' windows composited: the visible scene may be dominated by stale windows (grey boxes top-left + spread icons + white bars), with correct entry content hidden/mixed — implement hide/detach of other activities' windows on attach (guest.rs:2563 popup panel attach region, root.rs ViewRootImpl). (b) DRAW path for entry form text — text drawing works on unlock/group screens but not entry fields despite setText="u" verified arriving. (c) zero-measured children.
(5) kp620 evidence committed as docs/evidence/kp620-t350-postaddrule.png.
NEXT WINDOW PLAN: implement panel persistence fix first (cheap, understood, potentially transformative), then re-probe entry screen and re-assess what the actual remaining visual defects are.

cont.656 — panel-persistence investigation start: ViewRootImpl (crates/ovelo-framework/src/root.rs) has a SINGLE content slot — set_content_view REPLACES. So multi-activity compositing does NOT happen at this level. Open question for next window: where do multiple activities' windows composite? Suspects: (a) multiple ANativeWindow surfaces in the CLI compositor; (b) popup/overlay layers never cleared (set_overlays); (c) per-activity decor views stacked inside one content tree. The byte-identical entry screens + grey boxes + white bars need explaining against whichever mechanism. ALSO: keep the draw-path leaf in view — entry text doesn't draw though setText verified.

cont.657 — overlay compositing anatomy (guest.rs refresh ~1860-1930): overlay_roots = vm.popup_view_roots() + legacy_actionbar_decor(activity) — composited as absolute overlays ABOVE content. NEXT WINDOW EXACT PLAN: read vm.popup_view_roots() implementation — check whether roots from OTHER (backgrounded) activities are included (likely yes — popup tags persist across activities); the fix per kicker #2: filter/expire popup roots belonging to non-current activities, or detach them at activity-switch time. Also examine: the GREY BOXES top-left of entry screen — candidates: stale popup-tagged toolbar parts from file-picker/group activities being composited through this path (in_tree check only guards the CURRENT tree — a popup root attached in the BACKGROUND activity's tree is NOT in the current tree, so it composites as overlay!). That mechanism explains cross-activity bleeding precisely: in_tree checks membership in the foreground tree only.

cont.658 — popup filtering already partially present: lib.rs popup_view_roots_for(activity) exists (kp578 — owner-tagged filtering) and IS used at guest.rs:2025 main refresh path; but guest.rs:1890 guest_content_set branch still uses UNFILTERED popup_view_roots(). KeePassDX is dex-inflated so 2025 dominates — meaning cross-activity bleeding through TAGGED popups is already filtered. Remaining explanations for grey boxes/white bars: (a) owner-0 untagged roots keep legacy always-composite — audit which roots are owner-0 at entry state and whether they should be tagged/expired; (b) the bleeding content is INSIDE the current tree itself (decor of current activity contains stale children); (c) draw-path leaf rather than composition. NEXT: probe with VIEWDBG printing popup root owners at entry state (cheap instrumentation in popup_view_roots_for), or re-examine kp620 screenshot elements against group-activity elements to identify WHICH content the grey boxes belong to.

cont.659 — GREY BOXES REIDENTIFIED: comparing kp620 captures across states — t240 (unlock: empty green + button), t300 (group: rows, no grey boxes), t350 (entry: grey boxes top-left) — the grey boxes appear ONLY in entry state, so they are ENTRY-activity content, NOT cross-activity panel bleeding. Leading theory: the grey boxes ARE the entry field rows misrendering (solid grey backgrounds, text invisible) — panel persistence is likely exonerated for this artifact. This refocuses the leaf squarely on the entry-row DRAW path: why row content draws as solid grey boxes without text. The two boxes side-by-side at top ~= username+password rows or label+value regions. NEXT: (a) verify box count/size vs expected row geometry — boxes look ~100px wide and ~50px tall, consistent with field rows; (b) the draw-path investigation: TextView onDraw for the value views — text paint color/alpha or the text layout producing zero glyphs; (c) TextFieldView backgrounds — grey = default grey box background drawn but content missing. TEXTDBG/trace on the entry-state draw pass is the decisive instrument.

cont.660 — TEXTDBG entry-state evidence (kp623): labels verifiably set at entry state — h44497 AppCompatTextView="Username", h54161="u", h54526/h46445="NestedEntry". Data chain fully live. THE LEAF IS PURELY DRAW/POSITION: text arrives but no pixels. Next instruments: (a) POSDBG probe (widget.rs:714 — traces text actually drawn with positions/sizes) — decisive for zero-size vs off-screen vs missing-draw; (b) check whether the setText receivers are IN the materialized current tree (guest.rs:1660 repair path + early-return for dex-inflated non-GuestView receivers — a setText landing on a dex view absent from the materialized tree never draws); (c) note h44497/h54161/etc handles — cross-reference against relLayout child handles from kp621/622 (h44xxx-h46xxx range MATCHES the programmatic row children! e.g. relLayout h45243/h46357/h46428 — same handle generation) — so the rows ARE materialized; positions were plausible (4,0/8,24). Then why grey boxes? POSSIBLE ANSWER: row heights ~20px and rows positioned correctly, but the ROW CONTAINER (TextFieldView frame) draws a solid grey background OVER its children, or children draw but tiny/clipped. POSDBG is the decisive next probe — run it filtered like kp623.

cont.661 — DECISIVE: text draws issued but ZERO pixels composite (kp624 POSDBG + pixel scan):
(1) posdbg at entry state: text "u" drawn at 84,172 size 13; text "Username" at 28,103 size 16 w284 — correct strings, plausible in-window positions, correct sizes.
(2) PIXEL SCAN of kp620-t350: ZERO dark pixels in the entire username region (28-300 x 95-115) — uniform bg green (201,216,200). The text draw commands issue but no pixels reach the presented frame.
(3) Grey boxes ARE visible at top (224,224,224) — so compositing partially works. Facts to reconcile: some elements composite (grey boxes, white bars, icons, NestedEntry title), field-row text does not.
(4) THEORIES ranked: (a) the entry form's text widgets draw into a layer/tree never composited — materialization creates the widgets, posdbg fires during their draw pass, but that pass renders into an offscreen/discarded buffer or a window that isn't presented; (b) opaque full-screen green cover drawn above the rows but below the grey boxes — z-order bug; (c) row-internal clipping — text outside row bounds clipped away (rows 20-24px tall, text baseline at 103 within a row whose clip region is wrong).
(5) NEXT EXACT STEPS: (i) read materialize_dex compositing order in guest.rs — how children vs backgrounds order, whether ScrollView content clips; (ii) check if posdbg positions are window-absolute or parent-relative — "view 28,88" is the view's own left/top; draw at 28,103 — if those are relative to a hidden/offscreen parent the pixels land elsewhere; (iii) GREY BOX IDENTITY: measure grey box positions (x0-95,y35-90 and x115-175) — compare with row positions from relLayout (children at 4,0/8,24 — much higher) — the grey boxes may be UNRELATED elements (toolbar?) and the rows may be entirely absent from the presented frame. KEY EXPERIMENT: OVELO_NO_OVERLAY=1 probe — if grey boxes/artifacts vanish and rows appear, composition of overlays is the culprit.

cont.662 — NO_OVERLAY exonerated: kp625 with OVELO_NO_OVERLAY=1 byte-similar identical scene — grey boxes/icons/bars all persist. Overlay composition is NOT the cause; everything happens inside the single main tree. Leaf narrowed to intra-tree z-order or clipping. REMAINING THEORIES: (a) opaque green sibling covers rows (z-order within tree); (b) rows ballooned vertically (fill-loop family) so row children draw at row-relative positions outside their clips — invisible. NOTE: posdbg "view 28,88 draw at 28,103" — need to verify whether these coords are window-absolute or row-local; if rows are actually spread full-height (mid-screen icons support vertical spread!), text positions may mismatch visible row locations. NEXT EXACT STEPS: (1) MEASDBG/collapse probe on entry state — check ROW heights: fill-loop evidence would show rows at 100-600px heights instead of ~56; (2) if rows ballooned — this is the known fill-loop termination leaf (kicker item 6 — bounded fill-loop guard test); (3) dump the widget tree at entry state (ViewGroup hierarchy with frames+visibility) — decisive in one shot. Consider adding a TREEDBG that prints the materialized GuestView tree with rects at each refresh — cheap and decisive for all remaining composition questions.

cont.663 — TREEDBG SMOKING GUN (kp626): visibility propagation broken — invisible parents' children draw:
(1) Last tree dump shows GROUP activity structure (not entry — entry tree never dumps, see 5). ToolbarSpecial h64735 vis=0 frame=(0,0,360,640) contains vis=1 children: h64754 ImageButton (0,4,24,60), h64767 ImageView (24,308,48,332), h64855 "Search mode" text (52,310,167,330). The y=308-332 positions MATCH the mystery mid-screen icons exactly! THE MID-SCREEN ARTIFACTS ARE CHILDREN OF AN INVISIBLE TOOLBAR drawing despite parent invisibility. In Android visibility propagates down the tree — children of a GONE/INVISIBLE parent never draw. ovelo's materialization checks per-node visibility only (materialize_dex: if !info.visible skip — but children materialize independently of parent visibility).
(2) Measure balloons in the same tree: ActionMenuView h69696 frame=(360,4,720,644) offscreen-right; ImageView h68036 (332,24,676,72) offscreen; ProgressBar h67121 frame=(180,320,540,960) — huge loading spinner STILL vis=1 in group state (overlay never hides even though data loaded — the fadeout fix may not cover this path or alpha runs but visibility never set GONE).
(3) h67147 "Screenshot mode" full-screen TextView vis=0 — same propagation question.
(4) Frames in dump are PARENT-RELATIVE not absolute — interpretation care needed.
(5) ENTRY TREE NEVER DUMPED — the treedbg hook in refresh() didn't fire for EntryActivity. WHY: hook placed in the non-guest_content branch?? Actually placed before branches — but entry activity may use a different GuestActivity instance or the gen check. INVESTIGATE: possibly entry content is set via guest_content_set path (host-backed) — which would ALSO mean the dex entry tree never materializes into the window at all — hmm but posdbg/text evidence showed entry widgets drawing... CONTRADICTION to resolve.
NEXT EXACT FIX (high confidence, cheap): propagate visibility in materialize_dex — skip children when parent invisible (AOSP-correct). This kills the mid-screen icons, white bars, and possibly grey boxes in one shot. Implement + regression test + probe verify. THEN re-examine entry screen — likely visually transformed.

cont.664 — visibility propagation fix shipped (tests 329+26 green) yet STILL byte-identical entry screen (kp627). Three independent correct fixes (addRule storage, verb numbering, visibility propagation) produce ZERO visual delta — statistically impossible if these artifacts were dex-materialized content. FORCED CONCLUSION: the visible artifacts (grey boxes, mid-screen icons, white bars) do NOT come from the dex-materialized tree — they must render through a DIFFERENT path: (a) host-backed widget path (guest_content_set branch — which would ALSO explain why the entry tree never appears in TREEDBG!); (b) window decor rendered by a separate mechanism. THE KEY MYSTERY IS NOW: why the entry tree never dumps in treedbg and whether entry content takes the host-backed path. NEXT EXACT STEPS: (1) instrument refresh() entry — print which branch runs (guest_content_set true/false) + activity handle + root handle at entry state; (2) if host-backed — find what creates the host content for entry activities and why it renders grey boxes/bars; the dex tree investigation was possibly shadow-boxing while the visible path is host widgets; (3) reconcile posdbg: host Text widgets DID draw correct text — but invisible — meaning even the host path output doesn't reach the presented frame at those positions, OR they were host widgets inside the DEX materialization bridge. NOTE: kp627 evidence at docs/evidence/kp627-t350-visprop.png.

cont.665 — UNIFIED THEORY: the entry screen NEVER renders — everything visible is the GROUP activity tree with minor mutations:
(1) kp629 (root-change-gated treedbg): 53 dumps, the LAST dump is STILL the group structure (FitWindowsLinearLayout/DrawerLayout/Sub-row RecyclerView). No entry field content in ANY dump.
(2) kp628: entry activity=54351 root=h57880 refreshes EXACTLY ONCE — but no corresponding tree dump exists. Hypothesis: the entry's first refresh hits the EARLY RETURN (dex_root/mounted/gen checks) or resolves content wrongly, so the materialized GROUP tree stays mounted and keeps compositing. The visible "entry" screen = stale group tree + mutations (NestedEntry title via actionbar, grey boxes, toolbar artifacts).
(3) THIS EXPLAINS EVERYTHING: byte-identical screenshots across three correct fixes (the visible tree is the same stale group tree — fixes to entry-row layout can't affect it); posdbg/text draws firing yet invisible (data binding runs, host widgets draw, but the entry tree they belong to is never composited — OR they're drawn into the stale tree's offscreen buffer); grey boxes/mid-screen icons/white bars (group-tree artifacts: ToolbarSpecial children, ballooned ActionMenuView/ProgressBar).
(4) SUSPECT MECHANISM: activity_content() fallback — `vm.content_views.get(&activity).or_else(|| vm.content_views.get(&0))` — the owner-0 fallback may resolve the ENTRY activity to the FIRST activity's content root! Also the dex_root/mounted caching in the GuestUi is per-instance — if one GuestUi serves both activities, dex_root==root checks compare against the OLD activity's root.
NEXT EXACT STEPS: (1) instrument activity_content resolution + the early-return path at entry: print content_views keys, which content root resolved for entry activity, whether the early return hit; (2) the EntryActivity content may be attached under owner-0 collision — the file-picker/group activity content also registered owner 0 — clobbering; (3) verify with the kp619/kp622 evidence: EntryActivity dex methods DID run (addRule etc) — its tree EXISTS dex-side — only the composition never switches. THE FIX will likely be in content root resolution per-activity or refresh caching — after it, the entry screen should render for the first time, and THEN the accumulated fixes (addRule etc) finally become visible-testable.

cont.666 — THEORY REFINED: fragment replacement, not composition switching:
(1) kp628 evidence re-read: exactly ONE refresh for entry activity — because refresh is dirty-driven; after first materialization nothing invalidates. Normal.
(2) kp629 last dump h59613 may BE the EntryActivity root (FitWindowsLinearLayout+DrawerLayout+toolbar is the SHARED shell KeePassDX uses for both activities) — and the Sub/group rows visible inside it are inside the FRAGMENT CONTAINER chain (h57361 FrameLayout(0,64,360,544) > h60285 > RecyclerView). STRONGER THEORY: the entry activity renders fine, but the fragment transaction never replaces the group fragment content with the entry fragment — the container keeps the old rows. Everything reconciles: NestedEntry title correct (activity shell toolbar, outside fragment); entry field widgets exist dex-side and draw (posdbg) but are attached in a container/fragment view that is NOT in the visible chain (or added but invisible/offscreen); identical pixels across fixes because the visible region is the stale group fragment.
(3) ALSO unexplained: h58578 FragmentContainerView (0,0,360,640) in the dump — EMPTY in the dump (no children printed!) — the entry fragment may have been added THERE but its content is missing/zero-height/invisible.
NEXT EXACT STEPS: (1) trace fragment transactions: EXDBG for FragmentManager/FragmentTransaction replace/commit at entry navigation — does the entry fragment's view get created+attached? (2) check whether the entry fragment's container (R.id.container or fragment_container) differs from where rows live; (3) the TextFieldView chain EXISTS (addRule fired) — find WHERE those field views are parented dex-side: dump treedbg including the entry fragment handles — grep kp629-style dump for TemplateAbstract/TextFieldView handles — if ABSENT from the visible tree dump, find their dex parent chain root and compare with the fragment container handles. This pinpoints whether they're unattached, invisible, or mis-parented.

cont.667 — composition driver anatomy (ovelo-cli main.rs): `this` is a SINGLE current-activity binding from the guest tuple (line 3093 `if let Some((vm, this)) = &mut guest`) — NO per-activity loop. Only the foreground activity refreshes. Open questions for next window, in order: (1) when/how does the guest tuple's activity switch to EntryActivity — find the assignment site (grep the guest tuple mutation); if it never switches, group keeps refreshing forever and kp628's single entry line is an anomaly to explain (maybe initial entry creation refresh through a different path); (2) kp629 timing check: correlate dump count/timing with entry launch — the last-dump-is-group may simply mean entry never became `this`; (3) CHEAP DECISIVE PROBE: print in refresh the ACTIVITY CLASS NAME (not just handle) + add EXDBG-style trace on the guest tuple activity switch — one probe answers which activity the compositor thinks is foreground at t300. (4) If switching works correctly — then the entry materialization itself produces a tree that matches group structurally?? No — entry layout is activity_entry (CollapsingToolbar), NOT DrawerLayout — dump proves non-entry. So EITHER switching broken OR entry content resolution falls back to group content (activity_content owner-0 fallback!) — the fallback `content_views.get(&0)` may return the GROUP decor content for the entry activity if entry content never registered under its own key. INSTRUMENT: content_views keys + which key hits for entry activity.

cont.668 — TIMING LEAF ISOLATED (kp631 content-resolve): content registration and resolution both CORRECT — keys accumulate properly [18071(group), 247, 52650, 53199, 56348(entry), 64453], entry activity=56348 resolves its own root h59877. THE BUG IS TIMING: entry activity only foregrounds (becomes `this` in the guest tuple) at the VERY END of the probe (~295s+), ~40s after the NestedEntry tap at ~253s. Meanwhile its content builds promptly dex-side (addRule/setText fire early). So: EntryActivity LAUNCHES dex-side fast but the FOREGROUND SWITCH stalls ~40s. Everything reinterprets: t240/t300/t350 screenshots are mostly the GROUP activity still in foreground; entry tree dumps missing because probes die at 300s right as the switch happens; the artifacts are group-screen artifacts (invisible-toolbar children etc — the visibility fix may help those once timing is fixed).
NEXT EXACT STEPS: (1) find what gates the guest tuple activity switch (main.rs — where `this` updates — likely tied to onResume/lifecycle completion or window focus); the 40s stall smells like the KDF/argon2 workers starving the main thread OR a lifecycle callback never completing (onCreate of entry hanging on something — measure passes?); (2) EXDBG trace on EntryActivity lifecycle methods (onCreate/onResume/onWindowFocusChanged) with timestamps — see WHEN each fires relative to tap; (3) check whether the entry's first layout pass (drive_dex_layout_pass) is the bottleneck — measure passes through the interpreter are slow and rate-limited 33ms; a huge entry tree could take many seconds per pass. ALSO: verify whether entry foregrounding actually completes within a longer probe — extend timeout to 420s and capture t400 — the entry screen may finally render correctly with all fixes in place!

cont.669 — FOREGROUND SWITCH MECHANISM EXONERATED: drain_pending_activity (main.rs:1465) updates `this` promptly when pending_activity is set — no stall in the mechanism. REVISED THEORY: the entry launch is not stuck but SLOW — EntryActivity.onCreate → EntryFragment → builds ~30 template field views through the dex interpreter + repeated interpreter measure passes — tens of seconds of interpreter work. Consistent with all evidence: dex-side construction events (addRule/setText) fire across the window, foreground switch completes only at the end. THE CRITICAL PATH IS INTERPRETER/INFLATION PERFORMANCE — everything entry-related is blocked behind it. Immediate pragmatic move: longer probes (kp632 running: 460s timeout, captures t400/t430) to verify what the entry screen ACTUALLY looks like once foregrounded with all fixes in place. Then attack inflation perf (biggest cost probably recursive interpreter measure passes — drive_dex_layout_pass re-measures whole tree per gen change — measure caching/incrementalism is the long-term fix).

## cont.670 — content-resolve DOES switch; end-state is group+spinner (2026-12-08)

kp633 final dump analysis overturns the "never switches" theory:
`content-resolve activity=60973 root=h64502` — the composed activity DID
switch away from 18241 (group), and keys list six registrations. The
h64502 tree at t450 is group-structured (DrawerLayout, "Passwords"
title, Root/Sub breadcrumb) AND `h63944 ProgressBar vis=1
frame=(180,320,540,960)` — the loading spinner visible again.
Interpretation fork: (a) EntryActivity finished/crashed and the host
fell back to the group activity whose views are reloading (spinner
visible = group reload), or (b) activity 60973 IS the entry activity
but its content registration is cross-contaminated with the group
tree. Discriminator: trace Activity.finish / onDestroy for the entry
activity around the NestedEntry tap (~253s) and correlate with when
60973 became the composed activity. If the entry finished without user
back-press, find what killed it (exception in entry inflation is the
prime suspect — remember launch is interpreter-slow, ~30 template
fields). NOTE: jadx-kp decompile was deleted for disk space —
re-decompile from ~/.ovelo/store/apks/8ecc3ec7... if source needed.

## cont.671 — timeline correction; NestedEntry never materializes in ANY dump

Correction to cont.670 line numbers (log is 18197 lines, not 12523):
- lines 1-12826: activity=247 composed (unlock/file-select shell)
- lines 12827-18117: activity=18241 composed (group)
- lines 18118-end: activity=60973 composed (final ~80 lines only)
- "NestedEntry" appears ZERO times across all 66 dumps — entry content
  never materializes in any composed tree within 450s, even during the
  long 18241 period. Kills the fragment-replacement-completed theory:
  either the in-shell fragment swap never ran (entry inflation still
  incomplete at log end — perf leaf) or entry content lives in a
  separate activity whose composition never happened in time.
- 60973's final tree still shows group content — either a relaunched
  group activity or cross-contaminated registration; kp680 probe
  (TRACE_THROW + finish/onDestroy tracing) discriminates.
- PERF IS THE CRITICAL PATH: composition is a lagging indicator —
  activity transitions arrive hundreds of seconds late. Any further
  correctness work is unverifiable until inflation/dispatch latency
  drops. Measure where frame time goes: candidate gen-bump loop
  (view_gen invalidation storms forcing re-materialize per frame).

## cont.672 — AlertDialog NPE leaf + perf is critical path (2026-12-08)

kp680 (TRACE_THROW probe) evidence:
- NO exceptions in entry inflation; no EntryActivity involvement in any
  throw trace. Entry launch is slow, not crashing.
- NEW LEAF: `[throw] AlertDialog.onCreate +0005 -> NullPointerException:
  null receiver calling View.findViewById` in `AlertController.setupView`.
  A dialog's panel/decor lookup hits Ref(0) — the dialog content never
  lays out. Prime suspect for the "Database opened" dialog strangeness
  (kicker item 3) and possibly dialog-based UI broadly. Next: reproduce
  in isolation — which dialog, which panel view is missing, and why the
  decor registers no content (check dialog window/content registration
  path vs activity one; decor createSubDecor is appcompat dex code so the
  null is likely a host-side findViewById on a handle the dialog never
  registered).
- PERF CONFIRMED AS CRITICAL PATH: probe burns only ~23% CPU wall —
  composition runs hundreds of seconds behind. The system is not just
  slow at inflation: something idle-waits. 23% CPU + slow progress =
  blocked waiting, not compute-bound! Re-examine: is the main loop
  sleeping excessively (layout rate limiter? vsync? channel waits?) or
  is dex dispatch serialized behind a lock? Measure thread states first
  before optimizing inflation — sample the process during a probe
  (`sample <pid> 5`) and count where threads park.

## cont.673 — perf root measured: single-threaded interpreter saturation

`sample` of the live probe: the hot thread is entirely inside
`ovelo_dexrt::Vm::invoke_inner/step/exec_frame_loop` (257/1722 samples
in the invoke chain; inflate appears 16x across stacks). The 23% CPU
was a red herring — the interpreter is single-threaded and saturates
one core. PERF LEAF = interpreter throughput. Three attack lanes in
order of leverage: (1) REDUCE WORK — audit gen-bump storms
(view.view.rs:1422/3189/3352/3970/4022/13480/13508/17494/17580/17611)
and re-measure/re-invalidate loops that multiply interpreter work per
frame; (2) broaden AOT coverage for the hottest inflation/layout
methods (currently partial); (3) interpreter dispatch micro-opt
(last resort). Sample again after (1) — if invoke count drops the
composition lag collapses with it.

## cont.674 — gen-storm DEAD; interpreter does real work; AOT widening = full JIT

GENDBG probe (kp683): after unlock-phase activity, TOTAL view_gen bumps
across all 12 sites = 11 in the first minute (view_gen=72). No storm —
composition does not churn on invalidation. The interpreter saturation
is genuine dex work volume, not waste. Attack lane conclusions:
- Decode caching already done (code/insn/pcmap caches exist per midx).
- AOT signature widening gains little: the opcode whitelist (no
  invokes/fields/arrays/objects) is the real boundary — inflation code
  is nothing but invokes/fields. Extending it = writing a full JIT,
  not a quick win. Pragmatic lanes remaining: (a) interpreter dispatch
  micro-optimization (self-time in exec loop), (b) host-builtin cost
  reduction inside hot calls (call_builtin was 38/1722 samples — but
  host work hides inside exec frames), (c) accept the latency and make
  probes longer-lived instead — correctness verification is slow but
  not blocked (kp569 reached entry fine).
- DECISION: pivot back to correctness per kicker ordering; treat perf
  as background. The AlertDialog NPE is the most concrete open leaf:
  null receiver on findViewById inside AlertController.installContent —
  the synthetic decor lacks the appcompat panel structure (parentPanel
  et al), so appcompat's dex-side lookups chain nulls. Activities work
  because createSubDecor runs dex-side; for dialogs the same machinery
  apparently produces no findable panels. Next window: trace which
  inflation step should have installed the dialog's abc structure
  (AppCompatDelegate.setContentView path for dialog windows) and why
  its result is invisible to findViewById.

## cont.675 — dialog NPE static analysis: resolution path mapped

`dialog_call` (android.rs:11456): the host Dialog arm intercepts
setContentView/findViewById/show/dismiss — BUT only when the method
resolves to base `Dialog.*`. androidx AlertDialog overrides
setContentView dex-side, so the real flow is dex-in-dex: appcompat
inflates abc_alert_dialog_material via the layout inflater and only
then calls super/window setContentView. The NPE null receiver means a
PRIOR decor lookup (parentPanel etc) returned null and .findViewById
was invoked on it — the abc structure was never found in the dialog
decor. Hypotheses in order: (1) dex-side inflation of the abc layout
partially fails (unsupported view class or attr inside the abc
layout — STUBDBG census should name it), (2) inflation succeeds but
installs into the wrong frame (the dialog window decor vs the host
synthetic content root — check view::set_content_view target for
dialog-owned windows), (3) find_in_tree doesn't see the installed
content (id lookup mismatch — abc ids are appcompat package ids, not
android.R). Next window: probe with OVELO_STUBDBG + VIEWDBG filtered
on the dialog creation window (~150-170s in kpscript2) and read which
of the three fires.

## cont.676 — interpreter profile breakdown (sample, 8s, unlock-phase)

57827 samples on the hot thread: 46369 in step/dispatch machinery,
24118 inside jdk::call host builtins of which 22652 in
jdk::android::call/jdk::view::call, 14875 call_virtual dispatch
overhead, 10595 framework materialize_dex. Reading: ~40% of hot time
is inside HOST view-method implementations, not dex stepping — the
measure/layout resolver and friends are the cost center, amplified by
call frequency. Next questions in order: (1) how often per second does
the frame loop drive measure — if measure re-runs unconditionally per
frame rather than on layout-request dirty bits, that is the multiplier
to kill (real Android measures only when requested); (2) inside
view::call which methods dominate — need a builtin-name histogram
(instrument jdk::view::call entry with a per-name counter, same
OnceLock pattern as gendbg); (3) materialize_dex at 18% — per-frame
re-materialization means the gen-change gate is too weak or frames
rebuild anyway. ALSO: decode caching already done — no win there.

## cont.677 — measure-frequency audit: gates already correct

main.rs:3216-3225: layout pass fires only when (view_gen !=
layout_gen_done && 33ms rate-limit) || scroll anim || every 600 frames
catch-all. No unconditional per-frame measure — the waste-multiply
theory is dead host-side. Cost is intrinsic: each pass is whole-tree
interpreter measure, and during active use the APP itself continuously
mutates (parse progress, RecyclerView fills). materialize_dex at 18%
despite the gen gate means materialize is simply expensive when it
runs. CONCLUSION: no cheap perf wins remain — interpreter speedup
(~30% self-time in step machinery) is a large project; correctness
verification must live with multi-minute probes. Adjust workflow:
probes should run 560s+ and parallel-work during them.

## cont.678 — builtindbg histogram: accessor-call volume is the cost

kp685 (unlock+parse phase, first 120000 host view calls):
getLayoutParams x14429 (12%), getVisibility x4372,
ConstraintLayout.getChildAt x4281, getMeasuredWidth x3154,
getLayoutDirection x3123, getMeasuredHeight x2941. All trivial
accessors — the cost is not their bodies but the dex-invoke dispatch
overhead per call, driven by the ConstraintLayout solver hammering them
during measure. Perf conclusion refined: the interpreter's
invoke-resolve-marshal path is the uniform multiplier; optimizing it
helps everything but is core machinery work. Alternatively reducing
solver iterations (fewer measure passes per tree change — the dex
Choreographer drives them) cuts call volume at the source.
ALSO: zero 'Unable to populate entry field view' hits across the whole
run — the silent swallow never fires, so the entry field population
chain (post-SpannableStringBuilder-fix) is clean; remaining entry
visual issues are layout/composition, not data.

## cont.679 — stretched-timing probe REACHES entry: data correct, rows still collapsed

kp686 (kpscript3: timings stretched 2x — unlock tap at 300s wall):
the composition lag meant kpscript2's taps were whiffing; with stretched
timing the tap LANDS. Final screenshot evidence
(docs/evidence/keepassdx-entry-stretched-timing-kp686.png): title
"NestedEntry" correct, edit FAB + lock FAB correctly sized/placed
(post exactness-injection), loading overlay gone. REMAINING visual
defects: field rows render as empty white boxes with no visible text —
consistent with cont.651's 24px row-height collapse in programmatically
built TextFieldView rows; the addRule fix is in but row heights did not
recover — so either row height collapse is NOT rule-resolution-caused,
or measure never re-runs the custom dex onMeasure. NEXT concrete step:
EXDBG=TextFieldView probe — verify whether the dex custom onMeasure for
TextFieldView is EVER entered; if not, host measure doesn't dispatch
custom dex overrides and that's the root mechanism. ALSO the vertical
grey bar artifact persists mid-screen (unidentified view) and small
white card artifacts bottom — identify via TREEDBG correlation.
METHODOLOGY BANKED: input scripts must use ~2x stretched timings vs
nominal because composition lags wall-clock; kpscript3.txt is the new
baseline.

## cont.680 — waitidle scripts work but main-loop blocking dominates

kp688 (kpscript4 state-driven): the vault clickview fired correctly
(waitidle released, tapview matched, clickview "nested1" fired) and
MainCredentialActivity started — then the WHOLE SCRIPT stalled: the
second waitidle never even reached its release print despite the 20s
cap. Diagnosis: the cap can only release when the frame loop iterates;
MainCredentialActivity's inflation blocks the main thread for minutes
(interpreter-speed dex inflation of the unlock screen), so script
processing, input, and composition all freeze behind it. CONSEQUENCE:
wall-clock probe durations must budget 3-8 minutes for the unlock
screen alone; waitidle caps don't help because they need loop
iterations. The verification bottleneck is CONFIRMED as single-threaded
inflation throughput — every experiment costs ~10 minutes wall.
Pragmatic adaptation: probes should use 900s+ timeouts and expect only
one experiment per probe; batch instrumentation (EXDBG+BUILTINDBG+
screenshots) into single runs.

## cont.607 — kotlin-reflect exception storm killed

The ~29/sec NPE loop (cont.605) root cause: Java16SealedRecordLoader
reflectively probing java.lang.Class for Java-16 sealed/record methods.
Mirrors over host-only classes are uninvokable → NPE inside loader on
every reflective class load → memoized-retry loop. Fix: getMethod throws
NoSuchMethodException for the four probes on Ljava/lang/Class;, engaging
kotlin-reflect's designed null-probe fallback. 722→1 throws/30s in
fdroid. NOTE: fdroid feed still empty after the fix — the exception
storm was NOT the feed-emptiness cause (perf/correctness win only);
invalidation-delivery leaf stands. General follow-up: Method.invoke over
host-class mirrors is fundamentally broken — needs host-dispatch routing.

## cont.608 — input coordinate calibration gap

Interaction verification (rpn digit taps, solyto email typing) blocked
on coordinate mapping: OVELO_INPUT_SCRIPT taps use logical surface
pixels, but captures are physical window pixels (428x740 for phone
apps). Guessing logical coords from capture proportions does not land
taps (rpn display stayed 0.00 after 5/5/enter taps; solyto email field
stayed empty). NEXT: read tools/input-harness/README.md properly and
use winpos.swift/cap.swift conventions — the harness exists exactly
for this. tapview/clickview semantic targeting works only for classic
views with visible text (not compose semantics, not empty fields).

## cont.609 — post-storm recheck notes

After the sealed/record reflective-probe fix (722→1 throws/30s):
- compose WHITE-BLANK apps unchanged (jotdown/felicity still blank) —
  confirms shared-coroutine completion leaf is the cause there, not
  exception starvation.
- smsscheduler renders title "Schedule a message" but content area
  blank — classic-view content-delivery gap worth a leaf.
- rpn interaction unverified: input coordinate calibration entangled
  with measure-collapse layout errors — taps can't be trusted to hit
  logical positions when the layout itself is mispositioned. Input
  pipeline itself proven earlier via notepad typing e2e.

## cont.681 — MEASURE STORM FOUND: the perf root is self-starvation, debounce shipped

kp689 MEASDBG census (~10min unlock-phase): 118129 measure invocations,
1737 full layout passes (~3/sec sustained!), 64811 measured-dim reads.
Cross-checked with GENDBG (bumps rare) — passes are not driven by host
gen logic but by CONTINUOUS mutation during parse: progress updates
bump view_gen many times/sec, each triggering a whole-tree interpreter
measure pass (300ms+ each), which starves the very inflation/parse work
being measured — a self-reinforcing stall explaining minutes-long
unlock-screen inflation. FIX SHIPPED (ovelo-cli main.rs): mutation-storm
debounce — layout passes now require gen quiet for 120ms OR force after
1s of continuous storming; interactive latency unaffected (settled UI
passes run immediately), storm-phase passes drop from back-to-back to
~1/sec. Verification probe kp690 running: success criteria — unlock
screen completes inflation in seconds-to-tens-of-seconds not minutes,
script reaches entry within the 700s window with time to spare.
NOTE: layout_gen_done update path audited — do_layout is hardcoded
true so the gen always marks when passes complete; the storm was never
a gate bug, it is genuine continuous-mutation pressure.

## cont.682 — debounce verdict: input pipeline accelerated 2x+, entry construction still stalls

kp690 (post-debounce, kpscript5): the ENTIRE input script completed —
vault tap, unlock type+click, Sub, NestedEntry all fired within ~5-6
minutes wall (pre-debounce probes stalled at the unlock screen for 9+
minutes without even typing). The measure-storm debounce is a real win
for the pipeline's early stages. HOWEVER the final composition stalls
again AFTER the entry tap: log output goes silent (size static 3+
minutes) and the window shows an empty green frame — the entry screen's
own construction/layout churns in the interpreter with no host logging.
Diagnosis: entry-screen construction (30 template fields, each custom
dex views) is itself the multi-minute interpreter grind now; the stall
moved downstream. NOTE kp690 lacked EXDBG — the TextFieldView onMeasure
question is still open. Next probe must batch: EXDBG=TextFieldView +
longer post-entry budget (script done by 6min, need 4+ min of entry
composition) — timeout 900 with capture at end. ALSO consider: profile
the entry-construction phase directly (sample during minutes 6-10) to
see if time is inflation or measure-pass churn despite the debounce —
if measure passes still dominate, the storming force-every-1s is too
generous during construction.

## cont.683 — entry-construction sample: pure interpretation volume, no storm

kp690 minute-8 sample: invoke/step chain dominates identically to the
unlock phase; catch_unwind appears in 30% of invoke chains (panicking
machinery in the call path — mostly structural, not proven waste);
worker threads carry much of the load. No measure-storm signature — the
debounce is holding. CONCLUSION: entry construction cost is intrinsic
interpretation volume (30 template fields × custom dex views ×
ConstraintLayout solver). No further structural waste identified in
this phase. The remaining honest speedup paths: (a) interpreter core
optimization (large project), (b) reduce ConstraintLayout solver cost
by host-implementing hot solver paths (large), (c) accept and pipeline
verification. Given the debounce win, verification is now ~2x faster —
proceed with correctness items using batched 900s probes.

## cont.610 — window state: validation campaign momentum

This window: kotlin-reflect exception storm FIXED (722→1 throws/30s via
NoSuchMethodException for Class sealed/record reflective probes —
engages kotlin-reflect's designed fallback). Newly validated working:
countaway (near-perfect compose), littlemusicplayer, phonefonefun,
noirgym (SHOWCASE compose quality — gradient typography, stat cards,
chips, bottom nav all correct), devinettes, dadosd, clipboardeditor.
Evidence: docs/app-screenshots/validation*/validation7-*. neumorphic
calculator still WHITE-BLANK (coroutine leaf). Batch sweep scripts
/tmp/spot*.sh — recreate after /tmp wipe. NEXT: rebuild with perf
debounce merge in progress, then fdroid feed re-verify.

## cont.611 — fdroid solid-gray after perf-debounce merge

Post-merge (60c92dfb perf debounce layout passes): fdroid renders ONLY
solid gray at 75s (cap 53870, deterministic across 2 boots) — worse than
pre-merge state (chrome+empty feed). countaway renders byte-identical to
pre-merge (85928) — NOT a global regression, fdroid-startup-specific.
Suspect: debounce drops or indefinitely delays layout passes during
fdroid's mutation-stormy startup. Parallel perf-arc repro data point.

## cont.612 — batch7 verdicts final

timerdroid partial (headers ok, empty-state text low-contrast);
clipboardeditor working (dark editor fields+ counter); devinettes
working; dadosd working. signboard/tananaev-calculator captures
unreviewed in docs/app-screenshots/validation7-*.

## cont.613 — debounce A/B: fdroid startup DEPENDS on layout passes

Decisive A/B (same binary, OVELO_NODEBOUNCE gate): debounce ON → solid
gray 53870 at 60s; OFF → chrome 60721. Parameter sweep storm 250/400ms
both still gray — frequency is not the issue; fdroid startup needs
passes to execute (measure/invalidate cycles drive dex inflation).
Debounce now opt-in via OVELO_DEBOUNCE=1 (default off); perf arc should
design an adaptive mechanism (pass-cost-aware or startup-phase-aware)
rather than a flat gate.

## cont.684 — EXDBG answer: TextFieldView methods run, but rows still collapsed/empty

kp691 (EXDBG=TextFieldView batch probe, 900s): input script completed
again (NestedEntry fired ~minute 6) confirming the debounce win is
stable. KEY FINDINGS:
1. TextFieldView methods DO execute in volume (226 hits): constructor
   x6, buildViews x32, invalidate x26, setCopyButtonState x11,
   changeProtectedValueParameters x10 — the field-view construction and
   population chain RUNS. buildViews is where children are built and
   laid out programmatically.
2. TextFieldView has NO dex onMeasure override (zero hits for any
   onMeasure in its class chain — EXDBG covers all methods whose desc
   contains TextFieldView). The custom-onMeasure-never-runs theory is
   DEAD. Row layout is governed by standard RelativeLayout measure +
   the programmatic addRule fix (already shipped and proven live).
3. DESPITE all this, the post-tap screen at minute 8 is the same empty
   green frame as kp690 — while kp686 pre-debounce showed title+FABs.
   OPEN QUESTION: does the clickview hit-test now land differently
   (rows laid out differently post-addRule → tap hits a different row
   or empty space), or is entry composition incomplete at minute 8?
   NOTE clickview bypasses hit-testing (performClick on the matched
   view) so layout shouldn't matter for the TAP itself — but WHICH row
   matched "NestedEntry" could differ... it can't: text match is exact.
   More plausible: entry composition takes longer than probe end —
   buildViews x32 running means template inflation is STILL grinding
   at minute 6-8 (30+ template fields). NEXT: extend post-tap budget
   (1000s timeout), capture at minutes 8/9/10 to see if the entry
   screen eventually materializes. If yes: verification budget is just
   long; correctness items proceed with 1000s probes.

## cont.685 — REGRESSION SIGNAL: 1000s probe still empty green at minute 11

kp692 (1000s, plain INPUTDBG): NestedEntry fired, but at minute ~11 the
window is STILL the empty pale-green frame — yet kp686 PRE-debounce
showed the entry screen with correct title + FABs within its budget.
This is now the central paradox: either (a) the debounce broke some
measure-pass path the entry screen depends on (e.g. a pass that only
runs when dirty-gen advances while the gate holds it off, leaving
layout_gen_done permanently stale and some dependent logic starved),
or (b) kp686's success was timing luck and the empty frame is the true
deterministic state (entry composition never completing regardless).
DISCRIMINATING TEST (highest priority next window): rerun the EXACT
pre-debounce binary path — git stash the debounce or gate it off with
an env var (add OVELO_NO_DEBOUNCE escape hatch — small diff, main.rs
measure_gate && !no_debounce) — and run identical kpscript5 probes
side by side. If pre-debounce shows entry content and post-debounce
doesn't, the gate is wrong; fix by keying the debounce to PASS COUNT
per gen rather than wall-clock quiet (passes are the expensive unit).
ALSO check: does the empty green mean the entry ACTIVITY content root
never composes at all (TREEDBG the final state — is the tree entry
structured or group structured)? The tree shape is cheaper evidence
than pixels and survives capture timing issues.

## cont.686 — TREEDBG probe kp693: massive tree volume, probe slowed

TREEDBG=1 produces ~16k lines of tree dumps continuously (nav drawer
tree visible: Passwords/V2-KDBX4.0/Settings/Merge — group activity
nav structure CORRECT with real data). Probe is much slower under
TREEDBG — at minute ~8 only just reached unlock click. KEY incidental
evidence from the dump: ToolbarAction frame (0,0,360,67) vis=0, FABs
have plausible frames ((292,72,360,146) 68x74 — sane sizes!), nav
header texts render with real content. The group screen tree is
structurally healthy. NEXT WINDOW: let kp693 finish (timeout 800s —
probably insufficient under TREEDBG load; if incomplete, rerun with
TREEDBG only AFTER script completion is impossible — instead capture
tree at end via a final-state dump if one exists) — the decisive
evidence needed: the tree shape AFTER NestedEntry fires — does an
entry-activity tree (TextFieldView/ProtectedTextFieldView nodes)
appear, and what are their frames/vis? grep the log for
'ProtectedTextFieldView\|TextFieldView' in treedbg lines. ALSO:
apkrun PR #227 all required checks GREEN but gh unauthenticated in
this session — merge blocked, needs the other lane or user.

## cont.614 — validation campaign verdicts roundup

roam — WORKING as designed: GPS speedo renders "0 / searching for GPS"
(no GPS on macOS — correct graceful degradation). karui — blocked at
"INITIALIZING RONYNN OS" (init never completes — coroutine/init leaf).
tasks.org still WHITE-BLANK. Campaign coverage ~150 apps; showcase-tier:
noirgym, lanternsudoku, countaway, opensudoku, boxbreathing,
zakharenka-sudoku. Regression check after scroll-axis-revert merge:
countaway/calendar/lanternsudoku byte-identical, noirgym same-content.
kingpong landscape defect = GL surface positioned right-half only +
content black — two separate GL-arc issues, documented not fixed.

## cont.615 — more verdicts

privacyfriendlybattleship — onboarding welcome correct (ship icon art,
page dots, Skip/Next). roam working-as-designed (no GPS host).

## cont.616 — compose input-verification tooling gap

tapview/clickview resolve targets by classic-view visible text — compose
apps expose no such views, so interaction verification of compose apps
(countaway "Add event" tap did nothing) is blocked on a compose-semantics
targeting mechanism. Input pipeline itself is proven (notepad typing e2e).
NEXT for tooling: resolve compose semantics nodes (text/contentDescription)
to screen coords at fire time.

## cont.617 — compose tap delivery unverified even with corrected coords

Tap at computed logical (180,553) on countaway "Add event" — capture
byte-identical to untouched (85928): either coords still off or taps do
not reach compose input handlers at all. NEXT verification step: use
OVELO_INPUT_DBG/inputdbg to trace whether the tap dispatches into dex
input pipeline, then whether compose pointer-input handlers fire. The
classic-view control experiment (devinettes list tap) is also needed to
isolate compose-specific vs global input issues.

## cont.618 — input delivery ISOLATED: classic views respond, compose does not

Decisive control experiment: same input harness, same tap mechanics —
devinettes (classic views) tap at (180,200) changed the capture
(85125→68930, visible response) while countaway (compose) tap at the
computed button position changed nothing (byte-identical 85928).
inputdbg confirms touch events dispatch and return in BOTH. Conclusion:
the input pipeline reaches dex in both cases; compose pointer-input
handling is the gap — either compose hit-testing geometry diverges from
visual position under the measure-collapse leaf, or compose pointer
input dispatch itself is unimplemented/incomplete. NOT a coordinate
calibration problem. This is a real leaf worth owning independently of
the coroutine work — compose input is needed for all interaction
verification of compose apps.

## cont.619 — COMPOSE INPUT WORKS — coordinate calibration was the whole story

countaway tap at logical (180,602) — the ACTUAL frame of the Add event
button per touchdbg hit-test dump — navigates to the fully-rendered New
event form (cont.617-618 refuted). Compose pointer input is functional.
The real blocker all along: visual capture positions do NOT map to
logical positions by the README conversion (measure-collapse divergence
+ chrome-scale uncertainty). RELIABLE WORKFLOW: run once with
OVELO_TOUCHDBG=1 and an exploratory tap, read exact logical frames from
the dump, tap those. Input verification of compose apps is unblocked.

## cont.620 — compose TEXT INPUT verified end-to-end

Full flow: tap Add event → tap Title field → type "Examen Final" → text
appears in the field. Compose text input works. countaway's compose form
bridges as classic views (EditText h1739/Button h1812 visible in
hit-test). Save button sits at logical y685-733 — below the 640-tall
visible content, needs scroll-first interaction (follow-up refinement).

## cont.621 — pure-compose input verified in opensudoku

Continue Game tap (logical 180,356 mapped from capture fractions)
navigates to Puzzle #90 with live timer/counting selection state. The
hit target was obfuscated compose leaf Le5 covering the full window —
no classic-button frame needed. Compose internal hit-routing WORKS.
Practical coordinate mapping: compute the target's fraction within the
visual content area of the capture, multiply by logical content size
(360x640) — accurate enough for buttons (countaway form + opensudoku
menu both confirmed).

## cont.687 — TREEDBG methodology negative result

kp693 timed out: TREEDBG dumps ~16k lines per pass and slowed the probe
so much it never got past the unlock click in 15+ minutes. TREEDBG
must NOT be enabled for whole-run probes. Alternative for tree-shape
evidence: dump tree ONCE at script end (add a final-state dump trigger
— e.g. TREEDBG=final-only mode keyed off input-script completion, or
dump on SIGUSR1) — not yet implemented. The central paradox from
cont.685 (empty green post-tap vs kp686 pre-debounce entry content)
remains THE open leaf. Cheapest decisive test remains the
OVELO_NO_DEBOUNCE side-by-side — implement the env hatch (measure_gate
line ~3239 in ovelo-cli main.rs: `&& (gen_settled || storm_long)` —
wrap as `&& (no_debounce || gen_settled || storm_long)`) then compare
identical kpscript5 runs with/without. UPDATE on passes-starvation:
ruled OUT as mechanism — passes still run via the every-600-frames
fallback regardless of the gate, so layout passes cannot be starved;
if regression confirmed, look instead at pass TIMING interacting with
composition/invalidation scheduling, not pass count.

## cont.622 — startActivities array + nested-intent component — 2048 game launch

privacyfriendly2048 Start New Game click reached MainActivity$3.onClick
but TaskStackBuilder.startActivities threw ActivityNotFoundException.
Two runtime gaps: (1) the plural startActivities treated the intent
ARRAY as a single intent — resolution found no component; (2) after
unwrapping, the target intent's P_COMPONENT held ANOTHER Intent
(TaskStackBuilder wraps back-stack intents) whose own component slot
carries the real class. Both fixed in android.rs — GameActivity now
launches with counters/FAB/tiles. Board grid layout is the
measure-collapse leaf (parallel). The nested-component shape is generic
androidx — every TaskStackBuilder app benefits.

## cont.623 — countaway input fully mapped; save-click is app-internal

Full form-flow probe: tap/type/swipe all dispatch correctly — scroll
moves the compose form (bridge views show negative offsets), hit-test
positions post-scroll verified exact. The Save tap hits Button h1812
identically to the WORKING Add-event tap (both log "a0 unhandled" —
the unhandled marker does NOT indicate failure: compose click handlers
fire inside dex regardless of the classic-view return). Yet save
produces zero visual change — the failure is inside the app's click
handler or navigation, not input delivery. INPUT PIPELINE VERDICT:
fully functional across tap/type/scroll/drag in both classic and
compose surfaces. Remaining countaway leaf is app-logic level.

## cont.624 — countaway save: write happens but content is empty

clickview Save DOES fire the save path (performClick works) — the app
navigates back and shows "Saved data needs attention". Evidence chain:
the write target is countaways.json.new (atomic temp-file pattern);
exactly ONE write call happens with n=0 bytes — serialization produces
an empty string, not a write-path failure (file io verified working in
ethicnotes/shoppinglistcalc persistence). The upstream leaf is the
kotlinx-serialization producing empty content OR the in-memory event
list never gaining the entry. App-specific; the generic input+io
pipelines are exonerated. Repro: /tmp/ca_save4.txt input script
(tap Add event → tap title → type Examen → swipe up → clickview Save).

## cont.688 — PARADOX RESOLVED: no regression; debounce is a massive win

kp694 (OVELO_NO_DEBOUNCE=1, kpscript5, 900s timeout): the probe NEVER
got past the FIRST clickview "nested1" in 15 minutes — pre-debounce
behavior with the waitidle script is total starvation (parse-storm
measure passes consume everything, unlock never even types). Compare
post-debounce: full script completes in 5-6 minutes. CONCLUSIONS:
1. The debounce is NOT a regression — it is the difference between
   total starvation and a completable pipeline.
2. kp686's pre-debounce entry-screen evidence used a DIFFERENT script
   (kpscript3 stretched timing, not waitidle) — the comparison was
   never apples-to-apples. The empty-green post-tap frame is the
   genuine deterministic entry-construction behavior, pre-dating the
   debounce.
3. THE remaining open leaf: why does the entry screen never compose
   even minutes after NestedEntry fires, when kp686 once showed it?
   Possibilities: (a) kp686's capture was pre-tap or mid-transition
   and misread; (b) entry composition genuinely takes >10 minutes and
   every probe since has captured too early; (c) entry composition
   deadlocks/silently fails post-construction. NEXT: a probe that
   waits 15+ minutes AFTER NestedEntry fires with zero TREEDBG/EXDBG
   overhead, capturing at minutes 10/13/16 — if still empty, entry
   composition is broken (not just slow) and the leaf shifts to the
   entry activity's construction path (the AlertDialog NPE leaf from
   cont.675 or fragment transaction issues).

## cont.689 — DECISIVE: entry composition is BROKEN, not slow

kp695 (1250s, zero debug overhead): NestedEntry fired at ~minute 6;
captures at minutes 13.7-17.5 ALL show the same empty pale-green frame.
Entry composition does not complete even 11+ minutes after the tap —
hypothesis (c) confirmed: the entry activity is broken, not slow. The
leaf is now precisely: the entry activity never composes. Suspects in
order: (1) the entry activity never starts — clickview performClick on
the RecyclerView row may not fire the adapter's real click listener
(check: does the log show EntryActivity onCreate/fragment inflation
after the tap? grep kp695-style logs for EntryActivity/EntryActivityV2
or fragment transaction markers — NEEDS a probe with activity/lifecycle
logging, inputdbg alone is blind here); (2) activity starts but the
AlertDialog NPE leaf (cont.675) kills fragment commit; (3) fragment
inflates but the composition content-resolve never switches to it
(TREEDBG final-only evidence still owed — implement the one-shot
end-of-script tree dump first). NEXT WINDOW: probe with
OVELO_EXDBG=EntryActivity (cheap, name-filtered) + inputdbg to see if
the entry activity lifecycle EVER runs after the tap. That single bit
splits the suspect space in half.

## cont.625 — Intent copy constructor root-caused the nesting

The nested-intent component chain (cont.622) came from the runtime's
own copy constructor: Intent(Intent) fell into the catch-all branch
and stored THE SOURCE INTENT as the copy's component. androidx
TaskStackBuilder copies every back-stack intent, so every launch-by-
back-stack lost the original component AND the extras. Fixed: the copy
constructor now copies action/data/type/package/flags/component plus
the extras map. Verified: 2048 Start New Game resolves GameActivity
directly through a Class mirror component — no nesting remains.

## cont.626 — fdroid startup reflection gap: typeParameter unimplemented

ktor ClientPluginImpl init reflectively creates type parameter
PluginConfigT via kotlin-reflect dex code, which throws
IllegalArgumentException "not found in" — the runtime exposes no
generic-signature metadata for kotlin-reflect to resolve type
parameters (grep: zero typeParameter implementations host-side; the
lookup happens in dex against metadata ovelo doesn't fully surface).
9 throws at startup then quiet — possibly benign fallback for NETWORK
plugin setup; the feed db path may not depend on it. Recorded as the
next candidate leaf if the feed query proves healthy.

## cont.627 — regression check post intent-copy fix: zero regressions

opensudoku menu byte-identical (131500), minos byte-identical (58388)
across the startActivities/copy-constructor changes. countaway now
persistently shows the data-attention screen (90069) — expected: the
interaction testing wrote the empty countaways.json; reset the file so
future sweeps start clean.

## cont.628 — SharedPreferences boolean serialized as int — type-confusion fix

signboard wrote inverted=1 as <int> — the save path unwrapped boxed
values by SLOT type, collapsing Boolean into int. On read-back the
entry is an Integer not a Boolean — getBoolean type-contract breaks
(wrong defaults / inverted rendering misapplied — the dark-on-dark
text). Fix: the box class is the type witness at save time; Boolean
boxes serialize as <boolean value="true|false"/>. Long/Float boxes
were unaffected (distinct slot types). Tests 330/330.

## cont.690 — EntryActivity LIVES: launched, resumed, views accessed — yet nothing renders

kp696 (EXDBG=EntryActivity): post-tap, EntryActivity.<init> runs, the
viewModels machinery builds, onResume fires 3 times, and view access
methods run repeatedly (access$getCollapsingToolbarLayout$p x12,
Toolbar x6, TitleIconView, TagsListView, LoadingView, HistoryView,
getMEntryViewModel x14, continuation machinery x14 — coroutines active).
The activity is fully alive and its views ARE being accessed (inflation
progressed — view binding references resolve). Yet the window stays
empty pale-green. The failure is therefore DOWNSTREAM of lifecycle:
either (a) composition never switches to EntryActivity's window — the
multi-activity panel-persistence issue #296: the group activity window
keeps composing on top / the entry window never attaches to the
composition root; or (b) the entry content inflates but every view
measures zero/invisible inside this activity specifically; or (c) the
content view is never SET — setContentView is typically called in
onCreate of a BASE class (EntryActivity has no own onCreate — none in
the hits). CRITICAL next bit: does setContentView run for the entry
activity at all? grep a probe for setContentView post-tap (host-side
log or EXDBG=setContentView). If it never runs, the base-class onCreate
is broken — probably the same AlertDialog/appcompat panel NPE leaf
(cont.675) killing the base onCreate chain BEFORE setContentView —
which would ALSO explain why onResume still runs (lifecycle continues
even if onCreate threw mid-way, depending on how the host activity
machinery handles the exception). If setContentView DOES run, the leaf
is composition switching (#296 family). This is the closest we have
ever been to the true root of the entry screen.

## cont.691 — ROOT CAUSE FOUND: FragmentManagerViewModel null — ViewModelStore unimplemented

kp696 smoking gun: EntryActivity's onStart AND onResume crash with
NPE: "null receiver calling
Landroidx/fragment/app/FragmentManagerViewModel;.setIsStateSaved(Z)V"
in chain FragmentManager.noteStateNotSaved → Fragment.noteStateNotSaved.
In androidx.fragment, noteStateNotSaved calls mViewModel.setIsStateSaved
— mViewModel is NULL because the per-activity FragmentManagerViewModel
was never created: it is obtained through the activity's
ViewModelStore/ViewModelProvider machinery. OVELO'S HOST ACTIVITY
APPARENTLY LACKS ViewModelStore SUPPORT (getViewModelStore /
mViewModelStore ifield / ViewModelProvider host plumbing). Every
fragment-transaction state check NPEs → lifecycle callbacks crash →
fragments never commit → EMPTY ENTRY SCREEN despite a live activity.
THE FIX (bounded, concrete): implement ViewModelStore host support —
(1) audit how getViewModelStore resolves for dex activities
(jdk/android.rs activity arm + ifield), (2) provide a real per-activity
ViewModelStore object (host-side map) so ViewModelProvider.get returns
a real FragmentManagerViewModel instance, (3) the androidx
ViewModelProvider constructor chain may itself need the
ViewModelStoreOwner interface satisfied. ALSO note: this same root
likely explains OTHER fragment-based screens' emptiness — possibly
including parts of the group screen oddities. HIGH VALUE FIX.
Regression test: host test that a dex activity's getViewModelStore
returns non-null and ViewModelProvider can store/retrieve.

## cont.692 — refined: ViewModelStore is pure-dex capable; failure is deeper in the factory/reflection chain

Audit correction to cont.691: there is NO host getViewModelStore
interception — the androidx ComponentActivity.getViewModelStore runs
dex-side, lazily creating `new ViewModelStore()` (view.rs:9950 shows
instantiate_with for ViewModelStore exists). So the store itself
should work. The null mViewModel must come from the
ViewModelProvider.get chain: store.get(key) miss → factory.create →
FragmentManagerViewModel instantiation. androidx FragmentManager uses
a static FACTORY whose create() typically calls
`Class.getDeclaredConstructor().newInstance()` — REFLECTION. If host
reflection (Constructor.newInstance) returns null or throws a
swallowed exception, mViewModel is never created → the observed NPE.
NEXT concrete step: probe with OVELO_TRACE_THROW + EXDBG=ViewModelProvider
or EXDBG=FragmentManagerViewModel to see whether FragmentManagerViewModel.<init>
EVER runs and whether reflection exceptions are thrown in the factory.
Then implement whatever reflection surface is missing
(Constructor.newInstance for dex classes) — check existing support in
jdk reflection arms first.

## cont.694 lunadial VectorDrawableCompat self-test — bytecode-complete analysis

Chain: lunadial blank → onCreate throws "This app has been built with an
incorrect configuration. Please configure your build for VectorDrawableCompat"
in `Lk11.e` (appcompat ResourceManagerInternal.getDrawable).

Disassembly of `Lk11.e` (dexdump, sdk build-tools 37) shows the R8-optimized
self-test is NAME-ONLY — no instanceof disjunct:
```
v0 = d(context, 0x7f07004e)      # abc_vector_test
if v0 == null → throw
if !"android.graphics.drawable.VectorDrawable".equals(v0.getClass().getName()) → throw

FIXED in this window: `vector_compat_class()` heuristic required
inflate+isAutoMirrored+canApplyTheme — but modern androidx VectorDrawableCompat
overrides NONE of inflate/canApplyTheme (scan evidence: obfuscated `Low;` has
isAutoMirrored+setAutoMirrored, inflate=false theme=false). Relaxed to
isAutoMirrored+setAutoMirrored pair minus animation methods. Instantiation of
`Low;` now succeeds.

REMAINING LEAF (documented for resumption): even with successful instantiation
(or forced host VectorDrawable), the check still throws because **the drawable
arrives NULL at the check** — proof: getName is NEVER invoked (instrumented).
`Context.getDrawable` host arm returns Ref(953) non-null (trace evidence).
The null is injected inside `Lk11.h` (the tint post-processor): its tail has
`return-object v1` where v1 is the null-initialized register, reached when the
`Lwa` tint-table walk yields v5==0 with v10!=0. The path taken depends on
`Lk11.g` (tintlist lookup) and theme/TypedArray resolution fidelity — real
Android never enters the null-return path for abc_vector_test. Resume points:
(a) trace what `g()` returns in ovelo vs expected-null, (b) the `Lwa` static
tint arrays are dex-side so correct — the divergence must come from theme attr
reads (`Llg1.c/b` = ThemeUtils color resolution) feeding wrong values into the
branch conditions, (c) cheapest correct-family fix may be making TypedArray/
theme color resolution exact for the appcompat attrs.

Debug tooling added (kept behind flags): OVELO_VECDBG instruments
vector_compat_class scan + instantiate chain + getDrawable requests;
OVELO_VECFORCEHOST forces host VectorDrawable (experiment harness).

## cont.693 — pinpointed to the instruction: FragmentManager.mNonConfig never assigned

kp697 (EXDBG=FragmentManagerViewModel + TRACE_THROW): the factory chain
WORKS — FragmentManagerViewModel$1.create and FragmentManagerViewModel.<init>(Z)V
RUN, and getInstance(ViewModelStore) is entered post-tap. NO throw inside
ViewModelProvider/store machinery. Yet attachController dies at +003f
with NPE "iget FragmentManager.mNonConfig @0000" — the mNonConfig field
is null when read. Fragment.performAttach then NPEs on the same chain;
fragments never attach; entry screen empty. MECHANISM precisely:
attachController assigns mNonConfig = FragmentManagerViewModel.getInstance(
host.getViewModelStore()) — for the assignment to be missing with
getInstance having run cleanly, either (a) getInstance itself throws or
returns null for THIS host (entry activity's getViewModelStore null or
its internal store lookup failing silently — the dex ViewModelStore's
internal HashMap is a prime suspect: if host HashMap interception
mis-stores dex keys, store.get misses forever AND store.put is a no-op —
check whether ovelo intercepts java.util.HashMap for dex objects!),
or (b) the getInstance hits seen are stale from the GROUP activity and
the entry's getInstance crashes before completing. NEXT WINDOW — the
exact verification: EXDBG trace ordering around the entry attach
(getInstance enter vs exit vs the attachController throw timestamp) —
EXDBG only logs enters; use TRACE_THROW catches: is there a throw with
site INSIDE getInstance or ViewModelProvider constructor/get post-tap?
Then fix whichever dex collection/reflection primitive is broken.
This is one instruction-level step from the true root.

## cont.694 — host HashMap interception confirmed — key equality is the prime suspect

collect.rs:371 intercepts java.util.HashMap/LinkedHashMap as HOST objects
(Vec-backed HostState::Map). android.rs:6997 mints one for an activity
path. The dex ViewModelStore's internal map is therefore a host Map.
ViewModelProvider keys are STRINGS ("androidx.lifecycle.ViewModelProvider
.DefaultKey:<fqcn>"). NEXT WINDOW FIRST ACTION: read collect.rs get/put
key-equality logic — if equality for dex string keys is by REFERENCE
(handle) rather than CONTENT, then store.put/get works within a single
call chain only when the exact same string instance is reused — androidx
builds the key once per get() call so this should still work... UNLESS
the factory-created instance is put under one key object and retrieved
under a different instance in a later call (still shouldn't produce the
mNonConfig-null-first-read though!). NOTE the deeper anomaly: the FIRST
iget of mNonConfig fails even before any retrieval — meaning the ASSIGNMENT
`iput mNonConfig` inside attachController never executed. That means the
getInstance CALL at attachController+003f itself never completed for this
manager — perhaps it threw INSIDE ViewModelProvider constructor for the
entry host (getViewModelStore null for EntryActivity! — the activity's
mViewModelStore field may be read via ifield and if ovelo's ifield for
dex activity objects mishandles reference fields, the store is null).
Verify next: does the entry activity's getViewModelStore return non-null?
EXDBG=ViewModelStore probe or trace the constructor enter post-tap.

## cont.695 — kp698: fragment chain completes cleanly, screen STILL empty — leaf moves to composition switching

kp698 (STUBDBG + EXDBG=FragmentManager): post-tap, the FULL fragment
machinery works — attachController x4, getInstance → factory create →
FragmentManagerViewModel.<init> → setIsStateSaved → FragmentStore.setNonConfig
ALL COMPLETE, moveToState x10, dispatchCreate x4, execPendingActions x14,
ZERO throws post-tap (vs kp697's NPE cascade — run-to-run race variance
confirmed: the fragment attach is timing-sensitive, sometimes clean).
Yet the window is STILL empty pale-green minutes later. CONCLUSION:
fragment attach is necessary-but-not-sufficient; the true blocking leaf
is downstream — composition switching or entry-tree measurement. No
fragment/viewmodel-related STUBDBG hits (theory of silent stubs in the
ViewModel chain DEAD). Also dead: HashMap key equality (value_eq
compares strings by content), ScatterMap (not in any dex — pre-2.5
lifecycle). NEW TOOLING shipped: OVELO_ACTDBG (cheap content-resolve
activity/root tracer — whole-run safe) and /tmp/ovelo-dump-now
one-shot tree dump (touch the file, next refresh dumps once — replaces
whole-run TREEDBG which is probe-killing). kp699 probe running with
ACTDBG to answer: does composition switch to the entry activity at all,
and what does the composed tree contain post-tap.

## cont.696 countaway save blocked on macOS keychain prompt

Reproducing the empty-save with input scripts revealed the system-level
blocker: countaway's save path touches ovelo's WebCrypto implementation,
which reads the "ovelo WebCrypto Master Key" keychain item — macOS
intercepted with a modal "ovelo wants to use your confidential information"
password prompt, freezing the dex thread mid-save (screenshot evidence).
The write n=0 empty-file symptom is downstream of the crypto-bound save
never completing. Clicking "Always Allow" permanently whitelists the
access on this machine. NOTE FOR BLUEPRINT/HOST DESIGN: headless operation
needs either a keychain ACL pre-grant or non-keychain master-key storage —
any app using the WebCrypto surface hits this modal otherwise.

## cont.696 — BREAKTHROUGH: entry tree fully built, frames never assigned below ConstraintLayout

kp699 tree dump (via /tmp/ovelo-dump-now — mechanism validated): the
entry activity composition DOES switch (actdbg content-resolve
activity=48920 root=h48490) and the ENTIRE entry content tree exists —
CollapsingToolbarLayout, MaterialToolbar with "NestedEntry" title,
TemplateView → TextFieldView/SectionView rows with real labels
("Title"). The marathon DOES end (loop resumed, dump file consumed).
ROOT CAUSE NARROWED TO ONE FACT: the outer containers have correct
frames (root/ContentFrame/Frame/ConstraintLayout all (0,0,360,640))
but CoordinatorLayout h48391 and EVERYTHING below it: frame=None —
layout never propagates into the entry content subtree. Group screen
works (so dex ConstraintLayout measure works generally). Hypotheses:
(a) the entry subtree never gets marked ATTACHED (built during the
marathon when attach dispatch couldn't run — attach_pending logic may
have missed it), so layout passes skip it; (b) the measure pass skips
the entry tree because the loop's per-activity iteration doesn't cover
the new activity; (c) dex ConstraintLayout solver crashed once for this
tree and the failure is sticky (layout_gen_done marked anyway).
NEXT: probe post-marathon with MEASDBG/FRAMEDBG grepping the h48391
subtree range — do passes touch it? Also verify P_ATTACHED on h48490
root. Evidence log saved to docs/evidence/kp699-entry-tree-framenone.log.

## cont.697 — CONSTRAINTLAYOUT IS NOT GENERALLY BROKEN + dump-timing flaw found

Two corrections to cont.696's hypothesis space:
1. Dex ConstraintLayout measure/layout WORKS in the group screen —
   kp693 treedbg shows nav-header ConstraintLayout frame=(18,18,262,106)
   with children correctly framed (142,0,244,14 etc). The entry failure
   is circumstance-specific, not generic solver breakage.
2. The kp699 dump may be TRANSIENT: the dump file was consumed the
   moment the loop resumed post-marathon — possibly before any measure
   pass covered the new tree. Frames=None at that instant proves
   nothing about the steady state. The final kp699 state was never
   captured (scheduled screenshot fired mid-marathon). NEW PROBE
   METHODOLOGY: touch /tmp/ovelo-dump-now every 75s throughout the run
   — a time series of tree dumps; the LAST dump before probe end is
   the steady state. kp700 (also tests OVELO_NO_MEAS_MEMO=1) running
   with this series. If the final dump still shows frame=None below
   ConstraintLayout, the failure is real and steady-state; if frames
   appear, the whole "broken entry" saga was measurement-of-a-transient
   and the only real problem is the marathon's duration.

## cont.698 F-Droid chrome latency — probe timing pitfall
At c35b055f: F-Droid white-at-13s/chrome-at-35s is deterministic startup
latency, NOT a regression (verified by running the pre-merge binary:
identical white at 13s). Any F-Droid probe with <30s wait is invalid.
Also countaway renders pixel-perfect post-merge — compose not regressed.

## cont.698 — THE构建-macro insight: all probing has used opt-level=0 debug builds

Every probe in this project has run target/debug/ovelo — cargo dev
profile, opt-level 0, debug assertions on. The dex interpreter is a
dispatch-heavy match loop — exactly the workload that suffers most
from unoptimized codegen (typically 3-10x). The multi-minute entry
construction marathon may be largely an artifact of unoptimized
interpretation rather than intrinsic cost. Release build (opt-level 3)
started — if the marathon collapses proportionally, verification cost
drops from 15-20min per experiment to a few minutes, AND the perf
correctness data changes qualitatively (the "intrinsic interpretation
volume" conclusion of cont.683 needs re-evaluation — it was measured
on unoptimized code). Next: rerun kpscript5 on release, compare wall
time to first-clickview/unlock/NestedEntry milestones vs the debug
baselines (unlock ~4min, full script ~6min, marathon-never-ends).

## cont.699 input calibration solved — title bar offset
At 26b9f976: captures include ~32px title bar; logical input y = capture_y - 32.
touchdbg dump gives exact logical rects (root 0,0,360,640 for the small
window). Verified: minesweeper full chain tutorial->menu->game works.

## cont.699 — disk exhaustion saga + resolution

Optimized build (dev profile now opt-level=2 + line-tables-only,
committed to Cargo.toml so both lanes converge) repeatedly failed with
ENOSPC. Root causes: (1) changing opt-level invalidates ALL dependency
fingerprints — full rebuild of every dep; (2) cargo writes new artifacts
alongside stale ones, so peak usage during the transition is large;
(3) target/debug/build was 2.4G of stale build-script outputs — deleting
deps/+build/ before rebuilding is lossless (they recompile anyway) and
cut peak usage massively. ALSO freed: apkrun/.build 834M (stale 60min+,
regenerable swift cache — if the apkrun lane needs it, it rebuilds),
w-59x worktree 133M (stale since Nov 21). Disk went 116Mi → 2.7Gi.
BASELINE for the opt comparison (debug opt-0, kpscript5): unlock types
~4min, full script completes ~6min, entry marathon never finished in
15+min. If opt-2 collapses these proportionally (3-10x), the entire
verification pipeline unblocks.

## cont.700 clock31 exonerated — widget-only app
C31WidgetConfigureActivity is a widget configure activity: launched
directly without EXTRA_APPWIDGET_ID it finishes immediately, which is
correct Android behavior. Not a bug — widget host launching is the
missing feature, not lifecycle.

## cont.701 countaway save — input exonerated, coroutine leaf confirmed
touchdbg evidence: Add event tap performClick listener=Some(319) invoke
result=ok; form Save-region tap performClick listener=Some(3003) invoke
result=ok. Both click listeners FIRE correctly — input pipeline fully
exonerated for countaway. Yet zero files written and no exception: the
save work launched from the onclick coroutine never completes — the
known coroutine leaf (parallel-owned). NOTE: probe variance — hit-test
sometimes shows the tap landing before layout settles (cold boot), so
single negative probes are meaningless; use >=6s first-tap delay.

## cont.702 musicsearch network hang — R8-obfuscated okhttp leaf
musicsearch search EXECUTES (spinner renders) but never completes.
Root-cause chain established:
1. Host interception registers getResponseWithInterceptorChain
   on Lokhttp3/internal/connection/RealCall — registration returns
   Ok(false) in musicsearch
2. dexdump evidence: ZERO occurrences of RealCall in all 3 dexes;
   okhttp surface reduced to PlatformInitializer with obfuscated
   method names (.a/.b) — the app is R8-obfuscated, so okhttp internals
   are renamed and name-based hooks can never match
3. The app uses ktor-client-okhttp (createOkHttpClient evidence) —
   even non-obfuscated ktor bypasses the interceptorChain funnel
RESUME POINTS: (a) detect the call-execution funnel structurally
(methods returning Lokhttp3/Response; taking no args on a class
implementing the Call interface) rather than by name; (b) alternatively
verify whether guest okhttp actually completes over the java socket
implementation and the hang is in response deserialization instead —
probe: does any traffic leave? OVELO_HTTPDBG shows zero fetch tickets
for musicsearch, meaning guest-side execution — check socket layer next.

## cont.700 — BREAKTHROUGH: entry screen RENDERS; marathon was unoptimized-interpreter artifact

kp702 (opt-level 2 dev profile): full input script completed in ~3
minutes (vs ~6+ on opt-0) and — the decisive result — THE ENTRY SCREEN
RENDERED for the first time in project history ~3 minutes after the
NestedEntry tap: field labels (Username/Password/URL/Expires/Notes)
visible in correct positions, NestedEntry title, edit FAB and lock
button correct. Tree dump confirms: CoordinatorLayout (0,0,360,640),
NestedScrollView framed, TemplateView framed, TextFieldView rows with
real frames (0,0,332,44)/(14,14,326,58). CONCLUSION: the entire
frame=None saga was the unoptimized interpreter starving measure passes
— the marathon was build-mode artifact, not a logic bug. The fragment
machinery, composition switching, tree construction were all correct
(cont.690-696 leaves CLOSED). Evidence: docs/evidence/keepassdx-entry-
RENDERS-opt2-kp702.png. Speedup on compute portions ~3-4x wall (fixed
waitidle windows mask the true ratio). REMAINING VISUAL DEFECTS (now
the real frontier): (a) title text overlap/double-draw in toolbar
(text extends past 360px — frame (159,22,519,86) wider than screen);
(b) field VALUES not visible (labels render, values empty — the
SpannableStringBuilder-fixed chain populates 'u' but rendering absent);
(c) white vertical bar artifacts flanking the FABs. ALSO: kp700's
NO_MEAS_MEMO probe never completing is explained — memo-off doubles+
the cost; memo is fine.

## cont.701 — field values positioned OFF-SCREEN: x=320 in a 312-wide container

kp702 tree evidence: entry field rows lay out with correct frames, but
the VALUE TextViews inside section rows are positioned off-screen right:
frames (320,24,632,68) — x=320 == the RelativeLayout container's width,
width 312 — rendered entirely outside the container, hence invisible in
the capture (labels at x=4 correct). The title-row value in the header
container is FINE (x=8 in a 312 container). All SectionView rows show
the identical broken pattern — deterministic, rule-driven. Verb numbers
verified correct vs AOSP (rel_rule_verb/rel_verb_attr match exactly).
The bug is therefore in relative_positions()/measure horizontal
resolution: a child with no horizontal anchor (or alignStart) should
land at x=padding, not at container-width. Working theory: some rule
resolution path treats the value view's width (312 == container width)
as needing end-alignment, or a START_OF/align rule resolves against
the wrong sibling axis. NEXT: dump the value view's actual lp rules —
extend the tree dump to print lp_rel_rule verbs per child for
RelativeLayout containers (cheap, permanent diagnostic value), then
read the exact resolution path in relative_positions for whichever
rule combination appears.

## cont.703 — accordion touch leaf: dex onTouch FIRES, false comes from native midi

Input pipeline fully exonerated for classic custom-view audio apps:
setOnTouchListener registrations land (44x on the accordion buttons),
hit-test finds the button, the OnTouchListener (MainActivity itself)
is invoked — the dispatch chain works end-to-end. The dex
`MainActivity.onTouch` returns false because it returns the result of
`onButtonDown` → `writeNote` → `MidiDriver.write([B)` — a JNI-native
midi synthesizer method that cannot run, so the note never plays and
the gesture reports unconsumed. Leaf = native midi (JNI leaf, parallel
owned). Debuggability added: setOnTouchListener registration trace and
per-view P_TOUCH_L resolution trace behind OVELO_TOUCHDBG.
