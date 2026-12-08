# Voice Recorder fragment-content leaf — 2026-12-08

This note preserves post-cleanup Voice Recorder evidence that parallel lanes
appended to the immutable archive before the documentation contract was
enforced. If you are continuing this investigation, append new dated entries
HERE — never to `docs/archive/`.

## Current state

The voicerecorder gate failure is definitively scoped to fragment-content
materialization in classic views — explicitly NOT a Compose issue. Gates were
7/8 green at the time of the entry.

## Raw entries

### cont.582 — gates 7/8 green; voicerecorder definitively scoped to fragment-content materialization (classic views, NOT compose)
Gate suite on HEAD: PASS canonical-sweep/typing/del/backspace/
selection/notes-typing/notes-persist; FAIL voicerecorder ("no new
recording file — session never started"). Fresh capture /tmp/vr-now.png:
tab bar and search render, Recorder tab is selected, but the content
area is EMPTY — the mic button/timer never materialize. Key scoping
fact: fossify voicerecorder is a CLASSIC-VIEWS app (ViewPager +
fragments) — the composition-resolution work (cont.580-581) does not
apply. The fragment's view either never inflates or inflates zero-sized.
This is a REGRESSION from the earlier working state (recording once
produced real 13808-byte .m4a files, cont.~530s era) — the break window
covers the parallel lane's measure/fragment lifecycle rework. Next
segment entry point: trace RecorderFragment.onCreateView execution and
the fragment container's measure/layout — check whether the fragment
view is attached at all (P_ATTACHED pseudo) and what the ViewPager's
child count/frames are. NOT to be re-examined: composition invalidation
chain (proven working end-to-end, cont.581), thread attribution,
snapfast, global snapshot advance.
