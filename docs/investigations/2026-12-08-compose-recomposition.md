# Compose recomposition investigation — 2026-12-08

This note preserves the post-cleanup Compose recomposition evidence chain that
parallel lanes appended to the immutable archive before the documentation
contract was enforced. This investigation is ACTIVE — when the leaf closes,
summarize the outcome in `docs/investigating.md` and stop extending this file.

## Current state (cont.574)

Zero frame-callback posts occur after boot in the typing window; writes to
state are observed but recomposition NEVER executes. The Recomposer runner
runs, yet nothing ever marks recompose pending. Evidence chain and the
snapshot-observer machinery inventory are in the raw entries below.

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
