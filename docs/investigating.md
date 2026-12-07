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
  evidence series, and the dark cross-activity overlay is fixed. Active leaves
  are the unlock-card collapse (cyclic re-measure 304→EXACTLY/100→EXACTLY/12),
  missing TextInputLayout box-outline rendering, deterministic white-bar
  artifacts, uncertain entry-field population, and FAB hit-test divergence that
  blocks edit/save verification. The deterministic probe-blocker is now the
  kp201-family guest segv in the unlock window, decoded as a null+0x31 field or
  method dereference rather than control-flow corruption; capture a full segv
  line with thread-id/lr/insn evidence next. The BC F2m spin item is closed for
  the vault path (provider constructor bypass); do not re-work it without
  coordinating on general arithmetic semantics. Detailed post-cleanup notes are
  in [`docs/investigations/2026-12-08-keepassdx-probe-state.md`](investigations/2026-12-08-keepassdx-probe-state.md).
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
- **Census surface**: boot-visible implementable stubs are currently exhausted
  across the canonical app set. Interaction-driven census is now the productive
  variant: K-9, Open Sudoku, Fossify Notes, and Voice Recorder each exposed
  disjoint high-frequency stub populations that were implemented and verified
  down to zero hits for their probed flows. New census yield requires additional
  apps or deeper interaction coverage.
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

- readDocumentStreamed loop (jadx): `while(true){ if(readNextNode){ if(xpp.next()==1) break } else readNextNode=true; eventType=xpp.getEventType(); if 2→readXmlElement, if 3→endXmlElement }`. Sub-readers consume child tokens internally and set readNextNode=false to signal position already advanced.
- kp320 at stall: process at 99.9% CPU = BUSY LOOP in dex code, not suspension — distinct from the kotlinx resumption leaf (or a spin-masked version of it).
- Log pattern at stall: `readDocumentStreamed readNextNode=true` ×13980 then repeating `EVENT CODE : 3` + `Token unknown type0`. The loop keeps iterating with readNextNode=true yet RAF shows NO next#65 print — either (a) next() is entered but never returns/never prints (host advance stuck despite pre-materialized array — impossible unless the print precedes the advance and the array walk loops), or (b) next() IS returning but the RAF print is conditional on pos advancing and pos is stuck at 154 — i.e. **text_advance failing to advance past the first Group event**, returning the same event forever. If next() keeps returning END_TAG(3) for the same position, the dex loop spins exactly as observed. LEAF: the host parser's position advancement after the Group start token — check TextXml next/advance implementation for a pos-update bug (e.g. events vec index vs pos mismatch, or next() returning getEventType() of the OLD pos without incrementing when the event is a Start with children).
- Also unexplained: events array is built eagerly, so total size is known — if pos never advances, END_DOCUMENT never arrives and the loop can't break. Verify by checking what next() returns at pos=154 in a unit repro: feed nested1 XML plaintext into the host parser directly in a dexrt test.
