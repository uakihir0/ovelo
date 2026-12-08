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
  verified, entry geometry is fixed, row height is stable at 56px in the kp596
  evidence series, the dark cross-activity overlay is fixed, and the kp201
  long-probe freeze is fixed by the TLS-heal fallback. The top active leaf is
  now dex-internal: `populateEntryFieldView` verifiably receives the correct
  values (username `u`) and the entry EditTexts ARE materialized host widgets,
  yet only empty-string `setText` calls fire. The source read found the
  smoking-gun structure: `populateEntryFieldView` wraps everything in a silent
  `catch(e: Exception)` swallow, so a failing unchecked cast or value-setter
  step dies invisibly. Next step: grep entry-state probe logs for `Unable to
  populate entry field view` and use the exception/stack to isolate the exact
  failing step. Other open leaves: unlock-card collapse,
  missing TextInputLayout box-outline rendering, deterministic white-bar
  artifacts, and FAB activation failure with hit-test versus click dispatch
  still unresolved; edit/save remains unverified. The BC F2m spin item is
  closed for the vault path. Detailed post-cleanup notes are in
  [`docs/investigations/2026-12-08-keepassdx-probe-state.md`](investigations/2026-12-08-keepassdx-probe-state.md).
- **Compose/coroutine state progression**: several scheduler and dispatch root
  causes are fixed, but Tasks.org/K-9-style composition and navigation flows can
  still stall around suspension, recomposition, or state delivery. Do not treat
  one visual boot as proof either way.
- **Voice Recorder/selection gates**: failures have been root-confirmed as
  boot-time composition/layout collapse variance in at least some runs. Retry
  before attributing a failure to an unrelated product-code change.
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
  cheap census batch.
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
||||||| b585feed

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
