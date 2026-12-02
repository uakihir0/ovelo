# Tasks.org black window — draw pipeline analysis

Independent reproduction and instrumentation of the `org.tasks` black
window (extends the one-line diagnosis in `compat.md`). All findings
below were reproduced with `ovelo run org.tasks` on v151410 (F-Droid).

## Corrected diagnosis

The earlier note framed the blocker as "op capture". The capture path
is not the blocker: **the frame walker never attempts capture at all**
because `AndroidComposeView` measures **0×0 forever** and is skipped.
Zero `[drawdbg]` lines appear in a full run even with `OVELO_DRAWDBG`
and `OVELO_VIEWDBG` enabled; `onDraw -> Ok(None)` on the classic
FrameLayouts is expected behaviour (framework containers are skeleton
classes with empty `onDraw`) and is not the bug.

Evidence chain:

1. Composition runs: choreographer frame callbacks fire and each
   `doFrame` executes 100k+ interpreter steps successfully. The dex
   LayoutNode tree grows over time (verified with `OVELO_NODEDUMP`).
2. LayoutNodes are never measured: every nodedump shows
   `measured=None` on all nodes.
3. The host walker drives `View.measure` on the dex tree **exactly
   once**, seconds after window open, long before composition produces
   content. Afterwards `layout?` walk lines show `req=false` forever;
   the walker only re-measures on `layout_requested`, frame changes or
   root resizes, and none of those occur.
4. `View.requestLayout` is essentially never called by dex code — once
   in 3+ minutes (framework-side, `ContentFrameLayout`), never on
   `AndroidComposeView`. This is the missing re-measure signal.
5. Compose *does* reach the draw stage: `invalidate` fires on
   `AndroidComposeView` (once in the instrumented run). The compose
   pipeline therefore progresses past layout internally — but the host
   never learns the measured sizes, because host measurement only
   happens through the walker-driven `View.measure` pass.

## Root cause hypothesis

AOSP frame ordering: in each frame the Choreographer runs
animation-phase callbacks (the Recomposer's frame work, which includes
compose measure/layout) **before** the traversal phase. The first
traversal therefore measures `AndroidComposeView` *after* composition
content exists, and its measured size is correct from the start —
`View.requestLayout` never needs to fire for initial content.

ovelo drives measure/layout from the host walker on its own cadence,
once, before composition has produced anything. Since compose performs
measure/layout inside frame callbacks (not through `View.measure` /
`View.requestLayout`), no signal ever reaches the walker afterwards,
and the host-side measured size stays 0×0 permanently.

## Ruled out

- **Pre-attach measure throw** (`getWindowRecomposer`: "not attached to
  a window"). Real — the first measure pass runs before window attach,
  unlike AOSP — but gating measure on attachment removed the throw and
  changed nothing. The gate also caused a stack-overflow regression in
  `org.moire.opensudoku` (which exercises framework-driven lifecycle),
  so do not pursue this direction naively.
- **Op capture / dispatchDraw wiring** — never reached, see above.
- **Corruption from the aborted pre-attach measure** — behaviour is
  identical with the throw eliminated.

## Experimental evidence for the fix direction

Forcing `needs_layout=true` every frame (experimental patch) made
frame callbacks continuous *and* caused `requestLayout` to fire on
`AndroidComposeView` — the measure→invalidate→requestLayout chain can
work in this runtime. The run then segfaulted in guest/native code
before composition completed (see below), so end-to-end rendering is
not yet confirmed.

A second experiment — treating draw `invalidate` on a still-0×0 view
as a re-measure trigger (`mark_layout_requested`) — never got to fire
because the run crashed before composition reached draw invalidation.

## Separate blocker: segfault during composition

Both instrumented runs that progressed into composition died with a
guest SIGSEGV (`mach-exc type=1 pc=0x0`, host backtrace inside the
interpreter) tens of seconds to minutes in, while frame callbacks were
active. Tasks.org ships native libs including
`libandroidx.graphics.path.so` (used by compose graphics) and
`libsqliteJni.so`; only sqlite is visibly loaded in early logs. The
crash did not occur in short uninstrumented runs, but those also never
reached deep composition, so it is most likely pre-existing and
surfaced by composition progress rather than caused by the experiments.
It blocks every end-to-end validation of the measure fix and probably
needs to be fixed first (or composition otherwise accelerated — see
below).

## Practical implications

1. Everything in this pipeline is gated on interpretation speed:
   composition alone is ~90s+ of wall clock, so each experiment cycle
   is minutes. The crash hits before composition completes, so a
   faster interpreter (or a way to fast-forward composition) would
   multiply experiment throughput.
2. When the crash is fixed, the most promising re-measure trigger is
   the draw-invalidation signal: `invalidate` on a view whose
   host-measured size is still 0×0 means the host measurement is stale
   (compose never zero-sizes a view it intends to draw). Patch sketched
   in `view.rs` `invalidate` handler: call `mark_layout_requested`
     when `P_MEAS_W/P_MEAS_H` are both 0. Validate no measure-storm on
     legitimately zero-sized views.
3. Alternative/complementary: mimic AOSP phase ordering — drain frame
   callbacks before driving the layout pass within the same tick
   (already the case) **and** re-drive measurement whenever frame
   callbacks ran since the last pass, not only when `view_gen` bumped.

## Reproduction / instrumentation

Instrumented patches used (trivial, not committed):

- log every `View.requestLayout` receiver and class (`jdk/view.rs`)
- log choreographer frame-callback pushes unconditionally

Run: `./target/debug/ovelo run org.tasks` — black phone-shaped window,
lifecycle completes (`dispatch done — opening window`), frames tick.
