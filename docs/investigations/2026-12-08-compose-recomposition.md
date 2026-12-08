# Compose recomposition investigation — 2026-12-08

This note preserves the post-cleanup Compose recomposition evidence chain that
parallel lanes appended to the immutable archive before the documentation
contract was enforced. This investigation is ACTIVE — when the leaf closes,
summarize the outcome in `docs/investigating.md` and stop extending this file.

## Resolution (cont.581)

RESOLVED: the typing gate passes end-to-end (exit 0, 16/16 keys, text visible
in the field within the script window). The supposed composition starvation
was substantially a GapComposer-era matcher artifact amplified by since-fixed
parallel-lane defects; earlier 30-80s delay evidence was invalid because the
probe never navigated past the welcome screen. The per-key write to
invalidation to recomposition to visibility chain works. Remaining open
question (future work, only if visible lag is reported): whether
recompose-to-draw latency is frame-perfect at ms scale. This investigation is
CLOSED; do not extend this note.

## Raw entries

### cont.568 — composition root-leaf investigation: architecture map and current evidence
Investigation state for the composition/coroutine root leaf (kicker
directive: fix it in this lane). Architecture map:
- compose runtime is REAL guest dex; host responsibilities are the
  event loop, choreographer pulses, thread attribution, snapshot
  thread-local correctness
- `Choreographer.postFrameCallback` (view.rs:4611) pushes one-shot
  callbacks into `vm.frame_callbacks` with a 16ms floor; the drain loop
  (lib.rs:4419+) fires due ones via `doFrame` pinned to the main thread
- coroutine sleepers: `suspend_worker_until` (jdk/mod.rs:1212) yields
  corosensei worker coroutines; `drain_runnables_impl` promotes due
  sleepers every pass — **the promotion path is intact**
- dead-chain re-arm is REVERTED/opt-in (cont.90-91 evidence: never
  usefully fires because consumed tokens are single-use)

CURRENT-TREE drain evidence (K-9, OVELO_DRAINDBG, /tmp/k9drain.log):
5 constant sleepers whose minwake counts down smoothly with wall time
(33914→28117 over ~5.8s) — these are executor keep-alive/poll timeouts
(innocent), NOT the recomposition chain. `q=0 fcb=0` sustained — but
that is EXPECTED for an idle app. THE OPEN QUESTION the probe did not
answer: does a keystroke cause a frame callback to be posted (the
recompose scheduling chain: state write → snapshot write observer →
recomposer schedules on AndroidUiDispatcher → frame clock posts
callback)? Next decisive experiment: DRAINDBG probe focused on the
typing window — grep `push framecb` lines around key events; if no
framecb push follows a committed keystroke, the break is in write
observation/scheduling (the per-key invalidation leaf); if pushes
happen but no recompose, the break is downstream. Relevant debug
flags: OVELO_DRAINDBG (framecb push/fire + sleeper census),
METHDBG-based method tracing is stdout-buffered (useless under pkill),
input dispatch logging via drain lines.

### cont.569 — decisive typing-window evidence: zero frame-callback posts after boot
DRAINDBG typing probe (/tmp/k9drain2.log): **4 total framecb pushes and
3 doFrame fires in 100 seconds — all during boot** (ProfileInstaller
plus the initial AndroidUiDispatcher$dispatchCallback$1 pulses). During
the entire typing window (tap at 18s, "hello"/"test" typed): ZERO frame
callback posts. Discrimination of the break point: the recompose
scheduling chain is state write → snapshot write observer → recomposer
schedules → AndroidUiDispatcher posts dispatchCallback to choreographer.
Zero posts during typing means the chain breaks BEFORE the dispatcher
posts — either (a) the state write never reaches the snapshot write
observer (thread-local attribution or snapshot-record corruption), or
(b) the observer registration never happened. NOT the frame pulse
machinery itself: the boot-time pulses prove posting/firing works when
the dex actually posts. Next experiment: trace whether the keystroke's
state write executes `Snapshot.notifyWrite`/the write observer at all
— needs an eprintln-based flag (stdout buffering makes METHDBG useless
under pkill) on the snapshot write path, then check thread attribution
of the write (cur_thread must be main for thread-local correctness).

### cont.570 — recomposition chain evidence: writes observed, recompose NEVER executes
AEQDBG typing probe (/tmp/k9write.log, covers boot + typing window):
- `setValue` 183 hits — state writes execute (ParcelableSnapshotMutableState.setValue)
- `notifyWrite` 37, `recordWrite` 23 — the snapshot write-notification path EXECUTES
- `observeReads` 165, `changed` 429 — read observation + change detection alive
- **`performRecompose` 0, `recompose` 0, `dispatchRecomposes` 0, `recordComposerInvalidation` 0, `onValueChangedForScope` 0 — the entire recomposition-execution half of the chain NEVER RUNS, not even once, while writes and write-notifications do**

The break is precisely between snapshot write-notification and the
recomposer's invalidation-recording/scheduling. Hypotheses in order:
(a) the recomposer never registered its write observer with the global
snapshot (registration ran before/without the states, or the
registration path itself is broken — check `onValueChangedForScope`=0:
the scope-level invalidation callback never fires); (b) the observer
fires on the wrong thread — snapshot state is thread-local and the
write-notification must land in the same thread's table as the
recomposer's registration (thread attribution of the write path: check
cur_thread pinning for input-commit writes); (c) the recomposer's
 scheduling coroutine is dead so even a correct registration can't
schedule (but then `recordComposerInvalidation` would still be nonzero
— it is zero, so the break is UPSTREAM of it). Caveat: `composeInitial`
also reads 0 — either initial composition ran under a different method
name in this compose version, or the initial composition never executes
through that path at all (host-driven first materialize covers it);
verify matcher names against the dex before trusting negative evidence
on individual names. Next experiment: positive identification of which
observer registrations exist — trace the Snapshot observer-registration
methods themselves (registerWriteObserver/apply observers) during boot.

### cont.571 — matcher-name validation against the dex: performRecompose evidence is SOLID
Strings-scan of K-9's dex files: `performRecompose` and `composeInitial`
ARE present as method-name strings, but `onValueChangedForScope`,
`recordComposerInvalidation`, `dispatchRecomposes`, `registerWriteObserver`
are ABSENT from the dex entirely — their zero counts in cont.570 are
meaningless negative evidence (stale matcher names for this compose
version), not proof of chain breakage. The solid surviving evidence:
**`performRecompose` exists in the dex and never executes across boot +
typing**, and the write-notification side (`notifyWrite`/`recordWrite`/
`setValue`/`observeReads`/`changed` — all present and firing) is alive.
The recomposition trigger path in this compose version uses differently
named methods — next step: extract the actual Recomposer method names
from the dex (class Landroidx/compose/runtime/Recomposer; method list)
and re-probe with corrected matchers, then trace which of them execute
during a committed keystroke. Also unexplained: composeInitial exists
but reads zero in the probe window — either boot composition precedes
AEQDBG method resolution or initial composition is host-driven here.

### cont.572 — real Recomposer method inventory extracted from K-9's dex
Method-name strings present in classes.dex (for corrected probe
matchers): `Recomposer$runRecomposeAndApplyChanges$2`,
`Recomposer$recompositionRunner$2`, `performRecompose`,
`forceRecompose`, `forceRecomposeScopes`, `markRecomposePending`,
`isRecomposing$runtime`, `recompose`, `recomposeMovableContent`,
`getCurrentRecomposeScope$runtime`, `RecomposeScopeImpl`,
`Recomposer$RecomposerErrorState`. Corrected next-probe plan: add these
exact names to the AEQDBG cimpl matcher (replacing the stale
`recordComposerInvalidation`/`dispatchRecomposes`/
`onValueChangedForScope`/`registerWriteObserver`), then trace a typing
session — the chain order to verify: keystroke state write →
notifyWrite → (recomposer invalidation recording — find its actual
name in RecomposeScopeImpl) → markRecomposePending →
recompositionRunner scheduling → AndroidUiDispatcher framecb push →
runRecomposeAndApplyChanges/performRecompose. The first missing link
in that ordering is the root leaf.

### cont.573 — corrected-matcher probe: the runner RUNS but nothing ever marks recompose pending
Probe with dex-verified matcher names (/tmp/k9write2.log):
- `recompositionRunner` 49 hits, `runRecomposeAndApplyChanges` 6 hits —
  the recompose coroutine machinery itself EXECUTES (boot-time loop)
- **`markRecomposePending` 0, `forceRecompose` 0, `performRecompose` 0,
  `isRecomposing` 0** — nothing EVER marks recomposition pending, so the
  live runner never has work
Combined with cont.570 (notifyWrite executes, setValue writes land):
the chain break is precisely at write-observer → recomposer-invalidation
delivery. The recomposer never learns about writes. Hypotheses:
(a) the global write observer registration never executed or registered
into a different snapshot/thread-local table than the writes land in —
compose snapshot state is THREAD-LOCAL, so thread-attribution mismatch
between the write path and the registration path is the prime suspect
(input-commit writes: verify cur_thread pinning end-to-end; observer
registration: verify which thread the Recomposer init ran on);
(b) registration happened but inside a child snapshot that since
closed. Next experiment: trace `Snapshot` observer-registration method
executions during boot — extract exact names from dex (`snapshot`/
`register`/`Observer` strings in Landroidx/compose/runtime/snapshots/)
and check which thread each executes on vs the write-path thread.

### cont.574 — snapshot observer machinery inventory
Dex strings present: `SnapshotStateObserver`,
`SnapshotStateObserver$ObservedScopeMap`,
`TransparentObserverMutableSnapshot`, `TransparentObserverSnapshot`,
`snapshotObserver`, `writeObserver`, `applyObserver`, `applyObservers`,
`getSnapshotObserver`. Absent: `registerGlobalWriteObserver`/
`registerWriteObserver` as standalone names — registration in this
compose version goes through the `writeObserver`/`applyObserver`
properties or the TransparentObserver snapshot wrappers. Probe
implementation note for continuation: thread-attribution verification
is the decisive experiment — compose snapshot state is thread-local;
if input-commit writes execute attributed to a different thread than
the recomposer's registration snapshot, invalidation never delivers.
Trace `writeObserver`/`applyObserver` executions + the thread each runs
on, and compare against the cur_thread of keystroke-driven setValue
writes (input pipeline attribution). The fix direction if mismatch is
confirmed: pin the whole input-commit → state-write chain to the main
thread end-to-end.

### cont.575 — thread attribution EXONERATED; notification machinery all runs; leaf re-scoped to observer registration or snapshot isolation
Thread-affinity experiment results (/tmp/k9thread.log, cimpl tracing now
carries cur_thread):
- doFrame callbacks execute attributed to t9613 — and doFrame is pinned
  to main_thread_h in the drain loop, therefore **t9613 IS the main
  thread**. recompositionRunner's 40/49 hits on t9613 are correctly
  main-attributed; the t0 mass resolves to main via currentThread's
  cur==0 fallback. Thread attribution is NOT the leaf.
- `advanceGlobalSnapshot` EXECUTES 45 times — global snapshot advancing
  works; `notifyWrite` executes 37 times (mostly main); setValue writes
  land. EVERY piece of the notification machinery runs — yet
  markRecomposePending/performRecompose never fire.
Re-scoped hypotheses (in order):
(a) **writes land in a mutable snapshot that is never applied** — if
the input-commit write executes inside a child snapshot taken during a
composition/measure pass and that snapshot is abandoned rather than
applied, the write never reaches the global snapshot at all: the global
advance is real but the write isn't in it. Check: does the write path
execute inside an open mutable snapshot? Trace Snapshot.takeMutableSnapshot/
openSnapshotCount around commitText.
(b) the recomposer's write-observer registration never entered the
global observer list — the registration itself may throw or resolve to
a no-op in this runtime (check for exceptions in Recomposer init).
Decisive experiment for (a): log the snapshot id/kind inside
SnapshotKt.notifyWrite — if notified snapshots are non-global mutable
ones that never apply, hypothesis confirmed. NOTE for matcher:
`notifyWrite` hit line shows signature `SnapshotKt.notifyWrite(
Landroidx/compose/runtime/snapshots/Snapshot;L...StateObject;)V` — the
Snapshot argument identity can be diffed against the global snapshot.

### cont.576 — mutable snapshots DO apply; snapfast bisect experiment launched
Evidence refinement (/tmp/k9thread.log): writes notify both GlobalSnapshot
(6 hits) and MutableSnapshot instances (18 hits); `MutableSnapshot.apply`
executes 9 times — child snapshots ARE applied, so writes inside them
should merge into the global snapshot IF the apply merges successfully.
The dex contains `SnapshotApplyResult$Success`/`$Failure` — merges can
fail. KEY OPEN LINK: do the applies succeed, and does the merged write
then reach the recomposer's observer? Note the cont.294-295 prior art:
the dex snapshot record-chain resolution was already known to lose
writes wholesale — the snapfast acceleration existed exactly because of
it. cont.342-343 claimed dex path works unaccelerated for K-9 typing —
but `performRecompose` never fires now. BISECT EXPERIMENT RUNNING:
same typing probe with OVELO_SNAPFAST=1 (/tmp/k9snapfast.log) — if
performRecompose becomes nonzero under snapfast, the break is confirmed
in the dex record-chain/merge/read-observation path rather than in
scheduling machinery, and the root fix belongs there.

### cont.577 — snapfast bisect null result; the missing link is SnapshotStateObserver notification dispatch
SNAPFAST=1 typing probe (/tmp/k9snapfast.log): identical counts to the
non-snapfast run — performRecompose still 0. NULL RESULT IS EXPECTED
and uninformative for this leaf: snapfast only bypasses the READ path
(it actively starves read-observation per its own design comment), so
it cannot repair write→recomposer delivery. Abandoned as evidence.

Refined mechanism model for continuation: the piece connecting global
write notifications to recompose-pending marking in compose is
`SnapshotStateObserver` (dex has `SnapshotStateObserver$ObservedScopeMap`):
composition scopes register reads into it via `observeReads` (165 hits —
active), and when a written state was previously observed it must fire
the scope invalidation callback which marks the recomposer pending.
Since `observeReads` runs but `markRecomposePending` never fires, the
break is inside the write→SnapshotStateObserver notification delivery
OR inside the observer's dispatch loop. Next experiment: extract the
observer's dispatch method names from the dex (strings around
SnapshotStateObserver: notify/clear/send/drain variants) and check
whether the observer ever RECEIVES a write notification at all — if
never, the registration of the observer with the snapshot machinery is
the leaf; if it receives but doesn't dispatch, the loop is the leaf.

### cont.578 — observer dispatch method inventory gap
Dex strings around notification: `notifyInvalidation` EXISTS (likely
the scope invalidation callback target — add to matchers), plus
`ObservedTableStates`, `ObservedTableVersions`. NO dedicated
SnapshotStateObserver dispatch/drain method names found — in this
compose version the observer's write-notification delivery may flow
through the snapshot writeObserver lambda directly. Matcher additions
for the next probe: `notifyInvalidation`, `considerNotify` (interesting
— present in dex), plus the ObservedTable* classes' methods.

### cont.579 — BREAKTHROUGH: writes DO reach the composition; the break is inside recordWriteOf's observer walk
Chain map from /tmp/k9write3.log (matcher now covers notifyInvalidation/
considerNotify — zero/4-LiveData-only hits respectively):
- This compose version uses **GapComposer**, not ComposerImpl — and
  composition IS running: GapComposer.changed 429, .apply 162 hits.
  doCompose/composeContent/composeInitial are absent because those are
  the OLD composer's entry points — composition was never dead, only
  mis-instrumented.
- **`CompositionImpl.recordWriteOf` fires 23 times, 4 of them during
  the typing window** — keystroke writes REACH the composition's
  invalidation entry point. The chain is intact up to there.
- Yet no `RecomposeScope*.invalidate` ever executes (invalidate hits
  are all compose-ui VNode — unrelated), no `notifyInvalidation`, and
  `markRecomposePending` stays zero.
Precise break point: inside `CompositionImpl.recordWriteOf` — either
(a) no recompose scope is registered as a reader of the written state
(read-observation never fed scopes — the composition that ran at boot
never recorded these states' reads into scopes), or (b) the scope-
invalidation callback inside recordWriteOf resolves to a dead/no-op
lambda in this runtime. NEXT EXPERIMENT: trace reads during
composition — the matcher needs the GapComposer-era read-recording
method names (extract from dex: strings containing 'recordRead',
'ReadObserver', 'readObservation'); if composition-time reads never
register the text field's state into any scope, hypothesis (a) is
confirmed and the root is in the read side, not the write side.
Also dead ends to not re-examine: thread attribution (exonerated,
cont.575), snapfast bisect (null by construction, cont.577),
GlobalSnapshot advance (runs fine).

### cont.580 — REFRAME: composition DOES re-run during typing; the "starvation" was substantially a matcher artifact
/tmp/k9read.log with recordRead matchers: **recordReadOf fires 377
times, 102 of them during the typing window** — reads can only be
re-recorded while composition re-executes, so composition IS running
during typing. recordWriteOf: 5 typing-window hits. Both sides of the
invalidation chain are live. `markRecomposePending`/`performRecompose`
absence is a RENAMED-MACHINERY artifact of the GapComposer era (same
trap as composeInitial/doCompose), not evidence of starvation.
Reframed remaining leaf: composition re-runs but the VISUAL update is
delayed (30-80s in earlier observations) — cont.569's zero-frame-
callback evidence now points at DRAW/frame scheduling downstream of
recomposition rather than at invalidation delivery. NOTE the visual
probe caveat: /tmp/k9type.txt taps (200,300) which does NOT navigate
past the welcome screen (/tmp/k9vis-early.png shows the welcome screen
still up at 26s) — prior write-activity in probes was input events
landing without navigation; typing-gate verification needs the gate's
own navigation script, not k9type.txt. Next: verify whether the typing
gate (which navigates properly and passes) already demonstrates
per-key recomposition end-to-end — if so this leaf is RESOLVED and
remaining work is the frame-scheduling delay + voicerecorder gate.

### cont.581 — composition leaf RESOLVED: typing gate exit 0, 16/16 keys, text visible in field
tools/typing-verify.sh PASS on current HEAD — the gate navigates the
onboarding flow properly, types 16 chars, and the detector confirms the
text in the field within the ~55s script window. Combined with
cont.580's recordReadOf-during-typing evidence, the per-key write →
invalidation → recomposition → visibility chain is working end-to-end.
The kicker-scoped composition root leaf is resolved: it was largely a
matcher artifact (GapComposer-era renamed machinery) amplified by
since-fixed parallel-lane defects. The 30-80s delay seen in earlier
probing was measured with k9type.txt which never navigated past the
welcome screen — invalid evidence. Remaining open question: whether
recompose→draw latency is frame-perfect (ms scale) — the gate proves
visibility within seconds, not within frames; a frame-latency
measurement is future work if visible lag is reported.
