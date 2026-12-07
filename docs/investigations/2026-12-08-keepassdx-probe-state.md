# KeePassDX probe state — 2026-12-08

This focused note preserves post-cleanup KeePassDX investigation evidence that
was accidentally appended to the active guide by parallel lanes. It is not a
new append-only journal; update the current map in `docs/investigating.md` when
a leaf closes. Entries cont.623-626 are already preserved in the immutable
archive because they landed before the cleanup merge.

## Current synthesis

- Measure collapse is fixed for the entry chain; kp596 evidence shows stable
  360x56 group rows and correct fill termination.
- The unlock-chain collapse remains open: exactness reaches the chain but
  cyclic re-measure collapses 304→EXACTLY/100→EXACTLY/12.
- Popup dismissal machinery now fires cleanly, but the async 12/12 regression
  test is still owed.
- Edit/save verification is blocked because taps at the visually correct FAB
  position do not engage edit mode; suspect mirror-geometry/hit-test divergence
  rather than coordinates.
- Long probes are blocked by the kp201-family segv in the unlock window. The
  current interpretation is a guest null+0x31 dereference, not a jump to null.

## Raw post-cleanup entries

cont.627 — kp598 edit-flow v2 negative: t350 STILL view-mode — tap at corrected (320,595) did not engage edit mode. The FAB hit-test or its click dispatch is the suspect (not coordinates): either (a) the FAB's host rect doesn't match its visual position (mirror-geometry divergence — same family as the white-bar artifacts), or (b) the tap lands but the dex click listener doesn't fire (touch dispatch leaf), or (c) edit mode engages but renders identically (unlikely — real edit mode shows different chrome). NEXT for this thread: TOUCHDBG probe logging the hit node for a tap at (320,595) in entry state — names whether hit-testing diverges from visuals. This thread is DEPRIORITIZED behind kicker items 4-5 — edit/save verification is blocked on hit-test fidelity, not on the app chain. Note: unlock flow taps DO land correctly (145,209 hits password field) so the hit machinery fundamentally works — the divergence may be specific to elements whose mirror positions are corrupted.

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
