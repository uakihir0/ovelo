# Investigating app behavior in ovelo

Hard-won methodology notes for debugging why an app renders wrong or
stalls. Read this before adding new instrumentation — most probes
already exist.

## The obfuscation wall (read first)

Release APKs are R8-obfuscated: app/library method names are mangled
(`Lbf1;->b0`, `Lbk;->i`), classes may be repackaged to short names
(`Luh2;`, `Landroidx/fragment/app/a;`). Only methods that override
framework/library entry points keep their names (`onCreate`,
`onViewCreated`, ...). Consequences:

- **Negative evidence from name-based tracing is invalid** for
  obfuscated code. `OVELO_MTRACE=putArgs` printing nothing proves
  nothing — the method is probably renamed. Positive hits on
  preserved names (lifecycle overrides) ARE meaningful.
- To trace obfuscated methods, first disassemble and find the mangled
  name, then trace that exact string.
- `androidx` classes inside the APK are obfuscated too — census/trace
  filters for `androidx/fragment/app/FragmentManagerImpl` miss the
  real objects living under names like `androidx/fragment/app/a`.

## Disassembly first

`cargo run -p ovelo-dex --example disasmq -- <dex> <class-filter> <method-filter>`
prints the bytecode of matching methods with resolved refs. Index
collisions in obfuscated dexes can mislabel refs — cross-check against
string constants and call order. Other examples: `listmethods`,
`findcallers`, `findwriters`, `inspect`, `classchain`.

## Debug flags by question

Runtime flags are env vars (`OVELO_X=1` unless noted):

- **Does method X ever execute?** `OVELO_MTRACE=<substring>` — one
  line per invoke whose target class descriptor contains the substring.
- **What does the transaction/manager machinery do?** `OVELO_FRAGDBG` —
  fragment transaction interception, attach attempts, lifecycle
  dispatch, per-op argument lists.
- **Does the view tree build and attach?** `OVELO_VIEWDBG` — addView/
  attach events with handles and classes, node dumps with
  kids/frames/visibility.
- **Is an exception escaping?** `OVELO_TRACE_THROW=1`, optionally
  filtered with `OVELO_THROWFILT=a,b`. Note caught exceptions are
  printed too — appcompat/kotlin probe reflections
  (makeOptionalFitsSystemWindows, ReflectionFactoryImpl) are benign.
- **Is the coroutine scheduler starving?** `OVELO_DRAINDBG` —
  enqueue/park/unpark/wake decisions. `OVELO_STEPDBG` — per-slice
  step counts: flat total_steps means clean parking, growth means spin.
- **What lives in the heap?** `OVELO_HEAPCENSUS=1` with
  `OVELO_HEAPFILTER=csv,substrings` — live object counts per class
  every 200 drains.
- **Is a field write landing?** `OVELO_TRACE_FIELD`. **JNI string
  traffic?** `OVELO_JNISTR`. **Syscall layer?** `OVELO_OSDBG`,
  `OVELO_DIRDBG`, `OVELO_NATDBG`. **Formatting?** `OVELO_FMTDBG`.
  **Alpha/visibility?** `OVELO_ALPHADBG`, `OVELO_ALPHA1` (force opaque).
  **Invoke sites?** `OVELO_TRACE_CALL=name[,name]`, refined by
  `OVELO_TRACE_FROM`; effective implementations `OVELO_TRACE_EXEC`.

## Verification pitfalls

- **Startup races**: several apps (tasks.org family) render
  non-deterministically per binary build — single screenshots do not
  prove or disprove a regression. Sample multiple runs and compare
  md5 distributions; within a run the outcome is stable.
- **Capture**: `screencapture -x -l<windowid>` after ~20-30s; the
  window id comes from the helper at /tmp/cap.swift in the usual
  setup.
- K-9 best md5 525733745ceb0fee9fc31a9949153b94 is the canary — it
  must not regress.

## Merge workflow (multi-session repo)

The repo is shared with parallel sessions that land PRs frequently.
Work in a detached clone (`/tmp/ovelo-merge` in the usual setup),
never commit the primary checkout's uncommitted WIP — it belongs to
another session. Merge procedure: fetch, `reset --hard origin/main`,
`git merge --no-ff <commit>`, push `HEAD:main`. Commits orphaned by a
reset are recoverable from the reflog by message.

## Current architectural picture

- androidx ecosystem classes (Fragment/FragmentManager/ViewModel/
  LiveData/RecyclerView/...) are host-modeled under their own names;
  their dex implementations intentionally execute on host receivers —
  do not gate that by assignability (reverted experiment, see git
  history for "cross-family invoke guard").
- The host fragment path (static inflation) drives lifecycle correctly;
  the dynamic androidx transaction path is where Material Files dies —
  see docs/compat.md for the exact bounded leaf.


## 2026-12-04 — startup crash causality fully mapped; measure re-drive spin fixed

A full investigation chain closed this session (all evidence in
compat.md; probes tagged UPDATE 267-303 in the investigation log):

**Fixed**: the zero-frame measure re-drive heuristic never stopped for
legitimately empty subtrees (adapter-less RecyclerView) — the scan
never turns negative and re-measure spun a full CPU core (94.3%).
Capped scan-driven re-drives at 24 per view and skipped the scan when
dex code requests layout — CPU now 4.2% idle with a pixel-identical
render. Regression tests cover the counter.

**Startup crash causality, settled layer by layer**: the escaping
`ovelo.park` is created at depth 0 with no thread/runnable attribution —
the outermost drain inside application onCreate erroring because its
queues are genuinely empty. It is not a propagation artifact: absorbing
it converts the crash into a total hang, proving the deadlock is real.
The completion never exists because the composition chain stalls
upstream — independent of the view-level spin. The crash is therefore
the deadlock's alarm, and it is layout/timing-sensitive in the purest
form: even fully dormant (semantically inert) binary perturbations flip
it deterministically. No unpark/wakeup-delivery variant can merge while
this latent race exists — implementation specs are preserved in compat.md
for revival after the root race is fixed.

**Exonerated with direct evidence**: coroutine resumption VM-wide, the
drain's worker-error absorption, thread attribution, atomic field
updater resolution (3584/3584 correct), ThreadLocal isolation, the
measure/invalidation chain for healthy rendering.

## Diagnosing CPU spins (added 2026-12-04)

For a hot-spinning app the fastest triage is: `sample <pid> 3` first — if
the main thread sits idle in the winit event loop while another thread
burns in `Vm::invoke_inner`/`step`/`exec`, the spin is guest bytecode on
a runtime worker, not the host UI loop. Then `OVELO_HOTCALL=1` dumps the
hottest guest methods every 10s; a single guest method family repeating
at 100k+ calls per window is the spin site. This pinned OpenSudoku's
`Matcher.find` loop in minutes (see compat.md 2026-12-04 regex entry).
Beware `pgrep -f "ovelo run"` matching the `timeout` wrapper — sample the
child ovelo process instead.

## Debug flag reference (most useful)

133 `OVELO_*` env flags exist across the runtime; these are the ones
that matter for most investigations:

- `OVELO_HOTCALL=1` — dump the 12 hottest guest methods every 10s;
  first stop for CPU spins (pair with `sample` on the child process).
- `OVELO_HEAPCENSUS=1` — live guest-object census per drain tick;
  `OVELO_HEAPFILTER=a,b` filters descriptors (default is MF-specific,
  falls back to overall top-N with total).
- `OVELO_MTRACE=<substring>` — log every invoke whose class descriptor
  contains the substring.
- `OVELO_RXDBG=1` — regex compile failures in the lite engine.
- `OVELO_STUBDBG=1` — resolution-fallback tracing. NOTE: `[stubdbg]
  unresolved direct/static` lines are noise (fire even when the builtin
  then handles the method); the real census signal is `[stub]` lines.
- `OVELO_TOUCHDBG=1` — touch hit-testing and dispatch; `ote=false` /
  `unhandled` lines on clicks that reach composition are often noise.
- `OVELO_INVDBG=1` — first-40 method-entry trace at startup.
- `OVELO_CORDBG` / `OVELO_APPDBG` — coroutine machinery / K-9 app
  navigation tracing.
- `OVELO_OSDBG=1` — Os.* syscall layer (pipe/socketpair/poll results).
- `OVELO_PARKDBG` / `OVELO_DRAINDBG` — park/wake and drain-cycle
  machinery (the root-race investigation tooling).
- `OVELO_COMPOSE_REDRIVE` / `OVELO_COMPOSE_EXACT` — compose measure
  re-drive gating experiments (parallel-session instrumentation).
- `OVELO_NATIVEDBG` / `OVELO_JNIDBG` — native library and JNI boundary.
- `OVELO_SQLDBG` / `OVELO_DBDBG` / `OVELO_DSDBG` — SQLite/Room and
  datastore file operations.

The input/capture harness referenced throughout (click/type/key/cap/
winpos) lives in `tools/input-harness/`.
