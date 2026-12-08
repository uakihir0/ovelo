# Interaction-census campaign — 2026-12-08

This note preserves the post-cleanup interaction-census evidence chain that
parallel lanes appended to the immutable archive before the documentation
contract was enforced. The campaign is CLOSED (cont.567); do not extend this
note. The current-truth summary lives in the census bullet of
`docs/investigating.md`.

## Outcome

Census-driven defect mining is saturated for all probed dimensions: boot
across eight apps plus tap, type, swipe, fling, long-press, and DPAD focus
navigation. Roughly 30 framework methods were implemented with failing-first
regression coverage. Remaining residuals are separate larger units
(composition-owned input machinery, TLS trust-manager behavior), not cheap
census batches. The long-press selection leaf (cont.563) persists as scoped:
no selection is created on long-press because the coroutine never resumes
past its suspension; deferred to the coroutine-resumption machinery owner.

## Raw entries

### cont.557 — interaction-census unit: View/MotionEvent query surface implemented (5 methods)

The interaction-driven census (K-9 typing flow) surfaces a completely
different stub population than boot — proof the technique extends the
defect-mining surface beyond the exhausted boot surface:
- `View.isShowingLayoutBounds` — **1589 hits/session** → implemented
  (developer-options toggle, always off)
- `MotionEvent.getClassification` — 248 hits → CLASSIFICATION_NONE
- `MotionEvent.isFromSource` — 62 hits → AOSP bitmask semantics,
  touchscreen-sourced synthetic events
- `View.getUniqueDrawingId` — 46 hits → stable per-handle id
- `MotionEvent.obtainNoHistory` — 10 hits → field-copy (no batching
  modeled)

Regression coverage: `motion_event_and_view_query_census_surface` —
bitmask source semantics, distinct drawing ids, action round-trip
through obtainNoHistory. Implementation verification: same interaction
probe after the fix shows **zero hits for all five methods** (before:
1589/248/62/46/10). dexrt 325/325, pseudo-slot uniqueness green
(P_ME_SOURCE at MAX-927 — the cont.502 hole list is stale: 926 is
P_WINDOW_TOKEN now; free holes confirmed 927-929, 963-967).

### cont.558 — interaction census unit 2: sudoku gameplay surface (6 methods)

The sudoku gameplay interaction probe (tap cells, type digits) surfaces
yet another distinct stub population — every app's interaction surface
differs from boot and from each other:
- `ViewGroup.drawChild` — 4 hits → implemented: invokes the child's
  chain `draw(Canvas)` method, returns whether it drew. The shell answer
  (false) dropped the child entirely; custom ViewGroup subclasses call
  this directly from dispatchDraw overrides
- `View.getDrawingTime` — 4 hits → 0 outside a draw pass
- `View.isInTouchMode` — 2 hits → touchscreen in touch mode
- `View.getAutofillId` — 2 hits → memoized non-null per-view id
- `WindowInsets.consumeSystemWindowInsets`/`consumeStableInsets` — 2 hits
  → return the receiver, keeping chained insets flows alive

Regression coverage: `sudoku_interaction_census_surface` (failing-first:
memoized autofill identity, consume-returns-receiver, drawChild graceful
degradation). Implementation verification: same probe after the fix —
**zero hits for all six methods** (before: 14 total). dexrt 326/326,
pseudo-slot uniqueness green (P_AUTOFILL_ID at MAX-928; free holes now
929, 963-967). Residual surface: `WindowInsets$Type.systemOverlays`,
`getRootWindowInsets`, `getImportantForAccessibility` — 1 hit each,
marginal.

### cont.559 — interaction census units 3+4: notes typing + voicerecorder recording surfaces

Two more apps, two more distinct interaction surfaces — the census
technique keeps finding disjoint stub populations per app/flow:

**notes typing interaction** (before → after verification, same probe):
- `getLayoutDirection` 70 → 0 (LTR)
- `TextView.getFilters` 61 → 0 (real empty array — a shell object would
  fail guest array iteration)
- `getOverScrollMode` 36 → 0, `getMeasuredState` 20 → 0,
  `getFitsSystemWindows` 12 → 0 (attr-backed), `getElevation` 12 → 0
  (attr-backed), `getForeground` 7 → 0 (null default)
- residual tail implemented in the same unit: `getInputType`/
  `getSystemUiVisibility` (pseudo/attr-backed), `getKeyListener` (null)

**voicerecorder recording-start surface**:
- `hasTransientState` 282 hits → false default
- `ProgressBar.isIndeterminate` 234 hits → attr-backed
- `TextView.getMaxLines`/`getLineCount` 12+12 → maxLines-aware/1
- `getOnBackInvokedDispatcher`/`getWindowInsetsController` → non-null
  controller shells (no-op until modeled)

Regression coverage: `notes_interaction_census_surface` — real empty
filters array (not a shell), memoized root insets identity,
systemOverlays type mask constant, null delegate/foreground defaults.
dexrt 327/327, pseudo-slot uniqueness green (P_INPUT_TYPE MAX-964,
P_SYSUI_VIS MAX-965 — remaining free holes 966-967).

The interaction-census campaign so far: 4 apps probed, every one
surfaced a disjoint high-frequency stub population (K-9 cont.557,
sudoku cont.558, notes+voicerecorder cont.559). Technique: drive a
verified interaction flow with OVELO_INPUT_SCRIPT under OVELO_STUBDBG,
diff the stub population against the boot census, implement the
faithful-default batch, verify hit counts drop to zero with the same
probe.

### cont.560 — voicerecorder gate failure root-confirmed as fragment-content leaf, NOT a census regression
Fresh decisive evidence for the deferred composition leaf: with app
data reset (fresh boot, default Recorder tab selected — verified by
blue tab highlight), **the Recorder fragment content area is completely
empty** — no mic button, no recorder UI — and taps at the mic
coordinates hit nothing (no recording session starts). Tab SELECTION
works (highlight switches Recorder/Player correctly) but fragment
content never renders on either tab. This isolates the leaf to
fragment content attachment/measure, not tab wiring, not input
dispatch, not app state restore.

Regression exclusion: the voicerecorder gate was already documented
FAIL at cont.554 — before the cont.557-559 census units — so this is
not a census regression; the 04:55/06:19/07:30 successful recordings
were flake variance of the same composition leaf (the leaf is
boot-phase flaky per cont.552/553). Remains parallel-lane-owned
(fragment lifecycle / measure — their cont.619-627 active area).
Probe artifacts: /tmp/vr-t1.png (Recorder tab selected, content empty),
/tmp/vr-fresh.png (fresh-state boot, same symptom).

### cont.561 — interaction census unit 5: calendar navigation surface

The calendar date-navigation probe surfaces its own distinct population:
- `ViewParent.onStartNestedScroll` 8 → 0 (AOSP default: parents don't
  join nested scroll)
- `ViewGroup.getLayoutTransition` 8 → 0 (null unless set — real null,
  not a shell object passing guest null-checks)
- `getImportantForAutofill` 5 → 0 (AUTO)
- `MarginLayoutParams.getMarginStart/End` 4+4 → 0 (relative margins
  unset fall back to absolute left/right, read from the guest lp object)
- `findOnBackInvokedDispatcher` 2 → 0 (null pre-opt-in)

Regression coverage: `calendar_interaction_census_surface` — null
transition, autofill auto, no nested scroll, null dispatcher. dexrt
328/328. Residual surface is one-hit marginals (getOutlineProvider,
getDisplay). The getInsetsController arm addition rides along from the
cont.559 tail.

Campaign status: 5 apps probed (K-9/sudoku/notes/vr/calendar), each
surfaced a disjoint population; the technique is documented in cont.559.
Remaining un-probed verified flows: Material Files (frozen leaf on
listing interaction), tasks.org.

### cont.562 — interaction-census campaign SATURATED: tasks.org and swipe flows zero-stub

tasks.org tap/type interaction probe and tasks.org swipe/scroll probe
both produce **zero new stub hits** — every method touched is already
implemented. Campaign final status:
- boot census: exhausted across 8 apps (cont.554)
- interaction census: 6 apps probed (K-9 cont.557, sudoku cont.558,
  notes+voicerecorder cont.559, calendar cont.561), each surfaced a
  disjoint high-frequency population, all implemented and verified to
  zero with before/after hit counts; tasks.org tap+swipe surfaces are
  natively clean
- total methods implemented in the campaign: ~30 across View,
  ViewGroup, MotionEvent, TextView, WindowInsets, MarginLayoutParams,
  ProgressBar — all faithful AOSP defaults or attr/pseudo-backed,
  each with failing-first regression coverage (dexrt 302 → 328)

Further census units require genuinely new evidence: deeper gestures
(long-press-drag, fling velocity paths), multi-window flows, or apps
outside the canonical 8. Gates after the full campaign: canonical
4/4 byte-exact, typing/del/backspace/selection/notes-typing/
notes-persist all PASS; voicerecorder FAIL is the documented
parallel-lane fragment-content leaf (cont.560), not a census
regression — it was FAIL before the campaign began (cont.554).

### cont.563 — long-press selection re-probe after noise removal: leaf persists, precisely re-scoped
Re-probe per the post-noise-removal directive (paint-churn,
mutex-recursion, hashbrown-cache fixes all landed; parallel lane
measure/fragment work through cont.627 in tree). Failing-first
evidence: notes fresh note — type "hello world", holdms 1500 at
mid-text (180,300), then type X. Result captured: **"hello wXorld"** —
the X inserted inside the word "world" rather than replacing it.
Reading: caret positioning on press works (mid-text insertion is the
tap-caret path, long since green), but **no selection is created** — if
the long-press had selected "world" the X would have replaced it
producing "hello X". The coroutine-timeout leaf therefore persists
exactly as scoped in cont.516: selection computation is never applied
because the long-press coroutine never resumes past its delay/timeout
suspension. Deferred remains parallel-lane-owned (coroutine resumption
machinery); the selection gate stays green because it exercises the
shift+DPAD path which bypasses coroutines entirely. Probe artifacts:
/tmp/lp-after.png (post-X capture), /tmp/longpress.txt (script).

### cont.564 — interaction census unit 6: long-press gesture path surface

The long-press probe flow itself exercises a distinct surface — the
gesture machinery queries clickability and editor state:
- `isLongClickable` 3 → 0 (pseudo-backed, false default)
- `TextView.getPaintFlags` 2 → 0 (pseudo-backed)
- `TextView.getImeOptions` 2 → 0 (pseudo/attr-backed — reuses the
  existing P_IME_OPTIONS slot at MAX-5031; the pseudo-slot uniqueness
  test caught my duplicate definition at build time, working as
  designed)

dexrt 328/328. Residual surface: `onCreateInputConnection` (1 hit —
composition-owned, deferred), `getTextColors` (1 hit, marginal).

### cont.565 — census residual tail: getOutlineProvider, getDisplay, getTextColors
The remaining one-hit marginals from the campaign implemented with
faithful defaults: null outline provider, memoized non-null display
shell (guests null-check it), real ColorStateList host object for
default text colors. The pseudo-slot uniqueness test caught collisions
with P_DB_WAL (MAX-973) and a text.rs inline slot (MAX-974) at build
time — settled at MAX-983/984 after a fresh hole scan (free: 979,
985-986). dexrt 328/328, uniqueness green.

Final gates after the complete campaign (cont.561+564+565 in tree):
**canonical-sweep 4/4 byte-exact, typing, del, backspace, selection,
notes-typing, notes-persist all PASS**; voicerecorder FAIL remains the
documented parallel-lane fragment-content leaf (cont.560).

### cont.566 — fling/velocity gesture census: surface clean; campaign fully saturated
K-9 message-list fling probe (rapid swipe sequences both directions):
**zero View/input stub hits** — the gesture-velocity path is clean end
to end. Sole residual: `TrustManagerFactory.getInstance(String)` 1 hit
in io.rs during K-9's network layer — a TLS/crypto surface, not input;
implementing it faithfully requires real trust-manager machinery and
is a separate larger unit (deferred — K-9 mail sync itself needs
credentials regardless). The interaction census campaign is now
saturated across every probed dimension: boot (8 apps), tap, type,
swipe, fling, long-press — no further census units exist without
genuinely new evidence (apps outside the canonical 8, multi-window,
or deeper IME/composition flows owned by the parallel lane).

### cont.567 — DPAD focus-navigation census: clean; interaction census fully closed
DPAD probe in notes (tab focus, directional navigation, center press):
zero new implementable hits — sole residual `onCreateInputConnection`
(1 hit), which is composition-owned input machinery deferred to the
parallel lane. Final census-campaign coverage matrix, all clean after
cont.557-565: boot × 8 apps, tap, type, swipe, fling, long-press, DPAD
focus navigation. The census-driven defect-mining methodology has no
further surface to mine without genuinely new evidence dimensions
(apps outside the canonical 8, multi-window flows, or composition/IME
internals owned by the parallel lane).
