# ovelo agent notes

## Build/test hygiene (hard-won)

- The `cargo` in PATH was once a broken mise shim that silently left
  `target/debug/ovelo` stale — builds "succeed" but the binary never
  updates, invalidating every probe. The shim era path
  (`/Users/N3275/.cargo/bin/cargo`) no longer exists; PATH cargo is now
  the rustup toolchain (verified working 2026-12-16). Regardless, ALWAYS
  verify the binary timestamp after building (`ls -l target/debug/ovelo`)
  before trusting any probe — an entire investigation thread was lost to
  the stale-binary trap once.
- Tests: `cargo test -p ovelo-dexrt` currently passes 329 unit tests plus 1 integration test (verified 2026-12-08; fast).
- New probe/test modules inside crate sources must be `#[cfg(test)]` and must pass strict workspace Clippy before push; otherwise they compile into the production lib and reintroduce dead-code/lint failures on main.
- Before any runtime probe: `pkill -x ovelo` — leftover processes steal
  the window focus and corrupt measurements.
- Census scripts must set `OVELO_PICKER_CANCEL=1` or the picker blocks.
- Cold-boot results can be flaky — repeat before trusting a negative.
- POSIX struct-accessor shims are ALL-OR-NOTHING: shimming a subset of a
  family (pthread_attr_* was the case) leaves the rest falling through to
  host_dlsym, and the two layouts mix in ONE buffer — worse than either
  consistent world. Guest Rust std's spawn-verify chain reads back zero
  stack size and dies EINVAL (cont.7500). Enumerate the whole family when
  extending; prefer the GUEST-sized layout since buffers are guest-allocated.
- Input-script logical coordinates are ~0.7x the screencapture pixels
  (logical vs physical scaling) — a tap aimed at a card center using
  capture coordinates lands below it. Prefer `tapview <text>` which
  resolves visible text at fire time; use raw coordinates only for
  elements with no text.
- CLICLICK FOCUS FAILURE (cont.9989): host-side cliclick taps often fail to
  FOCUS EditText fields when layout is compressed — the visible box is not
  the view's real hit frame. Buttons with correct layout work fine, so the
  failure masquerades as an app-specific text-input defect. The guest input
  pipeline is healthy: OVELO_INPUT_SCRIPT taps/types (real MotionEvents)
  focus and enter text correctly. NEVER record a text-input-negative verdict
  from cliclick evidence alone — re-probe with an input script first.
- `shot FILE.png` input-script command writes the bare guest surface
  (logical resolution, no window chrome) — the ovelo counterpart of
  apksim's control `shot`. For any fidelity comparison use surface shots,
  not screencapture: see docs/oracle-comparison.md for the whole
  oracle workflow (apksim ground truth, viewtree vs dumpview diffing).
- INPUT COORDINATES ARE THE LOGICAL VIEW-TREE SPACE DIRECTLY: the
  `dumpview` script command prints every view's logical frame, and raw
  `tap x y` hits exactly those coordinates (verified on billthefarmer
  Notes/Editor toolbar buttons, cont.9990). X is 1:1 with capture pixels;
  capture_y = logical_y + ~28 titlebar ONLY for the toolbar region —
  deeper in the window the rendered raster can disagree with logical
  frames entirely (nested ViewSwitcher children get broken frames like
  `0,0,24,24` at the parent origin and render tens of pixels away —
  hit-testing follows the logical frame, so the FAB is both visually
  misplaced AND untappable; runtime layout defect, affects FAB-heavy
  apps). Never guess coordinates from the capture: run `dumpview` first
  and tap the printed frame centers.
- SHOT CANNOT SEE THE WEBVIEW OVERLAY: the input-script `shot` command
  captures only the dex-rendered surface — the native WKWebView overlay
  (ovelo-host's real browser) is composited by the window server, not drawn
  into the guest surface. WebView apps therefore measure qcolors~2-3
  ("blank") while rendering perfectly on screen — an entire 38+ app lane
  was misclassified blank this way (cont.10543n). For WebView-lane
  verification use host-side capture: find the window id with Quartz
  CGWindowListCopyWindowInfo and `screencapture -l<wid> -o -x out.png`.
- HOST-CAPTURE qcolors ARTIFACT (cont.10543t): the macOS titlebar's
  anti-aliased caption text contributes hundreds of unique colors by
  itself — a blank solid-fill window with a captioned titlebar measures
  qcolors in the hundreds. qcolors from screencapture is a PRE-FILTER
  ONLY; every count decision requires visual grid review.
- HARNESS WRAPPER BINARIES GO STALE: ~/harvest/oprobe is a snapshot COPY
  of the ovelo CLI used by pvtarget/pverify harnesses — after ANY rebuild
  it silently tests the OLD runtime. `cp target/debug/ovelo ~/harvest/oprobe`
  before every harness run (z278-era trap, cost a sweep review cycle).
- PARALLEL SWEEP HARNESS (/tmp/psweep.sh): window matched by owner PID,
  kill by PID, no pkill — safe for N-way parallelism on one machine.
  Never wrap the launch in `timeout` when PID-matching: timeout FORKS,
  so `$!` is the timeout process and the window owner PID never matches.
- INPUT INJECTION IS GLOBAL: OVELO_INPUT_SCRIPT taps/types go to whatever
  window is focused, so NEVER run a scripted app probe concurrently with
  the gate suite — the gates boot their own apps and steal focus, both
  evidence streams corrupt invisibly (an entire feeder e2e run was lost
  this way, cont.7497 era). App probes and gate runs are mutually exclusive.
  COROLLARY (cont.10543h): `shot` captures whatever window is up — a stale
  ovelo process from a previous probe leaks its surface into the NEXT
  app's shots (batch-verified VLC content landing in omninotes-named
  files). Batch harnesses must `pkill -x ovelo` and settle ~1s between
  apps, and per-app evidence must be rechecked when shots look wrong.
- BUILD-GENERATION PRUNE RACE: never prune target/*/build/ovelo-dexrt
  generations while ANY cargo test/clippy shell is still running — the
  live build IS one of the newest generations but its out/ objects
  disappear mid-write and the compile dies with "could not write
  output … No such file or directory", forcing a full rebuild. Finish
  or kill compile shells first, then prune.
- DISK FULL is a recurring environment failure (hit twice: r23, r30):
  debug probes (HOTCALL/DRAINDBG) write 30-70MB logs each into /tmp
  and the suite's later gates then fail with EMPTY failure messages
  `FAIL name ()` — the empty message IS the disk-full signature
  (tail of an unwritable log). Before trusting any gate FAIL batch,
  check `df -h /` first. Cleanup order that works: delete stale
  /tmp/*.log probe logs, then `rm -rf target/debug/incremental`
  (2.4G, rebuilds lazily) — never cargo clean (full rebuild).
  The heavyweight accumulator is `target/debug/build/ovelo-dexrt/`:
  every cargo test generation copies a fresh ~300MB test binary into
  its fingerprinted out/ dir and NONE are ever collected — 52
  generations = 15GB observed (2026-12-16). Reclaim with
  `cd target/debug/build/ovelo-dexrt && ls -t | tail -n +3 | while read d; do rm -rf "$d"; done`
  (keeps the 2 newest generations; cargo rebuilds anything it still
  needs).
  Debug flags must be treated as log-size hazards on any probe that
  runs longer than a minute.
- SWEEP PROCESS HYGIENE (cont.10544g): killing a sweep script with
  `pkill -f scriptname` leaves the split-worker subshells alive — they
  keep launching probes invisibly, and a relaunched sweep then doubles
  the parallelism (263 concurrent ovelo processes, load 28, observed).
  Kill with `pkill -f 'bash /tmp/<script>'` covering workers, then
  `pkill -9 -x ovelo`. Separately: cargo-test binaries
  (target/*/deps/ovelo_dexrt-<hash>) can survive for HOURS after the
  test run and burn CPU — psgrep `ovelo_dexrt-` and kill them before
  trusting load-corrupted sweep evidence.
- FOREIGN CPU HOGS corrupt all timing-based evidence: leftover iOS
  Simulator runtime processes (from an emulator-baseline experiment)
  once consumed 400%+ CPU, inflating cold-boot-to-window from ~10s to
  40s+ and producing systematic NO-WINDOW false negatives in mining
  batches (cont.9487). Before trusting slow-boot or NO-WINDOW evidence,
  check `ps aux | sort -k3 -rn | head` for non-ovelo CPU hogs and kill
  them (`xcrun simctl shutdown all` for simulators). Boot timeouts must
  be calibrated to a quiet machine (45s is safe under load, 30s was not).

## Probe-test generation hygiene

- Every generated `mod *_probe_tests` must be `#[cfg(test)]` before commit;
  otherwise the non-test library compiles all helpers and strict Clippy fails
  with dead-code/unused-import errors. Never insert a new probe module between
  an existing `#[cfg(test)]` attribute and the module it annotates — that
  steals the attribute and leaves the older module compiled into production.
- Prefer `assert!(r.is_err(), ...)` over `assert!(matches!(r, Err(_)), ...)`.
- Remove unused probe constants/imports and run the strict workspace Clippy
  command before pushing a probe-generation wave.

## Debug env vars

`OVELO_STUBDBG` (unimplemented framework surface — best defect mine),
`OVELO_METHDBG` (method-name trace filter), `OVELO_TRACE_THROW`
(exception origins), `OVELO_TRACE_FIELD`, `OVELO_THEMEDBG`,
`OVELO_PSEUDODBG`, `OVELO_MTRACE`, `OVELO_MANIFESTDBG`,
`OVELO_INPUT_SCRIPT` (deterministic input injection; leading ms is
relative to the running script clock, with command-specific padding — see
`tools/input-harness/README.md` for exact syntax). CRITICAL: the variable
takes a FILE PATH, not inline script text — the runtime does
`fs::read_to_string(&path)` and inline text silently injects NOTHING.
An entire window of input-dead verdicts was invalidated by this
(cont.9491). Always write the script to a file and pass the path.
SECOND TRAP (cont.9921): the leading ms field is a CUMULATIVE DELTA
added to the running script clock, NOT absolute time. Scripts authored
with absolute-looking times (8000/8900/9800) fire events at 8s/16.9s/
26.7s — an entire multi-week 'input stall' investigation chased this
artifact. Use small deltas (8000 then 900/900/...) for spaced taps.

## Runtime structure gotchas

- The method dispatch in jdk/android.rs is a giant else-if chain —
  adding a class arm EARLY shadows every later arm for the same class.
  Always grep for existing class arms before adding one (an
  AssetFileDescriptor regression was shipped this way).
- Shadowing is TWO-DIMENSIONAL: whole modules shadow later modules in
  the jdk/mod.rs fan-out order (math, lang, util, text, collect, io,
  time, android, gfx, gl). text.rs's DecimalFormat/NumberFormat is the
  canonical implementation and completely shadows io.rs's duplicate —
  which only ever fires for `Ljava/text/Format;` base-class invocations.
  Guest bytecode invokes inherited methods through the DECLARED receiver
  type, so base classes (`Format`, `NumberFormat`) must be covered;
  discriminate receiver families with `jdk::class_of`. When consolidating
  a duplicate, compare argument extraction fidelity first — text.rs read
  Number arguments as `_ => 0.0` while io.rs extracted host slots, and
  consolidating naively reintroduced the exact bug being fixed (cont.551).
- Shadowing is THREE-dimensional in android.rs: beyond else-if chain
  order and module fan-out, context_call uses funnel/impl two-level
  matches — an OUTER match whose giant name list gates entry, feeding
  an INNER match with the per-name implementations. Moving a method
  from a stub arm to a real implementation requires the name in BOTH
  lists; dropping it from the outer funnel silently unresolves the
  method and kills calling activities in onCreate (acrylic regression,
  cont.1008).
- TRACETHROW ONLY SEES DEX-RAISED EXCEPTIONS: the `[throw]` print sits in
  the dex athrow path — host-thrown exceptions (vm.throw_builtin, 677 call
  sites including every iget/iput null-receiver NPE) print ONLY under
  OVELO_THROWDBG=1 as `[throwdbg] vm-throw`. An iget NPE therefore leaves no
  `[throw]` trace at raise; it appears there only if it later propagates
  through dex frames. Any "no exception visible" evidence gathered without
  THROWDBG is meaningless for host-emulated framework machinery — the z97
  mVMS false-positive cure (addendum 6→7) came exactly from this trap.
  When hunting a silent abort, always run BOTH flags.
- Method tracing via OVELO_METHDBG prints to stdout (block-buffered) —
  negative trace evidence is meaningless if the process was pkill'ed
  before flush. eprintln-based flags (draindbg/inputdbg) survive.
- The CLI (`ovelo-cli/src/main.rs`) registers host overrides that
  shadow dexrt builtins — when a builtin "should" work but doesn't,
  check for a CLI-side registered override.
- Host objects carry state in `HostState` variants + `pseudo_set/get`
  keyed fields; guest field reads on framework classes are served by
  `jdk::ifield` (owner, name) match arms.
- Constructors of host-only framework classes (ContextThemeWrapper et al)
  NEVER fire the dexrt "<init>" interception when dex instantiates them
  directly — the arm only fires through dex-subclass super-chains. Direct
  instantiation needs explicit constructor emulation registered via
  `vm.register_host` in ovelo-framework's guest.rs (the view constructor
  loop and the cont.6598 ContextThemeWrapper registration are the
  templates). Instrument first: a `<init>` arm that never fires is
  indistinguishable from correct behavior without a counter.
- Install store layout: `~/.ovelo/store/apps/<pkg>@<hash>/current` is a
  metadata file; the apk blob is `~/.ovelo/store/apks/<sha256>`.

## Debugging technique lessons (hard-won)
- TRACE_CALL only records invokes that resolve to HOST interceptions —
  dex-to-dex invokes (e.g. an overridden `Chip.setLines` calling the
  dex implementation) never appear, with or without AOT_HOTNESS
  forcing. When a filter produces zero hits, do not conclude the call
  never happens: check throw records (`thrown in X <- Y` caller
  chains) and methdump control flow instead. Conversely a host-throw
  record's `+NNNN` caller offset IS in the caller's method — methdump
  offsets are decimal, trace offsets hex (cont.10548y).
- methdbg/TRACECALL stdout block-buffering kills short probes: wrap
  the invocation in `script -q /dev/null env ...` — a PTY makes stdout
  line-buffered so methdbg lines survive a timeout kill (z97 addendum 9:
  performAttach sequencing on tremotesf was invisible until the PTY
  trick; without it the trace produced literally zero output).
- `methdump`'s const-string operand resolution is garbage (it prints
  unrelated method signatures as string contents) — never trust its
  string output; use the invoke targets and control-flow structure
  only, and resolve strings via TRACE_CALL argument dumps instead
  (cont.10548y).
- Never build a root-cause claim on a grep of probe output without checking the exact emit string in code first — a wrong-string grep (`ta_map_hit` vs real `ta_hit-map`) cost a full analysis cycle and produced a retracted journal entry (cont.10547i/j).

- An end-of-input XML parse error is NOT evidence of transport
  truncation. Before suspecting the byte pipeline, measure the text
  the parser actually receives (XMLDBG=1 prints chars= at setInput).
  websiterss's "entity reference not closed before end of input" was
  quick_xml aborting the whole parse at the first bare `&` in a URL —
  real-world feeds are full of technically-ill-formed ampersands that
  Android's kxml2 tolerates. Error strings an app displays may come
  from host dependency internals (quick_xml), not the host source
  tree — grep the cargo registry, not just crates/.
- A `[throw]` trace line is not proof of a defect: libraries use
  exceptions as control flow deliberately (Room's createOpenDelegate
  throws NotImplementedError by design as version detection, caught
  for the legacy createOpenHelper fallback). Verify whether the throw
  is caught before treating it as the bug.
- Exception stack frames printed by the app's own logger can attribute
  the failure to downstream propagation frames (feeders's kc2.g NPE
  looked like corrupt fields but the true origin was rr1.G's reflective
  annotation scan). Use OVELO_TRACE_THROW=1 to find the TRUE throw
  origin — it prints at raise time, not catch/print time.
- `null receiver calling X arg=I32(1)` means a raw boolean/int sits in
  a reference slot — type confusion upstream, not a null-object bug.
  Prime suspects: reflective invocation results (Method.invoke must
  box primitives — JVM contract), move-result/move-result-object width
  confusion, coroutine register spill/restore mismatches.
- Blend/pixel censuses mislead when transparent content dominates:
  simpletimetracker's "392k blends, all transparent black" looked like
  an alpha/compositing defect but was just views with no opaque
  background blending nothing over their rects — the real content was
  simply positioned off-screen. Before theorizing about rendering,
  check WHERE content draws (position census), not just what color.
- Pager/RecyclerView positioning: verify the CURRENT page's frame
  before theorizing scroll defects — in stt the pages were correctly
  positioned all along ((-411,0) / (0,0) / (+411,0)); the off-screen
  content visible in position censuses belonged to adjacent pages,
  which is correct behavior. Off-screen content in a census is not
  evidence of mispositioning.
- A rich mirror tree + correct chrome positions + blank window can
  mean the app is genuinely stuck in a loading state (count the
  ProgressBars in the viewdbg census) — distinguish "rendering broken"
  from "data never arrives" before investing in render-lane theories.
- OVELO_TRACE_FIELD='Lcls;.fieldName' traces both iget and iput for
  one field — the decisive tool for "is the field corrupt or is the
  reader confused" questions.
- When grep-counting in verify scripts, never write `VAR=$(grep -c pat
  x || echo 0)` — on zero matches grep prints 0 AND exits 1, so the
  fallback appends a second line breaking arithmetic. Use
  `VAR=$(grep -c pat x 2>/dev/null | head -1); VAR=${VAR:-0}`.


- LayoutParams pseudo-lane parity rule: framework LP classes can lack dex field metadata (constructor-only use). Width/height/weight/margins already have P_LP_* pseudo fallbacks on BOTH the ctor-write side and the lp_field_t read side — any LP field added to one side must be added to the other, and any NEW lp field lane must include the pseudo pair. gravity was missing both until cont.10549e; programmatic FrameLayout/LinearLayout children then pile at the parent origin.
- classify before theorizing: material-looking apps may be programmatic classic views with zero compose (qralarm: 9 android.widget views, no layout XML). Run one nodedump probe (`no root` lines list every walked view's class) before investing in compose-lane theories. Extend dump probes to print the mechanism value next to the symptom value (viewdump's lp=/grav= beside frame=) — one probe then decides.

## Obfuscation reality for library-keyed interceptions (hard-won)

- Modern R8 full-mode obfuscation renames EVERYTHING including kotlin
  stdlib, kotlinx-coroutines, okhttp and ktor — class AND method names.
  Feeder ships zero `Lkotlinx/` classes, zero `dispatch`-named methods,
  zero descriptors of the `;Ljava/lang/Runnable;)V` shape. Any runtime
  interception keyed on library names (the okhttp RealCall bridge,
  OVELO_HOSTIO dispatch bypass, CORDBG filters) is structurally blind
  for such apps — verify obfuscation level with a dex byte-scan BEFORE
  trusting negative evidence from name-keyed instrumentation.
- What survives: framework (`Ljava/`, `Landroid/`) names, string
  constants inside method bodies (library fingerprints like the HTTP/2
  preface), and ServiceLoader-kept entry classes. Fingerprint strings
  are the only reliable anchor for detecting library presence.

## Coverage-scan discipline (hard-won, cont.8236/8250)

- Coverage scans for unimplemented methods MUST grep ALL of
  `crates/ovelo-dexrt/src/jdk/*.rs` — the Matcher lane lives in io.rs,
  JUL in mod.rs, Random in collect.rs; scanning a plausible-looking
  subset twice produced duplicate shadowing lanes for ALREADY-implemented
  methods (JUL, appendReplacement). Duplicates shadow the canonical
  implementation and silently regress behavior.

## Map hash-index invariant (hard-won, defect #152 family)

- `HostState::Map` pair vectors are INDEX-CERTIFIED state: any mutation
  that moves positions (insert-in-middle, remove, reorder, retain,
  clear-with-repush) MUST go through `map_mut` (which conservatively
  bumps the owner's mutation generation) or bump explicitly via
  `map_owner_handle_create` + `map_mutgen_bump`. Direct
  `vm.heap.get_mut` pushes/removes escape invalidation invisibly and
  certify stale positions — lookups then strike WRONG entries and
  re-puts duplicate keys. The incremental insert maintenance in
  `map_put` is additionally gated on pre-put index validity; do not
  re-sync generations against an index that was not verified in-sync.

## Git/docs workflow notes

- `docs/investigating.md` conflicts constantly under concurrent sessions.
  Union-resolution must handle diff3-style conflicts: the `||||||| base`
  marker and its base section sit BETWEEN `<<<<<<< HEAD` and `=======` —
  a resolver that keys only on the three classic markers commits orphan
  `|||||||` lines and duplicated base content into main (cleaned in
  cont-era sweep; verify with `grep -cE '^(<|\||=|>)' after resolving).
- Merge automation must GATE on the suite result, not just print it:
  `grep 'test result'` exits 0 even when the line says FAILED, so an
  `&&` chain merrily pushes a red build (cont.8204 — a broken
  pseudo-key duplication landed red and had to be repaired on main).
  Extract the fail count and abort nonzero before committing.
- Scan the journal tail for the highest cont.N immediately before
  choosing a new entry number — the number space is contended and
  collisions force renumber PRs.
- Merge automation that resolves only docs/investigating.md will COMMIT
  conflict markers verbatim into source files when the conflict is in
  .rs code (happened in collect.rs, cont.8075 — broke the workspace
  build on main). After EVERY pull, scan all tracked non-archive files
  for `^(<{7}|\|{7}|={7}|>{7})` before committing; never trust
  `git commit --no-edit` blindly. Symptom to watch: a sudden workspace
  compile error on main mentioning "conflict markers". Also: conflict
  cleanup can eat `#[test]` attributes on adjacent tests — clippy's
  never-used-function warning is the tripwire.



- `docs/compat.md` is a curated snapshot, not an append-only journal.
  Do not add chronological `cont.N` investigation entries there; keep table
  rows short and put long evidence chains in a scoped investigation note.
- `docs/archive/` is historical evidence only. Do not read it for orientation
  or treat it as current truth; consult it only when tracing a specific fix,
  probe, or screenshot reference.
- `docs/macos-android-compat-runtime-design.md` is a current architecture
  snapshot; the chaptered v0.1 design referenced by older source comments is
  archived and aspirational, not current capability truth.
- After pushing a branch update, GitHub needs ~20-30s to recompute
  mergeability — poll `gh pr view --json mergeable` before merging.
- The journal append-war is continuous (main moves every few minutes
  with docs-only entries). The permanent local fix: `echo
  "docs/investigating.md merge=union" >> .git/info/attributes` — the
  union driver auto-resolves the append-only conflict on every rebase,
  no manual resolution needed. Then a tight loop (fetch, rebase, push,
  poll, merge) catches a merge window within one or two rounds.

## Network: github.com DNS interception on this machine

The corporate network transparently DNS-poisons github.com /
api.github.com (even queries to 8.8.8.8 are intercepted; answers in the
20.27.x.x range are bogus and TLS to them resets). Workaround already
installed: `python3 ~/ovelo-work/ghproxy.py` — a local CONNECT proxy on
127.0.0.1:8899 with static real GitHub IPs (140.82.112.x). Use:

    export https_proxy=http://127.0.0.1:8899

then `gh` / `git push` / `git fetch` all work (TLS stays end-to-end with
correct certs; the proxy only maps hostnames to hardcoded IPs).
Symptoms of the poisoning: curl exit 000, "TLS handshake timeout",
`gh` hanging silently. Check `pgrep -f ghproxy.py` first and restart it
if dead. If the hardcoded IPs ever rot, find fresh ones via
`nslookup github.com` on an untampered network (GitHub uses 140.82.x.x).

## Identity-semantics defects (hard-won, cont.7452)

- JDK-identity-sensitive callers (cache keys, `==` comparisons) silently
  break when host factories mint fresh objects per call. kotlin-reflect's
  moduleByClassLoader keys RuntimeModuleData on ClassLoader IDENTITY via
  WeakClassLoaderBox — ovelo returning a fresh ClassLoader object per
  getClassLoader() call meant the cache never hit and every primitive
  typeOf re-parsed the whole kotlin_builtins bundle (~21K protos, ~85s
  interpreted). Fix: fw_singleton for all ClassLoader sites. Audit any
  host-object-producing getter for singleton semantics before trusting
  library-level caching behavior.
- "Infinite grind" vs "slow": distinguish via repeated counter sampling
  (OVELO_HITDBG deltas across two dumps), not one-shot stack dumps — the
  typeOf "infinite loop" was finite-but-85s per iteration.
- OVELO_HITDBG=name-substr[,substr2] counts method entries at exec_frame;
  eprintln-dumps every 10M steps — survives pkills, unlike stdout tracing.
- `pkill -x ovelo` never matches the probe harness binary: macOS
  truncates process names to 15 chars so `oveloprobe9` appears as
  `oveloprob`. Use `pkill -f oveloprobe9` — a stale probe once
  contaminated an entire experiment round (zombie window + empty logs).

## Fragment/navigation lanes (hard-won, cont.10544a)

- androidx NavHostFragment.onViewCreated parent-tags the layout container
  ONLY when `view.getParent().getId() == fragment.getId()` — the container
  id must be seeded BEFORE static fragment inflation drives the lifecycle,
  or findNavController throws in MainActivity.onCreate and the whole
  nav-host lane dies with chrome intact and content empty.
- Navigation destination fragments live in the NavHostFragment's CHILD
  FragmentManager — any fragment scan must recurse into child managers
  (mChildFragmentManager) or it sees only the host.
- Kotlin-compiled androidx (navigation 2.6+) field names: graphId,
  viewParent, navHostController$delegate — NOT the java-era m-prefixed
  names. Field-trace filters must match the kotlin spellings.
- OVELO_METHDBG prints to block-buffered stdout: narrow filters never
  flush before pkill and produce false-negative evidence. Use a broad
  filter ('Nav') so trace volume flushes blocks early.
- SavedStateRegistry restore is NOT idempotent in androidx, and ovelo's
  architecture double-drives it for unobfuscated fragments: the host
  drive (for R8 families) plus the dex's own performAttach chain. The
  second performRestore throws "SavedStateRegistry was already restored"
  inside fragment attach; the downstream repeat symptom is
  "SavedStateProvider with the given key is already registered" in the
  NavHostController lazy — read the FIRST crash in the chain (attach),
  not the later registration noise. Host drive must be gated on
  performAttach name-resolution failure (cont.10545u).
- Covering-mechanism debugging order (cont.10548o-s): when content is
  invisible despite correct measure/layout/draw-walk evidence, check for
  a full-window dialog/overlay painting over it BEFORE digging into
  paint lanes. The `shot` input-script command captures the bare guest
  surface; surface==window exonerates compositing. OVELO_TOUCHDBG
  verifies whether input and dismiss actually fire (they usually do —
  do not assume input is broken). The invisible-rows root cause was the
  host dialog_show fallback seeding opaque surface fill behind dialogs
  whose dex-side decor already spans the full window legitimately —
  bottom sheets are full-screen BY DESIGN with transparent uncovered
  regions. Compensating fills behind self-decorating content are a
  recurring sabotage pattern (same class as the respread heuristic).
