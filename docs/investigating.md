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
