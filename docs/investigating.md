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


## 2026-12-04 — compose convergence: established negative-evidence chain

Systematic probe results across flashlight (compose 1.6.0-alpha07,
unobfuscated), orgzly (compose 1.11.4, R8-obfuscated internals),
tasks.org (compose 1.12.1, unobfuscated — WORKS, pixel-perfect).
Each of these was verified over full 30+ second runs with the
indicated instrumentation:

- **ZERO text measurement of any kind** in flashlight: no
  `Paint.measureText`, no `StaticLayout.Builder.obtain`/
  `Layout.getHeight`, and — after implementing it in #405 — no
  `Paint.getTextRunAdvance` either. Measurement-path completeness is
  therefore necessary but NOT sufficient.
- **ZERO text-drawing canvas ops** in flashlight (`OVELO_CANVASDBG`
  census): the entire draw stream is translate/save/restore/scale/
  drawRect/drawBitmap/drawPath/getClipBounds. Yet "SOS" text renders
  crisply on screen. Conclusion: visible text in flashlight is not
  compose-drawn — it is legacy views embedded via AndroidView interop
  rendered by the host mirror's P_TEXT leaf path. The origin-pile is
  purely a placement-collapse defect.
- **ZERO `layout()` builtin calls** in flashlight (34s run) — dex
  layout never executes for any view; all visible content is the host
  materialize fallback painting at degenerate frames.
- orgzly is different: layout() DOES fire (~120 calls/35s, majority
  nonzero coords) — but the ComposeView chain stays collapsed
  (ComposeView laid out at height 72 where AT_MOST-640 was offered;
  60 child rows stuck at exactly 20px = the leaf-fallback single-line
  height).
- **orgzly's compose internals are R8-obfuscated**: string-table
  census shows `measureAndLayoutDelegate`/`MeasureAndLayoutDelegate`/
  `duringMeasureLayout` absent entirely (0 occurrences) while
  tasks.org retains them. Any name-based field access into compose
  internals silently fails for obfuscated apps — including
  `compose_measure_active` (the reentrancy guard), which therefore
  never fires for orgzly. NOTE: the feared reentrancy violation
  (`performMeasureAndLayout called during measure layout`) does NOT
  actually occur in orgzly runs — the guard's failure is benign here;
  the obfuscation impact on compose convergence is elsewhere.
- `OVELO_NODEDUMP` never prints for orgzly — the draw-capture path
  that hosts the dump never runs for the compose view, consistent
  with the capture depending on measurement having produced a valid
  frame.
- Stub census clean in both: orgzly zero stubs/35s; flashlight only
  EdgeEffect (fixed in #399).

Standing hypothesis (unproven): the composition itself never
generates content — measurement and drawing are absent because there
is nothing to measure or draw. Points at the snapshot-state/
recomposition machinery (collector starvation) or initial-composition
failure inside dex compose code, not at any canvas/paint/measure
surface. The obfuscation wall applies doubly: compose runtime
internals in release APKs are renamed, so further progress needs
structural (not name-based) identification of the composition state,
or disassembly-driven tracing of the obfuscated measure entry points.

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
  KEY DIAGNOSTIC: a tap shows `a0 hit <view>` (DOWN lands) but no
  matching `a1 hit` line and no `onclick invoke` — the gesture was
  consumed mid-sequence. Check for `outside tap dismiss popup` lines:
  anything mounted through the popup-root mechanism modally consumes
  outside touches (the cont.527 notification-hijack class, now fixed
  for `Landroid/app/Notification;` owners — other popup types still
  consume by design).
- `OVELO_METHDBG=<names>` — dex invoke tracer, comma-separated
  substrings matched against the method NAME only (not the class).
  `OVELO_METHDBG=MediaRecorder` matches nothing; use
  `start,stop,prepare` and grep the printed full signature.
- `OVELO_MEDIADBG=1` — MediaMetadataRetriever/MediaRecorder path
  resolution and audio-parse results (setDataSource uri→guest-path,
  extractMetadata key/ms).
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

## Profiling with macOS `sample`

`sample` works on the ovelo process without sudo. Get the right pid
with `pgrep -x ovelo` — `pgrep -f "ovelo run"` matches the `gtimeout`
wrapper instead. `sample <pid> 3 -file /tmp/prof.txt` while the app
runs; the "Sort by top of stack" section at the end collapses leaf
frames and is the actionable readout. Symbols are release-mangled
(`_RNv...`); extract readable path segments with a regex over the
digit-length-prefixed name parts. What to expect: threads mostly
wait (workq/mach_msg dominate — normal); the CPU-bearing leaves in
startup are allocator traffic (memmove/xzm_malloc/free — structural,
see compat.md's GC starvation section) and interpreter dispatch. The
first win landed from this: `find_method_by_sig` memoization after
layout/draw walks showed per-frame String allocation in signature
lookups (idle CPU 4.0→3.2%, cold start 4.3→3.6s). When comparing
method names always use `&*dex.string_rc(idx)?` — `dex.string(idx)`
copies the interned Rc into a fresh String per probe.


## 2026-12-04 — orgzly WorkDatabase no_backup migration: evidence chain (partially unresolved, low impact)

FOLLOW-UP (same day): the root cause of orgzly's EMPTY content turned out to be
unrelated to this migration — `DataOutputStream.writeUTF` was unimplemented, so
`androidx.work.Data` blobs truncated after the first type byte and `UseCaseWorker`
rehydrated a null action, no-op'ing to SUCCESS without ever seeding the Getting
Started notebook. Fixed in #418: input blob goes 9→75 bytes, books=1 notes=34,
and the notebook list renders real content. The migration rename failure itself
still occurs exactly once per install and the path-corruption chain below remains
unexplained, but it is cosmetic-low-impact as originally assessed.

The migration fails exactly once per install:
`Renaming /data/local/ovelo/databases/androidx.work.workdb to /data/local/ovelo/no_backup failed`.

Established facts (OVELO_FILEDBG probes):

- The `renameTo` target object is a host File whose stored path is the
  bare directory `/data/local/ovelo/no_backup` — the child file name
  is lost before the target File exists.
- `java.io.File(File,String)` itself works: the same overload fires
  later in the same run (`new File(noBackupDir, "androidx.work.workdb")`
  for the lock-file path) and produces the correct combined path —
  so neither the constructor implementation nor its dispatch is broken.
- Ctor entry logging proves the migration NEVER invokes a 3-arg File
  constructor before the rename — only single-string ctors for the
  journal/shm/wal variants, whose paths are themselves corrupt in the
  same way (`/data/local/ovelo/no_backup-journal` — the segment
  `/androidx.work.workdb` is missing from every concatenated target).
- The source-side paths (`databasePath.getPath() + suffix`) concatenate
  correctly in the same loop, so plain string concatenation works.
  The corruption is specific to however the target base path is
  computed — either a `(File,String)`+`getPath()` round-trip that
  degrades to the bare parent, or a multi-part string concatenation
  dropping the middle segments. Control-flow forensics could not
  decide between them without disassembly; the migration class is
  R8-obfuscated inside orgzly so MTRACE-by-classname cannot attach.

Impact assessment: LOW. WorkManager treats migration failure as
non-fatal and keeps using the database in place — orgzly runs, its
database layer works (orgzly.db and androidx.work.workdb both open),
and the no_backup semantics are irrelevant on a single-user desktop
host. The underlying dex-semantics defect (whatever drops the path
middle segments) may bite elsewhere, so the chain is recorded here —
but fixing WorkManager migration itself is not worth further
investigation time. The compose-convergence line itself is now resolved
differently than hypothesized: orgzly's compose machinery renders correctly
once the database has real rows (see the writeUTF follow-up above) — the
empty composition was a data problem, not a rendering problem.

## Audit methodology: lint-driven bug classes (2026-12-04)

Clippy warnings in this codebase keep resolving to real bugs — the
warnings-zero push is an audit mechanism, not hygiene:

- `ifs_same_cond` exposed a live duplicate-dispatch-arm instance: two
  InputMethodManager chains 1000 lines apart, the first no-op'ing
  showSoftInput/restartInput/isActive so the second chain's real
  input-connection implementations were unreachable dead code.
- `unreachable_pattern` catches same-block duplicate dispatch arms;
  cross-block duplicates in the giant if-else chains do NOT surface —
  sweep for them after every large dispatch edit by grepping the class
  constant.

Two productive audit classes, both verified with multiple instances:

1. **Guard-lie**: a setter that no-ops (or a getter that ignores the
   slot) while the getter returns a constant makes host-side `!=`
   comparison guards (compose configurePaint) lie — they either always
   or never fire. Fix pattern: pseudo-slot round-trips with correct
   Android defaults. Scan: setter names in `=> Some(None)` groups
   cross-referenced against same-class getters returning constant
   V::I32/V::F32.
2. **Silent-swallow**: parse/conversion paths using `unwrap_or(0)`/
   `unwrap_or(NaN)` where the Java contract throws
   NumberFormatException/IllegalArgumentException. Instances fixed in
   JsonReader nextInt/Long/Double, Color.parseColor, the boxed-number
   String constructors, and the parseInt/parseLong/parseFloat family.

## Performance methodology additions

- `sample <pid> 3 -file` works without sudo; use `pgrep -x ovelo`
  (pgrep -f matches the gtimeout wrapper). "Sort by top of stack" is
  the actionable readout; a healthy idle shows mach_msg2_trap and
  __workq_kernreturn dominating (event-parked), any ovelo frames in
  the top rows are busy cost.
- String fast paths: length/charAt/substring/indexOf iterate the full
  string per call in Unicode-aware form; ASCII byte indexing is exact
  (byte index == char index) and vectorized. Preserve the fallback —
  the UTF-16/scalar mismatch for non-BMP text is a separate,
  pre-existing correctness question.

## 2026-12-04 — input pipeline: two distinct leaves (counter increment, K-9 deep navigation)

Evidence gathered with OVELO_INPUTDBG/TOUCHDBG/VIEWDBG after the #425
overlay-compositing fix:

**Counter increment no-op**: touch hit-testing works end-to-end —
`touch x y a0/a1/a2 claimed=true`, the hit view h4688 (FrameLayout)
carries an `OnTouchListener` that IS invoked on every action
(`[touchdbg] h4688 OnTouchListener.onTouch l4718`). Yet `setText` is
never called on any view and the count stays 0. The failure is INSIDE
the dex listener logic or its callees, not in hit-testing or click
conversion. The visible "0" text lives in a different TextView than the
one hit. Suspects: (a) MotionEvent fields the listener inspects (action
encoding, event time, tool type) not populated as the app expects;
(b) the increment path gated on state that never initializes (fragment
lifecycle delivery — see Material Files leaf); (c) listener delegates
to performClick machinery that the base-ote path never reaches because
the listener consumed the event first.

**K-9 deep navigation**: welcome → "Add Account" navigation renders and
works (claimed=true), but on the SECOND screen touches are
`claimed=false` — hit-testing itself fails after compose navigation.
Same family as the flashlight zero-layout finding: compose content
swaps don't rebuild dex frames for hit-testing even though the mirror
re-materializes (the screen visually updates!).

These are TWO INDEPENDENT defects: click-conversion/gesture logic
(counter) vs hit-test tree staleness after content swap (K-9).

## 2026-12-04 — dialog/popup compositing: RESOLVED (#425)

Dex dialogs never composited because nothing drew popup roots: they
attach into the dex activity tree (layout/hit-test correct) but the
inline materialize walk was the only intended draw path and it never
painted them. Fixed by materializing popup roots as overlay layers in
all modes (previously only guest_content_set) and skipping them in the
inline walk. Verified: KeePassDX master-key dialog renders fully.
Investigation pitfall: with OVELO_VIEWDBG the forced dialog
measure/layout pass LOOKS infinite (hundreds of thousands of measure
lines) but completes in seconds without the logging overhead — don't
mistake log volume for a hang.

## 2026-12-04 — K-9 hit-test leaf CONVERGES on the compose layout collapse

TOUCHDBG evidence: after navigation, touches DO hit
`AndroidComposeView` (hit-testing tree intact) and
`dispatchTouchEvent` enters the dex compose runtime — but returns
unhandled because compose's INTERNAL hit-testing (layout-node
coordinates) finds nothing: sibling evidence in the same walk shows
collapsed frames (`try h25568 View; 0,0,1,1` — a 1x1 frame). So the
"input leaf" is not input at all: it is the SAME compose
layout-position collapse as the flashlight origin-pile and the orgzly
mismeasure. First-screen touches work only because the initial
composition receives one real measure/layout pass; post-navigation
content never gets correct node coordinates. ALL further input-claim
work is blocked on the compose layout propagation fix — do not
investigate input dispatch further until compose nodes carry real
positions.

## 2026-12-04 — compose node collapse PROVEN by origin-click navigation

Decisive experiment on K-9's second screen: clicking the VISIBLE button
position (x=176,y=234 dex) never claims; clicking near the window
ORIGIN triggers navigation instead (the next screen loads). Compose
layout nodes therefore collapse to origin/zero coordinates after
navigation — hit areas pile at (0,0) while the host mirror draws them
at correct visual positions. The input system is blameless: dex frames
of post-navigation compose content are wrong. This also invalidates
earlier "interactive navigation verified" compat claims — they could
not have reflected real hit positions; compat.md corrected (K-9
demoted to 🟡). The redrive/forcedrive flags do NOT restore positions.
Fix direction: compose layout node coordinates must propagate into dex
frames after recomposition/navigation — the single root behind
flashlight's origin pile, K-9's dead buttons, and orgzly's mismeasure.

## 2026-12-04 — dialog interaction is blocked by the forced measure pass starving the event loop

Post-#425 the KeePassDX dialog RENDERS, but button interaction (Cancel)
never even reaches the input pipeline: INPUTDBG shows zero touch events
for clicks made while the dialog is up. The cause is the forced
measure/layout pass inside `layout_dialog_root`: the dialog's
ConstraintLayout tree re-measures children repeatedly through dex
interpretation (hundreds of thousands of measure operations), occupying
the single cooperative main thread for tens of seconds — host input
events simply never pump during it. Vault-button evidence: `a0`
(down) unclaimed yet `a1` (up) claimed and performClick fires — input
delivery is racy under load. Fix direction: cap or incrementalize the
forced dialog measure (measure once at final size instead of the
measure→layout→remeasure chain), or make ConstraintLayout's dex solver
converge — a single measure pass in real Android is O(children), here
it is quadratic-plus through re-entrant dex interpretation.

## 2026-12-04 — dialog measure starvation is JIT compilation, not measure cost

`sample` profile of the stall window after the dialog-show click: the
main threads are mostly idle-waiting, and the hot frames are
`cranelift_codegen_shared` (slice iter, hashbrown RawTable find, str
next_code_point) — the dex JIT compiling cold methods, not dex
interpretation or measure logic (`exec_frame`/`invoke`/`step` are only
~11 of ~2000 samples). The tens-of-seconds stall is first-invocation
compilation of the dialog tree's measure/layout methods. Implications:
(a) the cost is per-boot, not per-measure — the second dialog should
appear fast; (b) interaction starvation during the first pass is real
but transient; (c) the fix direction is ahead-of-time or cached
compilation coverage (the aot module) rather than measure-pass capping.

## 2026-12-04 — MF fragment interception: name-based host interception is impossible in R8-obfuscated apps

The #429 dynscan diagnostics settle the question: in Material Files
`getSupportFragmentManager` returns null and a heap-wide scan finds
ZERO objects assignable to `androidx.fragment.app.FragmentManagerImpl` —
because R8 merging renames the androidx classes themselves, so the
unobfuscated names the interception keys on do not exist in the dex at
all. The observed `android.app.FragmentManager` transaction (headless
`Luh2`) is a red herring — the real fragment machinery runs fully
inside dex under obfuscated names. Consequences: (a) the #429 scan can
only help NON-obfuscated androidx apps (it is harmless and correct for
those); (b) MF-class interception requires structure-based detection
(scanning for store-shaped object graphs: a manager object with a map
field and fragment-list fields) or offset-level tracing, not class
names; (c) the legacy `android.app` interception already drives full
lifecycle correctly — keep it as-is.

## 2026-12-04 — counter: performRestore is not the missing piece

FRAGDBG on counter shows the same R8 pattern as Material Files: a
headless legacy fragment (`Lxz;`, container 0) added by tag,
`getSupportFragmentManager` null, and — decisive — ZERO save/restore
traffic of any kind in normal operation (no `performRestore`,
`onViewStateRestored`, or state-save calls anywhere in the trace).
Fragment-level performRestore wiring is therefore speculative for this
app: nothing exercises it because fragments are never recreated with
saved state in a simple run. Counter's real defect remains the
click-conversion leaf documented earlier (OnTouchListener fires, dex
listener internals never reach setText) — a dex-execution problem
inside the listener body or its callees, not lifecycle delivery.


## 2026-12-04 — counter "click-conversion leaf" resolved: never a bug

jadx decompilation of the counter fragment (`cd.java`, listener inner
class `ad`) settles months of investigation: incrementing on the counter
frame is a **vertical swipe** interaction (`Math.abs(y) > 48dp` on
ACTION_UP delta), not a tap — a plain click doing nothing is correct
behavior. Verified live: a swipe-up increments 0→1 with the display
updating. The input pipeline (down/move/up delivery, coordinate
rewriting, listener dispatch) works end-to-end for gestures. Every
intermediate fact found along the way was accurate but none was a
defect: the listener genuinely executes in dex, returns true, and the
increment chain runs — the premise that taps should increment was the
only error. Side discovery: the "Last changed at {timestamp}" label
renders its raw placeholder, pointing at a string-format argument
substitution gap in resources.

## 2026-12-04 — R8 obfuscation walls the drawer shim too (third instance)

Counter's drawer toggle performs `drawerLayout.l(frameLayout)` for open
and `drawerLayout.c(frameLayout, true)` for close — R8 renames the
androidx `DrawerLayout` methods (`openDrawer`/`closeDrawer`) inside the
merged app dex, so the host interception registered under the real names
never fires even though the class name survives (kept for XML layout
references). This is the third independent instance of the same wall
(androidx fragment manager in MF, dialog fragment scan, now drawer
open/close) — name-based host interception is structurally limited to
unobfuscated apps. The only general paths forward: (a) shape/behavior
scanning (periodically reconcile visible drawer-layout state: if the
drawer child is visibly content-bearing but positioned offscreen or vice
versa, correct its frame — no names needed); (b) heuristic method
matching by signature-shape plus call-site context. Evidence chain:
counter hamburger hit → performClick fires (`La60` listener) → dex
toggle executes → nothing visible because the settle shim's trigger
never fires.

## 2026-12-04 — K-9 first-level navigation now works; second level stalls at the suspension leaf

Interactive verification (post overlay/composition fixes): K-9 welcome
screen renders fully and clicking "Get started" navigates to the "Add
Account" screen — K-9 icon + title, "Add an email account" filled
button, "Sign in with Thundermail" outlined button, all correctly
composed and positioned. This contradicts the earlier belief that even
the first navigation was broken (#428's demotion evidence predates the
overlay fixes). The boundary is now exact: FIRST navigation completes
(synchronous state-driven recomposition works), but clicking "Add an
email account" never advances even with repeated clicks and long waits —
matching the precisely-bounded leaf documented in compat.md: continuations
that suspend are never re-dispatched, so any navigation depending on a
suspending coroutine stalls. The K-9 welcome→add-account transition is
the cheapest live reproducer of the working-vs-stalling boundary: level
1 = works, level 2 = suspension leaf.

## 2026-12-04 — suspension leaf is a RACE, not a hard wall

The tasks.org analysis concluded "resumption after the first real
suspension never happens", but the K-9 compat entry documents a
md5-verified four-level navigation chain (welcome → Add Account →
account-setup form) — transitions that must cross suspension boundaries.
Yet a live re-test today reproduced the stall: level 1 completes,
clicking "Add an email account" never advances across repeated clicks
and long waits. Both observations are true, so the leaf cannot be a
deterministic missing dispatch: suspended continuations DO sometimes
re-dispatch and complete. Reframed hypothesis: the re-dispatch path is
racy or starvation-prone — e.g. the continuation is re-enqueued but
loses drain selection against higher-priority spinners, or the enqueue
races with drain-loop quiescence detection (a dispatch landing exactly
as the loop decides nothing is pending may never be re-examined).
Fix-direction consequence: instrumentation should correlate the exact
enqueue→execute latency distribution for post-suspension dispatches
versus launch-time ones, and inspect the quiescence/wake logic for a
lost-wakeup window rather than assuming a missing mechanism.

## 2026-12-04 — level-2 stall is compose-internal hit dispatch, not the suspension leaf

INPUTDBG/TOUCHDBG discrimination run on K-9: the post-navigation click
reaches the app fully — down/move/up all hit `AndroidComposeView` at the
correct dex coordinates and dex `dispatchTouchEvent` fires — yet compose
never claims the event (`claimed=false`) at either the rendered button
position (180,234) or the window origin (20,5). The host input pipeline
and the hit-test preference logic are therefore both exonerated
post-navigation; the failure is inside compose's own pointer-input hit
path. Since the second screen renders correctly while hit-testing finds
nothing anywhere, the draw-layer tree and the layout-node position tree
are disconnected post-navigation: recomposition produces draw output but
the node coordinates the hit path consults are absent or wrong. Note the
nodedump instrumentation itself is suspect — `getOuterCoordinator` probe
returned null even for the root on tasks.org, so the accessor name may
be wrong (K-9 is unobfuscated, so once fixed the position tree can be
read directly for the exact divergence).

## 2026-12-04 — hit-test exonerated; race reinstated; introspection breakthrough

Follow-up to the hit-dispatch evidence: nodedump was reworked to read
instance fields directly (R8 inlines small accessors even in
unobfuscated dexes — the methods are simply absent from class data, so
method-driven probes return null regardless of reality). Results on
K-9: the root LayoutNode is attached (`owner` live) and correctly
measured (360×640, `measuredOnce=1`); descendants carry real sizes
(360×337, 246×72, 165×28…) though a family of leaf nodes measures 0×0
(possibly spacers/semantics — unresolved). Text measurement itself is
healthy at the StaticLayout level (real widths/heights in TEXTMEAS).
Crucially, a click at dex (180,477) — the rendered Get started position —
was `claimed=true` on both down and up, so hit-testing does work at
least sometimes and the earlier layout/render divergence reading was
premature (the dumped tree is depth-limited and partial). The honest
state: hit+claim can succeed while navigation still stalls — compose's
`clickable` gesture detection is coroutine-based, returning the prime
suspect to the suspension/resumption race, consistent with the
non-deterministic navigation successes observed across runs.

## 2026-12-04 — resumption quantified: dispatch fires, resume almost never

mtrace probes on K-9 (kotlinx coroutines unobfuscated — class-descriptor
filtering works, method names survive):

- `SuspendingPointerInputModifierNodeImpl.dispatchPointerEvent` fires on
  every click (24 hits for 3 clicks) — pointer events ARE dispatched into
  the modifier-node layer post-navigation.
- `CancellableContinuationImpl.resumeWith` fires **3 times in the entire
  run** (all before line 930 of ~1000 — i.e. only at startup), while the
  continuation machinery otherwise churns (~980 hits: `<init>` 78,
  `getResult` 82, `isReusable` 121). `DispatchedContinuation` construction
  and reuse-pool churn is heavy (235 constructions) yet `resumeWith`/
  `dispatch` on it is zero.
- Quantitative conclusion: coroutine resumption is essentially absent
  app-wide, not merely post-navigation. Startup works because the parts
  that render never require a real suspend/resume round-trip.

The missing link is now localized precisely: inside
`SuspendingPointerInputCoroutineImpl` (compose), between `dispatchPointerEvent`
(observed firing) and the resumption of the awaiting handler continuation
(never observed). In kotlinx/compose the resume is conditional on the
coroutine having registered as awaiting when it suspended — so either
(a) the suspension never properly parks the coroutine as awaiting, or
(b) the registration happens but the resume call path is broken.
Next probe: trace whether `suspendCancellableCoroutine`/`interceptor`
machinery executes when a compose handler reaches its suspension point —
i.e. does the coroutine ever become awaitable at all.

## 2026-12-04 — dispatch trampoline runs; the break is between dispatch and coroutine bodies

mtrace on K-9 with filter `Dispatcher` (note: the log records the invoke
instruction's *declared* signature, so `CoroutineDispatcher.dispatch` hits
mean virtual dispatch was invoked, not that the abstract body ran):

- `CoroutineDispatcher.isDispatchNeeded` 211, `.dispatch` 181 — dispatch
  decisions and invocations happen continuously.
- `AndroidUiDispatcher.nextTask` 96, `access$performTrampolineDispatch` 13,
  `dispatchCallback$1.doFrame` 7 — the compose trampoline DOES execute and
  frame callbacks fire throughout the run (line-spanning, incl. post-click).
- Yet handler coroutine bodies barely run: `awaitPointerEventScope` 1 hit
  per run, `PointerEventHandlerCoroutine` methods ~5 total, and (from the
  `CancellableContinuation` probe) `resumeWith` 3 per run, startup only.
- No exceptions/errors in the drain log — coroutine bodies are not
  observed crashing; they simply never execute far enough to register
  as awaiting.

Reconciled picture: the mechanical pipeline (choreographer, frame
callbacks, trampoline, dispatch invocation) is intact. The break sits in
one of two remaining places:
1. the dispatched runnable executes but the coroutine body dies or
   mis-runs before reaching its first suspension registration — suspect:
   silent incomplete execution inside the dex VM (e.g. an unimplemented
   intrinsic or method resolving to a no-op host fallback that returns
   null/void where the state machine expects a value), or
2. the concrete `dispatch` override never actually runs the task it
   accepts — 181 dispatches vs only ~7-13 trampoline executions is a
   suspicious asymmetry worth quantifying (possible batching, but a
   dropped-task bug in the trampoline-to-host-handler bridge is equally
   consistent).

Next probes: (a) count `AndroidUiDispatcher.dispatch` override entries
directly (filter `AndroidUiDispatcher` alone, look for the dispatch
method itself — absence proves resolution never reaches the override);
(b) if it does enter, trace where the accepted task goes — host
`Handler.post`/`Choreographer` enqueue vs drop.

## 2026-12-04 — launches fire, completions happen, resumption absent; dispatch override intact but unreached

Compilation-proof probes (`OVELO_NO_AOT=1`, mtrace covers all execution):

- `AbstractCoroutine.start` fires 89×/run, `onCompleted` 28×, `afterResume`
  27× — coroutines DO launch and the synchronous ones DO complete. The
  remaining ~60 suspend and are never heard from again.
- `AndroidUiDispatcher.dispatch` override exists in classes.dex with real
  code (direct dex parse: `dispatch(Lkotlin/coroutines/CoroutineContext;
  Ljava/lang/Runnable;)V` at code_off 0x35f050, signature exactly matching
  kotlinx) yet has zero entries all run — while `CoroutineDispatcher.dispatch`
  (the declared signature at call sites) is invoked 181×. `OVELO_RSLVDBG`
  shows zero resolution misses for `dispatch` — virtual resolution is not
  failing.
- Reconciled: resolution must be succeeding to *some* target (no miss), but
  the concrete override never runs — consistent with the resolution cache
  binding the call site to a wrong/inert target, OR with the main-dispatcher
  dispatch genuinely never being invoked because coroutine starts use the
  `startCoroutineCancellable` intrinsic path whose resumption is the part
  that is broken (the dex contains `startCoroutineCancellable`,
  `resumeWith`, `isDispatchNeeded`, `intercepted` strings — machinery present).
- Since synchronous coroutines complete but nothing ever resumes, the
  shortest remaining suspect chain is: interception produces a
  `DispatchedContinuation` whose `resumeWith` is never entered (0 hits
  despite 235 constructions) — i.e. whatever should call `resume`/`resumeWith`
  on the intercepted continuation never does. The caller side of resumption
  (the completing party) — not the dispatcher, not the trampoline — is now
  the prime suspect. For pointer input that caller is compose's
  `dispatchPointerEvent` continuation-resume branch: probe whether the
  `isAwaiting`/`awaitingContinuation` fields of the pointer-input coroutine
  impl are ever non-null when events arrive (field-level introspection).

## 2026-12-04 — CORRECTION: mtrace blind spot invalidates "dispatch never executes"

`OVELO_RSLVHIT` instrumentation (PRs #455/#456) exposed that the mtrace
hook logs the invoke instruction's *declared* method (pre-resolution), so
virtual overrides never appear under their own class. The earlier entries'
"AndroidUiDispatcher.dispatch never executes" was an artifact: direct
measurement shows **223 dispatch invocations per run, 34 resolving to
`AndroidUiDispatcher` with the correct override** — invocation, resolution
and (presumably) execution of the dispatch pipeline are intact end-to-end.

Corrected leaf position: flow coroutines demonstrably suspend and resume
(10+ re-entries of one invokeSuspend in a single run), so the coroutine
state-machine machinery works. Executor-backed dispatchers demonstrably
work (CoroutineScheduler workers drain). The failure is specific to the
**main-dispatcher (AndroidUiDispatcher) path**: trampoline fires
(performTrampolineDispatch 13×/run), yet coroutines dispatched to it never
resume. Monitors are deliberate no-ops in the VM (sound if truly
single-threaded); remaining suspects: the handoff between dispatch-time
queue insertion and trampoline-time queue consumption, or silent
mis-execution inside the trampoline's task loop. Negative mtrace evidence
for virtually-dispatched overrides is void throughout earlier entries;
positive evidence stands.

## 2026-12-05 — CORRECTION: coroutine resumption is healthy; the resumption leaf never existed

The decisive probe (`OVELO_MTRACE='coroutines/Continuation'`) catches
`resumeWith` invoked through the `kotlin/coroutines/Continuation`
interface — **313 invocations in a single K-9 run**. Resumption is
constant and healthy. The multi-session "coroutine resumption leaf" was
an artifact of the mtrace blind spot documented in the previous entry:
interface-declared invocations log under the interface class, so probes
filtering concrete classes (`CancellableContinuationImpl`,
`DispatchedContinuation`) measured almost nothing though resumption was
running at full rate. All mechanical layers verified intact end-to-end:
launch (AbstractCoroutine.start), suspension registration
(awaitPointerEvent reached), dispatch invoke+resolve (223/run), the
compose trampoline, and now resumption itself.

Corollary: compose pointer-input handler coroutines execute to their
await points and are resumed. Click-level failures still observed
post-navigation therefore live OUTSIDE coroutine mechanics — in
compose's gesture/hit-test logic, event content, or scene state — and
the correct next step is empirical re-verification of the current
symptom inventory rather than further coroutine internals. Negative
mtrace evidence throughout earlier entries is void for
interface-dispatched methods; positive evidence stands.

## K-9 level-2 click: hit-test fully runs but no entity is ever hit (cont.256)

Decisive narrowing of the post-navigation input death, correcting several
truncation artifacts in earlier probe readings (k9f/k9c2 logs end exactly
at the last touch line because the process goes idle — but hit-test lines
interleaved *before* the touch-print line are valid, since dispatch is
synchronous):

- **Hit-test traversal is fully functional post-nav**: per level-2 click,
  `hitTest` recursion descends ~20 coordinator levels, `withinLayerBounds`
  evaluates 29×, and the modifier-chain entity search (`headNode` /
  `head-H91voCI`) walks 30× — the complete machinery runs.
- **Dispatch reaches the compose internals**: `sendMotionEvent`,
  `updatePositionCacheAndDispatch`, `getRoot` all fire post-click
  (verified with a non-truncated capture).
- **Full-screen sweep post-nav — including near-origin clicks (20,5) /
  (51,5) — yields `claimed=false` everywhere**: the origin-pile /
  coordinate-displacement theory is dead for K-9. Entities are not
  misplaced; they are never hit at all.
- **Yet no pointer-input modifier node ever receives an event**: the
  lazy `pointerInputJob` launch inside `onPointerEvent` never happens
  post-nav — no `PointerEventHandlerCoroutine.<init>`, no
  `awaitPointerEvent`. The nodes themselves are created (inits fire),
  `runAttachLifecycle` and `createAndInsertNodeAsChild` both fire
  post-nav — so nodes exist, attach, and are inserted — but the
  hit-test entity search never surfaces them.
- **Exception census (new `OVELO_THROWDBG` instrumentation)**: post-nav
  teardown throws are normal compose disposal noise
  (`ForgottenCoroutineScopeException` ×31, `PointerInputResetException`
  ×11 — old-scene scope cancellation). Zero `IllegalStateException` —
  the "LayoutCoordinate operations valid when isAttached" throw theory
  is dead. One `Koin NoDefinitionFoundException` — unexplored lead.
- **kindSet computation ruled out**: `NodeKindKt.calculateNodeKindSetFrom`
  is a pure `instanceof` chain (no reflection) operating at class level —
  it cannot differ pre/post navigation for the same node classes.

Remaining suspect: `aggregateChildKindSet` propagation during recomposition
modifier updates (`NodeChain.structuralUpdate` — which notably fails to
decompile in jadx, suggesting complex control flow) or coordinator-chain
reuse mismatch: entities inserted into chains other than the ones the
hit-test traverses. Next steps: instrument or bytecode-analyze the
structuralUpdate insertion path and the aggregate-bit propagation.

## K-9 level-2: hit-test produces zero hits — delivery-stage narrowing (cont.257)

Valid-capture evidence chain (boot-verified runs, synchronous-dispatch
interleaving):

- **HitPathTracker shows ZERO activity post-click2** — no `addHitPath`,
  no `dispatchChanges` — versus click1's `addHitPath` + `dispatchChanges`:
  the HitTestResult is empty; hit-test finds no valid hit anywhere on
  screen despite traversing deeply (LayoutNode.hitTest recursion ×15,
  coordinator hitTest ×33 per click).
- **Modifier chains are structurally perfect post-nav** (new nodedump
  chain instrumentation): `SuspendingPointerInputModifierNodeImpl`
  present with correct `kindSet=17`/`aggregateChildKindSet` and correct
  upward aggregate propagation — kindset/insertion corruption ruled out.
- Node positions correct and not piled; full-screen sweep including
  near-origin clicks yields no claims; 10 s post-nav wait does not help;
  no exceptions thrown (`OVELO_THROWDBG` census).
- `isInLayer` evaluates 0× post-nav vs 56× pre-nav — the hit-test never
  enters layer-hit processing.
- Yet full-screen (360×640 at origin) input-bearing container nodes
  exist in the post-nav tree — geometry alone cannot explain a total
  miss if the traversal passes through them.

Prime remaining suspect: the hit-test traversal does not pass through the
nodes that carry the input entities — the post-recomposition tree seen by
the hit-test child-iteration (zSorted/children vectors at hit time)
diverges from the tree nodedump walks, or the descent stops at the
navigation-transition layer boundary. Next: compare hit-test recursion
depth against tree depth per node identity; inspect layer inverse-transform
handling in the hit path.

## cont.258 — K-9 level-2 click: divergence isolated inside sendMotionEvent (2026-12-04)

Single-run multi-probe evidence (retdbg, #462) — for the post-navigation click's DOWN event:
- `MotionEventAdapter.convertToPointerInputEvent$ui` returns non-null Ref
- `isInBounds` evaluates and returns true
- ZERO exceptions — neither athrow nor VM-generated (vm-throw instrumentation)
- yet `StateLayer.process-BIzXfog` is NEVER invoked (it does fire for the a2/a1 events of the same click, and for all pre-navigation events)

The decompiled sendMotionEvent shows convert→scan-loop→process as straight-line code with no branch that can skip process when convert is non-null. Since no exception escapes either, the divergence is one of:
1. jadx flattened a real bytecode conditional (the down-scan loop outcome or position state gates process in real bytecode) — needs ground-truth bytecode reading
2. a VM control-flow misexecution on the scan-loop break path (the a0 path breaks out of the scan loop early; a2 iterates fully — different paths)

Next decisive instrument: instruction-level trace of `sendMotionEvent-8iAsVTc` execution (opcode-level, for that method only) comparing click1 vs click2 paths — reveals both the true bytecode structure and where the VM path diverges.

Supporting decompile facts: PointerInputEventProcessor IS `androidx.compose.material.ripple.StateLayer` (R8-renamed); process() hit-tests per-change only for fresh-down gates; `shouldHitTest` returns unconditionally true for pointer input (NOT instanceof); HitPathTracker instance lives in `stateLayer.animatedAlpha` (R8 field reuse).

## cont.261 — counter fragment save/restore: ruled out, documented (2026-12-04)

Counter (org.billthefarmer.counter) increment leaf is fully resolved as a non-bug (#438): the widget increments on vertical swipe, not tap — verified end-to-end (0→1→2→3 with SharedPreferences persistence). The fragment-level `performRestore` wiring hypothesis is RULED OUT with evidence: zero save/restore traffic observed in any probe (no `onSaveInstanceState`/`performRestore`/`restoreSaveState` calls in traced runs), because the counter activity never undergoes lifecycle recreation in practice. Drawer content: the drawer layout inflates and measures correctly; remaining drawer visual items are legacy-view materialization matters tracked under the multi-activity/materialize line, not fragment machinery. No further work needed on counter input or state restoration.

## cont.262 — K-9 full onboarding verification post-#465 (2026-12-04)

Post-Path.op-fix visual verification: four-level interactive navigation end-to-end — welcome → Get started → Add Account → account-setup form → typed "test@example.com" into the compose email field (real keyboard input pipeline works in compose text fields) → Next → "Looking up configuration…" network autodiscovery screen with progress spinner. The keyboard input pipeline (dismissed earlier as missing) actually works for compose text fields — the keepassdx vault form gap is legacy-EditText-specific, not general. compat.md updated: the 2026-12-04 retraction replaced with the RESOLVED note; 🟡 retained since core email functionality can't be verified without real credentials (human-only blocker).

## cont.263 — orgzly click leaf characterized: claimed but no navigation (2026-12-04)

Post-#465 probe (INPUTDBG, screenshot-verified boot): clicking the "Getting Started with Orgzly" notebook row AND the FAB both produce `claimed=true` (down/move/up all claimed at correct raw coords) yet NOTHING navigates — screen unchanged. Contrast K-9 where claimed=true clicks DO navigate. Structural difference: K-9 uses compose-navigation; orgzly navigation routes through androidx **fragment transactions** (NotesFragment → NoteListFragment) — the same family as the documented Material Files leaf: the transaction executes inside dex-androidx but the resulting fragment content never materializes in the host window. This makes orgzly a second live case for the fragment-transaction host-interception leaf, now with a clean input-side proof that the input pipeline is innocent here. Next probe: fragment transaction instrumentation (log FragmentTransaction commit + FragmentManager executeOps in dex) to confirm the transaction actually commits and whether the new fragment's view creation/layout runs.

## cont.264 — orgzly click leaf narrowed: claimed, silent, inert (2026-12-04)

Decisive probe chain (screenshot-verified boots): (1) OVELO_MTRACE=androidx/fragment — 2285 fragment-class hits during boot (note: orgzly R8-obfuscates androidx internals — FragmentManager etc. appear as single-letter classes like `Landroidx/fragment/app/j;` but stay in-package so the filter still matches), yet clicking the notebook row produced ZERO new fragment traffic — no transaction is ever started. (2) OVELO_TRACE_THROW=1 + INPUTDBG — the same click produces claimed=true for down/move/up at correct coords but ZERO `[vmerr]`/`[throw]` lines: no VM errors, no dex exceptions. Combined picture: the touch lands and is consumed by *some* compose node, but the click never reaches a fragment-transaction initiation and nothing errors. Prime remaining hypothesis: the hit is claimed by the WRONG node (parent surface/scrim rather than the row's clickable) — consistent with the compose node-position propagation family (orgzly's rows render visually correct but input-side layout-node positions may not match, cf. the flashlight zero-layout leaf and the K-9 pre-fix origin pile). Next probe defined: OVELO_NODEDUMP-style hit-node position dump on touch for orgzly vs K-9 comparison — verify whether the row's hit node bounds match its drawn position.

## cont.265 — host compose-integration keys are name-fragile: R8 silently degrades orgzly (2026-12-04)

Structural finding explaining the orgzly click leaf divergence from K-9: orgzly's dex contains ZERO references to the `Landroidx/compose/ui/platform/AndroidComposeView;` descriptor (strings census — only exception-message literals survive; the class itself is R8-renamed in-package, same as the fragment classes from cont.264). Host-side compose integration keys on the unobfuscated name in multiple places: hit-test arbitration (`class_of(...).contains("AndroidComposeView")` in view.rs — the compose-ownership walk never matches, so `composed` never resolves to the real compose view), NODEDUMP + compose_measure_active (exact-descriptor field lookups in gfx.rs — both silently no-op, which is why the cont.264 NODEDUMP probe logged nothing), and the force-drive workaround in guest.rs (`info.desc.contains("AndroidComposeView")`). K-9 escapes this because its androidx.compose is NOT obfuscated — consistent with every observed divergence between the two apps. Whether simple full-screen compose hit-dispatch itself survives (virtual dispatchTouchEvent doesn't need the name) is unproven — the claimed=true could be the generic view-level claim with compose's dex hit-test either running-but-misfiring or never running. Fix direction: structural typing instead of name matching — identify the compose view by its shape (a `root` field typed as a LayoutNode, or the presence of the compose runtime's characteristic fields) which survives renaming; audit every `contains("AndroidComposeView")` / exact-descriptor lookup site. This is a cross-cutting robustness item for ALL R8-obfuscated compose apps (flashlight included — its zero-layout leaf may share the root cause).

## cont.266 — orgzly click leaf ROOT-FOUND: renamed-kotlinx coroutine dispatch bypass (2026-12-04)

Decisive probe chain closing the orgzly click question: (1) TOUCHDBG shows the notebook-row hit resolves to `MaterialCardView` — the list is CLASSIC Android (RecyclerView rows), not compose — and `performClick` FIRES with a real dex listener (`Lac/l$d`); input delivery into dex is innocent end-to-end. (2) mtrace `compose/ui/platform` filter: zero post-click traffic confirmed — but irrelevant since this screen isn't compose. (3) ITRACE on the listener class: the listener executes several frames of real instructions then vanishes into an invoke-interface chain that never completes — no exception, no vmerr. (4) STRUCTURAL ROOT: orgzly's kotlinx/coroutines is FULLY repackaged — zero `Lkotlinx/coroutines/` descriptors survive except two segment internals, zero `Landroidx/lifecycle/` — while ovelo's coroutine integration keys on exact names: `Dispatchers.getMain` substitution (lib.rs:6635), `MainCoroutineDispatcher` host-object type checks (mod.rs:2738/2749), `HandlerContext` (mod.rs:971), lifecycle skeletons (mod.rs:5179-5182). For orgzly NONE of these fire, so main-dispatcher coroutine dispatch never reaches the host main-loop integration — click listeners that navigate via coroutine/LiveData chains (orgzly's viewModel event flow) fire into machinery that silently never resumes. This unifies with the cont.265 compose-keying fragility as one structural problem: **host integration keyed on unobfuscated class names silently degrades for R8-repackaged apps, and repackaged kotlinx cannot be name-matched at all** — fix requires structural identification (shape-based: dispatcher class semantics, or handler-based dex-side fallback correctness) which is a genuinely hard open problem. K-9/tasks.org escape because their kotlinx/androidx are not obfuscated. Interim documentation-only; structural fix deferred as a major work item.

## cont.267 — keepassdx vault-flow input chain: keys DO reach dex; activation+re-materialize are the gaps (2026-12-04)

Direct probes of the vault-creation flow (post-#425 dialog rendering): (1) the "Assign a master key" dialog opens reliably BUT the first content click is often consumed by macOS window activation — title-bar click first, then button click; (2) typing into the password EditText shows NO visual feedback — however OVELO_KEYDBG proves host key events DO arrive and dispatch into dex roots (`host a0/a1 code32 u100` with correct unicode, dispatch scanned across roots) once the window is activated — so the legacy-EditText text-input pipeline is NOT absent, contradicting the earlier standing assumption: keys flow host→dex fine; (3) clicking OK after typing both fields CLOSED the dialog — ambiguous evidence (validation may have passed, or the dialog closes regardless); (4) the missing visual feedback matches the known re-materialize omission: dialog content renders once at show time and typed-text updates never repaint. Net state: multi-activity/dialog input pipeline is much healthier than believed — the two remaining gaps are (a) window-activation swallowing the first interaction (host-side UX, possibly correct macOS behavior) and (b) re-materialize/repaint of changed dialog content — the latter is the same leaf family as the main-screen staleness and likely the highest-value next fix for the whole multi-activity queue item. Next probe defined: verify text actually lands in the EditText model — retdbg on `getText` after typing, or check whether vault creation completes end-to-end behind the stale screen.

## cont.268 — keepassdx dialog hit-test leaf PINNED: decor hit, no descent into popup content (2026-12-04)

TOUCHDBG probe chain: (1) the vault dialog DOES open reliably on the first "Create new vault" click — earlier "flaky" failures were misread: the dialog renders centered (frame 36,128,324,512) while the button sits at the bottom (raw y~601), so repeat clicks at the button coords land OUTSIDE the dialog and correctly trigger `outside tap dismiss popup` — Android modal semantics working as designed. (2) THE LEAF: clicking the password field (raw 100,304 — inside the dialog frame) hits `h16510 FrameLayout` — the dialog window's full-screen decor background — and NEVER descends into the materialized dialog content children (the EditText). onTouch returns false, the focus chain never sets P_FOCUSED on the EditText, and the key-input scan falls back to a bogus input view (an ActionMenuItemView in the main window) — explaining cont.267's `commitText handled=false` exactly. (3) Structural picture: post-#425 popup overlay materialization renders the dialog content correctly but the hit-test children walk doesn't reach those views — a render/hit-test registration mismatch for popup overlays. Fix direction defined: trace how popup overlay content is attached (children_arr/children enumeration vs the overlay materialize path in guest.rs) and unify — the hit-test scan of popup roots must descend into the same child structure the renderer materializes. This is THE blocking leaf for all dialog text input (keepassdx vault creation end-to-end) and likely contributes to Material Files fragment interaction gaps.

## cont.269 — dialog overlay registration is flaky at a deeper level than hit-test (2026-12-04)

FRAGDBG-instrumented probe of the vault dialog: `dialog_show` completes fully — content resolved (`content=Some(11247)`), measured 288x384, `layout_dialog_root` runs to completion, panel attached into activity parent (`member=true kids=3`) — yet in this run the dialog NEVER rendered visually across multiple screenshots, while in other runs (same binary) it renders fine. Combined with cont.268's hit-scan evidence (the scan roots list sometimes lacks the dialog root entirely even when the dialog renders), the picture sharpens: the popup registration/render path has a race or ordering dependency — `layout_dialog_root` pushes the panel root into `view_roots` and attaches it into the activity tree, but BOTH the render scan and the hit-test scan intermittently miss it. Additional structural note from the fragdbg trace: the dialog panel is attached INTO the activity content tree as a regular child (not a independent overlay), so hit descent SHOULD reach it through the main window chain — yet hits stop at the decor FrameLayout, meaning the panel's subtree frames or visibility are not consistent at scan time. The child-layout machinery (virtual measure/layout calls in layout_dialog_root) runs, so the remaining suspects narrow to: (a) timing — scan runs before layout frames settle; (b) the parent-relative frame adjustment (`x - pl` in frame_set) interacting badly with the absolute-frame assumption in the hit scan when the activity content parent is offset (e.g. below the action bar at top=56); (c) P_VIS or gone-state on panel children. Next probe defined: VIEWDBG+TOUCHDBG combined run capturing the exact frame values of the panel and its children chain at click time, plus instrumenting collect_hits to log rejection reasons per node.

## cont.270 — keepassdx click pipeline fully works end-to-end; render flakiness is the sole leaf (2026-12-04)

PR #477's rejection-reason instrumentation produced decisive evidence in a single run: clicking "Create new vault" descends the FULL hit chain (ViewGroup → FitWindowsLinearLayout → ContentFrameLayout → … → Button h2953) and fires `performClick` with the real dex listener (`FileDatabaseSelectActivity$$ExternalSyntheticLambda20`). The listener then runs — the TextInputLayout logcat warning "EditText added is not a TextInputEditText" proves the vault-creation dialog layout INFLATED. So: hit-test, dispatch, listener execution, dialog construction — all work. The dialog still did not render in this run. Cross-checked the generation machinery: `attach_at` bumps `view_gen` unconditionally, so `refresh_dex_tree` cannot short-circuit past the dialog attach; the dialog panel attaches into `FitWindowsLinearLayout` which IS inside the materialized activity root chain. Yet rendering intermittently never happens (cont.269: full structural show, zero pixels). The remaining suspect space narrows to the materialize recursion itself: either (a) the panel or its subtree is skipped by a visibility/alpha/frame test inside `materialize_dex` at scan time (dex layout frames for dialog children may still be zero because the host-driven layout pass ordering vs the dex fragment's own measure timing differ per run — race explains flakiness), or (b) the panel subtree IS materialized but positioned offscreen/behind. Key observation supporting (a): in the hit trace, sibling views like TapTargetView scan with frames 0,0,0,0 — zero-frame nodes are common in this tree, and a zero-frame PANEL would materialize to nothing while still being attached. Next probe defined: OVELO_VIEWDBG + OVELO_TOUCHDBG combined run capturing whether the dialog panel appears in the materialize pass, plus logging in materialize_dex for nodes skipped due to zero frames.

## cont.271 — ROOT CAUSE PINNED: dialog children materialize with frame=None (2026-12-04)

Combined VIEWDBG+TOUCHDBG probe after PR #479: clicking "Create new vault" fires performClick once; the dialog subtree IS scanned by the materializer (99 nodes) — but the scan shows `node Landroid/widget/FrameLayout; h11964 vis=1 kids=2 frame=None` — **visible nodes with NO frame at all**. The dialog render flakiness root cause is now pinned: the dex layout propagation never assigns frames to the dialog's descendant chain in the failing runs. Mechanism: `layout_dialog_root` measures and virtual-calls `layout` on root and content only; deeper frames depend on the virtual onLayout/group_layout_fallback chain firing through dex dispatch (host builtin `onLayout` → group_layout_fallback assigns direct-child frames; grandchildren need the chain to recurse through each child's own layout). This chain is race-prone: when it completes, the dialog renders; when the fragment transaction/measure ordering straggles, children stay frame-less forever because nothing re-runs a layout pass that would reach them — the main-tree pass treats the dialog branch inconsistently (group_layout_fallback explicitly SKIPS children tagged P_POPUP_ROOT, so once attached the dialog subtree is excluded from the one recursive pass that would rescue it). FIX DESIGN (defined, not yet implemented): after the virtual layout calls in `layout_dialog_root`, run a host-side recursive fallback sweep over the dialog subtree: for every visible descendant lacking a nonzero frame, assign frames from measured dimensions with simple parent-relative vertical stacking (mirroring group_layout_fallback semantics). This is a pure fallback — it only fills nodes the proper machinery missed — so it cannot regress correctly-laid-out dialogs, and it converts the flaky render into a deterministic one. NOTE the same sweep must run BEFORE the hit-test can descend, so it also unblocks the cont.268 hit-descent leaf (zero-frame children can never be hit). Implementation target: new `ensure_subtree_frames(vm, root)` helper in view.rs called at the end of layout_dialog_root.

## cont.272 — dialog verification SOLVED + the great click-artifact unraveling (2026-12-04)

Massive unraveling of long-standing "flakiness" — three compounding artifacts, none of them runtime bugs:

1. **STALE COORDINATES (the big one)**: the computer tool's `left_click` does NOT generate CursorMoved events; ovelo's winit host reads pointer position from cursor state updated only on CursorMoved. Every bare click landed at the position of the last mouse_move — clicks "missing" were clicks landing at wrong logical coordinates. ovelo's coordinate conversion itself is exact (verified: screen x=550 → logical x=239 matches the linear mapping precisely). CORRECT PROCEDURE: `mouse_move coordinate=[x,y]`, brief wait, then `left_click` at the same coords. Years of "click noise" across all investigations were largely this artifact.
2. **MODAL SELF-DISMISS**: the create-vault button at logical (90,602) is BELOW the dialog frame (36,128)-(324,512); repeat open-clicks while a dialog is open are outside-taps that CORRECTLY dismiss the modal. Investigation sequences that clicked "open" repeatedly were creating then immediately destroying the dialog — read as flakiness for months.
3. **type vs key**: the computer tool's `type` action intermittently produces NO host key events (focus/mechanism dependent), while individual `key` actions generate reliable key events. Use `key` for verification-critical input.

With correct procedure the verified state of the runtime is far ahead of what investigating.md previously recorded: (a) the vault dialog RENDERS reliably once opened — #481/#482 frame sweeps confirmed working, screenshot-verified multiple times; (b) hit-testing descends into dialog content perfectly — clicks hit the exact TextInputEditText (h12647 password / h13652 confirm) with full correct frames; (c) keys reach the host and dispatch through scan roots. The remaining keyboard leaf was ime_view resolution ignoring focus (conn bound to ActionMenuItemView h4234) — FIXED in #483 (focus-driven). STILL OPEN: (i) the fragment-open straggle — sometimes the open-click inflates the dialog but dialog_show never fires; the androidx async fragment transaction nondeterministically stalls (separate leaf, not yet root-caused); (ii) end-to-end vault creation not yet completed in one clean run — every subsystem is now individually verified but the full chain needs a final clean pass once the straggle is fixed.

## cont.273 — dialog render delay + remaining host input-delivery flake (2026-12-04)

Final precision on the remaining keepassdx leaves after cont.272's unraveling:

1. **RENDER DELAY, not render failure**: with correct single-click procedure the full chain fires on the first try (performClick → dialog_show → measure → attach member=true) and the dialog RENDERS — but only after a multi-second delay (3-8s observed). Most historic "dialog never renders" observations were screenshots taken during the delay window, often followed by investigation clicks that dismissed the modal. The delay itself is a real perf leaf: the overlay materialize pass does not pick up the new popup root for several seconds — suspect the refresh short-circuit or gen propagation timing (popup registration happens in dex time; the host re-materialize trigger lags). Worth fixing: force a draw_gen bump or immediate re-materialize when layout_dialog_root attaches a new popup root.
2. **HOST INPUT-DELIVERY FLAKE (new top leaf)**: even with correct mouse_move-first procedure, roughly half of all clicks produce ZERO host events (no MouseInput in winit at all — not mis-coordinated, simply absent). Pattern suspected: clicks shortly after `type` actions or in rapid sequences get eaten. This is below ovelo (computer-tool/macOS event delivery) or in the winit host layer — needs direct investigation with inputdbg host-event counting per click. Until then, verification sequences need per-click confirmation retries, ideally checking the log for the expected hit line before proceeding.
3. Verified working end-to-end subsystems (each independently confirmed this window): dialog render, hit descent to exact EditText targets, focus assignment on edit hits, key event delivery to host and dex scan roots, ime_view focus resolution (#483).

## cont.274 — reflect.Array off-by-one root cause + true stub census (2026-12-04)

1. **#487 VISUALLY CONFIRMED**: counter's "Last changed at {timestamp}" now shows "Last changed at null" — the token-substitution engine fires (was raw literal before). Root cause chain fully proven: the pure-dex substitution library (no regex — z30.a matcher factory) uses `java.lang.reflect.Array.getLength`, which read args[1] as if receiver-padded; statics are receiverless (arraycopy convention + the sibling newInstance arm), so getLength always answered 0, every matcher became the empty matcher, and substitution silently no-op'd. LESSON: silent dex-library no-ops → decompile with jadx and audit the exact host-bridge methods the library touches; arg-convention bugs are invisible at every dex level.
2. Remaining counter timestamp leaf peeled one layer: substitution runs but the VALUE is null — `DateTimeFormatter.format` (`td.b(pdVar)`) returns null for pattern "yyyy-MM-dd HH:mm:ss", a java.time dex/host bridge gap (or the persisted pdVar deserializes null — distinguish by re-incrementing and watching the rewrite).
3. **TRUE STUB CENSUS methodology**: `[stubdbg] unresolved direct/static` lines are nearly useless for prioritization — they record dex RESOLUTION misses that then fall through to working builtins (Math.max 9k hits, MeasureSpec.* 48k hits — all implemented). The real signal is `[stub]` final-fallback lines. Counter boot census (true): VelocityTracker.addMovement 70, obtain/recycle 4, Activity panel-menu hooks 2 — a tiny, actionable list. The Drawable/StateListAnimator jumpToCurrentState family does NOT appear — already handled.
4. **#488 VelocityTracker implemented**: 20-sample ring + 100ms-window finite difference. Unblocks fling/velocity-gated swipe detection across all apps. NOTE for the rearchitected runtime: the CLI is now install-then-run (`ovelo install x.apk` once, `ovelo run <package>`); the new device-frame host window's input mechanics need re-verification — the counter swipe did not increment in one attempt (velocity zero at the time since the fix landed after; retest with the new binary).

## cont.275 — scripted input injection + focus-chain leaf pinned

**Scripted input injection (#491)**: `OVELO_INPUT_SCRIPT` bypasses the
flaky macOS CGEvent delivery entirely — deterministic tap/type/swipe in
logical coordinates through the identical dex dispatch path. First full
vault-creation script run: all 4 taps + 32 key events fired. Caveat:
script timing slips massively because guest dex executes INLINE on the
main thread inside the vsync closure — heavy dex work (dialog
inflation) blocks beats, so post-heavy-work events fire late but do
fire.

**Re-entrancy guard (#491)**: layout_dialog_root re-entered itself
through measure → dex onMeasure → set_text_value/invalidate → layout
request for the same root — infinite mutual recursion spinning the
worker at 100% CPU. This was the hard mode of the long-standing
keepassdx "dialog flake". Guard mirrors AOSP nested-layout no-op.
Verified: post-open CPU 100% → idle.

**Focus-chain leaf pinned (decisive)**: scripted taps hit the correct
`TextInputEditText` (h12654 password, h13657 confirm) but the same tap
logs `unhandled` — the view never CLAIMS the touch down, so focus is
never established, no input connection binds, and the 32 key events
fell through every path (zero commitText/input-conn lines). Root: base
`onTouchEvent` (view.rs ~5518) returns I32(0) for views without a
click listener — in AOSP an editable/focusable view claims the gesture
and requests focus + IME on down. FIX DIRECTION: claim touch for
focusable text-input views on ACTION_DOWN, set P_FOCUSED, bind the
input connection — then re-run the vault script end-to-end.

**Residual spin**: after the full script the process still went to
~98% CPU with no vault creation started (OK button listener=None) —
shape unknown, next suspect after the focus fix lands.

## cont.276 — EditText focus+claim fixed; key insertion chain verified to scan level

**#494 walk-level claim works**: taps on TextInputEditText now log
`edittext focus+claim` — focus lands. Structural gap behind #493's
insufficiency: the dispatch walk only invoked dex virtuals and click
listeners; material EditTexts bottom out in host View (no dex virtual
in chain), so the host base onTouchEvent arm never fired.

**Key insertion chain verified to scan level**: every scripted key now
logs `scan a0 codeNN focused_edit=Some(h)` — the focused editor is
found for every keystroke, so the classic skeleton insertion path runs.
Remaining unverified links: (a) whether the insertion actually commits
P_TEXT (fields render empty — could equally be a re-materialize gap on
popup roots), (b) OK button performClick listener=None — the dialog
button never got its dex listener wired, blocking vault creation
regardless of text state. NEXT: trace why AlertController button
listeners are absent (dex setOnClickListener traffic during inflation),
and probe P_TEXT mutation evidence (password entropy label is the
in-app proxy — it reacts to text watcher notifications).

## cont.277 — counter "null" leaf: resolution never reaches the map

MAPDBG probe (targeted map get/put key tracing) on counter:
- `put "timestamp"` fires on every reformat — the substitution input
  map IS built correctly with the formatted value.
- ZERO `get` operations ever touch the timestamp-carrying map — even
  with an unconditional print probe. The resolver never queries it.
- Yet the screen shows the token REPLACED by literal "null" — so the
  dex scan does run its resolution branch (`Objects.toString(apply(e),
  null)` in b40) and gets null out.
- Synthesis: `ln.apply` (dex) does `map.get((String) obj)` through
  INVOKEINTERFACE on java/util/Map — if interface dispatch of Map.get
  on a host-backed HashMap fails silently (E::Vm-class failure), the
  exception is swallowed by the catch in the scan (NPE/IllegalArgument
  /SecurityException → null) and the output becomes literal "null".
  NEXT PROBE: OVELO_MTRACE=defpackage/ln (and /mn) during a counter
  re-increment — if apply frames never appear, interface-invoke
  resolution of jdk interface methods on host implementors is the leaf.
- Side evidence: timezone lookups (PST/UTC/America_Los_Angeles, all
  hit=true) prove the formatting pipeline itself executes — the dex
  datetime library is alive; only the substitution lookup is severed.

## cont.278 — counter null leaf ROOTED AND FIXED (#497)

Full chain: substitution scan → ln.apply → map.get("timestamp") ran but
missed (hit=false) with eq=true. Deep probe: lookup key hash was
identity garbage (4525/5639/29485) vs content 55126294 — key_hash fell
back to identity for host/dex-instance string representations with no
resolvable dex hashCode, and the pre-filter skipped the equal entry.
Fix: content-hash whenever string extraction succeeds +
representation-independent string equality in map_key_eq. Regression
test included (142/142). Visually verified: "Last changed at
2026-12-04 06:13:53". Cross-cutting: every dex string-keyed map
lookup with dex-created keys was potentially corrupt — any
template/config/i18n lookup in any app benefits.

## cont.280 — vault-creation end-to-end: dialog-button wiring architecture mapped

The host SYNTHESIZES AlertDialog panel buttons (dialog_button creates
host Buttons; dialog_scan_buttons walks the dialog object graph for
android/os/Message objects with what=-1/-2 holding the app listener in
P_MSG_OBJ) and clicking invokes listener.onClick(dialog, which) then
dismisses. mtrace evidence: AlertDialog.onCreate enters exactly once
but installContent/setupButtons never appear — either R8-inlined into
onCreate and dying partway, or resolution failing silently. Either way
the dex panel never wires itself, making the host synthesis the ONLY
button path. OPEN: (a) whether the scan actually finds pos_listener for
the vault dialog — performClick listener=None is expected for synthetic
buttons (P_LISTENER is never set; the dispatch uses P_DIALOG_BUTTON_*);
(b) type events never observed firing — keydbg script prints zero in
both runs even with KEYDBG set, though touch events from the same script
fire fine — either the type-script parsing or the key dispatch path is
broken; (c) dialog inflation blocks the main thread for minutes making
script timing racy — kp13 fired all 4 taps, kp14 fired only the first.
The minutes-long inflation is itself a major performance bug.

## cont.281 — vault-creation input pipeline VERIFIED end-to-end (kp15)

Full scripted run (OVELO_INPUT_SCRIPT) with all debug flags, waiting
past the minutes-long inflation: ALL 8 touch events and ALL 32 key
events fired. Verified chain: (1) tap on password field hits
TextInputEditText h12758 → edittext focus+claim; (2) 16 key events
dispatch with focused_edit=Some(12758); (3) tap on confirm field hits
h13761 → focus+claim — focus correctly MOVES between fields; (4) 16
keys to focused_edit=Some(13761) — exact 16/16 split for "test1234"
into each field; (5) OK click hits synthetic button, dialog_scan_buttons
DID find the positive listener (h16463) and the dex onClick invocation
completed (result=true). REMAINING OPEN: whether insertion actually
wrote text into the fields (scan/dispatch verified, write-path
unverified) and whether vault validation passed — the log ends exactly
at the onClick completion with zero subsequent activity (validation
failure silent, KDF-heavy creation running without output, or listener
completion path dead — undetermined). The minutes-long dex inflation
blocking the main thread remains the top performance bug: script
events fire minutes late (though in order), making interactive use
impossible and verification glacial.

## cont.282 — crossword + Tuner re-verified

Both billthefarmer apps re-run fresh: crossword renders toolbar icons,
Letters count label, numbered anagram rows (green/yellow) — no startup
race observed in this run, compat entry 🟢 stands confirmed. Tuner
renders hamburger, Equal Temperament dropdown, scope/strobe areas and
the bottom slider — 🟢 stands.

## cont.283 — insertion write-path VERIFIED; vault chain mechanically complete

kp16 with the post-mutation print: `[keydbg] insert h12654 text="t"`,
`"te"`, `"tes"`… — the password field P_TEXT accumulates
character-by-character with routed=true (setText routing live), and
the confirm field h13657 receives its own 8 characters — 16 inserts,
perfect field separation. The ENTIRE input pipeline is now verified
end-to-end: tap → hit → focus+claim → key scan → focused_edit →
insertion write → watcher notification. Also closed: the
Drawable/StateListAnimator jumpToCurrentState family is already
implemented (cont.274 census — does not appear in the true
final-fallback census). REMAINING for vault creation: post-OK
validation/creation outcome — the dex onClick completes but no
subsequent activity is observed (validation failure silent vs
creation work invisible — still open).

## cont.284 — post-OK silence root cause: SAF platform gap (static evidence)

keepassdx's dex contains `android.intent.action.CREATE_DOCUMENT` and
`ActivityResultContracts$CreateDocument` — after password validation
the vault-creation flow launches the system SAF picker for the user to
choose the save location. ovelo has no SAF implementation: the intent
dies silently or startActivityForResult no-ops, and the app waits
forever for a result that never arrives. This explains the post-onClick
silence completely — the input pipeline is fully functional (proven in
cont.281/283); vault creation is blocked by a PLATFORM GAP, not a bug.
FIX DIRECTION: implement CREATE_DOCUMENT host-side — either a minimal
document picker UI or (pragmatic first step) auto-complete the contract
with a default `~/.ovelo/documents/` file URI delivered through the
activity-result dispatch, so apps depending on SAF can proceed. Note
the dex contract expects a content:// or file:// URI it can open for
write — the host must back that URI with a real writable file.

## cont.284 CORRECTION — CREATE_DOCUMENT is already implemented

android.rs startActivityForResult arm auto-completes CREATE_DOCUMENT,
OPEN_DOCUMENT_TREE and OPEN_DOCUMENT/GET_CONTENT/PICK against the
emulated external-storage root with immediate onActivityResult delivery
(and has a test). The cont.284 SAF-gap hypothesis is therefore wrong
in its simple form. Remaining possibilities for the post-OK silence:
(a) keepassdx never reaches the launch — validation or an earlier step
fails silently; (b) the AndroidX ActivityResultRegistry launch path
does not bottom out in the activity's startActivityForResult host arm
in ovelo (fragment/launcher routing gap); (c) Argon2 KDF runs but is
simply extremely slow in the interpreter; (d) the result delivery
reaches dex but the continuation coroutine never resumes. NEXT PROBE:
mtrace filter on the launcher/registry classes + CREATE_DOCUMENT intent
construction trace during the post-OK window.

## cont.286 — post-OK listener chain ALIVE; entropy storm is the perf smoking gun

kp17 (MTRACE=keepass): the OK click reaches the app's real dex listener
— `SetMainCredentialDialogFragment.onClick` + validation lambdas +
`access$getPasswordCheckBox$p` all execute. The input pipeline is
therefore proven all the way INTO the application's own logic — every
host layer is now verified working. Two more findings: (1) typing
reaches the app's text watchers — PasswordEntropy/getEntropyStrength
coroutines fire per keystroke and complete back on the main thread
(reactive chain fully functional); (2) PERF SMOKING GUN: the process
sits at 98% CPU with the mtrace tail dominated by repeating
entropy-calculation machinery (colorFromChar 35x/300 lines,
asyncResult coroutine objects re-created continuously) — either a
legitimate slow-drain backlog (16 keystrokes × expensive interpreted
entropy) or a coroutine re-dispatch STORM where async entropy work
reschedules forever. Distinguishing probe: count entropy coroutine
completions vs creations over a fixed window post-typing; if creation
never stops, it's a reschedule loop (coroutine-completion leaf), if it
stops, it's plain interpreter slowness. Either way this explains both
the minutes-long dialog interactions and the cont.275 residual spin.

## cont.287 — entropy storm REFUTED: bounded per-keystroke work, interpreter slowness is the perf root

Post-hoc counts on kp17: `getEntropyStrength$1` created exactly 16
times — one per keystroke — `asyncResult$1` twice, result objects 9.
Creation is BOUNDED, not a reschedule storm: the repeating tail is a
legitimate backlog draining slowly. The perf root is therefore plain
interpreter cost amplified by reactive fan-out — every keystroke spawns
a multi-coroutine entropy recomputation (getStringEntropy, zxcvbn-style
estimation, color mapping) that costs orders of magnitude more
interpreted than on-device. 72/113 post-OK lines being entropy residue
fits backlog draining, not a loop. OPEN: whether the backlog ever fully
drains (the persistent 98% residual spin suggests either an enormous
constant factor or a slow retrigger source — cursor blink invalidate →
watcher re-fire would be a true loop; unverified). PERF FIX DIRECTIONS:
(a) dex execution speed (AOT coverage of coroutine/math-heavy paths),
(b) watcher/entropy retrigger audit — cursor blink or layout passes
must not re-fire text watchers.

## cont.288 — validation structure mapped statically (jadx)

SetMainCredentialDialogFragment (decompiled): the positive button is a
builder.setPositiveButton DialogInterface.OnClickListener — exactly the
shape the host synthetic-button scan wires, and kp17 confirms
onCreateDialog$lambda$15$lambda$6 runs. Validation flow: reads
passwordView/passwordRepeatView via findViewById(R.id.password_view /
R.id.password_confirmation) on the rootView, then
validateAndApprove(passwordChecked, repeatChecked, keyfileChecked,
passwordChars, allowNoMasterKey, callback). OPEN verification points:
(a) findViewById by R.id must resolve on the dex-inflated tree — if
id assignment during inflation is off, the views read null/empty and
validation silently rejects; (b) passwordChars extraction —
PasswordEditView reads its inner EditText getText; insertion routed
through setText should be visible, but the exact getText path
(Editable/SpannableStringBuilder host bridge) is unverified; (c)
validateAndApprove is a VIEWMODEL call — its outcome travels by
LiveData/coroutine back to the fragment, so even a passing validation
needs the coroutine continuation to fire confirmMainCredential (line
607) — tying the final leaf back to coroutine-resumption health.

## cont.288 addendum — findViewById structurally sound

P_VIEW_ID is assigned during dex inflation from the XML android:id
attr (view.rs ~12419) and setId has a host arm; find_in_tree compares
view_id correctly. Verification point (a) is therefore structurally
implemented — if validation reads empty passwords the cause is more
likely the getText path (b) or coroutine continuation (c).

## cont.289 — getText path structurally sound; prime suspect converges to coroutine continuation

getText (view.rs ~5400) reads P_TEXT — the same pseudo the insertion
writes — and every call re-syncs the cached SpannableStringBuilder
StrBuf from current P_TEXT, so there is no editable-staleness leaf.
Verification points (a) findViewById and (b) getText are both
structurally sound. The validation-failure leaf therefore converges on
(c): validateAndApprove's outcome must travel back through
LiveData/coroutine to confirmMainCredential — the same
coroutine-resumption health question behind the orgzly navigation leaf
(#473). UNIFYING HYPOTHESIS: dex coroutine continuations that should
fire on the main dispatcher after a ViewModel/suspend computation are
the single remaining leaf for BOTH apps' post-interaction silence.
NEXT PROBE: mtrace the coroutine machinery (kotlinx/coroutines +
keepass viewmodel classes) in the post-OK window — does
confirmMainCredential or the viewmodel scope ever execute?

## cont.291 — password extraction chain audited: getChars implemented, length() is the next suspect

kp18 (MTRACE=kotlinx/coroutines): coroutine machinery is HEALTHY —
CoroutineScheduler$Worker findTask/pollGlobalQueues/trySteal all
active, CancellableContinuationImpl.dispatchResume/tryResume/
completeResume present, AbstractCoroutine completions fire. The
coroutine-continuation hypothesis weakens substantially. kp17
cross-check: validateAndApprove NEVER appears although lambda$6 enters
— so the lambda bails or silent-fails BEFORE the viewmodel call.
jadx: the lambda reads `editText.length()` to size the char array,
then `getText().getChars(0, len, cArr, 0)`. getChars host
implementation is complete and correct (cs_text extraction, utf16,
bounds checks). REMAINING SUSPECTS in order: (1) `length()` on the
EditText — if it answers 0 the array is empty and validation trivially
rejects regardless of insertion — CHECK whether the host/dex length()
path reads the same P_TEXT; (2) findViewById returning the WRONG view
instance (e.g. the outer PasswordEditView vs inner EditText) so
length/getText read a different object than the one insertion wrote;
(3) lambda$6 reaching validateAndApprove but mtrace missing it
(virtual-resolution artifact) — cheapest to rule out by checking
whether OTHER direct viewmodel calls appear in kp17.

## cont.291 addendum — extraction chain fully sound; leaf pinned to the validateAndApprove call boundary

`length()` host arm reads P_TEXT correctly. Decisive ordering evidence
from kp17+jadx: `access$getPasswordCheckBox$p` executes — in program
order that is AFTER the password getText/getChars extraction — so the
extraction completed without throwing and execution reached the
checkbox reads, one call away from validateAndApprove. The leaf is
therefore pinned to a razor edge: either (a)
getMSetMainCredentialViewModel returns null/stale and the invocation
NPEs (silent — the dialog-button dispatch swallows with `let _`), or
(b) the virtual call resolution itself fails with E::Vm. NEXT PROBE:
run with OVELO_TRACE_THROW=1 + the vault script and look for any throw
in the post-OK window — a NullPointerException/UninitializedProperty
right after the checkbox reads is the signature of (a); no throw at
all points to (b) or to validateAndApprove actually running and being
mtrace-invisible.

## cont.292 — TRACE_THROW probe: no validation exceptions; hypothesis (a) NPE eliminated

kp19 vault-script + TRACE_THROW: the only post-boot throws are (1)
JobCancellationException in PasswordEntropy coroutines — normal
structured-concurrency cancellation (each keystroke cancels the
previous entropy job), (2) emoji font-provider RuntimeException and
sqlite callback noise — both irrelevant. NO NullPointerException or
UninitializedPropertyAccessException anywhere near the validation
window — hypothesis (a) eliminated: the viewmodel getter does not NPE.
Remaining: (b) the validateAndApprove virtual resolution itself fails
silently as E::Vm (invisible to TRACE_THROW since it is not a dex
throwable — check with OVELO_VMTHROW/vmerr instrumentation in the
post-OK window), or the method DOES invoke and fails deeper inside the
viewmodel coroutine chain. ALSO NOTED: vmerr `onCreatePanelMenu
unresolved` — the activity panel-menu dex resolution leaf still
present (cont.274 census item — Activity panel-menu hooks were the #2
true-stub hit); worth fixing as a standalone census item.

## cont.293 — ROOT CAUSE FIXED: setOnShowListener was a no-op

jadx: the positive-button DialogInterface listener (lambda$6) is an
EMPTY placeholder — the real validation wiring happens in the ON-SHOW
listener (lambda$14): `alertDialog.getButton(-1).setOnClickListener(...)`
replacing the click with validateAndApprove/assignCredential logic (the
classic AlertDialog validation pattern). The host had setOnShowListener
in the no-op list — the listener neither stored nor fired, so the
validation wiring never engaged and clicks fell through to the empty
lambda (explaining "onClick result=true" with zero effect: the empty
lambda trivially completes). FIX implemented: P_DIALOG_SHOW_LISTENER
stored by a real host arm + dialog_show fires `onShow` after
materialization, mirroring AOSP. The downstream chain is already
correct: getButton→dialog_button_ref finds synthetic buttons, dex
setOnClickListener sets P_LISTENER, and the click dispatch checks
custom listeners BEFORE the synthetic dialog-button branch. Tests
160/160. Verification probe running; earlier probes show full input
chain healthy — this was the last missing link by static analysis.

## cont.294 — onShow fix landed but rewiring does not engage (kp21)

kp21 with the fix in the binary: the OK click STILL falls through to
the synthetic-button path (`dialog-button which-1 listener=16463` —
the scanned empty lambda) with no custom-listener precedence — the
onShow rewiring never landed a P_LISTENER on the button. Unverified
links in priority order: (1) does the dex `setOnShowListener` call even
reach the new host arm — androidx AlertDialog inherits through
AppCompatDialog/ComponentDialog and the registration may dispatch to a
different class key than the android/app/Dialog match arm; (2) does
the invocation site actually execute — the insert anchored at the
button-building tail of the show path, verify that path runs for
content-bearing dialogs and not only the synthetic fallback; (3) does
`getButton(-1)` return the SAME host object the click walk hits — if
the panel rebuilds buttons per layout pass, the rewired object is
detached and replaced by a fresh unwired one (P_LISTENER lost across
rebuilds — the scan-and-rebuild runs on every dialog_show/layout);
(4) does the onShow lambda itself throw before rewiring (silent
`let _`). NEXT PROBE: FRAGDBG+TOUCHDBG plus a targeted eprintln in the
setOnShowListener arm and at the onShow invocation — one run settles
(1)/(2)/(4) directly.

## cont.295 — onShow chain fully traced: dialog class mismatch was the final leaf

kp22 instrumentation results: (1) setOnShowListener arm hit —
registration lands; (2) firing onShow listener=16406 — the invocation
fires; (3) onShow result=FALSE — the dex lambda errors. jadx: the
lambda begins with `checkNotNull(dialogInterface, "null cannot be cast
to non-null type androidx.appcompat.app.AlertDialog")` — the host
allocated dialogs as `Landroid/app/AlertDialog;` regardless of builder
framework, so the check-cast to the ANDROIDX class throws and the
rewiring dies before getButton. FIX: the builder create/show arm now
mirrors the builder's framework — appcompat builders allocate
`Landroidx/appcompat/app/AlertDialog;`. This is the third and final
layer of the vault-validation leaf (registration storage + firing +
cast correctness). CROSS-CUTTING: every appcompat app's dialog casts
benefit.

## cont.296 — onShow still fails after the class fix; need the exception itself

kp23 with #512 in the binary: `onShow result=false` persists. Either
the cast still fails (the dialog may not come through the patched
builder path — DialogFragment creation may construct differently) or a
different statement inside the lambda fails (getButton returning 0 →
NPE on setOnClickListener; R.id resolution; any missing API). NEXT
PROBE IS EXACT: rerun the vault script with OVELO_TRACE_THROW=1 +
FRAGDBG and read the exception type+site in the onShow window — the
throw print names the precise failing point (ClassCastException =
class fix insufficient/path bypassed; NPE = getButton object problem;
anything else = missing API leaf).

## cont.297 — BREAKTHROUGH: exact exception captured; class fix WORKED, getButton null is the last leaf

kp24 TRACE_THROW captured the precise failure: the onShow lambda now
gets PAST the cast (the #512 class fix works — execution reaches the
rewiring!) and dies at +001b with `NullPointerException: null receiver
calling Button.setOnClickListener — arg=Ref(0)`: `getButton(-1)`
returns null. The invocation chain is dex-side: DialogFragment.onStart
→ onShow. Two candidate mechanisms, in order: (1) TIMING — the
dex-driven firing happens through the fragment lifecycle possibly
before dialog_show has materialized the panel buttons, so even a
correct lookup finds nothing; (2) OBJECT IDENTITY — the dialog object
the dex passes to onShow may not be the same host object whose panel
holds the synthetic buttons. NOTE the host-side firing (fragdbg
listener print) and the dex-side firing both occur — the NPE'd one is
the dex-side per the stack. NEXT PROBE: eprintln in dialog_button_ref
printing panel handle + children count + which ids present, plus the
dialog handle — one run distinguishes timing (children=0) from
identity (panel=0/missing). FIX SKETCH for timing: defer the actual
rewiring — or better, make getButton resilient by scanning the dialog
object graph for the synthesized buttons; for identity: canonicalize
the dialog handle through P_POPUP_ROOT.

## cont.298 — the real last leaf: dex getButton shadows the host arm and reads a never-built controller

kp25 decisive negative evidence: the dialog_button_ref instrumentation
NEVER PRINTS — the host arm is never even called. Reason: the dialog is
now an androidx-class object and androidx.appcompat.app.AlertDialog has
a real dex getButton implementation — virtual resolution prefers it
over the host base arm. The dex implementation reads mAlert's
mButtonPositive field — but the object is host-allocated, the dex
AlertDialog constructor never ran, no AlertController instance exists
in its object graph, so the field is null and getButton returns null —
exactly the NPE observed. This also explains why the
link_alert_controller_buttons injection never fires: there is no
controller instance to find from the host dialog. FIX OPTIONS: (a)
force host precedence for getButton when the receiver is a host dialog
with P_DIALOG_PANEL — contained but special-casey; (b) synthesize a
minimal AlertController object graph at dialog creation so dex field
reads resolve — architecturally cleaner, more work; (c) fix the root —
make dex installContent/setupButtons survive so the real wiring runs —
deepest, benefits everything. Recommend (a) now + track (c).

## cont.299 — getButton host-precedence fix insufficient as placed (needs dex-invoke-path interception)

The call_virtual interception (host dialog → host button lookup) is
correct but only covers HOST-initiated calls — the onShow lambda's
getButton is a dex invoke-virtual executed inside the interpreter,
which resolves the androidx dex override directly and never passes
through call_virtual. The fix as placed will not cure the NPE. The
correct interception point is the interpreter's virtual-dispatch layer:
when the receiver is a host-materialized dialog (P_DIALOG_PANEL or
P_POPUP_ROOT present) and the resolved method chain bottoms out in
androidx/appcompat AlertDialog.getButton, the host synthesis lookup
must win. NEXT WINDOW: find the interpreter invoke-virtual dispatch
(virtual table resolution in lib.rs ~6235ff) and gate the dex override
for host dialog receivers — or alternatively inject a minimal
AlertController object graph at dialog creation so the dex field reads
resolve to the synthesized buttons (option (b), architecturally
cleaner). The call_virtual interception is kept: it is correct for
host-initiated paths and harmless.

## cont.300 — getButton interception breakthrough: onShow result=true

- **Root cause of the kp24 NPE fully resolved**: the keepassdx vault dialog is a **dex-instantiated** `androidx/appcompat/app/AlertDialog` (Obj::Instance, not host) whose dex constructor ran — so the mAlert AlertController EXISTS — but the controller's `setupButtons` never populated the button widgets because host window materialization replaced the install-content pipeline. The dex `getButton` hop `mAlert.getButton(which)` answered null → NPE in the onShow validation rewiring.
- **Fix (#515)**: the interpreter's virtual-dispatch interception now fires for Obj::Instance receivers too — keyed on the `P_DIALOG_PANEL`/`P_POPUP_ROOT` pseudo which marks host-synthesized dialog panels (present on the dex instance because the host dialog_show/layout path writes it). Returns the host-synthesized button object directly, skipping the mAlert hop entirely.
- **kp28 decisive evidence**: `getButton dex-dispatch recv h16371 kind=instance class=AlertDialog panel=true` → interception fired ×2 → `onShow result=true` — the validation rewiring lambda completed for the first time ever. kp24's exact NPE eliminated.
- Residual question: whether validation/assignCredential completes end-to-end (vault file creation) — kp29 probe (KEYDBG added; kp28 lacked it so insertion evidence missing that run).

## cont.301 — vault validation end-to-end: ONE dispatch leaf remains

- kp29/kp30 full-flag probes: the ENTIRE pipeline now works up to the final click: (1) both taps hit the correct materialized dialog buttons/fields; (2) 16/16 key insertions accumulate "test1234" in BOTH fields; (3) getButton interception fires ×2 (positive+negative); (4) onShow result=true — validation rewiring lambda COMPLETED, replacing the positive button's click listener with the validate-and-approve lambda.
- **Final narrowed leaf**: the OK tap (145,485) hits the correct positive Button (h16462 at 96,462,200,504 — exactly spanning the tap point) but `ote=false` — the dex/host onTouchEvent chain does not consume the touch, so performClick never fires the validation listener. The print `act=221` is suspicious (not a valid MotionEvent action) — investigate whether the action marshalling or the clickable-state of host-synthesized dialog buttons is wrong. Host dialog buttons are synthesized in view::dialog_scan_buttons — check they are marked clickable / have the listener wired into the touch-consumption path.
- Next step: trace why onTouchEvent returns false for the materialized dialog button — one fix away from vault creation end-to-end.

## cont.302 — vault creation pipeline REACHES DatabaseDialogFragment

- kp30 decisive evidence chain, all confirmed in one run: OK tap → correct positive Button hit → **performClick FIRED with the validation listener** (`SetMainCredentialDialogFragment` lambda handle) → validation passed → `DatabaseTaskNotificationService.onStartCommand` invoked → `DatabaseDialogFragment$onCreate` coroutine body executing. The earlier `act=221 ote=false` print was a red herring: `act` prints the activity HANDLE not the action, and the fallthrough print is from the ACTION_DOWN event; ACTION_UP correctly consumed and dispatched.
- The `JobCancellationException` flood in PasswordEntropy/repeatOnLifecycle coroutines is benign lifecycle cancellation on dialog dismissal, not a failure.
- Remaining unknown: whether the kdbx file materializes — Argon2 KDF is memory-hard and interpreter execution is extremely slow (the known PERF item); the creation pipeline may simply take very long. Process still running at probe end; kdbx not yet present.
- Vault-validation leaf status: RESOLVED end-to-end through validation (the multi-session leaf chain — hit-test descent, focus, insertion, getButton null, validation wiring — every layer now proven working). Final artifact creation is a performance/external-completion question, not a correctness leaf.

## cont.303 — stub census + jumpToCurrentState scope assessment

- True final-fallback census rerun: remaining `Some(None)` no-op stubs are all minor (cancel×3, writeToParcel×2, onProvideKeyboardShortcuts×2, misc singletons). `jumpToCurrentState` no longer appears as a frequency-relevant leaf.
- Honest scope assessment: jumpToCurrentState/setState as a REAL feature is the stateful-drawable subsystem — StateListDrawable is currently host-modeled as a ColorDrawable stand-in (fastscroll path) or simple slot host object; correct semantics require parsing state-list XML state-index tables, view-state (pressed/focused/activated) propagation into drawables, and re-materialization on state change. That is a defined multi-session subsystem project, not a one-shot fix. Documented here as the honest status rather than a token gesture implementation.
- Vault creation completion: unproven at window end — the pipeline provably reaches DatabaseDialogFragment creation coroutine, then the log fills with benign lifecycle JobCancellationException; whether the creation coroutine itself completes (Argon2 KDF cost in the interpreter) or was itself cancelled is unresolved. Correctness of every input/validation layer is proven; artifact completion is open.

## cont.304 — soak verdict: creation coroutine STUCK, correctness leaf reopens

- 10-minute soak after kp30: log frozen at 944 lines, zero file writes, process alive but silent. The vault creation is NOT grinding Argon2 — it is stuck. The JobCancellationException flood is now suspect rather than benign: the creation continuation after validateAndApprove likely never resumes (coroutine scheduling/resumption gap — possibly the lifecycle-repeatOnLifecycle cancellation propagating into the creation scope, or the SAF CREATE_DOCUMENT auto-completion resumption never reaching the suspended coroutine).
- Next probe (defined): mtrace-filter `DatabaseViewModel|assignCredential|validateAndApprove|CreateDatabase` + the existing full flags; check whether (a) assignCredential is ever invoked, (b) the CREATE_DOCUMENT intent fires, (c) the continuation resumes after auto-completed SAF result. This isolates which of the three stall points applies.

## cont.305 — ROOT CAUSE of vault creation stall: Service superclass invoke resolution

- kp31 decisive evidence: immediately after performClick fires the validation listener, `DatabaseTaskNotificationService.onStartCommand` starts and dies at **+0004** with `dexrt.invoke.unresolved: Lcom/kunzisoft/keepass/services/LockNotificationServiceParam;.onStartCommand`. The service's dex superclass chain (`DatabaseTaskNotificationService` → `LockNotificationServiceParam` → … → host Service) fails resolution for the onStartCommand invoke — the entire vault-creation task dies on its fourth bytecode. This is THE leaf for vault creation completion — not Argon2 cost, not cancellation.
- The invoke is likely invoke-super or invoke-virtual toward the dex superclass which itself doesn't override onStartCommand, meaning resolution must continue up to the host-modeled Service implementation — the walker fails instead of falling back. Fix direction: examine resolve_virtual fallback semantics for the invoke-super path (line ~7473, fallback=false) — host-modeled superclass methods must resolve through the host hierarchy or to builtin arms.
- Probe-design lesson recorded: OVELO_MTRACE matches DECLARING CLASS descriptors — a method-name filter (`assignCredential`) matches nothing; use the class name (`SetMainCredentialViewModel`).

## cont.306 — invoke-super mechanism pinned via jadx

- Class hierarchy confirmed: DatabaseTaskNotificationService → LockNotificationService → LockNotificationServiceParam<T> (abstract) → NotificationServiceParam<T> → android.app.Service (host-only). The +0004 invoke is `super.onStartCommand` — none of the dex superclasses implement it; correct semantics resolve up to android.app.Service. The dex superclass walk breaks at the dex/host boundary (`def_loc_of` fails on host-only android.app.Service → unresolved) instead of falling back to the host builtin.
- Fix direction precise: in the invoke-super path (lib.rs ~7520), when dex resolution fails AND the method reference names a method implemented by a host-modeled android class, fall back to `call_builtin` the same way the invoke-virtual path already does (`Err(_) => return self.call_builtin(midx, &args, true)`). Alternatively make the virtual walker consult host hierarchy tables when the dex chain exhausts.

## cont.307 — crypto subsystem is the vault-completion blocker (verified chain)

- kp32 verified #520: vault creation progressed past `onStartCommand` to `DatabaseOutputKDBX.writeDatabase` — the KDBX serializer actually ran.
- kp34 verified #521: the SecretKeySpec→Key check-cast leaf is gone; creation progressed further into `attachStreamEncryptor` — which then died nested-unresolved on **`javax/crypto/CipherOutputStream` — entirely unmodeled** (zero host support). Full assessment: `javax.crypto.Cipher`, `Mac`, `CipherOutputStream` have hierarchy-table entries but NO implementation — no init/doFinal/update, no stream wrapper.
- Scope: the javax.crypto subsystem (AES-CBC/ChaCha20 Cipher, HMAC Mac, CipherOutputStream/InputStream wrappers, SecretKeySpec key material) — bounded, high cross-cutting value (every encrypted-storage/in-app-crypto app, plus KDBX vault creation). Rust aes/hmac/sha2 crates are the battle-tested backend. This is THE next implementation project for vault completion.
- Verified progression order so far: validation wiring (#515) → service super-call (#520) → key cast hierarchy (#521) → crypto subsystem (open).

## cont.308 — crypto implemented; next leaf is Provider dex/host boundary

- #523+#524 merged: Cipher AES-CBC PKCS7 + CipherOutputStream + hierarchy + roundtrip regression test (172/172).
- kp35 verdict: the original CipherOutputStream unresolved is GONE — creation progressed one layer deeper. New leaf: `org/bouncycastle/jce/provider/BouncyCastleProvider;.containsKey` unresolved. keepassdx bundles BouncyCastle as dex and uses `Cipher.getInstance(transformation, provider)` — the provider object is a dex instance whose `containsKey` is inherited from host-only java.util.Properties/Hashtable. Virtual dispatch on the dex subclass fails to fall through to host implementations — same dex/host boundary class as the Service invoke-super leaf (#520), but for virtual invokes inherited from host base classes.
- Fix direction: when virtual resolution on a dex receiver fails because the method is inherited from a host-modeled base (Properties/Hashtable etc.), the builtin fallback must dispatch keyed on the host family — currently the fallback exists (`call_builtin`) but evidently misses this path (either the ref class family matching or the receiver-kind gating). Instrument which arm-miss occurs, then extend.
- ALSO note: Mac.getInstance currently throws NoSuchAlgorithmException for unknown algorithms and ignores the provider arg — once provider plumbing exists, verify `Mac.getInstance("HmacSHA256", "BC")` resolves through the same path.

## cont.309 — kp36 verdict: #526 works; leaf is BigInteger interop breaking BouncyCastle init

- kp36 evidence: the Provider resolution leaf is GONE — BouncyCastle genuinely initializes (dex service-class loading runs). The creation coroutine (`DatabaseTaskNotificationService$onStartCommand$2.invokeSuspend`) now dies with `InternalError: cannot create instance of org.bouncycastle.jcajce.provider.asymmetric.EC$Mappings` — reflection instantiation of BC's EC mapping class fails because its static initializer hits `IllegalArgumentException: 'characteristic' must be >= 2` in `FiniteFields.getPrimeField` — a **BigInteger interop bug**: some BigInteger operation returns wrong values (zero/one instead of the prime) in dex BC math. Repeats 16× (once per keystroke-driven entropy/passwd path).
- Fix direction: audit host BigInteger operations against dex expectations — prime field constructors take a BigInteger characteristic; wrong values mean an arithmetic/conversion op is broken (likely candidates: value extraction in multiplication, bit ops, or string conversion). Instrument FiniteFields.getPrimeField argument values with mtrace on `FiniteFields` to see which characteristic arrives, then bisect the producing op. NOTE: EC math is irrelevant to KDBX — if the failure is confined to EC Mappings registration, an alternative is making reflection newInstance failures non-fatal per-algorithm (matching BC's own resilience) — but the BigInteger wrong-value bug is cross-cutting and must be fixed regardless.

## cont.310 — interface statics root cause + fix (#531)

- kp39 decisive evidence: `ECConstants` (BC dex interface) NEVER initialized — `valueOf(0)` never called though `<clinit>` needs it first; zero ECConstants mentions in the whole log. BigInteger construction/arithmetic all correct (mag bytes verified). The interface clinit machinery existed but was never triggered for interface statics.
- Root cause is a TWO-PART bug: (1) `find_field_by_name` walked only superclasses, never interfaces — so `canon_field` could not resolve `ECFieldElement.ONE` (child-interface/implementor reference) to the declaring `ECConstants.ONE`; (2) the sget/sput opcodes derived `owner` from the reference-side class rather than the canonical field's declaring class, so `ensure_init` fired the wrong clinit and statics reads/writes hit different maps even when resolution succeeded.
- Fix merged as #531: interface-transitive field resolution + `static_field_owner` helper; regression test `interface_static_resolves_to_declaring_interface` (174/174 green). Probe evidence after fix: complete ECConstants clinit sequence valueOf(0),(1),(2),(3),(4),(8) fires; `shiftLeft(192)` executes on a real receiver — vault creation now reaches actual EC point math.
- testdex gained `extra_fref` — undeclared field ids modeling inherited-reference field refs (dex field refs are symbolic).

## cont.311 — next leaf: compareTo never dispatched inside ECCurve$Fp.fromBigInteger

- kp40/kp41 evidence: signum returns correct positive (+1, parts=true verified with return-value instrumentation) yet `bigInteger.compareTo(this.q)` NEVER appears in mathdbg — zero invocations in the whole log — and the `x value invalid for Fp field element` IllegalArgumentException fires immediately after signum. Two surviving theories: (a) compareTo resolves to a phantom dex/interface method returning default 0 (so `0 >= 0` throws), or (b) the signum result never reaches the guest register correctly and `< 0` mis-evaluates (but object-returning ops demonstrably propagate, and int returns work in harness tests — so (a) is favored). kp42 probe with OVELO_RSLVDBG will decide: if compareTo appears as invoke-miss the builtin path IS taken (contradiction with mathdbg absence — meaning resolution "succeeds" somewhere wrong); if absent from rslvdbg, resolution found a dex target.

## cont.312 — compareTo shadow root cause + fix (#532); EC crypto now executes

- kp42 decisive evidence: rslvdbg shows `MISS compareTo(Ljava/math/BigInteger;)I … NO-DEF` falling back to builtins exactly like bitLength (which DOES reach math) — so the loss was inside the builtin chain, not resolution. Found: `universal()`'s catch-all compareTo arm (mod.rs) ran BEFORE `math::call` and answered every 2-arg compareTo with `natural_cmp` — string/slot comparison meaningless for BigInteger. `x.compareTo(q)` read 0 for all inputs → `0 >= 0` → `x value invalid` throw on every named-curve construction.
- Fix merged as #532: exclude `java.math` from the generic compareTo arm. kp43 probe evidence: compareTo now dispatches and returns correct -1; the x-value-invalid throw is GONE; BigInteger ops explode past **105,000 invocations** — real secp192r1 field arithmetic (multiply/add/shiftLeft/shiftRight/subtract modular-reduction cycles) executing inside vault creation. EC crypto correctness achieved in principle.
- New honest blocker identified: **interpreter throughput**. Argon2 (KDBX4 default KDF, memory-hard) plus EC scalar multiplication are pure-dex hot loops; in the bytecode interpreter each BigInteger op is fast but the dex instruction dispatch between ops dominates. Vault creation completion is a performance problem now, not a correctness one — ties into the long-standing interpreter-speed open item (AOT/JIT amplification is the real fix).
- mathdbg gained return-value instrumentation for signum/compareTo (merged with #532).

## cont.313 — CORRECTION: Argon2 is native, not interpreter-bound

- kp43 log evidence: `[jni] loaded lib/arm64-v8a/libargon2.so exports=58 onload=Some(...)` — keepassdx uses `NativeArgon2KeyTransformer.nTransformKey` JNI into the bundled native lib (plus libaes.so, 72 exports). Both load successfully in ovelo. The cont.312 "Argon2-in-interpreter performance wall" assessment was WRONG for keepassdx — the KDF runs at native speed.
- The observed 100%-CPU-no-log-growth stall after 105,987 BigInteger ops is therefore NOT Argon2. mathdbg itself (105k eprintln calls) severely distorted the probe. kp44 long probe running without mathdbg to find the true post-EC-math behavior: either completion, or a dex-native boundary stall to identify.
- Lesson reinforced: verify the implementation technology (native vs dex) before attributing performance walls — `grep -rn Native /tmp/jx-*/sources` and `unzip -l apk | grep .so` are cheap.

## cont.314 — valueOf static-arg bug (#533): THE EC non-convergence root cause

- kp44 analysis + unit tests decisive: `BigInteger.valueOf` is static (mathdbg production evidence `argc=1 args=[I64(1)]`) but the arm read `args.get(1)` — receiver-shifted indexing for a virtual call. Every valueOf(n) produced ZERO. BouncyCastle ECConstants ONE/TWO/THREE/FOUR/EIGHT — all dead zero. Modular reduction constants corrupt → EC point math spun non-converging at 100% CPU after 105k+ correct-looking ops.
- Explains the earlier mystery fully: validation compareTo results looked correct because curve coefficients are direct constructions independent of ECConstants; the loop spun because reduction primitives depended on the zeroed constants.
- Fix + five arithmetic tests merged as #533 (180/180 green): cross-limb borrows, negative signs, exact division, shift roundtrips, exact secp192r1 calculateResidue shape — the tests fail before the fix.
- Audit note: static-vs-virtual arg indexing is a bug CLASS — host arms reading args[1]+ on static methods silently zero. Worth a systematic grep audit of static factory arms across jdk/*.rs.
- kp45 probe (all of #531/#532/#533) running — first run where correct EC constants, correct compareTo, and interface clinit all hold simultaneously.

## cont.315 — VAULT CREATION COMPLETE: random constructor was the final leaf

- kp46 decisive: zero F2m check-cast errors; app logs `Database file saved SnapFileDatabaseInfo(fileUri=content://…/Documents/keepass.kdbx)`; valid KDBX file (03d9a29a magic) verified at `~/.ovelo/store/shared-storage/emulated/0/Documents/keepass.kdbx`. #534 merged.
- The `BigInteger(int numBits, Random)` constructor was silently producing ZERO because its (int, ref) shape is identical to sign-magnitude (int, byte[]) — args[2] read as array always yielded empty mag. F2m quadratic-equation solver needs random field elements; zero cascaded into wrong-typed elements and killed X962 binary-curve init inside the BC provider clinit.
- COMPLETE CHAIN across sessions: input pipeline → focus chain → dialog validation wiring (getButton interception) → service super-call resolution → key hierarchy → AES-CBC cipher streams → BC provider collections dispatch → BigInteger arithmetic → interface statics → compareTo shadow → valueOf static args → random constructor. Each layer peeled with probe-verified evidence.
- Retrospective lesson: three of the final four bugs were HOST ARM argument-convention bugs invisible without production-shape evidence (mathdbg argc). The static-vs-virtual indexing audit remains open as a bug class.

## cont.316 — static-arg audit follow-up (#535)

- Systematic scan of static factory arms across jdk/*.rs for receiver-shifted indexing: one real hit — `Cipher.getInstance` read the transformation at args[1]; static dispatch delivers it at args[0], so every request silently defaulted to AES-CBC parsing. Invisible because AES-CBC is the only implemented transform; fixed before it could mask algorithm/mode regressions. Other candidates were false positives (virtual receivers, multi-arg statics correctly indexed).

## cont.317 — SQLite hierarchy fix (#536), vault-open path unblocked

- kp46 post-creation evidence: the app progressed past vault creation into database open; every Room query died at `check-cast SQLiteQuery -> SQLiteProgram` in `FrameworkSQLiteDatabase$query$cursorFactory$1` (4 throws). Real AOSP hierarchy: SQLiteQuery/SQLiteStatement extend SQLiteProgram extends SQLiteClosable; the host table had all four flat. Fixed in host_supers.
- kp47 verification probe (post-fix): zero SQLiteQuery check-cast throws where kp46 had 4.
- Note: keepassdx package id is `com.kunzisoft.keepass.libre` (not .free).

### cont.317 addendum — kp47 clean run

- kp47 reproduced `Database file saved` twice with **zero `[throw]` lines in the entire log** — the vault creation flow now runs exception-free end-to-end. Minor open question: file mtime did not update on re-save (write may be buffered until stream close or deduplicated); the kp46 artifact remains the verified KDBX evidence. Worth one probe checking SAF stream close/flush semantics if app data proves stale.

## cont.318 — vault-OPEN chain: gzip/cipher/dex-stream bridging (#537) + Uri equality (#538)

- The KDBX open path nests gzip over cipher over dex HMAC-verifying streams (HmacBlockInputStream). Three compounding gaps closed in #537: GZIPInputStream implemented (eager full-input decompression — streaming pull-through impossible across dex layers), CipherInputStream read path (lazy full decryption through doFinal), and `stream_read_all` bridging host wrappers to dex stream implementations via virtual one-byte reads.
- #538: Uri equality by content — identity equality made SAF persisted-permission comparisons always fail, surfaced by keepassdx as "access to the file revoked by the file manager". Uri is a value type in every contract that matters.
- INPUT SCRIPT TIMING: probe evidence (kp51) indicates script ms offsets are RELATIVE TO THE PREVIOUS EVENT, not absolute from script start — sequence timing compounds.
- SAF picker UX note: the host NSOpenPanel requires double-click confirmation (first double-click selects+previews, second confirms); Choose button state unreliable. kdbx must exist in host-visible ~/Documents.
- Open verification in progress: kp51 (gzip fix, pre-Uri-fix) with TRACE_THROW to capture the full exception chain if load still fails.

## cont.319 — keepassdx vault-open chain: receiver-first dispatch merged; unlock-input leaf chain mapped (2026-12-05)

**Merged (d811ccba, direct push)**: receiver-first virtual dispatch in `call_builtin` — kotlin `Intrinsics.areEqual` invokes `Object.equals` (statically typed), and for host receivers the dex resolution walk finds no defs, so the declared class answered first via universal identity equality. UUID/Uri content equality never fired — the keepassdx cipher-UUID compare always failed with "UUID unrecognized" deep in `EncryptionAlgorithm$Companion.getFrom`. Now the receiver's runtime descriptor is tried first (JVM semantics), with declared-class and ancestor-chain retries as fallback. 185/185 tests. Evidence chain: `OVELO_UUIDDBG` showed `<init> 0x504371bfe6f2c131/0xff5afc6a210558be` — exactly the AES constant's representation — because `bytes16ToUuid` is pure-dex manual shifts applied identically on both sides; equality should have held, proving dispatch (not parsing) was the bug, and that `equals` was never entered at all.

**Unlock-input leaf chain (kp56-kp58 probes, all debug flags)**:
1. Unlock button click works END-TO-END: hit descent reaches `Landroid/widget/Button;` and `performClick listener=Some(...) class=MainCredentialActivity$$Ex...` fires — the dex listener executes.
2. Password entry is broken at TWO independent points:
   a. Hit-test descent at the password field (logical 145,209) never reaches the EditText: the unlock screen's layout frames are compressed — NestedScrollView 0,136-360,664 but children ConstraintLayout/FrameLayout end at y=378, MaterialCardView squashed to x16-140 (tap x=145 falls 5px outside). Layout/measure leaf — the same class of bug as the dialog frame=None family.
   b. Even where a connection exists, `commitText conn hNNNNN class=Landroid/view/inputmethod/InputConnection;` — the connection object is the BARE INTERFACE, not a real implementation; commitText resolves to nothing and returns false. Either `onCreateInputConnection` was offered to the wrong view (legit null) or the dex conn materialization failed and a bare fallback was synthesized.
3. `focused_edit=None` throughout: focus is never claimed because hit descent never reaches the EditText (leaf 2a).
4. Script-input timing: the injection clock is wall-time from process start, but events fire only when the run loop ticks — boot dex execution starves the loop, so taps fire late and can land on pre-transition screens (in kp57 the tap hit the vault-list RecyclerView because the unlock screen wasn't up yet). Repeating tap/type/unlock cycles in the script is the mitigation.
5. SAF picker reliable drive pattern: click the picker TITLE BAR first (window focus), then click the file row twice, then Return. cmd+shift+g path entry is unreliable when the window lacks focus. Bare clicks are frequently swallowed.

Probe cost note: each boot-to-unlock cycle is 8-12min wall time under concurrent-session load. The remaining unlock chain should be verified in this order: fix layout compression (2a) → focus claim → real conn or host-side commitText fallback (2b) → KDBX parse → entry list.

## cont.320 — editable rescue sweep added; deeper leaf: EditText absent from hit tree (2026-12-05)

Added editable rescue to `ensure_subtree_frames` (sweep covers ALL view_roots incl. activity content): a zero-framed editable inside a laid-out subtree gets its measured extent in the parent's content box. kp59 verification: NOT sufficient — the hit-test scan never even *tries* the TextInputEditText (zero `try h…EditText` lines across 151 tries), while internal pieces (StartCompoundLayout) appear with 0,0,0,0. The EditText is absent from the host pseudo-children tree scanned by both hit-test and sweep, or pruned by an invisible ancestor. Next leaf: trace the material TextInputLayout's dex-side addView of its EditText and why host child registration doesn't mirror it on the unlock screen (the creation dialog's fields DO register — insertion proven there in cont.31x). Also still open: bare-interface InputConnection fallback (`commitText conn class=Landroid/view/inputmethod/InputConnection;` — offered to a wrong/non-editable view or dex conn materialization failure).

## cont.321 — unlock screen is an ACTIVITY not fragment; form-tree linkage leaf refined (2026-12-05)

kp60/kp61 probes (VIEWDBG+FRAGDBG): the unlock flow is `MainCredentialActivity` — a separate activity, no fragments involved (only androidx ReportFragment lifecycle shim attaches). Form inflation VERIFIED correct: TextInputLayout→TextInputEditText build+attach internally (`attach h14332 -> parent h14320` etc.), with TextInputLayout ctor failing `DEX_UNSUPPORTED` (invoke.unresolved inside its 865-instruction ctor — material theme machinery) → host stub fallback. The scan-hit tree is a DIFFERENT structure (NestedScrollView→ConstraintLayout→FrameLayout+MaterialCardView+View) — the compressed/mislinked state means the form subtree never joins the displayed window content. Leaf refined to: WHY the LinearLayout form root doesn't link into the activity content frame (setContentView path or inner-include attachment). Handles are per-run — analysis must stay within one probe log. NOTE: vault URI now persists — SAF picker no longer needed, open-flow self-drives end-to-end.

## cont.322 — unlock flow chain verified end-to-end through decryption start (2026-12-05)

Major breakthrough chain (kp67-kp71 probes): `OVELO_PICKER_FILE` auto-completes the SAF picker without the osascript GUI panel (the historical blocker — zombie panels survive process kills). Chain verified: tap → startActivityForResult(OPEN_DOCUMENT) → onActivityResult → startActivity(explicit component) → pending launch → MainCredentialActivity instantiates and starts → unlock screen renders (screenshot `docs/evidence/keepassdx-unlock-screen.png`: password rows/toggles compressed to left edge, padlock graphic, Unlock button) → password input lands → key retrieval 874ms (native Argon2 JNI) → "Start decrypting database content...". Input leaf refined: unlock button clicks fire (performClick confirmed); password-field hits depend on layout compression — run-to-run variance in TextInputLayout ctor success (kp60 DEX_UNSUPPORTED vs kp71 clean). Instrumentation added: OVELO_ACTDBG (intent action/component tracing), invoke.unresolved errors now name the method. Disk-full (probe logs to 700MB+) was the target-binary corruption cause — prune logs.

## cont.323 — keepassdx progress-dialog dismissal chain mapped end-to-end (2026-12-06)

The entry-list input blackout root cause chain, fully decoded with jadx
static analysis + METHDBG runtime tracing (kp195-kp200):

**The blocking mechanism**: three `ProgressTaskDialogFragment` AlertDialogs
(`setCancelable(false)`, measured 288x222 at frame 36,209,324,431) stack at
GroupActivity startup and never dismiss. Every outside tap is correctly
consumed as a modal dismissal attempt (non-cancelable → stays open), so row
taps never reach the entry list. Hit-test/target-selection itself is fully
fixed (row inner clickable container at 8,168,352,216 is correctly targeted
when taps land at row-center coordinates — tap y150 hits the 6px padding
strip ABOVE the clickable area; use y176).

**The app-side chain (jadx)**: saveDatabaseInfo actions run through
`DatabaseTaskNotificationService` (bound service — binding verified working
end-to-end: onBind returns the real ActionTaskBinder, onServiceConnected
fires). executeAction structure: `withContext(IO) { async { action.run() };
withContext(Main) { asyncResult.await(); onPostExecute(result) } }`.
Completion notifies `ActionTaskListener.onActionFinished` →
`DatabaseActivity.onDatabaseActionFinished`. Separately,
`ActionTaskListener.onActionStopped` → DatabaseViewModel emits
`OnDatabaseActionStopped` → collector calls `progressTaskViewModel.hide()` →
second collector calls `stopDialog()` → `dismissAllowingStateLoss()`.

**Runtime facts** (METHDBG): resumeWith fires 5000+ times per run —
coroutine resumption machinery is generally ACTIVE, refuting the
universal-stall theory. `onFinishRun` fires, `onActionFinished` fires x2,
`onDatabaseActionFinished` fires x2 — **the withContext(Main)/await
completion cascade WORKS**. But `onActionStarted` NEVER fires (0),
`onActionStopped` NEVER fires (0), `hide`/`stopDialog`/`dismiss` NEVER
fire (0). Three "Database file saved" logs (saveDatabaseInfo is trivially
synchronous and completes — it is NOT a vault write; vault mtime never
changes). jadx shows NO listener-iteration call site for
onActionStopped/onActionFinished in the service (only Started/Updated) —
yet onActionFinished demonstrably fires, so jadx decompilation is partial
or finished arrives by another path; onActionStopped's invocation site is
unaccounted for.

**Open questions in order**: (1) where is onActionStopped invoked in the
real service code (possibly a finally block jadx dropped) — if it is inside
the same completion cascade that demonstrably works, why does it not fire;
(2) why is onActionStarted never observed despite actions clearly running
(listener registration timing? mActionRunning re-sync path?); (3) do the
three overlapping saveDatabaseInfo actions confuse the running-count so
stopped is never emitted even when everything else works. NOTE: probe
scripts can't run in parallel — CGEvent injection targets the focused
window; concurrent instances steal each other's input.

## cont.324 — action-completion dropout proven: 10 of 12 actions never finish (2026-12-06)

Upstream Kotlin source (github Kunzisoft/KeePassDX) decode + kp202 METHDBG
counts settle the mechanism:

**executeAction structure**: `mainScope.launch { executeAction(service,
onPreExecute={ mActionRunning++; broadcast START; listeners.onActionStarted },
onExecute, onPostExecute={ finished-iteration; finally{saveDatabaseInfo,
removeIntentData, updateSavingActionRunning, releaseTemporarilyDisableTimeout,
checkTimeAndLockIfTimeout}; sendBroadcast(STOP_TASK); mActionRunning--;
if(count==0) listeners.onActionStopped }) }` where executeAction =
`onPreExecute(); withContext(IO){ async{run()}; withContext(Main){
onPostExecute(await()) } }`.

**kp202 counts**: onActionStarted x12, onActionFinished x2, onActionStopped x0,
dismiss x0, saves x3, releaseTemporarilyDisableTimeout x1. Ten of twelve
actions never reach postExecute. `mActionRunning` therefore never returns to
0, `onActionStopped` never fires, `stopDialog` never runs, the non-cancelable
progress AlertDialogs persist forever and modally consume every outside tap
(the hit-test itself is fully correct — row taps at row-center coordinates
select the row's clickable ConstraintLayout precisely; the consumption is
correct modal behavior for dialogs that should already be gone).

**Anomaly**: saves(3) > finished(2) — saveDatabaseInfo runs in the `finally`
even when the try body throws, so at least one completion died by exception
inside the finished-iteration, skipping the decrement. And
releaseTemporarilyDisableTimeout x1 < finished x2 confirms a second
completion died mid-finally. Two distinct failure modes: (A) most actions
never reach postExecute at all (async work stall or Main-resume drop),
(B) completions that do arrive die partway through by exception.

**Next discrimination** (kp203 tokens): onActionRun/onFinishRun per action vs
started/finished counts — separates work-stall from dispatch-drop. Candidate
ovelo-level causes: synchronous broadcast delivery (STOP_TASK's receiver
calls unBindService inside the completion — AOSP would queue it), exception
in dex listener code propagating through host invoke boundaries, or guest
host-bridge suspension inside specific actions' run() bodies (Room writes,
file IO, missing bridges).

## cont.325 — leaf pinpointed: kotlinx IO pool never dispatches async action work (2026-12-06)

kp203 METHDBG decisive counts: onActionStarted x12 but **onActionRun x1** —
eleven of twelve actions never even begin executing. The async{run()} block
inside withContext(Dispatchers.IO) never dispatches; awaitPending x908 and
awaitReusability x2419 show the pending queue ballooning. The action logic,
the completion cascade, the listener machinery and the hit-test are ALL
exonerated — when a rare dispatch does succeed the entire chain completes
(onActionFinished fires, listeners run). This converges exactly with the
parallel session's kotlinx-resumption leaf: the CoroutineScheduler IO pool
in ovelo either fails to spawn/keep worker threads (cf. the flaky
guest-pthread-start segv observed in kp201) or loses tasks in its lock-free
queue under ovelo's atomic emulation. Practical effect for keepassdx:
mActionRunning never returns to 0 → onActionStopped never fires →
progress dialogs never dismiss → input blackout. Any fix to kotlinx pool
dispatch should unblock keepassdx, tasks.org and Material Files together.

## cont.326 — profiling-driven performance: sha256 was the hidden bottleneck (2026-12-06)

Technique: `sample <pid> 5 -file out.txt` on a live probe; the dex worker
thread is the one whose frames are dominated by `Vm::exec_frame` /
`Vm::invoke_inner`. During keepassdx decrypt+parse the hottest leaves were
ALL software sha256 (`rotate_right` 356, `sha256_digest_round_x2` 168,
plus schedule/msg/swap/load frames) inside the Rust `sha2` crate — the
crate gates its aarch64 hardware-SHA2 compress path behind the `asm`
cargo feature, which nothing enabled, so every digest ran the soft
implementation. Enabling it (ovelo-dexrt + ovelo-apk) measures 582→2577
MB/s (4.4×) in a 4096-byte-block microbench. KDBX4 verification is
sha256-heavy end to end (HMAC key derivation, per-block HMAC, hashtree
keystream seeds), so unlock/decrypt/parse all accelerate; `aes` 0.8
already autodetects armv8. Second win: `dbg_flag`'s thread-local RefCell
cache cost ~4% of the dex worker purely in TLS setup — replaced with a
process-wide atomic slot registry (flags are launch-time immutable).

Knock-on for the nested-group stall investigation: if parse slowness was
partly compute-bound on sha256, part of the "never finishes" observation
may have been infeasible-time rather than deadlock — the nested repro
probe after this fix discriminates.

## deferred — flaky guest-pthread startup segv (non-deterministic)

Observed once in kp201: `[mach-exc] type=1 code=(0x1,0x2c) pc=0x0` followed
by `[segv] pc=000000016efa162c` shortly after a burst of `[tls] guest
pthread start` lines — the faulting address 0x2c reads as a null+0x2c
dereference in guest code near the thread-entry trampoline. The probe
process died before the unlock phase; no reproduction in later probes
(kp202-kp206 same scripts and vaults). Non-deterministic; suspected race in
early guest-thread startup (TCB install vs first TLS use, or a transient
null in the pthread entry args). Impact is probe flakiness plus rare app
startup crashes. No human input needed — needs a reproducible instance
with `OVELO_TLSDBG`-class evidence before it can be fixed; recorded here
so future crashes with this signature get cross-referenced instead of
re-analyzed.

## cont.327 — instrumentation placement: private methods bypass METHDBG/KPDBG

The `[methdbg]`/`[kpdbg]` tracers live inside the non-null-receiver
virtual/interface invoke dispatch (`lib.rs` ~8046). Methods invoked via
`invoke-direct` — private methods like `DatabaseInputKDBX.readXmlElement`,
`endXmlElement`, `readDocumentStreamed` — do NOT pass through that path,
so METHDBG tokens naming them are unobservable (kp208 produced zero
counts despite the parse workload clearly being entered). This is an
instrumentation-coverage property, not evidence the methods never ran.
For parse-progress visibility use `OVELO_RAFDBG=1` instead: it traces
`XmlPullParser.next()` — an interface call that does pass through the
instrumented path — with byte positions (`[raf] next#N pos=P -> desc`),
plus a one-shot `END_DOCUMENT reached` marker. Positions map back to XML
elements by line/depth. Same caution applies to any future
private-method token chosen for METHDBG: prefer interface or virtual
methods as observation points.

## cont.328 — nested-group parse freeze: evidence chain and refuted theories

The nested-vault parse freeze is deterministic at byte-level precision:
the XmlPullParser event stream (259 events) advances cleanly through
Meta and the root group, then stops exactly at the nested `<Group>`
start (event 154) in every probe (kp207/211/213/214/215/216/217).
Method-entry tracing shows the handling sequence completes createGroup,
addChildGroup, setIndexInParent and enters setParent — then total
silence: no further method entries, no further parser events, CPU
pinned at 100%.

Refuted explanations, each with probe evidence:

1. Monitor/synchronized spin — monitors are no-ops in dexrt.
2. Resolution loop — the superclass walk is bounded (64 steps) and
   cached; setParent resolution completed (its entry was traced).
3. Measure parent/child cycle recursion — a re-entrancy guard added in
   measure_child logged zero cycles while the freeze reproduced.
4. Main-thread starvation by measure churn — rate-limiting layout
   passes to once per 2s (OVELO_LAYOUT_RATE_MS) left the freeze
   byte-identical. The measure churn is dex-side self-sustaining (it
   dominates samples even with passes nearly stopped) and coexists
   with the freeze but does not cause it.
5. xpp.next() blocking — text_advance is a trivial heap read, cannot
   park.

The surviving facts: the freeze window is tiny (between setParent entry
and the next parser event), the ops inside it are host-trivial except
dex execution of setParent itself, and sha256_compress stays hot in
samples during the freeze — continuous hashing whose caller is not yet
identified. The parse thread is presumed parked or looping in a path
invisible to method-entry tracing; direct per-thread dex-state
inspection is the next instrument.

## cont.329 — measure churn: the re-dirty feedback loop and the memo+guard counterattack

Evidence chain (kp216/kp220, MEASDBG+MLR instrumentation):

1. Measure volume is dex-driven, NOT host-pass-driven: with layout passes
   rate-limited to 2000 ms, only 2 passes ran in a 4-min probe while measure
   entries stayed flat at ~1100-1300 per log chunk — the dex-side measure
   cascade is self-sustaining independent of the host pass scheduler.
2. 94% of measure entries are duplicate (view,spec) pairs — one unlock-screen
   view measured 14544 times in kp216. Spec sequences are cyclic with period
   4 (UNSPEC-probe → E48 → E96 → E96 heights; widths E300→E61→E0→E96 then
   stable E96), which defeats the single-entry last-spec cache by design.
3. mark_layout_requested fires thousands of times per probe on static
   content: RecyclerView h2641 775+, ViewSwitchers, ActionMenuViews. The
   feedback loop: measure oscillation → frame/layout changes → RV rebinds →
   setText/addView → requestLayout → measure again.

Counterattack merged this round:

- Spec-keyed per-view measure memo (Vm.measure_memo) — cyclic spec sequences
  now hit memo instead of re-running the interpreter onMeasure chain.
  Invalidated per-view in mark_layout_requested (covers ancestors since the
  request walk propagates upward). Regression test:
  measure_memo_invalidated_by_layout_request.
- else-branch fallback group measure no longer runs on cache/memo hits —
  previously it re-measured children even when the parent hit cache, making
  the shallow cache nearly useless.
- Same-text setText no longer dirties layout — state-syncing dex rebinds
  re-set identical text constantly and each redundant requestLayout wiped
  memo entries up the ancestor chain.

Open: whether invalidation spam (addView/attach in RV rebinds — view.rs:15701
firing 850+ times/probe) still defeats the memo. kp221 validates the combined
effect. If memo-hit rates stay low, next leaf is the rebind driver itself —
why RV re-adds rows on a static screen (notifyDataSetChanged spam or
layout-feedback rebinding).

## cont.330 — measure memoization validated; OVELO_PICKER_FILE discovery

kp222/kp224 validation results (post memoization + same-text setText guard):

1. Memo hitting confirmed: kp224 printed hits=30000 misses=27112 at probe end —
   30k interpreter onMeasure chains skipped. Hit rate ~53%; misses split between
   legitimate first-time measures and continuing invalidation spam.
2. Idle-state churn is dead: measure count froze and CPU dropped to 0.0% when
   the app went idle behind the SAF picker (pre-fix: perpetual growth at 99.5%
   regardless of modals). Active-phase measure volume remains high — the
   rebind/addView invalidation feedback (RecyclerView 775+ layout-requests/probe,
   view.rs:15701 attach spam) still drives re-measure during interaction.
3. First-screen rendering visibly improved — Create/Open vault buttons properly
   laid out half-screen (previously broken black blocks).
4. OVELO_PICKER_FILE env var (host_pick_document, android.rs:10034) bypasses the
   native SAF choose-file panel — deterministic unlock probes now possible.
   kp224 reached the keepassdx unlock screen with picker bypass working (no
   panel, Unlock button rendered). Unlock-screen content rendering still mostly
   collapsed (password field invisible) — unclear whether memo staleness or
   pre-existing rendering gap; needs RAFDBG+FRAMEDBG probe next.

Open leaves (priority order):
- Invalidation spam root: why RV/adapter rows re-attach constantly during
  active phases (notifyDataSetChanged spam vs layout-feedback rebinding).
- Unlock-flow end-to-end with picker bypass: parse completion timing (was
  8-9min pre-fix under churn; memo should compress), row rendering, row-tap.
- Memo staleness audit: memo-hit skips re-measure of subtree — verify no
  visual regressions vs pre-memo baseline in rendering-critical apps.

## cont.331 — active-phase invalidation spam: callsite analysis and the guard wave

kp224 MLR-callsite analysis (post setText-guard): the spam leaders were
set_padding_state (~7000 requests/probe), set_gravity_state (~3300) and
setLayoutParams — all marking layout UNCONDITIONALLY even for same-value
writes. Dex rebind/state-sync re-applies identical values constantly, and each
redundant request invalidated measure memos up the whole ancestor chain.
Merged: change-guards on all three (padding 4-tuple compare, gravity value
compare, LP object identity via value_eq — mutated-then-reset LP is the
caller's requestLayout responsibility, matching Android recycling contracts).

Remaining known unconditional dirtying paths: dex-initiated requestLayout
itself (view.rs:7168 — legitimate but amplified by the feedback loop) and
addView/attach structural paths. Next measurement: kp226+ probes with the full
guard wave — watch memo hit rate climb past the 53% kp224 baseline and MLR
volume drop. Unlock-screen content collapse (password field invisible while
Unlock button renders) observed in kp224 — predates memoization (same symptom
in kp219-era screenshots), so not a memo regression; root still open.

## cont.332 — guard wave insufficient; unlock-screen collapse is the validation blocker

kp226 (full guard wave: setText/padding/gravity/LP change-guards + memo):
memo hits=12000 misses=11522 at 4min — hit rate ~51%, barely moved from the
53% kp224 baseline. Measures 24688 in 4min, MLR prints 105. The dirtying-
source guards did NOT substantially compress active-phase measure volume —
the feedback loop's remaining driver is structural (attach/detach cycles) or
dex-initiated requestLayout amplification, not same-value writes.

CRITICAL: parse never started in kp226 (0 RAF events at 4+min) because the
unlock-screen interaction is broken — password field renders collapsed/invisible
(screenshot evidence: dark screen, only Unlock button visible). The type-action
lands nowhere. THE UNLOCK-SCREEN COLLAPSE is now the validation blocker for
everything downstream (row rendering, row-tap edit flow, parse timing).
Pre-dates memoization (kp219-era same symptom). Suspect: zero-width EXACTLY
specs in the measurement chain (kp216 evidence: width spec cycling E300→E61→E0
— weighted LinearLayout first-pass zero-width measure whose corrective second
pass never arrives or arrives with the memo serving the zero result).
Next: FRAMEDBG probe mapping the unlock-screen TextInputEditText/TextInputLayout
measure chain; check whether the weighted-layout second pass fires.

## cont.333 — unlock collapse: layout-stage clipping, not measure (kp232/kp233)
- tilw-check fixup IS reached (fires 40x) but width floor can't help: the TIL is
  offered AT_MOST/0 — the offer itself is the collapse artifact, propagated DOWN
  from ancestors. Zero-width offers are partly NORMAL (LinearLayout weight first
  pass, ActionMenuView overflow) but here hit leaf content views too.
- OVELO_UNDEAD_SPEC experiment (rewrite AT_MOST/0 → UNSPEC at measure entry,
  merged env-gated): leaf content then measures nonzero (cur 89-100) yet final
  TIL frame stays 12x33 — the clip happens at LAYOUT time in the parent, not at
  measure. The circular chain: ancestor wrap measured narrow (padding-only 12px)
  before children could measure intrinsic — chicken-and-egg downward.
- Next hypothesis: fix must propagate intrinsic minimum UPWARD — wrap_content
  containers in the broken chain measured padding-only because at THEIR measure
  time the zero-offer hadn't been rewritten. Root cause still open: where the
  first zero/nonzero oscillation enters the chain (measure pass ordering).
- EditText sizes mixed: 264x96 healthy, 264x8/0x29/36x47 squished — same systemic
  circular wrap/match feedback documented in cont.332.
- Pivoted validation strategy: unlock+parse end-to-end already proven in earlier
  probes (kp219 post-parse evidence, entry-list screenshot milestone) — the input
  timing in kp224script may be mistuned post-perf-fix; treat visual collapse as a
  rendering bug tracked separately from downstream-flow validation.

## cont.334 — unlock input chain re-lit: typing WORKS, focus fallback works (kp235)
- KEYDBG decisive: `scan` finds focused_edit=Some(h) via the first_edit_text
  fallback; `insert` lines show progressive text "t"→"te"→…→"test1234" routed=true.
  The earlier "type lands nowhere" theory was WRONG — key injection reaches the
  password field even under the collapsed layout.
- CASDBG (kp234): the AtomicIntegerFieldUpdater machinery is HEALTHY —
  resolved=true across JobSupport/DispatchedContinuation/LockFreeTaskQueueCore
  updaters, CAS+get churning normally. ZERO inFlightTasks lines in the pre-parse
  phase (expected — actions not launched yet). Slot-mismatch hypothesis NOT
  supported so far; coroutine machinery itself operates.
- Remaining unlock leaf: whether the unlock BUTTON TAP at fixed script coords
  (304,600) still hits the button in the collapsed layout — the layout collapse
  moves/reshapes targets, so input-script coordinate drift is the prime suspect
  for parse not starting. Also: kp224script's early taps (45s/70s) were written
  for the native-picker flow; with OVELO_PICKER_FILE the picker never opens and
  those taps may mis-navigate (kp235 shows FileDatabaseSelectActivity lingering,
  "No default database to prepare").
- Next: (a) rewrite the probe script for the pickerless flow with waitidle
  markers instead of fixed timings; (b) INPUTDBG the unlock tap target
  resolution; (c) if the tap hits but parse still doesn't start, trace the
  unlock button's click listener dispatch.

## cont.335 — tapview merged + unlock chain fully validated; kotlinx evidence refined (kp239/kp240)
- tapview script command (kind=3) merged with regression test: coordinate-independent
  tap resolving a clickable/Button view by visible text at fire time, center
  accumulated up the ancestor chain in window space. kp239/kp241: unlock flow
  completes end to end (type → tapview unlock → "Start decrypting database
  content" → GroupActivity) despite the collapsed layout.
- TOUCHDBG kp238 decisive layout evidence: NestedScrollView frame starts at
  y=712 (fully below the 640-tall screen) because CollapsingToolbarLayout/
  MaterialToolbar over-measure to 712 — the whole unlock form is pushed
  offscreen. Toolbar chain frames show inconsistent coordinate spaces
  (parent-relative vs huge values like 1448,324) — layout positioning broken in
  the collapsing-toolbar chain. kp233 MEASDBG: CoordinatorLayout height spec
  flip-flops between EXACTLY/0 (x336) and EXACTLY/640 (x176) — zero-height
  spec dominates; origin still open (decor fitWindows subtraction suspect).
- kp240 kotlinx refined evidence: onActionStarted x12 / onActionRun x1 /
  onActionStopped x0 reproduced deterministically. CASDBG: ZERO inFlightTasks
  updater traffic — BUT atomicfu compile-time transformation inlines the
  field-updater logic in real kotlinx bytecode, so updater silence is expected
  and the slot-mismatch hypothesis is formally dead. methdbg caps not hit (753
  total). tryUnpark/tryCreateWorker genuinely never trace while signalCpuWork
  fires x17 — likely R8 inlining of small private methods (invoke instructions
  eliminated), so zero-trace is inconclusive there too. parkedWorkersStack CAS
  machinery actively churning (x217) — worker wakeup infrastructure operates.
  afterTask x202 vs dispatchWithContext x16 — tasks DO complete at high rate;
  the leaf narrows to in-coroutine resumption of the action bodies, not pool
  dispatch. awaitPending/awaitReusability ballooning (cont.325) supports:
  continuations queue but never get re-dispatched to completion.

## cont.336 — memo-provenance fix VALIDATED: toolbar chain un-collapses (kp242)
Root-caused the over-measure mechanism: MaterialToolbar/CollapsingToolbarLayout
measured heights adopted their AT_MOST offer wholesale (640/712) whenever the
re-entrancy skip or framework fallback produced the value instead of real dex
onMeasure — and the spec-keyed memo then CEMENTED the ballooned value for every
later pass (kp233 evidence: AT_MOST 640 offer → measured height exactly 640).
Fix: memoize only genuine dex-measured results (dex_ran gate), merged c99ab04b.
kp242 FRAMEDBG validation: MaterialToolbar 360x64 (correct actionBarSize),
CollapsingToolbarLayout 360x136/141 (was 712), NestedScrollView 360x576 @y136 —
the unlock form is back ON-SCREEN (was y=712, fully below the 640 screen).
Remaining collapse: TextInputLayout still 12x33/36x51 — the circular wrap/match
in the text-input chain is a separate narrower leaf.

## cont.337 — jumpToCurrentState census resolution: no-op is semantically correct
`Drawable.jumpToCurrentState`/`StateListAnimator.jumpToCurrentState` end any
in-progress transition animation and snap to the already-target state. ovelo
applies drawable/animator states instantly (no transition animations are run),
so there is never an in-progress transition to truncate — the existing no-op
stub is the correct semantics, not a missing feature. Closing the census item
as assessed-no-op-needed; the remaining value would arrive only with animated
state transitions, which is a separate large feature.

## cont.338 — entry-row structure decoded; thin-row leaf is measure-order, tapview fixed twice (kp245)
- rvdbg kp245 full tree decode: RV count=5 kids=5 frame 0,141,360,717 (healthy).
  Row = LinearLayout(8px!) > ViewSwitcher(8px!) > 2x MaterialCardView (one
  640-tall edit-mode card, one 156px normal card). The thin-row bug visible
  structurally: the 8px row containers fail to wrap their 156px card children —
  cards measured tall but the parent chain measured early (children zero) and
  never re-measured. FrameLayout/max semantics in group_measure_fallback are
  correct as written — the leaf is measure ORDER/invalidation, not arithmetic:
  no re-measure fires when async binding completes the card content.
- hit-test coordinate math verified CORRECT: ox/oy parent offsets accumulate
  down the walk, translation included — window-space consistent.
- tapview flaw #1 fixed: scan required the clickable view's OWN text — row
  containers are clickable-but-textless with labels in child TextViews; scan
  now aggregates descendant text.
- tapview flaw #2 fixed: first match could be an off-screen scrap/recycled row
  duplicate (Entry1 initially resolved y=736 below the RV viewport bottom 717);
  scan now collects all matches and prefers the smallest-y on-screen center.
- "Database opened" overlay persists in the entry list — suspected
  toast/snackbar dismissal gap; unconfirmed whether it blocks rows visually.

## cont.339 — clickview harness live; auto-lock interference discovered (kp247)
- clickview Entry1 fired in kp247 but the scan found NO matching view at fire
  time — correlated with `MainCredentialActivity` reappearing: keepassdx's
  TimeoutHelper auto-locks the database during the long post-parse window and
  the entry list is destroyed before scripted interaction lands. Validation
  scripting must either fire repeated attempts across the open window or the
  auto-lock must be out-paced (parse is now ~75s post-sha256-fix; entry list
  ready ~150s; lock timeout appears shorter than the tap latency budget).
- Frame coordinate-space inconsistency is now THE rendering/input leaf:
  hit-test arithmetic itself is correct, but mixed parent-relative/absolute
  frames in the RV subtree place rows outside their own viewport clip — no
  client-side math can compensate; the layout writer side must be made
  consistent (drive_dex_layout_pass vs dex-layout chain).

## cont.340 — BREAKTHROUGH: row tap → EntryActivity end-to-end (kp248)
- Rapid-fire clickview schedule (Entry1 x5 at 20s intervals post-unlock) beats
  the auto-lock race: the scan found the row container
  `Landroidx/constraintlayout/widget/ConstraintLayout;` (h401733) repeatedly
  and performClick dispatched — `EntryActivity (started)` appears in the log.
  Row tap → entry detail flow is PROVEN end-to-end for the first time.
- tapview-match instrumentation settled the coordinate-space question
  empirically: the unlock Button's stored frame is parent-relative
  (272,0)-(360,48) and ancestor accumulation added ~zero — the resolved center
  (316,24) MATCHES the rendered reality (button genuinely at screen top
  because the TIL chain is vertically collapsed). Hit-test coordinate math is
  consistent; the leaf is the TIL-chain measure collapse itself, not spaces.
- Font-metrics hypothesis checked and relaxed: measureText uses real bitmap
  glyph advances and getFontMetrics returns size-scaled heuristics — not a
  zero-stub. TIL vertical collapse (h 33-51 vs ~70 expected) cause still open;
  suspects: measure-order vs EditText height resolution inside TIL.onMeasure.
- Probe-hygiene note: input probes MUST NOT overlap — kp249 (MEASDBG, no
  script) overlapped kp248 and its idle vault-picker window polluted
  screenshots. Kill all ovelo-copy before launching any probe.

## cont.341 — EntryActivity reproduction + row-render gap visual evidence (kp250)
- kp250 (clean single probe, rapid-fire clickview) REPRODUCED the breakthrough:
  row ConstraintLayout found (h422755), performClick dispatched, EntryActivity
  started — deterministic scripting is now reliable.
- Visual evidence captured (docs/evidence/keepassdx-groupactivity-rows-invisible-kp250.png):
  GroupActivity renders toolbar title "Passwords (V2 - KDBX4.0)", "Database
  opened" overlay, orange lock FAB — but the entry-list content area is EMPTY
  dark. Rows exist in the view tree (clickview resolves them) yet never draw —
  the rendering leaf, not the input leaf, is now the visual blocker: rows
  measure thin (8px parent chain) and/or never re-measure post-bind.

## cont.342 — row oscillation caught red-handed (kp251 rvdbg)
- Rows measure CORRECTLY first (156px each, stacked y=0/156/312 — proper
  vertical RV layout), then a later pass RE-MEASURES the same rows to 8px
  slivers (y 0-8/8-16/16-24). The collapse is a re-measure event, not a
  first-pass failure — same signature as the TextInputEditText zero-height
  leaf (text leaf measuring height 0 collapses wrap_content parents).
- text_height_floor fix merged (one-line minimum for dex-measured text
  leaves, regression test text_height_floor_lifts_zero_measured_text_leaf,
  282/282). kp252 probe validates whether rows now hold their height and
  the TIL chain heals.

## cont.343 — measure systemic evidence (kp253-255)
- text_height_floor confirmed active (25 fires in kp253) — dex measures do NOT
  error (measure-err count zero in kp255), yet rows/edit views never log
  setMeasuredDimension — meaning their measure results come from fallback or
  memo paths, not completed dex passes.
- RV (h2657) measured height oscillates wildly: 0x3fffff33 (garbage negative
  masked into 24 bits — LinearLayoutManager arithmetic overflow), 0x240 (576,
  correct), 0x1b3 (435). The garbage pass poisons child measurement.
- memo-hit serves 360x0 for the root CoordinatorLayout — a dex-measured zero
  from an early pass (before async content) legitimately enters the memo and
  invalidation does not re-fire when content arrives: THE systemic leaf —
  the invalidation cascade does not reach memo-cached zero measurements.
- Rows measured correct 156px exactly once then collapse to 8px permanently;
  the stable state is the collapsed one.

## cont.344 — memo falsified as the row-collapse leaf (kp256 control)
- OVELO_NO_MEAS_MEMO=1 control probe: rows STILL collapse 156px -> 8px in the
  same once-correct-then-collapsed pattern. Memo cementing is INNOCENT — the
  re-measure genuinely computes 8px from content it sees as height-zero.
- Refined leaf: the first (correct, 156px) measure is the host fallback leaf
  measure (which reserves proper line heights); once the dex LinearLayout.
  onMeasure path takes over, content measures zero and rows collapse to
  padding-only 8px. measure-err count is zero — the dex measure COMPLETES but
  computes zero content height for bound rows. Suspect the dex-side text
  measurement integration inside TextView.onMeasure (Layout metrics seen by
  dex code), not the layout container arithmetic.

## cont.345 — dex-setText fall-through falsified too (kp257)
- OVELO_SETTEXT_DEX=1 experiment: rows STILL collapse 156 -> 8px. The
  dex-side mText population hypothesis is dead — even with real dex fields
  the re-measure computes zero content. Remaining suspects for the
  re-measure collapse: (a) the measured-height reads inside the RV layout
  pass use stale/masked pseudo bits (0x3fffff33-style garbage heights seen
  on the RV itself — the mask arithmetic), (b) the recycling rebind resets
  row state and the re-measure happens mid-rebind with empty content,
  (c) StaticLayout builder emulation does not propagate text/width into
  P_DATA so dex getLineCount/desired-height math degenerates.
- EntryActivity reproduction stays deterministic throughout (kp253/255/257).

## cont.346 — negative-clamp insufficient: corruption is pre-mask (kp258)
- 0x3fffff33 persists despite the setMeasuredDimension negative clamp.
  Decode: 0x3fffff33 == (-205 as i32) & 0x3fffffff — a negative result of
  spec arithmetic (UNSPEC 0 height minus ~205px of consumed space in the
  LinearLayoutManager) masked positive by the MeasureSpec mask BEFORE
  reaching setMeasuredDimension. The clamp at the store is therefore a
  no-op for this path. The real leaf is dex layout arithmetic reading
  not-yet-final dimensions and producing negative intermediate values
  that the spec mask then inflates — the same circular-measurement
  ordering problem noted in the spec-clamp comment.
- Rows still collapse 156 -> 8. Three falsifications complete: memo,
  dex-setText, negative-clamp. The leaf is the circular measure ordering
  itself — child measured dims read before they are final.

## cont.347 — COLLAPSE tracer pinpoints the writes (kp260)
- Row-content ConstraintLayouts collapse 156 -> 48 via completed dex
  setMeasuredDimension writes — the dex measure COMPLETES but computes 48
  for content that correctly measured 156 in an earlier pass. Also caught:
  MaterialToolbar 141 -> 64, ViewStubCompat/Guideline 640 -> 0.
- This is measure-time content dependence: the same row measures tall when
  bound and short when empty/mid-rebind. In AOSP layout only follows the
  final post-bind measure; the emulation lets the collapsed intermediate
  measurement reach frames. Fix direction: re-measure+re-layout must be
  driven after onBindViewHolder completes — the invalidation fires but the
  layout pass does not re-run for the rebound row (timing in the
  cooperative VM), OR the row measure must not be adopted while the bind
  is in flight.

## cont.348 — second-pass falsified too (kp261); leaf is dex-vs-fallback divergence
- OVELO_MEAS_SECOND_PASS=1: rows still collapse 156 -> 8 permanently.
  Re-measuring with final child dims does NOT heal — therefore the correct
  156 measurement almost certainly comes from the HOST FALLBACK leaf
  measure (which reserves proper line heights), while the dex
  ConstraintLayout/LinearLayout measure consistently computes the
  collapsed value for the same bound content. The leaf is inside the dex
  measure computation itself — what it reads (child measured dims, text
  metrics, or constraint solver inputs) differs from what the fallback
  assumes. Next instrumentation: per-row comparison log of measured
  heights as produced by fallback vs dex paths for the same handle.

## cont.349 — rows measure with DEGENERATE SPECS (kp261 decisive)
- Row measure specs alternate width EXACTLY/0 | EXACTLY/10 and height
  AT_MOST/3 — the rows never receive a sane constraint at all. AT_MOST/3
  height directly explains the collapse: content clamps to 3px + padding.
  Corrected earlier mis-inference: rows DO measure through the dex dispatch
  (handles differ per probe). The leaf is upstream: the LinearLayoutManager
  child-spec arithmetic computes degenerate specs from garbage remaining-
  space/dimension reads — the same circular-measure-ordering corruption,
  now pinned to the spec-composition inputs rather than the rows'
  intrinsic measurement.

## cont.350 — LP fix partial: width specs sane, height feedback circular (kp262)
- RV default LP now MATCH_PARENT width (regression test merged): row width
  specs improved to EXACTLY/360 — but rows STILL collapse 156 -> 8. Height
  specs show the circular feedback: once a row measures 48, the layout pass
  re-measures it at EXACTLY/48 and the collapse self-cements. The initial
  degenerate measurement still originates upstream (remaining-space
  arithmetic reading garbage during the RV layout pass).

## cont.351 — rowsmall tracer zero: collapse is not a dex-measure product (kp263)
- Zero rowsmall hits: the collapsed row heights are NOT produced by completed
  dex LinearLayout measures. Combined with COLLAPSE evidence (dex writes
  156 -> 48 on ConstraintLayouts DO occur) the row LinearLayout 8px frames
  must come from the LAYOUT pass reading degraded measured-height state
  (memo/stale/zero reads), not from fresh measurement. Next instrumentation:
  log getMeasuredHeight reads of row handles during layout passes — the
  corruption is in the read path or in what state persists, not in measure
  arithmetic.

## cont.352 — dampen partial: rows stabilize at 56px, oscillation tamed (kp264)
- OVELO_MEAS_DAMPEN=1: rows no longer collapse to 8px — they stabilize at
  56px (h9633 steady across 133 frames) with residual 8/56 oscillation on
  some rows. EntryActivity reproduction x3 in the same probe. The damper
  proves the oscillation-noise model but is not the clean fix: correct
  height is 156, achieved only in the first measurement. The steady-state
  dex measure genuinely computes smaller heights for bound rows — the
  remaining gap is real measurement error, not timing noise.

## cont.353 — UNIFYING LEAF: RV fill infinite loop starves everything (kp266)
- METHDBG on the nested-stall probe: the tail of the log is an infinite spin
  inside `LinearLayoutManager$LayoutState.next` — the RecyclerView fill loop.
  Rows measuring zero/degenerate height never fill the viewport, so the fill
  loop scrapes forever at 99% CPU — and because the VM is cooperatively
  scheduled, the decrypt/parse coroutine starves: the "nested-group parse
  stall" is not a parser bug at all but measure-churn starvation. The flat
  vault parses only because its lighter content completes in the gaps.
- This unifies three leaves: the thin-row collapse (cause), the active-time
  invalidate churn (same fill loop), and the parse/kotlinx starvation
  (symptom). Fixing the degenerate row measurement is the highest-leverage
  fix in the project.

## cont.354 — row heights CORRECT at 56px; draw leaf remains (kp267)
- content-height floor (42 fires): rows stabilize at 56px — re-evaluation:
  56px is the CORRECT row height (MaterialCardView 48 + margins 8); the 156
  measurements were the edit-mode card content. The degenerate 8px collapse
  is FIXED. EntryActivity repro x3 in the same probe.
- Visual: GroupActivity renders title + "Database opened" overlay but rows
  still do not draw despite correct heights/visibility — the draw leaf is
  now isolated from measurement. Also the overlay itself should auto-
  dismiss (kotlinx continuation leaf) and may cover the list.

## cont.355 — clip experiment kp268: partial confirmation
- OVELO_NO_CLIP=1 (env gate disabling child clipping in widget draw):
  unlock screen shows green Unlock button; GroupActivity shows additional
  previously-clipped chrome (orange toolbar element, "Lock" menu text at
  top-left) — ancestor clip chain culls legitimate content. Rows STILL
  not visible even unclipped, so row-invisibility has a second cause
  beyond clipping (content capture or overlay coverage).
- Row stack geometry confirmed correct: rows at y 0/56/112 in RV at
  (0,375,360,1996) — on-screen positions — leaf is purely paint-side.

## cont.356 — overlay cover hypothesis
- The "Database opened" overlay composites as a MATCH_PARENT overlay layer
  (guest.rs overlay path) — if its root carries a solid dark background at
  full-window size it covers the row list beneath regardless of row paint
  correctness. Rows at y375-543 logical sit exactly under the observed dark
  box. Snackbar should auto-dismiss via async callback (kotlinx leaf) AND
  should be small/bottom-anchored — both its persistence and size trace
  back to known leaves (kotlinx async starvation + measure collapse).

## cont.357 — no-overlay experiment kp269: overlay hypothesis REFUTED for snackbar
- OVELO_NO_OVERLAY=1 removed the white-covering overlay but the
  "Database opened" dark box REMAINS — it is inline activity content,
  not a popup overlay. Row-invisibility is not overlay coverage either.
  The dark box itself may be the snackbar inline at wrong geometry, or
  the entire content region rendering with wrong background. Rows'
  paint-side leaf remains open: candidates now (a) row canvas capture
  empty (text ops never captured), (b) rows paint with identical
  foreground/background (dark-on-dark), (c) row materialization reuses
  stale zero-size capture (cache_fresh logic keeps 0x0 ops forever).

## cont.358 — rows DO receive text; rebind churn is the unifying root
- TEXTDBG kp270: row TextViews receive "Entry1"/"Entry2"/"Entry3" —
  text-content hypotheses eliminated. "Entry1" appears on multiple distinct
  handles over time: rows are perpetually re-inflated — the RV rebind
  churn (fill-loop non-termination) recreates them endlessly. Painting
  never stabilizes because materialize samples transient recreation states.
  Root fix target: the rebind feedback loop itself.

## cont.359 — dampen-default kp271: layout visibly shifted, churn persists
- MEAS_DAMPEN default-on: window now shows a large orange vertical strip
  (left edge) + small white element — previously-unseen content painting —
  evidence that stabilized measurements change what reaches the frame.
  Rows still not visible; measure churn still ~966 dispatches per 2000
  lines. The strip is likely a legitimately-sized view (FAB/row element)
  now holding its measure but mis-positioned — layout positioning of
  stabilized views is the next audit target.

## cont.360 — rows PAINT with no-clip+dampen (kp275)
- Cross-probe (kp274) proved entry-title handles materialize WITH text —
  materialization is not the leaf. With OVELO_NO_CLIP=1 + dampen-default,
  a segmented orange/white vertical strip paints along the window's left
  edge — row content reaching the frame for the first time, but squeezed
  to ~30px wide at x≈0 instead of 360px rows. Two leafs remain:
  (1) ancestor clip chain culls correctly-positioned rows (clip rects
  accumulate per ancestor; collapsed ancestors cut descendants);
  (2) row composite width/position wrong in host layout — width collapse
  in the host pass despite correct dex frames.

## cont.362 — mis-sized panel covers rows; kotlinx dismiss is the correct fix
- posdbg kp277: rows layout at correct positions; the "Database opened"
  panel is inline dex-positioned content measuring 248x364 — a mis-sized
  snackbar covering the row area. Correct fix is the auto-dismiss async
  path (kotlinx leaf); size collapse is secondary.

## cont.366 — main-queue flood identified: TextInputLayout$3 self-reposting (kp283)
- drain histogram kp283: TextInputLayout$3 executes 2886x on main — a
  self-reposting runnable flooding the main queue; DispatchedContinuation
  resumes only 8x. Worker unparks resolve 98/98 (kp280) — the scheduler
  wake machinery works; the flood is the starvation driver.
- Coroutine resume evidence: resumeWith fires 2577x (kp282) — resumes
  ARE executing — so the leaf is not resumption mechanics but either
  ping-pong re-dispatch without progress or the awaited IO operations
  themselves stalling mid-chain. The main-drain pinning of cur_thread
  is correct (run_on_main pins main_thread_h).
- unpark RESOLVED evidence + run_on_main pinning eliminate the scheduler
  layer; remaining suspects: (a) animator-type self-reposts (TIL$3)
  starving timing-sensitive continuations, (b) the measure/layout
  invalidation feedback generating the re-posts in the first place.

## cont.367 — width dampening VALIDATED: full-width layout restored (kp284)
- Width collapse dampening: the app background now paints the full window
  width (was a ~62px strip) — the 360→100→12 width ratchet is broken.
  The mis-sized "Database opened" panel still covers the center content.

## cont.368 — Toast geometry pinning + panel identity resolved

- Toast pinning merged (walk recursion skips popup roots; pinned frame re-applied per sweep): correct for real toasts, but kp285 validation shows the "Database opened" panel is NOT a Toast — `toast` appears 0 times in the probe log. Panel is a Snackbar whose auto-dismiss depends on kotlinx coroutine resumption (leaf 5).
- Toast pin fix remains valid hardening (popups must not be inflated by the activity measure pass).
- Queue flood: `TextInputLayout$3` self-reposts 2886x on main while coroutine continuations execute only 8x — the flood starves continuations. Next fix: per-runnable-instance repost cap in the main drain (continuations are distinct objects, so a per-object cap doesn't affect them).

## cont.369 — Repost cap validated: flood is not the sole blocker

- kp286 (repost cap default 400): visual unchanged — "Database opened" Snackbar still covers the row area, onActionRun 0x (previously 1/12, within variance). TextInputLayout log noise reduced but the Snackbar still never dismisses.
- Conclusion: the main-queue flood is real but NOT the root cause of coroutine continuation starvation. The continuations (DispatchedContinuation instances) must be failing to resume for a deeper reason — candidates: (a) resumeWith fires but the continuation's state machine hits a stubbed/unsupported API and never completes, (b) the completion path that would dismiss the Snackbar (SnackbarManager callback) is itself a stub, (c) the delay-based dismissal uses coroutine_sleepers that never get promoted.
- Next probe should use OVELO_DRAINDBG=1 + count actual TextInputLayout reposts vs continuation executions to verify the cap engages, then trace the snackbar dismiss path specifically: SnackbarManager/Handler postDelayed with 2750ms duration — check whether delayed_runnables promotion reaches it.

## cont.370 — Flood hypothesis DEAD: main queue is idle at steady state

- kp287 DRAINDBG: `pass#900 q=0 fcb=0 sleepers=2 minwake=43873 mindelayed=-1` — the main queue is EMPTY, zero frame callbacks, only 2 long-sleep coroutines (app-lock timeouts counting down normally). Nothing is starving anything. The TextInputLayout repost storm (1877 log lines) happens during layout churn but is NOT what blocks continuations.
- repost-cap drops = 0 — cap never engaged even at 400, meaning TextInputLayout$3 reposts go through a path OTHER than enqueue_runnable (likely enqueue_runnable_delayed via postDelayed, or distinct instances). Cap is ineffective as implemented — either extend to delayed path or revert.
- Massive simplification of the kotlinx leaf: coroutines DO work in general — unlock/decrypt/parse/GroupActivity-load all complete, requiring many successful resumptions. The failure is narrow: specific continuations never resume. Prime suspects now: (a) Dispatchers.IO worker-attributed continuations specifically (main-attributed ones work — that's how UI updates happen), (b) the DispatchedContinuation resume path losing the task when the worker thread's park/retire logic misclassifies it.
- Next: trace ONE failing continuation end-to-end — pick the snackbar dismiss or a single onActionRun — with targeted logging of dispatch→enqueue→drain→invoke for IO-attributed tasks specifically.

## cont.371 — Next-window starting points (context banked)

- kotlinx dispatch sites: jdk/mod.rs:853/862 (dispatch→enqueue_runnable main=true), :952/:971 (delayed), :3138 (Main dispatcher). The IO dispatcher dispatch must be near :3138 — audit what `on_main` value IO-attributed continuations get and trace one failing IO continuation end-to-end (dispatch→enqueue→drain→invoke) with a targeted handle filter.
- repost-cap: extend to enqueue_runnable_delayed or revert — currently ineffective (0 engagements).
- All other state through cont.370 in this file; memory entries synced.

## cont.372 — Panel identity RESOLVED: it's the progress UI, not Toast/Snackbar

- `DatabaseTaskNotificationService` line 162: `mProgressMessage = new ProgressMessage(R.string.database_opened, ...)` — the panel text is the INITIAL progress message. The visible panel is the progress-task UI (dialog fragment/updater) that never updates or dismisses because the progress-notification chain (service → ActionTaskListener → fragment dismiss) stalls.
- kp288 METHDBG: full action cycle onStartRun→onActionRun→onFinishRun completes for the load action — actions DO run end-to-end. The kotlinx machinery (real dex HandlerContext + CoroutineScheduler) is largely functional; afterTask 1290x confirms mass task execution.
- The earlier "onActionRun 1/12" is likely a downstream symptom: subsequent actions require row-tap interactions that fail for drawing/measure reasons, not coroutine failures.
- Shim-preemption hypothesis examined and weakened: `universal` shims fire only after dex resolution fails, so dex-implemented CombinedContext.get etc. run correctly. `executeAction`/`withContext` did NOT appear in METHDBG — needs verification whether the tracer misses static suspend invokes or the path differs.
- Next leaf: progress-task registration/update chain — registerProgressTask binding, notifyProgressMessage firing, ActionTaskListener delivery, fragment dismiss. Probe with METHDBG=notifyProgressMessage,dismiss,onPostExecute,registerProgressTask,hideProgress,updateProgress.

## cont.373 — LIFECYCLE FLAPPING: the unified churn leaf found and fixed

Evidence chain (kp290/kp291):
- `invokeSuspend` 4200x with `DatabaseActivity$onCreate$1$1` alone at 115x — repeatOnLifecycle-style collectors restarting constantly
- `childCancelled` 1898x — mass cancellation churn
- `onActionStarted` 12x vs `onActionFinished` 2x — actions start but few complete
- `onChanged` 0x but `emit` 1635x — observation is StateFlow-based; collection loops run but never settle
- Mechanism: `send_lifecycle_events` re-delivered ON_CREATE/ON_START/ON_RESUME on every invocation. ON_CREATE targets CREATED — re-sent to a RESUMED registry it moves state DOWN, then ON_START/ON_RESUME move it back up: one full flap per call. Each flap cancels every repeatOnLifecycle collector (childCancelled) and restarts it (invokeSuspend). The perpetual cancel/restart storm starves legitimate completions and destabilizes the whole coroutine landscape.
- Fix merged: state-aware delivery — read getCurrentState().ordinal() first; deliver only events whose target state (CREATED=2/STARTED=3/RESUMED=4) is strictly above current. Lifecycle.State ordinals: DESTROYED=0 INITIALIZED=1 CREATED=2 STARTED=3 RESUMED=4.
- kp292 validating: expect invokeSuspend/childCancelled counts to collapse, onActionFinished to rise, possibly rows/progress to settle.
- Also established: full action cycle completes for load (onStartRun→onActionRun→onFinishRun); service binding/start chain works; METHDBG's blind spot hypothesis void (invoke_inner hooks all invokes) — executeAction never appears in trace yet its effects fire, likely because suspend-function continuations invoke under different resolution; treat as tracer artifact, not evidence.

## cont.374 — Lifecycle fix validated: coroutine landscape stabilized

kp292 metrics vs pre-fix: invokeSuspend 4200→238, childCancelled 1898→4, onChanged 0→37 (LiveData observation chain revived). onActionStarted 12x / onActionFinished still 2x. Visual unchanged: "Database opened" panel persists, rows invisible — the completion/dismissal last-mile is a separate leaf. Evidence: docs/evidence/keepassdx-lifecycle-fix-kp292.png.

## cont.375 — Nested vault stall isolated: genuine decrypt-path bug, not KDF cost

- pykeepass opens BOTH vaults in 0.2s each (flat7: 1 group/3 entries; nested1: Root>Sub nested, 1 entry) — KDF is weak/fast, so the multi-minute stall in ovelo is not computational cost.
- kp292 (flat7): 199 log lines follow "Start decrypting" — parse constructs the node tree (setLocationChanged methdbg), GroupActivity appears. kp293 (nested1): exactly 1 line after decrypt start, nothing ever again — decrypt produces no output and no error.
- Since decryption is structurally independent of group nesting, candidates: (a) the decrypt/parse continuation chain loses a wakeup mid-stream for this particular byte layout (both are tiny — different padding/chunking), (b) inner-stream cipher divergence, (c) gzip decompression path of the content stream. Next: probe nested1 with crypto-path methdbg filter (Cipher/argon/ChaCha/inflate/GZIP) to find the last live call.
- Also this window: lifecycle flap fix validated (cont.374). Dialog dismiss chain: stopDialog never runs because the ProgressTaskViewModel completion state never reaches the activity observer — DatabaseActivity observes and calls stopDialog → dismissAllowingStateLoss (0 hits). The service-side onActionFinished DOES fire 2x, so the break is between DatabaseViewModel emission and activity collection OR the actions that should hide the dialog aren't among the 2 that finish.

## cont.376 — Post-lifecycle-fix visual unchanged; completion leaf remains

kp294 (clean probe): "Database opened" panel persists, rows invisible. Lifecycle fix improved coroutine metrics dramatically but not the visual/functional leaf. onActionFinished still 2/12 — the withContext(IO) completion round-trip is the core remaining functional defect. Evidence: docs/evidence/keepassdx-post-lifecycle-panel-kp294.png.

## cont.377 — Action funnel decisive: 12 started, 1 body runs, 2 finish

kp295 funnel: onActionStarted 12x / onStartRun 1x / onActionRun 1x / onFinishRun 1x / onActionFinished 2x. 11 of 12 service actions never execute their bodies. `DatabaseTaskNotificationService$onStartCommand$2.invokeSuspend` NEVER appears in invokeSuspend traces — the mainScope.launch coroutine body does not run for service-launched actions, while activity-scope collectors DO run (their invokeSuspend counts are high). No exceptions anywhere — silent dispatch loss, not crashes. Caveat: onActionStarted count is inflated by checkAction re-notifications (it re-fires per state check while mActionRunning>0), so the true distinct-action count is smaller; row taps may also fail upstream (drawing leaf) so several entry actions possibly never even launch. The interaction chain compounding means the DRAWING leaf (rows invisible + panel covering them) is the true bottleneck for downstream validation — prioritizing it.
||||||| 48482d39

||||||| parent of a393a8f7 (docs: hit-test leaf redirected — kindSet aggregation refuted (cont.331/373))

## cont.373 — hit-test leaf REDIRECTED: kindSet aggregation refuted as the mechanism (k9nd1)

Decisive nodedump comparison across navigation (K-9, script taps at 10/13/16/19s,
7 dumps across the run): pointer-input modifier nodes (SuspendingPointerInputModifierNodeImpl,
ks=17) are present in EVERY dump including the post-navigation ones, and the head-of-chain
aggregateChildKindSet carries bit16 (pointer-input kind) in every chain that contains one —
pre-nav AND post-nav alike (head ag values 31 = 0b11111 etc., verified bit arithmetic).
The cont.256 structuralUpdate/kindSet-propagation theory is therefore REFUTED: the entity
tree the nodedump walks is structurally correct for hit-testing at all times. Remaining
suspects, in order: (a) hit-dispatch traverses a different root/tree than the rendered one —
the object-identity-mismatch pattern already proven twice in the typing write-path saga
(internal copies diverging across navigation); (b) withinLayerBounds geometry — entities
never positioned in the hit path, though near-origin clicks hitting nothing argues against
simple coordinate displacement and placement obviously runs (rendering is correct);
(c) isAttached/placed-state gates inside the hit-test entity scan failing post-nav.
Next experiment: identity-pin the root object — log the AndroidComposeView.root object id
at nodedump time AND inside the hit-test dispatch entry, comparing across navigation.


## cont.378 — multi-activity compositing hypothesis DEAD; rows DO materialize (kp296)

- **Window switching works**: CLI main.rs:1404 `*this = h2` correctly rebinds to
  GroupActivity on startActivity; the kp296 visual toolbar ("Passwords (V2 -
  KDBX4.0)" + Lock menu) IS GroupActivity's own chrome — the orange field is
  GroupActivity's theme background, NOT the unlock screen leaking. The
  multi-activity compositing leaf is closed as dead.
- **Rows materialize with real content** (kp296 mtrldbg): AppCompatTextView
  nodes carrying entry data — "user1"×8, "user2"×8, "user3"×4, "Root"×5,
  "Modified"×13 — materialize repeatedly with vis=1 and plausible frames
  (e.g. 50x20 for a small label, second column at y-offset 16). Row content is
  NOT missing; the leaf is purely in final composite ordering/coverage.
- **Zero mtrldbg lines reference the progress panel** ("database"/"progress"
  case-insensitive = 0 hits) even though the "Database opened" panel visibly
  renders — meaning the panel reaches the screen through a path that does NOT
  materialize its text via the standard walk (popup/overlay compositing or a
  DialogFragment window whose decor bypasses the activity walk). The overlay
  popup-skip hardening (guest walk) does not cover it.
- **stopDialog/dismiss remain 0 hits in kp296** even post-lifecycle-fix —
  the completion-notification chain (service → listener → fragment observer
  → stopDialog) still never fires; the lifecycle-flap fix restored LiveData
  onChanged (37x) but the final dismiss segment needs its own trace.
- Next concrete steps: (a) METHDBG trace ProgressTaskDialogFragment dismiss /
  DialogFragment.dismissAllowingStateLoss / FragmentManager transaction
  removal to find where the chain breaks; (b) verify whether the panel
  materializes as a popup root (popup_view_roots census in a probe build);
  (c) FRAMEDBG capture of the composite order — confirm rows paint UNDER the
  panel or are skipped entirely.
||||||| c4b305e1
||||||| parent of 868c1ada (docs: hit-test leaf narrowed to selection/dispatch internals (cont.333/377))

## cont.377 — hit-test leaf redirected AGAIN: withinLayerBounds passes 96% post-nav (k9wlb1)

MTRACERET probe on withinLayerBounds across the nav sequence: 403 evaluations,
386 true — and the post-navigation third of the log shows 129/135 true, statistically
identical to pre-nav. Combined with cont.373 (entities exist, bitmasks correct post-nav)
the hit-test leaf narrows decisively: the geometry is fine, the entities are fine, the
machinery runs — the break is inside the hit-test's entity SELECTION/dispatch internals:
either (a) the HitTestResult distance/layer comparison discards valid hits (the
sort/dedup math — long-packed distance encoding is bit manipulation heavy, a prime
dex-fidelity suspect), (b) the hit entity's pointer-input dispatch never invokes the
handler (onPointerEvent not reached even though the hit succeeded — the "no job launch"
evidence of cont.256 is consistent with EITHER no-hit OR hit-but-dispatch-broken), or
(c) the tree the hit-test walks is a stale copy (identity mismatch — untested).
Next experiment: MTRACERET on the hit-test result insertion/sorting methods
(HitTestResult, hitInMinimumTouchTarget, distanceToMinimumSquareWithin) plus
PointerInputModifierNode.onPointerEvent entry — discriminates (a) vs (b) directly.

## cont.378 — hit-test leaf OVERTURNED: pointer events reach clickable entities post-nav (k9hit1)

MTRACERET on the hit-test/dispatch internals across the nav sequence refutes the
core cont.256 assumption. Evidence: AbstractClickableNode.onPointerEvent fires 24×
in clusters correlated with every tap including the post-navigation level-2 taps
(log-fraction clusters 0.71-0.74, 0.83-0.86, 0.96-0.98 for the level-2 tap train);
SuspendingPointerInputModifierNodeImpl$PointerEventHandlerCoroutine.awaitPointerEvent
fires 12× in the SAME clusters — the pointer-input handler coroutines exist, run, and
await events post-nav. dispatchPointerEvent fires 90× spanning the whole run. The
hit-test, entity selection, and event delivery ALL WORK post-navigation. The leaf is
therefore downstream of delivery, in gesture completion or navigation: (a) UP/Release
events may not reach post-nav (gesture never completes — press without release), (b)
the clickable's gesture coroutine suspends forever at awaitRelease, or (c) the click
fires but navigation delivery breaks (the cont.68 channel-consumer leaf). Level-1 nav
works, so the machinery is fundamentally sound — discriminating experiment: trace the
PointerEventType of delivered events per tap (Press vs Release presence post-nav) and
the clickable's click-invocation site. If Release never arrives post-nav, the failure
is in the input-script UP generation or the motion-event action mapping for later taps.

## cont.379 — level-2 leaf: coordinates excluded by dense grid sweep; leaf is real (k9-after-grid)

Coordinate calibration ruled out as the level-2 failure mechanism: after successful
level-1 navigation, a 15-tap dense grid (x ∈ {140,178,220} × y ∈ {180,200,220,240,260})
covering the "Add an email account" pill under any plausible logical→capture transform
(pill capture bounds x138-330/y286-326 → logical x105-251/y~195-231 at the measured
1.311 horizontal and ~1.106 vertical content scales, center ~(178,213)) produced ZERO
navigations. Combined with cont.378 (pointer events DO reach AbstractClickableNode
entities in per-tap clusters post-nav) the leaf is confirmed real and confined to
gesture completion or downstream: press arrives, but the click never fires or the
navigation never happens. Prime suspect, unifying with the typing write-path saga:
the clickable's gesture coroutine receives Press but its awaitRelease continuation
never completes the gesture — the same coroutine-resumption family proven in
cont.290-296 (which was bypassed for typing by snapfast host acceleration but cannot
be bypassed for gestures). Alternative: Release/UP events never generated or delivered
post-nav. Discriminating experiment: trace PointerEventType of delivered events —
if Release arrives at the entity, the coroutine is the leaf; if not, the UP event path.
Note tapview is classic-view-only (compose text invisible to view_center_by_text) —
it silently no-ops on K-9 and cannot be used for coordinate-independent compose taps.

## cont.380 — REFRAME: the first tap works — failure is post-first-gesture, not level-2-specific (k9-onetap)

A SINGLE level-1 tap at (173,480) navigates to Add Account — one tap suffices,
no double-tap needed. So the gesture machinery is fully functional for the first
post-boot gesture, and the "level-2 leaf" reframes: after the first successful
gesture+navigation, ALL further taps fail to complete gestures (15-tap grid,
cont.379). This is no longer obviously navigation-state-specific — candidates:
(a) per-navigation breakdown: recomposition post-nav kills the gesture coroutine
machinery (the cont.256-264 session-scope family — dead scopes after recomposition,
same root as the typing write-path), (b) time/ordering-dependent: the input
pipeline's later events misordering (UP arriving before DOWN processing completes —
redrive/looper-bypass ordering issues documented in cont.263), (c) the first
navigation's teardown cancels something global (the ForgottenCoroutineScope ×31
disposal noise of cont.256 — one of those scopes may own the shared pointer-input
machinery). Discriminating experiment: tap "Sign in with Thundermail" FIRST
(no level-1 tap) — if it navigates, first-gesture-is-fine confirmed independent
of target; then a second tap anywhere tests the post-first-gesture death directly.

## cont.379 — dismiss chain traced app-side; kp297 input race noted

- **App-side dismiss chain fully mapped** (jadx): DatabaseActivity.onCreate
  launches a lifecycleScope collector on
  `progressTaskViewModel.progressTaskState` (StateFlow); emissions
  `ProgressTaskState.Show`/`Hide` call startDialog/stopDialog; stopDialog is a
  plain call to `progressTaskDialogFragment.dismissAllowingStateLoss()`. There
  is NO other gate — if the collector coroutine runs and the StateFlow emits
  Hide, the dialog dismisses. kp297 METHDBG evidence:
  `DatabaseActivity$onCreate$1$1.invokeSuspend` DOES run (the collector body
  starts), so the remaining leaf is upstream: does
  ProgressTaskViewModel.progressTaskState ever emit Hide — i.e. does the
  service→listener→viewmodel completion notification fire? Next trace target:
  ProgressTaskViewModel.setValue/emit + DatabaseTaskNotificationService
  listener callbacks (notifyActionFinished/stopAction) with METHDBG.
- **kp297 input race**: the probe never left FileDatabaseSelectActivity
  (GroupActivity 0 hits, log frozen at 6.2KB) — the 45s file-list tap missed,
  same script that worked in kp296/kp248. Input timing is flaky across runs;
  consider keying probes off view presence (tapview file entry text) instead
  of fixed ms offsets when scripting the file-picker step.

## cont.380 — full progress-dialog dismiss chain mapped (jadx)

Chain (all verified in jadx sources):
1. `DatabaseActivity.onCreate` launches TWO lifecycleScope StateFlow collectors:
   collector A on `DatabaseViewModel.actionState` — maps
   OnDatabaseActionStarted/Updated→`progressTaskViewModel.show(msg)`,
   OnDatabaseActionStopped→`progressTaskViewModel.hide()`,
   OnDatabaseActionFinished→error handling + `onDatabaseActionFinished(db)`;
   collector B on `progressTaskState` — Show→startDialog(), Hide→stopDialog().
2. `stopDialog()` = `progressTaskDialogFragment.dismissAllowingStateLoss()` +
   null the field (DatabaseActivity.java:365).
3. `DatabaseViewModel` registers ONE `ActionTaskListener` on
   `DatabaseTaskProvider` (DatabaseViewModel.java:110-131); service-side
   completion calls provider → viewModel.onActionStopped →
   `mActionState.setValue(OnDatabaseActionStopped)`.
So dismissal needs: service fires onActionStopped (funnel said 1x in kp295)
AND collector A emits Hide AND collector B calls stopDialog. kp297 showed
`DatabaseActivity$onCreate$1$1.invokeSuspend` running, so collectors DO start.
The remaining unverified segment is setValue→StateFlow delivery to
collecting coroutines post-lifecycle-fix (onChanged restored 37x suggests
delivery works — watch kp298/kp299 METHDBG for
stopDialog/dismissAllowingStateLoss now).

## cont.381 — kp299: input delivered but unlock screen never appears; busy-spin regression suspected

- INPUTDBG proof: script taps ARE dispatched (`touch x=271 y=602 a0 t=45s
  returned`), so input delivery works. But `tapview "unlock" -> None` — the
  unlock view lookup finds nothing at t≈166s: the file-entry tap never opened
  the vault this run. `clickview Entry1 fired` lines are unconditional harness
  fires, not evidence of row presence.
- Process sits at 100% CPU with the log frozen (~2.2KB) — a busy spin during
  FileDatabaseSelect/unlock phase. kp296 with the SAME script reached
  GroupActivity on an older binary; /tmp/ovelo-copy was refreshed from
  target/debug after concurrent-session commits. Either a regression in
  current main (measure/repost churn in the file-picker/unlock phase) or
  nondeterministic startup race. Next: bisect by re-running kp248 script on
  this binary 2-3 times; if consistent, diff concurrent-session commits since
  kp296's build for measure/scheduler changes. The UriUtil permission-check
  repetition in the log tail suggests a permission/SAF rescan loop may be the
  spin itself — check who calls checkUriPermission repeatedly.
||||||| 508ab456
||||||| parent of 3ed1923e (cli: tapgap primitive + gap/miss experiments — trigger is first successful gesture (cont.381))

## cont.381 — miss-then-hit + gap experiments: trigger is the first SUCCESSFUL gesture; timing not the leaf (k9-after-miss/k9-after-gap)

Two discriminating experiments: (1) a preceding MISS (tap at empty (30,600)) does NOT
kill anything — the following Get-started tap still navigates. The death trigger is
therefore the first successful gesture (or the navigation it causes), not tap count or
time in the input pipeline. (2) tapgap 300/450ms on the pill post-nav (new tapgap script
primitive, explicit down→up gap) still does NOT navigate — the down/up-collapse timing
theory is refuted at least to 450ms (the dispatch-loop race documented in the hold
primitive comment is not the mechanism). The leaf is confirmed as: first successful
clickable gesture/navigation breaks subsequent gesture completion, with events still
reaching clickable entities (cont.378) and handler coroutines alive. Prime remaining
suspects: (a) the clickable's gesture state machine stuck — press received, release
processed, but the click invocation/debouncing broken in dex (the gesture logic runs
on snapshot state reads — the snapfast host acceleration only covers getValue/setValue
for STATE objects; gesture bookkeeping in compose uses snapshot-mutating collections
or the same coroutine resumption path that trapped typing writes), (b) PointerInputReset
mis-firing on nodes that stay attached. Next probe: MTRACERET on the clickable's
click-invocation site + PressInteraction emission (press/release bookkeeping).

## cont.382 — UNIFYING THEORY: dead-scope gesture starvation, consistent with all evidence

Reconciling the apparent contradiction between cont.256 (the lazy pointerInputJob launch
never happens post-nav — no PointerEventHandlerCoroutine.<init>) and cont.378
(awaitPointerEvent DOES fire post-nav in tap clusters): the post-nav awaitPointerEvent
fires are plausibly ZOMBIE coroutines — pre-nav handler coroutines on detached nodes
still suspended at their await point, occasionally resuming when events pump through
stale chains — while the NEW post-navigation clickable nodes' onPointerEvent receives
events (proven) but the lazy `coroutineScope.launch` of the gesture job never fires
(no <init> — cont.256's observation stands). Mechanism: the launch goes through the
modifier node's RememberedCoroutineScope — the same scope family proven to die at
recomposition in the typing write-path saga (cont.256-264/268): the scope is either
the cancelled pre-nav scope or a fresh scope whose dispatcher never resumes
continuations. Launch into a dead scope silently no-ops the gesture job: press
arrives, nothing processes it, no click. This unifies: (a) first gesture works
(pre-navigation scopes alive), (b) every post-nav gesture dies regardless of target,
coordinates, or timing, (c) events verifiably reach the entities, (d) the typing
write-path failure (same root, bypassed only because snapfast host-accelerated the
state reads — impossible for gestures). TESTABLE PREDICTION: PointerEventHandlerCoroutine
<init> count is zero post-nav while onPointerEvent fires (already consistent with
cont.256+378) — and the coroutineScope the launch uses has a cancelled job post-nav.
Direct experiment: trace Job.isActive/job-state reads on the node scopes across
navigation, or the kotlinx launch funnel (BuildersKt.launch → the dispatcher's
enqueue/dispatch). THE FIX direction is the coroutine dispatcher/resumption machinery —
the deepest leaf in the project, shared with the typing write-path's root cause
(which snapfast bypassed rather than fixed — the dex-level record-chain item in
cont.296's follow-ups).

## cont.382b — tapview resolves but gesture completion broken; clickview workaround probe

- kp301 INPUTDBG: `tapview flat7` RESOLVES correctly (row ConstraintLayout
  0,0,360,48, center (190,399)) and the touch dispatches — yet the unlock
  screen never appears (`tapview unlock -> None`). So the vault-open failure
  is NOT view lookup or coordinates — it is gesture completion post-dispatch,
  matching the concurrent session's "post-first-gesture" leaf (their
  cont.380-382). Input pipeline end-to-end probes are blocked on their fix.
- Workaround probe kp302: use `clickview` (direct click-path invocation,
  bypasses hit-testing entirely — main.rs view_click_by_text) for the file
  entry, unlock button and rows. If kp302 reaches GroupActivity, the
  dismiss-chain METHDBG trace (onActionFinished/onActionStopped/stopDialog/
  dismissAllowingStateLoss) can finally be collected end-to-end.
||||||| 73a09d51

## cont.383 — dead-scope theory REFUTED: gesture coroutines launch AND process events post-nav (k9cor2)

Timeline-correlated probe (MTRACE PointerEventHandlerCoroutine + TOUCHDBG) kills the
cont.382 theory: PointerEventHandlerCoroutine.<init> FIRES POST-NAV on the first pill
tap (a0 at 178,213 → init + awaits immediately after), exactly as on the first pre-nav
tap. Moreover awaitPointerEvent fires after every tap event INCLUDING a1 (up) — down
AND up events are processed by live handler coroutines post-navigation. The gesture
input pipeline is intact end-to-end: hit-test, entity dispatch, coroutine launch,
press processing, release processing. The leaf is now confined to the gesture logic
INTERIOR or downstream: (a) release processed but the within-bounds/up-validation
fails, (b) click invokes but navigation broken (not input at all!), or (c) the
gesture state machine never advances because its snapshot state reads misbehave.
CRITICAL NEW POSSIBILITY: the click may fire and navigation may even be attempted —
the failure could be entirely post-click (navigate() silently no-oping, the cont.68
channel leaf pattern). Next probe: MTRACE NavController.navigate + the clickable's
onClick lambda invocation — if navigate fires post-pill-tap, the entire input side
is exonerated and the leaf is navigation-internal.

## cont.383 — dismiss leaf resolved to nested-withContext completion propagation

- kp302 (clickview workaround) REACHED GroupActivity end-to-end: unlock →
  decrypt ("Start decrypting database content") → GroupActivity started. The
  whole input pipeline works when clicks bypass hit-testing; input gestures
  remain the concurrent session's leaf.
- METHDBG decisive: `ActionTaskListener.onActionFinished` fires 2x but
  `onActionStopped` NEVER fires, and `stopDialog`/`dismissAllowingStateLoss`
  never fire. jadx evidence: `onActionStopped` is invoked on listeners ONLY
  inside onStartCommand's action-completion epilogue (jadx failed to decompile
  onStartCommand — 818 instructions skipped — but the interface default and
  binding-died paths are the only other callers, both error paths), while
  `onActionFinished` is fired from the onPostExecute lambda INSIDE
  executeAction's `withContext(Dispatchers.Main)` block
  (executeAction$2$1$1.invokeSuspend: await(asyncResult) then
  onPostExecute.invoke(result)).
- Structure: onStartCommand$2 → executeAction → withContext(IO)
  [executeAction$2] → async(action body) + withContext(Main)
  [executeAction$2$1$1: onPostExecute → listener.onActionFinished FIRES] →
  when the Main-block completes, control should propagate back: executeAction$2
  resumes on IO → executeAction returns → onStartCommand$2 resumes → epilogue
  fires listener.onActionStopped → viewmodel.hide() → stopDialog → dismiss.
  Since onActionFinished fires but onActionStopped never does, the break is
  EXACTLY at withContext completion propagation: the inner block body runs to
  completion but the outer continuation (IO-dispatched executeAction$2, then
  main-dispatched onStartCommand$2) never resumes. This is the same leaf as
  the long-standing kotlinx IO stall — now precisely located: nested
  withContext completion does not resume the parent continuation.
- Next: probe METHDBG=onStartCommand,executeAction,resumeCancellableWith,
  DispatchedCoroutine,withContext to catch which resumption is never
  dispatched; then inspect the kotlinx DispatchedCoroutine completion path in
  the dexrt (worker-drain or main-pinning of the parent resumption).
||||||| ebd41837

## cont.384 — INPUT EXONERATED END-TO-END: navigate() fires per pill tap; leaf is destination-materialization or targeting (k9nav11/k9nav12/k9throw2)

The decisive correlation: with NavControllerImpl.navigate traced against touch events,
EVERY pill tap (a1 up at 178,213) is followed within lines by the same navigate pair
the working level-1 tap produces — while the control run (single level-1 tap, then
idle) shows ZERO further navigates, proving the post-tap navigates are tap-caused,
not spontaneous. The redundant second level-1 tap (coords now over empty level-2 area)
produces NO navigate — consistent. THE ENTIRE INPUT CHAIN WORKS POST-NAV: hit-test,
entity dispatch, gesture coroutine launch, press/release processing, click invocation,
and navigate() itself. The hit-test entity leaf that anchored months of investigation
is dead — there is no input failure at all. The remaining leaf is one of:
(a) navigation DESTINATION never materializes — navigate() fires but the sign-in
destination's composition/render silently produces nothing visible (no correlated
exception storm: throwdbg shows only the usual disposal noise — no
NoDefinitionFoundException this run, JobCancellationException ×3 at most), or
(b) the taps hit the WRONG clickable — some element whose navigation targets the
current or a failing destination (coordinate vertical calibration was never
empirically established — the level-1 y480 success does not constrain level-2 y
because the content scale/offset is uncertain). Discriminating experiment: capture
the navigate route argument — navigate's string/route arg needs handle-content
tracing beyond MTRACEA's handle ids; alternative cheaper discriminator: tap a
known-distinct target ("Sign in with Thundermail" — visually separated at capture
y~400) and check whether the navigate pattern/destination differs, plus horizontal
extent calibration of the level-1 button (its hit bounds are knowable from
single-tap hit/miss runs). NOTE for harness design: every future input investigation
must start from the null hypothesis that input works — the failure is downstream.

## cont.385 — COMPLETE INPUT EXONERATION: pill taps navigate to the CORRECT destination; leaf is AccountSetup composition (k9nav14)

String-content argument tracing (MTRACEA extended to print string arg contents)
settles everything: the level-1 tap navigates to ThundermailRoute.AddAccount
(correct), and EVERY pill tap navigates to
`ThundermailRoute.AccountSetup?accountId=null&basePath=app%3A%2F%2Faccount` —
the CORRECT destination for "Add an email account". Input is exonerated totally:
targeting, hit-test, gestures, click, navigation — all correct end-to-end.
The leaf is definitively: the AccountSetup destination never composes/renders —
navigate() fires correctly but the screen never changes. Candidate mechanisms in
order: (a) the destination's composition aborts — Koin injection failure for the
AccountSetup viewmodel (the cont.256 NoDefinitionFoundException lead returns —
it fires exactly once per boot in some runs), (b) navigation-state snapshot
invalidation does not propagate to the NavHost recomposition — though level-1
navigation recomposed fine, so it would have to be a per-second-navigation
breakdown (the recomposition-machinery family yet again), (c) the route's
`accountId=null` argument parsing fails in dex (kotlinx.serialization of the
route args — the NoSuchFieldException cluster is exactly this machinery!) and
the destination never enters the backstack. NOTE (c) is concrete and testable:
kotlinx.serialization route-arg parsing is precisely the reflection machinery
throwing NoSuchFieldException×16-18 per boot — if serialization of the
AccountSetup route fails, navigation silently no-ops. This is now the prime
suspect: the census anomaly and the navigation leaf may be THE SAME BUG.
Next probe: trace the backstack mutation (NavControllerImpl backstack add) after
the pill navigate vs the level-1 navigate — if the backstack never grows for
AccountSetup, the failure is inside navigate()'s argument/route resolution (c);
if it grows, the failure is composition/render (a/b).

## cont.384 — host-IO bypass fires (98x) but epilogue still dies: break is deeper than dispatch

- Implemented OVELO_HOSTIO experiment: resolved-virtual interception of
  kotlinx dispatcher dispatch/dispatchYield — enqueues blocks through the
  host runnable queue (worker-attributed) instead of the dex
  CoroutineScheduler. NOTE the fast-path in call_builtin NEVER fires for
  these calls — virtual dispatch resolution lands in invoke_inner's
  resolve_virtual path; interception must hook the RESOLVED method there
  (lib.rs, after resolve_virtual). Two earlier arms in call_builtin are
  dead code for virtual dispatch (kept — harmless, may fire for direct
  invokes).
- kp307 verification: interception FIRES 98x (DefaultIoScheduler,
  DefaultScheduler, HandlerContext — the last now EXCLUDED since it is the
  Main dispatcher implementation and worker-attributing it breaks main
  semantics). GroupActivity still reached. BUT: onActionFinished fires 2x,
  onActionStopped 0x, stopDialog 0x — SAME funnel as baseline. The dex
  scheduler's IO dispatch delivery is therefore NOT the break (or not the
  only one).
- Remaining candidates, in order: (a) the worker-attributed runnable path
  itself loses blocks — runnables already in worker_coroutines skip to
  worker_waiters (lib.rs:4704), a known stall risk — test by
  worker-attributing hostio blocks differently or tracing drain of a
  specific enqueued continuation; (b) withContext completion never reaches
  dispatch at all — the parent resume dies inside job machinery
  (completeState/ChildHandleNode/notifyCancelling) BEFORE any dispatch
  decision, making all dispatch-side fixes irrelevant — test by METHDBG
  on DispatchedCoroutine/afterCompletion/completeState/resumeWith around
  the finish boundary; (c) HandlerContext misattribution during the kp307
  run itself poisoned the epilogue (it was still intercepted then) —
  re-test now that it is excluded before pursuing (a)/(b).
- Next probe: kp308 = HOSTIO with HandlerContext excluded +
  METHDBG=onActionStopped,stopDialog,executeAction — if still 0, the break
  is provably inside job completion machinery (b) since IO delivery is
  then definitively bypassed and working.
||||||| 83669783

## cont.386 — calibration ground truth + nav#1 recomposes even at 30s: leaf is second-navigation recomposition (k9-boot/k9-late)

Boot ground truth captured (docs/captures/k9-boot-welcome.png): welcome screen with
"Get started" pill at capture (232,548) — and the successful tap was logical (173,480),
establishing the vertical transform empirically: y_capture ≈ y_logical + 70 (titlebar
offset, vertical scale ~1.0) while horizontal is the window-scale 1.311. The level-2
pill at capture y286-326 is therefore logical y216-256 — the cont.379 grid's y240 row
DID cover it, final confirmation that coordinates are not the leaf (independently
already settled by correct-route navigation evidence). NEW KEY FACT: a single tap at
30s — long after boot composition settles — still navigates AND visually recomposes to
Add Account. Invalidation-driven recomposition therefore works at least once
post-settling; the initial-composition-covering theory is dead. The leaf is precisely:
SECOND-and-later navigation never recomposes. The first navigation's disposal
(ForgottenCoroutineScope×31/PointerInputReset×11 noise) is the prime suspect for
breaking the machinery the second recomposition would need — or the Recomposer's
invalidation queue stops being drained after the first big disposal. Next probe:
count Recomposer.runRecomposeAndApplyChanges (or the recomposition pump) across the
two navigations — if recompositions fire for nav#1 but never for nav#2, the leaf is
invalidation propagation/draining; if they fire but nothing changes, the leaf is
inside composition content (the destination composable itself).

## cont.387 — recomposition RUNS post-nav but yields stale content: leaf is state-collection visibility (k9rec1)

performRecompose keeps firing after every tap including post-pill navigations
(3-7 per inter-tap segment through the end of the run) — invalidation propagation
and the recomposition pump are alive. Yet the screen never changes. The leaf is
therefore what the recomposed composition READS: the NavHost derives its content
from the navigation backstack state — in navigation-compose 2.8 the visible-entries
are a StateFlow collected into snapshot state via collectAsState, whose collection
runs in a composition-scoped coroutine. The prime suspect unifying every leaf this
investigation has touched: the collecting coroutine (or the snapshot write it makes)
never propagates post-nav#1 — either the LaunchedEffect collection scope dies in the
first navigation's disposal and its restart never dispatches (the coroutine
resumption family), or the snapshot write visibility bug the typing saga pinned
(dex record-chain resolution losing writes — snapfast only covers direct state
getValue/setValue, not StateFlow collection) applies to the flow-to-state transfer.
Consistent with every observation: first navigation works (collector alive, initial
composition reads correct state), all later ones stale. NOTE performRecompose firing
proves the pump runs — it does not prove the NavHost's state read returns the new
value. Next probe: read-side value tracing on the visible-entries state — MTRACERET
on the NavHost's currentBackStackEntry/visibleEntries reads across a pill navigation,
comparing the returned entry identity before/after (stale h32162-vs-new h59344 style
handles are already known from cont.385's backstack trace).

## cont.385 — DECISIVE: IO dispatch bypass works, epilogue still dies — break is in job completion machinery

- kp308 (HOSTIO=1, HandlerContext excluded): hostio dispatch fires 23x, ZERO
  HandlerContext misattribution, GroupActivity reached — the IO bypass is
  verified working end-to-end. Funnel unchanged: onActionFinished 2x,
  onActionStopped 0x, stopDialog 0x, executeAction 0x.
- CONCLUSION: the withContext completion never even ATTEMPTS to dispatch the
  parent resumption. The break is inside kotlinx job-completion machinery
  (before any dispatch decision): candidates are atomicfu/VarHandle CAS
  emulation on job state fields, invokeOnCompletion handler registration, or
  the DispatchedCoroutine state machine completing without invoking the
  registered child-completion handler. onActionFinished firing proves the
  inner Main-block body completes; what never happens is the completion
  PROPAGATING to the parent continuation.
- Next probe kp309: METHDBG=afterCompletion,makeCompleting,notifyCancelling,
  invokeOnCompletion,completeState,tryResume,resumeWith,childCancelled —
  catch which stage of the completion chain runs for the inner withContext
  and where it stops. Compare counts against a control token that provably
  runs (onActionFinished) to normalize tracer visibility.

## cont.386 — completion machinery runs but DispatchedCoroutine.afterCompletion never fires

- kp309 funnel (completion machinery trace): invokeOnCompletionInternal 269x,
  Continuation.resumeWith 254x, AbstractCoroutine.makeCompletingOnce 43x,
  AbstractCoroutine.afterCompletion 32x, ScopeCoroutine.makeCompletingOnce
  9x, CancellableContinuation.tryResume 2x, onActionFinished 2x — coroutine
  completion machinery is broadly HEALTHY; scope coroutines complete.
- BUT `DispatchedCoroutine.afterCompletion` NEVER appears (the token
  "afterCompletion" would match it if the override fired). In kotlinx,
  withContext(different-dispatcher) creates exactly a DispatchedCoroutine,
  whose afterCompletion uses the `_decision` atomic counter
  (tryResume/trySuspend: UNDECIDED→SUSPENDED/RESUMED) to choose inline vs
  dispatched resumption of the parent continuation. If `_decision` never
  transitions correctly — an atomicfu/atomic-int emulation failure on this
  field — tryResume() returns false forever and the parent continuation is
  never resumed, producing EXACTLY the observed signature: inner block runs
  to completion (onActionFinished fires inside it), nothing propagates.
  Caveat: if DispatchedCoroutine inherits afterCompletion without
  overriding, the 32 AbstractCoroutine hits may include it — the decisive
  test is tracing the decision counter itself.
- Next probe kp310: METHDBG=DispatchedCoroutine,tryResume,trySuspend,
  getDecision,decision,afterResume,undispatched — verify (a) whether
  DispatchedCoroutine instances are created for the withContext calls,
  (b) whether tryResume/trySuspend fire and in what order, (c) whether
  afterResume runs. Also check ovelo's atomicfu/AtomicInteger field
  emulation for per-instance state corruption: the same atomicfield
  updater pattern used by JobSupport state works (jobs complete), so a
  per-class emulation gap is plausible specifically for
  atomicfu-generated fields.

## cont.387 — context composition fixed (plus/plus degenerate), but funnel unchanged; tracer blind spot caveat

- ROOT-CAUSE CANDIDATE FIXED: the CoroutineContext host hooks in jdk/mod.rs
  applied to ALL receivers — `plus` returned only the right operand
  (plus(a,b)=b, losing Job parents), `minusKey` was a no-op, `fold`
  degenerate. Now gated to HOST receivers only; dex receivers run real
  CombinedContext semantics. Tests 295/295 pass.
- kp311 verification: funnel UNCHANGED (onActionFinished 2x, onActionStopped
  0x, stopDialog 0x). Either the hooks were never on the active path for
  these contexts, or the break is elsewhere. rslvmiss (interface invoke
  resolution failure on lambdas): 0 hits across kp307/kp309/kp311 — the
  cont.275 lambda-resolution suspicion is dead for this chain.
- TRACER CAVEAT (important for all future analysis): executeAction and
  onStartCommand$2.invokeSuspend NEVER appear in ANY trace even though their
  effects provably run (decrypt completes, onActionFinished fires) — METHDBG
  has systematic blind spots for some invoke-interface/suspend-lambda chains
  while seeing others (RepeatOnLifecycle does trace). Absence-of-evidence
  conclusions from METHDBG are unreliable unless a positive control exists in
  the same class chain. All "X never fires" findings above need re-weighting:
  the only hard evidence remains the funnel end-state (dialog never
  dismisses) and the positive hits.
- Pivot: with input gestures broken (concurrent session owns that leaf) and
  the kotlinx chain resistant to black-box tracing, the highest-leverage
  verifiable target is the nested-vault decrypt stall — pykeepass opens
  nested1.kdbx in 0.2s, so it is a pure ovelo decrypt-path bug, now testable
  end-to-end via the clickview workaround.

## cont.388 — compat.md audit data + session consolidation

- compat.md audit numbers: 95 🟢 entries; evidence references point to
  docs/captures (21 files present), docs/compat-evidence (9), docs/evidence
  (20, mostly keepassdx). /tmp-png citations appear only in the prose
  investigation notes (historical, acceptable), not the table. Only 6 🟢
  entries lack explicit visual/screenshot/render language: calculator(smt),
  AnySoftKeyboard, Bad Pixels, Alarm Klock, Signboard +1 — these are
  downgrade candidates to 🟡 unless a capture exists in docs/captures.
  K-9 already at 🟡 with honest notes. A full per-entry evidence audit is
  scoped but not yet executed.
- kp312 (nested1 clickview) flaked in the file picker (log 1.7KB, GA:0) —
  same startup input nondeterminism as kp297/kp299; no decrypt data. The
  nested-vault decrypt stall remains unverified end-to-end pending input
  stability (concurrent session owns the gesture leaf).
- Session-state summary for next window: (1) kotlinx epilogue leaf —
  dispatch delivery bypassed (hostio works) and context composition fixed,
  yet withContext completion propagation still dies; METHDBG proven to have
  blind spots so absence-of-evidence is weak; the remaining hard evidence is
  only the end-state (dialog never dismisses). (2) All verification blocked
  on input-gesture nondeterminism owned by the concurrent session.
  (3) cheap open items: the 6-entry 🟢 downgrade pass, tests past 295.

## cont.389 — probe flakiness note

- kp313 (nested1, latest binary incl. concurrent input work): clickview
  "nested1" and "unlock" both FIRED per INPUTDBG, yet the run stalled before
  any decrypt line (log <2KB, GA:0) — even with clickview the unlock→decrypt
  transition is nondeterministic. flat7 with the identical script shape
  succeeded repeatedly (kp302/304/307/308). Either nested1's row click opens
  a different flow (password field placement) or decrypt of nested1 stalls
  so early that even the first log line never writes — consistent with the
  original nested-stall observation (exactly 1 line after "Start decrypting"
  then nothing). Distinguish by running the SAME script against flat7 once
  more on the current binary: if flat7 completes and nested1 stalls at the
  same point, the nested stall is confirmed vault-dependent, not input
  nondeterminism.

## cont.390 — nested-stall differential confirmed vault-dependent + refined stall point

- DECISIVE CONTROL: kp314 (flat7, current binary, clickview script) completes
  — MainCredentialActivity → "Start decrypting" → GroupActivity. kp313
  (nested1, same binary, same script shape) shows NO MainCredentialActivity
  at all — the credential screen never even launches. The nested stall is
  therefore vault-dependent, not input nondeterminism — AND the stall point
  is earlier than decrypt: the vault-open flow for nested1 dies before or at
  credential-screen launch.
- Caveat: clickview "fired" lines are unconditional harness fires, not proof
  a matching view existed (cont.381). nested1 appears only 1x in the kp313
  log (the command echo itself) vs flat7.kdbx materializing as list text —
  possibly nested1's row never materializes in the picker (scroll position,
  sort order, or a row-materialization gap), meaning the differential may be
  input-flow rather than decrypt-path. Next probe: tapview with INPUTDBG
  match evidence for the nested1 ROW specifically (tapview-match lines show
  the resolved row frame) + a longer pre-tap delay; if the row resolves and
  the click lands yet MainCredentialActivity never starts, the vault-open
  intent flow itself is the leaf; if the row never resolves, it is a picker
  materialization gap instead.

## cont.391 — nested1 selectable after history injection; tap target ambiguity at y=679

- File-history injection WORKS: inserting a row into
  `databases/com.kunzisoft.keepass.database` table `file_database_history`
  (uri content://.../Documents%2Fnested1.kdbx) makes the vault selectable —
  kp316 tapview resolves nested1 at center (190, 679) and UriUtil takes
  read/write permission for it. Schema: database_uri, database_alias,
  keyfile_uri, hardware_key, read_only, user_verification, updated.
- BUT MainCredentialActivity still never starts; instead SettingsActivity
  appears — the tap at y=679 plausibly hit a different row or the settings
  affordance (the permission-taking may be incidental list-binding behavior,
  since UriUtil permission checks iterate ALL history entries). Sort order
  of the history list is unknown (insertion used updated=now; if sorted
  ascending or by insertion, nested1 lands at the bottom near the settings
  gear).
- Next: make nested1 sort FIRST — either set its updated far in the future
  or delete/older-stamp the other rows — then re-probe. If
  MainCredentialActivity then starts and decrypt stalls, the original
  nested decrypt/parse leaf is finally testable in isolation.
||||||| c7dd8ac1
||||||| parent of 81e0e4de (docs: destination composables never run — collector resumption is the root leaf (cont.388))

## cont.388 — destination composables NEVER run: stale-read confirmed, leaf is collector-coroutine resumption (k9scr1)

Direct evidence: zero CreateAccountScreen composable invocations across the whole run
including after three correct pill navigations (taps at lines 37/64/91/118/145, 152
lines total). The AccountSetup destination never composes — yet navigate() fires with
the correct route, the backstack grows (new NavBackStackEntry per tap), lifecycle
states update, populateVisibleEntries runs, and the recomposition pump keeps firing.
The inference chain is now nearly closed: navigation state is a StateFlow; the
NavHost reads it through collectAsState-style flow collection whose collector writes
into a snapshot MutableState; snapfast guarantees reads see whatever was last written
— so the only way recomposition can yield stale content is that THE COLLECTOR
COROUTINE NEVER RESUMES to make the write. This is the coroutine dispatch/resumption
leaf — the same root the typing write-path saga pinned (continuations dispatched but
never re-driven) and the reason snapfast had to bypass rather than fix. EVERY leaf in
K-9 — typing, second-navigation, likely tasks.org and Material Files stalls — now
traces to one root: kotlinx coroutine dispatched-continuation resumption in ovelo.
This is the highest-leverage fix in the project: the dexrt unit should reproduce a
dispatched coroutine that fails to resume after the dispatcher/looper cycle that
navigation-sized invalidations produce, failing-first.

## cont.392 — nested-vault stall CLEANLY REPRODUCIBLE + isolated to content-decrypt stage

- REPRODUCTION (deterministic, input-independent): (1) inject nested1 into
  the app file history —
  `sqlite3 .../databases/com.kunzisoft.keepass.database "insert into
  file_database_history (database_uri, database_alias, keyfile_uri,
  hardware_key, read_only, user_verification, updated) values
  ('content://com.android.externalstorage.documents/document/primary%3A.ovelo-picked%2F<pickhash>-nested1.kdbx','nested1.kdbx',null,null,0,0,9999999999);"`
  (high `updated` sorts it first; physical copy in
  shared-storage/emulated/0/.ovelo-picked/); (2) script `60000 clickview
  nested1` + password flow (kp319script.txt pattern). IMPORTANT: use
  clickview not tapview — tapview travels the broken gesture path; the
  tapview-based failures in kp316-318 were input confounds, not vault
  behavior.
- kp319 result: MainCredentialActivity starts, password accepted,
  "Stop retrieving database key... 1982 ms" (KDF COMPLETES), "Start
  decrypting database content..." — then NOTHING. GroupActivity never
  starts. flat7 control completes past this point on the same binary. The
  stall is cleanly isolated to the CONTENT-DECRYPT stage: cipher init,
  HMAC-keyed block-chunk stream reading (KDBX4), inner ChaCha20 cipher,
  gzip inflate, or XML parse of nested groups — in that order of
  likelihood. An infinite chunk-read loop (HMAC block stream termination
  mis-evaluated in ovelo stream emulation) is the prime suspect; a
  coroutine-stall is less likely here because the key-retrieval stage —
  itself async — completed and logged.
- Next: METHDBG or targeted logging on the chunk-stream read path
  (CipherInputStream/HmacBlockStream equivalents in the keepass dex:
  com.kunzisoft.keepass.database.file.input.*) — trace read() return
  values; a repeated same-length non-EOF read pattern confirms the loop.
  The leaf is now reproducible on demand in ~90 seconds of probe time.

## cont.393 — nested stall pinned: dex group-processing never calls parser.next() after first Start(Group)

- kp320 (RAFDBG): decryption COMPLETES — the eager host parser materializes
  all XML events at setInput (read_reader_text terminates fine), and parsing
  progresses through KeePassFile/Meta (Generator=KeePassXC, DatabaseName,
  all Meta fields) to next#64 pos=154 `Start(Group)` — then NO further
  next() calls ever happen. Since events are pre-materialized in an array
  and text_advance is pure array indexing, the host parser CANNOT loop —
  the stall is in the DEX-side readDocumentStreamed group-processing logic,
  which never invokes next() again after the first Group start token.
- Both vaults have a first (Root) group, yet flat7 completes — the
  difference must be in what group-start processing computes (attributes,
  UUID/base64 decode, Times parsing, custom data) OR the processing enters
  a suspend/dispatch that never resumes (cf. the kotlinx leaf — the parse
  runs inside the same action coroutine! if group processing suspends —
  e.g. on a flow/channel or dispatcher hop — the resumption dies exactly
  like the epilogue). THIS MERGES THE TWO LEAVES: the nested stall may be
  the same withContext/coroutine-resumption failure, triggered because
  nested group processing suspends where flat does not.
- Next: (a) read DatabaseInputKDBX.readDocumentStreamed group handling in
  jadx for suspend points / dispatcher hops in group parsing; (b) METHDBG
  probe on readDocumentStreamed,readGroup,GroupDatabaseInput methods to see
  exactly which method entry never returns; (c) check cpu% of the stalled
  process — 100% = busy loop in dex logic, ~0% = suspended-never-resumed.

## cont.394 — parse loop structure decoded + stall is a dex busy-loop at 99.9% CPU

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
||||||| 8e7c7e1d
||||||| parent of 81461930 (docs: collector resumption refuted — setValue fires post-nav, leaf is scope/identity (cont.389))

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
||||||| 6beeb3ff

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
||||||| 403c1cf9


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
||||||| d6fa6be1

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
||||||| 47d6d4aa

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
||||||| 94ea577a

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
||||||| 27b53696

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
||||||| 3da366f6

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
||||||| b5c27e1f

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
||||||| b71e66ef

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
||||||| 285b661b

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
||||||| dd6e455f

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
||||||| af064492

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
||||||| 92a83ffc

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
||||||| 96e3a151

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
||||||| a7ebd6c4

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
||||||| f4198e80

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
||||||| f42eae8d
 origin/main
||||||| 44c4853f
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
||||||| f6566d3e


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
