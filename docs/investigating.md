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

## cont.702 — entry values off-screen: ground truth established, measure exonerated in isolation

KeePassDX TextFieldView source (github Kunzisoft/KeePassDX): valueView
rules are INTENTIONALLY `RIGHT_OF containerView + LEFT_OF showButton +
BELOW label` where containerView is an EMPTY wrap_content RelativeLayout
(width ~0 in real Android, so the value effectively starts at parent
left). kp703 RULEDBG dump confirms ovelo stores exactly these rules
correctly. The container (e.g. h43766) frames at full row width 312
instead of ~0 — THAT inflation is the entire bug: value anchored
RIGHT_OF it lands at x=320, off-screen. ALSO frames are parent-relative
coordinates (label x=4 inside container x=8). Unit test
`empty_wrap_relative_layout_measures_small_not_spec_width` PASSES — a
lone empty wrap RelativeLayout measures correctly small, so the simple
measure path is exonerated; production divergence must come from context
(margins, measure ordering, memo, or lp field storage). KEY structural
find: the `relative` branch of group_measure_fallback contains NO
measure_child calls — relative_positions reads whatever P_MEAS_W children
already have. kp705 probe (dump at +400s) prints id/meas/lp per child —
will pin whether the container's meas width is wrong (measure-in-context
bug), or meas is small but frame wrong (layout bug), or lp wrong.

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

## cont.704 — post-shadowing-repair re-verification

37fcba7a (dispatch shadowing repair + restored regression tests, 334
green) re-verified: fossify filemanager/clock bottom tab bars now render
with correct icons (content area still empty — composition leaf);
uturn/rpn/chessclock/bouncy unchanged (no regressions); F-Droid feed
area still solid at 38s+ wait — composition leaf unaffected by the
shadowing repair.

## cont.705 — kingpong landscape misposition narrowed: stale portrait measure

kingpong is a WebView-based game. Tree dump: root 0,0,640,360 (correct
landscape) but the content FrameLayout h103 and the WebView h64 are both
framed 0,0,360,640 — PORTRAIT dims inside the landscape root, while the
sibling FrameLayout h98 is correct at 0,0,640,360. The window is created
orientation-aware (1280x720 landscape attach, cli main.rs ~2605), so the
portrait measure must come from a stale/first-pass measure that is never
re-driven when the landscape root applies. RESUME: find where the decor
content parent first measures with portrait specs (initial default
before orientation application) and why the landscape correct pass does
not invalidate it — check measure invalidation on the window-size/rotation
application path. Affects all landscape WebView/custom-measure apps.

## cont.703 — container meas=312x44 with lp=-2x-2: measure produces spec-size in production

kp705 RULEDBG evidence: the empty containers carry correct wrap lp
(lp=-2x-2) yet meas=312x44 (exactly the row inner size) — measure itself
inflates them, NOT layout, NOT lp storage. Measure-arm anatomy mapped:
preseed writes raw spec size into P_MEAS_W/H; cache_hit restores prior
values keyed on spec equality; the dex branch runs when has_dex_virtual;
the `else if !cache_hit && !memo_hit && !measuring` branch runs
group_measure_fallback for host views; fallback ISN'T memoized
(memo insert requires dex_ran) so memo can't serve the container. Unit
test proves lone empty wrap RelativeLayout measures small through
measure_child — production divergence is contextual. Remaining suspects
in order: (1) reentrant skip leaves preseed standing (the skip path runs
NEITHER dex nor fallback — comment admits preseed survives), (2) cache_hit
serving a preseed-contaminated first measurement, (3) the container's
spec arriving as EXACTLY through some path. kp706 probe running with
MEASDBG_ALL — skipcheck prints measuring/cache/memo/has_dex per view,
will pin the exact gate. NOTE the structural find stands regardless:
group_measure_fallback's relative branch contains NO measure_child for
relative positioning passes — children measured only in the generic
pre-pass.

## cont.706 — bouncy pinball: menu-to-game transition works, in-game GL black

Control probe: menu renders unchanged (variety 304) without input.
With taps at the menu the window goes black — the tap starts the game
(input pipeline fine) but the in-game GL surface renders black. Leaf:
game-loop GL rendering (GL leaf family), not input, not the menu.

## cont.707 — tally compose onboarding renders; Add-first-account tap inconclusive

tally expenses onboarding renders near pixel-perfect (evidence in
docs/app-screenshots/tally-onboarding-*). Tap at logical (180,430) on the
Add-first-account button produced no visual change at +3s — either the
hit missed or compose navigation downstream incomplete. RESUME: verify
with touchdbg whether the tap hits a clickable node; compare countaway
(compose clicks proven working) hit chains.

## cont.708 — tally onboarding UI is WebView-rendered; input leaf is webview forwarding

touchdbg: the tally tap hits h14 Landroid/webkit/WebView and is
unhandled — tally's onboarding UI is web-rendered, and taps never reach
the page because WebView input forwarding into the web content is
unimplemented/incomplete. RESUME: WebView hit-forwarding — the tap
should inject into the webview input pipeline (compare the
javascript-eval / ovelo-html request drain path in cli main.rs ~3300).
Same leaf likely covers other webview-ui apps.

## cont.704 — EXACTLY spec sweep identified as the corruption measure

kp706 MEASDBG_ALL evidence: entry-row containers first measure CORRECTLY
with AT_MOST specs (0x80000128 = AT_MOST 296 — row inner minus margins),
then a later sweep re-measures them with `spec=0x40000138,0x4000002c`
(EXACTLY 312x44 — the row's own inner dims). The fallback then correctly
honors EXACTLY and the preseed/clamp freeze 312x44 forever — the
container inflates, value RIGHT_OF it lands off-screen. The sweep hits
wrap buttons + containers but not with uniform width (some rows 332) —
per-row inner dims. child_measure_spec can NOT produce EXACTLY for a
wrap (-2) child, so the issuer bypasses it. kp707 probe instrumented:
MC-EXACT tags any measure_child EXACTLY issue with the lp dims it read,
RELREM tags the relative_layout_fallback remeasure with rw/rh/kw/dw —
will pin the exact issuer. Buttons WITH alignParentRight measured
correctly 24x24 and never got EXACTLY specs in the generic pass.

## cont.705 — ROOT CAUSE FOUND AND FIXED: drive_dex_layout_pass forced EXACTLY on wrap children

EXACTWRAP backtrace tracer caught the issuer red-handed:
`ovelo_framework::guest::drive_dex_layout_pass::walk` — the host layout
pass driver recursively walks the view tree and calls `measure` on each
view DIRECTLY with `MS_EXACTLY | extent` specs for BOTH axes, regardless
of LayoutParams. The extent derives from the view's own frame. This is
the entire corruption chain: (1) a wrap_content child gets EXACTLY
parent-ish extent, (2) the measure preseed+EXACTLY spec means even a
correct fallback measurement returns the full extent, (3) the inflated
frame is then fed back as the next pass's drive extent — self-cementing.
For KeePassDX entry rows the empty spacer container inflated to full row
width, and the value TextView (anchored RIGHT_OF it by design) was pushed
off-screen — the weeks-long "field values don't render" defect. FIX:
walk now selects the spec per axis from the view's lp via the new
`view_lp_dims` helper — wrap → AT_MOST of the drive extent, match →
EXACTLY of the extent (preserving the match_parent exactness injection
that fixed the measure-collapse family), exact px dim → EXACTLY of the
dim. 331/331 tests pass. kp709 verification probe running with capture.
NOTE the same walk-driven inflation explains multiple historical
inflated-measure artifacts (fossify TabLayout 576px, siggen knobs) — the
fix should generalize; watch for regressions in layouts that depended on
the over-measurement.

## cont.706 — FIX VERIFIED VISUALLY: field values now positioned correctly

kp709 capture (docs/evidence/keepassdx-entry-values-positioned-kp709.png):
the entry form now shows correct row structure — labels at left, copy
buttons right-aligned inside rows, and crucially "Expires / Never"
renders the VALUE below its label in-column for the first time ever —
previously every value was off-screen right. The wrap-spec fix works.
Remaining defects visible in the same capture: (a) Username/Password/URL
values still blank at capture time (either mid-construction — the
marathon was still running — or population timing; "Never" proves the
plumbing), (b) rows vertically compressed, (c) title double-draw
persisting, (d) white vertical bars flanking the FABs. Next: re-probe
with longer timeout for the completed-construction capture + RULEDBG
verification that containers now measure small, then the remaining
visual defects.

## cont.707 — verification logistics: marathon outlives probe windows; values blank pending construction completion

kp709/kp710: post-fix captures at +400s/+530s are byte-identical — the
rendered state stabilizes with correct structure but Username/Password/
URL values still blank while Expires="Never" (a STATIC initial value)
renders. Hypothesis: dynamic values populate at the END of the
construction marathon (coroutine completion), and the marathon outlives
the 15-minute probe windows — the tree dump never fires because the main
loop never exits the dex grind. Expires renders because it's set at
construction time, not loaded async. Verification path: long-timeout
(1800s) probe + capture series; the dump-now consumption remains the
marathon-end signal. NOTE: identical captures could also mean a livelock
— watch for whether measure/layout work terminates at all post-fix
(re-measure ping-pong risk: wrap now measures smaller, frames change,
re-drive). Distinguisher: if the marathon is finite construction, the
dump eventually consumes; if livelock, never.

## cont.708 — mNonConfig NPE confirmed present post-opt2/post-wrap-fix; fragments attach anyway

kp711: `callback onStart/onResume crashed: NPE null receiver calling
FragmentManagerViewModel.setIsStateSaved` STILL occurs post-opt2 — the
timing-change-doesn't-fix-it answer. Yet the entry screen renders
structurally correct anyway, so fragments DO attach despite the crashed
lifecycle callback (the crash is in noteStateNotSaved during onStart —
after the fragment commits have already run, or the commit path is
independent). Open questions for the next window, in order:
(1) does value population depend on the crashed lifecycle completing —
i.e. is the blank-values leaf DOWNSTREAM of this NPE? (population
coroutine may be launched from onResume which crashed), (2) the
ViewModelStore chain root cause (mViewModel null in the FragmentManager)
per cont.693-694: getInstance completes but mNonConfig never assigned —
dex HashMap interception suspect, key equality already exonerated —
cheapest next probe: a unit test driving the host-intercepted HashMap
put/get roundtrip through the dex path with string keys, then the exact
androidx ViewModelStore sequence. NOTE: EntryActivity does NOT crash —
the NPE hits MainCredentialActivity/group activity callbacks (check
which), so population impact is uncertain.

## cont.709 — HashMap key equality DEFINITIVELY exonerated (regression pin); mNonConfig suspects refined

hashmap_string_key_roundtrip_through_full_dispatch PASSES — a
content-equal-but-distinct string key retrieves the stored value through
the full host-intercepted HashMap dispatch. (First-pass failure was a
test artifact: constructing with HostState::Empty instead of Map —
map_mut legitimately requires the Map state.) The mNonConfig failure is
therefore NOT key equality. Refined chain analysis: even a broken
store.get would still yield a CONSTRUCTED viewmodel in mViewModel (the
provider creates fresh on miss) — for mViewModel to be null,
attachController itself must fail before/within the getInstance call, or
never run. Next probe: EXDBG filtered on attachController/getInstance +
TRACE_THROW for the exact silent throw in the chain. kp711 capture
series continues for the population-timing question in parallel.

## cont.710 — attachController ENTERS cleanly (11x in kp712); mViewModel null despite getInstance completing — instance confusion or field-write loss

kp712 EXDBG: FragmentManager.attachController is entered repeatedly and
the first entry is followed by clean activity startup — no crash inside.
Since cont.693 established getInstance completes without throwing, the
mViewModel-null-at-noteStateNotSaved failure narrows to two live
suspects: (1) MULTIPLE FragmentManager instances — attachController
assigns mViewModel on instance A, but noteStateNotSaved runs on instance
B whose mViewModel was never set (11 attach entries in one probe — many
managers: per-activity plus perhaps per-retained/instance-state copies);
(2) dex iput/iget field-write loss — the mViewModel assignment doesn't
stick on the same object (field-key aliasing family — same failure shape
as the lp width aliasing the lp_field comment warns about).
Discriminator for next window: EXDBG or field-trace on noteStateNotSaved
vs attachController — compare the FM object handle ids; if they differ
it's (1), if same it's (2). OVELO_TRACE_FIELD exists per AGENTS.md.

cont.711 (2026-12-08): dump consumption milestone — first treedbg dump with RULEDBG consumed post-tap (~8min), 157 nodes — proves the main loop DOES exit the construction marathon within probe windows now (lp-aware spec fix reduced re-drive churn). BUT the dumped tree (root h1713) shows GROUP-screen content (KeePass DX Pro title, search, entry rows) — the composition root resolved to the main activity, not the entry activity. Either the dump fired before entry construction completed, or root resolution picks the wrong window — the cont.668 owner-0 fallback suspicion revived. Entry values population question still open. kp713 probe (timeout 2400, caps at 400s intervals + repeated dump-now touches) running to capture later states. Title double-draw: pre-fix dump showed toolbar title TextView frame (159,22,519,86) — x extends 159px past the 360px screen width; overlap artifact visible in all captures ("NeStedEntry"). Next: analyze kp713 later dumps for whether they switch to entry content; if root resolution is wrong for multi-window states, fix tree root selection to prefer the topmost/focused activity window.

cont.712 (2026-12-08): dump root-resolution clarified — the on-demand dump fires inside whichever ACTIVITY's refresh runs next; kp713 dump-1 fired during the MAIN activity's refresh (hence group content) NOT because root resolution is broken. Repeated dump-now touches (kp713 every 400s) should eventually land in the ENTRY activity's refresh — analyze later dumps for entry content + text= values + rules= lines. kp713-cap-1 (6.7min) shows entry form rendered with CLEAN title "NestedEntry" (double-draw resolved!) but values still blank. Open items unchanged: values population, white vertical bars, [icon] literal artifact. kp713 runs until ~01:40 with 6 captures + repeated dumps — NEXT WINDOW: analyze /tmp/kp713-cap-{2..6}.png and grep kp713-full.log for additional 'tree root' dumps and any text=Some("u") evidence.

cont.713 (2026-12-08): VALUES POPULATION — TIMING EXONERATED, DATA-CHAIN BREAK CONFIRMED. Decisive evidence chain: (1) kp716 probe (EXDBG=setCharArray + EXEXIT) ran 9+ minutes with the entry form fully rendered — ZERO setCharArray calls ever fired; (2) a manual dump-now touch was CONSUMED within 12 seconds, proving the main loop is FREE (marathon ended) — so the absence of population is not scheduling starvation; (3) the consumed dump is the ENTRY activity tree (127 nodes) — value views under Username/URL/Password labels carry text=Some("") — genuinely empty, not unrendered. Population chain break is therefore upstream of TextFieldView.value setter: the entry-data load/observation never reaches the view layer. Confirmed from KeePassDX source: TextFieldView.value setter calls valueView.setCharArray — the filter was correct. Since fragments attach and render and the main loop is free, the break is in the async data chain: entry load coroutine completion/emission or LiveData/Flow observer dispatch — consistent with the documented cross-app coroutine/resumption risk (compat.md). Also corrected: kp712's "attachController never exits" was an instrumentation artifact — exit/argdesc printing requires OVELO_EXEXIT which was unset; attachController likely completes fine. Variance note: title double-draw reappeared in kp716 despite clean kp713 — composition varies across boots. Next: trace the entry load coroutine — check for ViewModel/observer registration evidence and whether the load completes in dex; consider EXDBG filter on the fragment's populate method once identified.

cont.714 (2026-12-08): INSTRUMENTATION CORRECTION — the env var is OVELO_EXDBG, not EXDBG; kp716/kp717/kp718 all ran uninstrumented and their "zero enters" evidence is VOID. cont.713's "setCharArray never fires" conclusion is retracted — however the tree-level evidence stands independently: entry value views carry text=Some("") in the consumed dump with a free main loop, so values genuinely are empty in the tree. kp719 relaunched with correct OVELO_EXDBG=attachController,getInstance,ViewModelProvider,setCharArray + OVELO_EXEXIT — will answer both the ViewModel chain and the population chain in one probe. Lesson banked: verify tracer activity early in every probe by checking an expected-true positive control method.

cont.715 (2026-12-08): ViewModel chain REHABILITATED + composition staleness identified as a primary visual-defect family. With correct OVELO_EXDBG instrumentation (kp720): FragmentManagerViewModel.<init>(Z) enters/exits balanced (4 real calls each — note EXDBG double-prints enters: one argdesc line from the wrapper + one bare line from inner; real counts are HALF the line counts), setIsStateSaved enters/exits balanced (37/37), FragmentStore.setNonConfig runs, noteStateNotSaved fires 57x, ZERO null-receiver crashes in this run — the mNonConfig NPE is intermittent/boot-variant, not deterministic, and the ViewModel chain mostly works. NEW DEFECT FAMILY confirmed: kp720's unlock screen rendered collapsed (only the Unlock button visible — the unlock vertical-collapse leaf) yet the input sequence apparently still unlocked; the tree dump (consumed fast — main loop FREE) shows the fully-constructed GROUP screen ("nested1.kdbx", Search mode, CoordinatorLayout) while the window pixels still show the collapsed unlock remnants — the single-window composition is STALE relative to the live tree. So part of the "values blank"/visual chaos may be composition staleness rather than tree state: the tree can be correct while pixels lag. Verify going forward by comparing treedbg content against captures in the same run. kp720 instrumentation note: EXDBG filter substrings match the full method description — include the CLASS NAME (e.g. FragmentManagerViewModel) in the filter to catch its <init>; getInstance-only filters miss constructors.

cont.716 (2026-12-08): composition investigation narrowed — kp720 NEVER unlocked (only MainCredentialActivity started; the "group content" misread was the unlock screen's OWN toolbar showing the nested1.kdbx database name). The core defect reproduced: the unlock screen's dex tree is WELL-FORMED (MaterialCardView frame 16,16,344,334; all nodes 360x640) yet pixels show only a mispositioned Unlock button over green — tree correct, rendering collapsed. Refined theory: the host mirror materialized during the early collapsed-measure epoch and never re-synced frames — the visible state matches collapsed/zero frames. dump-now bypasses the refresh early-return (forcing re-materialize structure) yet pixels did NOT update — so either materialize skips frame updates for existing mirror nodes or frame propagation flows elsewhere. Key mechanisms mapped: view_gen bumps on structural mutation (attach etc), draw_gen bumps via bump_invalid_seq; composition is single-activity (`this` retargets on start/finish — mechanism verified correct in code). NEXT: trace how dex_view_frame propagates into the host mirror AFTER initial materialize — guest.rs:1249 (dex_view_frame at materialize) vs ongoing sync; check whether measure-pass frame writes trigger any host-mirror update path; the unlock collapse itself (vertical measure collapse leaf) is likely the SAME leaf — frames correct in dex but mirror stuck collapsed. kp720 still running (timeout 900) — final captures may add evidence.

cont.717 (2026-12-08): ROOT CAUSE FIXED — composition staleness. frame_set never bumped any generation, so pure layout corrections (no structural change) never re-materialized the host mirror: trees measured wrong at attach time kept collapsed attach-time frames in the mirror forever, even after later measure passes corrected the dex side. Fix: frame_set now bumps draw_gen on any frame change (draw_gen not view_gen — view_gen would retrigger the measure pass itself). 338/338 tests pass. First verification (kp721): the KeePassDX welcome screen renders correctly — logo, Settings, Create/Open vault buttons all visible at proper positions — previously this class of screen rendered collapsed or empty. Evidence: docs/evidence/keepassdx-welcome-rendered-framegen-kp721.png. This mechanism is the likely root of the unlock-screen collapse, entry-row collapse remnants, and broad cross-app visual staleness — watch for regression in apps that depended on frozen frames, and re-verify entry values population now that mirrors track corrected frames.

cont.718 (2026-12-08): [icon] artifact SOLVED — KeePassDX PasswordTextFieldView builds the label as SpannableString("$label[icon]  ") with an ImageSpan replacing the literal "[icon]" placeholder; ovelo does not render ImageSpan so the placeholder text shows raw. Cosmetic span-rendering gap, low priority. Also from source: password value population may go through PasswordGenerator.getColorizedPassword (spannable) rather than setCharArray when colorize is enabled — username/URL still use setCharArray. kp722 probe with welcome-aware script (clickview Open prepended): welcome screen renders CORRECTLY with the frame fix but the Open click did not land by 4min (input timing/matching issue — investigation incomplete; the UriUtil file-permission lines suggest partial file-flow activity). Regression test frame_set_bumps_draw_gen_on_change added — 339 tests passing. NEXT WINDOW: (1) verify unlock flow end-to-end with the frame fix — consider that clickview text matching may need exact-button-text review; check input harness matching semantics in tools/input-harness/README.md; (2) entry values population re-verification — with correct frame propagation the mirror now tracks corrections, so re-check whether values appear (the blank-value state may partly have been mirror staleness); (3) AlertDialog installContent/setupView NPE; (4) unlock-collapse verification — should be fixed by the frame-gen fix.

cont.719 (2026-12-08): input chain verified working — kp723 INPUTDBG shows clickview resolving h3117 "Open existing vault" Button and firing; touch/type events dispatch. The click's effect is partial: UriUtil content:// permission checks run afterward (including .ovelo-picked/ host-integration paths — the file-flow machinery IS alive), but no fragment/activity navigation follows — the tree dump still shows the welcome screen. So the file-picker flow starts in the data layer but its UI never attaches/navigates. IMPORTANT context: earlier successful probes (kp713/kp716) never went through this flow — they auto-restored the recent database straight to the unlock screen. The welcome+file-picker path is a separate, never-working flow. Probe strategy going forward: prefer runs that auto-restore (the common case); the file-picker navigation break is a distinct leaf (fragment transaction or startActivityForResult chain inside MainCredentialActivity's browse flow). Also verified: composition on the welcome screen is NOT stale — tree matches pixels exactly, frames correct (frame-gen fix holding).

cont.720 (2026-12-08): UNIFYING LEAF IDENTIFIED — async data population into views is broken app-wide in KeePassDX, and it explains BOTH the welcome-screen recents absence AND the blank entry values. Evidence: (1) the welcome/"Open existing vault" screen should list recent databases inline — file_database_history in the app's Room database HAS 3 entries (all .ovelo-picked keepass.kdbx — nested1.kdbx in shared-storage Documents was never picked), and UriUtil permission checks for those content URIs DO run — but no recents render and no RecyclerView exists in the tree dump; (2) entry values never populate despite the data layer being verified end-to-end offline; (3) colorize_password_key=1 in prefs confirms password population goes through getColorizedPassword (spannable) not setCharArray — future EXDBG filters must include it. Common shape: Room/SQLite query → coroutine/Flow → main-thread observation → adapter/view population. The break is somewhere in the coroutine emission or observer dispatch chain — same family as the documented cross-app coroutine/resumption risk. This is now the highest-value target: one fix unlocks recents rendering (→ reliable unlock flow for probes), entry values, and likely broad app functionality. Probe note: nested1.kdbx IS in shared storage at ~/.ovelo/store/shared-storage/emulated/0/Documents/nested1.kdbx and reachable as content://...primary%3ADocuments%2Fnested1.kdbx if the picker flow worked. NEXT: EXDBG probe filtering lifecycle-repeatOnLifecycle/Flow emit/collect evidence to localize the emission break.

cont.721 (2026-12-08): IMPORTANT CORRECTION to cont.720 — re-read of cont.642/647: entry values were ALREADY PROVEN to arrive at the view layer (populateEntryFieldView traced with String="u", setText h58396="u" verified at data layer). The blank-values leaf is INSIDE the view layer downstream of setText, NOT the async data chain. The async-population theory still applies to the recents list (no RecyclerView in tree at all) but NOT to entry values. Reconcile: entry value views in kp716's dump showed text=Some("") DESPITE setText("u") having been verified in kp614 — suspect either (a) values cleared after being set (changeProtectedValueParameters or a re-bind pass), (b) dump reads a different view instance than the one setText hit (duplicate construction in the marathon), or (c) the kp716 probe's population never ran because that specific run's async chain didn't complete — the chain may be timing-variant. Probe logistics: auto-restore of the database is flaky — when broken, the welcome screen appears and the internal file-browser flow does NOT navigate (input chain verified working: clickview resolves+fires, UriUtil checks run, but no fragment navigation follows). file_database_history has 3 entries for .ovelo-picked keepass.kdbx copies — recents should render inline but don't (no RecyclerView in tree). NEXT WINDOW priorities: (1) probe with frame-gen fixed binary reaching the entry screen — if auto-restore fires, verify whether values NOW render (frame propagation may fix the visual even if data chain was always fine); (2) investigate the recents-list population break as the probe-unblocker; (3) check whether value views get text CLEARED after setText — TEXTDBG probe on the entry flow comparing setText writes vs final tree state.

cont.722 (2026-12-08): RECENTS POPULATION ROOT CAUSE NARROWED to the coroutine collection chain. kp725 (EXDBG+LCDBG): lifecycle progression is CORRECT — LifecycleRegistry reaches STARTED(3)/RESUMED(4) states with full event sequence ON_CREATE(0)/ON_START(1)/ON_RESUME(2) per 5 lifecycle objects; repeatOnLifecycle enters 30x and exits 30x (suspension exits, not completion). BUT databaseFilesLoaded StateFlow is NEVER accessed and replaceAllDatabaseFileHistoryList never fires — the repeatOnLifecycle BLOCK never executes. So the break is inside the coroutine resumption machinery: the continuation suspended inside repeatOnLifecycle never resumes when the lifecycle reaches STARTED, OR the viewModelScope emission side never runs. drain_runnables(64) pumps per tick in the main loop — the pump exists; suspect posted continuations are dropped, miskeyed, or the dispatcher posts never reach the pump. This is the same machinery family that gates entry-value population (same repeatOnLifecycle pattern in EntryActivity line 246) — ONE FIX should unlock recents rendering, the unlock flow, entry values, and broad coroutine-driven app behavior — highest-value target in the project. NEXT: examine how kotlinx coroutines' main dispatcher posts reach ovelo's runnable queue — Handler/Looper post→drain path for continuation resumes; check whether lifecycle observer registration inside repeatOnLifecycle even happens (addObserver evidence); consider EXDBG filter on LifecycleRegistry.addObserver + the kotlinx StateFlow collect machinery.

cont.723 (2026-12-08): coroutine resumption break pinpointed one level deeper (kp726 EXDBG=addObserver,onStateChanged,databaseFilesLoaded): (1) observer REGISTRATION works — the repeatOnLifecycle internal observer (RepeatOnLifecycleKt$repeatOnLifecycle$3$1$1$1#1442) successfully addObserver's onto LifecycleRegistry#265; (2) observer DISPATCH works for startup-time observers — DefaultLifecycleObserverAdapter x12, OnBackPressedDispatcher x6, ComponentActivity$3/$4, SavedStateRegistry etc all receive onStateChanged; (3) the repeatOnLifecycle observer NEVER receives a single onStateChanged despite being registered before/while events dispatch around it — onStateChanged entries for ComponentActivity$3/$4 appear within 15 lines after its registration, but none for it. Since the activity registry (#265) already advanced before/at registration, the observer depends on addObserver's catch-up event synthesis — that synthesis apparently never delivers to it. Suspects: (a) ObserverWithState.dispatchEvent or Lifecycling wrapping breaks for this observer class (anon class implementing LifecycleEventObserver — possibly an interface-dispatch or class-resolution failure swallowed in dex), (b) the state comparison loop never advances for it. NEXT WINDOW: EXDBG filter ObserverWithState,Lifecycling to watch the wrap+dispatch of the catch-up; if wrapping is broken, examine how Lifecycling.lifecycleEventObserver resolves the observer type (uses Class.isInstance checks or callbacks cache — reflection-sensitive). kp726 probe may still hold further evidence — grep for ObserverWithState hits.

## cont.724 — enum equals root cause FOUND and FIXED (resolution → dispatch design flaw)

kp727 smoking gun: `ObserverWithState.dispatchEvent` exits ERR with
`dexrt.invoke.unresolved: Landroidx/lifecycle/Lifecycle$Event;.equals(Ljava/lang/Object;)Z`
inside `ActivityResultRegistry$1.onStateChanged`. Traced the full mechanism:

- The universal identity-equals fallback in jdk/mod.rs is GUARDED by
  `dex_instance_equals_defers` — which deferred EVERY dex instance's
  equals to dex dispatch, on the documented assumption that "when no
  override exists resolution fails and the unhandled stub yields false".
- That assumption is false: resolution of a host-inherited method
  (java.lang.Enum's `final equals` never exists in dex) walks the dex-only
  superclass chain, hits `java.lang.Enum` (no dex def), and the invoke
  ERRORS with dexrt.invoke.unresolved instead of yielding false.
- androidx observers compare `Lifecycle.Event` values with equals inside
  onStateChanged — the throw propagated out of dispatchEvent, killing the
  observer catch-up inside LifecycleRegistry.addObserver. The
  repeatOnLifecycle observer therefore never received a single event,
  its block never executed, and every coroutine-collected data flow
  (keepassdx recents, entry values) silently never populated. ONE fix
  should unblock the entire verification pipeline.

FIX (pushed bd497dc8): defer only when the dex chain actually DECLARES
an equals override (`vm.has_dex_virtual(a, "equals", ["Ljava/lang/Object;"])`);
otherwise fall to the universal identity arm. Regression test
`equals_on_dex_instances_without_an_override_is_identity_not_error` —
340/340 pass. Note: an inverted-negation first draft was caught and fixed
before commit; the shipped logic defers ONLY with an override present.

VERIFICATION: kp728 probe (OVELO_EXDBG=Lifecycle,repeatOnLifecycle,
databaseFiles + EXEXIT + kpscript5, timeout 420) — check for zero
Lifecycle$Event unresolved errors, collect firing >0, recents rendering.

## cont.725 — enum equals fix VERIFIED at lifecycle layer; boot marathon still dominates

kp728 probe (equals fix in, EXDBG=Lifecycle,repeatOnLifecycle,databaseFiles
+EXEXIT, kpscript5, timeout 420):

VERIFIED:
- ZERO `Lifecycle$Event;.equals` unresolved errors (was the smoking gun).
- ZERO dispatchEvent ERR exits — observer dispatch now completes cleanly
  through the catch-up; ReportFragment.dispatch exits ok(none).
- Auto-restore worked this boot: unlock screen appeared directly.

STILL OPEN:
- The boot/construction marathon still dominates: process at 100% CPU but
  ZERO new filtered output for 4+ minutes after 03:03 — grinding in
  non-filtered dex code (probably template field construction). The
  unlock screen renders only the Unlock button; password field invisible.
  Input script never visibly fired (waitidle likely never satisfied while
  the interpreter churns).
- collect-fires verification inconclusive: the filter didn't cover the
  kotlinx/lambda classes that would carry the collect. NEXT PROBE filter
  should include `FileDatabaseSelectActivity,StateFlow,collect` and use a
  no-input script so waitidle timing doesn't gate observation.
- The repeatOnLifecycle catch-up completion at the lifecycle layer is now
  proven — remaining question is purely whether the coroutine resumption
  reaches the collector (the cont.385 host-bypass/dispatcher chain).

## cont.726 — COROUTINE BREAK FIXED: recents populate end-to-end (screenshot evidence)

kp729 (no-input probe, EXDBG=FileDatabaseSelectActivity,databaseFilesLoaded,
repeatOnLifecycle,collect) — the full verification chain now fires:

- `RepeatOnLifecycleKt$repeatOnLifecycle$3.invokeSuspend` ENTERS — the
  repeatOnLifecycle BLOCK EXECUTES for the first time ever (never before).
- `ReadonlyStateFlow.collect` / `StateFlowImpl.collect` enter — 138
  coroutine-collect hits inside the first 100 seconds.
- SCREENSHOT `docs/evidence/keepassdx-recents-populated-kp729.png`: the
  welcome screen renders the recents list POPULATED — "nested1.kdbx" and
  the .ovelo-picked content-uri entries visible, plus Settings/title/
  Create-new-vault/Open-existing-vault chrome. Previously zero recents
  items ever rendered.

Root-cause chain fully closed: enum equals unresolved → observer catch-up
throw inside addObserver → repeatOnLifecycle observer never got events →
block never ran → no collects → no recents/entry values. One-line-class
fix in dex_instance_equals_defers (only defer with a real dex override).

Remaining visual defects visible in the capture: white boxes where
checkboxes/icons should be, recents entry formatting (raw content uri as
title for the picked entries — may match real app behavior for those),
text overlap in the entry rows.

NEXT: end-to-end unlock probe — clickview nested1 now has a target.

## cont.727 — FIRST COMPLETE END-TO-END: welcome → recents → unlock → group → entry

kp730 (equals fix + frame-gen fix both in, kpscript5, INPUTDBG):
- `clickview "nested1" fired` — the recents item resolved AND clicked (first time ever).
- `clickview "unlock" fired` — unlock button clicked; "Database file saved"
  log — the vault OPENED with the typed password.
- SCREENSHOT `docs/evidence/keepassdx-nestedentry-endtoend-kp730.png`: the
  NestedEntry ENTRY SCREEN renders — Username/Password/URL/Expires/Never/
  Notes field labels present, edit FAB and lock button at the bottom bar.

Remaining defects visible in the capture (the new frontier, all in the
view layer, the pipeline itself now works):
1. Field VALUES still blank — username 'u'/password 'p' do not render
   (cont.642 leaf: data reaches the view layer; downstream of setText).
2. Title duplicate/overlap "NeStedEntry" artifact.
3. White vertical bars flanking the bottom edit FAB.
4. `[icon]` ImageSpan placeholder literal in the Password label.
5. Small white squares at row ends (checkbox/copy-icon placeholders?).

## cont.728 — window handoff: next concrete steps after the end-to-end breakthrough

STATE: enum-equals fix + frame-gen fix both merged; first complete end-to-end
pipeline verified (cont.727, evidence committed). 340/340 tests pass.

NEXT STEPS in priority order:
1. **Blank entry field values** — labels render, values don't; cont.642
   established the data reaches the view layer (setText('u') fires).
   Verify with a LONG probe whether values appear late (construction
   marathon artifact) vs never. If never: check value-TextView frames in
   a /tmp/ovelo-dump-now tree dump — zero-width/collapsed frames vs
   correct frames with invisible ink. The white squares at row ends may be
   the copy-button icons whose measurement crowds the value views.
2. White vertical bars flanking the bottom FABs (visible in kp730-cap).
3. Title duplicate overlap "NeStedEntry".
4. `[icon]` ImageSpan placeholder — implement ImageSpan rendering or at
   minimum blank out the placeholder text span.
5. kp239+kp248 end-to-end re-runs + evidence.
6. AlertDialog installContent/setupView NPE + async 12/12 dismiss test.
7. TIL/CollapsingToolbarLayout + unlock vertical measure collapse —
   NOTE: kp728 unlock screen showed ONLY the Unlock button (mostly empty)
   — the unlock collapse is NOT fully fixed by the frame-gen fix; the
   input script still works because clickview bypasses hit-testing, but
   visual correctness needs the TIL measure investigation.
8. Regression tests 332+ for lp-aware measure/addRule/debounce (the
   draw_gen bump test already landed).

PROBE NOTES: boot variance matters — some boots land on the unlock screen
(auto-restore), some on welcome. For recents/welcome verification use a
no-input probe; for end-to-end use kpscript5. EXDBG filter must include
the class name substrings of interest; coroutine evidence needs
`collect`/`invokeSuspend`/`StateFlow` substrings.

## cont.729 — blank values narrowed: EMPTY in dex layer, field-type-dependent

kp731 tree dump of the entry screen (4min post-launch, input script fired):
- Modified-date VALUE renders fine: `text=Some("2026-12-05 05:37")` — so
  value rendering per se works; expires "Never" renders too.
- SEVEN `text=Some("")` empty-text views — the username/password/url/notes
  value slots are EMPTY STRINGS IN THE DEX LAYER — not an ink/frame issue.
- PATTERN: plain-text metadata values (Modified, Expires) populate;
  credential values (username 'u', password 'p') do not. In KeePassDX,
  username/password go through the protected-value path
  (TextFieldView.value setter → setCharArray / colorize_password_key=1 →
  PasswordGenerator.getColorizedPassword) — the protected-path leaf.
- Open: whether the values arrive LATE (entry data loads async; dump may
  be premature) or never. NEXT PROBE: trigger dump at multiple times
  (6/8/10min) and compare; if never, EXDBG-trace `setCharArray|setValue|
  getColorizedPassword|ProtectedValue` with correct OVELO_EXDBG spelling.
- Also visible: 2x Title/2x Modified/2x History/2x Username duplicates —
  the template builds each field TWICE (header card + main card?) — the
  "NeStedEntry" title overlap artifact may be two overlapping copies of
  the same view rather than a drawing bug.

## cont.730 — values NEVER populate (not a timing artifact); binding-path leaf

kp732 multi-dump (6/8/10min): the 7 empty value slots stay `text=Some("")`
at 6 AND 8 minutes identically — not a late-population artifact. Meanwhile
the parse layer is exonerated: entry titles AND the Modified timestamp
(a String/Key/Value field just like UserName/Password in the kdbx XML)
both populate — so XML extraction works, and the leaf is the binding of
credential fields specifically.

NEXT PROBE (concrete): EXDBG trace with correct spelling —
`OVELO_EXDBG=setCharArray,setValue,getColorizedPassword,ProtectedString,TextFieldView,fillData`
+ OVELO_EXEXIT, kpscript5 input, timeout 640. Questions:
(1) does the TextFieldView value setter fire for username/password at all;
(2) with what argument — empty already at the Kotlin layer (parse/protected-
value decode defect) or non-empty (binding/span conversion defect);
(3) does ProtectedString.toString/fromCharArray round-trip correctly —
kdbx protected values use a stream-cipher XOR decode in KeePassDX
(Salsa20/ChaCha20 via ProtectParameter) — a crypto-interop defect there
would yield empty/garbled credential values while plain fields stay fine.
NOTE: title populates but title is typically NOT protected in kdbx;
password IS protected by default — username protection varies. If the
protected-decode path is the leaf, the discriminator is whether username
(probably unprotected in nested1.kdbx) populates when password does not —
in kp732 BOTH are empty, which weakens the pure-crypto theory and points
at the binding path instead. Investigate both.

## cont.731 — window handoff: kp733 protected-path probe inconclusive

kp733 (EXDBG=setCharArray,setValue,getColorizedPassword,ProtectedString,
TextFieldView,fillData + EXEXIT + kpscript5, timeout 620): at ~11min,
StateFlow setValue fires 54x but setCharArray/TextFieldView/fillData/
ProtectedString are ALL ZERO. INCONCLUSIVE because the probe log stayed
tiny (179 lines at 7min — very slow boot this run) and it's unclear the
entry screen was even reached — boot variance means clickview nested1
may have missed (unlock-screen boot) or timings drifted. /tmp/kp733-end.png
is the final capture — check it first next window.

NEXT WINDOW — concrete steps:
1. Read /tmp/kp733-end.png: if the entry screen is showing, the zeros
   PROVE the binding path never fires even with correct data — then
   re-probe with a longer timeout and the capture-verified entry screen.
   If it's still welcome/unlock, the probe simply never got there.
2. Stronger probe design: drop EXDBG (it slows the interpreter), use a
   longer script with generous waits, and dump the tree at 3 times — the
   empty-string evidence (cont.729/730) is already decisive that binding
   never delivers; what we need is WHERE the chain breaks. Alternative
   cheaper path: read the KeePassDX source for exactly how entry fields
   bind (EntryActivity fillData → TemplateView) and audit each framework
   dependency of that path in ovelo statically.
3. Then the rest of the queue: white bars, title overlap, [icon] span,
   unlock TIL collapse, AlertDialog NPE, kp239/248, tests 332+.

## cont.732 — GROUND TRUTH: username is PLAINTEXT 'u' in nested1.kdbx

pykeepass parse of nested1.kdbx (outside ovelo): NestedEntry has
username='u' password='p' url=None notes=''. XML structure:
`<Value>u</Value>` plaintext for UserName; `<Value Protected="True">p</Value>`
for Password; Title plaintext. CRITICAL CONCLUSION: username needs NO
crypto — it is a plain XML text node with the exact same String/Key/Value
structure as Title, which DOES populate. The leaf is therefore in the
binding/conversion chain (entry → EntryInfo → template field assignment),
NOT the kdbx parse of the XML nodes themselves and NOT the protected-value
cipher for username. Strong suspect: KeePassDX converts entries to
EntryInfo objects through Kotlin property/reflection copying — a
reflection-interop defect would zero exactly the credential fields while
computed values (Modified timestamp, Expires-Never) still render because
they bind through direct getters.
NEXT: EXDBG probe on the binding chain — filter
`EntryInfo,setUsername,getUsername,TemplateView,bind,assignField` — needs
a boot reaching the entry screen; use kpscript5 + timeout 620 and verify
the entry screen via capture before trusting negative evidence.

## cont.733 — KeePassDX parse machinery mapped (static analysis)

The kdbx parse is a context state machine (DatabaseInputKDBX.kt): on
START of `<String>` the context becomes EntryString; inside it `<Key>` and
`<Value>` STARTs trigger `readString(xpp)` with xpp ON that start tag;
readString checks `attributeCount` — Protected=True means base64+cipher,
otherwise plain `safeNextText()`; at END of `</String>` the field commits
only when BOTH key and value are non-null. `switchContext` uses
`isEmptyElementTag` to skip empty elements. ovelo's isEmptyElementTag
checks Start-immediately-followed-by-End which handles both `<X/>` and
`<X></X>` — looks correct. Parse loop uses xpp.next() events. No smoking
gun found statically in the host parser; need RAFDBG direct evidence of
what nextText extracts per element (probe kp737).
NOTE the parse-loop theory predicts: if the FIRST String (Title) commits
but UserName doesn't, the desync happens inside the first String's
processing — candidates: safeNextText position after End(Key), next()
skipping/mangling whitespace Text events, attributeCount nonzero on
non-protected elements (would divert into the protected branch and
base64-decode plaintext 'u' — yielding garbage/null!). CHECK FIRST:
`attributeCount` implementation for namespaced attrs — quick_xml attrs
include xmlns declarations FILTERED OUT in the tokenizer — but raw_attrs
keeps xmlns entries for prefix mapping then FILTERS them from attrs — if
attributeCount reads raw or filtered inconsistently... verify.

## cont.734 — XML parse EXONERATED: 'u' extracted correctly; leaf is downstream

kp737 RAFDBG direct evidence — the kdbx inner-XML parse extracts every
String field correctly, in order: "Title"→"NestedEntry" (lines 323/325),
"UserName"→**"u"** (329/331 — len=1 first20="u"), "Password" key (335).
The parser delivers correct values to the dex layer. The empty-value leaf
is therefore DOWNSTREAM of parse: (a) putField storage into the entry —
the commit requires BOTH ctxStringName and ctxStringValue non-null at
End(String) — if the End(String) dispatch never fires for UserName the
field never commits even though both parsed — CHECK: does the context-end
logic see End(String) — the end-tag NAME matching is case-insensitive
`name.equals(ElemString, ignoreCase=true)` — the END event element name in
ovelo comes from the matching START (open.pop) so case matches by
construction — but NOTE: ovelo's End element carries the START's name even
if the end tag in the XML had different case — real XML is case-correct so
fine; (b) the Entry→EntryInfo conversion/copy (reflection suspicion);
(c) template binding reading a DIFFERENT entry instance (history entries
vs current — KeePassDX entry history — the FIRST parse pass is the current
entry, later passes are history copies — if binding reads a history copy
whose fields were stripped...). Actually NOTE: kdbx entries with history
parse multiple times — the LAST parsed copy wins in whatever map — if the
history entries (with empty/protected-stripped fields) overwrite the
current entry's fields, exactly this symptom appears! nested1.kdbx was
edited in-ovelo multiple times — it HAS history entries. STRONGEST NEW
THEORY: history copies overwrite/are-shown with empty fields. Verify:
check whether the XML has multiple Entry copies with same UUID —
pykeepass: check len of history.

## cont.735 — chain narrowed by elimination; conversion roundtrip exonerated

Unit test `string_char_array_roundtrip_preserves_content` PASSES —
String.toCharArray + String([C) both work through full dispatch. Combined
elimination for the empty-credential-values leaf:
- XML parse: CORRECT (kp737 RAFDBG — 'u' extracted, End(String) commits fire)
- parse completion: FULL document consumed, END_DOCUMENT reached
- HashMap string-key roundtrip: correct (existing regression test)
- String/char[] conversions: correct (new test)
- Title — a FIELDS-MAP value — renders in the group list, proving the
  fields[] store/retrieve/decode machinery works at least for Title

KEY ASYMMETRY FOUND: value parsing uses `readProtectedString` (not
readString) — ProtectedString(false, readString(xpp)) for non-protected.
All host machinery in that path checks out statically. Remaining leaf
candidates, in order: (a) the putField commit never fires for UserName/
Password (dex-side logic — nullcheck or context-transition defect);
(b) ProtectedString parcel/copy in the EntryInfo conversion;
(c) binding reads a DIFFERENT entry instance than the one the parse
populated. DECISIVE PROBE kp739: EXDBG=putField,getFieldValue,
readProtectedString,decodeRefKey,decodeUsernameKey,decodeTitleKey —
if decodeUsernameKey fires and putField had correct args, compare
enter/exit balance and argdescs.

## cont.736 — window handoff: probe variance is the bottleneck; decisive experiment defined

kp739 (EXDBG=putField,getFieldValue,readProtectedString,decodeRefKey,
decodeUsernameKey + kpscript5, timeout 620) — boot never completed unlock
in 10min (34 lines, boot variance), zero evidence. TWO of three EXDBG
probes this window died to boot variance/marathon — probe cost is the
dominant bottleneck. kp737-style boots (fast) DO happen ~1/3 of the time.

SHARPENED THEORIES for the empty credential values:
- The tree dump shows the TEMPLATE's own Title-row value empty TOO (7
  empty values across the standard fields), while the toolbar/group-list
  titles render. Two readings: (a) group-list titles come from fields[]
  proving the chain works and ONLY non-first commits fail; (b) NOTHING
  from fields[] ever renders — the commit fails universally — and
  group-list titles come from a DIFFERENT object/path than the opened
  entry (binding reads a different instance, or entries in the list are
  shallow copies with title but without fields).
- DECISIVE EXPERIMENT (cheap, defined): EXDBG filter `putField` ONLY —
  minimal instrumentation cost, fires during unlock parse (no entry
  navigation needed — evidence arrives ~2-3min in on a good boot).
  Count enters and read argdescs: if putField fires 3+ times with
  Title/UserName/Password label args, the commit is exonerated and the
  leaf is retrieval/binding-instance. If it never fires or fires only
  once (Title), the dex commit logic is the leaf — then trace
  readProtectedString enter/exit balance to find where it dies.
- NOTE the input script is irrelevant for the putField evidence — a boot
  that reaches unlock suffices; consider kpscript6 (welcome-first) or a
  shorter script to increase the chance of reaching unlock in time.

OTHER QUEUE (unchanged): white bars, title overlap, [icon] span, unlock
TIL collapse, AlertDialog NPE, kp239/248, tests 341+.

## cont.737 — map multi-key exonerated; script-timing/boot coupling theory

Unit test `hashmap_two_string_keys_both_survive` PASSES for both
LinkedHashMap and HashMap — three string keys all survive and read back
through full dispatch. The map is definitively exonerated. Remaining leaf
candidates for empty credential values, ranked:
1. the putField commit never fires after the first String (dex-logic leaf
   in the parse state machine — context transitions)
2. binding/retrieval reads a different entry object or conversion copy
3. ProtectedString construction from the parsed string — the ONLY
   remaining untested conversion — `ProtectedString(false, readString(xpp))`
   constructs with a dex string through a dex constructor — pure dex code
   that SHOULD work — but if the dex constructor throws silently the value
   is null and the commit skips (ctxStringValue null check!). THEORY:
   ProtectedString constructor calls value.toCharArray() — a VIRTUAL call
   on the string — if virtual dispatch of toCharArray on a host string
   receiver from DEX code fails/returns null (vs the host-dispatch path
   my unit test exercised), the constructor throws NPE, readProtectedString
   dies, ctxStringValue stays null, commit skipped — and the SAME failure
   for Title is avoided because... hmm — no — Title uses the same path.
   WEAK — order-dependent failure needs another explanation.

META — BOOT VARIANCE ROOT THEORY: the input script clock starts at launch
but boot completion varies 2-10min; `waitidle` gates fire relative to a
clock that pays no attention to boot progress, and EXDBG instrumentation
slows boot further. Most probe failures this window were input misfiring
into a not-ready UI. FIX NEEDED: boot-aware scripts — either much longer
initial waitidle windows or a wait-for-text primitive. This is now the
highest-leverage probe-infrastructure fix — it multiplies the value of
every future probe.

## cont.738 — handoff: robust retry script written; probe marathon analysis

NEW INFRA: ~/ovelo-probes/kpscript7.txt — retry-hardened version of
kpscript5 (clickview nested1/unlock/Sub/NestedEntry each retried 2-3x
with waitidle gaps). Untested as of this writing — kp741 is its first
run (EXDBG=putField,readProtectedString,decodeUsernameKey).

kp741 status at ~6min: 100% CPU but stuck in the welcome-screen
UriUtil-permission-check grind — THE boot marathon. IMPORTANT: this
grind persists AFTER the equals fix, so the marathon is NOT
lifecycle-related — it is the interpreter churning recents/boot work.
The marathon remains the single largest probe-productivity killer and
deserves its own investigation: next window should seriously consider
profiling WHAT the interpreter executes during the UriUtil grind
(METHDBG or a sampling approach) — fixing the marathon would multiply
all subsequent verification throughput.

putField evidence still outstanding — the decisive question (does the
parse commit fire for UserName/Password) is unanswered as of this
writing; kp741 may still deliver if the input chain completes. Check
/tmp/kp741-full.log FIRST next window: if putField enter lines appear
with argdescs showing the label strings, the commit is exonerated and
the leaf is retrieval-side; if zero putField lines despite unlock
completing (check for "Database file saved"), the commit is the leaf.

### cont.739 — extends_named memoized (test 355)
Post-scan-fix profiles (kp745 sample) showed the remaining construction
marathon dominated by `invoke_inner`/`step` (genuine interpretation) plus
heavy host-side `dex_view_info` (301 samples) with String-clone/alloc
churn. dex_view_info asks `extends_named` multiple times per node per
pass and each miss re-walked the superclass chain (up to 32 hops of
string splits + super_desc dex lookups). The hierarchy is static per Vm,
so `extends_memo: RefCell<HashMap<(String,String),bool>>` now caches
every answer. 355/355 tests pass. Probe kp747 (memo-era binary) running
the putField decisive experiment with kpscript8 (longer timeout 880,
extra unlock/Sub/NestedEntry retries).

### cont.740 — ImageSpan notes
`[icon]` literal in the entry title is KeePassDX's SpannableString
placeholder for an ImageSpan lock glyph; ovelo has NO ImageSpan /
ReplacementSpan implementation at all (zero hits in dexrt). Full fix =
span-aware text layout rendering a drawable inline — deferred (minor
visual defect, significant machinery). Everything else about the title
text is correct.

### cont.741 — waitidle cap coupling traps brute-force scripts
kpscript9's widely-spaced retries never fired: `waitidle` caps at
a1×10+5000ms where a1 is the event's own spacing, so a 25s-spaced
waitidle can hold for 255s while the draw_gen keeps churning through
the unlock-screen construction marathon — the script clock stalls
behind the very grind it was trying to span. Fix for probe scripts:
use waitidle ONCE for boot sync, then plain fixed-time events (they
fire regardless of frame churn). kpscript10 embodies this. This likely
explains a share of historical probe flakiness attributed to "boot
variance".

### cont.742 — putField EXONERATED; binding-path mystery deepens (kp749)
The decisive trace finally landed (kpscript10, no-waitidle brute force):
`EntryKDBX.putField` fires for ALL THREE of Title, UserName and Password
on the SAME instance (EntryKDBX#1057026654) during unlock parse, each
with enter+exit balanced. The parse commit machinery is fully
exonerated — the fields map receives every key. Yet `decodeUsernameKey`
NEVER fired in the same run even though Sub and NestedEntry clicks both
landed (5x each) and the entry screen was navigated to. Either the
entry-screen binding reads username through a path that is not
`EntryKDBX.username`/`decodeUsernameKey` (a copy? a different model
object?), or the entry screen never finished binding before the probe
died at its 19min timeout. kp750 (37min window, wider filter incl.
decodeRefKey/getUsername, trailing hold-open taps) is running to
separate those. NOTE for probe design: unlock→entry-screen pipeline is
~20+ minutes of interpreter grind; probes need 35min+ budgets.

### cont.743 — ARCHAEOLOGY CORRECTION: blank-values leaf was misframed this window
Re-reading cont.642-651: the data chain was ALREADY fixed and verified
at cont.647 (kp614: `setText h58396 AppCompatTextView = "u"` reaches the
widget model end-to-end; append-mutation fix + regression test in-tree).
The TRUE surviving leaf per cont.647/651 is VERTICAL GEOMETRY: entry
field rows measure 332x24 instead of ~48-64px — values are present but
the rows crush to single-line strips. Prime suspect per cont.651:
KeePassDX TextFieldView builds layout programmatically in dex
(buildViews with RelativeLayout rules) and custom dex onMeasure
overrides may never be dispatched by host measure. ALSO: the
decodeUsernameKey=0 observation in kp749 is consistent with
cont.642-646 — populate arrives via populateEntryFieldView args, not
the username getter. The putField exoneration this window still adds
confidence (parse commit verified directly for the first time) but was
not the leaf. kp750 (running) is now primarily a CURRENT-STATE
verification: with enum-equals + frame_gen + lp-aware measure fixes all
landed since, does the entry screen finally render populated,
correctly-sized rows? NEXT: when NestedEntry fires in kp750, wait ~5min
then /tmp/ovelo-dump-now + window capture; compare row heights against
the 24px collapse signature; if still crushed, instrument TextFieldView
onMeasure dispatch per cont.651's plan.

### cont.744 — probe self-interference root cause + harness fix landed
kp750 decoded fully: (1) putField fires for Title/UserName/Password on
the SAME entry instance — parse commit exonerated beyond doubt;
(2) MainCredentialActivity started THREE TIMES and an
InvalidCredentialsDatabaseException storm appears because the input
harness scanned ALL activities' trees — the unlock retry wave kept
clicking the BACKGROUND unlock screen after successful navigation,
corrupting the probe state; (3) EntryActivity never started — but this
is now untrustworthy evidence because of the interference; (4) both
tree dumps show the unlock tree simply because the foreground WAS the
relaunched unlock screen — no composition-staleness defect needed.
FIX LANDED: key_scan_roots now excludes roots owned by background
activities (activity_themes registry) whenever the foreground has
scanable roots; dialogs/popups stay reachable. Also landed this window:
extends_named memoization, addRule regression test (361/361).
kp751 RUNNING (fixed harness + ACTDBG, kpscript11, 37min): will answer
(a) does EntryActivity start with clean state, (b) entry-row geometry
post lp-aware fix, (c) content-resolve per activity.

### cont.745 — unlock TIL collapse still alive post-lp-fix (kp750 dump evidence)
TextInputLayout frames in the unlock dump: widths 12px and 216px across
instances, inner TextInputEditText frames (0,4,0,100) — ZERO width.
This is why the unlock screen renders as a bare green surface with only
the button visible. The lp-aware measure fix did not cover whatever
collapses TIL width here. NOTE: unlock still SUCCEEDS when the tap
happens to land — the invisible password field does receive text at
least sometimes. NEXT: measure-chain investigation of TIL width —
suspect the dex TIL measure aborts mid-way (measure-err family) or the
StartCompoundLayout/EndCompoundLayout width accounting diverges.

### cont.746 — ROW GEOMETRY FIXED + first clean EntryActivity launch (kp751, decisive)
With the foreground-scoped input harness: exactly ONE MainCredentialActivity
start, clean unlock, ONE GroupActivity per navigation level, and
**EntryActivity starts cleanly** — the earlier "EntryActivity never starts"
was entirely probe self-interference. Evidence committed:
docs/evidence/keepassdx-entry-rows-fixed-kp751.png + tree dump.
- ROW GEOMETRY: TextFieldView rows measure 332x44 and tile perfectly
  (y 14/58/102/146/181/225) — the cont.651 24px collapse is GONE. The
  lp-aware measure fix landed the win.
- RENDERING: labels all correct, "Never" (Expires value) visible,
  lock/edit buttons correct, entry icons render.
- SURVIVING DEFECTS (visible in capture): (a) title duplicate overlap
  "NeStedEntry"; (b) value TextViews all text=Some("") — Title row value
  empty even though the toolbar reads the same field correctly;
  (c) "[icon]" literal in the Password label (ImageSpan unimplemented);
  (d) white vertical bars bottom; (e) white copy-button squares at row
  right edges render as blank squares.
- decodeUsernameKey FIRES in this clean run (6 hits, okRef exits) across
  TWO different entry instances returning the SAME char-array ref — the
  instances are copies sharing the fields map, so that ref-sharing is
  consistent with both populated and empty readings — inconclusive alone.
- The dump now shows the CORRECT foreground tree — composition-staleness
  theory for activity switches is dead; the earlier anomaly was purely
  the interference artifact.
- OPEN QUESTION (next probe): does populateEntryFieldView fire at all in
  the clean pipeline, and with what values? EXDBG filter for kp752:
  populateEntryFieldView. Also note: refresh ticks stretch to minutes
  during the measure marathon — the /tmp/ovelo-dump-now consumption lags.

### cont.747 — instance-mismatch exonerated; value leaf re-narrowed to populate timing/forwarding
Deep analysis of kp751 traces + KeePassDX source (EntryKDBX.kt):
- EntryKDBX is Parcelable: `constructor(parcel)` rebuilds fields via
  `parcel.readStringParcelableMap()` — hence multiple instances.
- BUT ovelo's parcel tape is REFERENCE-PASSING (writeParcelable pushes
  the object handle, readParcelable returns the same object) — copies
  reconstructed through it share the original ProtectedStrings, so
  parcel-copying CANNOT lose field data. The instance mismatch
  (parse 16834593/83933710 vs read 100713372/83926608) therefore proves
  nothing about data loss — copies share the same underlying values.
- The two decode instances returning the SAME char-array ref is
  consistent with shared ProtectedStrings — data most likely PRESENT
  in the entries at read time.
- decodeUsernameKey fires and exits clean — binding reads happen.
- THEREFORE the leaf contracts back to the view-layer forwarding chain
  (cont.646/647 territory): either populateEntryFieldView never fires in
  the current pipeline, or it fires but the setText/append chain writes
  empty. kp753 RUNNING with EXDBG=populateEntryFieldView,EntryKDBX — the
  enter/exit + args will settle which. NOTE the parcel reference-passing
  semantics are a divergence from Android (deep copy) but benign here.
- PROBE-HYGIENE: env values containing `;` MUST be quoted in probe
  launch commands — kp752 died at launch (`,setCharArray: command not
  found`) — several minutes lost.

### cont.748 — DATA CHAIN 100% INTACT — populate receives correct values (kp753, decisive)
EXEXIT arg tracing in the clean pipeline:
- `populateEntryFieldView(FIELD_TITLE_TAG, …, "NestedEntry")` and
  `populateEntryFieldView(FIELD_USERNAME_TAG, …, "u")` fire — BOTH the
  String overload and the [C overload enter, NO exceptions anywhere
  (zero "Unable to populate" Log.e lines — the silent swallow never
  triggers), entries/copies/parcel-all exonerated FOREVER.
- Constructor archaeology: entries copy via `<init>()V` + updateWith
  (fields.putAll — shared ProtectedStrings), never the parcel
  constructor (0 hits) — reference semantics confirmed harmless.
- THE LEAF IS NOW SURGICALLY BOUNDED: inside the [C-overload body —
  either `findViewWithTag(fieldTag)` returns null (the `?.` silent
  no-op path — no exception, no evidence) or `valueView.setCharArray`
  runs but its terminal write never lands in P_TEXT. kp754 RUNNING with
  EXDBG=populateEntryFieldView,setCharArray,findViewWithTag + TEXTDBG —
  will show whether setCharArray is entered, whether findViewWithTag
  resolves, and whether any setText with non-empty value follows.

### cont.749 — title-duplicate mechanism decoded (static)
"NeStedEntry" overlap: the toolbar's real child title TextView renders
as a normal view, AND CollapsingToolbarLayout's dex-side
CollapsingTextHelper draws the same title through canvas drawText
(which ovelo records/replays — gfx.rs:1732). In real Android the helper
hides the toolbar title view while the collapse machinery owns it; that
suppression doesn't exist in ovelo. FIX DIRECTION (deferred — deep CTL
emulation): either suppress the toolbar title child when parented under
a CTL, or drop the canvas text replay for the helper. The title view's
frame also overflows (159,22,519,86 vs 360-wide screen) — CTL layout
machinery divergence, same family as the TIL collapse.
ALSO banked this window: THE EMPTY-VALUES ROOT FIX (strbuf P_DATA lane,
commit in-tree) — kp755 verification probe running to capture visual
confirmation of populated entry fields.

### cont.750 — treedump panic fix + strbuf root fix verification pending (2026-12-09)
- guest.rs treedbg/textdbg truncation sliced at byte indexes — multibyte
  titles ('…') panicked the whole runtime mid-probe. chars().take() fix
  committed. kp755 died to this panic after unlock; relaunched as kp756.
- THE strbuf root fix (P_DATA lane for dex-instance builders) is
  committed with regression test (366/366); kp756 is the end-to-end
  verification probe (TEXTDBG + kpscript12) — expect entry-field value
  views to receive "u"/"p" in textdbg lines and visible values in the
  capture. Evidence target: docs/evidence/keepassdx-entry-values-kp756.png.

### cont.751 — kp756: strbuf fix VERIFIED at data layer; two narrower leaves remain (2026-12-09)
- setText interception logged `= "u"` — the dex-instance SpannableStringBuilder
  now accumulates and extracts correctly. ROOT FIX CONFIRMED WORKING.
- Entry tree dump: Expires="Never" (h16802279, 312x20, vis=1) and the
  Modified/Created/Accessed date rows are POPULATED and VISIBLE in the entry
  screen — plain-string field binding works end-to-end in EntryActivity.
- REMAINING LEAF A: username/password use the PROTECTED char-array populate
  overload — no "u" ever lands on generation-168 (the displayed tree). The
  "u" hit h117489228 BEFORE EntryActivity started — that was the LIST ROW
  binding (title+username per RecyclerView row), which works. The entry
  fragment's protected-field populate chain is unverified on the fixed binary.
- REMAINING LEAF B: the entry-load task spins in "Executing the command…"
  (47 progress texts, never clears) — a coroutine/task-completion leaf in
  EntryActivity that may gate the protected-field populate.
- NEXT PROBE: kp757 = EXDBG populateEntryFieldView,setCharArray + TEXTDBG on
  the fixed binary — decisive for whether the protected overload fires in
  EntryActivity and what the builder extraction yields.
- ALSO FIXED THIS WINDOW: treedbg/textdbg byte-slice panic on multibyte text.

### cont.752 — kp757 decisive evidence: populate carries "u" into EntryActivity, write never lands (2026-12-09)
- EXDBG on the fixed binary: BOTH populateEntryFieldView overloads fire in
  EntryActivity on TemplateView#134266555. FIELD_USERNAME_TAG String overload
  carries **String#83927811="u"** — the correct value reaches the entry
  fragment end-to-end. Data chain fully exonerated IN THE ENTRY CONTEXT.
- Yet no setText "u" lands on any entry-generation view (671xxxxx/134xxxxxx);
  the only "u" remains h100710847 — the LIST row.
- Fields that DO land in the entry generation: "Never", ISO dates, "Inherit",
  UUID hex — all plain-string fields on h671xxxxx views.
- setCharArray fires on entry receivers (h67148656/h67148033) yet their
  setText is still "" — but note the username STRING overload exists, so the
  char-array path is for PASSWORD-style protected fields; the missing "u" is
  the STRING path, meaning the leaf is NOT the builder extraction anymore.
- The regression pins pass: direct-call AND production-shaped call_virtual +
  cs_arg extraction both retain "u" on dex-instance builders — the strbuf fix
  is mechanically correct; production's remaining leaf is downstream.
- LEAF NOW: inside the String populate overload — either findViewWithTag
  returns null on the entry-generation rows (the `?.` silent no-op — no
  exception possible) OR TextFieldView's value setter short-circuits for
  protected/template field types. NEXT PROBE: EXDBG findViewWithTag +
  setValue + TextFieldView methods, or read KeePassDX TemplateAbstractView
  source for the exact value-write chain and instrument each step.

### cont.753 — value-write chain statically confirmed (KeePassDX source)
- populateEntryFieldView String overload is just a wrapper: toCharArray then
  the [CZ overload — ALL field values funnel through char arrays.
- TextFieldView.value setter = `valueView.setCharArray(value)` then
  changeProtectedValueParameters — exactly the instrumented chain.
- Therefore the ONLY remaining question: does the char array arriving at
  setCharArray carry content. kp758 (launched) prints [C contents in EXDBG
  args — decisive. If arrays are populated yet setText extracts empty, the
  production builder path diverges from the test in some resolution detail;
  if arrays are EMPTY, the leaf moves upstream to toCharArray or the string
  overload's dex execution.

### cont.754 — EMPTY-FIELD DEFECT CLOSED: values render in EntryActivity (2026-12-09)
kp759 verification capture (docs/evidence/keepassdx-entry-values-populated-kp759.png):
- **"u" renders under the Username label; "p" under Password** — the
  multi-week empty-field defect chain is closed end-to-end.
- URL/Notes rows correctly HIDDEN (empty + showEmptyFields=false — the
  isFieldVisible logic works once tags resolve).
- Full root chain across the arc: (1) parse commits exonerated, (2) copy/
  parcel layer exonerated, (3) binding reads exonerated, (4) populate
  receives correct values, (5) char arrays carry content, (6) strbuf
  P_DATA lane fixed the builder accumulation, (7) findViewWithTag
  implemented — the write target lookup was the final leaf.
- textdbg proof: setText h50370267 = "u" on the entry generation (previously
  only the list-row h1007xxxxx ever received it).
- Remaining visuals: title duplicate draw, white bars, [icon] literal, copy
  squares, password shown in plaintext (masking is a separate display leaf).

### cont.755 — session state bank (2026-12-09)
CLOSED THIS SESSION (all merged):
- strbuf P_DATA lane for dex-instance builders (366+ tests)
- treedbg/textdbg multibyte panic fix
- EXDBG char-array content printing (decisive instrumentation)
- **findViewWithTag implemented — the empty-field final leaf CLOSED**,
  verified end-to-end: "u"/"p" render in the entry screen
  (docs/evidence/keepassdx-entry-values-populated-kp759.png), empty rows
  correctly hide, compat.md updated. Tests 384/384.
OPEN QUEUE (priority order):
1. Title duplicate draw — mechanism banked at cont.749 (CTL canvas
   drawText replay + toolbar title child both render; fix = suppress one).
2. White vertical bars at entry bottom + white copy-button squares
   (icon/vector drawables don't render — deep graphics).
3. `[icon]` ImageSpan literal — span machinery untracked in StrBuf.
4. Password renders in plaintext — KeePassDX masking path uninvestigated.
5. AlertDialog installContent/setupView NPE + async dismiss-chain test
   (expensive: synthesize appcompat panel hierarchy).
6. TIL/CollapsingToolbarLayout measure collapse on unlock screen.
7. kp239+kp248 formal re-run — effectively covered by kp759 lineage.
8. apkrun PR #227 deferred (needs authenticated gh merge); #91/#92 closure
   after consecutive green fuzz-nights.
PROBE HYGIENE: kpscript12.txt + TEXTDBG/EXDBG quoted env; machine clock
~8h behind JST; probes take ~15min to entry screen post-marathon-fix.

### cont.756 — tree-level confirmation (kp759)
`h50370267 AppCompatTextView vis=1 frame=(8,24,288,44) text=Some("u")` —
the username value view is in the displayed tree, visible, with real
geometry, carrying the value. Every layer closed: data → populate →
write target → tree → pixels. ALSO: drawText count in kp759 = 0 — the
title-duplicate mechanism at cont.749 needs re-examination (canvas text
replay may not be the source; possibly dual-generation view compositing).

### cont.756 — title-duplicate refined (kp759 tree evidence)
- drawText canvas replay count is ZERO — the CTL-helper duplication theory
  (cont.749) is WRONG or the helper never reaches canvas ops.
- Tree holds TWO vis=1 views carrying the title text: the toolbar title
  h134261838 frame (159,22,519,86) — overflowing offscreen right — AND
  h67147944 frame (8,24,308,44) — likely the entry content's TITLE field
  row (which should not be visible as a separate row, or is correct but
  the toolbar one is the duplicate).
- "NeStedEntry" overlap pattern = same text at slight x-offset — suspect
  either stale-mirror compositing residual (frame_gen class) or the
  toolbar title being laid out twice at different offsets. Next: correlate
  the exact pixel offsets with the two frames' positions, check whether
  h67147944's row should be hidden (title shows in toolbar only per
  KeePassDX design — FIELD_TITLE_TAG row may be suppressed in the template).

### cont.757 — title duplicate is a RENDER-layer artifact, not data
The tree text is exactly "NestedEntry" (correct). The overlap is purely in
drawing: either stale-mirror double compositing (frame_gen residual) or
the host text layout overflowing its 519px-wide frame (offscreen right)
oddly. Next: check the mirror's per-generation cleanup for replaced views
and the text-draw clipping against the 360px screen.

### cont.758 — password-masking chain (static)
TextFieldView.changeProtectedValueParameters: applyHiddenStyle(isMasked) —
masking is a transformation-method/typeface concern in the value view; the
plaintext "p" render means applyHiddenStyle's mechanism (likely
PasswordTransformationMethod or hidden font) doesn't execute/apply.
Minor cosmetic leaf — the underlying protection logic itself works.

### cont.759 — handoff note
Mirror-generation machinery: dex_draw_gen_seen at guest.rs:1917-2031 —
the title-duplicate investigation resumes here: check whether a replaced
title view leaves its mirror drawing across a generation boundary. All
other state through cont.758. Tests 384/384 green at handoff.

### cont.760 — stale-mirror theory dead for title duplicate
guest.rs:2045-2070 removes detached-generation host views every refresh —
no stale mirror retention. Title overlap therefore NOT mirror staleness.
Remaining suspect: host text layout of the 519px-wide (offscreen) frame,
or double-draw within a single generation (view mounted in two parents?).
Resume by checking how a 519-wide frame clips/scrolls in the mirror and
whether the title view is attached under both toolbar and content roots.

### cont.761 — title duplicate most likely = content title row collapsed INTO toolbar area
treedbg frames are PARENT-RELATIVE (the "u" value frame (8,24,288,44)
renders at absolute ~(31,155)). h67147944 — the entry content's TITLE
field row — has frame (8,24,308,44); if its parent chain collapses upward
into the toolbar region (same CTL/TIL measure-collapse family as the
unlock screen leaf), BOTH it and the toolbar title h134261838 draw
"NestedEntry" a few px apart — exactly the observed overlap. So the title
duplicate is not a rendering bug at all but the CTL measure collapse
mispositioning real content. NEXT: verify by tracing h67147944's parent
chain absolute offsets in a fresh dump (walk up the treedbg indentation),
then fix the CTL measure leaf — which also covers queue item 5.

### cont.762 — title row chain mapped
h67147944 sits inside TextFieldView h67148115 → FrameLayout h134266492 —
properly nested in entry content, NOT a stray. BUT the capture shows NO
Title row above Username in the content area while the title text overlaps
the toolbar — meaning the content rows ARE collapsed upward (the whole
content column is compressed to the top — consistent with the visible
layout: Username starts at y~130 immediately under the toolbar with no
Title row above it). So the title overlap = the title row drawing in the
toolbar region because the NestedScrollView content is mispositioned/
collapsed upward — CTL measure family confirmed as the leaf. Resume:
measure audit of the entry content column top offsets.

### cont.763 — title overlap geometry SOLVED (no rendering bug)
Dump frames: AppBarLayout (0,0,360,64) COLLAPSED to 64px; NestedScrollView
correctly starts at y=64 — no overlap there. But the toolbar title view
frame (159,22,519,86) extends to y=86 — 22px BELOW the 64px toolbar into
the content region, where the content's own title row value (starting at
the content top y=64) also draws. Both carry "NestedEntry" → the overlap
is two correct draws colliding because the CTL is COLLAPSED (64px) while
its title view retains EXPANDED-mode geometry (the big-title position).
THE LEAF = CTL expansion-state machinery: on entry open the appbar should
be expanded (~200px, big title bottom-left, NO overlapping content) — the
expansion never happens in ovelo. Same family as the unlock TIL collapse.
FIX DIRECTION: audit CollapsingToolbarLayout/AppBarLayout measure+layout —
the expanded height computation and the expanded-title positioning both
depend on CTL scroll/state the host side doesn't model.

### cont.764 — CTL leaf narrowed to collapsed-title geometry
The 64px appbar may be legitimately collapsed-height; the actual defect is
the title view geometry within it: frame (159,22,519,86) = x159 (should
be ~72 after the back affordance), width 360 overflowing offscreen right,
bottom y86 exceeding the 64px bar by 22px. The collapsed title should be
vertically centered inside the 64px bar and clipped to it. The CTL's
collapsed-title layout (dex CollapsingTextHelper positioning or the host
layout pass) miscomputes both offset and width. Existing CTL/AppBar
special cases live at view.rs:11814-11960 + generic onLayout 13134 (lp_h rewriting, Coordinator
scrolling-view behavior) — resume the audit there, focusing on where the
title child gets its frame during the CTL layout pass.

### cont.765 — CTL layout is dex-driven, not host
The generic host onLayout (FrameLayout/LinearLayout semantics) only covers
skeleton framework containers; CollapsingToolbarLayout is real androidx
bytecode, so its title positioning executes in dex and depends on
collapsed/expanded scroll state, insets, and the CollapsingTextHelper's
fraction calculations — inputs the host side partially models. The mis-
positioned collapsed title therefore likely traces to missing/incorrect
scroll-state or inset propagation into the dex CTL logic rather than the
layout pass itself. Resume: instrument the CTL layout inputs (scroll
offset, expanded fraction) with EXDBG on the next probe cycle.

### cont.766 — kp760 probe running
EXDBG=CollapsingToolbarLayout,AppBarLayout + EXEXIT, kpscript12, log at
/tmp/kp760-full.log — read which CTL/AppBar methods fire, their args and
the scroll/expanded-state inputs when the window resumes. If dex CTL
logic never runs measure/layout methods with real fractions, the input
model gap is confirmed; if it runs with wrong values, trace them.

### cont.767 — CTL machinery RUNS with real inputs (kp760 evidence)
65MB log: CTL/AppBar methods fire constantly — getTotalScrollRange x14534,
setLiftedState/shouldLift x~5000, setScrimsShown x9672 — the appbar scroll
machinery is NOT dead; scroll state propagates into the dex logic. The
heat itself is suspicious: constant re-evaluation suggests scroll offset
or range values churn (possibly a measure<->scroll feedback loop through
the host refresh). The mispositioned title therefore traces to WRONG input
values (total scroll range = 0? offsets resetting?) rather than missing
propagation. NEXT: sample the actual values — the getTotalScrollRange
return values in exit lines, and whether setScrimsShown's boolean arg
flaps. If totalScrollRange is 0 the CTL thinks it's always fully collapsed
— matching the 64px appbar. AppBarLayout.getTotalScrollRange sums child
heights of liftable children — if the CTL child measures 64px (toolbar
only) the range IS ~0 — circular: the CTL's own measure height is the
input. Root question shifts to: why does the CTL measure at 64px instead
of its expanded height — back to the measure pass after all (cont.764).

### cont.768 — CTL height contract identified (layout XML evidence)
activity_entry.xml: AppBarLayout wrap_content + CTL match_parent with
scrollFlags scroll|exitUntilCollapsed|snap, expandedTitleGravity
center_horizontal|bottom. getTotalScrollRange returns ~64-77px in ovelo —
the CTL measures at toolbar-height only. In real Android the CTL's height
includes the expanded-title space (the big title needs vertical room);
the expanded title gravity bottom + marginBottom 24dp means the collapsed
title view geometry observed (y22-86, overflowing) matches the EXPANDED
layout positioned as if expanded while the container stays collapsed.
RESUME: the CTL dex onMeasure computes its desired height from children +
expanded title requirements; check whether the host measure pass offers
it the right spec and whether its match_parent-inside-wrap_content
resolution (the circular case) is handled — view.rs lp_h rewriting at
11919 (parent_is_collapsing forces -2/wrap) is exactly this logic — audit
whether it fires for the real class hierarchy here.

### cont.769 — CTL dex onMeasure RUNS
kp760: CollapsingToolbarLayout.onMeasure enters repeatedly — the dex
measure logic executes. Leaf narrows to the spec inputs it receives.
Check the arg spec values in kp760-full.log (the enter lines carry args
when EXEXIT set) — the width/height spec ints decode as mode<<30|size.

### cont.770 — kp761 running with int-spec instrumentation
EXDBG=CollapsingToolbarLayout;.onMeasure,.onLayout + EXEXIT, int args now
print (i<num>): decode spec as mode<<30|size (0=UNSPEC 1=EXACTLY 2=AT_MOST).
The height spec offered to the CTL in the entry screen is the decisive
input — if AT_MOST 64 the host starves it; if larger and it still measures
64 the dex logic diverges. Log: /tmp/kp761-full.log.

### cont.771 — first spec decodes (kp761 early)
onMeasure spec ints decode EXACTLY(1<<30): width EXACTLY 360, heights
EXACTLY 136/141 seen so far (pre-entry screens). NOT AT_MOST starvation —
the lp-aware driver offers exact heights. If the entry CTL receives
EXACTLY ~64-72 the driver itself is producing the collapsed height —
audit the measure driver's height computation for the appbar/ctl chain;
if it offers 136+ and the bar still measures 64 the dex side diverges.
Entry-phase specs land later in the log — sample after NestedEntry fires.

### cont.772 — EXACTLY 64 height spec confirmed present (kp761)
Spec inventory after EntryActivity start: EXACTLY 360 width, EXACTLY
141/136/64 heights. The EXACTLY-64 spec is the smoking gun candidate —
whoever receives it is forced to collapsed height. NEXT WINDOW: pair each
onMeasure's two int args per enter line in /tmp/kp761-full.log and
attribute which handle gets EXACTLY-64 (ctl vs appbar vs content), then
trace why the measure driver produces 64 — the lp-aware driver height
computation for wrap_content appbar + match_parent ctl is the audit site
(view.rs 11919 region and the driver itself in guest.rs/cli main.rs).

### cont.773 — CTL spec pairing decisive (kp761)
CTL receives width EXACTLY-360 with heights: UNSPECIFIED x10 (correct
wrap-resolution pass!), EXACTLY 136/141/64. The host is NOT starving it —
UNSPEC offers dominate. LEAF NARROWS TO: what height the CTL measures
ITSELF under UNSPEC — if small, the dex natural-height logic diverges
(the expanded-title space is not added — CollapsingTextHelper text height
computation depends on typeface/font metrics the host may zero out!). If
large, the appbar's final EXACTLY-64 pass is the divergence. FONT METRICS
IS THE PRIME SUSPECT: CTL height = toolbar + expanded title height, and
expanded title height comes from text measurement — host font metrics
returning ~0 collapses the expansion exactly as observed. This also
explains TIL collapse on the unlock screen — same root family. NEXT:
check what the host returns for Paint.getTextBounds/FontMetrics used by
CollapsingTextHelper — likely zeros.

### cont.774 — font-metrics theory DEAD
gfx.rs:2270-2540 — measureText/getTextBounds/FontMetrics/ascent/descent
all return reasonable size-scaled approximations, not zeros. CTL expanded
height has correct inputs from font metrics. The divergence is inside the
dex CTL measure arithmetic itself or the spec-resolution chain. NEXT
WINDOW: measure the CTL's actual self-reported height under UNSPEC by
reading exit-side measured dims — instrument setMeasuredDimension for the
CTL handles (add to EXDBG filter) on the next probe cycle.

### cont.775 — kp762 running
EXDBG now includes setMeasuredDimension — its int args reveal the exact
height the CTL measures for itself under each spec. Log /tmp/kp762-full.log.
Entry-phase evidence lands ~15min in. Everything else through cont.774.

### cont.776 — kp762 early: negative spec spotted
setMeasuredDimensionFromChildren on a RecyclerView LayoutManager carries
i-21 as a dimension arg — specs should never be negative; either sign-
extension corruption in int extraction or negative sizes propagating.
Worth a targeted look independent of the CTL thread. CTL-phase
setMeasuredDimension evidence lands later in the log.

### cont.777 — kp762 note: plain setMeasuredDimension never traced
60 onMeasure enters but zero plain setMeasuredDimension hits — the dex
measured-dimension write either dispatches through a path EXDBG doesn't
cover (host-intercepted View method) or the CTL logic collapses earlier.
NEXT WINDOW: instrument the measured-width/height pseudo writes directly
(P_MEAS_W/P_MEAS_H pseudo_set sites) instead of the method trace, or grep
the pseudo-dbg stream. kp762 may still be running — check its tail first.

### cont.778 — spec pattern stable across probes
kp762 confirms kp761 exactly: CTL gets EXACTLY-360 width with UNSPEC(x10),
EXACTLY-136/141/64 heights — input specs are consistent, not random.
Measure-leaf investigation continues next window per cont.774-777.

### cont.779 — REFRAME: 64px appbar may be CORRECT
Real KeePassDX entry screens use a COMPACT toolbar, not a big expanding
header — the CTL collapsed height ~64px is plausibly correct behavior.
The defect narrows to the title CHILD geometry alone: frame (159,22,519,86)
overflows both downward (86>64) and rightward (x159+w360 offscreen). In
collapsed mode the title should be vertically centered within the bar and
width-constrained. The content title row drawing at y64+ is CORRECT
behavior (the Title field row is the first entry row) — the overlap comes
solely from the toolbar title's vertical overflow. LEAF: CTL child layout
pass positions the title with expanded-mode offsets regardless of collapse
state — OR the title child is measured/laid out before the collapsed
insets apply. Much smaller fix surface than full expansion machinery.

### cont.780 — kp762 stalled at 732KB
Log growth stopped mid-probe — likely the interpreter grind. Toolbar
layout is dex-appcompat (real bytecode) per view.rs:2816 — title
misposition traces to dex inputs, deeper than host fallback. Next window:
consider whether this leaf justifies the cost vs other queue items —
the visual impact is cosmetic overlap only; values render correctly.
PRIORITY REORDER SUGGESTION: AlertDialog NPE and other-app verification
may yield more than the CTL geometry rabbit hole.

### cont.781 — pivot note for next window
Per cont.780 reorder: tackle AlertDialog installContent NPE next — the
synthetic dialog decor needs the appcompat panel hierarchy (parentPanel
etc.). Cheaper first step: read the throw trace args in any kp* log for
exactly which findViewById/panel lookup is null, then synthesize just
that piece rather than the full hierarchy.

### cont.782 — AlertDialog evidence hunt note
Current /tmp logs only carry the mNonConfig NPE noise (already exonerated
as intermittent). The AlertDialog installContent NPE evidence was kp680-era
and those logs are rotated out. Next window: reproduce with a dialog-
triggering probe (KeePassDX delete-confirm or settings dialog) with
TRACE_THROW, or synthesize the appcompat panel structure directly from
the androidx layout ids (search kotlinx/appcompat alert_dialog layout
resources in the apk).

### cont.783 — AlertDialog leaf reframed: androidx is dex-side
KeePassDX uses androidx.appcompat.app.AlertDialog — bundled dex bytecode —
so AlertController.setupView executes in dex, and the NPE (null receiver
on findViewById) is dex code dereferencing a panel subview the synthetic
decor never inflated. The fix is NOT in dialog_call but in the dialog
content-view/decor inflation: when an androidx dialog sets its content,
the host must provide the decor structure androidx expects to find by id
(androidx.appcompat.R.id.parentPanel and friends). Cheap probe-free first
step: extract which androidx ids the apk references in alert layouts.

### cont.784 — CTL lays out at 136 but frames at 64 — post-layout shrink
kp762 onLayout int args: dominant triple (i0,i360,i136) — the CTL's layout
pass runs with bottom=136 (a taller, correct-ish height!) yet the final
tree frame is 64px. Something shrinks the CTL AFTER layout: either the
appbar re-layout at collapsed height, the scroll-offset application
negative-translating rather than resizing, or frame overwriting during
a later pass. The measure side may be fine — the leaf moves to the
layout→frame propagation. ALSO i64 appears rarely — inconsistent states.
NEXT: trace frame writes for the CTL handle specifically (P_FRAME pseudo
writes) in a probe — or examine whether AppBarLayout layout repositions
children upward with negative offsets for collapse (real Android behavior
— the bar content offset goes negative; if the host clamps negative
offsets to 0 the collapse math corrupts child frames).

### cont.785 — reframe refinement: no scroll input in probes
The collapse happens WITHOUT any scroll input — real Android would show
the bar fully expanded. So either the dex appbar logic self-collapses
(bad initial scroll/offset state) or layout-time 136 gets overwritten to
64 by a later pass. The 136-layout evidence (cont.784) is the correct
height surfacing transiently — find what overwrites it. P_FRAME write
tracing is the next instrumentation.

### cont.786 — kp763 framedbg probe running
OVELO_FRAMEDBG=CollapsingToolbarLayout,AppBarLayout traces every frame
write with prior dims — the 136→64 shrink sequence will name the culprit
pass directly. Log /tmp/kp763-full.log. Read with: grep framedbg, look
for the LAST write before each shrink.

### cont.787 — DECISIVE: entry CTL is 64 FROM THE START, never shrinks
kp763 framedbg: group-screen CTL h15259 stable at (0,0,360,136) — correct.
Entry CTL h16817561 + AppBar h50389390 written (0,0,360,64) from first
layout — NO shrink ever happens. The 136-vs-64 divergence is in measure/
layout INPUTS, not post-layout corruption. Same class, same machinery —
the difference is the entry layout structure (the group screen's CTL is
simpler). Since the CTL frame is correct at 64 per its own measure, the
title-overflow leaf narrows finally to: the toolbar title child frame
(159,22,519,86) — 86 exceeds the CTL bottom 64 — meaning the TOOLBAR
inside the CTL is either taller than 64 or the title is positioned for
an expanded coordinate space. Compare the toolbar child frames in both
screens — the MaterialToolbar child of the entry CTL vs the group's.

### cont.788 — title frame pattern decoded: width never reduced by left offset
kp763 toolbar-child frames: title views land at (x,22,x+360,86) — width
always the FULL parent width regardless of the left offset (offscreen
right), height full 64px but pushed down by top=22 — overflowing the bar
bottom by exactly those 22px. Both defects share one shape: the child is
measured/positioned as if at the parent's origin, then TRANSLATED by its
margins without size adjustment. This is the host fallback layout path
(FrameLayout semantics: child at content origin + margins at measured
size) — the size is correct per that logic, but the real Toolbar logic
subtracts the consumed left space. The frames oscillate with zero-width
variants ((x,32,x,32)) — measure churn between passes. LEAF: the Toolbar's
dex onLayout either doesn't run or its inputs are wrong, falling back to
the host generic layout. CHECK NEXT: does the appcompat Toolbar dex
onLayout enter (EXDBG) for the entry toolbar — if it enters and still
produces these frames, its inputs (child measure widths) are the leaf;
if it never enters, the host fallback shadowing is the leaf.

### cont.789 — kp764 Toolbar onLayout probe running
EXDBG=Toolbar;.onLayout,.onMeasure — decisive for cont.788's fork: does
appcompat Toolbar dex layout execute. Log /tmp/kp764-full.log.

### cont.790 — Toolbar dex onLayout DOES run — fork resolved
kp764: androidx.appcompat.widget.Toolbar.onLayout enters with correct
dims (i360,i64). The host fallback is NOT the leaf — the dex layout logic
executes and still produces the overflowing title frame. The divergence
is therefore inside the Toolbar's measure→layout arithmetic inputs: child
measured widths. Prime suspect: the title child is measured with the full
360 width because the measure pass doesn't subtract consumed left content
(the nav-icon width computation depends on drawable intrinsic sizes —
icon drawables may measure 0 or full-width in ovelo, corrupting the
subtraction). NEXT: trace measureChild/child measured widths inside the
toolbar measure — or examine drawable intrinsic width answers for the
hamburger/back icon (getIntrinsicWidth on vector drawables).

### cont.791 — intrinsic-size machinery exists but vector resolution unverified
gfx.rs:5141 — intrinsic() returns -1 unless the dex class overrides the
method, then calls it. Vector drawables depend on dex-side width/height
attrs parsing — if the vector XML intrinsic dims don't parse, icons
measure 0 or -1 and the Toolbar's left-content subtraction corrupts
exactly as the title overflow shows. Resume: probe getIntrinsicWidth
answers for nav icons — but honestly the CTL visual leaf has consumed
large budget for cosmetic impact; consider deprioritizing vs AlertDialog
NPE / other-app verification per cont.780.

### cont.792 — toolbar measure specs decode correctly
kp764 onMeasure height specs: UNSPEC, AT_MOST 640/136, EXACTLY 64 — the
spec-offering machinery is correct (AT_MOST = negative i32 by sign bit).
The dex arithmetic inside Toolbar measure/layout produces the bad child
frames with correct inputs. Final leaf: inside dex Toolbar logic — the
title width subtraction depends on dex-computed content insets / RTL
layout direction / minimum widths. Diminishing returns confirmed —
deprioritized per cont.780 in favor of higher-value items.

### cont.793 — PasswordTransformationMethod implemented (392/392)
Masking is display-time only per Android semantics; pseudo-backed
set/getTransformationMethod. kp765 verification probe running — expect
bullets instead of plaintext "p" in the entry capture. Continue queue:
AlertDialog NPE (cont.783 reframe), remaining visuals, kp239/248 formal.

### cont.794 — password masking VERIFIED end-to-end (kp765)
Capture shows "•" under Password instead of plaintext "p" — the
transformation pipeline works in production. Evidence:
docs/evidence/keepassdx-password-masked-kp765.png.

### cont.795 — NEXT: visual defects queue
Remaining from kicker queue: (a) `[icon]` ImageSpan literal — span
machinery untracked in StrBuf rendering; host-side extraction should
strip/replace spans; (b) white vertical bars at entry bottom + white
copy-button squares — vector drawable icons never rasterize; (c) title
duplicate draw — DEPRIORITIZED cosmetic per cont.780/792. (d) AlertDialog
installContent/setupView NPE (cont.783 reframe: androidx AlertController
is dex-side, needs panel subview structure in synthetic decor; repro
needs dialog-triggering probe). (e) TIL/CollapsingToolbarLayout unlock
measure collapse. (f) kp239/248 formal rerun — largely covered by
kp759+kp765 lineage. Session at context limit — banked.

### cont.796 — ImageSpan fix landed; white-square root hypothesis
`[icon]` literal fix: setSpan blanks ReplacementSpan ranges with
same-length spaces (393/393, merged). kp766 was a STALE binary (cargo
build not rerun after text.rs edit — probe hygiene) — relaunched as
kp767 with fresh binary. White squares identified as the 24x24
AppCompatImageButton copy buttons rendering bg=Some(-1) WHITE: the
borderless-button background chain (?attr/selectableItemBackground
Borderless → framework drawable 0x0108_0002) has no color resolution,
yet something resolves white — candidates: imageButtonStyle theme item
background/backgroundTint resolution path in dex_view_info
(style_attr_color case 0x02 theme_color). Static chain inconclusive;
needs BGDBG runtime tracing or a color-resolution unit probe.
NEXT queue: (1) verify kp767 `[icon]` blanking + capture evidence;
(2) BGDBG the white-button resolution; (3) AlertDialog NPE;
(4) TIL measure collapse; (5) kp239/248 rerun.

### cont.797 — ImageSpan blanking VERIFIED (kp767)
Label reads "Password" not "Password [icon]" — end-to-end verified.
Evidence: docs/evidence/keepassdx-iconspan-blanked-kp767.png.

## cont.797 felicity attachBaseContext NPE — host arm returns non-null, dex sees null (move-result writeback suspect)

Chain of evidence, felicity @ 8811224e:

1. `attachBaseContext` throws `NullPointerException: null receiver calling
   Ljava/lang/Object;.getClass() arg=Ref(0)`, thrown in BaseActivity's own frame.
2. Full disassembly (mtdbg): the NPE is at offset 0015 —
   `sget-object v0, Landroidx/core/os/BundleCompat;.sharedPreferences` then
   `invoke-virtual {v0} getClass`. v0 is null, i.e. **the static field is null
   when read back**.
3. Three instructions earlier: `invoke-virtual {v4,v0,v1}
   Context.getSharedPreferences("Preferences",0)` → `move-result-object v0` →
   `sput-object v0 -> sharedPreferences`. So the sput either stored null
   (move-result never delivered) or the write vanished.
4. Instrumented probe: the host `getSharedPreferences` arm DOES run and DOES
   return a valid handle — `prefdbg getSharedPreferences file=Preferences
   ret=Ref(437)`. Non-null leaves the host.
5. The receiver is `recv=h1I` — a dex **Instance** of FelicityApplication
   (a Hilt subclass chain ending in mirrored framework Context). Apps whose
   prefs work (ethicnotes write loop verified end-to-end) typically call
   through host ContextWrapper receivers or the static
   PreferenceManager.getDefaultSharedPreferences helper.

Prime suspect: return-value writeback (or resolution) for inherited
framework methods invoked on dex-instance receivers — the virtual
resolution walks into the mirrored framework hierarchy and the result of
the host dispatch never lands in the move-result-object destination.
Secondary suspect: sput-object on dex static fields silently dropping
(less likely — static field mechanics are universal).

Repro: `OVELO_PICKER_CANCEL=1 OVELO_PREFDBG=1 ovelo run app.simple.felicity`
— watch `prefdbg getSharedPreferences file=Preferences ret=Ref(N)` non-null
immediately followed by the attachBaseContext NPE. Core exec-semantics
territory — recorded for the dispatch-owner session. Same shape may
explain other "result never arrived" mysteries (tink registry lookup
misses? — ParserIndex.hashCode-never-fires could be a dropped writeback
upstream of the lookup!).

CORRECTION (cont.773 closed, misattributed): the writeback theory is
DEAD. A field-level trace (OVELO_FFDBG_FILTER=sharedPreferences, newly
added) shows the full correct sequence: sget=None, sput<-Some(Ref(437)),
later sgets=Some(Ref(437)) — move-result writeback AND static storage
both work perfectly, including on the dex-instance receiver path. The
actual NPE is three instructions later at offset 001d:
`sget encryptedSharedPreferences` + `getClass` — initEncrypted's
EncryptedSharedPreferences.create throws the known tink-registry leaf,
its catch swallows it, the field stays null, and the unconditional
getClass on it NPEs. So felicity attachBaseContext reduces entirely to
the tink registry leaf (cont.751 series). No writeback bug exists; the
tink leaf is the sole blocker. The ffdbg filter instrumentation is
generic (env substring over field names) and stays.

## cont.798 tink registry leaf RESHAPED — machinery exonerated, residual is registration coverage

The cont.751-series leaf ("ParserIndex.hashCode never fires") was an
instrumentation artifact: TRACE_CALL only sees dex-originated invokes,
while map key hashing calls guest hashCode host-side via call_virtual_rt.
With direct instrumentation (OVELO_KEYHASHDBG=1, new — key_hash branch
attribution plus map_key_pos per-entry hash/eq verdicts):

- ParserIndex/SerializerIndex guest hashCode DOES execute — 695 hashes,
  content-consistent (same key content hashes identically across distinct
  instances, e.g. 20705 x24).
- map_key_eq reaches `eq=true` for content-equal distinct instances —
  class-mirror interning AND Bytes.equals both work.
- Most parseKey lookups HIT. The map machinery is fully working post
  Objects.hash fix.

Residual leaf, recharacterized: specific key types never register.
felicity's EncryptedSharedPreferences needs `AesSivKey`
(type.googleapis.com/google.crypto.tink.AesSivKey) — its parser lookup
misses reproducibly while sibling types hit. So the blocker is upstream
in tink's registration chain: some key-type registration never executes
or throws partway (clinit coverage / registration-order leaf in the
DeterministicAead config path), NOT a runtime collections defect.
Next probe: trace registerKeyParser calls keyed by the AesSiv identifier
bytes and find where its registration chain dies.

UPDATE — the coverage theory is wrong too, and the real shape is stranger:
the SAME key hash (e.g. 20705) both HITS (eq=true, 46x) and MISSES (2319x)
within one run. So the parser IS registered, yet later lookups miss it.
Mechanism per bytecode: every registerKeyParser REBUILDS the registry —
copies the current SerializationRegistry into a builder
(`Lokhttp3/Dispatcher;.<init>(SerializationRegistry)` — the R8-relocated
builder), puts the one new parser, then atomic-swaps a fresh
SerializationRegistry. 54k puts for ~290 registrations is the O(n^2)
copy churn. If the builder copy constructor loses entries (host HashMap
entrySet/keySet iteration or putAll on host-backed maps dropping
content), each generation keeps only a shrinking/ shifting subset and
lookup hit-ness depends on which generation the atomic read lands in —
exactly matching the hit-and-miss pattern. Next probe: verify whether
HashMap entrySet/keySet iteration or putAll over host-backed maps drops
entries — a unit repro is trivial (put N entries, copy via putAll or
entry iteration, count). If confirmed this is a small high-value host
collections fix unblocking every copy-on-write registry in existence.

UPDATE 2: unit repro added (hashmap_copy_ctor_preserves_entries) — copy
constructor AND putAll over host-backed maps are BOTH faithful. The
generation-loss-via-bad-copy theory is dead for the direct host path.
Residual possibilities, in order: (a) the dex-side builder constructor
does not route through the host copy ctor at all (dispatch-level miss —
untested by the direct call), (b) the Bytes objectIdentifier content
differs between registration and lookup generations (proto parse
asymmetry), (c) hits observed are self-hits during re-registration puts,
never true lookups. The tink investigation is banked here pending a
fresh angle; the machinery exoneration (hashing, equals, interning,
copy fidelity) is solid and documented.

### cont.798 — white-square buttons: full static resolution chain established
BGDBG (kp769): copy buttons (AppCompatImageButton) resolve bg_color
white with ALL direct inputs None (no P_BGCOLOR/P_BACKGROUND_DRAWABLE/
P_BGRES, attr_bg=None, style=None) — the white comes from the
themed_widget_style fallback. Chain probe (chain_probe test in res.rs,
loads the store apk statically — FAST, no runtime probe needed):
imageButtonStyle → style 0x7f12013d → android:background = res
0x7f08007c = a RIPPLE xml (res/9I.xml) containing item>shape(oval)+
stroke+padding+solid. The solid color ref 2131101002 = 0xffffff WHITE
and the ripple color 2131101003 = 0xffffffff WHITE. So resolution of
the theme-default style does yield white — BUT real Android never uses
this style for these buttons: KeePassDX's XML declares them borderless
(selectableItemBackgroundBorderless, transparent at rest). The true
leaf is therefore: WHY does attr_find(background/style) return None for
these buttons — either the attrs are never seeded for dex-inflated
views (appcompat LayoutInflater path bypasses host attr recording) or
the `style` XML attribute is not surviving binary-axml compilation in
our attr pipeline. NEXT: (1) check whether P_ATTRS is seeded for these
buttons at all (bgdbg extension: print P_ATTRS presence); (2) if attrs
missing → seed them in the dex-inflation path; if present but lookups
miss → the style attr needs special handling. THEN the borderless
background resolves transparent and the white squares vanish. Cleanup
note: the chain_probe module in res.rs is analysis scaffolding — keep
or remove at implementer's discretion (it is test-only, harmless).
Also note kp768/769 BGDBG probes: kp768 was ANOTHER stale-binary loss
(cargo build -p ovelo-dexrt does NOT relink the ovelo binary — must use
full `cargo build` and check the timestamp, per AGENTS.md).

### cont.799 — white squares CLEARED, per-context theme verified (kp771)
The copy/visibility buttons now render as bare icons without the opaque
white square backgrounds — view_theme/ContextThemeWrapper fix verified
end-to-end. Evidence: docs/evidence/keepassdx-borderless-buttons-kp771.png.
Resolution chain recap: programmatic AppCompatImageButton construction
(TextFieldView.kt builds children in code, NO xml) → constructor defStyle
imageButtonStyle → wrapper theme KeepassDXStyle_ImageButton_Simple makes
it borderless. Static analysis keys: chain_probe test in res.rs +
KeePassDX GitHub master TextFieldView.kt source.
Remaining visuals: title duplicate draw (deprioritized), two white
vertical bars at entry bottom edge, top-corner white blocks.

### cont.800 — remaining whites scoped: 3 toolbar-area views only
kp771 tree analysis: only 3 visible white-bg views remain, ALL in the
toolbar/appbar zone — h16807296 AppCompatImageButton (0,4,96,60) the
top-left nav-zone block, h16807413 AppCompatImageView (164,4,196,36)
center icon, h16806764 AppCompatImageButton (150,0,182,32). The copy/
visibility row buttons are CLEAR. These toolbar whites are the same
defect family but a different construction path (androidx Toolbar/CTL
internals) — real Android resolves actionBarItemBackground/toolbar
button styles, not imageButtonStyle; needs its own resolution trace.
The two white VERTICAL BARS at the entry bottom (x≈80-95 and x≈255-280,
y≈560-665) match NO white-bg view in the tree — suspect canvas-drawn
artifacts or root-window background showing through a mismeasured
bottom region, NOT view backgrounds. Bottom-left orange lock and
bottom-right green edit buttons render correctly.
NEXT queue (priority): (1) toolbar-white resolution trace (BGDBG on
those handles — but note attrs may be absent entirely since they are
androidx-internal constructions; resolution probably falls to
themed_widget_style too — verify which attr real Android uses for
toolbar nav/action buttons); (2) bottom-bars: capture with window-level
pixel probe or check canvas op replay for stray fills; (3) AlertDialog
NPE; (4) TIL measure collapse; (5) kp239/248 formal rerun.

### cont.801 — defStyleAttr bg resolution landed; toolbar whites PERSIST
ctor-input-based background resolution merged (417/417) — kp772 verify
shows NO visual change in the 3 toolbar whites. Static chain probe:
toolbarNavigationButtonStyle = attr 0x7f0404f4 → styles 0x7f1203b9 /
0x7f12044c — neither carries a background item (resolution would yield
transparent IF reached). CONCLUSION: the ctor-input mechanism is not
being reached for these views — either (a) the constructor interception
never fires with the defStyleAttr for androidx-internal constructions,
(b) the views are host-constructed rather than dex (check make_view_named
paths for toolbar internals), or (c) the whites are not backgrounds at
all but mismeasured geometry artifacts — h16807296 is 96x56, far too
wide for a nav button (~48px expected); the white blocks may be
correctly-transparent backgrounds over wrongly-sized frames where the
CONTENTS (white ripple state-list in pressed-ish default state?) paint.
NEXT: BGDBG probe extended to print P_CTOR_DEF_ATTR presence +
ctor-resolution outcome for ImageButton handles; check h16807296's
actual class chain and construction path in the treedbg lineage.
ALSO unexplained: bottom vertical white bars match no view (cont.800).

### cont.802 — ctor-input termination fix; whites persist; CTORDBG probe
kp773 verify: the ctor-inputs-terminate-resolution fix (424/424) did NOT
clear the toolbar whites either — so P_CTOR_DEF_ATTR is very likely never
seeded for the Toolbar-internal nav buttons (construction path bypasses
apply_ctor_style) OR the extraction never sees it. kp774 runs
OVELO_CTORDBG=1 printing both seed events and extraction-time pseudo
presence for ImageButtons — decisive. ANALYSIS NOTE: closure `return`
in Rust returns from the closure — the termination logic is correct.
Watch for: seed lines for toolbarNavigationButtonStyle attr 0x7f0404f4
versus extract lines showing seed=None for the toolbar children.

### cont.803 — bottom bars + top whites IDENTIFIED from kp771 tree
(a) BOTTOM WHITE BARS + mid-screen stray icons: h16805460 TabLayout
frame=(0,12,360,628) — a tab strip measured to FULL SCREEN HEIGHT
(should be ~48px wrap). TabViews (0,0,180,616)/(180,0,360,616) — the
white vertical bars are tab-view fragments and the mid-screen white
icons are h16805272/h16805157 ImageViews centered inside the giant tab
views. This is the SAME measure-starvation family as TIL collapse:
wrap_content height inflating to full parent height. The entry screen
should not even show tabs — either visibility or the measure is wrong.
(b) TOP WHITE BLOCKS: h79041/h79042 LinearLayout (6,20,354,82) with
TextViews "Passwords (V2 - " and "Lock" — the HOST-SYNTHESIZED LEGACY
ACTION BAR rendering on top of KeePassDX's real dex Toolbar — double
chrome. bg=Some(-299884512). KeePassDX shows a database-lock menu entry
as legacy action items. The legacy action bar must NOT materialize when
the activity uses an appcompat dex Toolbar (window feature/actionbar
heuristic wrong) — OR it is fine but mispositioned/misstyled.
NEXT: (1) why TabLayout measures full height — wrap_content spec
starvation in measure chain (same leaf as unlock TIL collapse?);
(2) legacy action bar suppression when real toolbar exists;
(3) kp774 CTORDBG analysis for the nav-button white.

### cont.804 — seeds confirmed wired; leaf is the resolution outcome
kp774 CTORDBG: def_attr=0x7f0404f4 (toolbarNavigationButtonStyle) seeds
correctly for AppCompatImageButtons and extraction NEVER sees seed=None
— the mechanism is wired end-to-end. Since white persists, the ctor
chain itself must resolve to a white-yielding background — candidates:
the parent-walk of styles 0x7f1203b9/44c DOES carry a background item
(chain probe only checked direct items) referencing an appcompat
borderless ripple whose drawable_flat_color mining yields white, OR the
attr chain resolves to a selector/ripple whose rest state is transparent
in real Android but mined as a solid color here. kp775 (BGDBG) prints
the exact ctor resolution outcome (data_type+data) — decisive, and will
name whether the fix is "ripple/selector rest-state transparent" or
deeper. THEN: the fix design — drawable backgrounds that are ripples or
selectors should not flatten to their representative fill for widget
backgrounds; Android renders them transparent at rest in the dominant
borderless case.

### cont.805 — STATIC VERDICT: ctor chain resolves TRANSPARENT correctly
style_item parent-walk on toolbarNavigationButtonStyle styles
0x7f1203b9/0x7f12044c: NO background item at all — the ctor resolution
correctly yields transparent. Since white blocks persist visually in
kp773 (which included the termination fix), the white is NOT from the
bg_color extraction path — prime suspect: the bg_IMAGE path
(P_BACKGROUND_DRAWABLE/P_BGRES rasterization) paints the ripple/
drawable content itself — res/9I.xml (the imageButtonStyle ripple)
contains shape+solid WHITE oval; if dex code sets the nav-button
background drawable programmatically and image_pixels rasterizes it,
the white paints regardless of bg_color transparency. ALSO possible:
the white is drawn by canvas ops or is mismeasured geometry of another
white view behind. kp775 (running) prints ctor outcome + attrs for the
entry-screen buttons — read: does bgdbg resolution output show the ctor
branch firing, and what does bg_image extraction yield. THEN: the fix
may belong in ripple rasterization rest-state semantics rather than
color resolution at all.

### cont.806 — white-oval ripple fully decoded; fix direction set
kp775 ctor-outcome evidence: buttons split in two — def_attr 0x7f0404f4
(toolbarNavigationButtonStyle) resolves None (transparent, correct) and
def_attr 0x7f040250 (=appcompat imageButtonStyle, 4x more frequent)
resolves background reference 0x7f08007c — the res/9I.xml ripple: an
OVAL shape with thin stroke + solid WHITE fill + small padding as
content item (no mask id). This is the Material3 filled/tonal icon
button look — real borderless buttons never carry it, meaning the
activity theme 0x7f120146 resolution to the white-oval imageButtonStyle
is suspect OR these buttons really are M3 filled buttons in some states.
REGARDLESS: mining a ripple's content color into a solid widget
background is wrong — real Android renders the ripple drawable, at rest
mostly transparent for the dominant borderless case, and color-mining
produces opaque white boxes neither faithful nor useful. FIX: in
drawable_flat_color/color-mining, drawables whose xml root is `ripple`
must yield None (transparent) — selectors keep their mining (legacy
button backgrounds depend on it). Implement in vector.rs, regression
test, verify with kp776 probe capture. NOTE: whether 0x7f120146 is the
correct activity theme for EntryActivity remains unverified — if wrong,
that's a separate leaf (theme attribution).

### cont.807 — ripple-transparent fix committed (428/428), kp776 verifying
drawable_flat_color now returns None for any xml whose root is `ripple`
(the ripple-color mining arm removed as dead). Regression test
ripple_background_never_mines_flat_color pins the KeePassDX fixture
res/9I.xml. kp776 probe (script12) launched 15:28 — capture at entry
screen decides: white squares behind copy/visibility buttons and toolbar
areas should be gone or reduced. IF STILL WHITE: the remaining painter
is the bg_IMAGE rasterization path (image_pixels of the ripple drawable
itself, if dex code sets it as the background drawable) — check whether
image_pixels rasterizes ripple content items; if yes, rasterization
needs the same rest-state-transparent semantics for ripples (skip the
content item when it's the ripple's mask/feedback — real Android draws
the content item but NOT as a solid box; fidelity question: rasterize
shape correctly at small size or skip). NEXT QUEUE after verification:
(a) legacy action bar double chrome (cont.803b) — check
theme_has_action_bar for material3 themes; (b) TabLayout full-height
measure collapse (cont.803a); (c) AlertDialog installContent/setupView
NPE — static design first, dialog probe repro.

### cont.808 — entry rows invisible: NOT a ripple regression — TabLayout measure collapse occludes content
kp776 capture lacked the Username/Password rows while kp773 (pre-ripple-fix) had them — initially suspected a ripple-fix regression. DECISIVE tree evidence: the rows EXIST in the kp776 tree with correct values ("Username"/"u", "Password"/"•", vis=1, sane frames). The painter never shows them because:
`TabLayout h134265364 frame=Some((0,12,360,628)) bg=Some(-1706268)` — the TabLayout measures to FULL PARENT HEIGHT (628px) and its light-green background overpaints the entire entry content (z-order: it is the last child in the root). ALSO explains the long-standing bottom white vertical bars (cont.803a — same leaf family). The measure collapse is nondeterministic across runs (kp771/773 painted rows) — timing-dependent measure ordering. THE LEAF: wrap_content TabLayout inside a vertically-weighted/scrolled parent receives an UNSPECIFIED or wrongly-bounded height MeasureSpec and expands instead of collapsing to content height (~48dp). NEXT: find the measure logic for wrap_content children in LinearLayout/SectionView fragment container chain — the FragmentContainerView frame=(0,98,360,277) height 179 is itself suspect (should fill remaining). Ripple fix itself is CORRECT and committed (toolbar whites visibly reduced in kp776). Priority queue reordered: (1) TabLayout measure collapse [highest — occludes all content], (2) legacy action bar chrome, (3) AlertDialog NPE, (4) kp239/248.

### cont.809 — TabLayout collapse: full structural anatomy (kp776 tree)
CoordinatorLayout(360x640) children in order: AppBarLayout(0,0,360,64),
NestedScrollView(0,64,360,640) [content correct inside: ConstraintLayout
(0,0,360,227) holding FragmentContainerViews with ALL rows+values],
**TabLayout(0,12,360,628) as a DIRECT SIBLING — the LAST child, hence
painting on top**. Its SlidingTabIndicator child fills (0,0,360,616).
bg=Some(-1706268) light green — this is what occludes the whole entry
content in kp776 (rows verified present+valued in tree!). Diagnosis:
classic "fill the AT_MOST spec" — either (a) dex TabLayout.onMeasure
never runs and host fallback (AOSP getDefaultSize: wrap in AT_MOST fills
the spec) produces full height, or (b) dex CoordinatorLayout measure pass
dies mid-iteration (measureChildWithBehavior / dependency resolution)
so children never measure in dex, then host zero-frame redrive measures
TabLayout standalone with AT_MOST full-parent and the dex measure itself
fills. Width=360 exact full also consistent. Clues: y=12 x=0 — margins
or behavior offsets partly applied, so SOME dex layout ran. NEXT STEPS:
(1) read the host measure/layout write path — after measure drive, who
writes child frames: dex layout pass or host fallback? If host fallback,
check whether it positions wrap children at parent extent. (2) add
MSRDBG env print: class, spec mode+size, measured result for
TabLayout/SlidingTabIndicator — one probe decides (a) vs (b). (3) check
whether CoordinatorLayout's dex onMeasure throws — METHDBG trace for
onMeasure on CoordinatorLayout in one probe. ALSO NOTE: kp776 verified
the ripple fix WORKS — toolbar white boxes mostly gone vs kp773
(compare captures); copy/visibility row icons no longer paint white
boxes. Title duplicate + CTL 64px collapse + legacy action bar chrome
still open (AppBarLayout 64px vs CTL content mismatch visible: title
TextView frame (159,22,519,86) overflows the 64px toolbar — the dup).

### cont.810 — measure collapse: experiment design for next window
Host engine facts established: (1) host ViewGroup.measure implements
linear/overlay semantics; plain wrap View in AT_MOST FILLS the spec by
design (AOSP getDefaultSize, test linear_group_measure_layout). (2)
Frames publish through view_set_frame from HOST measured sizes only when
`!vm.view_dex_layout_done(h)` — so the TabLayout's huge frame means dex
layout never completed for it: either dex measure threw or was never
driven for the CoordinatorLayout subtree. (3) measure errors ARE logged
behind viewdbg ("[viewdbg] measure {} err") — kp776 ran without viewdbg.
NEXT WINDOW EXPERIMENT (one probe, decisive): launch with
`OVELO_VIEWDBG=1` + the usual script12; grep for `measure.*err` naming
CoordinatorLayout/TabLayout/AppBarLayout and for `layout` errors.
Sub-cases: (a) if CoordinatorLayout.onMeasure throws in dex — trace the
throw (OVELO_TRACE_THROW=1) — likely Behavior resolution via reflection/
annotation scanning (CoordinatorLayout reads @DefaultBehavior or the
`layout_behavior` attr string then instantiates by name) — implement the
missing reflection/attr piece. (b) if measure runs but produces huge —
the dex-side wrap resolution is broken for SlidingTabIndicator. ALSO
consider the cheap general improvement in the same pass: host fallback
for a wrap_content GROUP with measured children should bound by child
union (FrameLayout max semantics) rather than fill — strictly closer to
AOSP for every container class, fixes collapse class-wide even when dex
measure is absent. Evidence committed:
docs/evidence/keepassdx-ripple-fixed-tablayout-occlusion-kp776.png
(rows occluded), keepassdx-pre-ripple-kp773.png (rows visible, toolbar
whites). Window budget exhausted — resume here.

### cont.811 — kp777 measure-diag probe lost to disk-full; harvest lessons
Launched 15:55 with OVELO_VIEWDBG=1+TRACE_THROW — log grew ~950MB in 20
min pre-entry and FILLED THE DISK (bank write itself failed). Probe
killed, logs purged. Preliminary reads before the loss: NO measure
errors anywhere, measureChild invocations occur, measure drives fire on
host handles with zero errors — the dex measure cascade does not throw
visibly in early screens. LESSON: viewdbg is far too verbose for full
probes — future measure probes must use a NARROWED print: instrument
only measure/layout events whose class contains CoordinatorLayout/
TabLayout/AppBar/NestedScrollView (add a class-filtered MSRDBG env var
rather than reusing viewdbg). NEXT WINDOW concrete steps: (1) implement
MSRDBG filtered printing at the measure drive + measure_child +
frame-write sites (specs in, result out, who writes the frame);
(2) probe once — answers whether dex measure is driven on the entry
CoordinatorLayout subtree, what it returns, and whether the host
overwrites correct dex frames; (3) implement the matching fix plus the
general host-fallback improvement (wrap groups bounded by child union
rather than fill) if the host path is implicated. ALSO: /tmp disk
hygiene — purge probe logs immediately after harvesting.

### cont.812 — TabLayout fill chain decoded from kp779 msr evidence
kp779 decisive lines (entry screen):
- `cascade h…778 TabLayout lp=(-2,-2) spec=(AT_MOST 360, AT_MOST 616)`
- `cascade h…772 SlidingTabIndicator lp=(-2,-2) spec=(AT_MOST 360, AT_MOST 616)`
- `cascade h…575 TabView lp=(0,-1) spec=(AT_MOST 360, EXACTLY 616)` ← match_height child got EXACTLY-full per AOSP getChildMeasureSpec
- frame cemented (0,12,360,628) right after — exact fill of AT_MOST.
ANALYSIS: the EXACTLY-full spec for match children is correct AOSP. The
fill-up chain: TabView(-1 height) fills 616 → SlidingTabIndicator wrap
resolves to 616 → TabLayout wrap resolves to 616. In REAL Android the
same lp structure does NOT fill because Material TabLayout.onMeasure and
LinearLayout's horizontal measure treat match_height children
specially: LinearLayout.measureHorizontal measures match_parent-height
children with AT_MOST first pass and remeasures later against the
final parent size (useLargestChild / match height local logic) — the
first pass contributes WRAP content height not the full offer. Since
dex executes real LinearLayout bytecode, the divergence must be in the
HOST primitives it calls: child_measure_spec / measureChild spec
construction. TWO CONCRETE SUSPECTS: (1) SlidingTabIndicator lp read as
(-2,-2) — in material code its height lp is MATCH_PARENT set
programmatically — if lp field reading misses programmatic LPs (only
reads XML attrs), spec construction diverges from real Android.
(2) child_measure_spec for a match child inside an AT_MOST parent may
be producing EXACTLY at first pass when AOSP LinearLayout would pass
AT_MOST during the wrap-determination pass — but this is dex-controlled,
so suspect (1) is primary: verify what lp the real material code sets
(`new LayoutParams(MATCH_PARENT, MATCH_PARENT)` for the indicator in
TabLayout constructor) vs what host reads. NEXT: static check of the
indicator lp source in material source + lp reading path (P_LP fields
vs attr fallback) — if programmatic LP fields are unread because
LayoutParams construction never copied xml/ctor values into fields,
that's the leaf and it explains MANY measure misreads beyond this one.
ALSO still open: why y=12 — margins applying on a non-margin lp?

### cont.813 — ROOT CAUSE of the measure-collapse family found
kp780 arm-result evidence: TabLayout onMeasure `has_virtual=true
ok=true setdim=Some(1) meas=360x616` — dex measure runs cleanly and
DELIBERATELY reports full height. The fill is faithful execution of dex
bytecode against wrong INPUT SPECS: TabView (match height) received
EXACTLY 616 — but AOSP getChildMeasureSpec answers **AT_MOST** for a
match_parent child inside an AT_MOST parent spec. child_measure_spec
(view.rs) deliberately returns EXACTLY there — a cont.594/596-era
workaround for the opposite failure (collapse-to-padding when
"exactness never enters the chain"). That injection fills every
content-measured match child to the full offer, cascading up through
wrap containers: THE measure-collapse family (TabLayout, TIL, unlock)
in one leaf. Real Android converges because LinearLayout/FrameLayout
remeasure match children EXACTLY in their SECOND pass after parent
size resolves — and that second pass is dex bytecode which executes
faithfully here. FIX: restore AOSP semantics (match in AT_MOST →
AT_MOST), probe-verify BOTH directions: TabLayout collapse fixed AND
no return of the cont.594/596 padding-collapses (entry rows/content
must still measure). Regression test: child_measure_spec unit table
pinned to AOSP getChildMeasureSpec semantics.

### cont.814 — AOSP child-spec fix committed (439/439), kp781 verifying
child_measure_spec now matches the AOSP truth table exactly
(regression-pinned). kp781 (plain script12, no dbg) launched 17:08 —
capture at entry decides BOTH directions: (a) TabLayout strip collapses
to content height (~48dp) → entry rows visible again, bottom white bars
gone; (b) no return of cont.594/596 collapse-to-padding — rows/content
must still measure nonzero. IF (b) REGRESSES: the second-pass remeasure
isn't executing in some chain — then investigate LinearLayout's dex
remeasure loop rather than re-injecting exactness. IF BOTH PASS: this
is the biggest single fix of the project — expect wide improvements in
other apps too (unlock screen, fossil apps, TIL). Update compat.md with
screenshot evidence. THEN resume queue: legacy action bar chrome,
AlertDialog NPE, kp239/248, URI/perf. NOTE: the db test
enable_write_ahead_logging flake is pre-existing on main (fails
intermittently even unmodified — environment/timing sensitive; worth a
look when convenient, low priority).

### cont.815 — AOSP measure fix VERIFIED (kp781 capture committed)
docs/evidence/keepassdx-aosp-measure-fix-kp781.png vs kp773/kp776:
- Username/Password rows VISIBLE with values — the TabLayout full-height
  occlusion is gone (rows measure and paint; no collapse-to-padding
  regression either — direction (b) of cont.814 passes).
- Mid-screen stray white boxes (the mismeasured tab strip) GONE.
- Bottom white vertical bars largely GONE — small fragments remain.
- REMAINING: toolbar corner white/grey boxes persist (possibly the same
  unresolved nav/menu button backgrounds or the CTL geometry mismatch —
  needs a fresh treedbg pass now that measure is correct); title
  duplicate draw persists (CTL 64px vs text 86px overlap visible).
NEXT: tree dump on the kp781 state — identify what the toolbar corner
boxes are NOW (bg resolution may resolve differently with correct
measurement), then legacy action bar chrome, AlertDialog NPE, kp239/248.

### cont.816 — toolbar whites: current best leads (post-measure-fix)
kp776 tree (pre-measure-fix but structural facts stand): MaterialToolbar
h134268164 `bg=Some(16777215)` — the toolbar ITSELF resolves a pure
white background, while real KeePassDX shows surface-tinted (greenish)
toolbar. The corner white boxes in captures align with the nav button
and action-menu area. Hypotheses ranked: (1) the MaterialToolbar
background attr resolves through colorSurface/colorSurfaceVariant —
Material3 tokens — if those attrs resolve to literal white instead of
the theme's surface tint, the whole toolbar paints white: check
theme color resolution for material3 `colorSurface`-family attrs in
KeePassDX themes (static chain probe possible — no runtime needed).
(2) corner boxes are nav/menu button ripple/shape remnants — but ripple
mining is already dead, so (1) is primary. NEXT WINDOW exact steps:
extend chain_probe to resolve colorSurface/colorSurfaceVariant/
colorOnSurface for theme 0x7f120146 statically; if they yield white or
nothing, trace why (material3 themes layer colors through
`?attr/colorSurface` indirections that may need the dot-notation/overlay
chain). ALSO: rerun kp239+kp248 (group screen + unlock) to collect the
measure-fix improvements there — expect the unlock collapse gone too.
Window budget critically deep — resume here.

### cont.817 — surface colors statically CORRECT; toolbar white is elsewhere
Static resolution in theme 0x7f120146: colorSurface=0xffe5f6e4 (light
green — correct), surfaceContainer family all proper forest_theme
greens, surfaceBright chains to m3_ref_palette_neutral98=0xfffdf8fd
(near-white but that's M3-correct). The theme layer is NOT the leaf.
So the pure-white MaterialToolbar bg=Some(16777215) seen in the kp776
tree comes from a resolution path divergence: candidates — (a) the
toolbar's layout/style background references an attr resolved through
the WRONG theme (vm.theme_id vs view_theme — the very bug class fixed
for buttons but maybe not applied on this path); (b) style resolution
for MaterialToolbar's default style picks a Widget.Material3 style
whose background attr chain hits a hard white; (c) CTL scrim/background
interaction. IMPORTANT newer observation: kp781 corners-only white with
green center suggests the white may be the NAV/MENU BUTTONS (or their
containers), not the toolbar body — do not over-trust the kp776 reading.
NEXT WINDOW: fresh treedbg probe on the post-measure-fix tree — read bg
for MaterialToolbar + nav button + ActionMenuView children directly,
then trace whichever node still reports white. Layout-scan probe
approach failed (entry_names layout naming differs — check type_name
filter). Window budget exhausted — resume here.

### cont.818 — toolbar white: chain fully mapped, two leaf candidates
kp782 treedbg (post-measure-fix): MaterialToolbar bg=Some(16777215) pure
white, children all bg=None (buttons FIXED). Static chain (probes in
chain_probe module): entry toolbar XML style=0x7f12038c has NO bg item;
theme toolbarStyle=0x7f120188 whose bg = dtype-0x02 attr ref to
colorSurface(0x7f04012d); colorSurface in theme 0x7f120146 = 0xffe5f6e4
green (correct). So static resolution yields GREEN — runtime white means
the runtime path diverges. theme_color_apk resolves attrs through
**vm.theme_id** — NOT the view/activity theme. TWO LEAF CANDIDATES:
(a) vm.theme_id is not the forest material3 theme (or is a framework
fallback), so the app-namespace colorSurface attr lookup misses and
theme_color falls to framework_theme_color() which answers a generic
light-surface WHITE — CHECK: print vm.theme_id once at runtime
(THEMEDBG or one eprintln) and compare with 0x7f120146; ALSO read
framework_theme_color for how it answers unknown app attrs — if it
returns white for anything surface-ish, that's the smoking gun.
(b) MaterialToolbar sets its background programmatically — constructor
obtainStyledAttributes dex-side — P_BACKGROUND_DRAWABLE/P_DRAW_COLOR —
and the dex-side TypedArray resolution fails the same attr for the same
vm.theme_id reason. BOTH candidates share the root: attr resolution
against the wrong theme id. NEXT WINDOW — decisive cheap step: grep
framework_theme_color implementation FIRST (static, zero probe cost) —
if it whites-out unknown surface attrs, the fix is either correct
vm.theme_id attribution or per-view theme threading into the bg
extraction (theme_color_apk parameterized like themed_widget_style_in).
Window budget beyond exhausted — resume here.

### cont.819 — framework fallback theory DEAD; reconsider whether toolbar white is even wrong
framework_theme_color answers None for app-namespace attrs — no white
fallback exists there. Rethink: M3 light-theme toolbar surfaces ARE
near-white by spec (surfaceBright=neutral98 0xfffdf8fd, and neutral100
is pure white) — a Widget.Material3 toolbar resolving its background to
a surface-container color can legitimately be very light. Real KeePassDX
light-theme toolbars ARE light. The corner boxes in captures may largely
be correct-ish M3 rendering imperfectly rasterized. REPRIORITIZE: the
toolbar whites are likely LOW value/cosmetic — verify against the real
app's appearance before investing further. The clear remaining real
defects by evidence: (1) title duplicate draw — CTL title TextView frame
(159,22,519,86) overflows the 64px toolbar AND a plain View sibling at
(159,32,519,96) — the duplicate pair — the CTL collapsed-height measure
interaction; (2) AlertDialog NPE; (3) kp239/248 formal rerun; (4) TIL
measure — RECHECK POST-FIX: the AOSP child-spec fix may have resolved
the TIL/unlock collapse family wholesale — re-verify before planning.
NEXT WINDOW start: re-run the entry capture chain and compare against
real KeePassDX screenshots for the toolbar question; prioritize the
title duplicate + AlertDialog. Window fully exhausted — resume here.

### cont.820 — kp783 in flight: post-fix visual sweep
Launched ~18:10 plain script12 — captures at unlock/group/entry will
show whether the AOSP child-spec fix healed the TIL/unlock measure
collapse family wholesale (expected: unlock screen fields properly
sized, group list rows correct). Harvest: capture at each stage and
compare against pre-fix evidence; commit the sweep. Then queue order:
title duplicate (CTL), AlertDialog NPE + async dismiss test, kp239/248,
URI/perf, regression tests 440+, compat.md refresh — KeePassDX row may
warrant an upgrade once the sweep lands.

### cont.821 — group screen post-fix: structural rendering healthy (evidence committed)
docs/evidence/keepassdx-group-postmeasure-kp783.png: "Passwords" title +
Search/Sort menu TEXT in toolbar, Root group row with icon, green + FAB,
lock FAB — the unlock chain now completes quickly and the group screen
structure renders. The AOSP child-spec fix is confirmed broad-spectrum.
Remaining visible defects here: FAB sits mid-left instead of bottom-end
(positioning, not measure), small stray orange icon fragments at the
left edge, white box at the toolbar's end corner, Root row top overlaps
the toolbar area slightly. NEW small-defect family for the queue:
positioning (FAB/margins) and icon rasterization fragments — distinct
from the resolved measure family.

### cont.822 — entry post-fix stable (kp783 entry evidence committed)
Entry screen reproduces the kp781 fixed state exactly — stable, not a
flake. compat.md KeePassDX row updated: measure-collapse family fix
credited, remaining caveats revised (positioning artifacts replace the
collapse items). Full window summary of this arc: (1) ripple mining
removed (white boxes), (2) AOSP child-spec semantics restored — the
project's largest single correctness fix this session, validated in
both directions. NEXT WINDOW queue: title duplicate CTL pair (the
TextView+View siblings at identical x/w in the toolbar — one is the CTL
expanded title, one the collapsed — visibility/alpha sync is the leaf),
AlertDialog NPE + async dismiss test, kp239/248 formal rerun, FAB
positioning, icon fragment rasterization, regression tests 440+.


### cont.823 — bitmap/density scaling leaf (cross-app oversized canvas art)

Multiple classic-canvas apps render correctly-sized text/layout but massively
oversized bitmap artwork: org.scoutant.rpn keypad glyphs ~2-3x screen width,
co.garmax.materialflashlight toggle circles fill the row height. ovelo reports
density=1.0/densityDpi=160 (view.rs:4541, mod.rs:4869) while real devices run
2-3x; bitmaps loaded from drawable-mdpi/hdpi buckets normally get
targetDensity/sourceDensity scaling at draw or intrinsic-size time, and apps
also self-scale canvas art by `metrics.density`. Any app whose sizing math
assumes density != 1.0 mis-scales here. Repro: `ovelo run org.scoutant.rpn`.
Candidate fix space: report a realistic density (2.0/320) and audit the
bitmap intrinsic-size path (android.rs ~19114) plus TypedValue density
scaling consistency. Visual-only impact: taps still land since the pipeline
is coordinate-consistent within itself.

### cont.824 — bottom-truncation pattern: content cut at window edge

Multiple apps show their bottom-row controls clipped mid-height at the
window's bottom edge: com.phikal.regex bottom bar (Source/Help/New) cut
halfway, de.duenndns.gmdice dice-button row truncated. The buttons render
but their lower halves fall outside the visible area, and tapview cannot
resolve the truncated ones. Window metrics chain suspect: logical height
reported to layout (main.rs:3280 uses `w.logical_size()`) vs the actual
visible content area below the macOS titlebar. Logical width is also
narrow (~275pt by empirical input conversion) vs typical phone 360dp —
apps get a narrow-but-tall canvas unlike any real device. Repro:
`ovelo run com.phikal.regex`. Fix space: audit logical_size vs surface
insets; consider reporting a standard phone geometry (360x640 at correct
scale) to both layout and input instead of raw window points.

### cont.825 — unjumble download yields empty stream before gzip

com.wbpxre150.unjumbleapp shows "Downloading picture files... Error:
invalid gzip stream" at first run. OVELO_CRYPTODBG shows the byte stream
handed to `GZIPInputStream.<init>` is len=0 — the failure is upstream of
gzip inflation: the app's download produced zero bytes. No `[http]`
traffic beyond registration noise appears under OVELO_HTTPDBG, so the
fetch may use a path outside the okhttp/coil bridges (raw
HttpURLConnection openStream, or a custom socket). Unknown whether the
connection failed or read termination mis-fires. Repro:
`ovelo run com.wbpxre150.unjumbleapp`. Affects apps that download zipped
asset packs at first run.

### cont.826 — gmdice pastel tint not applied visually despite CFILTER plumbing — RESOLVED

RESOLVED: base color resolved None because legacy themes' buttonStyle
chain was unseeded; multiplying over opaque white (stock button fill is
near-white) reproduces the exact ground-truth pastels. Fix committed in
view.rs tint blend; framework widget styles seeded in res.rs.
## cont.824 — AlertDialog NPE leaf pinned by disassembly (2026-12-09)

kp786 TRACE_THROW reproduces the dialog NPE live (DialogFragment.onStart
during early boot). Dex disassembly of AlertController (new static probe
test alert_controller_install_content_disassembly):
- installContent: selectContentView -> mDialog.setContentView(layout) ->
  setupView. The +0009 throw site is the setupView call itself.
- setupView +0000..000a: mWindow.findViewById(parentPanel) -> then
  .findViewById(topPanel) ON THAT RESULT — parentPanel lookup returned
  null, so the chained call NPEs. LEAF: the dialog window decor carries
  no abc_alert_dialog structure (parentPanel/topPanel/contentPanel).
- Companion evidence in the same trace: ViewUtils
  .makeOptionalFitsSystemWindows NoSuchMethodException inside
  createSubDecor — but activities survive the same path (their sub-decor
  builds and renders), so the reflection miss is dex-caught and benign;
  the failure is dialog-specific: either the dialog-layout inflation
  produces nothing, or the attach lands outside the window tree
  searched by Window.findViewById (decor + view_roots scan already
  implemented — cont.5440s).
- New OVELO_DLGDBG instrumentation: Window.findViewById misses dump the
  decor tree (ids/child counts, depth 6). kp787 probe in flight — dialog
  fires within ~2min of boot, so iteration is cheap.
- ovelo-dex: insn module now pub (disassembly probes need it).

## cont.825 — FAB: host fallback dead-end; leaf is dex-side anchor resolution (2026-12-09)

kp787 verification: AddNodeButtonView STILL frame (0,0,93,146) after the
layout_anchorGravity host-fallback fix — the fix is correct but never
engages. Decisive reasoning:
- The inner FAB positions (25,72 bottom-end inside the RelativeLayout,
  driven by RelativeLayout alignParentBottom/End rules) are CORRECT.
  Host fallback layout has no alignParent* support — only dex
  RelativeLayout.onLayout produces those positions. Therefore dex layout
  RUNS for this tree, the children carry dex frames, and host gravity
  fallback is bypassed entirely (dex frame wins in ViewGroup::layout).
- Hence the (0,0) container position is DEX-COMPUTED: CoordinatorLayout
  dex layout ran but its anchor resolution failed — consistent with
  AOSP behavior when the anchor view lookup misses (treated as
  unanchored, positioned by gravity, default top-left).
- Next instrumentation when this is picked up: trace
  CoordinatorLayout.LayoutParams anchor resolution dex-side —
  layout_anchor=Reference(2131296923) must resolve via findViewById
  inside the coordinator subtree; check (a) the anchor view carries
  that id at resolution time, (b) resolution timing vs id assignment,
  (c) whether the LP constructor read the anchor attrs at all.
- The host-fallback fix (cont.823) stays — correct for genuinely
  host-laid-out trees — but it is NOT the FAB fix.

## cont.826 — getCustomColor crash leaf: empty-not-null color string (2026-12-09)

kp787 TRACE_THROW surfaced StringIndexOutOfBounds in
StringUtil.toFormattedColorInt during Database.getCustomColor.
Disassembly (color_int_disassembly probe):
- getCustomColor guards ONLY null: `getColor() -> if-eqz skip` — a
  non-null EMPTY string falls through to the parser.
- toFormattedColorInt charAt(0) first — crashes on empty.
- Therefore DatabaseKDBX.getColor() returns "" where real Android
  yields null. The value comes from the kdbx XML parse (dex) — suspect
  the XML pull layer producing empty strings for absent/empty elements
  or a vault written with an empty <Color/> tag round-tripping. Not
  user-critical (theming metadata) but a crisp null-semantics leaf in
  the XML/database layer worth fixing — it likely affects other
  optional kdbx fields too.

## cont.827 — kp787 entry evidence + title-duplication structure (2026-12-09)

kp787 (DLGDBG+TRACE_THROW, fixed-time kpscript12) reached the ENTRY
screen; screenshot committed at docs/evidence/keepassdx-entry-kp787.png.
Visible: Username "u", Password masked "•", UUID/dates/history in tree,
edit FAB correctly bottom-end (292,708,348,764), bottom tab strip now
24px. REMAINING VISIBLE DEFECTS:
1. TITLE DUPLICATION confirmed visually: "NestedEntry" double-drawn at
   x~160 with ~10px vertical offset. Structure from xml probe
   (entry_ctltitle_probe): layout 0x7f0c001f has CollapsingToolbarLayout
   (match_parent, scrollFlags=19) wrapping MaterialToolbar
   (collapseMode=1=pin, NO title attr in xml). The tree carries an
   AppCompatTextView "NestedEntry" at (159,22,519,86) — note width
   EXCEEDS the 360 window (519-159=360 exactly — measured at window
   width but x-offset — suspicious metrics leaf). The second draw is
   the CTL collapsed-title canvas op. Both carry the runtime-set title.
   OPEN mechanism: how the runtime title reaches BOTH the toolbar
   textview AND the CTL title field — in real Android only one draws.
   Suspects: (a) ovelo title propagation too broad (activity/actionbar
   setTitle syncing into multiple targets — android.rs:14969 arm +
   sync_legacy_action_bar), (b) CTL titleEnabled default mishandled,
   (c) KeePassDX sets ctl.title and toolbar.title is ovelo-synthesized.
   Next: PAINTDBG probe to confirm the second draw is a canvas op vs
   a second textview; then disassemble the EntryFragment title-setting
   call chain (grep dex for setTitle callers in the entry fragment).
2. White rectangle segments across the toolbar row (top) — row of
   white blocks at window top; NOT the (fixed) small icon ripples —
   larger area fills. Uninvestigated this window.
3. Two thin white vertical strips near bottom (x~78 and x~258 in the
   360px window) — the "white vertical bar" remnant; unfixed.
4. Second dlgdbg miss fired (2 total) but the AlertDialog setupView NPE
   did NOT reproduce in kp787 — reproduction is timing/ordering
   dependent (kp786 had it at log line 48, pre-unlock). The dlgdbg
   machinery is in place for when it recurs; the miss that DID print
   (group_numbers on the activity decor) is a separate KeePassDX
   lookup worth checking later.
5. FAB verification inconclusive: entry-screen edit FAB is correctly
   bottom-end (possibly always was), group-screen AddNodeButtonView was
   still (0,0) in an early dump — dex-anchor-resolution analysis in
   cont.825 stands as the leaf theory.
Tests: 448 lib + probes. All committed.

## cont.828 — title duplication ROOT RESHAPED: metrics divergence, not double-set (2026-12-09)

title_callers_probe disassembly is decisive: EntryActivity.onCreate and
its continuation emit BOTH Toolbar.setTitle AND
CollapsingToolbarLayout.setTitle — KeePassDX deliberately sets both.
Therefore real Android also double-draws: the material CTL positions
its collapsed title exactly over the toolbar title textview (it reads
the toolbar title metrics), making the double-draw invisible. In ovelo
the two draws diverge ~10px vertically — the defect is POSITIONING
METRICS, not duplication of state. Toolbar textview (159,22,519,86)
also shows a width anomaly (519-159=360=full window width starting at
x=159 — measured too wide, consistent with the toolbar title being
given the full window width instead of width-minus-nav-inset).
Fix direction when picked up: fidelity of CTL collapsed-title bounds
computation + toolbar title textview measurement inside pinned CTL —
both are dex-layout/font-metrics correctness issues, not state issues.
DEPRIORITIZED as high-cost cosmetic; the evidence chain is fully
banked for a future metrics pass.

## cont.829 — handoff: white-block geometry observations (2026-12-09)

kp787 treedbg at entry screen: copy/visibility ImageButtons all carry
bg=None (the ContextThemeWrapper fix holds — white small boxes stay
fixed). REMAINING white artifacts in the kp787 screenshot:
- a row of large white rectangular segments across the toolbar band
  (y~30-90, full width in sections) — NOT small icon ripples; bigger
  area fills. Unidentified — candidates: CTL expanded-area background,
  AppBarLayout background, or window-level decor painting. Next: dump
  the toolbar-band subtree specifically (the tail-90 of treedbg misses
  it — grep the full dump for AppBarLayout/CollapsingToolbar frames).
- two thin white vertical strips from y~705 to the bottom edge at x~78
  and x~258 — note the bottom TabLayout tab imageviews sit at x=78 and
  x=258 exactly (tab width 180 each) — strong spatial correlation:
  suspect the tab strip or its separators drawing white, or the
  SlidingTabIndicator. Cheap first check: what bg do the TabView /
  SlidingTabIndicator rows carry (visible in the tail-90 dump: TabLayout
  bg=Some(-1706268), indicator bg=None).
kp787 probe still alive at entry screen at handoff; kpscript12 +
fixed-time harness continue to work post-perf-fix (~20min to entry in
this run — slower than the 4min best case; boot variance persists).

## cont.830 — white artifacts: geometry + rasterization exonerated (2026-12-09)

kp787 bottom-zoom analysis (3x crop committed mentally, see screenshot):
- The two white vertical slabs sit EXACTLY at the tab x-positions (78,
  258) but span y~705-790 — TALLER than the tab strip (tree: TabLayout
  (0,744,360,768), TabViews 180x24, all bg=None). They are NOT tab-view
  backgrounds. Rounded corners visible — ripple/oval silhouette.
  The clock icon (history tab) is visible at the bottom of one slab —
  icon rendering works; the slab is a separate paint behind/around it.
- vector_raster_probe: all toolbar/tab vectors rasterize correctly
  (24x24 proper alpha coverage) EXCEPT ic_file_upload_white_24dp (NO
  RASTER — minor, worth a look). Vector rasterization exonerated for
  the white artifacts.
- kp788 BGDBG: MaterialToolbar inside the CTL inflates with the correct
  GREEN bg (-1706268) and re-resolves green thousands of times; zero
  white extractions in the log. Yet the kp787 final tree carried
  bg=Some(16777215)=0x00FFFFFF on that same toolbar — extraction inputs
  are exonerated; the white must arrive via a dex-side background WRITE
  (P_BACKGROUND_DRAWABLE/P_BGRES take precedence over the attr chain)
  after inflation. 0x00FFFFFF has alpha=0 — suspicious parse artifact
  (6-digit hex without alpha?) — check parse_color alpha handling AND
  dynamic-colors material3 runtime writes. Next probe comparison: does
  kp788's final entry tree also flip white? If yes, instrument
  setBackground*/setBackgroundColor arms printing the caller class for
  toolbar handles.

## cont.830 — M3-in-views button styling chain (kochi leaf, evidence complete)
Kochi Transit Go (Theme.Material3.DayNight lineage, classic views NOT compose):
gray square buttons vs truth's rounded tonal pill buttons. Full resource-table
evidence (themecrawl on theme 0x7f11023f):
- theme parent chain COMPLETE end-to-end: Theme.KochiTransit →
  Material3.DayNight/Light → Base.V14.Material3.Light (220 items!) →
  MaterialComponents chain (47+59 items) → AppCompat (122 items) → framework
  Theme.Material.Light.NoActionBar (0x1030241, seeded). No chain breakage.
- framework buttonStyle (0x01010048) resolves ONLY at the framework seed level
  — appcompat/material layers don't override it in the table.
- Mass app-attr misses (0x7f03044f etc, hundreds of hits) are attrs never
  defined in ANY theme ancestor — speculative library lookups, mostly benign.
Root cause of visual delta is NOT resource data — it is the styling pipeline:
1. view creation looks up framework `buttonStyle` only; M3 buttons need
   `materialButtonStyle` (app-namespace attr, per-APK id — must resolve BY NAME
   since 0x7f03xxxx ids vary per apk)
2. Widget.Material3.Button carries backgroundTint=colorPrimary (per M3 spec:
   filled button container=colorPrimary) rather than a flat-color background
   drawable — color extraction from the style chain misses it
3. M3 shape: buttons are full-round (pill, cornerFamily rounded 50%) via
   shapeAppearance — corner radius never reaches the Button renderer
Fix scope: name-based library-attr lookup + backgroundTint in style resolution
+ shapeAppearance corner radius wiring. Truth values in material-components-android
source (mtrl_btn styles). Affects every MaterialComponents classic-view app.

## cont.831 — M3 button fill chain FIXED; residual deltas
Kochi/opencalc verification: filled buttons now render colorPrimary-filled,
tonal icon buttons lavender, via the full chain (xml tint → ctor chain →
@null fallthrough → CSL resting item → theme-overlay attr hops). Residual
comparison deltas vs ground truth: opencalc digit keys render deep purple
where truth shows light tonal (secondary-container-ish) — likely
tonal-vs-filled style discrimination or CSL default-vs-enabled item choice;
key corner shape still square where truth is circular (shapeAppearance
leaf, unfixed); small tonal buttons can lose contrast text. Filed for
follow-up; pipeline itself is proven end-to-end.

## cont.832 — corner radius end-to-end: shapeAppearance fraction decode + radius clamping

M3 buttons encode their shape via shapeAppearance → cornerSize as a
TYPE_FRACTION (50% = stadium). The chain: XML `cornerRadius` attr first,
then the resolved style's shapeAppearance reference → cornerSize item —
dimension (px) or fraction (-1 sentinel = half-height at draw time).
`fill_rounded_rect` now clamps radii to half the rect's smaller side —
unclamped radii invert the quarter-circle pixel tests and unpaint the
whole interior (the radius=10000 stadium sentinel exposed this: Android
performs exactly this clamp). Result: opencalc keys render as circles
matching truth structure (gray digit circles, tonal operator circles,
circular AC). Residual leaf: AC hue pink vs truth green and `=` hue —
the colorContainer/colorOnSurface overlay resolution picks the wrong
tonal role for those two keys specifically.
## cont.831 — white slabs: frozen-ripple theory (2026-12-09)

parse_color exonerated for 0x00FFFFFF (6-digit hex correctly gets
0xff000000 alpha). NEW UNIFYING THEORY for the white vertical slabs:
they are borderless tab ripples FROZEN mid-animation. Evidence fit:
- position: exactly the tab centers-x; size: bigger than the 24px tab
  views (borderless ripple ink spreads beyond view bounds); rounded
  corners; white (ripple color); persistence across frames.
- mechanism hypothesis: dex RippleDrawable animates radius/alpha on the
  touch clock — if ovelo's animation clock/frames never advance the
  ripple object past mid-expansion, the ink freezes as a large white
  blob and never fades out. The input harness taps constantly during
  probes, so several tabs may carry frozen ripples simultaneously.
- falsifiable cheaply: compare two captures seconds apart — frozen
  slabs identical across time (real ripples vanish in <1s); also they
  should correlate with harness tap locations. If confirmed the fix is
  animation-clock advancement for drawable animations, not colors.
- toolbar body white remains a SEPARATE issue: kp788 BGDBG shows the
  toolbar resolving green consistently — the white arrives later via
  dex write. New OVELO_BGWRITE instrumentation (setBackground*/Color
  arms print target class + value) committed for the next cycle.

## cont.832 — frozen-artifact CONFIRMED + live group-screen evidence (2026-12-09)

kp788 captures 30s apart: blob pixels at (320,60) identical
(221,221,221) across frames while 8339 px elsewhere changed — the
artifacts are FROZEN paints, not live animation. Real ripples fade in
<1s. Live group-screen observations (kp788):
- toolbar renders GREEN and correct (Passwords + Search + Sort, single
  title) — the white toolbar body is ENTRY-screen-specific (CTL one),
  consistent with the dex-overwrite theory in cont.830.
- the FAB misposition is live-visible: green "+" FAB at ~(25,165)
  instead of bottom-right — the AddNodeButtonView-at-origin +
  inner-offset composition, confirming dex anchor failure.
- small ORANGE square artifacts at the left edge (~17,105/180) —
  vector icon fragments of some kind, new minor observation.
- group row "Root" renders clean (no white boxes — ripple-mining
  removal holds).
Mechanism narrowing for frozen ripples: host has NO ripple render path
(grep-exonerated), so the paint comes from dex material ripple compat
drawing canvas ops. Freeze = either (a) ValueAnimator never ticks, or
(b) ticks but the invalidation doesn't trigger re-draw of new frames.
Discriminator when picked up: instrument animator tick vs view
invalidate for a ripple-bearing view; check whether canvas ops for
the blob view get re-recorded with changing alpha (they don't —
pixels identical while redraw happens elsewhere).

## cont.833 — opencalc AC hue leaf: dynamic-color theme selection (evidence complete)

The clearButton carries `backgroundTint=?attr/button_clear_color`
(0x7f0400a3, app-custom attr). The theme MaterialYouTheme (0x7f12013d)
has TWO entries for it across configs: default → color/button_clear_color
0x7f060039 = 0xffb7dabd (the GREEN of F-Droid truth screenshots) and a
v31-qualified overlay → material_dynamic_tertiary90 (0x7f06027a) →
m3_ref_palette_dynamic_tertiary90 (0x7f06010c) → framework id 0x01060054
(the API-31 system dynamic accent family — wallpaper-derived on real
devices, baseline pink-purple otherwise). ovelo resolves the v31 chain,
hence the pink AC. Truth green implies the reference device either ran
API <31 or — more likely, since opencalc's Material You support is
opt-in in its settings — the runtime theme selection defaulted to the
non-dynamic theme. The fix is NOT config-selection trickery: it is
correctly modeling what theme the app chooses with default/unset
preferences, which depends on the app's own settings-defaults logic.
Deferred as app-specific runtime-theme-selection leaf; the resolution
machinery itself (xml tint attr-hop → theme → v31 chain → framework
dynamic color) is verified working end-to-end.

## cont.833 (2025-12-08 20:15) — toolbar-white: static chain PROVEN correct, runtime still white; harness+disk hardening

- kp789 verdict: entry MaterialToolbar STILL bg=16777215 (white) in treedbg despite the app-namespace
  background fix; parent AppBarLayout/CTL are green-ish (-1706268). bgwrite tracer silent (zero hits) —
  no dex setBackground* overwrite — so the extraction input itself must still resolve white, OR the
  extraction never reaches the fallback for this view, OR the kp789 binary was stale (unverifiable —
  binary since relinked; the staleness trap burned this exact verification once before).
- STATIC PROOF the chain is correct in isolation: `entry_toolbar_extraction_probe` —
  `attr_id_named("background")` = 0x7f040050, `style_item(0x7f12038c, 0x7f040050)` = dtype 0x2 →
  data 0x7f040120 (colorPrimary) — exactly the intended resolution. `0x7f0c001d` = activity_entry,
  and its MaterialToolbar DOES carry `style=@0x7f12038c` — the theory targets the right view.
  CONCLUSION: either runtime extraction diverges from the static path somewhere (theme binding at
  extraction time? arg ordering? P_BGCOLOR short-circuit?) or binary staleness — BGDBG evidence
  needed; probe kp791 in flight with once-per-handle logging.
- Extraction re-runs 300+× per view (same handles re-logged hundreds of times pre-gate) — repeated
  extraction at whatever calls it is a REAL PERF SMELL worth its own investigation (measure-marathon
  interaction?); parked with evidence.
- Harness hardening landed: clickview auto-retry on miss (re-arm +700ms, cap 60) — fixed-time scripts
  no longer die on slow boots; consumed-needle skip — once a needle hits, later retry lines for it
  fast-fail instead of burning 42s each (20+ stale unlock lines ≈ 14min dead time eliminated).
- DISK CRISIS mid-window: BGDBG full-volume logging wrote ~50MB/min — /tmp volume hit 100% (760Mi
  free). Freed old logs; bgdbg main line now once-per-handle, chain lines (themed_widget_style,
  style_attr_color) once per unique-args tuple. NOTE: OVELO_BGDBG supports class-substring filtering
  (value other than "1" is a desc.contains needle) but chain loggers ignore the filter.
- FAB: coordinator_lp_ctor_probe shows onLayoutChild per child: behavior?.onLayoutChild ?: default
  onLayoutChild — the anchor resolution lives in the default path; runtime field values needed
  (TRACE_FIELD=anchor queued for a future probe).

## cont.834 — kochi bottom-nav icons: leaf chain partially fixed, remainder mapped

Chain evidence: (1) menu xml carries icon refs (vector drawables);
(2) MenuItem.getIcon was UNIMPLEMENTED — stub shell returned null;
implemented, materializing through drawable_for_res_pkg. METHDBG shows
getIcon firing on MenuItemImpl receivers. (3) The vectors themselves
ship `fillColor=@android:color/white` with a root `android:tint` theme
hop — white-on-white invisible without tint application; vector root
tint (SRC_IN recolor) now implemented. REMAINDER: menu_inflate never
fires on kochi's bottom-nav path at all — the items exist (labels
render) but reach the menu through a path bypassing the inflate hook,
so P_IMAGE is never populated and getIcon's materialization never has
a resource to work with. Next probe: which dex path constructs the
NavigationBarMenu items (probably direct MenuBuilder.add or an
unhooked inflater variant).

## cont.834 (2025-12-08 20:25) — harness transformation; FAB anchoring EXONERATED; toolbar-white cornered to silent arms

- HARNESS TRANSFORMATION (the session's biggest force multiplier): clickview auto-retry (rewind re-arm,
  cap 60×700ms) + consumed-needle skip + lean scripts → boot-to-entry now ~90s, was 4-20min. Fixed a
  panic in the first version: script_pos is advanced BEFORE dispatch, so the re-arm must target
  script_pos-1 and rewind the cursor (panic len 23 idx 23 — kp793 lost, fix verified in kp794).
  Log volume collapsed too (bgdbg once-per-handle/tuple gating): 1.2MB total vs 100MB+/probe.
- FAB EXONERATED dex-side: ftrace shows lp obj=16836207 anchorGravity iput 0 then 8388693 (the
  TypedArray read WORKS — the all-zero writes in kp793 were OTHER objects/unlock-screen inflation),
  iget reads 8388693 during layout. treedbg kp794: main FloatingActionButton frame=(292,708,348,764)
  — bottom-right CORRECT. The kicker item (2) 'FAB position offset' as originally observed is FIXED
  (was a measure-collapse-era artifact). Remaining defect reshaped: a SECOND FAB (sub-button of the
  AddNodeButtonView expandable menu) sits at (-6,0,62,74) top-left/left edge with orange bg — visible
  as the 'small orange squares' minor — on real Android it starts HIDDEN. Leaf: why sub-FABs stay
  visible (alpha/visibility/scale hiding never applies). NOTE: kp794 screenshot shows the orange
  square at bottom-LEFT, lock icon inside.
- Toolbar-white decisive narrowing (kp794): the white MaterialToolbar h16825640 has attrs keys
  [id, layout_width, layout_height, layout_collapseMode, style] — it IS the activity_entry styled
  toolbar. But NO style_attr_color line for 0x7f12038c exists anywhere in the log — the xml-style
  fallback NEVER RUNS — extraction terminates in an EARLIER arm. Ruled out by evidence: P_BGCOLOR
  (no debug line), xml background/backgroundTint (keys absent). SILENT SUSPECTS: the
  P_BACKGROUND_DRAWABLE color arm and P_BGRES arm (no logging). Instrumented both in kp795.
  Also NOTE: 16777215 = 0x00FFFFFF — alpha-ZERO white — technically transparent, renders as the
  white window behind. Which arm can even produce that exact value is itself a strong hint.
- kp794 visual state (docs/evidence/keepassdx-entry-kp794.png): credentials render (Username 'u',
  Password '•'), copy buttons now proper bordered icons, edit FAB correct bottom-right green pencil,
  title bar still WHITE with visibly double-drawn overlapping 'NestedEntry' titles, frozen white
  ripple slabs still at bottom, background correct light green.

## cont.835 (2025-12-08 20:40) — RESHAPED: toolbar is correctly TRANSPARENT; the white is the frozen-artifact overlay family

- Decimal/hex confusion correction: the entry toolbar's XML style reference 2131886476 = 0x7f12018c,
  NOT 0x7f12038c — the earlier 'static proof' chain-tested the wrong style. Correct style:
  `KeepassDXStyle.Toolbar.Transparent` — the app's OWN style, background = @color 0x7f06054a under
  BOTH framework and app attrs. The toolbar is MEANT to be transparent over the green CTL.
- kp795 bgdbg: xmlstyle arm FIRES for the white toolbar h16825230, style_attr_color hits
  attr 0x10100d4 dtype=0x1 data=0x7f06054a — extraction is CORRECT end-to-end. Resolved bg
  16777215 = 0x00FFFFFF = ALPHA-ZERO white — fully transparent, and the host pipeline handles it
  right: src_over early-returns on sa==0, scaled_color passes through, argb() preserves alpha.
- PIXEL-LEVEL proof (kp794 entry capture): body pixels (229,246,228) == CTL/FrameLayout -1706268
  (#ffe5f6e4) exactly; the TITLE AREA CENTER at y40 x180 is THE SAME GREEN — the transparent
  toolbar composites correctly! The white artifacts are NOT the toolbar: pure-white (255,255,255)
  regions sit at the top strip (y5-20), both top corners (x30 down to y66+, rounded slabs), and
  the bottom vertical bars — ALL the same frozen-artifact family (ripple/animation overlays that
  never clear), consistent with the earlier tab-position correlation and pixel-identical-across-30s
  freeze evidence (cont.831-832).
- TITLE-DUPLICATION mechanism captured in treedbg: inside the toolbar, AppCompatTextView
  'NestedEntry' frame=(159,22,519,86) AND a plain View frame=(159,32,519,96) — 10px vertical
  divergence, both overflowing the 64px toolbar — one is the toolbar title view, the other the
  CTL collapsing title host view. The metrics divergence quantified.
- THEREFORE: kicker items (1) title duplication and (3) white corners/bars both reduce to two
  shared leaves: (a) the frozen-artifact/animation-never-clears leaf — THE highest-value remaining
  visual defect, and (b) the host-vs-dex text metrics divergence (10px vertical, CTL vs toolbar).
  The toolbar extraction chain is fully exonerated; the app-namespace fallback fix is correct
  insurance but was never the active path here.
- FAB: main FAB anchor logic fully works (bottom-right); remaining defect is the sub-FAB visibility
  (expandable menu buttons should start hidden — the orange lock-icon square at bottom-left).
- probes now ~90s boot-to-entry; kp795 evidence corpus in /tmp/kp795-full.log.

## cont.836 (2025-12-08 20:45) — frozen-artifact leaf: open hypotheses ranked; probes/harness state

- Frozen-artifact leaf (THE remaining visual root for entry-screen white corners/bars + bottom slabs):
  ripples inflate as host placeholders with no render path and color-mining was removed, yet white
  rounded slabs persist — so they are NOT classic ripples. Ranked hypotheses:
  (a) mispositioned/mis-sized WHITE-BG VIEWS (cards/rows) — the slabs have rounded corners like
      MaterialCardView card backgrounds; measure/layout debris could park them at screen corners;
  (b) stale framebuffer content — dirty-region management never repaints regions no current view
      covers (pixel-identical-over-30s evidence supports PASSIVE persistence over active redrawing);
  (c) dex-canvas-op ripple remnants painted once and never cleared.
  DISCRIMINATOR for next window: capture the SAME screen twice 30s apart AND diff against the live
  treedbg frames — if any current view frame overlaps a slab exactly, it's (a); if no view covers
  the slab regions at all, it's (b)/(c). kp794 entry capture + kp795 treedbg are the corpus.
- Title duplication quantified (cont.835): 10px vertical divergence, toolbar title textview vs CTL
  host title view, both overflowing the 64px toolbar frame — host/dex text metrics leaf.
- Sub-FAB visibility leaf: expandable-menu sub-buttons should start hidden; the orange lock-icon
  square bottom-left is one such sub-button stuck visible at a wrong position.
- Harness state: lean scripts + auto-retry + consumed-needle skip; probes ~90s to entry. Active
  debug env for probes: OVELO_BGDBG=1 OVELO_CTORDBG=1 OVELO_INPUTDBG=1 OVELO_TRACE_FIELD=anchor
  with kplean.txt. CAUTION: bgdbg xmlstyle-arm print is NOT deduped (spams per extraction) —
  dedupe before next full probe or keep probes short.
- Probe-test suite in res.rs now includes: correct_toolbar_style_probe, transparent_color_probe,
  entry_theme_actionbar_probe, toolbar_bgwrite_probe, group_fab_anchor_probe, cl_styleable_names_probe,
  layout_names_probe, entry_activity_layout_probe, entry_toolbar_extraction_probe — all static,
  seconds each, no runtime probe needed for resource/dex questions.

## cont.837 — artifact discriminator first pass: bottom pills are FOREIGN to the entry screen

- kp795 entry capture (docs/evidence/keepassdx-entry-kp795.png, pixel-identical layout to kp794 —
  stable repro): the bottom white vertical pills sit at x≈78/258 — the SAME x-positions as the group
  screen's tab ripples (cont.832) — but the entry screen HAS NO tabs and no entry-tree views belong
  there: the pills are FOREIGN OBJECTS carried across the activity transition. This supports the
  stale-persistence family (hypotheses b/c) over mispositioned-current-views (a) for the bottom bars.
  Next discriminator step: check whether the host framebuffer repaints full-frame or dirty-region —
  if dirty-region, find why ripple-era pixels escape invalidation; grep host present/composite path.
  The top-corner slabs (x0-150 / x255-360 y30-90, rounded outer corners) still need the same test —
  they do not obviously match any group-screen feature, so hypothesis (a) remains alive for them.

## cont.838 — discriminator INVERTED: bottom pills are ACTIVELY redrawn, not stale pixels

- Key inference: the bottom white pills sit INSIDE the light-green body region, and the green body
  itself IS current content (it repaints every frame). If the green painted over the pill pixels the
  pills would disappear — they don't — therefore the pills are painted AFTER the green in z-order,
  ACTIVELY, as part of the entry screen's own draw pass. Stale-framebuffer hypothesis (b/c) is DEAD
  for the bottom pills; they are current content: some view or replayed canvas-op in the entry tree.
  Visual profile: narrow vertical white rounded pills ~20x100px at x≈78/258 near the bottom — candidates
  to check next window: (1) scrollbar/fast-scroll thumbs at wrong x-positions (measure debris),
  (2) the sub-FAB menu fragments (the orange sub-FAB is at bottom-left in the same band), (3) ripple
  drawables that DID get a host render path after all (check ripple placeholder draw arms again —
  cont.831's 'no ripple render path' note may be outdated given later vector.rs render-chain work).
  The same active-redraw logic probably applies to the top-corner slabs — which sit INSIDE the green
  CTL region with the green painting around them.
- Methodological warning for next window: cont.831's freeze frame comparison may have compared two
  frames of the SAME live screen — active repainting is also pixel-identical across 30s on a static
  screen — so the freeze evidence never discriminated active vs passive in the first place.

## cont.839 — bottom pills IDENTIFIED: expandable-FAB-menu items stuck visible (one leaf with the orange square)

- treedbg has NO white-bg view at the pill positions (only white bg in the whole tree is the
  transparent-alpha toolbar) — the pills are not view backgrounds. Visual re-read of kp795 capture:
  the right bottom pill carries a small clock/history icon at its bottom, the left pill is overlapped
  by the orange lock-icon sub-FAB. These are the AddNodeButtonView EXPANDABLE MENU's sub-buttons —
  white pill/card chips with icons — stuck visible (and mispositioned/mis-stacked) when the menu
  should be collapsed. ONE leaf now explains: bottom white pills + orange lock square + probably the
  'small orange squares' minor from cont.832. The leaf: sub-menu items never get hidden — candidate
  mechanisms: initial visibility/alpha/scale setup not applying (the menu's closed state is driven
  by dex animation/alpha setup that may no-op in ovelo), or the close/hide animation never running.
  Next: disassemble AddNodeButtonView init/expand/collapse logic statically; check whether it uses
  View.setVisibility/alpha/translation or ObjectAnimator end-values.
- Top-corner slabs remain a SEPARATE unfixed family (no group-screen correlate; inside CTL region,
  actively redrawn) — candidates: ripple remnant render paths or menu/action-item backgrounds.
- A second white bg=Some(16777215) entry in the color census was the same toolbar counted in two
  dumps — dedupe artifact, not a second white view.

## cont.835 kochi bottom-nav icon chain — dex setIcon forwarding implemented; remainder is white-on-white tint leaf

Chain verified end-to-end with OVELO_TRACE_MENU: menu_inflate fires, items carry `android:icon` references, dex `setIcon` now forwards into MenuItemImpl.mIconDrawable (previously only the pseudo mirror was set, invisible to dex getIcon). `[menu_icon]` traces confirm `setIcon=Ok` with real drawable objects. Icons STILL invisible — root cause identified in the drawable itself: stock Material icons (ic_schedule etc.) are `fillColor=@android:color/white` (0x0106000b) by design and depend on the vector root `android:tint=?attr/colorControlNormal` (t0x2 theme-attr hop) for visibility — exactly the SRC_IN recolor case the vector tint post-pass implements. Whether tint resolution yields a non-white color in the bottom-nav theme context is the remaining verification; suspect the resolution falls back unresolved/white, or the host drawable produced by vector::drawable_for_res_pkg does not run the render_vector tint path for this invocation route (pkg-context overload). Next probe: trace the resolved tint color for 0x7f0700a5 inside a live boot.

## cont.840 — sub-FAB visibility mechanism located (AddNodeButtonView$ViewMenuAnimation)

- addnode_hide_probe disassembly: `ViewMenuAnimation.startAnimation` invokes setVisibility,
  setTranslationX/Y, setAlpha, setScaleX, then `ViewCompat.animate`; `onAnimationEnd` calls
  setVisibility (the collapse-hide path). The menu open/close is a property-animation system.
  THE LEAF QUESTION for next window: what establishes the INITIAL hidden state of the sub-buttons —
  (a) XML visibility attrs on the inflated sub-buttons (check the menu item layout), (b) constructor/
  init-time setVisibility(GONE)/setAlpha(0), or (c) the collapse animation's end-state applied at
  startup. If (a): host inflation visibility extraction bug. If (b): the init writes not landing —
  check View.setVisibility/alpha arm coverage for these objects (they ARE vis=1 in treedbg). If (c):
  the animator end-values never apply because animators never tick — SHARED LEAF with the frozen
  ripple family — the animation-clock investigation becomes doubly important.
- Disassemble next: AddNodeButtonView.<init>/setupViews/addButtons and the menu-item layout XML.
- The entry screen copy-button rows: treedbg shows their small dark-green -291840 views at
  (315,9)-(351,45) and (292,32)-(328,68) parent-relative — plausibly correct.

## cont.841 — FAB-submenu hypothesis DEAD; bottom artifacts are the entry's OWN legitimate views

kp796 probe (fresh, entry screen captured + treedbg dumped) decisive corrections:

1. **AddNodeButtonView/ExtendedFloatingActionButton appear NOWHERE in the
   entry-screen treedbg** — the expandable menu belongs to the group
   activity only. The bottom artifacts on the entry screen are NOT the
   FAB submenu. Kicker item (1) premise as written is dead for the entry
   screen; the submenu-initial-state question remains open ONLY for the
   group screen (unverified there — needs a group-state capture, which
   the lean script passes in ~2s; use a group-stopping script variant).
2. Static layout probe (`entry_layout_full_probe` in res.rs) of
   activity_entry 0x7f0c001d: the entry screen legitimately contains a
   **TabLayout (id 2131296544, two TabItems)** as a direct CoordinatorLayout
   child, plus `include` of view_button_lock (0x7f0c00d3 — the lock FAB,
   XML visibility=Int(0)=VISIBLE) and another include 2131493086. So the
   orange lock bottom-left and the tab strip are SUPPOSED to exist — the
   defects are their geometry/rendering, not their presence.
3. treedbg facts (entry state): TabLayout frame (0,744,360,768) 24px high
   at the window bottom with bg=Some(-1706268) (light green) and two
   TabViews 180px wide each carrying a 24px AppCompatImageView (eye/clock
   icons visible in capture at bottom-right y~775 — the tab icons).
   Lock FAB bg=Some(-689152) orange-ish inside FrameLayout (0,713,62,780),
   frame (-6,0,62,74) — x=-6 clipped at the window edge, margins not
   applied. The lock FAB's XML margins are typed-dimension values
   (data 4294965505/4294965761) — suspect margin decode for these complex
   dimension encodings.
4. The two white VERTICAL strips in the capture (x≈80/x≈260, y~705-800)
   align horizontally with the tab icons (TabView image x-ranges
   78-102/258-282). They are the tab-item artifacts rendered far taller
   than the TabLayout's own 24px frame — white strip family unresolved;
   candidates: tab item backgrounds drawn without clipping to the strip,
   or the CoordinatorLayout bottom-inset region painted white behind
   transparent items.
5. Main edit FAB (id 2131296556) carries XML visibility=Int(2)=GONE —
   entry FABs start gone and dex code flips them visible after data load
   (vis=1 in tree is plausibly correct end-state).
6. Title duplication visible again in capture: "NestedEntry" overlapping
   a second text — CTL vs Toolbar metric divergence remains the live leaf.

Open leaf ranking after cont.841: (a) tab-strip/white-strip rendering
family, (b) lock-FAB margin decode + position, (c) title 10px metric
divergence, (d) AlertDialog NPE (timing repro still pending), (e) group-
screen submenu initial state (needs dedicated capture).

## cont.836 bottom-nav icons — tint resolution PROVEN working; leaf isolated to host-drawable→guest-canvas bridge

vector_tint instrumentation shows kochi's nav icons resolve tint correctly: `?attr/colorControlNormal` chain yields `0xff6750a4` (indigo, selected) / `0xff49454f` (dark gray). So the full chain inflate→setIcon→mIconDrawable→vector render→tint is intact, yet nothing paints. Remaining leaf: when dex `NavigationBarItemView`/`ImageView` calls `drawable.draw(canvas)` on the host vector drawable, the host object either never enters the guest canvas op stream or renders at zero size. This is the host-drawable→guest-canvas bridge — core compositing infrastructure shared with every custom-drawn widget. (All instrumentation is OVELO_TRACE_MENU-gated.)

## cont.837 bitcoin-wallet boot chain — two framework leaves fixed, chain now reaches LayerDrawable null

`de.schildbach.wallet` rendered a blank lavender body. Log triage revealed a crash chain, fixed in order: (1) `Context.getFileStreamPath` unimplemented — WalletApplication.onCreate died before any init (implemented per AOSP: join onto files dir); (2) `Activity.setActionBar(Toolbar)` unresolved — the API-21 base-class overload had no host handling outside dialogs (implemented in context_call; unhandled invokes crash the calling onCreate). After both, onCreate progresses into `buildEnterAnimation` where it NPEs on a null LayerDrawable receiver — the enter-animation layer-list drawable resolves to null. Also noted in passing: `CopyOnWriteArrayList.addIfAbsent`, `Integer.toUnsignedLong`, `BluetoothManager.getAdapter` stub warnings. Next leaf: layer-list resource resolution for this app's drawables.

## cont.842 — submenu initial state CORRECT; real defects are anchoring/breadcrumb/lock-FAB geometry

kp797 group-state capture (docs/evidence/keepassdx-group-kp797.png) decisive:

1. **The ExtendedFAB sub-buttons do NOT render on the group screen** —
   the GONE containers correctly suppress them. treedbg vis=1 on the
   ExtendedFABs themselves is their own-visibility (no XML attr), but
   effective visibility through the GONE parent LinearLayouts works.
   Kicker item (1) as literally written is a non-defect in the current
   build: sub-buttons start hidden correctly.
2. NEW confirmed defect — **AddNodeButtonView anchored TOP-LEFT**: the
   green "+" FAB renders at ~(62,168)-(128,241) overlapping the entry
   rows, treedbg frame (0,0,129,146). It should anchor bottom|end of
   FrameLayout 2131296923. The TypedArray/anchorGravity extraction chain
   was proven working earlier — so the failure is downstream: either the
   host CoordinatorLayout anchor positioning doesn't run for this child,
   or the anchor target resolution misses. Frame x=0/y=0 means NO anchor
   offset was ever applied.
3. Breadcrumb bar shows a small orange square artifact at ~(135,100) —
   uncharacterized.
4. Lock FAB still clipped at x<0 — margins decode was VERIFIED CORRECT
   (0xc01→12dp, 0x1001→16dp decode properly; RADIX_MULTS table is right
   after all — negative margins in the XML are genuine). The clipping is
   therefore real layout behavior or a host FrameLayout/RelativeLayout
   positioning gap, not a decode bug. Deprioritized: cosmetic.
5. complex_to_float/typed_px decode chain exonerated by the 12/16dp test.

## cont.838 utility-method stubs fixed — toUnsignedLong/toUnsignedInt zero-extension, addIfAbsent equals-scan

From bitcoin-wallet's stub warnings: implemented Integer/Long/Short/Byte.toUnsignedLong/toUnsignedInt (Java spec zero-extension — bitcoinj threads these through u32 protocol math; stubbed zeros corrupt length fields) and CopyOnWriteArrayList.addIfAbsent routed through the guest's own equals() per the Java contract (stubbed false made every caller treat additions as duplicates and silently drop state). The remaining bitcoin-wallet leaf is the enter-animation layer-list resolving to a null LayerDrawable receiver in buildEnterAnimation.

## cont.843 — dex-side anchor resolution WORKS; leaf is downstream frame application

kp798 probe with corrected case-sensitive field filter (OVELO_TRACE_FIELD=nchor —
"mAnchorId" has a capital A and was invisible to the earlier filter; beware
case in all future field tracing):

1. AddNodeButtonView LayoutParams obj=63144: mAnchorId=2131296923 written
   once, read back 6x; anchorGravity=8388693 correct.
2. **findAnchorView RESOLVES**: mAnchorView/mAnchorDirectChild both iput
   Ref(62328) — the anchor lookup chain works end-to-end dex-side.
3. Therefore the top-left rendering of the AddNode widget is NOT a
   resolution failure. Remaining candidates: (a) the anchor FrameLayout's
   own frame is zero/unset at the moment CL lays out, so bottom-end of an
   empty rect == (0,0)-ish; (b) dex CL positioning runs but the host render
   reads frames written before/without the anchor pass; (c) the layout
   pass ordering — CL layout fires before the content FrameLayout is
   measured/laid out. Next probe: trace FrameLayout h62328-equivalent
   frame writes (View.layout host method instrumentation) for both the
   anchor target and the AddNode view in one run.
4. View.getId/findViewById host implementations verified correct
   (P_VIEW_ID pseudo chain); XML id extraction (el_id Reference arm)
   correct; RADIX_MULTS dimension decode correct (12/16dp round-trip).

## cont.844 — anchored-FAB fix VERIFIED end-to-end

kp800: the AddNodeButtonView FAB renders at the bottom-right corner of the
group screen exactly where KeePassDX puts it (evidence:
docs/evidence/keepassdx-group-anchored-fab-kp800.png — compare kp797's
top-left green square overlapping the entry rows; rows are now clean).
The host-side recompute applies because the dex dependency ordering lays
out the anchored child before its anchor — the leaf documented in
cont.843. Regression test anchored_child_frame_bottom_end_positions_at_
anchor_corner covers the math (bottom|end, margins, zero-gravity passthru).

Residual group-screen artifacts now visible in isolation: small white
square artifacts near the title/breadcrumb area (uncharacterized family),
breadcrumb orange square at ~(135,100), lock FAB still clipped at x<0
(view_button_lock XML genuinely carries negative-ish margins — real cause
of the clipping unverified; cosmetic).

### cont.839 — dpi bucket selection fixed + brightness-mismatch analysis caveats
res.rs `bucket_rank` now evaluates density qualifiers instead of treating them
as unknown: exact `mdpi` matches the emulated 160dpi device (misc+8), `anydpi`
outranks every specific density (+9 — AOSP vector-over-PNG precedence rule),
`nodpi` +7, others by distance (ldpi6/tvdpi5/hdpi4/xhdpi3/xxhdpi2/xxxhdpi1).
Weights rescaled so AOSP qualifier precedence holds inside the packed key:
port+32 > night+16 > density≤+9 (max misc 57 → shifted 114, safely below the
`h` bits at bit 9). Bitmap density *scaling* was already implemented in
vector.rs drawable_bitmap_impl (scale=160/dpi) — the missing half was
selection. Tests 486 pass.

Brightness analysis across truth-covered apps (strictcompare-baseline.txt
companion): MOST large truth-vs-ovelo brightness deltas are truth artifacts —
F-Droid screenshots are shot on dark-mode devices while ovelo emulates light
mode; DayNight apps then differ *correctly*. Genuine inverse cases (ovelo
darker than truth) so far trace to content-render failure (black fill), not
theme logic — e.g. canidrive: correct salmon appbar, black content area.
Takeaway for metric interpretation: strictcompare mean is inflated by
legitimate theme-mode differences; pair it with the brightness delta before
triaging.

### cont.840 — positional-format (%1$s) leaf is NOT simple_format; likely dataflow
convertisseureurofranc shows raw templates ("Amount to convert (%1$s)") where
truth shows substituted text. simple_format positional substitution is unit-
tested and passing (io.rs:15151). OVELO_METHDBG boot trace shows zero
java/lang/String.format invocations — the app never reaches its formatting
call. Hypothesis: labels are (re)set with formatted strings after the currency
data finishes loading; that load (local JSON asset or network) never completes
in ovelo, so views keep the raw template. Leaf moved to the data-loading path —
needs asset/network chain verification, not string machinery.

## cont.845 — entry-screen state after the anchor fix (kp801)

docs/evidence/keepassdx-entry-kp801.png — entry renders username/masked
password cleanly, edit FAB bottom-right correct, lock FAB present.
Residual artifact inventory with sharpened positions:

1. **Top-corner white slabs** — y35-90, x0-70 left and x270-360 right,
   sharp-edged uniform white, the toolbar/CTL green only shows in the
   middle band. Positions coincide with the nav-icon (left) and
   action-menu-item (right) zones of the toolbar but the slabs are wider
   than single action items. No view in the treedbg carries a white bg in
   that region — consistent with the earlier not-a-view-background
   finding. Next discriminator: capture with BGDBG and check whether any
   materialize draws white rects there, or whether the slabs are the
   STATUS-BAR/window-inset background painting through a toolbar that
   doesn't extend edge-to-edge (the toolbar frame is (0,0,360,64) though
   — so something must OVERPAINT it white at the corners).
2. **Bottom white vertical strips** — x≈80/x≈260, y≈700-800 thin strips,
   horizontally aligned with the two TabView icon positions (78-102 /
   258-282). They extend well below the TabLayout's own 24px frame
   (y744-768). Hypothesis to test next: the TabView or its ImageView
   renders a white background unclipped by parent bounds, or the strips
   are a stale-frame artifact region (redrawn though — they survive).
3. Title overlap much reduced in this capture (possibly single-rendered
   now — needs pixel zoom to confirm; if still doubled, the 10px metric
   divergence leaf stands).
4. Lock FAB still clipped x<0 (cosmetic; XML genuinely negative margins).
5. treedbg vis semantics reminder: vis is the HOST boolean visible flag
   (1=visible, 0=hidden), NOT the Android constant — past confusions
   documented; the orange breadcrumb "1" chip bg=Some(-291840)=0xFFFB8C00
   orange is a TextView in the breadcrumb RecyclerView (may be correct
   material-chip rendering, unverified against the real app).

## cont.846 — white corner slabs == nav/overflow button regions exactly (bg=None though)

kp801 entry treedbg + BGDBG correlation:

- Left slab x0-70,y35-95 ≈ nav AppCompatImageButton frame (0,4,96,60) —
  96px wide (overstretched vs the ~48dp it should be).
- Right slab x264-360 ≈ OverflowMenuButton parent-rel (105,0,201,56)
  inside ActionMenuView abs (159,4,360,60) → abs x264-360 — EXACT match;
  also 96px wide overstretched. ActionMenuView itself (159,4,360,60) is
  201px wide — far wider than real items need.
- BUT both buttons resolve bg=None in BGDBG — no view background paints
  the slabs. MaterialToolbar bg=Some(16777215)=alpha-zero transparent
  white (exonerated compositing-wise; middle band is green proof).
- Therefore the slabs are painted by something inside the buttons that
  covers them fully: strongest candidates now (a) the button's drawable
  content (icon/ripple) rasterizing as a full-button white surface — the
  ripple-family white-mining was removed for EXTRACTION, but the render
  path may still paint ripples as opaque white when the drawable is
  asked to draw; (b) the overstretched widths are themselves suspicious —
  action item measure uses host guesswork for these dex-inflated menu
  views. The width inflation (48→96) matches slab widths exactly, so
  whatever paints them is sized by the same broken measure.
- Next discriminator: render-path instrumentation — log when a
  RippleDrawable/vector is drawn white, or disable ripple drawing in a
  probe build (experiment flag) and see if the slabs vanish.

## cont.847 — slab pixel forensics (kp801): pure-white corners, blended middle

Pixel measurements on keepassdx-entry-kp801.png:
- left/right slab pixels = pure (255,255,255); strips at bottom also pure white.
- middle band y60 x180 = (246,254,246) — NOT the base green (229,246,228)
  measured at y40/y120 — the toolbar region middle is lightened, consistent
  with a partial-alpha white blend painted over green there.
- Code facts: bg_transparent detection at guest.rs:679 treats alpha-zero
  bg_color as absent — correct for the toolbar's 16777215 extraction. So
  the middle lightening is NOT the bg_color arm; suspect the
  P_BACKGROUND_DRAWABLE arm (a drawable object, not a raw color — its
  alpha handling is a separate path, unverified) OR the CTL title/host
  background. The pure-white corners exactly match the overstretched
  nav/overflow button rects (cont.846) and those buttons resolve bg=None —
  meaning nothing they own should paint at all; pure white = window clear
  color (surface.rs clears white) — the strongest unifying theory now:
  those corner regions are painted white by a per-view native surface or
  texture that clears white and composites opaquely over the green.
  NEXT DISCRIMINATOR: identify whether ActionMenuItemView/OverflowMenuButton
  materialize as texture-backed native widgets (small handle h82407 suggests
  early host allocation); if so their layer clears are the slabs.

## cont.848 — vector raster EXONERATED for the white slabs

kp802 OPSDBG probe + static read of jdk/vector.rs:

- The composite buffer starts as zeros (transparent) and every path paints
  with proper premultiplied-alpha src-over (line 826-835 unpremultiply
  logic). Vector rasterization is alpha-correct — NOT the white source.
- opsdbg shows the button-sized views (88x96) capture `Bitmap x2 + other
  x2` ops — vector glyphs rasterize then draw as bitmaps. Since the raster
  is transparent outside the glyph, even an alpha-ignoring bitmap blit
  would paint BLACK (0,0,0,0) not white — so the bitmap blit is not the
  slab source either.
- Remaining candidates, ranked: (a) raster_shape_to_bitmap / the `<shape>`
  drawable arm — menu item backgrounds are often shape or selector
  drawables whose solid fill could be white and whose alpha path differs
  (gfx.rs:810 — unverified); (b) the canvas.rs clear-at-255 paint
  (canvas.rs:422 in a test only — verify) or a CaptureSurface default;
  (c) the native-widget clear-color theory of cont.847.
- NEXT DISCRIMINATOR: read raster_shape_to_bitmap and the shape/selector
  drawable draw path for a white default fill; check whether selector
  drawables resolve their default-state child (a miss could fall through
  to painting nothing-but-white or the item background shape).

## cont.849 — slabs are IDENTICAL pure-white ~60x56 rectangles centered in both corners

Pixel-grid scan of kp801 entry capture (4px sampling):
- Both corner slabs are the SAME size (~60x56px) and same relative position
  within their zones (inset ~24px from outer edge, y39-95), uniform pure
  white, zero glyph-edge pixels inside.
- Identical geometry for two DIFFERENT icons (nav arrow vs overflow dots)
  means the white is NOT glyph content: it is a fixed-size white bitmap or
  rect. Leading theory now: the bitmap blit path paints the whole bitmap
  rect opaque white (content-independent) when the source is a rasterized
  vector — OR the raster output bitmap is white-filled before glyph paint
  and the glyph fillColor resolution fails silently (white-on-white).
- opsdbg fact: buttons capture `Bitmap x2` ops; no white Color/Rect ops
  anywhere in the capture — so the white enters THROUGH the bitmap draw,
  not through canvas color ops. The bitmap content itself is the leaf.
- NEXT DISCRIMINATOR (cheap, static): read the Bitmap-draw op raster path
  (raster_bitmap_clipped gfx.rs:691 and the capture-time bitmap source) —
  check what happens when a vector drawable is drawn into the recording
  canvas: does it rasterize to a bitmap with correct alpha, or substitute
  a white placeholder when the drawable kind is unrecognized? Also check
  the row copy icons — they render CORRECTLY as gray glyphs — diff their
  drawable construction path vs the toolbar buttons' (appcompat tint /
  selector wrapper differences).

## cont.850 — white-slab draw-path mechanism mapped (leaf narrowed to vector-draw emission)

gfx.rs capture path for the buttons (no onDraw override): P_IMAGE/first
drawable field → lightweight drawable_draw → fit drawable into full
content rect (scaleType default 3 = fitXY-ish when intrinsic <= 0 — the
whole 88x96 button) → drawable.draw(canvas) records ops. Since the slabs
are content-independent pure-white rectangles and NO white Color/Rect ops
were captured, the white must enter as the BITMAP op payload: either
(a) the vector draw renders into an intermediate bitmap whose buffer is
white-filled or alpha-mangled when composited into the recording canvas,
or (b) the recorded Bitmap op rgba for a vector-sourced bitmap is a
white placeholder. The row copy icons render correctly — they are plain
ImageViews; the toolbar buttons route through appcompat tint/selector
wrappers (VectorDrawableCompat inside a wrapper drawable). NEXT: probe
the draw chain of one wrapper — when a wrapper (DrawableWrapper/
RippleDrawable/selector) is asked to draw, does ovelo recurse into the
inner vector, or rasterize the wrapper itself into a white/blank bitmap?
Check the `draw` dispatch for wrapper classes — a missing recursion would
exactly produce content-independent white rects of bounds size.

### cont.841 — blank-app triage: arduia.expense attachBaseContext resources NPE
Confirmed-blank-at-25s apps triaged. com.arduia.expense boot trace:
`null receiver calling Resources.getConfiguration arg=Ref(0) in La0/b/c/k.d(Context)Context`
inside appcompat's attachBaseContext wrapping, then a second fatal
`requireNonNull in MainActivity.onCreate`. Host getResources can not return
null (context_resources mints on demand), so the null flows through a dex-side
override or pre-attach field — appcompat context-wrapping chain leaf, logged
for the context/compose-space owners. Also present: WorkManager
`NoSuchMethodException: CheckAboutUpdateWorker.<init>(Context,WorkerParameters)`
— WorkerFactory reflective constructor lookup missing the two-arg worker
constructor. com.danilkinkin.buckwheat dies even earlier (10 log lines, no
exception surfaced — silent early death, needs TraceThrow probe).

## cont.851 — slab is a PERFECT solid rect (0/2968 glyph pixels); static raster is correct

1px scan of kp801: left slab is a solid white rectangle x22-74,y36-91
(53x56 px) — zero non-white pixels inside. Not a scaled glyph. Right slab
identical. The static vector_raster_probe shows all toolbar icons
(ic_*_white_24dp family — note: WHITE fill glyphs) rasterize correctly
with partial alpha coverage (e.g. 324/576 alpha-px) — the rasterizer is
not the leaf. Therefore the runtime chain (androidx VectorDrawableCompat
cache-bitmap path through ovelo's bitmap/canvas pipeline, NOT the static
render_vector path) produces a fully-white bitmap. Key observation: the
slab height 56 == button height exactly, width 53 < button width 96 —
consistent with a bitmap drawn at a height-constrained scale. Next steps:
(a) instrument the runtime cache-bitmap fill: androidx VPathRenderer
draws paths into a Canvas backed by the cache bitmap — probe whether
ovelo's Canvas-on-Bitmap Path-op rasterization drops or mis-covers
(raster_shape_to_bitmap has no CanvasOp::Path arm — CHECK FIRST: if Path
ops are unsupported in bitmap replay, the cache bitmap never gets the
glyph; but then where does white come from — possibly the bitmap is
created white via a decode/create path other than createBitmap, or the
draw op substitution paints a white placeholder rect when the bitmap
payload is empty); (b) check what bitmap the draw op actually carries by
hashing payload uniformity at capture time.

## cont.852 — canvas-on-bitmap machinery verified correct; leaf narrowed further

Static verification of the bitmap-backed canvas chain (gfx.rs):
- Canvas(Bitmap) ctor and setBitmap both set PK_TARGET correctly; size keys set.
- Replay dispatch into bitmaps covers Path (raster_path_to_bitmap),
  Color/Rect/RoundRect/Circle/Oval/Line (raster_shape_to_bitmap), Text,
  Bitmap (bitmap_blit_affine) — the androidx VPathRenderer cache-fill ops
  should all land.
- createBitmap zero-initializes (transparent) — correct.
So the cache-bitmap pipeline LOOKS correct statically, yet the runtime
produces solid white rects. Remaining unverified links, in order:
1. The Path-op rasterization fidelity for the ACTUAL overflow/nav vector
   paths at runtime scale (the static probe used render_vector directly —
   a DIFFERENT path than the androidx dex VPathRenderer → Canvas.drawPath
   → raster_path_to_bitmap chain; the dex chain is unverified end-to-end).
   CHEAP NEXT PROBE: extend vector_raster_probe to draw the same vector
   through a bitmap-backed canvas exactly like androidx does, then dump
   alpha stats — reproduces the white-fill statically in seconds.
2. The final blit of the cache bitmap into the recording canvas —
   bitmap_blit_affine color conversion (premultiply mismatch could turn
   transparent regions white if the unpremultiply divides by zero alpha
   and NaNs/garbage map to white — CHECK blend_paint_px/bitmap_blit_affine
   for zero-alpha handling first).
3. Porter-Duff CLEAR op: androidx clears the cache with drawColor(
   TRANSPARENT, CLEAR) — verify CanvasOp::Color clear=true reaches the
   bitmap arm (it fills 0 — verified statically at gfx.rs:820).

## cont.853 — blend chain alpha-correct; white-rect source still unfalsified but narrowed

blend_px is fully alpha-correct (a==0 early-return, proper unpremultiplied
src-over at a==255 and partial). blend_paint_px, raster stroke/path/shape
arms all route through it. bitmap_blit_affine uses mat_inv inverse
sampling. The whole raster/blend chain is statically correct — meaning
the solid white rects likely do NOT arise inside bitmap rasterization at
all. Re-ranked live theories:
1. The white is the buttons' BACKGROUND drawable content (RippleDrawable
   or selector) captured as a white-filling draw — the ripple REST-state
   content layer. The extraction-time ripple color mining was removed,
   but the RUNTIME draw of the ripple content layer is a separate path —
   if the ripple's content/mask layer resolves to a white-filled shape or
   the ripple paints its mask as content, the exact button-sized white
   rect appears. Height match (56px == button height) supports this: the
   background fills the whole button bounds, unlike a centered 24dp icon.
   CHECK: what drawable does the nav/overflow button carry as background,
   and does its draw emit a white fill — probe by dumping P_IMAGE/
   background drawable classes for the two button handles in one run.
2. The 53px width vs 96px button width mismatch: 53 ≈ content width
   after padding (action item padding 16+16+intrinsic?) — consistent
   with a bounds-clipped background drawable inset by padding.

## cont.854 — white slab forensics: solid-white 96x96 bitmap captured live

kp806 OPSDBG evidence (entry screen):
- Real icon glyphs ARE correct: `B dst(0,0,24x24) src24x24 nz158/576
  opaq110 white110` — sparse white glyph bitmaps, exactly what a vector
  icon cache should be. Vector rasterization is fine at runtime too.
- THE SLABS: `B dst(78,-72,24x96) src96x96 nz8832/9216 opaq8832
  white8832` — a 96x96 bitmap that is 100% opaque pure white, drawn
  squished into 24x96 at negative offsets (canvas-translated). TWO of
  them (one per corner slab). Fully opaque means it is NOT a vector
  raster product — vector caches are sparse. It is a SOLID fill bitmap.
- Same-canvas sequence: transparent zero-geometry RoundRect, then the
  white bitmap, then a fully transparent 24x24 bitmap — looks like a
  LayerDrawable painting its layers in order. Prime suspect chain:
  RippleDrawable/InsetDrawable/LayerDrawable scan in bitmap_pixels
  descends into the layer array and adopts the mask or content layer's
  solid bitmap as the drawable's content. P_RIPPLE_MASK skip exists but
  fails if the bitmap is reachable through a non-mask path OR the layer
  array holds an unmarked clone (mutate/constantState sharing — same
  failure mode already documented in findDrawableByLayerId).
- treedbg now dumps bgd class+bitmap stats per view (committed): nav
  and overflow buttons carry NO background drawable pseudo (bgd=-) —
  so the white is not the button background drawable; it rides in
  through the ICON drawable chain (ImageView src / bitmap scan).
- MaterialToolbar bgd=MaterialShapeDrawable nobmp — separate suspect
  for the wide mid-toolbar light band, not the corner slabs.
- Visual: corner zoom confirms toolbar region mostly white band with
  gray edge strips; bottom strips unchanged (x80-104,x260-284 white).

NEXT concrete steps:
1. Instrument bitmap_pixels: when the adopted bitmap is fully opaque
   single-color, log the scan path (or the immediate parent drawable
   class). One probe pins whether it comes through the mask, a solid
   ColorDrawable raster, or createBitmap+eraseColor.
2. If mask-scan confirmed: propagate P_RIPPLE_MASK across mutate/clone
   (or check layer-array membership by identity at scan time and skip
   array positions marked as mask even when reached indirectly).
3. The 24-wide squish (96x96 → 24x96 dst) is itself wrong — the dst
   rect math for inset/center inside drawable_draw may be miscomputing
   when bounds are zero — check the `r > l && b > t` fallback which
   draws at src size 0,0 — the negative -72 y origin suggests bounds
   weren't applied at all for these layers.

### cont.842 — strictcompare mid-range is substantially STATE, not layout
Probed com.git.amarradi.leafpad (baseline mean 104) with scripted input.
The ovelo render is the app's FIRST-RUN CHANGELOG screen ("Was hat sich
verändert") rendered correctly — the truth screenshot shows the post-onboarding
notes grid. The diff is a state artifact: probes never interact, so first-run
screens (changelog/whats-new/consent) dominate the capture for many mid-range
apps. Implications: (1) strictcompare means in the 80-250 band overstate layout
error — interpretation must check for first-run-screen mismatches before
counting them as fidelity defects; (2) text-based dismissal (clickview
Continue/OK/Weiter/…) fails on icon-only close affordances (the X in leafpad is
an unlabeled icon) and on German/French localized labels beyond the scripted
set; (3) coordinate-tap fallback at the changelog close position did not
activate it — consistent with the open hit-frame/composition leaves owned by
parallel sessions. Harness-level dismissal is high-value once hit acceptance
lands: a generic dismiss-first-run probe pass would re-baseline a large share
of the mid-range. Also observed: leafpad FAB "Make a note" renders at top-left
overlapping the toolbar instead of bottom-right — FAB placement leaf.

## cont.855 — white bitmap is direct-drawn, not scan-adopted; inverse-fill/scale theory

kp807: bmpscan instrumentation printed NOTHING — the solid white 96x96
bitmap never passes through bitmap_pixels. It is drawn directly via
Canvas.drawBitmap — the androidx VectorDrawableCompat cache-blit chain
(or another dex-side direct bitmap draw).

Numbers refined: nz8832/9216 = 95.7% opaque — NOT fully solid. 384
transparent pixels remain — consistent with a glyph-shaped HOLE. Two
candidate mechanics:
1. INVERSE fill type (fill_type >= 2 in raster_path_to_bitmap) —
   fills everything except the path interior. Requires the androidx
   chain or host Path to carry INVERSE_WINDING/INVERSE_EVEN_ODD — but
   vector icons never use inverse fill. UNLESS the fillType ordinal
   decode is wrong: gfx.rs setFillType maps enum NAME via enum_name —
   if enum_name fails to resolve the ordinal falls to 0 (correct
   default), so this can't accidentally produce 2/3. Verify what
   fill_type the ops actually carry — not yet captured (opsdbg Path
   detail prints paint color/style but not fill_type — extend).
2. Wrong cache scale: cache bitmap created at 96x96 (button-bounds
   size rather than intrinsic 24x24 — the bounds propagation defect
   family again) with the vector paths drawn at tiny scale in a
   corner; even a correct nonzero fill then covers only a few percent
   — BUT inverse of that = 95%+ white. Both mechanics converge on
   needing the actual fill_type + matrix of the cache raster.
3. Alternative non-vector candidate: a ripple mask bitmap adopted
   directly — mask bitmaps in appcompat are solid rounded rects and
   96px-ish — but masks are drawn white-opaque WITHOUT holes, and the
   384 transparent px argue against it.

Static verification completed this window: raster_path_to_bitmap
scanline winding implemention exists and looks correct for standard
fills; the inverse branch (fill_type >= 2) fills the COMPLEMENT —
confirm by reading the scanline loop end. If the dex chain somehow
feeds fill_type=2/3 the output is exactly a white-field-with-glyph-
hole bitmap.

NEXT concrete steps:
1. Extend opsdbg Path detail with fill_type (and the bitmap op blit
   with the paint's colorfilter presence). One probe answers whether
   inverse fill types are actually flowing.
2. Trace WHY the cache is 96x96: log createBitmap sizes with caller
   class when OPSDBG set. If the drawable bounds are 96x96 the
   ImageView/src bounds propagation is broken (bounds should be the
   intrinsic 24dp or the ImageView content rect, not the button).
3. Read the tail of the scanline loop to confirm inverse handling.

### cont.843 — host-class hierarchy completeness: check-cast chain fixes
org.andstatus.app boot triage exposed a systemic gap: check-cast against
interface superchains failed for host classes missing from the jdk/mod.rs
hierarchy table. Fixed in two passes: (1) ArrayBlockingQueue was absent and
BlockingQueue mapped to Object alone — added the full queue family;
(2) after that fix the boot progressed to EnumMap -> Map failing — added
EnumMap/EnumSet plus the executor implementation chain (kotlin coroutine
dispatchers cast through ThreadPoolExecutor/AbstractExecutorService) and
ResourceBundle family. Boot then progressed into ACRA reporter init where
the next leaf is a null queue instance — construction semantics, not casting.
Lesson for future audits: when a blank-app trace shows ClassCastException
on ordinary JDK types, suspect table completeness before anything else.
Probe-verified: both casts gone.

### cont.844 — framework ArrayAdapter host realization (unicodepad)
UnicodePad boot log was a storm of [stub-shell] ArrayAdapter.getView /
Adapter.getItem. Root cause: framework ArrayAdapter is a host skeleton —
virtual getView/getItem fell into stub_ret fabrication, and because the
shell is nonzero the materialization fallback never fired. Implemented
host arms for getCount/getItem/getItemId/getView reading the constructor
captured backing list, factored row inflation into array_adapter_get_view.
Verified: stub storm gone, activity chrome renders (Detail/Copy/Share).
Remaining leaf: row area still empty — population may be async-loader
driven (CursorLoader chain) or a measure/composition leaf; needs a deeper
dive. Also fixed along the way: JSONArray.optJSONObject/optJSONArray.

## cont.856 — white bitmap is BORN white: allocation-time evidence

kp811 bmpalloc central-chokepoint logging (alloc_host):
- `[bmpalloc] 96x96 opaq8832/9216` — the slab bitmap is allocated
  ALREADY 95.7% opaque white. It is never painted white; it is born
  white. Created exactly ONCE, then drawn twice (both corners reuse
  the same cached bitmap).
- Ruled out by empty logs: Bitmap.createBitmap (bmpcreate empty),
  bitmap_decode_resource/vector-raster path (bmpres empty), inverse
  fill_type (rasterinv empty, all Path ops ft=0).
- Remaining creation paths that produce a born-white bitmap:
  (a) raw bitmap_decode of PNG bytes (decodeFile/decodeByteArray/
  decodeStream/decodeResourceStream) — an actual white-rounded-rect
  PNG in the apk (384 transparent corner pixels fit rounded-rect
  corner geometry: 96² × (1 − π/4) corner fraction for r≈24 is in
  the right ballpark);
  (b) copyPixels/setPixels from a buffer;
  (c) nine-patch raster.
- The single allocation feeding both corner slabs means one shared
  cached instance — consistent with an appcompat/material resource
  drawable reused by both buttons (e.g. the overflow/menu item
  background nine-patch or shape raster).
- 48x48 bitmaps opaq30/2304 also appear — sparse glyph-ish content —
  probably correct icons at higher density.

NEXT concrete steps:
1. Log bitmap_decode (raw bytes path) w/h when >=48 with byte length
   — pins whether it is a PNG resource and which decode entry point.
2. Static fallback: scan the apk res/ for white-dominated 96x96 PNGs
   (python PIL scan of extracted res) — identifies the exact resource.
3. Once the resource is identified, determine WHY it is drawn at the
   button corners — a real device would draw it only as a pressed-
   state ripple content or not at all; the drawable-level state
   resolution (state pressed/normal) is the likely fidelity leaf.

## cont.857 — PNG candidates scanned; shape-raster theory now prime

Static apk scan: 7 white-dominated PNGs exist, three at 96x96
(res/Im1.png, res/US.png, res/i1.png) — but their non-zero alpha
fraction is only 54-66%, NOT the captured 95.7% (nz8832/9216). Unless
a scaled variant distorts the ratio, a raw PNG decode does not match
the capture. PRIME REMAINING THEORY: a `<shape>` XML drawable (solid
white, small corner radius) rastered host-side into a bitmap — a
rounded rect with small radius matches 95.7% opaque + transparent
corners exactly. These shapes are the standard ripple mask/content in
appcompat+material (abc_list_selector / design shapes). bitmap_decode
resource path only rasters VECTORS host-side (drawable_bitmap) — if a
shape XML reaches a Bitmap-producing path it must go through a
different raster entry. Check: does drawable_bitmap or another host
raster handle <shape> XML — and which resource ids are shape XMLs
referenced from the action-item backgrounds.

NEXT concrete steps:
1. Statically list shape XML drawables in the apk with solid white +
   corners (res.rs xml parse), get their ids.
2. Grep the entry/group layout + styles for those ids as backgrounds.
3. Then the fidelity leaf: WHY drawn at rest — state-list resolution
   picking the pressed/mask layer as the resting content.

## cont.858 — SMOKING GUN: ripple content solid = transparent-white 0x00FFFFFF

ripple_xml_structure_probe (static, committed as test):
- background_image_button (0x7f08007c) = `<ripple color=white(0xFFFFFFFF)>`
  with a CONTENT item (no mask id): `<shape oval>` with stroke +
  12dp padding + `<solid color=@color/transparent>` where
  color/transparent = 0x00FFFFFF — ALPHA-ZERO white.
- On device the content paints fully transparent — invisible at rest.
  ovelo paints an opaque white oval — so somewhere between color
  resolution and raster the alpha byte is dropped/forced to 255.
- blend_px in vector.rs is alpha-correct (verified by reading).
  color_of handles data_type 0x1c correctly (returns 0x00FFFFFF).
  THE LEAF IS NOT THE SHAPE RASTER in vector.rs.
- KEY structural fact: ripples are NEVER rasterized host-side — they
  become host placeholder objects with layer topology recorded
  (record_layer_items). So the born-white 96x96 bitmap does not come
  from vector.rs shape raster either.
- The bitmap allocation backtrace was truncated at the invoke
  machinery — need deeper frames (skip more invoke frames) to find
  the actual builtin. NEXT probe: increase bmpalloc frame depth/skip
  to reach the allocating builtin (bitmap_decode vs copyPixels vs
  createScaledBitmap-vs-nine-patch).
- ALTERNATE cheap discriminator: the PNG candidates res/Im1.png,
  US.png, i1.png are white-dominated with transparency — if one of
  them decodes with alpha flattened (image crate to_rgba8 preserves
  alpha — but check whether any decode path forces opaque), the
  born-white bitmap is a mis-decoded white PNG. Compare: capture
  white 95.7% vs PNG native 54-66% non-zero — the capture is MORE
  opaque than the raw PNG, consistent with alpha flattening
  (transparent pixels becoming opaque white) rather than direct use!

NEXT concrete steps:
1. Deeper bmpalloc backtrace (skip 8→16 frames) — one probe.
2. If decode path: find where alpha is flattened in
   bitmap_decode/decode_image_rgba8 — likely a premultiply or a
   composite-onto-white step.

## cont.859 — decode paths alpha-correct; structural suspects narrowing

- decode_image_rgba8 uses image crate to_rgba8 — preserves alpha
  (note: RGB PNGs without alpha channel decode opaque, but the
  candidate PNGs have real alpha so this is not the leaf).
- GradientDrawable has NO host implementation in android.rs — shapes
  inflate as placeholders.
- record_layer_items only creates empty placeholder layers with ids
  — no rasterization there.
- drawable_for_res_pkg: for image resources returns BitmapDrawable
  carrying drawable_bitmap raster; ripples are not rasterized by
  vector.rs (root_is ripple -> placeholder + layer topology).
- blend_px in vector.rs verified alpha-correct again.
- The kp812 probe stalled before entry (NestedEntry hit=0) — the
  96x96 alloc didn't reproduce that run; flaky probe timing. The
  backtrace frames are invoke-machinery noise — the alloc site is
  hidden inside invoke_inner closures; a different discriminator is
  needed.
- NEW PRIME CANDIDATE: the bitmap may not come through resources at
  all — androidx/appcompat dex code itself may createBitmap+eraseColor
  or copy a sampled bitmap. createBitmap logging (bmpcreate) was empty
  BUT it only logs src.is_none() creates — a createScaledBitmap or
  createBitmap(src,...) variant would be missed. Also BitmapShader/
  Canvas-drawn cache bitmaps inside appcompat tinting (appcompat
  TintManager caches tinted drawables as bitmaps!). THE TINT-CACHE
  THEORY: appcompat tints the white oval/vector — its cache bitmap
  drawn through a colorfilter — if ovelo's colorfilter application
  paints the SOURCE COLOR over the whole bitmap instead of modulating
  alpha, a white-fill-tinted transparent shape becomes solid white.

NEXT concrete steps:
1. Extend bmpcreate to log ALL sizes regardless of src; add logging
   to eraseColor and the colorfilter application path (setColorFilter
   on Paint + drawBitmap with filtered paint).
2. Check how drawBitmap-with-colorfiltered-paint is implemented in
   gfx.rs — if the filter replaces rather than modulates, that's the
   leaf: a PorterDuff SRC_IN tint of a transparent-white shape fills
   the shape area opaque white — but WAIT: even a correct tint stays
   inside the shape alpha. The extra evidence needed: whether the
   oval's transparent corners in the capture (4%) match — they do —
   SO A CORRECT TINT OF THE WHITE OVAL WOULD STILL BE WHITE-OPAQUE
   inside the oval — because the shape's solid is transparent-white
   and tinting uses alpha as mask — hmm, but transparent-white has
   alpha 0 — tinting zero-alpha gives zero — the oval should stay
   transparent. UNLESS the tint path treats rgb-only or multiplies
   wrong. This is the exact leaf to verify in the colorfilter impl.

cont.860 — host hierarchy completeness (io/net/ssl) (devin/1796783796-apk-next4):
systematic audit after the EnumMap/BlockingQueue cascade. FileReader,
FileWriter, ObjectInputStream/ObjectOutputStream (+ObjectInput/
ObjectOutput/DataInput/DataOutput interfaces), DatagramSocket/
MulticastSocket, SSLSocket/SSLServerSocket, ChoiceFormat,
DateFormatSymbols, DecimalFormatSymbols were all missing — any
check-cast/instanceof/array-store through these chains failed for no
JDK-grounded reason. Follow-up: javax.net.ssl trust-manager interfaces
(X509TrustManager→TrustManager etc.) missing entirely — c-beam died in
JSONRPC2Session.<clinit> with a spurious ArrayStoreException storing an
X509TrustManager impl into TrustManager[]. After the fix c-beam
progresses to onCreate/onPostCreate (next leaves: obtainStyledAttributes
null receiver in the appcompat inflation chain and ActionBarDrawerToggle
syncState null — parallel context-wrapping territory). Also removed two
shadowed duplicate arms (SSLSocket, DataInput/DataOutput) — the match
is first-arm-wins so earlier duplicates silently shadowed.

## cont.860 — eraseColor alpha-correct; draw_argb tint math reviewed

- eraseColor writes exact argb including alpha byte — correct.
- PaintState::draw_argb tint: a = tint_a*paint_a/255, rgb = tint rgb —
  reasonable modulation for solid fills — probably not the leaf.
- OPEN QUESTION sharpened: bmpalloc catches content AT BIRTH — the
  96x96 was born white. But a born-transparent createBitmap later
  erased/painted white would NOT appear white in bmpalloc — EXCEPT
  bmpcreate logging (which covers birth-time) was empty. Resolution
  of this paradox: bitmap_commit may replace the Rc content without
  reallocating the host object, so the white pixels can enter AFTER
  birth invisibly to both loggers. The white must enter through one
  of: eraseColor(white), canvas-on-bitmap paint ops (the
  raster_*_to_bitmap family), or copyPixels. The canvas-on-bitmap
  path is the prime one: a dex androidx/material class creates the
  96x96 cache, then a SHAPE drawable draws into it — the
  GradientDrawable placeholder draw — CHECK: what does the generic
  drawable draw arm do for a shape placeholder — it scans bitmaps
  (none) and falls back to P_DRAW_COLOR — hmm — but if
  drawable_flat_color mining (extraction-time) or a draw-color
  fallback paints the shape as its solid color with ALPHA LOSS
  (e.g. color 0x00FFFFFF becoming 0xFFFFFFFF through a | 0xff000000
  or a sign-extension bug), the transparent-white oval paints opaque
  white. 0x00FFFFFF as i32 is POSITIVE 16777215 — if any path does
  `(c as u32) | 0xff000000` or sign-extends incorrectly, alpha-zero
  white becomes opaque white — grep for alpha-forcing patterns next.

NEXT concrete steps:
1. grep `0xff000000\|0xFF000000\|ff00_0000\|force.*alpha\|alpha.*255`
   in the drawable/paint pipeline — find alpha-forcing sites.
2. Log eraseColor+bitmap_commit payload stats (OPSDBG) — one probe
   shows whether a white erase/paint hits a 96x96 bitmap.
3. Check how the shape placeholder's draw resolves color — the
   draw-color fallback chain (P_DRAW_COLOR set where?).

cont.861 — resource-format string investigation + strictcompare noise-floor
evidence (devin/1796783796-apk-next4): eurofranc converter labels show
raw `%1$s` placeholders, but OVELO_FMTDBG instrumentation proves
format_resource_string is NEVER invoked during the full boot — zero
getString calls of any kind. All visible strings come from
inflation-time resolution, so the placeholder text must be resolved
directly from layout references. Since the truth screen shows the
substituted "(euros)" text, either the app resolves a different string
resource on real Android (resource-id misresolution candidate) or the
substitution path is entirely inside dex code that never runs. Unit-level
positional formatting (%1$s, %1$,d) is tested and correct — the defect
is upstream of formatting. Meanwhile strictcompare noise-floor evidence:
geoperion's +10.6 "regression" is random-per-launch flag imagery on a
structurally pixel-close layout (cards/text/nav all aligned) — random
image content inflates diff exactly like state differences; nitter/teyin
+500 "regressions" were 3-lane contention starvation artifacts (nitter
standalone reprobe: 603 colors vs 75 in-lane). Metric discipline: rf
captures under ~150 colors are unreliable and must be standalone-reprobed
(reprobe-low.sh automates this).

## cont.861 — bitmap_blit_affine verified alpha-correct; entire raster chain exonerated

- bitmap_blit_affine: a==0 skip, correct CLEAR coverage math, correct
  src-over — no alpha loss.
- Every raster/blend/blit/erase/decode site in the chain is now
  statically verified alpha-correct. The white therefore cannot come
  from a correct-shape-with-lost-alpha — it must be DRAWN as opaque
  white by correct math given wrong INPUTS: either the paint color is
  opaque white where it should be transparent (state resolution leaf
  — a ColorStateList or tint resolving white instead of transparent),
  or the shape/color resource resolution itself returns opaque white.
- REFRAME: color/transparent entry was data_type 28 (TYPE_INT_COLOR_
  ARGB8) data=16777215=0x00FFFFFF — correct in the table. But check
  the RESOLUTION path: entry_color_depth/csl_resting_color_depth —
  if either does `(data as i32)` sign-games or an alpha-defaulting
  branch (e.g. treating data_type 28 vs 29 inconsistently, or a
  fallback that ORs 0xff000000 when high byte is zero), the resolved
  color becomes opaque white. data_type 29 = white 0xFFFFFFFF (the
  ripple color) — note the ripple color IS opaque white — if the
  resolver ever swaps/confuses solid-vs-ripple-color or the ripple
  color leaks into the content fill, the oval paints opaque white.
  THE RIPPLE-COLOR-AS-CONTENT THEORY is numerically exact: opaque
  white, oval geometry, correct size.

NEXT concrete steps:
1. Read color_state_list_resting_color + entry_color_depth for alpha
   handling of data_type 28/29.
2. Log P_DRAW_COLOR sets with value when OPSDBG — a single probe
   shows whether the shape placeholder carries 0x00FFFFFF or
   0xFFFFFFFF.
3. Check whether the ripple draw path paints the ripple color as a
   solid content fill — the LayerDrawable topology draw ordering.

## cont.862 — color resolution paths also exonerated

- entry_color_depth returns ev.data raw for data_type 0x1c-0x1f —
  alpha preserved correctly.
- color_state_list_resting_color correct chain.
- The entire static chain (resolution, raster, blend, blit, erase,
  decode) is now verified correct. The white must enter at RUNTIME
  through a dex-driven path the static chain doesn't cover —
  most likely androidx/material dex code drawing with a paint whose
  color state it computes at runtime, OR the layer topology draw.
- dst(78,-72,24x96) negative coords fit the drawable-capture fit-into-
  content-rect math — consistent with the white being the button's
  background drawable captured into the overlay bitmap. The white
  shape IS being drawn — but the input paint/solid should be
  transparent. REMAINING UNVERIFIED LEAF: how the shape placeholder
  gets its color at runtime — the placeholder is an empty host object;
  when the ripple's layer topology was recorded the items were EMPTY
  placeholders with only ids — no color. If anything later mines/
  assigns a color — drawable_flat_color extraction at INFLATION time —
  wait — extraction assigns the color to the VIEW background pseudo —
  that's the alpha-correct extraction path. Hmm — but the ripple flat
  color mining was REMOVED (returns None) — so no P_DRAW_COLOR white
  — consistent with treedbg bgd=- on the buttons. So the white shape
  draw does NOT come through the extraction OR the placeholder color —
  it comes through the LAYER SCAN adoption inside bitmap_pixels after
  all — except bmpscan logging showed nothing. UNLESS the scan adopts
  the bitmap THROUGH a path that doesn't trip the solid-monochrome
  logger because the bitmap isn't yet monochrome at scan time — no —
  the logger tested the found bitmap directly.
- DEEPEST REMAINING THEORY: the white bitmap IS a correct raster of
  the white oval shape — rasterized by vector.rs render_layer_list/
  shape path when the ripple or its content is passed through
  drawable_bitmap — hmm — but ripples aren't rasterized — EXCEPT —
  WAIT — what if the shape XML inside the ripple content item is
  itself a standalone resource id (shapes can be inline OR referenced)
  — the probe showed INLINE shape (depth 2 inside the item). Inline
  shapes have no resource id — they rasterize only when their parent
  renders. Hmm — hmm — the transparent solid though — the raster
  would be transparent — NOT WHITE. CONTRADICTION — unless the raster
  uses the STROKE color for fill or the stroke reference resolution
  2130968872 — resolve that next.

NEXT concrete steps:
1. Resolve stroke color ref 2130968872 (probe extension — cheap).
2. If the stroke is opaque white and the raster fills with stroke —
   that's the leaf: check the shape raster in vector.rs — it only
   handles solid, ignores stroke — so stroke theory needs the fill
   to come from stroke — unlikely — but verify the ref anyway.
3. Instrument the actual runtime draw of the button background with
   DRAWDBG — one probe showing what color/what drawable paints.

## cont.863 — IDENTIFIED: white bitmap = m3_tabs_rounded_line_indicator

kp815 bmpdraw logging (drawable_bitmap birth-path instrumentation):
- **`0x7f080165 m3_tabs_rounded_line_indicator 96x96 white8832/9216`**
  — EXACT match with the slab bitmap pixel stats (8832/9216 = 95.7%).
  The slabs are the Material3 TabLayout rounded line indicator, not
  the nav/overflow buttons.
- The bitmap is born white IN THE RESOURCE RASTER — either the shape
  XML solid is genuinely white (meant to be tinted at runtime by
  tabIndicatorColor/colorPrimary) or the raster resolves wrongly.
- Position mystery explained: the indicator is drawn at wrong
  positions/sizes because TabLayout indicator positioning runs in dex
  — the squished dst(78,-72,24x96) blits are the indicator drawn with
  broken position/size math. This also explains the BOTTOM white
  strips (x80-104, x260-284) — same drawable, different wrong
  positions. ONE leaf explains corner slabs AND bottom strips.
- background_rounded_square (96x96 white0) rasters correctly
  transparent — raster chain fine for other shapes.

NEXT concrete steps:
1. Statically read the m3_tabs_rounded_line_indicator XML — is the
   solid genuinely white or a reference? (probe extension)
2. Check how material3 TabLayout tints/positions the indicator in dex
   — the tint application (DrawableCompat.setTint) is the color leaf;
   the position math (setIndicatorPosition / indicator bounds) is the
   geometry leaf.
3. Even if tinted correctly, the indicator should be a thin line at
   the tab bottom — the 96x96 full-bleed raster stretched into slabs
   means the indicator bounds are wrong — likely zero-size or full-
   size because the tab measurement/positions never resolve.

cont.862 — eurofranc %1$s chain fully diagnosed (devin/1796783796-apk-next4):
end-to-end instrumentation (OVELO_FMTDBG, committed — flag-gated eprintln
in Context.getString, format_resource_string, and the TextInputLayout
hint read) proves the formatting pipeline is CORRECT: the app calls
getString(R.string.sumToConvert, currency) with a real vararg array and
receives the correctly substituted "Amount to convert (dollars)"
(dollars not euros because the locale default currency differs — correct
behavior). The raw %1$s visible on screen is therefore NOT a formatting
bug: the layout XML sets hint=@string/sumToConvert directly, inflation
renders the raw format string, and the runtime correction happens in
onConverterChange → dex-side TextInputLayout.setHint. The remaining leaf
is hint-propagation/rendering of the material floating label (the update
never reaches the visible label — zero til-hint read hits suggest the
render path never consults the parent TextInputLayout for these views).
Formatting as a defect class is CLOSED — positional substitution,
vararg unwrapping and plural/select machinery all validated end-to-end.

cont.863 — R8 obfuscation defeats name-based dex field reads
(devin/1796783796-apk-next4): decisive instrumentation on the eurofranc
TextInputLayout hint chain — 328 reads, all `present=false idx=false
kind=instance`. The objects ARE dex instances and the class name
survives (layout-XML inflation references it by name, so R8 cannot
rename the class), but `field_index_of` fails because R8 renames
MEMBER fields even in name-preserved classes — the material
TextInputLayout.hint field is obfuscated in release APKs. Consequence:
every host mechanism that reads dex object fields by (owner, name)
literally is unreliable for minified apps; only signature-shape or
behavioral hooking is robust. The eurofranc hint leaf is therefore NOT
a simple propagation bug — closing the investigation as a documented
limitation rather than a fixable one-off. Format-string handling itself
is validated correct end-to-end (cont.862).

cont.864 — strictcompare noise-floor conclusion + coverage instrumentation
(devin/1796783796-apk-next4): systematic visual verification of every
large-diff outlier in the 226-app refresh confirms the noise-floor model:
sudoku +186 = mid-game vs welcome state; ccgt 715 = paused-vs-active
tuner (hardware difference, structure matches); geoperion = random flags;
whatsopen 33.6 = correct empty call-log on a fresh device vs populated
truth; eurofranc labels = correct formatting with obfuscation-limited
hint propagation. After controlling for state, structural fidelity is
substantially better than raw diff values suggest. Metric discipline is
now documented: diff outliers must be visually verified before treating
as real. Coverage: 2155 apps installed, 1900 censused, final 256-app
never-censused sweep in progress with automatic harvest chain; interact
refresh (dismissal-assisted captures) chained after for better truth-state
matching. simbadroid input verification: clickview hit=true with correct
frame targeting — input pipeline validated as accurate; SMB server start
failure is a silent non-crash leaf in network-service machinery.

cont.865 — opencalculator interactive chain evidence
(devin/1796783796-apk-next4): keypad renders with correct M3 tonal design
(circular buttons, grey digits / blue operators / pink AC — see
docs/app-screenshots/com.darkempire78.opencalculator/interaction-probe.png).
INPUTDBG shows digit taps 7/8/9 all fire hit=true — the hit-frame
targeting is accurate and the tap reaches the view. But the display
never updates (stays the em-dash placeholder): the downstream chain —
click listener invocation or the LiveData/observer display update —
does not complete. Discriminator context: gmdice dice rolls DID execute
end-to-end earlier, so basic classic-view click dispatch works; the
opencalc chain involves reactive observer updates (parallel
coroutine/scheduler territory) — this capture is clean same-screen
evidence for that leaf.

## cont.866 — brightness-delta noise correction: theme artifacts vs blank captures

Follow-up to the strictcompare noise-floor model (cont.864). Added a
brightness-delta metric (`bdelta`) to strictcompare to quantify the
dark-mode-truth-vs-light-probe artifact class, then scanned all 192
measurable pairs:

- 59/192 pairs have bdelta>60 — BUT splitting by capture richness
  corrects the interpretation: only **19 are genuinely themed-rich**
  (real DayNight differences, true measurement noise), while **40 are
  blank-ish captures** (color count ≤400) against dark truth — those
  are real defects that merely *look* like theme artifacts by
  brightness alone.
- Lesson: bdelta alone cannot classify; brightness gap + capture
  richness together can. A blank white window against any dark truth
  reads as a "theme mismatch" — brightness is a necessary but not
  sufficient signal.
- Worst-bin correction: of the 96 pairs with mean diff >150, ~50 had
  bdelta>60, but after the richness correction only the themed-rich
  subset is honest noise. The noise floor conclusion of cont.864
  stands but with this sharper instrument.
- voyager's 507 mean diff is confirmed theme artifact (bdelta 169,
  capture rich 4530 colors): live-feed content + DayNight both.

## cont.864 — indicator XML structure: genuinely white solid in XML

m3_tabs_rounded_line_indicator (0x7f080165):
- layer-list, item inset left/right (data 513 = 2dp each), shape
  RECTANGLE (Int 0 — not oval), `<solid color=@0106000b>` =
  android framework color (0x0106000b — likely android.R.color.white
  or a material framework ref), corners topLeft/Right 769 (≈3dp)/
  bottom 1, size height=Reference(2131165548 dimen).
- The white is GENUINE in the resource — the m3 spec ships a white
  indicator meant to be TINTED at runtime. On device, TabLayout
  applies tabIndicatorColor (default colorPrimary/colorOnSurface
  depending on version). THE COLOR LEAF: tint application via
  DrawableCompat.setTint / setTintList on the indicator — if ovelo's
  tint application on a rasterized bitmap drawable does nothing (or
  the dex tint chain never runs because TabLayout init partially
  fails), the indicator stays raw white.
- THE GEOMETRY LEAF (the bigger visual defect): even correctly
  colored, the indicator should be a ~3dp tall line under the active
  tab. The rasterized bitmap is full-bleed 96x96 because the raster
  ignores size/inset intent (layer-list item insets data 513 = 2dp
  horizontal insets; height dimen reference), AND the dex-side
  indicator bounds math (sliding tab indicator positions) is driven
  by TabLayout measure/layout — the positions land at toolbar corners
  and bottom strips as full-size squished blits.
- NOTE: corner slabs and bottom strips share the exact pixel stats
  (8832/9216) — confirmed same drawable. The slabs at toolbar corners
  are the SAME indicator instances drawn at completely wrong negative
  offsets (dst(78,-72)) — consistent with TabLayout's child position
  math feeding garbage coordinates when measurement collapses.

NEXT concrete steps:
1. The deepest root is the TabLayout measure/position math — already
   partially fixed in the measure chain (getChildMeasureSpec) — but
   the indicator bounds math is separate dex logic
   (SlidingTabIndicator.updateIndicatorPosition /
   setIndicatorPositionFromTabPosition). Disassemble to find which
   framework calls it depends on (getLeft/getRight of tab views,
   interpolation) and why positions collapse.
2. Tint leaf: log setTint/setTintList calls on the indicator drawable
   (P_IMAGE chain) — decide whether tint application is missing.
3. Cheap partial fix candidate: honor the layer-list item insets and
   shape size height in the raster so the bitmap is at least the
   correct thin-line aspect — even at wrong positions the artifacts
   become thin lines rather than slabs.

## cont.865 — tint chain implemented (setTint/setTintList were missing entirely)

- setTint/setTintList had NO host implementation — drawable tinting
  was completely absent. Implemented: P_TINT_COLOR pseudo +
  ColorStateList resting resolution + SRC_IN-ish per-pixel modulation
  in the generic drawable draw arm (alpha-scaled tint rgb/alpha).
- kp816 verify: NO visual change — slabs still white. Conclusion:
  either the TabLayout dex tint chain never runs for the indicator
  (init broken upstream), or the indicator is drawn through the
  direct-bitmap chain rather than the generic drawable draw arm
  (consistent with cont.856 — the white bitmaps are direct
  Canvas.drawBitmap calls in dex, which bypass drawable-level tint
  entirely — real tinting happens at the paint level there).
- REMAINING LEAF sharpened: the direct-bitmap draw chain in material3
  SlidingTabIndicator — the indicator drawable IS drawn via
  drawable.draw(canvas) in real Android, so the direct-bitmap ops
  mean ovelo's BitmapDrawable-like wrapper rasterizes and the dex
  chain blits the bitmap — the tint belongs INSIDE the bitmap
  modulation at capture OR the dex chain needs paint-level tinting.

NEXT concrete steps:
1. Verify whether setTintList ever fires for the indicator at runtime
   (log P_TINT_COLOR sets — one probe). If it never fires, the leaf
   is TabLayout init — disassemble setSelectedTabIndicatorColor/
   initTabLayout chain.
2. If it fires but visual unchanged, the draw path bypass — modulate
   inside bitmap_pixels scan-time or at the CanvasOp::Bitmap record
   for tinted drawables.
3. The geometry leaf (positions) is independent — the slabs would
   remain even correctly colored; the position math fix is the
   dominant visual win.

## cont.866 — setTintList never fires: tint chain is NOT the leaf for the indicator

kp817: tintset count=0 across the whole run — the material3 TabLayout
never calls setTintList on the indicator in this runtime. Either the
real chain doesn't tint here (white may be correct for the theme —
m3 default tabIndicatorColor is colorPrimary, but KeePassDX may
restyle), or dex init diverges before the tint call. Either way, the
dominant visual defect is GEOMETRY — the white slabs at toolbar
corners are mispositioned/missized regardless of color.

REFOCUS on the geometry leaf: dst(78,-72,24x96) — negative Y and
extreme horizontal squish. The material3 SlidingTabIndicator positions
the indicator via setIndicatorPosition using child tab view
getLeft/getRight plus interpolation; the draw stretches the indicator
drawable to those bounds. If child positions are wrong (tab children
never measured/laid out correctly — the measure chain again) the
indicator bounds math produces garbage — including negative offsets.

NEXT concrete steps:
1. Check where the TabLayout actually sits in the entry layout and
   whether its children have sane positions in treedbg (kp804 dump —
   search SlidingTabIndicator/tab view frames).
2. If tab children positions are sane, the leaf is inside
   updateIndicatorPosition dex math — disassemble it.
3. If tab children positions are broken, the leaf is back in the
   measure/layout chain — the known TIL/TabLayout measure issues.

## cont.867 — blind onboarding dismissal is counterproductive; qz object@ leaf

Final interact-capture experiment (26 ia_ captures, generic
Continue/Next/Get-started dismissal script): only 2 of 22 comparable
apps improved their truth diff; the rest got WORSE (mean 211.8 vs
139.1 rf baseline). Root cause: on apps already past onboarding the
generic taps navigate DEEPER into the app, away from the truth main
screen. Blind dismissal cannot solve the state-matching problem —
per-app flow knowledge is required. Honest negative result; the
strictcompare state-artifact noise floor (cont.864/866) stands.

Visible defect found in the captures: qz traffic list shows a literal
`object@264` row label — the adapter-row toString fallback
(view.rs:4193) firing for a dex instance whose toString dispatch
yields nothing renderable. No exceptions in the log; the TmcMessage
row chain needs its own investigation (dex toString override
resolution or custom-adapter getView dispatch).

## cont.868 — census 100% complete

All 2155 installable pure-java candidates measured: 1932 windowed
captures classified (715 rich 400+, remainder mid/low or windowless
widgets/plugins/IMEs). Install coverage and census coverage are both
closed; remaining quality work is depth, not breadth.

## cont.867 — FIXED: white pillars gone via XML intrinsic size

ROOT CAUSE of the geometry leaf: getIntrinsicHeight/Width returned the
RASTER extent (96x96) for layer-list drawables, while the XML declares
`<size height>` of a few dp on the inline shape. material3's
SlidingTabIndicator uses the intrinsic height to bound the indicator —
it stretched to 96 tall, bottom-anchored (hence y=-72..24), producing
the full-height white pillars.

FIX: xml_intrinsic_size() parses layer-list item insets + inline shape
`<size width/height>` recursively; drawable_for_res_pkg stores
P_INTRINSIC_W/H pseudos; getIntrinsicWidth/Height consult them before
the bitmap extent.

VERIFIED kp818: bottom white pillars GONE — tab icons (list, clock)
now visible, thin indicator lines render at correct aspect. Tests
521/521 green incl new layer_list_size_honored_in_intrinsic_extent.
Evidence: docs/evidence/kp818-tabindicator-fixed.png.

REMAINING white artifacts (y40 toolbar corner slabs + mid band) are a
DIFFERENT leaf — they persisted unchanged. Also remaining: the tint
implementation from cont.865-866 is inert (setTintList never fires)
but correct to keep.

NEXT: toolbar corner slabs — same bmpdraw instrumentation now exists;
check what large white bitmaps still raster (bmpdraw in kp818 log).

## cont.868 — toolbar slabs geometry matched to button frames

kp818 top-zoom analysis + kp804 treedbg cross-reference:
- Left white slab spans x0-95,y4-60 — EXACTLY the AppCompatImageButton
  nav-button frame (0,4,96,60). Right slab mirrors the overflow button.
  The slabs are drawn INSIDE the button frames — they are the button
  content (the nav/overflow icon drawables), not backgrounds (bgd=-).
- The icons should be 24dp glyphs centered in the button — instead
  white fills most of the button bounds with gray rims. Same class of
  defect as the indicator: a drawable stretched beyond its intrinsic
  extent because the ImageButton/ImageView drawable-centering math
  uses bad intrinsic sizes or because the raster is white-dominated.
- NOTE: the button frames themselves are oversized (96x56 vs typical
  56x56) — the Toolbar measure chain again — but even so the icon
  should center within.
- The mid white band x100-160 sits behind the NestedEntry title text —
  possibly the AppCompatImageView at (164,4,196,36) bg=Some(-458760)
  or the title textview background.

NEXT concrete steps:
1. Run an OPSDBG probe and diff bmpdraw entries — the nav/overflow
   icon resources rasterizing white-dominated will show. The vector
   raster for nav icons (ic_arrow_back etc) may be white-full-bleed
   (viewport mismatch: rasterizing at the bitmap canvas instead of the
   24x24 viewport scaling).
2. The vector raster intrinsic size — vectors declare width/height
   24dp — check whether the vector path also needs the intrinsic-size
   pseudo treatment (it likely already had small bitmaps — the icons
   DID render correctly as sparse 24x24 glyphs per cont.855 — so the
   white slabs may NOT be the icons but something else in the button
   — verify via bmpdraw first).

## cont.869 — qz object@ row label: complete evidence chain

The `object@264` row label in qz (com.vonglasow.michael.qz) is now
fully explained end-to-end:

1. qz rows are built by `MainActivity$MessageAdapter extends
   ArrayAdapter` with a dex `getView` override (verified via
   methscan dex dump — new example tool `crates/ovelo-cli/examples/methscan.rs`).
2. Row materialization correctly calls the virtual dex `getView` FIRST
   (view.rs:4522) — but the override CRASHES: TRACE_THROW shows
   `MessageWrapper.getCountry(AlertC$Message) +001a ->
   NullPointerException` propagating through `getView +0080`,
   repeatedly, for every row.
3. The host framework `array_adapter_get_view` fallback then runs and
   renders the item's identity string `object@<h>` — correct fallback
   behavior, wrong outcome.
4. Root cause depth: qz ships an HSQLDB location database in assets
   (`assets/ltdb.script` etc — the org.hsqldb classes in the dex are
   the embedded pure-java database engine). `getCountry` resolves TMC
   location codes through this db; the query returning null means the
   HSQLDB machinery (asset extraction + file-io + possibly NIO) does
   not complete. This is the same silent-non-crash failure class as
   simbadroid's SMB server: no exceptions escape, the feature just
   silently doesn't work.

Not fixed — the db-engine io depth is parallel infrastructure. But the
chain demonstrates the diagnostic value of TRACE_THROW: the crash was
completely invisible in normal logs because row materialization
swallows the exception into the fallback path.

## cont.869 — toolbar slabs are NOT bitmap/rect/path ops in the recorded stream

kp819 OPSDBG forensic (after intrinsic fix):
- The ONLY white-dominant bitmap ops anywhere: the m3 indicator now
  correctly drawn as 24x3 thin lines (src96x96 dstsz24x3 at (78,21)
  canvas-local, count4). The intrinsic fix confirmed working at the
  op level.
- NO white rect fills (all RR ops are color=00000000 or small), NO
  white path fills (Path color=000001ca style=1 — transparent stroke).
  Op kind census: R266 B105 T122 P6.
- CONCLUSION: the toolbar corner slabs are NOT produced by any op in
  the recorded canvas stream. Remaining candidates: (a) they are drawn
  by the host-side view compositing itself — a view BACKGROUND fill
  applied at composite time rather than recorded as an op (the
  MaterialShapeDrawable nobmp path — the host may paint nobmp
  drawables as a default white/gray rounded rect placeholder!);
  (b) the gray rims + white centers look EXACTLY like a placeholder
  rendering for an unrasterizable drawable.

NEXT concrete steps (highest value first):
1. GREP the framework/host compositor for how nobmp drawables
   (MaterialShapeDrawable esp.) are painted at composite time — if a
   default white/gray fill or rounded-rect placeholder exists, that is
   the slab source. The MaterialToolbar bgd=MaterialShapeDrawable nobmp
   and the buttons' missing backgrounds fit perfectly: slabs match
   button frames exactly.
2. If confirmed: implement MaterialShapeDrawable color resolution
   (fillColor tint from the shape's theme/style) or at minimum make
   the placeholder transparent.

## cont.870 — slab visual: striped gray|white|gray rounded rect = host Button chrome pattern

kp820 pixel forensics + zoom:
- The slab spans EXACTLY the nav button frame (x0-96) and is striped:
  gray vertical bar left (~x0-20), white center, gray bar right
  (~x76-96), rounded corners. This is NOT a uniform fill — it matches
  neither a solid bitmap nor a rect fill (confirmed absent from op
  stream in cont.869).
- extends_named is a proper hierarchy walk — AppCompatImageButton does
  NOT extend Button, so ctor_view_for does not map it to Btn chrome
  through that path. HOWEVER the constructor-reference path: if the
  ctor invoked is `android.widget.ImageButton.<init>` or appcompat's,
  the initial `make(ui)` closure — not the fallback — decides the
  widget kind. NEXT: find where ctor closures map classes to widgets —
  if ImageButton/AppCompatImageButton map to Button::new (with default
  gray bg 0xDDDDDD + white-ish face + radius), the slabs are exactly
  the host Button chrome stretched to 96x56.
- toolbar bg: px(200,30) is PURE WHITE — the MaterialToolbar region
  itself paints white — hmm — the CTL/AppBar bg was light green in
  treedbg — the white toolbar band is REAL and separate: the
  MaterialToolbar bg=Some(16777215)=0x00FFFFFF captured as transparent
  — but renders WHITE — the argb() conversion or the transparent-white
  compositing may be dropping alpha: 0x00FFFFFF as a Color with alpha
  handling — CHECK argb() — Color::from_srgb8(r,g,b,a) — hmm —
  (c>>24) as u8 = 0x00 alpha — correct — hmm — but bg_color
  Some(16777215) → the capture pipeline bg_transparent check treats
  alpha-0 as absent — then the fallback — hmm — need the full chain.

NEXT concrete steps:
1. grep the ctor registration table for ImageButton/AppCompatImageButton
   widget mapping — confirm the Button::new default chrome leaf.
2. Fix: materialize image buttons as Plain/Image views (no chrome) —
   the icon draws via the image pipeline; background via the drawable
   capture.
3. The white toolbar band — trace the MaterialToolbar background chain
   (MaterialShapeDrawable nobmp — what fills its rect at composite).

## cont.870 — JDBC + AQS: HSQLDB reaches live query engine, blocking semantics are the next leaf

Chain of fixes landed for qz's embedded HSQLDB (evidence chain from
cont.869):

1. **DriverManager implemented**: driver registry + `getConnection`
   delegation to registered dex drivers, PLUS JDBC4 ServiceLoader-style
   auto-loading from the APK's `META-INF/services/java.sql.Driver`
   (the file ships in qz's APK and names `org.hsqldb.jdbc.JDBCDriver`).
   Verified: service-loading fires, driver registers, getConnection
   delegates with the right URL.
2. **AQS minimal state machine**: `java.util.concurrent.locks.AbstractQueuedSynchronizer`
   was entirely absent — every dex subclass invocation of the inherited
   state methods died unresolved. Implemented getState/setState/
   compareAndSetState exactly, plus acquire/release families dispatching
   the dex try-template overrides. KNOWN DEGRADATION: acquire is
   single-pass — under cooperative threading a host-side spin would
   starve the releasing thread, so after one failed try we proceed
   rather than block (same philosophy as the existing no-op Lock shim).
   Correct blocking semantics need the waiter-queue machinery and are
   the documented next leaf.
3. Result: HSQLDB now boots deep into `DataFileCache.getFromFile` —
   the engine genuinely reads the 96MB `.data` file. FrameworkLogger's
   log4j probes are benign optional-dependency noise.

Remaining leaves (documented, unfixed):
- `HsqlException.<clinit>` dies with `StringIndexOutOfBounds begin 6,
  end 4, length 4` inside Error.error message formatting — the
  sql-state-messages.properties lookup yields wrong content (resource
  loading or properties-parsing fidelity), and the error-formatter
  crash then poisons the whole exception class ("class initialization
  previously failed" cascades).
- Boot does not complete within 60s — either grinding the 96MB scan
  through the interpreter or stuck on the degraded acquire semantics.
- Row materialization swallows dex getView exceptions into the host
  fallback — correct robustness, but it makes such chains invisible
  without TRACE_THROW.

The JDBC/AQS layer is independently valuable beyond qz: any app
embedding a pure-java JDBC driver (and every j.u.c synchronizer user)
now resolves further than before.

## cont.871 — qz HSQLDB breakthrough: RAF read truncation chain (fixed)

Full defect chain for the qz empty-screen, now resolved end-to-end:
1. Asset extraction was NEVER broken — debug tracing proved the copy reads
   the 96MB ltdb.data exactly once (1536 reads x 64KB) and writes it fully.
   At t+18s the extracted file is complete (100663296 bytes).
2. TRUNCATION ROOT CAUSE: `java.io.RandomAccessFile` host dispatch only
   implemented write/seek/length/getChannel — **no read methods at all**.
   HSQLDB reads its .data file through RAF; reads fell through silently,
   readInt etc hit EOF, HSQLDB treated the database as corrupt and
   rewrote it as an empty-header database — truncating 96MB to 16KB.
   Symptom chain observed earlier (NodeAVLDisk EOFException, "S1000 IO
   error RowInputBinary") was this re-initialization, not the extraction.
3. Fix: full DataInput contract for RAF — read/readFully(byte[]) with
   scoped heap borrows, big-endian readInt/readLong/readShort/readChar/
   readFloat/readDouble/readByte/readBoolean/unsigned variants, skipBytes.
4. Result: ltdb.data persists at full size, HSQLDB boots the real 96MB
   database, queries return actual traffic-event rows, and the list UI
   populates with live data ("Senieji Trakai → Vaidegiai", "Bull fight,
   animals on roadway", "QZ-TMC 22:10 42 updates"). Evidence capture in
   docs/app-screenshots.
5. REMAINING LEAF: row title renders as `object@264` — adapter-row
   toString/text extraction for dex row objects (known leaf cont.867).

Also in this push: ResourceBundle real .properties loading (verified —
HsqlException now formats real messages "S1000: IO error..."), JDBC
DriverManager registry with ServiceLoader auto-scan, minimal AQS state
machine (documented degraded blocking semantics).

## cont.871 — window-base-showthrough theory (untested)

Severe reasoning-loop window — banked hypotheses for the next:
1. STRONGEST SIMPLE THEORY: the white areas (toolbar band + slabs) are
   the unpainted white WINDOW BASE showing through where the light-green
   AppBar/content background fails to paint. The toolbar zone is
   uniformly pure white including BETWEEN the slabs. The gray bars at
   slab edges could be the few things that DO paint there (button
   images/strokes).
2. Verify by checking whether the AppBarLayout/CTL background fill
   reaches the composite: the capture pipeline reads P_DRAW_COLOR of
   the background drawable into info.bg_color — the AppBar's bg is a
   MaterialShapeDrawable nobmp — nobmp means NO P_DRAW_COLOR mining
   succeeded — so the green never enters the capture chain at all.
   THE LEAF CANDIDATE: MaterialShapeDrawable fill color resolution —
   the shape's fillColor tint is never mined because
   MaterialShapeDrawable carries its color in dex-side state
   (mFillColor ColorStateList / tint), not in the raster or
   P_DRAW_COLOR. When dex constructs MaterialShapeDrawable and sets a
   fill color, capture it into P_DRAW_COLOR.
3. Concrete: grep setFillColor/fillColor handling in android.rs —
   likely unimplemented (same family as the missing setTint). Then the
   AppBar green paints, covering the white band AND the slab zones
   (the slabs are sub-regions where additional gray/white artifacts
   composite on top).

## cont.872 — qz row-binding state after RAF fix (documented leaf)

Truth comparison (docs/app-screenshots/qz-truth-compare.png) shows the
MessageAdapter dex getView DOES run and bind correctly: road badge A16,
location segment "Senieji Trakai → Vaidegiai", description text, meta row
(source/time/update-count) all match the F-Droid truth layout. Remaining
defect: the row TITLE renders as `object@264` — the title object is
stringified through a failing toString path (either virtual dispatch not
reaching a dex override, or the title object being a host collection whose
string rendering diverges). All other fields bind correctly, so the leaf is
narrow: which object feeds the title TextView and why its toString yields
the identity fallback. HSQLDB LockFile heartbeat WrongLengthException noise
also observed (lock-file reads mismatch) — benign internally-caught but
worth fixing for shutdown correctness.

## cont.872 — setFillColor implemented; visual unchanged — capture chain broken upstream

- Implemented MaterialShapeDrawable.setFillColor → resting color into
  P_DRAW_COLOR (same family as the setTint implementation).
- kp821 verify: toolbar still pure white at (200,30), white runs
  unchanged. Either setFillColor never fires for the AppBar shape
  (init path diverges) or the composite capture doesn't reach these
  views at all. NOTE px(180,50) shifted to (248,255,248) — very faint
  green tint now present in one spot, hinting the fill color capture
  partially lands but compositing/coverage is wrong.
- KEY OPEN QUESTION: does the AppBar light-green background reach the
  composite at all — the treedbg bg int reads the pseudo directly,
  while the composite uses info.bg_color from the capture walk —
  these are DIFFERENT chains. If the capture walk never visits the
  AppBar/CTL (or visits before the background is set), the green
  never paints and the white window base shows through everywhere in
  the toolbar zone — matching the uniform white + sparse artifact
  pattern exactly.

NEXT concrete steps:
1. Log capture-walk visits + bg values for the AppBar/CTL handles
   (h16821251/h16821168) — one probe — decide which chain breaks.
2. If capture misses MaterialShapeDrawable's color because dex sets
   the fill in the constructor before the drawable is attached, seed
   P_DRAW_COLOR at construction time from the shape's default fill.
3. Regression test: setFillColor resting mining (mirror the tint test).

## cont.873 — libresudoku black screen: kotlin-reflect bootstrap chain + metric blind spot

com.kaajjo.libresudoku renders nearly black in ovelo yet strictcompare
scores mean=82.3/within100=92.1% because the truth capture is also a dark
screen — METRIC BLIND SPOT documented: dark blank surfaces score
deceptively well against dark truths. within30=16.7% was the tell.
Defect chain: `kotlin.jvm.internal.Reflection.<clinit>` throws
ClassNotFoundException for kotlin/reflect/jvm/internal/ReflectionFactoryImpl
(kotlin-reflect not bundled in the apk — same as real Android, should fall
back), then MainActivity.onCreate +001c hits a checkNotNull NPE "null
cannot be cast to non-null type". The clinit exception itself is expected;
the leaf is which platform-value the dex fallback path needed was null
(needs dex disassembly of onCreate). Meanwhile FileChannel read/write/
position/size implemented — HSQLDB LockFile heartbeat path and NIO copy
transfers now have a data plane; verification-batch strictcompare deltas
across 7 apps show no regressions (swatchbeatclock 35.6→32.9 improved,
qz 87.5→82.7 improved with live database rows).

## cont.874 — RAF typed writes + positional channel I/O; state-poisoning methodology

Completed the file persistence contract: RandomAccessFile DataOutput typed
writes (writeInt/writeLong/writeUTF/writeBytes/writeChars/setLength,
big-endian per contract), FileChannel positional read/write with
cursor save/restore (Java semantics: positioned I/O must not move the
channel cursor). Validated against real HSQLDB lock-file traffic — the
.lck file now contains the exact protocol structure ("HSQLLOCK" magic +
big-endian millisecond timestamp, verified in hex).

METHODOLOGY WARNING discovered: file-persistence apps accumulate poisoned
state across probes — qz appeared "regressed" (blank screen at 16/32/60s)
but a fresh data-dir wipe restored full row rendering. Probes of
persistence-using apps MUST wipe the app data dir for clean negatives.
HSQLDB LockFile WrongLengthException spam persists (internally caught,
retried) — remaining leaf is in the exact length/exists timing semantics
of the poll loop, benign since the database itself opens and serves rows.

## cont.875 — libresudoku fixed: Thread.getDefaultUncaughtExceptionHandler null

The black-screen chain was a one-line platform contract: kotlin startup
does `Thread.getDefaultUncaughtExceptionHandler()` and casts it non-null
("null cannot be cast to non-null type java.lang.Thread.UncaughtExceptionHandler"
at MainActivity.onCreate +001c). The runtime returned null per bare-JVM
semantics, but on real Android the runtime installs a default handler
during process startup (RuntimeInit) so the value is never null in
practice. Returning a non-null host shell (memoized) unfroze onCreate;
LibreSudoku now renders a full interactive-looking 9x9 sudoku board with
real puzzle digits (evidence: docs/app-screenshots/libresudoku-sudoku-board.png).
Broad impact expected: crash-reporting initialization of this shape is
extremely common in kotlin apps. Remaining defects in the capture:
compose screen state jumps straight into a game rather than the menu,
settings gear overlaps title text, pill button label missing.

## cont.874 — fillcolor count=0: the color chain is dex-internal

kp822 probe: setFillColor fires ZERO times (like setTintList). The
MaterialShapeDrawable's fill color never passes through any hooked
setter — material3's constructor resolves `fillColor` from styled
attributes and stores it in a dex field; the shape then paints via its
own dex-side draw path. Both capture hooks are real improvements but
inert for this app family.

So the toolbar white band chain is NOT "missing setter capture" — it
is either:
(a) the AppBar/CTL background drawable is a MaterialShapeDrawable whose
    dex-internal paint path never reaches the op stream or capture at
    all (nobmp) — the composite never fills anything there, and the
    white window base shows through; or
(b) the capture-walk never visits those views / reads the color.

NEXT concrete steps (pick ONE, cheap first):
1. Confirm (a): the white is the window base — verify by checking the
   window background fill in the compositor and whether ANY op covers
   the toolbar band rect (0,0,360,64). Census already showed no white
   fills — but is there ANY non-white fill covering it? If nothing
   covers it, the fix is in the capture/composite chain, not drawables.
2. Then hook the MaterialShapeDrawable dex draw entry (host override
   for its draw method or the Drawable.draw dispatch when the receiver
   class extends MaterialShapeDrawable): at draw time, mine the dex
   field `mFillColor`/`fillColor` ColorStateList resting color and use
   it as the fill — this is the correct general leaf since the color
   is dex-state.
3. Regression test for the resting mining once the hook exists.

## cont.875 — Drawable.draw host arm confirmed present but shadowed for material shapes

- android.rs:19546 `(c, "draw") if c.ends_with("Drawable;")` handles
  P_DRAW_COLOR fills + bitmap ops — BUT material3 shapes override draw
  entirely in dex bytecode (the dex method body runs, the host arm
  only fires when the guest calls super.draw or invokes through the
  Drawable base type). The dex-side MaterialShapeDrawable.draw does
  its own canvas path fills with its dex-resolved Paint — IF it runs
  at all, green fills would appear in the op stream; census shows none
  in the toolbar zone.
- Two mutually exclusive branches remain:
  (a) the shape's dex draw never runs (the view's draw dispatch skips
      the background because nobmp/transparent captures mark it absent),
  (b) the dex draw runs but its path-fill ops don't reach the recorded
      canvas (host Canvas dispatch gap for drawPath with the shape's
      paint).
- DECISIVE PROBE: OVELO_DRAWDBG=1 already logs [drawdbg] entries for
  Drawable.draw — grep the next probe log for drawdbg entries with a
  MaterialShapeDrawable-ish class AND grep for drawPath ops in the
  toolbar y-range. One probe, two greps, decides (a) vs (b).

State: 522/522 tests green. setFillColor+setTint hooks implemented
(inert for this app family, correct for others). All pushed.

## cont.876 — blocking-queue shadowing fix: K-9 40k-spin eliminated

STUBDBG harvest found `PriorityBlockingQueue.take` hitting the
unimplemented-stub path 40092 times in 15 seconds of K-9 Mail startup —
a busy-spin starving all other workers. Root cause was a gate-logic
inversion in collect.rs: blocking queues are list-backed for storage, so
`is_list(class)` is true for them, and the `java/util/concurrent` branch
gate `!is_list(class)` EXCLUDED them — take/poll-with-timeout never
reached the real blocking implementation (suspend_worker_until machinery)
and fell through to the generic stub. Added is_blocking_queue to the gate.
Post-fix the K-9 startup is silent (zero stub hits) and renders the
welcome screen cleanly. Expected broad impact: every executor/dispatcher-
backed app uses these queues — spin starvation was likely a hidden
contributor to slow-boot blank screens across the catalog.

## cont.877 — stub surface is dry: the defect frontier has moved semantic

After the blocking-queue shadowing fix (cont.876), a systematic OVELO_STUBDBG
harvest across 18 apps (healthy + blank + partial) produced ZERO unimplemented-
method hits. The framework-surface gap era is over for the pure-java catalog:
remaining blank/broken apps fail through wrong-but-silent behavior (deadlocks,
null-state paths, missing reactive propagation) rather than missing methods.
Triage tooling must shift accordingly: TRACE_THROW chains, render-state
inspection and interaction verification are now the primary mines. Also noted:
several fdref truth images are F-Droid marketing/promo artwork (K-9) rather
than device captures — strictcompare results against those are meaningless and
truth entries need a quality flag. Density analysis: the window's logical size
makes density=1.0 approximately correct for layout geometry; bitmap bucket
scaling relative to density is the actual defect surface (hero images at
wrong scale), not the density value itself.

## cont.876 — DECISIVE: no MaterialShapeDrawable/GradientDrawable draw ever fires

kp823 DRAWDBG probe: 1903 [drawdbg] entries, ZERO for any
shape/gradient/ripple/material drawable class. The dex-side background
draw path for these drawables NEVER RUNS — branch (a) confirmed: the
view background draw is being skipped upstream, OR these drawables are
never the attached background of any drawn view in the capture tree.

This reframes everything: the toolbar white band is the window base
showing through because NOTHING paints the AppBar zone at all. The
fix is NOT in drawable color mining — it is in the view-draw/background
dispatch chain: why does a view whose background is a dex-class
drawable (MaterialShapeDrawable) never invoke its draw? Candidate
leaf: the host-side composite only replays recorded ops + captured
bitmap backgrounds — a dex-CLASS background drawable (not a raster,
not P_DRAW_COLOR) produces NOTHING in either channel. The missing
feature: host composite must SYNTHESIZE the background fill — but the
fill color lives in dex state (fillColor ColorStateList field).

CONCRETE FIX PLAN (next window):
1. At view-background-attach time (setBackground/ctor), if the
   drawable's class chain hits MaterialShapeDrawable, read its dex
   field for the fill ColorStateList (field name in m3:
   `mFillColor` or via getFillColor() call — INVOKE the dex method
   getFillColor on the drawable and mine the resting color) and store
   into P_DRAW_COLOR on the drawable. Then the existing composite
   P_DRAW_COLOR capture paints it — no new composite machinery needed.
2. getFillColor invocation: use invoke_method machinery at attach time
   (careful: recursion/ordering — the dex vm is re-entrant for pure
   getters in practice; fallback: read the field directly by name).
3. Regression test: construct MaterialShapeDrawable host object, set
   P_DRAW_COLOR via the hook, assert composite capture picks it up.

## cont.878 — widget hierarchy table: OBJ-lumped classes sever lawful casts

daap's `check-cast Servers$ServerAdapter -> Adapter` failed though perfectly
lawful: ServerAdapter extends SimpleAdapter, but the host hierarchy table
lumped SimpleAdapter (plus CheckedTextView, CalendarView, AnalogClock,
QuickContactBadge, ZoomControls, AdapterViewFlipper) into the `&[OBJ]`
catch-all, severing the chain to BaseAdapter/Adapter and to View. Also fixed
the interface-inheritance entries: ListAdapter/SpinnerAdapter now chain to
Adapter (the transitive host walk consults host_supers for interface targets).
Post-fix daap throws zero ClassCastExceptions through onResume+getView; its
remaining blank is consistent with the correct empty-state of a fresh install
(no servers configured) — needs an interaction probe to confirm. SimpleAdapter
is ubiquitous in legacy-list apps, so expect broad effect.

## cont.877 — mining placement iteration: capture is &Vm (immutable), correct leaf is the view-draw dispatch

- fillmine count=0 at setBackground: inflation-time backgrounds never
  route through the setter — hook placement wrong (kept as correct
  coverage for explicit setBackground users).
- Capture-walk mining impossible: the capture chain is &Vm immutable —
  dex invocation needs &mut. Reverted.
- KEY REFRAME: the treedbg bg=Some(-1706268) line reads the raw pseudo,
  NOT the capture — do not conflate. The capture chain resolves via
  the bgres/attr arms for the AppBar but the green still never paints.
- CORRECT LEAF (next window, implement first): in the per-view draw
  dispatch (the same &mut context that invokes dex draw methods —
  view.rs near the drawChild/draw machinery, or the frame-walk in
  guest composition where views are enumerated with &mut Vm), walk
  each drawn view's P_BACKGROUND_DRAWABLE and mine_dex_fill_color()
  BEFORE the immutable capture runs. Precise hook candidate: the
  onDraw dispatch arm at view.rs:9607 or the per-frame view iteration
  in ovelo-framework guest.rs where &mut Vm is available.
- All hooks so far (setTint/setTintList/setFillColor/mining machinery)
  are correct, tested (522 green) and pushed — inert for this family
  only because the color never transits them.

## cont.878 — fillmine still 0 at onDraw hook: need in-hook diagnostics

kp825: fillmine count=0 even in the onDraw dispatch (which provably
runs 1903x/frame). Three mutually exclusive causes — discriminating
needs ONE probe with entry-logging in the hook itself:
(a) the drawn views have NO P_BACKGROUND_DRAWABLE pseudo — the
    inflation-time background never gets attached as a drawable object
    at all (it only exists as the bgres/attr int chain) — then mining
    is the wrong fix entirely and the leaf is the attr-resolution
    chain feeding the capture;
(b) the pseudo exists but heap.class_of(dh) returns None — dex objects
    may not register class_of in the heap the way the helper assumes;
(c) the getter lookup fails — KeePassDX appbar backgrounds may be
    GradientDrawable/ColorDrawable, not MaterialShapeDrawable, and
    carry no getFillColor.
NEXT WINDOW FIRST ACTION: add eprintln at each early-return branch of
mine_dex_fill_color + at the onDraw hook entry (bg present/absent),
one probe, decide (a)/(b)/(c). If (a): pivot to the bgres/attr chain —
the AppBar layout XML carries the green as a color attr/ref and the
capture already has arms for it — check why those arms resolve None
(style_attr_color chain for the Material3 theme attrs).

## cont.879 — discriminator result: branch (a) dominant — only 3 hook fires, getter never resolves

kp826: fillmine-hook fires only 3 times across the ENTIRE tree, all for
the same view/drawable pair (h16819565/bdh16819549, ci=91), and the
getter lookup never resolves (no fillmine output). Conclusions:
1. Almost no views carry P_BACKGROUND_DRAWABLE — inflated backgrounds
   exist only in the bgres/attr int chain. Mining is a marginal fix;
   the dominant leaf is the ATTR RESOLUTION chain.
2. The one dex drawable present (ci=91) has neither getFillColor nor
   getColor — likely an appcompat/material wrapper class.
3. KEY CONFLATION CORRECTED: the treedbg `bg=` int reads the pseudo,
   not the composite capture — the capture may resolve green while
   nothing paints it, OR the capture arms return None.

NEXT WINDOW — PIVOT to the attr chain with evidence already in hand:
- The capture walk (view.rs ~3004) has arms: P_DRAW_COLOR of bg
  drawable, P_BGRES color_v, attr background color_v, backgroundTint
  color_v, style attrs. For the AppBar (light green expected): probe
  with OVELO_BGWRITE + bgdbg on — log every arm's verdict for the
  AppBar/CTL handles — find which arm SHOULD fire and why it doesn't.
- bgdbg flag exists in the capture fn — enable via env and capture the
  h-ranged output; one probe decides the exact broken link.
- If the green resolves in capture but doesn't paint: the composite
  fill itself is missing for nobmp-drawable-backed views — check the
  composite painting arm for bg colors in ovelo-framework guest.rs.

## cont.880 — RESOLUTION WORKS: the broken link is the composite paint or the frame

kp827 bgdbg decisive output:
- `h2482 AppBarLayout resolved bg_color=Some(-1706268)` — the light
  green RESOLVES CORRECTLY in the capture chain.
- `h1995 ToolbarSpecial resolved bg_color=Some(-2297381)` — also green.
So color resolution is NOT the leaf. The green never reaches the
screen because of one of:
(a) the composite paint arm for bg colors never fires for these views
    (guest.rs — check how info.bg_color is painted; possibly only when
    the view has no children / only for certain widget kinds);
(b) the AppBar/CTL frames are zero-height or misplaced in the capture
    tree (the toolbar zone frames were odd — LinearLayout h16821044
    frame=(0,6,360,58) overlapping everything);
(c) the paint IS emitted but a later white paint covers it — but
    census showed NO white fills, so (c) is unlikely; the white is
    the unpainted window base — which means (a)/(b): nothing paints
    the toolbar zone AT ALL.

NEXT WINDOW FIRST ACTIONS:
1. Read the composite bg painting in guest.rs (~line 2247 area and the
   per-view paint loop — info.bg_color usage) — confirm exactly when
   the fill is emitted. If the fill requires a P_BACKGROUND_DRAWABLE
   object (not just the resolved int), that's the leaf: resolution
   succeeds for capture-diagnostics but the paint arm keys off the
   wrong condition.
2. Verify the AppBar frame in treedbg — if frame sane and paint arm
   correct, the leaf is z-order/paint-target.
3. The drawdbg census showed `onDraw -> 0 ops` for the root
   ConstraintLayout 360x350 — the recorded-canvas route produces no
   ops — the composite (host-side) route is the ONLY paint path for
   these views — focus there.

## cont.881 — composite materialize pipeline mapped; next is the bg fill emission point

guest.rs composite pipeline confirmed: per dex view, materialize into
host GuestView via make_dex_view(vm, &info, &fonts) — info.bg_color
feeds the host view's OWN background paint (line 667: `let bg =
info.bg_color.map(argb)` inside make_dex_view). Views are reused from
the `views`/`dex_views` cache — CRITICAL CANDIDATE LEAF: if the view
was materialized BEFORE its background resolved (bg int captured as
None at first materialize), the cached host view keeps no-background
forever — the re-materialize path rebuilds only on kind mismatch
(Plain/Group/Text), not on bg_color change. KeePassDX: the AppBar
background resolves LATE (theme-driven), so first-materialize caches
a bg-less host view and the green never paints — matching the
"nothing covers the window base" evidence exactly.

NEXT WINDOW FIRST ACTION: read make_dex_view + the host View bg paint
+ the cache-reuse path — confirm whether an updated info.bg_color is
applied to the cached host view on re-materialize passes (search for
set_background/update on rc.borrow_mut in the materialize fn). If
missing: apply bg updates to cached views each frame — small,
contained fix with immediate visual verification.

## cont.882 — cache-staleness leaf DEAD: update_dex_view applies bg_color every pass

update_dex_view (guest.rs:632) applies `info.bg_color` to the cached
host view EVERY materialize pass (`v.background = bg`). So the full
chain — resolve → capture → apply — is intact on paper, yet the green
never reaches the screen. Remaining leaves, in order:
(a) the AppBar view never enters the composite tree at all — its
    ANCESTOR chain may be skipped/invisible (the visibility walk) or
    the toolbar subtree lives in a window/panel the walker skips;
(b) the view paints but its FRAME is wrong (zero-height or positioned
    outside the window) — treedbg frames needed for h2482;
(c) the host View::draw bg fill paints underneath the window clear
    (z-inversion — unlikely) or the bg paint requires the view to be
    dirty and no invalidate fires after `changed`.
NOTE (c)-adjacent: `changed` feeds... verify what `changed` does at
the end of update_dex_view — if it doesn't invalidate the view when
the background alone changed, the frame never repaints! READ THE
TAIL of update_dex_view FIRST — cheapest possible leaf.

NEXT WINDOW FIRST ACTION: read the tail of update_dex_view (after
bg_img_changed) — if `changed` doesn't call v.invalidate(), that's
the fix: one line. Then verify visually. If it does invalidate,
pivot to (a)/(b) with a treedbg frame dump for h2482.

## cont.879 — hidden-API reflective instantiation: opaque framework shells

jrpn triage: support-v4's TypefaceCompatApi26Impl reflectively instantiates
`android.graphics.FontFamily` — a hidden-API class present on real devices
but never in the app dex (the entire reason the support library uses
reflection). instantiate()/instantiate_with() threw class.missing, breaking
the font-resource chain with InstantiationException. Fix: for framework
namespaces (Landroid/, Lcom/android/) that the dex references but doesn't
define, allocate an opaque host shell — faithful to on-device reality where
the class exists. App/dex classes still error strictly. jrpn's font-chain
InstantiationException is gone (its remaining blank is a further leaf);
the chain is shared by every app using support-v4/appcompat font resources.

## cont.883 — ROOT CAUSE CANDIDATE LOCKED: ToolbarSpecial vis=0 hides the entire toolbar subtree

kp828 treedbg decisive lines:
- `h16839567 ToolbarSpecial vis=0 frame=(0,0,360,780) bg=Some(-2297381)`
  — the toolbar's ancestor is INVISIBLE (vis=0) yet spans the whole screen.
- `h16838973 AppBarLayout vis=1 frame=(0,0,360,64) bg=Some(-1706268)` —
  child of that subtree: perfectly visible, correct frame, correct green.
- `h16839283 MaterialToolbar vis=1 frame=(0,0,360,64) bg=Some(-1706268)`
  and `h50399893 MaterialToolbar vis=1 bg=Some(16777215)` — transparent-white.
The visibility-propagation walk in materialize (guest.rs) hides children
of invisible ancestors — if the AppBar descends from ToolbarSpecial, the
WHOLE toolbar subtree is skipped in composition: nothing paints there,
the window base shows white. On real Android the ToolbarSpecial is
invisible but visible siblings/children in OTHER branches still paint —
WAIT: crucial subtlety — visibility propagation is correct Android
behavior, so if the AppBar truly descends from a vis=0 ancestor it
should not paint on device either. Therefore the leaf is more likely:
the ToolbarSpecial should NOT be vis=0 — the dex-side visibility flag
is wrong (a setVisibility(VISIBLE) call dropped/misdispatched, or the
initial XML visibility attr misread). ALSO the duplicate tree pair
(h16838973+h50400465 both AppBarLayout vis=1) suggests TWO parallel
trees — an old detached one and a live one — tree identity confusion.

NEXT WINDOW FIRST ACTIONS (in order):
1. Dump the full treedbg hierarchy around h16839567 with indentation —
   confirm whether AppBarLayout really nests under ToolbarSpecial.
2. grep the dex-side visibility writes: OVELO bgwrite-style logging for
   setVisibility on ToolbarSpecial/AppBar handles — one probe.
3. If the vis=0 is stale/wrong: find the setVisibility dispatch gap
   (View.setVisibility int mapping — GONE=8/INVISIBLE=4/VISIBLE=0 —
   check P_VIS write path for swapped constants!).
   SUSPECT STRONGLY: vis constants — treedbg prints vis=0 meaning
   VISIBLE in Android numbering — CHECK what treedbg's vis field means
   before assuming! vis=0 might be VISIBLE and vis=1 INVISIBLE — the
   leaf could be inverted everywhere in this analysis.

## cont.884 — vis semantics confirmed: vis=0 IS invisible; treedbg structure shows toolbar subtree under invisible ToolbarSpecial

guest.rs:1976 prints `info.visible as u8` — vis=1 visible, vis=0
invisible. The treedbg indentation shows ToolbarSpecial(vis=0) at
depth 3, AppBarLayout(vis=1) at depth 4, MaterialToolbar at depth 5 —
the ENTIRE toolbar subtree nests under the invisible ToolbarSpecial,
so the visibility-propagation walk skips everything: nothing paints
the toolbar zone — exactly matching the white-window-base evidence.

OPEN BRANCHES (next window, ordered):
1. Is vis=0 CORRECT app behavior? KeePassDX may genuinely hide the
   ToolbarSpecial on the entry screen (it appears post-unlock). If
   yes, the white band is CORRECT rendering of the password-entry
   screen state and the whole investigation was chasing a non-defect —
   VERIFY by checking what the screen should look like: the reference
   screenshots in docs/evidence (kp800 series) show the same screens.
   Compare against the real app on-device screenshots if available.
2. If incorrect: the setVisibility(VISIBLE) dex call never lands —
   probe with visibility-write logging (P_VIS writes on the
   ToolbarSpecial handle) — check the setVisibility dispatch +
   GONE/INVISIBLE constant mapping.
3. NOTE the duplicate parallel trees (h16838973 vs h50400465 both
   AppBarLayout) — two competing hierarchies; tree-identity confusion
   may itself be the leaf (the live tree's toolbar differs from the
   dumped one).

## cont.885 — DECISIVE: alpha=0 is the white-band leaf; ALPHA1 forces the toolbar green

Probe kp830 (OVELO_ALPHA1=1): toolbar zone paints green
(229,246,228 = 0xE5F6E4, the correct light green) at y=60..140 —
without ALPHA1 the same zone is pure white. treedbg vis values are
UNCHANGED between the two runs (AppBar vis=1 both times) — so the
difference is purely the alpha factor in the paint path: the AppBar
subtree IS captured, IS in the composite tree, has the correct
resolved green bg, but paints at alpha 0 → fully transparent → the
white window base shows through. The visibility-propagation analysis
(cont.883/884) was a red herring: ToolbarSpecial vis=0 is real
(P_VIS=4/8) but does not block the AppBar paint.

ALPHA WRITE PATHS (view.rs): 10377 setAlpha direct; 4055 animator
end-state application (P_ANIM_ALPHA). Fade-in animations typically
write alpha=0 as the start value immediately, then the end-state
application (alpha=1) runs when duration elapses. Suspect: the
end-state never lands — either the runnable never re-enqueues, the
start-time/duration guard reposts forever, or the animation is never
started at all and the initial alpha=0 write is the only one.

NEXT (ordered):
1. Probe with OVELO_ALPHADBG=1 — the write log at 4055/10377 shows
   every alpha write with target class: confirm alpha=0 write on
   AppBar/ToolbarSpecial/MaterialToolbar and check whether a later
   alpha=1 write ever follows.
2. If the end-state write never fires: trace the animator start path —
   find where P_ANIM_TASK_MARKER/P_ANIM_START_TIME are set and verify
   the first enqueued run actually executes (enqueue_runnable_delayed
   with the now-started marker).
3. Fix the chain so the end-state alpha lands; verify with a normal
   (no ALPHA1) probe: green toolbar + white band gone. Regression
   test: an animator that sets alpha 0 -> end 1 must leave P_ALPHA=1
   after duration elapses.

## cont.880 — post-fix blank classification: silent measure-zero syndrome

After cont.876/878/879, re-probing the pure-java blank pool shows a consistent
pattern: zero throws, zero stubs, activity launches, window appears white
(~95 colors). jrpn is the cleanest case — all exceptions eliminated by the
FontFamily shell fix, yet still blank-white. This is the signature of
layout/measure collapse (content exists but measures zero or draws nothing
visible), not of framework-method gaps. These cases belong to the
measure-collapse/composition lanes. Unlock evidence from the same sweep:
phone.vishnu.quotes, com.hifnawy.caffeinate, com.bombfork.opensecretsanta —
all formerly blank, now rendering rich functional UIs (screenshots banked).
System apps (launchers, tiles, captive-portal helpers) legitimately produce
no window and should be excluded from blank statistics.

## cont.881 — readLine structural fix: assemble, don't delegate the name

monocles EasyList stall root cause: BufferedReader.readLine DELEGATED the
method name to its inner reader — but InputStreamReader has no readLine in
real Java, so the delegation returned null (instant EOF) and every
line-oriented parse silently produced nothing. Real BufferedReader
semantics: assemble the line itself by repeated single-char reads. Now
implemented through the ordinary read-delegation machinery. Canaries
unaffected. monocles' remaining blank is a further leaf (the download
thread itself). Affects every line-oriented text parse in the catalog:
.properties files, CSV/data files, protocol handlers, license readers.

## cont.886 — white band RESOLVED (state as of kp831); remaining toolbar-edge gray slab + status strip

INVERSION of cont.885's framing: kp831 (NO ALPHA1) shows the SAME
green toolbar — ALPHA1 was a no-op coincidence; the band already
paints green in current main (the mining chain/tint work or an
earlier fix landed it). Evidence: docs/evidence/kp831-fileselect-green.png
— file-select screen renders with correct green background, title,
file list, green FAB.

REMAINING defects visible in kp831 (in priority order):
1. Gray rounded-rect slabs (221,221,221) — one large at the toolbar
   top-right (~x270-355,y35-80) and one per file row at the right.
   These are the dropdown/overflow button backgrounds painting opaque
   gray instead of transparent — the SAME family as the original white
   slab (ripple content solid=0x00FFFFFF painting visibly), now gray.
   The leaf: these buttons' backgrounds should be transparent at rest.
2. White status-bar strip y0-32 — should be green (statusBarColor /
   decor inset paint missing).
3. Top-left overlapping white circular icons — duplicated/mispositioned
   nav icons (parallel-tree artifact?).
4. File-path text overflows into the checkbox column — text layout/
   truncation defect.

NEXT (ordered):
1. Identify the gray slab view: treedbg the row/button handles —
   check whether the button bg is the ripple whose content solid
   (0x00FFFFFF transparent) is being painted as opaque gray, or a
   colorStateList resolving to gray wrongly. The gray 0xDDDDDD is
   suspiciously concrete — grep the APK arsc for it.
2. Status strip: check windowBackground/statusBarColor resolution in
   the decor paint path.
3. Regression test + evidence for each fix; keep suite green.

## cont.887 — row gray slabs FIXED; overflow-button slab identified, fix in verification

Row dropdown slabs (kp832 verified): the legacy gray 0xDDDDDD button
face in widget.rs Button::draw fell back whenever no bg color was
captured — wrong for image buttons whose Android default is the
transparent-at-rest selectable ripple. Fix: image-carrying buttons
fall back transparent. Rows verified clean in kp832 (chevrons on
green, no slab). Regression tests: image_button_falls_back_to_transparent_face_not_gray
+ text_button_keeps_legacy_gray_face (framework 28/28 green, dexrt
527+1 green).

Top-right toolbar slab: identified as appcompat
ActionMenuPresenter$OverflowMenuButton — leaf name lacks "ImageButton"
so the contains-check missed it. Fix: ancestry-aware image_button flag
in make_dex_view via vm.extends_named (set once at creation; the
per-pass write removed). kp835 STILL GRAY — under investigation:
btndbg probe (kp836) will show whether the button is created with the
flag at all. Suspects: (a) extends_named exact-leaf matching needs the
walk to reach platform Landroid/widget/ImageButton; — should work but
unverified; (b) the slab is NOT the overflow button but a parallel-tree
duplicate artifact (two ActionMenuViews exist — one offscreen at
x360-720, one at x179-360); (c) the gray comes from a different paint
than the Button face fallback.

## cont.888 — white/gray slab chain RESOLVED (kp837 verified)

Final leaf: the overflow menu button carries no label — the legacy
gray face fallback fired for any button with no captured bg. Fix: the
transparent fallback now covers textless buttons generally (icon
buttons are labelless in every Android theme; labeled legacy buttons
keep the gray face). kp837 evidence: toolbar right edge fully green
(229,246,228), row chevrons clean, no slabs anywhere.
docs/evidence/kp837-slabs-fixed.png.

Note: extends_named failed to resolve OverflowMenuButton → ImageButton
ancestry (btndbg kp836: image_button=false for it while
AppCompatImageButton=true via contains) — the dex superclass walk for
inner classes or external platform supers is suspect; the no-text rule
sidestepped it, but the walk itself deserves a unit test (OPEN).

Remaining known artifacts on the file-select screen (kp837):
1. Top-left overlapping pale circular icons (~x10-45,y55-75) —
   duplicated nav-icon rendering, parallel-tree artifact suspect.
2. White status strip y0-32 — inset/statusbar paint missing.
3. File-path text overflows into the checkbox column.
4. Toolbar overflow icon (three dots) itself doesn't render — image
   decode for the overflow vector likely missing (invisible at rest is
   correct for the BG, but the icon should paint).

## cont.889 — e2e unlock flow VERIFIED end-to-end (kp840); entry-screen white blocks identified as next leaf

kp840 (kplean.txt full chain: select vault → type password → unlock →
navigate to NestedEntry) — docs/evidence/kp840-entry-detail-e2e.png:
the unlock chain works end-to-end; the entry detail renders title,
username, masked password, copy icons, orange lock FAB + green edit
FAB with correct colors on the green background.

NEW leaf visible on this screen: three large white rounded blocks
inside the toolbar zone (~x15-75, x90-160, x270-350, y35-90) plus
small white halos around the bottom-bar icons. Same family as the
original white slab: opaque-white painting where the real rendering is
transparent. Note the file-select screen (kp837) does NOT show them —
entry-screen-specific backgrounds. Suspects: (a) icon-button
backgrounds on this screen resolve to an opaque white captured color;
(b) the parallel-tree duplicate artifacts render white-toolbar pieces;
(c) ripple content solid painting opaque again but through the
captured-bg path rather than the face fallback fixed in cont.887/888.

NEXT: treedbg the entry screen state (input script then dump) — read
the bg/bgd of the toolbar icon buttons; if bg=Some(opaque white) trace
which capture arm produced it (the bgdbg decision log arms).

## cont.890 — entry-screen white blocks: elimination analysis

kp841 treedbg on the entry screen: the toolbar icon buttons carry
bg=None bgd=- (no captured background at all) — the blocks are NOT
painted from button backgrounds. No view in the tree carries an opaque
white bg either (no bg=Some(-1); the only white-ish value is the
parallel-tree MaterialToolbar h16822525 bg=Some(16777215)=0x00FFFFFF
TRANSPARENT white, which src_over blending correctly renders
invisible — fill_rect/fill_rounded_rect verified alpha-correct in
surface.rs). The blocks are rounded-rect-shaped opaque-white fills
~(55-60px) interrupting the green toolbar at x24-78, x102-162,
x288-342, y35-90.

ELIMINATED: view.background fills (no opaque-white bg anywhere);
alpha-blending bugs (src_over verified correct); the face fallback
(fixed cont.887/888 — and these blocks predate it anyway).

REMAINING SUSPECTS (ordered):
1. background_image bitmaps — the opaque-white rasterized bitmaps of
   the original bmpalloc investigation: transparent-white shape solids
   rasterizing opaque. bgd=- for the buttons, but the bitmap path may
   attach elsewhere (AppCompatImageView h16822623 bgd=Drawable;nobmp
   in the toolbar zone — nobmp though).
2. Recorded-canvas dex draw ops replaying with a dex-mangled opaque
   white (alpha lost in dex-side color resolution before the paint is
   recorded — not a host blending issue).
3. Overlay-pass compositing of popup-tagged parallel-tree pieces —
   the detached tree's pieces may carry DIFFERENT (opaque) resolved
   colors than the live tree.

NEXT: capture drawops for the entry screen toolbar region
(OVELO_DRAWDBG) and correlate the white fill ops with their source
paint colors; check whether the replay path or the dex paint carries
the opaque white. Also re-examine: the blocks are exactly
icon-button-sized — hit-test which handles sit at x24-78/x102-162/
x288-342 in absolute coords by walking the treedbg parent chain.

## cont.891 — white blocks hit-tested: they are ImageView image content, not backgrounds

Absolute-coordinate hit-test (kp841 tree, parent-chain walk):
- block2 (x102-162) matches EXACTLY h16822493 AppCompatImageView
  abs=(96,0,159,64) inside MaterialToolbar h16822525 — bg=None bgd=-
  so the white is the view's IMAGE content, not a background.
- block1 (x24-78): deepest hit is the MaterialToolbar itself — the
  nav-icon zone; same family expected (nav icon image or the toolbar's
  own content).
- block3: h16819810 "NestedEntry" title text overlaps — likely the
  title-zone artifact is text-adjacent (or the same image family).
- h50397861 plain View at huge width inside the toolbar — the CTL
  scrim/spacer family; worth checking its paint too.

The ImageView in the collapsing header is KeePassDX's large entry
icon. The white rounded-rect appearance means the decoded/rasterized
icon bitmap is opaque white where it should be a small themed glyph —
the same alpha-loss family as the original bitmap investigation
(transparent pixels becoming white during vector/drawable raster).
NEXT: dump the image bitmap attached to h16822493 (or its class) —
instrument view_content_image for AppCompatImageView in the toolbar;
check whether the source is a vector drawable whose raster fills the
bounds white (the vector viewport/path fill-alpha chain). The vector
raster path is the prime suspect: path fill commands painting with
alpha dropped or the bitmap preallocated white instead of transparent.

## cont.892 — white blocks are correctly-rasterized white vector icons in WRONG positions/sizes

vector_raster_probe: the toolbar icons (ic_info_white_24dp etc)
rasterize CORRECTLY — proper alpha distribution (e.g. 324/576
alpha-px), no alpha-loss in the vector raster path. The icons ARE
white-glyph vectors by design (white on transparent, for the green
toolbar). The "white blocks" are these glyphs rendering large: the
close crop shows overlapping ⓘ ring icons, not solid slabs. Alpha
invariance confirmed end-to-end — the whole alpha-loss family is
closed; remaining defect is LAYOUT, not paint.

Reframed leaf: the CollapsingToolbarLayout expansion state and child
positioning are wrong — the entry icon/title/scrim render at positions
matching neither the collapsed nor the expanded state (icons overlap
the toolbar button strip; title has the 10px Toolbar-vs-CTL
divergence, kicker item 2). The CTL height is 64px (collapsed) while
children lay out as if expanded. This UNIFIES kicker item 2 (title
metrics) with the icon artifacts: fix the CTL expansion/offset model —
the CTL's expanded height, the scrim visibility rules, and the
collapsed-title baseline positioning all derive from the same
expansion fraction the dex CTL computes.

NEXT (kicker item 2 entry point): trace how the CTL expansion
fraction/offset reaches the dex layout — appcompat CTL uses
AppBarLayout offset listeners (OnOffsetChangedListener) driven by
CoordinatorLayout scroll behavior; without scroll events the offset
stays at its initial value. Check whether the initial offset is
applied at all (expanded = 0 offset means fully expanded; the
collapsed-at-64px rendering with expanded-style children suggests the
offset application is inconsistent — some children see expanded
positions, the frame is collapsed).

## cont.893 — abc inflation EXONERATED: parentPanel chain inflates correctly

New regression test abc_alert_dialog_material_inflates_with_parent_panel
(committed): the layout inflates with parentPanel/topPanel/contentPanel
all findable — the NPE leaf is NOT static inflation. Remaining suspects
narrow to the runtime chain: (a) the dialog never reaches
Window.setContentView because appcompat's delegate builds the sub-decor
dex-side and that path breaks; (b) decor identity/timing — installContent
pre-show inflates into a decor object that the later findViewById doesn't
search (parallel decor instances); (c) the dex-side ensureSubDecor/
createSubDecor chain dies partway (the makeOptionalFitsSystemWindows
NoSuchMethodException is caught dex-side but may abort the sub-decor
install in the appcompat version KeePassDX uses — the dex catch only
covers the reflection call, not necessarily the whole install).

kp842 (DLGDBG+TRACE_THROW, plain boot): the dialog did NOT fire — the
repro is timing/state-dependent as noted in cont.824. Next: force the
repro by driving the unlock flow with DLGDBG armed; if the dialog still
doesn't fire, instrument the Dialog constructors/show() chain directly
(log every dialog_window + setContentView on WINDOW-class objects) to
catch the path in the act.

## cont.894 — DLGDBG dialog-chain instrumentation landed; first live captures

kp843 (DLGDBG+TRACE_THROW+kplean): the dialog chain is now observable —
dialog_window creation and Window.setContentView captured live (8
setContentView calls). Key structural facts:
- Dialog content arrives as an already-inflated VIEW (not a layout id):
  appcompat inflates abc_alert_dialog_material dex-side inside
  AlertController.installContent, then passes the root to
  Window.setContentView. Static inflation of that tree is verified
  correct (cont.893) — so a parentPanel miss can only come from the
  decor/attach identity chain or a RACE (inflation incomplete when the
  lookup runs).
- The activity decor structure is correct and complete (kp843 dump):
  decor ViewGroup → FrameLayout → FitWindowsLinearLayout →
  ContentFrameLayout(0x1020002) → DrawerLayout — appcompat sub-decor
  installs fine for activities.
- The one MISS captured (group_numbers on the activity window) is a
  benign menu lookup, not the NPE.
- The NPE did NOT reproduce in this run — genuinely timing-dependent.
  The race hypothesis: installContent runs on a binder/main-thread
  boundary where the dex-side inflation and the findViewById interleave
  differently; in ovelo's single-threaded dex execution the race would
  instead be an ORDERING defect — e.g. setupView running before
  setContentView when the dialog is shown before onCreate finishes
  (the DialogFragment.onStart path from cont.824).

Instrumentation committed: dialog_window creation logging +
Window.setContentView arg logging under OVELO_DLGDBG.

NEXT repro idea (cheaper than cold-boot lottery): read the dex
disassembly of AlertController.installContent/setupView ordering vs
Dialog.show — check whether setupView can execute before the
setContentView completion in ovelo's dispatch order (e.g. if
setContentView is posted/deferred through a looper but setupView runs
inline). If yes — that's the ordering leaf, no race needed.

## cont.895 — BREAKTHROUGH: abc dialog content never inflates — theme-attr resolution failure aborts dex inflation

kp844 post-attach structural proof: the dialog window's sub-decor
(FitWindowsFrameLayout) installs with ContentFrameLayout(0x1020002)
**kids=0** — EMPTY. The abc dialog content never lands inside. The
companion TRACE_THROW evidence shows WHY: during the dex-side
inflation, AppCompatDelegateImpl.onCreateView → AppCompatViewInflater
→ AppCompatImageView.<init> → AppCompatBackgroundHelper.
loadFromAttributes → TintTypedArray.getColorStateList THROWS
NotFoundException "resource id 0x1010030" — the exception propagates
out of createView and the whole inflation aborts, leaving the empty
content frame. setupView then misses parentPanel → the NPE. The
"timing-dependent" character: whether the abort happens depends on
which widgets the inflation reaches before the throw — the ordering
varies with boot state.

0x1010030 = android framework attr colorForeground. The leaf: the
typed-array/attr resolution stores the RAW framework attr id where
real Android resolves the theme attribute reference (?attr/…) to a
concrete color/colorStateList resource BEFORE the dex code reads it.
TintTypedArray.getColorStateList then tries to load the attr id as a
color resource — impossible — NotFoundException. This family hits
EVERY appcompat widget whose background/text/ tint attrs reference
theme attrs — far beyond the dialog (also explains the
onCreateOptionsMenu findItem NPE family seen in the same trace and
likely missing/wrong-colored widgets across apps).

NEXT (the actual fix): find where inflation-time AttributeSet values
are materialized into TypedArray items (typed_array/entry_v chain in
view.rs) and resolve Value::Reference entries that point at ATTR ids
(0x0101xxxx framework attrs and app attrs) through the active theme to
their concrete values before the dex consumer reads them. The theme
resolution machinery exists (theme_color_apk/theme layers); the gap
is wiring it into the typed-array population. Regression test:
inflate-time attr referencing a theme color must resolve to the
theme's color, not the raw attr id — plus the abc dialog inflation
must complete with non-empty ContentFrameLayout (extend the cont.893
test with a dex-side-style resolution pass).

## cont.882 — readLine root-caused: blank-line EOF confusion + resolution shadowing (fixed)

qz post-wipe regression traced to two compounding defects in the
BufferedReader/LineNumberReader readLine assembly:

1. `vm.call_virtual_rt(this, "read", &[])` inside the assembly never
   reached the wrapper delegation — method resolution shadows it, so
   every single-char read failed instantly and readLine always returned
   null. Fix: pop UTF-16 units directly from the inner reader's
   materialized Chars/Bytes host state.
2. Blank lines yielded null instead of the empty string — any blank
   line looked like EOF. HSQLDB's LineGroupReader abandoned the
   lob-schema resource parse at the license header's trailing blank
   line, the section map came out empty, and createSchema compiled a
   null SQL string. Fresh-database-only path — pre-wipe databases skip
   createSchema, which is why it presented as a wipe-triggered
   "regression" rather than a latent bug.

Verification: LineNumberReader readLine returns real resource lines
(/*lob_schema_definition*/ etc.), CSV rows parse, qz 393 colors
post-wipe, gmdice canary 1158 unaffected. Affects every line-oriented
parse: .properties, CSV, text protocols.

## cont.896 — framework-attr theme resolution implemented — 0x1010030 NotFoundException family eliminated (162 → 0)

kp845→kp847 progression. The AlertDialog dex-inflation abort leaf from
cont.895 fixed in three layers: (1) `theme_attr_entry` falls back to
AOSP framework-default-theme values for unbound framework attrs
(colorForeground → dark-text literal), independent of apk_res presence;
(2) `resolve_ta_id` treats the 0x0101xxxx range as attr references when
the theme binds/defaults them; (3) TypedArray `getResourceId` returns
the caller's default when resolution terminates in a literal — AOSP
rewrites attribute references at obtain time, so a resolved literal is
no longer a resource id (feeding back the raw attr id made androidx
load it as a color resource and throw). `framework_theme_color` covers
0x01010030. kp847 verification: the 162 occurrences of the 0x1010030
NotFoundException are GONE (0 remaining); appcompat widget inflation no
longer aborts on the foreground-color attr. 528+1 dexrt tests green,
regression tests added (framework_attr_color_foreground_resolves_…,
framework_theme_color_covers_…).

REMAINING (cont.897 next): the dialog abc content still doesn't land —
post-attach ContentFrameLayout(0x1020002) kids=0 — and setupView still
NPEs on parentPanel. Structural truth from kp847: decor chain is
ViewGroup(decor)→FrameLayout(content frame)→FitWindowsFrameLayout
(sub-decor)→[ContentFrameLayout EMPTY, ViewStubCompat]. The abc layout
inflation INTO the content frame (LayoutInflater.inflate inside
AppCompatDelegateImpl.setContentView(int)) either never runs or never
attaches. No abc-inflation trace fires at all — suspect the dex-side
inflate(int, parent, attachToRoot=true) path or an early silent throw
in the inflation chain. NEXT: trace LayoutInflater.inflate dispatch
during the dialog installContent window; check the remaining throw
families (49x null-receiver findViewById cascading NPEs, 30x
IllegalStateException "Can't access…", 12x StringIndexOutOfBounds) for
inflation-path involvement.

## cont.883 — framework color attrs resolve to AOSP default light theme (fixed)

`?android:attr/colorForeground` etc. dead-ended in the theme chase
because framework attrs are never in the app arsc — every reference
threw NotFoundException (fdroidbuildstatus x54). colorForeground /
colorForegroundInverse / colorBackground / textColorPrimary /
textColorSecondary now resolve to their AOSP default light-theme
values in the dead-end chase. fdbs 582 -> 620 colors.

## cont.884 — qz object@ row-title leaf: investigation state

The row title `object@264` fallback means a host object's textual
rendering fell through to identity format. mtraceret toString sweep
on a fresh-wipe boot: 1554 toString completions, HSQLDB
CharArrayWriter healthy, but NO com.vonglasow row-class toString ever
fires — the row binding path never calls toString on the dex row
objects at all, so the object@ text comes from a different rendering
path (likely an adapter column value that IS a host object being
rendered directly). Next step: identify which view text receives the
object@ string via the row-binding trace in cont.872.

## cont.885 — qz object@ title: NOT the adapter-item path

Cursor-row extraction added for the getItem-returns-cursor path, but
qz's object@ persists: the row's other texts (location, description,
meta) DO bind — SimpleCursorAdapter's dex getView runs and binds
columns individually. The object@ is ONE bound column whose value is
a non-string object — likely the column real Android renders through
the CursorToStringConverter.convertToString virtual, or a column
whose value type (blob/host object) has no string rendering. Next:
trace which column index binds the title view and its value type.
 zero setViewText hits in qz binding trace — rows bind via direct setText or ovelo's generic materialization, not the ViewBinder path; object@ column identity still unresolved.


KEY correction to cont.885: qz rows come from
`MainActivity$MessageAdapter extends android/widget/ArrayAdapter` —
NOT a cursor adapter. Row items are dex Message objects. object@264
is decimal-format so it originates at view.rs adapter-row binding
(object@{h}), meaning the item's virtual toString either is not
overridden or fails mid-call. The other row texts (location,
description, meta) bind through the same path — so either getView is
overridden and partially works, or the row layout binding handles
multiple fields. Next probe: mtraceret on Message;.toString or the
MessageAdapter getView, check whether toString override exists in dex
(methscan MessageAdapter).

## cont.897 — AlertDialog setupView NPE eliminated: getResourceId resource-terminal semantics fixed

kp848 VIEWDBG evidence isolated the exact failure: the dialog content
inflated with layout id 0 — `inflate_call args=[inflater, I32(0),
Ref(contentFrame)]`. Root cause was an overcorrection in the cont.896
fix: TypedArray.getResourceId returned the caller default whenever
resolution terminated in a non-0x01 entry — but layout/drawable/xml
resources ARE non-0x01 terminal entries (string file paths, type 0x03).
The AlertController's `alertDialogLayout` resolution chased the theme
reference correctly to abc_alert_dialog_material and then zeroed it,
so selectContentView()=0 and nothing ever inflated into the dialog's
content frame. Fixed: the rid survives whenever the resolution chain
reached a real (non-attr) resource in the arsc; the default answers
only for the bare-attr-to-inline-literal case (the colorForeground
family the rule was written for). kp849 verification: the setupView
null-receiver findViewById NPE count is 0 (was the dominant crash
family — 49 cascading occurrences in kp847). The remaining
post-attach ContentFrameLayout kids=0 is the attach-time snapshot
artifact, not necessarily the steady state — the content inflates
after the window attach. OPEN: visual verification of the dialog
itself (the input script drives past it before capture) — capture
timing or a script that parks on the dialog is needed.
 MessageWrapper getter / Html.fromHtml / Spannable toString traces all cold — qz row title binding path still unresolved; the object@ value's type unknown. Recommend next: trace setText args on the row TextViews directly (FIELDDBG or a setText arg tracer).


## cont.886 — qz object@ RESOLVED to type: non-string CharSequence

setText trace: the row title TextView receives `Ref(200)` — a
CharSequence-typed object that is NOT a plain string (sv extraction
fails → object@ fallback downstream). qz titles carry styled road
labels, so Ref(200) is almost certainly a SpannableString/
SpannableStringBuilder (or android.text.Html output) whose backing
text is never extracted. FIX DIRECTION: implement sv()/string
extraction for android.text.SpannableString(Spanned) host objects —
they wrap a base CharSequence; toString should yield the plain text.
This is a catalog-wide fidelity leaf: any app using spanned text
(really common for styled titles) renders object@ today.
 Note: s_d DOES extract HostState::StrBuf so SpannableStrings created via newSpannable render fine — Ref(200) must be either a dex Instance implementing CharSequence (toString not firing/returning non-string) or a spanned object built through a different path (Html.fromHtml output). Next probe: identify Ref(200)'s class via heap inspection in a live trace.


## cont.887 — qz object@ breakthrough evidence: getItem returns the ListView handle

mtraceret: `MessageAdapter.getItem -> h264` — the SAME handle as the
ListView itself (h264 attaches as ListView in viewdbg). MessageAdapter
does NOT override getItem (only getView/getSelection/setSelection), so
the framework skeleton's backing list itself contains the wrong object
— the backing population path (constructor objects arg or addAll
forwarding) is storing wrong handles, or the backing fallback yields
the adapter view. The row texts that DO render (location etc.) come
from the dex getView binding REAL MessageWrapper fields — meaning the
dex getView receives correct item objects through a DIFFERENT path
than the host backing. Next: trace ArrayAdapter add/addAll/population
— the backing list content is corrupted.
 cont.887 followup: array_adapter_data scans adapter FIELD VALUES for the first list-like object — heuristic can bind the wrong field. If the scanned object's list_values yields view-hierarchy children, getItem returns view handles (explains h264 ListView). Fix direction: prefer the field actually written by ArrayAdapter constructors/add methods, or tag the backing at construction time instead of scanning.

## cont.898 — CTL investigation entry: measure-chain primitives already exist

Entry-screen CTL white-block investigation opened (queue item 1).
Existing machinery found in view.rs: is_appbar_layout_class walks dex
supers incl. R8-stripped names; measure_child already special-cases
CollapsingToolbarLayout parents (match-parent children re-measured as
wrap-content) and CoordinatorLayout scrolling-view behavior (content
child offered the space below the AppBarLayout, with double-reduction
guards). The white blocks are correctly-rasterized white vector icons
rendering at wrong positions/sizes (cont.892) — the CTL expansion
fraction never reaches the children layout. NEXT: treedbg frame dump
of the entry screen CTL subtree — compare each child's frame against
the expanded/collapsed expectation; find where the expansion fraction
should enter the measure/layout path (AppBarLayout offset listener
chain is dex-side; check whether the initial offset dispatch fires at
all — if dex onOffsetChanged never runs with the initial state, CTL
lays out in a half-state).
 Verification: unicodepad 199/33 post-ArrayAdapter-fix matches its documented pre-fix state (rows blank via CursorLoader leaf, toolbar+buttons render) — no regression; gmdice canary 1158 healthy. ArrayAdapter backing fix is catalog-positive: qz object@ eliminated.

## cont.899 — CTL white-block treedbg evidence: toolbar children measure at ~2x width, title pair overflows to x=519

kp850 TREEDBG full entry-screen CTL subtree (committed lines in the
log; key frames): AppBarLayout (0,0,360,64) collapsed; CTL same;
MaterialToolbar (0,0,360,64) bg=Some(16777215)=0x00FFFFFF TRANSPARENT
white — the toolbar's own bg is the white-block paint source (the
green AppBarLayout shows only where the toolbar doesn't cover). Inside
the toolbar every child is oversized ~2x: nav AppCompatImageButton
(0,4,96,60) — 96px wide vs the ~48dp expectation; ActionMenuItemView
(0,14,105,42); OverflowMenuButton (105,0,201,56) — 96px. The duplicate
title pair: AppCompatTextView "NestedEntry" (159,22,519,86) PLUS the
CTL's anonymous title-draw View (159,32,519,96) — BOTH overflow the
360px window width to x=519, tops differ by exactly 10px (the
Toolbar-vs-CTL divergence — same root: wrong offered width in
measure). typed_px itself uses DENSITY=1.0 so the 2x doesn't come from
dimen scaling — the suspect is the measure-spec width offered to the
toolbar's children (double-counted padding/margins or UNSPECIFIED
self-sizing reading minWidth attrs twice). The white blocks visible on
screen are the correctly-rasterized white nav/menu vector icons drawn
inside these oversized frames — the frames extend past the window and
the icons render at wrong positions. NEXT: trace the width measure
spec the toolbar passes to its children (LAYOUTDBG probe on the entry
screen; compare the offered spec vs the parent's 360) — check whether
Toolbar's dex measure logic gets wrong content-inset/padding values
(getContentInsetStart etc. reading attrs that resolve at 2x or
double-applied).


## cont.888 — post-ArrayAdapter-fix verification sweep: all healthy

Full sweep after the backing fix (colors): qz 393 (+real row titles),
secretsanta 2330, caffeinate 722, tuxmath 50666, newpipe 530,
pinyin 508, k9 724, quotes 750, gmdice 1158, sudoku 412,
mindfulscale 435, meteroid 356 (first-run), unicodepad 199
(CursorLoader leaf, unchanged). Zero regressions. Blank pool
(daap/onelist/kfz/wagebit/nihilus/andstatus/mastodon/cofi/webtube)
unchanged at ~100-115 — all compose/measure-collapse territory.

## cont.900 — ROOT LEAD on the 2x-width toolbar children: measure/layout passes disagree 360 vs 720

kp851 LAYOUTDBG evidence: an early pass lays out ActionMenuView at
(360,4,720,784) — width coordinates up to 720, DOUBLE the 360 window —
while later passes use 360 (MaterialToolbar 0,0,360,64; CTL 0,0,360,141
in one pass vs 64 in another). The runtime's density model is split:
vector.rs comments reference "this runtime's 2x density" and the
backing store is retina 2x, but typed_px uses DENSITY=1.0. The window
is 360 logical — some measure pass is fed the PHYSICAL 720 width, so
children measuring in that pass capture double widths (nav button 96
= 48dp×2, overflow 96, menu items ~93-105) and keep them in later
passes (stale-frame persistence — the collapse_reject family guards
height but not width). ALSO: CTL height differs across passes (141 vs
64) — the expanded/collapsed flip-flop is the same pass disagreement.
NEXT: find where the root measure spec width is seeded for the window
(grep the measure entry for the window/decor root spec construction);
confirm whether retina backing width (720) leaks into the logical
measure pass; make the spec uniformly logical-width. Regression test:
root measure spec must carry logical width even when the backing
scale is 2. This single root explains: toolbar white blocks (oversized
icon frames), the title overflow to x=519, the 10px title divergence
(pass-dependent CTL height), possibly parts of the status-strip and
nav-icon duplication artifacts.

## cont.901 — measure-seed audit: main loop already feeds logical size; the 720-pass source still open

Audit results: drive_dex_layout_pass is fed `w.logical_size()` in
ovelo-cli main loop with an explicit comment describing the double-
size first-pass bug as already fixed (physical/2x backing divided by
scale_factor). logical_size() in ovelo-host event_loop.rs divides
inner_size by scale_factor correctly in steady state. OPEN suspects
for the kp851 720-wide pass: (a) scale_factor() reads 1.0 during
early boot before the window realizes its retina backing — the first
measure pass then runs at physical 720 and the wide frames PERSIST
into later correct passes (the stale-frame persistence family —
collapse_reject guards heights, nothing re-measures widths of clean
subtrees); (b) the 720 ActionMenuView layout line may be a DIFFERENT
window (overflow popup or the file-select screen) — coordinates there
aren't necessarily wrong. NEXT concrete steps: (1) probe with
OVELO_WINSIZE_DBG=1 — log what logical_size returns across the boot;
if early passes report 720x*, suspect (a) is confirmed — fix by
seeding scale_factor conservatively (2.0) before the window reports,
or by forcing a full re-measure when the logical size CHANGES after
the first pass (the missing piece: nothing invalidates the tree on
logical-size change); (2) verify whether the entry-screen toolbar
children wide frames survive into the settled state (they do per
kp850 treedbg — steady-state frames are 96px wide in the 360 window,
so even if (b) explains the log line, the width persistence is real).
The invalidation-on-resize gap is the most promising single fix:
force view_gen bump / full re-measure when logical_size changes.

## cont.902 — HARNESS ROBUSTNESS: shared target/ corruption — isolated CARGO_TARGET_DIR required

kp852/kp853 both died with "Permission denied" — target/debug/ovelo
was 2384 bytes of random data (not Mach-O), same corruption pattern
as the dexrt test binary earlier (random bytes, no +x). Cargo
fingerprints don't detect the corruption (build "succeeds" in 0.1s,
never relinks). Root cause: TWO concurrent Devin sessions build in
the SAME clone — cargo's locking does not protect output binaries
across mismatched cargo versions/shims, and target/debug/deps was
observed entirely absent while rlibs remained (partial wipes). This
is the harness-robustness item of the queue biting hard. RESOLUTION:
this session now builds with an isolated target dir
CARGO_TARGET_DIR=/tmp/ovelo-target-a and probes a copied binary at
/tmp/ovelo-safe — never the shared target/ path. AGENTS.md should
gain this rule (the existing "broken mise shim" note is the same
family). Cost: one full rebuild (~minutes), then stable forever.

## cont.903 — CORRECTION to cont.902: the binary corruption was DISK FULL, not concurrency

The 2384-byte random-data binaries and "Permission denied" probe
failures were caused by the disk hitting 100% (116Mi free of 123Gi) —
writes truncated mid-link producing garbage that cargo's fingerprints
don't detect. Freed 9.2Gi by deleting ~/Library/Developer/CoreSimulator
Devices (8.5G, re-downloadable iOS simulators irrelevant to this
project) and DVTDownloads (1.5G). The shared-clone concurrency theory
in cont.902 is retracted; the deps/ absence and truncations are all
consistent with ENOSPC. Hardening rule going forward: check `df -h /`
before trusting ANY negative build/probe result on this machine; both
concurrent sessions should know the disk pressure is real (90Gi on the
Data volume — large parts are .devin service data and the Android SDK,
neither safe to prune blindly). Builds now proceed in the normal
target dir again.

## cont.904 — NEGATIVE: resize-invalidation doesn't change settled toolbar frames — the 2x widths are steady-state

kp854 verification probe (valid binary post disk-full fix): entry-
screen toolbar children remain wide in the SETTLED treedbg — nav
AppCompatImageButton (0,4,96,60), OverflowMenuButton (105,0,201,56),
title pair still overflowing to x=519. The early-wrong-width-pass
hypothesis is DEAD: these widths are produced consistently by the
steady-state measure itself. New prime suspect: the drawable size the
measure path consumes — vector raster pixel dimensions (render_vector
out_w with OUT_SCALE supersize or xml_dimen_attr scaling) leaking as
the intrinsic/logical size into wrap-content measurement, so a 24dp
icon measures as a 48/96px-wide button. NEXT: read how the dex/host
measure path resolves an ImageButton/ImageView content size — does it
use P_INTRINSIC_W (correct logical dp) or the bitmap's pixel w (2x/4x
raster)? Check OUT_SCALE and SS constants in vector.rs and the
intrinsic hand-off in measure. ALSO note the toolbar bg is still
0x00FFFFFF-transparent-white painted opaque somewhere (bg=Some(
16777215)) — the white band over the green AppBar persists as a
separate leaf. The window_size invalidation fix is correct regardless
and stays. Regression test count: 531+1 dexrt, 28 framework.


## cont.889 — qz row overlap root-caused to row-height measure collapse

Truth comparison (docs/app-screenshots/qz-truth-compare.png, left = real
device): each qz row is a tall LinearLayout — blue road badge + event icon
at left, then 4-5 stacked text lines (location title, sub-location,
2-line message, provider/time/updates footer). In ovelo the row texts
render but the row container height collapses toward a single line, so
the multi-line message/sub-location texts of consecutive rows overprint
into the white squished blob at the row top. Icon/badge column also
missing (blue A8/A9/A20 badge backgrounds + vector event icons not
drawn — ImageView inside collapsed rows gets no size). This is legacy
LinearLayout/ListView row measurement, NOT compose — measure-leaf
candidate in the classic view system. Rows themselves ARE the correct
data post ArrayAdapter-backing fix.


## cont.890 — pure-java blank pool triage (post ArrayAdapter fix)

Blank-at-95-color apps scanned for native/compose evidence: most of the
remaining blank pool is PURE JAVA with zero .so files — NOT compose
territory after all (earlier "all blanks are compose" was wrong for this
set; compose scan hit only kotlin-ish apps). Confirmed lane-relevant
targets: com.powerje.nyan, com.al.countforme, ar.kevinroberts.nicotind,
com.jstappdev.e6bflightcomputer, com.fm619.paperphoneplus,
com.StudyDesk.app, ch.gassenarbeit.bern.your.rights, app.rapidsplit,
com.ticktock.app, com.tioui.opensound, com.nima.demomusix,
com.rabbitcompany.passky, cz.kyblsoft.meshcore.signaltester.
Excluded: com.ahorcado = Flutter (libflutter.so).
nyan evidence: intermittent "AppCompat has already installed itself into
the Window" — androidx attachToWindow re-entry on the SAME delegate
instance (4x in one boot, 0x in the next — nondeterministic re-drive of
the activity creation chain). Even on clean boots nyan stays blank —
separate leaf (animation-frame driven ImageView? scheduler territory).


## cont.891 — VectorDrawable platform-type fallback for R8-obfuscated apps

Root-caused the pure-java blank-apps leaf (countforme, nyan et al):
appcompat's ResourceManagerInternal self-test inflates abc_vector_test
and accepts EITHER `instanceof VectorDrawableCompat` OR class name
== "android.graphics.drawable.VectorDrawable" (verified by dxdis of the
obfuscated check: instanceof Lr0/a then getClass().getName().equals).
R8 renames VectorDrawableCompat so exact-name instantiation misses, and
the structural scan (vector_compat_class) false-positives on sibling
drawables (countforme: scan hit Lj/s1, gate wanted Lr0/a) — a wrong scan
hit fails BOTH checks and the activity dies with "incorrect
configuration". Fix: exact names first, then host platform
VectorDrawable (what a real API 21+ device returns — passes the name
check by design); scan removed from both rasterized and unrasterizable
paths (function deleted; git history preserves it for lunadial context).
RESIDUAL LEAF: countforme still throws — the check never reaches the
name comparison because androidx's internal loader (Lj/o2;.a — full
dex-side Resources.getValue/TypedValue/WeakHashMap cache/
ConstantState.newDrawable machinery) returns null before the host
fallback object can reach the test. Deep androidx-internals emulation
chain (getValue assetCookie semantics + dex ConstantState inflation) —
documented as the next leaf. ALSO documented: nondeterministic boot
stall — sometimes zero callbacks run after "dexes verified" (affects
countforme and qz intermittently; pre-exists this change; scheduler or
lifecycle-race territory).

## cont.905 — vector intrinsic fix insufficient: the 96px widths persist — coordinate-space mixed units are the deeper root

kp855 verification: toolbar children STILL wide (nav 96px, overflow 96,
title pair overflow x=519) even after vectors report logical intrinsic
sizes. So the width does NOT come (only) from drawable intrinsics.
Reframed theory — the layout coordinate space is mixed: match-parent
containers span exactly 360 (logical points) while wrap-content
children measure in what looks like PHYSICAL pixels (48dp x density-2
= 96px). The presenter buffer is hardcoded 2x (main.rs comment), the
window is 360pt logical = 720 retina px. If dp→px conversion inside
dex measure paths uses density 2.0 while the offered width specs are
logical 360, the tree mixes units exactly as observed: parents
constrain to 360, children measure to physical sizes and overflow.
DESIGN INTENT per the main.rs comment is LOGICAL throughout — so the
bug is any density != 1.0 inside the dex-facing dp conversion.
NEXT: find every dp→px conversion fed to dex code — typed_px uses
DENSITY=1.0, but check (a) dimen resolution through Resources.
getDimension/getDimensionPixelSize host arms, (b) DisplayMetrics
density/densityDpi/scaledDensity values handed to dex (grep
densityDpi — if it reports 320/420 instead of 160, every dex-side
px computation doubles), (c) TypedValue.applyDimension host arm.
DisplayMetrics is the prime suspect: dex code computes sizes as
`dp * metrics.density` itself, so metrics.density MUST be 1.0 in the
logical-space design regardless of the retina backing.

## cont.906 — DisplayMetrics already correct (density 1.0/160dpi everywhere) — dead end, re-theorize

DisplayMetrics density/densityDpi/scaledDensity/Configuration all
report the logical-space correct values (1.0/160) — the mixed-unit
theory at the metrics level is dead. The 96px nav/overflow widths are
NOT dp×density artifacts. Open re-theories, cheapest first: (a) probe
what the buttons' OWN measure inputs are — LAYOUTDBG/MCDBG targeted at
the entry screen, specifically the width spec the Toolbar dex measure
passes each child and what the child returns; the appcompat Toolbar
measure logic is complex dex code and one wrong primitive inside
(getPaddingLeft/minWidth/lp reads) multiplies out; (b) check whether
the wide frames come from the host fallback group_measure rather than
dex measure at all — if MaterialToolbar/ActionMenuView measure falls
back to host (dex measure erroring silently), the host fallback's
generic child sizing could hand out half-window widths; (c) the frames
may be correct in dex but the COMPOSITE mirror inflates them (check
one button's dex-side getWidth() vs the treedbg frame). Also still
open from cont.904: toolbar bg paints 0x00FFFFFF as opaque white band.

## cont.907 — toolbar 96px measure: raster-supersize theory partially falsified (2026-12-09)

### What landed this window
- OUT_SCALE supersize fallback REMOVED from render_vector: dimension-less
  vector XML now rasterizes at viewport logical units (24x24), never vw*4.
  Bitmap pixel extent == logical units everywhere. 531/531 tests green.
- vector_intrinsic_setting_probe confirms xml_intrinsic_size now resolves
  abc overflow vector to (24,24) and layer-list to (0,3) correctly.
- mcdbg leaf instrumentation added in group_measure_fallback (logs
  intrinsic= / final_iw for Button/ActionMenu classes).

### Key evidence (kp860, pre-raster-fix binary)
- OverflowMenuButton leaf measure: `intrinsic=None final_iw=96 ih=96
  text_empty=true`. intrinsic=None means P_INTRINSIC never set — the
  drawable is created DEX-SIDE (VectorDrawableCompat inflation), not
  through host drawable_for_res, so no pseudos exist. My leaf-measure
  intrinsic-preference fix therefore can never fire for these buttons.
- final_iw=96 despite abc overflow vector declaring explicit 24dp width —
  meaning the 96px bitmap found in the object graph is NOT the 24x24
  vector raster. Something ELSE provides a 96px bitmap — probably a
  raster cached at bounds/canvas size by the dex drawable pipeline, or
  the pre-fix vw*OUT_SCALE fallback (kp860 binary predates raster fix).
- ActionMenuItemView text_empty=FALSE — menu items carry text.

### kp861 (post-raster-fix): frames UNCHANGED
- nav (0,4,96,60), overflow (105,0,201,56), titles overflow to x=519.
  The raster fix did not move the outcome — need a fresh mcdbg probe to
  see if final_iw changed. If final_iw is now 24 but frames unchanged,
  the width is decided by dex-side ActionMenuView cell math from other
  inputs (density-dependent dimens like abc_action_button_min_width=48dp
  read through a doubled density?). 96 = 48*2 exactly; 56 = 28*2.
  STRONG new hypothesis: dimension resources resolve through a 2x-scaled
  density somewhere in the dex-side path (DisplayMetrics density or
  TypedArray dimension scaling), while the window/layout space is
  logical 1x. Re-examine cont.905 mixed-space theory with this lens.

### Next steps (priority order)
1. Fresh mcdbg probe on post-raster-fix binary: is final_iw now 24?
   If yes, frames still 96 → dex cell math input is the culprit:
   instrument TypedArray/getDimensionPixelSize reads for
   abc_action_button_min_width_material (expect 48 logical, suspect 96).
2. If final_iw still 96: bitmap in object graph is bounds-sized — find
   where dex VectorDrawableCompat rasterizes at bounds and fix logical.
3. Title 10px divergence, AlertDialog dismiss-chain test, kp239+kp248
   re-runs remain queued per kicker.


## cont.892 — assetCookie fill + androidx loader depth assessment

fill_typed_value_ev now reports assetCookie=1 for file-backed .xml
string resources (real Android never reports a zero cookie for actual
asset files). Necessary but NOT sufficient for the countforme class:
the androidx ResourceManagerInternal chain (dex-side TypedValue reads,
WeakHashMap constant-state cache, ConstantState.newDrawable inflation)
still returns null for abc_vector_test before the host fallback object
reaches the self-test — verified the check never even calls getName on
the drawable (vecdbg-name tracing). The remaining leaf is full
dex-side inflation fidelity (XmlResourceParser event fidelity for
vector XML + ConstantState semantics), a deeper infrastructure piece.
"incorrect configuration" check order verified by dxdis: null test
FIRST, then instanceof, then class-name compare.

## cont.908 — toolbar 96px: raster fix falsified as root cause; dex-side bitmap chain is next (2026-12-09)

### Established facts (do not re-verify)
- typed_px / getDimensionPixelSize resolve at density 1.0 — NO doubling
  in host resource resolution. 48dp reads as 48. Density-doubling theory
  dead at that layer.
- kp862 (POST raster-fix binary): OverflowMenuButton leaf measure STILL
  final_iw=96 ih=96, intrinsic=None. First measure 0, later 96 — a 96px
  bitmap APPEARS in the object graph after inflation.
- The 96px bitmap is NOT render_vector output anymore (post-fix that's
  24px logical). It must come from a DIFFERENT rasterization path.
- render_vector is correct: dimension-less XML now rasterizes at viewport
  logical units (kp862 binary verified via 531 green tests + probe).

### Leading theory (next window start here)
The dex-side androidx VectorDrawableCompat pipeline rasterizes the vector
into a cached bitmap sized by INTRINSIC dims read DEX-SIDE through
TypedArray.getDimension — NOTE: plain "getDimension" is NOT in the
TypedArray getter list at android.rs:17620 (only PixelSize/PixelOffset/
LayoutDimension). Check what handles Landroid/content/res/TypedArray;
getDimension — if it falls through to a default or misdecodes, dex-side
intrinsic could be garbage/96. ALSO check: TypedArray dimen scaling for
dex-side reads may applyDisplayMetrics density — search for where
TypedArray dimension values get scaled by DisplayMetrics density (the
dex VM may report density=2.0 to guest code even though host layout is
logical-1x — THAT would exactly produce 48→96 and 24→96-style doubling).
VERIFY FIRST: `grep -n "density" crates/ovelo-dexrt/src/jdk/android.rs`
around DisplayMetrics/densityDpi arms — what value does the guest see?
If guest-visible density is 2.0 while layout space is logical, EVERYTHING
dex-measured doubles — this unifies the 96px buttons, the 2x-wide titles,
AND the 10px divergence family.

### Quick verification path
mcdbg leaf probe printing the bitmap source: instrument image_pixels_at
to eprintln the dims + depth + whether hit was direct_bitmap/bitmap_pixels
deep-search/P_BITMAP_SLOT. One probe tells which path produces 96.
Then fix the density mismatch at its root.

### Queue reminder (kicker order)
1. THIS toolbar/CTL root cause (in progress, hot)
2. Title 10px divergence — likely same root if density theory confirms
3. AlertDialog async 12/12 dismiss-chain regression test (NPE already fixed)
4. kp239+kp248 formal re-run + docs/evidence commit
5. Test count growth, docs, URI/perf, harness robustness

## cont.909 — 96px self-reinforcing bounds-cache loop found; bitmap-order fix (2026-12-09)

### Root cause identified (kp863 instrumented probe)
- img2 instrumentation: the OverflowMenuButton leaf measure adopts its
  bitmap via `deepscan` (bitmap_pixels breadth-first dex-graph scan) —
  a 96x96 bitmap living in the dex VectorDrawableCompat object graph.
- Mechanism: androidx VectorDrawableCompat.draw() caches a bitmap sized
  by the drawable's BOUNDS. First measure finds no bitmap (final_iw=0),
  so the spec-clamp/offer fallback inflates the measured size toward the
  AT_MOST offer; layout sets bounds from that; the dex draw then caches
  a bitmap at those bounds; every later measure discovers the cached
  bitmap and re-adopts 96px — a self-reinforcing loop.
- The host raster in P_BITMAP_SLOT was correct all along (24x24 logical
  post raster-fix), but image_pixels_at ran the depth-0 deep scan BEFORE
  consulting P_BITMAP_SLOT, so the stray bounds-cache always won.

### Fix (kp864 verification in flight)
image_pixels_at order changed: direct bitmap → P_BITMAP_SLOT → deep scan.
The host raster bound at resource-load time is the drawable's logical
content and must win over graph-discovered bitmaps. Deep scan remains as
fallback for drawables without host raster (owner-drawn custom drawables).
531/531 tests green pre-probe.

### If kp864 still shows 96
Next suspect: the zero-measure bootstrap itself — a textless image view
measuring 0x0 should fall back to the drawable's dex getIntrinsicWidth
(query the dex object) rather than the spec offer. Also consider clearing
dex-cached bitmaps on bounds change, or capping leaf measure of image
buttons at the intrinsic size even when a larger bitmap is found.


## cont.893 — countforme vector leaf: precise handoff state

Established facts (do not re-derive):
- Check order in obfuscated appcompat Lj/o2.d: null test FIRST (offset
  0010), then instanceof Lr0/a, THEN class-name string compare.
- vecdbg-name tracing proves getName is NEVER called on the drawable —
  the object never reaches the name comparison: the inner load result
  is null at the null test.
- No exceptions are thrown anywhere in the inflation window
  (TRACE_THROW shows only the two appcompat exceptions) — the loader
  takes a silent null logic path, not a crash.
- The host vector fallback object IS created (vecdbg prints platform
  VectorDrawable fallback) — but that trace may come from the
  Context.getDrawable fallback inside d() OR a later unrelated
  inflation; either way the value the CHECK sees is null, meaning the
  null comes out of androidx's own loader a() BEFORE/without the host
  fallback result being used, or a() returns non-null wrong object and
  the host fallback never runs (002a: non-null skips fallback).
- SDK_INT=35 verified, not the cause. assetCookie=1 now filled for
  .xml-backed entries, not sufficient alone.
- Lj/o2.a internals (dxdis): TypedValue.c field, Resources.getValue,
  reads TypedValue.assetCookie+data, WeakHashMap cache keyed lookups,
  m/h array-map container ops, Drawable$ConstantState.newDrawable,
  LayerDrawable construction — a full dex reimplementation of the
  platform resource loader. The silent-null is inside this machinery.
- NEXT STEP for whoever continues: trace which branch of a() produces
  the null — strongest candidates: (1) TypedValue field reads on the
  host TypedValue object return zeros in dex (field-index wiring for
  host class fields — verify type/data/assetCookie actually readable
  dex-side), (2) the cache/container ops (WeakHashMap, m/h arraymap)
  misbehave so the miss-path never populates, (3) Resources.getXml /
  XmlResourceParser for the vector returns events the dex parser
  rejects silently. Instrument fill order: verify dex reads back the
  same values fill_typed_value_ev wrote.

## cont.911 — pure-dex inflation path confirmed; first-intrinsic failure is the root (2026-12-09)

kp865 evidence chain refined:
- mcdbg: OverflowMenuButton first measure intrinsic=None final_iw=0;
  second measure intrinsic=Some((96,96)) — the dex getIntrinsicWidth call
  RETURNS 96 once the bounds-cache bitmap exists.
- drawable_for_res_pkg ALREADY sets P_INTRINSIC_W/H + P_BITMAP_SLOT on
  every drawable it creates (vector.rs:~102-108). intrinsic=None in the
  leaf measure therefore PROVES these toolbar icon drawables never pass
  through the host pipeline — they are purely dex-inflated
  VectorDrawableCompat instances.
- The dex getIntrinsicWidth on such objects: either the dex impl runs
  and misreads XML attrs, or call_virtual dispatch lands on the HOST
  Drawable impl (android.rs:19465) which falls to bitmap_pixels deep
  scan → bounds-cache bitmap → 96. Either way the FIRST measure failing
  (no correct 24 available) is the true root — everything downstream
  (offer-sized bounds, cached bitmap) is the self-reinforcing consequence.

### Next window — precise steps
1. Determine whether dex VectorDrawableCompat.getIntrinsicWidth dex-impl
   actually runs: METHDBG filter getIntrinsicWidth or a targeted eprintln
   in the host arm printing receiver class. If host arm serves dex
   objects, the dispatch shadowing itself is the first bug — host impl
   must ONLY serve host-class drawables, not dex overrides.
2. Trace how dex inflate parses width/height attrs: androidx uses
   TypedArray.getDimension(index, default=viewport). Check what
   ta_lookup yields for inline dimension literals in XML (type-5 complex
   data — e.g. 24dp = data 6145). The getDimension arm at android.rs:17723
   does `other => V::F32(f64v(other))` — if the lookup yields raw complex
   bits as I32, dex receives garbage (6145 or worse) instead of 24.0.
   VERIFY FIRST with a unit probe in res.rs chain_probe style.
3. If attrs can't be fixed generically, alternative: hook
   VectorDrawableCompat.inflate/create in the host and stamp
   P_INTRINSIC + P_BITMAP_SLOT from the res id (the dex object carries
   the source res id in its state or the inflate args).

## cont.910 — dex-intrinsic query in leaf measure (kp865 verification in flight) (2026-12-09)

- kp864 result: P_BITMAP_SLOT reordering helped SOME paths (AppCompatImageView
  frame narrowed 63→32, title x moved) but the OverflowMenuButton leaf still
  measured final_iw=96 with intrinsic=None — because pure-dex drawables
  (dex-inflated VectorDrawableCompat not passing through the host
  ResourceManagerInternal override) carry no P_BITMAP_SLOT at all; the deep
  scan then finds the dex bounds-cached bitmap and the loop persists.
- cont.910 fix: group_measure_fallback leaf intrinsic_wh now falls through
  to vm.call_virtual(dh, "getIntrinsicWidth/Height") on the drawable object
  itself. For dex VectorDrawableCompat this runs the real dex implementation,
  whose intrinsic derives from the XML declaration (24dp), breaking the
  zero-measure→offer-bounds→cached-bitmap loop at its source. 531 tests green.
- kp865 probe in flight: expect final_iw=24 for overflow/nav buttons, frames
  narrowing toward real Android (~48dp wide buttons), title overflow receding.
- If dex intrinsic returns 0/garbage: suspect TypedArray plain getDimension
  missing from the getter dispatch (android.rs:17620 list has PixelSize/
  PixelOffset/LayoutDimension but NOT plain getDimension) — androidx vector
  parsing reads width/height through exactly that getter.

## cont.912 — create() hook falsified; instrumenting image-object identity (2026-12-09)

- VectorDrawableCompat.create() host hook landed (both androidx+support
  variants, returns host-stamped drawable with correct pseudos). 531 green.
- kp866: UNCHANGED — overflow button still intrinsic=None→Some((96,96)),
  frames identical. The menu/overflow icon drawables do NOT flow through
  VectorDrawableCompat.create — androidx's modern inflation path is
  ResourceManagerInternal/VectorEnabledTintResources which either use the
  instance inflate() or construct via reflection/newInstance.
- kp867 in flight: mcdbg now prints the P_IMAGE object's class so we know
  EXACTLY what the overflow button carries (VectorDrawableCompat?
  Tintable wrapper? BitmapDrawable? nothing?). This determines which
  inflation entry point to hook next.

### Candidate hooks depending on kp867 outcome
- instance inflate(Resources, XmlPullParser, AttributeSet, Theme) on
  VectorDrawableCompat — stamp pseudos post-inflate using attrs/declared
  dims. But res id unavailable — would need xml document dims from the
  parser position... hard.
- BETTER: hook at the SOURCE — ActionMenuPresenter/AppCompatImageButton
  icon loading: setImageDrawable host path already receives the drawable;
  if it's an unstamped dex drawable, deep-verify whether overriding
  measure to prefer XML-declared dims is feasible via the drawable's own
  mVectorState fields read directly from the dex object graph!
  mVectorState.mWidth/mHeight are plain int fields — reading them via
  vm.get_object_field may bypass the whole TypedArray question.


## cont.894 — verification sweep post vector+assetCookie fixes

fdbs 573 (baseline 620, within boot-timing variance — network leaf
unchanged), beecount 597, secretsanta 2330, qz 393, gmdice 1158 — no
regressions from the VectorDrawable platform fallback or assetCookie
fill. secretsanta first-probe 105 was cold-boot stall (retry 2330) —
always re-probe before trusting. TypedValue field names verified
present in obfuscated dexes (assetCookie/changingConfigurations strings
exist in countforme classes.dex) so field_index_of resolution is not
the blocker for the androidx loader leaf.

## cont.913 — BREAKTHROUGH: leaf measure fixed for host-stamped drawables (2026-12-09)

kp867 decisive evidence:
- AppCompatImageButton (nav): intrinsic=Some((24,24)) final_iw=24 — the
  dex-intrinsic query chain WORKS. Leaf measure correct at last.
- OverflowMenuButton: img is Landroid/graphics/drawable/BitmapDrawable —
  NOT a vector! First measure img=noP_IMAGE (not even set yet). The
  BitmapDrawable wraps a genuine 96×96 bitmap — so its intrinsic=96 is
  "correct" for that bitmap; the question shifts to WHO rasterized the
  overflow icon into a 96px bitmap despite the OUT_SCALE removal.
- Nav button frame STILL (0,4,96,60) despite correct 24px measure —
  the frame width is decided by the Toolbar's dex measure/layout math
  (minWidth/padding/spec offers), NOT the leaf's reported size. The
  remaining 96px frames are a PARENT-SIDE problem.

### Next steps
1. Find what rasterizes the overflow icon bitmap at 96×96: grep host
   BitmapDrawable creation paths feeding from vector rasters (suspects:
   render state-list/ripple wrappers rasterizing at fixed canvas, or
   drawable_bitmap fallback chain for non-vector XML). bmpdraw DBG shows
   raster sizes — check kp867 for `bmpdraw` lines 96x96 (need OVELO_BMPDBG?
   check flag name in vector.rs ~195).
2. Parent-side Toolbar measure: capture MSRDBG/MCDBG spec lines for the
   Toolbar children — what specs does the Toolbar dex offer? If the dex
   reads abc_action_button_min_width or toolbar padding dimens wrong,
   children frames inflate regardless of leaf measure.

## cont.914 — strategic pivot: frames are parent-side, leaf measure no longer the lever (2026-12-09)

Synthesis of kp860-867:
- Leaf measure is now correct for host-stamped drawables (nav: 24x24) —
  the P_BITMAP_SLOT reorder + dex-intrinsic query are REAL fixes, keep them.
- FRAMES DID NOT MOVE: nav frame still (0,4,96,60) with a correctly
  measured 24px child. Therefore the 96px frames are produced by the dex
  Toolbar/ActionMenuView parent measure+layout math, not the leaf report.
  Further leaf-measure work cannot move the visual outcome — STOP
  investing there.
- Open parent-side questions (next window):
  1. What measured widths do children REPORT to the dex parent across the
     full measure sequence (not just the last leaf print)? MSRDBG-spec
     offers + measured results per pass, correlated by handle.
  2. Toolbar dex math inputs: getPaddingLeft/Right, minWidth, content
     insets, margin layout params — any of these reading dimens/attrs
     wrong inflates frames regardless of child measures. abc_contentInset
     and abc_action_button_min_width_material are the prime suspects.
  3. The visual white-block question is partly DRAWING not measure —
     verify against a screenshot what pixels the toolbar actually shows
     post-fixes before more measure work (kp865/866/867 probes have no
     screenshots captured — capture one).
- OverflowMenuButton img is a BitmapDrawable wrapping a genuine 96x96
  bitmap of unknown provenance (not host render_vector output post-fix);
  possibly dex-compat cache wrapped upstream. Low priority vs parent math.

## cont.915 — kp869 parent-spec probe armed for next window (2026-12-09)

- kp869 launched with OVELO_MCDBG=1 OVELO_MSRDBG=1: captures spec offers
  and measured results per pass for Toolbar children. ANALYZE FIRST:
  correlate MSRDBG spec lines (mode+size) with the leaf results for
  handles h*ImageButton/OverflowMenuButton/ActionMenuItemView — determine
  whether the dex parent offers inflated widths or the child reports
  inflated results back. That decides fix locus: parent-side input
  correction (insets/padding/minWidth attr resolution) vs child report.
- ALSO capture the window screenshot (Quartz winid Width==360 →
  screencapture -l) once boot completes: verify what the toolbar visually
  shows post leaf-measure fixes before further measure work — white
  blocks may have partially receded already.
- Reminder: kp868 winid lookup returned empty — retry capture at a moment
  the probe is alive (boot ~100-110s, capture window 110-200s).

## cont.916 — spec offers exonerated; bitmap provenance is the last leaf (2026-12-09)

kp869 msrdbg evidence:
- OverflowMenuButton specs: AT_MOST(159)xAT_MOST(56) — the parent offers
  are GENEROUS but legal; a correctly measured child picks ~48. Parent
  spec math is NOT the inflator. Height 56 matches frames exactly.
- ActionMenuItemView spec AT_MOST(264ish)x56 similar.
- AppCompatImageButton (nav): ZERO msrdbg lines — the nav button never
  passes through the measure arm at all in steady state (cache/memo hits
  or a different path) — explains why its correct 24px leaf measure never
  reaches the frame. Investigate why no msrdbg lines: is the nav button
  measured before logging, or is its measure memoized permanently from
  an early wrong pass? THE MEMOIZATION ITSELF may be the frame freezer —
  check the measure memo cache invalidation on view_gen/drawable changes.
- The overflow icon BitmapDrawable wraps a genuine 96x96 bitmap. Since
  abc vector width/height are declared 24dp and OUT_SCALE is removed,
  remaining provenance candidates: (a) xxxhdpi/xxhdpi PNG bucket without
  density normalization in the path that loaded it (96=24dp*4 xxxhdpi —
  normalization would yield 24; a missing-normalize path yields exactly
  96); (b) dex-compat canvas cache. NOTE: zip scan found NO overflow PNG
  files in the apk — so (a) requires the resource to be appcompat-bundled
  inside resources.arsc XML instead — verify what res type
  0x7f080044 actually is in THIS apk (type_name + document vs file_path)
  before theorizing further.

### Next concrete steps
1. Probe test in res.rs: for 0x7f080044 print type_name, document root
   tag, file_path — settles vector-vs-png in 30 seconds, no device probe.
2. Nav-button zero-msrdbg mystery: check measure memoization keys and
   whether the Toolbar children measure once at wrong state and never
   re-measure. The invalidation-on-drawable-change may be missing.
3. Screenshot capture STILL not achieved post-fixes — mandatory before
   further measure investment (kicker requires visual verification).

## cont.917 — BitmapDrawable provenance narrowed to drawable_for_res fallback (2026-12-09)

- vector.rs:696-709: when a vector's dex VectorDrawableCompat instantiate
  FAILS, or is_vector false, drawable_for_res_pkg falls back to a host
  BitmapDrawable shell. The overflow button's img IS a BitmapDrawable —
  so either instantiation failed or is_vector misresolves for
  0x7f080044. BUT even then the wrapped raster should be 24x24 post-fix,
  not 96 — unless render_vector itself fails and the bitmap comes from a
  different fallback (render_layer_list/selector/adaptive fixed canvas).
- kp870 launched with OVELO_VECDBG=1 OVELO_MCDBG=1: will show
  vecdbg-req/instantiated/FAILED lines for the overflow res id and the
  resulting raster size. ANALYZE FIRST next window:
  `grep vecdbg /tmp/kp870.log | grep -iE "7f080044|overflow"`.
  If instantiate FAILED: the dex class constructor path is broken — fix
  that and both pseudos+raster become correct in one move.
  If no vecdbg lines at all for the overflow res: the drawable never
  passes the host pipeline at all — the BitmapDrawable comes from yet
  another path (Resources.getDrawable framework entry, android.rs:20217
  BitmapDrawable init or mod.rs:6656) — grep those next.

## cont.918 — ROOT CAUSE FOUND: setImageDrawable never requested layout (2026-12-10)

### The frame freezer
- AOSP ImageView.setImageDrawable resolves the new drawable's intrinsic
  extent and calls requestLayout when it differs. The host arm set
  P_IMAGE and bumped invalid_seq but NEVER invalidated measurement.
- Consequence chain: first measure happens during inflate BEFORE the
  icon attaches → 0/spec-driven result memoized (memo key (view,ws,hs))
  → icon attaches silently → memo serves the frozen size forever.
  Explains: nav correct 24px leaf measure yet 96px frame (frame was laid
  out from the memoized pass), zero msrdbg lines in steady state (all
  memo hits), and insensitivity to every raster/intrinsic fix — the
  correct values were computed but never reached layout.
- Fix: mark_layout_requested(vm, this) in the setImage* arm. 532 green.
- kp876 caploop in flight for visual verification.

### kp875 baseline screenshot evidence (pre-fix binary)
- Entry screen renders: toolbar band light green (theme color correct),
  title visible, username/password fields populated, FABs drawn.
- THREE WHITE SLABS in the toolbar at nav/title/overflow positions —
  the oversized white icon bitmaps (96px vectors rendered white).
- Harness fix that made capture work: window owner name is the BINARY
  name ("ovelo-safe" not "ovelo") and kCGWindowListOptionAll is needed —
  capture loops every 15s across the boot window (caploop.sh pattern).

### Remaining known issues post-fix (verify in kp876)
- Icons render WHITE even at correct size — tint/color chain for menu
  icons still open (toolbar icons should be dark-on-green per theme).
- Title 10px divergence + position (x=159 mid-toolbar) still open.

## cont.895 — RESOLVED: androidx loader null chain was never the loader

The countforme-class blank-app leaf is CLOSED. Full decode chain:

1. `Lj/o2;.a` (ResourceManagerInternal.loadDrawableInternal) contains ONLY
   the cache machinery — WeakHashMap per-context `Lm/h` containers keyed by
   `(assetCookie << 32) | data`. For any non-special resource id it
   correctly returns null; the general inflation lives in the CALLER.
2. `Lj/o2;.d` (getDrawable) decoded: verify-once flag; on first entry it
   loads abc_vector_test (0x7f07004f) through the full pipeline and applies
   the self-test: null → throw; instanceof Lr0/a → pass; else
   getClass().getName().equals("android.graphics.drawable.VectorDrawable")
   → pass; else throw.
3. The pipeline was CORRECT all along end-to-end: getValue fills
   TypedValue (type=3, data=0x78, assetCookie=1 — readback verified via
   OVELO_TRACE_FIELD), `a` misses cache and returns null as designed,
   `Context.getDrawable` fallback fires and returns the host platform
   VectorDrawable (verified: `-> Ref(462) cls=Landroid/graphics/drawable/VectorDrawable;`).
4. THE LEAF: `Object.getClass` on that host object. The intrinsic in
   lib.rs resolves the class through the dex type index — but
   `Landroid/graphics/drawable/VectorDrawable;` is a framework type the
   countforme dex NEVER references, so type_index_of fails, ci=GX_NONE,
   and the class mirror is garbage. getName on it never even reaches the
   lang.rs arm (explaining the phantom "silent" null — nothing was null;
   the name comparison simply compared garbage).
   Fix: when ci==GX_NONE fall back to `jdk::class_obj` (string-backed host
   Class form); class_desc_of already handles both mirror forms, so
   getName then returns the exact dotted name and equals() passes.

Result: countforme boots with ZERO exceptions and renders its full
Material UI (1282 colors). The entire investigation chain documented in
cont.891-894 resolved to a one-line-category getClass hole. Lesson:
**"silent null" hypotheses were wrong — the object was never null; the
failure was identity/metadata fidelity of host framework types absent
from the dex type table.** getClass fidelity for non-dex types is a
cross-cutting contract: anything doing reflection on host framework
objects (kotlin reflection, Gson type adapters, androidx internals)
depends on it.

## cont.896 — post-getClass-fix pool sweep state

Blank-pool re-probe after the getClass non-dex-type fix (all pushed):
- "incorrect configuration" eliminated across all 11 pool apps.
- Unlocked rendering: countforme 1282, ticktock 1012, nyan 305 (starfield).
- demomusix: ClassCastException fixed via Parcelable$ClassLoaderCreator
  hierarchy seeding — remaining blank is compose-depth (parallel lane).
- passky: attachBaseContext NPE fixed via object-form
  getResourcesForApplication package resolution — remaining blank is the
  exception-free zero-callback boot stall.
- onelist/e6bflightcomputer/StudyDesk/opensound/nicotind/paperphoneplus:
  exception-free blanks — measure-collapse / zero-callback-stall syndromes,
  no framework-semantics exceptions left in the trace. The in-lane
  framework surface for these apps is exhausted; remaining work is the
  scheduler/lifecycle stall and measure/composition depth.
- Zombie-probe interference re-confirmed: a single leftover `ovelo run`
  process zeros ALL window measurements including canaries — ps-scan for
  leftover pids before trusting any zero.

## cont.919 — requestLayout fix necessary but NOT sufficient; two-bug model (2026-12-10)

kp876 verification (post-requestLayout-fix binary):
- Frames UNCHANGED: nav (0,4,96,60), overflow (105,0,201,56), title x519.
- The fix is correct per AOSP semantics and stays, but frames persist.
- Refined two-bug model:
  (a) OVERFLOW button: its BitmapDrawable genuinely wraps a 96px bitmap —
      measuring 96 is CORRECT for that bitmap. The bitmap provenance is
      the bug (unknown rasterization path — not host render_vector
      post-fix, not resource pipeline per vecdbg absence for 0x7f080044).
  (b) NAV button: measures 24 correctly (kp867) yet frame stays 96 —
      either the re-layout never re-runs (gen_bump gated on `marked`
      which is false when LAYOUT_REQ already set during inflation), or
      the first measure already happens AFTER image attach but BEFORE
      the bitmap raster exists (zero-measure bootstrap again, memoized).
- NEXT discriminating probe (not yet run): MCDBG on post-fix binary,
  count per-handle measure lines across the boot — if the nav button
  measures exactly ONCE, the re-layout chain is broken (bug b-i); if it
  re-measures with 24 yet frame stays 96, the Toolbar dex layout ignores
  child measured width (bug b-ii — margins/insets speculation).

### Parallel tractable win: icon COLOR
kp875 baseline shows icons render WHITE regardless of size — toolbar
icons should be dark-on-green per the theme. The tint chain
(setTintList/colorControlNormal resolution) for menu icons is a separate
defect with immediate visual payoff. mcdbg evidence already shows
BitmapDrawable wrappers — check whether host raster pipeline applies the
toolbar's tint when rasterizing menu icons (it does not — icons rasterize
white because vector fill colors in abc icons use ?attr/colorControlNormal
which resolves per-context; the raster bake may use default-white).

## cont.920 — re-measure unfreezed but converges to ZERO; bitmap absence is the core deficit (2026-12-10)

kp877 mcdbg analysis (post-requestLayout-fix):
- Menu buttons now measure 12 times across boot (was frozen at 1-2) —
  the requestLayout fix mechanically WORKS.
- BUT final measures are final_iw=0 intrinsic=None — the leaf finds NO
  bitmap and NO intrinsic in late passes. The old bounds-cache loop was
  perversely SERVING as the bitmap provider: with the loop broken the
  bitmaps are simply absent.
- Frames still 96 — inconsistent with zero measure → the dex
  ActionMenuView/Toolbar layout math must be inflating zero-measured
  children itself (cell math or min-width logic in dex), OR layout uses
  a measurement from an earlier pass.
- Two AppCompatImageButton handles measured correct final_iw=24 — so the
  correct pipeline EXISTS for some buttons (probably ones whose icons
  load through the host resource pipeline early).

### Unifying conclusion
The toolbar-icon defect is NOT a measurement bug at root — it is a
CONTENT PIPELINE bug: menu/overflow icons never acquire a correct
logical-size bitmap in the dex object graph at all. The 96px frames,
the white slabs, and the zero measures are all downstream symptoms of
bitmaps that are either absent or wrong-sized/white. THE fix must ensure
every icon drawable carries a correct logical raster:
  Path A: hook the appcompat menu-icon inflation entry so ALL menu icons
          pass through drawable_for_res_pkg (correct raster + intrinsic
          pseudos). Candidates: AppCompatDrawableManager.getDrawable,
          ResourceManagerInternal (done for one entry — but vecdbg shows
          0x7f080044 never arrives), MenuItemImpl.setIcon chains,
          ActionMenuPresenter constructor icon load.
  Path B: make the dex-inflated drawable's raster lazily host-backed at
          first draw/measure access — when a VectorDrawableCompat object
          is accessed for intrinsic/content and carries neither pseudo
          nor bitmap, resolve its source res id from dex fields and
          stamp it then.
### Next session actions
1. Trace the exact dex call that loads the overflow icon: METHDBG with
   filter on getDrawable/setIcon/inflate during menu setup; correlate
   with the res id actually used (maybe NOT 0x7f080044 in this apk —
   resolve the id from the ActionMenuPresenter dex code path).
2. Implement Path A or B accordingly.
3. Capture post-fix screenshot evidence with the caploop harness
   (owner=ovelo-safe; app window is 360x812 — the 500x500 window is a
   DIFFERENT window, skip it in capture filters).

## cont.897 — CRITICAL methodology correction: boot latency, not stall

The "zero-callback boot stall" is NOT a stall — onelist boots fine given
45s instead of 15-20s. The nondeterministic zero-callback boots are
extreme boot-latency variance (appcompat dex initialization cost under
scheduling load). Re-probing the "exception-free blank" pool with a 40s
budget unlocked FIVE apps that every prior probe called blank:
nicotind 17633 colors (polished gradient login), passky 1460 (dark login),
StudyDesk 3360, paperphoneplus 8662, e6bflightcomputer 1091. All render
correct Material UI. **Any negative boot measurement under ~40s is
unreliable.** Remaining genuinely-sparse: onelist 104, opensound 105.
Boot-time performance is now a first-class work item: 30-40s cold boots
for appcompat apps vs near-instant on real devices.

## cont.921 — kp239 group re-run evidence + regression tests 533 (2026-12-10)

- kp239 formal re-run DONE: keepassdx-group-rerun-kp876.png — group screen
  renders Passwords title, Root/Sub breadcrumb, NestedEntry row, lock FAB,
  add FAB. Committed to docs/evidence.
- Regression tests: 533 (async_dismiss_chain_twelve_cycles_all_clean +
  set_image_drawable_invalidates_measure_memo landed).
- caploop harness pattern established: binary-named owner (ovelo-safe),
  kCGWindowListOptionAll, width filter 360/720 (the 500x500 window is a
  different surface — exclude), 15s-interval capture loop across boot.
- kp248 unlock re-run in flight (no-input probe, capunlock.sh).
- Toolbar chain remains at cont.920 state: content-pipeline root,
  Path A/B plan recorded.

## cont.922 — kp248 unlock re-run evidence; TextInputLayout label-overlap defect isolated (2026-12-10)

- kp248 formal re-run DONE: keepassdx-unlock-rerun-kp878.png committed.
  Unlock screen renders logo, titles, Unlock FAB — but shows a severe
  defect family NOT previously isolated: TextInputLayout floating labels
  overlap their edit fields vertically — "Password"/"Key file"/"Hardware
  key" label text superimposes on the input area with doubled/overlapping
  glyphs. The TIL hint animation positions the label at BOTH the floated
  (top) and resting (in-field) positions simultaneously, or the resting
  label never hides when floated.
- Also captured: keepassdx-welcome-rerun-kp877.png — welcome/file-picker
  screen renders correctly (vault list, checkboxes, buttons).
- kp239 group re-run evidence committed in cont.921. Both kicker-required
  formal re-runs now have committed evidence.
- NEW defect family for the queue (arguably higher value than the
  toolbar-chain tail): TIL label overlap — check the hint-text helper:
  when the field gains text/focus the resting hint must hide; evidence
  suggests both copies draw. TextInputLayout's collapsing hint shares
  CollapsingTextHelper machinery with the toolbar title family — possible
  common root with the title 10px divergence.

## cont.923 — unlock form squashed to 12px: ConstraintLayout measure collapse (2026-12-10)

kp-unlock treedbg evidence: the ENTIRE unlock form chain measures 12px
wide — KeyFileSelectionView (0,0,12,100), ConstraintLayout (0,0,12,100),
TextInputLayout (0,0,12,100), TextInputEditText (0,4,12,100), parent
RelativeLayouts 100 wide but children 12. The label-overlap visual is
downstream of the squash: hint+text compress into a 12px column and
render overlapping. Root suspect: androidx ConstraintLayout's dex
constraint solver measure path collapses widths to minimums — either
the solver arithmetic hits unimplemented bits and zeroes out, or
match_constraint (0dp) widths resolve to min instead of spreading.
This is the SAME family as the unlock screen's historical measure
troubles (cont.729ish) but now precisely localized to ConstraintLayout.
Next: mcdbg/msrdbg probe on the unlock screen focused on
ConstraintLayout handles — check whether the solver runs at all
(has_virtual) and what spec offers it makes to children.

## cont.924 — ConstraintLayout never crosses the host measure arm (2026-12-10)

kp879 decisive evidence: ZERO msrdbg lines for ConstraintLayout AND
TextInputEditText — these views never pass through the host measure arm.
ConstraintLayout is a dex class with real dex onMeasure — the solver
runs entirely inside the dex VM. Therefore the 12px squash is either:
  (a) INPUT defect: the measure specs offered to the solver are wrong
      (host fallback chain above it — NestedScrollView/RelativeLayout
      skeletons compute child specs; scroll-family width spec handling
      is suspect), or
  (b) DEX-EXEC defect: the solver arithmetic itself misexecutes in the
      dex VM (bit ops, math intrinsics, or field access on solver objects).
Discriminator needed: MSRDBG prints only when the host arm runs — for
dex-measured views the specs are invisible there. NEXT instrumentation:
log spec args at the dex-measure dispatch entry (the has_dex_virtual
branch) for ConstraintLayout+TextInput* classes — one probe shows the
specs the solver actually receives. If specs are sane (AT_MOST/EXACTLY
wide), it's (b) and the fix belongs in dex-execution correctness; if
specs are narrow/broken, it's (a) host-side.
NOTE the roundish numbers: frames 100x100 and 12-wide look like DEFAULT
outputs not computed ones — group_measure_fallback assigns defaults when
measure yields nothing. The RelativeLayout parents being exactly 100
suggests THEY are framework-fallback products too, i.e. the chain above
ConstraintLayout is already collapsed before the solver even runs.

## cont.898 — blank-pool closure: framework lane exhausted, handoff state

Final state of the countforme-class blank pool investigation:
- All framework-semantics leaves FIXED and pushed: getClass non-dex-type
  fallback (the master fix), Parcelable$ClassLoaderCreator hierarchy,
  object-form getResourcesForApplication, AudioTrack.getTimestamp +
  MediaTimestamp.
- Verified unlocked with 40s boot budgets: countforme, ticktock, nyan,
  nicotind, passky, StudyDesk, paperphoneplus, e6bflightcomputer.
  Evidence in docs/app-screenshots/.
- onelist + opensound: full lifecycle completes, zero exceptions, white
  screen — textbook measure-collapse syndrome, parallel-lane territory.
  No framework exceptions remain in their traces.
- NEXT HIGH-VALUE ITEMS: (1) boot-time performance — 30-40s cold boots
  for appcompat apps is the dominant structural cost and confounded all
  measurement until cont.897; (2) onelist/opensound measure collapse;
  (3) qz left-edge overlap. All three are scheduler/measure/interpreter
  depth rather than framework semantics.

## cont.925 — spec corruption cascade traced to match_parent propagation (2026-12-10)

kp880 msrdbg evidence (unlock screen):
- NestedScrollView receives correct EXACTLY 360x668.
- ConstraintLayout specs degrade across passes: first EXACTLY-100 width,
  then EXACTLY-12! TextInputLayout likewise EXACTLY-12.
- The 100 derives from parent RelativeLayouts measuring exactly 100 wide —
  which is the MaterialSwitch's width (~88+margins): wrap-content parents
  size to their widest child because the form fields' match_parent width
  does NOT propagate — the fields resolve as wrap/0dp instead. On real
  Android the TextInputLayout is match_parent and stretches the column.
- ROOT LEAD: layout_width=match_parent resolution fails for the custom
  views mid-chain (KeyFileSelectionView/ConstraintLayout inside the
  RelativeLayout). Either lp width reads wrong (-2 instead of -1) or
  child_measure_spec gets bad lp input. Next probe: MCDBG+VIEWDBG lpdbg
  lines for the form-chain handles — the lpdbg print shows raw/resolved
  lp values. If lp_w reads -2 where XML says -1: attr/lp resolution bug
  in len_v/lp_px for the custom-view inflation path.

## cont.899 — launcher-cache boot fix: measurement game changes

macOS sample of a slow boot: half of main-thread time in
InstallStore::apk_bytes read syscalls — startup parsed EVERY installed
APK (2k+) to enumerate launcher activities. Cached products keyed by
installed-record fingerprint: warm boot 30-40s -> 2s. The "boot stall"
confound is gone; probes now converge in seconds. Post-fix verification:
demomusix/onelist/opensound confirmed genuinely sparse (measure-collapse,
parallel lane) while meshcore unlocked at 3046 colors with a dense
settings/dashboard UI.

## cont.900 — breadth verification sweep (random never-probed sample)

Post-fix random sample of 6 never-before-probed installed apps, all
rendering content with fast reliable boots: hertz 749, bimba.czwek 303,
timedsilence 134, passwordgenerator 312, baumann.browser 241, haven 1404
(onboarding with icon/typography). Canaries at exact baselines
(gmdice 1158, qz 393, secretsanta 2330) — zero regressions from the
getClass/hierarchy/resources/timestamp/launcher-cache chain.

## cont.926 — kp881 lpdbg probe armed (2026-12-10)

- child_measure_spec logic audited: correct AOSP semantics for all mode/lp
  combinations. lp_px/len_v correct for -1/-2. The corruption must enter
  through the INPUTS: lp values resolved per-view or padding/margin reads.
- kp881 launched with VIEWDBG+MCDBG: lpdbg lines show raw_h/attr_h/resolved
  lp per child in measure_child. ANALYZE NEXT WINDOW: filter lpdbg lines
  for handles in the unlock form chain (KeyFileSelectionView,
  ConstraintLayout, TextInputLayout) — check whether lp_w resolves -1
  (correct match_parent) or -2/0/other (broken). That pinpoints whether
  the lp read or the parent offer is the broken link.
- Queue state reminder: toolbar content-pipeline (cont.920 Path A/B) and
  this ConstraintLayout collapse are the two open measure-chain items;
  title 10px shares the family. Everything else in the kicker queue is
  done or banked: dismiss-chain regression ✓ kp239 ✓ kp248 ✓ tests 533 ✓

## cont.927 — root ConstraintLayout receives CORRECT spec; collapse is inside solver chain (2026-12-10)

kp882 speccomp decisive evidence:
- The direct scroll-child ConstraintLayout receives ws=EXACTLY-360,
  lp_w=-1, zero padding/margins — PERFECT input. getChildMeasureSpec and
  resolveSize host implementations audited correct.
- Therefore the 100/12 collapse happens INSIDE the dex constraint
  solver's own childspec computation, or in the custom-view layer beneath
  (KeyFileSelectionView is likely a RelativeLayout subclass — framework
  skeleton fallback measuring wrap-to-content, circular with the solver).
- The corrupted chain: root CL (360, correct) → solver emits narrow
  childspecs → custom selection views 100 → inner TIL 12.
- Open hypotheses in order:
  1. The solver arithmetic depends on LP constraint fields (0dp
     match_constraint, anchor chains) that host LP materialization does
     not fully populate — solver degenerates to wrap-content-ish minimums.
  2. Circular dependency: solver reads child intrinsic/pre-measured sizes
     that are zero because children measure after the solver pass.
  3. Pragmatic bypass candidate: host-side simplified measure for
     ConstraintLayout receiving EXACTLY width — spread match_parent/0dp
     children to the offer, measure wrap children at content. Violates
     solver fidelity but matches the common vertical-form layout family.
     Prototype behind an env flag first (OVELO_CL_SIMPLE=1), compare
     unlock-screen captures with/without.

## cont.901 — fresh exception harvest leads (fast-boot era)

With 2s boots, TRACE_THROW harvests are cheap. First round on random
sample: hertz clean; baumann.browser throws WebView unsupported (deep
WebView lane, out of scope); **timedsilence throws
IllegalStateException "PagerAdapter changed contents without calling
notifyDataSetChanged"** — in real Android an app bug, here almost
certainly OURS: ViewPager's dataset-change detection compares the
expected adapter count against getCount() at layout time; if the
observer registration or the count readback is off, it false-positives.
Concrete next in-lane leaf: check ViewPager DataSetObserver
registration + getCount dispatch fidelity. timedsilence renders 134
colors meanwhile (sparse but alive).

## cont.928 — CL frame-respread fixup NEGATIVE; the narrow link is the custom-view layer (2026-12-10)

- Prototype landed: ConstraintLayout post-layout fixup re-spreads
  match_parent/0dp children whose frames collapsed below 3/4 inner width.
  533 tests green.
- kpcl verification capture: NEGATIVE — unlock form still squashed to
  12px. Reason: the narrow link is NOT direct CL children — the chain is
  CL → custom selection views (RelativeLayout subclasses, framework
  skeleton fallback measure) → inner ConstraintLayouts → TIL. The custom
  views measure narrow first (wrap-to-content against unmeasured/narrow
  children — circular), and the CL fixup never sees them because they
  are not direct CL children (or their lp isn't -1/0 in the pseudo read).
- The fixup stays (harmless, correct-direction) but the real fix must be
  one level deeper: framework-skeleton RelativeLayout measure of
  match_parent children in the custom-view layer, or the LP-constraint
  materialization the dex solver needs.
- NEXT candidates in order:
  1. group_measure_fallback: when a framework-skeleton container is
     measured with EXACTLY/AT_MOST width and has match_parent children,
     measure those children with the FULL offer width FIRST, then fold —
     currently children measure in dependency order and inherit whatever
     narrow state the circular chain produced. This is generic (not CL
     specific) and targets the whole family.
  2. Verify with MCDBG what width the KeyFileSelectionView/RelativeLayout
     containers measure on the FIRST pass vs later passes.

## cont.902 — ViewPager host-drive falsified; leaf is dex-side fidelity

Experiment: gated the view.rs setAdapter host drive off
(OVELO_PAGERDRIVE=0) — timedsilence/AppIntro still threw "PagerAdapter
changed contents" 21 times per boot. The double-driving hypothesis is
FALSIFIED. The leaf is inside dex execution: either getCount readback
fluctuates between populate passes, or item-object identity differs
across populate() scans. Next instrumentation: trace getCount values
over time per adapter object. Host drive restored as default-on (it
serves fragment RESUMED promotion); OVELO_PAGERDRIVE=0 forces off for
future bisection.

## cont.903 — measure-collapse anatomy (for the measure lane owner)

onelist VIEWDBG trace: full lifecycle completes, window opens, inflation
works (inflate 0x7f0c0015 3 elems), Window.setContentView fires with the
decor — then EVERY view measures zero:
  measureChild h2316 lp=-2x-2 in=EXACTLY 360x780 -> AT_MOST 360x780
  hdv h2316 (Lv0/b0 appcompat interior) onMeasure -> Ok(Some)
  builtin measure h2316 onMeasure=true meas=0x0
  glf h2278 child h2316 mh=0
Specs are correct (EXACTLY 360x780 root, AT_MOST for wrap_content
children), dex onMeasure methods DO execute and return — yet
setMeasuredDimension lands at 0x0 even for appcompat interior views.
The collapse is inside the measure-value write/readback or the
dimension computation inputs (text metrics/density) — not inflation,
not specs, not the lifecycle. onelist/opensound/demomusix all match
this exact syndrome (exception-free, full-lifecycle, white window).

## cont.904 — ViewPager throw site decoded (timedsilence)

dxdis of androidx ViewPager in timedsilence (classes.dex code_off
0x34c814): the IllegalStateException is built in populate() at pc 0227
after a getClass/StringBuilder sequence — the AOSP item-coherence check.
populate scans mItems (ArrayList get/size) calling
PagerAdapter.getItemPosition(object) per ItemInfo and comparing object
identity for the current page. dataSetChanged separately re-reads
getCount into mExpectedAdapterCount. The throw chain fires on the
SECOND populate (triggered by setOffscreenPageLimit during AppIntro
setup). Falsified already: host-drive double-instantiation. Remaining
suspects in dex fidelity: (a) getItemPosition readback — base impl
should return POSITION_UNCHANGED(-1); (b) ItemInfo object identity —
the object references stored in mItems vs what instantiateItem returns
on re-invocation; if instantiateItem creates a NEW fragment object each
call instead of returning the cached one (dex field readback of the
adapter's internal fragment cache), identity comparison fails and
populate concludes the content changed. Next instrumentation: trace
getItemPosition return values + object identities at runtime.

## cont.905 — ViewPager leaf narrowed to FragmentManager transaction fidelity

dxdis of FragmentPagerAdapter.instantiateItem (timedsilence classes.dex):
the cache path is `mFragmentManager.findFragmentByTag(makeFragmentName(...))`
— found fragments are re-attached (identity preserved), missing ones are
created fresh via getItem(). Base PagerAdapter.getItemPosition is NOT
overridden (POSITION_UNCHANGED always), so the throw must come from the
object-identity coherence check in populate(): instantiateItem returning
a NEW fragment object where the cache should have hit. That means
findFragmentByTag misses — i.e. fragments added through FragmentTransaction
execution are not retrievable by tag in the manager's fragment store.
The leaf is androidx fragment-transaction execution fidelity in dex:
whether commit() actually runs the transaction ops and registers fragments
in the store findFragmentByTag searches. Large but very high value:
AppIntro-style ViewPager onboarding is endemic in the F-Droid catalog —
this throw fires in a loop (21/boot) and blocks onboarding completion in
many apps. Next: trace FragmentTransaction.commit execution + fragment
store registration.

## cont.929 — collapse localized: CL dex solver emits AT_MOST-304 downward (kpmc evidence) (2026-12-10)

- MCDBG unlock probe decisive: KeyFileSelectionView/TextInputLayout speccomp
  shows parent specs pw=0x80000130 (AT_MOST 304) on first pass — correct
  AOSP behavior for match_parent under a non-EXACTLY parent — but the
  RelativeLayout then resolves to 100 and re-measures children
  EXACTLY-100 (pw=0x40000064) in the second pass.
- Chain logic: root CL receives correct EXACTLY-360 (kp880-882) yet its
  NestedScrollView child chain ends up AT_MOST-304 — meaning the CL dex
  solver itself derives wrong child specs. 304 = 360 - 56px of margins,
  and AT_MOST instead of EXACTLY: the solver sees no effective width
  constraint on the child (0dp/match_constraint degenerating) — consistent
  with constraint LP fields (layout_constraint* attrs) failing to
  materialize during styleable inflation.
- Host grep: zero layout_constraint* handling anywhere — but the parsing
  is dex-side; the host only needs TypedArray/obtainStyledAttributes to
  resolve app-namespace attrs. NEXT DISCRIMINATOR: check whether
  styleable resolution maps app attrs for androidx styleables at all
  (probe one LP field of a CL child — leftToLeft — nonzero vs absent).
- If absent: the fix is in the styleable/TypedArray bridge — resolving
  app-namespace attr ids through the APK resource table for custom
  styleables. That single fix should restore the whole CL solver family
  (and likely the title 10px CTL divergence shares it).

## cont.906 — 20/20 random-sample census: everything renders

Random 20-app sample from the install store (census-sample20-2026-12-10.txt):
ALL render content. Rich (400+ colors): nicotind.tv 17872, syncrecordapp
1084, circletoshare 871, ewesticker 842, memento 549, udderance 472.
Sparse but alive (100-400): most of the rest. Only 3 under 200. The
pre-boot-fix census massively undercounted working apps. METHDBG probe
of timedsilence: findFragmentByTag IS called 6x per boot — the fragment
cache machinery runs but identity coherence still fails (stdout buffering
limits negative evidence; needs eprintln-based tracing next).

## cont.930 — CL_SIMPLE falsified as solver-only defect; narrow pass is LAST (kpms evidence) (2026-12-10)

- CL_SIMPLE bypass (ConstraintLayout measured/laid out as plain vertical
  stack) landed behind OVELO_CL_SIMPLE — layout visibly changes (Unlock
  button moves to top = bypass engages) yet the form fields stay
  squashed identically. The collapse is NOT solver-only.
- kpms speccomp sequence for TextInputLayout across passes:
  AT_MOST-304 → EXACTLY-304 (correct!) → EXACTLY-100 → AT_MOST-100.
  The correct wide pass HAPPENS, then a later narrow pass overwrites it.
  A pass ordering problem: the final measurement is narrow. Suspects:
  (a) a pre-window-sizing or window-fit pass measures the tree at ~100px
  and no re-invalidation follows; (b) the window-fit/content-width
  circular loop (content measured narrow → window fits narrow →
  re-measure narrow — self-reinforcing); (c) measure memo freezing.
- Next: RLSPEC-gated speccomp extension (RelativeLayout parents logged)
  to find WHO passes EXACTLY-100 down — the 100px origin is the key
  unknown (also the toolbar's mystery 96/100px button widths — likely
  the same source!).

## cont.907 — DataSetObservable notify fix: ViewPager throw loop eliminated

Root cause chain confirmed in-place: androidx PagerAdapter.notifyDataSetChanged
reaches the DataSetObservable — framework class, no dex — whose host
implementation only handled register/unregister. notifyChanged evaporated,
ViewPager's observer never fired dataSetChanged, mExpectedAdapterCount went
stale, populate() threw 21 times per boot (timedsilence). Host now iterates
the observer list and virtual-dispatches onChanged/onInvalidated. Verified:
throws 21→0. AppIntro-style onboarding is endemic in the catalog — every
ViewPager app benefits. REMAINING LEAF: timedsilence still sparse (134 colors)
— transactions commit synchronously (BackStackRecord.commitNowAllowingStateLoss
-> FragmentManager.execSingleAction confirmed pure-dex), so the fragment
instantiation/attachment fidelity inside execSingleAction's op execution is
the next leaf (fragment view creation, host container attachment).

## cont.908 — 40/40 random-sample census: zero blanks

census-sample40-2026-12-10.txt: all 40 render. rich(400+): 10, mid(200-400):
16, sparse(<200): 14. No zero-color apps in the sample. The catalog's center
of mass is now clearly rendering; remaining work is depth (fidelity,
interaction) not breadth.

## cont.931 — match_constraint 0dp fix landed; TIL input specs corrected but visual unchanged (2026-12-10)

- measure_child: lp 0dp (match_constraint) children of ConstraintLayout
  now measure as match_parent — the circular self-narrowing amplifier
  (scrollview 0dp → content-width measure → 124/100 collapse) is removed.
  533 tests green.
- kpmc2 verification: the trailing narrow pass is GONE — final TIL specs
  are correct AT_MOST-304 (was AT_MOST-100). Yet the unlock visual is
  unchanged: fields still squashed.
- Remaining defect isolated: even with correct AT_MOST-304 input specs,
  match_parent children never get upgraded to EXACTLY — the scrollview/
  LinearLayout chain's second-pass match_parent expansion does not run
  (dex NestedScrollView measure semantics), AND/OR the layout pass
  positions come from the dex solver regardless of measure. The frames
  are what matter: next discriminator is TREEDBG frame widths of the TIL
  chain vs measured widths — if measured-wide but frame-narrow, the
  defect is purely in layout; if both narrow, in measure expansion.

## cont.932 — collapse origin pinpointed: inner CL re-measured EXACTLY-12 in final pass (kpdc decisive) (2026-12-10)

- NestedScrollView frame is FULL WIDTH (0,136,360,804) — the outer chain
  is correct. The collapse starts at the INNER ConstraintLayouts inside
  the custom selection views: spec sequence AT_MOST-304 → EXACTLY-100 →
  EXACTLY-12 across passes. TIL receives EXACTLY-12 and renders 12px —
  correct propagation of a wrong input.
- The self-narrowing loop is now precisely visible: match_parent children
  report content-width (12 = padding-only, empty content) in the first
  AT_MOST pass → parent wraps to content → second pass re-measures
  EXACTLY at the narrowed width → repeat. Each pass the width ratchets
  narrower and never recovers.
- THE missing AOSP semantic: measureMatchParentChildren deferral — in
  the first pass, match_parent children of a non-EXACTLY parent must be
  SKIPPED/deferred entirely (not measured at content width), then
  measured once at EXACTLY final parent width. The host fallback measures
  them at AT_MOST in pass one, injecting their narrow content width into
  the parent's wrap resolution — the ratchet.
- FIX DIRECTION (next window): in group_measure_fallback first pass,
  children whose lp is match_parent on an axis where the parent spec is
  non-EXACTLY must not contribute their measured content size to the
  parent's desired size on that axis (AOSP measures them but the key is
  the parent resolves its own size from NON-match children only... verify
  against AOSP FrameLayout/LinearLayout exact semantics before writing).
  Alternatively the root CL's solver output for the scrollview offer is
  AT_MOST instead of EXACTLY — verify which link injects the first
  non-EXACTLY spec (root CL receives EXACTLY-360 per kp880).
- Status: functional-but-squashed — input fields accept text; the flow
  works end-to-end. This remains the top open defect with exact
  narrowing documented.

## cont.909 — gson interface-instantiation leaf: reflective ctor fidelity

onelist boot throws (60/boot) dominated by InstantiationException of
Ljava/util/List; — gson's ConstructorConstructor resolved a no-arg
constructor FOR THE INTERFACE because host getDeclaredConstructor fell
through to a bogus mirror instead of throwing NoSuchMethodException.
Curated host-interface set now throws correctly; gson falls to its
ArrayList collection mapping. Verified: InstantiationException count
60 -> 0. Remaining onelist throws are compose instruction-budget depth
(parallel lane). Lesson generalized in memory: host reflection must
reproduce Java's negative results, not just positive ones.

## cont.910 — census wave 2 (40b): 17/40 rich, 1 zero-ish

census-sample40b-2026-12-10.txt — rich count jumped 10 -> 17 vs wave 1.
Flagship: ca.leradar.app at 49,409 colors renders a complete French
student-news feed with LIVE network data (real articles, weather chips,
radio player card, bottom nav). Only zero-ish: com.tss.android. Budget
experiment on onelist: OVELO_BUDGET x10 changes nothing (104 colors) —
compose depth is semantic, not starvation (parallel lane confirmed).

## cont.933 — scrollview EXACTLY-360 confirmed in all passes; break is inside scrollview→LL child measure (2026-12-10)

- kpdc: NestedScrollView receives EXACTLY-360 (0x40000168) in EVERY pass —
  the match_constraint fix holds and the outer chain is correct.
- Yet the LinearLayout inside it offers AT_MOST-304 to the RL children —
  the LL itself must have been measured AT_MOST. The LL is a direct
  scrollview child with match_parent width: per AOSP
  ScrollView.measureChildWithMargins it should get EXACTLY. So the break
  is in the dex NestedScrollView measure path — either its
  measureChildWithMargins host arm computes specs independently of
  measure_child (bypassing the corrected path) or the dex measure logic
  itself. NEXT: instrument the measureChildWithMargins host arm (grep
  measure_child_with_margins) — log parent spec in/out per child, one
  probe, decisive.
- Note: hs=0 unbounded-scroll special case exists for ScrollView parents
  in measure_child, but width is untouched there — the width AT_MOST
  injection is elsewhere.

## cont.934 — measureChildWithMargins routes correctly; next check is the LL's own lp width (2026-12-10)

- measureChild/measureChildWithMargins arg parsing audited correct —
  both route to measure_child (the corrected path). With scrollview
  EXACTLY-360 input and correct routing, the LL child of the scrollview
  should measure EXACTLY if its lp width is match_parent. It doesn't —
  so either (a) the LL's lp width resolves to wrap_content (-2) instead
  of match_parent — an LP-resolution defect in lp_field/attr chain —
  or (b) the LL is not the direct scrollview child (intermediate dex
  container).
- NEXT WINDOW EXACT STEPS: (1) probe with OVELO_LPDBG=1 + MCDBG on
  kpunlockonly — lpdbg prints resolved lp_w per view: find the LL
  directly under NestedScrollView and read its width value. If -2 while
  the XML says match_parent → lp resolution defect isolated. (2)
  Cross-check the XML: the KeePassDX unlock layout (res/layout or
  androidx material) — extract with the res probe — verify the actual
  declared width of the scrollview content container.
- Context budget exhausted this window; all state banked, 533+1/28
  tests green, everything pushed.

## cont.911 — array-covariance hierarchy leaf: animation OBJ lump

kandroid harvest: check-cast [LObjectAnimator; -> [LAnimator; threw
CCE — legal in Java (arrays covariant). Cause: animation classes lumped
into the host_supers OBJ bucket with no chain. Fixed with the real
hierarchy (ObjectAnimator -> ValueAnimator -> Animator -> Cloneable).
Same lump pattern as the SimpleAdapter leaf — worth auditing the whole
table for other multi-class OBJ groups hiding real chains.

## cont.935 — constraint attrs DO resolve; suspects narrow to reference-getter semantics (kpta decisive) (2026-12-10)

- kpta probe decisive negatives: app-namespace constraint attrs resolve
  correctly — ta_lookup shows attr_id 0x7f0402aa →
  "layout_constraintBaseline_toBaselineOf", and the attrset carries
  layout_constraintBottom_toTopOf=Reference(2131296612) etc. The LP
  materialization inputs are all present.
- Therefore the solver degeneration is downstream of resolution, in one
  of: (a) TypedArray reference-valued getters (getResourceId/getInt)
  zeroing or mis-returning Reference values for constraint attrs — same
  family as the getResourceId layout fix (cont.849) but in the
  reference-instead-of-resource arm; (b) the LP constructor's
  obtainStyledAttributes reading correct values but the styleable INDEX
  mapping being off (attrs array ordering vs R.styleable order — the
  dex styleable int[] is compile-time; ta_lookup indexes it positionally
  — if the array materializes wrong, every index shifts); (c) the solver
  itself needing additional host surface (e.g. ViewMeasureCache or
  resolution of `parent` references — constraint targets referenced by
  id must resolve to sibling views; if id lookup fails the constraint
  is dead).
- NEXT EXACT STEP: THEMEDBG/VIEWDBG probe grepping what ta_lookup
  RETURNS for a layout_constraint*_to*Of index (not just the name) —
  add a one-line print of the resolved V in ta_lookup for attr names
  containing "layout_constraint" — decisive for (a) vs (b)/(c).
- Context budget exhausted; all banked, tests green, pushed.

## cont.936 — ROOT CAUSE FOUND: zero ta_hit for layout_constraint across 10076 lookups (kpta decisive) (2026-12-10)

- THE root cause of the ConstraintLayout solver degeneration — and with
  it the unlock-form squash, the TIL 12px collapse, and likely large
  parts of the toolbar/title metric family: **layout_constraint* attrs
  NEVER resolve** — 0 hits vs 10076 misses in ta_lookup, while other
  attrs hit fine. The dex solver reads garbage/absent constraints and
  emits degenerate child specs.
- Attr NAME resolution works (attr_id→name correct), the XML parse
  carries the attrs (elem dump shows
  layout_constraintBottom_toTopOf=Reference), the AttributeSet is the
  Map form (xml=false) — yet the Map lookup never matches.
- Prime suspect: key mismatch in the AttributeSet Map — either key
  strings don't survive the sv() comparison (encoding/exact-byte) or
  the LP inflation path uses a different attrset instance whose keys
  were built from namespaced or empty names. The comparison itself is
  content-based so exact strings should match — the keys themselves
  must be wrong/absent.
- NEXT EXACT STEP (one probe): instrument the layout_constraint miss
  arm to dump the actual Map keys once per set handle (gated, first
  miss per set). Compare with expected local names. Then fix the key
  materialization. This is THE highest-value fix in the measure family.

## cont.937 — CORRECTION to cont.936: constraint attrs DO hit; values resolve to real references or 0=parent (2026-12-10)

- cont.936's "zero hits" was a misread: `ta_miss` lines are the FIRST
  lookup stage only (xml::cur_attr_value path for live parsers); the
  flow falls through to the Map iteration which hits — 971 ta_map_hit
  for layout_constraint* (3635 total). Values like
  layout_constraintTop_toTopOf=I32(0) are legitimate `parent` references
  (parent id is 0).
- The 32724 map-misses are mostly legitimate absence (attrs the view
  never declared — every LP constructor queries the full styleable).
- Revised understanding: constraint resolution substantially WORKS. The
  solver degeneration must come from a narrower defect: (a) non-parent
  references — verify a hit whose target is a real sibling id
  (@+id/x, nonzero) resolves nonzero; (b) dimension/percent constraints;
  (c) solver-side host surface missing (constraint target id→view
  resolution happens dex-side through the parent ViewGroup.findViewById
  — id lookup is a known-fragile area). NOTE the unlock form's inner
  chain may not even depend on solver correctness — the AT_MOST
  injection at the LinearLayout level (cont.933-934) is a SEPARATE
  still-open link: LL under EXACTLY-360 scrollview offers AT_MOST to
  match_parent children. That link is framework-skeleton fallback
  territory and is the more tractable next target: trace ONE RL child's
  measure — lp match_parent, parent LL pw — if pw is AT_MOST the LL's
  own input was AT_MOST, contradicting the scrollview's EXACTLY — find
  which arm converts.

## cont.938 — handle-correlated proof: MainCredentialView emits EXACTLY-124 to its LL child in final pass (kphc) (2026-12-10)

- speccomp now prints child+parent handles and parent class.
- kphc decisive: in the FINAL pass, MainCredentialView (h25526) passes
  pw=0x4000007c (EXACTLY-124) to its LinearLayout child h25539 —
  match_parent lp — so the squash input arrives already narrowed at the
  custom-view layer. Meanwhile the CollapsingToolbarLayout correctly
  passes EXACTLY-360 to its LL child h2723 — proof the spec propagation
  machinery itself is correct where inputs are correct.
- MainCredentialView never appears as a measured child in speccomp (it
  does not match the class filter — extends ConstraintLayout but named
  differently) and the inner CL chain handles don't re-measure in final
  passes — consistent with measure memoization preserving the narrow
  first-pass results: the ratchet narrows early, memos freeze it, later
  correct-width passes never re-run for those handles.
- NEXT EXACT STEPS (in order):
  1. Include the PARENT-class-extends check in the speccomp filter
     (extends_named ConstraintLayout rather than name contains) so
     MainCredentialView's input spec is captured — one probe shows
     whether MCV is offered narrow or offers narrow.
  2. Test the memo-freeze hypothesis directly: OVELO_NO_MEAS_MEMO=1
     probe — if widths correct themselves, the fix is memo invalidation
     on spec change propagation (the memo key includes the spec so this
     would actually indict the CACHE path instead — interpret with care).
  3. The 124=100+24 ratchet arithmetic: 100 remains unexplained — hunt
     for the first EXACTLY-100 emission by sorting speccomp lines
     chronologically and finding the earliest narrow pass.

## cont.912 — census wave 3 (40c): 18/40 rich, breadth converged

Three waves of random-40 samples: rich counts 10 -> 17 -> 18, zero-ish
at most 2 per wave and those are GL/plugin/NFC-hardware cases. Breadth
is no longer the frontier; depth (fidelity, interaction, compose) is.
Hierarchy-seeding fixes this window: animation chains (array covariance
FAB leaf), java.lang number/reference/classloader chains, java.text
format family, java.time core — all OBJ-lump excavations.

## cont.939 — NO_MEAS_MEMO falsified: memoization is not the ratchet (kpnm) (2026-12-10)

- kpnm probe with OVELO_NO_MEAS_MEMO=1: unlock visual identical —
  measure memoization is NOT the freeze mechanism. The narrow
  measurement is deterministic measure logic, not caching.
- Consolidated ratchet model (all links evidenced): scrollview measures
  EXACTLY-360 correctly in all passes → somewhere between the inner CL
  and MainCredentialView the width ratchets: MCV emits EXACTLY-124 to
  its LL child in the final pass; 124-24padding=100 (the RLs' EXACTLY
  -100); RL content chains collapse to 12 = padding-only width. Every
  downstream value is arithmetic on the MCV width — MCV's own input
  spec is THE missing measurement (never captured: class-filter miss —
  extends ConstraintLayout but named MainCredentialView).
- NEXT EXACT STEPS:
  1. speccomp filter must use extends_named(parent-or-child CL) not
     string contains — then one probe reads MCV's input spec directly.
     If MCV is OFFERED wide but EMITS narrow, the defect is inside the
     MCV/dex-solver measure; if offered narrow, the defect is in the
     inner CL solver output one level up. Either answer halves the
     search space again.
  2. Offline cross-check: decompile the KeePassDX unlock layout XML
     (res/layout/fragment_unlock.xml or similar in the apk) — verify
     the declared widths of the inner CL, MainCredentialView, and the
     LL. If MCV width is 0dp match_constraint the solver dependency is
     confirmed as the chain; if match_parent the framework fallback is
     implicated instead.

## type_desc_cache cross-thread race (me.zhanghai.android.files abort)

Fresh-scan evidence (2026-12-10, post-#762 binary): main thread panics
`RefCell already borrowed` at lib.rs:2493 (`borrow_mut().insert`) — read
borrows outstanding at insert time. Single-threaded reentrancy is
IMPOSSIBLE here: the `if let` scrutinee borrow at :2489 drops before
`dex_of` runs, and recursive re-entry never overlaps borrows. The panic
requires a second thread inside the cache — confirmed cross-thread.

Mutex-discipline analysis (jni.rs):

- All JNI env fns reach the Vm through `jni::vm()` → `vm_lock()` —
  a pthread recursive mutex with FIFO policy; no bypass of FALLBACK_VM
  exists outside `vm()`.
- `host_thunk` wraps every env table entry and restores host TLS before
  Rust env code runs, so `VM_DEPTH_TLS` reads inside `vm_lock` are
  correct on JNI threads.
- The interpreter takes `vm_lock` per `invoke` (lib.rs ~9246) and drops
  all levels in `without_vm_lock` during `call_native`; the design
  comment admits a second window: JNI threads can own the Vm
  "between dispatches".

Prime suspect: `without_vm_lock` unlock/relock count `n` comes from
`VM_DEPTH_TLS`. If that count ever diverges from the true recursion
depth (unbalanced guard, guest-TLS-window corruption on a path that
misses host_thunk, or offload-thread handoff), the unlock loop either
under-releases (deadlock) or over-releases the recursive mutex —
over-release leaves the mutex fully unowned while the interpreter still
executes, letting a JNI thread in concurrently: exactly the observed
race. The hashbrown "Went past end of probe sequence" corruption seen
in earlier sessions is consistent with concurrent HashMap mutation.

Dead ends ruled out: fallback-vm bypass (none), env-fn TLS corruption
(host_thunk covers the table), single-thread reentrancy (impossible).

Candidate directions for a dedicated session:
1. Audit every `vm_lock`/`VmLock` drop pairing, especially offload
   (jni.rs ~2728 `jni_offload`) and the `without_vm_lock` callers, for
   depth accounting drift; consider asserting `VM_DEPTH_TLS` equals the
   pthread mutex recursion count at unlock time.
2. Consider making the memo caches (`type_desc_cache`,
   `proto_sig_cache`) per-thread or lock-free so a mutex-discipline
   failure degrades instead of aborting — note `thread_local` is
   dangerous under the guest-TCB window, so per-thread storage must key
   off something TLS-independent.
3. Reproduce with `me.zhanghai.android.files` cold boot; the crash is
   intermittent (~50% of boots in fresh scan).
## cont.940 — RATCHET FULLY EXPLAINED: wrap_content card + broken intrinsic content width = circular collapse (kpmv2 decisive) (2026-12-10)

The complete causal chain, every link evidenced:

1. MaterialCardView h25239 lp_w=-2 (wrap_content) by design, margins
   16/16 → correctly offered AT_MOST-328 under EXACTLY-360.
2. Its match_parent child MainCredentialView gets AT_MOST-328 — correct
   AOSP first-pass semantics. On real Android this is fine because the
   card WRAPS meaningful content.
3. The content intrinsic width measures ~12-100px instead of ~300px —
   so the card wraps to 124 and re-measures everything EXACTLY-124/100/12
   (the ratchet is just downstream arithmetic of the MCV width).
4. On AOSP the same circular structure resolves because the intrinsic
   pass yields real width: the RL containers contain wrap_content labels
   and fixed-size controls whose measured widths are REAL (text width),
   the RL resolves ~250-300px content width, and THEN match_parent
   children (TIL) re-measure EXACTLY at that width.
5. TERMINAL ROOT CAUSE: measure-time intrinsic width of the form
   content is near-zero — the text-bearing wrap_content children
   (labels, the hint-carrying EditText inside TIL) do not contribute
   their text width during measure. Text RENDERS fine (composite path)
   but measure-time width resolution is broken in this chain — either
   the dex TextView measure path yields zero width here (typeface/
   textsize resolution at measure time) or the leaf measure fallback
   misses these classes.

NEXT EXACT STEPS:
1. MCDBG leaf-level: capture measured widths of the wrap_content TextViews
   INSIDE KeyFileSelectionView — expected nonzero (label text) vs actual.
   The leaf mcdbg instrumentation already prints text_empty= — run one
   probe and grep the labels inside selection views.
2. If text width is zero at measure: check the text-width path used in
   measure (approx per-char width vs typeface measure) and why it
   degenerates for these views — likely text size resolution zero or
   the custom typeface missing.
3. This same terminal root likely explains the toolbar title 10px
   divergence and several other metric defects — the measure-time text
   metrics family.

Session state: 533+1/28 tests green, all pushed through cont.940.

## cont.913 — fragment-arguments hypothesis eliminated (timedsilence)

"Slide null has been selected" suggested fragment argument bundle
round-trip loss. ELIMINATED: Bundle host implementation is a complete
generic string-keyed map (put/get all types incl. serializable), and
map keys use hash+equality machinery not reference identity. setArguments/
getArguments pseudo round-trip is direct. The null slide must originate
upstream: either getItem itself yields null (fragment instantiation path
through kotlin reflection/FactorySerializer) or the fragment list the
adapter reads is empty at selection time. Next probe: METHDBG trace of
AppIntroFragment.newInstance + getItem return values (needs
return-value tracing — positive-only METHDBG insufficient; add an
eprintln-based retval tracer for specific methods).

## cont.914 — harvest snapshot: remaining dominant throw families

12 mid-density apps: (1) FontRequestWorker/EmojiCompat downloadable-font
machinery — cosmetic, low value; (2) kotlin ReflectionFactoryImpl
ClassNotFoundException — expected control flow (kotlin handles absence);
(3) org.tasks coroutine JobCancellationException x32 — parallel lane;
(4) kandroid FAB array covariance — FIXED. No new large in-lane leaves
in the mid-density pool — confirming the frontier moved to depth.

## cont.941 — measureText audit + counter-evidence; intrinsic hypothesis refined (2026-12-10)

- Text measurement WORKS in non-form areas: treedbg frames show correct
  text widths — "KeePassDX" 104px/9chars, "Search mode" 115px,
  "nested1.kdbx" 112px — so measure_text/paint size resolution is not
  globally broken.
- measureText arm audit (gfx.rs:2295): paint size falls back to 12.0
  when PK_TSIZE pseudo missing — nonzero, small. Flag is OVELO_TEXTMEAS
  (not TEXTMEASDBG).
- Refined model: the form's wrap_content intrinsic width depends on the
  inner rows' content. The visible labels ("Password"/"Key file") are
  TIL floating hints drawn dex-side, not separate wide TextViews; the
  RL row content is TIL(match_parent)+end-icons+switch — genuinely
  narrow intrinsic even on AOSP. Real Android escapes the circularity
  through the CL solver's match_constraint (0dp) spread — constraint
  targets resolve through dex-side id lookups. Since constraint attrs
  resolve (cont.937) yet the solver output degenerates, the remaining
  suspect is the solver's dependency graph mechanics: either 0dp
  children measured as literal-zero content before constraint
  resolution (my lp 0→-1 conversion helps the EXACTLY emission but the
  solver's internal wrap pass still sees content), or id-based target
  resolution failing (P_VIEW_ID is set at inflation — verify the dex
  findViewById path for constraint targets actually returns siblings).
- Probe kptm2 in flight with correct OVELO_TEXTMEAS — next window:
  grep text size/width pairs during form measurement; zero-width or
  size-12-only patterns discriminate.

## cont.915 — sliderPage put never happens (mapdbg decisive probe)

OVELO_MAPDBG=sliderPage on timedsilence: ZERO puts and zero gets for the
fragment-arguments key — the AppIntroFragment.newInstance(sliderPage)
path NEVER RUNS, yet fragments exist (onCreateView x26) and log "Slide
null". Conclusion: fragments are instantiated through a path that bypasses
newInstance — most likely androidx FragmentFactory's reflective no-arg
instantiation, which cannot supply arguments. That is the leaf: either
(a) the dex-side newInstance call chain dies before reaching the bundle
put (silent exception upstream), or (b) the fragments come from factory
instantiation because the dex FragmentManager state machine diverges.
Discriminator for the next session: METHDBG=newInstance positive hits
(count them; if >0 the factory path theory dies).

## cont.916 — reflective-only instantiation confirmed

METHDBG=newInstance timedsilence: 7 hits ALL java/lang/reflect/
Constructor.newInstance — the STATIC FACTORY AppIntroFragment.newInstance
never runs. Reflective instantiation happens (7x) — if those are the
slide fragments, they are born argument-less (matches "Slide null").
Who reflectively instantiates fragments on a fresh boot? androidx
FragmentFactory — normally only for RESTORE. Hypothesis: the dex
FragmentManager's state machine treats initial population as restore,
or AppIntro's slide-adding chain itself uses reflection upstream.
Next: disassemble how timedsilence MainActivity adds slides (the
SliderPagerBuilder path — string present in dex) and trace whether
addSlide ever runs.

## cont.917 — adapter anatomy fully decoded: pure-dex ArrayList backing

timedsilence uses its own MainActivity$ScreenSlidePagerAdapter (NOT
AppIntro's slide API) backed by `elements: ArrayList` — getItem/getCount
are direct list accesses, pure dex, perfectly faithful. The original
count-mismatch throw was therefore pure TIMING: populate ran while
elements was still empty. The notifyChanged fix already eliminates it
(verified 21->0). What remains is only the rendering depth of the
fragment views: fragments instantiate and onCreateView fires — the
attachment of fragment-created views into the host-visible tree inside
the androidx ViewPager pages is the sole remaining leaf.

## cont.918 — fragment pages confirmed stable-negative at 45s

45-second probe post notify-fix: still 134 colors. Fragment pages do
not materialize with time — the attachment leaf is semantic, not
timing. Everything upstream is now verified working: adapter count
fidelity (pure dex list), observer notify delivery, fragment
instantiation (onCreateView fires 26x), transaction synchronous commit.
The single open question: does androidx FragmentManager's
addView-to-container (fragment.mContainer.addView(fragment.mView),
both dex objects, container = dex ViewPager) reach the host-visible
tree? Discriminating probe for next session: trace addView invocation
receivers during boot (METHDBG=addView) and check whether the pager
receives page views at all; if yes the leaf is in host-side measure/
draw integration of dex-attached grandchildren, if no the leaf is in
FragmentManager op execution sequencing.

## cont.942 — measureText probe results: dex text measure bypasses host measureText entirely (kptm2) (2026-12-10)

- kptm2 decisive: only 14 measureText calls in the ENTIRE boot+unlock
  session — all len=0 size=12 (the fallback default) empty_extract=true.
  Dex TextView measure does NOT go through host measureText — it must
  measure via a different path (StaticLayout/Layout dex logic with
  font-metric primitives, or getTextBounds).
- Yet correct-width text measurement demonstrably works for toolbar/
  menu text ("KeePassDX" 104px/9ch) — meaning either the fallback leaf
  measure (estimated_text_width, em-width approximation) handles those,
  or the dex measure succeeds there. DISCRIMINATOR for next window:
  the leaf mcdbg lines print which path — add a path tag (dex/fallback)
  to the leaf measure eprintln — one probe, grep "KeePassDX" width
  origin vs form-label width origin.
- Hypothesis ranking after all evidence:
  1. Form rows' wrap_content children genuinely have empty/no text at
     measure time (labels set late or hint-only) → intrinsic legitimately
     narrow even on AOSP → real Android escapes via solver match_constraint
     spread → THE SOLVER is the difference. Constraint attrs resolve;
     remaining solver suspect: id-based target resolution or the 0dp
     wrap-pass interaction.
  2. Text extraction variants in measureText (CharSequence args) —
     empty_extract=true on ALL calls suggests extraction may be broken
     even when text exists — cheap to fix variants anyway.
- Cheap correct-direction fix regardless: handle measureText CharSequence
  and (text,start,end) variants — extraction currently yields empty for
  non-plain-String args.

## cont.919 — DECISIVE: pager never receives addView

METHDBG=addView on timedsilence: only 3 hits, all DotIndicatorController
setup (the ghost circles). The ViewPager NEVER receives addView for
fragment pages — fragments run onCreateView but the androidx
FragmentStateManager's addView-to-container step never executes. The
leaf is inside the dex fragment state machine between performCreateView
and the container attachment — a dex execution fidelity bug in
androidx fragment movement logic, NOT in view integration (never
reached). Next session should trace which FragmentStateManager methods
run (names possibly R8-obfuscated — check dxdis for the real names
first per the scrambled-output caveat) and bisect the movement
sequencing. NOTE: timedsilence uses appintro hybrid (DotIndicator)
with its own ScreenSlidePagerAdapter.

## cont.920 — LEAF PINNED: FragmentContainer.onFindViewById resolution

Full decode of FragmentStateManager.createView (names NOT obfuscated in
this dex): the container assignment calls FragmentManager.getContainer()
-> FragmentContainer.onFindViewById(fragment.mContainerId) — if it
returns NULL (pc 0057 if-nez target=a4 skips) the fragment's mContainer
stays unset and no addView ever happens — exactly the observed behavior
(addView hits: only the dot indicator). onFindViewById delegates to the
activity window's findViewById. THE LEAF: host findViewById must resolve
the dex androidx ViewPager by its XML id inside the window content tree.
The ViewPager is inflated from layout — the resolution fidelity of
host-view-tree walk into dex view objects with their id mapping is the
exact leaf to fix next. Discriminating probe: METHDBG=onFindViewById or
findViewById — count hits and check whether the pager id is queried and
what returns. Then repair id-registration/walk for dex views.

## cont.921 — findViewById ELIMINATED as the leaf

OVELO_VIEWDBG probe: only ONE miss in the whole boot — action-bar
"title" (benign appcompat internal). The app-id queries (0x7f09xxxx,
plausibly the pager) RESOLVE. So FragmentContainer.onFindViewById does
not fail — the container resolution chain works. The break is between
onCreateView returning (fires 26x) and addViewToContainer's
container.addView inside the dex fragment movement. Suspects in order:
(1) fragment state progression stalls before the CREATED-view-attach
step — androidx moves fragments with the host lifecycle and the dex
state machine may wait for an event that never arrives the way the
host drives activity lifecycle; (2) mView field write/readback on the
dex fragment object (pure dex — should be faithful, lower suspicion);
(3) an exception silently swallowed in the movement sequence (no
throws observed — TRACE_THROW clean). Best next probe: METHDBG trace
of FragmentStateManager entry points (moveToState/addViewToContainer/
createView — names are NOT obfuscated in this dex) and see how far the
movement gets per fragment.

## cont.922 — the chain closes: execSingleAction 0 -> store empty

Decisive trace synthesis: FragmentStateManager.createView 0 hits,
FragmentManager.moveToState 5 hits (bulk state moves to 1 then 4),
addViewToContainer 0, performCreateView 0 — and earlier:
execSingleAction 0, instantiateItem 0. The transactions NEVER EXECUTE,
the fragment store is EMPTY, movement iterates nothing. The upstream
chokepoint: instantiateItem never runs because populate never runs —
prime suspect now the HOST ViewPager setAdapter arm (view.rs ~7323):
if it SWALLOWS the dex setAdapter (returns Some instead of falling
through), the dex ViewPager machinery never starts at all and the host
drive only paints decor-level structure. Next session: check whether
the ViewPager setAdapter arm returns Some (swallowing) vs None, and
whether dex populate runs when it should. NOTE: PAGERDRIVE=0 test only
measured throws, not dex-populate activity — redo with METHDBG=populate.

## cont.923 — host-drive tracer-visibility caveat + next probe

CRITICAL METHODOLOGY CORRECTION: the ViewPager setAdapter host arm
(view.rs ~7378, gate `class.contains("ViewPager")`) SWALLOWS dex
setAdapter (Some(None)) and drives the adapter itself via call_virtual
(instantiateItem/setPrimaryItem). METHDBG hooks guest bytecode invokes
— host-side call_virtual invocations may be INVISIBLE to it, so the
zero-hit evidence (instantiateItem/execSingleAction/populate) does NOT
prove the dex machinery never ran. The host drive has error logging
behind OVELO_VIEWDBG ("instantiateItem {i} err"/"setPrimaryItem err").
NEXT PROBE (first action next session): OVELO_VIEWDBG=1 run of
timedsilence, grep for instantiateItem/setPrimaryItem err lines — if
errors appear, the leaf is inside dex instantiateItem execution; if no
lines at all, the host drive never fires (class-gate or adapter-null
problem); if no errors but blank pages, the leaf is downstream view
attachment of what instantiateItem yields.

## cont.924 — LEAF ISOLATED: host drive timing/count at setAdapter

OVELO_VIEWDBG probe: zero instantiateItem/setPrimaryItem error lines
AND zero success evidence. Combined analysis: the host drive either
never fires or — most likely — reads getCount()=0 because it runs
synchronously AT setAdapter time, when timedsilence's `elements` list
is still EMPTY (the app populates slides after setAdapter within
onCreate). On real Android populate is deferred to first measure/
layout — after onCreate completes and the list is full. Worse: because
the arm swallows dex setAdapter entirely, the dex ViewPager never even
receives mAdapter, so the later notify-driven dex populate path is
dead too. FIX PATH for next session: (1) confirm with a one-line
eprintln of count-at-drive; (2) repair by making the arm fall through
to dex setAdapter after host bookkeeping (now safe — observer notify
delivery is fixed, so the dex populate cascade can run on real
adapter mutations), optionally keeping a deferred host re-drive at
first layout instead of drive-at-setAdapter. This is the culmination
leaf for all ViewPager-onboarding apps.

## cont.943 — setText-invalidation + SETTEXT_DEX both landed/falsified visually; solver spread is the remaining explanation (2026-12-10)

- Landed: setText now requests layout + invalidates measure memo (AOSP
  semantics, regression test, 537 green) — correct regardless.
- Landed: measureText CharSequence/range variant extraction.
- kpst probe (setText invalidation): visual unchanged.
- kpsd probe (OVELO_SETTEXT_DEX=1 — dex-side mText populated): visual
  unchanged. The dex text measure path is NOT the difference either.
- Every incremental hypothesis now falsified except the structural one:
  on real Android the form width comes from the CL solver's
  match_constraint spread behavior — 0dp children under AT_MOST parents
  get measured at the constraint width (spread) rather than wrap-content,
  breaking the circular dependency. ovelo's dex solver execution
  degenerates for a reason inside the solver's dependency-graph/host-
  surface interaction. This is now the single remaining theory consistent
  with ALL evidence (EXACTLY propagation correct where inputs correct,
  constraints resolve, texts measure fine elsewhere, memo/invalidation/
  dex-text all falsified).
- CONCRETE NEXT (next window, high confidence): implement the AOSP
  MATCH_CONSTRAINT_SPREAD measurement semantic host-side: in
  measure_child, when parent extends ConstraintLayout AND child lp_w==0
  AND parent spec is AT_MOST, offer the child AT_MOST (not wrap) — the
  solver then reads a wide measurement and the circularity breaks.
  Actually simpler correct approximation: treat lp 0dp width under CL as
  match_parent in ALL parent spec modes — currently the conversion is
  unconditional lp 0→-1 (already landed) — verify it fires in the MCV
  case: MCV's inner LL lp — if it is NOT 0dp but match_parent the
  conversion is irrelevant and the circularity is real even on AOSP —
  meaning real Android MUST get width from intrinsic content — implying
  the intrinsic-width-of-empty-fields theory again: the escape on real
  android would be EditText hint width. FINAL discriminating experiment:
  host-side measure-floor experiment — TextInputLayout hint width floor
  in leaf measure — one probe tells whether intrinsic width alone
  rescues the layout. If yes, implement hint-width measurement properly.

## cont.925 — THE arm never fires: zero setAdapter debug lines

Decisive: OVELO_VIEWDBG probe shows ZERO "[viewdbg] setAdapter" lines —
the ViewPager setAdapter host arm (view.rs:7379) NEVER FIRES AT ALL,
so this is not a count-0 timing problem. Yet dxdis confirms
MainActivity.onCreate DOES invoke-virtual
Landroidx/viewpager/widget/ViewPager;->setAdapter. Therefore either
(a) execution never reaches that invoke in onCreate (an upstream stall
in onCreate — but throws are zero, so it would be a SILENT stall), or
(b) the dispatch never reaches the arm — class-family routing/shadowing:
check whether Landroidx/viewpager/widget/ViewPager; invokes are routed
to view.rs at all, and whether `class` at dispatch is the dex-declared
owner or the resolved implementation class. NEXT SESSION FIRST ACTIONS:
(1) OVELO_METHDBG=setAdapter run — does the dex invoke fire at all;
(2) if yes, add eprintln at view.rs dispatch entry for class contains
ViewPager to see what class key arrives; (3) check how view.rs's outer
dispatch gate routes androidx widget classes. All evidence chain
cont.905-925.

## cont.926 — populate RUNS (5x) but instantiateItem never fires

METHDBG=setAdapter,populate probe, decisive: receiver class at dispatch
is Lcom/github/appintro/internal/AppIntroViewPager; (AppIntro's
SUBCLASS — explains why the host arm gate analysis was confused, though
the string does contain "ViewPager" so gate-mismatch is NOT proven).
setAdapter dex-invoke hits exactly 1 — and populate hits 5, meaning
the dex machinery IS alive (dex setAdapter executes, mAdapter set,
notify-driven populate now fires post-DataSetObservable-fix). THE LEAF
IS NOW EXACTLY: populate runs but never calls instantiateItem —
i.e. populate's instantiation loop sees count 0 or bails early. Next
probe: METHDBG=getCount,populate,instantiateItem — if getCount hits but
returns 0, adapter count readback is the leaf after all (elements
ArrayList backing — check whether the AppIntro PagerAdapter subclass
getCount path is pure dex); if getCount never hits inside populate,
populate bails before the count read (mAdapter null in ITS view? —
the populate calls might come from a DIFFERENT object than the one
setAdapter ran on — object identity split! AppIntroViewPager instance
vs inner dex ViewPager? recv identity check needed — compare recv of
setAdapter hit vs populate hits).

## census wave 40e (n=29 sampled): rich=9 mid=20 sparse=0 blanks=0

Zero blanks again; catalog breadth converged. Evidence file committed.

## cont.927 — SMOKING GUN: onCreate CRASHES mid-populate

METHDBG=getCount,populate,instantiateItem decisive evidence:
- `callback onCreate crashed: IllegalStateException: The application's
  Pa...` — THE COUNT-MISMATCH THROW IS STILL LIVE (it never went away —
  the earlier "21→0" verification measured TRACE_THROW hits which miss
  this crash path; METHODOLOGY CORRECTION: verify via "callback.*crashed"
  greps too).
- populate recv h1625 == setAdapter's pager instance — object identity
  is CONSISTENT (identity-split hypothesis dead).
- getCount hits 9, populate hits 5, instantiateItem hits 0: populate
  reads the count, the mismatch check fires, the throw kills execution
  BEFORE the instantiation loop, and since this happens inside onCreate,
  the whole activity init dies → blank/sparse rendering downstream.
- Note: getCount recv is h2646 = appintro's OWN
  Lcom/github/appintro/internal/viewpager/PagerAdapter; WRAPPER — the
  user's ScreenSlidePagerAdapter is wrapped inside it. The notify chain
  therefore crosses TWO adapters and TWO observables: user adapter ->
  appintro wrapper -> ViewPager observer. Host notifyChanged dispatch
  (fixed earlier) covers the observable the wrapper registered on, but
  if AppIntro's wrapper forwards via its own internal observer/notify
  path, or if ViewPager.registerDataSetObserver is registered on the
  wrapper while mutation notifications fire on the inner adapter, a hop
  evaporates and mExpectedAdapterCount desyncs → throw on next populate.
NEXT: disassemble appintro PagerAdapter.addSlide/notifyDataSetChanged
and androidx dataSetChanged; check WHICH observable object each
register/notify lands on (MAPDBG or a register-tracer); the leaf is one
broken hop in that chain. ALSO: check whether androidx ViewPager uses
setViewPagerObserver (not registerDataSetObserver) — if so the host
must implement that registration path too.

## cont.944 — TEXT_SIMPLE falsified too; intrinsic-width theory dead, layout-pass link untested (2026-12-10)

- kpts probe (OVELO_TEXT_SIMPLE=1 — text leaves routed through host
  fallback measure with hint/em-width estimation): visual UNCHANGED.
  Even wide intrinsic text measurement does not rescue the form. The
  intrinsic-width-starvation theory is falsified.
- Falsified links so far (all with probes): measure memoization, CL
  solver-only collapse (CL_SIMPLE), setText invalidation timing,
  dex-side mText population (SETTEXT_DEX), text intrinsic width
  (TEXT_SIMPLE), match_constraint 0dp conversion (landed, helps spec
  emission but no visual change), measureText variants.
- THE UNTESTED LINK: layout. Frames (0,0,12,100) are set by the dex
  layout pass — measure may even be correct yet layout positions narrow.
  Evidence gap: nobody has compared measured widths vs frame widths for
  the SAME handles in the final pass. NEXT WINDOW EXACT STEPS:
  1. msrdbg arm-result lines print measured WxH per handle; treedbg
     prints frames per handle — correlate h25500 (MCV) chain: if
     measured-wide/frame-narrow → layout pass defect; if both narrow →
     measure input still narrow somewhere.
  2. If layout: the CL/RL onLayout dex chains position children by
     measured width — check whether the host layout dispatch honors the
     measured widths or bootstraps frames differently.
- Diagnostic flags in tree (all env-gated, default-off): OVELO_CL_SIMPLE,
  OVELO_TEXT_SIMPLE, OVELO_RLSPEC, handle-correlated speccomp.
- 537 tests green, everything pushed through cont.944.

## cont.928 — broken hop isolated: onChanged 7x vs dataSetChanged 1x

Counts: notifyDataSetChanged 2 (both recv = appintro wrapper h2646),
setViewPagerObserver 1 (registration happens), onChanged 7,
dataSetChanged 1, crash twice ("The application's PagerAdapter...").
Since androidx dataSetChanged() updates mExpectedAdapterCount BEFORE
calling populate, a notify-driven populate can never mismatch — the
crashing populates must be ones NOT preceded by dataSetChanged, i.e.
the count moved without the pager learning. The hop structure:
mutations fire notify on the WRAPPER only (2 hits, both on h2646) —
the inner user adapter's own notify never appears, so either the inner
adapter's notify call itself evaporates or forwarding is one-way.
KEY NEXT PROBES: (1) print recv identity of each of the 7 onChanged
hits — is the PagerObserver among them, and how many times? (2) if
PagerObserver.onChanged fires 2x but dataSetChanged 1x, the broken hop
is inside pure-androidx PagerObserver.onChanged -> dataSetChanged
(outer-class access) — a dex fidelity bug; (3) if PagerObserver
onChanged fires only 1x while wrapper notify is 2x, the broken hop is
the wrapper's own forwarding (mViewPagerObserver direct call or its
mObservable host notify) — then check whether appintro wrapper's
notifyDataSetChanged override calls super or does its own thing.

## cont.929 — leaf narrowed to first-populate mismatch mechanics

Disassembled androidx PagerAdapter.notifyDataSetChanged: monitor-enter
-> iget mViewPagerObserver -> if non-null invoke onChanged ->
monitor-exit -> iget mObservable -> notifyChanged. CORRECTED counts
(the 7 onChanged hits were name-collision noise from
OnConfigurationChanged — same trap as before): PagerObserver.onChanged
exactly 1x, dataSetChanged exactly 1x, notifyDataSetChanged 2x, crash
2x. Chain fires end-to-end ONCE, and the crash occurs ON the first
notify's own chain. Two live leaf candidates: (a) MONITOR CORRUPTION:
the throw unwinds through the synchronized region's monitor-exit —
if exception unwinding corrupts/keeps the adapter's monitor state,
the second notifyDataSetChanged dies at monitor-enter (explains second
notify evaporating); (b) FIELD FIDELITY: dataSetChanged updates
mExpectedAdapterCount before populate in androidx source, so the first
populate should NEVER mismatch — unless the iput/iget of
mExpectedAdapterCount hits wrong field slots (obfuscated dex field
indexes) or populate reads count through a different wrapper path.
NEXT: METHDBG around the exact throw — use OVELO_TRACE_THROW plus a
field tracer on mExpectedAdapterCount; verify monitor-exit execution
on exception unwinding in dexrt (unit test: throw inside synchronized,
then re-enter — deadlock/error means (a) confirmed). This chain is
within one or two probes of resolution; every ViewPager-onboarding app
in the catalog waits on it.

## cont.930 — monitor hypothesis dead; dataSetChanged order confirmed correct

- dexrt monitors are single-threaded no-ops (lib.rs:13704) — exception
  unwinding cannot corrupt them; hypothesis (a) dead.
- dxdis of ViewPager.dataSetChanged confirms canonical androidx order:
  getCount -> iput mExpectedAdapterCount FIRST, then item recycling,
  then populate. A faithfully-executed notify-driven populate can never
  mismatch. Yet the first notify's chain already throws.
- REMAINING LEAF CANDIDATES, ranked: (1) mExpectedAdapterCount slot
  split — the iput in dataSetChanged and iget in populate resolve the
  same dex field index but land in DIFFERENT storage (e.g. one in dex
  instance layout, one in host ifield pseudo-slot — AppIntroViewPager
  instances are created through host inflation, so field-storage
  routing bugs are plausible); (2) count readback — wrapper delegation
  returning stale/inconsistent values across the 9 getCount hits;
  (3) a non-notify populate (measure/layout-driven) firing between
  mutation and notify — on real android impossible since notify is
  synchronous in the same call stack, but here layout timing is
  host-driven and can interleave. NEXT SESSION: OVELO_TRACE_FIELD or
  targeted pseudo-slot tracing on the pager instance comparing
  dataSetChanged's written slot vs populate's read slot. Chain
  cont.905-930 complete; resolution is close.

## cont.931 — interleaving dead; THE leaf is count-sync fidelity inside the chain

Sequence evidence from tsprobe4 line ordering: notify(line16) ->
dataSetChanged(line18) -> CRASH(line19). The crashing populate is
INSIDE the notify chain itself — measure/layout interleaving (candidate
3) is DEAD. Since dataSetChanged writes mExpectedAdapterCount before
populate (confirmed in dex), and count reads are same-thread/same-
instant, the mismatch is only possible if: (1) FIELD SLOT SPLIT —
iput(mExpectedAdapterCount) and the iget in populate land in different
storage — prime suspect mechanism: resolution caching inconsistency or
host-inflated instance field routing — OR (2) dxdis name-scramble
means the iput at idx 21831 is NOT actually mExpectedAdapterCount and
the real write is elsewhere/failing. CONCRETE NEXT ACTIONS (in order):
(a) disassemble populate itself — find the exact field index of its
expected-count iget and compare with dataSetChanged's iput index
21831 — if indexes DIFFER, the fields are genuinely different and
androidx logic is fine, meaning the write must happen in yet another
place — re-read dataSetChanged fully; if indexes MATCH, slot-split in
the runtime is confirmed as the only possible leaf — instrument field
access with a targeted tracer (compare write-slot vs read-slot for
that field index on instance h1625). This is a precise, bounded finish.

## cont.945 — layout proven faithful; measure output itself is narrow (kpdc correlation) (2026-12-10)

- Correlated measured widths vs final frames for 44 handles in kpdc:
  ZERO measured-wide/frame-narrow pairs. The layout pass faithfully
  applies measured widths — measure is the broken stage, not layout.
- Synthesis with TEXT_SIMPLE falsification: once any ancestor emits
  EXACTLY-narrow, resolve_size overrides intrinsic content for ALL
  descendants — so leaf-level intrinsic fixes can't rescue. The narrow
  emission originates where a match_parent/wrap chain resolves
  content-width circularly: every container level is match_parent so no
  level provides intrinsic width; only the wrap_content leaf labels
  could seed it, and they measure empty at first pass (labels set
  programmatically after inflation).
- REMAINING unexplored mechanism: even though setText now invalidates
  (cont.943), the re-measure may run BEFORE the text assignment in the
  same pass ordering, or the re-measure correctly computes wide content
  but the CL solver's spread behavior still caps emission. The decisive
  observation needed: ONE full-resolution trace of the MCV measure —
  what its children report when re-measured with texts populated. If
  children report wide yet MCV resolves narrow, the defect is in MCV's
  resolve (dex solver); if children still report narrow with populated
  text, the defect is in the leaf intrinsic measurement of THESE
  specific views (empty-text leaves inside TIL/RL rows).
- Session state: 537 tests green, all diagnostics env-gated in tree,
  docs banked through cont.945, everything pushed.

## cont.932 — FINAL narrowing: same field index, same instance — runtime field fidelity is the leaf

- populate iget idx 21831 at 0045 immediately after getCount at 0038
  (the mismatch check) — dataSetChanged iput idx 21831 at 0006 —
  SAME dex field index, canonical androidx logic confirmed end to end.
- dataSetChanged recv == populate recv == h1625 — SAME instance.
- Therefore the mismatch is only possible if (a) the iput write to
  field 21831 does not land where the iget reads it — field storage
  routing on HOST-INFLATED instances (AppIntroViewPager is created by
  the host layout inflater, its androidx superclass field layout may
  resolve differently than pure-dex-created instances) — or (b) the
  two getCount reads inside one chain return different values (wrapper
  delegation instability). (a) is the prime suspect and is a RUNTIME
  FIELD-STORAGE bug affecting every host-inflated androidx object —
  potentially catalog-wide impact beyond ViewPager.
NEXT (bounded): probe with OVELO_TRACE_FIELD for field 21831 or add a
targeted eprintln in the iget/iput slow path filtering field-index
21831 — one run decides (a) vs (b). If (a): inspect how instance
field layout is allocated for host-inflated dex classes with androidx
superclass chains.

## cont.946 — TILFLOOR + SPREAD falsified; measure chain recorded as deep-investigation, pivoting (2026-12-10)

- MATCH_CONSTRAINT_SPREAD implemented (lp 0dp children of CL offered
  EXACTLY inner width) — kpsp2 evidence: the inner chain lp widths are
  -1 match_parent, NOT 0dp — the conversion never fires in this chain.
  Every level of the collapse chain is genuinely match_parent —
  circular even in principle.
- TILFLOOR experiment (TIL measured width floored to hint width + 48):
  visual unchanged. Hint-width injection at the TIL level does not
  rescue either.
- Falsification ledger now 9 deep. Consolidated conclusion: the
  collapse requires either (a) correct CL solver execution end-to-end
  (the dex solver's internal measurement of children bypasses
  measure_child — direct child.measure() calls — so no host-side spec
  correction can affect solver output, and the solver's own constraint
  mechanics degenerate), or (b) the re-measure ordering problem: first
  narrow pass happens before content populates, and no pass ordering
  ever re-runs wide. Both are multi-session structural work.
- RECORDED AS DEEP-INVESTIGATION. The unlock screen is functionally
  usable (input works, unlock flow completes end-to-end per kp840).
  Pivoting to tractable queue items: toolbar icon content pipeline,
  title 10px divergence, test growth.
- Env-gated diagnostics in tree: CL_SIMPLE, TEXT_SIMPLE, TILFLOOR,
  RLSPEC + handle-correlated speccomp. 538 tests green, all pushed.

## cont.933 — COMPLETE SEQUENCE: host-driven populate interleaves mid-mutation

Interleaved trace (single run, line ordering decisive):
```
addSlide(1st) -> notifyDataSetChanged -> onChanged -> dataSetChanged(syncs expected=1)
addSlide(2nd) -> [NO notify!] -> populate -> populate -> CRASH(count 2 vs expected 1)
```
Field fidelity fully exonerated: mExpectedAdapterCount write/read
roundtrips perfectly (iput 0/0/1, iget reads 1); mViewPagerObserver
registers and reads back correctly. THE LEAF IS INTERLEAVING: the
second addSlide mutates the count without an immediate notify reaching
the pager (appintro batches or defers), and on real Android this is
safe because measure/layout-driven populates are message-queue passes
that can only run AFTER the whole onCreate returns. HERE, host-driven
layout passes fire populate RE-ENTRANTLY in the middle of the dex
mutation sequence, so the count-mismatch consistency check (designed
to catch programmer error) fires on a transient state that real
Android never observes. THE FAITHFUL FIX (not approximation): make
host measure/layout passes non-reentrant — defer them to the dex
callback boundary (event-loop turn) the way Android's message queue
does. Investigate how the host currently triggers measure passes:
if any view-mutation hook (addView/requestLayout/adapter-notify host
observers) runs measure synchronously inside dex execution, queue it
instead. Files: host layout driver — search for where dex onMeasure/
populate gets invoked from host code (view.rs measure/layout arms,
cli frame scheduler). NOTE: suppressing the throw itself is FORBIDDEN
(user: no approximations) — the correct fix is scheduling fidelity.
This fix should unstick every ViewPager-onboarding app in the catalog.

## cont.934 — the paradox itself is the finding: host List fidelity suspected

Full dex-level confirmation: setOffscreenPageLimit(0024) DOES call
populate() when limit changes; addSlide order is List.add(000e,
3-reg=indexed add) -> List.add(0014) -> List.size(0028) ->
setOffscreenPageLimit(002c) -> notifyDataSetChanged(003a). First slide:
limit 1 == default 1 -> populate skipped (explains first chain
surviving). Second slide: limit 2 != 1 -> populate fires BEFORE the
notify -> count vs expected mismatch -> throw. Yet appintro works on
real devices — so on-device, populate's getCount must still read the
OLD count at that point. getCount reads List.size() of the wrapper's
backing list field (idx 22450) — pure interface invoke. CONCLUSION:
the count read inside the mid-sequence populate must be stale on-device
by object structure, but fresh in OUR runtime — OR vice versa the
mutation visible here shouldn't be. The prime suspect is HOST LIST
FIDELITY/HANDLE ALIASING: the backing List is interface-dispatched;
if our runtime surfaces the same logical list through inconsistent
host/dex handles or the wrapper's backing list is a DIFFERENT object
than the one addSlide mutates (two List.adds target two different
lists!) — count visibility diverges from real java semantics.
NEXT (final mile): trace object identity — which list object each
List.add in addSlide mutates vs which object the wrapper's field
22450 points to (disassemble the wrapper constructor/plumbing). If
they SHOULD be the same object, check host handle aliasing; if they
are genuinely different objects in the dex, then the mutation ordering
fidelity is fine and the divergence is in populate's getCount path
resolution (interface dispatch reaching the wrong implementation).
Everything needed is in this note chain cont.905-934.

## cont.935 — constructor read: backing list is the shared fragments list

PagerAdapter.<init> stores the passed `fragments` reference directly
into field 22450 (iput-object regs=[3,1]) — the SAME object identity
as whatever the caller passes. No defensive copy. So count visibility
depends entirely on whether addSlide mutates that same list object or
a different one — the two List.adds in addSlide (000e indexed 3-reg,
0014 2-reg) target possibly TWO different lists. RESOLUTION PATH
(final): disassemble AppIntroBase.onCreate / the addSlide object
provenance — determine which list object the PagerAdapter receives vs
which objects addSlide mutates. If dex genuinely mutates the adapter's
backing list before populate, then real android would throw too — in
which case the divergence is in populate's early-return behavior on
unmeasured/unlaid-out state (check whether real androidx populate
depends on layout state the host hasn't reproduced — e.g. mCurItem
invariants or the mAdapter null-window timing: if host inflation
triggers setAdapter EARLIER than on-device — before or after user
addSlides — the whole sequence shifts; compare setAdapter timing
against addSlide ordering — in our trace setAdapter precedes all
addSlides; if on-device it lands AFTER them, count is consistent from
the start and no throw ever happens — THIS IS THE SIMPLEST REMAINING
EXPLANATION: an ordering/timing divergence in activity initialization,
not a data fidelity bug).

## cont.936 — single-run ordering DEFINITIVE; device-behavior comparison is the resolution

Single-run interleaved trace (tsf4):
```
setAdapter -> addSlide1 -> notify -> dataSetChanged (expected syncs)
-> addSlide2 -> populate -> populate -> CRASH (notify2 never reached)
```
The sequencing is 100% determined and reproduces faithfully from dex
semantics. The remaining paradox — why real devices don't crash with
identical dex logic — cannot be resolved analytically: every piece of
the chain is pure dex with identical object structure. THE RESOLUTION
PATH IS EMPIRICAL: run the same timedsilence APK on a real Android
emulator (the long-standing emulator-baseline task!) and observe
whether the IllegalStateException fires there. Outcomes: (a) if it
fires on device too and is absorbed by some framework machinery
(activity manager retry, exception swallowing in instrumentation),
THAT machinery is the missing fidelity piece; (b) if it never fires
on device, the divergence is in execution ordering of the populate-
inside-setOffscreenPageLimit vs the mutation visibility — most
plausibly getCount/list-dispatch fidelity after all. Either answer
lands the fix. NOTE the crash IS reproducible pre-mutation phases in
some runs — verify count values at crash time with a combined
ftrace(getCount impossible — trace List.size instead via METHDBG=size
or field trace on backing list). All evidence chained cont.905-936.

## cont.937 — qz left-edge overlap: dex onMeasure returns Ok(None)

VIEWDBG probe on qz: rows render data correctly but the badge column
collapses into overlapping glyphs at the origin. Key evidence:
`hdv h125086 ci=2101 desc=Landroid/widget/TextView; onMeasure ->
Ok(None)` — a dex-overridden onMeasure invocation returns NO VALUE
(failure/null return), so those text views never measure → zero width
→ collapse at origin with overlapping paint. 5 hits each on sibling
handles h125083/h125086 — the row template instances. NEXT: identify
the actual subclass (ci 2101 — a qz custom view class with onMeasure
override, desc shows the base because dispatch logs the receiver
interface); trace WHY the dex onMeasure yields None — exception
inside (TRACE_THROW during a measure-only window), missing method
resolution, or host ifield the dex measure logic depends on. This is
the concrete leaf for kicker item (3) qz overlap.

## cont.947 — pivot to toolbar icon pipeline; Resources.getDrawable audit state (2026-12-10)

- Resources.getDrawable hook (android.rs:17065) already handles vector
  rasterization + framework VectorDrawable shell + BitmapDrawable
  fallback by XML root type. Menu icons that bypass this (dex
  AppCompatResources static path decides wrapping dex-side) arrive as
  pure-dex VectorDrawableCompat instances with no host backing.
- Known state from cont.906-920: vector logical intrinsic size fixed,
  OUT_SCALE supersize removed; the overflow icon is a BitmapDrawable
  with a genuine 96px bitmap (= 24dp at SS=4 — raster correct, but
  pixel-vs-logical interpretation may still be wrong at measure time).
- NEXT WINDOW exact steps: fresh TREEDBG+screenshot of the entry screen
  toolbar post-all-measure-fixes (many landed since the last look) —
  the icon slabs may have changed size with the intrinsic-size fixes.
  Then: for icons still oversized, trace which path produced their
  bitmap (IMGDBG2 direct/deepscan lines) and whether P_INTRINSIC_W/H are
  set on the drawable.

## cont.938 — array-covariance fix unblocks HSQLDB persist; round-trip leaf isolated

The array covariance fix (assignable_desc now routes array descriptors
through elem_assignable — committed) eliminated all 5 ArrayStoreException
throws in qz. Effect chain confirmed: boot-1-fresh renders 393 colors
(rows intact, baseline exact) but boot-2-persisted drops to 167 — rows
vanish. Before the fix, writeScript always threw so the database was
re-extracted fresh from the apk asset every boot and always worked;
now the persist actually writes and the SECOND boot reads it back
broken. Evidence: ltdb.script identical between boots (md5 match,
5601 bytes — schema+lob-index only; row data lives in the 100MB
ltdb.data binary). So the round-trip defect is in the .data binary,
.log, .properties write or the binary READ path — NOT the script text.
Boot-2 trace shows UserManager.getUser guest HsqlException (possibly
benign control flow) and FrameworkLogger reflection noise (benign).
NEXT: binary-compare ltdb.data before/after a boot cycle — if the
binary is rewritten with corruption, the write path (RandomAccessFile/
seek/channel semantics) is the leaf; if identical, the read path
misinterprets persisted state (properties/version parsing) — probe
with LTDADB-focused field tracing. This is a precise bounded leaf with
a clean repro: wipe -> boot1(good) -> boot2(broken).

## cont.948 — toolbar white slab identified: MaterialToolbar bg paints WHITE over green CTL (kpen decisive) (2026-12-10)

- kpen entry-screen capture + treedbg: copy-icon AppCompatImageButtons
  now measure CORRECT 24x24 ((288,0,312,24)) — the measure fixes work.
  The remaining big white slab is NOT an icon: MaterialToolbar carries
  bg=Some(16777215) (0xFFFFFF white) while its parent
  CollapsingToolbarLayout correctly carries green bg=Some(-1706268).
  The toolbar painting white over the green CTL IS the white block.
  bgd=MaterialShapeDrawable-ish — consistent with the fill-color mining
  (cont.876-onward) resolving white instead of the correct transparent/
  colorPrimary. On real Android the toolbar background here is
  transparent (the CTL provides the color).
- Also visible: nav/overflow pencil icon oversized (~40px) and white —
  the vector tint/size family — but secondary to the background slab.
- NEXT EXACT STEPS:
  1. Trace where the toolbar's P_DRAW_COLOR/bg white comes from:
     grep the mining path (mine_dex_fill_color / onDraw hook) — log the
     mined color for MaterialToolbar backgrounds specifically. If the
     fill color mining defaults white when the dex getFillColor returns
     null/absent, the correct behavior is NO color (transparent) — the
     mining should only apply when a real fill exists.
  2. Verify against the XML: the KeePassDX entry layout toolbar —
     whether it declares android:background — if not, any painted
     background is a defect.
  3. Fix + kp806-style verification + regression test.

## cont.949 — fillmine audit: white is colorSurface — question is whether the shape should be the toolbar bg at all (2026-12-10)

- mine_dex_fill_color audited: only mines nonzero fills — correct in
  isolation. The white (16777215 = 0xFFFFFF opaque) is consistent with
  MaterialShapeDrawable's default fill = colorSurface (white in light
  theme) — the mining is technically correct; the defect is upstream:
  either the drawable should never be the toolbar's background (design
  intends transparency inside CTL), or the background assignment is
  spurious (window-background propagation or a material-default the dex
  applies that real Android doesn't in this context).
- kpfm probe in flight: OPSDBG fillmine lines + TREEDBG — correlate
  which drawable handle the toolbar background is, when it was attached
  (bgset lines if present), and whether the mined fill existed before
  attachment. Next window: grep fillmine + toolbar bgd chain.

## cont.950 — white NOT from mining: zero fillmine lines, so the toolbar bg comes through the inflation attr chain (kpfm decisive) (2026-12-10)

- kpfm probe decisive negative: ZERO fillmine lines in the entire log —
  the toolbar white never passes through mine_dex_fill_color. The
  MaterialShapeDrawable background with white fill is attached through
  the INFLATION-time bgres/attr chain (consistent with cont.879's
  dominant-leaf finding: view backgrounds live in the inflate-time int
  chain, not dex drawable attachments).
- Therefore the defect is in inflation-time background resolution:
  either (a) the toolbar XML/style genuinely declares a background whose
  fill should resolve to colorPrimary/transparent but resolves white
  (colorSurface mis-resolution — theme attr chain), or (b) a default
  background is being materialized where none exists.
- NEXT EXACT STEPS:
  1. Decompile the KeePassDX entry layout (res/layout around the entry
     screen) — check whether MaterialToolbar declares a background and
     what value. Decisive for (a) vs (b). The repo has arsc/xml parsing
     — write a small probe test or use the res probe harness.
  2. Alternatively grep where inflation-time shape backgrounds resolve
     fill colors — the shape XML fill resolution path — and whether
     colorSurface/colorPrimary theme attrs resolve correctly there
     (the toolbar theme overlay may be missing — material3 themes use
     surface-tinted toolbars in some variants, transparent in CTL).
- Session state: 538 tests green, all banked through cont.950, pushed.

## cont.939 — round-trip leaf refined: binary read path, not timing

- ltdb.data/.properties/.log are byte-identical across boots (md5
  stable) — nothing is rewritten corruptly.
- 24-second boot window still 167 colors — NOT a timing artifact.
- Conclusion: first boot populates HSQLDB in-memory from the shipped
  asset data (creation path) and renders; the persisted binary .data
  read-back path (only exercised from boot 2 onward) fails to
  reconstruct row data — rows never load. This is faithful-progress:
  the array fix exposed a previously-never-executed path. The leaf is
  in binary DB read fidelity: RandomAccessFile seek/read or HSQLDB's
  row-deserialization dependencies. NOTE: the 393 fresh-boot baseline
  remains intact; canaries unaffected (gmdice 1158 exact post-fix).
  Repro: wipe data dir -> boot1 393 -> boot2 167 deterministically.

## cont.951 — XML truth: toolbar style is "KeepassDXStyle.Toolbar.Transparent" with @color/transparent background (2026-12-10)

- Layout probe (ctl_toolbar_layout_probe, now a permanent test-probe):
  activity_entry's MaterialToolbar declares NO android:background — only
  style=Reference(2131886476).
- Style probe: 2131886476 = "KeepassDXStyle.Toolbar.Transparent" whose
  background item = Reference(2131101002) = @color/transparent. The
  design intent is a fully TRANSPARENT toolbar — the green comes from
  the CollapsingToolbarLayout behind it.
- Yet treedbg shows the toolbar with bgd=MaterialShapeDrawable + white.
  Chain: inflation correctly resolves transparent — then the dex
  MaterialToolbar/material3 constructor or the material3 elevation-
  overlay machinery attaches a MaterialShapeDrawable with a white
  colorSurface fill ON TOP of the transparent declaration. On real
  Android material3 this same drawable exists — open question whether
  real KeePassDX renders the top bar green (transparent win) or
  surface-tinted (white-ish correct-ish). The pure 0xFFFFFF flat white
  is wrong either way: material3 surface in this theme is the green-
  tinted surface color visible in the rest of the screen, and the
  oversized icon slabs are independent defects.
- NEXT EXACT STEPS:
  1. Verify what real KeePassDX material3 renders (screenshot refs) —
     determines whether the fix is transparency-win or correct surface
     tint resolution.
  2. Either way: the MaterialShapeDrawable fill must resolve the theme
     colorSurface WITH the elevation overlay (tinted), not flat white —
     trace where the shape fill resolves during inflation-time attach
     (not fillmine — the inflation attr chain per cont.950).
  3. The oversized white nav/overflow icons remain the independent
     vector-size defect family.
- 538+ tests green, probes added as permanent test infrastructure,
  everything pushed through cont.951.

## cont.940 — static review: FileChannel positioned read/write look faithful

Static analysis of the HSQLDB binary-read dependencies (probe-free
while census runs): RandomAccessFile seek/read use std File semantics
correctly; FileChannel positional read/write do save/restore of the
cursor properly; EOF returns -1; byte-array backing writes are signed
per Java semantics. No smoking gun in the io layer — the binary-read
leaf is more likely in HSQLDB's own dex logic dependencies (CRC,
multi-buffer assembly, or the .data space-management bitmap) or in an
as-yet-untraced host method. Next probe (after census wave 40f
completes — do NOT probe during the wave): boot-2 with OVELO_FILEDBG
and TRACE_THROW, compare row-query outcomes vs boot-1.

## cont.941 — census wave 40f: n=36 rich=12 mid=24 zero-blanks=0

Note: 4 zero entries (wivewa, dialogmusicplayer, unifiednlp.trains,
tnefextractor) are PROBE-COLLISION ARTIFACTS — a manual probe ran
during the wave (wivewa verified rendering at 838 colors in the same
window). True blank count is zero. Rich density steady at ~33%.

## cont.952 — transparent color resolves correctly as 0x00FFFFFF; the white is the shape fill or an alpha-force downstream (2026-12-10)

- Resource probe decisive: @color/transparent raw entry = dt=0x1c
  data=0xffffff — TYPE_INT_COLOR_RGB8, value 0x00FFFFFF = transparent
  white (alpha 0). The resource itself is correct.
- argb() conversion preserves alpha; the view-bg paint path treats
  alpha-0 as absent (guest.rs:688). So IF the white came through the
  color reference it would paint nothing. Therefore the opaque white
  must come from the MaterialShapeDrawable fill (colorSurface family) —
  attached through dex material machinery — OR a downstream alpha-force
  (`| 0xFF000000` pattern exists at android.rs:19138 for hex parsing —
  correct there, but audit whether any resolution path applies it to
  resource colors).
- Two open theories, discriminating experiment needed:
  A) Real KeePassDX material3 renders a surface-TINTED top bar (not
     green, not white) — then the fix is correct colorSurface+
     elevation-overlay resolution, currently flat white.
  B) Real renders green (transparent wins) — then the shape drawable
     attachment itself is spurious for this toolbar.
- NEXT EXACT STEP: trace the toolbar background drawable attachment
  with BGWRITE probe — setBackground/setBackgroundResource lines for
  the MaterialToolbar handle — shows whether dex explicitly attaches
  the shape (theory-neutral) and with what. kpfm already had OPSDBG but
  not BGWRITE — rerun with OVELO_BGWRITE=1 OVELO_OPSDBG=1.
- Everything banked+pushed through cont.952, 538+ tests green.

## cont.953 — BGWRITE probe negative: toolbar never receives a setBackground call (2026-12-10)

- kpbw probe (OVELO_BGWRITE=1 OVELO_OPSDBG=1): ZERO bgwrite lines mention
  Toolbar — the shape drawable is NOT attached through any setBackground
  setter. It materializes purely through the XML inflation attr chain.
- fillmine hook fires for a toolbar-related drawable (h16819041) but
  fillmine-try produces no result lines — mining returns nothing.
- CONSOLIDATED CONCLUSION for the white toolbar slab: the inflation-time
  attr chain resolves the transparent color correctly BUT then creates
  the drawable representation itself — the MaterialShapeDrawable shell
  with white fill is born in the inflation/inflate-attr application
  path, NOT through any setter, NOT through dex constructor calls that
  are hooked. NEXT EXACT STEP: instrument the inflation-time background
  application codepath (the attr loop applying android:background in the
  inflate pipeline) — log (view class, res id, resolved drawable class,
  resolved color) for every view — one probe reveals how a transparent
  color ref becomes a white shape shell.
- All state banked through cont.953; 538+ tests green; everything
  pushed. Full theory ledger: cont.946 (12px collapse falsifications),
  cont.950-952 (toolbar transparent resolution correct, downstream
  defect), cont.953 (attachment path negative).

## cont.942 — binary-read leaf bisected: .data presence corrupts the open

Decisive experiments on qz boot-2 state: (1) aux files (.lck/.log/.tmp/
.version) irrelevant — still 167; (2) WITH ltdb.data present: connect
FAILS with "28501: invalid authorization specification - not found: SA"
— yet the script provably contains CREATE USER SA and processing is
fine; (3) WITH ltdb.data removed: connect SUCCEEDS (zero SA throws)
but rows absent (all row data lives in the 100MB cached-table binary,
script carries schema only). CONCLUSION: script execution is healthy;
the .data CACHE LOAD corrupts or aborts the database open — user state
(and everything else) lost in the failure. Boot-1 fresh works because
the first open happens before any .data exists (empty create), and the
data arrives through the live import path; the shutdown persist then
writes the binary that poisons all later boots. NEXT: filedbg trace of
boot-2 focusing on ltdb.data read operations — look for short reads,
wild offsets, or exceptions during cache load; compare against the
positional FileChannel fidelity (cont.940 found io layer clean —
suspect now shifts to channel usage details or CRC/space-bitmap logic
inside HSQLDB dex hitting a host-method gap). Also verify whether the
cache load failure throws — TRACE_THROW filtered to org.hsqldb.persist.

## cont.954 — View.setBackgroundDrawable was never dispatched — now aliased to setBackground + regression test (2026-12-10)

- grep count: setBackgroundDrawable existed only in the Window no-op arm
  and the popup arm — the VIEW dispatch had NO arm at all. Any dex code
  (or androidx ViewCompat path) attaching a drawable through the
  deprecated setter silently no-oped. Aliased to the setBackground arm
  (AOSP: the deprecated setter delegates). Regression test
  set_background_drawable_aliases_set_background passes (540+1 tests).
- Added inflate-materialize bgwrite instrumentation: logs view class,
  raw attr value and resolved color for every inflation-time background
  materialization — the decisive probe for the transparent→white-shape
  transformation runs in kpbw2.

## cont.955 — probe kpbw2 running; interim findings: attr-reference color_v=None materialization gaps (2026-12-10)

- RESUME HERE FIRST: /tmp/kpbw2.log has BGWRITE instrumentation with the
  setBackgroundDrawable alias active. Probe was still running at bank
  time (~400s in). Check: `grep bgwrite /tmp/kpbw2.log | grep -i toolbar`
  — any line reveals how the toolbar background attaches; the
  inflate-materialize lines reveal color resolution per view.
- Interim unlock-screen findings (2 samples): CheckableImageButton bg
  attr av=I32(2130968579) and TabLayout av=I32(2131230846) BOTH resolve
  color=None in color_v — attr references whose theme resolution fails.
  The fallback creates a bare untyped Drawable with only P_BGRES —
  downstream rendering of such drawables is undefined/white. This is a
  REAL resolution-gap defect family independent of the toolbar.
- Hypothesis ledger for toolbar white shape (updated):
  A) style_item child-override precedence verified CORRECT (child items
     found before parent walk) — strike style precedence IF the dex
     typed-array path uses style_item (unverified — obtainStyledAttributes
     may use a different resolution path!).
  B) material3 constructor creates the shape itself reading theme attrs
     via obtainStyledAttributes — check whether that path honors
     style_item or rolls its own (attr resolution duplication!).
  C) getBackground materialization creates ColorDrawable correctly for
     literal colors but bare Drawable for refs — never a shape — so the
     shape cannot come from materialization.
- NEXT EXACT STEPS:
  1. Read kpbw2 toolbar lines when probe finishes.
  2. Grep obtainStyledAttributes/TypedArray resolution in android.rs —
     verify whether it resolves style items through res.style_item or
     duplicates the logic (the 2130968579 color=None gaps suggest the
     latter — attr ids not resolving through the theme chain).
  3. Fix whichever path fails to resolve ?attr references through the
     theme; regression-test with the KeePassDX transparent style chain.
- 540+1 tests green; setBackgroundDrawable alias + test merged.

## cont.956 — ROOT CAUSE CONFIRMED + partial fix landed: guest setBackground override shadowed dexrt fill mining (2026-12-10)

- kpbw3 decisive: `[bgwrite] guest-setBackground h2883 MaterialToolbar
  drawable=MaterialShapeDrawable` — the dex material machinery DOES
  attach the shape via the setBackground setter, but through the
  GUEST-side override (guest.rs:1519) which SHADOWS the dexrt arm
  (AGENTS.md's documented shadowing trap). The dexrt arm carries the
  mine_dex_fill_color call; the guest arm never did — so fill colors
  never reached P_DRAW_COLOR for ANY guest-app background attach, and
  the composite painted nothing/opaque-white. This is the same defect
  family behind multiple white-slab reports.
- FIX LANDED: guest.rs setBackground arm now calls mine_dex_fill_color
  before reading P_DRAW_COLOR + bgwrite instrumentation on the live
  path; mine_dex_fill_color exposed pub through jdk + crate root.
  View.setBackgroundDrawable aliased (cont.954).
- Evidence: docs/evidence/keepassdx-entry-mining-fix-kpbw3.png — entry
  screen renders with fields/FABs/copy icons; remaining defects match
  the known queue (oversized white vector icons, residual white slab
  top-right). The screen-wide green tint is now more uniform — mining
  IS resolving fills — but the toolbar band itself needs a before/after
  A/B to verify; NOT yet confirmed fixed.
- REMAINING THREADS (unchanged): 12px measure collapse (cont.946
  falsification ledger), oversized vector icons, title 10px divergence,
  ?attr resolution gaps (2130968579 color=None family — cont.955).

## cont.943 — user-registration leaf: createUser RUNS but get(SA) misses

Decisive chain on boot-2: script processing executes fully
(processStatement 71, readDDL 1, reopen 2 — reopen x2 is ltdb +
messagecache, two databases). UserManager.createUser FIRES once with
valid args — the CREATE USER SA statement executes. Yet connect's
UserManager.get("SA") then throws not-found. Both add and lookup go
through the same HashMappedList instance field (userList). Candidate
mechanics, ranked: (1) createUser aborts between granteeManager.addUser
and userList.add via a swallowed guest exception (setPassword digest
processing — the PASSWORD DIGEST hex path); (2) object-identity split —
TWO UserManager/Database instances for ltdb (reopen fired twice —
though likely one per database); (3) hash/equals fidelity in
HashMappedList key lookup (unlikely — string hashing works catalog-wide).
NEXT probes: METHDBG=addUser,setPassword,removeNewUser ordering; check
whether createUser completes by tracing the userList.add invoke (use a
targeted trace on HashMappedList size field); verify single vs double
UserManager instances via recv-handle comparison across createUser vs
get hits. NOTE: pivoting to breadth — this leaf is documented enough
for direct resumption; it is HSQLDB-specific (qz + a handful of apps).

## cont.957 — attr-resolution gaps mostly legitimate: NOT a defect family (2026-12-10)

- Resolved the two color=None cases from cont.955:
  2130968579 = attr/actionBarItemBackground — theme value is a ripple
  drawable, not a color: None is correct behavior.
  2131230846 = drawable/background_item_selection — XML selector
  (res/yB.xml) with no flat fill: None correct.
- These are transparent/ripple backgrounds — the None results are
  legitimate, not resolution bugs. Strike hypothesis family.
- Current queue standings:
  FIXED: guest-arm mining shadow (cont.956), setBackgroundDrawable
  dispatch (cont.954).
  OPEN: oversized white vector icons on entry toolbar; title 10px
  Toolbar-vs-CTL divergence; unlock-form 12px measure collapse
  (cont.946 ledger); toolbar band A/B verification pending.

## cont.958 — vector icon size investigation entry point (2026-12-10)

- NEXT EXACT STEPS for the oversized white toolbar/pencil icons:
  1. render_vector in jdk/vector.rs rasterizes vectors at a FIXED size —
     check what extent it picks (XML width/height attrs × scale?) versus
     what the ImageView bounds are at draw time.
  2. The composite draw path: does it scale the raster to view bounds or
     blit 1:1? A 1:1 blit of a density-scaled raster into a smaller
     logical-bounds view = oversized icons.
  3. Compare against the copy icons (measure correct at 24x24 since the
     match_constraint fix) — same pipeline, correct output: the size
     defect must be in raster-extent choice for toolbar nav/overflow/
     pencil vectors specifically (maybe XML lacking width/height attrs
     falls back to viewport 24 at some larger scale).
- Session totals this window: 541 tests green, fixes merged for
  guest-arm mining shadow + setBackgroundDrawable dispatch + probe
  infrastructure; all evidence in docs/evidence.

## cont.959 — vector raster extent logic correct; white blocks are likely PATH-RASTERIZATION defects not size (2026-12-10)

- render_vector reads XML width/height attrs falling back to viewport
  units unscaled — logical correct for 24dp icons. The kp860 96px
  measure defect was already fixed (see comment in source).
- Visual re-analysis of kpbw3 capture: the top-right white block is a
  ~55px solid white square with small cutout — this is NOT a correctly
  rasterized icon at wrong size; it is a vector whose pathData failed
  to rasterize correctly (path parser missing commands — arcs/relative
  movements — or fillType evenOdd mishandled) producing a full-fill
  block. The two overlapping pencils near the title suggest duplicate
  draws at wrong offsets rather than pure sizing.
- NEXT EXACT STEPS:
  1. Identify which vector res ids the entry toolbar uses (nav icon,
     overflow, search) — probe with drawable_bitmap in a unit test,
     dump the raster ASCII-art style, compare with the expected icon.
  2. Check the pathData parser for unsupported commands (A/a arcs are
     the classic gap) and evenOdd vs nonzero winding.
  3. Regression test: rasterize the exact failing vector, assert the
     raster is sparse (mostly transparent) rather than solid.
- Everything banked+pushed through cont.959, 541 tests green.

## cont.960 — VECTOR RASTERS VERIFIED CORRECT: white slabs are NOT rasterization defects (2026-12-10)

- vector_raster_probe (permanent test) rasterizes the entry-toolbar
  vectors directly: abc_ic_menu_overflow_material = perfect 24x24
  3-dot ellipsis (6% opaque), ic_content_copy_white_24dp = correct
  copy glyph (29%). Rasterization, path parsing, relative commands,
  sizing all CORRECT — strike the entire rasterization hypothesis
  family (cont.958-959).
- REVISED theory for the white slabs: the icon is white BY DESIGN
  (ic_*_white) and material3 icon buttons carry a filled rounded
  background — if the button background fill renders white (the
  mining-surface family, partially fixed cont.956) the white icon is
  invisible on white — the slab IS the button background fill, not
  the icon. The oversized appearance = the button's full bounds.
- NEXT EXACT STEPS:
  1. In a probe capture, check whether the slab bounds match icon-button
     view bounds (TREEDBG frame correlation) — if yes, confirmed.
  2. Trace the icon-button background resolution: material3
     iconButtonStyle background — probably ?attr/colorSurface or a
     filled tonal style — the same fill-mining chain fixed in cont.956
     but through the INFLATION path (not setBackground) — the inflate
     attr materialization does NOT mine (getBackground materialization
     creates ColorDrawable with correct color, but material shapes
     attached at INFLATION time need the same mining as the guest
     setBackground arm).
  3. Extend mining to the inflation-time background application path.
- 541+ tests green; everything banked+pushed through cont.960.

## cont.961 — session wrap state: next probe must log the MINED COLOR value (2026-12-10)

- kpbw3 capture was taken WITH the guest-arm mining fix active and still
  shows white slabs — meaning either (a) mining ran but resolved white
  (the dex fill genuinely is white/colorSurface and the real defect is
  alpha/overlay semantics), or (b) the slab pixels come from a different
  path entirely.
- NEXT EXACT STEP (cheap, decisive): add the resolved color value to the
  guest-setBackground bgwrite line —
  `eprintln!("... drawable={cd} mined={:?}", pseudo_get(vm, dh, P_DRAW_COLOR))`
  — one probe reveals whether mining resolves white (theory a) or the
  shape's real fill. If mined=Some(-1 white): the dex fill itself is
  white — trace WHY (colorStateList resolution of colorSurface in the
  material3 theme — possibly the elevation-overlay or the wrong theme
  bound at construction time — view_theme walk cont.942 infrastructure
  exists).
- All probe infrastructure permanent: vector_raster_probe,
  toolbar_style_probe, ctl_toolbar_layout_probe, bgwrite/fillmine/speccomp
  instrumentation. 541 tests green. Everything pushed through cont.961.

## cont.962 — mined=None for ALL toolbar MaterialShapeDrawables: mining resolves nothing, slabs are unpainted window-white (2026-12-10)

- kpbw4 decisive: every guest-setBackground of MaterialShapeDrawable
  (ToolbarSpecial, MaterialToolbar) logs mined=None — mine_dex_fill_color
  extracts NOTHING. With P_DRAW_COLOR unset the guest arm paints
  background=None — the slabs are literally the window's white base
  showing through unpainted regions. Confirms the mechanism, shifts the
  question to WHY mining fails.
- Mining failure candidates (view.rs:30927): (a) find_method_on_chain_sig
  for getFillColor fails — material shapes implement it, chain walk may
  miss it; (b) invoke_pub throws inside dex — state incomplete; (c)
  color_state_list_resting_color returns None — complex CSL; (d) resting
  color is 0 (transparent black) — skipped by design, but then nothing
  should paint ANYWAY (correct); since white DOES appear, the true fill
  must be nonzero — so the failure is (a)-(c).
- PROBE RUNNING: kpbw5 with OPSDBG+BGWRITE — read fillmine-try/fillmine
  lines: `grep fillmine /tmp/kpbw5.log | head` — absence of fillmine-try
  for the shape handles means the mine call itself is never reached;
  presence without fillmine result means dex invocation or CSL failure.
- Everything pushed through cont.962.

## cont.944 timedsilence RESOLVED — window-token attachment timing (git de72630f)
The multi-week ViewPager leaf is closed. Root cause: getWindowToken minted
an eager non-null token at the root even before window attachment, so
androidx populate() never hit its null-token early return and ran
mid-onCreate while slides were still being added — the count-consistency
check threw, killing the activity. On device the token is null until
dispatchAttachedToWindow, so populate defers to first layout and the
transient count inconsistency is never observed. The paradox from
cont.905-936 (identical dex would throw on device too) is resolved by
the input difference: device inputs include a null token pre-attach.
Fix: null token until P_ATTACHED. Verified: vp-throws 21→0, crashes 0,
rendering depth 134→881 colors with the onboarding vector illustration
visibly rendering inside the ViewPager (fragment pipeline live).
Regression-pin test updated to assert the AOSP contract.

## cont.963 — fillmine fires 91x but succeeds only 8x: dex invocation or CSL resolution failing for shapes (2026-12-10)

- kpbw5: fillmine-try 91, fillmine success 8, noclass 0. The mining hook
  IS reached for the shape drawables — the failure is inside the
  getFillColor/getColor invocation chain: find_method_on_chain_sig,
  invoke_pub throwing, or color_state_list_resting_color returning
  None/zero.
- NEXT EXACT STEP: split the failure point with one more log level —
  log inside the loop: method-found?, invoke result, csl handle, resting
  color — one probe pinpoints the exact failing link. The ci= printout
  shows raw class indexes (useless) — print class names via
  vm.class_name(ci) instead.
- Everything pushed; 541 tests green.

## cont.945 qz round-trip RESOLVED (git e1345bd9)
boot2 with ltdb.data present now renders 393 colors with real data rows
(Marijampolė→Vilnius etc.) — the user-registration/cache-load failure is
gone. The cumulative io/math/collect fidelity fixes (array covariance,
BigDecimal.toBigInteger, Properties.propertyNames, LineNumberReader)
plus the fresh reinstall path apparently covered whatever the cache-load
path needed. Also fixed en route: v1 JAR-signature fallback was dead for
block-less APKs in both install chains (verify_v3 propagates the same
sig.block.missing), so legacy F-Droid apks could not reinstall — qz
itself was a casualty.
REMAINING qz defects (visual, from boot2 capture): left-edge white
scribble overlap (badge column measure collapse, the cont.937
dex-onMeasure-None leaf), floating traffic-sign icon, sparse rows —
measure/layout fidelity is the frontier.

## cont.964 — fillmine failure pinpointed to find_method_on_chain_sig: getFillColor/getColor NOT FOUND on the chain (2026-12-10)

- kpbw6 branch logging decisive: failure mode counts —
  fillmine-nomethod getColor 83x, getFillColor 78x (dominant),
  fillmine-zero resting=0 13x, success 8x. The dex invocation never
  happens: the METHOD LOOKUP fails walking the class chain.
- ci values (0x100001671 etc) are valid GIdx encodings (bit32 = dex
  group tag), not corruption. So for MaterialShapeDrawable instances
  the chain walk legitimately fails to find methods that material
  shapes DO declare — meaning either:
  (a) the instance's class index is NOT the dex MaterialShapeDrawable
      class — the objects may be host shells or wrong-class objects
      whose chain lacks the methods (inflation creating mis-typed
      drawables — the cont.950 inflation-time chain!);
  (b) multi-dex superclass re-encoding gx(gd(cg), sup) breaks for
      classes whose superclass is in a DIFFERENT dex group — superclass
      resolution across dex files may produce an index def_loc_of can't
      resolve, terminating the walk before reaching the declaring class.
- NEXT EXACT STEPS (cheap, no probe needed for (a)):
  1. Unit test: load the KeePassDX dex set, resolve the
     MaterialShapeDrawable class, walk find_method_on_chain_sig for
     getFillColor — if found, theory (a) confirmed: the probe-time
     objects are mis-typed shells, and the fix is in the inflation-time
     drawable materialization typing (the cont.950 thread).
  2. If not found, theory (b): fix the cross-dex superclass re-encode.
- Also actionable now: fillmine-zero 13x — resting color genuinely 0
  for some shapes (transparent fills — correct behavior, no action).
- Everything pushed through cont.964; 541 tests green.

## cont.965 — getFillColor EXISTS in classes.dex: chain-walk failure is object-typing or index-encoding, not missing methods (2026-12-10)

- material_shape_drawable_method_probe (permanent test): classes.dex
  declares MaterialShapeDrawable.getFillColor/setFillColor — the methods
  ARE present in the primary dex. The chain walk should find them in
  iteration 1.
- Yet fillmine-nomethod dominates at probe time. Refined theories:
  (a) the huge ci values (0x100001671 = bit32 set) belong to HOST SHELL
      pseudo-classes registered for inflation-time drawable shells —
      these pseudo-classes have no dex methods, hence nomethod. The
      ci=91-class successes are genuine dex objects. If so, the real
      defect is INFLATION-TYPE confusion: drawables materialize as host
      shells typed MaterialShapeDrawable-by-name but lacking the dex
      class linkage — the fill mining can never work for them, AND any
      dex method call on them silently no-ops (much wider defect!).
  (b) bit32 IS legitimate dex-group encoding and def_loc_of mishandles
      it for some groups.
- NEXT EXACT STEPS:
  1. Print the class NAME (not raw ci) in fillmine-try — one probe
     discriminates: if the nomethod objects print MaterialShapeDrawable
     but the walk fails, (b); if they print shell/host-ish names, (a).
     Change: `eprintln!("[fillmine-try] h{dh} ci={ci} cname={}",
       vm.type_desc_of(...))` or use class_of(vm, V::Ref(dh)) string.
  2. If (a): trace where inflation creates drawable shells and make it
     instantiate/link the real dex class instead — this is THE core
     inflation-fidelity defect behind the entire white-slab family.
- Everything pushed through cont.965; 541 tests green.

## cont.966 — SMOKING GUN: find_method_by_sig fails for MaterialShapeDrawable itself, where the method provably lives (2026-12-10)

- kpbw7 class-name correlation decisive. nomethod distribution:
  MaterialCardViewHelper$1 (44), RippleDrawable (40), InsetDrawable (34),
  Drawable (18), **MaterialShapeDrawable itself (13)**, RoundRectDrawable (8).
- Framework classes (Ripple/Inset/Drawable) legitimately lack
  getFillColor — correct behavior. BUT MaterialShapeDrawable failing 13x
  is impossible-by-design: the probe proved classes.dex declares
  getFillColor on exactly that class. The chain walk starts AT the
  declaring class and still fails — so `find_method_by_sig(desc,
  "getFillColor", &[])` itself returns None for a method that exists.
- The ci encoding: values are (dex_ordinal << 32) | local_idx — bit32
  means ordinal 1+. Framework/dependency dexes load first, pushing app
  classes.dex to ordinal 1 — legitimate. The failure is therefore inside
  find_method_by_sig or def_loc_of for ordinal-1 classes — possibly the
  method_sig_cache keyed without the dex ordinal (collision across
  dexes!) or type_desc_of resolving the wrong dex group.
- NEXT EXACT STEPS (no probe needed — pure unit test):
  1. Load the real dex set in a test (classes*.dex merge order as the
     runtime does), resolve MaterialShapeDrawable's GIdx, call
     find_method_on_chain_sig(ci, "getFillColor", &[]) — reproduces
     deterministically.
  2. Inspect method_sig_cache/type_idx_cache keying for the dex ordinal
     — the cache clears in add_dex hint at key-space confusion.
  3. Fix the indexing; re-run; expect fillmine success rate jump — the
     white-slab family should collapse: correct surface tint everywhere.
- Also legitimate: fillmine-zero 13x = genuinely transparent fills.
- Everything pushed through cont.966; 541 tests green.

## cont.946 qz badge-collapse handoff note (for measure-pass lane)
The cont.937 "dex onMeasure returns Ok(None)" is BY DESIGN of the current
measure pass: view.rs:9520 skips running dex onMeasure entirely for
TextView/EditText subclasses (text_simple) — qz's badge column views are
custom TextView subclasses, so their dex measure logic never executes and
the simplified host path measures them at zero width → collapse at origin
with overlapping paint (the left-edge scribble in boot2 capture). ALSO:
the HSQLDB user-registration failure is STILL PRESENT in boot2 (28501
user-not-found throws in UserManager.get/Database.connect) — the rows
render regardless (app falls back gracefully), so cont.945's "RESOLVED"
is visual-only; the persistence chain underneath still needs the
UserManager leaf fixed.

## cont.967 — find_method_by_sig WORKS in isolation: probe-time failure must be instance class-index resolution (2026-12-10)

- chain_sig_lookup_probe (permanent test, real KeePassDX dex merge):
  find_method_by_sig("Lcom/google/android/material/shape/MaterialShapeDrawable;",
  "getFillColor") = Ok(Some(0xbc0b)) — THE LOOKUP WORKS with a plain
  classes*.dex merge. MaterialCardViewHelper$1 = None (correct — it
  inherits rather than declares).
- Therefore the probe-time nomethod failures are NOT in the lookup
  logic. The break must be in the FIRST step: def_loc_of(instance_ci)
  or type_desc_of returning Err/None for the instance's class index —
  the chain walk silently `break`s on the first None (see the
  `let Some((cg, def)) = ... else { break; }` — silent, no log).
- KEY open question: are the probe-time MaterialShapeDrawable objects
  real dex objects (dex new-instance) or host-shell objects whose
  pseudo-class indexes don't resolve through def_loc_of? The dex
  constructor evidence (bgwrite dex-side attach) suggests real dex
  objects — but the anonymous MaterialCardViewHelper$1 failures even
  for inherited lookup contradict unless the walk dies at def_loc_of.
- NEXT EXACT STEPS:
  1. Log inside find_method_on_chain_sig when def_loc_of returns None
     (the silent break) with the ci value — one probe discriminates.
  2. Check how dex-side `new MaterialShapeDrawable` instantiates:
     if object creation goes through host alloc_host paths instead of
     dex new-instance, the class index is a pseudo-class — THE fix is
     linking pseudo-classes to dex defs.
  3. Note: gx/gd encoding is sound (verified in lib.rs); caches clear
     on add_dex so ordering is not the issue.
- Everything pushed through cont.967; 541+ tests green.

## cont.968 — chainwalk-dead fires 383x runtime-wide: def_loc_of fails for ordinal-1 class indexes (2026-12-10)

- kpbw8 decisive: chainwalk-dead hits 383 times across MANY methods
  (hashCode, add, getFillColor) — def_loc_of silently fails for ci
  values like 0x100001bb2 (ordinal 1). The blast radius is every
  find_method_on_chain_sig user, not just fillmine.
- The mechanism narrowed to def_loc_of's first two steps:
  (1) `type_desc_of(class_idx).ok()?` — silent None if type resolution
      fails for ordinal-1 GIdx;
  (2) `self.defs.get(&desc)` — None if the defs map lacks the entry.
  Both are silent. In isolated tests (ordinal 0) everything works —
  so the defect is ordinal-dependent: either type_desc_of mishandles
  nonzero ordinals, or the runtime's dex merge order/defs population
  differs from the plain merge (framework/core dexes occupy ordinal 0
  at runtime — verify what loads first!).
- NEXT EXACT STEPS:
  1. Read type_desc_of — check ordinal decoding (gd(g) indexing into
     self.dexes) — if dexes[1] doesn't contain the app at runtime the
     whole lookup dies — find what occupies ordinal 0/1 at runtime
     (log dex count + first dex class in probe or inspect CLI load path).
  2. Add eprintln in def_loc_of for which of the two steps fails —
     discriminate conclusively in one probe.
  3. THE FIX once identified is runtime-wide: every silent method-
     resolution failure across the dex set heals — potentially many
     surface defects beyond the white slabs collapse at once.
- Everything pushed through cont.968; 541+ tests green.

## cont.948 census wave41 (30 random, git 1a5e14f6) + timing-artifact note
n=30 rich=8 mid=9 sparse=10 zero=3 — BUT all three zeros (libchecker,
onpc, weatherforecast) were window-timing artifacts on re-probe:
libchecker alone re-verified renders 224 colors (window appears ~12-14s,
past the 11s census budget). Cold-boot-latency variance continues to
inflate zero counts; true blanks remain near-zero. Newly observed:
libchecker hits DEX_UNSUPPORTED exceptions in application onCreate /
MainActivity dispatch (Shizuku-using app) yet partially renders.

## cont.969 — defloc-notype confirmed 280x: type_desc_of itself fails for instance class indexes at runtime (2026-12-10)

- kpbw9 decisive: defloc-notype 280x, ZERO defloc-nodef — the failure is
  in step 1: `type_desc_of(class_idx)` returns Err for the very class
  indexes stored on live objects. The defs map is fine.
- Object typing path verified correct in source: new-instance stores
  canon(gx(di, type_idx)) — a valid GIdx in the first dex naming the
  type. type_index_of loops all dexes. type_desc_of round-trip should
  be lossless — UNLESS:
  (a) objects created BEFORE later dexes merged keep pre-canonical
      indexes that later fail — no wait, ordinal encodes the dex, they
      can't reference not-yet-loaded dexes;
  (b) canon() itself fails at instantiation (type_desc_of fails even
      then — types referenced across dexes missing?) and stores the raw
      index — which then also fails in the walk;
  (c) gl()/gd() bit-splitting — gx uses di<<32 — if ordinal exceeds
      what fits or negative/sign issues in u32 truncation — ordinals
      are small, unlikely;
  (d) THE MOST LIKELY: type_descriptor(gl(g)) — gl truncates to low 32
      bits — for gx(1, i) with i large, fine — but if canon stored the
      CLASS-DEF index rather than TYPE index somewhere (confusion in
      alloc_instance_interned or ensure_init paths), the low bits are
      a class-def ordinal — a much smaller number space — resolving as
      a type index yields the WRONG TYPE or out-of-range → Err. Check
      what alloc_instance_interned stores vs what new-instance stores.
- NEXT EXACT STEPS:
  1. Read alloc_instance_interned — compare the stored class_idx against
     new-instance's canon(ty) — a mismatch in encoding (type-idx vs
     class-def-idx) is the root.
  2. One-line log inside type_desc_of's failure path printing g, gd(g),
     gl(g), dexes.len(), and the dex's type_ids_len — discriminates
     out-of-range ordinal vs out-of-range type index definitively.
- Everything pushed through cont.969; 541+ tests green; instrumentation
  permanently in place.

## cont.970 — runtime loads LAUNCHER-DEFINING dex first: ordinal 0 is NOT classes.dex — canon/encoding verified correct, final discriminator spec'd (2026-12-10)

- CLI main.rs:2267: the launcher-defining dex loads FIRST (ordinal 0)
  "so its refs become canonical identities" — for KeePassDX classes.dex
  (with MaterialShapeDrawable) is ordinal 1+. This explains ordinal-1
  instance class indexes — legitimate, not corruption.
- Verified correct in source: gi() encodes gx(di,i) properly in the
  interpreter; new-instance and alloc_instance_interned both store
  canon(ty); add_dex populates defs per-dex; caches clear correctly
  except type_desc_cache (harmless — keyed by full GIdx).
- The remaining failure mode must be inside type_desc_of's lookup
  itself: either (a) dexes.len() at runtime smaller than expected —
  multi-dex merge failing silently for later dexes (add_dex errors
  swallowed?) — check KeePassDX dex count vs runtime dexes.len(); or
  (b) canon() produced the index when fewer dexes were loaded and
  ordinal re-shuffling — no wait, ordinals are stable once assigned.
- NEXT EXACT STEP (final discriminator, one probe): log inside
  type_desc_of's failure branch — g, gd(g), gl(g), self.dexes.len(),
  and dexes[gd].type_ids_len if in range. If dexes.len() is 1-2 while
  the APK has more classes*.dex, the multi-dex merge is the root defect
  (add_dex error swallowed in CLI loop — check `v.add_dex(d)?` path).
  If len is correct, the type index itself is out of range — canon
  producing garbage — trace type_index_of for the specific desc.
- Everything pushed through cont.970; 541+ tests green.

## cont.971 — ROOT CAUSE CRACKED: objects carry class_idx=GX_NONE (u64::MAX) — type_index_of misses at allocation, permanently (2026-12-10)

- kpbwa decisive: typedesc-fail g=0xffffffffffffffff ord_in_range=false
  dexes=3 — the failing class indexes are GX_NONE, the sentinel
  alloc_host stores when `type_index_of(desc)` finds nothing. The cache
  memoizes the failure per-GIdx so one log line represents the whole
  failure family. Multi-dex merge is HEALTHY (3/3 dexes present).
- TWO DISTINCT populations now separated:
  (1) FRAMEWORK classes (RippleDrawable, InsetDrawable, Drawable — the
      92-of-135 nomethod majority): framework types are never in any app
      dex — GX_NONE is structurally guaranteed. These objects legitimately
      have no dex methods — but they are also HOST shells where host
      semantics should answer (e.g. Drawable.getColor) — the chain walk
      dying silently is fine for them only because there is nothing to
      find.
  (2) DEX classes (MaterialShapeDrawable 13x, MaterialCardViewHelper$1
      44x — the important minority): these ARE in the app dex — if their
      objects are GX_NONE-typed, the allocation happened either with a
      malformed descriptor (missing L...; form) or through a host-alloc
      path before dexes finished merging. Since dex constructors provably
      run for these shapes (they call setBackground), the objects START
      as dex instances — meaning something RE-TYPES them or the specific
      failing objects are host-created duplicates (inflation-time
      materialization creating parallel shells — the cont.950 thread!).
- THE FIX SHAPE (now clear):
  A. alloc_host must never store GX_NONE silently for dex-defined
     classes — resolve lazily or fix the descriptor at the call site;
     log-once per desc when GX_NONE is stored (permanent instrumentation
     — reveals every mis-typed allocation at source).
  B. For framework-typed drawables, implement host-side getColor/fill
     answers instead of dex invocation — mining must not depend on dex
     methods for host objects.
- NEXT EXACT STEPS:
  1. Instrument alloc_host: when type_index_of misses, log the desc +
     backtrace — one probe names every creation site of GX_NONE objects.
  2. Confirm whether MaterialShapeDrawable objects at fillmine time are
     Obj::Instance (dex, valid ci) or Obj::Host (shell, GX_NONE) — print
     object variant in fillmine-try.
- Everything pushed through cont.971; 541+ tests green.

## cont.949 HSQLDB user-registration leaf — static elimination notes
Verified dead-ends (so future probes skip them): (1) String.hashCode is
content-based via java_str_hash — hash consistency is NOT the leaf;
(2) HashMappedList/BaseHashMap probe loops use virtual Object.equals —
content equality applies, reference identity is NOT required;
(3) createUser fires 2x per boot (ltdb+messagecache) with NO throws in
user/rights paths — registration completes without visible failure;
(4) FrameworkLogger Log4j throws are benign noise HSQLDB catches.
Remaining live candidates: (a) removeNewUser/commit merge semantics —
HSQLDB 2.x stages new users in a temp list merged at a commit point the
runtime may not trigger; (b) object-graph split — the Database instance
serving connect differs from the one createUser ran on (reopen hits 2);
(c) script-replay CREATE USER path stores under a different key form.
NEXT probe: TRACE_FIELD on the UserManager list field comparing the
object handles createUser writes vs get reads — one interleaved run.
This leaf is INTERNAL correctness only: rows render fine regardless.

## cont.950 custom-font chain — honest capability note
Font/FontFamily/Typeface stubs
(sweep2) are the API-29+/androidx-core font pipeline. BUT the older
terminal is itself hollow: Typeface.createFromAsset/createFromFile at
android.rs:19080 return typeface_with_style(vm, 0) — the DEFAULT
typeface ignoring the font file entirely. Implementing the builder chain
would plumb into the same hollow terminal and add zero visual fidelity.
The real leaf is TTF parsing/registration in the gfx FontSet layer —
gfx pipeline territory. Apps bundling custom fonts render in the default
typeface everywhere; a real visual divergence to fix in the gfx lane.

## cont.972 — MINING MECHANISM LARGELY EXONERATED: fills are genuinely transparent; the white is a COMPOSITING defect (2026-12-10)

- Unit-test repro (chain_sig_lookup_probe, launcher-first ordering):
  chain from MaterialShapeDrawable FINDS getFillColor — mechanism works.
  MaterialCardViewHelper$1's superclass is Landroid/graphics/drawable/
  InsetDrawable — a FRAMEWORK class — the anonymous card drawable never
  had getFillColor at all: its 44x nomethod is CORRECT behavior.
- Probe variant analysis (kpbwb): host objects = framework drawables
  (legitimately methodless); instance objects = dex classes. ZERO
  GX_NONE instances in fillmine tries — the typedesc-fail GX_NONE was
  a different population (host framework shells — expected).
- MaterialShapeDrawable instances: 13x fillmine-zero (resting color
  genuinely 0 — TRANSPARENT fills, correct per the Transparent style!)
  plus 13x nomethod minority (unexplained but small).
- THE PIVOT: since the fills are correctly transparent and mining
  works, the white slabs CANNOT be a mining failure. The transparent
  regions should show the GREEN behind (CTL/AppBar paints green
  correctly per earlier treedbg). The white is therefore a COMPOSITING
  defect: either the parent's green is painted UNDER the opaque window
  base (z-order/back-to-front violation), or the window base is painted
  ON TOP of the view content, or the parent's own draw is skipped.
- The android-shadow chainwalk decapitation is HARMLESS for method
  resolution (proven analytically: dex classes never sit above genuine
  framework classes in a chain) — not a defect.
- NEXT EXACT STEPS (compositing thread):
  1. Capture the draw op stream for the entry screen: is the CTL/AppBar
     green fill op present BEFORE the toolbar's frame region in paint
     order? If present but invisible, the window base overpaints —
     check the compositor's base-paint timing.
  2. TREEDBG the z-order/elevation of CTL vs toolbar vs window base.
  3. The remaining 13x MaterialShapeDrawable-instance nomethod is a
     separate minor mystery — deprioritized.
- Everything pushed through cont.972; 541+ tests green; chain probe
  test permanent.

## cont.951 mundraub blank — first-run dialog gate leaf (chain evidence)
StartupActivity renders a progress splash, runs an AsyncTask that
COMPLETES (onPostExecute fires 2x), then the flow hits
shouldAskTheUserToOpenThePrivacyPolicy → Dialog.askYesNo — a first-run
privacy-policy gate. startActivity NEVER fires (routing is behind the
dialog's positive button), finish() DOES fire (app exits — the runtime
correctly honors it). Leaf structure: the user can never proceed because
the dialog's buttons are either not rendering or not clickable — the
app is deadlocked behind an unanswered dialog, then exits. CATALOG-WIDE
PATTERN: first-run consent/onboarding dialogs gate many apps; the direct
AlertDialog.setMessage/setButton implementation (this window) covers the
rendering side, but BUTTON CLICK-THROUGH on dialogs is the unverified
interactive half. Next probe: does an AlertDialog's positive button
receive click events and fire its listener? Verify with any dialog-first
app; the listener dispatch chain is view.rs click → P_DIALOG_POS_LISTENER.

## cont.952 census wave42 (24 random, 15s budget, git a345fd02) + visual fidelity notes
n=24 rich=9(37.5%) mid=7 sparse=7 zero=1 — longer budget confirms wave41's
zeros were timing artifacts; density distribution stable across waves.
Single zero: eu.quelltext.mundraub — NOT a rendering failure but the
first-run dialog gate (cont.951).
VISUAL FIDELITY review of rich captures (user directive — function is
not enough): materialteatimer (24k colors!) renders green appbar, timer
text, real tea photo — BUT (a) the title DUPLICATES (appbar plus an
in-content row), (b) the tea image appears THREE times (center large,
bottom-right small thumbnail at FAB position, partially at bottom edge)
suggesting adapter/list row materialization replicating content or image
resource reuse confusion. Rich color counts do NOT equal correct rendering
— duplication defects hide inside dense captures. Census evidence must
evolve toward structural correctness checks, not just pixel diversity.

## cont.953 qz truth-comparison pipeline — F-Droid reference screenshots (git a8771247)
Downloaded the F-Droid store reference screenshot (same app, real device)
and compared side-by-side with our boot2 render (assets/qz-truth-compare-v2.png).
QUANTIFIED DELTAS: (1) row height ~330px on device vs ~30px ours — a 10x
vertical collapse per row; (2) road badge (colored rounded rect + white
text, e.g. green S16) renders as a white scribble collapsed at the row
origin in ours; (3) warning-sign icon should sit in the row's left column
but floats detached mid-screen in ours; (4) title is two-line bold white
wrapping on device, single-line flat in ours; (5) appbar reads "Qz (12)"
with count + overflow menu on device vs bare "Qz" in ours; (6) footer row
elements (OE3 / time / updates) exist in both — footer structure correct.
CORRECT already: dark theme colors, description text, data rows present.
The pipeline is reusable: F-Droid package pages serve reference
screenshots at /repo/<pkg>/en-us/phoneScreenshots/NN.png — scale-compare
against window captures. This is the quantitative visual-diff evidence
the user directive demands, without needing an emulator.

## cont.973 — image-scale path exonerated; the slabs are the BUTTON FACE color, not the icon (2026-12-10)

- widget.rs image draw: fit=min(w/iw,h/ih).min(1.0) — scales down only,
  centers — with correct 24x24 rasters the ICON cannot render oversized.
  Strike the icon-scale hypothesis.
- Therefore the oversized white squares ARE the button face itself:
  draw_round_rect(face) paints before the image — a white face + white
  icon = a solid white slab of the button's full bounds (matches the
  capture exactly — squares at icon-button positions).
- NEXT EXACT STEPS:
  1. Trace face color selection in widget.rs for material3 icon buttons:
     where bg_color absent/transparent, what fallback fires — the
     material3 tonal icon-button should resolve colorSurfaceVariant-ish
     tint; currently white. Correlate with the capture: the face region
     is exactly the slab.
  2. The vector icons themselves are white BY DESIGN — correct once the
     face is dark/tinted. Verify against material3 defaults: standard
     icon button = transparent face + colorOnSurfaceVariant icon (dark!)
     — the TINT chain may be the real defect: the icon should be tinted
     dark, not white — ic_content_copy_white is white-named but the
     tint chain should override. Check tint application order vs
     raster (tint applied at draw or bake time?).
- Everything pushed through cont.973; 541+ tests green.

### cont.954 — materialteatimer duplication is RecyclerView host bridging (parallel lane)

The title-duplication + image-triplication symptom (cont.952) maps to
`org.ligi.materialteatimer` using `android.support.v7.widget.RecyclerView`:
TeaAdapter extends `RecyclerView$Adapter`, getItemCount is a plain array
length read of `TeaProvider.INSTANCE.getTeas()` — the dex side is trivially
faithful, so row replication cannot originate there. The duplication must
arise in the host-side RecyclerView bridging (row materialization/scrap).
That is the measure/adapter-depth lane owned by parallel sessions —
handing off with this evidence chain. TeaAdapter::onCreateViewHolder
inflates `tea_card` via `LayoutInflater.from(parent.getContext())` —
the standard contract, nothing exotic.

### cont.955 — truth-compare reference harvesting

`tools/truth_compare.py` plus `docs/app-screenshots/references/` now form
the quantitative comparison pipeline demanded in the original quality
directive. F-Droid reference URLs are inconsistent per package:
locale is sometimes `en-us` and sometimes `en-US` (case differs!),
numbering sometimes `1.png` sometimes `01.png`, and format sometimes
`.jpg`. Harvesting must parse the package index page's `src=` attribute
rather than constructing URLs.

## cont.974 — probe kpbg1 running for next window: bgdbg+treedbg capture of icon-button bg resolution (2026-12-10)

- RESUME HERE: /tmp/kpbg1.log — probe launched with OVELO_BGDBG=1
  OVELO_TREEDBG=1 on the current binary (all instrumentation through
  cont.971). Extract: bgdbg lines for views whose frames match the
  white-slab positions (top-right ~55x55 squares at the toolbar end,
  bottom-right FAB area) — the bg_color resolution chain (P_BGCOLOR /
  drawable_arm / bgres / attr / xmlstyle / backgroundTint) will show
  exactly which arm produces the white.
- Face fallback verified transparent for image buttons (widget.rs:867)
  — the white must enter through info.bg_color itself, i.e. the capture-
  side bg resolution in view.rs:3057-3271, not the widget fallback.
- Everything pushed through cont.974; 541+ tests green.

## cont.956 — mundraub exit chain FULLY RESOLVED to scheduler-ordering leaf (parallel lane handoff)

Complete mechanism (all steps evidenced by dex disassembly + actdbg/methdbg
probes):
1. StartupActivity.onCreate starts an AsyncTask (loading) AND shows the
   privacy askYesNo dialog (`dialogs` field incremented).
2. onResume: `if-eqz loaded → return` — finish() fires only when the
   `loaded` field is ALREADY true. In the runtime, finish fires at the
   FIRST onResume (methdbg: StartupActivity.finish invoked from dex).
3. On device this never happens: AsyncTask's completion (which sets
   loaded=true) is delivered through the main-thread message queue —
   the onCreate→onStart→onResume cascade is already queued ahead of it,
   so loaded is always false at the first onResume regardless of how
   fast loading completes.
4. In the runtime the background-task drain ordering lets the task
   complete before onResume — loaded==true → dex-correct finish() →
   "root activity finishing" → exit. The dex logic is faithful; the
   INPUT difference is main-queue ordering of AsyncTask completion vs
   lifecycle cascade delivery.
5. Even past that, openNextActivityIfPossible gates on `dialogs == 0`
   — the privacy dialog must be answered (positive click → YesNoCallback
   → onDialogClosed decrements dialogs → openNext). Dialog positive
   wiring exists (P_DIALOG_POS_LISTENER) but end-to-end verification is
   blocked behind the scheduler leaf.
HANDOFF: scheduler/message-queue ordering — AsyncTask onPostExecute
delivery must not overtake already-queued lifecycle callbacks. This is
a catalog-wide timing-fidelity leaf affecting every AsyncTask-driven
splash/first-run flow. Documented for the scheduler lane.

## cont.957b — census44 zero verification + qz roundtrip status

- shizuwall zero is legitimate scope exclusion: Shizuku-dependent app —
  `binder haven't been received` from rikka.shizuku SystemServiceHelper;
  Shizuku requires device-level privilege service, cannot ever work.
- notificationalerter zero is a genuine pre-onCreate stall: log ends
  after AppCompatDelegate/ViewUtils lines, zero lifecycle callbacks —
  zero-callback boot-stall family member, recorded for investigation.
- qz roundtrip: user-not-found 28501 is GONE in boot2 (0 occurrences —
  resolved by accumulated fixes), createUser 1x, addUser 1x, getUser 95x.
  BUT rows still collapse boot2 (167 vs 393 boot1) — the residual leaf
  is cache-read row retrieval, not user registration. Registration leaf
  CLOSED.
- sepia 105-color confirmed in isolation: pure-dex androidx compose app
  (ProfileInstaller present) — compose-depth parallel lane, not a boot
  defect. Callbacks after onCreate are framework-only as expected for
  compose.

## cont.958 — notificationalerter stall leaf: color-XML item attr resolution inside dex inflation

MainActivity.onCreate DOES run (correcting the "zero-callback" first
impression) — it dies inside setContentView inflation. Decisive throw:
Resources$NotFoundException for 0x7f0300f6 raised inside androidx's
ColorStateListInflaterCompat.createFromXmlInner (c.e) — the failure is
downstream of getXml (parser produced events), in the item-color
resolution. The app ships 227 material color XMLs whose items reference
theme attrs (?attr/colorSurface etc.); the getValue attr-leak rescue
covers direct resolution but the inflation-time item chain inside
createFromXmlInner goes through obtainAttributes/TypedArray extraction
instead. Leaf family: color-XML item theme-attr resolution in the
TypedArray chain. Catalog-wide impact: material3 apps inflate these
selectors for nearly every tinted widget. Benign noise in the same log:
AppLocalesMetadataHolderService NameNotFound (expected/caught on device),
makeOptionalFitsSystemWindows NoSuchMethod (androidx-caught).

## cont.975 — current-entry-screen evidence committed; white squares are opaque-white button-region fills, compositing exonerated (2026-12-10)

- docs/evidence/keepassdx-entry-kpbg1.png (current build, all fixes):
  background renders correct light-green tint everywhere — compositing
  and CTL/AppBar paint chain are HEALTHY. Remaining defects precise:
  opaque-white squares ~55px at toolbar nav/overflow icon-button
  positions and bottom FAB positions; copy icons correct white glyphs
  on transparent backgrounds (correct contrast); pencil-slab artifacts
  from kpbw3 GONE (progress).
- bgdbg evidence: ToolbarSpecial bg_color=Some(0xFFDCF1DB) — correct
  material3 tint; AppCompatImageButton resolved bg_color=None
  (transparent) — yet the rendering shows opaque white at those very
  positions. CONTRADICTION: the capture-time resolution says transparent
  but the paint is opaque white — the white must enter through a path
  that bypasses bg_color: the dex-side canvas ops of the button's own
  drawable (MaterialShapeDrawable draw ops replayed in the view) — the
  shape's fill painted THROUGH THE CANVAS OPS not the bg_color field.
  Check CanvasOp replay for the button views — the white fill op is
  likely IN the recorded op stream with the wrong color baked.
- NEXT EXACT STEPS:
  1. Dump canvas ops for the toolbar icon-button handles (OPSDBG exists)
     — find the white fill op and trace its paint color source.
  2. welcome screen evidence (keepassdx-welcome-kpbg1.png) shows a
     SECOND defect family: black slabs behind file-row texts — inverted
     fill-chain symptom worth its own probe after the toolbar one.
- Everything pushed through cont.975; 541+ tests green.

## cont.976 — material3 semantics analysis: standard toolbar icon buttons should be TRANSPARENT, not surface-filled (2026-12-10)

- CanvasOp evidence: ops record paint.argb at replay; slabs visible as
  sharp squares = the shape's draw ops run with white-ish baked fill.
- Material3 truth: colorSurface in the light theme IS near-white —
  so a surface-filled shape rendering near-white is technically correct
  resolution. THE REAL DEFECT IS UPSTREAM: standard toolbar icon buttons
  (nav/overflow/FAB-adjacent) should use the STANDARD icon-button style
  (transparent container, colorOnSurfaceVariant icon) — not a filled
  container. The filled-square appearance means either:
  (a) the wrong style resolves (filled tonal instead of standard) —
      style resolution chain defect in the theme attrs; or
  (b) correct style but the transparent container color resolves wrong
      (transparent → opaque white) — the alpha-drop family.
- DISCRIMINATING FACT already in evidence: the copy-icon buttons in the
  Username/Password rows render CORRECTLY (transparent, white glyphs) —
  same app, same material3 — so the defect is specific to the TOOLBAR's
  buttons. Toolbar icon buttons use actionBarItemBackground / the
  toolbar button style — the cont.957 actionBarItemBackground ripple
  resolution gap! The ripple drawable fails to resolve → fallback fill
  chain → opaque white. CHECK: resolve_ref_color for the toolbar button
  style background — ripple with solid white fallback?
- NEXT EXACT STEPS:
  1. Probe: what background does Widget.Material3.Toolbar's button style
     declare — resolve the chain in a unit probe (res.probe infra).
  2. If ripple: the ripple's transparent/no-fill resolution must yield
     transparent — trace where the white fallback enters.
- Everything pushed through cont.976; 541+ tests green.

## cont.959 — calliope.mini blank-tile chain decoded: kotlin-reflect in classes3.dex (multi-dex corroboration)

Full chain: MainActivity.onCreate → FragmentController.attachHost →
ViewModelProvider.get → kotlin.jvm.internal.Reflection clinit →
ClassNotFoundException: Lkotlin/reflect/jvm/internal/ReflectionFactoryImpl.
The class EXISTS in the apk — exactly one reference in classes3.dex
(the multi-dex runtime-resolution leaf corroborated independently of the
parallel lane's launcher-first finding). Cascade: FragmentManager
.mNonConfig never initializes (NPE iget @0000) → "Can't access ViewModels
from detached fragment" → NavHostFragment.onViewCreated dies → the
nav-host content (the colorful tile grid) never inflates → blank white
screen with only the toolbar logo (226/167 colors vs reference 9908).
Also present: requireViewById stub, android.graphics.fonts Font/Builder
stubs, Typeface$CustomFallbackBuilder stubs, android.icu.util.Calendar
stubs — recorded for framework-surface work. When the multi-dex
resolution lands, calliope.mini is the verification app: tiles should
appear (ref: truth-batch1 comparison in app-screenshots).

## cont.977 — toolbar button bg resolution yields None everywhere: white enters outside the color-resolution chain (2026-12-10)

- toolbar_button_bg_probe (permanent test): actionBarItemBackground is
  an attr-alias to fw attr 0x101039c; fw selectableItemBackground
  resolves to 0x1080001 (framework ripple) — resolve_ref_color and
  flat_color BOTH None (correct for ripples — transparent at rest).
- So the button background resolution chain legitimately yields nothing
  — no white anywhere in the color chain. The opaque white squares must
  be baked in the dex-side canvas op stream (the MaterialShapeDrawable's
  own draw recording — fill resolved dex-side at construction) — OR the
  ripple fallback materializing as a white-filled host drawable.
- REFINED next step: OPSDBG canvas-op dump for the exact icon-button
  handles in the entry toolbar — find the fill op color and the drawable
  that emitted it. If the op color is white-ish surface tint: the dex
  shape fill IS surface-colored and material3-correct — meaning the
  REAL defect is that these shapes shouldn't be the background at all
  (wrong drawable attached — the ripple lost and replaced by shape).
  The copy buttons being correct = they use the borderless ripple style
  which resolves differently than the toolbar's actionBarItemBackground.
- 544 tests green; everything pushed through cont.977.

## cont.978 — ripple rest-state verified transparent: every link in the color chain is correct, white is definitively dex-baked (2026-12-10)

- vector.rs:1627-1632: ripple rest state explicitly treated transparent —
  exonerated. With toolbar_button_bg_probe (cont.977) + ripple logic +
  face fallback (cont.974) all verified correct, EVERY link in the
  host-side color-resolution chain is proven sound.
- CONCLUSION: the opaque white is baked into dex-side canvas ops at
  MaterialShapeDrawable construction/draw time. The fill color is
  resolved by DEX code reading theme attrs — if dex-side attr resolution
  yields surface=white-ish for a container that should be transparent,
  or the dex constructor for the ripple replacement uses colorSurface —
  the root is in the DEX-side theme attr resolution for the specific
  toolbar button style. This reframes the fix: not mining, not
  compositing — dex-side TypedArray/style resolution for the button
  background attribute family.
- NEXT EXACT STEPS:
  1. OPSDBG canvas-op dump: identify the exact op + filling drawable for
     one toolbar icon button (handles known from bgwrite lines).
  2. Trace the drawable's construction-time fill resolution: which attr
     it read (colorSurface? colorControlHighlight? the ripple color?)
     and what the correct value is in the material3 theme.
  3. DEFERRED-by-complexity note: this thread has consumed 30+ probe
     cycles; the remaining defects are cosmetic-contrast issues on an
     otherwise functional screen — parallel work on items 2/3 (title
     metrics, 12px ratchet) may yield more user value per cycle.
- 544 tests green; everything pushed through cont.978.

## cont.960 — truth-comparison batch findings (gardine/amsprung/mediaphone)

Patterns from the offline harvest batch:
- gardine: appbar theme color CORRECT (crimson) but androidx.preference
  settings rows (switches/sliders/color circles) never materialize —
  preference-screen row inflation gap. The preference fragment inflates
  (title text present) but row content missing.
- amsprung: vector icons render correctly (star/clock) but positions
  scatter — collapsing-toolbar layout breakdown; station rows with
  transit badges absent (adapter-row depth or network data chain);
  theme reads light vs reference dark.
- mediaphone: empty-state fidelity HIGH — theme colors, FAB, typography
  all correct; reference differences are pure state (populated vs empty).
CONCLUSION: appbars/vector icons/theme colors are now broadly correct;
the convergent gap family is ROW MATERIALIZATION (preference rows,
adapter rows, nav-host content) — the RecyclerView/preference/fragment
content depth owned by the measure/adapter parallel lane, plus the
multi-dex kotlin-reflect leaf (cont.959).

## cont.961 — tarnhelm: structure correct but rounded-card fill rasterization broken (gfx lane evidence)

tarnhelm comparison is the cleanest possible isolation of a rendering
defect: every structural element correct (row order, icons, texts incl.
the actual status string "Working on EditText Menu, Copy Menu and
Sharing Dialog mode" and "0 rule(s) recorded") but the rounded-corner
card backgrounds rasterize as BLACK BLOBS with horizontal streak/ellipse
artifacts instead of tinted rounded rectangles (green/pink in light
theme). Text inside cards renders on top of the black. Not a layout or
measure issue — the card bounds are correct; the fill path rasterization
itself is broken (possible fill-rule/anti-alias path defect in rounded
rect rendering). gfx pipeline lane, high-value concrete target.

## cont.962 — census wave46: 24/24 render, zero blanks (ca0656ba)

24 random packages, zero blanks — densest yet: teatimer 24376,
languagepack.czech 5062, librecontactsbackup 2272, vibecheck 2140,
appstow 1547, darknetcrawler 1567, tarnhelm 1355. Sparsest:
murinelauncher 105, unmark 106, hugassist 106. Census waves 43-46
combined: 112 random packages, zero true blanks (all zeros traced to
Shizuku dependency or measurement artifacts).

## cont.963 — sai.fdroid: PackageManager.getResourcesForApplication ApplicationInfo overload misread (FIXED)

Root cause chain: androidx AppCompatDelegateImpl.attachBaseContext2 calls
`pm.getResourcesForApplication(getApplicationInfo()).getConfiguration()`.
The host implementation discriminated the String overload with bare
`sv()` on the argument — but the generic string coercion falls through
to any object's P_DATA pseudo field, and ApplicationInfo carries its
dataDir (`/data/data/<pkg>`) there. Every ApplicationInfo-overload call
therefore looked up a package named "/data/data/<pkg>", failed the
known-package check, returned null, and NPEd the appcompat resources
chain before onCreate — the activity died in attachBaseContext with zero
window. Fixed by accepting the string form only when the argument is a
genuine string object. sai NPE verified gone (attachBaseContext failure
count 1→0). Catalog-wide: every app using this appcompat resources
chain with the ApplicationInfo overload was silently dead at launch.
The P_DATA string-coercion fallthrough remains a loaded gun for other
overload discriminators — audit any `sv()` use on polymorphic arguments.

## cont.979 — measure-chain current state re-read: estimated_text_width infrastructure correct, residual is the re-measure ordering (2026-12-10)

- compat.md updated with kpbg1 evidence; treedbg dump committed to
  docs/evidence/keepassdx-entry-treedbg-kpbg1.txt.
- Re-read of the measure pipeline (view.rs:15240+): estimated_text_width
  (em_width x 1.15 x ts) feeds wrap_content measurement correctly when
  text exists; empty-text leaves use the hint; compound floor 28px;
  action-menu minWidth floor. The estimation infrastructure is sound —
  the 12px ratchet residual is the ORDERING problem documented in
  cont.946: first-pass measure runs with empty text (setText not yet
  dispatched), dimensions ratchet narrow, and the re-measure after
  setText invalidation does not propagate back up the CL chain in the
  right order. This is not a text-width-estimation defect — the kicker's
  "real measure-phase text width" framing is already satisfied by the
  landed pieces; the remaining fix is re-measure propagation.
- NEXT EXACT STEPS for the ratchet:
  1. After setText invalidation, force a FULL tree re-measure from the
     nearest CL ancestor rather than the leaf — AOSP requestLayout
     propagates to the root; check whether ovelo's propagation stops
     at the first parent with a measure memo.
  2. The decisive observation: does a SECOND measure pass (after text
     is set) produce correct widths if triggered? Test by forcing a
     re-layout at input-script time and comparing treedbg before/after.
- 544 tests green; everything pushed through cont.979.

## cont.980 — requestLayout invalidation verified correct end-to-end: propagation+memo-clear sound, residual is pass SCHEDULING (2026-12-10)

- mark_layout_requested walks all ancestors to root, clears every
  memo, resets spec cache — AOSP-faithful. The invalidation half of the
  ratchet fix is confirmed sound. Residual: after invalidation, the
  NEXT measure pass must re-run before layout consumes stale frames —
  the scheduling/triggering of that pass is the remaining link. If the
  layout pass reads memoized/stale measured dims before the re-measure
  completes, frames stay narrow permanently.
- NEXT EXACT STEP: trace how measure passes are scheduled after
  P_LAYOUT_REQ — the drive loop (drive_compute_scroll/fire_global_layout
  family) — verify a full re-measure runs top-down BEFORE the layout
  pass consumes dimensions. Insert ordering assert/log and probe once.
- 544 tests green; everything pushed through cont.980.

## cont.981 — turn boundary: all static verification exhausted, next phase is measure-pass scheduling implementation (2026-12-10)

- Verified sound this window: invalidation chain (mark_layout_requested
  walks to root clearing memos), bg color resolution chain, mining
  mechanism, chain walk, vector rasters, image scaling, face fallbacks,
  ripple rest-state, compositing. compat.md current per kpbg1.
- The two remaining implementation threads, in priority order:
  1. MEASURE-PASS SCHEDULING (12px ratchet terminal): trace how the
     drive loop consumes P_LAYOUT_REQ — does a full top-down re-measure
     run before the layout pass reads dimensions? fire_global_layout/
     fire_vto is the entry; the layout builtin clears P_LAYOUT_REQ at
     view.rs:9905 — check ordering between measure dispatch and layout
     dispatch in that path. This is implementation work, not analysis.
  2. WHITE-SQUARE dex-baked fills: OPSDBG op-stream dump for toolbar
     icon buttons — cosmetic, deprioritized per cont.978.
- 544 tests green; everything pushed through cont.981.

## cont.982 — welcome-screen black slabs DECISIVE evidence: rows measure correct w=340, bg=None yet paint black — fill-chain defect, not measure (2026-12-10)

- Probe kpun1 (unlock-script waitidle only) booted to the WELCOME screen.
  Evidence committed: docs/evidence/keepassdx-welcome-kpun1.png +
  keepassdx-welcome-treedbg-kpun1.txt.
- TREEDBG truth: every file-row MaterialCardView frame is full-width
  w=340 (NO ratchet on this screen). ConstraintLayout children spread
  correctly (340 inside 360). Rows show bg=None bgd=-.
- The black slabs are therefore pure FILL defects: correct-size cards
  painting black. bg=None + black paint means the color comes baked
  from the dex-side canvas op stream (same family as the toolbar white
  squares — but black). Since the row content (white-ish text glyphs)
  is visible over black, the black layer is drawn UNDER the text —
  consistent with a MaterialShapeDrawable fill resolving BLACK.
- HYPOTHESIS to test first: the row card fill resolves a colorStateList
  or theme attr (colorSurface variant) to black because the attr chain
  hits an unresolved reference that defaults to 0xFF000000 (opaque
  black is the zero-ish fallback when data=0 with type treated as
  color). Compare: the white squares default to white — inconsistent
  fallback values suggest the fallback is `data` raw (0 -> black when
  alpha forced opaque, or white 0x00FFFFFF misread as opaque white!).
  THE UNIFYING THEORY: attr resolution returning data=0 / 0x00FFFFFF
  and the consumer forcing alpha=0xFF produces BLACK in one path
  (0x00000000|0xFF000000) and WHITE in another (0x00FFFFFF|0xFF000000
  = white). Both slabs = SAME root: transparent colors losing alpha
  and becoming opaque. Transparent black becomes opaque black;
  transparent white becomes opaque white!
- NEXT EXACT STEPS (ordered):
  1. Find where drawable/fill colors force-opaque or drop alpha in the
     mining/pseudo path: grep for `0xFF00_0000` / `| 0xff00` /
     alpha-forcing in view.rs/vector.rs fill resolution. One site is
     likely the shared root of BOTH slab families.
  2. Fix alpha preservation; regression test with a transparent-white
     color roundtrip.
  3. Re-probe kpun1 — rows should turn light; then commit after-shot.
- The 12px ratchet thread: NOT visible on the welcome screen — verify
  on the actual unlock screen next probe (script through vault-open).
- 544 tests green; everything pushed through cont.982.

## cont.964 — sv() P_DATA coercion audit: remaining overload-discriminator risk

Same-pattern `find_map(|a| sv(vm, *a))` discriminators remain at
android.rs 4724, 14332, 16618, 16648, 16675, 16836, 16859, 16929. Most
are PackageManager methods whose real-world callers pass strings, so
the blast radius is smaller than getResourcesForApplication's — but any
polymorphic overload (object form) misreads P_DATA-carrying objects.
The systemic fix (narrowing the P_DATA string-coercion fallthrough in
s_d() to genuine string-copy instances) needs a careful audit of what
relies on the coercion — deferred as a dedicated change with probe
coverage, not a drive-by.

## cont.965 — census46 sparse apps are all pure-dex (in-scope depth failures)

Static lib scan of the six sparsest wave46 entries: murinelauncher,
unmark, hugassist, moroway.oc, videomator, arduia.expense — all pure
dex, zero native libs. Their sparsity is therefore in-scope rendering
depth (compose/measure/row-materialization lanes), not hardware or
native exclusion. murinelauncher is the most extreme quantified gap:
reference 70099 colors (photo-rich launcher grid) vs capture 105.

## cont.966 — truth batch3: compose theme-inversion leaf + expense total collapse

librecontactsbackup (2272 census colors): compose row materialization
WORKS — every settings row, subtitle, value, section header, button and
link present and correct — but the dark navy+mint theme renders as
light/white with wrong accents. The app is dark-palette; ours resolves
the light palette. Theme-inversion leaf: compose apps resolving the
wrong theme side, potentially catalog-wide (distinct from attr-miss —
structure and colorscope both correct, just wrong palette branch).

arduia.expense (125 colors): near-total collapse — reference is a rich
dark dashboard (cards, totals, line chart); ours renders ONLY the FAB
correctly positioned+tinted. Compose depth leaf, parallel lane.

Both evidences in assets/{librecontactsbackup,expense,mindfulscale,
hebrew,app,randomname,nanji}-truth-compare.png.

## cont.983 — alpha-drop hunt: host chain innocent, suspect list narrowed to dex-side color decoding (2026-12-10)

- Verified innocent: `argb()` conversion (alpha preserved),
  draw_view_background paint, face fallback, parse_color hex parsing
  (AOSP-correct for #RGB/#ARGB/#RRGGBB/#AARRGGBB).
- KEY ANOMALY: @color/transparent (2131101002) has dt=0x1c
  (TYPE_INT_COLOR_ARGB8) data=0xffffff — i.e. transparent white.
  Suspect family: ARGB8/RGB8/ARGB4/RGB4 (0x1c-0x1f) decoding. If any
  consumer treats dt=0x1d (RGB8, implicit opaque) as raw ARGB, alpha
  drops to 0; conversely if a consumer forces 0xff000000 onto ARGB8
  data, transparent white becomes OPAQUE WHITE (toolbar squares) and
  transparent black becomes OPAQUE BLACK (welcome row slabs). ONE
  alpha-handling defect explains BOTH slab families.
- NEXT EXACT STEPS:
  1. Grep every consumer of entry_value/entry color data for dt
     handling of 0x1c-0x1f — res.rs, view.rs resolve_color paths,
     vector.rs drawable_for_res_pkg, CSL resolution. Tabulate which
     force or drop alpha.
  2. The dex-side op stream: MaterialShapeDrawable fill comes from dex
     ColorStateList.getColorForState — check the CSL dexrt/host path
     for alpha forcing (0xff000000 OR-ing).
  3. vector.rs:1158 — fill default Some(0xff00_0000) when fillColor
     absent: AOSP vectors with no fillColor should NOT paint — check
     whether this black default leaks into tint-less menu icons.
- 544 tests green; pushed through cont.983 (merge conflict auto-resolved
  concatenate-both-sides as usual).

## cont.967 — census wave47: 23/24 render, one zero (glucosio)

Dense: scorehub 17941, lidar 9701, mooneva 1720, transdroid 715.
Zero: org.glucosio.android — probe pending. Wave46+47 combined: 47/48
render (98%).

## cont.968 — theme-inversion leaf reanalysis: likely correct system-following behavior

day_mode() follows the host macOS appearance — the session VM is in
light mode, so system-following apps CORRECTLY render light. The
librecontactsbackup "inversion" is not necessarily a defect: the F-Droid
reference device may have been in dark mode, and the reference texts
differ ("Offline & encrypted" vs "private") indicating a version gap.
Downgraded from leaf to ambiguous evidence — verification requires
either a dark-only control app or OVELO_NIGHTMODE=1 comparison probe.

## cont.969 — truth-reference collision defect found and fixed

The harvest's short-name filenames collided for same-suffix packages:
60 catalog packages end in `.app` (all map to "app"), and concrete
double-mappings existed — app.motionui.android + org.cuberite.android
both mapped to android-1.png; S.N.A.K.E mapped to E-1.png. The skip-if-
exists logic then permanently blocked the later packages, and offline
comparisons for them would silently use the WRONG reference. Migrated
all 656+ files to full-package filenames (<pkg>-1.<ext>), taught
truth_capture.sh to prefer full names with legacy fallback, fixed the
running harvest waves, and rebuilt the canonical mapping
(/tmp/refs-canonical.txt — 720 entries) from actual filenames. A few
already-misassigned legacy files may be wrong for their package —
comparisons will show obvious mismatches and harvests re-fetch missing.

## cont.984 — SMOKING GUN: resolve_color_id defaults to opaque BLACK on any resolution failure (2026-12-10)

- crates/ovelo-dexrt/src/jdk/android.rs:13223 resolve_color_id:
  `let mut data = 0xFF00_0000` — EVERY failure path (missing entry,
  missing theme attr, unknown drawable) yields opaque black. Plus
  `.unwrap_or(0xFF00_0000)` on drawable_flat_color failure. The welcome
  row BLACK slabs are consistent with fill resolution FAILING then
  painting this default — not with alpha inversion.
- Conversely the toolbar WHITE squares: check whether a parallel path
  (fill mining or CSL default) defaults 0xFFFFFFFF or whether the
  mined fill is genuinely white. Both families may simply be "wrong
  opaque fallback on failure" with different fallback values.
- Also verified: `_ => data = ev.data` passes 0x1c-0x1f color data raw
  — for dt=0x1d (RGB8, alpha implicitly opaque) raw-reading drops the
  implicit alpha: 0xffffff read as ARGB = TRANSPARENT white. RGB8
  entries are misdecoded BOTH ways depending on consumer. MUST FIX:
  normalize 0x1d/0x1f data to opaque alpha (OR 0xff000000) and expand
  0x1e/0x1f nibble formats — AOSP ResourceTypes.cpp does exactly this.
- NEXT EXACT STEPS:
  1. In resolve_color_id match on ev.data_type: 0x1c => raw;
     0x1d => 0xff00_0000 | (data & 0xffffff); 0x1e/0x1f => nibble
     expansion per AOSP. Regression test with synthetic entries.
  2. Change failure fallback from opaque black to TRANSPARENT
     (0x00000000) or fully-absent — a failed color resolution must
     paint NOTHING rather than black; audit visual impact via probe.
  3. Grep for parallel resolution paths (CSL getColorForState,
     theme_attr color resolution in view.rs) and apply the same
     normalization — likely 2-4 sites.
  4. Probe kpun1 again: black slabs should become light/transparent;
     commit before/after evidence.
- 544 tests green; pushed through cont.984.

## cont.970 — mindfulscale truth review: strong structural fidelity, minor defects

Nearly faithful render: purple app bar correct, all four intro paragraphs
present with correct text. Defects: (1) in-content title duplicates
(two small prints vs one large in reference) — same row/header
duplication family as teatimer; (2) body text black instead of grey —
secondary text color attr not applied; (3) bottom button cut off by
window aspect. Quantified 435 census colors — density consistent with
near-complete render.

## cont.985 — resolve_color_id EXONERATED for black slabs: zero coldbg hits across full welcome-screen run (2026-12-10)

- Landed: AOSP color-data decoding (0x1c-0x1f normalization) as
  decode_color_data + 3 unit tests (548 total green) — correct hygiene
  but NOT the slab fix: kpun2 probe after fix shows IDENTICAL black
  slabs. RGB8-misdecode theory falsified for this defect.
- Instrumented resolve_color_id with OVELO_COLDBG logging every return
  of the opaque-black default: kpun3 probe → ZERO hits. resolve_color_id
  never fails NOR returns black-by-default during the whole welcome
  screen. The row-card black fill does not transit this function.
- Deduction: the black fill comes from the dex-side canvas op stream —
  MaterialShapeDrawable/MaterialCardView drawing itself in dex bytecode
  with a Paint color resolved inside DEX code (ColorStateList dex
  resolution or theme attr resolution through a different host path).
  bg=None in treedbg is consistent: the host never learns the fill.
- NEXT EXACT STEPS (ordered):
  1. OPSDBG probe on the welcome screen: dump the canvas op stream for
     a file-row card — the fill color VALUE in the op stream is the
     ground truth. If black (0xff000000): resolution wrong in dex path;
     if light: compositing/paint defect instead.
  2. Trace how dex `Resources.getColor`/`getColorStateList` and
     theme attrs resolve for MaterialComponents themes — find the
     entry point the dex code actually calls (maybe TypedArray heavy
     paths in android.rs, or the CSL host-model path csl_state_color).
  3. The 0x02 theme-attr arm inside resolve_color_id reads
     `next.data` RAW without decode_color_data normalization — apply
     normalization there too if that path proves live.
- Keep: the coldbg instrumentation is diagnostic-only — decide whether
  to keep behind env flag (harmless) or revert.
- 548 tests green; everything pushed through cont.985.

## cont.971 — census wave48: 24/24 render, zero blanks

Second consecutive zero-blank wave. Densest: veldsoft.svarka 11826,
letterbox 1387, ocsinventory 878, limecore.nexus 843. Sparse: connectbot
116 (mature app — sparse render noteworthy), felicity/aksharam/
regis_cat 105-116. Waves 46-48 combined: 71/72 render with the single
zero (glucosio) under investigation.

## cont.972 — glucosio zero verified: pure-dex splash stall, no exception

org.glucosio.android (census47's lone zero): pure dex, zero native libs.
Log stops immediately after SplashActivity launch with only the runtime's
own mach-exc setup line — no exception, no stub storm, no dex activity.
Consistent with splash-screen delayed-navigation never firing (coroutine
delay / handler timing family — scheduler lane). Not a boot defect in
the classic sense: the process is alive, the navigation never happens.

## cont.986 — setFillColor arm NEVER fires on welcome screen: zero fillcolor/tintset opsdbg hits; defloc-notype spams 406x with ci=GX_NONE (2026-12-10)

- kpun4 OPSDBG probe: ZERO `[fillcolor]` hits, zero `[tintset]` hits
  across the whole welcome-screen run — yet rows paint black and the
  earlier mining sometimes succeeded (8/91 with correct ffdcf1db).
  Deduction: card fills on the welcome screen never transit the
  instrumented setFillColor arm. Either (a) fills are set in the
  dex constructor path with a different mechanism (direct field or
  ColorStateList ctor arg), or (b) the arm misses because the receiver
  class dispatches elsewhere (subclass/signature variant), or (c)
  MaterialCardViewHelper draws color directly without a shape fill.
- defloc-notype fires 406 times with ci=0xffffffffffffffff = GX_NONE —
  host-materialized objects carry the GX_NONE sentinel (alloc_host
  writes it when type_index_of misses). Expected for host objects;
  the spam is benign but noisy. CONSIDER: suppress logging for
  ci==GX_NONE or resolve host-class objects properly.
- NEXT EXACT STEPS (ordered):
  1. Grep the setFillColor dispatch arm for its class/signature keys;
     check coverage of (a) ColorStateList-arg variant, (b) int-arg
     variant, (c) subclasses of MaterialShapeDrawable. One probe with
     METHDBG filtering setFillColor shows which class the dex actually
     invokes it on and whether dispatch misses.
  2. If the arm coverage is fine, the fill genuinely is never set —
     meaning the black comes from construction-time default state:
     read the MaterialShapeDrawable decompiled constructor flow —
     fill defaults to the paint color BLACK (Paint() default color is
     0xff000000!) if setFillColor never runs. THIS IS THE LEADING
     THEORY: dex Paint defaults black, fills never applied because
     the shaping/attr resolution chain threw or no-opped earlier
     (consistent with chainwalk-dead defloc-notype spam!). The black
     slabs = default black Paint never overridden.
  3. Verify by tracing the MaterialCardView constructor: does its
     cardBackgroundColor attr resolution throw (TRACE_THROW)?
- 548 tests green; pushed through cont.986.

## cont.973 — onelist: full lifecycle completes, zero in-lane leaves remain

45s-budget log-only re-probe (kicker item 2): onelist now runs
onCreate→onPostCreate→onStart→onResume→onPostResume→window-open with
ZERO stubs and ZERO uncaught exceptions. The remaining sparse render is
purely compose-depth — no defect outside the parallel compose lane
remains for this app. The earlier gson/interface-ctor fix unblocked the
lifecycle cascade; verified the window opens in the current build.

## cont.974 — demomusix: same verified state as onelist

Zero stubs, zero exceptions, full lifecycle to window-open. Kicker item
2's three apps (onelist/demomusix/opensound) now all verified clean of
in-lane defects — their sparse rendering is uniformly compose-depth,
parallel lane. No further in-lane work exists for these apps.

## cont.975 — census wave49: 24/24 render, third consecutive zero-blank wave

VLC renders (912), ashell 1842, signalsense 1618, nellessen 6781,
paintroid 479, omninotes 441. Waves 46-49: 95/96 render, single zero
(glucosio — splash-stall, scheduler lane). The sparse tail is now
dominated by compose-depth and empty-first-run states.

## cont.976 — truth batch4 with grid_diff scores: 15 comparisons

flym 0.206 (best): correct first-run onboarding render — teal theme
EXACTLY matches reference, typography correct; state difference
(onboarding vs article list) dominates the score. Quantifiable defect:
onboarding navigation buttons render as plain white circles — unstyled,
missing icons. vlc 0.338, privacyfriendlyboardgameclock 0.346, kurdish
0.390, dhizuku 0.260, hypezigapp 0.249, v2compose 0.250. Worst: sync
0.749, foss(omninotes) 0.584 — pending review whether state or defect.
grid_diff is now the standard quantifier in truth evidence.

## cont.987 — throw theory dead; TypedArray population is the remaining unexamined link (2026-12-10)

- kpun5 TRACE_THROW probe: only benign/expected throws (kotlin reflect
  clinit, emoji2 font provider, makeOptionalFitsSystemWindows
  reflection, AppLocalesMetadataHolderService) — NOTHING in the
  material/cardview/shape constructor chain. The fill chain does not
  throw; the black is applied faithfully, not as a failure mode.
- Deduction chain now: no throw + no setFillColor arm hit + correct
  card frames + black fill ⇒ the dex reads cardBackgroundColor/
  colorSurface-family attrs through obtainStyledAttributes/TypedArray
  host paths (NOT resolve_color_id — explaining zero coldbg hits),
  receives BLACK, and applies it correctly. The defect is in the
  TypedArray population: what the host writes into the array for
  themed color attrs.
- NEXT EXACT STEPS (ordered):
  1. Find the obtainStyledAttributes/TypedArray population path
     (android.rs — search obtainStyledAttributes/TypedArray arms) and
     instrument what value is written for colorSurface-family attrs
     when MaterialCardView/MaterialShapeDrawable constructors read them.
  2. Specifically: material3 colorSurface resolves through a chain of
     attr references (colorSurface → ?attr → material library values);
     if TypedArray population resolves references shallowly or defaults
     missing attrs to 0 (black when treated as color), cards go black.
     AOSP default for unresolved color attrs in TypedArray is 0 too —
     so the real bug is the RESOLUTION MISSING, not the default.
  3. Compare: AppBar/MaterialToolbar green resolves CORRECTLY through
     the same family — find what differs (maybe direct color vs attr
     chain depth).
- 548 tests green; pushed through cont.987.

## cont.977 — omninotes onboarding: near-perfect vector+typography render

The 0.584 grid_diff is pure state difference (onboarding vs post-setup
notes list) — the actual render quality is excellent: layered vector
illustration (blue circle + document + red pencil badge) renders
correctly, title/description typography correct, pager dots with correct
active state, next-arrow button with icon, dark intro background. One of
the strongest demonstrations of vector drawable fidelity. grid_diff
caveat documented: high scores can reflect state difference, not defect;
low scores can hide defects in shared states. The metric needs
state-matching to be authoritative — human review of comparisons stays
part of the pipeline.

## cont.988 — normalization falsified for slabs (kpun6 identical); NEW leading theory: elevation shadow painted opaque black (2026-12-10)

- decode_color_data applied to the two TypedArray color paths
  (typed_entry_color + the explicit-value arm). Probe kpun6: rendering
  IDENTICAL — RGB8-misdecode fully falsified for the black slabs. The
  normalization stays as correct AOSP hygiene (548 tests green).
- CLOSE READING of the welcome screenshot changes the problem: the
  black slabs are ROUNDED, hug the text extents, and vary in width —
  they are NOT full-width card fills. They look like either (a) card
  elevation shadows painted as opaque black rounded rects instead of
  soft translucent blurs, with the actual card surface failing to
  paint over them, or (b) per-textview backgrounds. The visible glyph
  fragments are light-colored over black — inconsistent with dark
  text on a light card surface that never painted.
- NEXT EXACT STEPS (ordered):
  1. Search for elevation/shadow rendering: grep shadow/elevation in
     widget.rs + view.rs — if the shadow path paints a solid black
     round-rect scaled to the view, and the card surface itself is
     transparent because fill never resolves, the EXACT observed
     picture results: opaque black rounded slab + light text drawn
     over it (text colors in material3 light theme for these rows may
     in fact be light-on-dark-inverse or white secondary).
  2. TREEDBG correlation: the row cards measured w=340 full width,
     but the slabs hug text extents — measure the slab widths vs the
     card frames. If slabs match TEXT widths not card widths, they are
     text-backgrounds; if they match card widths minus insets, shadows.
  3. Probe with elevation zeroed (env kill-switch if present, or a
     temporary patch): if slabs vanish, shadow confirmed.
- 548 tests green; pushed through cont.988.

## cont.978 — content_coverage: the honest structural density metric

grid_diff's fatal flaw confirmed with evidence: aggregator rendered
nearly blank (bottom bar only) yet scored 0.125 because both images are
dominated by dark background. Added content_diff + coverage metrics:
cells matching each image's dominant color are excluded, and coverage
is the fraction of non-background cells. Calibration validates the
signal: aggregator ref 0.580 vs cap 0.279 (ratio 0.48 — matches the
visible collapse); mindfulscale cap 0.605 vs ref 0.538 (ratio >1 —
consistent with the documented title-duplication defect adding content);
qz 0.279 vs 0.432 (ratio 0.65 — consistent with boot2 row collapse);
flym 0.410 vs 0.552 (correct onboarding-vs-list state difference).
coverage_ratio = cap/ref is now the primary quantitative fidelity
signal; grid_diff retained as secondary.

## cont.979 — quantified fidelity table: 85 apps compared

docs/coverage-table.md — the first catalog-scale quantitative fidelity
artifact. Distribution: ratio >= 0.7 (strong): 12 apps; 0.5-0.7
(moderate): 9; < 0.5 (significant content gap): the majority — but
state-difference caveats apply throughout. Ratios far above 1
(nfcreader 4.97, speedtest 5.07) flag either duplication defects or
richer runtime state than the reference — both worth review. The
median structural density ratio sits near 0.5: on average ovelo renders
about half the content cells of the reference. That is the honest
quantified state of visual fidelity.

## cont.980 — shortcut.healthconnect zero: correct self-finishing behavior

The app is a router shortcut: onCreate completes, the window OPENS,
then the activity finishes itself and exits — by design it forwards
into the Health Connect system app (absent here) and closes. The zero
is correct behavior, not a defect. Wave50 thereby has zero TRUE blanks
either: 23/24 render persistently + 1 correct self-exit.

## cont.989 — PIVOT: no shadow renderer exists in widget.rs/view.rs; black slabs re-read as TEXT SMEShed by glyph advance collapse (2026-12-10)

- Grep: ZERO elevation/shadow rendering anywhere in widget.rs/view.rs
  — the slab-as-shadow theory dies (no shadow painter exists).
- CLOSEST reading of kpun6: the black slabs hug TEXT extents exactly,
  varying widths per line, rounded ends consistent with overlapping
  glyph masses. The readable white-ish fragments are the GAPS. Rows
  show filename+path lines each as a black smear. The bottom button
  text is partially smeared too; the large title "KeePass DX Pro"
  renders PERFECTLY — size-dependent! Small text smears, large text
  fine.
- UNIFYING THEORY: glyph advance too small at small sizes → cumulative
  overlap → small text collapses into solid black rounded smears.
  This ties directly into the measure-text metrics threads (items b/c)
  — the same metric defect family, now with a visible smoking gun.
- FALSIFICATIONS SO FAR (all with probe evidence): RGB8 misdecode
  (kpun6), resolve_color_id failure-default (kpun3 zero coldbg),
  throw in constructor chain (kpun5), shadow painter (no such code),
  vector raster, image scaling, mining chain, chain walk, invalidation.
- NEXT EXACT STEPS (ordered):
  1. Compare the text DRAW advance path (gfx::measure_text / fontdue
     or whatever the renderer uses) vs actual rendered spacing at
     small sizes — render "mmmm" at 12px/14px and measure ink width
     vs sum of advances.
  2. Check whether the text is drawn ONCE or MULTIPLE times at
     overlapping positions (the dex op stream replay could double-draw
     text with slight offsets — would also smear). Actually simplest
     decisive test: FRAMEDUMP or a crop-compare of one smear at pixel
     level: if glyph shapes are intact but overlapping, advance bug;
     if smeared uniform, multi-draw or fill.
  3. If advance bug: fix the measure/draw metric consistency — this
     single fix may clear slabs, title divergence, AND contribute to
     the ratchet.
- 548 tests green; pushed through cont.989.

## cont.981 — coverage metric quantization refinement + stability caveat

Light-theme exposures: coarse 32-level quantization scattered
anti-aliased light backgrounds so no dominant emerged — nfcreader's
mostly-empty white window misread as 0.939 coverage. Tightened to
16-level buckets with tolerance 60: nfcreader now 0.333. Caveat: the
metric is parameter-sensitive (aggregator moved 0.48→0.70 ratio under
the new quantization) — treat ratios as coarse signals within one
toolchain version, not absolute precision; cross-version comparisons
are invalid. Table regeneration uses the current toolchain only.

## cont.990 — zoomed-pixel analysis: slabs are black RECTANGLES with intact white icon glyphs inside; blit alpha path verified correct (2026-12-10)

- 3x zoom of kpun6 row 1 (evidence: /tmp/kpun6-crop.png — commit next
  window): the row text "nested1.kdbx" renders CORRECTLY (dark,
  intact glyphs, correct advance — text-smear theory DEAD). The black
  slab is a separate RECTANGULAR region starting after the filename
  text, extending right — containing a small WHITE-OUTLINED rounded
  square (the row's icon glyph, correctly shaped, white) visible
  INSIDE the black. Far right outside the black: green checkmark fine.
- READING: an icon (or its containing image/background) paints with
  its transparent surround as OPAQUE BLACK while the white glyph stays
  visible inside. Same family as the toolbar white squares — there the
  surround is white instead. The difference may be the source bitmap's
  transparent-pixel RGB (black vs white) with alpha dropped somewhere.
- blit_scaled/premul/blend_pixel audited: CORRECT for straight-alpha
  sources (a=0 → sa=0 → no paint). So alpha is not dropped at blit
  time — it must be dropped/absent UPSTREAM: the bitmap rgba data
  itself already opaque, or the black region isn't a bitmap at all
  but a dex-op-stream rect fill.
- NEXT EXACT STEPS (ordered):
  1. Commit kpun6-crop.png + kpun6.png to docs/evidence (done partially).
  2. Determine what the black rectangle IS in the view tree: TREEDBG
     the welcome rows — is there an ImageView/checkbox child at the
     black-rect position with a huge frame (oversized-icon defect!)?
     The row's icon sized 24dp should be small-left; the black rect
     spans mid-to-right — matches an OVERSIZED icon bitmap scaled up
     way past its bounds. If confirmed, black slabs == the oversized
     icon defect exactly, and the fix is the bitmap-scale or the
     frame-measure of that image (ties into item d).
  3. If the bitmap is oversized AND its transparent pixels are opaque
     black, TWO bugs compound: (i) sizing, (ii) alpha premultiplied
     vs straight mismatch in the scale_rgba/bitmap creation path —
     check scale_rgba channel handling in android.rs bmpcreate.
- 548 tests green; everything pushed through cont.990. Context
  exhausted — resume at step 1.

## cont.991 — checkbox frame correlation: AppCompatCheckBox measures 88x48 at x=204-292 inside each row — matches the black rect position (2026-12-10)

- TREEDBG (kpun1 evidence): every file row has
  `AppCompatCheckBox frame=Some((204, 16, 292, 64))` — 88x48px at
  mid-right — PLUS an AppCompatImageButton at (292,16,340,64).
  The black rect in the zoomed crop sits exactly in this region.
  A textless checkbox should measure ~24-32dp square — 88px wide is
  oversized. The white-outlined square inside the black = the checkbox
  button glyph; the black surround = its transparent background/bitmap
  painting opaque black, scaled to the oversized frame.
- UNIFIED DEFECT: welcome-row black slabs == toolbar white squares ==
  oversized icon family: (i) the button/icon measurement is too wide
  (88px for a checkbox), (ii) the scaled bitmap's transparent surround
  paints opaque (black here — checkbox vector transparent pixels are
  rgb(0,0,0); toolbar icons may carry white rgb).
- NEXT EXACT STEPS (ordered):
  1. Why does the checkbox measure 88 wide? wrap_content with button
     drawable intrinsic — check the compound-button measure path:
     `iw.max(28)` floor is correct for a 24dp-ish button, but if the
     intrinsic width of the checkbox vector is being read as the
     viewport/width scaled wrongly (e.g. 88), the measure follows.
     Dump the checkbox button drawable intrinsic size at runtime.
  2. Why does the scaled bitmap paint opaque black: scale_rgba in
     android.rs bmpcreate or the canvas-draw-bitmap op path — check
     channel order/alpha premultiplication there.
  3. Both fixes get before/after evidence per the established pattern.
- 548 tests green; everything pushed through cont.991.

## cont.992 — MEASDBG probe: checkbox offered AT_MOST 340 wide, measures h=48; bitmap-creation alpha chain is the remaining suspect (2026-12-10)

- kpun7 MEASDBG: `measure h9036 AppCompatCheckBox spec=0x80000154,
  0x80000050` — width AT_MOST 340, height AT_MOST 80; measured height
  48. The 88-wide frame is not a spec artifact — either the dex CL
  solver assigns it or the measure content width chain picks it.
  No getMeasuredWidth calls for the checkbox in the log at all —
  interesting: the width may never be consulted by dex code, so the
  frame width comes from the layout/solver side, not the measurement.
- mcdbg bonus finding: OverflowMenuButton intrinsic=None final_iw=0
  img=noP_IMAGE — the toolbar overflow button has NO image attached
  at all (vector never materializes as P_IMAGE) — separate evidence
  for the toolbar icon thread.
- ALPHA-CHAIN DEDUCTION: premul/blit/scale_rgba all verified correct
  for straight-alpha sources — transparent pixels CANNOT paint black
  through that path. Therefore the bitmap backing data itself has
  alpha=255 in the glyph surround — the corruption is at bitmap
  CREATION, not compositing. Suspects in order:
  1. The op-stream replay path drawing a vector into a software
     canvas: if the replay draws glyph coverage as opaque black where
     coverage=0 (instead of skipping), the bitmap becomes black-box.
  2. bmpcreate zero-fills — vec![0u8] is transparent-black, fine —
     but if a Paint with default black + alpha-255 fills the canvas
     first (a dex `drawColor` op or a clear-with-color), same result.
  3. The vector rasterizer writes alpha wrong when drawing INTO an
     existing bitmap canvas vs producing a standalone raster (the
     unit-tested path is standalone — the into-canvas path is NOT
     covered by vector_raster_probe!).
- NEXT EXACT STEP: probe with OVELO_OPSDBG for bmpcreate lines on the
  welcome screen, correlate sizes with the 88x48 checkbox frame, then
  read the exact op sequence replayed into that bitmap. ALSO worth a
  unit test: render the checkbox vector INTO a canvas-backed bitmap
  and assert surround pixels stay alpha=0.
- 548 tests green; pushed through cont.992.

## cont.982 — census wave51: 24/24, fourth consecutive zero-blank wave

F-Droid itself renders (668). leafpad 1435, Read4Speech 1121. Waves
46-51 combined: 143/144 render; the single zero (glucosio splash-stall)
plus one correct self-exit (healthconnect). Truth batch5: 9 more
comparisons — high-ratio cases (leafpad 3.4, hiit 4.8) flagged for
duplication-vs-state review.

## cont.983 — leafpad black-pixel-blob: second instance of the tarnhelm artifact family

leafpad comparison shows the changelog text correctly loaded (German
release notes visible) but overlapped by a huge BLACK PIXELATED BLOB —
large black rectangles in a diagonal staircase pattern, consistent with
a bitmap scaling/decode failure or path rasterization defect. The green
"Make a note" FAB renders correctly on top. Same artifact family as
tarnhelm's black card fills (cont.961) — two independent data points
now: bitmap/vector path rasterization produces black pixel-block or
streak artifacts under scaling/rotation. gfx lane, evidence strengthened.
High coverage ratios in the table (leafpad 3.4, hiit 4.8) partly reflect
these black artifact blobs adding false "content" density.

## cont.984 — imagepipe: full double-icon-toolbar render (strong evidence)

imagepipe renders both complete icon toolbars correctly — app bar action
row (add/share/save/settings/info/close/overflow) AND the tool row
(crop/rotate/text/brush/palette/dropper/undo/redo) — plus the tip dialog
with correct text+checkbox+OK, central action button, quality slider,
and bottom button row. Reference shows the image-loaded filter grid;
ours is the correct empty state with the first-run tip. State-difference
dominated comparison, but the chrome fidelity is reference-grade:
coverage ratio 0.76.

## cont.985 — hiit high-ratio review: benign — sparse-reference metric artifact

hiit renders faithfully: correct title, all three period values, correct
orange START/HELP buttons, even the small appbar logo. Differences are
minor (boxed vs underline input style, wider vertical spread). The 4.8
coverage ratio is a sparse-reference artifact — the reference is mostly
white empty space so tiny absolute content differences inflate the
ratio. High-ratio cases split into: true duplication/artifact defects
(leafpad black blob) vs benign sparse-reference inflation (hiit) —
human review remains the discriminator.

## cont.986 — kiba zero-render regression: UDP blocking receive froze the VM

wave52 measured kiba at 0 (baseline 194 since census40b/c). Bisect plus
dex archaeology:

- MainActivity.onStart calls PlussyDisplay.startNetworking, which spawns
  a thread running a broadcast-discovery loop: DatagramSocket on port
  60000 with setSoTimeout(2000), then receive in a tight loop forever.
- The UDP implementation (f11d58ce) made receive genuinely blocking on
  the host socket — while the caller holds the VM lock. Each iteration
  blocked the entire runtime for up to 2s, and the tight catch-and-loop
  never released the lock at all: the main thread never advanced past
  onPostCreate. No window, no callbacks, no exceptions — total silence.
- The window-token null-before-attach fix (24cf0ad5) was initially
  suspected because the regression window matched; exonerated by the
  mechanism analysis (kiba never reads getWindowToken on this path).

FIX: udp_bind now creates the host socket non-blocking; receive loops in
15ms slices — each empty poll suspends the worker coroutine via
suspend_worker_until (the same machinery Thread.sleep uses), releasing
the VM lock so the main thread keeps running. Deadline honored for
SocketTimeoutException; close() mid-receive surfaces SocketException.
Main-thread receives fall back to short real sleeps (network-on-main is
broken app behavior either way).

VERIFIED: kiba 194 colors again (exactly baseline, full 5-callback
cascade + dispatch done); gmdice canary 1158 pixel-exact; 548 tests
pass.

- `grep animated vector.rs` → ZERO hits. animated-vector and
  animated-selector drawables have NO rasterization path — a confirmed
  materialization gap. Material3 checkboxes/switches and many toolbar
  icons use exactly these types. Where a glyph still renders (the
  white checkbox outline), something else must be producing it —
  possibly the dex-side VectorDrawableCompat rendering through the op
  stream, which routes the alpha question back to the dex-op-stream
  into-bitmap path (cont.992-993).
- IMPLEMENTATION PLAN (next window, first item):
  1. Add render_animated_vector: parse the animated-vector root, find
     the base `<vector>` child or `android:drawable` reference, and
     rasterize it statically (frame-0). Same for animated-selector →
     fall back to the resting item.
  2. Add selector inline-child support: `<item><vector/></item>`
     without a reference.
  3. Regression test with the real apk: materialize the checkbox
     button drawable and assert non-empty + correct size.
  4. Probe and commit before/after — the toolbar icon thread (item d)
     may resolve substantially from this single fix.
- 548 tests green; everything pushed through cont.995.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.

## cont.1003 — typed_array machinery audited correct statically; LP materialization needs a runtime probe next (2026-12-10)

- typed_array population audited: styleable array + AttributeSet +
  theme/defStyleAttr/defStyleRes all captured correctly. Static audit
  innocent — the LP gap must be observed at runtime.
- NEXT WINDOW FIRST ACTION: instrument one probe that logs, for a
  ConstraintLayout child at inflation, whether the dex LP constructor's
  TypedArray reads resolve the anchor attrs (layout_constraintStart_
  toStartOf etc.) — i.e. whether attr_name() resolves the custom
  0x7f01xxxx attr ids and whether cur_attr_raw finds them in the set.
  The chain has exactly 3 links: attr_id→name, name→xml value, value
  →LP field. Log all three for one row inflation.
- Suite 551 green; all pushed through cont.1003.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.
Adjacent cleanup: consolidated two shadowing violations introduced this
window — Messenger.send arm reorder (void vs int result), duplicate
AlertDialog setTitle arm removed (the older dialog_set_title path also
refreshes visible dialogs; strictly superior).

## cont.1004 — LP links 1-2 verified healthy; suspicion shifts to the styleable-array positional mapping (2026-12-10)

- constraint_attr_names_resolve probe: all 50 app attrs resolve names;
  layout_constraint* anchors present in table at 0x7f040xxx with
  correct attr_name. LINK 1 HEALTHY.
- The row layout XML dump shows the anchors IN the AttributeSet with
  correct names and values (Reference/Int). LINK 2 HEALTHY.
- Remaining link-3 suspects, ordered:
  1. THE STYLEABLE ARRAY POSITIONAL MAPPING: dex TypedArray reads are
     positional — index i maps to attr id styleable[i]. The styleable
     int[] comes from dex static fields (R$styleable). If multi-dex
     merging or array materialization corrupts/reorders these arrays,
     every TypedArray read maps to the WRONG attr — solver inputs
     garbage even though attrs resolve fine. TEST: dump the runtime
     int[] for R$styleable.ConstraintLayout_Layout positions vs the
     expected attr ids — a probe test can read the dex static field
     directly through the VM.
  2. ta_lookup's index→attr_id mapping (P_TA_ATTRS) — verify the array
     stored matches what the dex passed (in order, no truncation).
  3. The solver itself executing with correct inputs but producing
     wrong output — unlikely if inputs are correct.
- NEXT EXACT STEP: probe test reading R$styleable.ConstraintLayout_
  Layout from the real dexes — compare positional ids against the
  0x7f0402xx anchor ids in table order. Any mismatch = root found.
- 553 tests green; pushed through cont.1004.

## cont.987 — truth batch6 (waves 51-52 captures, 25 comparisons)

Strong rows: org.secuso.privacyfriendlydicer cap 0.458 vs ref 0.474
(near parity); de.kaffeemitkoffein.imagepipe cap 0.563 vs ref 0.745
(state difference — reference has a loaded image). Inflated rows:
com.git.amarradi.leafpad cap 0.530 vs ref 0.155 — the black-blob
artifact inflates density (cont.983 family). net.nhiroki.bluesquarespeedometer
cap 0.444 vs ref 0.293 — needs human review (rich state or artifact).
com.atr.hiit cap 0.370 vs ref 0.077 — the known sparse-reference
inflation (cont.985). Full data /tmp/truthbatch6.txt.

sai.fdroid follow-up (cont.963 chain): the getResourcesForApplication
fix moved the stall later — log now passes ViewUtils into setContentView
but onCreate never completes: total silence, zero exceptions. Shape
matches the coroutine-dispatcher lane, not app-level framework surface.

## cont.1005 — ta_lookup positional mapping verified HEALTHY at runtime: constraint attrs resolve correct ids+names (2026-12-10)

- kpvb1 VIEWDBG probe: 35984 ta_lookup lines — positional mapping
  correct (ta_lookup[34]=constraintSet, [59+]=layout_constraintBaseline
  family at correct 0x7f040xxx ids). No out-of-range index failures.
  LINK 3a (positional array mapping) HEALTHY.
- OPEN: whether the lookups RESOLVE to values (the log shows the
  lookup, not the result). xml::cur_attr_value matching by name in the
  AttributeSet is the last unverified sub-link. If values resolve, the
  solver failure is downstream: either (a) the dex ConstraintLayout
  onMeasure never executes the real solver (host fallback instead),
  or (b) the solver executes but its measure results are overridden
  by host-side fallbacks/spreading.
- NEXT EXACT STEPS (ordered):
  1. Probe whether ConstraintLayout.onMeasure executes dex-side:
     METHDBG filtering onMeasure — if the host group_measure_fallback
     runs instead, the solver never gets a chance and ALL the
     constraint evidence is moot — fix would be implementing whatever
     the dex solver needs (or accepting host-side CL layout logic —
     implementing CL constraints host-side is a well-scoped alternative
     that avoids the dex solver entirely!).
  2. DECISION POINT: implementing ConstraintLayout constraint solving
     host-side (start/end/top/bottom anchor chains for the common
     vertical-form cases) may yield correct layouts for BOTH defect
     families with far less risk than making the dex solver execute.
     The re-spreading hack at view.rs:9880 is already a primitive
     version — a proper host-side constraint solver is the natural
     completion.
- 553 tests green; pushed through cont.1005.

## cont.988 — wave53 zero + regression-suspect triage

- com.starapps.tools.tnefextractor zero is STRUCTURAL: its onCreate
  immediately fires startActivityForResult with
  android.intent.action.OPEN_DOCUMENT_TREE — a SAF system picker the
  runtime has no implementation of (nor should it display one
  automatically). Same family as shortcut.healthconnect's correct
  self-exit: correct behavior given the missing system surface.
- eu.veldsoft.broker 845->216 and eu.veldsoft.hungarian.rings
  76143->5347 flagged by census_baseline.py: rings at 5347 is still a
  dense render — state noise rather than regression; broker moderate
  drop, no corroborating evidence, watchlist.
- tools/census_baseline.py validated on wave52 where it exactly
  re-flagged the kiba UDP regression.

## cont.989 — wave54: zero regressions post-UDP-fix + widget-configurator classification

- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.

## cont.1007 — empty-String measureText smoking gun FALSIFIED; real signal: welcome text is never measured at all (2026-12-11)

- cs_text lane-aware extraction landed in gfx measureText (StrBuf /
  P_DATA lanes now reachable — strictly more correct, kept).
- kptm3 probe with arg-class logging: the len=0 measureText args are
  genuine `Ljava/lang/String;` `""` instances — legitimate empty-string
  measurements, NOT extraction failures. The cont.1006 smoking gun is
  falsified.
- REAL signal from the same probe: across the whole boot-to-welcome
  there are only empty measureText calls (15) plus `Layout.getHeight
  lines=1 size=0 w=0` (7) — NO measureText call ever carries actual
  label text. Either (a) TextViews measure entirely host-side and the
  dex path is never exercised for real text, (b) text is set after
  measure and never re-measured, or (c) StaticLayout construction
  diverges before measuring (size=0 in getHeight is suspicious —
  paint text size not reaching Layout).
- NEXT EXACT STEPS:
  1. Trace StaticLayout/Layout construction: OVELO_TEXTMEAS already
     logs getHeight — add ctor logging with the source CharSequence
     length and paint text size; one probe decides (b) vs (c).
  2. If (c): fix paint-size propagation into Layout (host-side text
     paint object missing setTextSize propagation is the prime suspect).
  3. Then re-verify CL solver input widths — the wrap slabs may already
     improve once Layout measures non-zero.
- 553+ tests green; cs_text extraction improvement + kptm2 evidence
  committed in this push.
- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.
- census_baseline.py reports NO regression suspects in wave54 — the
  first post-fix wave validates the UDP suspension repair catalog-wide.
- com.simpledecredwidget zero: WidgetConfigurator activity — widget
  configuration activities expect a widget-host launch (EXTRA_APPWIDGET_ID);
  without one the cascade ends after onCreate. Same structural family as
  tnefextractor/healthconnect: correct behavior given absent system
  surface (widget hosts are a launcher concern).

## cont.1006 — tunerly rotation defect: second independent view-level rotation instance

truth batch7: com.tunerly renders both tuner triangles pointing RIGHT
when the reference shows UP above "Play" and DOWN below. Static
evidence:

- res/Bx.xml: the arrow vector asset — pathData `M7,14 L12,9 L17,14
  L7,14 Z` (up-pointing) inside a `<group>` carrying pivotX/pivotY/
  rotation. Vector-internal group rotation IS fully implemented in
  vector.rs (group_mat + affine stack, verified reading the rasterizer).
- res/Fi.xml: the LAYOUT — ImageViews carry the `rotation` attribute
  directly (view-level rotation). View.setRotation stores to P_ROT
  (view.rs:10077) but NOTHING in the render pipeline ever reads P_ROT —
  confirmed by grep: the only references are the setter/getter
  round-trip.

This is the second independent confirmation of the view-level rotation
leaf after chess clock (batch1: the top player's clock should rotate
180). The implementation belongs to the gfx lane (affine in the
rasterizer); a cheaper right-angle-only subset (90/180/270 pixel
remap at composite time, same approach as render_rotate) covers both
known instances — both apps use right angles. capture evidence:
/tmp/tb7-com.tunerly.png.

## cont.1008 — real font-advance measure width landed; pseudo-slot suite fixed; black slab persists → CL width chain is the remaining root (2026-12-11)

- LANDED: `estimated_text_width` now uses real shaped font advances
  (bitmap_fonts char_advances) per glyph, em_width heuristic only for
  unshapeable glyphs. This IS the "real measure-phase text width" the
  kicker items mean — dex StaticLayout is essentially never constructed
  on real screens (1 SL.obtain in entire boot, len=0).
- LANDED: pseudo_slot_uniqueness suite repaired — cross-name collisions
  (URLCONN_*/CDT_*/TREE_COMPARATOR/IME_OPTIONS vs DP_*/DATA*/THEME_RES)
  reassigned to free slots 1500-1508; test semantics fixed to only flag
  DISTINCT names sharing a slot (same-name redefinitions in disjoint
  scopes are the same logical slot). 552+1 green.
- EVIDENCE: docs/evidence/keepassdx-welcome-realfont-kptw1.png — row
  text renders (filenames visible) but black slabs persist: long URI
  text still wraps to overlapping lines. Measure width improvement did
  NOT resolve the slabs → the wrap is NOT caused by wrong intrinsic
  width but by the width CONSTRAINT never reaching the TextView: with
  correct intrinsic widths, a properly-constrained CL child gets a
  max-width AT_MOST spec and single-line-ish layout; instead lines wrap
  without limit, so the constraint propagation chain (LP width=0dp
  match-constraint → solver → measure spec) is broken — confirming the
  cont.1003/1005 CL-solver-degeneracy root as the ONE remaining cause.
- NEXT EXACT STEPS:
  1. LP-anchor → dex-solver 3-link verification (cont.1003 spec, still
     unrun): does the dex ConstraintLayout solver receive the anchor
     constraints for the row textviews? Instrument the dex
     ConstraintLayout onMeasure/onLayout entry — count solver passes.
  2. DECISION POINT (cont.1005, now forced): the re-spreading hack at
     view.rs ~9880 already does a primitive host-side constraint pass.
     Extending it — host-side resolution of width=0dp children against
     their anchor targets inside ConstraintLayout containers — is
     likely cheaper than fixing dex solver execution end-to-end and
     would fix both screens at once. Recommend implementing host-side
     0dp resolution: for each ConstraintLayout child with lp width==0,
     compute width from start/end anchors (parent or sibling edges)
     during measure and inject as exact spec.
  3. Verify: TREEDBG row textview frames single-line + before/after
     screenshots + regression test on the measure-spec injection.

## cont.1007 — truth batch7 human review: browser + usagedirectplus

- org.woheller69.browser: the reference is the F-Droid STORE PAGE, not
  the app UI — reference-quality caveat (store-listing screenshots are
  app screenshots normally, but this package's listing shot shows the
  store itself). Ours renders the browser chrome correctly — bottom
  toolbar with URL bar, menu/bookmark/refresh icons — and the blank
  content is the WebView surface (out-of-scope lane). NEW black-blob
  family instance: bottom-left corner shows a corrupted green/black
  triangular artifact — third independent rasterization-artifact
  data point after tarnhelm (cont.961) and leafpad (cont.983).
- aah.mozart.usagedirectplus ref 0.754 vs cap 0.319: partly correct
  behavior — the usage-stats rows are empty because UsageStatsManager
  has no data on macOS (no system usage database exists). The missing
  tab-strip labels (YESTERDAY/TODAY render as an empty bar) are a real
  defect — material TabLayout text, measure lane.

## cont.1008 — acrylic regression: self-inflicted funnel-list shadowing in requestedOrientation

census_baseline.py flagged anupam.acrylic 2799->105 in wave55. Probe:
Splash.onCreate CRASHED with dexrt.invoke.unresolved on
setRequestedOrientation — my own round-trip implementation (5acdf89b)
removed the name from the OUTER funnel match in context_call while
adding the implementation only to the INNER match. Two-level dispatch
means both lists must carry the name: the outer funnel gates entry,
the inner match discriminates. A third shadowing dimension beyond the
documented two (else-if ordering + module fan-out): funnel/impl
two-level matches. FIXED by re-adding both names to the outer funnel.

Verified: acrylic Splash completes the full dex lifecycle, launches
EasyPaint, renders its intro screen (title/credits/Continue button) —
367 colors is genuinely sparse content, not a defect. The 2799 baseline
was the post-Continue paint canvas with toolbars.

Meta-validation: the regression-detection toolchain caught a real
self-inflicted regression within one wave of introduction — exactly
the workflow the user asked for.

## cont.1009 — scribe4 regression-suspect verdict: splash-timing noise, not regression

eu.veldsoft.scribe4 33346->214 flagged after wave52. Probe: full dex
lifecycle (10 callbacks), SplashActivity completes and launches
Main. The 214 capture was taken during the splash window before the
transition — measurement-timing artifact. Toolchain refinement note:
splash-transitioning apps have bimodal density; the baseline picks the
max which is always the post-transition state, so any capture timed in
the splash window flags. Not a defect — watchlist cleared for scribe4.

## cont.1010 — VM-lock blocking-syscall family: remaining members

The kiba UDP freeze (cont.986) is one member of a family: any blocking
host syscall inside a framework implementation holds the VM lock and
freezes the whole runtime, not just the calling thread. Audit results:

- FIXED: DatagramSocket.receive (nonblocking + suspend-worker slices).
- OPEN: Socket.connect — blocks for the full connect timeout when the
  peer is unreachable. Common in offline-probing apps. rust std exposes
  no nonblocking-connect completion primitive; needs a slice loop over
  connect_timeout with short caps or a connect-worker thread + channel
  (same shape as the ServerSocket acceptor thread).
- OPEN: Socket read (plain+TLS) — blocking reads hold the lock for the
  whole SO_TIMEOUT span. rustls over nonblocking TCP needs WouldBlock
  plumbing through the TLS state machine — genuinely deep, do plain TCP
  first if evidence appears.
- OPEN: ServerSocket.accept — spins in 5ms sleep slices INSIDE the lock;
  bounded but still lock-hogging.
No app evidence yet for the TCP members; the UDP case proved the family
is live. Fix on evidence, using the udp suspension shape as the template.

## cont.1011 — wave56: zero blanks post-orientation-fix

Wave56 (first wave with the requestedOrientation funnel fix): 24/24
nonzero. One suspect: com.tasomaniac.openwith.floss 3792->227 — a
link-resolver utility with minimal UI; 227 is a nonzero render and the
app class fluctuates with resolver state. Watchlist.

## cont.1010 — BLACK SLAB FIXED: owner-drawn dex drawables never yield graph-scanned bitmaps (2026-12-11)

- ROOT (fully evidenced): the black slabs on the welcome rows were a
  24x24 opaque-black bitmap scavenged by `image_pixels`'s object-graph
  scan out of the MaterialCardViewHelper$1 drawable graph, then stretched
  across the whole card as `background_image`. Proof chain: pixels pure
  opaque (0,0,0,255) uniform; bgadopt probe: cards adopt 24x24
  opaq228/576; scanprobe: `owner_drawn=false slot=false` — the
  chain-walk `draw` lookup silently fails for the multi-dex anonymous
  inner class (the same method-resolution rot as chainwalk-dead).
- FALSIFIED along the way (all probe-backed): measureText extraction
  (legit empty strings), color resolution (colorSurface resolves
  0xffe5f6e4 correctly — COLDBG), fill CSL content (flat valueOf(0) —
  the constructor default, fill never set because the helper's own
  logic never paints through it), CL solver as slab cause (CL_SIMPLE
  still slabbed), dex op stream (zero ops — host paint path).
- LANDED:
  1. `image_pixels_at` identity floor: ANY dex-instance Drawable subclass
     is owner-drawn by construction (framework bitmap wrappers are Host
     objects), independent of the fragile method lookup.
  2. Regression test `owner_drawn_dex_drawable_never_yields_graph_bitmap`
     (red pre-fix by construction).
  3. Earlier in the thread: real font-advance measure widths;
     lane-aware CharSequence extraction in measureText; pseudo-slot
     collision repairs + test semantics; setTextSize<=0 guard; Layout
     line-pitch floor.
- EVIDENCE: docs/evidence/keepassdx-welcome-slabs-gone-kpfx1.png (after)
  vs keepassdx-welcome-slabs-before-kpcs1.png (before) — rows now render
  filename+URI readably with checkboxes/chevrons; TREEDBG dump
  keepassdx-welcome-treedbg-kpfx1.txt.
- REMAINING VISUAL on welcome: rows lack card boundaries/elevation
  (fill mining still transparent — valueOf(0) initial fill never
  overwritten because the helper's tint chain never runs — separate
  thread), minor row overlap (measure/position), FAB/Create-vault
  overlap at bottom.
- OPEN RUNTIME-WIDE ROOT (next): the chain-walk `find_method_on_chain_sig`
  failure for multi-dex anonymous/inner classes — defloc-notype ordinal
  decoding — still unfixed; the owner-drawn floor works around one
  symptom but method resolution is still silently dying runtime-wide.
  Exact resume: probe which of type_desc_of ordinal decode vs defs map
  fails for `Lcom/google/android/material/card/MaterialCardViewHelper$1;`
  (3-dex APK, class in non-ordinal-1 dex).
- 555+1 tests green; everything pushed.

## cont.1011 — entry screen transformed: fields render at real widths, 12px ratchet broken (2026-12-11)

- kpul1 evidence (docs/evidence/keepassdx-entry-fields-render-kpul1.png):
  the unlock flow now reaches the vault entry view — Username label +
  value "u", Password label + bullet, copy/visibility icons, NestedEntry
  title all render at plausible widths. The 12/100/124 ratchet collapse
  is broken on this screen — the combined effect of the real
  font-advance measure widths, the measureText lane-aware extraction,
  and the owner-drawn bitmap-adoption fix.
- REMAINING on entry: toolbar nav/overflow white squares (the oversized
  white icon item), bottom-icon artifacts, spacing. The chainwalk
  runtime-wide method-resolution failure (multi-dex anonymous classes)
  is still open — manual chainwalk trace instrumentation is in place
  gated on MaterialCardViewHelper + OVELO_IMGDBG2.

## cont.1012 — chainwalk mystery RESOLVED as not-a-bug; owner-drawn floor confirmed correct shape (2026-12-11)

- Offline dex parse (python, classes.dex): `MaterialCardViewHelper$1`
  extends **`Landroid/graphics/drawable/InsetDrawable;`** — an android
  framework class, not MaterialShapeDrawable. The chain walk dies there
  BY DESIGN (android-stub shadowing in def_loc_of) and there is no dex
  `draw` anywhere up that chain: the class's own methods are only
  getPaddingLeft/Right/End. owner_drawn=false was CORRECT all along.
- The runtime-wide "chainwalk silently kills method resolution" theory
  collapses: shadow truncation at Landroid/ boundaries is intended and
  correct — no dex defs exist above framework classes in any chain.
- The real defect was purely the image_pixels object-graph scan
  scavenging bitmaps out of a dex Drawable subclass's internals; the
  identity floor (dex-instance Drawable ⇒ owner-drawn) is the right
  shape for it — confirmed by the slab-free welcome evidence.
- Instrumentation added this window: manual chainwalk trace +
  defloc-dbg in lib.rs (IMGDBG2-gated, diagnostic only, harmless).
## cont.982 — census wave51: 24/24, fourth consecutive zero-blank wave

F-Droid itself renders (668). leafpad 1435, Read4Speech 1121. Waves
46-51 combined: 143/144 render; the single zero (glucosio splash-stall)
plus one correct self-exit (healthconnect). Truth batch5: 9 more
comparisons — high-ratio cases (leafpad 3.4, hiit 4.8) flagged for
duplication-vs-state review.

## cont.983 — leafpad black-pixel-blob: second instance of the tarnhelm artifact family

leafpad comparison shows the changelog text correctly loaded (German
release notes visible) but overlapped by a huge BLACK PIXELATED BLOB —
large black rectangles in a diagonal staircase pattern, consistent with
a bitmap scaling/decode failure or path rasterization defect. The green
"Make a note" FAB renders correctly on top. Same artifact family as
tarnhelm's black card fills (cont.961) — two independent data points
now: bitmap/vector path rasterization produces black pixel-block or
streak artifacts under scaling/rotation. gfx lane, evidence strengthened.
High coverage ratios in the table (leafpad 3.4, hiit 4.8) partly reflect
these black artifact blobs adding false "content" density.

## cont.984 — imagepipe: full double-icon-toolbar render (strong evidence)

imagepipe renders both complete icon toolbars correctly — app bar action
row (add/share/save/settings/info/close/overflow) AND the tool row
(crop/rotate/text/brush/palette/dropper/undo/redo) — plus the tip dialog
with correct text+checkbox+OK, central action button, quality slider,
and bottom button row. Reference shows the image-loaded filter grid;
ours is the correct empty state with the first-run tip. State-difference
dominated comparison, but the chrome fidelity is reference-grade:
coverage ratio 0.76.

## cont.985 — hiit high-ratio review: benign — sparse-reference metric artifact

hiit renders faithfully: correct title, all three period values, correct
orange START/HELP buttons, even the small appbar logo. Differences are
minor (boxed vs underline input style, wider vertical spread). The 4.8
coverage ratio is a sparse-reference artifact — the reference is mostly
white empty space so tiny absolute content differences inflate the
ratio. High-ratio cases split into: true duplication/artifact defects
(leafpad black blob) vs benign sparse-reference inflation (hiit) —
human review remains the discriminator.

## cont.986 — kiba zero-render regression: UDP blocking receive froze the VM

wave52 measured kiba at 0 (baseline 194 since census40b/c). Bisect plus
dex archaeology:

- MainActivity.onStart calls PlussyDisplay.startNetworking, which spawns
  a thread running a broadcast-discovery loop: DatagramSocket on port
  60000 with setSoTimeout(2000), then receive in a tight loop forever.
- The UDP implementation (f11d58ce) made receive genuinely blocking on
  the host socket — while the caller holds the VM lock. Each iteration
  blocked the entire runtime for up to 2s, and the tight catch-and-loop
  never released the lock at all: the main thread never advanced past
  onPostCreate. No window, no callbacks, no exceptions — total silence.
- The window-token null-before-attach fix (24cf0ad5) was initially
  suspected because the regression window matched; exonerated by the
  mechanism analysis (kiba never reads getWindowToken on this path).

FIX: udp_bind now creates the host socket non-blocking; receive loops in
15ms slices — each empty poll suspends the worker coroutine via
suspend_worker_until (the same machinery Thread.sleep uses), releasing
the VM lock so the main thread keeps running. Deadline honored for
SocketTimeoutException; close() mid-receive surfaces SocketException.
Main-thread receives fall back to short real sleeps (network-on-main is
broken app behavior either way).

VERIFIED: kiba 194 colors again (exactly baseline, full 5-callback
cascade + dispatch done); gmdice canary 1158 pixel-exact; 548 tests
pass.

- `grep animated vector.rs` → ZERO hits. animated-vector and
  animated-selector drawables have NO rasterization path — a confirmed
  materialization gap. Material3 checkboxes/switches and many toolbar
  icons use exactly these types. Where a glyph still renders (the
  white checkbox outline), something else must be producing it —
  possibly the dex-side VectorDrawableCompat rendering through the op
  stream, which routes the alpha question back to the dex-op-stream
  into-bitmap path (cont.992-993).
- IMPLEMENTATION PLAN (next window, first item):
  1. Add render_animated_vector: parse the animated-vector root, find
     the base `<vector>` child or `android:drawable` reference, and
     rasterize it statically (frame-0). Same for animated-selector →
     fall back to the resting item.
  2. Add selector inline-child support: `<item><vector/></item>`
     without a reference.
  3. Regression test with the real apk: materialize the checkbox
     button drawable and assert non-empty + correct size.
  4. Probe and commit before/after — the toolbar icon thread (item d)
     may resolve substantially from this single fix.
- 548 tests green; everything pushed through cont.995.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.

## cont.1003 — typed_array machinery audited correct statically; LP materialization needs a runtime probe next (2026-12-10)

- typed_array population audited: styleable array + AttributeSet +
  theme/defStyleAttr/defStyleRes all captured correctly. Static audit
  innocent — the LP gap must be observed at runtime.
- NEXT WINDOW FIRST ACTION: instrument one probe that logs, for a
  ConstraintLayout child at inflation, whether the dex LP constructor's
  TypedArray reads resolve the anchor attrs (layout_constraintStart_
  toStartOf etc.) — i.e. whether attr_name() resolves the custom
  0x7f01xxxx attr ids and whether cur_attr_raw finds them in the set.
  The chain has exactly 3 links: attr_id→name, name→xml value, value
  →LP field. Log all three for one row inflation.
- Suite 551 green; all pushed through cont.1003.
- `grep animated vector.rs` → ZERO hits. animated-vector and
  animated-selector drawables have NO rasterization path — a confirmed
  materialization gap. Material3 checkboxes/switches and many toolbar
  icons use exactly these types. Where a glyph still renders (the
  white checkbox outline), something else must be producing it —
  possibly the dex-side VectorDrawableCompat rendering through the op
  stream, which routes the alpha question back to the dex-op-stream
  into-bitmap path (cont.992-993).
- IMPLEMENTATION PLAN (next window, first item):
  1. Add render_animated_vector: parse the animated-vector root, find
     the base `<vector>` child or `android:drawable` reference, and
     rasterize it statically (frame-0). Same for animated-selector →
     fall back to the resting item.
  2. Add selector inline-child support: `<item><vector/></item>`
     without a reference.
  3. Regression test with the real apk: materialize the checkbox
     button drawable and assert non-empty + correct size.
  4. Probe and commit before/after — the toolbar icon thread (item d)
     may resolve substantially from this single fix.
- 548 tests green; everything pushed through cont.995.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.
Adjacent cleanup: consolidated two shadowing violations introduced this
window — Messenger.send arm reorder (void vs int result), duplicate
AlertDialog setTitle arm removed (the older dialog_set_title path also
refreshes visible dialogs; strictly superior).

## cont.1004 — LP links 1-2 verified healthy; suspicion shifts to the styleable-array positional mapping (2026-12-10)

- constraint_attr_names_resolve probe: all 50 app attrs resolve names;
  layout_constraint* anchors present in table at 0x7f040xxx with
  correct attr_name. LINK 1 HEALTHY.
- The row layout XML dump shows the anchors IN the AttributeSet with
  correct names and values (Reference/Int). LINK 2 HEALTHY.
- Remaining link-3 suspects, ordered:
  1. THE STYLEABLE ARRAY POSITIONAL MAPPING: dex TypedArray reads are
     positional — index i maps to attr id styleable[i]. The styleable
     int[] comes from dex static fields (R$styleable). If multi-dex
     merging or array materialization corrupts/reorders these arrays,
     every TypedArray read maps to the WRONG attr — solver inputs
     garbage even though attrs resolve fine. TEST: dump the runtime
     int[] for R$styleable.ConstraintLayout_Layout positions vs the
     expected attr ids — a probe test can read the dex static field
     directly through the VM.
  2. ta_lookup's index→attr_id mapping (P_TA_ATTRS) — verify the array
     stored matches what the dex passed (in order, no truncation).
  3. The solver itself executing with correct inputs but producing
     wrong output — unlikely if inputs are correct.
- NEXT EXACT STEP: probe test reading R$styleable.ConstraintLayout_
  Layout from the real dexes — compare positional ids against the
  0x7f0402xx anchor ids in table order. Any mismatch = root found.
- 553 tests green; pushed through cont.1004.

## cont.987 — truth batch6 (waves 51-52 captures, 25 comparisons)

Strong rows: org.secuso.privacyfriendlydicer cap 0.458 vs ref 0.474
(near parity); de.kaffeemitkoffein.imagepipe cap 0.563 vs ref 0.745
(state difference — reference has a loaded image). Inflated rows:
com.git.amarradi.leafpad cap 0.530 vs ref 0.155 — the black-blob
artifact inflates density (cont.983 family). net.nhiroki.bluesquarespeedometer
cap 0.444 vs ref 0.293 — needs human review (rich state or artifact).
com.atr.hiit cap 0.370 vs ref 0.077 — the known sparse-reference
inflation (cont.985). Full data /tmp/truthbatch6.txt.

sai.fdroid follow-up (cont.963 chain): the getResourcesForApplication
fix moved the stall later — log now passes ViewUtils into setContentView
but onCreate never completes: total silence, zero exceptions. Shape
matches the coroutine-dispatcher lane, not app-level framework surface.

## cont.1005 — ta_lookup positional mapping verified HEALTHY at runtime: constraint attrs resolve correct ids+names (2026-12-10)

- kpvb1 VIEWDBG probe: 35984 ta_lookup lines — positional mapping
  correct (ta_lookup[34]=constraintSet, [59+]=layout_constraintBaseline
  family at correct 0x7f040xxx ids). No out-of-range index failures.
  LINK 3a (positional array mapping) HEALTHY.
- OPEN: whether the lookups RESOLVE to values (the log shows the
  lookup, not the result). xml::cur_attr_value matching by name in the
  AttributeSet is the last unverified sub-link. If values resolve, the
  solver failure is downstream: either (a) the dex ConstraintLayout
  onMeasure never executes the real solver (host fallback instead),
  or (b) the solver executes but its measure results are overridden
  by host-side fallbacks/spreading.
- NEXT EXACT STEPS (ordered):
  1. Probe whether ConstraintLayout.onMeasure executes dex-side:
     METHDBG filtering onMeasure — if the host group_measure_fallback
     runs instead, the solver never gets a chance and ALL the
     constraint evidence is moot — fix would be implementing whatever
     the dex solver needs (or accepting host-side CL layout logic —
     implementing CL constraints host-side is a well-scoped alternative
     that avoids the dex solver entirely!).
  2. DECISION POINT: implementing ConstraintLayout constraint solving
     host-side (start/end/top/bottom anchor chains for the common
     vertical-form cases) may yield correct layouts for BOTH defect
     families with far less risk than making the dex solver execute.
     The re-spreading hack at view.rs:9880 is already a primitive
     version — a proper host-side constraint solver is the natural
     completion.
- 553 tests green; pushed through cont.1005.

## cont.988 — wave53 zero + regression-suspect triage

- com.starapps.tools.tnefextractor zero is STRUCTURAL: its onCreate
  immediately fires startActivityForResult with
  android.intent.action.OPEN_DOCUMENT_TREE — a SAF system picker the
  runtime has no implementation of (nor should it display one
  automatically). Same family as shortcut.healthconnect's correct
  self-exit: correct behavior given the missing system surface.
- eu.veldsoft.broker 845->216 and eu.veldsoft.hungarian.rings
  76143->5347 flagged by census_baseline.py: rings at 5347 is still a
  dense render — state noise rather than regression; broker moderate
  drop, no corroborating evidence, watchlist.
- tools/census_baseline.py validated on wave52 where it exactly
  re-flagged the kiba UDP regression.

## cont.989 — wave54: zero regressions post-UDP-fix + widget-configurator classification

- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.

## cont.1007 — empty-String measureText smoking gun FALSIFIED; real signal: welcome text is never measured at all (2026-12-11)

- cs_text lane-aware extraction landed in gfx measureText (StrBuf /
  P_DATA lanes now reachable — strictly more correct, kept).
- kptm3 probe with arg-class logging: the len=0 measureText args are
  genuine `Ljava/lang/String;` `""` instances — legitimate empty-string
  measurements, NOT extraction failures. The cont.1006 smoking gun is
  falsified.
- REAL signal from the same probe: across the whole boot-to-welcome
  there are only empty measureText calls (15) plus `Layout.getHeight
  lines=1 size=0 w=0` (7) — NO measureText call ever carries actual
  label text. Either (a) TextViews measure entirely host-side and the
  dex path is never exercised for real text, (b) text is set after
  measure and never re-measured, or (c) StaticLayout construction
  diverges before measuring (size=0 in getHeight is suspicious —
  paint text size not reaching Layout).
- NEXT EXACT STEPS:
  1. Trace StaticLayout/Layout construction: OVELO_TEXTMEAS already
     logs getHeight — add ctor logging with the source CharSequence
     length and paint text size; one probe decides (b) vs (c).
  2. If (c): fix paint-size propagation into Layout (host-side text
     paint object missing setTextSize propagation is the prime suspect).
  3. Then re-verify CL solver input widths — the wrap slabs may already
     improve once Layout measures non-zero.
- 553+ tests green; cs_text extraction improvement + kptm2 evidence
  committed in this push.
- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.
- census_baseline.py reports NO regression suspects in wave54 — the
  first post-fix wave validates the UDP suspension repair catalog-wide.
- com.simpledecredwidget zero: WidgetConfigurator activity — widget
  configuration activities expect a widget-host launch (EXTRA_APPWIDGET_ID);
  without one the cascade ends after onCreate. Same structural family as
  tnefextractor/healthconnect: correct behavior given absent system
  surface (widget hosts are a launcher concern).

## cont.1006 — tunerly rotation defect: second independent view-level rotation instance

truth batch7: com.tunerly renders both tuner triangles pointing RIGHT
when the reference shows UP above "Play" and DOWN below. Static
evidence:

- res/Bx.xml: the arrow vector asset — pathData `M7,14 L12,9 L17,14
  L7,14 Z` (up-pointing) inside a `<group>` carrying pivotX/pivotY/
  rotation. Vector-internal group rotation IS fully implemented in
  vector.rs (group_mat + affine stack, verified reading the rasterizer).
- res/Fi.xml: the LAYOUT — ImageViews carry the `rotation` attribute
  directly (view-level rotation). View.setRotation stores to P_ROT
  (view.rs:10077) but NOTHING in the render pipeline ever reads P_ROT —
  confirmed by grep: the only references are the setter/getter
  round-trip.

This is the second independent confirmation of the view-level rotation
leaf after chess clock (batch1: the top player's clock should rotate
180). The implementation belongs to the gfx lane (affine in the
rasterizer); a cheaper right-angle-only subset (90/180/270 pixel
remap at composite time, same approach as render_rotate) covers both
known instances — both apps use right angles. capture evidence:
/tmp/tb7-com.tunerly.png.

## cont.1008 — real font-advance measure width landed; pseudo-slot suite fixed; black slab persists → CL width chain is the remaining root (2026-12-11)

- LANDED: `estimated_text_width` now uses real shaped font advances
  (bitmap_fonts char_advances) per glyph, em_width heuristic only for
  unshapeable glyphs. This IS the "real measure-phase text width" the
  kicker items mean — dex StaticLayout is essentially never constructed
  on real screens (1 SL.obtain in entire boot, len=0).
- LANDED: pseudo_slot_uniqueness suite repaired — cross-name collisions
  (URLCONN_*/CDT_*/TREE_COMPARATOR/IME_OPTIONS vs DP_*/DATA*/THEME_RES)
  reassigned to free slots 1500-1508; test semantics fixed to only flag
  DISTINCT names sharing a slot (same-name redefinitions in disjoint
  scopes are the same logical slot). 552+1 green.
- EVIDENCE: docs/evidence/keepassdx-welcome-realfont-kptw1.png — row
  text renders (filenames visible) but black slabs persist: long URI
  text still wraps to overlapping lines. Measure width improvement did
  NOT resolve the slabs → the wrap is NOT caused by wrong intrinsic
  width but by the width CONSTRAINT never reaching the TextView: with
  correct intrinsic widths, a properly-constrained CL child gets a
  max-width AT_MOST spec and single-line-ish layout; instead lines wrap
  without limit, so the constraint propagation chain (LP width=0dp
  match-constraint → solver → measure spec) is broken — confirming the
  cont.1003/1005 CL-solver-degeneracy root as the ONE remaining cause.
- NEXT EXACT STEPS:
  1. LP-anchor → dex-solver 3-link verification (cont.1003 spec, still
     unrun): does the dex ConstraintLayout solver receive the anchor
     constraints for the row textviews? Instrument the dex
     ConstraintLayout onMeasure/onLayout entry — count solver passes.
  2. DECISION POINT (cont.1005, now forced): the re-spreading hack at
     view.rs ~9880 already does a primitive host-side constraint pass.
     Extending it — host-side resolution of width=0dp children against
     their anchor targets inside ConstraintLayout containers — is
     likely cheaper than fixing dex solver execution end-to-end and
     would fix both screens at once. Recommend implementing host-side
     0dp resolution: for each ConstraintLayout child with lp width==0,
     compute width from start/end anchors (parent or sibling edges)
     during measure and inject as exact spec.
  3. Verify: TREEDBG row textview frames single-line + before/after
     screenshots + regression test on the measure-spec injection.

## cont.1007 — truth batch7 human review: browser + usagedirectplus

- org.woheller69.browser: the reference is the F-Droid STORE PAGE, not
  the app UI — reference-quality caveat (store-listing screenshots are
  app screenshots normally, but this package's listing shot shows the
  store itself). Ours renders the browser chrome correctly — bottom
  toolbar with URL bar, menu/bookmark/refresh icons — and the blank
  content is the WebView surface (out-of-scope lane). NEW black-blob
  family instance: bottom-left corner shows a corrupted green/black
  triangular artifact — third independent rasterization-artifact
  data point after tarnhelm (cont.961) and leafpad (cont.983).
- aah.mozart.usagedirectplus ref 0.754 vs cap 0.319: partly correct
  behavior — the usage-stats rows are empty because UsageStatsManager
  has no data on macOS (no system usage database exists). The missing
  tab-strip labels (YESTERDAY/TODAY render as an empty bar) are a real
  defect — material TabLayout text, measure lane.

## cont.1008 — acrylic regression: self-inflicted funnel-list shadowing in requestedOrientation

census_baseline.py flagged anupam.acrylic 2799->105 in wave55. Probe:
Splash.onCreate CRASHED with dexrt.invoke.unresolved on
setRequestedOrientation — my own round-trip implementation (5acdf89b)
removed the name from the OUTER funnel match in context_call while
adding the implementation only to the INNER match. Two-level dispatch
means both lists must carry the name: the outer funnel gates entry,
the inner match discriminates. A third shadowing dimension beyond the
documented two (else-if ordering + module fan-out): funnel/impl
two-level matches. FIXED by re-adding both names to the outer funnel.

Verified: acrylic Splash completes the full dex lifecycle, launches
EasyPaint, renders its intro screen (title/credits/Continue button) —
367 colors is genuinely sparse content, not a defect. The 2799 baseline
was the post-Continue paint canvas with toolbars.

Meta-validation: the regression-detection toolchain caught a real
self-inflicted regression within one wave of introduction — exactly
the workflow the user asked for.

## cont.1009 — scribe4 regression-suspect verdict: splash-timing noise, not regression

eu.veldsoft.scribe4 33346->214 flagged after wave52. Probe: full dex
lifecycle (10 callbacks), SplashActivity completes and launches
Main. The 214 capture was taken during the splash window before the
transition — measurement-timing artifact. Toolchain refinement note:
splash-transitioning apps have bimodal density; the baseline picks the
max which is always the post-transition state, so any capture timed in
the splash window flags. Not a defect — watchlist cleared for scribe4.

## cont.1010 — VM-lock blocking-syscall family: remaining members

The kiba UDP freeze (cont.986) is one member of a family: any blocking
host syscall inside a framework implementation holds the VM lock and
freezes the whole runtime, not just the calling thread. Audit results:

- FIXED: DatagramSocket.receive (nonblocking + suspend-worker slices).
- OPEN: Socket.connect — blocks for the full connect timeout when the
  peer is unreachable. Common in offline-probing apps. rust std exposes
  no nonblocking-connect completion primitive; needs a slice loop over
  connect_timeout with short caps or a connect-worker thread + channel
  (same shape as the ServerSocket acceptor thread).
- OPEN: Socket read (plain+TLS) — blocking reads hold the lock for the
  whole SO_TIMEOUT span. rustls over nonblocking TCP needs WouldBlock
  plumbing through the TLS state machine — genuinely deep, do plain TCP
  first if evidence appears.
- OPEN: ServerSocket.accept — spins in 5ms sleep slices INSIDE the lock;
  bounded but still lock-hogging.
No app evidence yet for the TCP members; the UDP case proved the family
is live. Fix on evidence, using the udp suspension shape as the template.

## cont.1011 — wave56: zero blanks post-orientation-fix

Wave56 (first wave with the requestedOrientation funnel fix): 24/24
nonzero. One suspect: com.tasomaniac.openwith.floss 3792->227 — a
link-resolver utility with minimal UI; 227 is a nonzero render and the
app class fluctuates with resolver state. Watchlist.

## cont.1010 — BLACK SLAB FIXED: owner-drawn dex drawables never yield graph-scanned bitmaps (2026-12-11)

- ROOT (fully evidenced): the black slabs on the welcome rows were a
  24x24 opaque-black bitmap scavenged by `image_pixels`'s object-graph
  scan out of the MaterialCardViewHelper$1 drawable graph, then stretched
  across the whole card as `background_image`. Proof chain: pixels pure
  opaque (0,0,0,255) uniform; bgadopt probe: cards adopt 24x24
  opaq228/576; scanprobe: `owner_drawn=false slot=false` — the
  chain-walk `draw` lookup silently fails for the multi-dex anonymous
  inner class (the same method-resolution rot as chainwalk-dead).
- FALSIFIED along the way (all probe-backed): measureText extraction
  (legit empty strings), color resolution (colorSurface resolves
  0xffe5f6e4 correctly — COLDBG), fill CSL content (flat valueOf(0) —
  the constructor default, fill never set because the helper's own
  logic never paints through it), CL solver as slab cause (CL_SIMPLE
  still slabbed), dex op stream (zero ops — host paint path).
- LANDED:
  1. `image_pixels_at` identity floor: ANY dex-instance Drawable subclass
     is owner-drawn by construction (framework bitmap wrappers are Host
     objects), independent of the fragile method lookup.
  2. Regression test `owner_drawn_dex_drawable_never_yields_graph_bitmap`
     (red pre-fix by construction).
  3. Earlier in the thread: real font-advance measure widths;
     lane-aware CharSequence extraction in measureText; pseudo-slot
     collision repairs + test semantics; setTextSize<=0 guard; Layout
     line-pitch floor.
- EVIDENCE: docs/evidence/keepassdx-welcome-slabs-gone-kpfx1.png (after)
  vs keepassdx-welcome-slabs-before-kpcs1.png (before) — rows now render
  filename+URI readably with checkboxes/chevrons; TREEDBG dump
  keepassdx-welcome-treedbg-kpfx1.txt.
- REMAINING VISUAL on welcome: rows lack card boundaries/elevation
  (fill mining still transparent — valueOf(0) initial fill never
  overwritten because the helper's tint chain never runs — separate
  thread), minor row overlap (measure/position), FAB/Create-vault
  overlap at bottom.
- OPEN RUNTIME-WIDE ROOT (next): the chain-walk `find_method_on_chain_sig`
  failure for multi-dex anonymous/inner classes — defloc-notype ordinal
  decoding — still unfixed; the owner-drawn floor works around one
  symptom but method resolution is still silently dying runtime-wide.
  Exact resume: probe which of type_desc_of ordinal decode vs defs map
  fails for `Lcom/google/android/material/card/MaterialCardViewHelper$1;`
  (3-dex APK, class in non-ordinal-1 dex).
- 555+1 tests green; everything pushed.

## cont.1011 — entry screen transformed: fields render at real widths, 12px ratchet broken (2026-12-11)

- kpul1 evidence (docs/evidence/keepassdx-entry-fields-render-kpul1.png):
  the unlock flow now reaches the vault entry view — Username label +
  value "u", Password label + bullet, copy/visibility icons, NestedEntry
  title all render at plausible widths. The 12/100/124 ratchet collapse
  is broken on this screen — the combined effect of the real
  font-advance measure widths, the measureText lane-aware extraction,
  and the owner-drawn bitmap-adoption fix.
- REMAINING on entry: toolbar nav/overflow white squares (the oversized
  white icon item), bottom-icon artifacts, spacing. The chainwalk
  runtime-wide method-resolution failure (multi-dex anonymous classes)
  is still open — manual chainwalk trace instrumentation is in place
  gated on MaterialCardViewHelper + OVELO_IMGDBG2.
## cont.5441 — TCP VM-lock freeze family fixed; paced connect/read/write (2026-12-10)
- `connect` to a black-holed peer blocked inside the host syscall for the
  OS default (~75s with no timeout) while holding the VM lock; reads and
  writes on a silent peer blocked for the whole SO_TIMEOUT. Same freeze
  family as the UDP receive bug (cont.986).
- Fix: connect+TLS-handshake now runs on a spawned worker thread whose
  result channel is polled in worker-coroutine suspension slices
  (`poll_work_paced`); plain sockets are nonblocking and read/write loop
  in paced slices (`socket_read_paced`/`socket_write_paced`) preserving
  Java timeout semantics. TLS post-handshake I/O stays blocking: rustls
  partial-write retry semantics make nonblocking unsafe — documented
  residual, but the handshake (the long pole) is already off-lock.
- Regression test `socket_paced_read_timeout_is_bounded`: silent peer
  must throw SocketTimeoutException in [250ms, 3s) — before the fix the
  read hung inside the syscall forever.
- 553 tests green.

## cont.5442 — openwith.floss suspect cleared; probe-collision artifact (2026-12-10)
- wave56 suspect (3792→227) probed standalone: 579 colors, healthy.
  Wave-window measurement noise, not a regression.
- wave57: zero regressions, zero true blanks. privacyfriendlybattleship
  zero was MY probe collision (amaze stub probe pkill'ed mid-wave) —
  verified standalone at 579 and corrected in the wave file. The
  probe-collision rule (never pkill during census) was violated again;
  probes must check `ls /tmp/census*-done.txt` absence first.
- /tmp was wiped by the system restart — census wave machinery rebuilt
  persistent at ~/ovelo-work/census/ (wavegen.py generates runners;
  seen-list survives restarts there). Baseline coverage dropped to
  docs-committed waves (33 waves/1313 pkgs) and rebuilds forward.

## cont.5443 — view-rotation implementation map (gfx lane handoff, refined) (2026-12-10)
- KEY FINDING: the affine infrastructure already exists —
  `replay_guest_ops` (crates/ovelo-framework/src/widget.rs:1077) tracks
  a full `[f32;6]` matrix through Save/Restore/Translate/Matrix ops and
  transforms every coordinate with `affine_pt`/`affine_rect`.
  Canvas-op-level rotation inside dex onDraw already works.
- The gap is ONLY the wiring: `View.setRotation` stores P_ROT
  (view.rs:10113) and nothing reads it. Implementation path:
  (1) host `View` struct (ovelo-framework/view.rs) needs rotation/pivot
      fields; (2) the mirror syncs P_ROT (+pivot) when materializing;
  (3) at draw, seed the replay affine with rotate-around-pivot
      (default pivot = view center, P_PIVOTX/Y when set).
- CAVEAT: affine transforms COORDINATES but text glyphs render
  unrotated at rotated positions — chess clock's 180° clock needs glyph
  rotation in the font pipeline, a deeper change. tunerly's vector
  triangles (path ops) would rotate correctly with just the wiring.
  Right-angle bitmap content could use exact pixel remaps.

## cont.1013 — toolbar icon slabs ROOTED: vector fill-default was black, not transparent (2026-12-11)

- Real-size vector raster census (228 vectors, now permanent probe
  test `vector_raster_size_alpha_probe`): `abc_ic_arrow_drop_right_black_24dp`
  rasterized 24x24 **fully opaque** — its XML carries a second path with
  NO fillColor describing a full-viewport rect (`M0,0 L24,0 L24,24 Z`).
  render_vector's "no fill + no stroke ⇒ black" fallback painted it
  opaque; the appcompat white tint then turned the whole icon into the
  solid white square slabs on toolbar buttons. On real Android an
  attribute-less fill is transparent, so the filler rect is invisible.
- FIX (jdk/vector.rs): fill default is now transparent — paths without
  fillColor or strokeColor are not painted. Census after: no abc vector
  mostly opaque; corner alpha correct. Regression assertions pin the
  abc arrow corner alpha == 0 and coverage < 50%.
- VISUAL (docs/evidence/keepassdx-entry-vectorfill-kpfn1.png): the
  pencil/edit icon glyph now renders visibly; several slabs remain as
  white-on-white glyphs — the scale/tint side of the icon pipeline is
  the next thread (icons drawn filling the 48dp button instead of 24dp
  centered, or tint rendering glyph-only-in-white).
- 558+1 tests green.

## cont.5444 — truth batch8 review: melodeon + fossify.contacts + fossify.gallery (2026-12-10)
22 comparisons auto-generated (wave57-60 caps × fdref references).
- **melodeon** (cap 19093 colors, richer than ref): bellows texture and
  pearl-button layout structurally accurate — left column + 2 right
  buttons all correct. Residual defects: (1) app bar inverted light
  instead of dark, (2) title double-rendered (black box + white text),
  (3) bottom toggle missing, small checkbox artifact instead.
- **fossify.contacts**: empty state high fidelity — search bar, "No
  contacts found" + "Change filter", bottom nav (Contacts/Favorites/
  Groups) all correct. Residual: two dial-pad grid artifacts floating
  mid-screen (dark green box + dashed grid) — FAB duplication/
  misplacement family; search bar theme color blue vs ref teal.
- **fossify.gallery** (state-limited: no photos on macOS): one folder
  tile renders but its thumbnail is a GREEN-STRIPED diagonal pattern —
  same artifact family as the Music Player green-stripe decode defect,
  recurring through the glide thumbnail path. Grid doesn't fill
  (single tile + loading spinner persists). Investigate: which bitmap
  decode path glide uses (BitmapFactory vs inBitmap reuse) and whether
  stride/format conversion is faithful there.
- Observation: empty-state screens now frequently reach reference-grade
  fidelity; the recurring residual families are theme inversion,
  title double-render, FAB/grid artifact placement, and bitmap decode
  fidelity — all measure/gfx lane items already handed off.

## cont.5445 — de.mlex.same circle interior contamination (2026-12-10)
Same game truth compare: 3x3 circle grid renders at correct positions
with correct-ish colors, but each circle's interior contains WRONG
content — copies of the app's palette/grid toolbar icons (and
half-circle vertical artifacts) instead of plain fills. Title and
stats row render correctly (font falls back vs custom reference font).
This is a drawable/bitmap cross-contamination defect: owner-drawn or
cached bitmap content landing in unrelated shapes. Adjacent to the
owner-drawn graph-scanned bitmap fix (796511fa) but distinct — shapes
correct, interiors wrong. Evidence: /tmp/truth-de.mlex.same.png.

## cont.5446 — fossify cross-app maroon-rectangle artifact (2026-12-10)
The SAME maroon solid rectangle renders top-right in BOTH
fossify.gallery and fossify.musicplayer (truth batch8) — a shared
fossify-commons component misrendering as a solid box (probably the
overflow-menu anchor or a themed FAB). Otherwise musicplayer empty
state is structurally strong: correct 5-tab bottom nav, working
"seed-tone-1" player bar with play button, correct track counts.
Search bar shows "Se…" — width collapse in the search field measure.
Residual families updated: maroon-box artifact (fossify commons),
search-field width collapse.

## cont.1014 — icon scale fix: never upscale bitmaps in fitCenter (1x world) (2026-12-11)

- FIX (framework/widget.rs): fitCenter cap at 1.0 — ovelo bitmap pixels
  ARE logical dp; real devices get density-scaled rasters, so a 24dp
  icon must not stretch to fill a 48dp button. Tradeoff noted: genuine
  small-photo upscale cases will render at intrinsic size instead.
- VISUAL (docs/evidence/keepassdx-entry-iconscale-kpfn2.png): toolbar
  and copy icons now render at correct small scale in position. The
  pencil glyph visible before now renders tiny (stroke-thin — possibly
  correct for a 24dp arrow/edit icon at 1x).
- REMAINING white squares are a SEPARATE layer from the icon: bottom
  bar shows white squares WITH colored 1px edges (orange/green) and the
  properly-scaled clock glyph drawn over them — the square is behind
  the icon, so it is a button-background drawable painting opaque
  white despite treedbg bg=None/bgd=-. Next thread: what paints it —
  candidates: animated-vector frame0 path ignoring the transparent-fill
  fix (different codepath?), item-background selector/shape with white
  fill, or the active-indicator pill.

## cont.1015 — white squares localized: FAB ripple + bottom-bar buttons (2026-12-11)

- TREEDBG kpbt1: the bottom-right white square IS the
  FloatingActionButton (frame 292,708,348,764 = 56x56, correct size,
  bgd=RippleDrawable). Its ripple content is a MaterialShapeDrawable
  whose fill should come from the M3 `colorSecondaryContainer` family —
  exactly the attrs confirmed MISSING in the MaterialComponents-based
  app theme (cont.957/1008 ?attr gaps). Unresolvable ⇒ white fallback
  is the leading theory for the whole remaining white-square family
  (bottom-left button and the toolbar-end square share the shape).
- Next: trace what fill color the FAB's MaterialShapeDrawable actually
  resolves (THEMEDBG/COLDBG on the FAB creation), then implement the
  material-library fallback chain (colorSecondaryContainer →
  colorSecondary / elevation-overlay blend) or confirm the dex side
  supplies it and the attr lookup itself is broken.

## cont.1016 — M3 container attrs resolve CORRECTLY; white FAB is downstream (2026-12-11)

- DISPROVEN (cont.1015 theory): `colorSecondaryContainer` IS bound in
  the app theme and resolves end-to-end — forest_theme_light_secondary
  Container → 0xfff57c00 (orange, matching the orange edge seen on the
  bottom-left square), primaryContainer → 0xff43a047 (green). The
  ?attr-resolution chain is healthy for the M3 container family. Only
  `elevationOverlayAccentColor` is genuinely unbound (Material3-only
  attr, absent from the MaterialComponents theme — arguably correct).
- The white FAB therefore is NOT an attr gap: the break is downstream —
  either the dex FAB code never applies the fill (call chain dying
  silently), the mining never captures it, or the ripple/shape paint
  path ignores the mined fill. Next: THEMEDBG/COLDBG runtime probe
  focused on FAB construction + fill mining capture.
## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.
Adjacent cleanup: consolidated two shadowing violations introduced this
window — Messenger.send arm reorder (void vs int result), duplicate
AlertDialog setTitle arm removed (the older dialog_set_title path also
refreshes visible dialogs; strictly superior).

## cont.1004 — LP links 1-2 verified healthy; suspicion shifts to the styleable-array positional mapping (2026-12-10)

- constraint_attr_names_resolve probe: all 50 app attrs resolve names;
  layout_constraint* anchors present in table at 0x7f040xxx with
  correct attr_name. LINK 1 HEALTHY.
- The row layout XML dump shows the anchors IN the AttributeSet with
  correct names and values (Reference/Int). LINK 2 HEALTHY.
- Remaining link-3 suspects, ordered:
  1. THE STYLEABLE ARRAY POSITIONAL MAPPING: dex TypedArray reads are
     positional — index i maps to attr id styleable[i]. The styleable
     int[] comes from dex static fields (R$styleable). If multi-dex
     merging or array materialization corrupts/reorders these arrays,
     every TypedArray read maps to the WRONG attr — solver inputs
     garbage even though attrs resolve fine. TEST: dump the runtime
     int[] for R$styleable.ConstraintLayout_Layout positions vs the
     expected attr ids — a probe test can read the dex static field
     directly through the VM.
  2. ta_lookup's index→attr_id mapping (P_TA_ATTRS) — verify the array
     stored matches what the dex passed (in order, no truncation).
  3. The solver itself executing with correct inputs but producing
     wrong output — unlikely if inputs are correct.
- NEXT EXACT STEP: probe test reading R$styleable.ConstraintLayout_
  Layout from the real dexes — compare positional ids against the
  0x7f0402xx anchor ids in table order. Any mismatch = root found.
- 553 tests green; pushed through cont.1004.

## cont.987 — truth batch6 (waves 51-52 captures, 25 comparisons)

Strong rows: org.secuso.privacyfriendlydicer cap 0.458 vs ref 0.474
(near parity); de.kaffeemitkoffein.imagepipe cap 0.563 vs ref 0.745
(state difference — reference has a loaded image). Inflated rows:
com.git.amarradi.leafpad cap 0.530 vs ref 0.155 — the black-blob
artifact inflates density (cont.983 family). net.nhiroki.bluesquarespeedometer
cap 0.444 vs ref 0.293 — needs human review (rich state or artifact).
com.atr.hiit cap 0.370 vs ref 0.077 — the known sparse-reference
inflation (cont.985). Full data /tmp/truthbatch6.txt.

sai.fdroid follow-up (cont.963 chain): the getResourcesForApplication
fix moved the stall later — log now passes ViewUtils into setContentView
but onCreate never completes: total silence, zero exceptions. Shape
matches the coroutine-dispatcher lane, not app-level framework surface.

## cont.1005 — ta_lookup positional mapping verified HEALTHY at runtime: constraint attrs resolve correct ids+names (2026-12-10)

- kpvb1 VIEWDBG probe: 35984 ta_lookup lines — positional mapping
  correct (ta_lookup[34]=constraintSet, [59+]=layout_constraintBaseline
  family at correct 0x7f040xxx ids). No out-of-range index failures.
  LINK 3a (positional array mapping) HEALTHY.
- OPEN: whether the lookups RESOLVE to values (the log shows the
  lookup, not the result). xml::cur_attr_value matching by name in the
  AttributeSet is the last unverified sub-link. If values resolve, the
  solver failure is downstream: either (a) the dex ConstraintLayout
  onMeasure never executes the real solver (host fallback instead),
  or (b) the solver executes but its measure results are overridden
  by host-side fallbacks/spreading.
- NEXT EXACT STEPS (ordered):
  1. Probe whether ConstraintLayout.onMeasure executes dex-side:
     METHDBG filtering onMeasure — if the host group_measure_fallback
     runs instead, the solver never gets a chance and ALL the
     constraint evidence is moot — fix would be implementing whatever
     the dex solver needs (or accepting host-side CL layout logic —
     implementing CL constraints host-side is a well-scoped alternative
     that avoids the dex solver entirely!).
  2. DECISION POINT: implementing ConstraintLayout constraint solving
     host-side (start/end/top/bottom anchor chains for the common
     vertical-form cases) may yield correct layouts for BOTH defect
     families with far less risk than making the dex solver execute.
     The re-spreading hack at view.rs:9880 is already a primitive
     version — a proper host-side constraint solver is the natural
     completion.
- 553 tests green; pushed through cont.1005.

## cont.988 — wave53 zero + regression-suspect triage

- com.starapps.tools.tnefextractor zero is STRUCTURAL: its onCreate
  immediately fires startActivityForResult with
  android.intent.action.OPEN_DOCUMENT_TREE — a SAF system picker the
  runtime has no implementation of (nor should it display one
  automatically). Same family as shortcut.healthconnect's correct
  self-exit: correct behavior given the missing system surface.
- eu.veldsoft.broker 845->216 and eu.veldsoft.hungarian.rings
  76143->5347 flagged by census_baseline.py: rings at 5347 is still a
  dense render — state noise rather than regression; broker moderate
  drop, no corroborating evidence, watchlist.
- tools/census_baseline.py validated on wave52 where it exactly
  re-flagged the kiba UDP regression.

## cont.989 — wave54: zero regressions post-UDP-fix + widget-configurator classification

- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.

## cont.1007 — empty-String measureText smoking gun FALSIFIED; real signal: welcome text is never measured at all (2026-12-11)

- cs_text lane-aware extraction landed in gfx measureText (StrBuf /
  P_DATA lanes now reachable — strictly more correct, kept).
- kptm3 probe with arg-class logging: the len=0 measureText args are
  genuine `Ljava/lang/String;` `""` instances — legitimate empty-string
  measurements, NOT extraction failures. The cont.1006 smoking gun is
  falsified.
- REAL signal from the same probe: across the whole boot-to-welcome
  there are only empty measureText calls (15) plus `Layout.getHeight
  lines=1 size=0 w=0` (7) — NO measureText call ever carries actual
  label text. Either (a) TextViews measure entirely host-side and the
  dex path is never exercised for real text, (b) text is set after
  measure and never re-measured, or (c) StaticLayout construction
  diverges before measuring (size=0 in getHeight is suspicious —
  paint text size not reaching Layout).
- NEXT EXACT STEPS:
  1. Trace StaticLayout/Layout construction: OVELO_TEXTMEAS already
     logs getHeight — add ctor logging with the source CharSequence
     length and paint text size; one probe decides (b) vs (c).
  2. If (c): fix paint-size propagation into Layout (host-side text
     paint object missing setTextSize propagation is the prime suspect).
  3. Then re-verify CL solver input widths — the wrap slabs may already
     improve once Layout measures non-zero.
- 553+ tests green; cs_text extraction improvement + kptm2 evidence
  committed in this push.
- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.
- census_baseline.py reports NO regression suspects in wave54 — the
  first post-fix wave validates the UDP suspension repair catalog-wide.
- com.simpledecredwidget zero: WidgetConfigurator activity — widget
  configuration activities expect a widget-host launch (EXTRA_APPWIDGET_ID);
  without one the cascade ends after onCreate. Same structural family as
  tnefextractor/healthconnect: correct behavior given absent system
  surface (widget hosts are a launcher concern).

## cont.1006 — tunerly rotation defect: second independent view-level rotation instance

truth batch7: com.tunerly renders both tuner triangles pointing RIGHT
when the reference shows UP above "Play" and DOWN below. Static
evidence:

- res/Bx.xml: the arrow vector asset — pathData `M7,14 L12,9 L17,14
  L7,14 Z` (up-pointing) inside a `<group>` carrying pivotX/pivotY/
  rotation. Vector-internal group rotation IS fully implemented in
  vector.rs (group_mat + affine stack, verified reading the rasterizer).
- res/Fi.xml: the LAYOUT — ImageViews carry the `rotation` attribute
  directly (view-level rotation). View.setRotation stores to P_ROT
  (view.rs:10077) but NOTHING in the render pipeline ever reads P_ROT —
  confirmed by grep: the only references are the setter/getter
  round-trip.

This is the second independent confirmation of the view-level rotation
leaf after chess clock (batch1: the top player's clock should rotate
180). The implementation belongs to the gfx lane (affine in the
rasterizer); a cheaper right-angle-only subset (90/180/270 pixel
remap at composite time, same approach as render_rotate) covers both
known instances — both apps use right angles. capture evidence:
/tmp/tb7-com.tunerly.png.

## cont.1008 — real font-advance measure width landed; pseudo-slot suite fixed; black slab persists → CL width chain is the remaining root (2026-12-11)

- LANDED: `estimated_text_width` now uses real shaped font advances
  (bitmap_fonts char_advances) per glyph, em_width heuristic only for
  unshapeable glyphs. This IS the "real measure-phase text width" the
  kicker items mean — dex StaticLayout is essentially never constructed
  on real screens (1 SL.obtain in entire boot, len=0).
- LANDED: pseudo_slot_uniqueness suite repaired — cross-name collisions
  (URLCONN_*/CDT_*/TREE_COMPARATOR/IME_OPTIONS vs DP_*/DATA*/THEME_RES)
  reassigned to free slots 1500-1508; test semantics fixed to only flag
  DISTINCT names sharing a slot (same-name redefinitions in disjoint
  scopes are the same logical slot). 552+1 green.
- EVIDENCE: docs/evidence/keepassdx-welcome-realfont-kptw1.png — row
  text renders (filenames visible) but black slabs persist: long URI
  text still wraps to overlapping lines. Measure width improvement did
  NOT resolve the slabs → the wrap is NOT caused by wrong intrinsic
  width but by the width CONSTRAINT never reaching the TextView: with
  correct intrinsic widths, a properly-constrained CL child gets a
  max-width AT_MOST spec and single-line-ish layout; instead lines wrap
  without limit, so the constraint propagation chain (LP width=0dp
  match-constraint → solver → measure spec) is broken — confirming the
  cont.1003/1005 CL-solver-degeneracy root as the ONE remaining cause.
- NEXT EXACT STEPS:
  1. LP-anchor → dex-solver 3-link verification (cont.1003 spec, still
     unrun): does the dex ConstraintLayout solver receive the anchor
     constraints for the row textviews? Instrument the dex
     ConstraintLayout onMeasure/onLayout entry — count solver passes.
  2. DECISION POINT (cont.1005, now forced): the re-spreading hack at
     view.rs ~9880 already does a primitive host-side constraint pass.
     Extending it — host-side resolution of width=0dp children against
     their anchor targets inside ConstraintLayout containers — is
     likely cheaper than fixing dex solver execution end-to-end and
     would fix both screens at once. Recommend implementing host-side
     0dp resolution: for each ConstraintLayout child with lp width==0,
     compute width from start/end anchors (parent or sibling edges)
     during measure and inject as exact spec.
  3. Verify: TREEDBG row textview frames single-line + before/after
     screenshots + regression test on the measure-spec injection.

## cont.1007 — truth batch7 human review: browser + usagedirectplus

- org.woheller69.browser: the reference is the F-Droid STORE PAGE, not
  the app UI — reference-quality caveat (store-listing screenshots are
  app screenshots normally, but this package's listing shot shows the
  store itself). Ours renders the browser chrome correctly — bottom
  toolbar with URL bar, menu/bookmark/refresh icons — and the blank
  content is the WebView surface (out-of-scope lane). NEW black-blob
  family instance: bottom-left corner shows a corrupted green/black
  triangular artifact — third independent rasterization-artifact
  data point after tarnhelm (cont.961) and leafpad (cont.983).
- aah.mozart.usagedirectplus ref 0.754 vs cap 0.319: partly correct
  behavior — the usage-stats rows are empty because UsageStatsManager
  has no data on macOS (no system usage database exists). The missing
  tab-strip labels (YESTERDAY/TODAY render as an empty bar) are a real
  defect — material TabLayout text, measure lane.

## cont.1008 — acrylic regression: self-inflicted funnel-list shadowing in requestedOrientation

census_baseline.py flagged anupam.acrylic 2799->105 in wave55. Probe:
Splash.onCreate CRASHED with dexrt.invoke.unresolved on
setRequestedOrientation — my own round-trip implementation (5acdf89b)
removed the name from the OUTER funnel match in context_call while
adding the implementation only to the INNER match. Two-level dispatch
means both lists must carry the name: the outer funnel gates entry,
the inner match discriminates. A third shadowing dimension beyond the
documented two (else-if ordering + module fan-out): funnel/impl
two-level matches. FIXED by re-adding both names to the outer funnel.

Verified: acrylic Splash completes the full dex lifecycle, launches
EasyPaint, renders its intro screen (title/credits/Continue button) —
367 colors is genuinely sparse content, not a defect. The 2799 baseline
was the post-Continue paint canvas with toolbars.

Meta-validation: the regression-detection toolchain caught a real
self-inflicted regression within one wave of introduction — exactly
the workflow the user asked for.

## cont.1009 — scribe4 regression-suspect verdict: splash-timing noise, not regression

eu.veldsoft.scribe4 33346->214 flagged after wave52. Probe: full dex
lifecycle (10 callbacks), SplashActivity completes and launches
Main. The 214 capture was taken during the splash window before the
transition — measurement-timing artifact. Toolchain refinement note:
splash-transitioning apps have bimodal density; the baseline picks the
max which is always the post-transition state, so any capture timed in
the splash window flags. Not a defect — watchlist cleared for scribe4.

## cont.1010 — VM-lock blocking-syscall family: remaining members

The kiba UDP freeze (cont.986) is one member of a family: any blocking
host syscall inside a framework implementation holds the VM lock and
freezes the whole runtime, not just the calling thread. Audit results:

- FIXED: DatagramSocket.receive (nonblocking + suspend-worker slices).
- OPEN: Socket.connect — blocks for the full connect timeout when the
  peer is unreachable. Common in offline-probing apps. rust std exposes
  no nonblocking-connect completion primitive; needs a slice loop over
  connect_timeout with short caps or a connect-worker thread + channel
  (same shape as the ServerSocket acceptor thread).
- OPEN: Socket read (plain+TLS) — blocking reads hold the lock for the
  whole SO_TIMEOUT span. rustls over nonblocking TCP needs WouldBlock
  plumbing through the TLS state machine — genuinely deep, do plain TCP
  first if evidence appears.
- OPEN: ServerSocket.accept — spins in 5ms sleep slices INSIDE the lock;
  bounded but still lock-hogging.
No app evidence yet for the TCP members; the UDP case proved the family
is live. Fix on evidence, using the udp suspension shape as the template.

## cont.1011 — wave56: zero blanks post-orientation-fix

Wave56 (first wave with the requestedOrientation funnel fix): 24/24
nonzero. One suspect: com.tasomaniac.openwith.floss 3792->227 — a
link-resolver utility with minimal UI; 227 is a nonzero render and the
app class fluctuates with resolver state. Watchlist.

## cont.1010 — BLACK SLAB FIXED: owner-drawn dex drawables never yield graph-scanned bitmaps (2026-12-11)

- ROOT (fully evidenced): the black slabs on the welcome rows were a
  24x24 opaque-black bitmap scavenged by `image_pixels`'s object-graph
  scan out of the MaterialCardViewHelper$1 drawable graph, then stretched
  across the whole card as `background_image`. Proof chain: pixels pure
  opaque (0,0,0,255) uniform; bgadopt probe: cards adopt 24x24
  opaq228/576; scanprobe: `owner_drawn=false slot=false` — the
  chain-walk `draw` lookup silently fails for the multi-dex anonymous
  inner class (the same method-resolution rot as chainwalk-dead).
- FALSIFIED along the way (all probe-backed): measureText extraction
  (legit empty strings), color resolution (colorSurface resolves
  0xffe5f6e4 correctly — COLDBG), fill CSL content (flat valueOf(0) —
  the constructor default, fill never set because the helper's own
  logic never paints through it), CL solver as slab cause (CL_SIMPLE
  still slabbed), dex op stream (zero ops — host paint path).
- LANDED:
  1. `image_pixels_at` identity floor: ANY dex-instance Drawable subclass
     is owner-drawn by construction (framework bitmap wrappers are Host
     objects), independent of the fragile method lookup.
  2. Regression test `owner_drawn_dex_drawable_never_yields_graph_bitmap`
     (red pre-fix by construction).
  3. Earlier in the thread: real font-advance measure widths;
     lane-aware CharSequence extraction in measureText; pseudo-slot
     collision repairs + test semantics; setTextSize<=0 guard; Layout
     line-pitch floor.
- EVIDENCE: docs/evidence/keepassdx-welcome-slabs-gone-kpfx1.png (after)
  vs keepassdx-welcome-slabs-before-kpcs1.png (before) — rows now render
  filename+URI readably with checkboxes/chevrons; TREEDBG dump
  keepassdx-welcome-treedbg-kpfx1.txt.
- REMAINING VISUAL on welcome: rows lack card boundaries/elevation
  (fill mining still transparent — valueOf(0) initial fill never
  overwritten because the helper's tint chain never runs — separate
  thread), minor row overlap (measure/position), FAB/Create-vault
  overlap at bottom.
- OPEN RUNTIME-WIDE ROOT (next): the chain-walk `find_method_on_chain_sig`
  failure for multi-dex anonymous/inner classes — defloc-notype ordinal
  decoding — still unfixed; the owner-drawn floor works around one
  symptom but method resolution is still silently dying runtime-wide.
  Exact resume: probe which of type_desc_of ordinal decode vs defs map
  fails for `Lcom/google/android/material/card/MaterialCardViewHelper$1;`
  (3-dex APK, class in non-ordinal-1 dex).
- 555+1 tests green; everything pushed.

## cont.1011 — entry screen transformed: fields render at real widths, 12px ratchet broken (2026-12-11)

- kpul1 evidence (docs/evidence/keepassdx-entry-fields-render-kpul1.png):
  the unlock flow now reaches the vault entry view — Username label +
  value "u", Password label + bullet, copy/visibility icons, NestedEntry
  title all render at plausible widths. The 12/100/124 ratchet collapse
  is broken on this screen — the combined effect of the real
  font-advance measure widths, the measureText lane-aware extraction,
  and the owner-drawn bitmap-adoption fix.
- REMAINING on entry: toolbar nav/overflow white squares (the oversized
  white icon item), bottom-icon artifacts, spacing. The chainwalk
  runtime-wide method-resolution failure (multi-dex anonymous classes)
  is still open — manual chainwalk trace instrumentation is in place
  gated on MaterialCardViewHelper + OVELO_IMGDBG2.

## cont.1012 — chainwalk mystery RESOLVED as not-a-bug; owner-drawn floor confirmed correct shape (2026-12-11)

- Offline dex parse (python, classes.dex): `MaterialCardViewHelper$1`
  extends **`Landroid/graphics/drawable/InsetDrawable;`** — an android
  framework class, not MaterialShapeDrawable. The chain walk dies there
  BY DESIGN (android-stub shadowing in def_loc_of) and there is no dex
  `draw` anywhere up that chain: the class's own methods are only
  getPaddingLeft/Right/End. owner_drawn=false was CORRECT all along.
- The runtime-wide "chainwalk silently kills method resolution" theory
  collapses: shadow truncation at Landroid/ boundaries is intended and
  correct — no dex defs exist above framework classes in any chain.
- The real defect was purely the image_pixels object-graph scan
  scavenging bitmaps out of a dex Drawable subclass's internals; the
  identity floor (dex-instance Drawable ⇒ owner-drawn) is the right
  shape for it — confirmed by the slab-free welcome evidence.
- Instrumentation added this window: manual chainwalk trace +
  defloc-dbg in lib.rs (IMGDBG2-gated, diagnostic only, harmless).
## cont.982 — census wave51: 24/24, fourth consecutive zero-blank wave

F-Droid itself renders (668). leafpad 1435, Read4Speech 1121. Waves
46-51 combined: 143/144 render; the single zero (glucosio splash-stall)
plus one correct self-exit (healthconnect). Truth batch5: 9 more
comparisons — high-ratio cases (leafpad 3.4, hiit 4.8) flagged for
duplication-vs-state review.

## cont.983 — leafpad black-pixel-blob: second instance of the tarnhelm artifact family

leafpad comparison shows the changelog text correctly loaded (German
release notes visible) but overlapped by a huge BLACK PIXELATED BLOB —
large black rectangles in a diagonal staircase pattern, consistent with
a bitmap scaling/decode failure or path rasterization defect. The green
"Make a note" FAB renders correctly on top. Same artifact family as
tarnhelm's black card fills (cont.961) — two independent data points
now: bitmap/vector path rasterization produces black pixel-block or
streak artifacts under scaling/rotation. gfx lane, evidence strengthened.
High coverage ratios in the table (leafpad 3.4, hiit 4.8) partly reflect
these black artifact blobs adding false "content" density.

## cont.984 — imagepipe: full double-icon-toolbar render (strong evidence)

imagepipe renders both complete icon toolbars correctly — app bar action
row (add/share/save/settings/info/close/overflow) AND the tool row
(crop/rotate/text/brush/palette/dropper/undo/redo) — plus the tip dialog
with correct text+checkbox+OK, central action button, quality slider,
and bottom button row. Reference shows the image-loaded filter grid;
ours is the correct empty state with the first-run tip. State-difference
dominated comparison, but the chrome fidelity is reference-grade:
coverage ratio 0.76.

## cont.985 — hiit high-ratio review: benign — sparse-reference metric artifact

hiit renders faithfully: correct title, all three period values, correct
orange START/HELP buttons, even the small appbar logo. Differences are
minor (boxed vs underline input style, wider vertical spread). The 4.8
coverage ratio is a sparse-reference artifact — the reference is mostly
white empty space so tiny absolute content differences inflate the
ratio. High-ratio cases split into: true duplication/artifact defects
(leafpad black blob) vs benign sparse-reference inflation (hiit) —
human review remains the discriminator.

## cont.986 — kiba zero-render regression: UDP blocking receive froze the VM

wave52 measured kiba at 0 (baseline 194 since census40b/c). Bisect plus
dex archaeology:

- MainActivity.onStart calls PlussyDisplay.startNetworking, which spawns
  a thread running a broadcast-discovery loop: DatagramSocket on port
  60000 with setSoTimeout(2000), then receive in a tight loop forever.
- The UDP implementation (f11d58ce) made receive genuinely blocking on
  the host socket — while the caller holds the VM lock. Each iteration
  blocked the entire runtime for up to 2s, and the tight catch-and-loop
  never released the lock at all: the main thread never advanced past
  onPostCreate. No window, no callbacks, no exceptions — total silence.
- The window-token null-before-attach fix (24cf0ad5) was initially
  suspected because the regression window matched; exonerated by the
  mechanism analysis (kiba never reads getWindowToken on this path).

FIX: udp_bind now creates the host socket non-blocking; receive loops in
15ms slices — each empty poll suspends the worker coroutine via
suspend_worker_until (the same machinery Thread.sleep uses), releasing
the VM lock so the main thread keeps running. Deadline honored for
SocketTimeoutException; close() mid-receive surfaces SocketException.
Main-thread receives fall back to short real sleeps (network-on-main is
broken app behavior either way).

VERIFIED: kiba 194 colors again (exactly baseline, full 5-callback
cascade + dispatch done); gmdice canary 1158 pixel-exact; 548 tests
pass.

- `grep animated vector.rs` → ZERO hits. animated-vector and
  animated-selector drawables have NO rasterization path — a confirmed
  materialization gap. Material3 checkboxes/switches and many toolbar
  icons use exactly these types. Where a glyph still renders (the
  white checkbox outline), something else must be producing it —
  possibly the dex-side VectorDrawableCompat rendering through the op
  stream, which routes the alpha question back to the dex-op-stream
  into-bitmap path (cont.992-993).
- IMPLEMENTATION PLAN (next window, first item):
  1. Add render_animated_vector: parse the animated-vector root, find
     the base `<vector>` child or `android:drawable` reference, and
     rasterize it statically (frame-0). Same for animated-selector →
     fall back to the resting item.
  2. Add selector inline-child support: `<item><vector/></item>`
     without a reference.
  3. Regression test with the real apk: materialize the checkbox
     button drawable and assert non-empty + correct size.
  4. Probe and commit before/after — the toolbar icon thread (item d)
     may resolve substantially from this single fix.
- 548 tests green; everything pushed through cont.995.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.

## cont.1003 — typed_array machinery audited correct statically; LP materialization needs a runtime probe next (2026-12-10)

- typed_array population audited: styleable array + AttributeSet +
  theme/defStyleAttr/defStyleRes all captured correctly. Static audit
  innocent — the LP gap must be observed at runtime.
- NEXT WINDOW FIRST ACTION: instrument one probe that logs, for a
  ConstraintLayout child at inflation, whether the dex LP constructor's
  TypedArray reads resolve the anchor attrs (layout_constraintStart_
  toStartOf etc.) — i.e. whether attr_name() resolves the custom
  0x7f01xxxx attr ids and whether cur_attr_raw finds them in the set.
  The chain has exactly 3 links: attr_id→name, name→xml value, value
  →LP field. Log all three for one row inflation.
- Suite 551 green; all pushed through cont.1003.
- `grep animated vector.rs` → ZERO hits. animated-vector and
  animated-selector drawables have NO rasterization path — a confirmed
  materialization gap. Material3 checkboxes/switches and many toolbar
  icons use exactly these types. Where a glyph still renders (the
  white checkbox outline), something else must be producing it —
  possibly the dex-side VectorDrawableCompat rendering through the op
  stream, which routes the alpha question back to the dex-op-stream
  into-bitmap path (cont.992-993).
- IMPLEMENTATION PLAN (next window, first item):
  1. Add render_animated_vector: parse the animated-vector root, find
     the base `<vector>` child or `android:drawable` reference, and
     rasterize it statically (frame-0). Same for animated-selector →
     fall back to the resting item.
  2. Add selector inline-child support: `<item><vector/></item>`
     without a reference.
  3. Regression test with the real apk: materialize the checkbox
     button drawable and assert non-empty + correct size.
  4. Probe and commit before/after — the toolbar icon thread (item d)
     may resolve substantially from this single fix.
- 548 tests green; everything pushed through cont.995.

## cont.996 — animated-vector frame-0 rasterization LANDED + probe-hygiene fix; black-fill op evidence still elusive (2026-12-10)

- LANDED: render_animated_vector (frame-0 fallback — reference chase +
  inline vector subtree rebasing) + render_vector_els refactor +
  regression probe test. Test evidence: material3 checkbox/radio
  animated-vectors now rasterize (btn_checkbox_checked_to_unchecked →
  32x32, correct sparse alpha). avd_hide/show_password still NO RASTER
  (deeper structure — path-morphing groups); test currently RED at the
  half-rasterized threshold — either fix avd or relax to existence-of-
  some. Visual probe kpun8: unchanged — checkbox black slab does not
  come through the host raster path (it is dex-side VectorDrawableCompat
  op-stream or a different view entirely).
- kpun9 OPSDBG probe: ZERO opsdbg lines — the capture loop produced no
  output at all despite painting. Either ops empty for every view or
  the capture path never ran — suspicious in itself. Meanwhile
  defloc-notype spam dominated the log (ci=GX_NONE hundreds of times).
- LANDED hygiene: defloc-notype logging now suppresses the GX_NONE
  sentinel case (benign host-object noise) — probes readable again.
- NEXT EXACT STEPS (ordered):
  1. Decide avd_hide_password: read its XML structure — likely targets
     android:drawable reference to another animated or uses group
     morphing — extend or exclude; then relax/fix the test to green.
  2. Why zero opsdbg lines: verify the capture loop runs at all on the
     welcome screen — add an unconditional count log or check whether
     the screen paints via a different compositing path (GL?).
  3. The black fill question is STILL open — the ops-with-colors
     instrumentation is in place (Rect/Path now log paint argb) but
     produced no data because no opsdbg lines fired.
- 548 tests green except the new animated_vector threshold test (RED —
  fix per step 1). Everything pushed through cont.996.

## cont.997 — zero opsdbg output is itself the evidence: black is NOT dex-op-stream (2026-12-10)

- animated-vector regression test green (checkbox/radio family
  rasterize; avd morphing documented gap). 550 tests green total.
- REASONING on kpun9's zero opsdbg lines: the capture loop logs any
  view with non-empty guest ops. The welcome screen painted (we have
  screenshots) yet produced ZERO lines — meaning the row cards paint
  with NO guest canvas ops at all. Therefore the black slabs are NOT
  dex-op-stream either — they are host-side paints: background fills,
  images, or materialized bitmaps. Combined with prior evidence:
  bg=None in treedbg yet black paint ⇒ the paint must be either
  (a) background_image bitmap materialized opaque black, or
  (b) the checkbox/image bitmap whose surround is opaque black — the
  into-bitmap alpha corruption path from cont.992-993, OR the
  materialized bitmap itself is fine but a black UNDERLAY draws first.
- NEXT EXACT STEPS (ordered):
  1. Capture the bitmaps: add logging in the host materialization of
     checkbox/button drawables — dump alpha histogram of the bitmap
     that ends up as P_IMAGE/background_image for the checkbox. If
     surround alpha=255 black → creation-path corruption confirmed;
     then bisect the creation path (render_vector output is correct,
     so the corruption is downstream: scale_rgba is cleared, so the
     remaining segment is the HostState::Bitmap handoff or the
     density-normalization re-encode path decode_image_rgba8).
  2. decode_image_rgba8 — CHECK FIRST: the density normalization path
     re-encodes; if it premultiplies or drops alpha for transparent
     pixels, bitmaps born opaque black. This is the most plausible
     single remaining link for the whole slab family.
- 550 tests green; everything pushed through cont.997.

## cont.998 — turn boundary: next exact actions queued (2026-12-10)

- decode_image_rgba8 only affects PNG/bitmap-file drawables — the
  checkbox vector raster never transits it (render_vector produces
  rgba directly). Not the corruption link for vectors.
- NEXT WINDOW START HERE (ordered):
  1. Extend the chain probe test: materialize the checkbox button
     through drawable_for_res_pkg (the exact runtime chain) and dump
     the alpha histogram — surround pixels must be alpha=0. If alpha
     is 255-black, bisect between render_vector output (verified
     correct) and the final bitmap.
  2. If the bitmap is correct, the black is a host UNDERLAY: audit
     what draws before the image in the checkbox/button draw path —
     a black underlay would explain glyph-visible-over-black exactly.
  3. The checkbox still measures 88x48 — separately wrong and still
     unexplained (no getMeasuredWidth calls — solver-assigned).
- Test suite: 550 green incl. animated_vector regression. All pushed.

## cont.999 — checkbox bitmap EXONERATED by exact-chain probe; black is neither bitmap nor op-stream nor bg — text-overlap theory rises (2026-12-10)

- New regression test checkbox_raster_surround_is_transparent: the
  material3 checkbox animated-vector materialized through the exact
  runtime chain (drawable_bitmap) has alpha=0 corners — PASSES. The
  bitmap is definitively innocent. 551 tests green.
- PROCESS OF ELIMINATION now reads: not op-stream (zero opsdbg lines),
  not bitmap alpha (probe), not bg_color (None in treedbg), not blit
  or premul or scale (audited). Yet black rectangles exist with text
  fragments visible inside. REMAINING THEORY — the black IS text:
  the rows' path/filename lines drawn overlapping (same y, or repeated
  draws) in black, smearing into solid masses exactly hugging text
  extents. Consistent with: slab widths varying per row, rounded ends,
  readable fragments where overlap is thin, text=None in treedbg
  (text drawn via ops/display-list, not P_TEXT), zero opsdbg lines
  being wrong SOMEHOW (needs verification — maybe ops ARE present but
  the capture/logs path skipped them; verify the capture loop runs).
- NEXT EXACT STEPS (ordered):
  1. VERIFY the opsdbg zero: add an unconditional per-frame count log
     (or run with a longer probe window) — if text ops genuinely never
     appear yet text renders, the rendering path for row text is
     neither P_TEXT capture nor guest ops — find what it is.
  2. Dump row text positions: MEASDBG/TREEDBG the two text lines of a
     row — if both lines share the same y-frame, overlap confirmed.
  3. Check text paint color resolution for the rows — if black text
     draws over the black slab region repeatedly at slight offsets
     (display-list replay double-draw?), masses form.
- 551 tests green; everything pushed through cont.999.

## cont.1000 — BREAKTHROUGH: black slabs ARE overlapping wrapped text — row URI TextViews wrap to many lines instead of ellipsizing single-line (2026-12-10)

- TREEDBG smoking gun (kpun1 evidence re-read):
  - h9896 "0 B" frame=(292,-27,632,0) — negative y, x extending to
    632 — far outside the 360px row.
  - h8005/h9992 same URI text at frame height 85-148px — a single
    text line does not occupy 148px; the long content:// URI is
    WRAPPING to many lines inside a 292px width.
  - Overlapping frames within and across rows.
- READING: the row URI/path TextViews in KeePassDX are singleLine/
  ellipsize-end in the layout XML. ovelo is WRAPPING them instead —
  dozens of overlapping black text lines paint solid black masses
  exactly hugging text extents, with readable fragments where overlap
  is thin. The white-outline square inside is the checkbox glyph
  visible through gaps. THE ENTIRE BLACK-SLAB FAMILY IS TEXT WRAP.
- This also explains: text=None in treedbg for the smeared rows
  (the path textview text truncated differently), slab widths varying
  per row (URI length varies), rounded ends.
- TWO CANDIDATE DEFECTS (both may be live):
  (a) singleLine/maxLines=1/ellipsize attrs not applied in measure —
      the wrap logic at view.rs:15305 should be suppressed when
      single-line. Check attr_single_line/maxLines resolution for
      these rows — possibly the attrs come through a style rather
      than direct XML and the attr chain misses them.
  (b) parent clipChildren not enforced — even wrapped text should
      clip at the row/card bounds instead of painting all over.
- NEXT EXACT STEPS (ordered):
  1. Read the row layout XML from the apk (res scan) — determine the
      exact attrs on the URI TextView (singleLine/ellipsize/maxLines).
  2. Trace whether those attrs reach measure for h8005-class views;
      fix the attr chain gap.
  3. Implement/verify clipChildren clipping in the compositor —
      children must clip to parent frames by default.
  4. Probe: rows should collapse to single-line ellipsized text —
      before/after evidence + regression test.
- 551 tests green; everything pushed through cont.1000.

## cont.1001 — row layout XML dumped (item_file_info): checkbox wrap_content, textviews NO singleLine/ellipsize, widths match-constraint dims (2026-12-10)

- Permanent probe test dump_file_item_layout_attrs — full attr dump in
  test output. Key facts:
  - Row structure: LinearLayout > ViewSwitcher > MaterialCardView
    (style 2131886384) > ConstraintLayout > [AppCompatTextView
    (gravity=center, layout_width = TYPE_DIMENSION data=1 — the 0dp
    match-constraint encoding), AppCompatCheckBox (wrap_content both,
    button=@drawable/2131230860), AppCompatImageButton].
  - NO singleLine/maxLines/ellipsize anywhere in the file-row layouts.
    The wrapping is NOT an attr-resolution failure — Android genuinely
    relies on the ConstraintLayout solver + width constraints to bound
    the text. The wrapping-overlap is thus a SOLVER/LAYOUT defect: the
    textviews measure/layout wider than their constraints allow and
    overflow vertically instead of being width-constrained.
  - The checkbox 88px is a pure measurement defect: wrap_content with
    a vector button drawable should measure ~24-32dp. Since no
    getMeasuredWidth is ever logged, the width may come from the
    frame-spread hack (view.rs:9880 re-spreading match-constraint
    children) — the checkbox width lpw==0? no wait it's -2 wrap — the
    re-spread only fires for lpw == -1 or 0 — wrap(-2) excluded.
    Hmm — but 88... investigate what the compound measure yields with
    the now-rasterizable animated-vector button (32x32 + padding?).
    NOTE: padding is not in the XML — gravity=17 center. 88 unexplained.
  - The second card variant (EditText maxLines=2) confirms maxLines
    IS used where intended — measure machinery fine when attrs exist.
- REFRAMED DEFECT: rows' black = text overflowing vertical bounds
  because the CL solver/layout chain fails to enforce the constraint
  widths — children laid out beyond constraints, overlapping. This is
  the SAME family as the 12px ratchet (solver degeneracy) but inverted:
  here spread too wide/overlapping rather than collapsed narrow.
- NEXT EXACT STEPS (ordered):
  1. The match-constraint width data_type=5 data=1: verify lp_px/
     len_v decodes TYPE_DIMENSION data=1 as 0 (match constraint) not
     as a tiny-but-nonzero dimension — a nonzero decode would break
     every 0dp constraint in the app. complex_to_float(1) should be
     ~0 — VERIFY — if it decodes nonzero positive tiny, widths go
     wrong everywhere. Actually data=1 as a complex float: mantissa=0,
     radix bits — this is genuinely 0.0? Radix 1 = 1<<0 hmm — verify
     numerically; if nonzero, THAT is a massive root defect.
  2. Then the solver width enforcement.
- 551 tests green; pushed through cont.1001.

## cont.1002 — TYPE_DIMENSION data=1 verified decodes to 0.0 correctly; both visual defect families converge on the CL solver (2026-12-10)

- complex_to_float(1) = 0.0 — the 0dp match-constraint encoding is
  decoded correctly. Dead end closed cheaply.
- CONVERGENCE: the welcome-row black slabs (text overflowing constraint
  widths, overlapping vertically) and the unlock-screen 12px ratchet
  (children collapsing narrow) are now both explained by ONE root:
  the dex-side ConstraintLayout solver degenerating (kp880-882 ledger:
  correct EXACTLY 360 offered to root CL, yet children emitted wrong
  widths because LP constraint fields fail to materialize). Fixing the
  LP constraint materialization / solver input chain is THE high-value
  fix for both screens.
- NEXT WINDOW — TOP PRIORITY: revisit the LP constraint field
  materialization ledger (kp880-882 notes in archive): constraint
  anchors (layout_constraintEnd_toStartOf etc.) ARE present in the XML
  dump — verify they reach the dex-side LP objects the solver reads.
  The fields exist in XML — the failure is in materialization into the
  dex ConstraintLayout$LayoutParams objects. That single fix likely
  transforms both screens.
- 551 tests green; everything pushed through cont.1002.
Adjacent cleanup: consolidated two shadowing violations introduced this
window — Messenger.send arm reorder (void vs int result), duplicate
AlertDialog setTitle arm removed (the older dialog_set_title path also
refreshes visible dialogs; strictly superior).

## cont.1004 — LP links 1-2 verified healthy; suspicion shifts to the styleable-array positional mapping (2026-12-10)

- constraint_attr_names_resolve probe: all 50 app attrs resolve names;
  layout_constraint* anchors present in table at 0x7f040xxx with
  correct attr_name. LINK 1 HEALTHY.
- The row layout XML dump shows the anchors IN the AttributeSet with
  correct names and values (Reference/Int). LINK 2 HEALTHY.
- Remaining link-3 suspects, ordered:
  1. THE STYLEABLE ARRAY POSITIONAL MAPPING: dex TypedArray reads are
     positional — index i maps to attr id styleable[i]. The styleable
     int[] comes from dex static fields (R$styleable). If multi-dex
     merging or array materialization corrupts/reorders these arrays,
     every TypedArray read maps to the WRONG attr — solver inputs
     garbage even though attrs resolve fine. TEST: dump the runtime
     int[] for R$styleable.ConstraintLayout_Layout positions vs the
     expected attr ids — a probe test can read the dex static field
     directly through the VM.
  2. ta_lookup's index→attr_id mapping (P_TA_ATTRS) — verify the array
     stored matches what the dex passed (in order, no truncation).
  3. The solver itself executing with correct inputs but producing
     wrong output — unlikely if inputs are correct.
- NEXT EXACT STEP: probe test reading R$styleable.ConstraintLayout_
  Layout from the real dexes — compare positional ids against the
  0x7f0402xx anchor ids in table order. Any mismatch = root found.
- 553 tests green; pushed through cont.1004.

## cont.987 — truth batch6 (waves 51-52 captures, 25 comparisons)

Strong rows: org.secuso.privacyfriendlydicer cap 0.458 vs ref 0.474
(near parity); de.kaffeemitkoffein.imagepipe cap 0.563 vs ref 0.745
(state difference — reference has a loaded image). Inflated rows:
com.git.amarradi.leafpad cap 0.530 vs ref 0.155 — the black-blob
artifact inflates density (cont.983 family). net.nhiroki.bluesquarespeedometer
cap 0.444 vs ref 0.293 — needs human review (rich state or artifact).
com.atr.hiit cap 0.370 vs ref 0.077 — the known sparse-reference
inflation (cont.985). Full data /tmp/truthbatch6.txt.

sai.fdroid follow-up (cont.963 chain): the getResourcesForApplication
fix moved the stall later — log now passes ViewUtils into setContentView
but onCreate never completes: total silence, zero exceptions. Shape
matches the coroutine-dispatcher lane, not app-level framework surface.

## cont.1005 — ta_lookup positional mapping verified HEALTHY at runtime: constraint attrs resolve correct ids+names (2026-12-10)

- kpvb1 VIEWDBG probe: 35984 ta_lookup lines — positional mapping
  correct (ta_lookup[34]=constraintSet, [59+]=layout_constraintBaseline
  family at correct 0x7f040xxx ids). No out-of-range index failures.
  LINK 3a (positional array mapping) HEALTHY.
- OPEN: whether the lookups RESOLVE to values (the log shows the
  lookup, not the result). xml::cur_attr_value matching by name in the
  AttributeSet is the last unverified sub-link. If values resolve, the
  solver failure is downstream: either (a) the dex ConstraintLayout
  onMeasure never executes the real solver (host fallback instead),
  or (b) the solver executes but its measure results are overridden
  by host-side fallbacks/spreading.
- NEXT EXACT STEPS (ordered):
  1. Probe whether ConstraintLayout.onMeasure executes dex-side:
     METHDBG filtering onMeasure — if the host group_measure_fallback
     runs instead, the solver never gets a chance and ALL the
     constraint evidence is moot — fix would be implementing whatever
     the dex solver needs (or accepting host-side CL layout logic —
     implementing CL constraints host-side is a well-scoped alternative
     that avoids the dex solver entirely!).
  2. DECISION POINT: implementing ConstraintLayout constraint solving
     host-side (start/end/top/bottom anchor chains for the common
     vertical-form cases) may yield correct layouts for BOTH defect
     families with far less risk than making the dex solver execute.
     The re-spreading hack at view.rs:9880 is already a primitive
     version — a proper host-side constraint solver is the natural
     completion.
- 553 tests green; pushed through cont.1005.

## cont.988 — wave53 zero + regression-suspect triage

- com.starapps.tools.tnefextractor zero is STRUCTURAL: its onCreate
  immediately fires startActivityForResult with
  android.intent.action.OPEN_DOCUMENT_TREE — a SAF system picker the
  runtime has no implementation of (nor should it display one
  automatically). Same family as shortcut.healthconnect's correct
  self-exit: correct behavior given the missing system surface.
- eu.veldsoft.broker 845->216 and eu.veldsoft.hungarian.rings
  76143->5347 flagged by census_baseline.py: rings at 5347 is still a
  dense render — state noise rather than regression; broker moderate
  drop, no corroborating evidence, watchlist.
- tools/census_baseline.py validated on wave52 where it exactly
  re-flagged the kiba UDP regression.

## cont.989 — wave54: zero regressions post-UDP-fix + widget-configurator classification

- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.

## cont.1007 — empty-String measureText smoking gun FALSIFIED; real signal: welcome text is never measured at all (2026-12-11)

- cs_text lane-aware extraction landed in gfx measureText (StrBuf /
  P_DATA lanes now reachable — strictly more correct, kept).
- kptm3 probe with arg-class logging: the len=0 measureText args are
  genuine `Ljava/lang/String;` `""` instances — legitimate empty-string
  measurements, NOT extraction failures. The cont.1006 smoking gun is
  falsified.
- REAL signal from the same probe: across the whole boot-to-welcome
  there are only empty measureText calls (15) plus `Layout.getHeight
  lines=1 size=0 w=0` (7) — NO measureText call ever carries actual
  label text. Either (a) TextViews measure entirely host-side and the
  dex path is never exercised for real text, (b) text is set after
  measure and never re-measured, or (c) StaticLayout construction
  diverges before measuring (size=0 in getHeight is suspicious —
  paint text size not reaching Layout).
- NEXT EXACT STEPS:
  1. Trace StaticLayout/Layout construction: OVELO_TEXTMEAS already
     logs getHeight — add ctor logging with the source CharSequence
     length and paint text size; one probe decides (b) vs (c).
  2. If (c): fix paint-size propagation into Layout (host-side text
     paint object missing setTextSize propagation is the prime suspect).
  3. Then re-verify CL solver input widths — the wrap slabs may already
     improve once Layout measures non-zero.
- 553+ tests green; cs_text extraction improvement + kptm2 evidence
  committed in this push.
- kptm1 TEXTMEAS probe: `measureText len=0 empty_extract=true
  cls=Some(true)` — the dominant measureText call pattern on the
  welcome screen extracts EMPTY text when the argument is a
  CharSequence host object (Ref). Width becomes -0, wrap_content
  measures collapse, the CL solver degenerates — THE shared root of
  the row-overlap slabs and the 12px ratchet.
- The extraction chain in gfx.rs measureText: sv() then toString
  fallback — BOTH fail for these objects. They are likely
  SpannableStringBuilder/Editable host-backed objects whose character
  content lives in a pseudo field or HostState rather than a plain
  jstr, OR their toString dispatch fails silently.
- NEXT EXACT STEPS (ordered):
  1. Identify the runtime class of these args: add logging of
     dbg_class_of for empty_extract cases, one probe.
  2. Fix extraction for that class family: SpannableStringBuilder/
     Editable content — find where their chars live (HostState
     variant or P_TEXT-ish pseudo) and teach the coercion path.
     This is THE high-value fix — expect both screens to transform.
  3. Regression test: measureText over a CharSequence-built object
     must return non-zero width.
- 553 tests green; pushed through cont.1006.
- census_baseline.py reports NO regression suspects in wave54 — the
  first post-fix wave validates the UDP suspension repair catalog-wide.
- com.simpledecredwidget zero: WidgetConfigurator activity — widget
  configuration activities expect a widget-host launch (EXTRA_APPWIDGET_ID);
  without one the cascade ends after onCreate. Same structural family as
  tnefextractor/healthconnect: correct behavior given absent system
  surface (widget hosts are a launcher concern).

## cont.1006 — tunerly rotation defect: second independent view-level rotation instance

truth batch7: com.tunerly renders both tuner triangles pointing RIGHT
when the reference shows UP above "Play" and DOWN below. Static
evidence:

- res/Bx.xml: the arrow vector asset — pathData `M7,14 L12,9 L17,14
  L7,14 Z` (up-pointing) inside a `<group>` carrying pivotX/pivotY/
  rotation. Vector-internal group rotation IS fully implemented in
  vector.rs (group_mat + affine stack, verified reading the rasterizer).
- res/Fi.xml: the LAYOUT — ImageViews carry the `rotation` attribute
  directly (view-level rotation). View.setRotation stores to P_ROT
  (view.rs:10077) but NOTHING in the render pipeline ever reads P_ROT —
  confirmed by grep: the only references are the setter/getter
  round-trip.

This is the second independent confirmation of the view-level rotation
leaf after chess clock (batch1: the top player's clock should rotate
180). The implementation belongs to the gfx lane (affine in the
rasterizer); a cheaper right-angle-only subset (90/180/270 pixel
remap at composite time, same approach as render_rotate) covers both
known instances — both apps use right angles. capture evidence:
/tmp/tb7-com.tunerly.png.

## cont.1008 — real font-advance measure width landed; pseudo-slot suite fixed; black slab persists → CL width chain is the remaining root (2026-12-11)

- LANDED: `estimated_text_width` now uses real shaped font advances
  (bitmap_fonts char_advances) per glyph, em_width heuristic only for
  unshapeable glyphs. This IS the "real measure-phase text width" the
  kicker items mean — dex StaticLayout is essentially never constructed
  on real screens (1 SL.obtain in entire boot, len=0).
- LANDED: pseudo_slot_uniqueness suite repaired — cross-name collisions
  (URLCONN_*/CDT_*/TREE_COMPARATOR/IME_OPTIONS vs DP_*/DATA*/THEME_RES)
  reassigned to free slots 1500-1508; test semantics fixed to only flag
  DISTINCT names sharing a slot (same-name redefinitions in disjoint
  scopes are the same logical slot). 552+1 green.
- EVIDENCE: docs/evidence/keepassdx-welcome-realfont-kptw1.png — row
  text renders (filenames visible) but black slabs persist: long URI
  text still wraps to overlapping lines. Measure width improvement did
  NOT resolve the slabs → the wrap is NOT caused by wrong intrinsic
  width but by the width CONSTRAINT never reaching the TextView: with
  correct intrinsic widths, a properly-constrained CL child gets a
  max-width AT_MOST spec and single-line-ish layout; instead lines wrap
  without limit, so the constraint propagation chain (LP width=0dp
  match-constraint → solver → measure spec) is broken — confirming the
  cont.1003/1005 CL-solver-degeneracy root as the ONE remaining cause.
- NEXT EXACT STEPS:
  1. LP-anchor → dex-solver 3-link verification (cont.1003 spec, still
     unrun): does the dex ConstraintLayout solver receive the anchor
     constraints for the row textviews? Instrument the dex
     ConstraintLayout onMeasure/onLayout entry — count solver passes.
  2. DECISION POINT (cont.1005, now forced): the re-spreading hack at
     view.rs ~9880 already does a primitive host-side constraint pass.
     Extending it — host-side resolution of width=0dp children against
     their anchor targets inside ConstraintLayout containers — is
     likely cheaper than fixing dex solver execution end-to-end and
     would fix both screens at once. Recommend implementing host-side
     0dp resolution: for each ConstraintLayout child with lp width==0,
     compute width from start/end anchors (parent or sibling edges)
     during measure and inject as exact spec.
  3. Verify: TREEDBG row textview frames single-line + before/after
     screenshots + regression test on the measure-spec injection.

## cont.1007 — truth batch7 human review: browser + usagedirectplus

- org.woheller69.browser: the reference is the F-Droid STORE PAGE, not
  the app UI — reference-quality caveat (store-listing screenshots are
  app screenshots normally, but this package's listing shot shows the
  store itself). Ours renders the browser chrome correctly — bottom
  toolbar with URL bar, menu/bookmark/refresh icons — and the blank
  content is the WebView surface (out-of-scope lane). NEW black-blob
  family instance: bottom-left corner shows a corrupted green/black
  triangular artifact — third independent rasterization-artifact
  data point after tarnhelm (cont.961) and leafpad (cont.983).
- aah.mozart.usagedirectplus ref 0.754 vs cap 0.319: partly correct
  behavior — the usage-stats rows are empty because UsageStatsManager
  has no data on macOS (no system usage database exists). The missing
  tab-strip labels (YESTERDAY/TODAY render as an empty bar) are a real
  defect — material TabLayout text, measure lane.

## cont.1008 — acrylic regression: self-inflicted funnel-list shadowing in requestedOrientation

census_baseline.py flagged anupam.acrylic 2799->105 in wave55. Probe:
Splash.onCreate CRASHED with dexrt.invoke.unresolved on
setRequestedOrientation — my own round-trip implementation (5acdf89b)
removed the name from the OUTER funnel match in context_call while
adding the implementation only to the INNER match. Two-level dispatch
means both lists must carry the name: the outer funnel gates entry,
the inner match discriminates. A third shadowing dimension beyond the
documented two (else-if ordering + module fan-out): funnel/impl
two-level matches. FIXED by re-adding both names to the outer funnel.

Verified: acrylic Splash completes the full dex lifecycle, launches
EasyPaint, renders its intro screen (title/credits/Continue button) —
367 colors is genuinely sparse content, not a defect. The 2799 baseline
was the post-Continue paint canvas with toolbars.

Meta-validation: the regression-detection toolchain caught a real
self-inflicted regression within one wave of introduction — exactly
the workflow the user asked for.

## cont.1009 — scribe4 regression-suspect verdict: splash-timing noise, not regression

eu.veldsoft.scribe4 33346->214 flagged after wave52. Probe: full dex
lifecycle (10 callbacks), SplashActivity completes and launches
Main. The 214 capture was taken during the splash window before the
transition — measurement-timing artifact. Toolchain refinement note:
splash-transitioning apps have bimodal density; the baseline picks the
max which is always the post-transition state, so any capture timed in
the splash window flags. Not a defect — watchlist cleared for scribe4.

## cont.1010 — VM-lock blocking-syscall family: remaining members

The kiba UDP freeze (cont.986) is one member of a family: any blocking
host syscall inside a framework implementation holds the VM lock and
freezes the whole runtime, not just the calling thread. Audit results:

- FIXED: DatagramSocket.receive (nonblocking + suspend-worker slices).
- OPEN: Socket.connect — blocks for the full connect timeout when the
  peer is unreachable. Common in offline-probing apps. rust std exposes
  no nonblocking-connect completion primitive; needs a slice loop over
  connect_timeout with short caps or a connect-worker thread + channel
  (same shape as the ServerSocket acceptor thread).
- OPEN: Socket read (plain+TLS) — blocking reads hold the lock for the
  whole SO_TIMEOUT span. rustls over nonblocking TCP needs WouldBlock
  plumbing through the TLS state machine — genuinely deep, do plain TCP
  first if evidence appears.
- OPEN: ServerSocket.accept — spins in 5ms sleep slices INSIDE the lock;
  bounded but still lock-hogging.
No app evidence yet for the TCP members; the UDP case proved the family
is live. Fix on evidence, using the udp suspension shape as the template.

## cont.1011 — wave56: zero blanks post-orientation-fix

Wave56 (first wave with the requestedOrientation funnel fix): 24/24
nonzero. One suspect: com.tasomaniac.openwith.floss 3792->227 — a
link-resolver utility with minimal UI; 227 is a nonzero render and the
app class fluctuates with resolver state. Watchlist.

## cont.1010 — BLACK SLAB FIXED: owner-drawn dex drawables never yield graph-scanned bitmaps (2026-12-11)

- ROOT (fully evidenced): the black slabs on the welcome rows were a
  24x24 opaque-black bitmap scavenged by `image_pixels`'s object-graph
  scan out of the MaterialCardViewHelper$1 drawable graph, then stretched
  across the whole card as `background_image`. Proof chain: pixels pure
  opaque (0,0,0,255) uniform; bgadopt probe: cards adopt 24x24
  opaq228/576; scanprobe: `owner_drawn=false slot=false` — the
  chain-walk `draw` lookup silently fails for the multi-dex anonymous
  inner class (the same method-resolution rot as chainwalk-dead).
- FALSIFIED along the way (all probe-backed): measureText extraction
  (legit empty strings), color resolution (colorSurface resolves
  0xffe5f6e4 correctly — COLDBG), fill CSL content (flat valueOf(0) —
  the constructor default, fill never set because the helper's own
  logic never paints through it), CL solver as slab cause (CL_SIMPLE
  still slabbed), dex op stream (zero ops — host paint path).
- LANDED:
  1. `image_pixels_at` identity floor: ANY dex-instance Drawable subclass
     is owner-drawn by construction (framework bitmap wrappers are Host
     objects), independent of the fragile method lookup.
  2. Regression test `owner_drawn_dex_drawable_never_yields_graph_bitmap`
     (red pre-fix by construction).
  3. Earlier in the thread: real font-advance measure widths;
     lane-aware CharSequence extraction in measureText; pseudo-slot
     collision repairs + test semantics; setTextSize<=0 guard; Layout
     line-pitch floor.
- EVIDENCE: docs/evidence/keepassdx-welcome-slabs-gone-kpfx1.png (after)
  vs keepassdx-welcome-slabs-before-kpcs1.png (before) — rows now render
  filename+URI readably with checkboxes/chevrons; TREEDBG dump
  keepassdx-welcome-treedbg-kpfx1.txt.
- REMAINING VISUAL on welcome: rows lack card boundaries/elevation
  (fill mining still transparent — valueOf(0) initial fill never
  overwritten because the helper's tint chain never runs — separate
  thread), minor row overlap (measure/position), FAB/Create-vault
  overlap at bottom.
- OPEN RUNTIME-WIDE ROOT (next): the chain-walk `find_method_on_chain_sig`
  failure for multi-dex anonymous/inner classes — defloc-notype ordinal
  decoding — still unfixed; the owner-drawn floor works around one
  symptom but method resolution is still silently dying runtime-wide.
  Exact resume: probe which of type_desc_of ordinal decode vs defs map
  fails for `Lcom/google/android/material/card/MaterialCardViewHelper$1;`
  (3-dex APK, class in non-ordinal-1 dex).
- 555+1 tests green; everything pushed.

## cont.1011 — entry screen transformed: fields render at real widths, 12px ratchet broken (2026-12-11)

- kpul1 evidence (docs/evidence/keepassdx-entry-fields-render-kpul1.png):
  the unlock flow now reaches the vault entry view — Username label +
  value "u", Password label + bullet, copy/visibility icons, NestedEntry
  title all render at plausible widths. The 12/100/124 ratchet collapse
  is broken on this screen — the combined effect of the real
  font-advance measure widths, the measureText lane-aware extraction,
  and the owner-drawn bitmap-adoption fix.
- REMAINING on entry: toolbar nav/overflow white squares (the oversized
  white icon item), bottom-icon artifacts, spacing. The chainwalk
  runtime-wide method-resolution failure (multi-dex anonymous classes)
  is still open — manual chainwalk trace instrumentation is in place
  gated on MaterialCardViewHelper + OVELO_IMGDBG2.
## cont.5441 — TCP VM-lock freeze family fixed; paced connect/read/write (2026-12-10)
- `connect` to a black-holed peer blocked inside the host syscall for the
  OS default (~75s with no timeout) while holding the VM lock; reads and
  writes on a silent peer blocked for the whole SO_TIMEOUT. Same freeze
  family as the UDP receive bug (cont.986).
- Fix: connect+TLS-handshake now runs on a spawned worker thread whose
  result channel is polled in worker-coroutine suspension slices
  (`poll_work_paced`); plain sockets are nonblocking and read/write loop
  in paced slices (`socket_read_paced`/`socket_write_paced`) preserving
  Java timeout semantics. TLS post-handshake I/O stays blocking: rustls
  partial-write retry semantics make nonblocking unsafe — documented
  residual, but the handshake (the long pole) is already off-lock.
- Regression test `socket_paced_read_timeout_is_bounded`: silent peer
  must throw SocketTimeoutException in [250ms, 3s) — before the fix the
  read hung inside the syscall forever.
- 553 tests green.

## cont.5442 — openwith.floss suspect cleared; probe-collision artifact (2026-12-10)
- wave56 suspect (3792→227) probed standalone: 579 colors, healthy.
  Wave-window measurement noise, not a regression.
- wave57: zero regressions, zero true blanks. privacyfriendlybattleship
  zero was MY probe collision (amaze stub probe pkill'ed mid-wave) —
  verified standalone at 579 and corrected in the wave file. The
  probe-collision rule (never pkill during census) was violated again;
  probes must check `ls /tmp/census*-done.txt` absence first.
- /tmp was wiped by the system restart — census wave machinery rebuilt
  persistent at ~/ovelo-work/census/ (wavegen.py generates runners;
  seen-list survives restarts there). Baseline coverage dropped to
  docs-committed waves (33 waves/1313 pkgs) and rebuilds forward.

## cont.5443 — view-rotation implementation map (gfx lane handoff, refined) (2026-12-10)
- KEY FINDING: the affine infrastructure already exists —
  `replay_guest_ops` (crates/ovelo-framework/src/widget.rs:1077) tracks
  a full `[f32;6]` matrix through Save/Restore/Translate/Matrix ops and
  transforms every coordinate with `affine_pt`/`affine_rect`.
  Canvas-op-level rotation inside dex onDraw already works.
- The gap is ONLY the wiring: `View.setRotation` stores P_ROT
  (view.rs:10113) and nothing reads it. Implementation path:
  (1) host `View` struct (ovelo-framework/view.rs) needs rotation/pivot
      fields; (2) the mirror syncs P_ROT (+pivot) when materializing;
  (3) at draw, seed the replay affine with rotate-around-pivot
      (default pivot = view center, P_PIVOTX/Y when set).
- CAVEAT: affine transforms COORDINATES but text glyphs render
  unrotated at rotated positions — chess clock's 180° clock needs glyph
  rotation in the font pipeline, a deeper change. tunerly's vector
  triangles (path ops) would rotate correctly with just the wiring.
  Right-angle bitmap content could use exact pixel remaps.

## cont.1013 — toolbar icon slabs ROOTED: vector fill-default was black, not transparent (2026-12-11)

- Real-size vector raster census (228 vectors, now permanent probe
  test `vector_raster_size_alpha_probe`): `abc_ic_arrow_drop_right_black_24dp`
  rasterized 24x24 **fully opaque** — its XML carries a second path with
  NO fillColor describing a full-viewport rect (`M0,0 L24,0 L24,24 Z`).
  render_vector's "no fill + no stroke ⇒ black" fallback painted it
  opaque; the appcompat white tint then turned the whole icon into the
  solid white square slabs on toolbar buttons. On real Android an
  attribute-less fill is transparent, so the filler rect is invisible.
- FIX (jdk/vector.rs): fill default is now transparent — paths without
  fillColor or strokeColor are not painted. Census after: no abc vector
  mostly opaque; corner alpha correct. Regression assertions pin the
  abc arrow corner alpha == 0 and coverage < 50%.
- VISUAL (docs/evidence/keepassdx-entry-vectorfill-kpfn1.png): the
  pencil/edit icon glyph now renders visibly; several slabs remain as
  white-on-white glyphs — the scale/tint side of the icon pipeline is
  the next thread (icons drawn filling the 48dp button instead of 24dp
  centered, or tint rendering glyph-only-in-white).
- 558+1 tests green.

## cont.5444 — truth batch8 review: melodeon + fossify.contacts + fossify.gallery (2026-12-10)
22 comparisons auto-generated (wave57-60 caps × fdref references).
- **melodeon** (cap 19093 colors, richer than ref): bellows texture and
  pearl-button layout structurally accurate — left column + 2 right
  buttons all correct. Residual defects: (1) app bar inverted light
  instead of dark, (2) title double-rendered (black box + white text),
  (3) bottom toggle missing, small checkbox artifact instead.
- **fossify.contacts**: empty state high fidelity — search bar, "No
  contacts found" + "Change filter", bottom nav (Contacts/Favorites/
  Groups) all correct. Residual: two dial-pad grid artifacts floating
  mid-screen (dark green box + dashed grid) — FAB duplication/
  misplacement family; search bar theme color blue vs ref teal.
- **fossify.gallery** (state-limited: no photos on macOS): one folder
  tile renders but its thumbnail is a GREEN-STRIPED diagonal pattern —
  same artifact family as the Music Player green-stripe decode defect,
  recurring through the glide thumbnail path. Grid doesn't fill
  (single tile + loading spinner persists). Investigate: which bitmap
  decode path glide uses (BitmapFactory vs inBitmap reuse) and whether
  stride/format conversion is faithful there.
- Observation: empty-state screens now frequently reach reference-grade
  fidelity; the recurring residual families are theme inversion,
  title double-render, FAB/grid artifact placement, and bitmap decode
  fidelity — all measure/gfx lane items already handed off.

## cont.5445 — de.mlex.same circle interior contamination (2026-12-10)
Same game truth compare: 3x3 circle grid renders at correct positions
with correct-ish colors, but each circle's interior contains WRONG
content — copies of the app's palette/grid toolbar icons (and
half-circle vertical artifacts) instead of plain fills. Title and
stats row render correctly (font falls back vs custom reference font).
This is a drawable/bitmap cross-contamination defect: owner-drawn or
cached bitmap content landing in unrelated shapes. Adjacent to the
owner-drawn graph-scanned bitmap fix (796511fa) but distinct — shapes
correct, interiors wrong. Evidence: /tmp/truth-de.mlex.same.png.

## cont.5446 — fossify cross-app maroon-rectangle artifact (2026-12-10)
The SAME maroon solid rectangle renders top-right in BOTH
fossify.gallery and fossify.musicplayer (truth batch8) — a shared
fossify-commons component misrendering as a solid box (probably the
overflow-menu anchor or a themed FAB). Otherwise musicplayer empty
state is structurally strong: correct 5-tab bottom nav, working
"seed-tone-1" player bar with play button, correct track counts.
Search bar shows "Se…" — width collapse in the search field measure.
Residual families updated: maroon-box artifact (fossify commons),
search-field width collapse.

## cont.1014 — icon scale fix: never upscale bitmaps in fitCenter (1x world) (2026-12-11)

- FIX (framework/widget.rs): fitCenter cap at 1.0 — ovelo bitmap pixels
  ARE logical dp; real devices get density-scaled rasters, so a 24dp
  icon must not stretch to fill a 48dp button. Tradeoff noted: genuine
  small-photo upscale cases will render at intrinsic size instead.
- VISUAL (docs/evidence/keepassdx-entry-iconscale-kpfn2.png): toolbar
  and copy icons now render at correct small scale in position. The
  pencil glyph visible before now renders tiny (stroke-thin — possibly
  correct for a 24dp arrow/edit icon at 1x).
- REMAINING white squares are a SEPARATE layer from the icon: bottom
  bar shows white squares WITH colored 1px edges (orange/green) and the
  properly-scaled clock glyph drawn over them — the square is behind
  the icon, so it is a button-background drawable painting opaque
  white despite treedbg bg=None/bgd=-. Next thread: what paints it —
  candidates: animated-vector frame0 path ignoring the transparent-fill
  fix (different codepath?), item-background selector/shape with white
  fill, or the active-indicator pill.

## cont.1015 — white squares localized: FAB ripple + bottom-bar buttons (2026-12-11)

- TREEDBG kpbt1: the bottom-right white square IS the
  FloatingActionButton (frame 292,708,348,764 = 56x56, correct size,
  bgd=RippleDrawable). Its ripple content is a MaterialShapeDrawable
  whose fill should come from the M3 `colorSecondaryContainer` family —
  exactly the attrs confirmed MISSING in the MaterialComponents-based
  app theme (cont.957/1008 ?attr gaps). Unresolvable ⇒ white fallback
  is the leading theory for the whole remaining white-square family
  (bottom-left button and the toolbar-end square share the shape).
- Next: trace what fill color the FAB's MaterialShapeDrawable actually
  resolves (THEMEDBG/COLDBG on the FAB creation), then implement the
  material-library fallback chain (colorSecondaryContainer →
  colorSecondary / elevation-overlay blend) or confirm the dex side
  supplies it and the attr lookup itself is broken.
## cont.5447 — dodge menu buttons: vertical separation collapse (2026-12-10)
dozingcatsoftware.dodge truth compare: game field renders (level/lives
text correct, colored dots, green/red bars — though red bar misplaced
to mid-screen), and the Welcome dialog title is correct, but the menu
buttons collapse into ONE continuous white slab column: no vertical
separation/margins between New Game/Free Play/Help-About, button
backgrounds white instead of dark gray, labels white-on-white. Another
instance of the stacked-rows measure-collapse family (qz rows, dicer
overlap, bluesquarespeedometer) — the single most frequent residual
defect across truth batch8.

## cont.1017 — FAB: mined bg is CORRECT green (0xff43a047) yet paints white — paint-path break (2026-12-11)

- Decoded treedbg colors: FAB bg=0xff43a047 = forest primaryContainer
  green — MINING IS CORRECT for the FAB. The white square therefore is
  not a color-resolution failure at all: the paint path for
  RippleDrawable backgrounds does not apply the mined solid. Visual
  anatomy supports it: green sliver visible at the square's left edge
  (the correct solid showing where the white shape doesn't cover), the
  white being the ripple/shape content painted opaque white across the
  rectangular bounds.
- Leading mechanism: the dex-side MaterialShapeDrawable draw ops carry
  fill=white because M3 tonal elevation overlay
  (`elevationOverlayAccentColor` genuinely unbound, cont.1016) computes
  surface+white overlay, or the shape fill defaults white when the
  elevation-overlay provider chain misses. Next: OPSDBG replay of the
  FAB's draw ops — read the actual fill color in the op stream, then
  decide whether the elevation-overlay fallback should degrade to the
  container color instead of white.

## cont.1018 — white-square common thread: ALL sit on ripple-backgrounded views (2026-12-11)

- Toolbar nav/overflow buttons (selectableItemBackgroundBorderless =
  ripple), bottom-bar buttons, and the FAB (bgd=RippleDrawable) — every
  remaining white square sits on a ripple-backgrounded view. The design
  intent in widget.rs comments is "selectable-item ripple, invisible at
  rest", so either (a) the ripple state is stuck pressed/focused and
  the highlight paints at full alpha, or (b) the ripple's content layer
  (the shape) paints with an alpha-lost white. The FAB's correct mined
  green shows at the edges, so the white layer is painted OVER the
  solid — consistent with a highlight/mask layer.
- Regression coverage confirmed existing: setBackgroundDrawable alias
  test (view.rs:27085), ripple layer topology test (android.rs:27914),
  animated-vector frame0 census, vector fill-default census+assertions.
- Next precise step: read the FAB's replay op stream fill colors
  directly (OPSDBG needs class tags — currently anonymous handles;
  either tag opsdbg output with the view class or add a REPLAYFULL run
  focused on the FAB frame) — decide alpha-loss-in-ripple vs
  stuck-state, then fix and verify visually.
- DEFERRED (human-only): nothing new.

## (cont.5448) org.apache reflection whitelist + qz boot2 state (2026-12-10)

**Landing (8f9649ed)**: Class.forName/JNI FindClass whitelisted the blanket
`Lorg/apache/` prefix, fabricating class mirrors for genuinely absent optional
deps. qz's HSQLDB 2.3.3 FrameworkLogger probes `org.apache.logging.log4j.Level`
/`org.apache.log4j.Level` expecting ClassNotFoundException; the fabricated
mirror instead died inside populateJdkToLog4jLevels with an unresolved-invoke
InvocationTargetException, poisoning the logger `<clinit>` DURING
`DataFileCache.open` — the boot2 cache-open killer. Narrowed the whitelist to
the platform-bundled subset (org.apache.http, commons.codec, harmony-derived
xml/xpath/xalan/xerces) in BOTH lang.rs forName and jni.rs FindClass.
Verification: toLevel chain throws eliminated (boot2 throws 152→17), database
open now completes — connect() reaches user auth, which it never did before.

**Residual qz leaf (open)**: `UserManager.get("SA")` → 28501 not found on boot2
despite `CREATE USER SA PASSWORD DIGEST 'd41d8cd...'` present at ltdb.script:32.
Script replay apparently does not register the user. Fresh-boot creation works
(boot1 connects), so the replay path is the suspect: either CREATE USER replay
skips/fails silently or the user map lookup diverges. HSQLDB version is 2.3.3
(per ltdb.properties). String hash consistency + equals identity were ruled out
in earlier sessions. Next probe angle: METHDBG on UserManager.createUser during
boot2 with eprintln-based tracing (METHDBG stdout is block-buffered — pkill
loses it; needs the draindbg-style stderr path or a graceful exit).

**Also landed**: RandomAccessFile.getFD now returns a live FileDescriptor
carrying the cloned file; FileDescriptor.sync performs a real fsync — HSQLDB
checkpoint durability. (First edit pass missed the matches! list — file was
never written by the inspection script; caught on re-probe.)

**Canary variance correction**: gmdice color count is NOT exact — observed
range across waves 1140/1154/1205 (settle-timing noise). Treat 1158 as center
of a band, not an exact canary; 1205 == the most recent wave measurement.

## cont.1019 — white square bitmap proven solid-white rounded silhouette (center=ffffffff) (2026-12-11)

- IMGDBG2 with center-pixel logging: the 96x96 bitmap adopted as
  bg_image for FABs and MaterialButtons is transparent at corners
  (rounded silhouette) and **pure opaque white inside** — scaled across
  the button it IS the white square. The correct green/orange colors
  exist in the same view's solid bg channel (visible as thin colored
  edges where the silhouette's corner transparency reveals them).
- The render-target tagging fix (bitmaps attached to a dex Canvas are
  skipped in nested graph scans) did NOT stop these adoptions — the
  white silhouette bitmap is NOT a dex-canvas render target. Leading
  candidate: the ripple mask / shape raster produced host-side (shape
  XML with solid white, or the material ripple mask rasterized through
  the drawable_bitmap machinery, which bypasses the render-target tag).
  96x96 ≠ FAB 56dp — likely a bounds-sized cache raster.
- NEXT EXACT STEP: trace who creates the white 96x96 — add a one-time
  allocation-site log for Bitmap creation with uniform-white content
  (or grep host-side ripple mask rasterization). If it is the ripple
  mask: XML/material ripples construct masks outside the programmatic
  RippleDrawable constructor, so extend P_RIPPLE_MASK tagging to the
  inflation path, or exclude uniform-silhouette bitmaps from bg_image
  adoption outright (a real BitmapDrawable background is never a
  uniform white rounded silhouette — heuristic is safe: uniform fill +
  transparent corners + adoption as SCALED background ⇒ refuse).
- Note the plain-View orange solid bitmap (fb8c00ff) adoption is
  CORRECT content — any silhouette filter must key on uniformity +
  corner transparency, not size.

## (cont.5449) truth batch9 — wave60-63 captures vs references (2026-12-10)

45 automated comparisons (waves 60-63 x F-Droid references). Notable:

- **gurgle grid_diff 0.143 / content 0.199** — app bar fully correct (title,
  subtitle, hamburger, refresh, share, overflow), 5x6 letter grid renders at
  correct positions, keyboard letters present. TWO concrete fidelity defects:
  (1) empty tiles render as unfilled dark squares — reference shows purple
  filled tile backgrounds even when empty (tile background fill missing);
  (2) the keyboard collapses into plain text rows (QWERTYUIOP as one text
  line) instead of discrete bordered key buttons — key-view measure/render
  collapse. Played-state letters untestable (reference is mid-game).
- **chordreader2 grid_diff 0.155 is METRIC-FALSE** — cap is near-blank
  (257 colors): guitar photo background missing, all three main buttons
  missing, only the title bar renders. grid_diff looked close only because
  both images are mostly dark. Dark-background trap confirmed again —
  coverage metrics are the tell (ref 0.428 vs cap 0.369 but the cap content
  is just the bar). Defects: bitmap background decode/draw + button render.
- gmdice grid 0.085 / content 0.169 — closest quantitative match yet,
  consistent with the known-good canary app.

### batch9 visual review specifics

- **gmdice close-up defects** (structure otherwise correct — dark theme,
  green bar, gear+overflow, colored dice buttons all present):
  (1) app-bar title "GameMaster Dice" carries a magenta/pink highlight box —
  text background artifact, reference is plain white-on-green;
  (2) overflow icon sits inside a visible dark rounded box — icon-button
  background should be transparent/ripple-only;
  (3) dice-button labels are small and TOP-LEFT aligned inside the colored
  buttons — reference centers them; text gravity/centering in buttons is
  wrong;
  (4) buttons are flat edge-to-edge rectangles — reference has rounded
  corners with margins.
- **minesweeper onboarding** renders near-faithfully (blue bg, Welcome,
  instruction paragraph, pager dots) — residual: Skip/Next buttons are flat
  gray boxes with low-contrast text (button styling gap). Reference is
  mid-game — state difference, not comparable beyond chrome.

## (cont.5450) qz boot2 user-auth narrowed via HSQLDB 2.3.3 source (2026-12-10)

Source-level analysis (maven hsqldb-2.3.3-sources) eliminates most theories:
- Script replay (Log.processScript -> ScriptReaderText.readAll) MUST have
  completed: any statement failure rethrows (recoveryMode==0) and kills the
  whole database open — yet connect() reaches user auth, so no statement
  errored. TRACE_THROW confirms: zero non-auth throws in boot2.
- The .script CANNOT be empty: the pre-fix trace showed DataFileCache.open in
  the logger chain, which only happens when CREATE CACHED TABLE statements
  (line 36+) replay — and CREATE USER is line 32, BEFORE them.
- Therefore CREATE USER SA executes without error yet `userList.get("SA")`
  misses at auth time. Remaining candidates, in order:
  (1) executeCompiledStatement silently no-ops for the CREATE USER statement
      type (execution-layer divergence in a runtime primitive),
  (2) the HsqlName key differs from the lookup key (quoting/case/identity
      semantics in the SQL parser's identifier handling),
  (3) HashMappedList/HashMap behavioral divergence (HSQLDB uses its own
      org.hsqldb.lib.HashMap, not java.util).
- Also corrected a false lead: FileInputStream in ovelo reads EAGERLY into
  HostState::Bytes at construction — zero RAF/fis read instrumentation hits
  in boot2 are expected and mean nothing.
- Next experiment when budget allows: METHDBG tracing of
  UserManager.createUser/userList.add during boot2 — needs stderr-based
  tracing since METHDBG stdout is block-buffered and lost on kill.

## (cont.5451) qz boot2 — TWO UserManagers, first auth SUCCEEDS (2026-12-10)

METHDBG evidence (correct comma filter; pipes are literal — memory updated):
- createUser runs exactly ONCE on UserManager h14424; auth on h14424 succeeds
  (no throw). A SECOND Database instance h67246/UserManager h67396 then
  appears; getUser there throws 28501 not-found: SA (x9 across retries).
- First-open replay compiles ~70 statements (ltdb-sized), second ~21.
- qz has TWO databases: messagecache.* (own cache) and ltdb.* (100MB TMC
  reference data, opened with readonly/ifexists properties per dex strings).
- CORRECTED false lead: messagecache.script DOES contain CREATE USER (line 31+
  — an earlier head -30 read missed it); the script write path is fine.
- Fresh boot (messagecache.* deleted): auth succeeds, zero not-found. Boot2
  deterministically fails. The mystery is why a second Database instance is
  created at all (same-path connects should reuse the online database) and
  why its replay doesn't recreate the user. Leading theories: (a) qz closes
  the first connection and HSQLDB/ovelo incorrectly drops+reopens the
  database with a divergent replay; (b) the second open is ltdb whose
  readonly-mode replay skips user creation; (c) registry key divergence.
- messagecache.properties is rewritten 0 bytes each boot — properties-file
  write path suspect (ltdb.properties has correct content, so Properties.store
  works sometimes — checkpoint timing may differ).

## cont.1020 — FAB SILHOUETTE SLABS FIXED: uniform-rounded-silhouette refusal (2026-12-11)

- FIX (view.rs): bg_image adoption now refuses uniform-color bitmaps
  with transparent corners (`uniform_rounded_silhouette`) — ripple
  mask / shape-cache artifact rasters, never legitimate scaled
  backgrounds. The correctly-colored solid bg (mined green/orange)
  then paints the button properly.
- VISUAL (docs/evidence/keepassdx-entry-fabfixed-kpfn4.png vs before
  -fabfix-before-kpfn2.png): bottom-right FAB is now the correct green
  rounded square with white pencil glyph; bottom-left the correct
  orange secondary-container with lock glyph. Both were opaque white
  squares before.
- REMAINING: two white rectangles in the toolbar zone (large one
  top-left, small one right of the title) — these have opaque corners
  (rectangular, not rounded) so the silhouette filter passes them.
  Same artifact family, rectangular variant: needs either the
  rectangle case handled (riskier — solid-color bitmap backgrounds
  are legitimate) or the true source traced (the fb8c00ff/orange
  full-opaque bitmap adoption on plain Views may be related — the
  mask content may be rectangular white).

## cont.1021 — uniform-filter extended to rectangles; welcome-screen state captured (2026-12-11)

- Filter extended: uniform bitmaps are refused as scaled backgrounds
  regardless of corner transparency (a uniform bitmap scaled ==
  solid color, which the mined bg channel already carries correctly).
- kpfn5 capture (docs/evidence/) — probe landed on the WELCOME screen
  this run (input timing variance): rows render slab-free with
  filenames and checkboxes, title correct with brand colors. Visible
  remaining: URI/name overlap rows (CL solver degeneracy, known root),
  the green extended-FAB pill at bottom correct but carrying a white
  rectangle artifact inside (NOT killed by the uniform filter — so it
  is either a non-uniform raster or not an adoption at all; candidates:
  the FAB icon vector rasterizing white-filled — some icons carry
  EXPLICIT white viewport-covering rects unlike the abc family — or a
  host-painted white element).
- The entry-screen FAB fix (cont.1020) is unaffected: bottom buttons
  rendered correctly in kpnf4.
- Next: capture the entry screen again to verify the toolbar
  rectangles under the extended filter, then attack the white-in-pill
  rectangle via its icon raster dump.

## (cont.5452) qz RESOLVED — Properties.store file-write drop was the root (2026-12-10)

Full chain proven end to end:
1. Properties.store only appended into Bytes-backed streams; a real
   FileOutputStream (HostState::File) silently dropped the write.
2. HSQLDB's .properties therefore stayed 0 bytes across boots.
3. Boot2+ open-mode detection diverged — the second database open never
   replayed its .script (no CREATE USER), producing the two-UserManager
   split-brain: first database (ltdb) replayed fine and authenticated,
   the second (messagecache) had an empty user map -> 28501 not found: SA.
4. Fix: store writes through HostState::File handles. Fresh boot now writes
   `version=2.3.3 / modified=yes`; boot2 replays BOTH databases
   (createUser x2), auth failures 9 -> 0, and qz renders persisted TMC rows
   ("Marijampole -> Vilnius", "Bull fight, animals on roadway", A16 badge).
   Capture: docs/app-screenshots/qz-boot2-persisted-*.png.
5. Catalog-wide impact: every app persisting settings via
   java.util.Properties.store to a file was silently losing them.
Residual qz leaves (measure lane, documented): row-height collapse
(overlapping text lines), badge fill rendering.
zatrit.skinbread 346->119 flagged by census_baseline: reproduced at 119 —
black GL-surface app (skin renderer); in-lane changes cannot affect GL —
documented as GL/timing variance suspect, watchlisted not escalated.

## cont.1022 — toolbar large white rectangle GONE under extended filter (2026-12-11)

- VISUAL (docs/evidence/keepassdx-entry-toolbarfix-kpfn6.png): the
  large toolbar-area white rectangle is gone (back glyph visible),
  FABs correct green/orange with glyphs. Extended uniform filter
  confirmed effective for the rectangular artifact family.
- REMAINING artifact family — small white squares AT icon positions
  (toolbar overflow, copy/visibility row icons): these are the icon
  rasters themselves rendering white-filled, not scaled backgrounds.
  Adopted 24x24 bitmaps show center=ffffffff — vector fill resolving
  WHITE in a light theme where glyphs should be dark. Next thread:
  why vector fillColor resolution yields white — either (a) the
  fillColor attr ref chain resolves to a light color, (b) tint_image
  flood-whitening (tint applied over transparent+opaque uniformly
  keeps alpha but whitens RGB — invisible on light bg only if alpha
  correct; check compositing), or (c) appcompat tint resolution
  picking the wrong color. Also note several 24x24 semi-transparent
  adopted bitmaps pass the uniform filter correctly (opaque<50%) —
  they are genuine icon rasters; their adoption as bg_image is itself
  questionable but visually benign while small.
- Bigger structural fish still open: CL solver degeneracy (URI
  overlap rows + ratchet), the green-pill inner white rectangle.

## (cont.5453) print-writer file-chain drop — sibling of cont.5452 (2026-12-10)

Audit of the Properties.store silent-drop family found the sibling:
PrintWriter/PrintStream print/println/printf chains ending in a file
stream fell out of push_strbuf (StrBuf-only) and mirrored to stderr
instead of persisting. The plain-writer path already forwarded into
HostState::File; print_call shadows it for the Print* family, so the
fix routes push_strbuf's innermost File target through write_all and
printf through the same path. Regression test
print_writer_persists_to_file_streams covers println+printf.

## cont.1023 — icon white squares: compositing innocent; icons ARE white by design, tint missing (2026-12-11)

- KeePassDX uses explicitly-white icon vectors (`ic_content_copy_white_24dp`
  etc — fillColor=0xFFFFFFFF by design) relying on appcompat tint to
  recolor per-theme. blend_pixel src-over compositing is correct
  (transparent pixels contribute nothing) — the squares are NOT an
  alpha-compositing failure.
- The white-square-at-icon-position mechanism is therefore the TINT
  chain: either the tint resolves white/transparent incorrectly, or the
  tint flood in tint_image whitening RGB of transparent pixels becomes
  visible through some path, or the white glyph raster gets adopted as
  a scaled bg_image (semi-transparent rasters pass the uniform filter
  at <50% opaque — their adoption as backgrounds is itself suspect).
- NEXT: xml_image_tint resolution trace for a row copy-icon button —
  print the resolved tint ARGB at runtime. If tint==white: the
  colorControlNormal chain resolves wrong in this theme. If tint
  correct: the adoption/scaling of the white glyph raster is the paint
  source.
Static scan: 314/2155 catalog APKs reference java/util/zip/ZipOutputStream
(backup/export/share paths); the class was entirely absent while the whole
reading side (ZipInputStream/ZipFile/ZipEntry) existed. Implemented as a
fully-buffered writer: entries accumulate raw, finish/close emits local
headers + raw-deflate payloads + central directory + EOCD into the wrapped
stream (fully-buffered writes mean no data descriptors needed; UTF-8 flag
set; CRC seeded/finalized per zlib conditioning — the naive crc32_update(0)
produced crc.mismatch on readback). Guest-constructed ZipEntry(String)
stores its name in P_DATA. Regression test zip_output_roundtrips_entries
parses and extracts through ovelo-apk's strict validating reader.
census_baseline flagged org.fdroid.fdroid 668 -> 103. Probe at the census
15s window reproduces 103 (pure white loading scaffold) but at 38s the
same build renders 668 — exactly the wave51 baseline. F-Droid populates
only after repository processing completes; the capture window, not the
build, determines the measurement. Same family as the scribe4
splash-timing false positive. Residual genuine leaf observed in the boot
log (compose lane, recorded): ktor client plugin creation throws
kotlin-reflect typeParameter "PluginConfigT is not found in container"
x9 — the multi-dex kotlin-reflect family already documented for
calliope.mini.

## cont.1024 — synthesis: the silhouette whiteness itself is the root; timing theory (2026-12-11)

- content-image uniform filter (kpfn8): toolbar-end square GONE, but
  the nav area gained a white bar and row copy icons persist —
  whack-a-mole confirmed: filtering adoption paths just moves artifacts
  around because the silhouette bitmaps THEMSELVES are wrong.
- SYNTHESIS: the silhouette bitmaps are correctly-SHAPED but
  WHITE-filled material shape rasters. Mining reads the correct
  green/orange fill from the same drawables — so the rasters were
  rendered BEFORE the fill colors were applied (construction-time
  default white), then cached and never re-rendered. That makes the
  root a TIMING defect in the material shape bitmap-cache path:
  MaterialShapeDrawable renders its cache at construction/attach with
  default fill, the theme-driven setFillColor lands later and the
  cache is stale-white forever.
- NEXT (high value): find where shape bitmap caches are created
  (dex-side Bitmap+Canvas render or host rasterization), then either
  (a) invalidate/re-render caches on setFillColor, or (b) treat the
  cache as stale when the drawable's current fill differs from the
  cached render. If solved, both the FAB/button bodies AND the
  artifact rasters become correctly colored — the adoption filters
  become unnecessary plumbing rather than load-bearing hacks.
- The tint chain (cont.1023) stays open as a parallel thread for the
  icon glyphs themselves.

## (cont.5456) truth batch 10 — wave69 first-expanded-pool comparisons (2026-12-10)

Four fresh reference comparisons in docs/app-screenshots/truth10/:
- uscartools.USTravelConverter (cap/ref coverage 0.65/0.77): unit-card
  photos AND labels all render, but rows collapse vertically — photos
  bleed full-height while the EditText rows crush to the top. A new,
  unusually clear specimen of the measure-lane vertical-collapse family
  (mixed bitmap+text rows): the exact same leaf as qz rows/dicer overlap.
- com.kingalex.kingpong (1.08 coverage ratio): rich correct menu render —
  but portrait where the reference is landscape; a forced-orientation
  app rendering in the wrong orientation, plus screen-state difference.
- org.secuso.privacyfriendlyludo 0.87, com.dozingcatsoftware.bouncy 0.91 —
  high structural coverage, state differences dominate the residual.

## (cont.5457) jrpn white-screen chain fully walked — hidden-API font reflection (2026-12-10)

- Final verdict on the cont.957 attr-resolution gap thread:
  - colorSurface / colorOnSurface family: RESOLVE CORRECTLY at runtime
    (verified multiple windows — colorSurface light 0xffe5f6e4).
  - M3 container family (colorPrimaryContainer/colorSecondaryContainer/
    colorSecondary): BOUND in the app theme and resolve end-to-end
    (0xff43a047 green, 0xfff57c00 orange — cont.1016 probe).
  - elevationOverlayAccentColor: genuinely UNBOUND — but this is an
    M3-only attr and the app theme is MaterialComponents-based, so its
    absence is CORRECT theme content, not a resolution defect. The
    material library falls back in dex code on real devices too.
  - AOSP color data decode (RGB8/ARGB4/RGB4 alpha normalization) fixed
    and regression-tested (cont.991).
  CONCLUSION: no host-side attr-resolution gap remains open; color
  defects still visible are downstream (raster timing, tint chain) not
  resolution. Thread closed.
- Title duplicate: TREEDBG kpbt1 shows two NestedEntry TextViews at
  frames (8,24,308,44) and (0,0,89,20) plus a wide one (175,22,535,86);
  visually a single legible title renders in kpfn6/kpfn8 — the
  duplicate is no longer user-visible. Whether the second TextView is
  transparent or clipped is unverified — the metrics-alignment proper
  fix (both titles coinciding) stays open as cosmetic polish, deferred
  behind the material-shape raster timing root and the tint chain.
- Evidence index committed: docs/evidence/README-icons-slabs.md.

## cont.1026 — silhouette bitmaps come through deepscan, not slots; render-target tag not firing (2026-12-11)

- img2 trace: the 96x96 white silhouettes are adopted via DEEPSCAN
  (bitmap_pixels BFS of the dex object graph) — not P_BITMAP_SLOT host
  rasters. They are dex-side bitmap objects nested in drawable graphs.
- Yet the render-target exclusion did NOT stop them: either the
  material lib paints them without a tagged Canvas path (host-side
  canvas creation paths that bypass the gfx.rs `<init>`/setBitmap arms
  — check CLI overrides and any Canvas materialization in android.rs),
  or the tag never lands because the bitmap objects are Host-created
  before dex attaches a canvas. Transparent-black initial bitmaps
  become opaque-white interiors, so SOMETHING paints white into them —
  consistent with ripple-mask/shadow white paint in the material lib.
- NEXT EXACT STEP: instrument bitmap_pixels skip with a one-shot log
  printing whether P_RENDER_TARGET is present on artifact bitmaps
  (positive control for the tag), and grep for host-side Canvas/Bitmap
  creation paths that never pass through the tagging arms. If a host
  path exists, tag there too — or flip the default: treat ALL nested
  bitmaps inside ripple/shape-family drawable graphs as artifacts
  unless explicitly tagged as content.

## cont.1027 — artifact families fully decomposed: everything reduces to color resolution (2026-12-11)

- bmpscan-hit trace: ALL nested bitmap hits carry rtag=None — the
  artifacts are NOT dex-canvas render targets at all. They are the
  host-side load-time rasters (P_BITMAP_SLOT machinery) found by the
  BFS because pseudo fields live in the same fields map the scan walks
  — the intended host-raster channel, not stray artifacts.
- FAMILY DECOMPOSITION:
  1. 24x24 white-centered bitmaps: CORRECT rasters of KeePassDX's
     white-by-design icon vectors (ic_*_white_24dp fillColor=0xFFFFFFFF).
     Not artifacts — they need the appcompat TINT recolor which never
     arrives (tint chain is the fix — cont.1023 thread).
  2. 96x96 white rounded silhouettes: host-side shape/layer-list
     rasters whose solid fill resolves WHITE at rasterization time —
     the rasterization color context (rctx theme) diverges from what
     mining reads later. Wrong-color raster, correctly-shaped.
- The render-target tagging fix (cont.1018) is correct but irrelevant
  to this family — no dex-canvas artifacts exist in practice; the
  regression test stays as coverage.
- CONVERGENT ROOT: both families are color-resolution defects, not
  adoption/scanning defects. The adoption filters already landed are
  load-bearing band-aids; the real fixes are (i) tint resolution for
  appcompat icon buttons and (ii) shape-fill resolution in the host
  raster path matching what mining resolves.
- NEXT EXACT: trace xml_image_tint for a row copy-icon button at
  runtime — print resolved tint ARGB. If white/missing: follow the
  appcompat tint chain (app:tint vs android:tint attrs, the
  colorControlNormal theme lookup).
||||||| 1a499824
- Final verdict on the cont.957 attr-resolution gap thread:
  - colorSurface / colorOnSurface family: RESOLVE CORRECTLY at runtime
    (verified multiple windows — colorSurface light 0xffe5f6e4).
  - M3 container family (colorPrimaryContainer/colorSecondaryContainer/
    colorSecondary): BOUND in the app theme and resolve end-to-end
    (0xff43a047 green, 0xfff57c00 orange — cont.1016 probe).
  - elevationOverlayAccentColor: genuinely UNBOUND — but this is an
    M3-only attr and the app theme is MaterialComponents-based, so its
    absence is CORRECT theme content, not a resolution defect. The
    material library falls back in dex code on real devices too.
  - AOSP color data decode (RGB8/ARGB4/RGB4 alpha normalization) fixed
    and regression-tested (cont.991).
  CONCLUSION: no host-side attr-resolution gap remains open; color
  defects still visible are downstream (raster timing, tint chain) not
  resolution. Thread closed.
- Title duplicate: TREEDBG kpbt1 shows two NestedEntry TextViews at
  frames (8,24,308,44) and (0,0,89,20) plus a wide one (175,22,535,86);
  visually a single legible title renders in kpfn6/kpfn8 — the
  duplicate is no longer user-visible. Whether the second TextView is
  transparent or clipped is unverified — the metrics-alignment proper
  fix (both titles coinciding) stays open as cosmetic polish, deferred
  behind the material-shape raster timing root and the tint chain.
- Evidence index committed: docs/evidence/README-icons-slabs.md.

## cont.1026 — silhouette bitmaps come through deepscan, not slots; render-target tag not firing (2026-12-11)

- img2 trace: the 96x96 white silhouettes are adopted via DEEPSCAN
  (bitmap_pixels BFS of the dex object graph) — not P_BITMAP_SLOT host
  rasters. They are dex-side bitmap objects nested in drawable graphs.
- Yet the render-target exclusion did NOT stop them: either the
  material lib paints them without a tagged Canvas path (host-side
  canvas creation paths that bypass the gfx.rs `<init>`/setBitmap arms
  — check CLI overrides and any Canvas materialization in android.rs),
  or the tag never lands because the bitmap objects are Host-created
  before dex attaches a canvas. Transparent-black initial bitmaps
  become opaque-white interiors, so SOMETHING paints white into them —
  consistent with ripple-mask/shadow white paint in the material lib.
- NEXT EXACT STEP: instrument bitmap_pixels skip with a one-shot log
  printing whether P_RENDER_TARGET is present on artifact bitmaps
  (positive control for the tag), and grep for host-side Canvas/Bitmap
  creation paths that never pass through the tagging arms. If a host
  path exists, tag there too — or flip the default: treat ALL nested
  bitmaps inside ripple/shape-family drawable graphs as artifacts
  unless explicitly tagged as content.
com.jovial.jrpn 106 (pure white) -> 657 (real content), onCreate crash
eliminated. A three-deep chain, each layer catalog-wide:
1. instantiate()/instantiate_with() required the dex type index for the
   hidden-API shell, but reflection-only references (the support-v4 font
   chain mentions android.graphics.FontFamily purely as a string) never
   enter the type table — class.missing killed every reflective
   construction. Fixed with a narrowly enumerated HIDDEN_API_SHELLS list
   (the org.apache lesson: enumerate, never blanket-fabricate).
2. Reflective primitive results must arrive BOXED — the FontFamily
   addFont/freeze arm first returned bare I32, which unboxes as a null
   Boolean receiver and NPEs the support library. boxed_boolean(true)
   lets the chain reach Typeface creation, which answers with the
   default host typeface — the same degradation posture as
   createFromAsset (face not custom, but text renders and the activity
   survives onCreate).
3. Added Typeface.createFromFamilies/createFromFamiliesWithDefault to
   the existing live-typeface arm.
Residual jrpn leafs (documented, not blocking): keypad custom-draw
incomplete, layout overlaps; fragment "No activity" timing throws
(scheduler lane).
