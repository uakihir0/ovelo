# ovelo runtime architecture (current snapshot)

This document describes the architecture of the implementation in this
repository **as of 2026-12-08**. It supersedes the aspirational v0.1 design,
which is preserved at
[`docs/archive/macos-android-compat-runtime-design-v0.1.md`](archive/macos-android-compat-runtime-design-v0.1.md)
for historical context. Source comments that mention “design doc §NN” refer to
that archived chaptered document, not to a current contract.

For measured app behavior, use [`docs/compat.md`](compat.md). For debugging
practice, use [`docs/investigating.md`](investigating.md).

## Architectural shape

Ovelo is a compatibility layer rather than an emulator:

1. **APK ingestion** parses ZIP structure, binary AndroidManifest XML,
   resources, dex inventory, splits, and signatures. Installation commits APK
   bytes and metadata into a content-addressed store under `~/.ovelo/store/`.
2. **Dex execution** merges `classes*.dex` into one runtime. The dex VM
   interprets bytecode, uses Cranelift AOT for eligible integer-typed methods,
   manages objects/statics/exceptions/monitors, and models enough JDK/Android
   framework behavior for real apps.
3. **Host framework model** implements Android framework objects in Rust rather
   than running AOSP framework dex. Activities, Views, resources, fragments,
   menus, dialogs, SQLite/Room support, content resolution, preferences, and
   lifecycle machinery are host objects whose state is exposed back to dex.
4. **macOS presentation** maps the current guest view/composition tree into a
   host window. Input events are translated into Android motion/key/input events;
   scripted input can bypass macOS event delivery for deterministic probes.
5. **Native boundary** can load selected ARM64 ELF libraries and call them
   through a real JNI bridge. This is sufficient for some workloads (for example
   box2d physics in the libGDX pinball app) but is not arbitrary JNA/uniffi
   interop.
6. **Graphics compatibility** is split by path. Dex-side GLES compatibility
   is interpreted/flattened through the CPU/2D pipeline; selected native
   renderers can instead forward GL calls to macOS OpenGL through a CGL/FBO
   bridge with readback on swap. Neither path is a complete EGL/GLES/Vulkan
   implementation.
7. **Diagnostics** record install/run outcomes, guest crashes, unsupported
   surfaces, and gate evidence. `ovelo diagnose` writes ledger entries under the
   store; regression scripts live under `tools/`. The supervised worker contains
   Rust panics, but native guest code runs in-process and fatal native calls can
   still terminate the host process.

## Important design constraints

- **Host-model fidelity beats API count.** A small API implemented with correct
  Android semantics is more useful than a broad stub. Silent stubs and silent
  resolution misses have repeatedly hidden real defects.
- **Dex bytecode remains authoritative.** Host shims must not bypass guest
  control flow except at deliberate framework boundary points. R8 obfuscation
  makes name-based interception fragile; prefer semantic/framework-level hooks.
- **Threading and coroutine behavior are compatibility-critical.** Many real
  app failures are lifecycle/scheduler/resumption timing defects rather than
  missing drawing calls.
- **Layout is part of correctness.** MeasureSpec semantics, view frames,
  visibility/alpha, popup ownership, and overlay compositing determine whether
  input hits the right object and whether the user can see the UI at all.
- **Evidence beats apparent reachability.** A screen render is a milestone, not
  feature support. Compatibility rows should identify the actual flow verified.
- **Unsupported hardware should fail explicitly or degrade deliberately.**
  Silent `AudioRecord` input is a deliberate compatibility fallback, not proof
  of microphone capture support.

## Signature and install behavior

APK Signature Scheme v2 is verified when present. If no v2 block exists, the
v1/JAR signing chain is verified. v3/v3.1 blocks are detected and reported but
not independently verified yet. Split installs are committed as a set; failed
verification must not activate a partial install.

## Runtime boundary map

| Layer | Current implementation |
| --- | --- |
| APK/resources | `ovelo-apk`: ZIP, AXML, ARSC, signatures, install store |
| Dex parser/tools | `ovelo-dex`: parser/verifier plus disassembly examples; CLI `ovelo disas` |
| VM/framework surface | `ovelo-dexrt`: interpreter plus Cranelift AOT, heap, active ELF loading, JNI, resources, JDK/Android compatibility arms |
| Host framework objects | `ovelo-framework`: View/Activity/storage/service models and guest UI integration used by the CLI |
| UI/raster/window primitives | `ovelo-ui`: text, raster, BufferQueue/window primitives; some EGL/Vulkan exports remain prototype shims |
| macOS host | `ovelo-host`: windows, presentation, input/IME, app bundles |
| Native libraries | active loader and JNI bridge in `ovelo-dexrt`; `ovelo-elf`/`ovelo-jni` are unwired workspace prototypes |
| CLI/orchestration | `ovelo-cli`: inspect/install/run/diagnose/gate/disas and probe scripting |

## Dex execution and JIT architecture

The interpreter remains the semantic authority. Cranelift compilation is lazy
and hotness-gated in app runs; compiled code is an optimization over the same
runtime services rather than a separate execution semantics. The current tiers
are:

1. **Exact-service compiled lattice.** Integer/control-flow dex plus field,
   array, allocation, string-constant, cast, monitor, invoke, and exception
   operations are emitted only when their runtime-service boundaries preserve
   interpreter behavior. Switch payload padding and other data-shaped dex
   bytes are excluded from executable emission.
2. **Coroutine/GC-safe native frames.** Compiled frames spill all dex register
   lanes before every runtime-service edge. Frames that can reach a service
   register their backing store as conservative GC roots; service-free leaves
   skip that scaffolding. Loop headers charge a cooperative quantum so compiled
   loops cannot starve guest suspension, input, or collection.
3. **Lane-preserving invoke.** For an exactly resolved compiled callee, the
   trampoline can pass raw i64 lanes directly without typed `V`
   reconstruction. Static and direct calls key the lane decision by method
   reference and kind; virtual and interface calls additionally key by the
   receiver's concrete class and resolve through that receiver's virtual
   table. This is conservative: constructors, synchronized methods, pending
   class initialization, host/fast-path interception surfaces, dynamic
   pseudo-marked receivers, depth-cap pressure, argument-width mismatches,
   non-instance receivers, and unresolved or not yet compiled callees all
   fall back to ordinary dispatch. Permanent negative decisions are cached;
   temporary states are not. Pooled callee register files preserve capacity
   and zero only lanes that must be collection-visible immediately (notably
   the hidden exception lane), because dex lanes are SSA-defined by the
   callee prologue and fully spilled before service-visible collection.

Current controlled microbenchmarks place an interpreted simple invoke around
200ns, the ordinary compiled trampoline around 110-160ns, and
lane-preserving static or virtual leaves around 8-13ns. These are mechanism
measurements, not application-level speedup promises.
4. **Fastpath lanes.** Host-intercepted methods (JDK builtins, atomics,
   collections, intrinsic pure functions) cannot dex-lane — the lane gate
   correctly rejects interception surfaces — yet they dominate measured
   invoke volume in real apps. Fastpath lanes key the exact resolved
   owner+name+signature to a small integer tag and execute the host arm's
   exact operation directly on raw lanes inside the trampoline, before the
   dex-lane audit. Bit-exactness is structural: lanes either share the host
   arm's implementation verbatim (extracted common helpers) or reproduce
   observably-equivalent behavior under a proven envelope, falling through
   to ordinary dispatch outside it. Mutating lanes (atomic CAS/put, map and
   array fills, constructor slot writes) perform the identical heap
   operations the host arm does, including index-certified mutation paths.
   Tags 21-31 are reserved for the compose runtime extraction family; the
   `aot_fp_lane_tag_space_no_collision` regression pin guards the allocation.
   Every family carries an `OVELO_NO_*` kill switch, and
   `OVELO_NO_SWTFAST` disables the whole lane system. Collection lanes fire
   only for host-backed (`Obj::Host`) and array-backed (`Obj::Array`)
   receivers, never for `Obj::Instance`: a dex class implementing or
   subclassing the collection contract carries dex overrides whose virtual
   dispatch a host-helper lane would shadow (the K-9 gate-r82 regression —
   compose screens rendered blank until the Instance exclusion landed).
   Because the host arms themselves answer through shared
   `list_len`/`map_len`/`list_get` helpers unconditionally for the laneable
   receiver shapes, the lanes call the same helpers and are bit-exact within
   that envelope. Measured effect in the feeder/K-9 census windows: 42-82%
   of compiled invokes resolve through lanes (post-stage-30 census:
   feeder 84%, K-9 71%), with single hot methods (Intrinsics.compare,
   AtomicInteger.get, Thread.getId) reaching 100k+ lane hits per window.

   CRITICAL — static reference, not dynamic resolution: the callee midx the
   trampoline receives is the static callsite reference emitted verbatim
   from the invoke instruction, never the dynamically resolved method. A
   fastpath lane keyed on a non-final virtual method therefore fires for
   EVERY receiver class whenever the callsite happens to reference that
   exact owner statically — shadowing dex overrides wholesale. This is the
   gate-r86 silent-corruption mechanism: Object.equals/hashCode lanes fired
   through Object/Any-typed callsites for kotlin data classes carrying dex
   overrides, corrupting state with no exception divergence. Lanes on
   non-final virtual methods (fp89/90 equals/hashCode, fp92 generic
   getters) must prove dispatch exactness before firing, and exclude
   invoke-super. The proof walk (fp_resolution_exact) mirrors
   resolve_virtual's superclass scan with one extension the cached
   resolver cannot express: when the chain leaves dex-defined classes (a
   host-class terminal), no dex override can exist anywhere below it, so
   for host-family methods the dispatch necessarily lands on the host
   implementation the lane mirrors — without this, no receiver whose
   hierarchy contains any host class (exact AtomicInteger/Thread
   instances included) could ever prove exactness. Final-class receivers
   need no resolution reasoning at all: a String receiver's dispatch of
   equals/hashCode/toLowerCase lands on String's override by construction,
   so the fp89/90 arms answer content semantics for string receivers
   directly. Lanes are only inherently immune when the method is final,
   the owner is a final class, or the receiver-representation envelope
   (host-backed only) cannot be satisfied by any dex implementation.
   Envelope misses are not the end of the fast path: the tier-3 compiled
   lane remains available for fp-tagged callsites whose resolution lands
   on a plain dex implementation, because running the callee's own
   compiled code is always semantically correct — this is what converts
   dex iterator hasNext, data-class equals/hashCode overrides, and other
   virtual dispatches the static-reference fp lanes cannot answer. Only
   resolution onto the fp-tagged method itself stays excluded (that
   method's fp lane or host implementation is the authoritative
   semantics), along with the host-interception checks. Compilation of
   lane targets is demand-driven: lane attempts feed the same
   heat_for_compile hotness counter the interpreter dispatch path uses
   (same eligibility evaluation, same OVELO_AOT_HOTNESS threshold),
   because trampoline-only callees — exactly the hottest ones —
   otherwise never accumulate the heat lanes need to arm. The compile
   cache self-marks attempts, keeping uncompilable methods to one try.
   Receiver-representation envelopes extend beyond the canonical
   Obj::Str shape where host machinery mints java.lang.String-typed
   objects as Host+StrBuf (preference keys, provider values): the fp19/
   fp46 lanes read the same inner string the host arms read through
   sv(), bit-exact because String is final. Host-minted strings more
   commonly materialize as Host+Empty objects whose content lives in
   the fields[P_DATA] slot — lane_str_handle normalizes both Instance
   and Host receivers through the same P_DATA resolution s_d uses,
   which is what converts the dominant feeder charAt shape (stage 39;
   measured 84.2% -> 88.8% lane hit rate). Owner-filter carve-outs are
   evidence-driven per family: a family leaves the filter only when no
   host interception of any kind is keyed on it (compose ui/node,
   core/view, camera so far), because resolution-first dispatch makes
   the compiled dex body of an unintercepted library method bit-exact. The owner filter checks the
   resolved owner only — androidx.compose.ui.node is carved out because
   LayoutNode/NodeCoordinator methods are pure dex layout logic and the
   dangerous measure entry points are already name-filtered.

   Frontier state (post-stage-50 census): the lane hit rate measures
   feeder 90.2% / K-9 78.4% of dispatch decisions, and because the
   census counts tier-3 compiled lane targets as hits, the residual
   misses are genuinely slow-path dispatches dominated by four
   structural categories: dex implementations correctly executed as
   compiled code (collection/iterator families), correct rejections
   where the receiver really does carry an override (data-class
   equals/hashCode), warmup-inherent compile latency, and
   filter-protected coroutine machinery (kotlin/coroutines stays
   filtered because the host emulates CoroutineContext.get/fold/plus/
   minusKey for host-minted contexts — a carve-out would shadow it).
   Constructor lanes need no resolution reasoning at all: invoke-direct
   never virtual-dispatches, so fp109 (String.<init>([CII)V) and the
   no-op constructor family are exact by construction. Host-arm
   allocation service is the complement frontier: lanes skip dispatch
   but host arms that clone per call (cursor row vecs, pushback tail
   vecs) still allocate — the O(1) pushback cursor conversion is the
   template, observably identical because every accessor slices from
   the cursor.

   Residual-miss case study (post-stage-51 census): PushbackReader.read
   stays the top feeder miss (~100k/window) by design — the lane covers
   reads satisfied from the pushback buffer, but a read with an empty
   buffer must pull from the underlying reader, whose per-source logic
   is exactly what the host arm already does natively; a lane covering
   it could not beat the arm. The Lj$/ (desugared-JDK) owner filter is
   the second structural block: it exists because canonicalization
   (Lj$/util/ → Ljava/util/) makes host implementations own instance
   shape, and a compiled dex constructor would mint dex-shaped instances
   the host arms cannot serve. Pure static helpers caught in the same
   net (ConcurrentHashMap.i, ~4k/window in K-9) stay interpreted; a
   method-level purity analysis could release them, but the per-call
   cost of these tiny helpers is small and the shape-corruption risk of
   a misjudgment is large, so the filter stays coarse deliberately.

   Blocking-IO contract (networking correctness invariant): every
   socket transport is non-blocking at the syscall level, and the
   blocking semantics Java callers expect live entirely in the pacing
   layer — socket_read_paced/socket_write_paced, poll_work_paced for
   connect and TLS handshakes on helper threads, and the accept queue
   loop. A transport left in blocking mode hard-freezes the worker
   inside the syscall and silently disables cooperative suspension,
   read timeouts and close interruption; the audit that established
   this invariant found exactly that in accepted sockets, the
   starttls-style upgrade path, and SocketChannel connect, plus
   single-shot channel read/write arms that surfaced WouldBlock as
   spurious IOExceptions instead of waiting. When extending the
   networking surface, never call a blocking syscall on a worker
   thread: pace it or move it to a helper thread and poll it.


## Verification model

The repository uses three evidence tiers:

1. **Deterministic gates** in `tools/run-all-gates.sh` for a small set of boot,
   input, persistence, and recording-finalization flows.
2. **Manual scripted probes** for deeper app flows; these are point-in-time and
   often flaky because composition and boot timing remain variable.
3. **Historical archive evidence** in `docs/archive/`, useful only for tracing
   how a fix or theory evolved. Archive entries are not current truth.

The design goal is to move high-value manual milestones into deterministic
gates once they are stable. Until then, compatibility rows must distinguish
“rendered”, “interaction reached listener”, “data flow completed”, and “gated”.

## Current non-goals and hard limits

- No GMS/Play Integrity/DRM substitute.
- No general Chromium-compatible WebView.
- No full GPU GLES/Vulkan implementation.
- No dependable camera/microphone/sensor hardware integration; most hardware
  services are absent or intentionally modeled as unavailable. `AudioRecord`
  currently returns silence rather than captured microphone input.
- No Flutter/Dart UI execution in the dex runtime.
- No arbitrary JNA/uniffi native interop despite partial real JNI support.

## Where design proposals belong now

Do not append new chronological design notes to this file or to the archived
v0.1 document. Small current-state corrections belong here. Larger proposals
should be scoped notes under `docs/investigations/` or a dedicated design note
linked from this file, with explicit evidence and a clear migration path.
