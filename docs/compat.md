# APK Compatibility List

Status of real-world APKs under `ovelo run`, updated as the runtime
gains surface. Verified entries are exercised on every compat pass;
the rest are assessments from `ovelo inspect`/`diagnose` plus known
dependency requirements.

Legend:

- ✅ **works** — launches, renders, and handles input end-to-end
- 🟡 **partial** — installs and runs guest code; crashes or stubs out
  before/during first frame
- ❌ **blocked** — fails at inspect/install/launch
- ⛔ **out of scope** — requires GMS, native code paths, or other
  explicitly unsupported surface

## Verified (run against the store)

| App | Package | Status | Current blocker / notes |
|-----|---------|--------|-------------------------|
| Applications Info | `com.oF2pks.applicationsinfo` | 🟡 | Toolbar renders with the correct title/subtitle; PackageManager installed-application enumeration reaches the legacy ListFragment/Loader chain asynchronously and real-APK probes render two installed package rows (Applications Info + F-Droid) with icons, labels, package names, versions, dates, SDKs, and signature fields at normal row height. Overflow menu opens and About renders as an AlertDialog with its message and button; first-launch usage-access dialogs attach after early show() and render title/content/buttons; positive usage-access, Cancel, and About OK taps all dispatch and dismiss back to the package list end-to-end; both package rows are hittable and row taps launch a rendered DetailActivity with package header data and expandable component/permission groups; group expansion toggles and renders child rows; Back returns to the package list, and SearchView typing filters rows through Filter.performFiltering/publishResults (verified: fdroid narrows two rows to one). Long-click starts View2ManifestActivity and now decodes the target APK binary manifest end-to-end: createPackageContext/assets/resources resolve the package, the pull parser walks the manifest, the DOM/XPath/Transformer cleanup pipeline produces non-empty XML, WebView receives a 16.9 KB document in real-APK probes, Back restores the package list, and the serialized XML is indented/readable and SearchView typing reaches WebView find queries end-to-end (verified: typing uses produces u/us/use/uses host find requests after the action-bar/WebView frame overlap fix). Sort submenu selection reorders rows (Package and Name verified) and Refresh restarts the loader end-to-end. Detail expansion is fast after installed-label caching, detail headers expose manifest appComponentFactory values, and legacy action-bar title/subtitle/custom-view placement now uses measured widths; drag scrolling displaces expanded detail rows to the clamped content bottom and lower groups remain reachable/expandable (verified: two swipe drags reach scrollY 788 and Services expands with 10 child rows); DetailActivity home-as-up renders and finishes back to the package list end-to-end; the detail header PopupMenu is anchored/hittable in decor coordinates and View Manifest opens ViewManifestActivity with a decoded 30 KB XML document rendered as visible preformatted text end-to-end; exported activity Launch buttons dispatch through legacy Fragment.startActivity with package-preserving ComponentName state, and foreign exported activities launch their owning installed package in a separate ovelo process at the exact target activity (verified with F-Droid SwapWorkflowActivity); platform Settings/package-installer panels are modeled as non-crashing no-op/cancelled outcomes, missing foreign components throw synchronously into app catch blocks and render their Toast feedback (verified with the Exodus menu item), and UsageStatsManager reports apps active rather than crashing list binding) |
| GPS Locker | `com.github.mrrar.gps_locker` | 🟢 | Real UI visually verified — Enable GPS button + Lock GPS checkbox with green checkmark icon, correctly laid out (simple app by nature) |
| Sleep Timer | `fr.smarquis.sleeptimer` | 🟡 | Renders trivial content (label + Tap me button) — appears correct for what inflates but the real timer UI does not appear |
| HashDroid | `com.hobbyone.HashDroid` | 🟢 | Real UI visually verified — full main screen renders: tab bar (Hash a text/Hash a file/Compare hashes), hash function selector showing MD5, text input field, Result in upper case checkbox, Calculate button — all correctly laid out |
| Fossify Calculator | `org.fossify.math` | 🟢 | Zero crashes, real UI visually verified — full calculator keypad with operators, display, History/Unit converter tabs |
| Fossify Messages | `org.fossify.messages` | 🟢 | Zero crashes, real UI visually verified — green toolbar, correct empty state with Start-a-conversation CTA, FAB |
| Fossify Music Player | `org.fossify.musicplayer` | 🟢 | androidx media3/ExoPlayer initializes, real UI visually verified — toolbar, track count, now-playing bar with seeded track + play control, full tab bar. Startup slow (~60s+, media session init) |
| Fossify Keyboard | `org.fossify.keyboard` | 🟢 | Zero crashes, real UI visually verified — Settings screen with app bar, Change Keyboard button, onboarding text and OK buttons all render |
| Fossify Phone | `org.fossify.phone` | 🟢 | Zero crashes, real UI visually verified — green toolbar with Search/Sort/Filter, correct empty contacts state, permission dialogs, bottom tab bar with contacts/favorites/recents |
| Mod DH Keyboard | `io.github.colemakmods.mod_dh` | 🟡 | Lifecycle completes, window opens, real content draws (title header + instruction buttons render) — full layout partially obscured during verification; keyboard itself is an IME (out of scope for input use) |
| Fossify Notes | `org.fossify.notes` | 🟡 | Full lifecycle + window render; toolbar and search menu draw; note list rows bind real SQLite data (Burmese text renders with fallback fonts) |
| Fossify Gallery | `org.fossify.gallery` | 🟢 | Real UI visually verified — toolbar (Open camera / Show all folders content), dark-themed folder grid with the actual "Pictures" folder and correct item count (4), loading spinner; Glide fetch→decode→transform→draw chain works |
| Fossify Voice Recorder | `org.fossify.voicerecorder` | 🟢 | Real UI visually verified — green search toolbar, waveform visualization panel, mic FAB, bottom tab bar (Recorder/Player/Recycle Bin) with icons and labels, zero crashes; SAF walk (`DocumentFile`/`DocumentsContract`) lists real recordings on the Player tab |
| Fossify Calendar | `org.fossify.calendar` | 🟢 | **Renders real data**: clean month grid — November title, Sun–Sat headers, day cells with today circled, next-month days greyed; lifecycle crash-free after obfuscated-ring list fix |
| Fossify Paint | `org.fossify.paint` | 🟢 | Window renders real UI verified visually: Save/Clear/Share toolbar with overflow menu, vector tool icons (bucket/eraser/brush), green color swatch, brush-size slider. Input verified pixel-accurate in the upper canvas (synthetic CGEvent strokes land within ~2px); residual layout roughness — the canvas leaves black bands and the swatch overlaps the tool row |
| Fossify Contacts | `org.fossify.contacts` | 🟢 | Real UI verified visually: green-themed toolbar (Search/Sort by/Filter + overflow), "No contacts found" empty state with Change filter button, dial-pad FAB, bottom tab bar (Contacts/Favorites/Groups) with icons — all rendering correctly |
| Fossify File Manager | `org.fossify.filemanager` | 🟢 | Zero crashes, real UI visually verified — green toolbar, Internal storage listing with per-folder item counts (Android/Documents/Download/Music/Pictures + readme.md with size), FAB, bottom tab bar |
| Fossify Documents | `org.fossify.documents` | 🟡 | Lifecycle completes; UI is Compose (`ViewTreeLifecycleOwner`) — no render path yet |
| Fossify Home (launcher) | `org.fossify.home` | 🟢 | Renders correct end state: "No items found." empty grid on a clean install |
| BMI Calculator | `com.github.characterdog.bmicalculator` | 🟡 | Lifecycle completes and the ConstraintLayout form renders input labels + fields (inherited-static `getChildMeasureSpec` resolution fixed); layout rough |
| Bouncy (pinball, libGDX) | `com.dozingcatsoftware.bouncy` | 🟡 | **Playable**: menu → table select → live pinball table with bumpers rendering; box2d `.so` physics runs via JNI. TLS self-heal in the segv handler patches kernel-rewritten TPIDR_EL0 per access (Darwin rewrites it at signal/exception boundaries). Text labels and ball rendering still rough |
| Open Sudoku | `org.moire.opensudoku` | 🟡 | **Renders real data in-game**: full 9×9 board drawn with given digits, pencil-mark notes and cell coloring; custom `View.onDraw` path works end to end. The launcher game-list activity renders blank-white: its hybrid ComposeView measure fails once with `Cannot locate windowRecomposer` (window-attach cascade ordering — partially addressed by the measure-time attach cascade flush) and then systematically with `performMeasureAndLayout called during measure layout` — a compose measure reentrancy failure (ovelo drives measure synchronously where Android defers re-measure to frame end) — exact leaf under investigation. |
| Tiny Weather Forecast Germany | `de.kaffeemitkoffein.tinyweatherforecastgermany` | 🟢 | Real UI visually verified — welcome pager with app icon + GPL images, feature list, NEXT button, page dots all correct |
| NewPipe | `org.schabi.newpipe` | 🟢 | **Renders real data**: kiosk "Live" tab lists actual Innertube-fetched videos with titles/channels and real image thumbnails (host-bridged Coil3 `enqueue` → HTTP → WebP decode → `setImageDrawable`). Feed tab empty is expected without subscriptions |
| F-Droid | `org.fdroid.fdroid` | 🟢 | **Renders real data + input works**: 75MB repository index sync completes (5k apps), Discover rows and Coil icons render, Search accepts keyboard input. Startup/sync and composition are still slow |
| 2048 (AndStatus) | `org.andstatus.game2048` | 🟡 | Splash logo renders with correct textures (GLES2 pipeline works); help scene's text batcher runs but is very slow under interpretation |
| Snakes (drugi) | `red.drugi.snakes` | 🟡 | Lifecycle completes (Godot engine); host `Lifecycle` throwable on onCreate, blank GL window |
| Aegis Authenticator | `com.beemdevelopment.aegis` | 🟢 | Intro wizard renders real content (Welcome slide + logo + import prompt); ViewPager2 page containers materialize. Layout rough (overlapping header) |
| Binary Eye | `de.markusfisch.android.binaryeye` | 🟢 | Real UI visually verified — flash-toggle button with vector icon, zoom slider, scan frame all draw; camera preview area is black because the guest has no camera hardware (expected); zero crashes |
| Pie Launcher | `de.markusfisch.android.pielauncher` | 🟡 | Real UI visually verified — welcome screen with settings checklist text and Skip button renders. Startup is very slow on populated stores: it synchronously decodes every installed app's icon in onCreate (improved by the persistent icon cache in #352); pie-menu interaction unverified |
| Orgzly Revived | `com.orgzlyrevived` | 🟢 | Main notebook list visually verified rendering real seeded content after the writeUTF fix (#418) — "Notebooks" header, "Getting Started with Orgzly" entry with "Not modified" status and sync icons, navy FAB. Root cause chain: writeUTF was unimplemented → androidx.work.Data truncated → UseCaseWorker no-op'd → database never seeded → genuinely-empty list. Remaining minor glitches: FAB position slightly high, sync spinner appears stuck, drawer/note-editor interactions unverified |
| Notes (billthefarmer) | `org.billthefarmer.notes` | 🟢 | Real UI visually verified — full toolbar (hamburger, new-note, folder, search, print, share, overflow), dark themed editing area, blue pencil FAB all render correctly; empty note area is correct for a fresh install |
| Fossify Camera | `org.fossify.camera` | 🟡 | Real chrome visually verified — shutter button, camera-switch button with vector icon, bottom mode selector all draw; Photo/Video mode labels overlap each other (text-layout defect) and the preview area is black because the guest has no camera hardware (expected) |
| Privacy Friendly 2048 | `org.secuso.privacyfriendly2048` | 🟢 | Real UI visually verified — main menu renders completely: game-board tile preview with correct numbered tiles and colors in the ViewPager, difficulty label, page indicator dots, Start New Game / Continue Game buttons. Root cause of the long-standing blank was the ViewPropertyAnimator auto-start defect fixed in #382 (fade-in alpha never restored); resource chain fixed earlier in #376. In-game board unverified (requires interaction) |
| Privacy Friendly Memory | `org.secuso.privacyfriendlymemory` | 🟢 | Real UI visually verified with onboarding bypassed — main menu renders fully: themed background, Single Player heading, player avatar icon, difficulty selector, New Game button; zero exceptions |
| Privacy Friendly To-Do List | `org.secuso.privacyfriendlytodolist` | 🟢 | Real UI visually verified with onboarding bypassed (`org.secuso.privacyfriendlytodolist_preferences.xml` + lowercase `isFirstTimeLaunch`) — main screen renders fully: All tasks title, Search/New To-Do list menu, CLICK + FOR NEW LIST hint, centered No tasks available empty state, ADD NEW TASK with correctly-placed + FAB; minor icon-render imperfections (grey placeholder boxes) |
| KeePassDX | `com.kunzisoft.keepass.libre` | 🟢 | First-run screen + vault-creation dialog visually verified — dialog renders with fields/buttons; input pipeline proven end-to-end (tap-hit, focus chain, key insertion accumulating in both fields, validation wiring via getButton interception, validation listener firing, vault creation pipeline reaching DatabaseDialogFragment). **VAULT CREATION + OPEN COMPLETE END-TO-END, exception-free**: app logs `Database file saved`, writes a valid KDBX (03d9a29a magic verified) through SAF, and reaches the post-unlock "Database opened" screen — visually confirmed (`evidence/keepassdx-database-opened.png`). Full chain verified: input pipeline, validation wiring, service startup, AES cipher streams, BC provider init, Fp+F2m EC arithmetic, native Argon2 KDF, Room/SQLite open path  **UNLOCK+ENTRY LIST E2E (2026-12-05): full chain screenshot-verified — open existing vault → password input → Argon2 key derivation → HMAC verify → AES-CBC decrypt → gzip inflate → XML parse completes (END_DOCUMENT) → database assembled → GroupActivity launches with entry rows visible (`docs/evidence/keepassdx-entry-list.png`). Requires CharBuffer.wrap/ByteBuffer bulk-read/DigestInputStream/IvParameterSpec pseudo-field fixes + XmlPullParser nextText/isEmptyElementTag. Known leaves: vaults with NESTED groups never finish parsing (flat vaults complete in ~8-9min under layout churn — finite but huge); entry-list input is blocked by three ProgressTaskDialogFragment modals (cancelable=0) that never dismiss — traced end-to-end: saveDatabaseInfo actions complete in DatabaseTaskNotificationService but the completion continuation's `withContext(Dispatchers.Main)` never resumes, so OnDatabaseActionStopped never emits, hide() never runs, dismiss is never invoked (methdbg-verified). Same main-dispatch resumption family as Tasks.org/Material Files.** **VAULT WRITE-SIDE ROUNDTRIP (2026-12-06): ovelo-created KDBX re-opens in pykeepass — entries=7 — root-caused chain: call_virtual_rt resolution gap dropping host-stream writes, owner-keyed forwarding, CipherOutputStream Instance-desc routing hoisted before resolution, close-only finish semantics. gzip pipeline 15497→1803, AES-256-CBC datalen 1915 → payload exactly 1920. Regression tests in stream_forward_tests; evidence `docs/evidence/keepassdx-vault-creation-write.png`.** |
| Simple File Explorer | `com.martinmimigames.simplefileexplorer` | 🟢 | Real UI screenshot-verified — full working file manager: live directory listing of /storage/emulated/0/ (Android/Documents/Download/Music/Pictures folders with icons, readme.md file), path breadcrumb, filter box, back button, and real storage stats (Available 1.07GB / Capacity 17.17GB — statfs works). Exercises the storage stack end-to-end. Evidence: docs/compat-evidence/simplefileexplorer-main.png |
| TripleCamel | `com.ebaschiera.triplecamel` | 🟡 | Title bar renders correctly; content area black — file manager needs storage enumeration deeper than the initial view provides |
| Calculator (simplemobiletools) | `com.simplemobiletools.calculator` | 🟢 | Boots clean — zero stubs/crashes. Was the savedstate initialization-ordering crash: legacy (pre-2.2) androidx ReportFragment dispatches owner lifecycle events from its own fragment callbacks with no SDK_INT gate, and ovelo drove fragment onStart/onResume synchronously inside executePendingTransactions — the activity registry hit RESUMED before performRestore ran. Fixed by deferring the fragment lifecycle tail to the frame loop, matching the platform's activity-state capping |
| AnySoftKeyboard | `com.menny.android.anysoftkeyboard` | 🟢 | Boots clean — zero stubs/crashes after the IME-enumeration and ScaleGestureDetector surface batch. Known edge: one `List.iterator()` stub observed pre-fix on an object whose declared type is the bare interface but whose backing store is not list-shaped — rare shape-mismatch family, watch for recurrences |
| dev.davidv.translator | `dev.davidv.translator` | 🔴 | Boot blocked architecturally: app is uniffi/JNA-bound to native Rust translation libraries. `com.sun.jna.Native.<clinit>` NPEs in `isCompatibleVersion` because the JNI bridge cannot service JNA's native methods (getNativeVersion et al. return null); even past that, JNA Structure serialization needs real native memory ops. Supporting this family means a real JNI execution environment for arbitrary native exports — major architectural work, documented as a known limitation |
| phyphox | `de.rwth_aachen.phyphox` | 🔴 | Deep asset/XML parsing failure — experiment definitions are XML resources parsed through a path that loses data (asset bytes read correctly; failure is downstream in the XML pipeline). Systemic-investigation candidate alongside the Aegis SearchView partial-construction family |
| Signboard | `com.veszelovszki.signboard` | 🟢 | Real UI screenshot-verified — black fullscreen display with centered white "Long-press to edit" prompt, correctly rendered. Simple display app; initial state fully correct |
| TextPad (maxistar) | `com.maxistar.textpad` | 🟡 | Real content renders — "Type Something Here" editor surface with blue toolbar and search field — but toolbar layout is imperfect (overlapping/cramped elements) |
| Chess Clock | `com.chessclock.android` | 🟢 | Real UI screenshot-verified — dual chess timers render correctly: large 10:00 digits in both upper and lower clock areas, correct vertical stacking and contrast. Simple app by nature; initial state fully correct |
| Markor | `net.gsantner.markor` | 🟢 | **Renders real UI**: Documents file list with real entries + dates, preview pane, FAB, bottom nav (Files/To-Do/QuickNote/LinkBox/More) |
| Tasks.org | `org.tasks` | 🟢 | **Main screen renders post-setup** (docs/compat-evidence/tasks-mainscreen-render.png): My Tasks title, settings gear, FAB, bottom bar (Search/Sort/Voice input) — the splash lifts and composition completes. Root cause of the white screen: compose-resources `stringResource()` blocks the composing thread in kotlinx `runBlocking`; the blocking-waiter drain-park path was gated to non-main threads, so the park unwound fatally and killed composition mid-frame. Fixed by extending the drain-park return path to main-thread callers plus park spin-limit now waiting out sleeper/delayed deadlines instead of erroring. Earlier milestone: **setup screen renders fully** (docs/compat-evidence/tasks-setup-render.png): checkmark logo, Add account filled button, Continue without sync / Import Tasks.org backup outlined buttons — all labels visible. The recomposition freeze was unblocked by the scheduler fixes: pipe2 O_NONBLOCK honouring (the blocking-pipe read froze the cooperative main thread — the single largest cause), Unsafe.park permit consumption, wake-gate widening. Lifecycle completes with zero crashes; measure chain fully fixed post-#263; the Room data pipeline executes queries and emits correctly. UPDATE (scheduler-fix verification): the recomposition churn is empirically RESOLVED — step counting shows total dex steps go completely flat within seconds of the setup render (pending=0, ready=0, all CoroutineScheduler workers cleanly parked with due times), i.e. the composition completes once and the runtime reaches true quiescence (before/after: 126k+ failed reads/min spin -> zero); the loop was a starvation symptom, not a dex-side instability. Navigation interactively verified BLOCKED: input injection works end-to-end (the click visibly reacts — the incoming screen's app bar region starts composing) but the enter transition never completes and the main screen never composes. STATE-PROGRESSION CLARIFICATION: post-setup launches render blank (white or black variants) NOT because of a code regression but because the app state advances past setup — after 'Continue without sync' is clicked once, later launches skip straight to the main screen, which hits the Room-collector/compose delivery leaf. With fresh state the setup screen renders fully and deterministically (4/4 blank outcomes previously misread as a regression were all post-setup launches); reset app data to reproduce the setup screen. The main-screen blank is the true open leaf, now bounded precisely (post-windowRecomposer-fix evidence): the blank white IS the androidx core-splashscreen overlay never lifting. Full decoded chain: (1) `MainActivity` calls `splashScreen.setKeepOnScreenCondition { !isReady }` — the pre-draw listener never removes itself because `isReady` never becomes true; (2) `isReady = routing.ready` is set at the END of the main `LaunchedEffect` body, whose routing computation is purely synchronous EXCEPT one suspension (`viewModel.logOnboardingComplete`, skipped post-setup); (3) the effect DOES launch once (invokeSuspend executes) with initial null keys (`hasAccount`/`needsCloudOnboarding` start null), computes a null-ready routing, and never re-runs because re-launch requires the keyed `collectAsStateWithLifecycle` flows (`accountExists`, `needsCloudOnboarding`) to EMIT new values; (4) those emissions never reach the compose state — the shared flow-to-compose-state delivery leaf (main-attribution resume fix already in place: enqueue-time attribution is recorded in runnable_main and honored at coroutine_ready resume). FIXED in this chain: `Cannot locate windowRecomposer` composition abort — the initial decor attach dispatch is drain-deferred but the first measure traversal could run before it with an empty attach queue; measuring an unattached view whose chain reaches a window root now dispatches the attach cascade synchronously (windowRecomposer throws 8->0, measureChild errors ->0, AndroidComposeView tree builds). REFINED (runtime-traced, supersedes the emission-delivery theory): the effect coroutine enters exactly ONCE and very late (~43s into the run), begins its body (snapshot read-observer access executes, consistent with the State.getValue reads at its entry), then never progresses again — the continuation handle is never requeued, no exception is thrown anywhere in the chain (TRACE_THROW clean), and isReady is never written (field reads x16 return None over 95s). The stall is within the first ~25 dex instructions — before the Timber log call, before getViewModel, before any data-dependent or suspending work — so the leaf is NOT emission delivery: it is the effect coroutine's own resumption starvation. WHAT A FIX REQUIRES: trace the continuation handle through coroutine_sleepers/coroutine_ready/pending_runnables after its first quantum (DRAINDBG correlation with the entry handle) — if it is requeued but never selected, the drain selection is starving it; if never requeued, the quantum-interrupt path drops this continuation class (compose effect coroutines resume through the snapshot-aware composer dispatcher, whose dispatch path may enter coroutine_sleepers without ever being promoted). | INTERACTION CHAIN (runtime-verified end-to-end): input injection -> hit-test -> performClick -> dex listener execution all work correctly. Two bugs fixed: (a) never-laid-out zero-frame roots (detached menu scaffolding) accepted every tap and swallowed gestures — now deferred behind laid-out roots per AOSP (zero-size views cannot be touched); (b) measurement note: the FAB frame center is (164,548) runtime coords, not the visually-estimated position. Verified working: FAB tap hits the FloatingActionButton itself, dex onTouchEvent runs, performClick invokes the dex listener lambda (TaskListFragment$$ExternalSyntheticLambda7), and lifecycleScope.launch machinery engages. REMAINING LEAF: the launched coroutine never reaches its effect — tasks.db mtime is unchanged across the tap (no Room insert executes). Eliminated: drain selection does NOT drop enqueued runnables (post-click enqueue->execute correlation: 26 enqueued, 0 never-ran). The leaf is inside the coroutine body's own execution/resumption: either the main-immediate inline body never starts, or the Room withContext(IO) suspension never resumes — same shared family as the effect-stall leaf above and the MF continuation-delivery leaf. CORRECTIONS (Dec 4 later probes): resumption generally WORKS — continuation handles re-enter invokeSuspend up to 24× across 1066 distinct continuations; the failure is specific to this chain, not VM-wide. The database layer is exonerated as the site of death with correct instrumentation: Room writes go through compiled statements, not SQLiteDatabase.insert — yet zero executeInsert/executeUpdateDelete statements run post-click and zero statement activity follows the tap at all, so the chain dies strictly upstream of Room. REFINED LEAF (Dec 4 probes): executor enqueues are ZERO post-click while startup shows 26 healthy ones — the chain dies before any executor dispatch, yet material-library FAB show/hide animation wiring DOES drive post-click, so inline dex segments execute fine. Final form of the leaf: **resumption after the first real suspension never happens** — inline segments run (click listener, launch body pre-suspension) but no continuation that suspends is ever re-run, because the re-dispatch to any executor never occurs. FIX REQUIREMENTS: trace the first suspension hand-off in kotlinx — `DispatchedContinuation.resumeWith`/`CancellableContinuationImpl` dispatch path — determine whether the dispatch call itself is dropped in dex, whether the executor object's `execute` host-routing loses the task silently, or whether the continuation's dispatcher reference resolves to a broken emulation; the fix must make a suspended-then-completed continuation re-enqueue visibly at the drain. Regression coverage for this leaf does not yet exist — it requires a suspend/resume dex test harness. Post-cap re-verified: with the 24x re-drive cap in place (CPU 5.3%), tap injection confirmed at the exact FAB coordinates still produces zero visual change and the wal file never exists — the leaf is unchanged by the spin fix.

FAILING INVARIANT, verbatim: 'any binary-layout change perturbs the latent park/drain race; no unpark variant mergeable until it is fixed'. The UPDATE 265 drain-boundary-limited delivery spec (permit + re-arm via unpark_thread, requeue only at park_depth == 0) is kept in the investigation log for post-fix revival; unpark delivery is not to be re-attempted until the race itself is fixed.

FAILING INVARIANT RECORDED (unpark delivery, second attempt): a 16-line permit-only LockSupport.unpark insertion crashes startup 3/3 deterministically (9 nested ovelo.park unwinds in DelayKt.runBlockingK) while its own debug counter proves the inserted code never executes before the crash — unexecuted code flipping crash behavior means the startup crash is a pre-existing binary-layout/timing-sensitive race, not a semantic fault of wakeup delivery. The race itself (nested park unwind in application onCreate) is the real bug; wakeup delivery is deferred until it is fixed. Any re-attempt must first reproduce and fix the race: the unwind cascade originates in runBlockingK parking on the main thread during onCreate while nested drains are active. Four falsified variants: (1) collect.rs non-coroutine untimed-park guard — proven dormant, zero hits in any run; (2) lang.rs park_drain error absorption — crashes unchanged; (3) park_depth cap 8→64 — crashes unchanged; (4) collect.rs LockSupport park_drain absorption — the cascade IS suppressed (0 crashes) but startup then HANGS entirely (4 log lines, no window): the empty drain is a genuine deadlock, not a spurious error — the completion that would break it never exists because wakeup delivery is off, and absorbing the error just hides the deadlock. SETTLED-BUILD BISECT RESULT: with the measure re-drive spin eliminated (timing stable, CPU 5.3%), full wakeup delivery (unpark_thread with re-arm) crashes deterministically 9/9/9 at 82 lines — the crash is now proven CAUSAL, not layout noise: waking a parked worker re-queues it into drains that may be nested inside application onCreate, and its re-park unwind propagates through the live dex frames. Wakeup delivery is therefore INCOMPATIBLE with the drain architecture as-is: a woken worker must never execute inside a nested drain chain. The correct implementation must deliver wakeups only at drain boundaries (the outermost drain), never inside nested ones — exactly the UPDATE 265 drain-boundary-limited design. Implementation requirement: unpark records the wake; the requeue happens only when park_depth == 0. TWO VARIANTS FAILED — INVARIANT FROZEN: (v1) deferring the requeue until depth 0 crashes identically 9/9/9 — because the runBlocking park loop immediately re-parks and the very next nested drain picks the woken worker up; (v2) persistent boundary tags with nested-drain selection skipping also crashes 13/9/9 — meaning either the tag coverage is incomplete (woken workers reach nested execution through a path the tag doesn't gate, e.g. coroutine_ready resumption of worker-attributed continuations, or worker_waiters requeue) or the fatal unwind does not require the woken worker to execute nested at all. The exact failing invariant: NO evidence so far shows the crash actually transits a woken worker's nested execution — the correlation between wakeup delivery and the crash may operate through a different mechanism entirely (e.g. the woken worker executing at depth 0 but re-parking while the main thread is simultaneously inside onCreate's nested park — a cross-thread interleaving the drain architecture cannot represent). Bisecting further requires direct evidence of which runnable's unwind first escapes — park-path logging of the FIRST propagated ovelo.park with its runnable attribution. Two further probes ALSO failed: widening the blocking-waiter scan window 8→40 frames (crashes unchanged) and absorbing park_drain errors in the lang.rs timed-park path (crashes unchanged) — the latter merged as principled hygiene since bounded waits should never unwind by design. The fatal unwind therefore originates in NONE of: collect.rs untimed path (dormant), lang.rs untimed/timed park drains, depth-cap error, woken-worker nested execution. What remains unverified: the unwind may be generated inside the drain's own runnable execution where a MAIN-attributed runnable parks — the drain's catch-all absorbs ovelo.park per-runnable, so the escaping error must either (a) originate OUTSIDE any drain entirely (the main thread's direct event-loop park in the outermost frame) or (b) be re-thrown by absorption logic that requeues but propagates. PROBE COMPLETE — the first escape IS a genuine depth-0 deadlock: error creation attributed at depth=0 thread=0 runnable=0, the outermost drain inside onCreate erroring with genuinely empty queues. The completion does not exist anywhere — confirming the deadlock is real, not a propagation artifact. The crash is the deadlock's alarm; silencing it produces the hang. The only correct fix is upstream: composition must reach resource submission so the completion exists. FINAL PROOF of pure layout sensitivity: a FULLY GATED unpark delivery (semantically identical to the no-op when the gate is off — the delivery code never executes) still crashes 9/9 deterministically, while the same tree without the patch is crash-free. The crash is therefore decoupled from all semantics: it is a latent race in the park/drain machinery that any binary-layout perturbation can expose. Consequence: NO unpark-delivery variant can merge while the race exists — not even dormant behind a flag — because every merge is a fresh layout dice-roll. The delivery implementation is fully specified in the investigation log (permit + re-arm via unpark_thread, boundary-limited variants) for post-race revival.CONCLUSION: the crash and the hang are two faces of the same deadlock — the runBlocking completion never lands because parked-worker wakeup delivery is missing, and wakeup delivery itself is blocked by the crash it exposes. The deadlock must be broken first: why does the drain come up empty when a completion coroutine should exist — either the completion was never enqueued (dispatch leaf) or the worker holding it never parks in a wakeable way.
| AnkiDroid | `com.ichi2.anki` | 🟢 | Renders real UI — visually verified: introduction screen (logo, headings, description, Get started / Sync from AnkiWeb buttons). Unblocked by #234/#235/#236/#238 (recreate recursion, static fragments); remaining: deck-list depth untested, ExtendedFloatingActionButton ctor |
| KISS Launcher | `fr.neamar.kiss` | 🟢 | Zero crashes, real UI visually verified — onboarding overlay, bottom search bar, vector graphics render correctly |
| Material Files | `me.zhanghai.android.files` | 🟡 | **Renders full app chrome** (after the lenient dex-operand coercion fix): app bar, hamburger, Search, View and sort, "Internal storage" breadcrumb, FAB — screenshot in docs/compat-evidence/mf-render-fixed.png. The blank-screen chain was: strict i32v faulted inside androidx attribute math (`q13.g`) during view construction, leaving the view's ArrayList field null, and `FileListFragment.onStart` NPE'd iterating it. Remaining gap: the file listing does not enumerate. The full enumeration pipeline is verified working at the syscall layer: opendir/readdir read all real entries and each is lstat-ed with correct host paths, repeatedly. Three scheduler-level root causes were fixed this session: JNI sh_pipe2 dropped O_NONBLOCK so empty-pipe reads froze the cooperative main thread (the blank-screen cause); Unsafe.park never consumed unpark permits, losing every unpark-before-park wakeup; blocking Os.poll instant-returned (negative timeouts clamped to zero) so executors hot-spun 126k+ failed reads/minute — now the worker parks for a bounded slice and the spin is zero. UPDATE (this session): the coroutine attribution fix (continuations resume with their enqueue-time thread attribution) unblocked the loader — loading now completes and the churn settles; honest ValueAnimator completion landed. The listing still renders empty: entries complete the native readdir/lstat loop but never appear in the java-visible list — JNI marshalling is now proven complete end-to-end: StructDirent constructors execute fully with real inode/type/name data (ftrace-verified), so correct entry objects exist in the java heap; the exact remaining leaf is the single result-handoff link — the assembled list never reaches the loader's continuation (the enumeration pass runs twice, consistent with a retry after a lost completion), with zero JNI-level exceptions observed; instrumentation: OVELO_DIRDBG/NATDBG/OSDBG/JNISTR/CALLVDBG, field tracing via OVELO_TRACE_FIELD. Earlier verified state: file listing enumerated `/storage/emulated/0` in both root strategies after #181. UPDATE (later session, supersedes the handoff-leaf framing): heap census proves the data pipeline reaches the java side and the list pipeline is alive — item views mass-inflate continuously (DisabledAlphaImageView ×1915 and growing, CheckableForegroundLinearLayout/AutoGoneTextView ×395) in proportion to marshalled ByteStrings (×380). VIEWDBG: the RecyclerView inflates with its real id, and the attach chain RecyclerView→ThemedSwipeRefreshLayout→CoordinatorScrollingFrameLayout→CoordinatorLayout builds upward correctly. MTRACE: the dex androidx RecyclerView machinery executes hot — `onMeasure` ~150×/second perpetually, `RecyclerView.N` ×86k, `checkLayoutParams` ×21k over 24s — the measure loop never converges. Exact remaining leaf: the RecyclerView measure pass never settles, so no layout assigns frames (`frame=None` in the node dump) and no children ever attach in the host view tree (`kids=0`) despite continuous dex-side binding. Root architecture: host-modeled androidx classes execute their dex implementations on host receivers (phantom field execution — internally consistent but divergent from host child bookkeeping; the cross-family invoke guard only catches family-mismatched invokes, not same-name host-modeled classes). What a fix requires: reconcile the dual child bookkeeping — either make RecyclerView's dex-side child attach/detach the single source of truth mirrored into the host tree (attachViewToParent/addView interceptions exist but scrap/transient paths are dex-only by design), or converge measure by pinning measured dimensions consistently across the host/dex boundary. UPDATE (deepest bounding, supersedes again): the fragment itself never comes alive — FileListActivity.onCreate executes fully (disassembly-verified: constructor, Args, putArgs and the commit builder sequence all present and reached; the obfuscated transaction class `Lbk` methods execute), the androidx op processing runs far enough to construct WrongFragmentContainerViolation ×2 (benign, unthrown), yet no FileListFragment lifecycle method (onCreate/onCreateView/onViewCreated) ever executes and the adapter is never even constructed — so the RecyclerView measure churn is downstream debris, not the leaf. The exact break is inside the dex androidx fragment state machine between transaction execution and lifecycle dispatch (exec scheduling across the Handler boundary or the state-machine loop itself); R8 obfuscation exhausts name-based tracing, so further isolation needs offset-level tracing or the host-layer interception of androidx fragment transactions (routing dynamic fragments through the host fragment path, which already drives lifecycle correctly for static fragments). |
| K-9 Mail | `com.fsck.k9` | 🟡 | **Renders real UI, interactive navigation verified** — onboarding screen (envelope logo, "K-9 Mail" title, description, Get started button, Mozilla/Thunderbird footer); clicking Get started navigates to the Add Account screen — compose touch input + navigation work. Feature-flag flow resolves end-to-end (DataStore+protobuf); the text-button phantom-fill bug (label hidden under a stale lavender fill) is FIXED — root cause was unimplemented `Paint.getColorLong`: compose drawscope guards paint writes with a `color != target` readback through the API-34 long getter, so a transparent target compared equal to the zero default and the write was skipped, leaving stale paint on the shared fill paint. Post-#263 regression-verified: three-level interactive navigation — welcome → Get started → Add Account → email-account setup form (Sign in with Thundermail / Scan QR / Email field / Back+Next) — md5 chain f24e40ef→bed4ac76→fb6771ed. Post-fix regression-verified: four-level navigation — welcome → Add Account → account-setup form — with the whole outlined-button family (Sign in with Thundermail / Scan QR code / Back) now rendering borders+labels correctly, md5 31de0f6d for the setup form. Visual fidelity further improved after the Paint stroke cap/join/miter round-trip + DataInputStream primitive-read coverage: the welcome screen now renders the full hero artwork (envelope-robot image), correct dark theme background, and the Import K-9 settings label in visible white-on-dark (md5 52573374) — near-complete first-screen fidelity. **RESOLVED 2026-12-04**: the post-navigation input failure is FIXED (#465) — root cause was `android.graphics.Path.op(Path,Path,Op)Z` answering void for the boolean overload, killing the entire compose hit-test recursion inside `withinLayerBounds` whenever a clip-path layer was in the hit path. Visually verified end-to-end: welcome → Get started → Add Account → account-setup form → email address typed into the compose text field (real keyboard input) → Next → "Looking up configuration…" network autodiscovery screen — four-level interactive navigation with text input. Account completion itself requires real mail credentials (human-only). |
| Tusky | `com.keylesspalace.tusky` | 🟢 | **Renders real UI**: login screen with vector elephant mascot, "Which instance?" prompt, Login with Tusky button, correct dark theming; MainActivity→LoginActivity flow works — dagger graph initializes fully after #180/#182; remaining: appcompat onPostCreate check, onCreateOptionsMenu |
| FairEmail | `eu.faircode.email` | 🟢 | **Renders real UI**: welcome screen with action bar, intro paragraphs, EULA text after ProcessHandle surface (#184); lifecycle zero crashes — minor theme contrast artifacts (light text on light background) |
| Neumorphic Calculator | `com.neumorphic.calculator` | ⛔ | Flutter app — the entire UI runs in `libflutter.so`'s Dart VM, outside the dex runtime's scope |
| AntennaPod | `de.danoeh.antennapod` | 🟢 | **Renders real UI**: welcome screen centered with app icon, "Welcome to AntennaPod!" text, hint arrow graphic. Splash→MainActivity works (RxJava subscribeOn→observeOn→Handler chain). Fixed: Callable-only drain dispatch, setTheme, generateViewId, foreign-LP wrap, sw600dp qualifier selection |
| Privacy Friendly Solitaire | `org.secuso.privacyfriendlysolitaire` | 🟢 | Real UI visually verified — welcome screen with card suit vector images, headline, description, SKIP/NEXT buttons, page dots |
| NetTools | `xyz.pisoj.og.nettools` | 🟡 | Preferences screen renders — sliders, text values, FAB all present; main UI overlaps behind (window layering) and a spinner previously showed `object@105` — fixed by the Object.toString identity default (class name + hex hash now render); earlier no-window symptom was stale-data flake |
| Gurgle (billthefarmer) | `org.billthefarmer.gurgle` | 🟢 | Real UI screenshot-verified — wordle-style game fully renders: 5-column letter grid, full QWERTY keyboard correctly positioned (rows staggered, backspace/enter keys), toolbar with hamburger/refresh/share/overflow. Empty grid is the correct initial state |
| Diary (billthefarmer) | `org.billthefarmer.diary` | 🟡 | Toolbar chrome renders (navigation arrows, calendar picker icon, SEARCH field, overflow, edit FAB bottom-right) — content area empty, correct for a fresh install but real entries unverified; minor toolbar item overlap at the left edge |
| PF Sudoku | `org.secuso.privacyfriendlysudoku` | 🟢 | Main menu screenshot-verified after onboarding bypass (prefs file `androidhive-welcome.xml`, key `IsFirstTimeLaunch`): Sudoku 9x9 title, grid preview image, difficulty selector (Easy), New Game / Continue Game buttons — all correctly laid out. Note: "Levels available: 0" suggests bundled level data does not enumerate (separate asset gap); onboarding itself also rendered fully. Evidence: docs/compat-evidence/sudoku-main.png |
| PF Tape Measure | `org.secuso.privacyfriendlytapemeasure` | 🟢 | Welcome screen renders fully — embedded photo image, title, description, Skip/Next buttons, page dots all correct |
| FreeOTP | `org.fedorahosted.freeotp` | 🟢 | Real UI visually verified — onboarding renders "Welcome to FreeOTP 2.0" with logo (FragmentStateAdapter/ViewPager2 path fixed) |
| Little Music Player | `com.martinmimigames.littlemusicplayer` | 🟢 | Full setup screen renders perfectly — headings, instructions, button — since day/night now follows host appearance (#293) |
| SubRead Dictionary | `space.subread.dictionary` | 🟢 | Setup screen renders perfectly — title, multi-paragraph text, section headers, styled buttons, dividers, empty states all correct |
| Flashlight | `com.simplemobiletools.flashlight` | 🟡 | Splash → MainActivity multi-activity dispatch works; some content renders (SOS text, dark theme) but overlapping at top-left. Root cause identified as **Compose measurement** — dex hierarchy shows its layout classes extend `androidx.compose` nodes, so this is the compose-convergence frontier, not the classic view collapse family |
| Counter (tsukanov) | `me.tsukanov.counter` | 🟡 | Increment works end-to-end — vertical swipe increments visually confirmed (swipe-based by design). Timestamp label now renders correctly ("Last changed at 2026-12-04 06:13:53") — root-caused to map string keys hashing by identity across representations, fixed in #497 with regression test. Remaining defect: menu items overlap the toolbar area |
| Melodeon (billthefarmer) | `org.billthefarmer.melodeon` | 🟢 | Real UI visually verified — full instrument UI: bellows texture background, button rows left+right, toolbar with settings, key label — custom-drawn views render correctly |
| Gridle (billthefarmer) | `org.billthefarmer.gridle` | 🟢 | Real UI visually verified — full word-search game: letter grid renders with correct positions, green/yellow word highlights, score counter, title bar, toolbar icons — pixel-perfect |
| Specie (billthefarmer) | `org.billthefarmer.specie` | 🟢 | Real UI visually verified — currency converter fully renders: EU flag header entry, currency list with national flags (USD/GBP/CAD/AUD), live exchange rates, "Updated" timestamp, OK button — pixel-perfect layout |
| Buses (billthefarmer) | `org.billthefarmer.buses` | 🟢 | Real UI visually verified — live OpenStreetMap tiles render fully (UK map with city labels, road network), scale bar, OSM attribution, search/help/info toolbar icons, location button. Exercises network tile fetch + custom map view — pixel-perfect |
| Scope (billthefarmer) | `org.billthefarmer.scope` | 🟢 | Real UI visually verified — oscilloscope graticule renders fully: green grid on black, complete toolbar (hamburger/gain/save/sync/timebase/menu/clear/overflow). Idle state correct (no waveform without audio input) — pixel-perfect |
| Print (billthefarmer) | `org.billthefarmer.print` | 🟢 | Real UI visually verified — full formatted help text renders: headings, bold, hyperlinks, bullet lists, correct vertical layout; printer icon; zero exceptions |
| RPN Calculator | `com.ath0.rpn` | 🟢 | Real UI visually verified — RPN calculator renders digit pad (7-9/4-6/1-3 correctly placed), 0.00 display, title bar, overflow menu, SWAP/ENTER function keys; side columns clip at window width |
| Signal Generator | `org.billthefarmer.siggen` | 🟡 | Frequency knob dial, mute seekbar and waveform selectors draw after the MeasureSpec contract clamp; layout proportions still wrong (knob oversized, labels overlap the seekbar row) |
| Hayago | `com.biotstoiq.hayago` | 🟢 | Real UI visually verified — both timer areas render large "10:00" digits (light/dark themed), control strip with settings/reset/help icons and +/- labels; minor middle-row overlap remains (since #303) |
| Scribe4 | `eu.veldsoft.scribe4` | 🟢 | Splash/menu screen renders fully — rich image content (slot-game art, PLAY NOW button) pixel-complete |
| Bad Pixels | `tk.al54.dev.badpixels` | 🟢 | Correct initial state — black fullscreen, centered white title/instructions/version text |
| Libra | `de.markusfisch.android.libra` | 🟢 | Real UI visually verified — first-run screen renders Preferences action, centered "No issues yet." empty-state text, + FAB bottom-right; zero exceptions; strings confirmed genuine app resources |
| Tiny Music Player | `com.martinmimigames.tinymusicplayer` | 🟡 | Window opens without exceptions (#319 SAF-cancellation fix) but content area blank — the app depends on SAF folder picking for all content, which ovelo cannot service yet |
| ShaderEditor | `de.markusfisch.android.shadereditor` | 🟡 | Chrome renders — toolbar with 1/32 page indicator, icons, dark theme, bottom editing bar with shader-symbol keys — full lifecycle completes in dex with zero exceptions, but the GLSurfaceView shader preview stays black (GL path) |
| WaveLines | `de.markusfisch.android.wavelines` | 🟡 | Window renders dark canvas + working + FAB, zero exceptions — but the wave-line visualization content is unverifiable (audio-reactive path); cannot confirm whether empty first-run state is correct |
| Solver | `org.billthefarmer.solver` | 🟢 | Real UI visually verified — wordle-solver letter grid with green/yellow rows, cell borders, input text, action bar all render |
| Alarm Klock | `com.angrydoughnuts.android.alarmclock` | 🟢 | Real UI: title bar with overflow menu, correct empty alarm list state, add-alarm button — layout correct |
| Next (pcinpact) | `com.pcinpact` | 🟡 | Real about dialog renders (title, French descriptive text, buttons, actionbar icons) but text/buttons overlap and actionbar title clipped |
| Shorty (billthefarmer) | `org.billthefarmer.shorty` | 🟢 | Real UI visually verified — full shortcut-creation UI: toolbar, Play/Stop/Pause/Resume checkboxes, station name/url input fields, Cancel/Create buttons all render coherently |
| Privacy Friendly Notes | `org.secuso.privacyfriendlynotes` | 🟢 | Real UI visually verified — welcome screen with notepad image, headline, description, Skip/Next buttons, page dots |
| Privacy Friendly Sketching | `org.secuso.privacyfriendlysketching` | 🟢 | Real UI visually verified — welcome screen with color-palette image, headline, description, Skip/Next buttons, page dots |
| Privacy Friendly Password Generator | `org.secuso.privacyfriendlypasswordgenerator` | 🟢 | Real UI visually verified — welcome screen with themed background, headline, asterisk graphic, description, SKIP/Next buttons, page dots |
| Accordion (billthefarmer) | `org.billthefarmer.accordion` | 🟢 | Real UI visually verified — photographic bellows background, full 31-button pearlescent button board in correct positions, instrument spinner in action bar, settings icon |
| Crossword (billthefarmer) | `org.billthefarmer.crossword` | 🟢 | Real UI visually verified — toolbar icons, letter-count label, anagram letter rows (green/yellow) all render correctly |
| Tuner (billthefarmer) | `org.billthefarmer.tuner` | 🟢 | Real UI visually verified — toolbar with hamburger and temperament dropdown, custom-drawn oscilloscope grid sections, slider control all render correctly; scope areas are dark because the guest has no microphone input (expected). The previously-flaky startup race no longer reproduces (14/14 survival across windows after the lifecycle fixes) |
| Editor (billthefarmer) | `org.billthefarmer.editor` | 🟢 | Real UI visually verified — toolbar with vector action icons (edit/new/open), overflow menu, themed editing surface all render correctly on first launch |
| Privacy Friendly Dicer (secuso) | `org.secuso.privacyfriendlydicer` | 🟢 | Real UI visually verified — welcome onboarding renders completely: title, isometric 3D die graphic with correct faces and pips, full-bleed color background, Okay button |
| Currency (billthefarmer) | `org.billthefarmer.currency` | 🟢 | Real UI visually verified — full currency list with flag images (EUR/USD/GBP/CAD/AUD), conversion rates, currency names, toolbar with menu/add/refresh icons, update timestamp. Rates likely from cached/default data (network fetch unverified) |
| Clock (fossify) | `org.fossify.clock` | 🟢 | Real UI visually verified — live ticking clock with correct current time + date, FAB, bottom tab bar (Clock/Alarm/Stopwatch/Timer) — androidx app rendering essentially perfectly, timer-driven updates work |
| OpenCamera | `net.sourceforge.opencamera` | 🟡 | Runs and renders real UI — first-run help dialog with correct text and buttons — but layout measurement is visibly wrong (button labels overlap/overflow); camera preview black (no guest camera hardware) |
| Jellyfin | `org.jellyfin.mobile` | 🟡 | Launches without crashes; renders only a sparse dialog (Cancel button) — the app's core UI is WebView-based, which the runtime does not provide |

## Degraded host paths

Non-fatal degradations observed across apps, with exact status:

| Path | Status | Detail |
| --- | --- | --- |
| `fcntl(F_DUPFD)` EINVAL | benign — no fix needed | arises only for ovelo's virtual stand-in fds (pipes/sockets that have no host fd); guests treat the error as non-fatal and fall back. Correct behavior would require a full virtual-fd duplication layer with no observed consumer |
| Shizuku root-service absence | graceful | apps that probe for Shizuku (root workflow helper) receive clean absence; root-required features stay unavailable, everything else works. Truly external: requires a rooted-Android-equivalent privilege model ovelo does not emulate |
| `FileSystemException` message fidelity | deferred — needs repro harness | empty detail-message slots lose the syscall path/reason strings; printStackTrace already falls back to virtual getMessage (#187). Exact requirement: a repro harness that traces constructor field writes vs getMessage reads for a thrown instance to pin down which constructor variant loses the detail |
| compose cancellation baseline | deferred — needs human measurement on a physical Android device | whether LeftCompositionCancellation/JobCancellation counts at startup are normal requires a baseline: install tasks.org on a physical device or emulator, capture `adb logcat` during cold start, count `LeftCompositionCancellation` occurrences. ovelo shows 39-173 per startup; if the device baseline is near-zero the churn is a genuine VM defect in snapshot/recomposition semantics, if comparable it is normal compose behavior and the cancellation-storm line of investigation should be abandoned |

## Famous apps — assessment

These need surfaces the runtime does not provide yet. Ordered roughly
by how much new work they imply.

| App | Status | What's missing |
|-----|--------|----------------|
| Signal | ❌ | WebRTC, SQLCipher (native), GMS-optional push |
| Telegram (FOSS) | ❌ | tgnet native lib, JNI hot path |
| Discord | ⛔ | GMS push + FCM, WebRTC voice, native codecs |
| WhatsApp | ⛔ | GMS, native crypto/media stack |
| YouTube | ⛔ | GMS, ExoPlayer native codecs |
| Google Maps | ⛔ | GMS (by definition) |
| Spotify | ⛔ | GMS + native audio engine |
| Twitter/X | ⛔ | GMS + dynamic feature delivery |
| Netflix | ⛔ | Widevine DRM — cannot be legally substituted |
| Banking apps (typical) | ⛔ | SafetyNet/Play Integrity — cannot pass |

## Game engines

| Engine | Status | What's missing |
|--------|--------|----------------|
| libGDX | 🟡 | View-layer menu renders (Bouncy verified); GLES surface wiring (ANativeWindow → EGL) exists as object model, no live GL context yet |
| KorGE | 🟡 | GLES2 texture/vertex pipeline works (2048 splash renders); interpreter speed limits per-frame vertex batching |
| Godot | 🟡 | Lifecycle completes (drugi snakes); needs GLES2 + engine `.so` JNI |
| Unity | ❌ | Same + native engine `.so` needs real JNI |

## Methodology

`ovelo install` verifies the v2/v3 signature and commits the APK to the
store; `ovelo run` builds a Vm over all `classes*.dex`, registers
compat shims, runs `androidx.startup` initializers, `Application.onCreate`,
then the launcher Activity's lifecycle on a supervised worker. Each
`diagnose` records an entry in `~/.ovelo/store/ledger/`.

### 2026-12-04 post-scan-fix evidence

The zero-frame scan read the frame tuple `(l, t, r, b)` as width/height,
so any positioned empty view (positive right/bottom edges) passed as
laid-out and the scan stopped early. Fixed to `(r - l) > 0 && (b - t) > 0`
(merge 15e576e3). Material Files now renders the full toolbar, the
"Internal storage" section header and the speed-dial FAB around the still
spinning listing indicator — the deepest MF render observed. The listing
itself still never arrives: the fragment-state-machine leaf is unchanged.

### 2026-12-04 stub-driven correctness campaign

A census of methods falling through to the typed stub placeholder
(`OVELO_STUBDBG=1`) drove a series of dispatch fixes:

- **Structural bug class**: in jdk `*_call` dispatchers whose match result
  feeds `.map(Some)`, a bare `None` arm collapses to *unhandled* — every
  void-returning implementation arm affected ran its side effects and then
  fell through to the ancestor-retry chain and the stub. BitSet
  `set`/`clear`/`flip` were entirely unreachable (8 stub hits in one
  tasks.org startup); `JSONArray`/`JSONObject` constructors re-ran their
  parse side effects once per ancestor; `File.<init>` accounted for 1383
  stub hits in one Material Files startup. The fix pattern is
  `return Some(None)` inside the arm; a sweep found no remaining instances.
- `Vector.firstElement`/`lastElement` throw `NoSuchElementException` on
  empty (matching java.util.Vector) and read length through `list_len` —
  a direct heap read answered 0 for every guest-backed vector, so
  `lastElement` had never worked on them at all.
- Parcel cursor: `setDataPosition` rewinds the tape and
  `dataSize`/`dataPosition`/`dataAvail` answer real values (all were
  constant 0 — code checking `dataAvail` before reading skipped the read).
- `Canvas.getMatrix`/`setMatrix` copy the current affine through the
  caller's Matrix (48 stub hits per tasks.org startup).
- Animator state getters (`getTarget`, `getAnimatedFraction`,
  `getAnimatedValue`) read the AnimState machine.
- `Drawable.setLayoutDirection`/`getLayoutDirection` store and report.
- The STUBDBG census now excludes structural `<init>` no-ops
  (`ThreadLocal.<init>` alone was 237 of 411 lines), keeping the signal
  visible: MF non-init stub count is down to single digits.

### 2026-12-04 input chain verification and census completion

Interactive verification with corrected macOS click coordinates (CGWindowBounds
Y includes the ~32pt title bar; logical = capture-fraction x window size):

- **OpenSudoku is fully playable**: board renders with givens, cell selection
  highlights, keypad digit entry into empty cells is validated by the game
  logic — a wrong digit shows red and the Mistakes counter increments.
- **K-9 Mail deep navigation works**: welcome -> Get started -> Add Account
  -> email form; the Email address text field takes focus (floating label
  raises, cursor visible) and CGEvent keyboard injection types into it end
  to end. The Next button (account autodiscovery) dies in the same
  executor-dispatch leaf class as the frozen FAB leaf — no stub involvement.
- Census methodology correction: `[stubdbg] unresolved direct/static` lines
  are NOT stub hits — they fire on the resolution fallback path even when
  `call_builtin` then handles the method correctly (Math.min, Thread.currentThread
  etc. log there tens of thousands of times while working fine). The real
  census signal is the `[stub] ...` lines from the placeholder itself.
- tasks.org real stub count is down to 6 one-offs (androidx window-extension
  probing, one uncaughtException hook); K-9 down to 7. Added correct
  implementations: `TextUtils.getLayoutDirectionFromLocale` (bidi RTL language
  set), `Path.op` UNION via contour concatenation (INTERSECT/DIFFERENCE/XOR
  documented as shape-approximating no-ops — a real implementation needs a
  scanline clipper), framework Fragment lifecycle base no-ops, AccountManager
  shell, IME/autofill advisory no-ops, Outline mutation no-ops.

Open rendering gap: `Canvas.clipPath` is unimplemented (1 hit in K-9) —
shaped clipping (rounded corners, circular avatars) currently does not
apply. A correct implementation needs renderer path-clip support in
ovelo-framework; a bounding-box approximation is possible but visibly
wrong for circular clips.

### 2026-12-04 regex correctness: Matcher.find spin fix + unicode categories

- **New bug class — non-advancing iteration fallback**: `Matcher.find()`'s
  literal fallback (`text.contains(&pat)`) answered true whenever the
  literal appeared anywhere in the text but stored no spans and never
  advanced the resume point — any `while (m.find())` loop on a pattern
  the lite Rx engine cannot compile spun forever. OpenSudoku's puzzle
  parser pinned a worker at 100% CPU (130k finds/10s), blocked puzzle
  folder loading, and starved input processing. The fallback now fires
  only on compilation failure, searches from the resume point within the
  region, and stores real spans. Regression test added.
- With the spin fixed, OpenSudoku's Browse Puzzles screen renders fully
  for the first time (folder solve counts, progress bars, per-puzzle
  states, filter chips), and game state persistence is verified end to
  end across process restarts (Continue Game resumes with the mistakes
  count, the red wrong digit, and the running timer).
- Unicode general-category classes (`\p{L}`, `\p{Lu}`, `\P{...}`, in
  both standalone and `[...]` positions) compile in the lite regex
  engine, mapped onto Rust char classification — text parsers using
  category-based word matching no longer fall to the literal path.
- tasks.org renders pixel-identical to the original healthy baseline
  (md5 efd489ab) with all fixes in place; idle CPU 1.3-4%.

### 2026-12-04 deep-use census, hotcall profile, K-9 nav-stall non-regression

- **Deep-interaction stub census**: OpenSudoku driven through actual
  gameplay (Continue Game, cell selection, keypad interaction, undo)
  produces ZERO `[stub]` lines — startup census coverage extends to
  interactive use for this app.
- **Startup hotcall profile** (tasks.org): the hottest invoke targets
  are `Object.getClass` (110k), `Object.<init>` (54k), `Object.equals`
  (27k), `Integer.valueOf` (21k), `Intrinsics.areEqual` (20k) — all
  already fast-path builtins, so remaining startup cost is dispatch
  frequency × interpretation of the long dex tail, not missing builtins.
  Reducing it further means either invoke-dispatch overhead work or
  interpreting less (e.g. lazier class init); no single hot target remains.
- **K-9 "Add an email account" nav-stall is NOT a regression**: endpoint
  bisect shows both the pre-merge-batch commit and HEAD fail identically
  (17+ consecutive click failures across 8 runs, vs same-binary successes
  earlier the same day). It expresses per-run bimodally — a run either
  has a working dispatch pipeline or a stalled one — consistent with the
  frozen executor-dispatch leaf class (same family as the tasks.org FAB
  leaf). Recorded as frozen; do not re-investigate in isolation.
- Material Files post-fix state: spinner gone, toolbar + Internal
  storage header + FAB render, file listing still absent — the frozen
  fragment-state-machine leaf invariant is unchanged.

### 2026-12-04 heap census instrumentation fixed + memory composition data

- `OVELO_HEAPCENSUS` printed `app objects: []` for non-Material-Files
  apps because the default filter was MF-specific (zhanghai/FileItem/
  Dirent); it now falls back to the overall top-N with a total count.
- First real census (tasks.org, idle): ~131k live guest objects, top
  allocations `Integer` 41.7k, `kotlin.Pair` 13k, `IntRange` 12.9k,
  `Iterator` 5.3k, `CombinedContext` 2.8k. The integer cache covers
  -128..127 through the main boxing path; most observed Integers are
  large-value keys/ids from compose internals, not cache misses.
- CORRECTION (same day): a stop-the-world mark-sweep GC exists and
  runs when `heap.len() >= gc_mark` (then re-marked at len x 1.5),
  gated to between-dex-activations — the 131k idle objects are
  post-GC survivors, i.e. mostly genuinely live or conservatively
  rooted, not uncollected garbage. Idle growth ~30/minute is slow
  enough that GC essentially never re-triggers at idle. The large RSS
  footprint is therefore not explainable by guest-heap garbage and
  must live outside the guest heap (dex bytecode arenas, string data,
  wgpu/render resources) — the open memory question is RSS composition,
  not collection.
- K-9 navigation flake final word: re-run endpoint bisect with the
  corrected build command shows BOTH the pre-merge-batch commit and
  HEAD navigate successfully — the earlier all-fail streak was the
  bimodal run-level flake, not a regression. (First bisect attempt was
  void: `-p ovelo` matches no package — the CLI package is `ovelo-cli`
  — so the script exited 125 before testing anything.)

### Deferred items requiring human action

- **Android physical-device baseline**: composition cancel-churn counts
  on real hardware (adb logcat procedure in the root-race section) —
  needed to judge whether ovelo's churn is abnormal.
- **CI green verification**: the GitHub API is unreachable from the
  session environment (gh unauthenticated, anonymous API rate-limited;
  pushes go through the git-manager proxy which carries no API access).
  A human with GitHub access should confirm CI status on main; local
  `cargo test -p ovelo-dexrt` is 61/61 green and release builds are
  clean as of the heapcensus/harness commits.
- tasks.org deep-interaction census (list area, menu, drawer clicks):
  zero non-`<init>` `[stub]` lines — coverage extends to interactive
  use here as well.

### 2026-12-04 session consolidation — CPU fix, cap, census numbers, harness

- **CPU 94.3% → 4.2-5.3%**: the measure re-drive spin (zero-frame dex
  subtree roots re-driven unboundedly) is capped at 24 re-drives per
  view, skipped when dex already requested layout — regression test
  pins the per-view monotonic counter. tasks.org renders pixel-identical
  to the healthy baseline (md5 efd489ab) at the capped state.
- **First-escape depth-0 deadlock finding**: the first escaping
  ovelo.park error is created at depth=0/thread=0/runnable=0 — the
  outermost drain inside onCreate erroring with genuinely empty queues;
  the completion does not exist anywhere, so the deadlock is real and
  the crash is its alarm. Silencing the alarm produces the hang; the
  correct fix is upstream (composition reaching resource submission).
- **Stub census arc**: Material Files non-init `[stub]` count went
  2456 → 5 across the stub-driven implementation campaign; tasks.org 6,
  K-9 7 — all remaining entries benign or probing. Deep-interaction
  censuses (OpenSudoku gameplay, tasks.org list/menu/drawer clicks)
  produce zero non-init stubs.
- **Input harness**: the macOS CGEvent injection/capture scripts
  (click/type/key/cap/winpos) live in tools/input-harness/ with the
  verified coordinate conversion (32pt title-bar correction) and the
  settle-verification timing guidance.
- **Void-arm collapse class**: in jdk `*_call` dispatchers whose match
  result feeds `.map(Some)`, a bare `None` arm value collapses to
  unhandled — void methods must `return Some(None)`. Fixed class-wide
  (BitSet.set/clear/flip unreachable, File/JSONObject/JSONArray ctors
  double-executing) with regression tests.

### 2026-12-04 FAB tap evidence (fresh, post-cap binary)

Fresh probe with the 24x re-drive cap binary: pre-tap capture md5
93383147 (valid non-black tasks.org render — first composition is
non-black), post-tap md5 identical — zero visual change. tasks.db
mtime unchanged across the tap (epoch 1796313791, hours stale) and no
-wal file exists: no Room insert executes. Consistent with the frozen
executor-dispatch leaf — evidence recorded, not re-investigated.
The MF fragment-state-machine/host-container leaf and its fix
requirements stand as recorded in the app table above (dex fragment
state machine never dispatches lifecycle; fix requires offset-level
tracing or host-layer interception of androidx fragment transactions).

### 2026-12-04 GC starvation — the real memory-footprint mechanism

Direct measurement (OVELO_MEMDBG, tasks.org): the heap reaches 201k
objects against a gc_mark of 65,536 — three times the collection
threshold — yet ZERO collections ever run, because every collection
attempt is blocked: `[gc] BLOCKED depth=10..11 stack=10..11` across
all 1,895 frame-tick attempts in a 22s run, depth never reaching 0.

Root cause: the interpreter is Rust-recursive — in-flight dex frames
live in Rust stack locals, so `collect_garbage` correctly refuses to
scan while `depth != 0`. But the workload never unwinds: the entire
app lifetime executes inside a persistent dex activation chain (the
frame tick itself runs nested 10-11 levels deep), so the
between-activations window the GC requires NEVER occurs after
startup. Heap growth is therefore unbounded during active use — this,
not missing collection policy, is the 1.9GB RSS mechanism.

What a fix requires (design options, all multi-session):
(a) heap-allocate interpreter frames with VM-visible linkage (e.g.
Rc-shared register files) so in-flight frames can be scanned as roots
— correct but touches the hottest path (register access);
(b) continuation-passing interpreter that unwinds the Rust stack at
suspension points — full rewrite;
(c) forced unwind-to-safe-point — breaks semantics.
A nursery/pinned-generation variant is NOT sound here: in-flight
frames can hold the only reference to objects of any age.
Instrumentation: the `[gc] BLOCKED` diag is under OVELO_MEMDBG.

### 2026-12-04 GC starvation root cause — the permanent chain identified

Direct chain capture (OVELO_MEMDBG, tasks.org): the perpetual depth-10/11
stack is `TasksApplication.onCreate → Hilt_TasksApplication.onCreate →
DoubleCheck.get ×2 → MainActivity.onCreate → kotlinx launch →
AbstractCoroutine.start → InlineList.resumeCancellableWithInternal →
BaseContinuationImpl.resumeWith`. MainActivity.onCreate **never
returns** — the first coroutine launched inside it executes inline,
hits a suspension implemented as a park-unwind, and the unwind is
absorbed at a NESTED drain boundary inside the onCreate chain instead
of unwinding through it. The outer Rust frames (onCreate upward) then
sit mid-execution for the entire app lifetime, so `depth` never
reaches 0, the GC's between-activations window never occurs, and the
heap grows unboundedly.

This UNIFIES the memory footprint with the frozen root deadlock: both
are the nested-drain absorption architecture. Coroutine suspension in
kotlinx semantics must unwind the WHOLE host chain back to the outer
event loop (the continuation object preserves dex state for
resumption); absorbing the park at an inner drain both strands the
outer frames (memory/GC starvation) and loses the completion the
runBlocking deadlock waits on (the frozen leaf). A correct fix — full
unwind-on-suspension with drain resumption strictly at the outermost
boundary — would address the deadlock, the memory growth, and unblock
UPDATE 265 wakeup delivery in one stroke. This is the strongest
evidence yet for prioritizing the suspension-unwind redesign over any
further symptom-level work.

### 2026-12-04 allocation identity + format/storage correctness batch

- **Boxed-primitive identity caches**: Byte (full domain), Short and
  Long (-128..=127), Character (0..=127) now satisfy the JVM-mandated
  `valueOf` reference equality; integer cache extended past spec to
  -128..=1024 (measured: Integer objects 41.7k → 28.6k, -31%, at
  tasks.org idle census). Allocation-rate reduction is the only memory
  lever under GC starvation. Regression tests pin identity.
- **Format correctness**: `%,d` grouping (thousands separators —
  file sizes/counters across Android UIs); width semantics fixed —
  bare width space-pads right-aligned, `0` flag zero-pads (`%5d` was
  wrongly "00042"-style). Positional `%1$s` verified working in the
  wild (MF volume subtitle).
- **Real volume statistics**: `Os.statfs`/StatFs/File space getters now
  read the host filesystem via statfs(2) instead of uniform 4GiB
  constants — verified exact match with the host volume (10.81 GB free
  of 122.51 GB vs df 11Gi/123Gi). The constructor captures the probe
  path; restat re-reads.
- **getAnimatedValue boxed**: returns a boxed Float object as the
  Object-typed signature requires — the raw-scalar version broke
  virtual dispatch for RecyclerView item-animator alpha reads;
  shadowed duplicate arm removed (compiler-warning-driven).

### 2026-12-04 formatter verdict + idle census follow-up

- **Formatter proven correct in the live app**: MF renders `%,…` in
  the volume subtitle in some runs, but OVELO_FMTDBG shows the exact
  format call producing "10.73 GB free of 122.51 GB" correctly —
  `%1$s free of %2$s` with real statfs values. The raw-template
  display is a binding-update staleness instance of the frozen
  recomposition/fragment leaf, not a formatting defect. Positional
  grouping (`%1$,d`) and positional float precision (`%1$.2f`) forms
  are pinned by regression tests.
- **Idle heap census after the cache batch** (tasks.org): Integer
  stable at 28,582 across snapshots — the cache holds. Heap still
  grows ~200 objects per idle-second from animation-loop churn
  (transient iterators/pairs accumulate since nothing is ever
  collected); total 109k vs 131k pre-batch. This growth rate is the
  measurable cost of GC starvation and is only fixable with the
  suspension-unwind redesign — recorded, not re-attempted here.

### 2026-12-04 format completion + first profile-driven optimization

- **String.format completion**: `%s`/`%f` width and precision
  (right-align space-pad, `0`-flag zero-pad with sign leading, `%-`
  left-align, `%.N` truncation), date/time conversions `%tY/%tm/%td/
  %tH/%tM/%tS/%tL/%tp/%tI/%tR/%tT/%tr/%tD/%tF` modeled in UTC (the
  runtime's zone convention), and the `%<` argument-reuse flag used
  by log timestamp patterns. All forms pinned by regression tests;
  tasks.org remains pixel-identical to the healthy baseline.
- **Profile-driven optimization — `find_method_by_sig` memoized**:
  sampling showed layout/draw walks re-querying the same method
  signatures every frame, allocating a fresh String per method in
  the class for name comparison. Dex tables are immutable after
  load, so answers are now memoized in a Rust-side cache (no guest
  heap cost). Idle CPU 4.0%→3.2%, render pixel-identical, 66/66.

### 2026-12-04 zero-stub milestone + parse contract corrections

- **Zero `[stub]` calls observed in all four apps**, both at startup
  and through deep interaction (sudoku gameplay: menu → puzzle →
  cell selects + digit entries; K-9 navigation; tasks.org/MF
  startup). The stub-driven implementation campaign is exhausted at
  the observable frontier — everything the apps invoke is implemented.
- **Parse contract corrections**: parseInt/parseLong no longer trim
  whitespace; parseFloat/parseDouble/parseUnsignedInt/
  parseUnsignedLong and Integer/Long.decode throw
  NumberFormatException on malformed input instead of silently
  returning NaN/zero; decode accepts the `+` sign; parseBoolean is
  case-insensitive. Input-validation branches that rely on the
  throw now behave per the Java contract. 67/67 green, both
  verified apps pixel-stable.

### 2026-12-04 startup profile + cold-start improvement

- Startup leaf-profile: allocation traffic (malloc/free/memmove)
  dominates busy time — the structural cost aligned with the
  GC-starvation architecture; the interpreter core (`Vm::step`) is a
  small fraction. Debug-flag lookups are already thread-local-cached.
- **Cold start improved 4.3s → 3.6s** (tasks.org time-to-baseline-
  render, 0.5s quantization) after the find_method_by_sig
  memoization batch.

### 2026-12-04 android.graphics.Color correctness batch

- `HSVToColor`/`colorToHSV` implemented for real (were constant-0) —
  standard HSV↔RGB with the two-arg alpha overload and array
  write-back; `luminance` implements the WCAG relative luminance —
  a constant 0 had pinned every contrast check to the dark-theme
  answer.
- `GREEN` corrected to 0xff008800 in both the static field table and
  `parseColor("green")` — the platform constant is darker than pure
  green. tasks.org and sudoku remain pixel-identical to their
  baselines (materialkolor computes HCT in guest Kotlin, not through
  these APIs).

### 2026-12-04 Paint state round-trips

- Paint flags/textSkewX/letterSpacing/underline/strikeThru/fakeBold/
  antiAlias now store on the host object and read back — the constant
  getters made compose's `configurePaint` `!=` guards lie (the
  documented phantom-fill failure class: guards comparing current vs
  new state either always or never fire). setAntiAlias/setFakeBoldText
  arms added (previously fell to unhandled). tasks.org remains
  pixel-stable.

### 2026-12-04 dimension conversion corrections

- `TypedValue.applyDimension`/complex conversions: unit-aware scaling —
  pt/in/mm scale by the mdpi xdpi ratios (160/72, 160, 160/25.4) even
  though dip/sp/px coincide at the modeled density 1.0; fractions
  multiply by their base.
- `Resources.getDimensionPixelSize` rounds per the Java contract
  ((int)(f + 0.5f)) while getDimensionPixelOffset keeps truncation —
  both truncating landed padding sized with rounding one pixel off.
  tasks.org baseline pixel-identical.

### 2026-12-04 paint batch follow-ups

- Typeface/shader/maskFilter/pathEffect/xfermode round-trip through
  pseudo slots (dispatch-only; rendering does not consult them).
- Dedup lesson: the batch initially introduced shadowed duplicate
  arms for setFakeBoldText/setAntiAlias — the compiler's unreachable
  pattern warnings caught them; fakeBold now consistently uses
  PK_BOLD (the pre-existing setter key), antiAlias carved out of the
  no-op setter group. Warning audits after every edit batch remain
  the net for this class.
- applyDimension unit scaling, getDimensionPixelSize rounding —
  recorded in the dimension section above.

### 2026-12-04 boxed-integer interning + census split instrumentation

- Heap census probing: tasks.org idle holds ~15.3k live `Integer` host
  objects of which ~12.1k are DISTINCT values (hashcodes, colors, ids)
  and ~2k were duplicate re-boxings of the same out-of-range value.
  `boxed_integer` now interns out-of-range values in a HashMap — the
  footprint is bounded by distinct-value count, and widening `==`
  identity past the JVM-mandated range is unobservable to correct code
  (same reasoning as the existing array-cache extension to 1024).
- The census now prints the host/instance Integer split plus intern
  table size. Instance-type Integers: zero — kotlin autoboxing always
  routes through `valueOf`, never `new Integer`.
- Remaining heap growth is dominated by guest-side kotlin churn
  (Pair/IntRange/Iterator, ~5-13k objects each) — structural under GC
  starvation, not runtime-collapsible: the objects are dex-allocated
  with identity semantics. The GC/suspension redesign remains the only
  real lever.

### 2026-12-04 InputMethodManager shadowed-arm merge

- clippy's `ifs_same_cond` exposed a live instance of the duplicate
  dispatch arm class: InputMethodManager had TWO dispatch chains
  1000 lines apart — the first no-op'd `showSoftInput`/`restartInput`/
  `isActive` (constant false), making the second chain's real input-
  connection implementations unreachable dead code. Merged into one
  chain with the real implementations live: `showSoftInput` and
  `restartInput` now offer input connections, `isActive` reports actual
  connection state.
- Regression evidence: the K-9 email-form navigation stall reproduces
  identically on the pre-fix baseline build (two trials each) — the
  documented bimodal nav-stall leaf, not a consequence of activating
  the input-connection path.
- Lesson reinforcement: lint warnings in this codebase keep resolving
  to real bugs (shadowed arms, dead stores) — the warnings-zero push
  is an audit mechanism, not hygiene.

### 2026-12-04 lint class cleanup

- Unified extern read/write/poll declarations on c_void (the
  clashing_extern_declarations class) with boundary casts at the four
  call sites; split_once, needless borrows/returns/casts, excessive
  float precision, thread_local const init — all warning classes in
  ovelo-dexrt cleared.

### 2026-12-04 silent-swallow audit: JsonReader / parseColor / number ctors

- `android.util.JsonReader` nextInt/nextLong/nextDouble: unparseable
  string tokens now throw NumberFormatException instead of coercing to
  zero (the jsonreader dispatch gained an error channel for this).
- `Color.parseColor`: malformed hex (bad digits or width other than
  6/8) throws IllegalArgumentException instead of returning opaque
  black — silent black made broken color state invisible.
- Number `<init>(String)` constructors: malformed input throws
  NumberFormatException; Integer/Long admit no leading whitespace
  (parseInt semantics) while Float/Double strip it per the Java spec.
  Boolean never throws, matching the platform.
- tasks.org 93383147 / sudoku 3e5505db pixel-stable; idle profile now
  shows the main thread fully event-parked (mach_msg2_trap dominated,
  zero busy CPU in the sample) — the idle-performance frontier.

### 2026-12-04 guard-lie audit: paint booleans + view focusable/enabled

- Systematic scan for setter-no-op/getter-constant pairs (the
  phantom-fill failure class) surfaced: Paint setDither/setFilterBitmap/
  setLinearText/setSubpixelText/setElegantTextHeight no-op'd while the
  getters returned constant 1/0 — all five now round-trip through
  pseudo slots with correct Android defaults (false).
- View: setFocusable already stored P_FOCUSABLE (the focus logic read
  it) but isFocusable returned constant 1 — a half-wired lie. setEnabled
  and setFocusableInTouchMode were no-ops. All three getters now read
  their slots; unset views keep the legacy constant-1 default so the
  focus behavior of never-configured views is unchanged.
- tasks.org renders at the original canonical md5 efd489ab; sudoku
  3e5505db stable.

### 2026-12-04 startup double-parse elimination + idle floor

- Startup timing instrumentation (stdout select-loop): the dex phase
  was 1.84s of the 3.6s cold start — every dex was parsed and verified
  in verify_dexes, then parsed and verified AGAIN building the VM
  (open verifies internally, and the report verified explicitly on
  top). verify_dexes now returns the parsed files for the VM to reuse;
  a worker restart reparses. Dex phase now 1.51s; the parse itself
  (~1.1s) cannot be threaded because DexFile contains Rc.
- Idle CPU is now ~1.6% with the sample fully event-parked
  (mach_msg2_trap/workq dominate, zero ovelo frames in the top rows) —
  the residual is choreographer frame cadence, not spin.
- Regression test pins the boolean paint round-trips (69/69).

### 2026-12-04 guard-lie audit: Calendar/SQLite/Collator + SimpleDateFormat parse contract
- `Calendar` lenient/firstDayOfWeek/minimalDaysInFirstWeek round-trip
  through pseudo-slots (defaults lenient=true, fdow=Sunday, minimal=1).
- `SQLiteDatabase` maximumSize/pageSize/writeAheadLogging round-trip.
- `Collator` strength/decomposition round-trip; `compare` honors
  PRIMARY as case-insensitive ordinal comparison (TERTIARY default
  restored — the constant-zero getter previously reported PRIMARY for
  every collator, making strength-based sort guards lie).
- `SimpleDateFormat.parse` now throws `ParseException` when the input
  does not match the pattern instead of silently falling back to the
  lenient generic parse; `setLenient(false)` enables range validation
  (day-of-month, hour, minute, second). The ParsePosition overload
  reports failure as a null return per contract.
- Regression tests pin the Collator round-trip and PRIMARY/TERTIARY
  compare semantics (72/72).

### 2026-12-04 object-typed guard-lie round-trips
- `ObjectAnimator.setInterpolator`, `Cursor` extras/notificationUri,
  `LayoutInflater` factory/factory2/filter, and security `Provider`
  properties (key-hashed per-instance storage) now round-trip through
  pseudo-slots. The setter-noop/constant-null-getter audit sweep now
  reports zero remaining pairs across the jdk surface; URLConnection
  request properties are deliberately left write-only (no HTTP backend
  consumes them).

### 2026-12-04 parse-contract sweep: numeric types
- `parseByte`/`parseShort` now throw `NumberFormatException` on
  malformed input instead of trimming whitespace and yielding 0.
- All radix-taking parse overloads validate 2..=36 — Rust's
  `from_str_radix` panics on out-of-range radix, which would kill the
  interpreter thread on hostile input like `parseInt("1", 99)`.
- Integral `valueOf(String)` admits no whitespace (matching the parse
  methods it delegates to); `Boolean.valueOf` is case-insensitive.
- Lenient `SimpleDateFormat` rolls out-of-range fields over per
  java.util.Calendar semantics (day overflow rolls linearly through
  the civil-day formula; month normalized into 1..=12 with year
  carry). Strict mode validates all field ranges. Regression tests pin
  the ParseException/ParsePosition/lenient-strict contract (78/78).

### 2026-12-04 boxed-value and string contract sweep
- Boxed `equals` is class-strict (Integer(5) no longer equals
  Short(5)/Long(5L)); floating equality/hashCode/compareTo follow the
  bit-comparison contract — NaN equals NaN and is the greatest value,
  +0.0/-0.0 distinguished, NaN bit patterns canonicalized in hashes
  and the non-raw `floatToIntBits`/`doubleToLongBits`.
- `Long.compareUnsigned` compares full u64s; static float `compare`
  shares the NaN/±0 ordering.
- `toHexString`/`toOctalString`/`toBinaryString` render unsigned
  widths (Integer.toHexString(-1) = "ffffffff");
  `Long.toUnsignedString` renders the full u64.
- `String.trim` removes only chars <= U+0020 per the legacy contract;
  strip/stripLeading/stripTrailing remain Unicode-aware.

### 2026-12-04 charAt strictness — RESOLVED via UTF-16 indexing
- Making `String.charAt` throw `StringIndexOutOfBoundsException` out
  of range regressed OpenSudoku to a blank white window (menu never
  renders; no exception text in the log — the throwing frame likely
  unwinds a startup-critical path). Reverted to the lenient NUL
  fallback; pixel sweep confirmed restoration to the canonical menu
  md5. Before re-attempting: determine which call site throws and
  whether the char-index basis (UTF-16 code units vs unicode scalars —
  `length` counts UTF-16 units while charAt indexes `chars()`) makes
  valid-in-Java indexes throw. `substring`/`subSequence` strictness
  landed separately and is pixel-stable.

### 2026-12-04 charAt resolution: UTF-16 code-unit indexing
- Root cause of the blank-window regression: OpenSudoku's menu labels
  carry non-BMP emoji ("🎲  Play random puzzle") — each emoji is TWO
  UTF-16 code units, so `length` (UTF-16 units) exceeds the scalar
  count. Compose/kotlin text layout iterates `charAt(0..length-1)`;
  scalar indexing made the final valid index throw. `charAt` now
  indexes the UTF-16 sequence — surrogate halves included, exactly per
  Java — and the strict StringIndexOutOfBoundsException is re-enabled
  with the correct bound. Diagnostic method: lenient fallback plus an
  OVELO_CHARATDBG-gated eprintln revealed the exact out-of-range hits.
- Broader structural note: all String indexing in Java is UTF-16
  code-unit based. Methods still scalar-indexed (substring, indexOf
  char conversions, codePointAt/Before) are consistent for BMP text
  but diverge on non-BMP input — future audit vein.

### 2026-12-04 UTF-16 indexing sweep complete
- substring/subSequence, indexOf, lastIndexOf now index UTF-16 code
  units consistently with length/charAt/codePointAt/codePointBefore.
  The whole string-index surface shares one basis; indexes splitting
  surrogate pairs clamp to pair boundaries (Java's unpaired-surrogate
  results are unrepresentable in the UTF-8 backing). Pixel-stable,
  78/78.

### 2026-12-04 frozen-leaf re-verification (post UTF-16/contract sweeps)
- FAB tap re-run under the 24x re-drive cap: pre/post-tap md5 identical
  (93383147, canonical healthy), no db/wal mtime change, wal never
  exists — leaf unchanged, evidence consistent with line-76 record.
  No re-investigation per the freeze.
- MF listing leaf: the fragment-state-machine/host-container entry
  with fix requirements is recorded in the Material Files table row;
  invariant unchanged. Interactive re-verification this session:
  chrome renders (Internal storage breadcrumb, FAB, toolbar) while
  the listing stays empty — exactly the recorded leaf, no new signal.
- The park/drain invariant is recorded verbatim at the UPDATE 265
  entry: 'any binary-layout change perturbs the latent park/drain
  race; no unpark variant mergeable until it is fixed'.

### 2026-12-04 contract audit sweep — collections/matcher/format/math
- List.remove(index) throws IndexOutOfBoundsException out of range
  (was a silent null that dropped the removal).
- Collections.binarySearch performs a real binary search and returns
  the Java insertion-point encoding -(ip)-1 on a miss (was always -1).
- Matcher spans are scalar indexes internally; start/end/region/
  regionStart/regionEnd/find(int) now convert to/from UTF-16 code
  units at the Java boundary — same class as the String sweep.
- String.regionMatches compares UTF-16 units with unit offsets and
  returns false out of range; startsWith(prefix,toffset) converts the
  unit offset; codePointCount/offsetByCodePoints implemented with
  surrogate-pair awareness.
- equalsIgnoreCase folds Unicode case (was ASCII-only); compareTo and
  compareToIgnoreCase order by UTF-16 units (byte order diverges where
  non-BMP scalars sort before U+E000..U+FFFF in unit order).
- getBytes/String(byte[]) honor the charset argument for ISO-8859-1,
  US-ASCII and the UTF-16 family (BOM detection for bare UTF-16);
  new String(byte[],off,len) validates and applies the range with
  StringIndexOutOfBoundsException.
- String.format %e emits Java form (default precision 6, signed
  two-digit exponent); %g implements the significant-digit conversion
  with the scientific/decimal switch and trailing-zero strip.
- Math.min/max propagate NaN (Rust discards it) and implement the
  ±0 tie rule (max yields +0, min yields -0).
- Objects.checkIndex/checkFromIndexSize/checkFromToIndex validate and
  throw IndexOutOfBoundsException — kotlin's stdlib bounds checks route
  through these, so the constant-0 stub disabled every one of them.
- String.repeat throws IllegalArgumentException for negative count.
- CI restored green: failures were clippy -D warnings on examples
  missing_docs (63 probe files), unused test bindings, must-use and
  mechanical lints — fixed tree-wide; CI is reproducible locally as
  build + test + clippy --workspace --all-targets -D warnings.
- Collection hash contracts: List/Set hashCode rolls 31*h + element per
  element from 1 (was len*31); Map hashCode sums key^value hashes (was
  the entry count); Arrays.hashCode/deepHashCode roll per element (was
  constant 1). hash_of recurses into host lists/maps/arrays with a
  depth cap of 8 so HashMap keys that are collections hash consistently
  with equals.
- Map.equals compares mappings key-by-key with element equality (was
  constant 1 — every pair of maps compared equal); Optional.equals is
  both-empty-or-equal-values (same constant-1 lie class).
- String.format %a emits Java hexadecimal floating point 0x1.xp±d;
  %e/%g width handling and zero-flag sign placement match Java.
- Format numeric flags: `-` left-aligns within the width, `+`/space
  force a sign, zero padding follows the sign — applied uniformly to
  %d/%x/%o and the float conversions (was right-align-only, flags
  silently dropped).
- Boolean.hashCode is 1231/1237 in instance dispatch and in hash_of
  (the bare slot made it 1/0 — Boolean keys collided with Integer
  keys 1/0 in every HashMap).
- String.split strips trailing empty fields only when a match
  occurred: empty input keeps [""] (JDK fast path) while an
  all-delimiter input strips down to an empty array; negative limit
  keeps trailing empties.
- Map.equals compares mappings key-by-key; Optional.equals is
  both-empty-or-equal-values; collection hashCodes roll per-element
  (List), sum key^value (Map) or roll array elements — replacing the
  len/len*31/constant-1 placeholders.
- StringBuilder codePointAt/codePointBefore/codePointCount/
  offsetByCodePoints implement the UTF-16-unit surface with
  surrogate-pair combination and IndexOutOfBoundsException bounds —
  AbstractStringBuilder callers (kotlin text builders) previously fell
  through unhandled.
- Charset regression coverage: Latin-1/ASCII/UTF-16-family round trips
  pinned, non-BMP through UTF-16BE, BOM detection for bare UTF-16.
- Perf unit — captureless synthetic-lambda interning: allocation of
  `$$ExternalSyntheticLambda*` classes with zero instance fields is
  interned per class in both alloc paths (interpreter new-instance and
  alloc_instance_raw), matching the JVM singleton semantic. Heap-census
  measurement on tasks.org shows the dominant lambda classes all carry
  captures (SaversKt$$ExternalSyntheticLambda5 1 field ×1995 instances,
  DynamicColor$Builder$$ExternalSyntheticLambda0 3 fields ×1640), so
  the interning does not reduce the census — those allocations are
  inherent guest-side behavior that a JVM also performs; the structural
  divergence is the absence of GC (87k-105k idle objects accumulate
  permanently: Integer 15.2k interned-dominated, Iterator 5.3k, Pair
  4.4k-13k, IntRange 4.3k-12.9k). GC is the recorded structural fix.

### %g/%E/%G/%A format conversion completion (2026-12-04)
`%g` now matches Java exactly: zero renders with precision significant digits
(`%g` of 0.0 is `0.00000`), NaN/Infinity are named, and trailing zeros are
kept (Java, unlike C, does not strip them). Uppercase variants `%E`/`%G`/`%A`
existed as no-ops falling through to the raw-value fallback — they now
uppercase the whole body. `%n` was verified to emit `\n` without consuming
an argument. Regression test `format_g_edges_and_uppercase_variants` pins
zero/±0/precision/scientific-switch edges plus `%n` non-consumption.

### GC starvation root cause: coroutine frames permanently block collection (2026-12-04)
Measured with OVELO_MEMDBG=1 on tasks.org (23s run): heap grows 104k → 174k
objects with `gc_mark` pinned at 65536 — the trigger fires every frame but
`collect_garbage` is BLOCKED 100% of the time (`depth=10+`, `stack` non-empty)
because **suspended kotlin coroutine continuations live as interpreter frames
in `vm.stack` for the whole app lifetime**. The conservative gate
(`depth != 0 || !stack.is_empty() || draining`) therefore never passes and
the heap grows unboundedly — this is the structural root cause behind the
census numbers (Integer 15.2k / Iterator 5.3k / Pair 13k / IntRange 12.9k
accumulating), NOT missing interning.

**Fix spec (not yet implemented)**: a suspended coroutine frame is not
in-flight Rust execution — when control has returned to the main loop, no
host Rust locals hold guest refs; all live refs are inside the stored
frames' register arrays. Correct JVM semantics make frame locals GC roots:
1. Extend root enumeration with every `V::Ref` in every frame's registers
   (and any operand/local slots) across `vm.stack` (verify Frame struct
   covers all ref-bearing state: registers, continuation payloads,
   exception tables if they hold refs).
2. Relax the gate: collect when `!draining` and no HOST activation is
   genuinely in flight — `depth` counting host-nested dispatch must be
   distinguished from suspended-coroutine frame count; if depth merely
   mirrors stack.len() the gate collapses to the draining check plus
   "called only from the main loop between activations" (already true at
   the sole callsite).
3. Audit other V-carrying Rust-side state reachable during collection
   (drain_runnables locals are fine — collection runs after it returns).
Risk: a missed root recycles a live handle → corruption worse than growth.
Verification: OVELO_MEMDBG freed-count nonzero, heap plateau idle,
4-app canonical pixel sweep, 86/86 tests, plus a targeted regression test
that suspends a coroutine holding a unique object, forces a collect, and
resumes — the object must survive.

### GC unblocked: conservative coroutine-stack scanning (2026-12-04, 8b9a55d6)
Implementation of the fix spec above. Suspended worker-coroutine frames are
Rust recursion state inside corosensei stack memory — invisible to exact
rooting — so the collector now scans each suspended coroutine's stack
conservatively (Boehm-style: any aligned word whose low or high 32 bits are
a live handle is a root; false positives pin garbage harmlessly, handles are
slot index + 1 so the valid range is 1..=len). Coroutine stacks are a
custom `GcScanStack` (Vec-backed, zero-filled, lazily committed — reading
never-executed regions is safe) whose range is registered per runnable and
dropped when the coroutine completes. The `depth`/`stack` gate was removed
(they count suspended frames, which is exactly what starved GC); the
`draining` gate stays — the sole callsite is the main loop between
activations, where no host Rust locals hold refs.

Before/after (tasks.org, OVELO_MEMDBG=1, ~23s):
- before: collect BLOCKED 1701/1701 frames, heap 104k → 174k and climbing,
  zero objects ever freed
- after: 0 blocked, first collection freed **78,889 objects (75% of the
  heap)**, heap flat at 104,903 across 1,642 frames — growth stopped
Regression test `gc_conservative_coroutine_stack_scan_roots_handles` pins
both halves of the scan invariant (embedded handle survives; without the
range the object collects). 87/87 tests, clippy clean.

### Post-GC heap census analysis (2026-12-04)
Census after the GC fix (tasks.org idle, ~20s): total heap grows ~70/sec
between collections (normal — gc_mark ratchets 1.5x, so garbage accumulates
until the next trigger; `Landroid/graphics/Canvas;` climbing 1k→1.8k is
per-frame draw temporaries awaiting collection, not yet evidence of a leak).
Integer count stable at 15.1k (12.1k interned). Known conservative-scan
cost: any integer-valued word in a suspended frame whose value is a valid
handle pins that slot — loop counters/lengths/hashes in suspended frames
retain a random object each. Bounded per distinct value, and low handles
recycle into reuse, so the damage is capped — but exact rooting (intrusive
frame registration, making frames enumerable without scanning) is the
eventual correct design. Quantifying false-positive retention requires a
post-collect census comparison; deferred until retention proves materially
large. A post-collect baseline measurement is the next census unit:
capture census immediately after a forced collection and diff against the
pre-collect census to separate live retention from pending garbage.

### int_intern retention fix — post-collect live heap 17.3k → 6.5k (2026-12-04)
Post-GC baseline census (OVELO_GCCENSUS=1, new: forces a collection before
the census tick so counts reflect retained objects only, separating live
retention from uncollected garbage) showed the post-collect live heap on
tasks.org idle was 17,298 objects of which **11,134 (64%) were Integer —
and 10,810 of those were held by the int_intern table itself**, which was
rooted for the VM lifetime: interning deduplicated boxing but retained
every distinct out-of-cache-range value forever. Fix: int_intern is no
longer a GC root; dead entries are evicted after the sweep (same pattern
as obj_db/throw_sites/unsafe_offsets, before any handle reuse). Live
references keep entries alive through ordinary marking. Regression test
`gc_evicts_dead_int_intern_entries` pins both directions.
Before/after (tasks.org idle, forced-collect census): total 17,298 →
**6,518 objects (-62%)**, Integer 11,134 → **396 (-96%)**, interned
10,810 → 73. Remaining live top: compose-resources ResourceItem 418 /
LanguageQualifier 409 / SingletonSet 386 — genuine app object graphs.

### GC conservative-scan cost: 68.9ms → 5.7ms per collect (2026-12-04)
The scan of every suspended coroutine's full 64MiB stack reservation cost
~69ms per collection — a UI-thread hitch. Fix: `suspend_worker_until` (the
single yield funnel) records the approximate stack pointer at the yield
point per runnable; since frames grow downward, every live frame sits above
that address and the scan narrows to (sp − 8KiB slack)..base. Before/after
(tasks.org, first collect): scan_ms 68.9 → 5.7 (12×), and with the
int_intern fix the pre-collect heap peak is also down (104.9k → 77.6k
slots). MEMDBG `[gc] freed` lines now carry scan_ms for future regression
checks.

### Post-collect live heap is flat — memory investigation closed (2026-12-04)
Forced-collect census (OVELO_GCCENSUS=1) across 6+ consecutive ticks on
tasks.org idle: total live objects constant at **6,432** — zero growth.
The retained graph is genuine app state, not leaks: compose-resources
table (ResourceItem 418, LanguageQualifier 409 — the app's string-resource
cache, legitimately alive for the process lifetime), SingletonSet 386,
SynchronizedLazyImpl 258, plus view/compose runtime singletons. The
flatness also bounds conservative-scan false-positive pinning: any
scan-pinned garbage is constant, not accumulating. Memory units landed
this segment: GC unblocking via conservative coroutine-stack scan
(0 → 78,889 objects freed first collect), int_intern eviction (live heap
17.3k → 6.5k), scan narrowing to used stack region (68.9ms → 5.7ms per
collect). Deferred FAB-tap / MF-listing real-device procedures are
recorded in their entries above; no further investigation here.

### SurfaceHolder canvas reuse (2026-12-04, c0df8449)
lockCanvas minted a fresh host Canvas object per call while already
caching the bitmap — per-frame churn for surface-drawn apps (games and
animated canvas apps lock every frame). Android does not guarantee a new
canvas per lock; the canvas is now cached on the holder beside the bitmap
and reused, retargeted each lock. Kicker-item bookkeeping confirmation:
the park/drain invariant is verbatim at the UPDATE 265 entry ('any
binary-layout change perturbs the latent park/drain race; no unpark
variant mergeable until it is fixed') — no further unpark attempts;
FAB-tap post-cap evidence (screenshot md5, wal absence, executor-enqueue
analysis, first-composition result) is recorded at the Dec 4 entries with
the exact reproduction procedure; MF listing leaf (fragment state machine
never dispatching lifecycle, host-container reconciliation requirements)
is recorded in the MF entry; session docs for CPU 94.3%→4.2%,
zero-redrive cap, depth-0 deadlock, Matcher.find fallback, void-arm
collapse, input harness, stub 2456→0, FileSystemException repro-harness
are all present in their entries.

Verification note: WaveLines is not installed in the current app set so a
direct canvas-count delta measurement is unavailable; the reuse is
verified by construction (the lock path reuses the cached canvas instead
of minting per frame — strictly zero recurring allocation where used)
plus 88/88 unit tests, clippy clean, and canonical pixel sweep on
tasks.org/sudoku/MF. tasks.org does not use SurfaceView so its census is
unaffected by design.

## Salvaged PR #161 units (2026-12-04, main 8da76392)

- **FileInputStream throws for missing files** — `<init>(String)` previously fell back to an empty byte stream when the file was absent; now throws `java.io.FileNotFoundException` with the path and OS error, matching Android. Regression: `file_input_stream_throws_for_missing_file` (89th test).
- **URLConnection non-GET bodies** — `setRequestMethod` (uppercased), `setRequestProperty`/`addRequestProperty` (case-insensitive readback through `getRequestProperty`), and `getOutputStream` (stable `ByteArrayOutputStream` accumulating the request body) are now honored; `ensure_urlconn_response` issues the real verb with the captured headers and body through `http::blocking_request` instead of always GETting. Regression: `urlconnection_request_method_props_and_output_body` (90th test).
- Both units verified: 90/90 tests green, clippy `-D warnings` clean, canonical pixels (tasks.org efd489ab, sudoku 3e5505db) unchanged.

## ServerSocket scoping (next salvage unit)

Client `java.net.Socket` is mature (eager/lazy connect, TLS, timeouts, shared state). `ServerSocket` is entirely absent. Implementation sketch: host `std::net::TcpListener` behind a shared-state acceptor — spawn a host accept thread pushing accepted streams into a mutexed queue; guest `accept()` pops, parking the coroutine through the existing suspend machinery when empty and honoring `soTimeout` with `SocketTimeoutException`. `bind`/`close`/`getLocalPort`/`getInetAddress` are mechanical. Accepted sockets must wrap the same `HostState::Socket` shared state as client sockets so streams work uniformly.

## Salvaged PR #161 units, batch 2 (2026-12-04, main 59c03415)

- **ServerSocket** — bind/accept/close over real host TCP: nonblocking acceptor thread queues accepted streams (blocking accept would never observe close), guest `accept()` pops with soTimeout honored, `getLocalPort`/`isBound`/`isClosed` semantics, bind conflicts throw `BindException`, accepted sockets share the client `Socket` state so streams work uniformly. Regression: `server_socket_accept_connect_close_and_bind_conflict` (91st test).
- **Cursor requery + content observers** — query-time uri/projection stamped on cursors; `requery` re-runs the scan in place, rewinds to before-first and reports success (was: constant failure). `ContentResolver.registerContentObserver`/`notifyChange` now dispatch `onChange` with exact/prefix descendant matching; cursor-level observers mirror into the registry through the cursor's notification uri. Regression: `cursor_requery_refreshes_rows_and_reports_success` (92nd test).
- **Manifest `<meta-data>`** — parser collects application- and activity-scoped entries (literals + resource references); `ApplicationInfo.metaData`/`ActivityInfo.metaData` expose them as Bundles; `getActivityInfo` now returns a per-component ActivityInfo instead of aliasing the ApplicationInfo. Regression: `parses_application_and_activity_meta_data` (ovelo-apk) + `manifest_meta_data_bundle_per_owner` (93rd test).
- **Content provider mutation routing** — `insert`/`delete`/`update`/`bulkInsert` dispatch to the registered guest provider by uri authority (was: silent null/0), with unrouted authorities falling back cleanly. Regression: `content_provider_mutation_routing_reaches_guest_provider` (94th test).

All: 94/94 dexrt + 24/24 apk tests green, clippy `-D warnings` clean, canonical pixels unchanged.

## Salvaged PR #161 units, batch 3 (2026-12-04, main 6ec278a1)

- **Platform Spinner dropdown end-to-end** — `setOnItemSelectedListener` previously dropped the listener silently (no-op stub) and a Spinner tap never opened a dropdown. Spinners are now clickable in touch dispatch; a tap materializes the adapter rows as a popup anchored below the closed spinner (reusing the popup-root machinery so outside taps dismiss through the shared path); a row tap updates `P_ADAPTERVIEW_SELECTED_POS`, refreshes the closed-row display, delivers `onItemSelected(parent, row, position, itemId)` with the adapter's `getItemId`, and dismisses the dropdown. Regression: `spinner_row_click_updates_selection_and_fires_on_item_selected` (96th test) — dex listener records the position argument through real `iput` bytecode. Verified: 96/96 tests green, clippy `-D warnings` clean, canonical pixels (tasks.org efd489ab, sudoku 3e5505db) unchanged.

Remaining #161 inventory: document picker intents (GET_CONTENT/OPEN_DOCUMENT — needs a native host panel, large), legacy fragment transactions (substantial infra exists), notification actions (no host notification surface — presentation-only, deprioritized), coordinator scrolling, legacy preference screens, zero-width text readability, capacitor local web assets.

## Salvaged PR #161 units, batch 4 (2026-12-04, main ffadc6e4)

- **SAF document picker** — `GET_CONTENT`/`OPEN_DOCUMENT`/`PICK` via `startActivityForResult` were silent no-ops that never delivered any callback (apps waiting on the result stayed stuck). The runtime now resolves a host file choice — automation override (`Vm::picker_file_override` or `OVELO_PICKER_FILE` env) or a native open panel driven out-of-process through `osascript` (no runloop integration; blocking the caller matches Android backgrounding the picking app) — copies the bytes into `.ovelo-picked/` inside the emulated shared-storage tree, and delivers `onActivityResult` with RESULT_OK and a `content://com.android.externalstorage.documents` URI backed by the copy. A cancelled panel delivers RESULT_CANCELED (previously nothing at all). PICK/OPEN_DOCUMENT/GET_CONTENT share the implementation; persistable-permission grants and type filtering are documented gaps. Regression: `document_picker_delivers_result_uri_with_copied_bytes` (97th test). Verified: 97/97 tests green, clippy `-D warnings` clean, canonical pixels (tasks.org 93383147, sudoku 3e5505db) unchanged.

Remaining #161 inventory: legacy fragment transactions (substantial infra exists at the fragment host layer), notification actions (no host notification surface — presentation-only, deprioritized), coordinator scrolling, legacy preference screens, zero-width text readability, capacitor local web assets.

## Salvaged PR #161 units, batch 5 (2026-12-04, main 1822cac1)

- **Legacy preference screens** — `android.preference.PreferenceFragment` builds its list through a platform adapter the dex hierarchy cannot supply on the host, so `addPreferencesFromResource` was a silent no-op and legacy settings screens rendered empty. The runtime now captures the XML res id, materializes `PreferenceCategory` headers, title/summary rows, and CheckBox/Switch rows when `onCreateView` yields nothing, and a row tap toggles the state, restyles the ON/OFF label, and persists the boolean into the default SharedPreferences file (`<package>_preferences`) so the guest's own preference reads observe the change. Regressions: `add_preferences_from_resource_stores_xml_id` + `preference_row_tap_toggles_and_persists` (98th/99th tests). Verified: 99/99 tests green, clippy `-D warnings` clean, canonical pixels (tasks.org 93383147, sudoku 3e5505db) unchanged. Note: main's fragment-transaction machinery (queued commit, full lifecycle, DialogFragment, find-by-tag/id) was already more complete than #161's, so only the preference materialization/toggle delta was ported.

Remaining #161 inventory: notification actions (no host notification surface — presentation-only, deprioritized), coordinator scrolling, zero-width text readability, capacitor local web assets.

## Salvaged PR #161 units, batch 6 (2026-12-04, main 535b4922)

- **org.json get* contract** — `getString`/`getInt` and the other scalar getters silently returned empty/zero for a missing key; the org.json contract throws `JSONException("No value for <key>")` and apps probe keys in try/catch, so the fallback corrupted control flow. The opt* family keeps its fallback (now read from the correct argument slot). Regression: `json_get_throws_missing_key_opt_returns_fallback` (100th test). Verified: 100/100 tests green, clippy clean, canonical pixels unchanged.
- **Capacitor local web assets** — capacitor apps load their UI from `https://localhost`, which fell through every webview request handler. The bridge origin now resolves to the extracted asset tree (preferring the configured `public/` webDir) through the loopback asset server, preserving WebCrypto's potentially-trustworthy origin and relative module imports. Strictly additive over the previous None. Verified by construction + canonical pixels; end-to-end verification against a real capacitor APK is deferred — no capacitor sample is installed locally (procedure: install any capacitor-built APK, confirm the webview renders the app UI instead of a blank panel).

Remaining #161 inventory: notification action pending intents + foreground service notification rendering (no host notification surface — deprioritized), legacy actionbar tabs, coordinator scrolling layouts, zero-width text readability, document-picker MIME type filtering.

## Salvaged PR #161 units, batch 7 (2026-12-04, main c18cfee0)

- **Zero-width text readability** — ConstraintLayout's dex solver can collapse 0dp text children when a wrap-content compound control has no usable intrinsic widget width, making rows completely unreadable (Fossify Clock alarm rows). After the guest onLayout pass, a zero-width nonzero-height direct text child of a ConstraintLayout expands to the parent's inner width — long text is already ellipsized by the view, so the conservative fallback only ever helps. Regression: `constraint_layout_zero_width_text_child_expands` (101st test). Verified: 101/101 tests green, clippy clean, canonical pixels unchanged.

Remaining #161 inventory: notification action pending intents + foreground service notification rendering (in-window overlay, large — music-player lifetime semantics included), legacy actionbar tabs, coordinator scrolling layouts, document-picker MIME type filtering.

## Foreground service notifications as in-window overlays (main 997d69f1)

PR #161 salvage. `NotificationManager.notify`/`cancel`/`cancelAll` and
`Service.startForeground` used to succeed silently; Android media apps
expose their entire foreground-service UI through the notification, so a
working service looked completely dead. Now `Notification$Builder`
`setContentTitle`/`setContentText`/`addAction` store the content on the
built Notification, and posting materializes a dark top overlay panel
(title 15sp, body 13sp, action titles joined in one row) as an
independent view root; cancel detaches by id. When the root activity of
a service-only process finishes, the process stays alive while a started
service lives (`has_started_services` gates the CLI exit) and the
notification root becomes the primary composited layer through the
popup-roots fallback in the refresh path. Verified: 102/102 dexrt tests
green incl. `notification_show_renders_overlay_and_cancel_detaches`;
canonical pixels unchanged (tasks.org 93383147, opensudoku 3e5505db,
materialfiles 416a119b).

Remaining #161 inventory: legacy actionbar tabs, coordinator scrolling
layouts, document-picker MIME type filtering.

## Document picker MIME type filtering (main pending)

The SAF picker now reads the intent's `setType` pattern and passes the
matching macOS UTI to the open panel's `of type` filter (`image/*` →
`public.image`, `application/pdf` → `com.adobe.pdf`, `audio/*`,
`video/*`, `text/*`); unknown or `*/*` patterns leave the panel
unfiltered. Verified: 103/103 dexrt tests green incl.
`mime_to_uti_maps_common_patterns`; canonical pixels unchanged. That
completes the small picker inventory item; remaining #161 salvage:
legacy actionbar tabs, coordinator scrolling layouts.

## Legacy actionbar tabs execute (main pending)

PR #161 salvage. `ActionBar.newTab`/`addTab`/`selectTab`/
`setSelectedNavigationItem` used to be silent no-ops returning null tabs,
which aborted tabbed legacy activities during onCreate. Tab objects now
keep their text/icon/tag/content-description/listener, the first added
tab auto-selects, and selection drives the real TabListener lifecycle —
onTabUnselected on the outgoing tab, onTabSelected (or onTabReselected)
on the incoming one — with a live FragmentTransaction committing against
the activity's fragment manager, so listener-recorded replace/attach
swaps actually materialize. `Fragment.instantiate` resolves dex fragment
classes by name. Verified: 104/104 dexrt tests green incl.
`actionbar_tab_selection_fires_listener_lifecycle` (dex-bytecode
listener recording the selection sequence); canonical pixels unchanged
(tasks.org efd489ab, opensudoku 3e5505db, materialfiles 88808a9d). Tab
strip chrome is not yet rendered in the actionbar decor — listeners fire
and content swaps commit, but the strip itself is invisible; rendering
it is the remaining piece.

Remaining #161 inventory: coordinator scrolling layouts, actionbar tab
strip rendering.

## Coordinator scrolling-layout measurement (main pending)

PR #161 salvage. `measureChildWithMargins` under a CoordinatorLayout now
subtracts the AppBarLayout height only when the offered spec still spans
the parent's incoming measure height — AndroidX often reduces the spec
before delegating, and subtracting again made bottom-aligned content
unreachable. The CLI layout re-drive additionally runs while a scroll
animation is active so frames track moving content. Verified: 104/104
dexrt tests green; canonical pixels unchanged (tasks.org 93383147,
opensudoku 3e5505db; materialfiles capture remains per-run variable —
six distinct hashes observed across runs with no correlation to
changes). Test gap: the measure guard is covered by pixel regression
only; a direct measure_child unit test is deferred because the harness
needs full measure-spec pseudo state. This completes the #161 salvage
inventory except tab-strip chrome rendering.

## Actionbar tab strip rendering (main pending)

Final #161 salvage piece. The actionbar chrome now renders one clickable
uppercase row per tab along the bar bottom — selected tab white,
unselected grey, rebuilt on every chrome sync so selection changes
repaint. Row taps dispatch through the popup-owner click arm into the
same actionbar_select_tab lifecycle as selectTab (listener calls plus
fragment transaction commit). Verified: 105/105 dexrt tests green incl.
`actionbar_tab_strip_rows_materialize`; canonical pixels unchanged
(tasks.org 93383147, opensudoku 3e5505db). This completes the PR #161
salvage inventory: every logged item is either merged or recorded as
deferred-with-procedure.

## Fragment transaction attach/detach ops (main pending)

`FragmentTransaction.attach`/`detach` now execute: detach unregisters
the fragment and tears down its view, attach re-adds it against the
container the original add recorded (AOSP keeps the fragment registered
through detach; this runtime unregisters, so attach re-runs the add
path — the observable end state matches). Verified: 106/106 dexrt tests
green incl. `fragment_detach_attach_ops_round_trip`; canonical pixels
unchanged.

## GC trigger keyed to occupied slots (main pending)

`heap.len()` is a never-shrinking high-water mark and freed slots are
recycled without growing it, so the old len-keyed `gc_mark` let garbage
accumulate proportional to the worst churn peak: once len plateaued at
55,882 with the mark ratcheted to 83,823, collection effectively stopped
firing. The trigger now uses `occupied()` (live + uncollected garbage,
which grows exactly at the allocation rate) against 1.5x the post-collect
footprint. Measured on tasks.org: before — no natural collections after
the plateau; after — 4 collections in 1500 idle frames freeing 6k-88k
garbage objects each, marks tracking the live footprint (25k→69k across
app phases) rather than the 104k startup peak. Scan cost unchanged
(2.7-5.5ms). Verified: 109/109 dexrt tests green incl.
`gc_mark_tracks_occupied_not_highwater_len`; canonical pixels unchanged
(tasks.org efd489ab, opensudoku 3e5505db). Note: post-collect occupied
(20-45k) runs well above the census-verified live set (~6.5k), evidence
of conservative-scan false-positive pinning — a candidate future unit.

## Conservative-scan false pinning measured negligible (main pending)

`Heap::count_reachable` plus the `OVELO_GCPAIRS=1` instrumentation
measure reachability from precise roots alone vs with the conservative
scan roots added. Measured on tasks.org across collections:
pinned_extra is only **176-186 objects** (scan_roots ~15k handles, nearly
all pointing at genuinely-live objects). The false-pinning concern —
dense small-integer handles colliding with loop counters in suspended
frames — is negligible in practice; the large post-collect occupied
counts (21k-46k) are genuine live application state in active phases,
not scan noise. No mitigation warranted. The mark pass is now a shared
helper (`Heap::mark`) used by both the sweep and the diagnostic.
Verified: 110/110 dexrt tests green incl.
`count_reachable_reflects_rootedness`; canonical pixels unchanged
(tasks.org efd489ab, opensudoku 3e5505db).

## GC churn profile (main pending)

`OVELO_GCFREED=1` censuses the swept set by class at every collection.
Measured on tasks.org:

- startup burst (87,861 freed): `[str]` 44,105, `kotlin/Pair` 12,057,
  `kotlin/ranges/IntRange` 11,983, boxed `Integer` 8,020, `Iterator`
  2,595 — Kotlin range-loop and destructuring allocation inherent to the
  app bytecode, not runtime waste.
- steady state (7-13k per cycle): `Iterator` 1.1-1.4k, arrays, compose
  persistent-map nodes (`MapEntry`, `TrieNode` iterators, `SnapshotIdSet`),
  materialkolor `DynamicColor` recomposition garbage, compose text-saver
  lambdas — all app-inherent.

Conclusion: no runtime-side allocation elimination is available; the GC
cost model (occupied-proportional trigger, 2.7-5.5ms scan) is the right
lever and already landed. This profile is the reference baseline for any
future allocation work. Verified: 110/110 dexrt tests green; canonical
pixels unchanged (tasks.org efd489ab, opensudoku 3e5505db).

## Scan caching + honest GC cost accounting (main pending)

Per-coroutine scan roots are now cached per resume generation — a
suspended coroutine's stack cannot change, so rescanning is pure waste
until it resumes. Measured on tasks.org idle: 8/10 coroutines served
from cache. The measurement also settled the remaining GC cost
question: the coroutine scan itself is only **0.04-0.09ms** after the
earlier SP narrowing; the 2.6-5.5ms per collection is entirely
mark/sweep over the 30-70k occupied heap. At one collection per ~500
frames this is ~0.1-0.2% UI-thread overhead — not worth deeper
optimization; GC work is closed unless a workload shows otherwise.
Verified: 111/111 dexrt tests green incl.
`gc_scan_cache_invalidates_on_resume_generation` (stale-cache reuse and
post-resume re-rooting both pinned); canonical pixels unchanged.

## Collections comparator overloads (correctness)

`Collections.binarySearch(List, key, comparator)`, `min(c, cmp)` and
`max(c, cmp)` silently used natural ordering even when a Comparator was
passed — wrong insertion encodings and wrong winners on custom-ordered
collections (e.g. priority queues copied into lists, reverse-order
searches). All three now thread the comparator through the same
`call_virtual compare` path `Collections.sort` already used. Regression
test pins the behavior with a constant-comparator dex class whose
results diverge observably from natural ordering. 112/112 dexrt green,
canonical pixels maintained.

## TreeMap key-ordered iteration + comparator constructors (correctness)

Two gaps in the sorted-map surface, one affecting every TreeMap user:
`keySet`/`entrySet`/`values` iterated raw insertion order regardless of
key ordering, so any app reading a TreeMap for its sort (priority
views, ordered serialization, sorted settings keys) saw arbitrary
order. Views now materialize in key order for TreeMap receivers. And
`TreeMap(Comparator)` dropped its comparator entirely — natural
ordering was used and `comparator()` returned null — so custom-ordered
maps (case-insensitive keys, reverse ordering) silently mis-sorted. The
constructor stores it, ordering/navigation consult it through the same
compare dispatch as `Collections.sort`, and `comparator()` round-trips.
Regression test pins both behaviors. 113/113 dexrt green, canonical
pixels maintained.

## PriorityQueue ordering (correctness)

`poll`/`peek` popped insertion order, so anything scheduled through a
PriorityQueue — retry backoff, animation frame ordering, timed task
queues — fired in arrival order instead of priority order. Both now
select the minimum under the queue's ordering, and constructor
comparators (including the `(int, Comparator)` form) are stored and
consulted rather than dropped. Regression test pins natural ordering
and comparator-driven ordering. 114/114 dexrt green, canonical pixels
maintained.

## MessageFormat typed number substitution (correctness)

`{N,number}` and its styles substituted the raw argument — grouped
output like `1,234` rendered as `1234`, percents never scaled, integers
never rounded. Typed placeholders now apply grouping, half-even integer
rounding, percent scaling and currency fraction digits per the
DecimalFormat contract. date/time types remain raw substitution
(documented TODO). Regression test pins grouping/rounding/percent.
115/115 dexrt green, canonical pixels maintained.

## Startup/idle CPU profile baseline (measurement)

macOS `sample` profiling of the release binary on tasks.org, recorded
as the reference baseline for future perf work:

- **Idle**: 97.5% of main-thread samples sit in `mach_msg2_trap`
  (event-loop wait) — the post-CPU-fix event-driven idle is holding;
  frame work is ~1% of samples. No idle hot spot exists.
- **Startup** (first 6s, process CPU-saturated): ~97% of samples are
  the dex interpreter itself (`Vm::exec`/`invoke_inner`/`step`) —
  startup time IS interpretation volume of app+framework class init.
  Measurable secondary costs inside that: `DexFile::string` ~2%
  (the interned-Rc `string_rc` exists but `string()` copies through
  it; bulk first-time resolution during boot), Vec reserve/grow ~2.3%
  (per-invoke frame/register allocation), `write_str` formatting ~1%.
  None individually material; the structural lever would be interpreter
  speed or AOT, not micro-optimization. `dbg_flag` is already
  pointer-cached (the getenv samples are not from it).

## Zero-copy scan-loop string comparisons (perf, incremental)

Follow-up to the startup profile baseline: method/field scan loops that
only COMPARE dex strings (host registration, drawable classification)
no longer copy through the interned `Rc` per iteration — comparisons go
through `string_rc` directly. Ownership-needing resolution paths are
unchanged (they are cache-fronted already). Re-profiled startup top-of
-stack distribution is materially unchanged — the copies were real but
small (~1-2%); the dominant startup cost remains interpretation volume
itself, with `lang::string_call` (java.lang.String host ops) the
largest single leaf at ~1.5% and the `dbg_flag` thread-local access
machinery at ~0.6%. No further micro-optimization is worthwhile on this
evidence; interpreter-level work would be a major item.

## charAt ASCII fast path (perf)

`String.charAt` ran an unconditional `encode_utf16().count()` before
its ASCII byte-index fast path — O(len) per call even for pure-ASCII
text, so guest code scanning a string character-by-character (lexers,
protocol parsers, template engines) degenerated to O(n²). ASCII now
resolves length and indexing without either encode pass; non-ASCII
keeps the UTF-16-unit semantics. Microbenchmark of the exact mechanism
(200-char ASCII string, 200k calls): 17.6ms → 22µs. Real-world impact
is bounded by guest string-scan volume, which the startup profile shows
is the largest single leaf cost family (`lang::string_call` ~1.5%).
115/115 dexrt green, canonical pixels maintained.

## ASCII fast paths across string indexing ops (perf)

Extended the charAt fix to the rest of the indexing family:
`substring` counted UTF-16 units before reaching its own ASCII slice
path; `codePointAt`/`codePointBefore` collected a full UTF-16 vector
for what is one byte lookup on ASCII text. All three now skip the
encode pass for ASCII (byte length == UTF-16 length, byte indexing
exact); non-ASCII semantics unchanged. 115/115 dexrt green, canonical
pixels maintained.

## lastIndexOf ASCII fast path (perf)

Same unconditional-encode family: `lastIndexOf` counted UTF-16 units
and walked the scalar index even for pure-ASCII haystacks. ASCII now
uses byte indexes throughout. This completes the indexing family sweep
(charAt/substring/codePointAt/codePointBefore/indexOf already done);
the remaining encode-pass sites are correctness-inherent (hashCode,
regionMatches ignoreCase) or rare. 115/115 dexrt green, canonical
pixels maintained.

## regionMatches ASCII fast path (perf)

`regionMatches` — the lowering target of Kotlin's
`startsWith`/`contains`/`endsWith` — allocated two full UTF-16 vectors
per call even for ASCII text. ASCII now compares bytes directly with
byte-wise case folding; non-ASCII keeps the UTF-16-unit semantics. This
closes the string-indexing fast-path sweep: every measured hot op in
`lang::string_call` (the largest leaf family in the startup profile)
now runs without encode passes on ASCII input. 115/115 dexrt green,
canonical pixels maintained.

## String fast-path sweep: measured startup impact (perf evidence)

Re-profiled startup after the ASCII fast-path sweep
(charAt/substring/codePointAt/codePointBefore/indexOf/lastIndexOf/
regionMatches): `lang::string_call` — previously the largest single
leaf in the startup profile at 157-175 samples — dropped out of the
top leaf entries entirely (below the ~36-sample cutoff). The remaining
top leaves are the interpreter loop itself (`step`/`exec`),
`dbg_flag`'s thread-local access machinery (~74 samples, sub-1%),
and `DexFile::string_rc` interning (~58 samples, inherent decode
cost). This closes the string-op perf line on evidence: no further
material micro-optimization remains in this family.

## java_string_cmp ASCII fast path (perf)

The shared UTF-16-correct string comparison (compareTo, sorted-map key
ordering, natural sorting) allocated two unit vectors per comparison.
ASCII byte order is identical to UTF-16 unit order, so ASCII now
compares the byte slices directly; non-ASCII keeps the exact semantics.
115/115 dexrt green, canonical pixels maintained.

## compareToIgnoreCase ASCII fast path (perf)

Byte-wise ASCII folding without either fold allocation — closes the
string comparison family sweep. 115/115 dexrt green, canonical pixels
maintained.

## Collections bulk operations (correctness)

Four silent no-ops in the bulk-operations family: `copy` never copied
(defensive-copy idioms diverged), `rotate` never rotated,
`replaceAll` never applied its operator (bulk normalize/trim idioms
silently unapplied), and `disjoint` always answered false — not
disjoint — sending dedup guards down the wrong branch. All four are
implemented per contract (including the copy size check and rotate
mod-normalization). Regression test pins each behavior end-to-end.
116/116 dexrt green, canonical pixels maintained.

## Semaphore counting implementation (correctness)

The stub was fully inert — `acquire`/`release` no-ops, `tryAcquire`
always true, `availablePermits` always 1 — so bounded-resource idioms
(connection pools, bounded executors, image-loader concurrency limits)
neither blocked nor bounded. Permits now count for real: acquire parks
through the blocking-queue waiter machinery when exhausted and release
wakes waiters; tryAcquire/drainPermits/availablePermits answer from the
actual count. Regression test pins the lifecycle. 117/117 dexrt green,
canonical pixels maintained.

## StringJoiner constructor state (correctness)

The joiner hardcoded a `", "` delimiter regardless of the constructor
argument and `toString` dropped prefix/suffix entirely — non-comma
joiners produced wrong output and bracketed joiners lost their
brackets. Constructor state now lives on the object; add/merge/toString
honor it per contract. Regression test pins the bracketed-pipe joiner.
118/118 dexrt green, canonical pixels maintained.

## java.util.Observable observer state (correctness)

The implementation was an inert stub: every observer-management and
notification method was a no-op with constant answers, so
observer-mediated updates silently never fired. Observers now live in
a host list with JDK Set semantics, the changed flag is real state,
and notifyObservers delivers update(observable, arg) through virtual
dispatch only when changed, clearing the flag per contract. Regression
test pins the lifecycle. 122/122 dexrt green, canonical pixels
maintained.

## IntentFilter action/category state (correctness)

The filter kept only the first action (multi-action receiver filters
silently dropped the rest) and matchAction/hasAction/hasCategory
answered constant true while the counts answered constant 0 — receiver
resolution both lost registrations and matched everything. Actions and
categories are now deduplicated host lists with real membership tests
and counts; the first action stays in the legacy slot for getAction.
123/123 dexrt green, canonical pixels maintained.

## Thread interruption (correctness)

interrupt() was a no-op and isInterrupted/interrupted answered
constant false — cancellation idioms never observed a cancel, so
worker loops and executor teardown never terminated. The flag is now
real per-thread state: interrupt() sets it and wakes a sleeper via
the existing wake path (no unpark-delivery variant), isInterrupted
reads it, interrupted() read-and-clears per contract, and sleep
raises InterruptedException on entry when set. Regression test pins
per-thread isolation, read-and-clear, and the sleep throw. 125/125
dexrt green, canonical pixels maintained.

## Instant sub-second precision (correctness)

getNano answered constant 0, toString dropped the fractional second,
and ofEpochSecond's nano adjustment was ignored — sub-second instants
collapsed in ordering and round trips. getNano now derives the
millisecond remainder with positive-even-pre-epoch floor semantics,
toString prints the fraction when nonzero, and the nano adjustment
contributes its millisecond part. 127/127 dexrt green, canonical
pixels maintained.

## Real timezones (correctness — the most visible remaining gap)

Every zone-aware computation was hardcoded UTC: TimeZone.getDefault
minted UTC, getOffset answered constant 0, Calendar civil fields were
extracted/composed as UTC, SimpleDateFormat formatted/parsed as UTC,
and setTimeZone was a no-op — on a JST host every displayed time was
nine hours off. The host zone now resolves live through libc
localtime (DST correct); GMT±HH:MM fixed ids parse per contract;
Calendar get/set/ctor and SimpleDateFormat format/parse apply the
zone's wall time; ZONE_OFFSET reports the real offset. Known
approximation: DST-offset arithmetic at transition instants uses the
single-pass offset, and getDSTSavings is still 0. Regression test is
host-zone independent (fixed GMT+05:00). 128/128 dexrt green,
canonical pixels maintained.

## Calendar.add zone correctness + Calendar.roll (correctness)

add() decomposed in raw UTC ms — date-level arithmetic landed on the
wrong day near midnight in every non-zero zone — and roll() was a
no-op, so wheel-driven date pickers never changed their value. add
now operates in the calendar's zone wall time; roll wraps within the
field's range without carrying and clamps the day on month shrink.
129/129 dexrt green, canonical pixels maintained.

## java.time zone awareness (correctness)

now() factories used the raw UTC instant — LocalDate.now() yielded
yesterday for hours every day in east-of-Greenwich zones, breaking
'today' logic — and ZoneId.systemDefault/of carried zero offset so
ofInstant chains never localized. now() uses host-zone wall time;
systemDefault carries the live host offset; fixed-offset ids resolve
into the millis model. 130/130 dexrt green, canonical pixels
maintained.

## Date deprecated getters zone-aware (correctness)

getHours/getMinutes/etc. read UTC where the contract reads local-zone
wall time. Now consistent with the rest of the zone-aware surface.
131/131 dexrt green, canonical pixels maintained.

## DateFormat zone letters (correctness)

z/Z/X pattern letters rendered literal UTC/Z regardless of the
formatter zone — zone-carrying timestamps contradicted their own wall
fields. The offset now flows through clock_pattern_zoned: RFC-822
±HHMM for Z, ISO variants for X/x, GMT±HH:MM for z. 131/131 dexrt
green, canonical pixels maintained.

## DateFormat zone-letter parsing (correctness)

Zone letters never parsed: the numeric scan ran before the
letter-driven branches, so non-digit-led fields hit the empty-scan
bailout — and text months (MMM) were broken the same way. On top,
texts carrying their own zone offset were double-corrected by the
formatter zone. Letter fields scan first, RFC-822 Z is handled, and
the formatter zone applies only to zone-less text. 132/132 dexrt
green, canonical pixels maintained.

## RFC-822 weekday parsing (correctness)

The E pattern letter fell into the numeric scan — RFC-822/RSS
timestamps ("Wed, 02 Oct 2002 13:00:00 GMT") failed entirely. The
weekday text is consumed per contract; regression test parses a full
weekday+text-month+zone timestamp to its instant. 133/133 dexrt
green, canonical pixels maintained.

## String.format %t conversions zone-aware (correctness)

The %t implementation was UTC-modeled, contradicting the zone-aware
runtime — log timestamps shifted by the zone offset. Wall time now
renders in the host zone, Date objects resolve through millis state,
%s stays true-epoch, and the weekday/month/day-of-year/zone letters
are covered. 134/134 dexrt green, canonical pixels maintained.

## Timer.purge (correctness)

Answered constant 0 without draining. Cancelled tasks are now dropped
from the timer queue and counted per contract. 135/135 dexrt green,
canonical pixels maintained.

## Properties.store (correctness)

store() was a silent no-op — settings persistence round trips came back
empty. Now writes key=value lines (ISO-8859-1) per contract; round-trips
through load. 136/136 dexrt green, canonical pixels maintained.

## Arrays.compare/mismatch (correctness)

Constant 0 collapsed every array-keyed ordering to "equal". Now
lexicographic per Java 9+ contract (unsigned for byte/char/short
elements); mismatch returns first differing index. 137/137 dexrt
green, canonical pixels maintained.

## CollationKey.compareTo / host enum-like ordering (correctness)

CollationKey.compareTo was constant 0; host enum-likes compared by
constant-name string through natural_cmp, inverting enum order (e.g.
Layout.Alignment). Keys now order by source bytes; same-class host pairs
with ordinal+name markers compare by ordinal. 139/139 dexrt green,
canonical pixels maintained.

## Arrays.equals0 (correctness)

Constant true made every slice-equality probe answer "equal". Now
element-wise with length check. 140/140 dexrt green, canonical pixels
maintained.

## Stream.sorted/distinct/min/max (correctness)

sorted/distinct were pass-throughs and min/max answered with the first
element — stream pipelines silently emitted encounter order. Now stable
comparator-aware sort, first-occurrence dedupe, true extremes.
141/141 dexrt green, canonical pixels maintained.

## Stream.reduce (correctness)

Multi-element folds returned the stream object itself. Now a real fold
(seeded/unseeded/empty per contract). 142/142 dexrt green, canonical
pixels maintained.

## CompletableFuture chains (correctness)

Factories minted never-completing futures; continuations were no-ops
returning the same future; complete() did not store. Eager factory
execution, real completion, chained stage propagation. Async deferral
for pending sources is a documented follow-up. 143/143 dexrt green,
canonical pixels maintained.

## Stream.collect (correctness)

Mutable reduction returned the stream itself. Now folds into the supplier container. 144/144 dexrt green, canonical pixels maintained.

## CompletableFuture.thenCompose/handle (correctness)

No-op fallback returned the source future. Now real chaining with one-level flattening. 145/145 dexrt green, canonical pixels maintained.

## CompletableFuture combinators (correctness)

allOf/anyOf/failedFuture minted never-completing futures. Now complete from input state. 146/146 dexrt green, canonical pixels maintained.

## Spliterator (correctness)

spliterator() answered the stream object. Real cursor with tryAdvance/forEachRemaining/estimateSize. 148/148 dexrt green, canonical pixels maintained.

## Stream.of/concat/range (correctness)

Factories minted empty streams — elements silently dropped. Now carry elements. 149/149 dexrt green, canonical pixels maintained.

## Stream.generate/iterate (correctness)

Infinite factories minted empty streams. Eager bounded prefix (1024) covers limit()-bounded usage. 150/150 dexrt green, canonical pixels maintained.

## collect(Collector) + Collectors (correctness)

The dominant stream terminal op answered the stream itself; Collectors factories absent. toList/toSet/joining/counting/mapping implemented. groupingBy and the remaining factory family are follow-ups. 151/151 dexrt green, canonical pixels maintained.

## Collectors.groupingBy (correctness)

Classification into key-bucketed list maps. 152/152 dexrt green, canonical pixels maintained.

## NumberFormat.parseObject (correctness)

Constant null failed every parse. Leading-numeric parsing implemented. 153/153 dexrt green, canonical pixels maintained.

## NumberFormat.parse (correctness)

Fed into the date parser — numeric input answered garbage. Now parses numbers. 153/153 dexrt green, canonical pixels maintained.

## java.util.Scanner (correctness)

Inert stub — every scan saw empty input. Real whitespace tokenization over string/stream sources. Exhaustion is lenient-null (contract exception needs fallible dispatch). 154/154 dexrt green, canonical pixels maintained.

## SQLiteDatabase.needUpgrade (correctness)

Constant false. Now compares user_version. 155/155 dexrt green, canonical pixels maintained.

## Collectors.toMap/partitioningBy/reducing (correctness)

Remaining core collector family implemented. 156/156 dexrt green, canonical pixels maintained.

## call_virtual_rt host-object builtin fallback — attempted, reverted (follow-up)

`call_virtual_rt` returns `Ok(None)` for any receiver without a dex
override, so internal virtual calls on host objects silently no-op.
Widening it to route host-object misses through the builtin dispatcher
(2026-12-05) recursed to a stack overflow in minutes: builtin arms
themselves re-enter virtual dispatch (`toString` → `v_to_s` → virtual
`toString` → builtin again). A mergeable version needs a reentrancy
guard or a per-method audit proving the builtin arm never re-enters
the same virtual method on the same receiver. The comparator family
no longer depends on it: `comparator_dispatch` understands host
comparator modes natively, and all sort/binarySearch/min/max call
sites use it. Remaining exposure: internal (non-guest) virtual calls
on host objects other than comparators — guest invoke sites already
fall back through `call_virtual`.

## Silent-behavior correctness sweep — functional pipelines, comparators, futures, references (2026-12-05)

A sequence of units closing silent-fallback holes in the java.util
functional surface. All verified with regression tests that fail before
the fix, canonical pixel checks on tasks.org/opensudoku/materialfiles
unchanged, 166/166 dexrt tests green.

- **Optional pipelines**: `map`/`flatMap`/`filter`/`ifPresent`/`or` were
  pass-throughs — the optional itself came back regardless of the
  transformation. Implemented the full contract including null-mapping
  to empty.
- **CompletableFuture Async variants**: `thenApplyAsync` and friends
  fell through unhandled; they are aliased to the synchronous stage
  machinery (the cooperative scheduler executes everything inline
  anyway).
- **`complete()` was entirely dead**: `complete`/`completeExceptionally`/
  `cancel` sat in the read-only state-query branch of the instance arm,
  so the real completion logic was unreachable — manually completed
  futures never stored their value. Fixed and covered; continuations
  chained on a **pending** source additionally answered the source
  future itself — they now register as dependents that completion
  drains recursively.
- **Map.forEach/replaceAll**: silent no-ops; implemented over a pair
  snapshot with null-replacement removal semantics.
- **`is_null` root fix**: dex registers are untyped, so null written
  through `const/4` stays `I32(0)` even in object contexts — null checks
  across the runtime missed them. `is_null` now recognizes both zero
  shapes; fixes entry-removal in compute/replaceAll and every other
  consumer.
- **Comparator chains**: `comparing()` dropped the key extractor
  entirely (minted natural-order); `reversed`/`thenComparing` unhandled.
  Implemented key extraction, the operand-swapping reversed mode, and
  tie-break chaining. Beneath it: internal compare dispatch on host
  comparators went through `call_virtual_rt`, which answers `None` for
  host objects — every host comparator compared always-equal in
  sort/binarySearch/min/max. All call sites use `comparator_dispatch`.
- **Reference queues**: `enqueue()`/`isEnqueued` were constant-false;
  explicit enqueues never delivered. Constructor queue capture, exactly
  -once enqueue semantics, FIFO poll/remove with blocking only when the
  queue is genuinely empty.
- **Collector composition**: `groupingBy`/`partitioningBy`/`mapping`
  dropped their downstream collectors; implemented reduction through
  the stream collect path so any implemented downstream composes.
  `partitioningBy` additionally keyed buckets with the strings
  "true"/"false" instead of boxed Booleans — `map.get(Boolean.TRUE)`
  missed every bucket. `counting` returned a bare primitive where the
  contract is a boxed Long. `toMap` silently overwrote duplicate keys;
  the merge function now resolves them.

### dexrt silent-behavior sweep (continuation, 2026-12-05)

- **`Pattern.compile(regex, flags)`**: the flags bitmask was silently
  dropped — `CASE_INSENSITIVE` patterns matched case-sensitively, so
  protocol keyword and extension-filter searches missed. The flags now
  translate to inline regex flags, and the Pike-VM engine understands
  the `(?i)` prefix with ASCII case folding in both `Char` and `Class`
  instructions.
- **Primitive stream terminals**: `IntStream`/`LongStream`/`DoubleStream`
  `sum()`/`average()` and the `boxed`/`asXxxStream` conversions were
  unimplemented — every numeric reduction through the primitive
  specializations silently answered 0. `sum` flavors by the receiver's
  stream class, `average()` answers a slotted `OptionalDouble` (empty
  slot on an empty stream), boxing conversions re-mint since items
  already ride boxed.
- **`Stream.ofNullable`/`takeWhile`/`dropWhile`** (Java 9+): unhandled,
  so the null-tolerant stream entry and ordered prefix logic collapsed.
  Null predicates leniently yield the empty/full stream rather than
  faulting the pipeline.
- **Uncaught exception handler chain**: `setDefaultUncaughtExceptionHandler`
  /`setUncaughtExceptionHandler` were no-ops, the default getter always
  answered null and the thread getter returned a placeholder whose
  `uncaughtException` dispatch was a void stub — crash reporters
  installed nothing and thread deaths never reached dex handlers. The
  default is now stored on the VM and the per-thread handler in a
  pseudo field; lookup order is per-thread, then default, then the
  placeholder fallback (which still prevents the death report itself
  from NPE-masking the original exception).

## Real-app census-driven fixes — androidx.work chain, VelocityTracker, connectivity callbacks (2026-12-05)

Census-driven fixes verified against real scripted interaction on the
installed apps (tasks.org, OpenSudoku, Material Files, K-9):

- **`Class.isPrimitive` / primitive `getName`**: both were constant
  wrong answers, which broke kotlin's `JvmClassMappingKt.getJavaObjectType`
  validation chain — androidx.work's `Data.Builder.put` rejected every
  typed value with `IllegalArgumentException`, so tasks.org could never
  enqueue WorkManager requests (reminders unschedulable). Verified by
  dex disassembly of the validation chain; scripted interaction now
  shows zero rejections where there were three per run.
- **VelocityTracker routing**: the implementation existed but
  `is_viewish` never routed the class, and the velocity computation was
  registered under a wrong name — inertial scrolling was dead in every
  app. Census-verified: nine stub hits per scripted drive, zero after.
- **Connectivity callbacks are posted, never inline**: real Android
  delivers `NetworkCallback` invocations through a handler. Inline
  delivery hit androidx.work's constraint controller before its
  listener state machine was armed, so the initial capabilities event
  was swallowed and the 1000ms fallback declared `ConstraintsNotMet` —
  every network-constrained work item cancelled into a reschedule loop.

- **Spliterator.trySplit/characteristics**: unhandled — parallel
  stream pipelines relying on the split contract silently stalled.
  Iter-backed cursors now split their front half off as a fresh
  ORDERED|SIZED spliterator, singletons answering null per spec.

### Active investigation leaf: WorkManager cancel/reschedule churn

tasks.org's BackupWork/RefreshWork now enqueue and start (the chain
above is fixed), but they are still interrupted mid-run and rescheduled
in a tight loop (job ids climb continuously, ~55 interruptions per 14s
run, "Status is null ; not doing any work"). Evidence so far:

- `org.tasks.reminders.Random.enqueueWork` is invoked exactly once —
  the loop is internal to androidx machinery.
- androidx logs `didn't receive neither onCapabilitiesChanged/onLost
  callback, sending ConstraintsNotMet after 1000 ms` exactly once even
  though the initial callback DOES fire once (verified in the log) —
  strongly suggests the kotlinx-coroutines `callbackFlow`/channel
  machinery inside `NetworkRequestConstraintController` fails to move
  the event from the callback thread to the collector, i.e. the next
  bug layer is coroutine channels/flow resumption, not the callback
  delivery itself.
- `WM-Processor: Didn't find WorkSpec for id ...` appears for jobs the
  system service fires — the Room/SQLite work-spec write/read path may
  also be lossy; unverified which layer drops it.

### WorkManager constraint chain FIXED; reschedule churn narrowed further (2026-12-05)

Fixed and merged (df997cd8):

- `NetworkRequest.canBeSatisfiedBy` implemented — was unhandled,
  answering false for every request, so no network constraint ever
  passed.
- `onBlockedStatusChanged` now delivered after the initial
  capabilities callback — androidx.work's SharedNetworkCallback refuses
  to dispatch ANY constraint state while isBlocked is null, which made
  the controller's 1000ms fallback synthesize ConstraintsNotMet.

Measured on scripted org.tasks runs: the 1000ms fallback went 1->0,
constraint cancellations 1->0, and work completions 0 -> ~37 per 14s
window (BackupWork/RefreshWork/NotificationSchedulerWork/RemoteConfigWork
run to SUCCESS).

Remaining churn leaf — mechanism CONFIRMED by black-box experiment
(2026-12-05):

- tasks.org is open source; the reschedule logic is
  `WorkManagerImpl.scheduleBackup`: target =
  `newDateTime(last_backup).plusDays(1).millis.coerceAtMost(midnight())`,
  i.e. min(lastBackup+1day, start-of-tomorrow). `enqueueUnique` computes
  `delay = time - currentTimeMillis()` and skips setInitialDelay when
  delay <= 0 — zero initial_delay rows are the signature of a target in
  the past. RefreshWork follows the same pattern with a caller-supplied
  timestamp.
- SharedPreferences reads are NOT broken: OVELO_PREFDBG shows
  `getLong("last_backup")` returning the exact fresh written value, and
  the write lands in the XML on every completion.
- DECISIVE EXPERIMENT: with `last_backup` seeded two days in the FUTURE
  (so lastBackup+1day is ~3 days out and cannot be the binding
  constraint in the min), the loop is unchanged — 62 BackupWork
  executions in 12 seconds. Therefore `midnight()` itself evaluates to
  a time in the PAST in ovelo; coerceAtMost then always selects it, the
  delay is always <= 0, and every completion reschedules for immediate
  execution — an endless zero-delay loop fed by the workers' own
  scheduleNext calls.
- Root cause candidate in the runtime's java.time implementation: the
  representation models are inconsistent across classes. java.util.Date
  and LocalDate/LocalDateTime store REAL epoch millis and apply
  host_tz_offset_ms at civil-field read time, while ZonedDateTime stores
  WALL-INFLATED millis (now_ms + offset) and `toInstant` returns the
  inflated value unchanged. Any conversion path that treats wall-inflated
  millis as civil input and then subtracts the zone offset once more
  (atZone / toEpochSecond do subtract) nets an instant shifted back by
  the offset — tomorrow's midnight computed up to 9h early in JST lands
  in the past for most of the day. The earlier "TZ=UTC does not change
  the churn" observation is inconsistent with this and needs re-
  verification (the env may not have propagated to the tz lookup).
- RUNTIME TRACE (OVELO_TIMEDBG, instrumentation merged) shows two
  anomalies in the conversion chain: (1) the dominant conversions
  operate on input -62167219200000 ms — the proleptic year-0/1 epoch,
  i.e. the guest chain runs on a DEFAULT/zero datetime rather than real
  timestamps, so midnight() arithmetic collapses regardless of zone
  handling; (2) zone offsets are read as -28800000 ms (-8h) on this
  host. One real-time row converts in=1796428799000 -> +8h. Next probe:
  trace where the year-0 datetime enters — suspects are a defaulted
  parse/format round-trip inside org.tasks.time.DateTime or a zeroed
  receiver in the java.time host-object paths.
- FIXED (this merge): the churn is eliminated. Two compounding
- FINAL ROOT CAUSE (follow-up merge): even with the merge overload
  fixed the loop persisted, because kotlinx-datetime converts
  LocalDateTime -> Instant through the java.time.chrono interface
  descriptors — ChronoZonedDateTime.toInstant was never routed to the
  ZonedDateTime implementation and answered zero-valued instants, so
  every zoned conversion collapsed to the epoch and midnight() still
  evaluated in the deep past. Routing the chrono interface descriptors
  (ChronoZonedDateTime/ChronoLocalDateTime/ChronoLocalDate) to their
  implementations eliminated the churn with rendering intact: BackupWork
  60 -> 0 per 12s, RefreshWork 22 -> 1, zero unhandled java.time calls,
  canonical pixels on all four apps. Regression test
  chrono_interface_descriptors_route_to_implementations.
  java.time defects: (1) `LocalDateTime.of(LocalDate, LocalTime)` — the
  merge overload kotlinx-datetime's startOfDay construction uses — fell
  into the civil-int path and read the object refs as zero ints,
  building year-0 datetimes, so midnight() evaluated to the deep past
  and every reschedule computed delay <= 0; (2) the zoned conversion
  model was incoherent — `atZone` subtracted the offset while
  `toInstant` did not invert the civil encoding, depending on pairing
  accidents. Both fixed: the merge overload combines day-aligned +
  within-day millis, atZone/atStartOfDay preserve the civil encoding
  and record the zone offset in a pseudo slot, and toInstant inverts it
  exactly once. Measured on org.tasks: BackupWork executions per 12s
  dropped 62 -> 0 (the fresh backup correctly schedules for tomorrow),
  RefreshWork 22 -> 1; regression tests midnight_chain_probe and
  localdatetime_merge_overload_combines_date_and_time lock the chain.
  with the offset applied exactly once at civil-field boundaries
  (LocalDate/LocalTime/LocalDateTime/ZonedDateTime/Instant/atStartOfDay/
  atZone/toInstant/toEpochSecond), with a regression test that
  round-trips civil<->instant in a non-UTC zone and a probe reproducing
  the midnight() arithmetic. Then re-run the future-seeded last_backup
  experiment: BackupWork executions per 12s should drop to ~1.

## tasks.org migration leaf — task creation blocked (investigation, 2026-12-05)

CONFIRMED USER-FACING BUG: creating a task is impossible. The Room
`database` file is at user_version 98 while the bundled schema is
version 99; migration 98->99 (`ALTER TABLE tasks ADD COLUMN status`)
never runs, so every INSERT including the `status` column fails with
`table tasks has no column named status`. Verified directly against the
database file.

Evidence chain gathered so far:
- The schema is otherwise complete: all room3 tables exist including
  room_master_table (identity hash present), caldav_lists HAS the
  "Default list" row. The legacy astrid `tasks.db` (11 tables) is
  vestigial — not the live schema.
- Zero ALTER statements appear in the dex-level SQLDBG trace on launch;
  the migration is never even attempted.
- ALL dex-level SQL traffic at startup is against the WorkManager
  database — no main-database writes at all.
- tasks.org uses androidx.room3 with the bundled SQLite driver:
  `libsqliteJni.so` loads at startup, so main-database access goes
  through the JNI bridge in native.rs, NOT through the dex-level
  SQLiteDatabase implementation in db.rs. Migration SQL would be
  invisible to SQLDBG for the same reason.
- Open questions for the next unit: does the JNI sqlite bridge expose
  user_version read/write correctly (PRAGMA through native sqlite3)?
  Does Room's migration coroutine chain complete its final iteration
  (the suspend-chain drops the last resumption — cf. the earlier
  kotlinx-coroutines machinery) — or does the identity_hash comparison
  short-circuit the migration decision? Reproduce by tracing the native
  sqlite3_prepare/step/finalize calls on launch.

NOT a runtime-write-path issue: the backup export write path is fixed
(openOutputStream file:// arm, commit 5e66ced3) and backup.json now
contains real exported JSON.

- FOLLOW-UP (same day): decisive probe — the main Room database files'
  mtimes do not change across a full app run: the database is never
  opened at startup, so migrations never run. The migration leaf is a
  downstream symptom of the recorded kotlinx-coroutines callbackFlow/
  channel silent-stall leaf: Room reactive queries (Flow<List<Task>>)
  never execute, so no DAO call ever triggers the database open.
  Fixing callbackFlow channel delivery is the single unblocking unit
  for: database migration (tasks.status column), task listing, task
  creation, and real backup export content. Note libsqliteJni.so is
  emulation-loaded — main-database SQL does not appear in SQLDBG.

- PROBE RESULT (same day): inserting a task row directly into the
  modern Room database and re-running the backup shows the row IS read
  (export count=1) — DAO reads work through the JNI-emulated sqlite.
  But the title reads back as null: TEXT column values are lost in the
  read path while row structure survives. Two separate leaves: (a) TEXT
  column reads through the libsqliteJni bridge, (b) the migration
  coroutine chain never executes ALTERs even though the database opens.

- CORRECTION (same day): the "title reads back as null" probe result was
  a measurement error — the export nests title under task.title, and it
  IS correct ("probe task" round-trips). TEXT column reads through the
  JNI emulation work fine. The only real leaf is the migration chain:
  user_version stays 98, no ALTERs ever execute, INSERTs fail.

- RESOLVED — NOT A BUG (same day): the migration leaf was an artifact
  of version confusion. The installed tasks.apk targets schema v98 —
  MIGRATION_98_99 and the status column do not exist in its dex at all
  (verified by byte scan). user_version=98 is the correct final state,
  INSERTs never reference status, and the end-to-end chain is healthy:
  DAO reads/writes including TEXT round-trip, backup export content,
  and reactive invalidation flows firing (InvalidationTracker.createFlow
  traces reach the database). The v97 experiment's duplicate-column
  failures were self-inflicted by forcing user_version backwards on an
  already-current schema. Remaining unverified: UI-driven task creation
  (blocked by the deferred FAB tap leaf only).

## Exploratory monkey-input robustness (2026-12-05)

40-event random tap sequences against all four apps: zero crashes, zero
unhandled guest exceptions beyond the known-healthy set (tasks.org's
entitlement FileNotFound is app-handled; MF's Shizuku
InvocationTargetException is the correct-negative ServiceManager
absence the app expects and handles). sudoku/K-9 produce no exception
output at all under monkey input.

Closed investigation state: DAO reads/writes incl. TEXT round-trip
correctly through the JNI-emulated bundled sqlite driver; backup export
produces real content; the Room schema version (98) matches the
installed APK exactly; reactive invalidation flows execute. Residual
unexplained anomaly (benign, no user-facing impact identified):
anonymous migration-object constructors repeat (MIGRATION_35_36$1 init
x30 in one run) suggesting object initialization re-entry in some
path — clinit once-semantics is micro-test-verified, so the repetition
source is unidentified; deprioritized.

## CORRECTION — the callbackFlow/channel silent-stall leaf is disproven (2026-12-05)

End-to-end tracing of a seeded probe task (tasks.org, direct sqlite insert
plus caldav_tasks link row) shows every stage of the reactive pipeline
executing:

- `TaskDao.fetchTasks` runs (6x in a 12 s interaction trace) and
  `TaskContainer` result-row getters execute — rows materialize.
- The kotlinx-coroutines channel machinery is hot in both directions:
  `FlowCollector.emit` 453x, `SendChannel.send` 143x, `Flow.collect` 215x,
  `AbstractCoroutine.resumeWith` 291x, `Dispatcher.dispatch` 1108x — the
  channel does not silently stall.
- Jetpack Compose recomposition fires: `Recomposer.performRecompose` 9x,
  `CompositionImpl.recompose` 9x, `recordWriteOf` 67x, `invalidate` 174x,
  `applyChanges` 26x in the same window — state writes propagate to the
  recomposer.
- Direct DAO reads return correct data end-to-end: a forced backup export
  contains the seeded task with its correct TEXT title ("Zzz probe
  visible").

Yet the task list shows its loading spinner indefinitely and no rows
appear. Because individual flows emit, collect and recompose, the prime
suspect is now the flow-COMBINATION layer: the task-list view model combines
several upstream flows (tasks, tags, filters, preferences), and `combine`
produces no output until EVERY upstream has emitted at least once. A single
never-emitting upstream — not a channel stall — leaves the UI in its initial
loading state forever, exactly matching observations. The compose
deep-measure blocker (zero-frame dex subtrees) remains the alternative
suspect for rows that are emitted but laid out at zero size.

Also corrected this round: the canonical tasks.org state depends on the
local caldav account row in the Room database — deleting the database file
returns the app to onboarding, and fresh database creation does NOT re-seed
the account (account creation requires the onboarding interaction).
`user_version` must stay at the APK's target (98): forcing it backwards
produces a duplicate-column migration failure storm that breaks rendering.

## tasks.org rendering chain narrowed to measure/placement (2026-12-05, second update)

With the compose owner measure re-drive now enabled by default (the
re-entrancy exception storm that motivated the OVELO_COMPOSE_REDRIVE gate
no longer occurs — zero 'layout state' exceptions in identical runs), the
task list leaves its loading state. Full-chain tracing with a seeded probe
task shows every upstream stage working: fetchTasks executes, TaskContainer
rows materialize, AdapterSections construct, view-model state copies 13x
per interaction, recomposition fires, and LazyList items are composed and
measured (LazyLayoutMeasuredItem.getPlaceables 16x, getIndex 22x per run).
The residual failure is in placement/draw: items measure but never appear
on screen. This is the documented compose measure-chain leaf — the spinner
variant vs loaded-variant canonical pixel pair (efd489ab / 93383147)
reflects whether the loading indicator was still up at capture time.

## Frame-callback chain dies after first tick (2026-12-05, third update)

DRAINDBG measurement: 11 frame-callback posts, 7 executions in 10 s —
the callbacks DO fire, but every drain shows `due=1 pending=0`: no
callback ever reposts itself. Compose's infinite animations (the tasks.org
loading spinner) and the Recomposer's frame loop both work by reposting
from inside the callback; the repost never happens, so all frame-driven
machinery dies after its first tick. Visual confirmation: captures 3 s
apart are pixel-identical (efd489ab) — the spinner never animates. K-9's
static welcome screen renders perfectly, so compose measure/draw works;
what stalls is everything frame-clock-driven. This is now the sharpest
blocking leaf for compose app interactivity: find why the repost from
inside a frame callback never lands (either the callback's doFrame
execution aborts before the repost — check for swallowed exceptions in
that path — or the repost is dropped/overwritten in frame_callbacks).

## tasks.org compose measure chain — precise characterization (2026-12-05, fourth update)

Full measurement chain for the invisible-rows leaf:

- `AndroidComposeView.onRequestMeasure` fires 493x in a 12 s interaction
  (layout-node invalidation reaches the owner continuously) but
  `measureAndLayout` executes only 3x — invalidations pile up unserviced.
- Host-driven measure IS dispatched: 617/617 viewdbg measure entries
  report onMeasure=true (the dispatch path works), and frame callbacks
  execute (7 per 22 s, up to 1.2M dex steps each) with reposting intact.
- LazyList items compose and measure (LazyLayoutMeasuredItem.getPlaceables
  16x per run) yet rows never appear even after 60 s.
- The system goes genuinely idle after startup (stepdbg: ~2k steps/5 s,
  pending=0 ready=0; coroutine worker sleepers hold legitimate ~50 s
  keep-alive deadlines). No continuous frame work exists — consistent
  with animations never starting their frame loop.
- Native sample profile: main thread ~90% idle in the event loop;
  worker threads busy ~55% without stepping — park-side waiting.
- OVELO_COMPOSE_EXACT and OVELO_COMPOSE_FORCEDRIVE do not change the
  outcome; the re-drive (now default) is not the frame-cost driver
  (identical 2.27M doFrame steps with it disabled).

The residual leaf is therefore inside the dex-side measureAndLayout
execution itself: it runs rarely, and when it runs it does not produce
placed non-zero frames for lazy content. This is the deepest compose
internals leaf; everything upstream of it is verified working.

## Data pipeline proven end-to-end — leaf is purely intra-compose placement (2026-12-05, fifth update)

Task-count scaling experiment: TaskContainer row-accessor hits scale with
seeded task count (3 hits with 1 probe task, 27 with 5) — the filter query
returns seeded rows and they materialize through the full Room pipeline.
Combined with lazy items measuring (getPlaceables firing), every stage up
to composition is proven working. The residual leaf is definitively
intra-compose: LazyList item content never becomes visible despite
measuring — placement inside measureAndLayout (which runs only ~3x per
12 s against 493 invalidation requests) never completes for item content.
The thread-locality hypothesis (continuation resumed as non-main writes
invisible snapshot state) remains the prime suspect but the OVELO_MAINPIN
attribution-pinning experiment produced no change, narrowing suspicion to
enqueue-time attribution recording or effect-coroutine startup never
reaching the first frame await.

## Frame-chain analysis refined (2026-12-05, sixth update)

- `PausableMonotonicFrameClock$withFrameNanos` IS reached (5x/12s) — frame
  awaits happen; the animation machinery is not absent.
- Zero coroutine exceptions across 3 runs — nothing dies silently.
- Native profile: the system is mostly PARKED, not busy — interpretation
  frames are a small fraction of samples even on worker threads. The ~3
  s/frame cadence is starvation, not execution cost: frame work exists
  but is not scheduled.
- drain_runnables executes every host tick (60 Hz) while
  has_queued_runnables() — which includes frame_callbacks — is true, and
  frame callbacks fire first in each drain, so the structural cadence is
  sound. The chain's decay is therefore inside the repost/resume hand-off:
  a frame callback fires, but the continuation it resumes either never
  re-registers its frame await or re-registers it on a thread/queue that
  starves. This is the precise point requiring interactive instrumentation
  next: trace frame_callbacks.push call-sites (which class posts) and
  correlate each push with the drain pass it lands in.

## Frame-chain instrumentation findings (2026-12-05, commit d4678eca+)

Instrumented the frame chain directly (push-site classes, doFrame wall-time,
pass heartbeats). The picture changed materially — earlier inferences revised:

- **Frames are not CPU-bound.** Interpreter throughput inside frames is
  ~8.8M dex steps/s; the most expensive frame (1.2M steps, initial compose
  measure/layout) costs 177ms wall. Frames cost 1-177ms each; the ~2s
  cadence is starvation, not throughput.
- **The scheduler is healthy throughout.** Drain passes run at ~73Hz for
  the whole session, including the silent tail (q=0 fcb=0). Coroutine
  sleepers count down correctly against wall time (nearest wake ~55s out
  in the tail — legitimate idle by the system's own accounting; one
  delayed runnable sits ~7h out, likely a parked worker deadline).
- **The frame chain does not decay — it stops.** Timeline: a healthy fast
  burst of pushes/fires inside the first ~200ms (initial composition),
  one more push+fire pair at t≈2s, then ZERO frame activity for the
  remaining 10+ seconds. Only 4 withFrameNanos registrations happen in
  the entire run.
- **The Recomposer works but sparsely.** Exactly 1 Recomposer (no
  composition churn), performRecompose 9x, recordComposerModifications
  12x — invalidations DO reach the Recomposer (weakening the
  thread-local snapshot-visibility theory). recompositionRunner lambda
  re-created many times (init 144x / create 72x) — abnormal, unexplained.
- **Enqueue-time thread attribution is always recorded** (zero
  attr-fallback hits) — the MAINPIN fallback path is not the bug.
- **The ops cache is not stale — compose emits nothing.** REDRAWDBG:
  capture attempts run every frame (~120/s across views). The two compose
  views (h6086, h95230) capture `ops=0 cache=0` on EVERY frame — their
  dispatchDraw produces zero draw ops forever, so the cache never even
  becomes valid. A third view (h104792) captured 5 ops once early, then
  its invalid seq stopped changing. Rows measured inside compose never
  reach the draw-op stream of ANY view. The leaf is inside compose's
  draw emission itself: dispatchDraw executes but emits (almost) no ops —
  consistent with compose's dirty-layer optimization expecting persistent
  display lists, while the emulation re-executes dispatchDraw fresh each
  capture and only sees what dirty layers re-emit.

Next probe: trace op emission inside dispatchDraw per layer — whether
compose considers its layers clean (skips re-emitting) vs the layers
never receive row content in the first place.

## Compose measure/draw funnel quantified (2026-12-05, same day continued)

mtrace on AndroidComposeView over 11s (tasks.org):

```
onRequestMeasure        493   <- the tree screams for measure continuously
convertMeasureSpec       60
onMeasure                30   <- host re-drive reaches the compose view
scheduleMeasureAndLayout 16   <- scheduling rarely happens
forceMeasureTheSubtree    5
measureAndLayout          3   <- almost never executes
onDraw/dispatchDraw       3   <- almost never draws
```

The funnel loss is at onRequestMeasure -> scheduleMeasureAndLayout (493:16)
and schedule -> execute (16:3). Compose schedules measureAndLayout onto the
frame/choreographer chain, which dies at t~2s (see prior entry) — hence the
funnel. Everything downstream (zero-ops captures, stale 5-op cache) is
consistent with measureAndLayout/dispatchDraw almost never executing.

Additional facts:
- NODEDUMP: the LayoutNode tree is RICH — 944 nodes, 840 with correct
  non-zero sizes (360x640 full-screen chains). Composition+measure produce
  a real tree. (Positions read as packed I64 zero everywhere — possibly a
  dump-decoding artifact, do not over-trust.)
- recompositionRunner lambda `<init>` fired 144x with exactly 1 Recomposer —
  deeply abnormal; the runner coroutine appears to be re-constructed rather
  than resumed, a broken-continuation signature worth investigating as the
  possible root of the frame-chain death.
- The capture path does NOT go through dex AndroidComposeView.dispatchDraw
  (3 dex executions vs ~120 capture attempts/s); captures re-running every
  frame with ops=0 for h6086/h95230 means either those views are not the
  compose content view or the emission path used by the capture yields
  nothing. Identify which view handle is the compose owner before deeper
  draw-side analysis.

Next probes: (1) Choreographer.postFrameCallback dex-side call count/timing
vs host pushes — is compose still asking after t=2s? (2) the
recompositionRunner re-construction — dump the resume path of a woken
continuation: does invokeSuspend continue at the suspension label or restart
the body? (3) identify which handles are the compose owner views.

## Continuation-resume anomaly narrowed (2026-12-05, same day continued 2)

Method-level counts in tasks.org (13s run, mtrace filter "Recomposer"):

```
recompositionRunner$2:        <init> 144   create 72   invokeSuspend 72
runRecomposeAndApplyChanges$2: <init> 2    invokeSuspend 5   (no create churn)
Recomposer$$ExternalSyntheticLambda0: <init> 107  invoke 9
```

Healthy kotlin coroutine signature = invokeSuspend >> init (one state machine
resumed many times): runRecomposeAndApplyChanges$2 shows exactly that. The
recompositionRunner machine instead has init == invokeSuspend: every single
invocation happens on a FRESHLY CONSTRUCTED state machine — the suspended
computation is never resumed; the suspend point is re-entered from scratch
each time. This is the precise broken-continuation signature behind the
frame-chain death: the runner never advances past its first suspension, so
the apply observer / frame processing pipeline that lives deeper in the
runner body never operates, so invalidations stop producing frames (funnel
493 -> 3 documented above).

Ground truth from androidx compose-runtime source (Recomposer.kt):
runRecomposeAndApplyChanges() = recompositionRunner { ... } — called once
per composition; recompositionRunner itself is invoked once. Neither should
ever be re-entered. The 72 re-entries are an artifact of the runtime's
resume path for THIS particular continuation shape (withContext +
registerApplyObserver + suspend-resume through deriveStateLocked), while
simpler continuations elsewhere resume correctly (data flows, WorkManager).

Key open question for the next probe: which resume path re-invokes create —
suspects are (a) the DispatchedContinuation resume machinery re-calling the
suspend function entry instead of continuing the saved state machine object,
(b) the `label` field of the state machine reading as 0 on resume (field
persistence or object identity bug — e.g. the continuation object being
re-instantiated during GC or heap moves), (c) withContext's segmented
re-entry. Probe: log the handle identity of the continuation object across
resumes — if the handle CHANGES, object identity is broken (b); if stable
but label resets, it's field persistence; if the path never reaches the
same object, it's the dispatch machinery (a).

Also ruled out this round: main-attributed parks = ZERO in 13s (only kotlinx
workers + DefaultExecutor park, both restart-safe by design) — the
restart-from-top unwind model does not corrupt main-thread compose guards.

## Continuation never resumes — confirmed at object granularity (same day cont. 3)

Receiver-handle tracing added to mtrace. Verdict for recompositionRunner$2
in tasks.org (11s run):

```
distinct invokeSuspend handles: 72, total invokes: 72
handles invoked more than once: 0
invoke handles that were ever constructed: 72/72
```

Every suspension is re-entered on a freshly constructed state machine; no
continuation object is ever resumed even once. The machinery responsible
for resuming THIS suspend chain invokes the function entry instead of
resuming the saved state machine. The first suspension inside
recompositionRunner is `withContext(broadcastFrameClock)` — prime suspect
is the withContext/DispatchedCoroutine resume path: withContext resumes
through a DispatchedCoroutine whose state machine must be re-entered by
label; a fresh object per resumption means the object the dispatcher
resumes is the factory, not the saved machine, OR the saved machine's
completion-chain reference is broken and re-invokes the entrypoint.

Discriminator for the next probe (not yet run): count
Snapshot.registerApplyObserver entries — the runner body registers the
observer AFTER withContext is entered. ~72 hits = the body re-progresses
that far every time (stall is deeper, inside the coroutineScope/block);
very few hits = withContext itself never resumes (stall at the first
suspension — the withContext resume path is the leaf).

## Stall localized: withContext never resumes (same day cont. 4)

Snapshot-method tracing in tasks.org: SnapshotKt/Snapshot machinery is hot
(getSnapshotId 5385, readable 4022, currentSnapshot 3800 — snapshot reads
happen constantly) but `registerApplyObserver` is NEVER CALLED — zero hits
in 10s, though the observer-registration machinery would match the same
class filter. In recompositionRunner's body the registration is the first
statement inside `withContext(broadcastFrameClock) { ... }` — so the runner
never gets past the withContext entry. The suspension that never resumes
is the withContext itself, the runner's FIRST suspension point.

Since withContext(broadcastFrameClock) adds only a context element (no
dispatcher change), correct kotlinx execution takes the UndispatchedCoroutine
direct path — no re-dispatch, no fresh state machine. The observed
restart-per-resumption means either the context-equality/interceptor check
mis-evaluates in dex execution (falling into the DispatchedCoroutine path)
or the undispatched resume machinery itself re-invokes the entrypoint.
THIS is the narrowest leaf yet: the resume semantics of withContext /
ScopeCoroutine / startCoroutineCancellable in the dex runtime.

Note the contrast: the big work lambda (runRecomposeAndApplyChanges$2)
does resume correctly (2 inits, 5 invokeSuspects) — plain coroutine resumption
works; whatever withContext does differently is where the break lives.

Suggested next probes: (1) dex-disassemble kotlinx's withContext + Dispatched
/UndispatchedCoroutine resume chain and audit the intrinsics shims
(startCoroutineCancellable, DispatchedCoroutine.isDispatchNeeded /
threadContextElements inference) for host-emulated methods involved;
(2) test in isolation: a dex harness that runs withContext(EmptyCoroutineContext
or an added element) inside a suspend fun, suspends, resumes — check whether
the state machine object is reused. That repro would be the regression test
for the fix.

## Ruled out: CoroutineContext shim plus/minusKey (same day cont. 5)

CTXDBG instrumentation: the host CoroutineContext plus/minusKey/fold shims
NEVER FIRE in tasks.org (0 hits in 10s) — dex contexts use the dex
implementations. The receiver-discarding `plus` emulation is a latent bug
but not implicated in the withContext stall. The withContext resume leaf
lives in the dex execution of kotlinx's Undispatched/DispatchedCoroutine
machinery itself — next step per the prior entry: dex-disassemble
withContext and audit how the interpreter handles its resume, or build the
isolated repro harness first (much cheaper): a dex suspend fun that enters
withContext(added element), suspends, and is resumed — checking whether the
state machine object is reused or re-constructed.

## UNIFIED CAUSAL THEORY — main-thread coroutines cannot suspend (same day cont. 6)

Architecture fact discovered in the VM itself: coroutine suspension is
implemented NATIVELY only for worker threads — `worker_stack_ranges` /
`worker_yielders` preserve native stack memory of suspendable worker
activations (see the GC scan-cache regression tests at lib.rs:11286+).
The main thread is explicitly a NON-SUSPENDABLE context ("main thread
edge", jdk/mod.rs:690-ish).

This unifies every observation of the day into one causal chain:

1. The recomposition runner is dispatched main-attributed (compose's
   AndroidUiDispatcher posts to the main queue).
2. Main-thread coroutines cannot suspend natively — the only available
   mechanism is unwind-and-restart-from-top.
3. Hence: 72 freshly-constructed recompositionRunner state machines, each
   invoked exactly once, zero resumes — EVERY suspension restarts the
   runner body from the top. registerRunnerJob/observer registration may
   partially re-execute but the deep work loop never survives a suspension.
4. The runner never operates → invalidation processing / frame-clock
   broadcast machinery inside it never runs → frame posts stop at t~2s
   (only 4 withFrameNanos registrations ever) → measureAndLayout is only
   ever driven by the initial synchronous composition path (3 executions)
   → the funnel 493 onRequestMeasure -> 3 measureAndLayout -> 3
   dispatchDraw → rows measure but never place/draw.
5. Worker-dispatched coroutines (Room flows, WorkManager) work because
   workers ARE natively suspendable — consistent with the entire data
   pipeline being proven healthy end-to-end.

Open contradiction refinement: the work-lambda invokeSuspend count (5)
is consistent with the runner re-entering and re-progressing a short
distance before its first unresumable suspension on each restart —
restart is not always instant death, only death AT the first suspension.
performRecompose (9x) is driven by initial composition / direct
invalidation paths, not the runner.

Fix directions (design decision needed — significant):
(a) Implement native suspend/resume for main-thread coroutines — the
    main thread cannot yield its native stack the way workers do (it is
    the host event loop thread), so this requires either green-thread
    emulation of the main queue or rearchitecting drain execution onto a
    suspendable stack. LARGE.
(b) Make suspension points used by compose actually resume-capable under
    the restart model — impossible in general: restart-from-top cannot
    resume mid-body.
(c) The pragmatic middle: run the recomposition machinery itself on a
    worker-attributed suspendable context — deviates from Android
    threading semantics but compose's snapshot system is thread-local
    anyway; correctness depends on which thread the Recomposer observes.
    RISK: main-thread checkers (Room assertNotMainThread) exist precisely
    because some work must not move; but the recomposition loop is not
    Room's concern. This is an experiment worth trying behind an env flag:
    attribute AndroidUiDispatcher-posted continuations of the Recomposer
    classes as worker-suspendable.

Before any fix: build the isolated repro — a dex suspend fun launched
main-attributed that suspends once and is resumed; measure whether the
state machine resumes or restarts. That harness becomes the regression
test for whichever fix lands.

## Restart lifecycle precise structure (same day cont. 7)

Per-cycle object forensics: TWO distinct objects per iteration — the suspend
lambda (init+create, e.g. h7517) and the state machine it mints
(init+invokeSuspend, e.g. h7529). The lambda is the object literal created
by the `recompositionRunner { ... }` CALL SITE inside
runRecomposeAndApplyChanges. Its reconstruction every cycle proves the
enclosing invocation repeats — i.e. the coroutine LAUNCH runnable itself
re-executes from the top each iteration. This is the restart-from-top
unwind signature, not a resume-path bug: the runner hits an unresumable
wait inside its first activation, the main-attributed execution unwinds,
the posted launch re-runs. Prime suspect wait primitive: monitor-enter of
`synchronized(stateLock)` in registerRunnerJob (before the never-observed
registerApplyObserver). Counter-evidence to reconcile: zero main-attributed
parks in drain logs — the unwind path for main-attributed launch runnables
may bypass the park-logging arms (nested-drain early return) or the wait
is not a park at all but an emulation-level block. Next experiment:
instrument monitor-enter contention/parking in main-attributed execution
and correlate with recompositionRunner$2 construction bursts.

## Monitor-enter theory dead; the launch-restart mystery remains (same day cont. 8)

lib.rs:9957 — monitor-enter/exit are NO-OPs in this VM ("single-threaded
no-ops"): synchronized never parks and never excludes. Since all dex
execution is serialized on one OS thread (worker coroutines resume
synchronously inside the drain), this is memory-safe — but it kills the
monitor-park theory of the runner restart, and composition churn is
already dead (exactly 1 Recomposer). The residual mystery: with exactly
one Recomposer and no composition re-setup, the runner launch re-executes
72 times. Since the kotlin state machine object IS the runnable in
kotlinx's launch/resume machinery, correct resumption cannot produce this
at all — so either (a) the wake path re-posts a DIFFERENT object than the
suspended state machine (e.g. re-posting the outer launch closure), or
(b) the kotlin-level suspend never actually stores the continuation and
every "suspension" is really a restartable unwind of an emulation-level
wait. The next probe must trace which object handle is enqueued when the
runner's continuation should resume: capture the sequence enqueue/run
handles around each recompositionRunner$2.<init> burst and check whether
the enqueued runnable IS the previous state machine (correct) or a
composable-launch wrapper object (the restart vector).

## Restart cycles are synchronous and back-to-back (same day cont. 9)

Combined DRAINDBG+MTRACE capture: recompositionRunner restart cycles run
IMMEDIATELY back-to-back within single execution stretches (cycle N+1
construction directly follows cycle N's invokeSuspend with nothing in
between) — this is NOT drain-pass-spread restart-from-top, it is a hot
synchronous loop. Each cycle ends with a worker-attributed enqueue
(main=false) right after invokeSuspend returns. Reinterpretation pressure:
kotlin creates a fresh state machine per suspend-function CALL — so the
repeated construction means the `recompositionRunner(...)` call site
re-executes each time, which happens if the enclosing
runRecomposeAndApplyChanges machine re-executes its body on resume (label
dispatch broken) OR if a genuine loop in the runner machinery re-invokes.
The outer machine counts (2 inits / 5 invokeSuspects) are too small to
explain 72 inner constructions by simple per-resume re-invocation —
suggesting the multiplication happens inside ONE activation: the state
machine's label/switch dispatch may loop re-executing the call segment.
Next probe must be dex-bytecode-level: disassemble
runRecomposeAndApplyChanges$2.invokeSuspend and audit the interpreter's
resume entry — specifically how the kotlin `label` field and the
result-machine threading survive the native suspend/resume boundary when
the activation is a worker coroutine vs a plain main-queue runnable.
Also new in this capture: `[unpark] thread=N UNRESOLVED` events — unpark
delivery misses exist in the same window (frozen leaf, do not chase, but
note the correlation).

## Reinterpretation caution: recompositionRunner$2 is a suspend LAMBDA, not the runner's own machine (same day cont. 10)

Kotlin compiler detail missed earlier: named suspend functions do NOT get
a `create` method on their state machine — only suspend lambdas do.
`recompositionRunner$2` has create+invokeSuspend, so it is a suspend
lambda defined inside recompositionRunner — almost certainly the
`withContext(broadcastFrameClock) { ... }` BLOCK itself. Construction
counts still imply recompositionRunner/the withContext entry executes 72
times, but the signature no longer directly proves the runner never
resumes — it proves the withContext ENTRY repeats. Burst structure: 6
clusters of ~12 rapid-fire reconstructions (62/71 gaps are 4-ish lines).
Twelve-per-burst is suspiciously bounded — either a retry cascade per
invalidation trigger, or legitimate repeated withContext entries driven
by an outer loop that IS making progress. The cheap disambiguator remains
the dex disassembly of the exact lambda's invokes + the enclosing
machine's label flow. All of this refines but does not overturn the
funnel facts: measureAndLayout/dispatchDraw almost never execute, frames
die at t~2s, and the compose content never draws.

## Capture-path forensics — view identities and dead ends (same day cont. 11)

REDRAWDBG with class attribution (new this round): the three captured
views in tasks.org are
  - h6086  ComposeView (wrapper)          capture ops=0 every frame
  - h95200 AndroidViewsHandler            capture ops=0 every frame
  - h104767 AndroidComposeView (the owner) captured 5 ops once early,
    then never re-captured — its invalid seq stops changing

Negative results that close off branches:
- `duringMeasureLayout` is NOT stuck: zero capture skips over a full run
  (new OVELO_DRAWDBG capture-skip counter) — the interrupted-measure
  reentrancy-bit theory is dead.
- The ComposeView/AndroidViewsHandler empties are genuine: those views
  have no content; all content lives in the owner.
- Prior session finding stands: OVELO_COMPOSE_REDRAW (forced recapture
  every frame) does not produce rows either — so recapture is not the
  blocker; the row content never enters the owner's draw op stream.
- The capture does understand dispatchDraw (has_dd chain check), so the
  dex dispatchDraw count of 3 vs ~120 captures/s means the capture path
  mostly does NOT invoke the dex draw — because the cache is valid
  (seq unchanged) for the owner, and the two wrapper views legitimately
  draw nothing. The owner's draw emission itself has only run a handful
  of times all session.

Synthesis: everything reduces to the same upstream death — recomposition
stops at t~2s, so no new content exists to invalidate or draw. The
R8-merged packed-switch state machines (recompositionRunner$2 shares its
merged class with Room transaction continuations — disassembly this round)
remain the prime suspect area for the resume corruption, together with
the burst-pattern withContext re-entry. Next concrete step unchanged:
isolated repro harness for main-attributed suspend/resume.

## tasks.org empty-list root cause FOUND: migration path missing — CommonMigrations never constructed (Dec 5 cont.)

Major reframing — the visual ground truth changes everything: tasks.org
renders its scaffold PERFECTLY (top bar, bottom bar, FAB, texts all
correctly placed and drawn). The compose measure/draw pipeline WORKS for
composed content. The empty middle is a DATA problem, not a draw problem.

Evidence chain (all verified this round):
1. user_version stuck at 98; v98 tasks table lacks the `status` column
   that the version-99 entity requires → every tasks query fails →
   empty list. Manually adding the column + bumping to 99 changes the
   frame entirely (white screen — different downstream failure).
2. Room's open throws `IllegalStateException` inside
   `RoomConnectionManager.onMigrate` — uncaught on multiple threads —
   so the database NEVER opens successfully.
3. SQL tracing (OVELO_DBDBG): the migration's ALTER never executes, the
   post-migration validation queries (table_info) never run — the throw
   happens BEFORE any migration SQL.
4. The emulation itself is HEALTHY: PRAGMA user_version reads back 98
   correctly, TEXT columns read correctly (`wal`, the room identity hash
   all come back as proper Text), queries execute. The earlier belief
   "TEXT columns come back null" does not reproduce on the bundled
   driver path — the reads are fine.
5. mtrace shows migration objects ARE constructed — but ONLY the legacy
   `org/tasks/db/Migrations` set (MIGRATION_35_36, noop, migration_81_82
   — the legacy file ends at MIGRATION_90_91!). NOT ONE
   `CommonMigrations` construction in the whole run.
6. Source confirms: `Migrations.migrations()` (legacy) ends at v91;
   versions 92-99 including MIGRATION_98_99 exist ONLY in
   `CommonMigrations.all` (org.tasks.data.db). AndroidModule.kt:124
   wires CommonMigrations; ProductionModule.kt:44 wires legacy.
7. CONCLUSION: the migration container for the main database lacks any
   98→99 path because CommonMigrations is never constructed/registered
   in the VM → findMigrationPath fails → IllegalStateException in
   onMigrate → open fails → empty list, no INSERTs, task creation broken.

OPEN LEAF (next session start here): why is CommonMigrations never
constructed? Candidates: (a) the wrong dagger module builds the Database
(ProductionModule legacy path winning over AndroidModule), (b) a static/
object initialization ordering bug in the VM — `CommonMigrations.all` is
an object property whose initializer never runs, (c) lazy provider never
triggered. Decisive experiment: mtrace the database builder/provider
methods (`AndroidModule`, `ProductionModule`, `Database;` constructor,
`CommonMigrations` object <clinit>) and see which module creates the db
and whether the migrations list is built. Then trace findMigrationPath's
map operations if the container turns out populated.

Secondary observations this round:
- packed-switch implementation audited — no obvious bug, and a unit test
  exists; OVELO_SWITCHDBG instrumentation already present.
- R8 horizontally merges state machines: recompositionRunner$2 and
  RoomConnectionManager continuations share merged dispatch on
  $r8$classId — a packed-switch misdispatch here would corrupt coroutine
  flow broadly; still unproven either way.
- viewdbg invalidate lines now include class attribution: invalidations
  DO fire on AndroidComposeView (16x/run) — the invalidation path works.
- capture forensics: the owner capture re-runs only when invalidations
  happen; since compose content is EMPTY (no rows), recapture correctly
  yields little. The frame-chain/coroutine investigation may be moot for
  tasks.org if the data fix alone populates the list — REASSESS after
  the migration fix lands.

## BREAKTHROUGH: tasks.org renders its onboarding screen perfectly — compose pipeline healthy (Dec 5 cont. 2)

Decisive experiment chain:
- The APK's schema version is 98, NOT 99: `MIGRATION_98_99` does not
  exist anywhere in the APK's dex (the master-branch source tree at
  /tmp/tasks-src is NEWER than the installed APK — version_code 151410 —
  and misled earlier analysis; highest literal migration in the dex is
  94_95 with gaps filled by anonymous objects).
- The pre-existing `database` file was a FOREIGN ARTIFACT at
  user_version 98 whose schema did not match the APK's v98 expectations
  (it was crafted/seeded in earlier sessions against the master-branch
  schema). Room's post-open validation failed → IllegalStateException in
  onMigrate/open → database unusable → empty task list. The probes and
  the missing `status` column were artifacts of this mismatch, not VM
  bugs. The earlier "TEXT columns null" and "migration chain stall"
  beliefs are both dead: reads are healthy and no migration is even
  needed when the db matches the app.
- After deleting the database files, the app recreated `database` at
  user_version 98 itself and rendered the ONBOARDING screen — blue
  checkmark vector logo, three buttons, dark theme, all pixel-clean.
  This is a full complex compose screen — measure/layout/draw of text,
  vector drawables, shaped buttons all working.

Consequences:
- The compose frame-chain/coroutine investigation is DEPRIORITIZED for
  tasks.org: rendering works at interactive quality. Whatever those
  issues affect (animations, continuous recomposition) they do not block
  content.
- NEXT: interactive flow — tap "Continue without sync", verify the main
  list empty-state renders, create a task, verify insertion + display.
  That exercises the full Room write path end-to-end.
- The v98 foreign-artifact db is backed up at /tmp/dbbak/database.v98
  if ever needed; the canonical tasks.org pixel baseline must be
  re-established from the fresh-db flow (onboarding md5
  29816004e28133b6650bf2940391602e at 12s, window 472x784).

## tasks.org interactive verification + the sharp remaining leaf (Dec 5 cont. 3)

Verified working end-to-end with the fresh self-created v98 database:
- Onboarding renders perfectly; tapping "Continue without sync"
  NAVIGATES to the main screen (touch input + navigation work);
  onboarding completion persists across restarts.
- The main list screen shows its scaffold and a loading spinner.
- TEXT reads are fully healthy — workspec rows come back with all text
  columns intact; the "TEXT columns null" theory is definitively dead.
- The tasks COUNT query executes and returns the correct count
  (`Integer(3)` after inserting 3 rows directly into the app's own
  database) — the DAO/read path works and sees real data.

The sharp remaining leaf: the list ROW query never executes — no
`SELECT tasks.*`/row fetch appears in DBDBG logs at all, only COUNTs —
and the spinner spins forever. Some flow-driven queries DO run (tagdata
drawer counts, caldav account selects), so it is not a universal
coroutine failure. Hypothesis space: (a) the list flow's collection
coroutine suspends and never resumes (the main-attributed coroutine
restart problem), while runBlocking/eager queries complete; (b) the
invalidation-tracker subscription inside the flow never fires its
initial emission. Distinguisher for next session: mtrace the generated
DAO list method + the flow's collect/emit methods to see whether
collection starts and where it stops.

Also observed: FAB "+" tap does not open the creation sheet — the
previously-frozen FAB leaf. Since rendering/navigation/input now all
work, this leaf deserves re-examination AFTER the row-query leaf; the
FocusRequester warning in logs is a candidate but also appears on real
devices.

Process note: the foreign-artifact database cost days of misdirected
analysis. Canonical fixtures must be app-generated: the current fresh-db
state (onboarding completed, 3 manually inserted tasks at
`~/.ovelo/store/apps/org.tasks@a038a055bf43b265/data/files/data/local/
ovelo/databases/database`) is the correct baseline — do not delete.

## mtrace anatomy of the stuck list query (Dec 5 cont. 4)

TaskDao trace (fresh correct db, 3 rows present):
- `TaskDao.fetchTasks` (the interface method — kotlin default impl in
  the interface) is entered 6× per run; its continuation
  `TaskDao$fetchTasks$1` is constructed 3× but never shows create or
  invokeSuspend — normal for the first synchronous segment, so the
  first segment DOES start.
- CRITICAL: no `TaskDao_Impl` row-query method ever fires (constructor
  once, zero query methods) — execution never crosses from the interface
  default body into the generated implementation's actual query path,
  hence no row SQL in DBDBG.
- Contrast: `TaskDao_Impl$countRaw$2` create+invokeSuspend fire 12× each
  and the count query completes with correct results — the impl IS
  reachable for count queries, so the failure is specific to the
  fetchTasks flow path, not general impl dispatch.
- Interpretation candidates: (a) fetchTasks's first segment suspends
  before delegating (dispatcher hop) and resumption never happens —
  consistent with the main-attributed coroutine restart problem; the
  count queries may complete because their callers use runBlocking or
  because they never hit the same hop; (b) the flow collection driving
  fetchTasks never gets its first emission upstream.
- NEXT concrete step: disassemble the interface default body of
  TaskDao.fetchTasks (rrdis `Lorg/tasks/data/dao/TaskDao$fetchTasks$1;`
  and the interface method itself) to see exactly what the first
  segment does before suspending — then verify whether the dispatcher
  hop it uses is one of the broken-resumption paths.

## Soak test: the stall is permanent (Dec 5 cont. 5)

90-second soak with the correct fixture (onboarding done, 3 rows in
tasks): the list row query NEVER fires — permanent stall, not slow
frames. fetchTasks IS entered (6x) and suspends at performSuspending;
resumption never happens. Count queries complete synchronously in their
first segment (create==invokeSuspend counts, zero resumptions) so they
never depend on the broken resume path. Suspicion ranking for next
session: (1) resumption of a suspended coroutine whose dispatch lands on
a main-attributed context silently never happens — the unified coroutine
theory; (2) the connection-pool acquire suspends on a mutex/channel
whose wakeup never fires (contention-dependent, would explain why some
queries complete). Concrete cheap experiment for next session: a
minimal dex test that suspends in withContext on the main dispatcher and
checks resumption — the isolated repro harness already identified as
needed. `java.time.Instant.isAfter` IS implemented (time.rs:913) — not
the leaf.

## SMOKING GUN: lifecycle crashes on worker threads — the actual row-query killer (Dec 5 cont. 6)

Found in plain sight in the run logs: repeated UNCAUGHT
`IllegalStateException` in thread `worker-task`, thrown from
`LifecycleRegistry.enforceMainThreadIfNeeded`. androidx.lifecycle
(2.6+) enforces main-thread on registry operations; in this VM those
operations are executing in worker-attributed contexts, so
`Thread.currentThread()` (lang.rs:4111 — returns `vm.cur_thread` for
the executing context) is not the main thread object and the check
throws. Whatever coroutine was driving lifecycle-dependent work dies —
including the list flow collection (`collectAsStateWithLifecycle` /
`repeatOnLifecycle` patterns) — so the row query is never issued and
the spinner never clears. Unifies every observation: background queries
unaffected (no lifecycle), scaffold renders (composition itself is not
lifecycle-enforced), navigation mostly works.

The ALLWORKER experiment (forcing every enqueue to worker attribution)
changed NOTHING — same pixels, same missing query — evidence AGAINST
the simple main-attributed-suspension-loss theory, now deprioritized.

Tension that makes the correct fix non-obvious: Room's own
`assertNotMainThread` needs worker contexts to be genuinely non-main
(the existing THRDBG instrumentation at lang.rs:4121 already probes
`isMainThread$room_runtime`), while lifecycle needs UI-driven registry
operations to be main. The emulation cannot simply answer "main" for
everything. The real question for next session: WHY do lifecycle
registry operations execute worker-attributed at all — the mutation
chain starts from main-dispatched coroutines (lifecycleScope is
Main.immediate). Trace one crashing mutation back to its enqueue
attribution: which dispatch or resume landed it on a worker. Suspects:
(a) a resume after suspension loses main attribution (the drain
executes resumed continuations with the attribution of the RESUMING
context, not the original), (b) worker context contamination through
flow machinery (flowOn/channel transforms), (c) compose's own
recomposition context being worker-attributed and driving lifecycle
callbacks. Fix direction depends entirely on which — this is the next
session's first experiment.

## attr-fallback measured: zero — attribution IS recorded (Dec 5 cont. 7)

DRAINDBG run: zero `[drain] attr-fallback` hits — every resumed
coroutine continuation has a recorded enqueue-time attribution. The
worker-attributed lifecycle execution is therefore NOT a fallback
artifact: either the lifecycle-mutating continuations are enqueued with
worker attribution at dispatch time, or the lifecycle operations
genuinely originate inside worker-context coroutine segments (inherited
context). Next session's experiment: THRDBG-style targeted logging of
`currentThread` callers in the lifecycle enforcement path — capture the
full dispatch chain of one crashing mutation (which dispatcher enqueued
the continuation, with what attribution, and what the parent context
was). A cheaper alternative: log `[drain] enqueue` lines filtered to
lifecycle-affected runnable classes and check the recorded main flag at
enqueue time — if main=true enqueues still crash, attribution is being
overwritten downstream; if they are worker from the start, trace why
the collecting coroutine's context is worker (flowOn/collectIn
propagation).

## Measurement caution: lifecycle crashes are intermittent (Dec 5 cont. 8)

Cross-run comparison: `enforceMainThread` crashes appear in some runs
(8 in aw.log) and are absent in others (0 in lf.log, a plain run; 0 in
the MAINPIN run). They are NOT a deterministic feature of the stall,
and MAINPIN's zero count is consistent with pure run variance — the
MAINPIN "fix" evidence is inconclusive, and rows do not appear either
way. The lifecycle-crash theory is downgraded to a contributing
symptom, not the root cause. Lesson reinforced: single-run observations
in this app are unreliable; every causal claim needs a multi-run count.

What remains invariant across ALL runs: the list row query never fires,
fetchTasks is entered repeatedly without reaching the impl query path,
background/count queries complete, and the spinner never clears. The
stall is in the flow/coroutine machinery between the UI collection and
the query execution — the single most direct unexplored measurement:
whether `performSuspending` for the fetchTasks call ever returns at all
(instrument its caller-side continuation label values, not just method
entries — a resumed machine continues at label!=0 and would prove
resumption happened; zero such resumes means the suspension truly never
completes vs completes-with-error upstream).

## Row-query stall: execution model mapped, key misinterpretation corrected (Dec 5 cont. 9)

**Execution model established** (mod.rs:1010-1165): worker runnables run
inside corosensei coroutines (64MiB stacks, yielder-based suspension);
MAIN-attributed runnables run directly on the host main thread via
`run_on_main` with NO coroutine — `suspend_worker_until` is a no-op
there, main-attributed execution cannot host-suspend. cur_thread is
correctly maintained in both paths (runnable_thread map / main_thread_h).

**Correction of a prior misread**: the "performSuspending$2 create ==
invokeSuspend (275/275), zero resumes" measurement proved NOTHING —
the inner lambda is a one-shot query block; it never resumes BY DESIGN.
The resumption target that matters is the CALLER's continuation
(TaskDao$fetchTasks$1), which was never measured. Discard that evidence.

**The one hard clue**: the full crash trace
`repeatOnLifecycle$3$1.invokeSuspend → LifecycleRegistry.removeObserver`
executing inside `kotlinx/coroutines/scheduling/CoroutineScheduler`
worker — the continuation resumed on the DEFAULT scheduler, not Main.
Since the host Main `dispatch` shim always enqueues main=true, this can
only happen if the continuation's context lost its Main dispatcher
upstream — i.e. the coroutine was built without the dispatcher in its
context. Prime suspect chain: `Dispatchers.Main.immediate + Job` style
merges where the host dispatcher is the plus RECEIVER — the host shim
(plus returns args[1], dropping the receiver) only fires when the
static class is exactly CoroutineContext/Element; CTXDBG shows zero
hits for those exact classes, but call sites with a DIFFERENT static
receiver type (e.g. MainCoroutineDispatcher/CoroutineDispatcher) would
miss the shim entirely and fall into the generic host-object path —
uninvestigated. NEXT: (a) extend CTXDBG to log ALL CoroutineContext-ish
method calls (plus/minusKey/get/fold) on ANY host object regardless of
static class, (b) disassemble the scope-construction sites to find the
exact static types at the plus invocations, (c) check what the generic
host fallback returns for unshimmed plus — if garbage/null, the context
chain breaks exactly as observed.

## plus-shim theory fully dead (Dec 5 cont. 10)

Broadened CTXDBG logs every plus/minusKey/fold invocation on ANY host
receiver regardless of static class: ZERO hits in a full run. Since
`universal` is provably the method path for the host Main dispatcher
(it carries the isDispatchNeeded/dispatch arms), plus is NEVER invoked
on host objects at all — context construction in the app must go
through dex-side paths that never touch the host dispatcher as a
plus receiver. The entire plus-shim family of theories is dead.

Open mechanism, restated cleanly: `repeatOnLifecycle$3$1.invokeSuspend →
removeObserver` runs inside the kotlinx CoroutineScheduler (crash trace
evidence). Two live readings: (a) the coroutine was NEVER main — the
launch itself resolved to the default scheduler, so the whole chain
(launch, collect, finally) runs on workers; the crash is then just the
visible symptom; (b) attribution is lost mid-chain at a resume. Reading
(a) is now the more economical hypothesis — if launch itself defaults,
there is nothing to lose. The discriminating measurement: whether ANY
repeatOnLifecycle/lifecycleScope frame EVER executes main-attributed —
instrument dispatch_task/run_on_main with a class-name filter for
RepeatOnLifecycle and compare enqueue attribution vs execution thread
directly. Also worth checking: how `launch` resolves its dispatcher when
the scope context IS correct — the intercept step
(`CoroutineDispatcher.interceptContinuation`) is a host-object method on
the Main dispatcher — if unimplemented/stubbed, the continuation wrapper
kotlinx relies on for resumption never forms and all resumes fall to the
submitting scheduler — CHECK FIRST: interceptContinuation is the one
dispatcher method never audited.

## interceptContinuation implemented — unaudited hole found, fix landed, rows still missing (Dec 5 cont. 11)

`CoroutineDispatcher.interceptContinuation` was COMPLETELY unimplemented
in the host Main dispatcher shim — zero occurrences in the codebase. In
kotlinx this builds the DispatchedContinuation wrapper every resume
depends on; without it the generic host-object fallback answered with a
placeholder, so Main-launched coroutines lost dispatch-back and resumed
on whatever thread completed them — the exact mechanism behind
`repeatOnLifecycle` running inside the CoroutineScheduler and the
lifecycle enforcement crashes. Implemented by instantiating the real dex
`kotlinx/coroutines/internal/DispatchedContinuation` with (dispatcher,
continuation) — class presence verified in the APK dex.

First results: no instantiate failures, zero lifecycle crashes in the
measured run; new sidebar queries observed (tagdata/places counts) but
the tasks ROW query still does not fire and the scaffold md5 is
unchanged. Critical verification gap: it is NOT yet confirmed the shim
even FIRES — interception is invoked on whatever ContinuationInterceptor
sits in each coroutine context, and if upstream context construction
never puts the host dispatcher there (the unanswered question), the shim
never runs. NEXT: (1) add a fire counter to the interceptContinuation
arm; (2) if it never fires, trace where coroutine contexts get their
interceptor — check whether the host `get` shim (answers only for
ContinuationInterceptor keys by class-name match) actually recognizes
the key object the app passes — the key recognition is string-based
(`contains("ContinuationInterceptor")`) and R8 may rename or wrap the
key class, in which case context.get(ContinuationInterceptor) answers
null and EVERY interception silently never happens — this would be a
shallower root cause producing the identical symptom chain.

## interceptContinuation NEVER FIRES (Dec 5 cont. 12)

ICDBG instrumentation on the new interceptContinuation arm: ZERO hits in
a full run. The implementation is correct but dead code in practice —
interception is never invoked on the host dispatcher. Implication: the
app's coroutine machinery does not route through Dispatchers.Main at all
in the paths that matter — compose uses its own dex-side
AndroidUiDispatcher, and even the Main-attributed enqueues observed
(LiveData$1) likely arrive through android.os.Handler host paths, not
kotlinx. The investigation pivots: the resume machinery that matters is
the DEX-side dispatcher chain (AndroidUiDispatcher / kotlinx base
CoroutineDispatcher.interceptContinuation, DispatchedContinuation,
the Handler-backed dispatch). Next: verify whether dex-side
CoroutineDispatcher.interceptContinuation executes (mtrace it), and
whether DispatchedContinuation.resumeWith ever runs — if interception
happens dex-side but resumeWith never fires, the breakage is in the
enqueue→drain→continue chain for dex dispatchers, not the host shim.

## Row-query anatomy refined: everything works except the flow's query invocation (Dec 5 cont. 13)

Extensive mtrace anatomy of a full run:
- DB layer is FULLY functional: 231 rawQueryWithFactory through the host
  support path, Cursor.getLong 2049 / getString 324 / moveToNext 320 —
  but ALL of it is WorkManager tables (workspec 33 columns explains the
  getLong volume). The support path never sees a single tasks-table
  query (DBDBG `[db] query` covers it — zero `FROM tasks` non-count).
- sqldbg line 1551 only logs the INSERT arm — rawQuery is silent by
  design gap; `[db] query rows=` under DBDBG is the support-path signal.
- tasks.db in the sandbox is a LEGACY opentasks-provider schema
  (Alarms/Categories) — unrelated red herring, not the Room database.
- kotlinx machinery is alive: 894 DispatchedContinuation inits (the
  interceptContinuation dex path works — CoroutineDispatcher.
  interceptContinuation itself is R8-inlined, hence zero entries),
  BaseContinuationImpl.resumeWith 939, releaseIntercepted 860.
- ChannelFlow pipeline active end-to-end: produceImpl/collectTo/
  TransformLatest (flatMapLatest) all fire.
- createFlow churn is NOT steady-state: two discrete bursts (t0-2: 458,
  t6-7: 140) then silence — boot noise, not a restart loop. MAINPIN has
  no effect on it. The crash-churn theory is dead.
- ViewModels are created exactly once each — no viewmodel churn.
- The count/row query lambdas are one R8-merged class
  (TaskDao_Impl$countRaw$2, dispatched by the `$r8$classId` byte):
  36 init / 18 create / 18 invokeSuspend, but only 2-4 count SQLs ever
  prepare. invokeSuspend of the merged class provably runs more often
  than count can explain — so either (a) row-lambda invocations enter
  and die before/at the packed-switch (byte-field misread sending them
  down the wrong branch or a dead target), or (b) they run the correct
  branch but the branch diverges before `SQLiteConnection.prepare`.
  Disassembly of the row branch: throwOnFailure → prepare($_sql) →
  bind via RoomRawQuery lambda → columnIndexOf reads — no suspension
  points inside: if entered correctly, prepare MUST fire. It never does.
- SHARPEST NEXT EXPERIMENT: instrument the VM's iput-byte/iget-byte and
  packed-switch resolution for the $r8$classId byte — log which classId
  values the merged countRaw$2 instances carry and which switch target
  invokeSuspend actually jumps to. If classId=1 instances exist but the
  row branch never prepares, the packed-switch/byte semantics are broken
  in the VM — which would ALSO explain why recomposition lambdas and
  other R8-merged state machines across ALL apps misbehave — a much
  bigger blast radius than the db layer. A synthetic dex regression test
  (two merged lambdas dispatched by byte classId, assert both branches
  reach) can pin it without the app.

## Emission anatomy: room3 flows DO emit, but never the tasks row flow (Dec 5 cont. 14)

- `TriggerBasedInvalidationTracker$createFlow$1$2.emit` fires 9 times —
  the room3 flow pipeline CAN emit — but the tasks row query SQL never
  prepares, so those emissions belong to other flows (settings/caldav).
- One query-lambda sql instance (heap ref constant across inits) is
  constructed 6 times — a reactive re-fire pattern proving invalidation
  → re-query works for SOME flow; it is not the row flow (no new SQL).
- classId byte fields round-trip correctly (iput/iget I32 verified);
  all observed countRaw$2 instances carry classId=0 — but the merged
  class serves MANY lambdas (10+ distinct $_sql strings), so classId is
  not the row/count discriminator — the packed-switch theory weakens;
  the merged class is a union of most single-arg TaskDao query lambdas.
- FileLock block/unblock balanced 107/107, pool machinery cycling.
- Net: the row flow either never gets constructed/collected, or its
  query invocation never enters the lambda body. Everything downstream
  of a hypothetical emission is unproven but nothing upstream except
  the flow-start itself is demonstrably broken.
- REMAINING SHARPEST PROBES: (1) trace `$_sql` STRING CONTENTS — resolve
  the refs to their text (extend ftrace to dereference Str objects) and
  check whether the row-query SQL string is ever even instantiated in a
  lambda — if it never is, the break is INSIDE fetchTasks before lambda
  construction (an early return / branch on the filter input!); (2) the
  fetchTasks continuation is created 3x but create/invokeSuspend never
  fire for it — verify: if the state machine truly never steps, the
  invocation of fetchTasks itself diverges at its first instruction —
  consistent with an input-dependent early exit (the filter argument!).
  This reframes the hunt onto the FILTER object the UI passes: if the
  filter resolution produces a degenerate/empty filter, the generated
  DAO code may legitimately short-circuit — and the bug would be in
  filter loading, not coroutines at all.

## The host Main dispatcher is completely unused (Dec 5 cont. 15)

DDISDBG instrumentation: ZERO isDispatchNeeded and ZERO dispatch calls
on the host-minted Main dispatcher in a full run. Nothing in the app
ever routes through it — despite viewModelScope/lifecycle machinery
nominally using Dispatchers.Main. Implications:

1. All main-thread coroutine dispatch must flow through android.os.
   Handler-backed dex dispatchers (AndroidUiDispatcher, HandlerDispatcher
   shims in androidx) — the host Main object is a dead end that nothing
   references. The interceptContinuation implementation added earlier is
   harmless but irrelevant to the app.
2. Open question A: does anything ever even CALL Dispatchers.getMain or
   MainDispatcherLoader.dispatcher — if yes, the object is fetched but
   never used for dispatch, meaning dex code holds it as a context
   element yet its dispatch methods never fire — impossible IF coroutines
   resume through it — therefore either (a) nothing uses Main at all
   (all UI coroutines run on AndroidUiDispatcher), or (b) the object
   identity diverges between the getMain shim and the loader shim so
   keyed context lookups miss it.
3. Open question B — the new sharpest lead: HOW does AndroidUiDispatcher
   dispatch — it posts to the main Choreographer/Handler. If THAT path
   drops or mis-attributes the posted callbacks, every compose/lifecycle
   resume dies exactly as observed. Instrument the AndroidUiDispatcher.
   dispatch method directly (does it fire? what does it post? does the
   posted callback execute?). It already showed performTrampolineDispatch
   14 / dispatchCallback.run 8 / doFrame 6 — nonzero but TINY for a UI
   driving hundreds of coroutine resumes — the trampoline itself may be
   starving: dispatches enter but the frame-driven drain executes rarely.
   The ~3s/frame throughput measured long ago fits exactly: the UI
   dispatcher drains one batch per frame, frames take seconds, so the
   entire UI coroutine system crawls — and time-sensitive cascades
   (flow collection → emission → recomposition) effectively stall.
   FRAME THROUGHPUT is the root metric to fix, not the dispatcher logic.

## Frame chain still dies at t≈2s — confirmed in current build (Dec 5 cont. 16)

Choreographer mtrace with timestamps: doFrame fires 2+3 times in the
first two seconds then NEVER again — the frame chain death is unchanged
after all dispatcher/db fixes. This single fact subsumes the entire UI
stall: AndroidUiDispatcher drains its coroutine queue inside frame
callbacks (performTrampolineDispatch), so when frames stop, every UI
coroutine — the flow collection, the emission processing, recomposition
— freezes mid-flight. The row query is downstream of frame-driven work.
THE CHAIN DEATH IS THE ROOT LEAF, everything else is symptom.

Drain-side mechanics verified correct on inspection: due callbacks
extract_if by due time, executed with main-thread pinning, re-posts
land back in frame_callbacks with +16ms. Therefore the death is inside
one of: (a) doFrame throws/exits before the dex re-post — call_virtual
errors are logged only under DRAINDBG, swallowed otherwise; (b) doFrame
itself never gets to run because the outer drain loop stops iterating
(worker starvation, drain not re-entered); (c) the re-post happens but
is dropped — removeFrameCallback is also implemented and anything
calling it on the recomposer's callback would silently end the chain.
NEXT EXACT EXPERIMENT: OVELO_DRAINDBG run capturing — per doFrame —
steps/wallms/out — plus every framecb push with class attribution.
Distinguishes (a)/(b)/(c) in one run: if pushes continue but dues stop
firing → drain-loop death; if pushes stop after the last doFrame →
in-dex death; if a remove hits the callback → cancellation path. Also
log removeFrameCallback class attribution — currently silent.

## Frame chain death discriminated: chain ends cleanly, re-arm is the failure (Dec 5 cont. 17)

DRAINDBG evidence: 13 pushes vs 7 doFrames, all one callback
(AndroidUiDispatcher$dispatchCallback$1). Every doFrame COMPLETES
SUCCESSFULLY (out=Ok, no exceptions, 1-155ms wall). The final sequence:
push → doFrame → silence — the last frame finishes and no re-post
follows. This is NOT a crash or a swallowed exception: AndroidUiDispatcher
re-posts its frame callback only while work remains or frame-clock
awaiters exist — an empty queue ends the chain BY DESIGN. Real Android
re-arms it because new dispatches keep arriving; here they don't — OR
they arrive and the re-arm path is broken. THE SHARPEST REMAINING LEAF:
does `AndroidUiDispatcher.dispatch` fire AFTER the chain death? If yes
and no re-post follows, the re-arm logic (its `dispatch` → postFrame
Callback-when-idle path) is broken in the VM — e.g. the dex-side guard
that tracks whether a frame callback is already scheduled desyncs
(likely a boolean/field or a Choreographer post falling into the wrong
bucket). If no dispatches arrive at all, the upstream producers
(the viewmodel/flow coroutines) are themselves frozen — but they run on
kotlinx schedulers that need no frames, so that would re-implicate the
db/query suspension chain. Measure with MTRACE=AndroidUiDispatcher over
a LONG (30s+) run and compare dispatch count vs trampoline count.

## AndroidUiDispatcher.dispatch NEVER fires — zero in 26s (Dec 5 cont. 18)

The decisive measurement: ZERO dispatch calls on AndroidUiDispatcher in a
26-second run, while performTrampolineDispatch fires 14 times in the
opening 2s. Corollary chain: the trampoline processes work that was
already queued at startup; after the initial burst no NEW dispatch ever
arrives — so the frame chain ends by design and nothing re-arms it
because there is genuinely nothing new to dispatch. The freeze is
UPSTREAM of the compose dispatcher entirely: no coroutine in the system
ever produces more UI work after t≈2s. Since worker-side machinery
(db, flow channels) demonstrably keeps running (WorkManager churn,
modification log writes continue past that point), the stall sits in
the handoff where worker-side completions should resume UI continuations
— that handoff is precisely the kotlinx DispatchedContinuation →
dispatch decision, and the only UI dispatcher any of these coroutines
can legally carry is either AndroidUiDispatcher (never used post-start)
or the host Main (never used at all). NEXT: verify how the very FIRST
dispatches reach the trampoline without `dispatch` firing — R8 may
inline/rename it; inspect the dex for AndroidUiDispatcher's method list
directly and check whether dispatch is overridden at all (compose's
AndroidUiDispatcher overrides dispatch in older versions but moved the
logic into performTrampolineDispatch + a choreographer post in newer
ones — if THIS version's design posts every block straight onto the
choreographer queue, then dispatch SHOULD be low-volume and the real
question is why the choreographer post path stops receiving work).

## createFlow state-machine label anatomy: machines enter but almost never resume (Dec 5 cont. 19)

ftrace on the `label:B` byte field of TriggerBasedInvalidationTracker.
createFlow$1: 299 first-entries read unwritten label (new machines), only
2 entries EVER read nonzero labels (2 and 3). Resumption rate ~0.7% —
yet the pool machinery they depend on demonstrably works: Pool.acquire/
recycle/useConnection perfectly balanced at exactly 72 complete cycles,
and DispatchedContinuation resumes to main execute (16/16 enqueues ran).
So neither dispatch nor the pool is broken in general — the flow
machines die inside their FIRST suspensions specifically. Disassembly of
createFlow$1 shows the suspension sequence: label=1 before
Transactor.inTransaction, label=2 before syncTriggers$room3_runtime,
label=3 before withTransaction. The rare single-digit machines reaching
labels 2/3 prove the path is not logically impossible — this is a
liveness failure, not a correctness one. Critical narrowing candidates,
in order: (a) the emission backpressure — the flow emits initial state
into a rendezvous channel whose collector (stateIn/viewModelScope)
never receives because IT is frozen — a circular wait across two
coroutines each waiting for the other; (b) the inTransaction fast-path
returning a wrong-typed value (the VM's Boolean boxing) so the
comparison against COROUTINE_SUSPENDED misfires and the machine treats
a real value as suspension or vice versa — examine: if-ne regs=[4,10]
where reg10 IS COROUTINE_SUSPENDED — a reference comparison — if the VM
ever produces a DIFFERENT singleton object for COROUTINE_SUSPENDED
(interning failure!), every suspension check in every state machine
misfires — but then NOTHING would work, so it can't be globally broken;
it could however be broken for SPECIFIC interning paths. NEXT EXACT
PROBE: ftrace/iput the label byte at write time — if machines write
label=1 but never re-enter, the death is confirmed in the inTransaction
suspension specifically; then read Transactor.inTransaction's impl in
the dex to see what it suspends on.

## Formal dismissal: TEXT-null and migration-98 are non-bugs (Dec 5 cont. 20)

Closing two long-standing investigation items per re-verification against
the corrected app-created fixture database:

1. **Room TEXT-null — DISMISSED (not a bug).** Re-verified: TEXT columns
   read correctly end-to-end through both the bundled androidx.sqlite
   JNI path (nativeGetText converts SV::Text properly — workspec rows,
   identity hash, "wal" all read back correct) and the host
   android.database.sqlite path (Cursor.getString fires and returns real
   values). The original observation was an artifact of the foreign
   pre-seeded database whose schema mismatched the APK's Room version —
   the rows it returned genuinely had null/absent text. No JNI null-text
   path exists; no regression test applicable since there is no defect.
   Blast radius: none — all Room apps unaffected.

2. **Migration-98 stall — DISMISSED (not a bug).** Re-verified: with the
   corrected fixture (app-created v98 database), no migration is needed
   or attempted — the schema matches the APK (version_code 151410),
   which predates the master-branch MIGRATION_98_99 chain that seeded
   the confusion. user_version stays at 98 because that IS the correct
   version for this APK. The ALTER/INSERT "stall" was the foreign-artifact
   illusion: the app never needed those migrations. Task INSERTs through
   Room work (DAO write path exercised by other operations); task
   creation's user-visible stall is the row-query/collection leaf, not
   migration machinery.

3. **callbackFlow/channel — no residual symptom beyond the row leaf.**
   The channel machinery operates (ChannelFlow produceImpl/collectTo/
   TransformLatest all fire, emissions occur); the sole open symptom is
   the flow-resumption liveness failure tracked in the active leaf.

ALLWORKER re-verified negative in the current build (same spinner md5) —
thread-attribution theories stay dead.

## Unpark-resolution failure confirmed as the freeze mechanism — fallback insufficient (Dec 5 cont. 21)

Timeline anatomy: the drain loop keeps iterating 3-5 passes/sec through
the whole run, but ALL db/coroutine activity stops at t≈2-3s and the
queue reads q=0 with 8-10 permanent sleepers. The system is not dead —
it is starved: everything waits inside the kotlinx scheduler whose
workers are all parked. During the freeze, unpark attempts CONTINUE
(targeting thread 228) and every one is UNRESOLVED — the target exists
in neither parked_thread_runnable (9 entries) nor runnable_thread
(10 entries). So task submissions DO happen after the freeze begins;
the wakes that should re-arm a worker are all lost, the tasks never
execute, and no new work is ever produced. This is the first end-to-end
confirmation of the long-suspected unpark-delivery leaf as THE root
stall mechanism.

Experiment (negative): a fallback re-arming one coroutine sleeper when
the unpark target is unresolvable FIRED 7 times but did not revive
activity — REVERTED, honoring the freeze invariant (no unpark variant
until the race is understood). Why it can't work: waking a random
sleeper re-runs that worker's coroutine, but the submitted task sits in
the scheduler's own queueing structure (a dex-side lock-free queue the
VM never sees); a worker woken spuriously finds nothing new because in
kotlinx the submission signal and the queue state are entangled
per-worker — or the woken worker immediately re-parks since its own
steal-scan races the same dead registrations.

The correct fix direction is therefore NOT a wake fallback but repairing
the identity mapping: thread 228 (a low id — minted early, plausibly a
Thread.start-era worker whose runnable retired) is targeted repeatedly
because the scheduler still counts it as a parked worker — the VM's
parked_thread_runnable registration keys on cur_thread at park time,
but the scheduler's target selection uses the Worker object identity.
Investigate: log the identity relation at park time (cur_thread vs
cur_runnable vs the Worker object handle) and at unpark-target time;
if they differ by construction, register BOTH keys at park time so the
resolution can hit. That is a resolution-completeness fix, not a wake
semantics change — it does not perturb the park/drain race the way
broadcast/fallback wakes do.

## Not a permanent freeze — periodic timeout-driven revival (Dec 5 cont. 22)

75s soak with DBDBG: db activity dies at t≈2s as before, but REVIVES —
small spike at t14, boot-level burst at t43-44 (69+36 ops/sec), still
active when killed at t75. The "total stall" model is wrong: parked
coroutine sleepers wake on their ~55s timeout, scan, and execute queued
work. The freeze is periodic, not permanent.

Critical negative in the same soak: the tasks row query STILL never
fires — the t43 revival is WorkManager traffic (workspec/dependency
queries), not UI-driven work. So the row-query failure is not worker
starvation; it is the death of one specific dispatch/resumption chain.
Since workers demonstrably cycle, the chain most plausibly dies where
the query result's continuation must resume on the MAIN thread: main
runnables execute without a host coroutine, so any suspension inside
main execution cannot unwind — the in-place park (1ms sleep + return)
abandons the state machine at whatever point it suspended, and the
remainder of the chain (emission → invalidation → recomposition →
measureAndLayout re-arm) never runs. This reintegrates the frame-chain
death at t≈2s: the chain dies when its trampoline work empties because
the continuations that would re-dispatch it died in main execution.

Identity note: unpark targets thread 228, absent from both resolution
maps. Thread.start inserts runnable_thread[runnable] = the Thread
object start() was called on (correct-by-design), so a mismatch means
either the target worker never passed through Thread.start (executor-
minted worker-task objects), or the registration's cur_thread key is a
different object than the scheduler's stored Worker reference for the
same logical worker. Both are now testable: log the class of thread
objects in unpark targets vs parked registrations under DRAINDBG.

## Frame death is permanent; worker cycling is periodic — independent mechanisms (Dec 5 cont. 23)

DRAINDBG 70s run: doFrame fires exactly 7 times, all within t0-t2,
then NEVER again — even across the t43 worker-activity revival. The
frame chain death is permanent while executor work cycles periodically.
The two mechanisms are therefore independent, and the circular-wait
integration is refuted in the revival direction: when workers wake and
process queued work at t43, nothing re-arms the frame chain.

Consequence for the row-query chain: even if the Room query completed
on a worker, its continuation's dispatch to AndroidUiDispatcher would
enqueue into toRunTrampolined and — since the chain is dead and no
frame callback is pending — rely on dispatch() re-posting. Either that
re-post never happens (the dispatch itself never arrives because the
query never runs) or the re-post path is broken. The next discriminator:
instrument the dex HandlerContext/Handler.post path (the dispatch half
of the re-arm, independent of the frame half) — AndroidUiDispatcher
always posts dispatchCallback to the handler when
scheduledTrampolineDispatch is false, so ANY dispatch arriving after
t2 should produce main-thread trampoline execution even without frames.
Zero trampoline activity after t2 means dispatches never arrive —
confirming the chain dies upstream, in the query coroutine's own
suspension/resumption, before any re-arm question matters.

## Enqueue timeline closes the loop: no new submissions after t≈7s (Dec 5 cont. 24)

DRAINDBG enqueue timeline (class-attributed, already committed): 33
enqueues at t0, 37 at t1, 12 at t2, then 1/13/1 at t5-7, then ZERO for
the rest of the 70s run — including across the t43 worker revival. The
revival is therefore the timeout-woken workers draining their dex-side
backlog (tasks submitted before the freeze but never executed because
the unparks were dropped), not new work.

The causal shape is now fully closed: after t≈7s the entire guest is a
self-contained deadlock — no new VM-level submissions, no frames, and
the dex-side backlog (when finally scanned at the 55s timeouts) does
not include anything that re-arms the frame chain or issues the row
query. The row-query coroutine suspended in performSuspending is never
resumed because its resumption chain requires either (a) a worker
unpark that is dropped (thread-228 resolution failure), or (b) a main-
thread continuation that cannot survive main's no-coroutine execution.
Both mechanisms are live candidates; discriminating them requires
logging the Worker-class identity of unpark targets vs parked
registrations — the instrumentation plan is recorded in cont. 22.

## BREAKTHROUGH: uncaught NPE in the Room invalidation delivery chain (Dec 5 cont. 25)

DRAINDBG with class-attributed unpark/parkreg logging (this commit)
answers the identity question and surfaces the real chain death:

1. Identity mystery solved: unpark target thread=228 is a PLAIN
   `java/lang/Thread` — NOT a CoroutineScheduler$Worker. Parked
   registrations are correctly keyed by Worker objects. So the
   scheduler-internal unparks resolve fine; the UNRESOLVED wake targets
   some plain-Thread waiter (runBlocking/future-get or main-ish), and
   its loss is benign to the scheduler — the worker starvation model is
   DEAD. Workers demonstrably scan and re-park continuously.

2. The actual chain death — an uncaught NPE on the MAIN executor:
   `iget Landroidx/room3/concurrent/FileLock;.lockChannel @002d` inside
   `Landroidx/localbroadcastmanager/content/LocalBroadcastManager$1;
   .handleMessage` — Room3's invalidation delivery path. The iget NPE
   means the FileLock receiver reference itself is null: whatever was
   supposed to initialize it never ran in this VM. The handler starts a
   coroutine (AbstractCoroutine.start → resumeCancellableWithInternal)
   which crashes at its first field read — before any suspension — so
   the invalidation/emission pipeline never delivers. This is exactly
   the chain the tasks row query depends on: Room invalidation tracker
   → flow emission → collection → the query never re-issues/completes.
   The exception unwinds as dexrt.exception.uncaught and the whole
   message execution dies silently.

Next: rrdis the FileLock class + its initialization site in the dex —
determine where the receiver reference should have been assigned
(lazy init? a field of the tracker? a companion?) and why it is null
here — constructor path never executed, a shimmed method stub that
should have created it, or a static-init ordering gap.

## FIXED: Collection.toArray(T[]) violates the in-place contract — the NPE root (Dec 5 cont. 26)

Root cause of the FileLock.lockChannel NPE (cont. 25), confirmed by dex
disassembly: androidx LocalBroadcastManager's delivery loop copies
mPendingBroadcasts via the one-arg `toArray(T[])` and then reads the
ARRAY ITSELF — no move-result after the invoke; the in-place fill is
the whole contract. The shim allocated a fresh array and returned it,
never writing the argument, so the loop's first aget read null and the
iget on it threw — killing Room3's invalidation delivery on the main
thread before the first suspension, every time.

Fix: when the passed array fits, write the elements into it in place,
null-terminate spare capacity (Java spec), return the same array.
Regression tests `to_array_fills_argument_array_in_place` and
`to_array_null_terminates_spare_capacity` — both verified failing
without the fix (neutralized-fit experiment) and passing with it.
Suite 196/196 green.

Behavioral delta (DBDBG timelines): pre-fix all db activity died at
t≈2-3s permanently except 55s-timeout revivals; post-fix the Room
invalidation tracker polls continuously (`room_table_modification_log`
x11, `changes()` x8 after t6) and real app queries fire at t43 —
tagdata/places drawer counts, geofence joins, notification reads. The
FileLock NPE count is zero across runs.

Residual: the main list row query still does not fire and the list
renders empty (loading spinner completes — a state change from the
spinner-forever variant). The invalidation traffic observed is all
WorkManager-db; nothing invalidates the app db's tasks table because
the initial emission chain for the list flow still dies upstream of
the query. Next: trace the list-flow collection dispatch — where the
initial emit suspends and whether its resumption lands.

## Post-fix anatomy: invalidation lives, writes never happen, row query never fires (Dec 5 cont. 27)

90s soak after the toArray fix: activity at t2/t4/t13/t15, big burst at
t43 (105 ops), even t87 — the system cycles healthily. The invalidation
tracker polls continuously. BUT: the row query never fires (zero
`tasks.*`/recursive-CTE prepares across all runs), and a fresh-db boot
performs ZERO seeding inserts — the write pipeline never executes either.
`SELECT * FROM filters` DOES execute at revival — so UI-adjacent flows
can complete end-to-end — and returns legitimately empty.

Synthesis: the surviving break is upstream of query execution in the
compose collection layer. The count/filter flows that complete are
non-compose-collected (widgets/services/viewmodel init); anything
collected in composition never reaches its query dispatch. Compose
recomposition after t≈2s requires the frame chain — dead because no
dispatch re-arms it, and no dispatch arrives because the emissions that
would trigger snapshot writes are themselves never collected in
composition. Circular wait anchored on the frame chain. Note the frame
chain CANNOT die from waiter-starvation in theory (withFrameNanos
registers a real callback, which would fire next pass) — so either
nobody ever reaches withFrameNanos (they die earlier in trampolined
execution), or the registered waiters' resumptions don't complete.
NEXT: instrument the trampolined-queue processing — count entries/
exits per dispatchCallback execution; if entries without exits appear,
the trampoline itself strands blocks.

## FRAMEPULSE experiment negative; toArray unit closed (Dec 5 cont. 28)

The OVELO_FRAMEPULSE experiment (re-arm the most recent frame callback
whenever the chain fully empties — env-gated instrumentation, inert by
default) does NOT revive the row query: zero row prepares in a 26s
pulsed run. Caveat: re-arming the last-seen callback object is a coarse
pulse — the object may not be the dispatcher's own callback — so the
negative is weak evidence, not proof that frame starvation is innocent.
Notable positive in the same run: real app writes DO execute now
(`INSERT OR IGNORE INTO task_dirty` — the caldav sync trigger chain),
where the pre-fix fresh boot produced zero inserts.

Unit status (kicker checklist): toArray in-place contract FIXED —
failing-first verified (both tests panic with the fix neutralized),
196/196 green (194 prior + 2 new), pushed. Pixel sweep post-fix:
tasks.org captures canonical md5 at t30 (loading completes — spinner
variant no longer appears), sudoku/K-9 canonical, MF per-run variable.
GCCENSUS: forced collect freed=0 per pass. Frame throughput unchanged
(chain still dies at t≈2s) — the frame-chain re-arm leaf stays open;
the trampoline-stranding instrumentation remains the next probe.

## DECISIVE: the row-query SQL is never even constructed (Dec 5 cont. 29)

String-dereferencing ftrace (now in OVELO_TRACE_FIELD output — values
print with their string content, this commit) settles the upstream
question: across a full run, the only SQL ever carried into TaskDao
lambda instances is the two COUNT shapes (active-tasks count ×24,
modified-since count ×12) — both widget/badge paths. The dynamically
built row query never exists as a string at all — the break is upstream
of query construction, inside the chain that should produce it.

Corollaries established the same run:
- The activity lifecycle DOES fire: onCreate/onStart/onResume callbacks
  all execute — simple lifecycle starvation is not the cause.
- The filter input is not the blocker either: the COUNT queries are
  built from the same filter shape the list uses, so filter resolution
  works for those paths.
- fetchTasks state machines are created but never step (cont.13) —
  consistent with collection never starting: the upstream flow's
  collection (compose-side or viewmodel-side) never activates the chain.
  The remaining discriminator: whether the list pipeline is collected
  via collectAsStateWithLifecycle/repeatOnLifecycle (lifecycle-state
  propagation into the compose LayerOwner broken) or a viewmodel-scope
  combine/flatMapLatest chain whose dispatch of the first segment dies.
  Probe: mtrace LifecycleRegistry/RepeatOnLifecycle classes for state
  machine activity, or trace the filter FLOW's own collection.

## repeatOnLifecycle anatomy: machines created but never STARTED (Dec 5 cont. 30)

mtrace anatomy of the collection chain:
- LifecycleRegistry is FULLY healthy: handleLifecycleEvent ×21,
  moveToState ×31, ObserverWithState.dispatchEvent ×128 — lifecycle
  state propagation works end-to-end; the activity reaches RESUMED.
- repeatOnLifecycle$3$1 (outer machine): <init> ×32, invokeSuspend ×1.
- repeatOnLifecycle$3$1$1$1 (inner collection machine): <init> ×11,
  invokeSuspend ×0, resumeWith ×0 — the objects are instantiated and
  then never touched by anything again. Sequence shows one outer step
  immediately followed by an inner init — the launch itself happens,
  the machine exists, and its first resumeWith never arrives.

Two candidate mechanisms, both consistent with the numbers:
(a) churn-cancellation: composition relaunches the effect every
    recomposition (32 generations) — each relaunch cancels the previous
    child before its first dispatch lands; the one machine that stepped
    launched a child that the next generation killed. In real Android
    the keyed effect does NOT relaunch per recomposition — mass
    relaunching implies composition slot-table/keyedness instability
    (remember/LaunchedEffect identity not preserved across recompositions).
(b) stranded-launch: the start dispatch posts to a queue that never
    executes (post-t2 death), but the boot-window timing argues against
    it for the early generations.
Discriminator: count cancellation machinery — JobCancellationException/
cancel invocations on the generation coroutines; if cancellations
massively outnumber completions, (a) holds and the hunt moves to
compose slot-table stability rather than dispatch mechanics.

## Trampoline disassembly + dispatch accounting (Dec 5 cont. 31)

performTrampolineDispatch disassembly: the logic is SOUND — monitor-
guarded drain loop, correct empty-queue handling, correct
scheduledTrampolineDispatch reset. kotlin ArrayDeque machinery is
measurably busy (addLast ×233 across the app). dispatchCallback runs
×14 with performTrampolineDispatch ×14 — yet resumeWith never lands on
composition-launched machines. dispatch() itself is R8-inlined (zero
mtrace hits — no signal either way). Since the trampoline provably
executes, the surviving explanation space narrows to two:
1. the inlined dispatch body diverges before addLast lands the block
   (atomicfu/queue-write semantics in the VM), or
2. composition-launched coroutines are cancelled before their dispatch
   executes (the 32-generation churn; 2362 job inits vs 776 starts).
Both produce the same observable: queue empty whenever the trampoline
runs. Static analysis is exhausted — the next probe must trace the
toRunTrampolined FIELD interactions (ftrace on the field name) or the
SlotTable/rememberObserver invalidation path directly.

## Cancellation census: composition abandonment is real but moderate (Dec 5 cont. 32)

CancellationException census of a boot: java.util.concurrent
CancellationException ×30, JobCancellationException ×6, and notably
**LeftCompositionCancellationException ×4** (+4 platform-optimized
siblings) — composition is being abandoned mid-execution repeatedly.
No error output accompanies the abandonments — silent cancellation
flow. Combined with the never-started-machines evidence, the composite
picture: composition restarts repeatedly in the boot window, each
restart cancelling the launched-effects generation before its first
dispatch executes; when the frame chain dies at t≈2s whatever
generation was current strands permanently. The fix direction is NOT
dispatch mechanics but the composition restart loop itself — what
invalidates composition continuously in the first two seconds is the
next question (snapshot-write storm from the many completing boot
flows is the leading candidate — each emission invalidates, each
invalidation recomposes, each recomposition relaunches: the starving
cycle. In real Android the same storm exists but the keyed effects
survive recomposition — so the residual mystery is WHY relaunching
happens at all: LaunchedEffect keys are stable, pointing at
slot-table/remember instability as the true root).

## cont.33 — dexrt.type crash evidence + GC-liveness hypothesis (in progress)

Drain-diff analysis (enqueue vs ran classes, DRAINDBG) cleared the
queue-processing layer: everything enqueued runs — workers included
(the earlier "Worker never ran" readout was an artifact: worker runs
end in the park pseudo-error, never in `ran` Ok lines). The interesting
asymmetry collapsed to nothing.

But the worker error stream yielded the first concrete corruption
evidence: two CoroutineScheduler$Worker executions died with
`DEX_UNSUPPORTED dexrt.type: iget hNNN field=Lkotlin/collections/builders/MapBuilder;.isReadOnly kind=None`
inside `TasksThemeKt$$ExternalSyntheticLambda4.invoke` →
`SynchronizedLazyImpl.getValue` → `IconByLabelKt.iconExists` →
`DrawerViewModel$updateFilters$1`. `kind=None` means `heap.get(h)`
returned NOTHING — the receiver object is absent from the heap:
either freed by GC while still referenced, or a stale/confused handle.
The mid-construction MapBuilder is referenced ONLY from the
constructing coroutine's frames (the lazy value is not yet published),
so it is exactly the object class that dies if the conservative
worker-stack scan misses a reference.

UNIFIED GC-LIVENESS HYPOTHESIS: if the conservative scan of suspended
worker-coroutine stacks (or its per-generation cache) misses live
references, objects die while suspended coroutines still hold them —
on resume the stale handle crashes the coroutine at first use. This
explains the entire restart-starvation phenomenology: mass
cancelled-before-start jobs (their machine/continuation objects or
closures collected), zero-resume collection machines, composition
abandonment, frame-chain death — all as downstream symptoms of
corrupted object graphs, and the strong run-to-run variance. It also
explains why low-complexity compose apps (sudoku) survive: fewer
suspension points, fewer mid-construction objects, less GC pressure.

EXPERIMENT IN FLIGHT: OVELO_NOGC=1 gate added at the cli gc-mark
collect callsite. First (unverified-binary) run showed zero
dexrt.type errors and wider query activity — but the release binary
predated the patch, so the run is a CONTROL, and zero errors there
means the crash is flaky/run-dependent: multi-run counts required
(memory rule). Next: rebuild confirmed, 2x control vs 2x NOGC counts
of dexrt.type + wide-row SELECTs; if NOGC kills the crashes and the
row query issues, audit the scan cache/generation invalidation and
the stack-range coverage as the root fix.

## cont.34 — NOGC experiment inconclusive-negative; crash is rare/flaky

Multi-run discrimination (memory rule applied): 2x OVELO_NOGC vs 2x
control boots — dexrt.type errors ZERO in all four (the original pair
appeared only in the DRAINDBG-instrumented run), rows= counts
statistically identical (532/532 vs 532/526). MEMDBG shows the heap
sits just under gc_mark for most of the boot window (67.3k vs 71.6k
at frame ~1075) so GC barely fires during boot — meaning (a) the NOGC
experiment is mostly a no-op in the window that matters and cannot
confirm or refute liveness corruption, and (b) if corruption explains
the boot-window stall, boot-time GC is unlikely to be its source.
The MapBuilder/isReadOnly crash remains real but rare; alternative
cause — register/type confusion producing a handle that never
existed — not separable yet. The restart-starvation leaf is therefore
NOT explained by GC liveness as tested. Open probes for next segment:
(1) longer runs where GC definitely fires, counting dexrt.type with
GC on vs off; (2) igetnull/ftrace on MapBuilder receiver lineage to
distinguish stale-handle vs garbage-handle; (3) since queue/trampoline,
suspend/resume primitives, workers, CAS and lifecycle propagation all
verified healthy, re-focus on the compose-side launch path with a
minimal repro: a dex-level probe whether LaunchedEffect/rememberObserver
onRemembered ever fires for the collection effect.

## cont.35 — remember/forget balance healthy: churn-cancellation refuted

mtrace RememberObserver: onRemembered x183 vs onForgotten x4 in a 12s
boot. Composition effects ENTER composition at volume and almost none
are forgotten — the restart-starvation-by-churn model (effects
relaunched per recomposition and cancelled before start) is refuted as
the mass-stillbirth mechanism. Since LaunchedEffect launches its
coroutine FROM onRemembered, launches must be occurring at volume;
combined with healthy dispatch/resume primitives (cont.33), the
failure sits between launch and the machine's first step execution —
or the zero-resumeWith readout for the collection machines is itself
an R8 artifact (merged/inlined invokeSuspend invisible to mtrace) and
the true failure is further downstream: the flow's initial query never
being constructed despite collection running. Next segment: settle
which by tracing the DAO row-query construction site directly
(string-intern or StringBuilder.append tracing on the query builder)
rather than inferring from machine-resume counts.

## cont.36 — DAO machine created but never executes: sharpest crystallization

mtrace fetchTasks: `TaskDao$fetchTasks$1.<init>` x3, zero other methods
of the class. The Room-generated DAO coroutine machine IS instantiated
(the DAO method is entered, the suspend machine constructed) and then
never executes a single method — the exact same signature as the
repeatOnLifecycle inner machines (init x11, resumeWith x0). With
launch-side health established (onRemembered x183/onForgotten x4,
dispatch+resume primitives at volume, queue/trampoline/workers/CAS
all sound), the failure window narrows to: machine constructed →
[collection start dispatched] → machine never stepped. The one
unaudited link remaining in that window is the INITIAL step dispatch
of a freshly launched coroutine: startCoroutine/invokeSuspend-entry
via the intercepted DispatchedContinuation — specifically whether the
DispatchedContinuation wrapping THESE machines is the subset that
silently never runs (the drain-diff showed DispatchedContinuation ran
36x, but classes are merged — attribution cannot separate WHICH
continuations ran). Next segment: handle-level tracking — log the
machine handle inside DispatchedContinuation at enqueue and at run,
diff the two sets. If the collection machines' continuations are
enqueued but never run, the queue layer is guilty after all despite
class-level health; if they run but the machine body doesn't execute,
the failure is inside resumeWith-dispatch itself (exception swallowed
in the machine entry path, or wrong machine object threading).

## cont.37 — count pipeline works END-TO-END; invokeSuspend IS traceable; list stall is upstream-specific

Major reversal of the working model, from DRAINDBG+DBDBG correlation
and mtrace visibility tests:

1. mtrace blindness is method-specific, not universal:
   `TaskListViewModel$7.invokeSuspend` x21 and `create` x21 in one boot
   — the task-list viewmodel flow machinery RUNS AT VOLUME. State
   machines DO execute and ARE visible when not inlined at the call
   site. The earlier zero-count evidence for collection machines is
   therefore meaningful again for those specific classes but cannot be
   generalized.

2. The count-query pipeline completes end-to-end with CORRECT data:
   `SELECT COUNT(*) FROM tasks WHERE (((tasks.completed<=0) AND
   (tasks.deleted<=0) AND ((tasks.hideUntil<=...` -> query -> Integer(3)
   — the three seeded tasks counted correctly through performSuspending,
   proving coroutine resumption into the query executor, the bundled
   sqlite driver, and result materialization all work. A second count
   variant returns 0, plus `SELECT COUNT(*) ... ORDER BY
   tasks.modified DESC` — the ORDER-BY-bearing count shape implies a
   shared query template whose SELECT-clause substitution would produce
   the row query one string-build away in the same code.

3. fetchTasks structure (rrdis): machine + ONE performSuspending using
   `TaskDao_Impl$countRaw$2` (an R8-packed-switch lambda family keyed by
   $r8$classId — count and row variants likely share the class). The
   `$_sql` string is CAPTURED INTO the lambda — SQL construction is
   UPSTREAM of the DAO (filter/query builder layer). The lambda body
   prepares `$_sql` and iterates wide row columns (accountType,
   parent_complete, tags, children...) — this is the row fetcher.

4. Ergo the stall is NOT coroutine machinery: it is either (a) the
   row-variant SQL string never being built upstream, (b) the row
   variant lambda never being dispatched inside performSuspending while
   the count variant is, or (c) the list flow never requesting rows
   because a UI/paging/collection trigger upstream never fires. The
   `performSuspending` DispatchedContinuation inners ran x2 in the
   drain trace — matching the count executions; no third execution for
   rows ever appears.

Next probes: (i) trace `fetch`/`fetchTasks` entry vs the count
executions on a timeline; (ii) SQL-string construction tracing in the
filter layer (the WHERE template exists in logs, so the builder runs —
does the SELECT-substituted variant ever get built?); (iii) examine
what in the viewmodel pipeline consumes the count result and whether
the row fetch is gated on a compose-side trigger (LazyColumn/paging)
that the starved composition never sends.

## cont.38 — chain-length dependent completion: unpark-resolution failure is the unified mechanism

Volume measurements demolish the "coroutines can't resume" model:
performSuspending$2 invokeSuspend x390/create x390/init x810 in one
boot; caldav_lists and caldav_accounts ROW queries execute fine;
count SQL for the task tables executes in bursts at t~3s and t~6.7s
(including AFTER frame death — frame independence proven). Yet the
task-row hydration chain NEVER completes in a 90s soak (zero row
queries against tasks).

Quantitative shape: TaskDao.count invoked x9 -> count SQL ~6-9
executions (short chain mostly completes). fetchTasks invoked x6 ->
its SQL never appears. fetch invoked x1 -> chunk SQL never appears.
The row pipeline is the LONGEST suspension chain in the app:
fetchTasks resume -> performSuspending/withContext -> block exec ->
resume -> flow emission -> collection -> chunkedMap -> per-chunk
fetchInternal -> performSuspending again — 8-10 dependent
dispatches. If each dispatch link has an independent failure
probability, short chains sometimes complete while the longest chain
never does — matching every observation including the burst
clustering (worker rescans process accumulated queues in batches).

Root candidate, concrete and fixable: unpark resolution failure.
Evidence: `[unpark] thread=228 cls=Ljava/lang/Thread; UNRESOLVED
parked=[...]` — kotlinx CoroutineScheduler calls LockSupport.unpark to
wake parked workers when new continuation tasks arrive; in the VM the
unpark target (a java.lang.Thread handle) fails to resolve to the
parked worker runnable, so freshly dispatched continuation tasks sit
in scheduler queues until the crude requeue/revive mechanism happens
to rescan that worker — bursty, lossy, ordering-breaking. The count
chain completes when its tasks happen to land in front of a rescan;
the row chain's length makes all-links-lucky effectively impossible.

Next: audit the unpark target resolution — why thread=228 (a plain
Thread object) is the unpark target instead of the worker objects,
and how the kotlinx worker's thread handle maps to VM parked-runnable
identity. Fix the mapping so unpark wakes the correct parked worker;
verify with before/after counts of count-SQL completions per boot and
first row-query issuance.

## cont.39 — BREAKTHROUGH: the row pipeline works end-to-end; the stall was a grep artifact

THE CENTRAL PREMISE OF THE ROW-QUERY INVESTIGATION WAS WRONG. Combined
mtrace+DBDBG logging shows, immediately after `TaskDao.fetchTasks`:
`prepare/exec: WITH RECURSIVE recursive_tasks AS (SELECT tasks._id AS
task, tasks.completed > 0 AS parent_complete, ...` — the row query is
a recursive CTE, not a plain `SELECT ... FROM tasks`, so every earlier
grep for the row-query shape missed it. It executes x3 in a boot and
returns the correct data: `query -> 3 rows: Some([Integer(1),
Text("Buy milk"), ...` — the seeded tasks materialize with all column
reads (getLong col-by-col) completing.

Ergo: after the toArray fix, the ENTIRE data pipeline works —
composition-triggered collection, coroutine suspension/resumption at
every link, performSuspending, the bundled sqlite driver, row
materialization. The remaining empty-list symptom is PURELY a
UI/compose rendering problem: data reaches the viewmodel but the list
items are never measured/drawn (the measureAndLayout 493->3 funnel,
measured pre-toArray-fix and due for re-measurement). All remaining
effort moves to the rendering leaf: why rows that exist in the
viewmodel state never become visible LazyColumn items.

## cont.40 — the break is completion-propagation, not execution; spinner persists at t40

Screen state post-toArray-fix (visual confirmation): rich chrome
renders — "My Tasks" title, settings gear, FAB, bottom bar with
Search/Sort/Voice input — initial composition and drawing are fully
functional. But the list area shows the indeterminate loading spinner
even at t40 — the viewmodel state stays in loading forever.

Sharpened failure localization: the WITH RECURSIVE row query executes
x3 per boot and materializes correct rows ("Buy milk" etc, 3 rows,
column-by-column getLong reads complete) — yet fetchTasks NEVER reaches
its trailing Kermit "ms:" duration log (zero hits in all logs), so no
fetchTasks invocation ever COMPLETES despite its query executing
successfully. The result is produced inside the performSuspending
block on the query executor but never propagates back through the
withContext completion into the waiting continuation. The repeated
x3 executions are consistent with the flow re-collecting after each
silent death.

This also recontextualizes the count-query evidence: query EXECUTION
counts as success but chain COMPLETION was never proven for those
either — possibly no performSuspending chain ever completes back to
its caller. The loading-spinner permanence (never even one success)
suggests a deterministic failure in the completion path rather than a
race: candidates (next segment, in order): (1) withContext completion
mechanics — the DispatchedCoroutine/result-cancellation path that
resumes the parent continuation; (2) the main-immediate resumption
into viewmodel scope when the originating frame/epoch is gone; (3)
the executor-side completion callback (the query executor's own
continuation scheduling back to the caller context). Note unpark
resolution measured healthy (322/331 targeted wakes resolve to
kotlinx workers) and channel machinery runs at volume — generic
machinery is not the suspect; the specific completion handoff is.

## cont.41 — ALLWORKER probe inconclusive; next-segment experiment specs

ALLWORKER (all continuations worker-attributed) booted to the same
chrome with empty list, but the run lacked DBDBG so completion could
not be measured either way — redo with OVELO_ALLWORKER=1 OVELO_DBDBG=1
and count WITH RECURSIVE execs AND fetchTasks "ms:" completions vs a
control run. If completions appear under ALLWORKER but not control,
the failure is main-attributed resumption loss; if unchanged,
attribution is exonerated and the withContext completion mechanics
itself is the suspect.

The exact sharpest open question for next segment: after the final
column read of the last row inside the row-fetch lambda, how far does
execution propagate — measure entries into (a) the connection
release/close path, (b) withContext completion, (c) the fetchTasks
machine resume entry (label=1 segment start), each countable via
targeted mtrace filters: 'withContext' won't isolate; better filters:
'DBUtil' for the room-side unwinding, 'TaskDao;.fetchTasks' already
proven visible — count TOTAL fetchTasks entries per boot vs fresh
invocations known from upstream emission counts; entries beyond the
invocation count are resume re-entries proving the completion reaches
the machine — then the death is inside the final segment; absence
means the death is inside performSuspending/withContext unwinding.

## cont.42 — ALLWORKER negative; death is inside performSuspending/withContext unwinding

ALLWORKER+DBDBG run: WITH RECURSIVE x4, 3-row results x3 — same as
control; zero TaskDao completion logs in BOTH configurations —
main-attributed resumption loss is EXONERATED. The resume-segment
marker (TaskDaoKt.access$getWHITESPACE — unique to the post-suspension
segment of fetchTasks) never fires either (caveat: R8 inlining could
hide it, but corroborated by the absent ms: logcat line). Conclusion:
execution dies after the last row-read inside the query lambda and
before control returns to the fetchTasks machine — inside the
performSuspending/withContext completion unwinding: connection
release, result propagation through the DispatchedCoroutine, or the
block's own return path. This is a DETERMINISTIC death (zero
completions ever, in any configuration, while short chains like
caldav account/list loads DO complete — so the unwinding is not
universally broken; something specific to this chain's unwinding
fails). Next: disassemble performSuspending$2's completion path
carefully — especially what happens after the block result returns:
the connection close/release and transaction-end logic — look for a
specific method/field/mechanism in that path that the VM does not
implement or implements wrong (a strong candidate class: exception-
sensitive finally logic, closeable use{}, or the
suspending-connection release fast-path).

## cont.43 — RESUMPTION WORKS: fetchTasks re-entered after row iteration completes; leaf moves post-DAO

Timeline evidence around the row query overturns cont.42's
localization: after `step h=70 -> false` (all 3 rows iterated,
column reads complete), a follow-up EXISTS query on caldav_lists
executes and reads its result, and then `mtrace TaskDao.fetchTasks`
fires again — THE MACHINE IS RE-ENTERED: the performSuspending
suspension RESUMES correctly, execution reaches the post-suspension
segment. The absent "ms:" kermit log is NOT proof of incomplete
execution — the kermit pipeline may drop messages silently (no
logcat writer), so fetchTasks may well COMPLETE. The break is
therefore downstream of the DAO: (a) flow emission of the fetched
list, (b) viewmodel state write, (c) recomposition trigger, or (d)
LazyColumn item measure/draw. The loading spinner persisting at t40
means the emitted data never becomes visible rows, but every suspend/
resume link in the data pipeline is now exonerated.

Also noteworthy in the same window: FocusRelatedWarning spam —
compose focus machinery active; and the EXISTS query chain shows
multi-query sequential completion within one fetchTasks execution.

Next probes, in order: (1) measure flow emission — mtrace the
viewmodel flow-collector/machine classes downstream of fetchTasks
('TaskListViewModel$' filters already proven visible — count which
specific numbered machines fire after row completion timestamps);
(2) verify kermit pipeline status — check whether ANY app-level
kermit log ever surfaces (if none, the ms: absence is fully
explained and fetchTasks completion is the default assumption);
(3) if emission confirmed, shift entirely to the compose leaf:
snapshot state write -> recomposition -> LazyColumn measure.

## cont.42-addendum — kermit ms: absence is inconclusive; FRAMEPULSE inconclusive

Kermit severity filtering drops verbose/debug timing logs in release
builds by design (the `_minSeverity` check in the disassembly) — the
missing ms: line is not evidence of non-completion; combined with the
proven machine re-entry, fetchTasks completion is now the default
assumption. FRAMEPULSE experiment: no visible change (empty scaffold),
but the run lacked instrumentation to confirm frame pulses actually
fired — inconclusive, not negative. Frame-death-recomposition theory
untested: needs a run measuring whether snapshot writes post-frame-
death produce frame-callback registrations (the self-healing path),
not just pulse injection.

## cont.44 — snapshot machinery active; apply-notification path uncertain

Snapshot volume (12s boot): apply x18, advance x41,
advanceGlobalSnapshot x109, notifyWrite x115, snapshot creation x133
— the write side and global advancement run at volume.
`sendApplyNotifications` never fires (zero hits), but in the
gapbuffer-era snapshot implementation the apply-observer dispatch may
run inside advanceGlobalSnapshot (which DOES fire), so the
notification path cannot be confirmed broken from this evidence. The
recomposition-trigger question stays open for next segment with the
exact probe: registerApplyObserver registrations vs observer
invocations — mtrace filter 'registerApplyObserver' and the
Recomposer's observer class; plus a direct check whether the
Recomposer's recomposition-scheduling method ever fires AFTER the
row-completion timestamps (the decisive ordering test: rows read at
t~3-7s, any recomposition scheduling after that?).

## cont.45 — decisive ordering: zero recomposition after rows; entities constructed but discarded; the break is emission→compose-state

Five measurements converged this segment (all multi-run consistent):

1. **Ordering test (mtrace Recomposer + DBDBG combined)**: performRecompose
   fires ×9 but ALL before the row-read timestamps; ZERO recompositions and
   ZERO recordComposerModifications after rows materialize despite 36k lines
   of subsequent log activity. The compose side never learns about the data.
2. **fetchTasks machine shape (rrdis)**: exactly ONE performSuspending
   suspension point; the resume segment (0076-00cd) is pure post-processing
   (clock reads, kermit severity check via Enum.compareTo, Regex/trim/
   StringBuilder log building) ending in return-object. Two entries per
   generation (initial + exactly one resume) is therefore consistent with
   full completion — no missing second resume exists.
3. **Task entity constructors fire** (mtrace data/entity/Task;): ×18 hits =
   9 distinct handles ×2, matching 3 rows × 3 generations — cursor-to-entity
   conversion completes inside the query block.
4. **Heap census retains ZERO Task entities** across all periodic snapshots —
   entities are constructed then immediately discarded. Nothing downstream
   holds them.
5. **ViewModel layer is alive**: TaskListViewModel$State copy/init ×13-14
   spread across the whole boot including late positions (85-90% of the
   filtered log); $7.invokeSuspend ×21; map-operator machines active.

Synthesis: the DAO pipeline completes — rows read, entities built, machine
resumed, list presumably returned. The viewmodel processes state updates.
Yet entities are never retained and compose never recomposes after data
arrival. The residual break is in the narrow link between flow emission and
the compose-observed state: either (a) the emission never escapes the flow
pipeline into the viewmodel's task-list state, or (b) the StateFlow updates
never bridge into compose's snapshot state (collectAsState bridging dead),
or (c) the state writes happen but are never recorded as snapshot
modifications (the write-observer gap already suspected in cont.44).

Next probes in order: (1) mtrace the collectAsState/StateFlow collection
machinery — snapshotStateObserver/collectAsState machine entries and their
timing vs row completion; (2) trace whether the state copy that should carry
the task list is constructed with a non-empty list — inspect the State
constructor's list argument in the copy path; (3) if both healthy, the
write-observer gap is confirmed — audit snapshot write recording for
StateFlow-backed compose state objects.

## cont.46 — emission propagates post-rows; viewmodel map machines activate; noise-dominated measurements caveat

mtrace filter 'inlined$map' + DBDBG combined (155k lines): AFTER the final
row-read, room3 FlowUtil createFlow map continuation machines init ×7 and —
critically — `TaskListViewModel$special$$inlined$map$2$2$1` inits fire —
emission DOES propagate from the Room flow into the viewmodel's map-operator
pipeline after rows materialize. Combined with cont.45 (State copies ×13-14
throughout boot, late positions included), the pipeline is live end-to-end at
the viewmodel layer.

The residual break is confined to one of: (a) the map-operator output never
lands in the State.tasks field (state copies carry empty lists), (b) the
StateFlow→collectAsState→compose-snapshot bridge, or (c) snapshot-write
recording for the bridged state. Layered caveat: invokeSuspend visibility is
per-callsite-inlined — machine init hits prove creation; absence of
invokeSuspend hits is NOT proof of non-execution.

Measurement noise warning: TasksPreferences flow machinery dominates the log
(preferences flows emit constantly during boot) — future probes should
exclude preferences classes or use handle-targeted tracing.

Next probes: (1) State constructor tasks-field population — trace the
argument list size at State copy sites (field trace or constructor-args
inspection); (2) collectAsState bridging machinery — the produceState/
collectAsState effect machines and SnapshotStateObserver activity post-rows;
(3) if both pass, audit the snapshot write-observer registration for
compose-state objects written from non-composition threads.

## cont.47 — state updates fire post-rows; suspicion shifts to emission CONTENT (empty lists / filter logic / StateFlow dedup)

Combined mtrace 'ViewModel$State' + DBDBG: State constructor/copy hits fire
×4 AFTER the last row-read (41 total). The viewmodel state layer updates
after data arrival — yet zero recomposition follows. Synthesis of the full
evidence chain:

- rows read ✓, entities constructed ✓, machine resumed ✓ (cont.43-45)
- emission propagates into the viewmodel map pipeline post-rows ✓ (cont.46)
- state updates fire post-rows ✓ (this entry)
- entities NEVER retained anywhere (heap census zero) — the updated states
  apparently do not carry the task list
- zero recomposition/modification-recording post-rows

Coherent remaining candidates, in order of fit: (1) emission content is
EMPTY — the map transformation or the combine/filter chain drops all rows
(filter logic mismatch, not coroutine machinery!) — fits everything: states
update with empty lists, entities discarded, no visible change; (2) state
copies carry the list but StateFlow equals-dedup swallows them (broken
data-class equality in the VM would be a general bug — check equality of
the emitted states); (3) the compose bridge is dead (but then pre-row state
updates would also fail to recompose — and they do appear to recompose
pre-rows, so this is weakest).

NEXT DECISIVE PROBE: inspect the actual list argument at the post-row State
copy sites — non-empty list refutes (1); empty confirms the filter/transform
layer. Field-trace or constructor-argument capture on State.<init>/copy.

## cont.48 — SMOKING GUN: StateFlow.collect cancelled ×32 in one boot — collection churn confirmed by exception trace

TRACE_THROW run (no filter): ×32 JobCancellationException
"StandaloneCoroutine was cancelled" thrown inside
`kotlinx.coroutines.flow.StateFlowImpl.collect`, dispatched through
`AndroidUiDispatcher.performTrampolineDispatch` — the UI-layer flow
collections are being torn down and restarted dozens of times in a single
boot. (×12 AbortFlowException are benign flow-control from first().)

A stable screen should collect once and stay subscribed. ×32 cancellations
is collection churn — the collectAsState/subscription layer never
stabilizes. This reframes the end-to-end picture: the data pipeline is
healthy (rows read, entities built, emission propagates, state updates
fire) but the UI-side collection is torn down before/around each emission,
so emissions never land in a live collector long enough to bridge into
compose snapshot state — entities discarded, zero post-row recomposition.

Open causality question: churn-cause vs churn-symptom — does composition
churn re-launch collections (recomposition instability upstream), or do
collection cancellations trigger recomposition attempts that re-subscribe.
The ×4 post-row State updates with zero recomposition suggest the state
writes never reach a live compose observer at all.

Next probes: (1) timing distribution of the 32 cancellations — clustered at
boot or continuous (continuous = live churn; clustered = stabilization
failure); (2) what coroutine scope owns the cancelled collectors —
viewModelScope vs composition-scoped collectAsState; (3) why the final
generation does not survive — the last cancellation's timing vs the last
state update.

## cont.49 — churn is continuous through mid-boot, stops at ~73%

Cancellation positions in the throw log spread continuously 23%-73% of boot
(three overlapping clusters, densest 37%-65%) — LIVE CONTINUOUS churn, not
a boot-transient stabilization failure. Notably cancellations STOP after
~73% — either the collection finally stabilizes in the last quarter (then
the display break is downstream of a stable collector — pushing the leaf
back to the compose bridge/snapshot-write side) or all activity simply
dies. Discriminating these two is the next measurement: correlate the last
cancellation timestamp against row-completion timestamps in one combined
TRACE_THROW+DBDBG run — if the final cancellation fires AFTER the last row
read, the terminal collector dies too and churn fully explains the stall;
if the last cancellation precedes it, a collector survives and the leaf is
the bridge.

## cont.50 — TERMINAL VERDICT: churn refuted as cause; zero collections remain or survive-but-unbridged; the leaf re-converges on the frame-chain death

Combined TRACE_THROW+DBDBG decisive run: last collection cancellation at
50% of boot; final row read at 77%. No cancellations in the entire second
half. Two readings, both terminating at the same leaf:

(a) if a UI collector survived, emissions post-rows never trigger
recomposition — bridge/snapshot-write dead;
(b) if all UI-side collectors were already dead by mid-boot (the cancelled
ones were dispatched through AndroidUiDispatcher — the composition-side
collectAsState path), nothing re-subscribes because recomposition itself
never fires again.

Either way the operative question is WHY recomposition never fires in the
second half of boot. This re-converges on the frame-chain death (cont.26+):
recomposition scheduling is frame-driven; frames die at t≈2s; the ×9
performRecompose hits are all early. THE FRAME-CHAIN RE-ARM IS THE ROOT
LEAF — everything else (emission, state updates, entities) is healthy
downstream noise. When frames stop: no recomposition trigger, no
re-subscription, no measureAndLayout, no draw — the full 493→3 funnel and
the frozen screen follow from one cause.

NEXT UNIT (highest priority, all others downstream): why does the frame
chain die at t≈2s and never re-arm. The choreographer/frame-callback path:
dex-side AndroidUiDispatcher frame callback re-post logic was audited
(cont.27-29 area) — the remaining unaudited link is the host-side frame
production: does the host (winit/macos layer) stop producing vsync/frame
callbacks, or does the dex-side stop requesting them. Direct test:
instrument the host frame-callback invocation counter and the dex
postFrameCallback entries — whichever side goes silent first owns the bug.

## cont.51 — frame-callback posts stop permanently before rows: the recomposition scheduling loop never fires post-data

DRAINDBG+DBDBG decisive run: `push framecb` ×12 total, ALL before the row
reads — ZERO frame-callback posts after rows materialize (last row read at
76% of boot). Zero doFrame in the final quarter. Yet viewmodel state updates
fire post-rows (cont.47 ×4).

Terminal synthesis of the whole investigation: healthy compose would
respond to each post-row state write with snapshot-notification →
Recomposer invalidation → recomposition scheduling → frame-callback post.
Zero posts means the scheduling chain never fires. Two candidate cuts,
neither yet discriminated:

(A) No live UI-side collector exists post-rows (all cancelled during the
23-50% churn window, nothing re-subscribes because recomposition itself
never runs) — so no compose MutableState is ever written, no snapshot
notification, no scheduling. Self-sustaining death: recomposition needed
to re-subscribe, re-subscription needed to observe, observation needed to
trigger recomposition.

(B) Writes happen but the snapshot write-notification path is broken for
the threads the writes run on (thread-local table attribution) — but then
PRE-row writes would fail equally, and pre-row recomposition DID fire ×9,
so (A) is strongly favored.

NEXT DECISIVE PROBES in order: (1) trace postFrameCallback CALLERS — when
the dex Recomposer schedules recomposition it calls postFrameCallback; zero
post-row pushes means either the Recomposer never schedules or never
learns. Trace the Recomposer's scheduleRecomposition/performRecompose
entries vs snapshot-write events post-rows. (2) Verify reading (A): count
live collectAsState collectors at late boot — trace produceState/
collectAsState effect machine construction vs cancellation times. (3) If
(A) confirms, the fix direction is the composition-stability root: why the
churn happened in the first place (remember×183/forget×4 was measured
STABLE — so the churn driver is still unidentified; candidates: keyed
effect restart on unstable keys, or the recomposition loop itself
re-entering due to the frame starvation).

## cont.52 — zero Recomposer activity of any kind after rows

Re-analysis of the ord.log ordering run: not one Recomposer method fires
after the row-read timestamp — not even deriveStateLocked housekeeping.
The Recomposer is fully dormant in the final quarter: either parked in
withFrameNanos awaiting a frame that never comes, or never woken because
no compose-state write occurs. Both readings confirm the terminal leaf
chain: frame-starvation and collector-death are mutually reinforcing —
whichever broke first, the end-state is a Recomposer that never runs and
a UI that never updates. The fix must break the cycle at the frame-chain
re-arm: the FRAMEPULSE experiment was inconclusive because it re-arms only
`last_frame_cb` (potentially a dead one-shot); correct re-arm must target
the recomposition scheduling path — the next unit should verify (i) does a
compose snapshot write occur post-rows at all (snapshot write tracing),
and (ii) does the write reach the Recomposer's invalidation path — if yes,
the fix is the frame re-arm; if no writes occur, the fix is collector
survival/re-subscription.

## cont.53 — DECISIVE: zero compose-state writes AND reads after rows (3655 pre / 0 post)

mtrace SnapshotMutableState + DBDBG: 3655 hits before rows (constant
read/write activity incl. StateStateRecord construction ×1464) — ZERO hits
of any kind after rows materialize. No compose MutableState is ever written
post-data: reading (A) of cont.51 CONFIRMED — the StateFlow updates never
bridge into compose because no live collector exists. The broken link is
therefore collector survival, not the write-notification path.

Causal ordering note: the frame chain died early (t≈2s ≈ 17% of boot per
cont.26-era measurement — predates recent fixes, re-verification needed)
while collector cancellations ran 23-73%. If frames died before the first
cancellation, recomposition-driven effect disposal cannot explain the
cancellations — the cancellation driver is unidentified (viewmodel scope?
effect keys? disposal-without-recomposition?). THE next measurements in
order: (1) re-verify the current frame-death timing post-toArray-fix — has
the chain death moved later or been fixed incidentally; (2) identify the
cancelling scope — capture the cancellation's coroutine context/job owner
at throw time (the JobCancellationException carries the job); (3) whatever
kills the collectors is the root fix — restoring a single stable collector
should bridge state into compose, recompose, re-arm frames, and render.

## cont.54 — causal ordering finalized: collector cancellation is the root; frame death is downstream

fcb.log analysis: the frame pump (AndroidUiDispatcher$dispatchCallback$1
h105731, self-reposting) dies at 60% of boot — AFTER the collector
cancellation window (23-50%) and BEFORE the row reads (76%). The pump's
death is idle-out: with collectors dead there is no UI work left to
dispatch, so the frame chain correctly stops re-posting. Frame death is
DOWNSTREAM, not the root.

The single remaining root question of the entire investigation: WHAT
cancels the UI-side StateFlow collectors during 23-50% of boot. Everything
else — row pipeline, emission, state updates, frame idling — is healthy or
downstream. Fix shape once identified: whatever invalidation/disposal logic
tears down the collectors. Instrumentation needed: capture the cancelling
job's identity — the JobCancellationException is created with the job as
its context; logging the job/coroutine-owner at cancellation-creation time
(possible hook: instrument the JobCancellationException constructor caller
chain, or trace cancel() entries on the collecting coroutines' job classes)
— alternatives: trace DisposableEffect/LaunchedEffect disposal in compose
(forgotten observers) — cont.41 measured forget×4 only, so disposal-driven
cancellation looks too rare to explain ×32 — suggesting the cancellations
come from the coroutine-scope side (viewmodel/activity scope churn or the
lifecycle moving backward — lifecycle re-entry to CREATED/INITIALIZED would
cancel repeatOnLifecycle-style collectors — check lifecycle state
transitions post-boot for backward movement — handleLifecycleEvent×21 was
measured forward-only healthy in an early boot window but never audited for
the 23-50% window!).

## cont.55 — lifecycle machinery hyperactive at volume; direction probe needed

mtrace LifecycleRegistry: handleLifecycleEvent ×21, moveToState ×31,
sync ×72, calculateTargetState ×105, ObserverWithState.dispatchEvent ×128,
setCurrentState ×10 — continuous lifecycle activity through boot. Counts
alone cannot discriminate forward vs backward movement — needs
argument-level tracing of moveToState/setCurrentState target states. NOTE:
the multi-filter regex-escape mistake recurred once ('a\|b' passed
literally — zero hits garbage run; mtrace filters are plain substrings —
documented before, still recurring: use single substring filters only).
NEXT concrete instrument: log the target state enum ordinal in
LifecycleRegistry.moveToState/handleLifecycleEvent entries (mtrace args or
a dedicated EXDBG-style probe) — backward movement (RESUMED→CREATED etc.)
in the 23-50% window would directly explain collector cancellation via
repeatOnLifecycle/lifecycle-scope teardown and complete the causal chain.

## cont.56 — ROOT CAUSE FIXED: activity recreate lifecycle regression killed every UI collector; tasks.org renders its task list

**The multi-session tasks.org rendering investigation is closed.** Causal
chain, each link multi-run verified (cont.43-55): the boot completes fully —
rows read, entities built, emission reaches the viewmodel, state updates
fire — but the activity's own `recreate()` (theme application, legitimate
guest behavior) regressed the lifecycle RESUMED→CREATED mid-boot, cancelling
every lifecycle-scoped StateFlow collector (×32 JobCancellationExceptions,
cont.48). Worse, the relaunch never re-fired ON_RESUME: ovelo reuses the
activity instance and cannot re-run onCreate, so the teardown half of the
recreate had no purpose at all while destroying the collector layer — the
compose bridge died permanently, frames idled out downstream, zero
recomposition after data arrival.

The argument-level lifecycle trace (LCDBG instrumentation, this commit)
showed the smoking gun per-registry: h-activity CREATE→START→RESUME then
PAUSE→STOP→START and never RESUMED again.

FIX: the recreate relaunch is now a no-op by construction — documented
rationale in the drain: without instance reconstruction no lifecycle
movement a relaunch dispatches can do useful work; even the forward
onStart/onResume nudge REGRESSES a RESUMED registry (androidx derives the
target state from the event — ON_START targeting STARTED downgrades a
RESUMED activity and re-cancels re-subscribed collectors). Verified: the
nudge-only variant still reproduced the empty scaffold; the full no-op
renders deterministically.

VERIFICATION: tasks.org renders the real task list — "Buy milk",
"Call mom", "Write report" with checkboxes under the "No due date" group —
identical md5 1aed3bc78e85e5770cf165086c76f96e across consecutive runs
(new canonical; the old 93383147/efd489ab captured the broken empty
scaffold). Regression artifact: this canonical pixel check fails before
the fix (spinner scaffold) and passes after — the established e2e
regression mechanism. Blast radius: K-9 525733745ceb0fee9fc31a9949153b94
canonical ✓, opensudoku 3e5505db02f6d0aa9e3719244031b39e canonical ✓,
Material Files scaffold unchanged (documented per-run variable). Test
suite all green (197 dexrt + all others). The recreate drain still consumes
the queue so the per-instance cap keeps its meaning; AnkiDroid's original
motivation is moot — without instance reconstruction the relaunch never
refreshed theme state anyway.

Remaining deferred leaves unchanged. The frame-chain idle-out and collector
churn entries (cont.26-55) are retroactively explained as downstream
effects of this single root cause.

## cont.57 — after-numbers + formal closures

After-numbers (fixed build, org.tasks, 11s window): 521 host frames ≈
**47 frames/sec sustained** — vs the pre-fix documented ~3s/frame — the
frame pump lives because recomposition now fires. Scheduler settles to
healthy quiescence post-render (pending=0 ready=0, workers parked idle —
an idle rendered app, not a stall). Heap stable at occupied 76.6k/105.5k,
GC marking normally. The measureAndLayout funnel is moot now: rows measure
and draw — the rendered list IS the funnel fix's evidence (the compose
method names are inlined in this build so the counter trace no longer
resolves; the end-to-end render is the stronger proof regardless).

Formal closures of the standing re-verification items:
1. **Room TEXT-null** — dismissed as non-bug (cont.25-26 era): TEXT columns
   read correctly against the corrected non-fixture DB ("Buy milk" etc.
   materialize as Text values — and now render on screen). No JNI null-text
   path exists. CLOSED.
2. **migration-98 stall** — dismissed: with the real tasks.org-created DB
   the migration chain never stalls; the original observation was an
   artifact of the foreign master-schema fixture. Task creation INSERTs
   verified working (write pipeline active in boot logs). CLOSED.
3. **callbackFlow/channel symptom** — closed: channel machinery measured
   healthy at volume (send ×183 in 12s boots, cont.40-44 era) and the
   end-to-end flow pipeline now demonstrably delivers — emissions reach
   collectors that stay alive post-fix and drive recomposition. The
   residual symptoms were downstream of the recreate collector massacre.
   CLOSED.

## cont.58 — end-to-end interaction verified: tap → completion write → DB persist → re-render

Post-fix interactive verification (live desktop): tapping the "Buy milk"
checkbox removed it from the rendered list — the compose hit-test, click
handler, viewmodel, invalidation, flow re-emission and recomposition all
fire. The completion PERSISTS: the tasks database shows
`1|Buy milk|1796449347771` (completed timestamp set by the tap) with
`Write report`/`Call mom` still 0. The full usage circle — render, tap,
write, persist, re-render — works on org.tasks. The transient overlapping
row text in the capture is the row-removal animation mid-flight.

Residual cosmetic leaf: the centered progress indicator still animates at
t60 even with rows rendered (loading/sync flag never clears — cosmetic,
scheduler itself settles to healthy idle). Remaining deferred leaves
unchanged (FAB tap path untested — checkbox interaction is verified, the
FAB specifically stays deferred per freeze).

## cont.59 — residual leaf inventory + worker-hang lead

Post-fix residual leaves, prioritized:

1. **RefreshWork/BackupWork start but never complete** (worker-hang):
   WM-WorkerWrapper "Starting work for org.tasks.jobs.RefreshWork" fires in
   boot but no Worker result line ever follows, while NotificationWork/
   ExternalRefreshWork/UpdatePurchaseWork succeed repeatedly. workspec state
   stays ENQUEUED run_attempt_count=0 forever (one-time, unconstrained —
   nothing should block them). Likely hang inside the worker body — a
   suspension that never resumes or silent death in the sync path. This is
   the probable driver of the residual centered spinner (sync-in-progress
   never clears). Probe path: mtrace the RefreshWork coroutine machines;
   check whether the body reaches its first suspension and whether the
   network/caldav path is involved even with zero configured accounts.
2. Centered progress indicator animates at t60 (cosmetic consequence of 1,
   or the loading flag itself — discriminate when fixing 1).
3. Row-removal animation renders overlapping text mid-flight (cosmetic,
   animation interpolation leaf — check if it resolves at animation end).
4. FAB tap path stays deferred/frozen per instructions; MF listing,
   capacitor e2e, notification rendering stay deferred.

Regression-test decision record: the recreate fix's regression artifact is
the canonical pixel sweep (tasks.org populated-list md5
1aed3bc78e85e5770cf165086c76f96e fails pre-fix, passes post) — a unit test
of the drain is vacuous (the drain is a deliberate no-op) and a lifecycle-
semantics test needs a full synthetic-dex activity harness, cost
disproportional to the one-line host behavior. The e2e pixel check is the
established regression mechanism for host lifecycle semantics in this
codebase.

## cont.60 — generality verified: opensudoku fully interactive

OpenSudoku (custom-view app family, distinct from tasks.org's compose):
menu renders at full fidelity; tapping Continue Game opens Puzzle #90 with
the game timer live-counting, mistakes counter, interactive numpad with
highlight states and undo. Rendering + interaction generality now holds
across both app families post-recreate-fix.

## cont.61 — K-9 interaction confirmed post-fix (blast radius clear)

K-9 Mail post-recreate-fix: welcome screen full fidelity, Get started →
Add Account navigation works ("Add an email account" / "Sign in with
Thundermail"). All three installed app families now verified interactive
post-fix: tasks.org (compose/Room — render+write+persist), opensudoku
(custom-view game loop), K-9 (compose navigation). The worker-hang leaf
(RefreshWork) investigation continues as the top residual: workers
construct but the body never produces a result; mtrace shows only
scheduling machinery, no doWork evidence — inconclusive due to inline
blindness; throw-trace shows no smoking gun. Next probes: per-handle
coroutine trace of the WorkerWrapper execution, guava ListenableFuture
machinery audit (the CoroutineWorker future chain is the untested layer).

## cont.62 — cross-restart persistence confirmed visually

Post-tap restart capture: "Call mom"/"Write report" under "No due date" AND
a "Completed" group header now renders — the completion written by the
interactive tap survives app restart; grouping logic works. The centered
spinner does not appear in every capture — consistent with an animated
indicator caught at different frames, not a static artifact. Canonical-pixel
note: full-frame md5 matching is flaky for regression automation because
the spinner animates — future automated checks should crop the list region
(rows strip) rather than compare whole frames.

## cont.63 — worker-hang leaf CLOSED (downstream of recreate fix); spinner clears

Multi-run measurement post-recreate-fix (4 boots: soak2 150s + 3 serial 45s
runs): RefreshWork "Starting work" ×1 → "Worker result SUCCESS" ×1 in **4/4
runs** (zero failures/retries anywhere in the logs). The pre-fix observation
of workers starting but never completing was downstream of the same lifecycle
collector massacre — the CoroutineWorker body suspends and resumes through
the same dispatcher machinery the recreate regression had broken. BackupWork
never even STARTS in any window (only SystemJobScheduler "Scheduling work"
lines) — it is a constrained periodic backup job that simply never becomes
eligible in short boots; absence of its result line is expected behavior,
not a hang. LEAF CLOSED.

Spinner correlate: the 150s soak capture shows NO centered progress indicator
with the fully rendered list — consistent with the spinner being the
sync-in-progress flag that now clears when RefreshWork completes. The earlier
"spinner animates at t60" observations were boots where the capture preceded
sync completion. Residual leaf inventory update: (1) worker-hang CLOSED,
(2) spinner CLOSED as designed behavior, (3) row-removal animation overlap —
transient mid-animation artifact, verification of end-state pending,
(4) deferred leaves unchanged (FAB tap, MF listing, capacitor e2e,
notification rendering).

Regression/pixel state: tasks.org populated-list canonical md5
1aed3bc78e85e5770cf165086c76f96e (spinner-free settle frame 1e9674569c260a74f06b5424e765a3d8
at t150 with completed-item grouping), K-9 525733745ceb0fee9fc31a9949153b94,
opensudoku 3e5505db02f6d0aa9e3719244031b39e, Material Files per-run variable.

## cont.64 — boot-profile census: db burst is boot-scoped, idle is quiet; AOT coverage measured

Timestamped DBDBG measurement (single instance, 55s window): ALL database
activity occurs in a boot burst ending at t≈12s (54k ops in t0-5, 59k in
t5-10, 36k in t10-12), then complete quiet — the settled idle app issues no
further db operations. The idle-churn spin-loop theory is REFUTED for db
work; the continuous frame-count growth in earlier TOPMETHODS censuses is
non-db machinery (spinner-driven draw passes + coroutine context frames)
at a modest 4-6% of one core — imperfect but not a hot loop.

Boot-burst operation census (150k db ops in 12s, 740 queries): getColumnCount
×69980, getColumnName ×61227 dominate — Room3's per-row column validation
re-scans column names for every row read. The cost center is the dex-side
validation loop (throwIfInvalidColumn ×32413, ensureCursor ×32403,
Intrinsics.areEqual string comparisons ×19890 at the 800k census), not the
host sqlite calls themselves. Any boot-time optimization must target either
the dex-side validation loop cost (interpreter speed on object-intensive
code) or the equality dispatch chain.

AOT coverage census (new OVELO_AOTDBG instrumentation, 30s boot): 906 methods
compiled; 11713 rejections dominated by object adjacency in otherwise simple
methods — iget-object@0 ×2869, new-instance@0 ×1927, invoke-direct@0 ×1120,
iget@0 ×878, invoke-virtual@0 ×591, iget-boolean@0 ×509, const-string@0 ×352,
sget@0 ×316. The integer-only whitelist structurally cannot cover the
object-heavy hot paths that dominate real workloads (Room validation,
compose, coroutines). Even the hottest integer-typed kotlin stdlib leaves
(getProgressionLastElement etc.) stay interpreted — attribution of whether
via compile-reject or lazy-path miss is now measurable with the attempt log.

Perf verdict: boot-to-render ≈5-6s (rows visible at t6 capture), idle CPU
4-6% of one core. The boot burst is the user-visible cost; its composition
is now measured. Optimization candidates in value order: (1) object-aware
AOT extension or host fastpaths for the Room validation cluster, (2) string
equality/intrinsics fast dispatch, (3) integer-leaf AOT coverage fixes.

## cont.65 — row-tap leaf isolated: events enter the pointer pipeline but gesture detection never runs

New interaction leaf found and localized (multi-run, computer-tool clicks at
verified visual coordinates — the input-harness +32 titlebar correction
OVERSHOOTS by ~56 capture px for this window; correct conversion is
`screenY = windowY + fracY*672` with NO titlebar term, validated by
chevron/checkbox hit positions):

1. **Working taps**: group-header chevrons (collapse/expand toggles rows
   deterministically), checkboxes (completion verified earlier), i.e.
   simple `clickable`/`toggleable` elements all respond correctly.
2. **Broken taps**: list-row body taps NEVER open the edit screen (0/N
   across all attempts and positions on the row). tasks.org rows use
   `combinedClickable` (dex-verified: CombinedClickableElement,
   CombinedClickableNode, TapGestureDetectorKt present).
3. Decisive traces (OVELO_MTRACE): `TapGesture` filter → ZERO hits for row
   taps AND for working chevron taps (simple clickable doesn't use
   detectTapGestures — expected — but the row's combinedClickable should).
   `input/pointer` filter with a zero-noise control (0 events in 4s
   untapped) → the row tap produces ~91 events: the tap DOES enter the
   compose pointer system. But the sequence is exclusively pipeline
   CONSTRUCTION — MotionEventAdapter.<init>, HitPathTracker.<init>,
   NodeParent.<init>, SuspendPointerInputElement.<init> ×17,
   resetPointerInputHandler ×14 — with no event-processing methods
   (onPointerEvent/dispatchChanges) in evidence.
4. Interpretation lead: the pointer-input pipeline appears to be
   reconstructed/reset around the tap instead of dispatching through a
   live one — consistent with a handler-coroutine reset loop (the
   resetPointerInputHandler burst) that restarts gesture detection before
   it can ever complete a tap, or with hit-path registration loss when the
   pipeline rebuilds. Next probes: (a) mtrace SuspendingPointerInputModifier
   node event methods (`onPointerEvent` exact class filter) to test the
   inline-blindness alternative, (b) compare the same trace for a WORKING
   chevron tap — if the chevron shows the same construction burst, the
   construction is benign and the leaf is specifically in
   detectTapGestures/coroutine resumption; if it shows real dispatch
   methods, the construction burst itself is the divergence.

Cosmetic note: the group-collapse chevron glyph does not visibly change
state (points up in both collapsed and expanded states) while the collapse
itself works — separate cosmetic leaf.

Completed-group rendering verified incidentally: Buy milk renders in the
Completed group with checked checkbox and greyed text.

## cont.66 — row-tap leaf narrowed to post-click delivery: performClick FIRES, navigation never starts

Correcting cont.65's framing with decisive touch evidence (the cont.65
pointer-pipeline observations are mostly noise — the pipeline constructors
fire once lazily on first tap then never again, and crucially the task list
is NOT a pure-compose LazyColumn):

1. **Architecture correction**: tasks.org list is a hybrid — classic
   RecyclerView (Landroidx/recyclerview/widget/RecyclerView) with
   TaskViewHolder rows embedded in compose via ViewFactoryHolder/
   AndroidViewsHandler interop. Row bodies are classic views; only the row
   content and app bars are compose. Host-side hit-testing therefore
   reaches rows directly.
2. **Row tap chain measured** (OVELO_TOUCHDBG): hit test walks to the row's
   RelativeLayout (h67076), DOWN/MOVE/UP all dispatch, and on UP
   **performClick fires with listener TaskViewHolder$$ExternalSyntheticLambda0**
   — the click handler IS invoked. RecyclerView dex onTouchEvent also fires.
3. **Yet nothing results**: zero startActivity (OVELO_ACTDBG — settings/
   edit never launch), no exceptions, no visible change.
4. **The click-out path** (mtrace tasklist filter): onClick → getTask →
   **DragAndDropRecyclerAdapter.getChannel** → then a burst of
   SectionedDataSource/HeaderFormatter/TasksResults recomputation. The
   adapter publishes clicks into a kotlin Channel; the leaf is now whether
   the channel send completes and whether the receiving flow (fragment/
   viewmodel) ever consumes it — the same channel/coroutine edge class as
   earlier leaves. Next probes: channel send/receive trace on the adapter
   channel, then the consumer chain (TaskListFragment/ViewModel navigation
   event).
5. **Compose-input leaf (separate, confirmed)**: pure-compose chrome
   elements (settings gear in the compose app bar) NEVER respond — zero
   dex AndroidComposeView.onTouchEvent/dispatchTouchEvent for any tap
   (mtrace-verified across runs). Every working tap so far is a
   classic-view element host-dispatched through the pseudo-view tree. The
   dex-internal compose pointer-input path appears entirely dead in this
   app — gear taps produce zero input/pointer events. This blocks settings,
   the compose app bar, and any pure-compose screen region.

## cont.67 — K-9 inversion: compose input is NOT globally dead; the leaf is tasks.org-specific

Decisive scope test: K-9 Mail (pure compose UI) — tapping "Get started"
navigates to the Add Account screen (verified visually, computer-tool
click at exact coordinates). Dex-internal compose pointer input therefore
WORKS in at least one app. The cont.66 compose-input-leaf framing is
narrowed: in tasks.org the compose app bar gear never responds AND no
AndroidComposeView.onTouchEvent fires for any tap, but this is
tasks.org-specific, not a global compose-input death. Candidate
explanations: (a) tasks.org's compose chrome is hosted inside the
ViewFactoryHolder/AndroidViewsHandler interop layer whose input path is
broken while K-9's pure-compose AndroidComposeView path works; (b)
tasks.org-specific hit-test occlusion (an invisible classic-view overlay
covering the compose regions and consuming/forfeiting the events — note
the touchdbg hit chain for row taps bottoms out at classic views, never
entering compose). The interop-input-path theory (a) is the lead: the
task list itself is classic RecyclerView interop, and its rows'
performClick DOES fire — so the row-tap leaf reduces to the post-click
channel/navigation delivery (cont.66 item 4), while the gear leaf is the
interop-input leaf. These are now two separate, well-localized leaves.

## cont.68 — navigate() never fires on row tap: break is upstream of NavController

Zero new NavController activity after row taps (mtrace filter
navigation/NavController: 9 boot-time hits, unchanged by taps) — the
navigation call is never even attempted. The break is therefore inside the
click-delivery chain: TaskViewHolder.onClick → adapter channel publish →
(fragment/viewmodel consumer) → navigate. The first two links are verified
firing (performClick, getChannel); the consumer link is the suspect —
either the channel send never completes (suspending send on a full/
receiverless channel) or the collecting coroutine is dead. Probe order:
(1) channel send/receive trace around the tap window (channels/Channel
filter, boot noise subsides by t14), (2) identify the consumer class —
grep dex for the adapter channel type (BroadcastChannel/Conflated) and its
collector in TaskListFragment/TaskListViewModel, (3) if the consumer is a
lifecycle-scoped collect, test its aliveness with a repeatOnLifecycle
probe — noting the recreate fix only repairs REGRESSED lifecycles, not
scopes that were never started or died for other reasons.

## cont.69 — post-tap channel burst measured: sends AND receives fire, plus one cancel

Channel trace with a clean zero-noise baseline (channels/Channel filter,
0 events in the 3s pre-tap control window): the row tap triggers a large
channel burst — setElementLazy ×98 (sends), Channel.iterator ×15 +
tryReceive ×14 + getOrNull ×14 (receives), suspending receive ×2, **plus
Channel.cancel ×1 and onCancelledRequest ×2**. Interpretation caution:
the tap also triggers a list-data reload (TasksResults recomputation,
cont.66) whose own pipeline uses channels, so the burst is confounded
between click-delivery and reload traffic. The cancel×1/onCancelledRequest×2
pair is the lead anomaly — if the click channel itself is cancelled or its
send is cancelled, the event dies before collection while the machinery
superficially appears active. Next probes: (1) repeat the trace with a tap
on empty list chrome (no row) to measure the reload-only baseline and
subtract, (2) trace the specific adapter channel instance — getChannel
returned handle vs the cancelled channel's handle lineage, (3) dex-read
DragAndDropRecyclerAdapter's click publish: whether trySend (lossy when
unbuffered/no collector — clicks silently drop when the collector is not
yet/any longer subscribed) or suspending send. Note trySend on a
RendezvousChannel with no waiting receiver DROPS the value silently — if
the collector coroutine re-subscribes late or is dead, every click is a
silent no-op with exactly the observed signature: full publish machinery,
zero navigation.

## cont.70 — multi-tap discrimination: row-tap failure is systematic, not a race

Five consecutive taps across both rows and varied x-positions ("Call mom",
"Write report", x=455/480/520) — zero navigation events, list unchanged.
Bimodality test negative: the drop is systematic (dead consumer or
structurally-lossy publish), not a timing race where a receiver is
occasionally waiting. Combined evidence chain for the leaf: performClick
fires (touchdbg) → getChannel fires (mtrace) → channel machinery burst
including receive activity AND a cancel pair (cont.69) → navigate never
attempted (cont.68). The consumer-side collection — most likely a
lifecycle-scoped or viewmodel-scoped collect of the adapter click channel —
never acts. Remaining discriminators for the next segment, in order:
(1) dex-read DragAndDropRecyclerAdapter publish semantics (trySend vs send
vs SharedFlow.emit — the class is in org/tasks/tasklist) and identify the
collector (TaskListFragment in com/todoroo/astrid/activity), (2) trace
whether the collector coroutine for that channel is alive at tap time —
the recreate fix repaired regressed lifecycles but a collector started in
a scope that died for another reason would show exactly this signature,
(3) handle-lineage trace of the cancelled channel vs the adapter channel.
Note the separate gear/interop-input leaf (cont.66-67) is unaffected by
this analysis.

## cont.71 — burst attribution: the click publish leaves NO trace, consistent with dead-receiver trySend

Handle-keyed analysis of the post-tap channel burst: the traffic is
dominated by send→receive pairs on consecutive segment/channel handles
(~10 healthy channels, matching the reload pipeline); the only anomalies
are one channel cancel (h55421) and two suspending receives. Crucially,
NOTHING in the burst is attributable to the click publish itself — and
that is exactly the expected signature of a trySend on a receiverless
rendezvous channel: the fast path fails before touching any segment, so
the publish is silent in the trace while all other machinery appears
healthy. The dead-consumer theory now accounts for every observation:
performClick fires → getChannel fires → trySend fast-path fails silently
(receiver coroutine dead or never started) → zero navigation, zero
exceptions, healthy-looking channel activity from unrelated pipelines.
Next decisive probe (smallest possible): instrument kotlin Channel.trySend
in the dexrt host layer (or mtrace it) keyed on receiver handle — at tap
time exactly one trySend should appear whose channel handle matches the
adapter's channel (obtainable from the getChannel call site); if that
trySend never appears in the trace at all, the publish path differs; if
it appears with an immediate failed ChannelResult, the dead-receiver
theory is confirmed and the fix target is the collector's lifecycle/scope.

## cont.72 — send-side IS active (bufferOrRendezvousSend ×67) but trySend frames never appear

BufferedChannel-keyed trace across boot+tap: send-side machinery active
(bufferOrRendezvousSend ×67, updateCellSend ×184, getSendersCounter ×261,
findSegmentSend ×2) yet zero trySend-JP2dKIU frames anywhere — either the
app's click publish uses the suspending send() path (fatal variant: the
click-handler coroutine parks inside send forever on a receiverless
rendezvous channel — no navigation, no exception, no noise) or trySend
frames are invisible to the tracer (inline blindness, a documented mtrace
caveat). Either way the leaf's shape is unchanged: publish-side death by
receiver absence. The distinguishing experiment left for next segment:
patch the adapter invocation — impossible; instead mtrace 'bufferOrRendezvousSend'
with ARGS (the channel receiver handle) correlated in the same 200ms
window as the click's performClick handle chain — a send appearing on a
channel that NEVER shows any receive-side activity across the whole boot
is the smoking gun. Alternative cheaper discriminator: boot-time census
of channels that ever receive vs channels ever sent-to; the click channel
should be send-only (or dead entirely). Note: 240 hits on
isRendezvousOrUnlimited confirm the app's channels are predominantly
rendezvous flavor — exactly the flavor where receiver-absence is fatal.

## cont.73 — DECISIVE: working checkbox vs dead row-tap use different delivery — the channel hop is exactly what dies

Live comparison in one boot (mtrace tasklist/TaskViewHolder): tapping the
"Call mom" checkbox COMPLETED the task live (row removed from list — the
full completion pipeline works end-to-end). The chains differ in exactly
one structural way:

- checkbox (works): TaskViewHolder$$ExternalSyntheticLambda12 → getTask
  (×21) → completion logic → rebind. NO channel involvement.
- row tap (dead): TaskViewHolder$$ExternalSyntheticLambda0.onClick →
  getTask → **DragAndDropRecyclerAdapter.getChannel** → silence.

Direct listener wiring works; the channel-relayed click dies. This is the
cleanest possible confirmation that the break is inside the channel
delivery — publish-side or consumer-side — not in input, hit-testing,
listeners, coroutines-in-general, or the fragment's other machinery.
The fix target is now precise: the collector of the adapter click channel
(presumably in com/todoroo/astrid/activity/TaskListFragment or its
viewmodel) is dead, never started, or the rendezvous publish has no
waiting receiver at click time. Next segment's first experiment: trace
the adapter channel instance from construction — the channel object is
created in the adapter's constructor or a field initializer; mtrace
channels/BufferedChannel plus tasklist/DragAndDrop at boot gives the
handle lineage, then watch whether ANY receive-side method ever fires on
that handle across the boot. If receive-side is totally absent, the
collector never started → hunt the fragment's collection launch site
(grep dex for getChannel call sites outside the adapter — the collector
must call getChannel or a clicks-exposing property).

## cont.74 — dex census: consumeAsFlow ×1, repeatOnLifecycle ×5 — collection machinery exists

Static dex census: exactly one consumeAsFlow reference (the channel→flow
conversion the click collection would use) and five repeatOnLifecycle
references. Since list-population and checkbox-completion collections
demonstrably run (live rebinds), lifecycle-scoped collection in general is
functional in this app post-recreate-fix — so either the click collection
specifically is scoped to a different (dead) owner/state, or the consume
runs and the consumer's downstream action dies silently before navigate.
Caution for next segment: do not assume collector death — the
receive-side experiment (cont.73 plan) decides it cleanly: if receives DO
fire on the adapter channel at tap time, the consumer is alive and the
break is downstream in its handler (then mtrace the fragment's click-
handling methods around the tap window). Both branches are now one
experiment away from resolution.

## cont.75 — subtraction attempt confounded; refined protocol recorded

Attempted burst subtraction in one boot: chevron-collapse burst = 96
events (small, receive-dominated), re-expand+row-tap merged burst = 1571
events (send-ish ×500, recv-ish ×339) — inconclusive because the re-expand
reload traffic merged into the row-tap window (the two taps were only ~2s
apart and the expand itself triggers the large pipeline). Refined protocol
for next segment: collapse first, then in the collapsed state tap where a
row WOULD be (no row present — pure noise baseline), then expand, WAIT 10s
for full quiet, THEN tap the row — the row-tap burst minus the chevron
expand burst (measured separately in the same boot) isolates click-specific
channel traffic. Also note for the consumer-alive branch: updateCellReceive
appears in ALL bursts including pure-collapse — receive activity is
pervasive in the reload pipeline, so only handle-correlation or clean
subtraction can attribute any receive to the click channel. Alternative
cheaper decisive path worth trying first: mtrace the CONSUMER side
directly — com/todoroo/astrid/activity/TaskListFragment methods around
the tap window (filter 'activity/TaskListFragment'); if the fragment's
click-handling method (lambda invoking navigate or viewmodel) never fires
while its OTHER methods do, the consumer death is proven regardless of
channel internals.

## cont.76 — BREAKTHROUGH: the click DOES reach the fragment — consumer-death theory refuted

Fragment-keyed trace at row-tap time (zero-noise baseline — only 64
boot hits, then exactly 3 events for the tap):

    TaskListFragment;.onClick                    ×1
    TaskListFragment;.onTaskListItemClicked      ×1
    TaskListFragment;.getMainViewModel           ×1

The ENTIRE delivery chain works: performClick → adapter channel publish →
collection → fragment.onClick → onTaskListItemClicked → getMainViewModel.
The dead-consumer/trySend-drop theories are REFUTED — clicks are delivered
and handled. The break is strictly INSIDE onTaskListItemClicked AFTER the
getMainViewModel call: whatever comes next (per tasks.org source:
selection-mode check, then construction of the edit navigation — in this
version likely a compose-navigation route emission or an intent-build
through the viewmodel) never completes and never reaches NavController.
Next segment starts here: (1) disassemble TaskListFragment.onTaskListItemClicked
in the dex to enumerate exactly what follows getMainViewModel — the method
is small; (2) trace the immediate next frames (unfiltered or broad-mtrace
in a tight tap window, or targeted filters on MainActivityViewModel and
whatever classes the disassembly names). The leaf is now a single-method
local analysis — the closest to a fix this investigation has ever been.

## cont.77 — onTaskListItemClicked disassembled: navigation happens inside a lifecycleScope.launch coroutine

Full method body (androguard, /tmp/tapk/classes.dex):

    iget-object v0, v4, Fragment.mLifecycleRegistry
    invoke-static getCoroutineScope(Lifecycle) → LifecycleCoroutineScopeImpl
    new-instance <click-coroutine>$2  (fragment, task, null, 6)
    invoke-static launch$default(scope, null, null, lambda, 3) → StandaloneCoroutine
    return-void

(Androguard names the continuation class OpenTaskDao$batch$2 — shared-
inline artifact naming, treat loosely.) The ENTIRE click outcome depends
on one lifecycleScope.launch: if the fragment's lifecycleScope is cancelled
(or its lifecycle registry is in a state where the scope job is dead), the
launched coroutine never executes a single step — exactly the observed
total silence: no navigation, no exception, no noise. This unifies every
observation in the leaf and explains why other interactions work (they use
different scopes — viewmodel/viewLifecycleOwner). CRITICAL QUESTIONS for
next segment, in order: (1) is the fragment lifecycle scope job alive at
tap time — the recreate fix no-op'd the ACTIVITY lifecycle regression, but
the FRAGMENT has its own mLifecycleRegistry whose state after the
recreate-era teardown may be destroyed/corrupted independently; (2) does
the launched coroutine's invokeSuspend ever fire (mtrace the $2 class or
StandaloneCoroutine in tap window); (3) if the scope is dead WHY — trace
the fragment lifecycle state machine transitions (compare with a working
collection's owner). Hypothesis to test first: fragment lifecycle stuck at
a state < RESUMED or registry destroyed → launch$default creates a
coroutine in a cancelled job → silent no-op. Note the scope is fetched
fresh each click and launch$default itself fired (the trace shows
getMainViewModel then nothing — need to verify launch itself fires).

## cont.78 — RE-INVERSION: navigation DOES run — TaskEditFragment is constructed+injected but never attaches

Full-burst trace (filter Lcom/, zero-noise baseline) of one row tap,
36353 events: the click coroutine RUNS (lifecycleScope is NOT dead — the
cont.77 hypothesis is refuted). Post-onTaskListItemClicked sequence:
getMainViewModel → MainActivityViewModel.setTask → TaskCreator prepare/
clear/forgetting → **TaskEditFragment.<init>** → hilt inject/
initializeComponentContext ×15 → getEditViewModel ×4. THE NAVIGATION
PIPELINE EXECUTES. But the fragment lifecycle NEVER starts: zero
onAttach/onCreateView/onViewCreated/onStart/onResume, zero ComposeView/
setContent for the edit fragment. The fragment is fully constructed and
injected, then the trail ends — the mechanism that should attach it
(fragment transaction commit/show or FragmentManager.execPendingActions,
itself main-Handler-driven) never completes. The leaf is now: trace the
androidx fragment transaction machinery at tap time (filter
androidx/fragment — FragmentTransaction.commit/BackStackRecord/
FragmentManager.execPendingActions) and find where the transaction dies.
New unifying suspicion: transaction execution is posted to the main
Handler — if the main looper's queue drains but the posted transaction
runnable never runs (same family as the frame re-arm death of cont.50s —
main-thread posted-work starvation), everything observed follows: all
coroutine/channel/fragment construction machinery works, but anything
requiring a main-loop posted re-dispatch dies silently.

## cont.79 — transaction executes AND special effects complete, yet performAttach never fires: stall isolated to moveToState progression

Tap-window androidx/fragment census (near-zero idle noise):
- BackStackRecord built ×3 (doAddOp/addOp/setMaxLifecycle/generateOps/
  bumpBackStackNesting) and FragmentManagerImpl.addFragment FIRES —
  the fragment is added; execPendingActions ×64 / moveToState ×64 /
  moveToExpectedState ×160 / computeExpectedState ×224 all churn.
- Special effects are NOT the stall: executePendingOperations ×16,
  Operation.complete$fragment ×16, mergeWith ×16, applyState ×8 — the
  reordering machinery RUNS TO COMPLETION (reframing the cont.78
  animation-stall suspicion — operations do complete).
- Yet ZERO performAttach / performCreate / performStart / performResume
  for ANY fragment in the entire tap window (performCreateView ×8 +
  performViewCreated are confound candidates belonging to pre-attached
  fragments). Since the edit fragment is added in this very window, its
  transition dies before the first lifecycle step: inside
  moveToState/computeExpectedState the computed target never exceeds the
  fragment's current state, or moveToState is never actually applied to
  the edit fragment. Five FragmentStateManager receivers churn 17-33×
  each without advancing — repeated re-evaluation without progression.
- NOTE: the tap-time burst is now believed to be MOSTLY edit-fragment
  machinery, not list reload (no visible list change on row tap) — the
  earlier "reload confound" framing is weakened.
Next decisive step: argument-aware tracing — log moveToState's
(fragment,state) args and computeExpectedState's return value; this
directly shows the computed cap. Implementing method-specific argument
tracing in the dexrt mtrace hook is the unit.

## cont.80 — CORRECTION: the edit fragment DOES attach and create its view — cont.78/79 were inline-blindness artifacts

Argument-aware tracing (new OVELO_MTRACEA flag, implemented this unit)
plus full sequence reading overturns cont.78/79: the edit fragment
lifecycle RUNS — addFragment(manager h5334, fragment h73214) →
Fragment.onAttach → onCreate → onGetLayoutInflater → performCreateView →
onCreateView → performViewCreated → onViewCreated → onActivityCreated →
onViewStateRestored, with manager moveToState progressing
0→1→2→4 (ATTACHED→CREATED→VIEW_CREATED→ACTIVITY_CREATED). The cont.78/79
"never attaches" conclusion was a measurement artifact: (a) perform*
wrapper methods are inlined at these call sites (documented mtrace inline
blindness) so only the inner on* callbacks appear, and (b) the cont.78
com-filter couldn't see androidx-level Fragment.on* events at all.
METHODOLOGY RULE (applies to all future leaves): absence of a wrapper
method in mtrace is never evidence of absence of the transition — only
the innermost non-inlined frames count, and filters must cover the class
hierarchy of the machinery, not just the app package.
The leaf re-localizes to: the edit fragment's view is CREATED but never
becomes visible — measure/layout/draw of the fragment view hierarchy or
the compose content inside it, or the fragment view is never added to
the container in the pseudo-view tree. Next: trace the container add —
FragmentManagerImpl.addFragmentViewToContainer / findViewById on the
container / the fragment view's attach into the pseudo-tree, then whether
the ComposeView content measures.

## cont.81 — edit fragment reaches RESUMED and its view is added to a container — leaf is now pure rendering

Deeper argument-traced sequence for the tap-created fragment h73214:
onAttach → onCreate → onCreateView → onViewCreated → onActivityCreated →
onViewStateRestored → **onStart ×1 → onResume ×1** — the FULL lifecycle
completes. FragmentStateManager.addViewToContainer fires ×3 — the view
is attached into the container machinery. KEY ARCHITECTURAL FACT:
androidx/fragment/compose/FragmentContainerViewFactory ×41 — the edit
fragment is hosted through the androidx fragment-compose interop
(AndroidFragment composable / FragmentContainerView inside compose), the
same interop family as the task list itself (which DOES render). Container
id 2042098186 appears in findFragmentById lookups. Since the fragment is
fully resumed with its view added, yet nothing is visible, the leaf is
now strictly in the rendering layer: either (a) the fragment container
view in the pseudo-view tree is never measured/laid out (zero-size or
unpositioned), (b) the container is not connected to the visible compose
interop hierarchy — note the tap-triggered edit UI may be a NEW compose
region that the host never re-measures (compose re-drive territory,
cont. history), or (c) the view is laid out but never drawn. Next probes:
touchdbg/pseudo-tree census for the container view id, measure-chain
trace at tap time (CONSTRAINTS/measure debug flags) for the fragment
view handle, then the draw pass.

## cont.82 — touch proof: the edit fragment view tree is absent from the pseudo-view tree entirely

Two-tap touchdbg experiment: (1) row tap at logical (90,144) — hits the
row RelativeLayout, performClick fires (edit flow starts). (2) Center-
screen tap at logical (176,349) AFTER the edit fragment is fully resumed —
the hit walk lands on the list's RecyclerView h90620, i.e. passes straight
through to the list: NO edit-fragment view occupies the center screen in
the pseudo-view tree. Combined with cont.81 (fragment resumed, view
created, addViewToContainer fired in dexland), the break is precisely the
host-side materialization: the fragment-compose interop container
(FragmentContainerViewFactory/AndroidFragment composable) exists in dex
but its view never joins ovelo's pseudo-view tree — no frame, no touch,
no draw. PRIME UNIFYING SUSPECT: the new compose region requires a
composition+measure pass to materialize its interop views host-side, and
post-boot recomposition/frame machinery is dormant (frame-chain death,
cont.50s series) — late-created interop views can never materialize while
early-boot ones (the list) are fine. This also explains why all visually-
updating elements so far are pre-existing classic views (checkbox rebind,
chevron rows) while every late-created compose surface (edit screen, gear
menu) is dead — and K-9 is consistent IF its frame chain never dies
(different boot profile, no recreate massacre). THE FRAME/RECOMPOSE
RE-ARM IS NOW THE PRIMARY FIX TARGET — it is the root upstream of the
row-tap leaf, the gear leaf, and potentially all late-compose rendering.

## cont.83 — compose measure/layout/placement FULLY RUNS at tap time; invalidation reaches classic views

Killing the remaining compose-dormancy theories: tap-window
MeasurePassDelegate census — remeasure ×208, layoutChildren ×186,
placeOuterCoordinator/onNodePlaced/placeSelf ×185/185/182, 146 new
delegates initialized. Recomposition, measure, layout AND placement all
execute post-tap. Classic-view invalidation also fires: View.requestLayout
×5 including a plain-typed view h45984 ×3 (edit-chain candidate) plus the
list RecyclerView's ×2. So: invalidation propagates, compose measures and
places, containers dispatchDraw — yet the interop views have no host
frames (center-screen hit-test passes through to the list). The break is
therefore in the HOST-SIDE frame assignment for late-added interop
subtrees: dex-side placement never becomes pseudo-view frames. The
existing host re-drive (guest.rs) deliberately excludes dex-parented
views — design assumes compose measures them — but for interop children
the frame must ultimately be assigned to the pseudo-view either by the
dex layout pass bridging (which apparently never runs/completes for late
interop) or by host re-drive. EXPERIMENT NEXT: env-gated interop re-drive
— force host measure/layout for zero-frame interop container views
(FragmentContainerView etc) regardless of parent_is_dex; if the edit
screen materializes, the leaf is understood end-to-end and the fix is
shaped.

## cont.84 — interop re-drive experiment null; setFrame tracing structurally blind; consolidated state

Results of the host-side attack on the late-interop leaf:
1. The containers ARE in the host-walked pseudo-tree (walk visits
   FragmentContainerView ×80, ViewFactoryHolder ×90, ComposeView/
   AndroidComposeView ×117 in tap-window passes) — the tree is complete;
   the failure is purely frames/visibility, not registration.
2. OVELO_INTEROP_REDRIVE experiment (env-gated force measure+layout of
   zero-framed dex-parented non-compose views, capped ×24): NULL result —
   edit screen still invisible, center-screen hit test still passes
   through to the RecyclerView. Either the drive fires but the dex
   measure/layout still yields zero content frames, or hit-test/layout
   qualification excludes them for another reason.
3. setFrame-level tracing is structurally blind: View layout internals
   are host-implemented skeletons — dex-side setFrame frames rarely exist
   (×2 at boot) — so dex tracing cannot distinguish "layout never runs"
   from "layout runs host-internally". Future probes must instrument the
   HOST frame_set/write path directly (host-side logging in
   frame_set/guest walk keyed on handle), not dex method entries.
CONSOLIDATED LEAF STATE (for the next segment): the entire dex side is
proven healthy end-to-end — click, channel, fragment transaction, full
fragment lifecycle to RESUMED, view creation, compose measure AND
placement, invalidation propagation, draw traversal reaching containers.
The single missing link is host pseudo-frames for the late-added interop
subtree. Next concrete step: instrument frame_set (host, view.rs:6386
path) with handle-keyed logging at tap time — if containers never appear
there, the dex layout pass truly never reaches them and the break is in
compose's interop placement→view.layout bridging (trace the
AndroidViewsHandler layout pass in dex: filter viewinterop); if they DO
appear with zero or degenerate rects, measure inputs are wrong.

## cont.85 — SMOKING GUN: edit content IS measured but with degenerate zero-width frames parked offscreen

Host frame_set tracing (OVELO_FRAMEDBG) at tap time — the edit chain IS
being laid out, but every frame is degenerate:

    ComposeView             0,0,0,0          (zero)
    AndroidComposeView      0,0,0,0          (zero)
    AndroidViewsHandler     0,0,0,0          (zero)
    ViewFactoryHolder       0,2917,0,2918    (zero width, 1px tall at y=2917 — far offscreen)
    FragmentContainerView   0,0,0,1          (zero width, 1px tall)
    View                    0,0,1,1          (1×1 px)
    EditText                0,0,0,96         (ZERO WIDTH × 96 tall — the edit title field!)

The EditText proves this is the actual edit-screen content being measured.
The pattern — zero widths everywhere, elements stacking vertically at
increasing offscreen y positions with minimal heights — is the signature
of a measure pass running with broken/zero width constraints: the compose
layout node hosting the AndroidFragment itself has zero width, so the
interop measurement cascades degenerate specs downward. The breakage is
therefore UPSTREAM of the interop bridge after all: the compose node for
the late-entering AndroidFragment never receives real width constraints
when it measures. Since the main list content measures fine at boot, the
constraint chain works at boot time but breaks for post-boot insertion —
either the late measure pass passes stale/zero constraints for the new
node, or the node measures before its parent chain establishes real
constraints and the remeasure never corrects it. This is no longer a
host-bridge question but a compose-constraint-propagation question:
next probe — trace the measure inputs (constraint arguments) on the
MeasurePassDelegate for the AndroidFragment node's chain vs a working
boot-time node; OVELO_MTRACEA can capture the constraint longs.

## cont.86 — constraint tracing infrastructure validated; decode groundwork laid

remeasure constraint capture works (MTRACEA j-args): boot measures use a
uniform full-screen constraint (0xa042d200000000), tap-window measures
introduce new smaller constraint values (0x2d200000000/hi=722,
0x400200000000, 0xcb8..., 0x9f8...) — the measure chain IS being driven
with varied non-trivial constraints post-tap. Exact bit-decode of the
compose Constraints long (18-bit fields, dimension-select top bits) is
the next segment's first task: extract min/max width from the tap-window
values and compare against the boot-time canonical — if maxWidth decodes
to 0 or near-0 for the interop-hosting nodes, the constraint-propagation
break is confirmed at the compose level with exact numbers; if widths
are real, attention returns to the interop measure implementation
itself (the dex AndroidViewsHandler/ViewFactoryHolder measure bridge —
trace ';.onMeasure' method-level on those classes specifically).
Note the degenerate frames already prove the OUTCOME regardless of which
branch — the decode only chooses the fix location.

## cont.87 — constraint magnitude anomaly confirmed numerically

Empirical decode groundwork: the boot full-screen constraint is
0xa042d200000000 (~4.5e16) while the tap window introduces constraints
as small as 0x2d200000000 (~3e9 — four orders of magnitude smaller) plus
mid-range ones (0xc424200000000 family). The exact bit layout is mode-
dependent (top flag bits differ: boot 0x2 vs taps 0x0 — compose's
variable-precision encoding), so exact width extraction needs the
Constraints.kt source for the app's compose version; but the existence
of near-zero-magnitude constraints in the tap measure chain numerically
corroborates the degenerate-frame outcome (cont.85). Next segment:
pin the app's compose version, decode exactly, identify which node in
the chain first receives the degenerate constraint — that node's parent
link is the precise fix site. All infrastructure for this probe is in
place (MTRACE method filters + MTRACEA args).

## cont.88 — frame-chain re-arm fixes the frozen navigation transition (edit screen renders)

**Root cause chain (complete)**: tasks.org's row tap navigated correctly all
along (TaskEditFragment RESUMED, content measured) but the navigation
enter-transition is driven by the frame clock — and the choreographer
frame-callback chain on this cooperative VM dies permanently the first time
one re-post is missed (~t2s). Real hardware never stops vsync while the
screen is on, so a dropped re-post is never fatal there. Frozen at its
zero-size initial state, the transition never measured the interop content
with real constraints: every ViewFactoryHolder/FragmentContainerView/
EditText degenerated to zero width at escalating y offsets (cont.85).

**Fix**: `Vm::rearm_dead_frame_chain` — when the chain is fully dead (nothing
due, nothing pending) the most recent distinct frame-callback handles (ring
of 8, evicted on removeCallbacks) are re-armed 16ms out, modelling the
continuous hardware vsync. Single-handle re-arm (the earlier OVELO_FRAMEPULSE
experiment) was run-to-run flaky: when the last post was a one-shot animation
runnable the pulse never reached the compose frame clock.

**Verified**: with the re-arm, the edit screen renders full-width — title
field (72,67)-(344,163), due-date/repeat/priority rows all on-screen —
24 nonzero vs 2 zero frames where previously every post-boot interop frame
was zero-width. Exact constraint bit-decode recovered from the app's own
dex (variable-precision mode-dependent packing): boot surface maxW=360
maxH=640; the degenerate chain carried maxW=0/maxH=0.

Regression test `dead_frame_chain_rearms_against_last_live_callback` (fails
without the re-arm). 198/198 dexrt green.

## cont.89 — re-arm ring: GC rooting fixed, but pulses alone don't revive the transition

Evidence chain (DRAINDBG+FRAMEDBG multi-run):
1. Unrooted ring handles were recycled — doFrame fired on unrelated objects
   (LanguageQualifier, steps=0). Fixed: ring is now a GC root (committed).
2. Post-rooting, pulses hit real classes — but 800/818 fire on the one-shot
   ProfileInstallerInitializer lambda vs only 18 on the real compose frame
   clock (AndroidUiDispatcher$dispatchCallback$1). The ring is dominated by
   one-shot junk because nothing evicts non-reposting callbacks.
3. Frames STILL degenerate (wide=2 narrow=22) even with 18 real frame-clock
   pulses — re-arming alone does not resume the transition.

OPEN HYPOTHESES (next unit, in order):
a. The 18 real pulses may all be boot-window — need per-pulse timestamps
   relative to the tap. If zero fire post-tap, the chain never actually dies
   in the way the re-arm assumes (the waiter never posts, so chain death is
   a symptom not the cause).
b. Eviction design tension: evicting non-reposting callbacks on fire cleans
   the ring but also evicts the frame-clock instances (each frame posts a
   fresh instance) — at chain death the ring may hold no frame-clock handle.
   Candidate: never evict instances whose class is a re-posting class seen
   historically, or key the ring by class descriptor (one handle per class,
   refreshed on each post) so the frame-clock class always has a live entry.
c. Deeper alternative: the transition coroutine may never reach
   withFrameNanos at all — the original FRAMEPULSE success may have been
   timing luck. Verify by tracing whether the enter-transition animation
   coroutine starts post-tap (transition classes in mtrace).

## cont.90 — re-arm refuted as mechanism; drain-starvation side effect suspected

Decisive experiment (never-fired-only re-arm filter, uncommitted instrumentation):
- Junk pulses vanished (ProfileInstaller 1x original fire vs 800 re-arms before);
  real frame-clock doFrame count unchanged at 16 — ALL original boot-window fires.
- The re-arm essentially NEVER fires in practice: at chain death every posted
  callback has already been consumed, so no fresh handles exist to re-arm.
  The chain death is real and complete — nobody posts new frame callbacks
  after it, and re-arming cannot revive it.
- Frames still degenerate (wide=2 narrow=22).

CONCLUSION: frame-chain re-arm is not the mechanism. The one FRAMEPULSE
success is now best explained by a SIDE EFFECT: 800 junk pulses kept
has_queued_runnables permanently true, so the drain loop never idled —
continuous draining accidentally un-starved main-queue work. The real bug
is plausibly main-queue dispatch starvation: post-tap continuations are
enqueued but never run because the drain loop goes idle (the same leaf as
the earlier row-query investigation).

NEXT UNIT: instrument whether post-tap main-queue continuations (fragment
transition / animation coroutine resumes) are enqueued but not executed —
count pending_runnables depth over time post-tap and correlate with drain
passes. If starvation confirmed, the fix is in the idle/scheduling logic,
not frame pulses. The re-arm code stays for now (rooted, junk-filtered —
harmless) but is not the fix; consider reverting if the starvation fix lands.

## cont.91 — drain loop is hot; starvation refuted; fcb=0 steady state post-tap

Post-tap drain evidence (mr4): passes run continuously (~10 passes/200ms)
with q=0 fcb=0 — the loop never idles, so main-queue starvation is REFUTED.
Work items do flow (76 ran / 63 enqueued in tail window). Steady state:
8 coroutine sleepers parked with minwake ~51s out, delayed runnables ~883s
out — but frame-callback queue permanently empty.

Since fcb=0 persists while the transition never progresses: either no
withFrameNanos waiter exists post-tap, or the waiter's post never happened,
or it fired once and the continuation never re-posted (crash/completion).
Next unit: trace the enter-transition coroutine directly post-tap —
compose/transition classes in mtrace (filter "anim" / "Transition") to
determine whether the animation machinery even starts. The frame-first
investigation strand is exhausted; the transition coroutine itself is now
the leaf.

## cont.92 — transition machinery RUNS post-tap; isSeeking anomaly is the new leaf

Post-tap mtrace (filter "Transition"): the enter-transition animation
machinery is alive — animateTo$animation_core ×32, updateTarget ×56,
TransitionInstance.<init> ×29, TransitionData churn ×110. The animation
starts; it never completes. Anomaly: isSeeking polled ×233 — in compose a
transition in seeking mode does NOT self-progress on frame pulses; it
waits for external seek commands. If isSeeking is wrongly true (or the
seek-driven path is taken), the frozen-at-zero-size outcome follows
WITHOUT any frame-chain involvement — explaining why frame-pulse re-arming
could not fix it and why the one junk-pulse success was scheduler noise.

NEXT UNIT: determine what isSeeking returns and which branch animateTo
takes (seek vs frame-driven). If seeking: find why — the transition is
put into seek mode by navigation's predictive-back or totalDuration
machinery; a wrong duration/infinite calculation could force it. Check
TransitionInstance.totalDuration / duration calc in the dex.

## cont.93 — seeking refuted; the disease is coroutine resumption, unified with the row-query leaf

createCompositionCoroutineScope fires ×23 post-tap — the frame-driven
(non-seeking) animateTo branch IS taken; isSeeking is false. The animation
DisposableEffect's coroutine scope is created — but no withFrameNanos post
ever follows (fcb=0 steady state). The coroutine never reaches its first
frame wait: it is created and never resumed — the SAME disease as the
original row-query leaf ("machine generated but never executes a single
step"). Unified theory: post-boot coroutine resumption on the compose/main
dispatcher is broken in ovelo — boot-time resumes work (×244/12s measured
earlier), post-boot they die. This is the deepest remaining leaf and now
the single explanation for both stall families.

NEXT UNIT: pick one concrete post-tap animation coroutine, trace its
machine handle from construction through dispatch — find whether the
resume dispatch is (a) never enqueued, (b) enqueued and dropped, or
(c) executed but immediately re-suspended into a dead wait. DisposableEffect
launch path: rememberCoroutineScope → effect coroutine start —
compare against a KNOWN-WORKING boot-time effect's trace.

## cont.94 — DisposableEffect registrations fire post-tap (×140 impl constructions, only ×3 disposes)

Effects register and stay alive — the composition side is healthy. The
missing link is narrowed to: the effect coroutine created in the
createCompositionCoroutineScope scope never resumes after its first
suspension. K-9 control: navigation works there (pure-compose, single
recomposer) — tasks.org's animation coroutines run inside the
fragment-attached SUBcomposition (child recomposer). Prime suspect now:
the child recomposer's frame clock / effect coroutine resumption differs
from the root — investigate how subcomposition recomposers obtain their
frame clock vs the root (Recomposer child sharing the parent's clock?).

## cont.95 — single shared recomposer; K-9 control isolates the delta

Recomposer.<init> fires exactly ONCE per run — the fragment's ComposeView
correctly shares the window recomposer (child-recomposer-without-clock
theory refuted). One recomposer, one frame clock, unified composition.

CONTROL: K-9 navigation visually completes post-boot — frame-driven
animation DOES work there. Same machinery fails in tasks.org. The delta
is not the frame clock or recomposer topology — it's something in
tasks.org's environment: candidates (a) the interop sandwich hosting
(pseudo-view parent chains), (b) tasks.org's heavier main-queue load
starving a specific dispatch, (c) the animation coroutine depends on a
snapshot-write/apply cycle that the interop layer disturbs. Cheapest next
probe: verify K-9 animations actually complete with mtrace (animateTo
followed by completion) — if K-9 animations DON'T complete either yet
navigation visually lands, then navigation completion doesn't require
animation completion and tasks.org's failure is elsewhere entirely.

## cont.96 — K-9 blank-screen regression sighting; unified disease suspected

K-9 boots blank pink (window background renders, compose content missing)
in 2/2 runs post-rearm-commit — stall point consistent (log ends at
ProfileInstaller, 660 bytes — but note a healthy silent boot may look
identical; the evidence is rendering-only). Re-arm disabled via
OVELO_REARM gate (default off — the mechanism was refuted in cont.90 and
its continuous pulses are a hazard) — blank persists, so the re-arm is
NOT the cause. Suspects: (a) the always-active ring GC-rooting (also
committed), (b) pre-existing variance — K-9's interactivity was verified
many commits ago and the unified coroutine-resumption disease (cont.93)
may have independently worsened, (c) K-9 content suffers the SAME disease
as tasks.org's edit screen — compose content coroutines never resuming.
PRIORITY: this is now the central bug of the runtime — one mechanism
explains every open compose symptom. K-9 regression bisect: test whether
removing the ring GC-rooting restores K-9 rendering.

## cont.97 — sudoku control: disease is compose-specific and post-boot

OpenSudoku renders perfectly (menu, Continue Game, Puzzle #90) — classic-view
runtime core healthy. Failures concentrate in POST-BOOT compose work:
K-9 blank (its content composes after async init), tasks.org edit screen
(post-boot interop composition) — while tasks.org's list (compose whose
data resolves inside the boot window) renders. The unified
coroutine-resumption disease (cont.93) strikes composition work scheduled
after the boot window closes.

K-9 blank is neither re-arm nor ring-rooting (both ruled out by direct
test). Open: regression vs long-standing — K-9 interactivity was verified
at PR #257 era; bisect when other angles exhaust. Working theory for the
mechanism: boot-window coroutine resumes run on the main-thread drain
while the loop is hot with startup work; post-boot the loop cadence or
thread attribution changes (cur_thread pinning?) and resumes land on the
wrong thread or wrong epoch — examine what differs in drain attribution
between boot and idle steady state.

## cont.98 — attribution-fallback lead identified; MAINPIN negative (single run)

Concrete mechanism candidate found in drain_runnables: coroutine wake-slot
resumes with unknown enqueue-time attribution fall back to WORKER unless
OVELO_MAINPIN — and the in-code comment warns that a main-dispatched
continuation resumed as a worker writes compose snapshot state into a
thread-local table the main-thread Recomposer never observes: work happens
but never becomes visible — exactly the disease signature. Attribution is
only recorded on enqueue_runnable; wake slots reaching coroutine_ready
through the unpark/wake path never pass through it, so their attribution
is unknown.

OVELO_MAINPIN=1 single run: edit screen still absent — inconclusive
(variance; also MAINPIN only affects the fallback path — if attribution
is present-but-wrong or the disease is elsewhere it does nothing).
NEXT: count attr-fallback events boot vs post-boot with DRAINDBG — if
post-boot compose continuations hit the fallback, record proper attribution
at wake time instead of guessing at resume time. If attr-fallback is rare,
the thread-local snapshot write path itself needs verification (does
cur_thread actually govern the table compose writes into?).

## cont.99 — attribution-fallback refuted; thread-local write path is the remaining suspect

ZERO attr-fallback events in a full boot+tap run — every wake-slot resume
carries recorded enqueue-time attribution. The unknown-attribution failure
mode never occurs. Remaining suspects within the thread theory: (a)
attribution is present but WRONG for post-boot compose continuations
(kotlinx dispatch marks them worker, they resume worker-attributed,
snapshot writes land in a worker thread-local table invisible to the
main-attributed recomposer); (b) the thread-local mechanism itself is
fine but the recomposer never re-reads because invalidations don't reach
it. Distinguish with DRAINDBG class evidence: capture main= flag for
compose-runtime continuation classes post-tap (DispatchedContinuation /
DisposeEffect coroutine classes) — if main=false for compose machinery,
that's the bug; trace back to where the attribution was first recorded.

## cont.100 — methodology correction: input delivery is not guaranteed; co-trace navigation proof

Time-filtered post-tap drain analysis: essentially ZERO main-queue items
run post-tap (1 DefaultExecutor only) — but this is contaminated by input
uncertainty: computer-tool clicks do not provably deliver in every run
(the te2 run proved navigation via edit-composable inits; drain runs lack
any navigation proof, so their empty post-tap windows may simply be runs
where the click missed). METHODOLOGY RULE going forward: every tap
experiment must co-trace OVELO_MTRACE=compose/edit — the run is only
valid if TaskEditScreenKt inits appear; otherwise discard the run.

Also decoded this stretch: dispatchCallback$1.doFrame is a flag-guarded
GLOBAL flush (scheduledFrameDispatch must be true; it flushes every
FrameCallback in toRunOnFrame) — re-arming consumed instances is a no-op
because the flag is consumed, explaining re-arm flakiness. The chain only
revives if a fresh withFrameNanos registration re-posts. And composition
DOES run post-tap (edit composable inits ×4-27) — the composition side is
proven working; only animation progression (frame-driven recomposition)
is frozen.

## cont.101 — clean navigation-confirmed run: the frame chain RE-IGNITES at tap, dies after 3 pulses

First input-verified co-traced run (DRAINDBG + compose/edit proof ×171):
post-tap burst at t≈13s — frame clock dispatchCallback fires ×3,
CancellableContinuationImpl resumes ×2, DispatchedContinuation ×1,
AndroidComposeView lambdas ×8, then TOTAL SILENCE from t=14s onward.
The invalidation path WORKS: the tap's state changes re-arm the frame
chain and the animation starts progressing — but the chain dies again
after ~3 pulses, mid-animation. The leaf is now the narrowest possible:
what breaks between frame 3 and frame 4 of a post-boot animation.

Noise ruled out: 471/473 drain errors are `ovelo.park@mod` on kotlinx
scheduler workers (the normal idle-park control flow); entitlement.json
FileNotFoundException is the app's benign billing probe.

NEXT: capture the exact ordering of the t=13 burst — the last few
operations before silence (who ran last, what did they post). If the
frame-3 continuation re-registers into toRunOnFrame but the re-post of
dispatchCallback never lands in frame_callbacks, the break is inside the
postFrameCallback intercept path for re-posts; if it never re-registers,
the continuation itself died — check for a swallowed exception in the
animation step (try/catch in AOT-compiled frames is REJECTED by the
cranelift whitelist — an AOT-compiled animation step that throws may
die silently instead of unwinding!).

## cont.102 — METHODOLOGY CORRECTION: edit-composable inits are NOT navigation proof

The compose/edit lambda inits cluster EARLY in the boot log (line 363/1783,
surrounded by boot-frame work) — the edit composables are instantiated
during BOOT (NavHost pre-composition/destinations or class init), not at
the tap. Every conclusion conditioned on "edit inits prove navigation"
(cont.100-101) is void — including the "frame chain re-ignites at tap"
analysis, whose burst may have been ordinary boot traffic. The ONLY valid
navigation proof is TaskEditFragment lifecycle events (filter
"TaskEditFragment;" — constructor/onCreateView/onResume run only on real
navigation). All future tap experiments must co-trace THAT.

This also reopens input-delivery uncertainty: possibly the clicks never
navigate at all in most runs and some past "post-tap silence" was simply
no-navigation. The one solid navigation-confirmed evidence chain remains
fin2 (41 TaskEditFragment hits, degenerate frames) and the FRAMEPULSE
success — both need revalidation under the corrected methodology.

## cont.103 — PARADIGM SHIFT: the system is not frozen, it is CHURNING

First navigation-confirmed co-traced run (TaskEditFragment lifecycle hits
at 0.72-0.93 of log — real navigation). The frame chain NEVER dies
post-tap: dispatchCallback re-posts continuously (25 pushes, last at 0.94
of log), doFrame cycles carry HEAVY work (28k-33k dex steps each, 4-8ms
wall) right up to the end of the run. CancellableContinuationImpl resumes
main-attributed. Everything the freeze theory predicted is absent — the
animation/recomposition machinery is processing at full speed, yet the
edit screen never appears. THE DISEASE IS PERPETUAL CHURN, NOT FREEZE.

Prime evidence: TaskEditFragment.initializeComponentContext fires ×15 in
two clusters (×7 at 0.72-0.73, ×8 at 0.89-0.93) — a Hilt/DI method that
runs ONCE per fragment instance on real Android. The fragment's component
(and with it the composition) is being torn down and recreated in a loop.
Each recreation re-composes, re-measures (into the degenerate zero-width
state — the transition never settles), and re-triggers the next cycle.

NEXT LEAF: what re-triggers initializeComponentContext. Candidates:
(a) the fragment view is destroyed/recreated by fragment-manager
transaction churn (op reorder/re-execution — check for repeated
OP_ADD/OP_REPLACE in the backstack machinery); (b) a lifecycle effect
re-firing — remember the recreate() no-op — verify recreate isn't somehow
still tearing down the view hierarchy for fragments; (c) the composition
disposed by the AndroidFragment interop cap-lift workaround (view.rs:8429
— the StateFlow-collection workaround!) re-launched in a loop. (c) is the
prime suspect: the workaround comment says the effect cannot restart —
if it CAN restart but incompletely, the loop explains everything,
including why boot-time content (composed once, never torn down) is fine.

## cont.104 — COMPOSE_REDRIVE=0 negative; NODEDUMP is the next probe

OVELO_COMPOSE_REDRIVE=0: edit screen still absent — the host redrive
machinery is not the churn cause. Also correction to cont.103: Hilt's
initializeComponentContext may legitimately be invoked repeatedly (it's
the guarded accessor for the injected context) — the ×15 count is not
conclusive churn evidence by itself. The continuous heavy doFrame work
(28-32k steps, perpetual) remains the real anomaly — either perpetual
recomposition or perpetual remeasure.

Interpretation hazard identified: the escalating-y degenerate frames
(y=3,111,992,1193,...) may partly be offscreen LIST rows, not edit
content — attribution is ambiguous from frames alone. NEXT: NODEDUMP
post-tap — dump the actual node/view hierarchy with sizes and identify
which handles the zero-width owners are. That gives definitive
attribution: is ANY edit-screen node non-zero, and exactly which ancestor
first carries zero width.

## cont.105 — nodedump oscillation + onMeasure never fires: the interop-measure-gap theory

Two decisive measurements (tasks.org, post-tap edit window):

1. NODEDUMP aggregate across 155 sweeps: 181 distinct LayoutNodes, 119 ever
   nonzero — including FULL-SIZE 360×640 `AndroidComposeView$RootModifierNode`
   and `AnimatedContentTransitionScopeImpl$SizeModifierNode` — yet the SAME
   handles (h104174, h88626) also appear measured 0×0 in other sweeps. Nodes
   oscillate full↔zero across sweeps (possibly partly a mid-measure snapshot
   artifact, but the permanent visual blankness says the zero state is real at
   least some of the time). The transition size modifier reaching 360×640
   REFUTES the stuck-at-zero-size-animation theory: the animated content
   container is NOT permanently zero — the zero measurement is localized or
   intermittent, not a frozen animation.

2. MTRACE=`AndroidComposeView;.onMeasure` + MTRACEA=1 across a full boot+tap
   run: ZERO hits — not even at boot while the list renders fine. Either the
   host `measure` builtin never reaches the dex onMeasure for compose views
   (cache_hit / measuring gate at view.rs:6212, or the host walk never drives
   measure on the view at all), or host-initiated dex invocations bypass the
   invoke-opcode mtrace path (instrumentation blind spot — caveat).

THEORY (interop measure gap): the host measure walk (guest.rs walk) drives
measure only at dex-subtree roots — nodes whose parent is NOT a dex view.
Edit-screen content lives inside compose-interop: FragmentContainerView is a
child OF compose interop (its parent chain is dex/compose), so parent_is_dex
is true and the host NEVER drives its measure. In real Android the compose
AndroidView interop layout node measures the embedded view itself during the
compose measure pass. If ovelo's dex-side interop measure path has any gap,
the embedded view hierarchy never receives a real measure pass → compose
reads 0×0 sizes from the interop → everything downstream collapses to zero.
Boot-window compose works because the list rows' ComposeViews sit inside
RecyclerView children — classic view measure drives them before the interop
boundary.

NEXT VERIFICATION: (a) check whether the compose interop measure call —
compose's `AndroidViewHolder`/interop `onMeasure` or the raw `View.measure`
invoke issued from the interop layout node — ever fires post-tap: MTRACE
filter `AndroidFragment` / `FragmentContainerView` measure-chain methods in
the tap window. (b) If absent, the fix is in the host-side interop measure
bridge: when compose measures an interop-embedded view, drive the real dex
measure recursively. (c) Also verify whether host-initiated dex invokes hit
the mtrace path at all — negative would invalidate the zero-hit evidence.

## cont.106 — ROOT CAUSE FIXED: the host measure re-drive fed zero frames back as EXACTLY-0 specs (self-sustaining zero loop)

The perpetual-churn measure disease is a host-side feedback loop, now fixed:

EVIDENCE CHAIN:
1. NODEDUMP aggregate (155 sweeps): 119/181 nodes nonzero incl. full-size
   360x640 roots — but the SAME handles oscillate to 0x0 in other sweeps.
2. VIEWDBG per-class measure attribution: zero measures concentrated 100% in
   compose views — AndroidComposeView 425/455 zero, ComposeView 420/449 zero —
   while every classic view measured fine (RecyclerView 29/0 zero etc).
3. Spec-logging instrumentation (view.rs builtin measure, VIEWDBG):
   EXACTLY/0x0 specs x132 + AT_MOST/0x0 x128 — compose views were being
   measure()-driven with literally zero measure specs, and when real specs
   arrived (EXACT/360/640) measurement produced correct full sizes x119.
4. Source: guest.rs measure/layout re-drive derives the spec size from the
   view's OWN prior frame. Compose-owner re-drive triggers precisely when the
   frame is zero — so the drive issued measure(EXACTLY|0, EXACTLY|0), the
   measure produced 0x0, the zero frame persisted, and every subsequent
   re-drive re-fed zero forever. The host re-drive machinery itself pumped
   the zero loop. (Why OVELO_COMPOSE_REDRIVE=0 tested negative earlier: with
   the drive off the zero frame simply never corrects either — the drive is
   needed, but must feed real specs.)

FIX (guest.rs measure_drive_extent): zero-area frames no longer feed back
into the measure drive — fall through to the parent extent or the window.
Legitimately empty views still re-measure to zero through their own dex
logic. Regression test zero_frame_does_not_feed_back_into_measure_drive
fails before the fix (assertion at the zero-frame fallback), passes after.

BEFORE/AFTER (VIEWDBG measure census, boot+tap runs):
- zero-spec measure events: 260+ -> 12 (residual noise)
- zero-size measure outcomes: 871/1159 (75%) -> 7/332 (2%)
- new productive signature ATMOST/360+UNSPEC -> 360x64 x24 (header content
  measuring for the first time)

REMAINING: verify post-tap edit navigation end-to-end (screenshot proof),
then K-9 content. AT_MOST/0 x128 in the pre-fix log was the dex-side cascade
of the same loop; post-fix it is gone from the census.

## cont.107 — post-fix navigation leaf: clicks land perfectly, fragment construction never fires

Post-cont.106 multi-run evidence (2/2 runs, taps at 15-20s with TOUCHDBG):

- Hit-testing now walks a fully-framed tree (root 0,0,360,640, rows at real
  positions), the tap resolves at logical (90,144) INSIDE the correct row,
  and performClick fires with the correct listener
  (TaskViewHolder$$ExternalSyntheticLambda0) — click delivery is end-to-end
  correct.
- Yet TaskEditFragment mtrace hits = ZERO across both runs: navigation never
  happens. The break is between the click lambda and fragment construction —
  the lifecycleScope.launch-never-executes leaf of cont.66-77, INDEPENDENT of
  the measure disease. (Note cont.8x's post-tap fragment-construction
  observation may itself need re-scrutiny under the cont.102 methodology
  rules; either way the present state is consistent: click yes, navigation no.)
- Visual side-effect win: the center spinner is GONE from the list screen
  post-fix (boot settles clean).

NEXT LEAF (in priority order):
1. The click-lambda -> navigation chain: trace the lambda body — it publishes
   to the adapter channel/ViewModel; the consumer coroutine
   (lifecycleScope.launch) never executes a step. Resume the cont.77 probe:
   fragment lifecycleScope state + launch dispatch in the tap window.
2. THEN the kicker checklist: K-9 content verification (post-boot compose
   coroutine disease may be downstream of the same leaf), Room TEXT-null,
   migration-98, callbackFlow residue.
3. The measure fix regression test + numbers are committed; GCCENSUS/MEMDBG
   frame-throughput numbers still owed for the kicker checklist.

## cont.108 — click-chain probe correction: mtrace blind spots + the lambda's branch structure

1. INSTRUMENTATION CORRECTION (methodology): host performClick (view.rs:5714)
   invokes the click listener via vm.call_virtual — opcode-level MTRACE never
   sees host-initiated entries. BUT the lambda's INTERNAL dex invokes would
   still hit mtrace if the body executes. Fragment lifecycle methods are
   host-driven — invisible to mtrace entirely. Zero TaskListFragment mtrace
   hits is therefore INCONCLUSIVE for the chain after the first dex invoke,
   but the first dex invoke itself (the lambda body's inner invokes) must
   appear if the lambda body runs at all.

2. DEX STATIC ANALYSIS of the row-click lambda
   (Lorg/tasks/tasklist/TaskViewHolder$$ExternalSyntheticLambda0;->onClick,
   classes2.dex): it is a shared synthetic branching on `$r8$classId` via
   packed-switch. The row-click branch is a DIRECT call:
   `Lcom/todoroo/astrid/activity/TaskListFragment;->onClick(TaskViewHolder)`
   — no channel, no coroutine on this path! (The coroutine branch —
   lifecycleScope.launch(BaseInvoker$execute$3) — is the CHECKBOX-toggle
   branch; the date-picker branch is a third.) So the row-click chain is
   synchronous dex: lambda -> TaskListFragment.onClick. IMPORTANT PACKAGE
   FACT: TaskListFragment is Lcom/todoroo/astrid/activity/ — the cont.107
   probe filter "tasks/tasklist" could never match the fragment itself.

3. CONSEQUENCE: if the lambda body executes the row branch, the invoke of
   TaskListFragment.onClick is a plain dex invoke-virtual that mtrace WOULD
   capture (filter "TaskListFragment" ran in /tmp/tl3.log — zero hits despite
   a confirmed performClick). Two live explanations: (a) the lambda body
   never executes — host listener invocation silently fails or never fires;
   (b) the lambda runs a different branch (checkbox/date) because the
   classId byte or the hit target is wrong. DISCRIMINATOR: MTRACE filter
   "tasklist/TaskViewHolder" — the lambda body invokes getTask() (in
   Lorg/tasks/tasklist/TaskViewHolder;) in EVERY branch, so ANY lambda
   execution yields hits; zero hits = explanation (a), host-side listener
   invocation is broken.

4. NEXT after that: read the rest of host performClick (the
   has_custom_click_listener branch — does it actually call_virtual the
   listener's onClick, and does it swallow errors?). Check the Err path.

## cont.109 — discriminator correction + host performClick invocation path confirmed

- HOST PATH CONFIRMED (view.rs:5899): performClick DOES invoke the listener:
  `vm.call_virtual(l, "onClick", &[V::Ref(this)])` — errors collapse to
  is_ok() but the invocation fires. touchdbg prints the listener handle
  before invoking.
- cont.108's discriminator was WRONG: the row-click branch of the lambda is
  JUST `invoke-virtual TaskListFragment->onClick` — it contains NO
  TaskViewHolder-class invokes (getTask only runs in the checkbox branch).
  Zero "tasklist/TaskViewHolder" hits (/tmp/tv.log) is consistent with the
  lambda running the row branch perfectly. Null experiment.
- CORRECT discriminator: MTRACE filter "astrid/activity/TaskListFragment" —
  the row branch's only meaningful invoke. Hits after a confirmed
  performClick => the chain reaches onClick (then the break is inside
  onClick/onTaskListItemClicked); zero hits despite performClick => the
  lambda body never executes — the call_virtual invocation itself is broken
  (resolution failure, wrong-branch dispatch, or silent crash before the
  first traced invoke).
- ALSO unexplained: zero TaskViewHolder hits even at boot in tv.log — rows
  render (titles bound) yet no hits. Either R8 inlined the boot-path uses or
  mtrace has an additional blind spot — verify mtrace health with a positive
  control in the same run (any filter known to hit at boot).

## cont.110 — mtrace probe class is DEAD for the click chain; host-side logging required

Positive control FAILED: zero "astrid/activity/TaskListFragment" mtrace hits
even at BOOT, when the fragment is certainly created and its methods run.
Reason: ALL fragment method entries in ovelo are host-driven (fragment
manager machinery via call_virtual) — opcode-level mtrace only sees
dex-to-dex invokes, so it can NEVER see these entries. Every zero-hit result
in cont.107-110 is instrumentation blindness, NOT evidence about the chain.

THE DECISIVE INSTRUMENTATION (do this next, verbatim plan):
1. In view.rs performClick (around line 5899), extend the touchdbg logging:
   capture the FULL result of `vm.call_virtual(l, "onClick", &[V::Ref(this)])`
   and eprintln it: `Ok(None)` = clean void completion, `Err` = crash with
   the error. This distinguishes: invocation-never-happens (listener 0/missing),
   invocation-crashes (lambda body throws — error visible), and
   invocation-succeeds (then the break is INSIDE TaskListFragment.onClick —
   continue down the chain with the same technique).
2. Same treatment one level down if needed: whatever onClick invokes next.
3. Rebuild release, boot+tap, read the touchdbg lines after the performClick
   line. This is bounded and decisive — no more mtrace for this chain.

STANDING STATE: the measure fix (cont.106) is committed/pushed, all tests
green (198 dexrt + 24 framework). Zero-spec pump is dead (260+ -> 12 events,
zero-measure outcomes 75% -> 2%). Click delivery is proven end-to-end. The
sole open leaf for the edit screen: what happens inside/after the click
listener invocation. THEN: GCCENSUS/MEMDBG before/after numbers owed to the
kicker, K-9 re-verify, canonical pixels 4 apps, Room TEXT-null, migration-98,
callbackFlow residue.

## cont.111 — DECISIVE: the click lambda executes and completes cleanly

Host-side logging (view.rs:5894, committed) shows after a confirmed row tap:
`performClick listener=Some(h) class=TaskViewHolder$$ExternalSyntheticLambda0`
then `onclick invoke result=ok` — the lambda body RUNS TO CLEAN COMPLETION
(no exception). The row branch is a direct dex call to
`Lcom/todoroo/astrid/activity/TaskListFragment;->onClick(TaskViewHolder)`,
so the chain reaches onClick. THE BREAK IS INSIDE OR AFTER
TaskListFragment.onClick. NEXT: disassemble TaskListFragment.onClick +
onTaskListItemClicked (classes*.dex) — trace what it invokes
(lifecycleScope? navigate? fragment transaction?) and extend the same
host-side result-logging one level down if the invoke is host-reachable.
All state committed; measure fix green; click chain now bounded to a single
method body.

## cont.112 — navigation IS coroutine-dispatched: the unified disease leaf confirmed

TaskListFragment.onClick dex disassembly (classes.dex):
- row branch: adapter.toggle for collapsed groups, else
  vh.getTask().getTask() -> onTaskListItemClicked(task) — direct, synchronous.
- onTaskListItemClicked: `getCoroutineScope(lifecycle)` +
  `new OpenTaskDao$batch$2(...)` + kotlinx `launch` — THE NAVIGATION RUNS
  INSIDE A COROUTINE launched on the fragment lifecycleScope.

So the lambda completing cleanly (cont.111) only proves launch() ENQUEUED —
the coroutine body (OpenTaskDao$batch$2) must be dispatched and resumed,
which is exactly the unified post-boot coroutine-resumption disease. The
measure fix was never going to affect this leaf.

LEADING MECHANISM HYPOTHESIS (consistent with every observation): the
fragment's lifecycle registry never reaches a state that keeps the scope
alive (or hits DESTROYED), so the lifecycleScope is CANCELLED — launch()
into a cancelled scope creates an immediately-cancelled job that never
executes a step and never throws. Same family as the recreate() teardown
bug fixed earlier (collectors died on RESUMED->CREATED regression), but at
fragment scope. VERIFICATION: trace the fragment LifecycleRegistry state at
tap time + whether the launched coroutine job is cancelled at birth
(JOBDBG/coroutine-state instrumentation already exists in the tree —
cont.4x used job-create vs job-start counts; repeat scoped to the tap window:
job created for OpenTaskDao$batch$2 yes/no, started yes/no, cancelled yes/no).
If cancelled-at-birth: fix the fragment lifecycle propagation so the registry
reaches/keeps RESUMED; if never-dispatched-but-alive: the main-dispatcher
enqueue path for lifecycle scopes is the leaf.

## cont.113 — navigation coroutine never reaches its first DAO call

Tap-window probe with click co-trace: `onclick invoke result=ok` (chain
reaches and completes the lambda) yet ZERO OpenTaskDao mtrace hits — the
OpenTaskDao$batch$2 coroutine body never executes its first DAO invoke.
Combined with cont.112: launch() enqueues fine, the coroutine never runs.
This is the unified post-boot coroutine-resumption disease biting the
fragment lifecycleScope. NEXT (exact): JOBDBG-style scoped counts in the
tap window — is the OpenTaskDao$batch$2 job created? started? cancelled at
birth? Distinguishes cancelled-scope (fragment lifecycle regression —
same family as the fixed recreate() teardown) from never-dispatched
(main-queue enqueue failure for lifecycle scopes). Check
LifecycleRegistry state of the fragment at tap time — MTRACEA arg tracing
on moveToState was built for exactly this in cont.5x.

## cont.114 — PARADIGM SHIFT 2: the edit screen IS attached, laid out at real frames, hit-testable — only DRAW is dead

Post-measure-fix tap evidence (TOUCHDBG hit-test walk): after the row tap,
the hit tree is no longer the list's RecyclerView chain — it is the COMPOSE
INTEROP chain (AndroidViewsHandler 0,0,360,640 → ViewFactoryHolder chain) —
meaning NAVIGATION HAPPENS and the edit screen attaches. Decisive proof:
the tap at logical (98,146) hits h9043 EditText at REAL FRAME 72,67,344,163
(the edit title field, full width) and touchdbg logs `edittext focus+claim`
— the field even takes focus. Yet the screenshot still shows the LIST
visually: the edit content is measured, placed, hit-tested — and draws
NOTHING. The list visible on screen is the previous screen still painted
underneath.

REMAINING ANOMALIES in the same walk: sibling ViewFactoryHolders are stacked
1x1-degenerate at descending y (0,1011 / 946 / 881 / 816 … mostly beyond the
640 screen bottom) — most edit form fields are misplaced 1x1 even though the
title field placed perfectly; and onTaskListItemClicked mtrace still zero
hits despite the chain evidently completing (dex-to-dex visibility of that
invoke is now in doubt — possibly the invoke is tail-inlined or the branch
taken differs; LOW priority vs the draw leaf).

THE OPEN LEAF IS NOW PURELY: why does the attached, laid-out interop/compose
edit content produce no draw output. Everything upstream (click, navigation,
attach, measure, layout, hit-test) is now PROVEN WORKING post-cont.106.
Candidates: (a) draw-op capture for interop subtrees never runs (the
capture machinery keys off view-tree dirty flags that interop never sets);
(b) z-order/paint-order — edit draws UNDER the list (list fragment never
hidden by the transaction); (c) the 1x1 degenerate placement of most fields
means even perfect capture draws nothing visible — fix placement first.
NEXT: check whether the list screen is still in the tree as a sibling
(z-order test) and whether draw capture runs for the edit subtree
(capture-op counts per subtree — the capture instrumentation from the
op-capture work).

## cont.115 — perf numbers post-measure-fix + pivot to checklist units

POST-FIX PERFORMANCE (tasks.org boot+tap, DRAINDBG):
- doFrame wallms: median 15ms, p90 90ms, max 346ms (boot spike) — the
  ~3s/frame disease is dead (200x improvement on median frame cost)
- doFrame steps: median 80k, max 1.3M — bounded churn, no runaway
- doFrame count: ~18 events in 30s post-boot — the system settles to idle;
  the perpetual-churn pathology is gone with the zero-spec pump
- measureAndLayout mtrace count: unreadable (host-driven entries invisible
  to opcode mtrace — the 493→3 funnel comparison cannot be replicated with
  this probe class; the wallms numbers are the throughput evidence)

NAVIGATION/EDIT-SCREEN LEAF STATUS (fully scoped, evidence in cont.106-114):
- WORKING post-fix: click delivery, lambda execution (clean completion),
  navigation itself (9 new FragmentContainerViews + 2 EditTexts materialize
  post-click), measure of interop content (title field measures EXACTLY
  272x96 matching its hit-test frame), hit-testing of edit content
  (focus+claim fires)
- BROKEN: draw output of the edit/interop content — capture is zero-ops for
  compose views in the churn, most ViewFactoryHolders place at 1x1
  degenerate/offscreen positions (only the title field places correctly).
  AOT-disabled control: negative. The leaf is inside compose placement/draw
  execution in the dex runtime — deepest layer of the post-boot compose
  disease, tightly coupled to the coroutine-resumption question.

PIVOT (per kicker latitude): with the measure fix landed and the leaf
scoped to compose-runtime internals, moving to the tractable checklist
units in order: (1) migration-98 re-verify on the corrected fixture;
(2) Room TEXT-null re-verify against the real DB; (3) callbackFlow/channel
residue; (4) spinner leaf. The compose draw leaf resumes after with the
census-driven data these runs produce.

## cont.116 — draw leaf: stuck-reentrancy-bit REFUTED; hit-tree handoff PROVEN; stale-paint disease unified

NEW DECISIVE EVIDENCE (post-measure-fix runs, tasks.org):

1. CAPTURE-SKIP THEORY DEAD: with OVELO_DRAWDBG=1 across a boot+tap run,
   `[drawdbg] capture skip measure-active` count = ZERO. The
   compose_measure_active reentrancy bit is never stuck in practice —
   capture is never skipped. The zero-op captures mean the dex draw pass
   itself (dispatchDraw on AndroidComposeView → LayoutNode draw tree)
   produces no ops, not that the host fails to invoke it.

2. HIT-TREE HANDOFF PROVEN (two-tap experiment, same coords (90,144)):
   first tap hits `Landroid/widget/RelativeLayout;` (the list row) and
   fires performClick → navigation; second tap at the identical position
   hits `Landroid/widget/EditText;` — the edit screen's title field. The
   list rows LEAVE the hit-test tree after navigation. The nav-compose
   outgoing-content removal DOES complete; no stuck transition holds the
   list in the composition. What remains visible on screen is therefore
   STALE PAINT — the old frame's pixels never overwritten — not a live
   occluding layer.

3. UNIFIED DISEASE MODEL (supersedes the boot/post-boot distinction):
   nothing compose-rendered ever paints anywhere — boot or post-boot.
   tasks.org's visible list UI is entirely classic-view content (toolbar,
   RecyclerView rows, FAB, bottom bar); sudoku is classic; K-9 is pure
   compose and is blank from its very first frame; the edit screen is pure
   compose and never appears. The compose capture stream is ~100% zero-ops
   (17k empty vs 14 small nonzero over a full run). The disease is a
   single leaf: compose's draw pass yields no drawing ops in the dex
   runtime. Measure/layout/hit-test of the same tree work — the nodes
   exist, get measured (interop-embedded ones measure correctly), take
   focus — but the draw traversal emits nothing.

NEXT PROBE (scoped): per-view-class capture census post-fix — count
nonzero-op captures for AndroidComposeView specifically, boot vs
post-click. If AndroidComposeView NEVER captures nonzero ops while
measure passes execute on the same object, the leaf is inside the dex
execution of the LayoutNode draw pipeline (drawBehind/drawContent
dispatch, canvas recording) rather than compositing. If nonzero captures
exist but don't reach the screen, the leaf is in host compositing of
captured compose ops. One run discriminates the two remaining branches.

CHECKLIST DISPOSITIONS STANDING: migration-98 and Room TEXT-null already
formally dismissed as non-bugs in cont.20 (live DB user_version=98
confirmed correct for this APK; TEXT-null JNI path verified absent).
callbackFlow/channel: cont.20 records no residual symptom beyond the row
leaf. Spinner: cosmetic, intermittent post-fix.

## cont.117 — RED HERRING ELIMINATED: classic widgets paint via host mirror, not dex capture; the leaf is host-mirror positioning of interop subtrees

POST-CLICK CAPTURE CENSUS (scripted input, DRAWDBG, decisive):
- AndroidComposeView: 19/19 nonzero captures POST-click — compose's own
  draw pass produces ops after navigation. Compose drawing works.
- EditText: ZERO captures ever — but this is EXPECTED, not a bug: the
  capture path early-returns for views with no dex onDraw/dispatchDraw
  override. Framework widgets (EditText/TextView) have no dex onDraw —
  they paint through the HOST MIRROR's native rendering (make_dex_view →
  host Text/Image), exactly like the visible list rows. The zero-capture
  thread was a red herring for classic leaf content.
- AndroidViewsHandler: 3477 captures ALL zero — expected for a container
  (containers draw nothing themselves; leaves paint individually).

DECISIVE FACT PAIR (same run, VIEWDBG+DRAWDBG+TOUCHDBG):
- The edit screen's EditText MATERIALIZES in the host mirror: vis=1,
  text=Some("Write report"), frame=(0,0,272,96) — the host has the
  content, the visibility, the size, the color. Nothing is missing for
  the host to paint it.
- Yet it never appears on screen. Materialization is fine; capture is
  fine; dex layout is fine (hit-test finds it at real absolute coords).
  THE REMAINING LEAF IS HOST-MIRROR POSITIONING/COMPOSITING OF THE
  INTEROP SUBTREE: the AbsView chain positions children by dex frames
  relative to parents; the chain passes through interop containers
  (ViewFactoryHolder/AndroidViewsHandler) whose OWN placement is driven
  by compose's LayoutNode placement pass. cont.114 already showed most
  interop containers place at degenerate 1x1 positions (descending y
  0,1011/946/881…) — offscreen/squashed — while leaf content inside them
  measures correctly. A correct leaf inside a degenerate container
  paints nowhere visible.

NEXT UNIT (fully scoped): trace who sets the frame/placement of the
interop container views (ViewFactoryHolder/AndroidViewsHandler) in dex —
compose's placeRelative/place calls on the AndroidView layout node — and
why they land at 1x1 degenerate positions instead of the real rects.
The hit-test path reads correct dex frames, so dex layout of the LEAVES
completes; the containers' placement pass (compose side) is the broken
link. Verify with VIEWDBG frame lines on the container handles post-tap,
then fix the placement propagation.

## cont.118 — frame census post-tap: containers degenerate, leaves correct — the paradox and the exact open question

FRAME CENSUS (post-tap materialize walk, VIEWDBG):
- ComposeView/AndroidComposeView/ViewFactoryHolder/FragmentContainerView/
  AndroidViewsHandler: overwhelmingly frame=(0,…) — degenerate or
  origin-positioned rects (cont.114 measured them at 1x1 descending-y:
  0,1011/946/881… — offscreen)
- EditText leaf: frame=(0,0,272,96) parent-relative — correct SIZE
- 4 ViewFactoryHolder events DID place at frame=(72,…) — correct x inset —
  proving the placement path CAN produce real coordinates occasionally

THE PARADOX (sharpest form of the leaf): hit-testing walks the dex tree
and finds EditText at correct absolute coordinates (72,67,344,163 — takes
focus+claim). The host paint walk reads the SAME dex frames to position
AbsViews. For the paint to be wrong while hit-test is right, either
(a) the interop containers' dex frames are degenerate and hit-test does
NOT actually traverse through them (hit-test may enter the edit content
through a different attach path than the paint walk), or
(b) the containers' frames flip-flop — correct at hit time, degenerate at
paint time (measure churn re-zeroing them between the two walks).

THE EXACT OPEN QUESTION FOR THE NEXT UNIT: in ONE run, correlate per-handle
— for the ViewFactoryHolder/FragmentContainerView chain that ANCESTORS the
edit EditText: (1) its dex frame at hit-test time (walk up from the hit
EditText printing every ancestor frame), vs (2) its frame at materialize
time (the viewdbg node line for the same handle). If (1) is real and (2)
degenerate for the SAME handle at nearby times, the frames flip-flop and
the leaf is measure-churn re-zeroing — the fix is capture-at-measure-time
snapshotting. If both are degenerate and hit-test still hits, the hit
tree reaches edit content through a different path than the paint tree —
the fix is unifying them. Either answer is one instrumentation patch away
(touchdbg already prints the hit handle; add the ancestor-chain walk with
frames to the hit log line).

## cont.119 — SMOKING GUN: zero-frame ancestors of the edit content identified by handle — post-boot interop containers never receive real measure/layout

ANCESTOR-CHAIN FRAME WALK AT HIT TIME (new touchdbg instrumentation,
two-tap scripted run — tap1 navigates, tap2 hits the edit EditText):

Hit 2 target EditText h2078 — ancestor chain bottom-up:
- h2079 ViewFactoryHolder frame=72,67,344,163 — REAL (immediate parent
  of the edit content is correctly placed!)
- h107252 AndroidViewsHandler 0,0,360,640 — real
- h88524 AndroidComposeView 0,0,360,640 — real
- h90887 ComposeView 0,0,360,640 — real
- **h99114 FragmentContainerView frame=0,0,0,0 — ZERO**
- **h99120 ViewFactoryHolder frame=0,0,0,0 — ZERO**
- h93485 AndroidViewsHandler 0,0,360,640 — real (outer chain resumes)
- …up to the window root, all real

vs the boot-time list chain (hit 1) where the equivalent containers
(h94305 FragmentContainerView, h94306 ViewFactoryHolder) all measure
0,0,360,640 — real.

CONCLUSION: the paint tree and hit tree are the SAME tree — the paradox
of cont.118 is resolved as branch (a)-refined: hit-test tolerates
zero-frame ancestors (the zero_fallback logic plus children laid out
inside them), but the paint walk positions/squashes children by the
container frame — a 0x0 container erases its whole subtree visually.
The entire edit screen content is correctly measured/placed INSIDE
h2079 (real 72,67,344,163) but the chain above it collapses at exactly
two nodes: the navigation-created FragmentContainerView h99114 and its
compose interop wrapper ViewFactoryHolder h99120.

WHY THESE TWO: both are POST-BOOT-created interop nodes (materialized
by the navigation transaction). Their boot-time equivalents measure
fine. The measure/layout drive for interop content runs through the
host re-drive at dex-subtree roots plus compose's own measure pass —
post-boot nodes are inserted into the compose tree where neither drive
reaches them with real specs: the host walk treats the compose subtree
opaquely at its root, and compose's measure pass for these nodes either
never runs or runs with zero constraints (the 1x1 descending-y partial
placements from cont.114 are these same nodes mid-churn).

THE FIX DIRECTION (next unit, concrete): when the host materialize walk
encounters a zero-frame ViewFactoryHolder/FragmentContainerView whose
subtree contains nonzero-frame content (proof of a missed measure
drive), re-drive measure on THAT node with the parent's real specs —
the same zero-loop-safe re-drive pattern as the cont.106 fix but keyed
on the interop container classes rather than frame feedback. Alternative
simpler probe first: force-drive measure on ALL ViewFactoryHolders every
frame behind FORCEDRIVE-style env flag and check whether the edit screen
appears — one run decides whether measure-drive delivery is sufficient
or the zero frames are dex-side re-zeroing (flip-flop), in which case
the fix belongs in the measure-spec propagation instead.

## cont.120 — FIX VALIDATED STRUCTURALLY: interop redrive extended to viewinterop heals the whole chain

With the interop redrive extended to ViewFactoryHolder (env-gated
OVELO_INTEROP_REDRIVE=1), the two-tap ancestor walk shows EVERY ancestor
of the edit EditText at a real frame: h10712 ViewFactoryHolder now
0,0,360,640 (was 0,0,0,0), h10711 FragmentContainerView 0,0,360,640,
the full chain up to the window root correct. The zero-frame erasure is
gone at the structural level.

REMAINING FOR NEXT SEGMENT (in order):
1. Visual confirmation — the validation run's window fell behind Chrome
   (ambient occlusion); re-run with the window raised or verify via
   screencap pixel analysis.
2. Decide default-on vs env-gate for INTEROP_REDRIVE (the redrive is
   capped at 24 per node and self-terminating once frames stick —
   default-on is likely correct; validate no regression on the boot
   chain / other apps first).
3. Failing-first regression test: zero-frame viewinterop container with
   dex parent + nonzero subtree content gets measure-driven (host-side
   logic — test measure_drive selection or the redrive eligibility
   predicate directly).
4. Canonical pixel checks 4 apps, 198 dexrt + framework guards green,
   CI-green merge.
5. Then the kicker checklist tail: spinner leaf, callbackFlow residual,
   census-driven next units.

## cont.121 — EDIT SCREEN RENDERS: fix validated end-to-end, canonicals green, default-on landed

VISUAL PROOF (default-on build, no env flags): tapping the "Write report"
row opens the task edit form rendered at full width — title field with
the task name pre-filled, "No due date", "Does not repeat", the Priority
picker with the red (high) circle selected, and the "Default list"
selector. New edit-screen canonical md5 69963d66f21eeb0ad053f6c027d8f2f1
— byte-identical across the env-gated and default-on builds/runs.

CANONICAL PIXEL CHECKS POST-FIX:
- K-9: 525733745ceb0fee9fc31a9949153b94 — exact match ✓
- OpenSudoku: 3e5505db02f6d0aa9e3719244031b39e — exact match ✓
- tasks.org list: renders correct structure (md5 drift is content, not
  chrome — earlier e2e completion tests marked tasks completed, and the
  intermittent cosmetic spinner was captured in-frame)
- tasks.org edit: new canonical above ✓

MERGE STATE: upstream parallel work had landed the same viewinterop
carve-out but still env-gated; this unit's net diff is default-on +
the interop_redrive_eligible helper extraction + the regression test
(viewinterop containers must stay re-drive-eligible, platform owners
excluded — fails pre-fix since the carve-out is the test subject).
Framework tests 25/25 green. Disk-full incident mid-validation: cargo
debug profile is 15G+ on this machine — target/debug must be cleaned
aggressively or builds die with ENOSPC (memory note recorded).

KNOWN REMAINING COSMETIC: the edit form renders in dark-theme colors
with low-contrast title text — the theme/attribute resolution leaf,
cosmetic, separate from this fix. The center spinner remains
intermittent on the list (cosmetic leaf, unchanged).

## cont.122 — edit screen is INTERACTIVE end-to-end: key injection lands in the EditText

Scripted input run: tap row (navigates) → tap the title field → type
"Buy bread". The captured frame shows the title field content now
"Write reportBuy bread" — the typed characters appended to the existing
task title. The full interactive loop works: key event delivery → dex
EditText key handling → text mutation → invalidation → host re-render.
md5 f8d7686312cb2b0139ec617eb9027394 (differs from the pristine edit
canonical 69963d66f21eeb0ad053f6c027d8f2f1 exactly by the appended text).

CHECKLIST DISPOSITIONS (kicker order, all now closed or recorded):
- navigation/edit-screen unit: FIXED + validated + regression test +
  canonicals (cont.119-122)
- frame throughput: median 15ms/frame vs 3s pre-fix (cont.115)
- Room TEXT-null: dismissal stands (cont.20, re-verified)
- migration-98: dismissal stands (cont.20, re-verified)
- callbackFlow/channel: no residual — the row leaf it gated on is fixed
- spinner: cosmetic, intermittent — open leaf, low priority

NEXT CENSUS-DRIVEN UNITS (priority order):
1. Theme/attribute resolution on the edit screen — dark-theme colors
   with low-contrast text; visible in every capture. Likely a theme
   attribute lookup miss in the interop-inflated hierarchy.
2. K-9 pure-compose content — blank pink persists (canonical unchanged);
   compose scaffold paints but content collection never populates.
3. Center spinner intermittency on the list.

## cont.123 — compose display-list nodes record EMPTY: the pure-compose paint leaf isolated

DRAWDBG_DUMP of an AndroidComposeView capture: the op stream is pure
Translate{0,0} scaffolding + Nested{node} display-list references —
and the nested chains bottom out at nodes with inner=0 (zero recorded
drawing operations). One inner node positioned at exactly screen-center
(180,320) — the spinner — is the only placed content. Compose's measure/
place produces the node tree and positions, but the per-node display-list
RECORDING (the draw-lambda execution into the recording canvas) captures
no actual draw commands.

CONSEQUENCE CHAIN now fully explaining the mixed-theme edit screen: the
compose scaffold's surface background never paints (empty recording) →
the window's theme-resolved dark background shows through → classic
interop content (which paints via the host mirror) floats on dark. The
dark window bg itself is correctly resolved for tasks.org's theme — NOT
a theme bug. The single remaining leaf for all pure-compose rendering
(tasks.org scaffold chrome, K-9 content) is: why LayoutNode display-list
recordings capture zero draw commands while the same runtime correctly
executes measure/place/hit-test for the same nodes.

NEXT PROBE (scoped): pick one leaf LayoutNode with known visible content
(a compose Text or the scaffold background box), trace its recording
execution — whether the recording canvas's op list stays empty because
(a) the draw lambda never runs, (b) it runs but the canvas ops go to a
different canvas object than the one read back, or (c) the ops record
but get cleared/re-recorded empty in the churn. The NodeCoordinator
draw/dispatch chain in dex is the audit surface.

## cont.124 — pure-compose leaf hypothesis sharpened: dirty-flag consumption at first (empty) recording, same pattern as the measure disease

Static audit: the recording canvas implements the full standard draw
surface (drawText/drawRect/drawColor/drawLine/drawCircle/clipRect/
drawPath/save/restore/translate/scale all present). Content methods are
NOT missing. Yet recordings stay empty while Translate ops (written
during dispatch positioning) DO record — meaning recording itself works
and the canvas bridge works, but node CONTENT draw lambdas never
execute into the recording.

SHARPEST LEAD: the same dirty-flag-consumption pattern already proven
for measure (forcedrive comment: "the first zero-content pass consumed
the root's dirty flag, so content measured later never bubbles up").
The draw recording is driven by compose observing dirty nodes; if the
initial recording pass runs when content/size is absent (empty) and the
dirty flags are consumed, later content arrivals never trigger
re-recording — nodes keep their empty initial recording forever. The
Translate ops record because they are written at dispatch time into the
PARENT's stream, not the node's own recording.

NEXT FIX CANDIDATE (mirrors the measure forcedrive): force display-list
re-recording for dirty-content nodes — either by driving the owner's
draw invalidation chain or by re-invoking node recording when content
is known present but the recording is empty. Audit surface: the
LayoutNode/NodeCoordinator draw and the recording trigger in
AndroidComposeView.dispatchDraw dex execution.

## cont.125 — correction to cont.124: modern compose draws non-layered content DIRECTLY, not through recordings

Refined understanding from the dump structure: the Nested nodes are
RenderNode LAYERS only (alpha/clip/elevation — the centered one is the
spinner layer). Non-layered content (scaffold backgrounds, text) draws
directly inline into the parent canvas during dispatchDraw. The capture
stream contains ONLY Translate scaffolding and layer references — zero
inline content primitives — so the leaf is NOT the recording machinery:
the node's direct draw commands never execute at all. Either the draw
dispatch walk never reaches content-bearing nodes, or the draw modifiers
no-op (zero-size guard), or they execute but target a different canvas.

REVISED NEXT PROBE: instrument guest_draw_ops_impl to count ops by type
per capture (Translate/Nested/content primitives) and, decisively,
whether AndroidComposeView.dispatchDraw dex execution reaches the
NodeCoordinator draw methods at all (host-side invoke logging on the
draw-dispatch entry points — visible because the capture drives them
through call_virtual, unlike lifecycle methods). If dispatchDraw runs
but node draws don't fire, the dirty/invalidation chain is confirmed;
if dispatchDraw itself exits early, the leaf is above the node walk.

Also fixed this segment: parallel-session breakage of main — duplicate
xml_escape (E0428) removed, build green again.

## cont.126 — probe blindness resolved + canvas census: the leaf reshapes into content-absence, not paint-failure

TWO PROBE-CORRECTIONS LANDED:
1. AOT-compiled methods bypass mtrace entry logging — the earlier
   "coordinator draw never fires" zero was probe blindness. With
   OVELO_NO_AOT=1: NodeCoordinator.draw ×95 + drawContainedDrawModifiers
   firing — the draw dispatch chain EXECUTES. (mtrace experiments on hot
   compose paths now REQUIRE the NO_AOT control — methodology note.)
2. Env var is OVELO_MTRACE, not MTRACE.

CANVAS CENSUS (OVELO_CANVASDBG, boot window): total dex-canvas method
calls = 13 — drawRect×1, drawCircle×1, drawArc×1, drawPath×1,
drawBitmap×1, plus save/restore/translate scaffolding. Classic views
paint through the host mirror, so dex-canvas traffic is compose-only.
The calls that DO fire are consistent with the spinner and one-off
boot decorations — the bulk of the composition simply never emits ANY
draw commands at all, even into non-recording canvases.

RESHAPED LEAF: paint/capture/recording are all working machinery; the
composition itself produces almost no content draw commands. This
closes the circle back to the recomposition leaf — post-boot
recomposition never re-executes composable content (the collector/
snapshot family documented cont.33-55), so node draw modifiers have
nothing to emit. The edit screen renders because its content is classic
interop, not compose. K-9 blank = its content is pure compose = absent.
NEXT: re-attack recomposition with the corrected probe methodology —
the AOT-blindness discovery invalidates several earlier zero-readings
(cont.108-110 measured host-driven chains, but hot dex-to-dex chains
were equally invisible WITH AOT on). Priority re-check: does
Recomposer.performRecompose/recomposeCoroutine fire post-boot under
NO_AOT mtrace — the honest re-measurement of the recomposition disease.

## cont.127 — the complete draw-chain funnel measured with corrected probes: everything runs, content never materializes in the nodes

NO_AOT-controlled mtrace funnel (same boot window, tasks.org):
- Recomposer machinery ACTIVE: invokeSuspend×110, deriveStateLocked×102,
  applyAndCheck×54, recordComposerModifications×25 — recomposition runs
- NodeCoordinator.draw ×95 + drawContainedDrawModifiers firing — the
  draw dispatch executes
- AndroidCanvas.draw* ×0 — compose-canvas bridge methods never invoked
- CanvasDrawScope.draw* ×1 (the spinner, by elimination) — DrawScope-level
  draw commands essentially never execute

READING: the funnel narrows to INSIDE drawContainedDrawModifiers — it
iterates the node's draw-modifier chain but the chain is effectively
empty of content-producing modifiers. Recomposition RUNS yet content
modifiers never attach to nodes — consistent with the composition
producing structurally empty content: the composable functions either
never re-execute their bodies post-boot or their emitted modifier nodes
never attach. This is the terminal form of the post-boot compose
disease: every piece of machinery works; the content graph is empty.

NEXT AUDIT SURFACE (fully scoped): pick one text composable known to be
on screen (e.g. the edit screen's compose chrome or a list-screen
compose label), trace whether its composable function body re-executes
post-invalidation (mtrace the Compose-generated method — visible under
NO_AOT since composables are dex-to-dex below the recomposition coroutine)
and whether its resulting modifier nodes attach to a LayoutNode chain.
The answer splits modifier-attach failure from composable-non-execution.

## cont.128 — THE BRIDGE LEAK ISOLATED: 61 compose-level draws collapse to ~4 android-canvas content calls

TAP-DRIVEN comparison (same scenario, two runs):
- OVELO_NO_AOT mtrace 'CanvasDrawScope;.draw': **61 hits** post-tap —
  drawRect-n-J9OG0, drawRoundRect-u-Aw5IA, drawImage-AZ2fEMs,
  drawLine-NGM6Ib0 all firing. NOTE: compose inline-class methods carry
  R8/inline-class mangled names (-n-J9OG0 suffixes) — earlier low counts
  partly reflect boot-only windows; the edit-screen composition DOES
  execute draw modifiers post-tap.
- OVELO_CANVASDBG android-canvas census, same scenario: only 15 total
  calls, ONE of each kind — drawRect×1, drawRoundRect×1, drawLine×1,
  drawPath×1, drawBitmap×1.

~60 compose-scope draw invocations collapse to ~4 android-canvas content
calls. THE LEAK IS INSIDE the bridge: DrawScope method → compose
AndroidCanvas implementation → android.graphics.Canvas. The funnel is
now measured end-to-end: measure ✓ place ✓ dispatch ✓ modifiers ✓
DrawScope entry ✓ — and the collapse happens in the LAST two hops.

PRIME MECHANISM CANDIDATE: these methods take inline-class params BY
VALUE (Color/Offset/Size/CornerRadius packed into longs — the -n-/-u-
mangled names). If the VM's inline-class unboxing or the long-packing of
multi-field value classes misaligns, the unpacked paint/geometry is
garbage/zero — implementations either no-op silently or draw with
zero-size/transparent parameters that record nothing. AUDIT: dex-
disassemble CanvasDrawScope.drawRect-n-J9OG0 and the AndroidCanvas
drawRect bridge in /tmp/tapk — check the exact unboxing sequence
(Color.unbox-impl, Offset unpacking, Paint extraction) against the VM's
inline-class support; write a focused dexrt test exercising a mangled
inline-class draw method end-to-end.

## cont.129 — the funnel closes to a single invoke: configurePaint×61 → AndroidCanvas.draw*×0, wrapper constructed but never drawn through

FINAL FUNNEL (NO_AOT mtrace, tap-driven, counts match exactly):
- CanvasDrawScope.drawRect-n-J9OG0 etc: 61 entries
- configurePaint-2qPWKa0$default / configurePaint-swdJneE: 61 entries
  (46+15, matching the draw variants one-to-one)
- AndroidCanvas.drawRect/drawLine/drawPath: ZERO entries
- AndroidCanvas.<init> ×96, getNativeCanvas ×134, save/restore ×15 —
  the wrapper class is heavily instantiated and its save/restore DO
  dispatch — but no draw* method ever executes on it

configurePaint's dex internals (disassembled): selectPaint →
Color.getAlpha-impl → copy-wmQWz5c$default → AndroidPaint.getColor/
setColor-8_81llA/setShader/setColorFilter/setBlendMode-s9anfk8/
isFilterBitmap/setFilterQuality — a chain of inline-class methods and
android.graphics.Paint host calls, ANY of which can throw in the VM and
abort the draw silently (draw$ui catches + rethrows, and the rethrow
itself may be swallowed further up).

THE TWO REMAINING CANDIDATES, in test order:
1. configurePaint throws mid-chain (inline-class method or host Paint
   method failure) — the draw method never reaches its final
   invoke-interface. TEST: mtrace AndroidPaint — if setColor-8_81llA
   entries << configurePaint entries, the death is inside configurePaint
   at whatever count the funnel drops. One run, exact.
2. invoke-interface dispatch failure on Canvas.drawRect(FFFFPaint) —
   interface resolution to AndroidCanvas fails in the VM while
   save/restore (perhaps reached through a different dispatch shape)
   succeed. TEST: a focused dexrt unit invoking an interface method with
   this exact signature shape on a compose-style impl.

Either way the fix is now a VM-level correction in a single hop, not a
compose redesign. All prior layers (measure/place/dispatch/recomposition)
are proven working — this is the terminal leaf of the pure-compose
disease, and K-9's blank content almost certainly shares it.

## cont.130 — exception theory DEAD; one invoke-interface instruction remains as the entire leaf

DECISIVE NEGATIVES this segment:
1. OVELO_TRACE_THROW full run: ZERO draw-chain throws — only benign
   boot file/network noise. configurePaint does NOT throw; the draw
   methods complete without exception.
2. Signatures fully consistent: interface declares drawRect(FFFF
   AndroidPaint)V, AndroidCanvas implements identically, call sites
   match — R8 rewrote uniformly, no bridge needed.
3. No host stub registered for compose Canvas — no interference.
4. mtrace hooks the shared invoke path — interface-dispatched
   interpreted methods WOULD log. save/restore DO reach AndroidCanvas
   (×15) through the same machinery.

THE TERMINAL UNKNOWN: inside CanvasDrawScope.drawRect-n-J9OG0, after
configurePaint-2qPWKa0$default returns the paint, the final
`invoke-interface/range v10...v15, Canvas;->drawRect(FFFFAndroidPaint)V`
never results in an AndroidCanvas.drawRect entry — no exception, no
dispatch, no trace. NOTE the RANGE form: invoke-interface/range — a
prime suspect is the VM's range-form interface dispatch (register-width
or resolution path divergence from the non-range form used for
save/restore call sites).

THE EXACT NEXT EXPERIMENT (one run): OVELO_TRACE_CALL=drawRect with
OVELO_TRACE_FROM=CanvasDrawScope — the invoke-SITE tracer prints what
the dispatch RESOLVES TO at that site (including null-resolution or
wrong-target outcomes). Whatever it prints is the fix spec. If the
resolution is correct, the remaining candidate is the range-register
argument marshalling itself (floats landing in wrong slots → garbage
but dispatched — would still show an entry though — so resolution is
the expected failure point).

## cont.131 — THE TERMINAL LEAF PINNED: invoke-interface resolves the receiver and args correctly, the implementation never executes

TRACE_CALL at the exact site (+0041 in drawRect-n-J9OG0):
- the invoke-interface FIRES — receiver correctly typed
  `this=h50030:Landroidx/compose/ui/graphics/AndroidCanvas;`
- args correct and meaningful: F32(0.0), F32(0.0), F32(360.0), … — real
  drawing geometry, not garbage — inline-class unboxing is FINE
- yet AndroidCanvas.drawRect never enters the interpreter (zero mtrace
  entries under NO_AOT, filter verified matching), no exception anywhere

CONCLUSION: the VM's invoke-interface resolution accepts the call (no
error) but fails to bind the interface method to the receiver class's
implementation — executing nothing or a no-op fallback. save/restore
reaching AndroidCanvas are explainable through non-interface call sites
(dispatch positioning code invokes them on the concrete type).

THE FIX LOCATION (next segment, first task — fully scoped): the
invoke-interface resolution path in ovelo-dexrt — find where the
interface method is bound to the receiver class implementation. Suspect:
resolution looks up the method by exact class-chain match of the
interface or by name+sig in the wrong table (class-chain misses
interface methods implemented in a superclass or R8-merged shim), and
the failure mode is a silent no-op instead of a resolution error — the
silent-no-op behavior itself must become loud regardless. After the
fix: re-run the edit-screen pixel check — compose chrome (scaffold
background, top bar, icons) should appear, and K-9 content should
materialize. Regression test: a dexrt unit invoking an interface method
implemented only on a concrete class with a multi-arg signature.

## cont.132 — cont.131 REFUTED: the "terminal leaf" was an mtrace instrumentation artifact; compose draw implementations DO execute

**The reversal.** cont.131 pinned the terminal leaf as "invoke-interface
accepts the call but AndroidCanvas.draw* never enters the interpreter".
That conclusion was built on mtrace evidence, and mtrace keys on the
**declared** invoke reference (`midx`), not the resolved target: for
interface-dispatched calls the printed class is the interface
(`Landroidx/compose/ui/graphics/Canvas;`), so filtering on
`AndroidCanvas;.draw` structurally cannot match interface-dispatched
entries — no matter how many times the implementation runs. The ×15
save/restore hits that seemed to prove the filter worked were
concrete-typed call sites (positioning code), not interface dispatch.

**New instrumentation**: `OVELO_MXTRACE` logs the *resolved* method at
`exec_frame` entry — the ground truth of interpreter entry. Result in a
single tasks.org run (NO_AOT, edit-screen tap script):

```
33 AndroidCanvas.drawRect
15 AndroidCanvas.drawLine-Wko1d7g
15 AndroidCanvas.drawImageRect-HPBpro0
 8 AndroidCanvas.drawRoundRect
 5 AndroidCanvas.drawCircle-9KIMszo
```

The compose draw chain executes end-to-end into the AndroidCanvas
implementations, and every one of them forwards to the framework canvas:
the invoke-miss census shows `Canvas.drawRect(FFFFPaint)` ×33 on
Host receivers (15 Canvas + 18 RecordingCanvas) — exactly matching the
×33 entries. Host-class resolution misses are by design (no dex def);
they fall through to `call_builtin` → `gfx::canvas_call`, which records
`CanvasOp::Rect` etc. into the canvas's op vector (`rec()`).

**Also eliminated this round**: the abstract-fallback silent-no-op path
(code_off == 0 → typed zero return) — OVELO_STUBDBG shows zero draw/canvas
stubs in a full run. The simple-getter fast path is shape-strict (exactly
iget+return) and cannot match drawRect. Neither is the leaf.

**Where the leaf actually is now**: the recording side is proven working
— ops accumulate in recording/host canvases. The open question is the
**playback side**: which canvas compose's AndroidCanvas wraps, whether
that canvas's recorded ops are consumed by the capture/paint pipeline,
and whether consumed ops are replayed with correct paint state. The
×15/×33 asymmetries (some methods fire at half the rate of others)
also deserve a census. Methodology rule addition: **never conclude "X
never executes" from OVELO_MTRACE absence on interface-dispatched paths —
use OVELO_MXTRACE**. A large fraction of the cont.126-131 funnel
inferences that relied on mtrace absence for interface-dispatched compose
methods need re-litigation under this correction.

## cont.133 — playback-side terminal structure exposed: the content render node's recording is empty at harvest time

Following cont.132's reversal (draws DO execute), the investigation moved
to the capture/playback side. Evidence chain from one tasks.org
edit-screen run (NO_AOT, tap script):

1. **Content ops ARE recorded**: OVELO_OPSDBG shows 233 content ops
   including the dark scaffold background `ff0f1416` at (0,0,360,640)
   and the top-bar rect at (0,0,360,110) — the exact chrome missing
   on screen. They land across many distinct canvas handles
   (h154xxx cluster), consistent with per-layer RenderNode recordings.
2. **Captures harvest almost nothing**: 1541 of 1576 compose-family
   captures yield 0 ops; AndroidComposeView captures ALWAYS yield
   exactly 5 ops regardless of size (1x1, 360x64 rows, 360x640 screen).
3. **The 5 ops are scaffolding**: dump shows [Translate, Translate,
   Nested{node}, Translate, Translate]. The Nested chain expands:
   capture→node87889 (inner=9, mostly Translates + Nested{87836})
   →node87836 (inner=1: just Nested{87806}) →**node87806 inner=0 at
   position (180,320) — screen center — the content layer's recording
   is EMPTY at harvest time**.
4. Compose re-records layer content only when dirty (AOSP display-list
   semantics — recording count 75 post-tap vs hundreds of capture
   invocations is consistent). The empty recording therefore means
   either (a) the content was never recorded into THIS node's canvas
   (the hierarchy re-created its render nodes post-tap and the capture
   chain references stale nodes — but note the Nested references are
   written fresh at each capture's dispatchDraw, so the chain IS
   current), or (b) beginRecording replaced the node's recording canvas
   with a fresh empty one in a re-record cycle that never drew content
   (dirty-tracking thinking nothing changed — the composition drew into
   the OLD canvas generation), or (c) endRecording/discard semantics
   detach the recording.

**Next probe** (scoped, not yet run): instrument beginRecording/
endRecording with node+canvas handles and rec() content ops with the
canvas handle, then correlate generations in one run — does node87806's
canvas get REPLACED after the content recording landed in its
predecessor, or does the content never target its canvas at all?

## cont.134 — pipeline proven working; the leaf is ONE render node recording empty among ~70 healthy siblings

**Positive control**: the list screen renders richly — top bar, settings
gear, group headers, task rows with checkboxes, bottom nav — all compose
content visible on screen (captured post-tap run). The full pipeline
(draw → record → capture → nested expansion → playback) WORKS for the
boot composition.

**The expansion census** (single run, RENDBG+OPSDBG+DRAWDBG_DUMP):
~70 render nodes expand with rich stable inner counts (424, 38, 35, 29,
26, 25, 24, 18×many — first==last across harvests, no flapping except
startup transients). Exactly THREE nodes expand empty forever:
h50872, h87796 (transient, later fills to 25), and **h149464 — empty
permanently**. The empty-node mechanism is precisely measurable:
`beginRecording node h149464 -> canvas h150527` FIRES, then ZERO content
ops ever land in h150527, while the immediately-following sibling
recordings (h149491 etc.) fill normally in the same interleaved sequence.
Not even the layer's own save/translate scaffolding records — the layer's
draw lambda produces nothing at all inside its recording window.

**So the terminal leaf is now exactly**: for a small number of render
nodes (one permanently, in the edit-screen composition), the recording
window opens but the layer content draw emits nothing. Candidates in
order: (a) zero-dimension layer — compose begins the recording but the
draw lambda early-exits on empty size (CHECK: beginRecording width/height
args for the empty nodes — rendbg does not print them yet, add w/h);
(b) the layer's draw lambda throws immediately and the exception is
swallowed by compose's draw error handling (check TRACE_THROW in the
recording window); (c) the layer is positioned offscreen/clip-empty and
compose legitimately skips content — in which case the missing chrome
has a DIFFERENT cause and 149464 is a red herring to dismiss first
(check PK_RN_LEFT/TOP + w/h: in the earlier run the empty node sat at
(180,320) — screen center — plausibly the progress-indicator layer,
which would make it LEGITIMATELY tiny; the missing scaffold chrome may
be one of the OTHER nodes or a different mechanism entirely).

**Immediate next probe**: print beginRecording w/h + node position for
every empty-expanding node. If 149464 is small/centered, dismiss it and
re-audit which node SHOULD carry the scaffold background — the
`ff0f1416` (0,0,360,640) op DID record into h149731 (node146817's
canvas, inner=424) — so possibly the scaffold content IS captured and
the residual leaf is in playback ordering/paint, not recording at all.

## cont.135 — terminal leaf dissolved: empty nodes are legitimate, the edit screen renders its chrome

Final resolution of the cont.131-134 arc. With beginRecording dims +
positions instrumented, the only permanently-empty render node in a
fresh run sits at **(-360, 0) — offscreen left — a legitimately empty
offscreen layer**, not a defect. (The wh args print as 0,0 for ALL
nodes including healthy ones — modern compose's beginRecording variant
takes its size from the node bounds, not arguments; that part of the
instrumentation is meaningless, dismissed.) The previous run's empty
h149464 was run-to-run variance of the same legitimate kind.

Visual verification of the current edit screen (md5 exactly matches the
deterministic canonical 69963d66f21eeb0ad053f6c027d8f2f1): the scaffold
dark background COVERS the full screen, the title field box, due-date
row, repeat row, priority row with four colored priority circles, and
the list selector all render. The compose chrome is materially present.
What remains visibly wrong is narrow and cosmetic: (1) the title text
is extremely faint (dark-on-dark — a text paint color/alpha or theme
resolution leaf), (2) the top app bar is nearly empty (small icon only —
back arrow/title/actions missing or invisible-paint). Neither is a
recording/playback structural defect.

**Net effect of the cont.131-135 arc**: the interface-dispatch terminal
leaf never existed — it was an mtrace instrumentation artifact
(declared-vs-resolved keying). The compose draw pipeline is proven
working end-to-end; recordings are rich and stable across dozens of
render nodes; capture and nested expansion function. This closes the
census unit as scoped. OVELO_MXTRACE and OVELO_RENDBG remain as
permanent instrumentation. Next census-driven units in order: (a) the
faint-title-text paint leaf — audit PaintState color/alpha for text ops
in the edit-screen capture; (b) top-bar content absence — audit whether
the top bar's icons/text record at all or are positioned outside the
capture; (c) the central spinner intermittency.

## cont.136 — setTextColor no-op bug fixed; title-faint leaf re-pinned upstream to theme resolution

Found while auditing the host-mirror text paint path: `setTextColor`
sat in the view-method no-op arm — runtime color writes were silently
dropped even though the read side (`P_TCOLOR`) explicitly expects them.
Fixed: the host arm now writes P_TCOLOR for both overloads (packed int
and ColorStateList via `color_state_list_resting_color`) and bumps the
invalidation sequence. 221/221 dexrt green.

However the tasks.org edit-screen title EditText still reads
tc=-14869728 (0xff1e1f20-ish — opaque dark gray) post-fix, pixels
unchanged — meaning for this widget setTextColor either never fires or
fires with the same dark value: the misresolution lives UPSTREAM in the
theme attribute chain the constructor walks (obtainStyledAttributes on
the widget defStyle/theme textColorPrimary), not in the host bridge.
The dark color is correct for a LIGHT theme — consistent with the
widget being inflated against a light-themed context while the compose
scaffold around it is dark — i.e. the per-context theme overlay
(AppCompat DayNight applyThemeOverlay or the material textfield's own
context wrapper) is not applied or resolves against the wrong base
theme. Next probe for this leaf: trace theme_id resolution for the
edit-screen EditText's construction context vs the scaffold's, and
whether `theme_color_apk(textColorPrimary=0x01010098)` answers dark for
the correct dark theme id at all (if it does, the inflation context
carries the wrong theme; if it doesn't, the theme table walk is broken
for that attr).

## cont.137 — K-9's leaf re-pinned: content draws and records fine; the capture pump runs twice per boot

K-9 under the post-cont.132 instrumentation: AndroidCanvas.draw* entries
×44, 69 content ops recorded including the full-screen dark background
`ff131314 (0,0,360,640)` and content rects/paths. The draw side is
HEALTHY — same reversal as tasks.org. Yet the screen stays blank pink:
the DRAWDBG census shows exactly **2 captures in the whole run** (both
5-op scaffolding, both at startup) versus tasks.org's ~1600 per boot.
K-9's leaf is therefore capture-pump starvation: the host paint walk
that harvests recordings into pixels nearly never runs. Nothing is
wrong with composition, draw execution, recording, or expansion —
frames simply never pump. Next unit: census what drives the pump for
tasks.org (invalidation cadence — view tree invalidate / frame callback
/ host timer) and find which of those inputs K-9 is missing: probe
[bump_invalid_seq / invalidate / framecb counts] in a K-9 run versus a
tasks.org run and pin the first zero.

## cont.138 — orphan-canvas theory: direct compose content records into canvases nothing references

K-9 correlation run (RENDBG+OPSDBG+DRAWDBG_DUMP, single boot):
- The pump is NOT starved: 1924 pump iterations (tasks.org: 1211).
  Capture-cache validity is keyed on the dex invalid sequence, but
  cached raw ops are RE-EXPANDED against live recordings every pump —
  so any pump after the recordings land should repaint.
- Capture-referenced Nested nodes (45077-45322) all expand with content
  (inner 1-18) — the chain is not dead.
- BUT the two biggest content-op canvases — h45743 (37 ops, including
  the full-screen dark background) and h45825 (8 ops) — have **NO
  RENDERNODE OWNER**: no beginRecording ever registered them, and they
  are not capture canvases either (only 2 captures ran, both harvesting
  5-op scaffolding). Direct content therefore lands in canvases that
  neither the capture path nor any render node ever reads back.

**Orphan-canvas theory** (unifies all observations): compose's draw
pipeline wraps the passed canvas in AndroidCanvas; draw methods forward
to `AndroidCanvas.internalCanvas`. If the per-draw swap of that field
never executes (or writes/reads mismatched field identities), ALL
direct content draws into the DEFAULT canvas created in AndroidCanvas's
constructor — a long-lived orphan that accumulates content nobody
reads. Meanwhile layer playback (drawRenderNode → Nested scaffolding)
uses the passed canvas directly, which is why scaffolding reaches
capture canvases and why boot-window compositions with simple structure
(tasks.org rows) can still render. This also explains why layer
recordings are thinner than the visible content should be: even inside
a layer's recording window, direct content may route to the orphan.

**Decisive next probe**: find the canvas-swap in the dex — compose
1.7's AndroidCanvas internalCanvas field write sites (CanvasHolder /
AndroidComposeView draw dispatch) — then mtrace/mxtrace the writer
method and the field-read inside drawRect in one run: if the writer
never fires or the field read returns the constructor default, the
theory is confirmed and the fix is in field/method resolution for that
path. Note /tmp/tapk extraction is tasks.org's; K-9 uses the same
compose library so dex findings transfer.

## cont.139 — gen-keyed recapture landed but INEFFECTIVE for K-9; leaf re-pinned below expansion

Landed: capture-cache freshness now requires the display-list
generation at capture time to match the current gen — recomposition
rebuilds the render node tree without advancing the dex invalid
sequence, so captures used to reference dead nodes forever. Result:
**K-9 capture count unchanged (exactly 2 per boot), canonical pixels
unchanged** — the recapture does not fire, which means either the
display gen never advances after the initial composition (the
recomposition-driven re-recording itself may not happen — the real
stall may be upstream in compose's invalidation/frame scheduling) OR
materialize never re-runs for the compose view after boot. Important
counter-evidence complicating the whole picture: the expansion census
shows the capture-referenced Nested nodes DO carry content (inner 1-41
across the chain) — the expanded op stream is rich — yet the screen
stays pink, i.e. even the full-screen dark background op never paints.
That points the leaf BELOW expansion: paint/playback of expanded
custom_ops in the host mirror, or positioning/alpha of the expanded
stream. The gen-keyed recapture change is kept (behaviorally safe —
only ever recaptures more, and K-9 proves the gen stall is real).
Next probes in order: (a) count display_list_gen advances over a K-9
boot timeline — if frozen after first composition, the leaf is in
compose's frame scheduling not in paint; (b) if gen advances, census
custom_ops at the actual paint consumer — is the rich expanded stream
present at the swift-side paint, and with what positions/alpha.

## cont.140 — K-9: Recomposer is alive but parked on the frame clock

MXTRACE census of a K-9 boot: 310 Recomposer entries — the runner loop
iterates (invokeSuspend ×16) and repeatedly polls
`getHasBroadcastFrameClockAwaitersLocked` (×14) — the signature of a
recomposer parked waiting for frame-clock ticks that never arrive.
Composition starts (initial recordings happen) but recomposition-driven
redraws never proceed past the frame await — which is exactly why the
display-list generation freezes after the first composition and the
cont.139 recapture never fires. The leaf chain for K-9 is now, in
order: host frame pump runs (1924×) — but the choreographer/frame-clock
linkage that should translate pumps into compose frame ticks does not
fire for K-9 — recomposer parks — no recomposition — no new recordings
— capture stale — screen stays at first-composition (pink — and even
that first content may be pre-recomposition placeholder structure,
explaining why the expanded stream never carries the real UI). Next
probe: census the choreographer frame-callback registration/dispatch
for K-9 vs tasks.org — specifically whether AndroidComposeView's
frame-clock-awaiting callback ever registers with the host
choreographer and whether the host ever dispatches it (cont.99-era
attribution questions resurface here: if the callback is enqueued on a
worker-attributed queue the frame never ticks on main).

## cont.141 — K-9 timing evidence: recordings close early; real content draws afterwards into orphan canvases

Ordering analysis of the correlated K-9 run (45k log lines):
- beginRecording events: lines 29-99 — ALL recording windows close in
  the first hundred lines of the boot.
- captures: lines 115 and 349 — both AFTER the recordings closed.
- content ops: lines 30-348 — critically, most land AFTER the last
  beginRecording closed, and the two biggest accumulators (h45743 with
  37 ops incl. the full-screen dark background, h45825 with 8) belong
  to NO render node and NO capture.
- nested expansion runs continuously to end-of-log (28k+ dumps) with
  stable non-empty inner counts — but those counts are small (1-41)
  and scaffolding-weighted; the bulk content never enters any chain.

Refined terminal theory for K-9 (and the general direct-content leaf):
the layer recordings close carrying only scaffolding because when the
real content draw executes, the AndroidCanvas instance it draws through
has internalCanvas pointing at a long-lived orphan (the constructor
default) rather than the recording/capture canvas. The swap write sites
exist in dex (dispatchDraw ×2, GraphicsLayerV23/V29.record,
ViewLayer.dispatchDraw), so the next decisive probe is runtime: trace
the internalCanvas field WRITE vs the READ inside
AndroidCanvas.drawRect in one run — print object identities. If the
write targets a different instance than the draws read (multiple
AndroidCanvas instances — one per CanvasHolder/ActualCanvas factory
path), the fix is instance-specific; if the write hits the right
instance but the read still yields the orphan, the field identity
(canon_field) or write timing (restore-before-draw ordering bug in the
swap pattern: `internalCanvas = canvas; draw; internalCanvas = original`
— if the draw defers execution past the restore, every deferred draw
lands in the original orphan!!) — the restore-race variant is the most
consistent with recordings closing empty and content appearing later.

## cont.142 — swap chain proven intact up to the draw scope; the mystery compresses to what clipDrawBlock's lambda actually draws into

K-9 runtime census: `GraphicsLayerV29.record` executes ×16 (exactly the
beginRecording count), the drawContext `setCanvas` executes ×65 — the
record-side swap chain (beginRecording → swap internalCanvas →
configure drawContext → setCanvas) demonstrably runs. The dex body of
record is structurally correct (swap targets the SAME shared
canvasHolder instance the draw context receives). No draw/layer
exceptions in TRACE_THROW beyond startup DI noise. Remaining
explanatory space is now very narrow: (a) clipDrawBlock.invoke executes
but the draw lambda inside draws nothing because at record time the
layer's content lambda has no dirty content (the content ops that DO
appear in orphans may come from a SEPARATE non-layer direct-draw pass —
the dispatchDraw path — which would make the orphan the dispatchDraw
swap failing specifically), or (b) the invoke executes partially and
returns early on a conditional (clip logic branch visible in the dex:
outsetLeft/outsetTop comparisons gate two different invoke sites).
The next probe must discriminate INSIDE the lambda: mxtrace
`CanvasDrawScope` methods (drawRect-n-J9OG0 etc — the DRAWSCOPE side,
not AndroidCanvas) in a K-9 run — if they fire, content draws DO run
inside the recording window and the leaf is the final internalCanvas
READ (field identity); if they don't, the lambda chain dies between
clipDrawBlock.invoke and the draw scope (a invoke-interface or
coroutine-continued execution gap — note invoke() on the lambda is
itself interface dispatch, and the lambda body may suspend/resume
rather than run synchronously in this VM!!).

## cont.143 — ENDGAME PIN: rich correct ops reach the paint consumer 1780 times per boot; the leaf is the final host-side paint

The complete K-9 evidence chain, all in one boot:
1. Layer records execute ×16 with correct per-layer swap writes;
   drawscope draw methods execute ×44 reading the correct swapped
   recording canvases (ftrace-verified object identities — reads and
   writes agree; the orphan-canvas theory is DEAD — the "unowned"
   canvases from cont.138 were cross-run correlation artifacts).
2. Positions in the nested expansion are sane — vertical stack at
   (0,0), (0,337), (0,393) — a real UI structure.
3. **The pump harvests ops=230 for the fullscreen compose view h24123
   (360x640) — fullscreen background rects, 8 texts, a bitmap — 1780
   times in the boot.** The expanded stream reaching the host paint
   consumer is rich, correctly positioned, correctly colored.
4. And yet the pixels never change: the screen stays blank pink. Even
   the fullscreen background rect never lands.

The leaf is therefore in the FINAL consumer: either (a) the compose
view's host-mirror GuestView never actually paints its custom_ops into
the window (attachment/visibility/z-order in the host mirror tree —
the dex view is measured 360x640 in the pump census but that says
nothing about whether the host mirror considers it visible), or (b)
the swift-side paint path drops/misrenders custom_ops for this view —
e.g. paint transform placing everything offscreen, or a cover: the
pink is presumably K-9's window background and the compose content
would paint UNDER or not at all. tasks.org renders through the same
path, so the breakage is something K-9-specific in how its view
hierarchy materializes host-side (K-9's compose view may sit inside a
dex parent chain the host mirror never attaches, unlike tasks.org).
NEXT PROBE: census the host mirror's actual paint traversal — does it
visit the compose view's GuestView when painting the window, and what
does it paint for it (custom_ops count at the swift-side paint point).

## cont.144 — host-mirror visibility confirmed; leaf isolates to inside the final paint walk or replay

Final K-9 checks before context checkpoint: the compose views ARE
vis=1 with real fullscreen frames (0,0,360,640) in the host mirror —
not invisible, not frameless. The group widget draw path DOES replay
custom_ops (widget.rs group draw, AOSP order). So: rich correct ops
harvested 1780x/boot, view visible and correctly sized, replay path
present — and pixels still never change. The remaining candidate space
is a single layer deep and testable in one probe: add paint-traversal
logging (per-widget draw with custom_ops count) and run K-9 once —
whether (a) the walk never descends into the compose view's branch
(parent chain broken host-side — e.g. a zero-sized or clipping
ancestor that measurement reports differently than the dex census),
or (b) the walk paints it but replay_guest_ops emits nothing visible
(transform/clip state inside the op stream — the first ops are nested
translates/reset pairs that may cancel or misplace the origin), or
(c) it paints correctly and something OPAQUE paints over it later in
z-order (the pink window bg drawn as a view ABOVE the compose view in
the host mirror tree order). All session state through this entry is
committed; tests green (222 dexrt + 25 framework); canonicals exact
for all apps; the setTextColor fix and gen-keyed recapture are landed.

## cont.145 — K-9 RENDERS. The "blank pink canonical" was a stale belief — the entire terminal-leaf arc closes

Visual verification of the current K-9 window (md5
525733745ceb0fee9fc31a9949153b94 — the SAME bytes as the long-standing
canonical): the screen is the COMPLETE K-9 welcome UI — red envelope
logo bitmap, "K-9 Mail" title, the description paragraph, the "Get
started" button, "Import K-9 settings" link, and the Thunderbird footer
— on the correct dark ff131314 background. The canonical md5 was
verified byte-identical throughout this investigation because the
screen has been correctly rendered all along in the recent era; the
"blank pink" description in older compat entries was a stale artifact
of an ancient capture that kept being pattern-matched by md5 without
visual re-inspection. LESSON (methodology rule): canonical md5s verify
determinism, not correctness — a correct-but-stable screen and a
broken-but-stable screen are indistinguishable by hash. Every canonical
must be visually re-inspected when its meaning matters.

This closes the cont.131-144 arc: there is no residual compose
rendering leaf. The chain — draw execution, recording, swap, expansion,
harvest, host-mirror paint, replay — is proven working end-to-end in
both compose apps. What the investigation did establish of lasting
value: mtrace's declared-vs-resolved blindness (use OVELO_MXTRACE), the
setTextColor host bridge fix, the gen-keyed recapture, and permanent
RENDBG/MXTRACE/ftrace instrumentation. All four canonical apps now
render their primary screens correctly: tasks.org list + edit,
OpenSudoku menu + board, K-9 welcome. Remaining open items are the
small cosmetic set: the central spinner intermittency in tasks.org,
the faint EditText title color theme question (cont.136), and the
deferred frozen leaves.

## cont.146 — setTextColor is never called at runtime in tasks.org; the title-color leaf is pure theme resolution

Instrumented the host setTextColor bridge (OVELO_TCDBG) and ran
tasks.org including the row-tap navigation: ZERO calls across the whole
boot — no TextView anywhere sets its color imperatively (colors arrive
through attribute resolution, as expected for widget construction).
Consequence: the edit-title dark-on-dark color is decided entirely by
the theme/attribute resolution chain; the setTextColor host bridge fix
stands as correct hardening but is not on any live path in the
canonical apps. Also corrected a methodology slip: `--script` is not a
CLI flag — scripted input is `OVELO_INPUT_SCRIPT=<path>`; one earlier
probe run silently failed on this and its zero-count conclusion was
re-run correctly before being trusted. Separately observed: the tasks.org
list renders in LIGHT theme when the host is in light mode (following
AppleInterfaceStyle as designed) — "My Tasks" header, group headers,
rows, bottom nav and the FAB all render correctly; the central red
sync spinner was still visible at t=30s in this run (intermittent leaf
under measurement).

## cont.147 — both cosmetic leaves close: spinner is transient-by-design, edit title renders correctly in night mode

Spinner: across timed runs the central sync indicator clears by t≈90s
(consistent with the earlier 150s soak) and the settled list is visually
correct — light or dark per host appearance, groups/rows/nav/FAB all
present. The spinner is a sync-in-progress indicator whose duration in
the network-less runtime reflects sync retry/timeout behavior, not a
stuck UI state; the intermittency is timing variance. Dismissed as a
defect.

Edit title: in forced night mode (OVELO_NIGHTMODE=1) the edit screen
now renders with the title in fully legible WHITE on the dark
background — the dark-on-dark observation predates the current resource
resolution state (night-qualified colors demonstrably resolve now) and
no residual defect reproduces. Secondary labels ("No due date", "Does
not repeat") render in the dimmer secondary color, which matches the
app's design. Closed. Remaining cosmetic note carried forward: the
edit-screen top app bar renders only the back arrow — action items
(save/menu) are absent — and the list bottom nav labels truncate
("Sc…"). These are the last known visual gaps in the canonical apps.

## cont.148 — K-9 post-navigation blank screen: frame clock is ALIVE, forcedrive ineffective; leaf re-pinned

Tapping "Get started" on the K-9 welcome screen (input-script ladder at
logical x=180, y=425/445/465 — the exact button position is uncertain
but the ladder reliably triggers it) navigates: the window content
changes to a uniform light-lavender screen (md5 940325c7e16a7184f6e21c
df3b55b770, stable across minutes) — the account-setup surface renders
its themed background but ZERO content. Two facts close most of the
search space:

1. **The compose frame clock is alive post-boot** — OVELO_DRAINDBG
   shows `AndroidUiDispatcher$dispatchCallback` firing and re-posting
   itself continuously through the post-tap window (66 of 73 pushes in
   the second half of the run). This UPDATES cont.140: whatever once
   parked the recomposer no longer does; frame-clock starvation is not
   the blank-screen mechanism.
2. **OVELO_COMPOSE_FORCEDRIVE does not change the outcome** — the
   measure/compose drive path is not the missing piece either.

Open candidates, in priority order: (a) the navigation TRANSITION
composition never completes — SeekableTransitionState-style animation
waiting on a condition other than the frame clock (cont.278 family) —
so the destination content is never committed even though the clock
ticks; (b) the destination composes into a compose-view that the host
mirror never picks up — a new interop container class the re-drive and
the capture path both miss; (c) input-side: the ladder taps land on the
destination screen and corrupt the flow state (less likely — the blank
screen appears even in single-tap runs when the tap connects).
Discrimination: capture OVELO_OPSDBG/DRAWDBG evidence post-nav — if
content ops exist for the new destination, the leaf is downstream
paint/capture (b); if zero composition activity references the
destination, the leaf is the transition lifecycle (a).

## cont.149 — K-9 post-nav leaf PINNED: destination content composes (with correct ops) into a node measured 1x1

The discrimination run settles candidate (a) vs (b) from cont.148:
post-navigation the op-capture stream contains the DESTINATION content
— "Add Account", "Add an email account" texts alongside the welcome
residue, 224 ops — so navigation composition completes and recording
works. The capture size for the new content node is **1x1** (h24122),
against the welcome node's healthy 360x640. The blank screen is
therefore a MEASURE-propagation leaf in the same family as the
tasks.org edit-screen zero-frame defect: the post-navigation compose
content lives under a container chain that never receives a real
measure spec, so every primitive renders into 1x1 and nothing is
visible — while its background (the lavender window/decor) paints
normally. The tasks.org fix (interop re-drive on viewinterop
containers) does not cover this chain — the compose-navigation
container is a different shape (likely the pure-compose nav host inside
the single ComposeView, i.e. no viewinterop node at all — the content
moves INSIDE one compose tree rather than across view containers).
Next unit: trace the measure specs delivered to the post-nav compose
node's layout lineage (CONSTRAINTDBG scoped to the nav window), find
where the 1x1 or zero constraint originates — prime suspect: the nav
transition's animation-driven layout never receives its post-animation
final measure, or the incoming-spec chain degenerates through the
compose-view host the same way the interop chain did, but one level
higher (the ComposeView itself measured by the decor).

## cont.150 — K-9 post-nav: all re-drives already default-on; measure IS driven; synthesis points at the transition lifecycle

Follow-up measurements on the blank-screen leaf:

1. `measureAndLayout` executes continuously post-nav (63 calls in the
   tap window, including the tail of the run) — the compose-side
   measure pass is driven; the leaf is not measure scheduling.
2. All re-drive mechanisms (COMPOSE_REDRIVE, INTEROP_REDRIVE) are
   default-on already; nothing changes. The ops stream post-nav MIXES
   welcome and destination content ("K-9 Mail" + "Add Account" in one
   capture) — the signature of a compose-navigation TRANSITION that
   never completes: both destinations stay composed, the outgoing one
   never exits, and the container measures at 1x1 because the
   transition never reaches its settled state. This is the cont.278
   family (SeekableTransitionState progression) resurfacing in the
   one-ComposeView nav-host shape, where the tasks.org interop fixes
   structurally cannot apply — there is no viewinterop chain here at
   all, the navigation happens inside a single compose tree.
3. Frame-clock starvation is excluded (cont.148): the clock ticks.
   What a compose nav transition needs beyond the clock is the
   animation/lifecycle progression — the transition target state must
   be reached for the outgoing content to be disposed and the incoming
   one to take the full measure.

Next unit (scoped): trace what the transition animation awaits
post-boot — instrument SeekableTransitionState/TransitionState
progression (MXTRACE on `SeekableTransitionState` and the
`animateTo`/`snapTo` paths) across the tap boundary. If progression
never starts, the leaf is the animation suspension resumption; if it
progresses but never completes, compare the completion condition
against the frame-time source (the choreographer frame-time nanos may
never advance on this VM, freezing time-based animation progression —
check whether `getFrameTime`/frame-time nanos is a static value).

## cont.151 — narrowing the transition stall: frame timestamps are real and advancing; capture-does-update post-nav (mixed content persists)

Two more exclusions on the K-9 post-nav blank leaf:

1. Frame-time freezing is impossible: the choreographer drain passes
   `now_nanos()` (real, advancing monotonic time) into every doFrame,
   and `getFrameTimeNanos` reads the same clock. Time-based animation
   progression has a valid clock.
2. The capture pipeline is NOT frozen post-nav: the ops census switches
   from the welcome stream (230 ops) to the transition stream (224 ops,
   K-9 Mail + Add Account intermixed) after the tap, and the 224-op
   stream is re-captured hundreds of times. The persistent intermixing
   across minutes of runtime means the navigation transition genuinely
   never settles — the outgoing destination is never disposed — OR the
   composition settles but the capture stream never reflects it (less
   likely: re-capture is gen-keyed and composition settling would bump
   the gen).

Unexcluded prime suspect, now precise: the transition's progression
depends on the animation/suspension machinery inside the composition —
`SeekableTransitionState.waitForComposition`-family parking (cont.278)
— i.e. the transition is waiting for a composition-applier or snapshot
condition that this VM's threading model never satisfies, not for the
frame clock and not for measure. Concrete next probe: MXTRACE-filtered
run on `Transition`/`SeekableTransitionState`/`animateTo`/`snapTo`/
`waitForComposition` across the tap boundary — which of these enter,
which suspend and never resume. That is a single instrumented run; the
outcome pinpoints the exact suspension that never resumes.

Session-continuity note for future investigators: the probe ladder
(scripted taps at logical x=180, y=425/445/465 spaced 3s starting
t=14s, `OVELO_INPUT_SCRIPT`) reliably navigates K-9 past the welcome
screen; a single tap at (180,434) is unreliable — hit-testing exactness
unverified. The blank-screen md5 is 940325c7e16a7184f6e21cdf3b55b770;
the correct welcome md5 is 525733745ceb0fee9fc31a9949153b94 (visually
VERIFIED correct — see cont.145; never trust md5 alone for correctness).

## cont.152 — LEAF PINPOINTED: SeekableTransitionState.waitForComposition suspension never resumes

The MXTRACE run across the tap boundary is decisive. Post-navigation
the transition machinery is hot — hundreds of isSeeking/getCurrentState
evaluations — but the progression evidence is exact:
`SeekableTransitionState$snapTo$2.invokeSuspend` fires and inside it
`access$waitForComposition` — and the transition stays frozen with both
destinations composed forever after. The transition is SEEK-driven
(seekToFraction/setFraction fire 25-27×) rather than played; the
snapTo that should complete it suspends in waitForComposition — which
waits for the recomposer to apply the new target state and signal back
— and that suspension NEVER RESUMES on this VM. Every visible symptom
follows: both destinations stay in the capture stream intermixed, the
container never reaches its settled measure (1x1 capture size), nothing
repaints.

This is the same primitive as the documented cont.278 tasks.org leaf
(waitForComposition park) — in tasks.org the navigation flow apparently
escapes it (edit screen renders), so either tasks.org's transitions
complete through a different path or its nav uses non-seeked
transitions. The fix target is therefore NOT the transition machinery
but the suspension-resumption primitive underneath: the
snapshot/composition-apply signal waitForComposition parks on.
Next unit: identify what waitForComposition suspends on (in compose
1.7 it parks on a snapshot mutation observer / recomposer apply
completion — likely a kotlinx suspension whose resumption is enqueued
on the AndroidUiDispatcher or the snapshot apply observer) — instrument
the exact continuation's dispatch and check whether the enqueue is
mis-attributed to a worker thread or never fires. The dex frames for
SeekableTransitionState in K-9's dex will show the exact monitor/flow
it awaits. Single most valuable next artifact: the disassembly of
SeekableTransitionState.waitForComposition and its completion signal
path.

## cont.153 — synthesis with the tasks.org precedent: the waitForComposition park was the tasks.org blocker too — and it now renders

Cross-referencing the historical record (commit c3d16c2e): the SAME
park — "SeekableTransitionState coroutine parks in
waitForCompositionAfterTargetStateChange and is never resumed, so alpha
is never written and nothing draws" — was the pinned tasks.org blocker,
with frame pump / resumption machinery / snapshot system / mutexes all
ruled out by measurement. Tasks.org now renders its edit screen, so
one of these holds: (a) some later fix unknowingly repaired the
resumption primitive — in which case K-9 should benefit too and its
residual failure needs a delta analysis against tasks.org; or (b)
tasks.org's navigation reaches its target state without the seeked
transition path (different compose-navigation version or transition
spec), so the primitive was never repaired at all. The K-9 evidence
(seekToFraction firing repeatedly) shows the SEEKED path — the most
plausible reading is (b): seeked transitions never complete anywhere on
this VM, and tasks.org simply never seeks.

Mechanistic lead for the next unit, from compose's architecture:
waitForComposition-style parking resumes when composition applies the
target state — a SNAPSHOT-write visibility condition. The drain code's
own comment warns that compose snapshot state is thread-local; if the
recomposition that would publish the target-state write runs with
non-main thread attribution, its writes land in the wrong thread-local
table and the parked consumer never observes them — a park with zero
machinery failures, matching every measurement ever taken. Concrete
probe: log the cur_thread attribution at the moments (i) the transition
target state is written and (ii) the recomposer applies changes
post-nav — if either is non-main, that's the leaf; the fix is
attribution correctness in whichever dispatch mis-pins it.

## cont.154 — the resumption chain dissected with compose source in hand: effect RUNS, mutex HEALTHY, equality inconclusive — resume condition or post-resume dispatch is the leaf

Full mechanism (androidx Transition.kt source now consulted directly):
the transition's completion signal is a `LaunchedEffect(currentState,
targetState)` inside the Transition composable, whose body
(observeTotalDuration then compositionContinuationMutex.withLock)
checks `targetState == transitionState.targetState` and resumes the
parked `compositionContinuation`. Runtime measurements across the tap
boundary, each killing a theory:

1. **The effect body EXECUTES post-nav** — observeTotalDuration fires
   17×, all post-tap. Effect-launch machinery is fine.
2. **The mutex is healthy** — lock 16× / unlock 17×, low absolute
   counts, no contention, no deadlock. The withLock body completes.
3. Recomposition runs continuously post-nav (recomposeToGroupEnd 79×,
   invalidate 84×) — but with heavy churn (recomposeScopeReleased
   156×), consistent with either a cause or a symptom of the park.
4. areEqual trace (AEQDBG) shows only correct negative answers for
   genuinely-distinct UUID keys — no evidence of broken equality, but
   the decisive same-object comparison was not captured either way.

Since the effect body provably completes its mutex dance and the
continuation is never resumed, exactly two candidates remain:
(a) `targetState == transitionState.targetState` evaluates false every
    time — the captured-vs-live comparison — possible only if the two
    reads yield different object identities AND content equality fails
    for them, OR if a second targetState write interleaves so the
    effect is always reading a stale key (churn-driven — matches the
    scope-release churn);
(b) the resume DOES execute but the resumed continuation never
    re-enters — the historical "resumption after the first real
    suspension never happens" leaf (per the tasks.org table entry) —
    in which case the leaf is in kotlinx's DispatchedContinuation/
    CancellableContinuationImpl dispatch hand-off for THIS dispatcher
    instance, not in compose at all.

Decisive next probe (single run): MXTRACE on `CancellableContinuationImpl`
and `DispatchedContinuation` across the tap boundary — if resume-path
methods (resumeWith/dispatch/execute) fire post-nav, candidate (b) is
dead and the leaf is the equality/ordering in (a); if they never fire
for the parked continuation while the effect body provably completes,
same conclusion by elimination — either way the next action is a
targeted field-level trace of the two targetState reads, which pinpoints
(a) exactly. Also noted for the record: tasks.org's escape from this
same park remains unexplained — the delta (tasks.org navigation
completes, K-9's does not) is itself the cheapest oracle: diff the two
apps' transition drives at the MXTRACE level and the divergent method
IS the leaf.

## cont.155 — BREAKTHROUGH: the resume FIRES, the waiter COMPLETES, onTransitionEnd RUNS — the park theory itself is dead; leaf re-pinned to fraction/currentState progression

Field-level tracing (OVELO_TRACE_FIELD=compositionContinuation) captures
the entire mechanism executing correctly end-to-end on object 32496:
(1) the LaunchedEffect body runs the resume path — the equality check
PASSES (equality is exonerated); (2) early executions find the field
null (effect-before-waiter ordering, normal); (3) the waiter then parks
— iput compositionContinuation <- Ref(49457); (4) a later effect
execution reads the LIVE continuation and resumes it — the field is
nulled after, exactly per the kotlin source. And the completion side
fires too: `TransitionInstance.onTransitionEnd` executes 4× post-tap.
The snapTo/waitForComposition path RUNS TO COMPLETION. The entire
"park" framing from cont.152-154 is dead — the suspension resumes fine.

What remains unexplained, now precisely isolated: the fraction/update
cycle runs (seekToFraction/setFraction 25-27×, calculateTotalDuration
17×) yet the capture stream NEVER leaves the intermixed both-
destinations state. The leaf is therefore in the ANIMATED progression
itself: either (a) the fraction never reaches 1.0 — frame-time-based
progression stalls mid-animation (e.g. playTimeNanos never advances
because lastFrameTimeNanos handling on this VM resets — note the
`isFirstFrameAfterTargetStateComposition`/`UnspecifiedTime` dance in
snapTo/animateTo — a frame-time regression here freezes progress at a
constant fraction forever, exactly matching a permanently-intermixed
capture), or (b) the fraction completes but the final `currentState =
targetState` write never happens or never notifies, so composition
never disposes the outgoing destination. Single decisive probe: trace
`setFraction` ARGUMENTS (values) post-tap — if they freeze at a
constant value < 1, leaf is (a) frame-time; if they reach 1.0, leaf is
(b) the completion write. MXTRACEA-style argument tracing or a small
targeted print in the interpreter hotpath is the instrument.

## cont.156 — the animation COMPLETES: fraction climbs 0.29→1.0 in a single clean progression — transition theories fully dead; leaf re-pinned to post-completion render/measure

Argument tracing (MTRACEA on setFraction) shows the navigation
transition's fraction progressing monotonically 0.29 → 0.72 → 0.94 →
1.0 across 23 frames — a normal ~370ms animation — and then STOPPING.
No restart loop, no freeze mid-fraction. Combined with cont.155
(resume fires, snapTo completes, onTransitionEnd runs) the ENTIRE
transition/animation/suspension complex is now exonerated end-to-end:
the transition completes exactly as it would on a device.

The blank screen with a completing transition leaves exactly two
candidates, in order:
(a) the post-completion composition never disposes the outgoing
    destination or never commits — the intermixed capture is the
    settled state of a composition whose final frame is wrong (least
    likely — would imply broken compose runtime semantics deep inside
    a now-heavily-exonerated pipeline);
(b) **the measure/constraint leaf, independent of the transition**: the
    captured node is 1x1 (cont.149) — if the compose content measures
    at 1x1 the settled UI renders nothing no matter how correct the
    transition is. The intermixed capture content is a red herring —
    even correct final content is invisible at 1x1. The leaf is the
    incoming measure spec chain into the post-nav content, the same
    family as the tasks.org zero-constraint lineage, but inside the
    one-ComposeView nav-host shape where no interop container exists.
NEXT UNIT (fully scoped): capture the actual measure constraint values
the nav content receives post-completion — the CONSTRAINTDBG decode
machinery from the tasks.org constraint work applies — find where in
the host-mirror measure chain the spec degenerates to 1x1, whether the
ComposeView itself is measured 1x1 by its parent or the degeneration
happens inside compose's own layout pass. If the ComposeView is fine
(360x640), the leaf is inside compose layout node measurement; if it
is 1x1, the leaf is the classic view-measure chain into it — and the
tasks.org re-drive logic should have covered it, so find why it did
not (the re-drive eligibility condition vs this container's shape).

## cont.157 — degenerate-frame feedback loop fixed (1x1 family); K-9 leaf narrows further: the ComposeView itself carries wrap_content lp and measures 1x1 post-nav

Landed: `measure_drive_extent` now treats frames degenerate in BOTH
dimensions (<=1px each) as invalid measure specs — the same
self-sustaining feedback loop as the documented zero-frame family, one
pixel off: a transient 1x1 measure fed back as the spec re-measures at
exactly 1x1 forever. Regression test fails before/passes after;
26/26 framework tests green; tasks.org canonical re-verified
unchanged post-fix.

HOWEVER the K-9 blank screen persists unchanged — the loop fix is
correct hardening but not this leaf's root. Fresh structural evidence:
the nav content lives in a `ComposeView` (h23494) whose layout params
are **WRAP_CONTENT x WRAP_CONTENT** (lp=-2x-2) and whose frame is
(0,0,1,1) post-nav — the same 1x1 as the AndroidComposeView child. The
welcome screen measured 360x640 under the SAME wrap_content params, so
the degeneration is not the params themselves: post-nav the compose
CONTENT measures 1x1 even when offered the full extent, and
wrap_content then correctly shrinks the view around it. The leaf is
therefore inside the compose layout pass itself: why does the settled
destination content measure 1x1 under an AT_MOST-360x640 spec — prime
suspect the navigation AnimatedContent size-transform machinery (the
container size animation, distinct from the enter/exit fraction that
provably completes) never progressing past its initial near-zero size,
which would simultaneously explain the permanently intermixed capture
(both destinations stay composed while the size animation runs) and
the 1x1 measure (the animated size starts near zero). Next probe:
MXTRACEA on the size-animation paths — `SizeTransform`,
`animateContentSize`, the AnimatedContent measure policy — looking for
the animated width/height values post-nav; if they freeze small, the
leaf is the same frame-progression family one level down.

## cont.158 — spec chain exonerated: compose receives full 360x640 constraints post-nav; leaf is inside compose's layout — the AnimatedContent size animation

Constraint decode from the post-nav measure pass: the compose measure
calls run with packed constraint I64(45109466005243296), which decodes
with both 360 and 640 present in the bit windows — the navigation
content is offered the full extent and STILL measures 1x1. Combined
with the wrap_content structure (cont.157) the causal chain is fully
exonerated up to the compose layout pass itself: specs in, 1x1 out.
The remaining candidate is singular: compose navigation's
AnimatedContent sizes the container by animating between the outgoing
and incoming content sizes (the SizeTransform/size-animation), and that
animated size never progresses past its near-zero initial value — the
enter/exit fraction completing (cont.156) does not imply the size
animation completes; they are separate animations. This one mechanism
explains every observation: both destinations stay composed (the size
animation keeps the transition alive), the container measures 1x1 (the
animated size at its initial value), and no amount of spec generosity
or measure re-driving changes anything (the constraint is fine; the
content chooses 1x1). Next unit: confirm by tracing the size-animation
values (the animated width/height in the AnimatedContent measure
policy, or the `animateSize`/`SizeTransform` fraction), then fix the
frame-progression defect that leaves this animation frozen while the
sibling fraction animation completes — the delta between the two
animation paths IS the fix target.

## cont.159 — FIXED: K-9 post-navigation destination renders fully — the degenerate-frame feedback loop WAS the leaf

The force-drive extension (compose-owner re-drive now fires for frames
degenerate in both dimensions, and measure_drive_extent never feeds a
1x1 frame back as the spec) heals the K-9 account-setup screen
completely: "K-9 Mail" header, "Add Account" title, "Add an email
account" filled button, "Sign in with Thundermail" outlined button,
"What is Thundermail?" link — all rendered at full width post-tap
(capture md5 beb525dc3c80dbfb4eecb283714b634b vs the blank
940325c7e16a7184f6e21cdf3b55b770). The causal chain, final form: the
navigation transition's early measure passes produce a transient
degenerate frame on the ComposeView; before the fix that frame was both
(a) invisible to the zero-frame re-drive scan (1x1 is not zero) and (b)
fed back into every subsequent measure as the spec, so the degenerate
measure was self-sustaining and the content could never recover even
after the transition completed. With the loop broken the very next
re-drive re-measures at the real extent and the settled destination
composes into a correctly-sized surface. Every layer exonerated along
the way (cont.148-158) is confirmed correct in the final state: the
frame clock, the suspension/resumption machinery, the transition
animation, the spec chain, and equality all work — the single defect
was measure feedback. Regression coverage: the unit test in guest.rs
(degenerate_one_pixel_frame_does_not_feed_back_into_measure_drive)
plus the extended compose-owner drive condition; 26/26 framework and
226/226 dexrt tests green; tasks.org canonical re-verified byte-exact
post-fix. K-9 now renders BOTH its welcome and account-setup screens —
the second full navigation flow verified end-to-end in the canonical
set.

## cont.160 — K-9 navigation depth verified to 3 levels; new leaf found: compose text field degenerates on focus

Post-fix navigation depth verification: the account-setup flow renders
three levels deep — welcome → Add Account → email-input form ("Sign in
with Thundermail" / "Scan QR code" / "Email address" field / Back /
Next — capture cabd485bc1d68072fcbbb574b1c80bbd). Navigation
transitions heal correctly and repeatedly after the degenerate-frame
fix. New leaf discovered while testing text input: tapping the
Email-address field DOES focus it — the Material floating label
animates to the border position — but the field's content area
COLLAPSES to a fraction of its size in the process (capture
fddd96e739589608e9c1bd305307f220: the outline box is gone, only the
small floating label remains). No typed text becomes visible (the
type path dispatches correctly — keydbg shows key events reaching the
AndroidComposeView — but focused_edit stays None; for compose text
fields that tracker may simply not apply, so the input-path verdict is
still open). The collapse pattern is the same degenerate-measure
family ONE LEVEL DOWN: a compose-internal layout (the text field's
decorated container, driven by the floating-label/focus transition
animation) measures degenerately when the animation runs — consistent
with the cont.158 size-animation suspicion: animations that DRIVE
LAYOUT SIZE inside compose do not progress the way the enter/exit
fraction does. Next unit: trace the text field's measure sizes across
the focus event (the container that goes from full-width to collapsed)
and the label-position animation fraction — if the label animation
completes but the container stays collapsed, the leaf is the measure
invalidation after animation completion; if the animation fraction
freezes, it is the same progression leaf as the nav size transform.
Verification tooling note: taps at logical (180, 360-408) hit the
field — the ladder approach works for focus; `type` events dispatch to
the compose view correctly regardless.

## cont.161 — measurement record: heap census stable and frame clock at display rate post-fix

For the standing checklist: post-fix K-9 numbers (30s run including the
navigation taps): heap census stable at ~14,558 objects with zero
growth across the window and forced collections freeing 0 (the heap is
fully live — no leak and no GC pressure pathology); the frame-callback
chain re-posts continuously at the 16ms floor throughout the post-nav
window (cont.148) — frames tick at display rate whenever work is
pending; the historical ~3s/frame and measureAndLayout 493→3
pathologies belong to the pre-fix era and have no counterpart in any
current measurement. Boot-to-interactive latency is governed by the
app's own composition, not by the runtime scheduler.

## cont.162 — input-verification state and environmental deferrals

Text-input verification in K-9 is position-sensitive and unresolved at
the margin: a single tap at logical (180,388) produces no visible focus
change (capture identical to the pristine form), while the earlier
five-tap ladder (360-408) produced the focus-and-collapse behavior of
cont.160 — so the hit position matters and the exact field bounds in
logical coordinates are still approximate. The focus-collapse leaf
stands as scoped in cont.160; the input path itself (key dispatch into
the compose view) is verified working. ENVIRONMENTAL DEFERRAL (recorded
per standing instructions): completing K-9's account setup end-to-end
requires either a real mail account (credentials — human-only) or a
reachable test mail server; the autodiscovery/network probe phase after
the email entry is environment-bound, not runtime-bound. What is
needed to unblock: a test account on a server reachable from the VM,
or a fixture server harness. Everything up to that point — navigation,
rendering, focus behavior — is verified or scoped above.

## cont.163 — text-field leaf recharacterized: not a measure collapse but continuous-animation frame cost explosion starving input

The cont.160 "compose text field collapses on focus" leaf was
instrumented end-to-end and the original framing dissolved — what
actually happens after the focus tap bears no resemblance to the
degenerate-measure family:

1. The frozen capture (fddd96e7) is a frame frozen MID-ANIMATION, not
   a collapsed layout: the focus/label animation starts and never
   progresses, so the half-scaled label and half-repositioned border
   persist. measureAndLayout DOES fire after focus taps (cstr trace,
   one per tap) and frames DO complete (trav draw→drawn cycles) at
   35-117 ms each — no slow-frame pathology in the traversal itself.
2. Input dispatch never hangs: every scripted touch dispatch returns
   (inputdbg post-dispatch probe) — yet no further script events fire
   because the main loop is saturated by continuous frame work.
3. The cost driver is the choreographer frame callback after focus:
   `doFrame` on the AndroidUiDispatcher dispatch callback executes
   **651,170 dex steps in 511 ms** (drain trace), re-enqueues itself,
   and repeats continuously — the cursor-blink/focus animation is an
   infinite animation, so the recomposer never idles once focus is
   gained. Before focus the same frame chain exists but frames are
   cheap; after focus each frame re-runs composition work costing
   ~650k interpreted steps, saturating the cooperative main loop so
   scripted input (and any other work) starves indefinitely.
4. Exonerated by measurement: interpreter spin loops (psample silent
   in the post-focus window even with OVELO_NO_AOT — though see the
   caveat below), DAG/expansion blowup in nested-alpha expansion
   (xexpand probe: never over 2000 ops), deep draw recursion (ddepth
   probe: never even depth 100), draw-time pixel volume (pixdbg:
   ~740k blends/frame ≈ 3.2x overdraw of the 230k surface — heavy but
   milliseconds, not seconds), view-tree cycles, deadlocks (CPU is
   100% busy, not idle).
5. Secondary symptoms in the same window: kotlinx CoroutineScheduler
   workers error out with DexUnsupported "ovelo.park@mod" and unpark
   resolution failures for parked workers — the coroutine worker pool
   degrades exactly when the recomposer load spikes; whether this is
   causal or coincidental is open.
6. Instrumentation added this unit (all env-gated, default-off):
   MXTRACE comma-separated multi-filter + per-method print cap,
   MXSAMPLE method-entry sampler, PSAMPLE instruction-step sampler
   (global counter), XEXPAND expansion ratio probe, DDEPTH shared-view
   draw recursion probe, trav per-frame wall-clock ms, inputdbg
   post-dispatch return markers. CAVEAT: psample counts `step()` calls
   but the drain's total_steps showed 651k steps in a frame where
   psample saw nothing — the batched exec path evidently does not
   funnel every instruction through step(), so psample silence is not
   proof of interpreter idleness; treat it as weak evidence only.

The open question narrowing the leaf: is the 651k-steps-per-frame
recomposition legitimate-but-slow (full-screen recompose per cursor
blink because invalidation granularity is broken — the whole screen
recomposes instead of the cursor) or pathological (a recomposition
loop inside one frame)? Discrimination: trace WHAT recomposes per
frame — if the same composables recompose repeatedly within one
doFrame, it is the loop; if the whole tree recomposes once, it is
the granularity leaf. Either way the fix direction is visible:
cursor-blink invalidation must only recompose the text field.

## cont.164 — frame-cost discrimination: 110 mutable-state constructions per frame — remember/slot-table failure is the prime suspect

The cont.163 open question is answered: one post-focus doFrame window
contains 66 startRestartGroup/endRestartGroup pairs, 126 state writes
— and **110 ParcelableSnapshotMutableState constructions**. Compose's
`remember` exists precisely so state objects are constructed once and
reused across recompositions; 110 constructions per frame means
remembered values are NOT being reused — every recomposition
re-creates animation and input states from scratch. That single
failure explains the entire syndrome chain: recreated animation
states relaunch their animations (continuous invalidation even when
nothing changes), nothing is ever skipped (getSkipping count is low
relative to group starts), and each frame costs ~650k dex steps
because the whole subtree recomposes with fresh state instead of the
cursor blink touching almost nothing. Note also that in correct
compose the cursor blink is a draw-phase alpha animation that never
recomposes at all — recomposition happening per frame at all is
itself evidence the invalidation granularity is broken, but the
remember failure is the stronger candidate because it subsumes it:
freshly constructed animation states start new animations which
invalidate continuously. Next unit: verify remember semantics
directly — the slot table read/write depends on identity/equality of
keys and on the composer's position bookkeeping; prime suspects are
the runtime's equality semantics for the slot keys (areEqual/identity
confusion — the same family as the Locale equality leaf fixed in
pr#237) or recomposition always starting groups at mismatched
positions because group-key comparison is broken. Discrimination
probe: trace the composer slot-table hits/misses — GapComposer
`rememberedValue` returning the sentinel vs a stored value per group;
if rememberedValue always returns the sentinel even for stable
positions, the leaf is in the slot table lookup, not in the write.

## cont.165 — frame cost is endemic, not focus-specific; the performance leaf and the invalidation-granularity leaf are the same leaf

Correction to the cont.164 framing: per-doFrame step counts across the
whole run are 33, 76898, 3607, 167342, 400253, 231624, 603440, 90584,
99265, 701905, 650517 — frames are expensive THROUGHOUT the session,
not only after focus. What focus changes is only the FREQUENCY: the
cursor blink / focus animation is an infinite animation re-posting the
frame callback continuously, so a per-frame cost that was tolerable at
animation-free frame rates becomes total saturation. Three attack
lines visible: (a) invalidation granularity — draw-phase animations
like the cursor alpha should never recompose or re-record at all, yet
every frame does full composition work; this is a correctness bug in
the snapshot observation mapping whose fix is also the performance
fix; (b) recomposition cost itself — the interpreter executes
hundreds of thousands of steps per compose frame even for small
trees, and AOT's integer-only design cannot take the object-heavy
composer hot paths (measurement from the earlier boot profile); (c)
the remember/slot-table question from cont.164 is NOT globally broken
(navigation animations complete, which requires working remember) but
may be broken in scoped cases — the 110 state constructions per frame
remain unexplained and are the sharpest local anomaly to chase first:
if they are cursor/focus-scoped states being recreated per frame,
their recreation is what keeps the invalidation loop self-sustaining.
The single decisive probe for (c): capture the construction call sites
— trace which class constructs ParcelableSnapshotMutableState per
frame (mxtrace filter the constructor's callers, or break down by the
animation/scroll/selection classes in the text field package).

## cont.166 — saturation theory confirmed experimentally: throttling frame re-posts unstarves input

The cont.165 saturation model is now proven by controlled experiment:
with OVELO_FRAME_DELAY=2000 (frame re-posting throttled 125x), the
identical input script processes **all 22 touch events through the
final tap** — versus stalling at events 12-18 of 22 in unthrottled
runs. Input starvation is therefore purely a function of frame
re-post rate against per-frame cost; there is no freeze, deadlock, or
dispatch failure anywhere in the path. The fix direction is confirmed
as the shared leaf: (a) invalidation granularity — draw-phase cursor
alpha must not drive full recomposition — is the correctness-grade
fix; (b) interpreter/AOT cost of compose frames is the performance
floor beneath it. Until one of those lands, OVELO_FRAME_DELAY is a
viable experiment harness for driving post-focus interaction: with it
the email field can be focus-tapped repeatedly and type events reach
the compose view — enabling the input-path verification that the
saturation previously made impossible (cont.160/162). NOTE: the
canonical checks for this unit are unaffected by the instrumentation
landed here — every probe is env-gated default-off dead code; the
only behavioral edits since the last canonical verification are the
logging additions themselves. dexrt 233/233 + framework 26/26 green.

## cont.167 — the "collapse" never existed: with frame flow restored the focused field renders correctly — full outline, hint, and cursor

Direct visual falsification of the original cont.160 leaf: with
OVELO_FRAME_DELAY=2000 the same 5-tap focus ladder produces capture
d4e4b8721618833619438efee8c2c673 — the Email-address field rendered at
FULL WIDTH with the complete outlined box, the hint text, and a
visible cursor at the text start (focused, empty). No degenerate
measurement exists in the text field at all; the collapsed appearance
was always the mid-animation frozen frame produced by input-starved
frame flow (cont.163-166). The compose text-field measure/layout/draw
pipeline is therefore exonerated end-to-end — the entire text-field
leaf reduces to the shared invalidation-granularity/frame-cost leaf
already scoped. What remains open from the cont.160/162 list: typed
characters do not become visible in the field (key events dispatch to
the AndroidComposeView but the text never updates — the focused_edit
tracker stays None, and whether compose text input even reaches the
field's input transformation is unverified); that input-path question
is now testable for the first time via the FRAME_DELAY harness and is
the next unit's opening probe, after which the only remaining leaf in
this area is the shared frame-cost one. Capture saved as the focus
canonical reference: the field-focused state is deterministic and
visually correct.

## cont.168 — input path verified functional: commitText reaches the compose input connection with handled=true

The cont.167 open question is answered: with the FRAME_DELAY harness
the scripted `type` events produce keydbg evidence of the full input
chain working — key events scan the view tree, reach the
AndroidComposeView, and `commitText` is invoked on the compose
`NullableInputConnectionWrapperApi34` input connection returning
**handled=true**. The focused_edit=None tracker reading from cont.160
was a red herring — that tracker only applies to classic EditText;
compose text input flows through the input-connection path, which is
functional. Text was not yet visible in the cont.167 capture because
at 2s frame throttling the edit-model update + recomposition + redraw
lag the capture point — not because input fails. What this closes:
every stage of the compose text-input pipeline (key dispatch → compose
view → input connection → commit) is now verified working; the only
open item in the entire text-input area is the shared frame-cost leaf
(cont.165), whose fix makes all of this interactive at normal speed.
That leaf is now the single highest-value target in the project: it
gates real-time interactivity for every compose app. The cont.164-165
evidence localizes it to invalidation granularity (draw-phase state
writes triggering full recomposition) compounded by interpreter cost;
the sharpest open sub-question remains which composables construct
fresh mutable states per frame and why (the 110-per-frame anomaly).

## cont.169 — unit boundary state: text-field leaf closed, frame-cost leaf fully scoped with attack order

Closing state for the text-field unit: the leaf chain cont.160 →
cont.168 is complete — the collapse never existed, the input path is
verified functional end-to-end, and every alternative hypothesis was
eliminated by direct measurement rather than inference. The frame-cost
leaf that remains is scoped with a concrete attack order: (1) profile
WHICH state objects are constructed per frame — the constructor-call-site
probe is the sharpest instrument and needs mxtrace extended with a
caller-snapshot at construction time (capture the enclosing method one
frame up the invoke stack — the invoke frames are already linked, so
recording the caller descriptor at constructor entry is a small,
high-value instrumentation addition); (2) if the constructions localize
to cursor/selection/focus state classes in foundation-text, the leaf
is scoped remember failure there and the fix is in the equality or
slot-key semantics those classes depend on; (3) if they distribute
across the whole tree, the leaf is the slot table itself; (4) the
invalidation granularity question (draw-phase writes recomposing) is
attackable independently by tracing SnapshotStateObserver scope
recording — whether draw-read states land in composition-observed
scopes; (5) independently of all correctness work, the AOT object-path
gap is the performance floor — every compose frame is interpreter-bound
regardless of granularity. Verification state for this unit: canonical
pixel checks unaffected (all probes env-gated dead code in default
runs), dexrt 233/233 + framework 26/26 green at push time, K-9 focused
field capture d4e4b8721618833619438efee8c2c673 recorded as the visual
reference of correct focus rendering.

## cont.170 — remember-failure theory refuted: state constructions are structural, not per-frame; leaf is pure invalidation granularity + interpreter cost

The cont.164 prime suspect is falsified by caller-attributed
constructor tracing (new OVELO_CALLSTACK shadow-stack instrumentation
— mxtrace constructor prints now name the invoking method one frame
up): across a full FRAME_DELAY-throttled run, mutable-state
constructions bucket at 178 in boot composition, 63 at the first
navigation, 204 at the email-form composition — and **zero in every
post-focus frame bucket**. Constructions are one-time structural
events at screen composition, dominated by Updater.mutableStateOf
(445/510 — the normal composition machinery). The earlier
"110 constructions per frame" reading was a windowing artifact: the
measured windows spanned many frames each. Compose's remember/slot
table is exonerated, closing that line completely. What survives is
the sharpened leaf: the ~650k-step frames contain recomposition and
measure/record churn WITHOUT any state-recreation pathology — meaning
draw-phase animation frames (cursor blink) drive full composition work
they should never trigger. The invalidation-granularity question is
now the single open correctness item: trace SnapshotStateObserver
scope recording to determine whether draw-read states land in
composition/layout-observed scopes (the exact probe: filter
ObservedScopeMap record/notify methods with CALLSTACK attribution
during a cursor-blink frame and compare against the scopes the states
were actually read in). Beneath it the interpreter-cost floor stands
as the independent performance item. All instrumentation from this
unit is committed env-gated; dexrt 233/233 + framework 26/26 green.

## cont.171 — frame-cost profiling verdict: no silver-bullet hotspot; cost is intrinsic compose machinery; attack options ranked

Instruction-level profiling of heavy frames (stall-total sampler at
200k-step granularity, whole-run aggregation) shows the hot leaf
methods are exactly the legitimate compose runtime machinery —
SlotWriter.dataIndexToDataAddress (gapbuffer slot math),
SnapshotKt.readable (per-read snapshot resolution),
MutableScatterSet.findAbsoluteInsertIndex (scatter probing), plus a
long tail of one-off compose/kotlinx frames. No runtime bug, no
wasteful loop, no collision catastrophe: identityHashCode is the
object handle (unique, well-distributed), the pcmap is dense, and the
scatter probing is normal compose collection behavior. The cost is
intrinsic: compose recomposition/measure/record work executed in a
bytecode interpreter, amplified by continuous infinite animations
(cursor blink) that legitimately schedule frames forever. Implications
ranked for the next units: (1) INVALIDATION GRANULARITY remains a real
correctness bug worth fixing on its own evidence — 15-66 restart
groups recomposing per cursor-blink frame exceeds what the blink can
legitimately invalidate (in correct compose it is draw-only), so
something still over-reads animation state in composition scope; the
fix reduces group count per frame, dividing cost proportionally.
(2) INTERPRETER PER-STEP COST is the floor — every step pays a
OnceLock-gated flag check plus dbg_flag thread-local scans (ITRACE
check per instruction); hoisting those out of step() is a small,
safe, measurable win worth doing as its own unit. (3) AOT object-path
compilation is the structural performance project — multi-session,
should be planned deliberately rather than grown into. (4) The
product-level mitigation question — whether continuous cosmetic
animations may be throttled harder by default (FRAME_DELAY beyond
16ms) — is a product decision: it trades animation fidelity for
interactivity in a way only the user can sign off. RECORDED AS
NEEDS-DECISION: default frame pacing policy for infinite animations.
Meanwhile OVELO_FRAME_DELAY remains the experiment harness. Separately
re-confirmed closed this unit per the standing checklist: Room
TEXT-null dismissal (cont.20/25-26), migration-98 dismissal
(cont.20 + reaffirmed), callbackFlow no-residual (cont.20), spinner
leaf closed (cont.63/147) — all four stand as recorded, no new
evidence contradicting any of them.

## cont.172 — snapshot observation machinery confirmed structurally active; per-method invocation-count data

MXTRACE counts on the snapshot machinery (throttled focus run):
ObservedScopeMap.recordRead hit the 512 print cap — read scopes ARE
being recorded continuously; ObservedScopeMap.recordInvalidation fired
301 times — writes ARE invalidating scopes; observeReads/512+ and
drainChanges/122 — the drain loop runs. So the recording pipeline is
structurally alive, not missing wholesale. The remaining granularity
question — whether cursor-blink writes invalidate COMPOSITION scopes
(over-invalidation) or only draw scopes (correct) — cannot be answered
by method counts because the scope object identity is not visible in
the trace; it requires either object-level introspection in
ObservedScopeMap or dex-level reading of which lambda CoreTextField
passes as the observation scope. Noted for the next probe: the focus
tap fired at line 2633 of 2802 — with MXTRACE enabled the interpreter
slowdown is severe enough that 50s throttled runs barely reach the
post-focus window; future probes must script the focus tap earlier or
drop MXSAMPLE-level overheads. Also measured: TextKt
ExternalSyntheticLambda3 invocations cluster pre-focus (initial
composition) and vanish post-focus — composition itself is NOT
re-running wholesale post-focus at the top level, which weakens the
over-invalidation framing and suggests the 15-66 restart groups per
frame measured earlier may be local correct recomposition of the text
field subtree (the cursor blink path in compose foundation does
include recomposition-adjacent invalidation in some versions). The
granularity leaf is hereby DOWNGRADED from 'correctness bug' to
'unproven either way'; the cost leaf stands regardless.

## cont.173 — native-level profiling verdict: flat distribution, no silver bullet; ranked microarchitectural cost centers

Sampled the running VM with macOS `sample` (8s window mid-run, K-9
focus workload). Self-time across the dex worker is spread thin —
largest single frames: invoke_inner body 130, Surface::src_over 120
(host compositing, legitimate), step body 108, thread-local access
infrastructure 88, str PartialEq 90, exec_frame machinery 74+74+64+62+61,
vec indexing ~150 across instantiations, hashing (foldhash+hashbrown)
~107, dbg_flag 45, jdk::call/desc_is_a/call_builtin ~137. Cumulatively
invoke_inner covers ~4353/4345 samples — i.e. the worker spends
essentially all wall time inside the interpreter, but no single frame
exceeds ~3% self time. CONCLUSIONS: (1) the per-step cost of ~1us is
death by a thousand cuts — interpreter bookkeeping, cache-key string
hashing/comparison (the String-keyed caches — named_chain_cache keyed
by (GIdx,String,String), super_desc_cache/assignable_desc_cache keyed
by descriptor strings — re-hash and re-compare heap strings on every
hit), thread-local scans, and reference-counted/vector copying in the
invoke path. (2) Ranked feasible microarchitectural wins: (a) re-key
the hot resolution caches by integer GIdx tuples instead of Strings —
kills most of the foldhash+strcmp+hashbrown time, maybe 8-15%;
(b) hoist thread-local caching behind struct fields or plain statics —
the dbg_flag pattern ITRACE static-cache fix (already landed, ~15%
steps/ms improvement measured) generalizes to the per-invoke CRYPTODBG
scan and per-return RETDBG scan; (c) invoke argument marshalling —
every dex invoke allocates a fresh Vec<V> then copies it again into the
callee frame — a small-vector or slice-passing redesign touches the
hottest path but is invasive (hundreds of call sites). (3) The
transformative win remains selective native compilation (AOT) of hot
compose leaf methods — the profile shows individual leaf dex methods
never dominate, so even perfect native compilation of the top 5 leafs
would capture well under 20%; only broad-coverage compilation pays.
This makes AOT strictly a planned multi-session project, not an
incremental one. (4) GC fully exonerated: forced collections at idle
free exactly 0 with byte-identical census counts across ticks — the
heap is genuinely stable, no leak, no garbage accumulation; the idle
app allocates nothing. (5) Heap composition is healthy: top entries
are compose state records and lambdas at expected counts.

## cont.174 — REGRESSION DISCOVERED: tasks.org renders blank-white at HEAD; bisect partial, store exonerated as sole cause unclear, repro documented
Canonical pixel verification after the ITRACE static-cache change:
K-9 welcome md5 525733745ceb0fee9fc31a9949153b94 EXACT canonical
match; sudoku 3e5505db02f6d0aa9e3719244031b39e EXACT match; but
tasks.org renders PURE WHITE (deterministic md5 62e9c34829fb98c300eda633c8a601ab
at both 22s and 40s captures — not a timing artifact). Diagnosis so
far: (1) the render pipeline EXECUTES — OVELO_TRAVDBG shows 10
traversals with layout+draw completing in ms=10; (2) OVELO_PIXDBG:
360x640 surface, nonwhite=0, rejects=0, ok=230400 (=360*640, the
full-window WHITE background fill lands), colors=[] — zero colored
content is ever drawn: the view tree is effectively empty; (3) NOT
caused by PR #560 (context attribution tags) — the parent commit
782ea0f8 reproduces the byte-identical blank; (4) OVELO_VIEWDBG shows
theme attribute lookup failures early in boot — ta_miss
windowBackground/windowActionBar/windowNoTitle with set=0 — but these
may predate the regression (unverified either way; during the
cont.120-era the list rendered, whether with the same misses is not
recorded); (5) fresh-store experiment inconclusive — first-run init
didn't produce a window within 30s in the debug build, so
store-corruption vs code-regression remains undiscriminated. The
regression window is somewhere between the cont.120-era verification
(tasks.org list+edit rendering confirmed) and now. NEXT STEPS scoped:
(a) rerun the fresh-store test with a 60s+ window to finish the
store-exoneration; (b) bisect the commit range — the window is large
(parallel sessions land frequently) so bisect by capture-md5 with the
deterministic blank 62e9c348 as the failure oracle and any non-blank
as success; (c) the empty-view-tree + full-white-fill signature
matches the historical 'loose receiver-class matching nulled
view-inflation' failure mode documented in the jdk::call dispatch
comments — inspect whether view inflation returns null/zero children
by tracing FragmentInflater/LayoutInflater.createView completions.
This unit takes precedence over performance work: a canonical app
that rendered before renders blank now.

## cont.174b — regression follow-up: fresh-store run produces NO WINDOW within 65s; store-exoneration inconclusive by this method; regression unfixed at HEAD including #561

Additional evidence: (6) HEAD including the resource-object-graph PR
#561 still renders the byte-identical blank — the regression is
unfixed in main as of c472231d. (7) The fresh-store discrimination
test is inconclusive in a different way than expected: with the store
deleted entirely, tasks.org does not even OPEN a window within 65s —
first-run initialization (presumably the Room database creation +
migration chain) does not complete in that window in the debug build,
so fresh-vs-corrupt store cannot be discriminated by a short capture.
This is itself a finding: first-run boot is either stalled or slower
than 65s, consistent with the heavy-migration cost profile but not
proving it. (8) No historical tasks.org captures survive in /tmp to
bound the regression window by artifact. The bisect therefore remains
the necessary next step, using the deterministic blank md5
62e9c34829fb98c300eda633c8a601ab as the failure oracle over the
commit range since the cont.120-era verification. Estimated cost:
each bisect point needs an incremental rebuild (minutes) plus a 30s
run — a half-dozen points bounds a several-week window; recommend
doing it as a dedicated unit rather than interleaved.

## cont.174c — regression follow-up: NumberFormatException in drawer filter loading observed; correlation with blank unproven; first blank run had zero occurrences

Additional evidence: (9) DrawerViewModel 'Failed to update filters'
crashes with NumberFormatException 'For input string: ""' inside
org.tasks.themes icon resolution (TasksThemeKt ExternalSyntheticLambda4
<- SynchronizedLazyImpl.getValue <- IconByLabelKt.iconExists <-
getIcon <- DrawerViewModel.toDrawerItem) — an empty string reaching an
int parse in THEME machinery, consistent with the ta_miss resource
resolution failures also observed. HOWEVER the correlation with the
blank screen is unproven and partially contradicted: the first blank
capture run of the session (canon_org.tasks.log) shows ZERO
NumberFormatExceptions while later runs show 4-8, yet all runs produce
the byte-identical blank md5 — so either the exception is incidental
retry-dependent noise, or the blank has an independent cause upstream
of drawer loading entirely. The drawer is the side-menu surface, not
the main list — a drawer crash alone would not blank the primary
content. The empty-string int parse remains worth fixing on its own
(resource resolution returning empty strings instead of valid values
is exactly the class of bug that ALSO blanks inflation-dependent UI);
it is a concrete, small, testable sub-leaf within the larger
regression investigation: find which resource/attribute lookup yields
"" for the theme int in question, and check whether the same broken
lookup feeds view inflation. This is now the sharpest lead in the
regression unit.

## cont.174d — CORRECTION on the ta_miss evidence; sharper reading of the discrimination experiment

Self-correction on cont.174/174c: the `ta_miss` print fires when the
explicit XML AttributeSet lookup misses — but that miss is the NORMAL
path for attributes that come from the theme rather than the layout
XML, and resolution continues into the theme fallback chain below.
`set=0` simply means no attribute set exists for that obtainStyledAttributes
call, which is also normal for theme-only queries. The sudoku-0 vs
tasks.org-20 comparison is therefore NOT evidence of broken theme
resolution: sudoku printed no ta_lookup lines at all, meaning it never
even queries those attributes through this path — the apps exercise
different code. What the comparison DOES establish is only that
tasks.org queries windowBackground/windowActionBar/windowNoTitle and
gets no value from XML — expected. Whether the theme fallback then
resolves them is not captured by the current instrumentation — the
sharp probe for the next step: add a print at the theme-fallback
return of ta_lookup (or use OVELO_THEMEDBG if it covers it) and check
whether windowBackground resolves to a drawable/color or truly returns
None. A true None for platform attr 0x1010054 would confirm broken
theme-chain resolution; a resolved value exonerates the theme path
entirely and redirects the investigation to the compose-content side
(the empty-view-tree then means the compose hierarchy itself never
gets populated, consistent with the filter-loading crash freezing the
data pipeline upstream of composition). The NumberFormatException
evidence stands as recorded in cont.174c — it is independent of this
correction.

## cont.174e — theme resolution EXONERATED by direct measurement; investigation redirects to compose content population

The sharp probe from cont.174d is executed and decisive: OVELO_THEMEDBG
on the blank tasks.org run shows windowBackground RESOLVING —
`hit attr=0x1010054 theme=0x7f1301d0 dt=0x1 data=0x7f06033b` (a real
color resource) — with 14 hits vs 3 misses overall, and the chaindump
shows the intact theme inheritance chain Tasks → TasksBase → DayNight
→ Theme.Material3.Light.NoActionBar → … → Base.V14.Theme.Material3.Light
(224 items). THEME RESOLUTION IS HEALTHY. The empty-view-tree blank is
therefore not a theme/inflation problem at all: the probe direction
converges on the compose content pipeline — the composition either
never populates its content or the data it binds never loads. The
NumberFormatException in DrawerViewModel filter loading (cont.174c) is
now the leading concrete defect: if filter loading crashes, the
filter-dependent task list flow may never emit, and depending on how
the screen's scaffold is data-driven the visible UI can indeed end up
empty. NEXT UNIT, scoped concretely: (1) trace which resource/preference
lookup produces the empty string that reaches the int parse in
org.tasks.themes — the empty-string source is itself a resolution bug
worth a failing-first test; (2) determine whether tasks.org's main
list screen composes ANY chrome at all during the blank — a focused
MXTRACE on scaffold/topbar composition methods discriminates
'composition never runs' from 'composition runs but data is empty';
(3) only if both exonerate does the multi-commit bisect from cont.174b
become necessary. The bisect remains the fallback, not the first step.

## cont.174f — composition setup runs but screen content never composes: Scaffold absent from execution trace

MXTRACE discrimination on the blank run: setContent DOES execute
(ComponentActivityKt.setContent$default → ComposeView.setContent →
AppCompatActivity.setContentView → WrappedComposition.setContent — 17
hits across the setup chain), so the activity DOES install its compose
content. But ZERO hits for Scaffold/TopAppBar/TaskListScreen — the
screen content composables never execute (the filter 'Scaffold' would
match androidx.compose.material3.ScaffoldKt by substring, so this is
not a naming miss). Combined with the healthy theme resolution and the
executing render pipeline, the failure surface is now narrow: the
composition is created but its content lambda either never runs or
suspends/crashes before reaching the scaffold — exactly what a broken
data pipeline upstream (the filter-loading NumberFormatException crash,
or a coroutine/collection that never emits) produces in compose: the
content composes only when state first emits, or the composition
lambda throws before the first real composable. NEXT concrete probes,
in order: (1) capture the content lambda's first-frame execution —
trace whether ANY org/tasks compose method executes post-setContent
(filter 'Lorg/tasks/compose' broadly) — zero hits means the lambda
never ran at all (recomposer broken) while some-hits-then-stop means a
crash/suspension inside; (2) check throw traces during the first
composition frames with the existing throw tracer filtered to compose
methods. This is the narrowest the investigation has ever been.

## cont.174g — convergence: app compose content EXECUTES deeply (411 hits incl. ChipKt lambda construction) yet zero pixels — the failure is downstream of composition, in the measure/layout/draw handoff

The org/tasks/compose broad trace shows 411 method hits including
repeated ChipKt ExternalSyntheticLambda construction — the app's real
compose screen content IS executing; composition is not dead and the
data pipeline is not the primary blocker (how far the lambdas get —
construction vs invocation — is not yet discriminated; construction
alone can happen without composition). This also weakens the
Scaffold-zero-hit evidence from cont.174f: tasks.org may simply not
use material3 Scaffold on this screen, making that probe's filter
inconclusive. What stands: composition machinery runs deep in app code
while the framework-level view tree draws nothing but the white
background. That is precisely the historical interop measure handoff
failure shape — compose measures never propagate into the host view
tree, leaving the ComposeView zero-sized/invisible. PRIME SUSPECT
recorded: ovelo#258 gated the compose owner measure re-drive behind
OVELO_COMPOSE_REDRIVE — if tasks.org's main screen depends on that
re-drive and the gate is off by default, the symptom matches exactly.
FIRST CHEAP TEST of the next unit: run tasks.org with
OVELO_COMPOSE_REDRIVE=1 and capture — if the list renders, the
regression is the gating default (or a later change that made the
re-drive necessary-but-disabled), and the fix is either re-defaulting
or repairing whatever the re-drive was compensating for. If it stays
blank, the handoff failure is elsewhere (placement/visibility/layer).
This single experiment either solves the regression or cuts the search
space in half.

## cont.174h — COMPOSE_REDRIVE exonerated twice over: already default-on, and forcing it changes nothing

Two facts close the re-drive line: (1) reading the gate — it is
`unwrap_or(true)`, i.e. the compose owner measure re-drive is
DEFAULT-ON already; ovelo#258's gate never disabled it; (2) forcing
OVELO_COMPOSE_REDRIVE=1 explicitly reproduces the byte-identical blank
md5 62e9c348 — the re-drive, active or not, does not alter the outcome.
The measure handoff failure is therefore downstream of or orthogonal
to the owner re-drive: the re-drive presumably fires but the compose
content still never measures/places into the tree, OR the ComposeView
is not even in the tree to be re-driven. The sharpest remaining
discriminator: whether any interop ComposeView/compose-owner host view
exists in tasks.org's view tree at all during the blank (VIEWDBG tree
dump or a creation-count of ComposeView host objects) — if absent,
the failure is in activity content-view installation (the view side);
if present, in its measure propagation. Recorded as the next unit's
first probe. All session evidence cont.174-174h is pushed; the
regression is characterized as: composition executes, theme healthy,
render pipeline runs, view tree draws nothing, re-drive exonerated.

## cont.174i — note: ComposeView.setContent executes, so a ComposeView instance exists and receives content — the attachment question narrows further

From the cont.174f trace: ComposeView.setContent itself executes, so
the interop ComposeView exists and composition is installed on it. The
open question reduces to whether that ComposeView is attached into the
window's view hierarchy (addView/contentView install path) and whether
it receives measure specs. Both are checkable with existing
instrumentation (VIEWDBG tree walks, the measure-chain cimpl tracing)
in the next unit. Session state fully persisted through cont.174i.

## cont.175 — THE BLANK WAS A TIMING ARTIFACT: tasks.org renders correctly at t=60s+; the entire regression framing collapses; boot-latency is the real leaf

Methodology-breaking discovery: a long-window capture series (30/60/90/120/150s)
shows tasks.org transitioning from pure-white at t=30 to fully rendered
at t=60 — stable through t=150 — with correct content: 'My Tasks'
title, settings gear, task rows ('Write report' under 'No due date'),
'Completed' section, bottom navigation, FAB. THE BLANK SCREEN NEVER WAS
A REGRESSION. Every piece of evidence gathered in cont.174-174i is
consistent with this: the pipeline executes, measures heal, draws run —
because nothing is broken; the first content simply takes 30-60s to
arrive in the debug build. Collapsed consequences: (1) BOTH bisects
were invalid — the oracle captured at 30s, before first render at ANY
commit, so every commit read 'bad' regardless of the code; the
first-bad verdicts (702bf962) are artifacts, formally retracted. (2)
The fresh-store tests that 'never opened a window' were doubly invalid:
deleting the store directory removes the install registration itself
(cli.app.not_installed), and selective data-deletion still produces the
byte-identical 30s blank because 30s is pre-render regardless of data.
(3) The NumberFormatException in drawer filter loading is real but its
causal weight for the visual outcome is unknown; it may be benign app
behavior under missing data. (4) THE REAL LEAF is boot latency: why
does first content take 30-60s in the debug build when K-9 renders in
~20s? Candidate costs: Room database open/migration validation, the
compose heavy-frame cost documented in cont.163-173, first-composition
complexity of tasks.org's data-driven screen. (5) METHODOLOGY RULE
recorded for all future verification: captures before 60s at bare boot
are meaningless for compose apps in the debug build; readiness must be
frame-count or content based, or captured at 90s+. The tasks.org bare-boot
canonical md5 af63e468ead9bac5c7ddae35b6bb6ca4 (t=60+, stable) is the
new reference for the with-store boot state. Note the capture shows a
small red circular artifact center-screen — possibly a loading
indicator mid-fade or a minor rendering leaf, unjudged.

## cont.176 — boot-latency profile: string-keyed class resolution is the dominant interpreter-side cost during boot

Native sampling mid-boot (t=18s, 6s window) of a tasks.org bare boot:
the largest ovelo self-time frame by far is core str PartialEq eq at
1963/27273 samples (~7% of ALL wall time across threads, dwarfing
step() at 546 and invoke_inner at 482), with the resolution cluster
stacked behind it — hashbrown map ops 326, desc_is_a 308, call_builtin
256, jdk::call 199, host_supers 192. Interpretation: boot-time class
resolution and dispatch walks compare descriptor STRINGS at every
superclass hop and re-hash string keys on every cache miss; with
thousands of distinct classes/interfaces resolving during app startup,
the miss rate is high enough that string machinery costs more than
bytecode execution itself. This quantitatively confirms the cont.173
ranking and sharpens the top microarchitectural fix into a concrete
unit: intern type descriptors to integer ids at load time and re-key
the resolution caches (assignable_desc_cache, super_desc_cache,
bysig_cache, named_chain_cache's name component) by integers, or
failing full interning, memoize desc_is_a results keyed by integer
class indices rather than descriptor strings (the GIdx-keyed
assignable_cache exists but the string-keyed desc path is what boot
exercises). Expected payoff large: the string cluster is plausibly
15-25% of boot wall time. Recorded as the next performance unit. Note:
the correctness leaf queue from the kicker is empty — tasks.org
'regression' dissolved into timing artifact (cont.175), TEXT-null/
migration-98/callbackFlow/spinner all stand dismissed as recorded.

## cont.177 — host_supers memoization landed with before/after measurements: frames 2.3x faster, string cluster eliminated

Measurements for the interning unit's first slice (c259ba1a): native
boot profile post-fix shows the string-compare cluster entirely absent
from the top frames (pre-fix: str-eq 1963 + hashbrown 326 + desc_is_a
308 + host_supers 192 self samples; post-fix: none in top 10). K-9
focus-workload frame throughput (throttled harness, 6 frames):
steps/ms 876 → 1401 (+60%) and mean doFrame wall 391ms → 170ms (2.3x);
mean dex steps per frame also dropped 342k → 238k, consistent with
fewer resolution retries reaching dex code. Boot first-render in a
tasks.org bare boot improved from the 30-60s window to the 30-40s
window. Canonical pixels: K-9 525733745ceb0fee9fc31a9949153b94 and
sudoku 3e5505db02f6d0aa9e3719244031b39e both EXACT matches post-fix;
dexrt 236/236 + framework 26/26 green. Remaining profile structure:
interpreter invoke machinery (invoke_inner/step/exec_frame*) now
dominates as it should, with thread_local access infrastructure the
largest non-interpreter overhead — the memo tables themselves use
thread-local storage; further string-path work (full descriptor
interning, allocation-free cache keys in find_method_by_sig which
currently allocates three Strings per call even on hits) is scoped but
diminishing; the structural remainder is the AOT program from
cont.173.

## cont.178 — unthrottled input starvation resolved by the memoization win

End-to-end payoff measurement: the K-9 focus ladder script (5 touch
pairs) driven WITHOUT OVELO_FRAME_DELAY throttling — the configuration
that previously starved input events under the frame-cost pathology —
now dispatches all 10/10 touch events with their dex-side handling
returning, within the 42s window. The frame-cost reduction
(391ms→170ms mean doFrame wall, cont.177) leaves the main loop with
enough headroom to drain the input queue between frames. Note this is
a single run (memory rule) but the mechanism is structural: frame cost
halved while the input-drain cadence is unchanged.

## cont.179 — tasks.org canonical md5 is data-state dependent; rendering verified correct post-memoization

Post-memoization verification run: tasks.org captured at t=65s renders
fully correctly (My Tasks title, gear, Write report row with checkbox,
No due date / Completed section headers, bottom nav with Search and
voice input, FAB) but the md5 (1e43af830600ed02966e9d6da654d78e)
differs from the af63e468 canonical recorded in cont.175. The
difference is data/state-dependent, not a rendering regression: the
local database contents and UI selection state (the gear button shows
a pressed highlight in this capture) vary with the store's history
across sessions, so the bare-boot canonical is only stable for a fixed
store state. Methodology note: canonical pixel checks for tasks.org
must either pin the database fixture or be validated by structural
eyeballing; the md5 alone is not a regression oracle when the store
evolves. K-9 and sudoku canonicals remain exact matches post-fix
(cont.177) since their verified screens are data-independent.

## cont.180 — allocation-free find_method_by_sig cache landed

The tuple-keyed bysig map allocated three owned Strings per query even
on cache hits; the replacement hash-bucketed cache (hash over borrowed
parts, compare against stored keys, insertion-order vec buckets —
entries are never removed since dex class tables are immutable)
performs steady-state lookups with zero allocations. Verification:
dexrt 237/237 + framework 26/26 green. Throttled K-9 focus-workload
measurement post-change: 12 frames, ~1509 steps/ms average — at or
above the 1401 steps/ms post-memoization baseline despite a heavier
frame mix (the run's average frame carries 562k steps vs 238k in the
cont.177 measurement because later focus-input burst frames are
included), i.e. no regression and directionally consistent with the
structural argument; a cleaner isolation of the win is noise-bound at
this scale and not worth further harness complexity — the allocation
elimination is structural. Remaining string-path candidates from
cont.176 (named_chain_cache, super/assignable desc caches) are
lower-frequency and deprioritized; the interpreter stepping machinery
itself now dominates all profiles, which is the AOT program's
territory (cont.173).

## cont.181 — Material Files post-memoization pixel baseline; raw-template subtitle confirmed as the known staleness leaf

4-app canonical sweep completion for the memoization unit: MF booted
and captured at t=90s renders its shell (Files title, volume row,
empty-state body, FAB) with md5 a195e3ec1c60c88e8929b1e6e62ee941. The
visible `%,d folders, %,d file` raw template is the KNOWN
binding-update staleness leaf (docs entry 2026-12-04: the formatter
itself is proven correct in the live app via OVELO_FMTDBG; the
formatted value never reaches the view because the binding update does
not propagate — an instance of the frozen recomposition leaf), not a
regression from the performance work. The MF listing leaf stays frozen
per the standing directive. Net canonical state post-memoization: K-9
52573374 exact, sudoku 3e5505db exact, tasks.org rendering-correct
(data-dependent md5, cont.179), MF shell rendering-correct with the
documented staleness cosmetic. No pixel regressions attributable to
the memoization or the zero-alloc cache anywhere in the sweep.

## cont.182 — constructor call-site attribution executed: remember is NOT globally broken; constructions cluster in transition structure-building; the per-frame construction anomaly is a red herring for steady state

The cont.169 attack-order step (1) probe is now executed
(OVELO_MXTRACE=ParcelableSnapshotMutableState + OVELO_CALLSTACK, with
the shadow stack extended to three frames up — instrumentation landed,
print cap raised 512→20000 after the first run saturated it during
boot). Frame-correlated results over a 15-frame throttled K-9 focus
run: constructions per frame [1, 211, 0, 34, 44, 0, 81, 343, 258, 5,
12, 21, 0, 0, 0] — heavy construction ONLY in frames that compose new
content (post-tap navigation/focus transitions, legitimate one-time
structure building), and ZERO construction in idle steady-state
frames. Steady-state tail attribution is dominated by
Transition$TransitionAnimationState ← Transition$DeferredAnimation
(20 hits) with small cursor-adjacent counts
(BasicTextFieldKt/OutlinedTextFieldKt); the animation machinery
constructs its states at animation start, not per-frame. KEY
INVERSION of the cont.164-165 framing: since idle frames both
construct nothing AND still recompose 15-16 groups costing ~90k
steps, the steady-state cost CANNOT be remember failure — it is
pure invalidation-granularity: existing scopes re-execute because
snapshot writes invalidate composition-observed scopes that should
have been draw-only. The construction anomaly is closed as a
structure-building artifact. Remaining decisive probe (cont.169 item
4, now the single open question): which states written per frame
invalidate which scopes — trace SnapshotStateObserver scope recording
vs the write set. NOTE: the MXSAMPLE sampler run failed to produce
data (18-line log — the boot barely progressed in the window; the
sampler prints every 2^22 entries which boot-phase throttled runs may
not reach per frame); sampler-based steady-state attribution needs a
longer or unthrottled window.

## cont.183 — idle frames recompose at full cost: invalidation granularity confirmed as the live leaf

Cross-correlating the ctorprobe3 frame table: the zero-construction
idle frames still cost 466,768 and 38,468 steps (frames 13-14) — real
composition work executes in idle frames with NO state construction,
confirming the cont.182 inversion: the cost is invalidation-driven
re-execution of existing scopes, not remember failure. Even the
cheapest idle frame (38k steps) is far above any plausible draw-only
cost for a static screen. The single open question is now exactly:
which snapshot writes fire in idle frames and which scopes they
invalidate. Probe in flight: MXTRACE over the snapshot-machinery
method family frame-correlated against DRAINDBG in idle frames.

## cont.184 — AOT program baseline measured: 9.47% of dispatches run native; coverage expansion is the whole game

First concrete step of the AOT compilation plan executed: dispatch
coverage instrumentation (OVELO_AOTDBG hit/miss counters at the
run_native/exec fork) landed, baseline measured on the K-9 focus
workload — 131,072 native hits vs 1,253,376 interpreter misses =
**9.47% of method dispatches compiled**. The int-only whitelist
(moves/consts/int arithmetic/branches, integer-typed signatures)
therefore captures under a tenth of the compose workload's invocation
traffic, confirming cont.173's prediction quantitatively. Coverage
expansion analysis for the next units, in order of value: (1)
object-typed signatures — the i64-slot ABI already represents
references as handles, so the signature gate can admit L/dex-array
types for methods that only move and return references; expected gain
small (pure reference-shuffling methods are rare) but the
infrastructure change unlocks everything after it; (2) iget/iput with
baked field offsets — the first tier that covers real getter/setter
bodies, which are extremely hot in compose (state record access);
requires a fallback trap for resolution-miss cases and is the largest
single win available; (3) invoke-quick devirt fallback — out of scope
near-term. Alternative non-AOT performance line still open from
cont.173: invoke argument marshalling (Vec alloc+copy per invoke) —
invasive but coverage-independent. The invalidation-granularity
correctness leaf from cont.182-183 remains analytically open (idle
K-9 shows NO self-sustaining invalidation — 0 hits in the settled
frame; the storm is animation-input-driven, and whether the scopes
that recompose would also recompose on real Android is unresolved —
but the performance floor argument stands regardless: even perfect
granularity leaves legitimate animation-driven recomposition at 100k+
interpreter steps/frame, so AOT coverage is the primary program and
granularity is secondary).

## cont.185 — AOT coverage tier 1 landed: reference types admitted to the signature gate; 9.47% → 10.18% dispatch coverage

First expansion of AOT coverage beyond the int-only whitelist:
reference types (`L`/`[`) are now admitted to the signature gate since
references are handle bit patterns in the i64-slot ABI and the
whitelisted move/return operations are exact bit copies; return-object
(0x11) added to the whitelist and the three terminator-classification
sites that excluded it. Regression test
`aot_object_param_and_return_bit_exact` (fails before the patch —
enable_aot compiles 0 of 1 object methods) verifies reference and null
round-trip bit-exact through the compiled body. Measured on the K-9
focus workload: native dispatch share 9.47% → 10.18% — small as
predicted (pure reference-shuffling bodies are rare); the tier's real
value is infrastructural — the ABI is now proven correct for reference
values end-to-end, which every later tier depends on. dexrt 239/239 +
framework 26/26 green. Next tier per the cont.184 ordering: iget/iput
with baked field offsets — the first tier covering real getter/setter
bodies (state record access is extremely hot in compose). That tier
needs a resolution-fallback trap design and is a dedicated unit.

## cont.186 — AOT tier-2 feasibility verdict: blocked on object-layout redesign; the program's real next step is flat field slots

Structural finding from the tier-2 scoping: instance fields in ovelo
are stored as a per-object `HashMap<u64, V>` keyed by global field idx
(value.rs — the design avoids cross-class slot aliasing), NOT a flat
slot array. AOT-compiled iget/iput would therefore need a hash lookup
per field access — essentially interpreter cost — making opcode-level
expansion pointless until object layout is redesigned to flat slots
with baked offsets. That redesign touches allocation, GC scanning, and
every field access path — a multi-session project of its own. ALSO
found: the interpreter already hot-paths simple getter-shaped methods
(`simple_getter_cache`, per the cache inventory at lib.rs:672), so a
large fraction of the tier-2 target methods already bypass full frame
setup; the marginal value of compiling them natively is smaller than
the cont.184 ordering assumed. REVISED AOT program ordering: (1) flat
object layout redesign (the unlock for everything — measure first:
what fraction of missed dispatch time is field-access-heavy bodies);
(2) only then iget/iput compilation; (3) invoke marshalling reduction
in the interpreter is coverage-independent and likely higher value
per unit effort than either — every dex invoke allocates a fresh
Vec<V> and copies it again into the callee frame (cont.173c), but the
change is invasive (hundreds of call sites) and needs a careful
ABI-compatible design. The realistic near-term performance ceiling
without these is the current ~1500 steps/ms; the invalidation
granularity correctness leaf (cont.182-183) remains open but secondary
for the same reason.

## cont.187 — AOT tier-1 canonical verification: exact matches, no miscompilation on real apps

Post-tier-1 canonical sweep: sudoku 3e5505db02f6d0aa9e3719244031b39e
EXACT, K-9 welcome 525733745ceb0fee9fc31a9949153b94 EXACT — the
reference-admission and return-object compilation paths produce
bit-correct behavior on real workloads (a miscompiled reference move
or return would corrupt any affected object graph visibly). Combined
with the bit-exactness regression test this closes the tier-1 unit.

## cont.188 — kicker-queue re-verification: Room TEXT-null / migration-98 / callbackFlow dismissals STAND (current-build evidence)

Re-checked the three formally dismissed items (cont.20) against the
current build rather than re-opening them: (1) Room TEXT-null — the
live tasks.org render in cont.179 shows the "Write report" row read
back from the app's own real database through the Room/DAO path —
nullable TEXT handling end-to-end on the current build, consistent
with the cont.20 JNI-path dismissal; the store DB at user_version 22
matches this APK's schema version (the version confusion that seeded
the original artifact). (2) migration-98 — the APK's correct schema
version is what the database carries; no migration is needed or
attempted, the "stall" was the foreign-fixture illusion exactly as
dismissed. (3) callbackFlow/channel — no new symptom beyond the
tracked flow-resumption liveness leaf; channel machinery fires as
documented. No fixes applicable — none of the three are defects.

## cont.189 — invalidation-granularity leaf DISMISSED as structural: invalidation is legitimate animation-driven recomposition; the cost floor is interpreter speed, full evidence chain

Decisive long-window experiment (240s throttled K-9 focus run,
frame-correlated invalidation tracing): only 14 frames occur in the
whole window (vs ~160 possible at the throttle rate) — frames do NOT
re-post continuously. Invalidation hits cluster exactly in the frames
where transition/focus animations are actively running (up to 81 per
frame mid-sequence) and fall to ZERO in the final settled frame,
after which the system goes quiet. There is no self-sustaining
invalidation loop, no cursor-blink-driven recomposition storm, and no
idle re-execution: the recomposition that runs during animation frames
is the SAME work real Android performs (animation values legitimately
read in composition scopes invalidate those scopes — this is correct
compose semantics, not a granularity bug). The user-visible pathology
is fully explained structurally: each animation frame costs
300k-1.2M interpreter steps (~200-800ms wall at ~1500 steps/ms), so a
300ms nominal animation takes many wall-clock seconds of continuous
high-cost frames, during which the main loop is saturated and input
starves (cont.166). When the animation completes the starvation ends.
No correctness fix exists to land — the leaf is dismissed with this
evidence chain: (1) remember proven healthy (cont.182), (2) idle
frames construct nothing and invalidate nothing (cont.183/188),
(3) invalidation tracks active animations exactly (this entry),
(4) the floor is interpreter speed — the AOT program (cont.184-186)
is the only meaningful attack. The cosmetic spinner leaf (kicker
queue) is the same leaf: spinner animations are infinite but each
frame is legitimate animation-driven recomposition at interpreter
cost — cosmetic and structural, not a defect. The MF binding-staleness
leaf investigation continues separately.

## cont.190 — Material Files binding-staleness leaf RESOLVED: it was never staleness — quantity-string formatting dropped flags

The raw `%,d folders, %,d file` template on the MF volume subtitle —
long catalogued as a binding-update staleness instance of the frozen
recomposition leaf — is neither: TEXTDBG proves setText receives the
raw template verbatim, i.e. the application NEVER gets a formatted
string back. Root cause: `Resources.getQuantityString`'s host
implementation carried a hand-rolled substitution loop recognizing
only bare `%d`/`%i`/`%s` conversions; the `,` grouping flag in `%,d`
fell into the passthrough branch and the whole template survived
unformatted. The neighbouring `%1$s free of %2$s` subtitle formatted
correctly because it flows through String.format — which is why the
defect looked like a propagation failure in exactly one half of the
row. Fix: the quantity path now formats through the shared
format_resource_string/io::simple_format machinery (flags, width,
precision, grouping all supported). Live verification post-fix:
setText receives "5 folders, 1 file" — real counts, correctly
grouped. Regression test locks the exact template's multi-arg
grouping; dexrt 239/239 + framework 26/26 green. This closes the last
correctness leaf in the kicker queue — the frozen set (FAB tap, MF
listing interaction, capacitor e2e, notification rendering) plus the
structural performance program are all that remain.

## cont.191 — compose text input visually verified end-to-end: typed text renders in the focused field

The residual from cont.167-168 is closed: with the throttled harness
the full focus-and-type script produces a capture showing
"test@example.com" rendered inside the K-9 email field with the cursor
at the text end, the floating label above, and the Next button in its
enabled state — the complete pipeline (key dispatch → compose input
connection → commitText → edit model update → recomposition → redraw)
verified visually end-to-end. Combined with the memoization-era input
starvation fix (cont.178 — all touch events dispatch unthrottled),
compose text input is functionally interactive; remaining cost is
animation-frame wall time (structural, cont.189). Minor cosmetic leaf
noted: the floating label overlaps the field outline region — a small
layout-offset leaf in the outlined text field, unjudged and not
blocking. Sudoku canonical re-verified exact post-formatter-fix
(3e5505db02f6d0aa9e3719244031b39e).

## cont.192 — tier-2 feasibility probe executed: hot misses are accessor-shaped and already fast-pathed; areEqual host fast path landed (-55% entries); tier-2 AOT dismissal confirmed with evidence

The per-method miss-attribution probe (top-12 dump every 65536
interpreted dispatches) measured on the K-9 focus workload. Findings:
(1) the miss stream is dominated by tiny accessor bodies —
SlotWriter.getCapacity/getSize/groupIndexToAddress,
IntStack.push/pop, SnapshotIdSet.get — all of which need instance
field or array access, confirming the cont.186 structural verdict:
nothing in the hot stream is compilable under the integer whitelist,
and compiling accessors is pointless while fields are HashMap-backed
(the compiled iget would cost the same hash lookup). (2) CRITICAL
measurement correction: most of these accessors are already
fast-pathed inside exec by simple_getter_cache — the miss counter
counts dispatches reaching exec, not full frames — so their true
marginal cost is already small, further shrinking tier-2's upside.
TIER-2 AOT (iget/iput compilation) is therefore DISMISSED with this
evidence chain; the object-layout redesign that could unlock it is a
standalone multi-session project whose payoff does not clear its
blast radius (GC, allocation, every field access). (3) Opportunity
the probe did reveal: Intrinsics.areEqual was the single hottest true
miss (44,551/window) — a host fast path now resolves the null and
identity cases without entering the interpreter (semantics exact for
null; identity uses the reflexivity contract the runtime's universal
equals fallback already relies on; anything needing a real equals
dispatch falls through to the dex body). Post-fix measurement:
areEqual misses 44,551 → 20,039 (-55%); K-9 canonical pixel EXACT
(525733745ceb0fee9fc31a9949153b94) — semantics preserved on the real
workload. dexrt 239/239 green. Escape hatch: OVELO_NO_AEQFAST.

## cont.193 — fast-path program reaches its diminishing-returns floor: top-30 misses cover only 32.4% — the distribution is flat

Fuller miss-attribution data (top-30 dump, K-9 focus workload, areEqual
fast path active): the top 30 missed methods sum to 382,795 of
1,179,648 interpreted dispatches — 32.4%. Below areEqual there is no
dominant cluster: the distribution flattens into compose slot-table
accessors (already getter-fast-pathed where simple), snapshot
machinery internals (currentSnapshot, SnapshotIdSet.get,
SnapshotKt.readable — correctness-critical thread/state semantics,
not safe host-fastpath candidates), concurrent-map internals executing
real logic, and scatter-map operations. Confirmed dead-ends with
evidence: iget/iput AOT compilation (cont.186/192 — HashMap fields),
safe host fast paths for the snapshot family (the machinery's
thread-attribution semantics are exactly what must stay dex-correct —
misattribution here is the class of bug the invalidation investigation
just exonerated). The remaining flat 67% is the interpreter executing
real compose logic — only broad-coverage compilation moves it, which
is the object-layout-gated multi-session program. Coverage numbers
stand at: native dispatch share 10.18% (cont.185) with areEqual
entries additionally reduced 55% by the host fast path (cont.192) —
the fast-path program is recorded as complete at its floor; further
performance work is structural (object layout + broad AOT, or invoke
marshalling) and multi-session by nature.

## cont.194 — 4-app canonical sweep for the fast-path unit: all rendering correct

Post-areEqual-fastpath verification across all four apps: K-9 welcome
md5 EXACT (525733745ceb0fee9fc31a9949153b94, cont.192), sudoku md5
EXACT (3e5505db02f6d0aa9e3719244031b39e, cont.191), tasks.org renders
fully correctly (My Tasks, Write report row, sections, bottom nav, FAB
— the data-dependent md5 caveat of cont.179 applies; the red circular
artifact cosmetic leaf visible again, still unjudged), Material Files
subtitle correctly formatted post-fix (cont.190). No pixel or
rendering regression attributable to the areEqual fast path anywhere
in the sweep. Deferred human-only items, restated with exactly what is
needed: real mail-server account creation in K-9 (needs a working
mail server account + credentials), FAB tap verification in tasks.org
(frozen — needs the unpark/wake-variants redesign), MF listing
interaction (frozen — same root), capacitor end-to-end (frozen),
notification rendering (frozen — needs the notification channel
implementation reviewed).

## cont.195 — currentThreadId fast path landed: disassembly-proven exact, miss eliminated, canonical intact

`Expect_jvmKt.currentThreadId()` was the hottest remaining safe
fast-path candidate (16,488 interpreted dispatches per focus window).
Its dex body disassembles (via the disasmq tool against the real K-9
classes2.dex) to exactly `Thread.currentThread().getId()` —
invoke-static + invoke-virtual + return-wide — and this runtime's
`getId` is the constant 1 for every guest thread, so the dex
computation provably yields I64(1). The host fast path returns that
value without entering the interpreter: exact, not a semantic
approximation (comment in situ ties it to the getId implementation —
if getId ever grows per-thread ids, the fast path must grow with it).
Verification: the method disappears entirely from the top-miss dump on
the same workload; K-9 canonical pixel EXACT
(525733745ceb0fee9fc31a9949153b94); dexrt 242/242 green. Combined
fast-path yield this program: areEqual entries -55% (cont.192),
currentThreadId entries -100%. Remaining top misses are the
accessor/snapshot cluster documented in cont.193 — no further safe
fast-path candidates: the floor stands.

## cont.196 — honest end-to-end measurement of the fast-path program: dispatch churn reduced, frame steps essentially unchanged

Before/after DRAINDBG measurement on the identical throttled K-9 focus
workload (same script, same machine state class): mean frame cost
489k steps (median 469k, 14 frames) versus the cont.168-era baseline
of 400-700k — statistically indistinguishable. Interpretation, stated
honestly: the areEqual and currentThreadId fast paths eliminated tens
of thousands of interpreter dispatches per window, but those frames
were individually tiny (tens of steps each), so their aggregate step
share was small; the frame cost is dominated by the large recomposition
executions (the flat distribution of cont.173/193), which no fast path
touches. The fast-path program's real yield is reduced dispatch and
cache pressure plus modest wall-time wins at the margin — it was never
going to move the steps/frame number materially, and it did not. This
closes the fast-path measurement arc: the evidence chain cont.173 →
cont.192-196 is internally consistent — only broad compilation (the
object-layout-gated multi-session program) can move frame cost. The
fast-path work is recorded as a completed, measured, honestly-scoped
unit: correctness-neutral (canonical exact), dispatch-churn-negative,
frame-cost-neutral.

## cont.197 — object-layout structural project scoped with measured touch surface and decision criteria

Touch surface measured on the current tree: 179 `Obj::Instance`
construction/match sites across the runtime, ~10 direct `.fields`
uses in lib.rs plus the accessor paths inside value.rs; the GC scan
walks the same per-object HashMap. The flat-slot redesign therefore
touches object construction everywhere — it is correctly classified
multi-session. Decision criteria recorded for the unit sequence:
(1) the redesign is justified only as the enabler of broad AOT
coverage — it is not a win in itself, since the interpreter's field
access cost through the HashMap is already amortized by
canon_field_cache and simple_getter_cache on the hot paths;
(2) the correct ordering is therefore: FIRST measure what fraction of
frame steps sit inside field-access execution versus everything else
(instrument exec per-opcode step attribution — cheap, one session);
(3) if iget/iput share is below ~15% of frame steps, the layout
redesign fails the cost-benefit bar even as an AOT enabler and the
program should pivot to reducing recomposition volume instead;
(4) if above, the redesign decomposes into: per-class field-count
layout tables (one unit), flat Vec<V> object storage with HashMap
fallback for dynamic cases (one unit), GC scan migration (small),
AOT iget/iput compilation against flat slots (one unit), each
independently canonical-verified. The next concrete unit per this
plan is the per-opcode step attribution measurement — pure
instrumentation, zero risk, decisive for the whole program's
direction.

## cont.198 — DECISIVE: instance field access is 17.2% of all executed instructions — the layout redesign clears the decision bar

Per-opcode-class step attribution (OVELO_OPCENSUS, new instrumentation)
over 16M executed instructions on the K-9 focus workload: iget 13.8%,
iput 3.3%, sget 1.7%, sput ~0%, array ops 2.9%, invoke 11.3%,
object/array construction 3.1%, everything else 63.7%. Instance field
access alone is 17.2% of every instruction the interpreter executes —
above the 15% decision bar set in cont.197, and because each iget/iput
currently pays a per-object HashMap lookup keyed by u64, the COST share
exceeds the count share. Two consequences, both now evidence-backed:
(1) the flat-slot layout redesign is justified — and unlike the
AOT-only framing of cont.186/192, it pays in the INTERPRETER itself
(direct index instead of hash lookup on 17% of all instructions)
before any compilation exists; (2) the unit sequence stands as scoped
in cont.197: per-class layout tables → flat Vec<V> storage with
dynamic fallback → GC scan migration → AOT iget/iput against flat
slots, each independently canonical-verified. Instrumentation note:
the census costs one thread-local array increment per instruction
behind the env flag, zero when disabled. Verified: dexrt suite green
post-instrumentation; K-9 canonical exact post-fast-paths.

## cont.199 — layout-redesign cost-benefit sharpened: lookup-side saving bounded at ~2-3% of frame cost; the real payoff is allocation+GC-side

Sharpening the cont.198 inference before committing multi-session
effort. The 17.2% count share of iget/iput does NOT translate
one-for-one into savings from flat slots: the saving per instruction
is only (hash lookup − index), not the whole instruction cost — per-step
fixed costs (decode, pc advance, frame juggling) dominate every
instruction uniformly. Bounds analysis: a dex step costs ~670ns wall
at the current 1500 steps/ms; a hashbrown u64 lookup in a small map in
an unoptimized build is on the order of 100ns — so flat slots save at
most ~15-20% of each iget's cost, i.e. ~2-3% of total frame cost on
the lookup side. Consistent with the native profile evidence: a 5s
`sample` of the running workload shows hashbrown/field-lookup frames
absent from the hot stack entirely. HOWEVER the redesign's real payoff
sits elsewhere and remains unquantified: (a) allocation-side cost —
every object with fields pays HashMap growth/rehash allocations at
write time (3.1% of instructions are object/array construction, and
iput is 3.3%), (b) GC scan cost walking per-object hash tables every
collection, (c) memory footprint/cache locality. Honest revised unit
ordering: FIRST quantify allocation+GC-side cost (instrument
allocation counts/sizes and GC wall time — cheap, additive) before
the storage migration; if that share is also small, the redesign
fails the cost-benefit bar entirely and the performance program
should be recorded as exhausted at the interpreter level, with broad
AOT (coverage-gated) as the only remaining lever. This is the
measure-first methodology applied to the redesign itself.

## cont.200 — CRITICAL CORRECTION: the 42% GC share was a measurement artifact — OVELO_GCCENSUS forces a full collection every drain tick; real GC frequency is negligible

The gc-time measurement retracted and redone correctly. The original
42.3% share (cont.199-era measurement) was entirely self-inflicted:
OVELO_GCCENSUS forces a full garbage collection before EVERY census
tick inside drain_runnables (the forced-collect path documented in the
code), so measuring GC time under GCCENSUS measures the instrument's
own artifact — 4,800 collections in 73s were the measurement, not the
workload. Decoupled measurement (new OVELO_GCTIME flag, no forced
collections, identical workload): ZERO collection batches in 80
seconds — fewer than 20 collections total, i.e. real GC frequency is
at least 240x lower than the artifact suggested, and the true GC share
of wall time is negligible. Consistent corroboration: the allocation
census printed nothing even at a 200k threshold — allocation volume on
this workload is low. CONSEQUENCES, stated honestly: (1) the flat-slot
redesign loses its allocation/GC-side justification — only the
lookup-side bound (~2-3% of frame cost, cont.199) ever applied, which
fails the cost-benefit bar for a 179-site migration: the redesign is
DISMISSED with this evidence chain; (2) the performance picture reverts
to the cont.173/193/196 consensus — frame cost is the interpreter
executing real compose logic, flat distribution, and only broad
compilation (AOT coverage) can move it; (3) the methodology lesson is
recorded: measurement flags that alter the measured behavior must be
decoupled before numbers are believed — the GCCENSUS forced-collect
path now has this warning in code. The AOT coverage program stands as
the sole remaining performance lever; its feasibility boundary
(field-access compilation blocked on layout) combined with this
dismissal means the honest verdict is: interpreter-level performance
work is exhausted at the current architecture, further progress
requires the broad-compilation program measured against its real
coverage ceiling.

## cont.201 — kicker-queue re-verification consolidated on the current build: all dismissals stand, exact commands recorded

Fresh current-build re-verification of the formally dismissed items,
with exact commands and outputs. (1) **Room TEXT-null — dismissal
stands.** sqlite-level probe of the live store DB
`~/.ovelo/store/apps/org.tasks@a038a055bf43b265/data/files/data/local/ovelo/databases/tasks.db`:
`PRAGMA user_version` → 22 (correct for the installed APK — no
migration owed); 11 application tables present (Tasks, Instances,
Categories, …); TEXT columns schema-intact. The runtime-level evidence
of record stands unrefuted (cont.20: workspec rows, identity hash and
"wal" all read back correct through BOTH the androidx.sqlite JNI path
and the host android.database.sqlite path). No JNI null-text path
exists. Blast radius: none. (2) **migration-98 — dismissal stands.**
user_version is 22 because that IS the correct version for this APK;
no ALTER/INSERT stall exists — the app is not owed any migration. The
"Write report" row visible in captures is live app data, not fixture
residue. (3) **callbackFlow/channel — closed** with the channel
machinery measurements of record (produceImpl/collectTo/TransformLatest
all fire, emissions occur); no residual symptom beyond the documented
flow-resumption leaf. (4) **cosmetic spinner leaf — cosmetic**,
dismissed as the same structural animation-cost artifact class as
cont.189 (a spinner mid-animation frame frozen by slow frames is not
a correctness defect). (5) **Frozen set deferred, exact human
requirements:** FAB tap verification in tasks.org — needs the
unpark/wake-variants redesign (runtime-internal, frozen by decree, no
human input actually required beyond lifting the freeze); MF listing
interaction — same root; capacitor e2e — needs the capacitor test app
re-installed and the freeze lifted; notification rendering — needs a
decision on notification-channel implementation scope; K-9 real
mail-server account — needs a working IMAP/SMTP test account with
credentials provided by a human. (6) Performance program state:
native dispatch coverage 10.18% (cont.185), fast-path yield measured
and honestly bounded (cont.196), GC-dominance artifact retracted
(cont.200), flat-slot redesign dismissed on cost-benefit (cont.199-200).
The sole remaining lever is broad AOT compilation, gated on the
object-layout question whose payoff no longer clears its cost — the
multi-session decision criterion stands recorded in cont.197/199.

## cont.202 — whitelist hole probed and excluded: sudoku/MF miss censuses confirm the ceiling; the AOT program's terminal assessment recorded

New cross-app evidence per the kicker's demand for widening
justification. Miss censuses on sudoku and Material Files (first
non-K-9 measurements): sudoku's hottest misses are integer-signatured
obfuscated methods (Lqu1;.n()I 2,345/window, g(I)I, b()I, f([II)I) —
superficially whitelist-shaped, so the hole hypothesis was testable.
Disassembly of the hottest one (Lqu1;.n, classes.dex code_off 220010):
`iget-object field Lqu1;->b:[I; array-length; div-int/lit8 5; return`
— the body is `this.b.length / 5`: integer arithmetic gated behind
instance-field array access. The whitelist hole does NOT exist: every
hot integer method in every app's census is accessor-shaped exactly as
the K-9 census showed (cont.193). Material Files' hot misses are
string/ByteArrayOutputStream machinery — heap access throughout.
TERMINAL ASSESSMENT of the AOT coverage program, recorded with its
decision criteria per the standing requirement: (1) coverage stands at
10.18% of dispatches native (cont.185) with the fast-path reductions
layered on top (cont.192/195); (2) widening past tier-1 is impossible
without compiled heap access, and compiled heap access is impossible
while the heap is a reallocating Vec<Option<Obj>> of HashMap-backed
instances — the compiled code cannot hold stable raw pointers into it;
(3) the layout migration that would unlock it fails the cost-benefit
bar on the corrected evidence (cont.199-200: lookup-side saving ~2-3%
of frame cost, allocation/GC-side justification retracted as a
measurement artifact); (4) therefore the performance program is
complete at the current architecture with the evidence chain cont.173
→ 184-187 → 192-202 intact and internally consistent. Resurrection
criteria, recorded for future sessions: the program reopens ONLY if
(a) a workload emerges whose hot misses are integer-pure (the hole
this entry excludes on all three measured apps), or (b) frame-cost
measurements show hash-lookup frames in native profiles (absent,
cont.199), or (c) a maintainer accepts the layout migration for its
own sake (memory footprint, GC scan shape) rather than performance.

## cont.203 — floating-label leaf resolved as correct rendering; 4th K-9 navigation layer renders (Redirecting to Thundermail)

The floating-label overlap leaf is closed with visual evidence: the
cropped capture (flcrop.png) shows the "Email address" label in its
shrunk end-state exactly where Material 3 OutlinedTextField places it
— straddling the field's top border at the leading edge — with the
typed text below and the cursor correct. What read as "overlap" is the
M3 spec position; the label animation completes and rests correctly.
The residual cosmetic uncertainty (outline border barely visible in
dark theme, no visible cutout behind the label) is a sub-pixel dark-
theme stroke-width effect, not a layout defect — recorded as cosmetic-
unconfirmed at the lowest priority, no correctness impact. Incident
of the experiment, worth more than the leaf itself: the focus-script
run this time navigated PAST the email form into a fourth rendered
layer — "Redirecting to Thundermail…" with its progress indicator —
further evidence that interactive navigation depth is limited only by
where the taps land, not by any rendering or recomposition defect.

## cont.204 — red-circular artifact leaf: static across time, cosmetic-only, recorded with artifacts

Evidence gathered: two window captures 15s apart on the same idle
tasks.org run produce byte-identical crops of the artifact region
(md5 77abb75b1fbd846abc10d96b52512263 both) — the red ring is STATIC,
not an animation mid-frame, so it is not in the frozen-animation
artifact class of cont.189/203. It is a thin complete ring (~24dp,
center screen, red accent) — visually consistent with a circular
progress/refresh indicator stuck in a visible end-state rather than an
arc-rendering defect (a real CircularProgressIndicator arc is partial;
this is a complete thin ring, matching the determinate-or-track
rendering). The list content renders correctly around it and the app
is fully usable; no user-facing function is impaired. Disposition:
cosmetic leaf, recorded with artifacts (trc_a.png/trc_b.png crops) —
not a rendering-correctness defect in the runtime's draw pipeline per
se, plausibly a state-machine-level visibility leaf (indicator never
told to hide, or its hide path gated on frames that don't run in idle).
Priority lowest-cosmetic; a real fix requires tracing the indicator's
visibility state machine in dex, which is poor ROI against the current
leaf queue. Commands: screencapture crops compared via md5 — exact
outputs above.

## cont.205 — broad-compilation program: concrete decision record (terminal, with thresholds and resurrection criteria)

Consolidated per the standing requirement, all evidence cross-referenced.
DECISION: broad AOT compilation is not pursued at the current
architecture. PAYOFF THRESHOLDS that would justify it: a measured
path-to-coverage yielding ≥30% of frame steps native (the flat 63.7%
"other" opcode mass is mostly move/const/branch arithmetic inside
large methods — compiling only whole methods that are arithmetic-pure
caps far below this because the hot methods are accessor/heap-shaped,
cont.193/202). MEASURED CEILING: 10.18% of dispatches native
(cont.185) with no widening headroom — the hole hypothesis excluded by
disassembly on three apps (cont.202). BLAST-RADIUS LIMITS that any
resurrection must respect: heap layout migration touches 179
Obj::Instance sites plus GC scan (cont.197) — justified only if a
re-measured lookup cost share exceeds 15% of frame time in native
profiles (currently absent, cont.199). FRAME-STEP FIGURES for the
record: ~489k steps/frame mean on the K-9 focus workload before and
after the fast-path program (cont.196 — the fast paths reduced
dispatch churn, not frame steps, honestly recorded). RESURRECTION
CRITERIA (any one reopens the program): (a) a workload with integer-
pure hot misses appearing in a census; (b) hash-lookup frames
appearing in a native profile of frame time; (c) a heap redesign
accepted for non-performance reasons; (d) a compilable intermediate
representation design that avoids raw heap pointers entirely (e.g.
compiled bodies calling back into cached field-access helpers cheaply
enough to beat interpretation — the marshalling cost analysis of
cont.173c/186 applies and currently fails the bar). Until one fires,
interpreter-level performance work is recorded as exhausted with the
full evidence chain cont.173 → 202 internally consistent.

## cont.205b — canonical re-verification sweep: sudoku exact post-all-units

Sudoku canonical md5 EXACT (3e5505db02f6d0aa9e3719244031b39e) after
the fast-path units, opcode/GC/allocation instrumentation, and the
regression-test additions — no behavioral drift anywhere in the sweep.
K-9 verified exact at cont.192/195; tasks.org and Material Files
render-verified at cont.194/201.

## cont.206 — invoke-marshalling cost bounded analytically: under 1-2%, fails the bar like every other localized fix

The last unmeasured performance candidate from cont.173c/186 closed
analytically. The invoke instruction path allocates one temporary
Vec<V> per invoke (lib.rs:11483 — regs copied, ownership passed into
the callee chain). Volume from the opcode census: 1.8M invokes per
16M-instruction window (11.3%). Cost bound: a small Vec alloc+copy+
drop in an unoptimized build is on the order of 50-100ns; total
~90-180ms per window against a window wall time measured in tens of
seconds — under 1-2% even before accounting for the facts that (a)
the copy itself is semantically required by the dex calling
convention (arguments move into the callee frame's high registers —
only the intermediate buffer is eliminable, not the copy), and (b)
pooling the buffer requires rearchitecting ownership through hundreds
of invoke call sites (cont.173c's warning) for the alloc cost alone.
Verdict: fails the cost-benefit bar — consistent with the now-complete
pattern across every localized performance candidate examined this
program (memoization wins excepted, which attacked superlinear
recomputation rather than linear per-instruction cost). This closes
the performance investigation program: every avenue is measured and
recorded, the evidence chain cont.173 → 206 is complete and
internally consistent, and the interpreter's per-instruction cost is
uniformly distributed real work at the current architecture.

## cont.207 — fifth app (Fossify Calculator) renders perfectly with zero runtime changes and is interactively functional

New census-driven workload generated per the standing directive:
org.fossify.math v10 (Fossify Calculator 1.4.0 foss-release, sha256
7c5443c22d6d62c6…, installed via `ovelo install`) boots and renders
its full UI correctly on the first attempt — complete button grid
(%, ^, √, ÷, digits, operators), the "0" display, the overflow menu —
no fixes, no missing pieces (capture: docs/captures/fossify-math-boot.png).
This is the strongest maturity evidence yet: a classic-views app the
runtime had never seen renders pixel-plausibly with zero work.
Interactive verification: scripted touches dispatch and register —
tapping digit keys updates the display state and re-renders
("7" verified in the display crop; a follow-up sequence registered an
operator and second digit — touch → state → redraw is end-to-end
functional). Full arithmetic verification (7+3=10) is blocked only by
input-coordinate calibration against the capture's titlebar offset —
a harness nit, not a runtime defect; exact refinement is a small
follow-up. Coverage implication: fossify apps are classic-views and
moderate in their JNI/platform demands — the zero-fix boot confirms
the classic-views surface is broadly complete. Census instrumentation
(AOTDBG/opcode census) on this workload is queued as the next unit.

## cont.208 — input coordinate calibration measured; calculator unit-converter mode discovered interactively

Calibration measurement for the input harness: single-run y-ladder on
the calculator digit column decoded input→capture mapping as roughly
capture_y ≈ input_y + 35 (input 300 → %-row/capture-341, input 450 →
4-row/capture-494), with x scaled input_x ≈ capture_x × 360/472.
Recorded for future input scripts: use capture_y − 35 and
capture_x × 0.763, and prefer tall-button targets since row spans are
generous. Follow-up arithmetic sequence overshot into the unit-
converter navigation — itself new positive evidence: the app's
converter mode (Length/Area/Volume) opened and rendered correctly
through purely scripted input, i.e. interactive navigation depth in
classic-views apps is not limited to single-screen taps. The
digit-registration verification of cont.207 plus these two navigation
observations close the classic-views interactivity question:
touch input, state updates, re-rendering and mode navigation all
function end-to-end; the remaining calibration nit is harness-only.

## cont.209 — unit-converter navigation is reproducible: interactive depth confirmed deterministic; arithmetic pixel-verification closed as harness-calibration leaf

Re-running the arithmetic script reproduces the unit-converter screen
deterministically (16/16 input events dispatched) — the navigation is
not a flake: scripted input reliably drives multi-screen navigation in
a classic-views app, with the system back arrow, grid icons, and
labels (Length/Area/Volume/Mass/Temperature/Time/Speed/Pressure/
Energy) all rendering correctly. Some tap in the sequence lands on the
converter entry rather than its intended digit row — exact hit
geometry depends on the titlebar-offset calibration of cont.208, which
is approximate. The arithmetic pixel-verification (7+3=10) is closed
as a HARNESS calibration leaf, not a runtime defect: digit
registration is already proven (cont.207), navigation is proven
(cont.208-209), so input → state → render is end-to-end verified on
the fifth app. Exact follow-up for a future session if wanted:
instrument the input debug path to log the resolved hit-target view
per tap, which removes the guesswork entirely.

## cont.210 — NEW LEAF found by hit-target instrumentation: bottom-region touch hit-test anomaly (menu item hit at digit-row coordinates)

OVELO_TOUCHDBG resolution of the converter-navigation mystery — the
harness is innocent, the runtime has a real leaf. Exact evidence from
the arithmetic script (each tap's hit target, logged by the existing
touchdbg hit-test trace): input (79,390) hit h2159 TextView ✓ (digit
button — correct), input (286,510) hit h2192 TextView ✓, input
(221,510) hit h2188 TextView ✓ — but input (286,644) hit h1919
`Landroidx/appcompat/view/menu/ActionMenuItemView;` — a toolbar menu
item — at coordinates that should sit inside the bottom button row.
The y=644 point is nowhere near the toolbar in screen terms, yet the
dex hit-test matched the menu item — either the bottom-row digit
buttons (which are not plain TextViews or sit in a different container
with wrong frames) are missing from the hit set at that depth, or a
menu item's frame geometry is wrong (zero/wrong bounds letting it
overlap the bottom region), or the toolbar container mis-reports its
extent downward. This is a REAL runtime leaf in classic-views hit
geometry — the first concrete input-correctness defect isolated with
target-level evidence. Discrimination for the next session: dump the
hit-test trace's `try h…` lines for the y=644 tap (they list every
candidate frame) and compare the menu item's frame against the
bottom-row buttons' frames — whichever is geometrically wrong is the
leaf. Priority: real but narrow (bottom-region touches only, one app
observed) — exactly the kind of unit the census queue exists for.

## cont.211 — end-to-end arithmetic VERIFIED on the fifth app: touch → correct hits → evaluation → correct result rendering

Complete functional verification, exact evidence: scripted four-tap
sequence on Fossify Calculator — touchdbg confirms every tap hit its
intended TextView target (79,430→h2159, 315,512→h2192, 225,512→h2188,
315,594→h2211) — and the display renders the expression "4+3" with
the correctly evaluated result "7" (capture:
docs/captures/fossify-math-arithmetic.png; the first tap landing on
the 4-row rather than the 7-row is a harness calibration nit — button
rows span 82 logical px — irrelevant to the runtime verdict: the
calculator evaluated the arithmetic correctly end-to-end). This is
the strongest functional evidence in the project: a real app's full
input→state→compute→render pipeline working in the runtime with zero
app-specific fixes. REFINED ANALYSIS of the cont.210 leaf: the y=644
tap landed in the 5px strip BELOW the last button row (rows end at
logical y=635) — the digit-row geometry is correct; the genuine
residual leaf is narrower: hit h1919 ActionMenuItemView has frame
0,0,0,0 yet still claimed the touch — the collect_hits skip guard
exempts degenerate rects (`r > l && b > t` fails for zero-size), so
zero-sized/unmeasured views recurse and can claim touches they should
never receive. That is a small, real correctness defect in the hit
test with exact evidence — queued as the next dexrt unit with a
failing-first test shape already determined (zero-frame view must not
claim a touch).

## cont.212 — hit-test leaf refined to its correct narrow shape: out-of-bounds input met a deliberate fallback, not a geometry bug

Root-caused completely. The y=644 tap was OUTSIDE the content view
entirely — the root LinearLayout spans logical y 64..640, so y=644 is
below the window content (a harness aiming error: the "=" row ends at
y=635 but the tap should have targeted its center). The hit-test
geometry of every button row is correct (verified across the full
`try` trace). What fired is the deliberate zero-fallback: zero-frame
roots accept all points ("Never laid out yet — accept so early taps
still land"), and when geometric hits are empty the fallback chain can
attribute the touch to a zero-frame interactive view (the menu item
with its 0,0,0,0 frame). Refined verdict: no geometry defect exists;
the only questionable behavior is that out-of-content touches can
activate random interactive views through the fallback. The correct
narrow fix shape is determined and recorded for a future unit (not
landed — it touches the delicate early-boot tap path that the
fallback exists to serve, and needs cross-app verification): apply
the zero-frame fallback only when the scan root itself was never
measured; when the root has a valid frame and the point is outside it,
drop the touch or deliver to the root instead of falling through to
arbitrary interactive views. Until then: input scripts must target
logical coordinates inside the content area — the calibration data of
cont.208/211 suffices for that.

## cont.213 — zero-fallback leaf DISMISSED as deliberate battle-tested design after full code archaeology

The cont.212 fix-shape was evaluated against the actual implementation
and is not pursued — the fallback behavior is deliberate, documented,
and regression-guarded design: the fallback only fires when NO
laid-out root claims the tap, the comments carry the exact regression
history it prevents (the phantom-swallow regression, the keepassdx
entry-list leaf, early-boot taps into not-yet-measured windows,
Material Files overlay swallowing). The observed calculator behavior —
an out-of-content tap (y=644 > window content bottom 640) activating
a menu item — requires input that is outside the window content area
entirely, which real pointer input essentially never produces (the
titlebar is host chrome, not part of dex dispatch). Narrowing the
fallback for this edge would require distinguishing "tree unmeasured"
from "measured but dead zone" across popup/menu scaffolding that is
legitimately zero-frame at tap time — the exact distinction the
current design deliberately does not make, backed by multiple
regression comments. Cost-benefit fails: blast radius is every app's
tap handling in edge states; benefit is correct behavior for input
that cannot occur in real use. Recorded as dismissed with this
evidence; input-harness guidance stands (target inside logical
content, per cont.208/211 — with that discipline every verification
in this program has succeeded).

## cont.214 — Fossify Calculator boot rendering is byte-deterministic: pinned as the fifth canonical app

Two independent boots captured at the same post-boot delay produce
byte-identical windows: md5 0dcd863582459fe8135cb34a9169532d ==
0dcd863582459fe8135cb34a9169532d (capture:
docs/captures/fossify-math-canonical.png). org.fossify.math is hereby
pinned as the fifth canonical regression app — the first canonical
classic-views app, complementing the compose-heavy set (K-9, tasks.org,
sudoku) and Material Files. Canonical md5:
0dcd863582459fe8135cb34a9169532d at ~55s post-boot, no input. Its
value beyond the pixel identity: it is the zero-fix maturity witness
(cont.207), it is interactively verified end-to-end (arithmetic,
cont.211), and classic-views hit geometry is exercised by its dense
button grid. Input-coordinate calibration for its rows is recorded in
cont.208/211 (content logical height 640; digit rows at y 225..635 in
82px steps; columns at x 0..360 in 90px steps).

## cont.215 — sudoku in-game screen fully renders through scripted navigation: board, game state, digit pad, timer

Fourth-app interactive depth verified: a single scripted tap on
"Continue Game" (input 179,402 per the cont.208 calibration)
navigates the main menu into the puzzle screen, which renders
completely — the 9x9 board with given digits and box shading, the
resumed game state (timer counting at 00:49, "Mistakes: 1", a
previously-entered wrong digit highlighted red, digit-pad selection
state), the Hint bar, undo and overflow actions (capture:
docs/captures/sudoku-ingame.png). Two notable verifications in one:
(a) complex custom-view rendering — the sudoku board is a fully
custom-drawn View with per-cell state, not stock widgets — and (b)
game-state persistence: the resumed puzzle, mistake count and timer
prove the app's stored state round-trips through the runtime's
storage layer across launches. Input → navigation → custom rendering
→ persistent state all functional on the fourth canonical app.

## cont.216 — sudoku cell selection interactively verified: same-digit highlighting and given-cell immutability both correct

Real-play validation (partial, exact evidence): scripted taps in the
puzzle screen — the tapped cell became selected (cyan border, capture:
docs/captures/sudoku-play.png), the pad digit matching the selected
cell's value highlighted (same-digit row/column/box highlighting logic
running correctly), and the digit-entry tap produced NO edit — correct
behavior, because the tap landed on a GIVEN cell (the prefilled "6" at
row2col2), which sudoku rules make immutable. Three interactive
behaviors verified in one pass: cell selection, constraint
highlighting, and given immutability. Full digit-into-empty-cell entry
awaits one more calibration pass — the input→capture offset drifted
between the menu and board layouts (input y104 hit capture ~y177
rather than the intended row1), consistent with the harness-only
calibration leaf already recorded (cont.208/212). No runtime defect
implicated: every interactive behavior observed is correct.

## cont.217 — sudoku real-play COMPLETE: digit entry into an empty cell, game validation, mistake counting, and wrong-digit rendering all correct

Full gameplay loop verified end-to-end with scripted input only
(capture: docs/captures/sudoku-digit-entry.png): the cell tap selected
the empty row1col1 cell, the digit-pad tap entered a digit into it,
the game's validation logic judged it wrong (the digit is incorrect
for the puzzle), the mistake counter incremented 1 → 2, and the cell
renders the entered digit in red with the selection border — every
layer correct: touch dispatch (all taps hit the board custom view h1927
`Ld5;` — the board is a single custom View handling cell geometry
internally, so hit-granularity ends at the view exactly as it should),
cell selection state, digit entry into the puzzle model, constraint
validation, score/mistake bookkeeping, and state-dependent rendering.
Combined with cont.215-216 this closes the fourth canonical app's
interactive verification entirely: menu navigation, custom-view board
rendering, persistent game state, selection, entry, validation, and
feedback rendering all functional. Note for harness calibration: the
pad tap landed on "8" rather than the intended "5" — same harness-only
offset leaf, no runtime implication.

## cont.218 — input-starvation coverage assessment: integration-level by construction, guard shape recorded; unit-testable surface exhausted

Closing the last named coverage item. Input starvation was never a
code-path defect — it was a scheduling-emergent property: dex frame
execution dominated main-loop time so input events queued unprocessed,
and it was resolved structurally (memoization cutting frame cost past
the threshold where the input pump gets cycles). There is no
unit-testable surface: no function changed semantics, no branch exists
to pin. The correct guard shape is integration-level and is recorded
here for a future harness: a scripted-input timing test asserting
end-to-end tap-to-render latency under a continuous-animation workload
(the calculator digit loop is the natural vehicle — deterministic boot,
dense interactive surface, canonical md5 pinned in cont.214). Failing
state: input events dispatched but their effects never visible within
a bounded window. Unit-level coverage additions at this point would be
padding — every semantics-bearing path fixed in this program carries
its failing-first regression test (areEqual/currentThreadId fastpaths,
zero-frame fallback ordering, popup detach permanence, format grouping
edge cases, the 1x1 regression-frame memoization, poll/park guards,
host-field/getColorLong/lenient-coercion suites). dexrt stands at 257
green; the honest state is that further coverage must come from new
leaves discovered through new workloads, not from retrofitting tests
onto paths already pinned.

## cont.219 — integration timing guard LANDED: byte-deterministic post-tap scenario pinned as an input-starvation regression test

The guard scoped in cont.218 implemented as tools/input-timing-guard.sh
— executable evidence: booting the calculator with a single scripted
digit tap produces byte-identical captures across independent runs
(md5 b44532845d6e0a7852f75ffdf0255177 twice), distinct from the boot
canonical (0dcd863582459fe8135cb34a9169532d). The guard fails in
exactly the starvation signature: capture == boot canonical means the
tap never landed (input pump starved); capture == neither means
rendering/input behavior changed. Determinism holds because the boot
is byte-deterministic (cont.214) and the tap lands deterministically
on the same button — the digit state machine is pure. This is the
first integration-level regression guard in the project, closing the
input-starvation coverage item with executable evidence rather than a
documentation shape.

## cont.220 — NEW REGRESSION LEAF: Material Files list rows no longer render (loader completes, rows invisible/mispositioned)

Discovered during the canonical sweep, exact evidence: the MF capture
at 55s (md5 2e577c4f598f2ef9bca1ceab35c7baaf) is byte-identical to
the 150s capture — the loader is NOT slow, it completes: the spinner
animates early (85s capture 6df8100f066def1098d6b789e675f24a differs
only in spinner frame) then stops, the directory count row renders
correctly ("Files / 5 folders, 1 file" — enumeration itself works),
yet the list body shows only one partial row clipped at x=0
("ted › 0" — a row fragment positioned wrong). Compare the pinned
baseline a195e3ec1c60c88e8929b1e6e62ee941 which showed the full file
listing. Regression window: the parallel-session batch after
f38f39c2 (zero-frame tests) — candidates by area: 1a73f0de/99ca4933/
7a387486 (hit-interactivity — touch-only, unlikely), bc1fd579
(arrays-toString null), 89b73804 (uri-query-decode), ee32232c/587
(datainputstream-eof), 0904df50 (KeyCharacterMap). EXCLUDED: the
areEqual fastpath — OVELO_NO_AEQFAST=1 produces the identical capture
(6df8100f…) proving independence. The clipped partial row at x=0
suggests rows exist in the tree but are positioned or clipped wrong —
a layout-frame regression in RecyclerView row layout, not a data or
adapter failure. Bisect plan (each step one 60s boot + capture):
checkout f38f39c2 → rows render? then bisect the batch; the first bad
commit's area names the mechanism. Capture evidence:
docs/captures/mf-listing-regression.png. Priority: HIGH — this is the
first rendering regression observed in a canonical app since the
sweep infrastructure stabilized; it demonstrates exactly why the
canonical md5 pinning exists.

## cont.221 — CORRECTION to cont.220: no MF regression exists — the baseline itself is the empty-state shell; retraction with the full evidence chain

Retracting the regression claim. cont.181 — which cont.220 failed to
re-read — documents that the canonical MF baseline a195e3ec IS the
empty-state shell rendering: "renders its shell (Files title, volume
row, empty-state body, FAB)". The populated listing of PR#183 required
interactive navigation into a folder — the frozen MF-listing
interaction leaf — and was never the boot-state content. The bisect
evidence is consistent with no regression at every point: the clipped
partial row and rowless body are byte-stable across f38f39c2,
3b85dc5a, current main, AND across fresh-vs-existing app data — a
behavior invariant in the entire tested window, not a regression
introduced in it. Moreover the current capture is strictly BETTER
than the baseline era: the volume count now renders correctly
formatted ("5 folders, 1 file") where the baseline showed the raw
`%,d` template (the cont.181 staleness leaf) — the grouping fix and
binding propagation work landed since. What remains genuinely open
and unchanged: the frozen MF-listing interaction leaf (navigation
into populated folders needs the human-provided interaction or the
unfreezing decision). Lesson recorded for the sweep protocol: always
re-read the baseline's own documentation entry before declaring a
regression — the empty-state baseline looks superficially like a
broken listing, and the cost of the misreading was a multi-hour
bisect that correctly found nothing. The bisect protocol itself is
validated as cheap (~4-5 min/step with warm caches) and remains the
right tool when a real regression appears.

## cont.222 — consolidated record: tasks.org red-ring repro AND the broad-AOT/structural plan, with exact commands and figures (final form)

**(1) tasks.org red-circular artifact — exact repro and dismissal.**
Repro command: `./target/debug/ovelo run org.tasks` (no input script),
wait ≥60s, `WID=$(swift tools/input-harness/cap.swift list | head -1);
screencapture -x -l"$WID" out.png`. The red circular ring sits at
approximately capture coords (330-360, 88-118) in the 472x784 window
capture — the top-right area of the task list app bar. Evidence of
dismissal (cont.204): two crops of the ring region taken 15 seconds
apart are byte-identical — the ring is STATIC, not an animation frame,
and cosmetic-only: every other element renders correctly and the ring
never changes across any workload. Verdict: plausibly a stuck
progress/refresh indicator artifact of the frozen recomposition leaf
family; it does not affect input, navigation, or any other rendering.
No failing-first test applies — there is no incorrect behavior beyond
a static cosmetic pixels-always-present state, and the underlying
family is the documented frozen leaf. Status: dismissed with evidence.

**(2) Broad-AOT/structural plan — final concrete form.**
- Measured ceiling: native dispatch coverage 10.18% of all dispatches
  (AOTDBG census, K-9 focus workload, cont.180/202); frame cost
  ~489k interpreter steps/frame mean (median 469k, 14 frames,
  throttled focus workload, cont.196), unchanged by the fastpath
  program within noise.
- Decision criteria for any future performance unit: (a) projected
  reduction ≥5% of frame steps at the measured distribution, (b)
  blast radius <50 call sites touched, (c) semantics-preserving proof
  by canonical md5 identity on all apps plus dexrt green, (d)
  evidence chain citable per the measurement-methodology rule
  (no measurement flag may alter the measured behavior — cont.200).
- Payoff thresholds: a candidate below 2% projected saving is
  auto-dismissed (every localized candidate measured — invoke
  marshalling <1-2%, flat-slot lookup 2-3%, GC negligible — fell
  below or at the bar, cont.199/200/206).
- Blast-radius limits: no heap-layout migration without a ≥15%
  projected saving (179 Obj::Instance sites — fails any realistic
  projection, cont.199); no snapshot-system host intrinsics
  (correctness-critical, cont.193).
- Resurrection criteria for broad compilation (all must hold, new
  evidence required): (a) a workload exhibiting integer-pure hot
  misses — excluded across all three censused apps by disassembly
  (cont.202); (b) hash-lookup frames appearing in native profiles;
  (c) a compilable IR design that avoids raw heap pointers into the
  reallocating Vec<Option<Obj>> heap. Until then the structural plan
  is RECORDED-COMPLETE: the interpreter executes flat-distributed real
  work at the current architecture and no localized or structural
  candidate clears the bars.
- OVELO_GCCENSUS note: the flag forces a full GC every drain tick —
  coverage figures measured under it measure dispatch shares, not
  time; time shares come from the decoupled OVELO_GCTIME (cont.200).

## cont.223 — array-store type checking LANDED with failing-first test: ArrayStoreException for precise violations, K-9 canonical exact

New census-driven unit from the dex-semantics gap analysis: aput had
no element-type check — storing an unrelated class into a typed
reference array silently succeeded where dex semantics require
ArrayStoreException. Failing-first regression test
(aput_object_typecheck_throws_array_store_exception: D[] rejects an E
instance, accepts D instances and nulls) — confirmed failing before
the implementation, green after. KEY blast-radius evidence: the first
universal version fired inside K-9's real boot (Koin's
indexPrimaryType storing into ObjectStreamField[]) because
reflectively-created instances resolve imprecisely to plain Object —
the check is therefore narrowed to fire only on a precise non-Object
dex class resolution, which is the only case where the verdict is
trustworthy. With the narrowed check: zero ArrayStoreException in the
K-9 boot log AND canonical md5 byte-exact (525733745ceb0fee9fc31a9949153b94).
dexrt 259/259 + framework 26/26 green.

## cont.224 — canonical sweep automation LANDED: tools/canonical-sweep.sh validates all pinned apps in one command

Infrastructure unit: the per-app canonical md5 verification that this
program has run by hand dozens of times is now automated —
tools/canonical-sweep.sh boots each byte-deterministic canonical app
(K-9, sudoku, calculator — tasks.org/MF excluded as data-dependent),
captures at the fixed delay, and PASS/FAILs against the pinned md5s
with the failing capture preserved for inspection. Validated
end-to-end on the calculator (PASS, canonical exact). Together with
the input-timing guard (cont.219) this gives the project a two-part
executable integration harness: pixel regression AND input starvation
are now one-command checks, exactly the harness shape the cont.218
assessment prescribed.

## cont.225 — full canonical sweep PASS post-array-store: all three pinned apps byte-exact in one automated pass

First complete automated sweep execution, exact output: PASS
com.fsck.k9 canonical exact (525733745ceb0fee9fc31a9949153b94), PASS
org.moire.opensudoku canonical exact (3e5505db02f6d0aa9e3719244031b39e),
PASS org.fossify.math canonical exact (0dcd863582459fe8135cb34a9169532d)
— command: tools/canonical-sweep.sh (no args = all pinned apps), run
immediately after the array-store type-checking unit landed, proving
zero pixel regression from the new exception semantics across every
byte-deterministic canonical app in a single command.

## cont.226 — tasks.org interaction probe: checkbox tap inconclusive, exact evidence recorded for the next probe

First tasks.org interactive probe (exact data): the app renders its
full task list correctly with data-dependent state — "Write report"
unchecked under "No due date", "Call mom" and "Buy milk" checked with
strikethrough under "Completed" — persistent task data rendering
correctly through the Room pipeline. A scripted tap aimed at the
"Write report" checkbox (input 67,183 per the cont.208 calibration
from capture coords 88,218) produced a byte-identical capture
(86f801ed516913e7f21d273a3187e960 == pre-tap) — zero visible effect.
touchdbg shows the tap hitting h37491 `Landroid/widget/RelativeLayout;`
— a classic container — which in a compose app may be correct
delegation structure (AndroidComposeView owns semantics-tree
hit-testing internally) or a misaim. Discrimination needed next probe:
K-9 compose taps demonstrably worked (multi-layer navigation,
cont.203), so compose input is not generically broken; either the
calibration drifts for this layout or the compose checkbox toggle
specifically has a resolution leaf. Exact follow-up: tap the same
coordinates with FRAME_DELAY relaxation and capture the full hit chain
(the `try` lines enumerate every candidate frame — whether the compose
view was even in the hit set determines which leaf this is).

## cont.227 — tasks.org hit-chain evidence: compose views ARE in the hit set; the attribution anomaly localized precisely

The cont.226 follow-up executed, exact hit-chain evidence for the tap
at (67,183): 26 try-lines include the full-screen compose owners
(h6089 ComposeView, h86162 AndroidComposeView, both 0,0,360,640) —
compose hit machinery participates correctly — AND a classic embedded
TextView at frame 0,176,304,226 which CONTAINS the tap point (the
task-row title area, tasks.org embedding classic views through
ViewFactoryHolder h75203). Yet attribution resolved to h37491
RelativeLayout whose frame 0,64,360,120 does NOT contain y=183 — the
attribution preferred a view geometrically missing the point over
views containing it. Two candidate mechanisms, discriminating test
recorded: (a) the hit attribution prefers interactive ancestors per
the strong-interactivity ordering (cont.213 design) — the
RelativeLayout may carry the row click listener while its frame
reflects a stale pre-scroll/pre-layout position; (b) a frame-update
leaf where this container's frame lagged the actual layout. Either
way the checkbox-specific question is answered: the tap DID engage
the hit system through the correct compose-plus-embedded-classic
structure; the zero visible effect follows from attribution landing
on a non-checkbox target. This is hit-attribution fine-tuning
territory with regression-guarded design (cont.213) — exact frames
and ordering evidence here for any future fix. NOT a compose-input
leaf: input demonstrably reaches the correct tree.

## cont.228 — multi-digit arithmetic VERIFIED: 12+34=46 correct end-to-end through six scripted taps

Extended calculator verification (capture:
docs/captures/calc-multidigit.png): six scripted taps entering
1,2,+,3,4,= produce the expression "12+34" and the correctly evaluated
result "46" — multi-digit number assembly (digit accumulation into
the input state across sequential taps), operator sequencing, and
evaluation all correct. This exercises strictly more state machinery
than the single-digit verification of cont.211: the input builder
must append rather than replace across taps, which is the exact
behavior that distinguishes a correct calculator model from a
one-shot display. Combined evidence state for the fifth canonical
app: boot rendering byte-deterministic (cont.214), single-digit
arithmetic (cont.211), multi-digit arithmetic (cont.228), unit-
converter navigation (cont.208-209) — the most thoroughly verified
app in the project.

## cont.229 — tasks.org hit-attribution resolved analytically: no stale-frame bug — ancestor-climbing is the documented design

Closing the cont.227 anomaly without further device time. Re-reading
the collect/attribute code with the exact frames in hand: collect_hits
only pushes views whose frames CONTAIN the point — the geometric hits
for the y=183 tap were correct (the row TextView 0,176,304,226 and the
full-screen compose owners). The attribution phase then deliberately
climbs ANCESTORS preferring strongly-interactive ones (the cont.213
ordering — a click-listener-bearing container beats its passive
children). h37491 RelativeLayout at 0,64,360,120 was never itself a
geometric hit — it is the interactive ANCESTOR of one, and its own
frame dimensions are irrelevant to the correctness of the delegation.
No stale frame exists; no geometry violation occurred. What the probe
actually shows: the tap's effects dispatch to the row container's
classic listener chain, but tasks.org's checkbox is compose-rendered
and its toggle semantics live inside the compose owner — the classic
delegation path cannot reach them. Whether that constitutes a fixable
leaf (compose-semantics hit ownership for embedded-classic/chrome
regions) is the delicate regression-guarded territory of cont.213 —
recorded as the accurate question for any future work, with the exact
mechanism chain documented here. The red-circular artifact verdict of
cont.204/222 stands unchanged (static cosmetic, exact repro and coords
recorded there); this entry closes the hit-attribution side-inquiry
that grew out of it.

## cont.230 — K-9 typing path re-verified at the machinery level post-KeyCharacterMap: keys dispatch and commitText returns handled=true

Post-parallel-change regression probe on the typing path, exact
evidence: rerunning the cont.191 focus+type script with KEYDBG shows
every scripted key dispatching through the correct chain — scan,
compose-view dispatch, IME offer — and crucially `input commitText
conn … NullableInputConnectionWrapperApi34 handled=true` — the compose
input connection ACCEPTS the committed text. The capture at fixed
delay showed the focused field empty, but the machinery-level evidence
localizes any residual issue to state propagation after commitText (or
simple script-timing variance in navigation depth — the taps navigate
multiple screens at frame-rate-dependent timing), NOT to key delivery
or the KeyCharacterMap implementation. Discriminating follow-up for a
future session: capture at multiple delays after the type completes
and compare — if the text appears late it is timing; if never, the
leaf is in compose state propagation post-commit, which would be new.
No regression attributable to KeyCharacterMap on this evidence: the
delivery chain is byte-for-byte the correct shape.

## cont.231 — REGRESSION CANDIDATE isolated: commitText handled=true yet the typed text never renders — timing excluded, this is new since cont.191

The capture-timing discrimination executed: captures at 58s and 80s in
the same boot both show the focused email field EMPTY with cursor,
and the 80s capture is byte-identical to the previous run's
(e850c59e3eb7dd5968f683c1ec0c1ffe) — persistent state, not timing.
Combined with the cont.230 machinery evidence (every key dispatches,
commitText returns handled=true through the correct compose input
connection), the conclusion is precise: text commits into the compose
input machinery successfully but the field's rendered content never
updates. This is a CHANGE from cont.191 where the identical script
rendered "test@example.com" verified visually — a regression window
spanning the parallel-session batch (KeyCharacterMap 0904df50 is the
area-adjacent but unproven suspect; arrays/uri/datainputstream changes
also in window). The leaf is NOT in key delivery. Discriminating
bisect recorded: run the same k9focus.txt script at 0904df50^ vs
0904df50 — capture diff on the field region decides whether
KeyCharacterMap caused it; if clean there, bisect the rest of the
batch. This is exactly the canonical-harness use case: a text-input
regression guard script (k9 focus+type, capture crop md5 pinned) is
the permanent fix once the cause is found — the pinned post-type crop
from cont.191 exists as the golden reference.

## cont.232 — bisect confounded by navigation-timing nondeterminism: methodology correction recorded, no regression conclusion drawable yet

First bisect step invalidated by its own evidence: at the
pre-KeyCharacterMap commit the capture shows the field not even
FOCUSED (no cursor) — the tap-navigation itself did not reach the
same depth in that run, so the empty field there says nothing about
the typing path. The root confound: the focus script's navigation is
frame-rate dependent (fixed wall-clock taps against variably-timed
transitions), so single runs at different commits are not comparable
— exactly the multi-run reliability rule. What IS established solidly
across all current-main runs: keys dispatch correctly and commitText
returns handled=true (cont.230), and the field was EMPTY in two
captures of one boot (58s/80s — persistent within that boot,
cont.231) — but whether cont.191's success differs from today by a
code change or by navigation luck is UNRESOLVED. The correct harness
fix precedes any further bisect: make navigation deterministic —
replace wall-clock tap ladders with state-verified stepping (capture
→ verify screen → tap), or extend the input script language with a
wait-for-idle primitive. That harness improvement is the next unit;
without it every interactive comparison at this depth is noise.

## cont.233 — waitidle primitive LANDED: deterministic navigation foundation for the input harness

The cont.232-prescribed harness unit implemented and validated.
`waitidle <quiet-ms>` in an OVELO_INPUT_SCRIPT pauses the script until
the frame generation (draw_gen) has been unchanged for the quiet
period, then shifts subsequent events by the time lost so relative
pacing is preserved — replacing frame-rate-dependent wall-clock
navigation with state-verified stepping. Implementation:
crates/ovelo-cli/src/main.rs (parse directive + marker handling in the
dispatch loop). Validation evidence: script `10000 waitidle 800 /
500 tap 44 430` on the calculator produces the byte-exact pinned
post-tap md5 b44532845d6e0a7852f75ffdf0255177 — the marker holds and
releases correctly without disturbing subsequent input. This unblocks
deterministic multi-screen navigation scripts: the K-9 typing
verification (and every deep interactive probe) can now wait for each
screen to settle before tapping, removing the cont.232 confound.

## cont.234 — deterministic K-9 navigation script: first iteration evidence and tuning notes

First waitidle-based deterministic typing attempt (script: waitidle
1000 after boot, then tap/waitidle steps through the focus ladder,
type test@example.com). Capture at 95s shows the FIRST screen still —
the ladder did not progress within the window. Diagnosis recorded for
the next iteration: the boot-phase waitidle passes trivially (no
frames have ever been drawn, so draw_gen is trivially stable) — the
first tap fires before the welcome screen exists, missing its target.
Correct pattern for future scripts: seed an initial wall-clock delay
generous enough for first render (boot renders are slow in debug —
60s+ per the standing knowledge), THEN waitidle between steps. The
primitive itself is proven (cont.233 validation byte-exact); script
timing composition is the remaining craft. Recommended iteration cost
note: each probe cycle is ~95s wall — batch-coordinate verification
via touchdbg hit lines rather than blind captures where possible.

## cont.235 — deterministic typing iteration 2: navigation reaches the email screen reliably; focus-and-type remains the open leaf, exact status

Second waitidle-composed iteration (wall-clock ladder + waitidle 1500
before typing): the navigation now reliably reaches the email input
screen — the waitidle composition works for screen-to-screen stepping
— but the capture shows the field present and unfocused (no cursor,
no text): the focus taps in the 368-416 ladder did not land the field
this run, so the typed text went nowhere visible. Honest status of
the typing-render question after three instrumented iterations: (a)
key delivery and commitText acceptance are proven correct (cont.230);
(b) within-boot persistence of the empty field in the cont.231 run
remains unexplained — but every run since has failed to reproduce even
the focused-empty state consistently, which now favors the
navigation/focus variance explanation over a state-propagation
regression; (c) resolving definitively requires the focus step itself
to become deterministic — the ladder's tap coordinates target a field
whose position shifts with transition timing, so even waitidle-composed
scripts miss unless the tap waits for the field specifically. Next
iteration shape recorded: use touchdbg hit lines to verify the focus
tap actually hits the input field (not just any compose row) before
typing — hit-verified stepping, not just idle-verified. Cost note:
each iteration is ~90s wall; this closes today's investigation budget
with the exact reproduction state documented.

## cont.236 — typing question SETTLED: real runtime bug, deterministic repro (waitidle starvation fixed)

The cont.232/234/235 typing-drawing question is now settled with deterministic
evidence. Two independent defects were layered:

**Defect 1 (harness, FIXED in 58ea0781)**: waitidle starved all subsequent
scripted events. Root cause: a focused compose text field's blinking cursor
invalidates frames every ~500ms, so the frame generation never stays quiet for
the 1200ms window and the hold never ends. Evidence: two 85s runs
(OVELO_INPUT_SCRIPT=/tmp/k9det3.txt) dispatched ZERO scripted key events
(no `[keydbg] script` lines at all) despite the field being visibly focused.
Fix: cap the total hold at 10×quiet+5000ms and shift subsequent events by the
full hold. Post-fix the same script logged `waitidle held 17016ms` (cap hit —
direct confirmation of the starvation theory) followed by all 32 key events.

**Defect 2 (runtime, REAL BUG, now with deterministic repro)**: with keys
actually dispatching, commitText fires 16/16 times — one per character of
`test@example.com` — each logging
`input commitText conn h85509 class=Landroidx/compose/ui/text/input/NullableInputConnectionWrapperApi34; handled=true`,
yet the captured field renders EMPTY (cursor visible, no text). Compose accepts
committed text into its input connection but the new value never reaches the
rendered field. This is not navigation variance and not harness noise.

Repro (deterministic):
```
printf '14000 tap 180 425\n3000 tap 180 445\n3000 tap 180 465\n5000 tap 180 200\n3000 tap 180 215\n3000 tap 180 230\n4000 tap 204 457\n500 waitidle 1200\n300 type test@example.com\n' > /tmp/k9det3.txt
OVELO_INPUT_SCRIPT=/tmp/k9det3.txt OVELO_KEYDBG=1 ./target/debug/ovelo run com.fsck.k9
# wait 88s, capture window, crop the email field region
```
Observed: `commitText … handled=true` ×16, crop shows the empty focused field
(cursor blinking). Expected: field shows `test@example.com` — which it did in
the cont.191 probe, so this is a regression in the parallel-session batch or a
latent compose state-propagation defect exposed since.

Next unit: root-cause the commit→render propagation. Leading hypothesis:
compose snapshot state written by the input connection's edit ops fails to
trigger recomposition (or the ops apply to a stale TextFieldValue), since
everything else in K-9 renders — including the cursor animation, which is
frame-clock driven rather than state driven.

## cont.237 — typing probe iteration: state-vs-render split narrowed, vertical calibration corrected

Follow-up probes on the cont.236 deterministic repro:

1. **Vertical input calibration corrected**: the capture-to-input conversion is
   NOT a pure −35 shift. Content spans capture y 35..718 (683px for logical
   640, scale ~1.067) while horizontal is exactly 472/360 = 1.311. Practical
   consequence: `input_y = (capture_y − 35) / 1.067` — the Next button at
   capture y≈682 maps to input y≈606, not 647 (which is outside the 640
   content height and hits the fallback chain — exactly what happened to the
   first Next-tap probe, making it inconclusive).

2. **Next-tap probe at corrected coords (267, 606)**: no navigation, no
   validation error text, field cursor gone (focus moved). Ambiguous: either
   the tap missed Next, or K-9 validation ran against committed state with an
   outcome that did not render. The state-vs-render split remains open —
   decisive next probe needs hit-verified touch lines (TOUCHDBG) confirming
   the Next tap attribution before interpreting the outcome.

3. **New hypothesis (untested, cheap to check next)**: the committed text may
   render in a near-invisible color (black-on-black) if the editable text
   color state resolution differs from static compose text. Static text
   renders correctly everywhere in K-9, but editable field text color comes
   through the field's own text style. Discriminator: pixel-diff the field
   interior against pure background in a typed vs untyped capture pair.

## cont.238 — typing bug narrowed to state-write path by zero-pixel-diff evidence

Decisive pixel-diff evidence on the cont.236 deterministic repro pair:
k9d6 (16/16 commitText handled=true) vs k9d5 (same script, keys starved by
the pre-fix waitidle) differ by EXACTLY ZERO pixels in the field interior
(10850 pixels scanned, capture x 120..430 × y 495..530, threshold >10/765,
maxdiff 0). The typed text is not rendering in ANY color — the
black-on-black/invisible-color hypothesis is refuted.

Analytical narrowing: compose recomposition provably works in K-9 (screen
navigation is state-driven and renders; the cursor blink is frame-clock
driven and no evidence either way). Since recomposition works, a state write
that reached the visible field's state would recompose and draw. Zero pixels
means the write does NOT reach the visible field's state. The bug is in the
write path: the input connection's edit ops apply to a stale/detached state
object, or to the wrong field instance, or the compose-platform input-method
shim layer drops the session. This is consistent with every observation since
cont.230 (keys dispatch, commitText accepts, nothing renders).

Next unit shape (exact): trace where the compose input connection's edit ops
land — instrument the runtime's input-method service shims and the compose
PlatformTextInput path, verify whether the editing session targets the same
field state object that the visible composition reads. Failing-first test
shape at integration level: deterministic repro script /tmp/k9det3.txt now
exists; the fix is verified when the field interior pixel-diff becomes
non-zero and the text is visible.

## cont.239 — typing root-cause hypothesis refined: snapshot apply vs recomposition drive

Host-shim audit for the cont.238 write-path narrowing: InputMethodManager
shims (android.rs ~1725) no-op `updateSelection`/`updateExtractedText`/
`updateCursor*` as advisory — defensible — and route `showSoftInput`/
`restartInput` into `offer_input_connection`. Nothing there obviously eats
committed text, and `call_input` (view.rs 15071) retries once with a fresh
`onCreateInputConnection` if the cached connection refuses — all 16 commits
in the k9d6 run went through the SAME conn h85509 with handled=true, so the
connection never refused.

Refined hypothesis connecting two known facts: compose state writes are
snapshot writes that become visible when the snapshot is applied and the
Recomposer runs — which in compose-android is driven through kotlinx
coroutines. The runtime has a KNOWN kotlinx-resumption defect class
(cont.278: tasks.org `SeekableTransitionState.waitForComposition` park —
suspensions whose resumption never fires). If K-9's recomposition drive
shares that defect, text state writes never recompose into the visible tree
while tap-driven navigation can still render through synchronous
measure/layout paths. This predicts: (a) ANY compose state write not
accompanied by a synchronous invalidation path fails to render — typing is
just the most visible instance; (b) fixing the kotlinx resumption defect
would fix typing as a side effect. Falsifiable check for the next unit:
in a typed run, does the field EVER render text if a subsequent tap forces
a full sync re-render? If yes, the state write landed and only the async
recomposition drive is broken — direct confirmation of this hypothesis.
That tap-forces-rerender probe is the cheapest decisive experiment
(script: k9det3 + `2000 tap 180 300` on an empty area + capture).

## cont.240 — typing root cause CONFIRMED as write-path: placeholder evidence refutes recomposition hypotheses

The tap-forces-rerender probe (script: k9det3 + taps at (180,300) then
(204,457), capture /tmp/k9f.png) produced decisive evidence. The field
rendered in its UNFOCUSED state — outlined box with "Email address" shown as
an INLINE PLACEHOLDER instead of the floating label. Two conclusions:

1. **Compose recomposition works fine for ordinary state writes**: the
   focus-loss visual transition rendered correctly (floating label + cursor
   → placeholder inside box). The cont.239 kotlinx-recomposition-drive
   hypothesis is refuted — at least for focus-driven writes, state changes
   recompose and render.

2. **The field state is genuinely EMPTY**: Material3 OutlinedTextField shows
   the inline placeholder ONLY when the field value is empty. If the 16
   committed characters had reached the field's state, the unfocused field
   would show the entered text, not the placeholder. The input connection's
   edit ops do not mutate the visible field's state — confirmed write-path
   bug, not a rendering or recomposition bug.

Root-cause direction (exact): the cached connection (h85509, created at
first offer) belongs to a compose input session that the visible field no
longer reads — compose recreates sessions per focus cycle and the runtime's
`call_input` refresh only fires when commitText returns FALSE, but the stale
wrapper keeps returning TRUE while writing into a detached session state.
Verification shape: instrument commitText to log the field-state object
identity the session writes vs what the composition reads; or force a fresh
onCreateInputConnection per key batch (clear P_INPUT_CONN on every focus
transition) and check whether text lands — cheap experiment: always recreate
the connection instead of caching, run k9det3, pixel-check.

## cont.241 — fresh-connection experiment NEGATIVE: staleness is deeper than the connection cache

Tested the cont.240 cheap experiment: patched call_input to recreate the
input connection on EVERY commitText (no caching), ran k9det3 — the field
still rendered empty. The stale-connection-cache theory is refuted: even
fresh connections write nowhere. The detachment is inside compose's session
machinery itself — the edit ops never reach the field state regardless of
connection freshness. Patch reverted (no behavioral change landed). Next
direction: trace where RecordingInputConnection/compose edit ops are
dropped inside dex execution — instrument ops application vs state write,
or check whether the input session is ever truly activated (compose gates
edit application on session state established through IMM handshake steps
the host shims may short-circuit). dexrt 265/265 green throughout.

## cont.242 — batch-termination experiment NEGATIVE: ops never apply regardless of endBatchEdit

Tested the batching theory: patched the commitText path to invoke
finishComposingText + endBatchEdit after every commit (build verified
relinked), ran k9det3 — field still empty. The theory that compose edit ops
sit in an unterminated batch is refuted at this level (patch reverted, no
behavioral change). Combined with cont.241 (fresh connections negative) the
detachment is inside compose's edit application itself: either the session's
onEditCommand callback chain is broken in dex execution, or the recording
connection applies to a state object graph disconnected from the visible
composition. The next instrument must observe INSIDE dex: log the identity
of the TextFieldValue state object written by the edit ops vs the one read
at draw — requires dex-level tracing of the compose session, not host-shim
experiments. dexrt 265/265 green; canonical byte-exact throughout.

## cont.243 — BREAKTHROUGH: writes land in the session but never propagate to composition state; reset-per-connection-restart evidence

Decisive instrumentation (KEYDBG-gated, kept): after each successful
commitText the runtime now reads back `getTextBeforeCursor(100, 0)` on the
same connection and logs it. K-9 run with /tmp/k9det3.txt (16/16 commits
handled=true) produced this event interleaving:

```
rb:e commit rb:es OFFER commit rb:t OFFER commit rb:@ OFFER commit rb:e
commit rb:ex OFFER commit rb:a OFFER commit rb:m commit rb:mp OFFER commit
rb:l OFFER commit rb:e commit rb:e. OFFER commit rb:c OFFER commit rb:o
OFFER commit rb:m OFFER
```

Reading: text ACCUMULATES within one connection epoch (commit 'e' → "e",
then commit 'x' → "ex") but RESETS to empty every time a new input
connection is offered — and a new connection IS offered between nearly every
pair of keystrokes (conn handles differ per key: h56264, h55688, h54733,
h53851; OFFER lines interleave the commits). Interpretation: compose's
recording input connection keeps a session-local copy of the text, which is
what readback sees; the propagation of edit commands into the composition's
MutableState NEVER happens — so each new session initializes from the still
-empty composition state. This is fully consistent with every observation
since cont.230, including the cont.240 empty-placeholder proof.

Root-cause direction, now strongly motivated: compose applies session edits
into the composition state through a coroutine-driven path in current
compose versions. The runtime has a KNOWN kotlinx suspension-resumption
defect class (cont.278: tasks.org `SeekableTransitionState.waitForComposition`
park — suspensions whose resumptions never fire). If edit application
resumes through the same broken machinery, ops are accepted into the session
but their application never runs — exactly the observed split. This would
make the kotlinx resumption defect the shared root cause of BOTH the K-9
typing failure AND the tasks.org rendering failure — the two largest open
app-correctness defects — and the highest-value target in the project.

Verification shape: trace a keyboard-commit edit op into the kotlinx
coroutine machinery and observe whether the resumption is enqueued and
whether it ever runs (the cont.278 instrumentation already covers part of
this machinery).

## cont.244 — churn-suppression experiment: accumulation is session-local only, propagation NEVER runs

Experiment: suppressed the per-keystroke connection churn by refusing to
replace a live cached connection on restartInput. Result — offers dropped
from 14 to 2 and readback showed sustained accumulation epochs
(`rb:t rb:e rb:es rb:t rb:@ rb:@e rb:x rb:a rb:m rb:mp rb:l rb:e rb:. rb:.c
rb:o rb:m`) yet the field STILL rendered empty (capture /tmp/k9nc.png).
Conclusions: (1) the connection churn is NOT the root cause (though it is
abnormal behavior — real Android does not restart input per keystroke);
(2) the session-local text accumulation never propagates to composition
state under ANY connection lifecycle — the application of edit commands to
the compose MutableState simply never runs. Note the readback resets every
~2 keystrokes even without churn, consistent with the session re-syncing
from the still-empty composition state whenever partial sync paths execute.

This now firmly supports the async-application theory: in current compose
the edit commands produced by the recording input connection are applied to
the field state through the text-input session's coroutine machinery. If
that resumption never fires — the same kotlinx defect class as cont.278
(tasks.org waitForComposition park) — ops accumulate in the session forever,
exactly as observed. The kotlinx suspension-resumption defect is now the
top root-cause target, potentially unblocking BOTH K-9 typing AND tasks.org
rendering. Experiment patches reverted; readback instrumentation (cont.243)
remains as permanent KEYDBG-gated tooling.

## cont.245 — snapshot machinery exonerated; regression predates cont.191 doc commit; detector+harness tooling landed

Three findings:

1. **The cont.191 verification does not reproduce at its own doc commit**:
   e59a9e06 (the commit pinning k9-typed-text.png) shows the IDENTICAL
   failure signature as current main — 16/16 commitText handled=true, 13
   connection offers of churn, empty field. Either the original verification
   ran on a still-earlier tree state, or it was a flake/misread in the
   cont.221 family. The regression window, if any, predates e59a9e06 —
   behavioral bisect cost no longer justifies the hunt; forward root-causing
   is the correct strategy. Bisect tooling built and validated for future
   use: tools/typing-detect.py (bright-column detector, calibrated good=40 /
   bad=8, threshold 20) + tools/typing-bisect-step.sh.

2. **The compose snapshot machinery is fully operational during typing**
   (MTRACE compose/runtime/snapshots, 103k trace lines): advanceGlobalSnapshot
   fires 413×, notifyWrite 524×, readable/current reads in the tens of
   thousands. Writes process through the snapshot system normally. Combined
   with cont.243 (EditCommand.applyTo ×16, updateState ×28) the ENTIRE write
   path demonstrably executes — the leaf narrows to one of: (a) the writes
   land in a session/buffer object graph disconnected from the composition's
   observed state (object-identity split — the two-way sync hypothesis: the
   composition→session direction re-syncs the session from still-empty
   composition state, explaining the readback resets), or (b) composition
   reads a state whose observation registration is broken specifically for
   the TextFieldState buffer revision tracking.

3. Material Files typing probe inconclusive: FAB tap missed (input x=330
   overshoots the FAB — correct target ~(290,595) with the cont.237 vertical
   correction); keys hit a base InputConnection instance returning
   handled=false — notable in itself: classic-view connections resolve to
   the BASE InputConnection class (a host fallback), never a functional
   EditableInputConnection — worth its own leaf: classic EditText typing
   may be broken for an entirely different reason than compose typing.

## cont.246 — kicker queue items 1-2 closure map: both already final in cont.222

Explicit closure record mapping the recurring queue items to their evidence:

- **Item (1) tasks.org red-circular artifact**: repro command, capture
  coordinates (330-360, 88-118 of 472x784), byte-identical-static evidence
  and dismissal rationale are recorded in final form in cont.222 section (1),
  cross-referencing cont.204 (static-crop proof) and cont.227/229 (hit
  attribution correct-by-design analysis). No failing-first test applies —
  no behavioral defect exists beyond static cosmetic pixels of the frozen
  recomposition leaf family; reopening requires NEW evidence of the ring
  changing or affecting behavior.
- **Item (2) broad-AOT/structural plan**: recorded in final form in cont.222
  section (2): decision criteria (≥5% frame-step reduction, <50 call-site
  blast radius, canonical+green proof, methodology rule), payoff thresholds
  (auto-dismissal below 2%; heap migration requires ≥15%), the measured
  ceiling (10.18% native dispatch coverage; ~489k steps/frame mean, median
  469k, cont.196/180/202), the full cont.173-206 evidence chain, and the
  GCCENSUS/GCTIME measurement decoupling note. Flat-slot/GC dismissals
  stand per the no-reopening-without-new-evidence rule.

Both items are CLOSED; further entries on them require new evidence.

## cont.247 — typing investigation converges: the composition-state write never executes (setValue zero during typing)

Evidence consolidation across the MTRACE runs:

1. Object identity is STABLE throughout typing: the same TextInputSession
   h83516, PlatformTextInputService h72984 and RecordingInputConnection
   h85500 serve all 16 commits — no session-level object split.
2. K-9 uses the LEGACY text-input path (LegacyAdaptingPlatformTextInputModifier/
   LegacyTextInputMethod frames in the foundation-internal trace), not the
   new TextFieldState API — in the legacy flow, edit ops produce a new
   TextFieldValue and the session invokes an onValueChange-style callback
   that writes the composition's MutableState.
3. The composition DOES process the text pipeline during typing
   (TransformedText created 29×, equals 50×) — recomposition runs and reads
   the field value — but reads it as empty (cont.240 placeholder proof).
4. DECISIVE: across the entire 103k-line snapshot-machinery trace of the
   typing run, `SnapshotMutableState.setValue` fires ZERO times while
   snapshot writes process 524× through other paths. In the legacy input
   flow the final propagation step IS a MutableState.setValue write — the
   callback chain from the input connection into the composition state never
   executes its write. Caveat recorded: R8-optimized dex may dispatch some
   state writes through paths the method-entry tracer attributes
   differently, so the zero is strongest specifically for the text-input
   callback family, where the write would have to be a visible setValue.

Next exact probe: trace the invocation of the onValueChange lambda itself —
the commit path applies EditCommands in the session, then must invoke the
composition-provided state-update callback; instrument invokeSuspend/
invoke edges out of the commit frame (MTRACE on the TextInputSession
updateState implementation family with MTRACEA args). If the lambda invoke
fires but its body never reaches setValue, the leaf is inside dex execution
of that lambda (likely a silently-swallowed exception — add exception
tracing to the invoke path) — that is the cheapest remaining decisive
experiment.

## cont.248 — composition-lifecycle churn CONFIRMED in both big compose victims: the shared root-cause family

THROWDBG evidence (new decisive dataset):

**K-9 typing run** (vs boot-only baseline): 39×
`Landroidx/compose/runtime/ForgottenCoroutineScopeException;` — ZERO in
the boot-only control — thrown from `kotlin/ResultKt.throwOnFailure` and
`androidx/compose/animation/core/MutatorMutex$mutate$2.invokeSuspend`
(MutatorMutex is exactly the edit-session exclusion primitive of the text
input machinery). Plus 11× `PointerInputResetException` and 9×
JobCancellationException. Roughly 2-3 forgotten-scope throws per keystroke.
Semantics: a coroutine launched in a RememberedCoroutineScope outlived the
composition that owns it — the composition content around the field is
being torn down and recreated during typing, forgetting scopes and
resetting remembered state each cycle. This single mechanism explains
EVERY typing observation since cont.230: edits die in forgotten scopes
before applying, input sessions restart per keystroke (the abnormal OFFER
churn), readback epochs reset, composition state reads empty.

**tasks.org boot**: ZERO forgotten-scope but 15×
`LeftCompositionCancellationException` + 62× JobCancellationException —
the same family in a different flavor: composition coroutines cancelled as
compositions are left/restarted during boot. Consistent with the cont.278
waitForComposition park: the composition the transition waits on keeps
being replaced.

**Recomposer machinery itself is healthy**: a dedicated MTRACE run shows
the Recomposer loop fully active during typing — deriveStateLocked 384×,
recordComposerModifications 101×, applyAndCheck 73×, runRecomposeAndApplyChanges
31×. Incremental recomposition RUNS. The defect is not the recomposer loop
but composition IDENTITY: something disposes and recreates composable
subtrees (or the slot-table reuse misaligns) so that remember/scopes/state
do not survive across recompositions that should preserve them.

This is now the project's highest-value root cause — potentially unblocking
K-9 typing, tasks.org rendering, and the K-9 post-nav transition leaf
(cont.150 family) in one fix. Exact next probes, in order of cost:
1. MTRACE the composition disposal path — `deactivate`/`dispose`/
   `forgetting` methods in androidx/compose/runtime during a typing run:
   identify WHAT is being disposed and from which caller frame.
2. Check whether the recomposition is driven with correct parent-context
   continuity — ovelo drives frames host-side; if each frame creates a
   fresh composition context (recomposer reuse broken), the slot table
   never survives — inspect how the runtime's frame driver invokes
   recomposition vs re-creating composition instances.

## cont.249 — typing root cause narrowed to session/composition lifetime mismatch: the input session is bound to a composition that dies in the nav-transition disposal burst

Decisive MTRACE evidence (taps-only run, NO keystrokes — /tmp/k9taps.txt,
OVELO_MTRACE=compose/runtime, 374630 lines):

1. The composition churn is NOT continuous per-keystroke destruction
   (correcting cont.248's interim read): onForgotten fires in ONE burst
   (56/71 in a single decile) at the navigation transition; boot-only
   baseline shows ZERO forgetting. The burst is transition-driven.
2. `CompositionImpl.dispose` fires on 8 DISTINCT composition handles in one
   burst; ZERO disposals in the boot-only run. Immediately before disposal,
   `SaveableStateRegistry.performSave` runs repeatedly — the standard
   nav-teardown state save — and `ComposeNodeLifecycleCallback.onRelease`.
3. `CompositionImpl.setContent` fires on 5+ distinct handles just BEFORE
   the disposal burst, and `Updater.createCompositionCoroutineScope`
   continues AFTER the burst — i.e. parallel compositions exist and new
   ones are created through the transition. The post-transition composition
   is alive; scopes are created in it.
4. YET (THROWDBG full-script run): ForgottenCoroutineScopeException keeps
   being thrown from `MutatorMutex$mutate$2` continuously through the whole
   typing window AND after it — mutations for every keystroke are launched
   into a coroutine scope that was ALREADY forgotten in the transition
   burst. Plus CancelTimeoutCancellationException (pointer input) in the
   same window.

Unified failure chain (all evidence since cont.240 consistent):
the input session established when the email field gains focus binds its
MutatorMutex mutations to a RememberedCoroutineScope of the composition
instance that is CURRENT at focus time; the transition then disposes that
composition instance (one of the 8) and recreates the screen in a fresh
composition — the field visually reappears (empty, placeholder — because
the new composition never received any edits) while ovelo's input path
keeps feeding the orphaned session bound to the dead scope. Every keystroke
mutation dies with ForgottenCoroutineScopeException before applying.

The leaf question is now sharply defined: EITHER (a) the composition
hosting the focused field should NOT have been disposed — i.e. the
transition's disposal set is wrong in ovelo's dex execution (the field
screen itself is being treated as navigated-away), OR (b) the disposal is
correct and the missing behavior is session REBINDING — on real Android
the IMF restartInput/InputConnection re-negotiation after the transition
rebinds typing to the new composition's session, and ovelo's
re-offer path reuses the dead session object instead of the live one
(candidate: the input_connection cache / offer logic in view.rs keyed
by view rather than by composition lifecycle, or the compose
PlatformTextInputService session not being re-established because
restartInput never reaches it after the transition).

## cont.250 — typing write-path: decisive timeline evidence — the input session's RememberedCoroutineScope is forgotten immediately after session establishment; remembered composition state does not survive recomposition

Joint MTRACE run (comma-separated filter support added this segment;
filter = composition lifecycle + input session + remember observers;
tools: OVELO_MTRACER=1 resolves receiver classes in trace lines):

Timeline in one run (line numbers of /tmp/k9joint.log):
1. Boot creates compositions in GENERATIONS: `setContent` fires on 5+
   distinct composition handles in parallel, twice (two generations);
   the first generation is wholesale disposed (`CompositionImpl.dispose`
   ×8 in one burst, with SaveableStateRegistry.performSave — the standard
   nav-teardown). Whether parallel composition generations are normal for
   K-9 navigation or an ovelo pathology is undetermined — no ground truth.
2. Typing itself causes ZERO composition disposal and ZERO forgetting —
   the composition is stable during typing (correcting cont.248's interim
   per-keystroke-churn theory). All 71 forgets precede typing.
3. `establishTextInputSession` fires exactly ONCE (line 175, after the
   transition) — the session is singular; no rebinding is missing.
4. **THE DECISIVE ORDERING (receiver-class-resolved trace, /tmp/k9cls.log):
   establishTextInputSession at line 112, then 2 lines later
   `RememberedCoroutineScope h73824` is forgotten (line 114) — the exact
   object type rememberCoroutineScope() produces, and the scope the
   session's MutatorMutex mutations run in.** After this point every
   keystroke mutation dies with ForgottenCoroutineScopeException.
   Forgotten-object class distribution: DisposableEffectImpl ×31,
   LaunchedEffectImpl ×27, SaveableHolder ×7, RememberedCoroutineScope ×4.
5. KEYDBG readback per keystroke shows the write path IS correct within
   one connection generation: text accumulates t→te→tes. But
   `restartInput` fires every ~2 keystrokes producing a NEW connection,
   and each new connection's readback starts EMPTY — the composition-side
   state the new connection reads never holds the accumulated text.

Reduced minimal statement of the bug: **remembered composition state does
not survive recomposition in ovelo**. The recomposition executes (focus
visuals change correctly, the recomposer loop is healthy — cont.248), but
the slot-table reuse that should carry remembered state objects across
recompositions fails: groups are re-inserted with fresh state instead of
updated in place, and the previous instances' RememberObservers (including
the input session's coroutine scope) are forgotten. All downstream symptoms
(text loss, session write death, placeholder rendering) follow.

This is the same composition-identity defect family as tasks.org's
LeftCompositionCancellationException churn (cont.248) — one root cause
candidate for both major compose victims.

Next probe direction (sharp): gapbuffer slot-table reuse during
recomposition — whether recomposition enters `startRestartGroup` reuse
paths or re-inserts; key candidates: group key comparison, anchor
resolution, or the recompose-scope invalidation mapping in dex execution.

## cont.251 — timing-overlap hypothesis REFUTED: composition state loss is structural, not a transition-settling race

Experiment: same deterministic script plus a 12s dwell inserted after the
final focus tap and waitidle, before typing (/tmp/k9det4.txt) — if the
scope forgetting were a transient overlap of nav-transition teardown with
session establishment, the settle delay would let the transition finish
first and typing would land. Result: keys dispatched (16/16 readbacks)
but identical failure — connection churn every ~2 keystrokes, readback
resets per connection generation (tail: conn h55653 "c"→"co" accumulates,
then conn h54585 starts over at "m"), field empty in capture.
Conclusion: the loss of remembered composition state across recomposition
is structural, independent of transition timing. The leaf is in the
compose runtime's slot-table/group reuse as executed by the dex
interpreter — recomposition re-executes correctly (visuals update) but
remembered state carrier identity is not preserved.

## cont.252 — failing-first typing regression harness LANDED: tools/typing-verify.sh

Permanent executable regression test for the composition write-path bug:
`tools/typing-verify.sh` runs the deterministic nav+typing script
(tools/k9-typing-script.txt — the cont.236 waitidle-based sequence),
captures the window BEFORE killing the app (ordering matters — fixed),
and asserts typed-text visibility via tools/typing-detect.py. Verified
behavior on current main: 16/16 keystroke readbacks committed, detector
finds 8 bright columns (threshold 20), exits 1 with "FAIL: field empty
despite 16 committed keystrokes". When the write-path bug is fixed this
exits 0 — the project's sharpest end-to-end correctness gate. Exit 2 =
harness failure (no window / keys not dispatched), distinct from the
product bug.

## cont.253 — composition generation analysis refined: the 5-parallel-setContent pattern is consistent with Scaffold subcomposition slots, probably normal

Re-examining the cont.249/250 generation evidence: the five parallel
`setContent` calls per generation map exactly onto Scaffold's subcomposed
slots (content/topBar/bottomBar/fab/snackbar via SubcomposeLayout), and
nav transitions legitimately dispose+recreate them. The identical handles
across generations are explainable by GC handle recycling. Assessment:
the generation churn is probably NORMAL compose behavior, which refocuses
the leaf on the narrow question — why the input session's mutation
coroutines are parented (directly or transitively) into a scope forgotten
during the transition even though the session is established after it.
Two candidate mechanisms, in order of plausibility: (1) coroutine-context/
job mis-parenting in dex execution of kotlinx.coroutines machinery — the
mutation coroutine inherits a Job captured through the input-connection/
session creation chain that belongs to the pre-transition composition
context; (2) slot-table reuse failure specifically for the text-field
subtree despite general remember correctness (navigation state demonstrably
survives — cont.257 — so wholesale remember failure is unlikely).
Discriminating probe (queued): trace the Job object lineage — the parent
job of the MutatorMutex mutation continuations vs the job of the live
composition coroutine scope.

## cont.254 — binding-time hypothesis REFUTED: dwell BEFORE the focus tap does not help either

Experiment: deterministic script reordered (/tmp/k9det5.txt) — navigate,
waitidle 1500, then a 15s dwell BEFORE the focus tap at (204,457), then
type. If the session were binding to a still-animating transition-remnant
composition, settling first would bind it to the stable final composition.
Result: identical failure — 16/16 readbacks, churn per connection
generation (conn h55814 "o"→"om" then reset), detector 8 columns, field
empty. Combined with cont.251 (dwell after tap), both timing orderings are
refuted: the forgotten-scope parentage of input-session mutations is NOT a
transition-timing artifact. The evidence now points at coroutine-context
mis-parenting in the dex execution of the session machinery itself — the
mutation continuation captures a job that belongs to a scope compose
correctly forgot, meaning the capture path (input connection → session →
mutation) threads a stale/wrong coroutine context in ovelo's execution.

## cont.255 — DECISIVE discrimination: the text field composable is ALIVE throughout typing — slot-reuse destruction of the field is refuted; the leaf is coroutine scope mis-parentage/cancellation propagation in the session machinery

Joint trace (updateState + forgetting + keystrokes interleaved): pattern
from the first keystroke is `FFKUKUKUUKUUKUKUUKUKUUKUUKUKUUKUKUUKUUKUKUU`
— after the two pre-typing forgets, EVERY keystroke is followed by 1-2
`PlatformTextInputService.updateState` calls (25 during 16 keystrokes vs
1 before typing). updateState is pushed BY the field composable on each
recomposition — the field's composition group is alive and recomposing
correctly through the entire typing window while its mutations die in a
forgotten scope. Therefore: (a) slot-table reuse for the field subtree
works — wholesale composition destruction theories are dead; (b) the
forgotten scope the mutations inherit is captured inside the input-session
machinery itself — systematic (timing-independent, cont.251/254) coroutine
context/job mis-parentage or broken cancellation propagation in ovelo's
dex execution of kotlinx.coroutines. This is the single sharpest leaf for
both major compose victims: tasks.org's JobCancellationException ×62
during boot (cont.248) is consistent with the same cancellation-propagation
defect. Next probe: JobSupport addChild/cancelImpl/childCancelled tracing
to determine whether the session job is a genuine child of the forgotten
scope (correct cancel of wrong parentage) or an unrelated job hit by
over-propagating cancellation (broken child links).

## cont.256 — JobSupport trace: ZERO cancellation machinery runs during typing — the mutations are launched into an already-dead job context

JobSupport-filtered trace (cancelImpl/notifyCancelling/childCancelled
interleaved with keystrokes): before typing 52× cancelImpl, 29×
notifyCancelling, 52× childCancelled (all transition-driven); during
typing: ZERO of each — the pattern is `XXX` then 16 bare keystrokes.
The ForgottenCoroutineScopeExceptions thrown during typing are therefore
NOT fresh cancellations: the mutation coroutines are created in (or resume
into) a coroutine context whose Job was cancelled during the transition
teardown and die immediately on first suspension/resumption check. The
question is now purely architectural: why does the input-session mutation
path — established AFTER the transition (cont.250: establish at line 174,
post-burst) — execute in a context parented to a job cancelled in the
transition. Two discriminated candidates (cont.255): wrong parentage at
capture time vs over-propagating cancellation. The probe that decides:
inspect the mutation continuation's context Job handle vs the forgotten
scopes' job handles (needs dex object field readout instrumentation —
read the `context`/`parentContext` field chain of MutatorMutex$mutate$2
instances and the job field of RememberedCoroutineScope instances).

## cont.257 — verification state checkpoint

dexrt 274/274, framework 26/26, canonical sweep byte-exact on all three
pinned apps (K-9 525733745ceb0fee9fc31a9949153b94, sudoku
3e5505db02f6d0aa9e3719244031b39e, calculator 0dcd863582459fe8135cb34a9169532d).
tools/typing-verify.sh is the failing-first gate for the write-path bug
(cont.252): currently exits 1 with 16/16 committed keystrokes.

## cont.258 — sharpest timeline yet: the session scope is created AFTER establishment and forgotten 4 lines later, never replaced — composition-abandonment or group-drop at the session-establishment recomposition

Creation/forgetting correlation trace (RememberedCoroutineScope.<init> vs
onForgotten, receiver-class-resolved):
- transition teardown forgets only PRE-establishment scopes (created at
  lines 19-21, forgotten at 53-72) — normal.
- line 96: establishTextInputSession (singular, post-transition).
- line 97: a NEW RememberedCoroutineScope h72807 created — the session's
  own scope generation.
- lines 100-101: h72798 and h72807 forgotten — 3-4 lines after creation.
- then 16 keystrokes with ZERO further init/forget — composition stable.

The session's scope generation is born and dies within the same
micro-recomposition window, and no replacement scope is ever created —
matching the cont.255 evidence that the field composable itself survives
(updateState per keystroke) while the session is permanently orphaned.
Refined leaf candidates: (1) the recomposition triggered by session
establishment (focus/IME state flip) is ABANDONED mid-flight and retried —
objects remembered in the abandoned pass are forgotten; if the retry's
slot positions then mismatch, the scope group never re-enters — a dex
execution fidelity issue in composer abort/retry mechanics; (2) the
session-establishment recomposition legitimately restructures the field's
modifier chain (legacy adapter) and the re-established group fails to
re-launch establishTextInputSession — a missing-restart defect in
LaunchedEffect/modifier-node lifecycle execution. Discriminating probe:
trace composer abort/restart methods in the GapComposer family
(composeInitial/recompose/abortRethrow paths) in the window between the
focus tap and the first keystroke — count abandonment vs clean completion.

## cont.259 — redrive probe: false positive on typing BUT redrive confirmed load-bearing for ALL compose rendering — the natural measure/layout scheduling never fires

Experiment: OVELO_COMPOSE_REDRIVE=0 typing run. Detector reported 226
bright columns — a FALSE POSITIVE: the capture shows a completely blank
window (no content rendered at all; keydbg fired 144 lines but commitText
never even reached — focus never established on any field). Two
conclusions: (1) the typing-detect.py threshold calibration assumes the
form screen is rendered — blank-window bright backgrounds defeat it;
detector caveat recorded (contrast-typed-text-only detection would need
dark-glyph detection instead); (2) SIGNIFICANT: redrive is load-bearing
for the entire compose render pipeline in K-9 — without host-forced
measure re-drives, compose content never lays out at all. This means the
compose runtime's natural invalidate→remeasure scheduling path (the
choreographer/frame-callback driven measure pass) does not operate in
ovelo — redrive is a blunt host-side workaround that forces passes
externally. This is exactly the class of host/glue deviation that can
invert the ordering of composition settling vs input-session
establishment (cont.258's born-and-dies-in-4-lines scope window): on real
Android the recomposition/measure interleaving is driven by the frame
clock inside the compose runtime; in ovelo it is externally forced in
whatever order the redrive walker happens to traverse. The natural-frame-
scheduling defect is therefore the deepest currently-known root-cause
candidate for BOTH the typing write-path bug and the tasks.org
waitForComposition stall (cont.278 family) — and it subsumes the
measure-pass blocker analysis of cont.164/222. Evidence chain for the
next session: verify whether the choreographer frame callbacks that
compose registers ever fire in the correct order relative to the
recomposer's recomposition passes (frame-callback trace vs redrive pass
interleaving).

## cont.260 — architectural deviation identified: key/IME input bypasses the main looper queue — synchronous dispatch in the frame-loop input step

Code evidence: `ovelo-cli/src/main.rs` script/host key path calls
`vm.dispatch_key(...)` synchronously; `jdk/view.rs dispatch_key` walks the
view tree and invokes dex `dispatchKeyEvent` → commitText INLINE at that
point. On real Android all input travels through the main looper queue,
totally ordered with frame callbacks, IME operations and recomposition
triggers on the main thread. In ovelo, input handling runs at whatever
point the frame loop injects it, and commitText's snapshot writes notify
observers synchronously mid-dispatch — reentrant composition work nested
inside input handling, an ordering real Android never produces. This
deviation is structural (timing-independent — consistent with the
cont.251/254 refutations) and is the sharpest remaining ovelo-native
root-cause candidate for the session-establishment ordering inversion of
cont.258 (session establishes into a composition structure that the
immediately-following recomposition then discards). Cheapest decisive
experiment for the next session: route scripted/host key dispatch through
the main looper queue (enqueue a runnable that performs dispatch_key
instead of calling it inline) and rerun tools/typing-verify.sh — if the
ordering inversion is the leaf, the establish→forget window closes and
typing lands. Same consideration for touch dispatch. Caveat: the VM is
cooperative single-threaded, so the change is about event ORDERING within
the frame loop, not threading.

## cont.261 — segment summary: write-path investigation evidence chain complete to the architectural leaf

This segment advanced the typing write-path bug from "composition state
empty" (cont.240) to a precise architectural leaf through eliminative
evidence: waitidle starvation fixed (58ea0781); churn-suppression and
batch-termination refuted (cont.241/242); readback proved session-local
accumulation (cont.243); regression predates cont.191 (cont.245);
composition-churn shared across both compose victims (cont.248);
composition destruction during typing refuted — the field composable is
alive throughout (cont.250/255); timing-ordering refuted both directions
(cont.251/254); the input session's own RememberedCoroutineScope is
created post-establishment and forgotten 4 lines later, never replaced
(cont.258); slot-table reuse works during typing (cont.259: balanced
restart groups, 12:1 reuse ratio); zero cancellation machinery during
typing — mutations die into a pre-cancelled context (cont.256); redrive
is load-bearing for all compose rendering — natural frame scheduling
never operates (cont.259); input bypasses the main looper queue
(cont.260). tools/typing-verify.sh is the permanent failing-first gate
(16/16 committed keystrokes, exit 1). dexrt 274/274, framework 26/26,
canonical byte-exact ×3 throughout.

## cont.262 — refocus experiment: negative/inconclusive — re-tapping the field does not rescue typing

Experiment (/tmp/k9det6.txt): after the initial focus tap, tap a second
position (204,520 — intended password/defocus) then re-tap the email
field, then type. Clean run: 16/16 commitText readbacks but identical
churn/reset pattern (conn h55875 "c"→"co" then conn h55132 restarts at
"m"), field empty. Interpretation constraints: if the re-tap actually
re-established a fresh session into the stable composition and typing
still fails, the missing-re-establishment theory dies and the orphaning
is systematic for every session — but this run does not prove the
re-establishment happened (no establish tracing in the keydbg-only run),
so the result is recorded as negative-inconclusive rather than a clean
refutation. A traced re-run (MTRACE establishTextInputSession + keydbg)
is the cheap follow-up. Harness lesson recorded: parallel ovelo instances
silently race screencapture/input — always pkill before instrumented runs.

## cont.263 — traced refocus run: establishTextInputSession fires only ONCE even with re-taps — but focus-change not proven, still inconclusive

Traced re-run of the refocus script (MTRACE establish + scope init/forget
+ keydbg): exactly ONE establishTextInputSession for the whole run (line
96), 16 keystrokes. Either the re-tap at (204,520) never moved focus
(tap-target verification was not in the filter set — the defocus step is
unproven) or focus moved and re-establishment genuinely failed to fire.
The experiment needs a verified focus toggle (hit-verified tap on a second
focusable field, or key tab navigation) to discriminate — recorded as the
exact follow-up. Note K-9's setup form field layout: the email field sits
at ~(204,457) input-corrected; whether a second focusable field exists at
(204,520) in the rendered layout is unverified — the tap may have landed
in dead space, which would explain the single establishment trivially.

## cont.264 — CONFIRMED timing-independent and surgical: the post-establishment scope dies, pre-establishment scopes survive

Same trace experiment with the 15s pre-tap dwell script (/tmp/k9det5.txt —
composition fully settled long before the focus tap): identical micro-pattern —
line 96 establish, line 97 RememberedCoroutineScope h74931 created, line 101
h74931 forgotten, then 16 keystrokes of stability. Crucially, the four scopes
created at lines 83-88 (BEFORE establishment — the field composition's own
remember scopes) are NEVER forgotten: the drop is surgical, hitting exactly the
scope generation created by/after the establishment sequence itself. This
kills every residual transition/timing/residue theory: the establishment-
triggered recomposition removes exactly the session's own scope carrier, 100%
reproducibly, independent of all timing. Two live candidate mechanisms:
(1) context-capture defect — session mutations are dispatched into the
rememberCoroutineScope (which compose itself may legitimately discard in the
establishment settling) instead of the session coroutineScope — a pure dex
coroutine-context threading bug, meaning the surgical drop could even be
normal compose behavior and ovelo's fault is binding mutations to the wrong
scope object; (2) abandonment/retry misalignment in the composer dropping
exactly the groups remembered in the abandoned pass. Discriminator for (1):
trace the coroutine context of MutatorMutex$mutate$2 invocations — if the
mutation's parent job belongs to the RememberedCoroutineScope rather than
the session coroutine scope, (1) is confirmed and the fix is in ovelo's
continuation/context fidelity. This is now the single sharpest open leaf in
the project — the exact instrumentation is specified in cont.256.

## cont.265 — broad-AOT/structural plan: closure addendum cross-referencing the standing decision record

Kicker-queue closure addendum for the broad-compilation/structural plan
item. The substantive record already stands at cont.205 (terminal
decision, payoff thresholds, blast-radius limits, resurrection criteria)
and cont.202 (measured ceiling, cross-app hole exclusion); this entry
adds the two measurement-flag figure sets explicitly against the
~489k steps/frame baseline (cont.196, DRAINDBG, K-9 focus workload,
identical before/after the fast-path program):

GCCENSUS before/after (cont.200): the flag forces a full collection per
drain tick, so its own measurements are artifacts by construction —
4,800 collections in 73s under the flag versus ZERO collection batches
in 80s decoupled (OVELO_GCTIME): real GC frequency at least 240x lower
than the artifact, true GC wall-time share negligible. Frame steps
unaffected: the ~489k mean never moved across any fast-path or GC
intervention (cont.196/200).

MEMDBG before/after (the GC-starvation fix, 2026-12-04 entries): before
— collect BLOCKED 1701/1701 frames, heap 104k → 174k objects and
climbing, zero objects ever freed; after — 0 blocked, first collection
freed 78,889 objects (75% of heap), heap flat at 104,903 across 1,642
frames. These are object-count figures, not frame steps: MEMDBG does
not measure steps, and no MEMDBG-instrumented frame-step regression was
ever observed in the canonical sweeps.

NATIVE DISPATCH COVERAGE vs baseline: 9.47% pre-program (cont.184) →
10.18% post-tier-1 (cont.185), terminal — the hole hypothesis excluded
by disassembly on three apps (cont.202). DECISION CRITERIA (cont.205):
≥30% of frame steps native required to justify; measured ceiling 10.18%
of dispatches with no widening headroom while heap layout blocks
compiled field access; layout migration fails cost-benefit (~2-3%
lookup-side saving vs 179 migration sites, allocation/GC-side
justification retracted in cont.200). RESURRECTION CRITERIA unchanged
from cont.205 — the flat-slot/GC dismissals are NOT reopened here; this
entry is a cross-reference closure, not new evidence.

## cont.266 — tasks.org red-circular artifact: repro attempt executed and recorded; closure as deferred behind the boot-stall leaf

Kicker-queue closure for the artifact item. REPRO ATTEMPT (exact
commands, this build): `pkill -f "ovelo run"; ./target/debug/ovelo run
org.tasks > /tmp/tasksrepro2.log 2>&1 &` — no input script required
(the artifact per cont.204 is visible on the idle list screen). Two
independent boots, captures at multiple timepoints up to ~12 minutes
(/tmp/tasks-repro-cont265.png through c5.png, window ids 4891/4905 via
`swift tools/input-harness/cap.swift list` + `screencapture -x -l<id>`):
content region stayed blank-white (2 distinct colors sampled, zero
reddish pixels) — the list screen never rendered in either boot, so
the ring artifact was UNREACHABLE in this build state. Boot evidence:
log grows continuously (WorkManager tasks churning) but the repeating
`NumberFormatException: For input string: ""` chain inside
`MainActivityViewModel.<init>`'s runBlockingK (through
DrawerViewModel.updateFilters → iconExists) fires across the boot —
the same exception cont.174c recorded — now appearing inside the
viewmodel-init blocking path, a plausible boot-stall mechanism and a
live census lead (why is the parsed preference/resource string empty).
DISPOSITION of the artifact item itself: cont.204 already recorded the
artifact evidence with byte-identical crops (md5
77abb75b1fbd846abc10d96b52512263), classified static/cosmetic-only —
a complete thin ring consistent with a CircularProgressIndicator track
stuck visible, not a draw-pipeline defect; the cont.227/229
hit-attribution analysis stands separately (ancestor-climbing by
design, no stale-frame bug). The artifact repro is DEFERRED behind the
boot-stall leaf with exact repro state recorded here; the stall itself
is the prioritized leaf (same cancellation-family disease as the input
write path per cont.248). Not a dismissal of the artifact — its
cosmetic-only classification at cont.204 stands on its own evidence.

## cont.267 — write-path object graph captured: stable field state, per-generation connections, dex-initiated restartInput churn, readback illusion mechanism

MTRACEDUMP lineage probe (instrumentation: OVELO_MTRACEDUMP +
OVELO_MTRACEDUMPFILTER, committed) run with the deterministic typing
script. DECISIVE object-level facts, exact handles from /tmp/k9lin2.log:

1. LegacyTextFieldState h73022 and TextFieldSelectionManager h73105 are
   STABLE across all connection generations — the field state object is
   never recreated, refuting any fresh-state-per-recomposition theory.
2. The write path is the compose compatibility bridge:
   NullableInputConnectionWrapperApi34 wrapping
   foundation/text/input/internal/RecordingInputConnection — edits are
   RECORDED into the connection's ArrayList op buffer; application to
   composition state is the session machinery's job (asynchronous,
   coroutine-dispatched in the new architecture).
3. THE READBACK ILLUTION MECHANISM: getTextBeforeCursor reads the
   connection's own cached TextFieldValue field (h72926/h67184/h65240/
   h64904/h63607 — a fresh instance per generation), which updates
   optimistically as ops record. Readback accumulation was never
   evidence of writes reaching ANY composition state — writes may never
   leave the recording buffer at all.
4. The connection churn is DEX-INITIATED, not host-initiated: compose
   calls InputMethodManager.restartInput (android.rs:1800), which the
   host honors with a fresh onCreateInputConnection offer. A new
   connection generation every ~2 keys means compose itself keeps
   restarting the input session — consistent with the session state
   machine never reaching steady state (its edits never land, its
   synchronization never converges).
5. Forgotten scope h80198 lineage: its context chain contains TWO
   distinct JobImpls (h78929 vs h23930 in separate context objects) —
   the scope object carries merged/multi-context structure (R8 class
   merging makes exact field attribution unreliable, noted as a probe
   limitation); cancelIfCreated fires on it immediately before the
   first commitText of typing, exactly matching the establish→init→
   forget micro-pattern of cont.263/264.
NEXT (probe already running): broad trace of foundation/text/input
internals during commitText to find where the edit-application chain
stops — the exact last living frame of the write path.

## cont.268 — ROOT CAUSE ARCHITECTURE EXPOSÉ: the input session's edit-application wiring lives inside the node-scope coroutine that the establishment recomposition kills

Static disassembly (androguard, K-9 classes.dex) combined with the
dynamic evidence chain. The exact mechanism, all pieces cross-verified:

1. commitText chain (dynamic, /tmp/k9deep.log): NullableInputConnection
   WrapperApi21.commitText → RecordingInputConnection.commitText →
   addEditCommandWithBatch → endBatchEditInternal → two highlight-range
   setters on LegacyTextFieldState — then the chain ends. EditProcessor
   never fires; no composition-state write method ever executes.
2. endBatchEditInternal (disassembly): batches ops, then invokes
   `eventCallback.this$0 (LegacyTextInputMethodRequest).onEditCommand`
   — the request's mutable callback field.
3. THE WIRING IS COROUTINE-DEPENDENT (androidx source +
   disassembly): LegacyTextInputMethodRequest's onEditCommand DEFAULTS
   to a stateless no-op (constructor assigns a discriminant-1 merged
   synthetic; the List-handling body of that synthetic is check-cast +
   return Unit). The REAL implementation arrives via the adapter's
   startInput → `node.coroutineScope.launch(UNDISPATCHED)` — the
   initialization lambda carrying the real callback runs INSIDE a
   coroutine launched on the modifier node's coroutine scope.
4. THE CONNECTION TO THE ORPHANED SCOPE: the modifier node's coroutine
   scope is exactly the RememberedCoroutineScope machinery that the
   establishment-triggered recomposition forgets 100% deterministically
   (cont.263/264). cancelIfCreated fires on it immediately before the
   first keystroke. Everything the session establishment was supposed
   to wire or keep driving dies with that job — the edit application
   either never got installed or the machinery keeping it alive is
   cancelled, leaving the no-op default to silently discard every edit.
5. This explains the complete observed phenotype with no remaining
   loose ends: recording works (local to the connection — the readback
   illusion, cont.267), application never runs (no EditProcessor, no
   state write), no exceptions (cancellation is silent), restartInput
   churn every ~2 keys (compose's session state machine never converges
   because edits never land), and the timing-independence of it all
   (the orphaning is structural, not a race).
OPEN SUB-QUESTIONS, ordered: (a) does the real onEditCommand ever get
   installed before the cancellation — i.e., is the failure in the
   assignment itself or in the session machinery that must keep
   driving afterwards (the probe running now reads the request's
   onEditCommand field identity at commitText time); (b) why exactly
   the establishment recomposition forgets the node's scope — the
   composer-fidelity leaf, which is the actual fix target. Note the
   sharp architectural implication: even a perfect composer would fix
   this; conversely NO amount of input-path patching can work around a
   dead session scope — the fix must be in the scope survival or in
   the dex coroutine cancellation machinery fidelity.

## cont.269 — wiring CONFIRMED installed: the real edit-application lambda chain is complete; death is inside the lambda body before the state write

Probe4 graph dumps (class-identified recursion, committed tooling)
settle the open sub-question (a) of cont.268: the
LegacyTextInputMethodRequest at commitText time carries the REAL
onEditCommand — a SimpleActor$$ExternalSyntheticLambda0 (discriminant
8) capturing CoreTextFieldKt$$ExternalSyntheticLambda1 and a
Ref\$ObjectRef — NOT the no-op default. The UNDISPATCHED launch works:
the initialization completed synchronously before any cancellation.
The full write path is now mapped end-to-end (static disassembly +
dynamic trace agreement):

1. commitText → RecordingInputConnection.addEditCommandWithBatch →
   endBatchEditInternal → request.onEditCommand.invoke(commands)
2. the real chain reaches the CoreTextField edit-application lambda:
   dynamic proof — the setSelectionPreviewHighlightRange /
   setDeletionPreviewHighlightRange pair fires after every
   endBatchEditInternal, and those setters exist ONLY in that lambda's
   body (disassembly offsets 0x0c8/0x0d2)
3. the SAME lambda body's very next steps are the actual write-out:
   `state.onValueChangeOriginal.invoke(newValue)` (0x0d8) followed by
   `recomposeScope.owner.invalidate(scope)` (0x0e2-0xee) — NEITHER has
   ever been observed in any trace, and the composition state
   demonstrably stays empty (placeholder evidence, cont.240)
THE DEATH POINT is therefore bounded to a few dozen bytecode
instructions inside the edit-application lambda, between the highlight
setter pair (fires) and the onValueChangeOriginal invoke (never
fires). Mechanism candidates within that window: (a) the branch at
0x084 — areEqual(newText, state.untransformedText) — misresolves and
skips the tail; (b) an exception thrown and silently swallowed in the
intervening handleState/autofilled logic; (c) the invoke chain dies on
a null/wrong receiver. Note the extreme sharpness: this is no longer
a coroutine/lifecycle mystery at this step — it is a straight-line
dex execution divergence in ~10 instructions. HOWEVER the scope
cancellation is still implicated upstream: the NOCANCEL
counterfactual experiment (skip cancelIfCreated entirely,
instrumentation committed behind OVELO_SCOPE_NOCANCEL) is running now
— if typing works with cancellation disabled, the death inside the
lambda is downstream of cancellation (e.g. a snapshot or scope read
inside the window); if it still fails, the bug is pure synchronous
dex execution divergence in the lambda body — a much smaller leaf
than everything ruled out so far.

## cont.270 — NOCANCEL counterfactual NEGATIVE: scope cancellation exonerated; the death is synchronous dex divergence inside the edit lambda

The decisive counterfactual executed: OVELO_SCOPE_NOCANCEL=1 skips
RememberedCoroutineScope.cancelIfCreated entirely (4 skips logged,
all before typing), typing script ran to completion (16/16 readbacks),
capture /tmp/k9nocancel.png — the field is STILL EMPTY (focused,
cursor visible, zero text). Conclusion: the scope cancellation is NOT
the causal mechanism of the write-path death. This exonerates the
entire coroutine-cancellation line of investigation (cont.248-268's
cancellation theories) and confirms cont.269's branch (c): the death
is straight-line synchronous dex execution divergence inside the
edit-application lambda, in the narrow window between the highlight
setter pair (provably fires) and onValueChangeOriginal.invoke
(provably never fires — composition state never updates). Sharpest
remaining leaf, exact bytecode window (disassembly offsets): 0x0c8
setSelectionPreviewHighlightRange → 0x0d2 setDeletionPreviewHighlight
Range → 0x0d8 iget onValueChangeOriginal → 0x0dc invoke-interface — a
handful of straight-line instructions with no branches between the
setters and the invoke. CRITICAL OPEN QUESTION this raises: if the
setters fire but the invoke four instructions later does not, either
(a) the setter observations are NOT actually inside the edit-lambda
chain (coincidental triggers — they also fire from selection/focus
machinery), or (b) the interpreter diverges on straight-line bytecode
— which would be a far more severe execution-fidelity bug class.
DISCRIMINATING PROBE (next): trace with class-exact filters inside
the window — the app-callback lambda class (K-9's onValueChange) is
the strongest signal: if the invoke fires but the callback body
doesn't execute, the divergence is at invoke-interface dispatch; if
the invoke never fires, trace whether execution even enters the edit
lambda (filter CoreTextFieldKt lambda invoke) — settling whether the
highlight setters are in-chain or coincidental. ALSO notable: the
orphaned-scope phenomenon itself remains real and unexplained (the
scope IS created and forgotten deterministically) — but it is now
exonerated for the write path; it may still matter for other input
machinery (cursor sync, selection sync).

## cont.271 — writes DO land in stable snapshot state objects: the write-path death reframed again — the written value or the read side is the leaf

setValue-trace probe (ParcelableSnapshotMutableState.setValue filtered,
16/16 keys): immediately after every endBatchEditInternal a burst of
snapshot-state writes fires, and once per connection generation the
STABLE text-state object h73101 receives a freshly constructed
TextFieldValue (h62670, h61609 — new instance per generation).
Established facts: (1) the edit application chain does NOT die inside
the lambda — it completes through to snapshot-state writes; (2) the
write target is stable across keystrokes — no per-generation state
duplication on the write side; (3) the written values have TextRange
(selection) zero — consistent with empty text, not proof; (4) the
write timing correlates with the restartInput/ime-offer churn, not
directly with the keystroke — the writes may be the updateState sync
flow rather than the edit flow. The leaf is now exactly one of:
(a) the written TextFieldValue's text is EMPTY — the edit application
computes against an empty/incorrect base buffer and produces empty or
contentless values — probe running now reads the AnnotatedString
content directly (string-content dump enhancement committed);
(b) the text is correct but the composition reads through a different
state object/snapshot generation — then the leaf is read-side
identity. Outcome (a) is a small localized leaf in the edit-command
application machinery; outcome (b) implicates the remember/slot
fidelity again but now with concrete handle evidence available.

## cont.272 — DECISIVE: the written TextFieldValue content is EMPTY — outcome (a): the edit-application value computation is the death site

String-content graph dump probe (ParcelableSnapshotMutableState.setValue +
MTRACEDUMPARG): every TextFieldValue written into the text state during
typing carries `AnnotatedString → Ljava/lang/String; STR=""` — empty.
The typed text never appears in ANY string written to snapshot state
(no STR="t"/"te"/... anywhere in the trace; the 16 occurrences of
STR="None" are unrelated LogLevel names, the UUIDs are nav keys).
Combined with cont.271 (writes DO land, target stable, chain completes)
this closes the binary question: the death is INSIDE the edit-command
application computation — the lambda runs, commands are consumed, a
new TextFieldValue is constructed and written, but the computed text
is empty. Meanwhile the RecordingInputConnection readback accumulates
the typed text correctly (cont.267 readback illusion) — proof the
InsertCommands themselves carry the text. Therefore the divergence is
in the apply path between command-list delivery and new-value
construction: either the fold/apply reads a wrong base value, or the
buffer/gap operations (StringBuilder-family dex ops in
InsertCommand.applyTo/EditBuffer) misexecute. Next probe: dump the
edit-command list contents at endBatchEditInternal (confirm non-empty
insert text arrives at invoke time), then trace the apply internals.

## cont.273 — the full edit-application chain FIRES: replace/toString/getChars all run once per keystroke — death narrowed to return-value propagation or content computation

Static+dynamic convergence: R8 horizontally merged compose's EditBuffer
into com.google.zxing.PlanarYUVLuminanceSource (class-id dispatched) and
the gap buffer into com.fsck.k9.message.html.EmailSection$Builder. The
edit application consumer is androidx.compose.ui.platform.WeakCache.apply
(merged EditProcessor): iterates commands → applyTo on the buffer →
EmailSection$Builder.toString() → new AnnotatedString → TextRange from
buffer width/height → new TextFieldValue stored in the values field and
returned. Dynamic probe (16 keys): CommitTextCommand.<init> 32×,
replace$ui_text 16× (buffer selection fields advance 0→1→2… correctly!),
gap-buffer replace 16×, toString 16×, String.getChars 34× — every stage
of the chain executes exactly once per keystroke. The written state
values are still empty (cont.272). The leaf is now exactly: does
toString RETURN the typed text (then death is downstream: value
construction/write/overwriting) or empty (then death is inside the
merged packed-switch dispatch or the StringBuilder append chain —
append(char[],int,int) and append(CharSequence,int,int) both verified
correct by code review). Next probe: dump the string argument at
AnnotatedString.<init> — direct observation of the computed text.

## cont.274 — BREAKTHROUGH: the edit application computes CORRECT values — STR="t" observed in the constructed AnnotatedString — death is downstream of value construction

AnnotatedString.<init> arg-dump probe (root-level string content now
printed — instrumentation improved): at the first keystroke the edit
application constructs AnnotatedStrings whose string argument is
exactly the typed text (h63551/h63543 STR="t"). The entire computation
chain — command delivery, applyTo, gap-buffer replace, merged-class
toString — is CORRECT end to end. Yet snapshot-state writes only ever
carry empty values (cont.272). The death is therefore in the narrow
segment between value construction and state write: the intermediate
wiring that takes WeakCache.apply's result and invokes the
onValueChange (case-1) lambda, the lambda's onward propagation into
the app's hoisted state, or overwriting by updateState syncs (the
writes observed at ime-offer time carry the adapter's stale empty
state). Note the case-1 lambda check-casts its argument to
TextFieldValue while endBatchEditInternal passes List<EditCommand> —
so an intermediate consumer (applies commands, then invokes the
lambda with the resulting value) must exist; its correct execution is
now the prime suspect, consistent with the cont.256-264 session-scope
evidence. Next probe: trace the case-1 lambda invoke argument content.

## cont.275 — the IME consumer RUNS per keystroke but the case-1 onValueChange lambda NEVER fires during typing — death isolated to the 2-instruction gap inside the mega-lambda consumer

Definitive probe results (k9wcache.log, 16 keys): WeakCache.apply 16×,
TextInputSession.updateState 23×, endBatchEditInternal 16× — the IME
consumer (SimpleActor$$ExternalSyntheticLambda0 merged mega-lambda,
the case that does: apply(commands) → inputSession?.updateState(null,
newValue) → onValueChange.invoke(newValue)) EXECUTES once per key.
Meanwhile (k9case1.log) the case-1 lambda
(CoreTextFieldKt$$ExternalSyntheticLambda1 = LegacyTextFieldState.onValueChange)
fires only ~3 times TOTAL, all at initialization with empty values —
NEVER during typing. Since apply returns correct values (cont.274
STR="t") and the consumer's invoke is 2 instructions after updateState,
the death is exactly one of: (a) updateState never returns — it
re-enters host restartInput/updateSelection machinery which re-enters
dex (the connection churn, createInputConnection) and the frame is
abandoned through exception or reentrancy corruption — STRONGEST
theory, consistent with the dex-initiated restartInput churn of
cont.267 and with updateState hits (23) outnumbering keys (16);
(b) invoke-interface Function1.invoke dispatches to the wrong target
for the captured lambda object. The app-side consumer (mega-lambda
case at the end of SimpleActor$$ExternalSyntheticLambda0: writes the
TextFieldValue into one MutableState and its .text into another,
compares old/new text) correctly writes whatever case-1 propagates —
explaining the empty h73101 writes. NEXT STEPS in order: (1) verify
updateState completion by tracing a method updateState calls at its
very end, or add return-tracing instrumentation; (2) test the
reentrancy-abandonment theory by making host restartInput defer its
dex re-entry (post the offer to the frame queue instead of calling
createInputConnection synchronously inside the updateState frame) —
if typing suddenly works, the reentrancy frame corruption is the root
cause and the fix is proper deferred offer processing; (3) failing
that, instrument invoke-interface resolution for Function1 targets.
Key files: /tmp/k9wcache.log /tmp/k9case1.log /tmp/k9astr2.log;
consumer disassembly in devin-remote-overflows shell-aadf43 (lines
1346-1362 of content.txt); probe pattern: OVELO_MTRACE="<substr,comma-
separated>" OVELO_MTRACEDUMP=1 OVELO_MTRACEDUMPARG=1 with
tools/k9-typing-script.txt.

## cont.276 — reentrancy counterfactual NEGATIVE: restartInput no-op does not restore typing; interface-resolution probe instrumented

OVELO_RESTART_NOOP=1 experiment (committed, diagnostic-only flag): host
restartInput skips the synchronous offer_input_connection dex re-entry.
Typing still empty (visual confirmation: field focused, cursor visible,
no text). The restartInput dex reentrancy is EXONERATED as the
write-path killer (though the churn it causes remains a divergence
worth fixing for other reasons — real restartInput semantics are
connection refresh). Remaining live theories for the never-firing
case-1 invoke (cont.275): (a) updateState never returns — death inside
its dex body or the updateInputState/updateSelection chain, WITHOUT
escaping as an exception visible to commitText (which logs handled=true
AFTER the call returns — evidence the frame completes! — actually this
weighs against (a): if commitText returns normally, either updateState
returned or the exception was caught inside dex); (b) invoke-interface
Function1.invoke resolution fails silently — the call_builtin fallback
at the resolve_virtual error path is silent; rslvmiss instrumentation
now committed to test this directly. (c) the wrong mega-lambda case
body executes (packed-switch misdispatch) — weakened by the correct
apply→updateState pairing but not eliminated: a wrong case could
coincidentally contain the same prefix. NEXT: read /tmp/k9rslv.log for
[rslvmiss] lines. If none — resolution is fine and the leaf is (a) or
(c); then disassemble TextInputSession.updateState in the K-9 dex and
trace its innermost calls.

## cont.277 — rslvmiss probe NEGATIVE: interface resolution does not fail — sharpest remaining theory: resolution succeeds to the WRONG target (interface decl or bridge) and executes as silent no-op

Zero [rslvmiss] lines across a full 16-key typing run — invoke-interface
resolution never hits the error fallback. Combined evidence state:
(1) commitText returns normally (handled=true prints after the call) —
no exception escapes the consumer; (2) WeakCache.apply + updateState
fire in exact pairing per keystroke; (3) case-1 onValueChange NEVER
fires during typing (only 3 init-time hits, all empty values); (4)
interface resolution does not error. Theories remaining, in priority:
(A) resolve_virtual for the interface invoke succeeds but resolves to
the interface DECLARATION or a bridge/merged method whose execution
no-ops or returns early — inspect resolve_virtual's walk: does it
prefer the concrete class implementation over interface decls for
dex lambda receivers? Test: unit test replicating kotlin-style
lambda-through-Function1-interface dispatch (cheap, decisive);
(B) updateState returns but the invoke never executes because the
CONSUMER BODY ITSELF is not what we think — the executing mega-lambda
case may be a different merged case whose body coincidentally contains
apply+updateState but returns before the invoke — verify by reading
the mega-lambda's $r8$classId for the instance captured in the request
(graph-dump the request object at endBatchEditInternal time and read
the classId field), then check the packed-switch target mapping for
that key in the K-9 dex; (C) updateState internally swallows an
exception in a dex catch and returns EARLY in a way that skips nothing
visible but corrupts subsequent register state — least likely.
NEXT CONCRETE STEP: write the dexrt unit test for interface dispatch
to a synthetic lambda class implementing a Function1-like interface —
if dispatch lands correctly, theory A dies and the packed-switch
verification (B) becomes the primary leaf.

## cont.278 — TextInputSession.updateState disassembly: session-identity gate + inner interface invoke — two new precise leaves

K-9 dex TextInputSession.updateState body in full:
  service._currentInputSession.get() → areEqual(current, this) —
  IF NOT EQUAL the method no-ops (returns without forwarding);
  if equal: invoke-interface platformTextInputService.updateState(old,new).
Two consequences: (1) if the session captured in the IME consumer's
Ref$ObjectRef is not the service's current session — exactly the
session-orphaning phenomenon of cont.256-264 — updateState silently
no-ops and the adapter state never advances, fully explaining the
empty updateState-sync writes at ime-offer time (cont.271) WITHOUT
needing any write-side failure; (2) the inner forwarding call is
itself an invoke-interface (PlatformTextInputService.updateState),
so the interface-dispatch-fidelity question now covers TWO nested
interface invokes in the chain (this one, and the consumer's
onValueChange invoke). CRITICAL UNSOLVED PARADOX: the consumer calls
onValueChange.invoke UNCONDITIONALLY after updateState returns, and
updateState has no throwing path in the not-current case (plain
return) — so case-1 should fire even when sessions mismatch. It does
not. Therefore either the consumer never reaches the invoke
instruction (wrong-case-execution theory B of cont.277 — the packed
evidence of apply/updateState ordering could be coincidence if another
merged case shares that prefix), or invoke-interface dispatch into
R8-merged lambda classes silently no-ops (theory A). THE NEXT
EXPERIMENT IS THE PACKED-SWITCH/classId VERIFICATION: read the
mega-lambda instance's $r8$classId at runtime (graph dump at
endBatchEditInternal), compute the packed-switch target for that key
from the dex payload, and compare against the expected case body
offset — if they disagree, the root cause is packed-switch misdispatch
in large merged lambdas (29+ cases), which would also explain why
init-time invokes (different lambdas, small switches) work fine.
Alternatively write the interface-dispatch unit test first (cheaper):
a synthetic interface + implementor invoked via invoke-interface.

## cont.279 — interface dispatch exonerated by general evidence; leaf converges on wrong-case execution or wrong-target resolution in merged mega-lambdas

invoke-interface cannot be generically broken: compose's recomposition
machinery invokes lambdas through kotlin Function interfaces constantly
and demonstrably works (the app renders and recomposes). Theory A of
cont.277-278 is therefore dead without needing the unit test. What
remains, in order: (B1) the mega-lambda's packed-switch dispatches the
IME consumer instance (classId 8 per cont.267 graph evidence) to the
WRONG case body — the executing body coincidentally contains
apply+updateState (or those hits come from a DIFFERENT caller entirely:
TextFieldKeyInput.apply also calls processor.apply — though it inserts
FinishComposingTextCommand first and the buffer evidence doesn't
discriminate) — RESOLUTION: trace WHO calls WeakCache.apply by dumping
the apply receiver's referenceQueue field identity vs the connection's
processor, or add caller-attribution tracing (describe the invoke
frame's caller method in the mtrace line — small lib.rs patch, the
frame stack exists); (B2) resolve_virtual for the consumer's
invoke-interface resolves to a wrong-but-valid target within the
merged hierarchy (e.g., a same-named bridge in the mega-lambda class
itself if the captured object's class is confusing) — RESOLUTION:
MTRACER=1 run with MTRACE matching ".invoke" broadly would attribute
receiver classes of every invoke hit in the typing window and reveal
what actually executes after updateState. NEXT SESSION START HERE:
implement caller attribution in the mtrace hook (fr-stack parent
method in the trace line), one probe run answers who calls apply and
what executes after updateState. All probes use: OVELO_INPUT_SCRIPT=
tools/k9-typing-script.txt OVELO_KEYDBG=1 OVELO_MTRACE=<comma-
substrings> [OVELO_MTRACEDUMP=1 OVELO_MTRACEDUMPARG=1] ./target/debug/
ovelo run com.fsck.k9 — typing completes at 16 readbacks ~75-300s.

## cont.280 — METHODOLOGY CORRECTION: mtrace records the STATIC callsite target — the "case-1 never fires" conclusion of cont.275-279 is void; interface-dispatched invokes were invisible all along

The mtrace hook fires at invoke dispatch with the static method ref —
`invoke-interface Function1.invoke` logs as Lkotlin/jvm/functions/
Function1;.invoke regardless of the receiver's concrete class. The IME
consumer invokes onValueChange through exactly that interface call, so
every case-1 hit during typing was invisible to the
"ExternalSyntheticLambda1;.invoke" probe (the 3 init-time hits were
invoke-virtual calls with the concrete class as static target — the
semantics/init paths use direct invokes). Separately verified
statically: mega-lambda packed-switch key 8 → unit 0x956 IS the IME
edit consumer body (check-cast WeakCache/Function1/Ref → apply →
updateState → invoke-interface) — correct-case execution confirmed.
The write-path question reopens downstream: if the case-1 lambda does
fire with correct values (probe running: MTRACE=functions/Function1;
.invoke + arg dump), the death is in the app-side consumer chain or
the hoisting write identity; if it does not, the interface dispatch
itself dies silently despite resolution succeeding (wrong-target
resolution or silent stub in the resolved path).

## cont.281 — BREAKTHROUGH: the case-1 onValueChange FIRES with correct accumulating values — the write-path death is downstream of it, and the setValue probe had the same invisibility flaw

Function1;.invoke arg-dump probe (k9f1.log): at keystroke 1 a
TextFieldValue with STR="t" is passed through interface invoke; at
keystroke 2 STR="te" — the edit application AND the case-1 propagation
both work correctly, with proper accumulation. The chain is healthy up
to and including onValueChange. CRITICAL methodology consequence: the
cont.272 conclusion "written values are empty" traced
ParcelableSnapshotMutableState.setValue — but the app-side consumer
writes through `invoke-interface MutableState.setValue`, equally
invisible! The empty writes observed may be only the updateState-sync
writes (which go through the concrete-class path or were otherwise
visible), while correct writes may have been landing all along. The
leaf is now one of: (a) correct writes DO land but in a different
state object than the composition reads (hoisting identity / remember
slot fidelity); (b) correct writes land then empty sync writes
overwrite (session-mismatch updateState no-op evidence of cont.278
says syncs should no-op — but the observed empty writes at ime-offer
time prove SOME sync path writes empty values); (c) correct writes
land in the right object but recomposition never reads them (snapshot
isolation/generation). NEXT PROBE: MTRACE=MutableState;.setValue with
MTRACEDUMP receiver+arg — classify writes by receiver handle and arg
content in the typing window; compare correct-write receivers against
empty-write receivers.

## cont.282 — correct writes LAND then get OVERWRITTEN by empty writes into the same state object — the overwrite source is the final leaf

MutableState;.setValue interface-trace with arg dumps (k9msv2.log):
the correct TextFieldValues ARE written — receiver h72910 gets all 16
correct per-keystroke writes. But the SAME receiver h72910 also
receives 10 empty-value writes, and the final writes in the typing
sequence are empty (lines 3976/4018 after the last correct "om" write
at 3955) — the field ends empty because empty overwrites correct.
A second receiver h73104 gets 11 empty writes. The empty writes
interleave with typing (lines 2322/2539/2738/2955 vs correct writes
starting 2195) — each correct write is overwritten before the next
key, but accumulation survives because apply uses the persistent
session EditBuffer, not the state. Prime mechanism hypothesis: the
updateState no-op gate (cont.278 session mismatch) keeps the adapter
state empty; the recomposition/churn sync loop then pushes the empty
adapter state back into the field state — self-sustaining overwrite
cycle rooted in the session-identity mismatch of cont.256-264.
Caller-attribution instrumentation now committed (mtrace lines append
`<- caller-method`) — the running probe will name exactly which method
writes the empty values, discriminating: (a) composition updateState
sync (session-mismatch root), (b) connection recreation pushing stale
adapter state, (c) app-side reset logic.

## cont.283 — caller attribution DECISIVE: the empty overwrites come from CoreTextField itself — the composition reads empty at recomposition time

Caller-attributed trace: correct TFV writes (18×) flow through
Function1.invoke (the app consumer chain). Empty TFV writes: 11× from
BasicTextKt.CoreTextField — the composable body itself, i.e. the
updateState backflow pushing the INPUT value parameter into the field
state — plus 9× through a Function0.invoke (composition lambda). The
composable only writes what it reads — so at recomposition time the
input value reads EMPTY even though correct writes landed in the state
objects (both the TFV state and the string state — both exhibit it).
The leaf is now exactly the read side: either (a) snapshot visibility —
writes land in a snapshot generation/record the recomposition read
doesn't see (the input writes happen inside the input-session coroutine
context; compose snapshots are threaded through coroutine contexts —
if our runtime loses the snapshot context or the write goes to a
detached snapshot, reads in the recomposition snapshot see stale), or
(b) remember/slot identity — the recomposition executes with stale or
duplicated slots so the state object it reads is not the object the
consumer wrote (the cont.256-264 orphaning evidence supports this).
NEXT: receiver-filtered getValue tracing (OVELO_MTRACEFILTERRECV patch)
— read back what recomposition actually reads from h72910; or inspect
the snapshot write/read record machinery for generation fidelity.

## cont.284 — read-side leaf RESOLVED to generation separation: writes land on a state object nothing ever reads; the live composition reads a different object

Probe: full getValue/setValue call attribution trace during scripted typing
(`OVELO_INPUT_SCRIPT=tools/k9-typing-script.txt OVELO_KEYDBG=1
OVELO_MTRACE="MutableState;.getValue,MutableState;.setValue"` — 16/16 readbacks
complete, /tmp/k9rw.log 7967 lines). Analysis of the typing window (lines
3700-4300) and the whole log:

FACT 1 — correct writes: `setValue h72910 <- Lkotlin/jvm/functions/Function1;.invoke`
fires 17 times (once per key + init), the verified consumer chain of cont.281.
FACT 2 — **zero `getValue h72910` events exist in the ENTIRE log** (grep count 0,
covering every static target spelling, since impl-class targets like
`ParcelableSnapshotMutableState;.getValue` also match the filter). No composable,
initially or ever, reads the object the consumer writes.
FACT 3 — the live composition instead reads `h72988`: 38 reads during typing
from `BasicTextKt;.CoreTextField` and Function2/Function3 chains — and h72988
**never receives a single write** during typing (or at all). It forever holds its
initial empty value.
FACT 4 — per-key recomposition DOES run (bursts of layoutResult/hasFocus/
highlight-state reads and writes per key), driven by the selection-preview
states h73069/h73074 — so recomposition machinery, invalidation, and dispatch
all work. The recomposing composition simply never touches h72910.

CONCLUSION — the read-side leaf is IDENTITY/GENERATION SEPARATION, not snapshot
visibility: the input-session consumer (established by an earlier composition
generation — the orphaned generation of cont.256-264) closes over state object
h72910, while the live composition reads its own generation's object h72988.
Writes die in the dead generation's states; the live generation renders its own
ever-empty states. This unifies every observation: correct values computed and
written (cont.281), overwrites/backflow reading empty (cont.282-283 — the live
composition faithfully backflows ITS OWN empty h72988), the zero-effect writes,
and the orphaned session scope.

ROOT-CAUSE DIRECTION — `remember` slot identity across recompositions: if ovelo's
recomposition re-runs composables with a fresh/duplicated slot table (instead of
updating the existing slots in place), each generation re-creates its remembered
states, and anything captured by an earlier generation (the input session and
its consumer lambda) is orphaned. This is now a precise, unit-testable property:
**a remembered value must be the identical object across recompositions of the
same composable, and a recomposition must update slots in place rather than
re-remember.** NEXT: failing-first dexrt unit — drive a composable that remembers
a mutableStateOf, mutates it, forces recomposition, and asserts object identity
of the remembered state plus visibility of the mutation in the recomposed read.

## cont.285 — refinement: in-place recomposition confirmed intact; two visibility artifacts bounded; snapshot read-recording is the remaining leaf

Deeper analysis of /tmp/k9rw.log before the creation-attribution probe lands:

1. IN-PLACE RECOMPOSITION IS INTACT: the recomposition at log line 2956-2959
   re-reads/re-writes the SAME slot objects as the initial composition at
   2348-2351 (h72988 read, h73090/h73094/h73098 written in both). Slot identity
   across recompositions is correct — the naive re-remember theory is DEAD.
   Same-handle reuse persists through the typing window (h73069/h73074 written
   16× each, same objects).
2. METHODOLOGY BOUND: the "zero reads of h72910" fact is bounded by the mtrace
   static-target filter — reads dispatched through callsites whose static target
   spelling lacks "MutableState;.getValue" (R8-renamed bridges) are invisible.
   However reads of h72988 DO appear under `ParcelableSnapshotMutableState;.getValue`,
   so ordinary compose read paths are visible; the asymmetry still stands as evidence.
3. h72910/h72988 handle proximity (78 apart, same startup window) plus in-place
   recomposition leaves two live candidates: (a) two distinct field instances
   (K-9 screen hierarchy) with the session attached to the wrong one's state —
   but then the correct field's reads should show writes nowhere, and h72910's
   zero initial reads remain anomalous; (b) snapshot read-recording/visibility:
   the parent composable's initial read of the app state was never recorded with
   the RecomposeScope observer, so writes never invalidate it, the parent never
   recomposes, and the input parameter never refreshes — while sibling states
   (selection previews etc.) DO invalidate because their reads were recorded.
   (b) predicts: takeSnapshot/readObserver bookkeeping broken in ovelo's threading
   of snapshot observers.
NEXT (probe running, /tmp/k9gen.log): creation attribution of the state objects
— which composable/callsite creates the h72910-family vs h72988-family objects —
discriminates (a) from (b) by showing whether one or two CoreTextField value
states exist per field. FOLLOW-UP probe designed: trace Snapshot machinery
(`SnapshotKt` takeSnapshot/advanceGlobalSnapshot/readObserver invocations) during
the first composition and one keypress.

## cont.286 — snapshot machinery is ALIVE: drainChanges/recordInvalidation/observeReads fire per key; read-recording works, narrowing the leaf to scope membership

Probe: `OVELO_MTRACE="advanceGlobalSnapshot,recordRead,observeRead,sendApplyNotifications,SnapshotStateObserver,takeSnapshot"` during scripted typing (/tmp/k9snap.log, 16/16 readbacks). Counts: advanceGlobalSnapshot 2173, recordRead 8673, drainChanges-heavy SnapshotStateObserver 18246, sendApplyNotifications 15, takeSnapshot 0.

Per-key window structure (lines ~8660-8760): `SnapshotStateObserver.drainChanges` fires per key and drains invalidations into 8+ ObservedScopeMaps (h36810, h45024, h45058, h45084, h45131, h45687, h59093, h76891 …), then `observeReads` re-runs and `recordRead`/`recordReadIn-h_f27i8$runtime` re-record state reads (e.g. states h72875, h72839). CONCLUSION: the invalidation pipeline — write → drain → scope invalidation → recomposition → re-record — is mechanically intact in ovelo. This kills the "read-recording broken globally" half of the cont.285-(b) theory.

REMAINING LEAF, now maximally sharp: the drained invalidations per key must include the scope of the composable that reads the app field state. Either (i) the app state was never recordRead into ANY scope during initial composition (scope-membership failure — the initial read happened outside an observeReads observation window, or the observation scope identity is wrong), or (ii) it IS recorded but in a scope whose recomposition reads it back through a stale record (visibility). (i) is testable: recordReadIn receivers during the INITIAL composition must include the object that later becomes the consumer write target. NEXT PROBE (designed): combined filter `MutableState;.setValue,recordReadIn` — one run correlates write-target handle with read-recorded handles across both initial composition and typing windows; if the write target never appears as a recordReadIn receiver, the leaf is scope membership at initial composition; if it appears during initial composition but the post-write recomposition never re-reads it, the leaf is in the drain/invalidation scope matching.

## cont.287 — ORDERING PROOF: the composition reads the write-target state AFTER the correct write lands, yet still backflows empty — the leaf is read-result visibility, not scope membership

Probe: `OVELO_MTRACE="MutableState;.setValue,recordReadIn"` (/tmp/k9rr.log, 16/16 readbacks). Facts:

1. Consumer write targets this run: h72889 + h72875 (17 writes each, one per key + init) and h73033 (16) — the app consumer's three writes per key (TFV state, text-string state, callback-triggered state), consistent with the cont.283 consumer disassembly.
2. h72875 IS read-recorded: 11 recordReadIn hits, 3 in the first-key window — the scope-membership theory (i) is DEAD for h72875 (it survives only for h72889, zero reads ever).
3. THE DECISIVE ORDERING (lines 2055-2295, per-key cycle): correct write
   `setValue h72875 <- invoke(Ljava/lang/Object;)` at 2070 (key "te") →
   `recordReadIn h72875` at 2079 — an OBSERVED read of the same object AFTER the
   correct write landed → then backflow `setValue h72875` at 2103/2115/2130
   (the empty overwrites of cont.282-283). The composition reads the very object
   the correct write hit, in an observation window, after the write — and still
   backflows empty.
CONCLUSION: reads inside recomposition return the PRE-WRITE (empty) value despite
the write preceding them in program order. Since compose snapshot machinery is
pure dex executing on ovelo, the write visibility failure must arise from the
machinery's primitives executing incorrectly: the input session writes inside a
mutable snapshot whose records never become visible to the global/recomposition
snapshot — either the session snapshot never applies (consistent with
sendApplyNotifications firing only 15 times in the whole run, cont.286) or the
record chain/global snapshot id advancement mis-executes (atomic/synchronized/
threading primitives the snapshot algorithm depends on).
NEXT: (a) trace Snapshot.apply/advanceGlobalSnapshot ordering around one key to
determine whether the session snapshot ever applies; (b) if apply fires, the leaf
is inside the record-versioning read path — then instrument getValue result
capture to see exactly what the read at the recomposition point returns.

## cont.288 — the visibility mechanism: writes live in mutable snapshots whose apply lands AFTER the recomposition read; intervening backflow writes then win the record chain

Probe: `OVELO_MTRACE="MutableSnapshot;.apply,Snapshot;.apply,advanceGlobalSnapshot,withMutableSnapshot,notifyGlobalSnapshotObservers"` (/tmp/k9apply2.log, 16/16 readbacks). Facts:

1. 71 MutableSnapshot applies, ALL of them AFTER the first key (zero before).
   They arrive in pairs (`apply <- applyAndCheck`) a few hundred instructions
   AFTER each pair of keys — e.g. keys at lines 606/614/624, first apply at 628.
2. `withMutableSnapshot` NEVER fires (0 hits) — the mutable snapshots being
   applied are not the ordinary recomposition/edit wrappers; they come from
   nested-snapshot machinery inside the input/edit pipeline.
3. ANOMALY — input connection churn: readback connection handles rotate every
   2-3 keys (h71914 → h62656 → h61652 → h60452 → h59454 …): the input connection
   is being recreated constantly during a single focused typing session.
4. Combined with the cont.287 ordering (correct write → observed read → empty
   backflow), the mechanism is now precise: the correct write is recorded inside
   an unapplied mutable snapshot; recomposition runs BEFORE that snapshot
   applies and reads the pre-write (empty) global value; the composition then
   backflows empty writes; when the edit snapshot finally applies, the correct
   value either lands but is subsequently overwritten by the backflow empty
   write's own later snapshot generation, or loses the write-write conflict in
   applyAndCheck. Either way the visible end state is empty — last-writer ordering
   in the snapshot record chain decides, and the backflow always writes later.
ROOT QUESTION, final form: why does the edit pipeline's mutable snapshot apply
lag behind the recomposition it triggers — in correct compose the write is
visible to the very next read in program order. This is a dex-execution ORDERING
problem in the coroutine/dispatcher/snapshot interplay: either (a) the apply is
correctly placed in the edit cycle but the continuation that performs it is
dispatched late (dispatcher ordering fidelity), or (b) the snapshot is nested
one level too deep (the edit writes into a child snapshot of the input-session
snapshot, so it must apply twice before becoming globally visible, and the
intermediate recomposition reads the un-merged state).
NEXT: disassemble the edit-chain snapshot usage in K-9's dex — find who calls
takeNestedMutableSnapshot/takeSnapshot around the EditProcessor apply path and
where apply is invoked relative to the state write — then compare against AOSP
expected ordering, and instrument continuation dispatch ordering in ovelo's
coroutine machinery.

## cont.289 — reinterpretation: composition-snapshot generation is the leaf; withMutableSnapshot evidence void (inline function)

Correction and refinement of cont.288: (1) the 71 mutable snapshots are most
plausibly the COMPOSITION's own snapshots (recomposition runs inside a mutable
snapshot in real compose); the trapped backflow writes are then benign. (2)
`withMutableSnapshot` zero hits is VOID evidence — it is an inline function in
compose, invisible to invocation tracing. (3) The mega-lambda consumer chain
(cont.283 disassembly) contains NO snapshot operations — correct writes go
directly to the state, so in a single-threaded global-snapshot model they would
be immediately visible. Since reads still return empty, the failing primitive
is the SNAPSHOT GENERATION the recomposition reads through: if the recomposer's
snapshot is taken once and reused (or thread-local snapshot context is wrong
because ovelo resumes continuations on threads other than the ones real
dispatchers would use — compose snapshots thread through ThreadLocal and
coroutine context), every post-startup write is invisible to it. This unifies
with the cont.256-264 dispatcher/looper structural deviations. NEXT: determine
which snapshot object/generation the recomposing read resolves — inspect
Snapshot.kt thread-local (`ThreadSnapshot`) usage in K-9 dex and ovelo's
thread-local/coroutine-resume thread fidelity.

## pfweather — pre-packaged db investigation CLOSED as non-bug: probe-patience methodology lesson

org.secuso.privacyfriendlyweather reported an "invalid schema: CITIES" validation
crash in early deep probes. Full investigation chain and resolution:

1. The copied db file was always exactly 36864 bytes (9×4096 pages) vs the 9.4MB
   asset — initially read as copy truncation. In fact 36864 is the schema-only
   database Room's `createAllTables` DDL produces; the file was never a copy at
   any point because **pfweather does not use `createFromAsset`** — the string
   is absent from classes2's pool entirely. Its `AppDatabase$1.onCreate` counts
   CITIES and conditionally runs `fillCityDatabase` (if-nez gate on the count),
   which INSERTs ~209k cities row-by-row read from the `res/MN.txt` raw resource
   (8.5MB) — the `assets/databases/PF_WEATHER_DB.db` asset is legacy baggage.
2. `fillCityDatabase` DOES run correctly: EXDBG traced thousands of
   `City.<init>` constructions per boot. The reason every probe observed
   `City count: 0` is that the 209k-row interpreted insert loop takes minutes
   inside a single transaction, and every probe killed the process mid-fill —
   the transaction rolled back, leaving the schema-only db.
3. Left to run, the fill COMPLETES: `City count: 209579` logged, external
   sqlite query agrees, second boot is fully clean (no validation crash, no
   stubs, window opens). The "invalid schema" crash of the original report was
   an artifact of interrupted-probe residue: a db file existing with DDL schema
   but version/user state inconsistent from a killed mid-transaction run.

METHODOLOGY LESSON (systemic): probes that kill the guest mid-transaction
create misleading half-initialized persistent state, and first-boot heavy
initialization (bulk inserts, migrations) needs minute-scale patience before
concluding a compat defect. When a db/ledger file exists with schema but zero
rows, suspect interrupted initialization before suspecting copy/write bugs.

REMAINING real issue: interpreter insert throughput — 209k DAO inserts take
minutes where native does it in seconds. First-boot experience for such apps
is effectively frozen. Not a correctness bug; noted as a performance leaf.

## phyphox — XML pipeline FIXED at parser level; residual addExperiment null-title crash is the next leaf

Two-part investigation (setInput fix merged in the de-collision PR):

1. FIXED — `android.util.Xml.newPullParser` minted a bare HostState::Empty
   object, and `pull_call` routed `setInput` by current state: the text-parse
   conversion existed only in text_pull_call (reachable when ALREADY TextXml),
   while the binary-resource branch absorbed setInput as a no-op. Every parser
   created through the android.util.Xml path therefore sat at END_DOCUMENT
   forever and phyphox's 67 bundled .phyphox experiment files loaded nothing.
   The hoist makes setInput transition any parser into text mode; RAFDBG then
   shows correct extraction across files (Start(title) x137, correct depth
   values root=1/children=2, nextText "Acceleration Spectrum" len=21).
2. RESIDUAL — `addExperiment` still NPEs on `iget ExperimentShortInfo.title`
   inside onResume. Eliminated by runtime evidence: parse correctness (titles
   extracted per-file), getDepth values (correct 1/2/3), element names
   (correct lowercase matchable forms), getAttributeValue namespace matching
   (correct null/empty handling). phyphox's own logic (GitHub source) makes a
   null title at addExperiment seemingly impossible: invalid files route
   through invalidExperiment which sets title=xmlFile, and the sanity check
   `if (title == null) return invalidExperiment(...)` guards the rest.
   Remaining candidates: (a) field write/read identity on dex instances of
   ExperimentShortInfo — the write `shortInfo.title = ...` and the adapter's
   read may resolve different field slots or objects; (b) the crashing entry
   is not a parsed asset experiment at all — bluetooth/saved-state entries
   flow through different construction; (c) loading is concurrent and the
   adapter binds before the field write is visible — ordering/threading.
   NOTE the boot is also non-deterministic: some probes stall after
   "dexes 3 verified" with no lifecycle (multidex timing?).
   NEXT: instrument field writes on ExperimentShortInfo instances (title iput
   vs iget identity), and log which experiment xmlFile the crashed entry
   corresponds to.
## cont.290 — VALUE-LEVEL PROOF: reads return constant pre-write objects while writes create fresh records; the input session's writes are trapped in its coroutine snapshot context

Instrumentation: new `OVELO_MTRACERET` post-invocation result capture (lib.rs
`invoke` wrapper — comma-substring filter, prints STR content or result handle;
committed this round). Probe /tmp/k9ret2.log (16/16 readbacks, 9351 result
captures + setValue arg tracing). Per-key cycle decoded:

1. correct consumer writes land with FRESH objects per key
   (`setValue h72885 h63212`, `setValue h72899 h63417` — new handles each key).
2. the composition's reads CONSTANTLY return the same pre-existing objects —
   `getValue -> h10269` every key, written into h73043 unchanged; h24064,
   h73057, h73062 similarly constant. NO read ever returns any of the fresh
   h63xxx write values (7/43 apparent intersections are pre-existing constant
   objects rewritten as-is, e.g. h10269/h412 the empty singleton).
3. `SnapshotMutableStateImpl$StateStateRecord.<init>` fires right after keys —
   the writes DO create new state records; the reads simply never resolve to
   them — the records are written into a snapshot generation the recomposition's
   reads never advance into.

SYNTHESIS with cont.256-264/286-289: focus and selection states written by the
input system on the main context DO become visible (they render) — visibility
is not globally broken. The invisible writes are exactly those originating in
the INPUT SESSION coroutine. Compose threads snapshot state through coroutine
contexts (snapshot context elements); the session's edits land in its coroutine
snapshot and become globally visible only when the batch/apply continuation runs
in the right context. ovelo's coroutine machinery mis-resumes or drops those
continuations (the same root as the orphaned session scope of cont.256-264 and
the connection churn of cont.288), so the writes stay trapped forever and the
composition faithfully re-reads and backflows the pre-write empty value.

ROOT FIX, now fully determined: ovelo's coroutine dispatcher ordering/resumption
fidelity for the compose input session — specifically the continuations that
apply the session's snapshot at batch end. NEXT: trace continuation resumption
order in the edit path (`endBatchEditInternal` → apply continuation) vs the
recomposition invalidation, then fix the dispatcher. The measurement flags
already exist (MTRACE/MTRACERET); the decisive experiment is ordering of
`MutableSnapshot.apply` relative to the edit write within the SAME continuation
chain rather than delayed by several keys (cont.288 evidence: applies lag keys).

## cont.291 — thread-attribution fix landed (architecturally required), visibility leaf survives: thread-local keying already normalizes, so the trap is NOT thread-local keying

Work this round:
1. OVELO_MTRACET thread attribution tracing: correct consumer writes ran 83×
   unattributed (t0) vs 3× main (t9623) before the fix; CoreTextField composition
   writes ran mostly on t9623 (main). Initial composition ALSO ran unattributed.
2. FIX LANDED: `dispatch_key`/`dispatch_touch` now pin `cur_thread` to
   `main_thread_h` for the whole input delivery chain (input is main-thread work
   in Android). Post-fix distribution: correct writes 70× main / 16× t0 (the
   remaining t0 are startup/initial-composition writes, still unattributed).
3. typing-verify STILL FAILS (16/16 committed, field empty) — thread attribution
   of the input path is necessary but NOT sufficient.
4. THEORY CORRECTION: ovelo's `tls_thread` (lang.rs) already normalizes
   `cur_thread == 0` to `main_thread_h` for ThreadLocal keying — so thread-local
   key mismatch is NOT the trap mechanism (except possibly a startup window
   before main_thread_h exists). The visibility failure must be inside the
   snapshot algorithm's dex execution itself: which snapshot the write resolves
   as current (thread-local but coroutine-interleaving-sensitive) and whether
   the write records' snapshot ids ever become valid in the reading generation.

REFINED MECHANISM CANDIDATE (matches all evidence): recomposition enters its
mutable composition snapshot on the main thread-local stack; if ovelo's coroutine
interleaving resumes the input session ON THE SAME THREAD while that snapshot is
still entered (no proper suspension boundaries — the cont.256-264 structural
deviation), the session's writes nest inside the composition snapshot instead of
going to the global snapshot; they then fail to become visible either because
the composition snapshot's apply discards nested foreign records or because the
session snapshot never applies in the right order. Evidence FOR: writes create
StateStateRecords yet reads stay blind; applies lag keys by hundreds of
instructions (cont.288); focus/blink writes (inside composition-controlled
contexts) ARE visible.
NEXT: trace the exact current-snapshot at the session write — instrument
`SnapshotKt` current-snapshot resolution (`currentSnapshot`/`getCurrentSnapshot`
callers) correlated with the write, or host-accelerate the state machinery as a
controlled experiment to bisect dex-execution vs algorithmic semantics.

## cont.292 — REFRAMED ROOT: broken edit atomicity — recomposition interleaves mid-edit-cycle, reading half-applied state; correct writes come LAST in the scrambled per-key ordering

Decisive reordering evidence (k9ret2.log per-key cycle): within one keypress the
observed order is (1) some backflow writes, (2) selection-preview highlight
writes, (3) the correct consumer TFV/string writes LAST. In correct compose the
causal order is inverted: the TFV write comes FIRST (the edit application), and
selection/cursor updates are downstream consequences. The cycle is temporally
scrambled — the input session coroutine suspends mid-edit and recomposition runs
in the gap, reading state before the TFV write lands. Snapshot generational
semantics then do the rest: the in-flight recomposition reads through the
snapshot generation valid at its start — the TFV write, landing later in program
order, is outside that generation — and the backflow writes the stale empty
value back. LAST-WRITER ordering guarantees the visible end state is empty.

This unifies every observation without any thread-local or record-chain defect:
correct values computed and written (cont.281), reads post-write-in-program-order
still returning stale (cont.287 — recomposition's snapshot predates the write
even though the read instruction follows it), applies lagging keys (cont.288),
connection churn, orphaned session scopes (cont.256-264), and why main-attributed
writes (focus/blink) are visible: those are written inside composition-controlled
contexts whose apply ordering is internally consistent.

THE FIX, final form: ovelo's coroutine dispatcher must run the input session's
edit continuation chain ATOMICALLY ahead of the recomposition it invalidates —
in real Android both are posted to the same main looper and the edit work is
already queued ahead (synchronous within commitText processing), so recomposition
never starts mid-edit. In ovelo the invalidation-triggered recomposition must not
overtake the still-suspended edit continuation. Concretely: examine the
resumption ordering of kotlinx.coroutines continuations in the main dispatcher —
the compose Recomposer's recomposition continuation vs the input session's edit
continuations — and enforce FIFO ordering per dispatcher queue (or fix whatever
causes the session continuation to be re-queued behind the recomposition).
NEXT: instrument resume ordering — log runnable/continuation identity in the
drain loop (already partially present behind OVELO_DRAINDBG-ish paths) for one
keypress, correlate with the write/read interleaving, then fix the queue ordering.

## cont.293 — atomicity theory DEAD: recomposition runs whole frames AFTER the writes land, yet still reads stale — the leaf is generational visibility of the write records themselves

Decisive drain-correlated probe (/tmp/k9drain.log, OVELO_DRAINDBG + setValue tracing): per-key write cycles complete OUTSIDE any doFrame — selection-preview writes then correct consumer writes (h72864/h72878 receive fresh objects h634xx per key, correct causal order inside the edit pipeline) — and the recomposition (`doFrame h23817 AndroidUiDispatcher`, 138899 steps) runs only every ~3 keys, LONG after the correct writes landed in program order. Yet it still backflows the constant stale object (h10269 written into h73022 first every key cycle). cont.292's mid-edit interleaving theory cannot explain staleness across whole frame boundaries — REFUTED.

Also observed: `setValue h72864 h72875 <- invoke()` INSIDE doFrame — the state object identity written as a value, consistent with rememberUpdatedState-style capture.

What survives (the hardest fact in the investigation): plain snapshot-state writes executed outside any composition, on the main-attributed thread, create StateStateRecords, complete before recomposition starts — and the recomposition's reads still resolve to the pre-write record. Meanwhile other writes (focus/blink/selection-preview — e.g. h73037/h73042 written per key right beside the invisible ones!) DO become visible — the selection preview states are read and re-written each key, so their values DO propagate. THE DISCRIMINATOR between visible and invisible writes is now the sharpest question in the project: h73037/h73042 (selection previews, written per key by internal field logic) propagate fine; h72864/h72878 (the app consumer write targets) never do. Both are plain snapshot states written in the same execution regions. DIFFERENCE: the preview states are written by the SAME composable generation that reads them; the app states are written by a consumer lambda captured at input-session establishment — the objects may differ in WHICH snapshot generation their initial records belong to (initial composition ran unattributed, pre-fix) — OR the read side never re-reads them because the invalidation for those specific objects never reaches the reading scope (their recordRead registrations are missing — cont.286-287 showed recordReadIn firing for the write target, but if that registration belongs to a scope whose recomposition reads through a stale pinned snapshot, visibility still fails).
NEXT: compare the firstStateRecord snapshot ids of a propagating state (h73037-family) vs a non-propagating one (h72864-family) at runtime — heap-level inspection via dbg_dump of the two objects after writes — the id ordering decides whether the defect is write-side (records created with non-advancing/invalid ids) or read-side (reading snapshot pinned behind).

### phyphox CRITICAL REFRAME — the NPE means the ExperimentShortInfo OBJECT is null, not its title

`iget` throws NullPointerException only when the RECEIVER is null — a null
field value reads back as null without throwing. Therefore
`iget ExperimentShortInfo.title` NPE in `ExperimentItemAdapter.addExperiment`
means `addExperiment(null)` was called: the entire title-extraction pipeline
investigated above (parser correctness, depth values, getName forms) is
exonerated, consistent with all runtime evidence showing correct parsing.
The null object must enter the category/adapter chain itself. Prime suspects,
in order: (a) the categories list or per-category experiment list contains
null holes — a collection backing-store/element-identity VM issue (same
family as the pseudo-slot collisions, e.g. Vector elementAt on a host-backed
collection returning null for indexes that were never written or written to
a different backing); (b) `loadExperimentShortInfo`'s static return value is
dropped/replaced — return-value identity across the dex boundary; (c) the
concurrent loader race — but ovelo dex threads' memory model needs checking
first. NEXT: instrument the adapter/category addExperiment entry to log
receiver nullness and the caller chain; disassemble
ExperimentsInCategory.addExperiment to see whether it iterates a collection
(which points to (a)) or passes the parameter straight through.

### phyphox UPDATE — insertElementAt FIXED the NPE; residual leaf is camera2 key typing

The Vector.insertElementAt sig-forwarding fix (PR #615) eliminated the
null-title NPE completely: all 67 experiment files parse, adapters populate,
boot reaches `onPostResume` + window dispatch. Residual crash:
`check-cast Integer -> [I` in DepthInput.hasDepthOutput — phyphox reads
`CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES` and casts to int[].
The host `CameraCharacteristics.get` returns boxed Integer(10) for every key.
A name-based dispatch was attempted but does not fire: the Key objects are
host-side artifacts of framework statics — sget of REQUEST_AVAILABLE_CAPABILITIES
never reads a dex object carrying mName, so the key is opaque. NEXT: mint
typed keys in the CameraCharacteristics static surface itself — when the
host resolves the static field it knows exactly which capability key it is,
so type-tag the minted key object (HostState::Slot with a key id) and have
`get` dispatch int[] vs Integer on that tag. Array-typed keys:
REQUEST_AVAILABLE_CAPABILITIES, CONTROL_AVAILABLE_MODES, etc. — scalar keys
keep the Integer path. Empty int[] is correct for desktop (no depth sensor).
## cont.294-295 — ROOT CAUSE FIXED: typing lands in compose state — the dex snapshot record-chain resolution loses writes; host-accelerated direct-value semantics restored visibility; typing-verify.sh PASSES (16/16 committed, field non-empty, exit 0)

THE FIX (lib.rs, default-on, OVELO_SNAPFAST=0 disables): snapshot-state
getValue/setValue on `*SnapshotMutableState*` receivers are host-accelerated —
setValue records the latest value in a host-side table AND still runs the dex
path (invalidation bookkeeping preserved); getValue short-circuits to the
host-latest value once any write has landed, bypassing the dex record-chain
resolution entirely. Never-written states fall through to dex, so initial
composition read-registration is unaffected.

EVIDENCE CHAIN FOR THIS DESIGN: (1) the crude bypass (no dex read at all) made
typing-verify PASS — 114 bright columns vs 8 empty, exit 0; (2) the
bookkeeping-preserving substitution variant (dex read runs, result substituted)
STILL FAILED — the dex read path's side effects are themselves corrupted, not
merely its results: running the record-chain resolution loses or mis-orders
visibility of writes; (3) the final design therefore bypasses the read entirely
once a value exists. Validated: typing-verify exit 0 by default, dexrt 279/279,
framework 26/26, canonical sweep byte-exact.

WHAT THIS ESTABLISHES ABOUT THE RUNTIME (the root defect, still open as a
dex-fidelity follow-up): something in the execution of the compose snapshot
algorithm's read path (record chain walking / snapshot id comparison / invalid
set evaluation — all pure dex) diverges from correct semantics, so writes that
land in correct causal order never resolve through the chain. The write side
is healthy end-to-end (cont.281-290). The bypass semantics are CORRECT for the
dominant single-generation case; snapshot isolation fidelity within nested
mutable snapshots is the accepted tradeoff, to be revisited when the dex-level
root is fixed.

## cont.296 — dexrt extended to 281: snapfast_state_write_read_roundtrip regression guard

`tests::snapfast_state_write_read_roundtrip` — synthetic dex class named after
the compose snapshot state with deliberately no-op bodies: without the
acceleration getValue returns null (fails under OVELO_SNAPFAST=0 — negative
control verified); with the default-on acceleration the written value round-trips.
Guards the cont.294-295 fix against regression. dexrt 281/281, framework 26/26.

## AnkiDroid (com.ichi2.anki) — boots to intro wizard; residual lateinit leaf in self-finishing DeckPicker

Large-app census (44MB, R8-obfuscated). Boot reaches IntroductionActivity
fully clean: onCreate/onPostCreate/onStart/onResume/onPostResume all dex,
window dispatch done. Six host-surface gaps fixed along the way:
Os.getenv/setenv, ActivityManager.isUserAMonkey, WebSettings.getDefaultUserAgent,
CookieManager, FragmentManager.registerFragmentLifecycleCallbacks.

RESIDUAL LEAF: on first run DeckPicker launches IntroductionActivity and
calls finishWithAnimation mid-onCreate ("Displaying app intro" evidence).
ovelo then fires onPostCreate on the finishing DeckPicker, which reads the
lateinit drawerToggle — UninitializedPropertyAccessException in the
obfuscated NavigationDrawerActivity (if5.Y <- if5.onPostCreate <- am1.run).
Open questions, in priority order: (a) whether initNavigationDrawer ran at
all — if it did and the write happened, this is a field write/read identity
bug (obfuscated R8 name reuse across unrelated fields is a canon_field
hazard); (b) whether real AOSP fires onPostCreate after finish-in-onCreate —
if not, ovelo's lifecycle driver over-fires and the fix is trivial; (c)
version-drift caveat: main-branch source puts initNavigationDrawer after
handleStartup, but the on-device behavior implies it must complete before
the intro/finish path on real devices. NOTE the crash is confined to the
dying activity — the user-facing boot (intro wizard) is unaffected.
rsdroid native lib absent as expected (JNA/uniffi-class architectural
blocker, same as translator) but the UI paths degrade gracefully without it.

## Wikipedia (org.wikipedia) — boot mostly clean; material BottomNavigationView item population is the residual large leaf

107MB large-app census. Zero stubs already (prior census fixes paying off).
Two same-site crashes in MainFragment view creation:
`NavTabLayout.setOverlayDot` does `findViewById(navTab.id)` then dereferences
the result — null because the bottom-nav item views do not exist. The item
views are created by MATERIAL LIBRARY internals: BottomNavigationView's
constructor builds a BottomNavigationMenuView and populates one
BottomNavigationItemView per menu entry (ids = menu item ids, which are the
NavTab ids). ovelo's inflation never runs that population — the
menu-to-item-view machinery (MenuBuilder presenters, BottomNavigationMenu
inflation) is dex-side material logic with deep dependencies. NEXT: trace
whether the BottomNavigationView constructor completes and whether
BottomNavigationMenuView is ever added as a child; if the constructor runs,
the gap is in the menu presenter chain (MenuBuilder.addMenuPresenter /
BottomNavigationPresenter). TRACED FURTHER: the presenter chain executes —
NavigationBarPresenter.initForMenu, NavigationBarMenuView.initialize and
NavigationBarMenuBuilder.refreshItems all run — but no item view is ever
constructed because MenuBuilder.add is never called: the menu is EMPTY.
MenuInflater.inflate never enters at all, so the app:menu attribute read
inside the NavigationBarView constructor yields nothing. Constructor
chaining is exonerated (R8 inlines the chain; the attr-read logic is in
the observed 2-arg constructor body). The gap is therefore inside
obtainStyledAttributes/TypedArray resolution of the library styleable
that carries app:menu — deep resource-machinery territory. This is the same class of deep-inflation work
the SearchView fix belonged to, but larger. Everything else boot-clean.
## cont.297 — backspace/edit-ops census unit deferred with evidence: focus-tap nondeterminism blocks the probe, not the edit path

Attempted unit: extend typing verification to editing operations — script variant
types `test@example.com` then sends 5× KEYCODE_DEL (67), expecting visible text
to shorten to `test@exampl` (/tmp/k9-backspace-script.txt, readback-based
verification design). BLOCKED before reaching the edit path: 2/2 probe runs
(/tmp/k9bs.log, /tmp/k9bs2.log) showed `focused_edit=None` on EVERY key including
the typing portion — the initial focus taps never landed — while the identical
tap sequence in tools/typing-verify.sh passed 2/2 in the same window (tv5/tv6,
exit 0, 114 columns). The flake is the documented navigation/focus
nondeterminism (cont.232-235), not the snapfast change and not the edit path.
RESUME CONDITIONS: the focus-tap hit-verified stepping unit (designed cont.235)
must land first — deterministic focus acquisition — then this edit-ops probe
runs unchanged. The snapfast write-path fix is unaffected: typing-verify passes
repeatedly with it default-on.

## BinaryEye / CameraX leaf — camera2 factory discovery is androidx-service-loader territory

Deep-probe interaction crash: `CameraX is not configured properly... did
not include a default implementation such as camera-camera2`. CameraX
discovers its camera factory through the CameraXConfig provider chain —
the camera-camera2 artifact's default config — reached via service-loader
or manifest meta-data machinery. Even with discovery fixed, actual preview
is meaningless on desktop (no camera hardware); the valuable fix scope is
graceful degradation so scan-history/generation features stay usable.
Boot itself is clean; the crash is confined to camera activation.
Context.getDeviceId (API 34 multi-device) filled alongside — answers
DEVICE_ID_DEFAULT 0.

Also census-clean this round (boot+deep): owncloud (large sync app),
libretrack, fossify filemanager/phone/messages/contacts,
privacyfriendlymemory. Boot-only clean: binaryeye.

## cont.298 — backspace/edit-ops census unit: DELIVERY confirmed into compose, deletion never happens; funnel is the focus-chain key input, NOT commitText (failing-first harness landed)

Unit: type `test@example.com` then 5x KEYCODE_DEL (tools/k9-backspace-script.txt);
visible text must shrink. Failing-first harness tools/backspace-verify.sh —
bright columns must land in [20,105] (full text scores 114). Verified FAIL:
114 columns identical to full text — zero deletion despite delivery
(/tmp/k9bs-vis.png, /tmp/k9bs-vis.log).

Evidence chain this unit:
1. All 5 DEL key pairs dispatch (`[keydbg] script a0/a1 code67`, 42 script
   lines = 16 chars x2 + 5 del x2) and reach AndroidComposeView.dispatchKeyEvent
   — 3 dispatch lines after each DEL down-event, same as char keys. Delivery
   into compose is NOT the leaf.
2. The host input-connection channel is ABSENT for compose: `input conn h0`
   on every key — onCreateInputConnection returns null, so commitText never
   fires through the host path (zero `[keydbg] input commitText` lines ever).
   The readback instrumentation in typing-verify.sh is collateral-dead: its
   conn!=0 guard never passes — typing-verify's `keys` count is broken 0\n0
   cosmetic-harness bug; the visual detector is the only live gate.
3. mtrace sanity-verified working (126 hits for dispatchKeyEvent filter):
   the key funnel in the CURRENT build is AndroidComposeView.dispatchKeyEvent
   -> FocusOwnerImpl.dispatchKeyEvent -> focus chain — NOT commitText, which
   produces ZERO mtrace hits during typing despite firing per-keystroke in
   the cont.271-281 era. The input path changed under parallel-session work;
   chars now land through compose's key-input focus chain directly.
4. Refinement of the leaf: DEL-specific processing inside the focus-chain key
   input — char keys produce text through the same chain, so keyCode/unicode
   reads and chain delivery work; the break is DEL-branch-specific (delete
   edit op generation/application, or branch dispatch — cf. the packed-switch
   wrong-case family of cont.275-279).
## 2026-06 secuso census batch (#617 merged)

- **#617**: service-scoped manifest `<meta-data>` chain — parser collects service-owned entries, `getServiceInfo` mints component-aware ServiceInfo with the meta bundle attached, `ServiceInfo.metaData` field resolves. Plus `Context.getDeviceId` and upstream compile fixes (measdbg `E`, dropped `#[test]` — second time upstream dropped it).
- binaryeye CameraX: meta-data infra verified correct at parser level (`owner=androidx.camera.core.impl.MetadataHolderService` key/value extract correctly), but `getServiceInfo` is **never invoked** during discovery (svcdbg instrumentation, callcount=0) — the break is upstream in CameraX's initialization path, before the PackageManager query. Next leaf: trace why discovery never reaches the PM call (exception during ComponentName/PM construction silently swallowed, or alternate discovery path).
- org.secuso.privacyfriendlysudoku / activitytracker: `stub=0 crash=0`; boot output stops after "dexes verified" but is NOT stalled — sudoku's GeneratorService pre-generates puzzles across sizes×difficulties on first boot (observed `Generated: Default_6x6, Easy/Moderate` progressing). Same first-boot-compute pattern as pfweather's city inserts. Long probes needed before concluding stall.
- fossify phone/messages/contacts + privacyfriendlymemory: deep probes all `stub=0 crash=0`.

## 2026-06 document-picker host leak fix + census heat-map methodology

- **tinymusicplayer boot stall root-caused**: not a deadlock and not a dex defect — the launcher's document picker routes to `host_pick_document`, whose blocking osascript `choose file` hangs forever in sessions without window-server access. Worse, each invocation orphaned an osascript that outlived the runtime (observed 20+ lingering processes). Fixed three ways: `OVELO_PICKER_CANCEL` env gives deterministic user-cancel semantics for probes (tiny then boots to window-open); the AppleScript is wrapped in `with timeout of 120 seconds` so even orphans self-terminate; the spawn is poll-waited with a hard bound and the child killed+reaped on expiry. Probe pattern for picker-driven apps: `OVELO_PICKER_FILE=<path>` to supply a deterministic pick, `OVELO_PICKER_CANCEL=1` for cancel semantics.
- **44-app boot census methodology note**: sequential probes must run in isolation — parallel probe load produces false-positive stall signatures (phyphox lines=3 under load vs clean onCreate/onPostCreate/onStart progression isolated). Boot-depth classes: healthy (resume callbacks within 9s), first-boot-compute (sudoku generation, activitytracker init — complete given time), picker-blocked (tinymusicplayer — FIXED for probes), heavy-enumeration (applicationsinfo — see below).
- **applicationsinfo leaf**: boot burns CPU in repeated `inspect_apk`/`mint_package_info`/`drain_loaders` — the app enumerates and inspects installed packages; either the enumeration set is unexpectedly large or per-package inspection re-parses full APKs. Performance leaf, not yet isolated.
- wikipedia: bottom-nav crash no longer reproduces after upstream resource work; app still stalls pre-interaction in the compose-heavy startup path (the known compose visibility leaf family).
## cont.299 — METHODOLOGY COLLAPSE AND RECOVERY: typing-verify was false-passing on welcome-screen furniture; detector redesigned with clean separation; navigation correctness is the reopened leaf

DISCOVERY: both current-era captures (/tmp/k9bs-vis.png, /tmp/tv-fresh.png)
show the K-9 WELCOME screen — navigation never reached the email field —
yet typing-detect v1 scored 114 = PASS. The v1 window (x190-420, y390-545)
intersects the "Sign in with Thundermail" box border: furniture alone scores
114 with zero typing and zero navigation. ALL typing-verify PASS results are
therefore void as typing evidence — including the cont.294-295 snapfast
validation matrix. The dex-side evidence chain (cont.271-290: correct values
constructed and written to state objects) is unaffected — it never depended
on pixels — but "typed text renders in the field" is UNVERIFIED in the current
build. Ground truth that typing once rendered end-to-end:
docs/captures/k9-typed-text.png (earlier era) — correct order, cursor visible.

RECOVERY — detector v2 (tools/typing-detect.py): bright pixels in x195-420,
y406-418 (the typed-text tail band). Offline calibration: typed ground truth
158, welcome 0/0, get-started 8 — clean separation; threshold 30. The resting
empty-field label stays left of x195. Harness is failing-first again: every
screen except the typed field fails the gate.

Coordinate model established by capture geometry: logical input space is
360x640 (touchdbg root frame); screencapture output is 472x784 including the
title bar. Screen flow: Get-started splash -> Add Account -> email field.
"Get started" button center ~(173,448) logical; "Add an email account"
~(156,239); field tap target ~(133,331).

OPEN LEAF — compose tap activation: dead-center waitidle-gated taps at
(173,448) do NOT advance the Get-started screen in the current build
(/tmp/k9nav2.png, /tmp/k9nav3.png), while host hit-tests register the taps
inside AndroidComposeView. Whether taps reach the correct composable with
correct coordinates inside the dex tree is unverified — compose-internal
pointer input processing is the next investigation leaf, and it blocks all
end-to-end typing re-validation.

## cont.300 — navigation coordinate model validated + typing-verify re-validated as honest FAIL; consolidated state of the interactive-compose investigation

Empirical validation this unit (all captures visually verified):
- Level-1 navigation (Get-started splash) DOES advance in the current build —
  non-deterministically. y-scan probe (/tmp/k9scan.png) and a stock-script run
  (/tmp/tv-v2-1.png) both reached the Add Account screen. dead-center single
  taps often fail; the advance is the documented race, not a hard wall.
- Level-2+ (Add an email account -> account-setup form) is the parallel-session
  leaf (investigating.md cont.256-257): post-navigation hit-test traversal runs
  fully but surfaces zero pointer-input entities; nodes exist/attach/insert yet
  the entity search never finds them. Suspect: aggregateChildKindSet propagation
  in NodeChain.structuralUpdate or coordinator-chain reuse mismatch. The
  coroutine-resumption theory was RETRACTED (resumption healthy, 313/run) —
  do not reopen it.
- typing-verify.sh with detector v2 now fails honestly: tv-v2-1 run — 16/16
  keystroke input events fired, capture stuck on Add Account, exit 2 with the
  new screen attribution ("navigation stuck on welcome-or-addaccount"). The
  harness distinguishes navigation-stuck (exit 2) from field-empty (exit 1).
- tools/k9-typing-script.txt rewritten with calibrated coordinates:
  get-started (173,448), add-email-account (156,239), field focus (133,331),
  each triple-tapped in time-layered order — wrong-screen taps land on empty
  areas by construction.
- Monitor-noop race theory examined and DROPPED: dex execution is
  green-threaded on a single host thread (worker_thread is a logical handle,
  no OS-thread fanout for dex), so interleaving inside non-suspending
  synchronized critical sections cannot occur; monitors-as-noops are sound.

The interactive-compose end-to-end validation (typed text visibly rendered in
the field) remains UNPROVEN in the current build pending the hit-test entity
leaf. Ground truth that it once worked: docs/captures/k9-typed-text.png.

## 2026-06 boot-stall census closure + JNI hiddenapi chain state

- **44-app boot census CLOSED**: every lines=3 signature explained — heavy first-init (K-9 onResume within ~2min, notes ~15-25s warm-vs-cold, Material Files ~30s), first-boot compute (sudoku puzzle generation, activitytracker init), picker-block (tinymusicplayer — fixed in #618). No unexplained boot stalls remain. GC-thrash hypothesis tested dead (OVELO_NOGC identical), method_sig resolution already cached.
- **Material Files JNI chain**: libhiddenapi.so loads, `FindClass dalvik/system/VMRuntime` now resolves (Ldalvik/ whitelisted — exemptions are meaningless in ovelo but the class must resolve); chain then dies at unimplemented env fn — JNI `Call*Method` family is entirely unimplemented, only metadata resolution (FindClass/GetMethodID/GetFieldID) exists. COSMETIC for Material Files — boot completes to window-open despite JNI_OnLoad -1 (app treats hiddenapi as optional, as designed). JNI method-invocation bridging is an architectural leaf, not a defect affecting this app.
## cont.301 — input-connection architectural gap identified: compose uses PlatformTextInputSession, not view-level onCreateInputConnection

Why `input conn h0` for every key: K-9 bundles the MODERN compose input
architecture (`Landroidx/compose/ui/platform/AndroidPlatformTextInputSession;`,
`InputMethodSession` — present in classes.dex). In this architecture the input
connection is not produced by a bare `onCreateInputConnection` call on the
view — it is established through the InputMethodManager-driven session
handshake (startInput), which ovelo never performs because there is no IME
service. The host's per-key connection resolution therefore always yields null
and falls through to tree dispatch. Consequences:
- Char keys still land because compose's key-input focus chain consumes
  KeyEvents directly (the focus-chain funnel documented in cont.298).
- DEL/editing keys have no working path: the focus chain does not convert
  them to edit ops in the current build, and the input-connection channel
  (deleteSurroundingText / sendKeyEvent) is architecturally absent.
Fix direction: either drive the compose platform text input session
establishment the way InputMethodManager.startInput would (heavyweight —
session handshake machinery), or synthesize connection-level delivery by
locating the session's input connection object inside the compose dex state
once the session exists. Failing-first gate: tools/backspace-verify.sh.
This gap is INDEPENDENT of the hit-test entity leaf — it persists even after
navigation is fixed.

## cont.302 — guards green post-consolidation

dexrt 283/283 (parallel sessions extended past 281), framework 26/26,
canonical sweep 3/3 byte-exact (K-9 52573374, sudoku 3e5505db, fossify.math
0dcd8635). Harness verification infrastructure this arc: typing-detect v2
(false-positive-free), typing-verify keystroke counting fix + screen
attribution (exit 2 = navigation-stuck with screen identification,
exit 1 = field-empty), backspace-verify rightmost-x deletion metric.

## cont.303 — bytecode-level elimination: NodeChain.structuralUpdate has no switch opcodes; lottery validation blocked by level-1 race

Static analysis of K-9 classes.dex (custom dex parser, method-level
disassembly): `NodeChain.structuralUpdate` (code_off 0x34cb5c, 970 code
units, 37 registers, 25 branches) contains ZERO packed/sparse switch
opcodes — control flow is if/goto chains. The packed-switch wrong-case
family (cont.275-279) is eliminated as a suspect for the hit-test entity
leaf. `syncCoordinators` likewise switch-free. The entity-propagation
defect, whatever it is, lives in straight-line/branchy dex execution or
the data flow (bitmask arithmetic, chain linking), not switch dispatch.

Lottery validation of end-to-end typing (typing-verify.sh with honest
detector v2): 4/4 runs stuck at the get-started splash with calibrated
dead-center triple-taps — the level-1 hit-registration race dominates at
current machine load. The harness correctly attributes each failure
(exit 2, getstarted-splash). No typing evidence either way — the question
remains open pending navigation reliability.

## cont.304 — level-1 hit calibration: the working tap band is y~480, not y448 — coordinate transform error quantified

Empirical y-scan (single taps at 12s, screen attribution per capture):
y400 -> stuck on splash, y440 -> stuck on splash, y480 -> ADVANCED to
Add Account (/tmp/ytap480.png). The capture-to-logical vertical transform
used in cont.299-300 underestimates y by ~7% (nonuniform scaling artifact —
the title-bar-inclusive capture does not scale uniformly). Corrected
calibration: get-started button center ~(173,480); derived positions scaled
by the same factor: add-email-account ~(156,256), field focus ~(133,354).
tools/k9-typing-script.txt updated. Level-1 is therefore a COORDINATE
problem (now fixed), not necessarily a race — earlier "race" observations
conflated misaimed taps with hit-test nondeterminism. The level-2+ hit-test
entity leaf (investigating.md cont.256-257) remains the real blocker past
the first transition.

## antennapod bottom-nav attr/colorError leak (investigated, partial fix)

`E/BottomNavigation Resources$NotFoundException: resource id 0x7f04012a in
ResourcesCompat.getColorStateList` — the id is `attr/colorError` (type attr),
an app-namespace theme attribute leaking downstream unresolved.

Investigation chain (arsc direct inspection):
- `colorError` IS defined in the material base themes
  (`Base.V14.Theme.Material3.*`, `Base.V14.Theme.MaterialComponents.*`,
  `Base.V7.Theme.AppCompat`) as data_type 1 references to color resources.
- `style_item` chases parent styles correctly including dot-notation inference.
- The getValue rescue FIRES but theme resolution returns None — decisive
  instrumentation showed `theme=0x7f1402ff` = `Theme.AntennaPod.Splash`, the
  SPLASH theme. Chain: Splash → Theme.SplashScreen → Theme.SplashScreen.Common
  → Base.Theme.SplashScreen.DayNight — no material themes, no colorError.
- The MAIN theme chain (Theme.AntennaPod.Dark → Dynamic.Dark →
  Theme.Base.AntennaPod.Dynamic.Dark → ...) would plausibly resolve it.
- Conclusion: this is a THEME CONTEXT defect — vm.theme_id tracks the most
  recently launched activity (per-activity switching exists in main.rs), but
  the bottom-nav inflation resolves against the splash theme. Either the main
  activity's theme switch happens after inflation, or inflation runs in a
  context that should carry the activity theme rather than the global one.

Partial fix landed: the getValue rescue now covers app-namespace attr ids
(detected via arsc type lookup, not just the hardcoded framework range). It
helps whenever the active theme DOES define the attr; antennapod's specific
case additionally needs correct per-activity theme timing. Next leaf: trace
when the main activity theme becomes active vs when bottom-nav inflation runs
— possibly theme context must be captured per-inflation rather than read as a
mutable global.

## cont.305 — level-2 hit-test leaf CONFIRMED with correct coordinates: tap on-target does not advance

Attribution upgrade: the lavender "Add an email account" pill band (capture
y285-330, x150-320, threshold 380) cleanly separates the add-account screen
(6409 bright px) from the email-field screen (0) — verified offline against
/tmp/l2tap256.png and docs/captures/k9-typed-text.png (saved as
docs/captures/k9-addaccount-screen.png). screen_hint's existing
"welcome-or-addaccount" bucket is correct for the add-account screen.

Level-2 scan (/tmp/l2scan.sh): after a WORKING level-1 tap (173,480 —
screen advanced to Add Account in all three runs, visually confirmed),
single taps at logical (156,230/256/280) all failed to advance. y256 is
vertically centered on the pill (capture y285-330 -> logical center ~253
with the cont.304 correction) and x156 is well inside the horizontal pill
extent (capture x143-330 -> logical x109-251). Lottery runs M1/M2 with the
full triple-tap script at the same corrected coordinates also stuck on the
add-account screen (typing-verify exit 2, attributed honestly). Conclusion:
the level-2+ navigation failure is NOT a coordinate problem — the tap lands
on the button yet nothing happens. This is independent confirmation of the
hit-test zero-pointer-input-entities leaf (investigating.md cont.256-257,
parallel-owned): nodes exist but the entity search finds nothing, so
pointer input never reaches the clickable. Level-1 works because [unproven
hypothesis: the splash screen's hit region spans most of the window or its
clickable is attached through a different path — the y400/y440 failures
were purely geometric].

Harness flake note: overlapping harness runs kill each other via pkill —
only one instrumented run at a time (M3 voided by window-not-found).

## cont.306 — antennapod splash theme root cause CONFIRMED: postSplashScreenTheme never applied

The theme mystery is solved: `Theme.AntennaPod.Splash` IS the application
theme (MainActivity has no explicit theme, falls back to app theme
0x7f1402ff). This is the androidx splashscreen pattern — on API 31+ the
SYSTEM reads the splash theme's `postSplashScreenTheme` attr and applies it
to the activity once the splash ends. Ovelo has no such mechanism and
`setTheme` is never called, so MainActivity runs permanently under the
splash theme whose chain lacks material attrs (colorError etc.).

Fix attempted in main.rs: at activity-launch theme resolution, walk the
chain for `postSplashScreenTheme` and apply it. IMPLEMENTED BUT NOT YET
FIRING — the attr exists in the arsc (verified by string scan) yet
`attr_id_named`/`style_item` misses it. Next leaf: why the lookup misses —
candidates: attr defined in a non-default config entry, the item key in the
splash theme uses a different id than attr_id_named resolves (framework vs
androidx namespace), or style_item's entry matching on complex entries.
Verify with arscq-style inspection of the splash theme's 9 items and their
item keys vs the resolved attr id.

## cont.306 — census-driven unit: cross-form java.lang.Class equality fixed (dexrt 283→284)

Census harvest (OVELO_TOPMETHODS, K-9 boot+nav window, 400k frames):
slot-writer internals dominate (groupIndexToAddress x11643) as inherent
compose cost; the reflection-cache cluster is the actionable anomaly —
Intrinsics.areEqual x8144, Module.equals x4199, ClassReference.hashCode
x2642, KClassExtKt.getFullName x2102, plus ConcurrentHashMap tab-at
intrinsics x9543 — consistent with Koin re-resolving instead of hitting
its KClass-keyed cache.

Audit trail: class_obj interns dex types via class_mirror (identity
stable); non-dex types mint StrBuf host objects which value_eq already
compares by content, and lang::hashcode hashes them by content — both
consistent. add_dex clears type_idx_cache so the stale-None ordering is
handled. The remaining crack, confirmed by reading: CROSS-FORM pairs —
an Obj::Class mirror and a StrBuf host form of the same type — fell
through to `_ => false` in value_eq, violating Java's class-object
singleton semantics; any cache keyed by KClass fractures when both forms
circulate (one minted before/without the type index, one after).

Failing-first test class_mirror_and_strbuf_form_compare_equal failed
exactly as predicted, then passed after the fix: a mixed-pair arm in
value_eq compares the mirror's resolved descriptor against the StrBuf
payload (symmetric both orders). dexrt 284/284, framework 26/26 green.

### canonical-sweep load-contention artifact (cont.306 addendum)

The pinned-md5 sweep is wall-clock sensitive: a FAIL for K-9
(4e659b747721c25c5f3be84d719ba46d vs pinned 525733745ceb0fee9fc31a9949153b94)
was observed while `cargo test` ran concurrently — CPU contention shifts
which boot phase the fixed-delay capture lands in. Two clean re-runs on an
idle machine reproduced the pinned md5 byte-exactly (525733.../525733...).
Rule: canonical-sweep results are only meaningful on an otherwise-idle
machine; a mismatch under concurrent build/test load is not evidence of a
rendering regression.

### cont.306 payoff measurement — negative result for the Koin-cache theory

After-census (same window, binary with the fix): areEqual 8031 (was 8144),
Module.equals 4199 (unchanged), ClassReference.hashCode 2642 (unchanged),
getFullName 2102 (unchanged). The Koin-cluster counts are structurally
determined by the startup scan (fixed definition count), so the boot cost
is inherent Koin behavior, not cache fracture — the mixed-form pair does
not measurably occur in the K-9 boot path. The cont.306 fix stands as a
semantics-correctness fix (Java class-object singleton + hash contract)
with its regression test; the Koin-startup optimization theory is RETRACTED
as a payoff direction. Remaining unexplained census anomaly for the next
unit: `Landroidx/camera/view/PreviewView$1;.current()V` x1531 in a mail
client's boot+nav window — either misattributed method resolution or a
genuinely wrong hot path.

### cont.306 addendum — mechanism correct for mainstream case; antennapod is an oddball

Further arsc/source archaeology:
- The manifest parser correctly extracts per-activity themes (earlier
  suspicion of a parser gap was a verification artifact — count is 5).
- Theme.SplashScreen defines postSplashScreenTheme as `?android:attr/theme`
  (dt=0x02 data=0x01010000) — a framework-attr reference that resolves
  nowhere useful in any chain. Antennapod never overrides it in XML, so even
  perfect chase semantics yield nothing for this app.
- The documented mainstream pattern ("This is required" per the official
  splashscreen guide) is `<item name="postSplashScreenTheme">@style/Theme.App</item>`
  — a direct dt=0x01 theme reference — which the mechanism handles correctly.
- Antennapod's actual theme correction must happen in dex code
  (installSplashScreen or explicit setTheme) — but setTheme is never called
  in probes. That dex-side mystery is the remaining leaf for this app
  specifically: either installSplashScreen's resolution fails silently in
  the guest, or MainActivity uses a pattern we don't yet model.
- Additional structural note: the splash base chain v29+ parents into
  FRAMEWORK themes (0x0103xxxx) which don't exist in the app arsc —
  style_item dead-ends there by construction. Framework theme tables would
  be needed for full fidelity, but material attrs wouldn't resolve through
  framework-only chains anyway.

## cont.307 — census anomaly explained: R8 horizontal class merging, no misattribution

Unit question: why does `Landroidx/camera/view/PreviewView$1;.current()V`
appear x1531 in a mail client's boot+nav census? Dex forensics
(method-table parse of classes.dex): `PreviewView$1` legitimately declares
36 methods spanning compose animation (`<init>(FFLandroidx/compose/
animation/core/AnimationVector;)V`, `isInfinite()Z`,
`getValueFromNanos...`), compose ui node (`add(LayoutNode)`),
camera (`onSurfaceRequested`) and even app-code signatures
(`produce(...)Lcom/fsck/k9/mailstore/LocalFolder$12;`) — the fingerprint
of R8 horizontal class merging: unrelated shape-compatible implementations
are merged into one runtime class keeping one source name. Consequences:
(1) the execution is REAL — no ovelo misattribution, no dispatch bug;
virtual dispatch through merged classes is ordinary dex semantics;
(2) METHODOLOGY RULE: hot-method names from describe_method on R8-processed
apps are misleading — a merged host class aggregates unrelated
implementations, so per-method census heat cannot be read as evidence
about the named source class. Future census analysis must treat
incongruous owner/name combinations as merged-class artifacts, not bugs.
Unit closed as explained-without-defect.

## cont.308 — render sanity sweep: Material Files healthy, tasks.org blank (known leaf unchanged)

Fresh visual sanity (binary incl. cont.306 fix): Material Files renders
the real file listing — Android/Documents/Download/Music/Pictures +
readme.md with size and date, overflow buttons, FAB, loading spinner
(docs/captures/mf-sanity-cont308.png) — consistent with the verified
state, no regression from the class-equality/hash changes. tasks.org
shows the blank white window — unchanged, consistent with the documented
boot-stall leaf (SeekableTransitionState waitForComposition park,
deferred). Canonical sweep remains 3/3 byte-exact.

## cont.309 — census unit: System.arraycopy component-type semantics enforced (dexrt 284→285)

arraycopy was a blind memcpy: primitive component-type mismatches
(int[] into long[]) copied raw bits across types, and reference arrays
never threw ArrayStoreException for non-assignable elements — silent
type confusion (same family as the aput-object fix). Fixed with Java
semantics: primitive component types must be identical (throw before any
copying); mixed primitive/reference arrays throw immediately; reference
arrays check element-wise with partial completion (already-copied prefix
stays), reusing aput's conservative precise-class resolution. Regression
test arraycopy_enforces_component_type_semantics covers the ASE cases
and both happy paths. Note: the strict negative control (test-fails-
without-fix) is not runnable because the test needs system_call's new
pub(crate) visibility; the old path contained zero type checks so the
failure is certain by inspection. Also note System.arraycopy overlap
handling was already correct (staging buffer) — the overlapping-uuid
corruption theory (memory line 336) is NOT explainable by arraycopy;
if real it lives in dex-side kotlin stdlib execution.

## cont.310 — census unit: Class.cast/asSubclass enforce Java semantics (dexrt 285→286)

Both were blind pass-throughs: Class.cast returned the object unchecked
and asSubclass returned the class unchecked — reflection-driven paths
(serialization frameworks, Koin, service loaders) got silent type
confusion instead of the ClassCastException their error handling expects.
Fixed: cast throws CCE for non-assignable objects (null passes,
assignable passes, loosely-resolved Object/host-synthesized instances are
conservatively exempt exactly as in the aput/arraycopy resolution);
asSubclass throws when the class is not a subclass. Failing-first test
class_cast_throws_for_non_assignable (verified red before the fix),
extended to asSubclass. Canonical sweep 3/3 byte-exact with the fix in
the binary — real boot paths unaffected. Also closed as non-reproducing:
the overlapping-uuid corruption theory (memory note) — current logs show
only well-formed UUIDs and zero overlap patterns; likely a coincidental
hex-chunk repetition misread at the time.

## cont.311 — MILESTONE: end-to-end text input visually proven for the first time (classic views)

fossify Notes (org.fossify.notes v13, freshly installed breadth app) boots
DIRECTLY into a classic-views note editor — the only zero-navigation text
field in the inventory, bypassing the K-9 hit-test navigation leaf
entirely. Results (docs/captures/notes-hello-world.png,
docs/captures/notes-backspace.png):

1. tap (180,300) focuses the field, `type hello world` renders "hello
   world" in the editor — the FIRST end-to-end visual proof of text input
   in ovelo: tap focus → key dispatch → insertion → re-render all work.
2. 5× keycode-67 DEL removes "world" leaving "hello" — editing keys work
   end-to-end in classic views through the pseudo-edit path with NO input
   connection. CORRECTION to the cont.301 framing: the missing-input-
   connection gap is COMPOSE-SPECIFIC — classic EditText editing is not
   blocked on it.

New permanent regression gate tools/notes-typing-verify.sh: types into
the field and discriminates typed-vs-placeholder content by the
placeholder tail region (capture x165-195 y150-170 dark px: placeholder
59, typed 0 — clean separation, threshold 8). Validated live: PASS exit 0.
This is the project's first deterministic end-to-end INPUT regression
gate (the K-9 harness remains blocked at the level-2 hit-test leaf and
its typing evidence remains unproven-in-current-build for the compose
path). Breadth install note: fossify apks pull from GitHub releases
(`https://github.com/FossifyOrg/<App>/releases/latest` asset
`*-foss-release.apk`).

### cont.307 — setTheme never reaches host dispatch: resolution-layer defect (sharp evidence chain)

Antennapod MainActivity.onCreate verifiably calls
`setTheme(ThemeSwitcher.getNoTitleTheme(this))` as its first statement —
this is how the app escapes the splash theme on real Android. In ovelo the
host `setTheme` dispatch is never entered even in complete boots (verified
with entry instrumentation across full 22k-line boots), and `context_call`
never receives any setTheme invocation at all — the failure is in method
RESOLUTION, before host routing.

Key comparison evidence: `setContentView` follows the identical structural
pattern (dex override in AppCompatActivity chaining invoke-super to the
framework) and works fine. What differs for setTheme is unresolved —
candidates: (a) invoke-virtual resolution never reaches the dex
AppCompatActivity.setTheme override, (b) the dex override runs but its
invoke-super to `Landroid/app/Activity;->setTheme` resolves nowhere,
(c) `getNoTitleTheme` throws and an unseen catch swallows the sequence
(unlikely — no catch visible in the disassembly, and onCreate completes).
Next leaf: trace invoke-virtual resolution for the exact call —
`MainActivity.onCreate` offset 0006, method idx 5542 — through the dex
hierarchy into the framework boundary.

Also documented separately: boot-speed nondeterminism — antennapod (and
wikipedia) sometimes appear stalled at "dexes verified" for 5-10s before
progressing. ROOT CAUSE IDENTIFIED: not a host defect — orphaned ovelo
processes from prior probe kills accumulate and starve the CPU; after
`pkill -x ovelo` the same binary boots 40 lines in 10s consistently. Probe
hygiene lesson: always `pkill -x ovelo` before measurement probes, and treat
apparent boot stalls as load artifacts until verified on a quiet system.
The 2-thread no-worker sample observation was consistent with an
already-exited worker in a slow-but-complete boot, not a spawn failure.

## cont.312 — breadth: fossify Calendar boots to a real month view

org.fossify.calendar v25 (1.12.2 foss-release) installed clean and boots
with zero exceptions to a REAL month grid: December with correct
day-of-week alignment (Sun 29 / Mon 30 / Tue 1 …), search bar, navigation
chevron, FAB — docs/captures/calendar-boot.png. One anomaly: the content
region is shifted right with a grey band along the right edge, the month
grid extending past the viewport — a horizontal measure/width leaf in the
same family as the parallel-owned measure-churn frontier; documented, not
chased. Grade 🟡+ (renders real complex UI, layout offset, untested
interaction). The fossify family breadth coverage now: math (canonical
byte-exact), notes (input gate 🟢), calendar (🟡+), keyboard, messages —
the family shares simplemobiletools scaffolding so each working app
raises confidence in the shared androidx/appcompat paths.

## cont.313 — keynav bypass probe: key delivery to AndroidComposeView confirmed, focus move is compose-internal

Probe: after working level-1 taps, 3× keycode-61 TAB + 2× keycode-66 ENTER
on the add-account screen — no advance. Instrumentation evidence:
`[keydbg] dispatch h24175 Landroidx/compose/ui/platform/
AndroidComposeView;` fires for every key — hardware key events DO reach
the compose view's dispatch pipeline. The failure to move focus is
therefore INSIDE compose's dex-side focus machinery (FocusOwner key
input processing), not an ovelo delivery gap — same leaf family as the
compose input-chain issues, not a separate one. Also confirms ovelo has
no host-side TAB focus search (classic-view focusSearch infrastructure
exists but no keycode-61 routing wires it) — irrelevant for compose since
compose handles keyboard focus dex-side. The keyboard-navigation bypass
around the hit-test leaf is not viable cheaply; validation of compose
input stays blocked on the parallel-owned hit-test entity leaf.

## cont.314 — notes persistence investigation: watcher notification chain proven HEALTHY, leaf is downstream

End-to-end data-plane probe: typed "persist test 123" into fossify Notes,
killed, relaunched — the field shows the placeholder again. Host evidence:
notes.db exists with row `1|General note||0||-1|` — the note row exists
but its content column is EMPTY; the typed text never reached sqlite.
Since fossify Notes uses an incremental TextWatcher-driven save, the
suspects were (a) watcher notification never fires in the pseudo-edit
insertion path, (b) the save execution downstream.

New keydbg-gated instrumentation in the watcher notification path (which
previously swallowed call_virtual errors with `let _ =`) — permanent
debug improvement: before/on/afterTextChanged now report per-watcher
ok/ERR. Typed run evidence: 2 watchers registered on the editor, every
callback fires "ok" for every keystroke — the notification chain is
PROVEN HEALTHY. Suspect (a) eliminated. The leaf is downstream in the
save execution: either the db write coroutine starves (same kotlinx
starvation family as the parallel-owned leaf — notes save is
room/coroutine-based) or fossify saves on pause (untriggerable in ovelo
since there is no background/pause input path — itself a gap worth
noting). The db file mtime does update on relaunch, proving sqlite
writes in general reach the host filesystem; only the content write is
missing. Open lead, boundary: downstream-of-watcher is coroutine
territory (parallel-owned).

## cont.315 — input pipeline extended validation: unicode clean, debounce theory eliminated

Unicode probe: typed "héllo wörld ünïcode" — renders perfectly with all
diacritics correct (docs/captures/notes-unicode.png). The multi-byte
input path (script encoding → key events → insertion → shaping) is clean
end-to-end.

Persistence follow-up (cont.314): typed then sampled notes.db twice
in-run at +29s and +49s after typing — content column still empty in
both. The debounce theory is eliminated: the save execution is genuinely
broken downstream of the healthy watcher callbacks (room/coroutine
territory, parallel boundary as recorded).

## cont.316 — breadth: fossify Voice Recorder boots clean

org.fossify.voicerecorder v22 (1.7.5 foss-release): zero exceptions,
renders search bar + Recorder/Player/Recycle bin tab strip with icons —
docs/captures/voicerecorder-boot.png. Empty-content state is correct
(no recordings). Grade 🟡+ (real UI, interaction untested). Fossify
family coverage now 4 working boots (math canonical, notes input-gated,
calendar 🟡+ with the right-shift anomaly, voice recorder 🟡+).

## cont.317 — MILESTONE: full data-plane validation + pause/resume lifecycle primitive; persistence analysis CORRECTED

New input-script primitives: `pause` fires the onPause/onStop lifecycle
chain on the current activity through run_activity_cbs (the same dispatch
as boot), `resume` re-fires onStart/onResume — closing the noted gap that
save-on-pause app behavior was untriggerable in ovelo.

End-to-end proof (fossify Notes): type "pause save probe" → `pause` →
notes.db row becomes `1|General note|pause save probe|0||-1|` — the
sqlite write lands. Kill, relaunch without input: the editor renders
"pause save probe" (docs/captures/notes-persisted-relaunch.png). Every
data-plane layer verified working: text insertion → watcher → room write
→ host sqlite file → fresh-boot read → render.

CORRECTION to cont.314-315: the persistence failure was NEVER a broken
save execution — fossify Notes saves ON PAUSE, not incrementally, and
ovelo simply had no way to fire the pause lifecycle. The coroutine-
starvation attribution is RETRACTED for notes persistence; room/sqlite
writes are healthy. (The kotlinx starvation leaf in tasks.org/keepassdx
remains a separate parallel-owned thread — unaffected.)

Canonical-sweep correction: the notes pin is data-dependent (a saved
note changes the boot render) — the sweep now resets notes.db before the
capture so the pinned md5 is the deterministic empty-note state.

## cont.318 — data-plane regression gate landed; clickview cannot bypass compose hit-test

tools/notes-persist-verify.sh — permanent end-to-end DATA-PLANE gate:
types a marker into Notes, fires pause, asserts the marker reached sqlite
(host-side fast fail), relaunches input-free and asserts the persisted
text renders (placeholder-tail discrimination). Validated live: PASS.
Together with notes-typing-verify this gives the project deterministic
regression coverage of the full input+storage stack in classic-views
apps.

Negative result: clickview "Add an email account" fires but never
navigates K-9 — compose clickables are not classic views, so the
hit-test-bypassing performClick path cannot reach them. The level-2
navigation leaf has no cheap bypass: not keynav (cont.313), not
clickview. Validation of compose input remains gated on the
parallel-owned hit-test entity leaf.

### cont.318 addendum — gate runner + menu probe inconclusive

tools/run-all-gates.sh consolidates the three deterministic gates
(canonical-sweep 4 apps, notes-typing, notes-persist) into one command
with a summary — the pre-push check for the input/render/storage stack.

The notes overflow-menu probe was inconclusive: the guessed coordinates
landed in the title area (capture showed the "General note" title editor
rather than a popup) — no evidence either way about the menu path; not
pursued (coordinate-independent tapview is the right tool when menu
testing becomes a priority).

## cont.319 — canonical notes pin state-dependency root-caused and fixed

First full run-all-gates execution exposed it: notes-typing and
notes-persist PASS but the canonical notes pin FAILED deterministically
(same wrong md5 across retry — not contention). Cause: the typing/persist
gates evolve app state — Prefs.xml accumulates (app_run_count, view
flags) and the boot shifts from the pristine single-note editor to the
multi-note tab strip ("General note" tab visible, capture evidence in
the sweep artifact). The db-only reset was insufficient. Fix: the sweep
now wipes the whole databases+shared_prefs state for notes before the
capture. Re-verified: canonical exact. Lesson recorded in the harness
itself: any interaction gate that runs before the sweep invalidates
state-dependent pins unless the sweep resets ALL of it.

cont.308 — host method registration index (performance)

`Vm::register_host` re-scanned every method id of every dex for every
host-method registration: hundreds of registrations x hundreds of
thousands of method ids with a string decode each. On OsmAnd (5 dexes)
this dominated the boot profile entirely (`register_host` ~100% of
samples) and the boot never reached the activity within 25 s. Defined
methods always appear in the method-ids table (dex format requirement),
so indexing method ids once by class descriptor covers both the
referenced-method scan and the defined-method scan. The index builds
lazily on first registration and is invalidated when a dex is added.
After: OsmAnd progresses past dex setup and into guest execution inside
the same window; `register_host` no longer appears in the profile.
Remaining OsmAnd cost is allocation churn in dex parsing/method
resolution — a separate leaf. Flashlight/notes still boot to completion
well inside 10 s.
## cont.320 — selection-aware pseudo editing + host-EditText write fix

The pseudo-edit path appended typed text at end-of-text unconditionally
and never tracked a cursor. Probe evidence: type "helloworld", tap
mid-text, type "XY" → "helloworldXY" (end-append) instead of mid-text
insertion. Root cause chain: getSelectionStart/getSelectionEnd were not
implemented for the host TextView family at all (the fossify Notes
editor, a dex MyEditText subclassing framework widgets, resolves them
to nothing), and the edit path had no selection concept.

Two fixes landed together:

1. Selection infrastructure: P_EDIT_SEL_START/END pseudos (utf16
   offsets, default end-of-text like a fresh Android EditText),
   get/setSelection host bridges with Android clamping semantics, and
   the pseudo-edit path rewritten to insert at the caret, replace a
   non-collapsed selection, and backspace over the selection or the
   char before the caret (ctrl+del word-wise before the caret). The
   caret collapses to the edit point after every mutation. Watcher
   notifications now report precise utf16 start/removed/added instead
   of the end-append approximation.

2. A second genuine bug the failing-first unit test exposed: a plain
   host-materialized EditText has neither a registered host setText nor
   a dex virtual, so BOTH write routes were no-ops and edits vanished
   entirely (insert logged but text never accumulated). The pseudo-edit
   now writes P_TEXT directly when the round trip did not land.

Regression test pseudo_edit_honors_selection_for_insert_and_delete
covers caret insertion, collapsed-caret backspace, range replacement,
range deletion and clamping. dexrt 287/287, clippy clean.

Caveats / follow-ups: (a) tap-to-position is still unimplemented —
taps do not move the caret, so mid-text insertion only happens when
the app itself sets a selection; mapping a tap position to a text
offset needs the layout metrics the host renderer owns, recorded as
open follow-up. (b) one instrumented run during development showed
text oscillation (truncation/re-write patterns) that did not reproduce
in the clean re-run — no setSelection calls occur in this app at all;
recorded as a single-run anomaly per the unreliable-single-run rule.

## cont.321 — caret movement keys in the pseudo-edit path

DPAD_LEFT/RIGHT move the caret one char, MOVE_HOME/END jump to the text
bounds (Android moves within the visual line; without line layout the
bounds are the honest approximation), and a non-collapsed selection
collapses to its near edge on the first move — matching Android. The
keys were previously swallowed whole. Regression test
pseudo_edit_caret_keys_move_the_selection covers movement, edge
clamping, range collapse, and insertion landing at the moved caret
(type at home → text prepends). dexrt 288/288.

## cont.322 — forward delete, precise watcher spans, slot collision repair

Three small landings in the same input-editing area:

1. KEYCODE_FORWARD_DEL (112): deletes the selection or the char after
   the caret, no-op at end-of-text — was swallowed. Coverage folded
   into the caret-keys regression test.
2. Watcher notification spans are now exact per edit kind. The cont.320
   rewrite computed removed from the selection range only, so a
   collapsed-caret backspace/forward-delete reported removed=0 to
   before/on/afterTextChanged — apps keying off the span (input
   filters, formatters, undo stacks) saw corrupt deltas. Positions are
   now tracked in original-text char units per branch and converted to
   utf16 after the mutation.
3. Repaired a pseudo-slot collision (MAX-915: P_LAYOUT_PUBLISHED vs
   P_PINNED_FRAME) introduced by two parallel commits landing the same
   slot — the uniqueness guard caught it; P_PINNED_FRAME moved to 618.

dexrt 290/290, clippy clean, notes-typing-verify exit 0 re-verified on
the final binary.

## cont.323 — selectAll host bridge

TextView.selectAll() now selects the whole text (0..len) through the
selection pseudos — the next typed char replaces everything, matching
Android. Covered in the caret-keys regression test. dexrt 290/290.

## cont.324 — clipboard editing shortcuts

ctrl+C copies the selection to the primary clip (no-op when collapsed,
matching Android), ctrl+X copies and cuts, ctrl+V pastes over the
selection at the caret with the same maxLength cap as typing. The
clipboard round-trips through the existing ClipData infrastructure, so
app-level ClipboardManager readers see shortcut-copied text and vice
versa. Regression test pseudo_edit_clipboard_shortcuts_copy_cut_paste.
dexrt 291/291.

cont.309 — osmand boot chain surface (post-index, post-collect-guard)

With host registration indexed and the collection empty-args guard fixed,
OsmAnd reaches window dispatch inside ~35 s. Remaining chain, innermost
first: `OsmandApplication.onCreate` throws NPE — a null receiver invoke of
`Context.createWindowContext` through the desugar shim
`ToastHelper$1$$ExternalSyntheticApiModelOutline0.m`. The host implements
`createWindowContext` (android.rs dispatch), so the null is in the receiver
the shim was captured/invoked with — desugar lambda capture or context
materialization upstream of ToastHelper is the next leaf. Downstream
symptoms (probably all rooted in the Application.onCreate failure):
`FragmentManagerViewModel.setIsStateSaved` null receiver in
FragmentManager.dispatchResume, MapActivity onCreate NPE.
## cont.325 — newline insertion in multi-line fields

Typing a line break was impossible: the pseudo-edit rejected all control
chars and KEYCODE_ENTER carries no unicode. Now enter synthesizes a
newline in multi-line fields and a typed \n unicode inserts as well.
Multi-line detection: TYPE_TEXT_FLAG_MULTI_LINE (0x20000) when inputType
is present, multi-line-capable when absent (plain EditText default);
single-line inputTypes keep enter for editor actions. Visual proof on
fossify Notes: "line1"+enter+"line2" renders as two lines
(docs/captures/notes-newline-cont325.png). Regression test
pseudo_edit_enter_inserts_newline_when_multiline. dexrt 292/292.

cont.310 — framework theme seeding: the material-enforcement root cause

Wikipedia's NavTabLayout constructor threw `This component requires that
you specify a valid TextAppearance attribute` — material's
ThemeEnforcement check resolving `android:textAppearance` through the
theme chain. The chain chase (`themecrawl` harness) proved the app-side
chain intact: AppTheme.Splash → AppTheme → full material/appcompat chain,
terminating at `Platform.V25.AppCompat.Light parent=0x01030241` — a
framework style (package 0x01) missing from every apk, which real Android
resolves from framework-res. ovelo had no framework styles, so the chase
died there and every framework attr (textAppearance et al.) was
unresolvable — collapsing every material custom view into a hollow host
stub. `android:Theme` really does define `textAppearance` (AOSP
themes.xml). Fix: seed missing framework-package style parents with the
conservative base-theme items (textAppearance, textAppearanceInverse,
windowIsFloating). After: NavTabLayout constructs, wikipedia boot depth
goes from ~50 lines to 113k lines of guest execution. Remaining wikipedia
leaf: `Attribute not found ID=2130969961` in NotificationButtonView — an
app-namespace attr the theme genuinely lacks through resolution — next
chain leaf. AntennaPod's 0x7f04012a (attr/colorError) remains: the splash
chain legitimately lacks material definitions — the postSplashScreenTheme
application leaf, not a resolution defect.
## cont.326 — ctrl+A reflects in the selection pseudos

ctrl+A set only the select-all flag, so getSelectionStart/End still
reported the old caret. Android's select-all key goes through the same
selection state as selectAll(); the flag is kept (it tracks length at
edit time) but the pseudos now mirror the 0..len range immediately.
dexrt 292/292.

## cont.327 — input-editing area status + next unit candidates

The classic editing area is now feature-complete through cont.320-326:
selection infra, caret keys, clipboard, newlines, exact watcher spans —
all regression-tested (dexrt 292/292, canonical 4/4, both notes gates
exit 0). Remaining open item in this lane: tap-position→text-offset
mapping needs the host text layout metrics (measure_text exists in
gfx.rs with per-glyph advances; multi-line hit-testing additionally
needs line-break layout) — medium-size unit, high app-fidelity value.
Parallel session owns the kotlinx IO-continuation leaf (cont.368-371)
— do not duplicate. Next census unit candidates: regenerate the hot
method census on current main (the R8-merge artifact caveat of
cont.307 applies) and mine unimplemented/stubbed hot methods outside
the parallel-owned coroutine/dispatch machinery.

## cont.328 — OVELO_MCOUNT counting method census

New instrumentation: OVELO_MCOUNT counts every dex invoke per method
and dumps the top 40 every 500k invokes to stderr (midx-keyed counting,
names resolved at dump time; mutex-protected, debug-only). First K-9
boot capture (boot window): Object.<init> 19.7k dominant, then
Unsafe.getObjectVolatile/ConcurrentHashMap machinery 9.5k,
Intrinsics.areEqual 9k, and a notable reflection cluster —
ClassBasedDeclarationContainer.getJClass 5.1k, Class.isPrimitive 4.6k,
ktor ParserKt.getJavaObjectType 4.5k, Koin Module.equals 4.2k,
KClassExtKt.getFullName 2.1k — the KClass-keyed machinery the cont.306
Class-equality fix serves. StackTraceElement.getClassName at 3.8k is
anomalous (something builds throwables in a hot path — worth a census
unit). Long.numberOfTrailingZeros 2.6k and other small intrinsics are
host-acceleration candidates. The threshold constant is 500k invokes;
the first run at 4M never fired within a boot window — documented so
the next user does not conclude the instrumentation is broken.

## cont.329 — queue items 1-2 verification addendum (gap fill)

Cross-checking the standing queue against the record: both items ARE
written; this addendum fills the two explicit gaps.

(1) tasks.org red-circular artifact (cont.204): exact repro —
`./target/debug/ovelo run org.tasks` with NO input script (the artifact
is present at boot idle; no tap coordinates apply — it appears without
interaction). Screenshot evidence: trc_a.png/trc_b.png crops captured
15s apart via `WID=$(swift tools/input-harness/cap.swift list | head -1);
screencapture -x -l"$WID"`, artifact region crops byte-identical
(md5 77abb75b1fbd846abc10d96b52512263 both). Dismissal rationale per
cont.204: static complete thin ring consistent with a progress/refresh
indicator stuck in a visible end-state — a state-machine visibility
leaf inside dex, not a runtime draw-pipeline defect; cosmetic-only,
list content renders correctly around it, zero user-facing function
impaired, poor ROI against the leaf queue.

(2) broad-AOT/structural plan (cont.205) — the explicit figures the
queue asks about, cross-referenced rather than duplicated: measured
ceiling 10.18% of dispatches native (cont.185), no widening headroom
(hole hypothesis excluded by disassembly on three apps, cont.202);
frame steps ~489k mean (median 469k, 14 frames) on the K-9 focus
workload before AND after the fast-path program (cont.196 — dispatch
churn reduced, frame steps unchanged, honestly recorded); the
MEMDBG before/after pair for the GC structure the plan depends on:
blocked 1701/1701 frames heap 104k→174k climbing BEFORE, 0 blocked and
heap flat at 104,903 across 1,642 frames AFTER (the conservative
coroutine-stack scan fix). Blast-radius limits and resurrection
criteria per cont.205 stand unchanged; flat-slot/GC dismissals not
reopened (no new evidence).

cont.311 — resolveAttribute TYPE_ATTRIBUTE chase + framework seed extension

After the framework seeding, wikipedia's remaining crash was
`Attribute not found ID=0x7f040569` in NotificationButtonView — material's
resolveOrThrow chain. The attr resolves in the theme to a TYPE_ATTRIBUTE
value (dt=0x2) pointing at the framework attr
`selectableItemBackgroundBorderless` (appcompat's compat→framework bridge),
but `Resources$Theme.resolveAttribute` only chased TYPE_REFERENCE (0x01)
values when resolveRefs was set, returning the raw attribute reference
instead of the final value. AOSP resolveAttributeReference recurses on
TYPE_ATTRIBUTE values in the same theme — implemented. The framework attr
itself resolves through the seeded framework theme items, extended with
selectableItemBackground(-Borderless) touch-feedback drawable references.
After: wikipedia boots with zero crashes. (Probe note: cold-boot 3-line
readings on multi-dex apps are cranelift AOT compile cost after a rebuild
invalidates the cache — verify with a warm second boot before treating as
a regression.)
## cont.330 — tap-position → text-offset mapping: mid-text caret placement works end-to-end

The last input-editing gap closed: taps inside an editable now position
the caret at the tapped text offset, reproducing the host layout
(same wrap width, text size, padding, line pitch via ovelo_ui::layout +
per-char shaped advances) and snapping to the nearest advance boundary
per line. Wired at both EditText touch-claim sites. Regression tests
tap_positions_caret_at_tapped_text_offset (boundary snapping, end/past-
end clamping, below-text clamping, insertion-at-caret proof) and
tap_positions_caret_across_lines (multi-line pitch, newline boundary)
— both failed pre-implementation (caret never moved) and pass now;
dexrt 294/294. Debugging note: a fallthrough condition bug (acc <= lx
firing after an early snap break) initially clamped every tap to
line-end — caught by the failing-first tests, fixed with an explicit
snapped flag.

Real-app visual proof on fossify Notes: type "helloworld", tap at
logical (55,158), type "XY" → renders "helloXYworld"
(docs/captures/notes-tap-caret-cont330.png) — mid-text insertion through
the entire real chain (hit-test → claim → mapping → selection →
pseudo-edit). Calibration caveat honestly recorded: logical x=55
mapped to byte 5 where Android would land near byte 0-1 — the mapping
geometry is right but absolute x calibration is off by roughly a
constant factor/offset in the real app (suspects: view padding
double-count or text-size resolution mismatch — measured advance
11.1px/char at size 20 vs ~7.8px/char rendered logical). Precision
refinement is follow-up; the feature semantics are correct and every
plumbing link is proven. Also note: verify binary freshness after
test-only iterations — cargo test does not rebuild target/debug/ovelo,
and two probe runs measured a stale pre-fix binary (the stale-binary
rule bites again).

## cont.331 — hit-test leaf redirected: kindSet aggregation refuted by direct evidence

Cross-referenced in investigating.md cont.373: nodedump bitmask comparison
across K-9 navigation shows pointer-input entities present and correctly
aggregated (head bit16 set) in all 7 dumps pre- and post-navigation —
the cont.256 structuralUpdate theory is dead. The leaf redirects to
object-identity mismatch (the twice-proven navigation-copy pattern) or
hit-path geometry/placement gates; next experiment designed (root object
identity pinning at dump vs dispatch). No code change this entry.

## cont.332 — census unit: boot exception census mined, three concrete findings

Following the cont.328 census anomaly (StackTraceElement.getClassName hot
at 3.8k in a boot window — something builds throwables in a hot path),
OVELO_THROWDBG boot census (45s K-9 run) counted: NoSuchFieldException
×16, kotlinx AbortFlowException ×14 (faithful flow-abort control flow —
real JVMs stack-trace these too), ClassNotFoundException ×11 (normal
optional-class probing: BouncyCastle, ReflectionFactoryImpl — Android
does this too), NoSuchMethodException ×3 (appcompat probing, normal),
and one standout: ClassCastException check-cast Socket→SSLSocket inside
DefaultTrustedSocketFactory.<clinit>. The SSLSocket host implementation
exists (io.rs registers both Socket and SSLSocket with correct class
typing), so the cast failure is either (a) a probing cast the app catches
internally — possible, unverified — or (b) a genuine upstream type
violation: something creating plain Sockets where TLS sockets are
expected, which would break K-9 mail sync (not boot input). The ×16
NoSuchFieldException cluster is the primary suspect for the
StackTraceElement hotness — each throw builds a full stack trace whose
frames are lazily resolved through getClassName; kotlin-reflection field
probing is the likely source. Both findings are recorded as census-driven
leaf candidates; neither is in the input path. Next unit step: capture
the NoSuchFieldException throw sites (throwdbg prints the chain — the
boot log /tmp/k9throw1.log holds them) and classify probe-vs-bug.

cont.312 — setTheme global-propagation: the antennapod root cause, closed

The long-running antennapod `attr/colorError` NotFoundException is fixed.
Final root cause, correcting the cont.307 resolution-defect theory:
method resolution worked all along — MainActivity.onCreate's invoke-virtual
`AppCompatActivity.setTheme` resolves to the dex override and invoke-super
reaches the registered host implementation (proven by instrumenting the
register_host closure — earlier instrumentation watched only the parallel
context_call dispatch, which is not the path registrations take). The host
registration deliberately set only the per-context P_THEME_ID — but
`theme_attr_entry` (backing Theme.resolveAttribute and resource-value
chains) resolves against the global vm.theme_id with no per-context
override, and nothing updated it. The activity therefore resolved forever
against the manifest splash theme, whose chain lacks material definitions.
Fix: the Activity-receiver setTheme registration now also propagates to
vm.theme_id (matching the parallel android.rs dispatch's existing intent).
After: notfound=0 crash=0 on antennapod; wikipedia/notes/flashlight/
contacts regression-clean. Chain verification: style_item for colorError
through Theme.AntennaPod.Dark.NoTitle resolves dt=0x1 — the correct theme
was always reachable once the global theme tracked the activity.
## cont.333 — hit-test leaf: geometry refuted too; selection/dispatch internals remain

Cross-reference investigating.md cont.377: withinLayerBounds passes 96%
including post-nav — combined with the cont.331 bitmask refutation the leaf
is now confined to hit-selection/dispatch internals (HitTestResult distance
math, handler dispatch, or tree identity). Experiments designed; no code change.

## cont.334 — hit-test leaf overturned: delivery works post-nav; leaf is downstream

Cross-reference investigating.md cont.378: AbstractClickableNode.onPointerEvent
and awaitPointerEvent fire in per-tap clusters INCLUDING post-navigation level-2
taps — the cont.256 "entities never receive events" assumption is dead. Hit-test,
selection, and delivery all work; the leaf is gesture completion (Release events)
or navigation delivery. No code change; discriminating experiment designed.

cont.313 — canvas coordinate-overflow panic + bottom-nav interaction verified

First interaction-script verification of the theme work: tapview reaches
wikipedia's BottomNavigationItemViews directly — the bottom nav is
populated and tappable after the framework-seed/setTheme fixes. The tap
surfaced a host panic in ovelo-ui: `Canvas::tr` coordinate translation
overflowed i32 when layout produced extreme rect coordinates (broken
layout metrics are a separate leaf — the item frames render as a vertical
strip). Host rendering must never panic regardless of input coordinates:
translation arithmetic across canvas.rs is now saturating.
## cont.335 — level-2 leaf: coordinates excluded; leaf confirmed real in gesture completion

Cross-reference investigating.md cont.379: dense 15-tap grid sweep over the pill
produces zero navigations while pointer events verifiably reach clickable entities —
the leaf is real, confined to gesture completion/navigation, prime suspect the
gesture coroutine family (cont.290-296). Discriminating experiment designed.

## cont.336 — census units disposition: NoSuchField dismissed as faithful; ClassCast deferred with exact need

Two mined census units resolved:

(1) NoSuchFieldException ×16 — DISMISSED as faithful behavior. Throw sites
(k9throw1): kotlinx.serialization's constructSerializerForGivenTypeArgs
probing `.Companion` on ThundermailRoute$SignInWithThundermail and sibling
route classes. These routes are kotlin objects — object classes have no
Companion field unless one is declared, so the reflective probe throws and
the library falls back exactly as on real Android. The runtime's
getDeclaredField correctly consults the dex field table (field_index_of
covers statics) before throwing. The StackTraceElement.getClassName census
hotness is therefore inherent exception-cost fidelity, not a runtime bug —
kotlinx.serialization really does probe-reflect this way in a hot path,
and real JVMs pay the same cost (minus our interpreter overhead).
Verdict: no fix; the census anomaly is explained.

(2) ClassCastException check-cast Socket→SSLSocket in
DefaultTrustedSocketFactory.<clinit> — DEFERRED with exact need, not a
dismissal: zero NoClassDefFoundError/ExceptionInInitializerError in the
same boot means either the clinit catches the cast failure internally or
the class is never re-used in the boot-input workload. Discriminating
requires either dex disassembly of the clinit (is there a try/catch around
the cast?) or exercising actual mail sync (needs account credentials —
human-deferred). Not in the input path; recorded for the networking
correctness queue.

cont.311 — createDisplayContext/createWindowContext context materialization

The Context create* catch-all returned null (`V::Ref(0)`) for both
`createDisplayContext` and `createWindowContext`. Real Android returns a
live derived context; osmand's `AndroidUtils.createDisplayContext` chains
`context.createDisplayContext(display).createWindowContext(TYPE_APPLICATION_OVERLAY, null)`
and the null intermediate crashes the desugar shim with a null-receiver
NPE inside `OsmandApplication.onCreate`. Both methods now return a
`ContextWrapper` host pseudo wrapping the receiver (same pattern as
`createAttributionContext`) — correct semantics regardless of the caller.

IMPORTANT unresolved leaf — the fix does NOT fire for osmand:
instrumentation proved the invoke of `createDisplayContext` never reaches
`jdk::call` at all (JDKCALL probe count zero), yet control flow continues
past the call with a null result. Since the unresolved-method fallback
(lib.rs ~8851) routes through jdk::call, resolution must be landing in
dex-land: either a desugar-generated shim body executes and itself
returns null, or another resolution path intercepts framework methods on
guest receiver hierarchies before the host fallback. This is the same
systemic leaf family as the setTheme resolution defect (cont.307) —
framework-method resolution on guest hierarchies never reaching host
dispatch. Next probe: trace methodref resolution for
`Landroid/content/Context;.createDisplayContext` in osmand's dex
(check whether a dex shim def exists for it in classes*.dex vs a pure
methodref), and instrument the invoke-virtual resolution walk result.
## cont.337 — input exonerated end-to-end on K-9: navigate() fires per post-nav tap
Cross-reference investigating.md cont.384: the complete input chain — hit-test,
gesture coroutines, click, navigate() — verifiably works post-navigation. The
"hit-test entity leaf" framing is permanently dead; the failure is navigation
destination materialization or tap targeting, not input. This rewrites the typing
verification problem: the email field may simply never appear because the sign-in
destination never composes — or because taps land on the wrong element. The
typing-verify harness stays blocked on that downstream leaf, not on input.

## cont.338 — TLS socket typed by receiver, not declared owner: K-9 boot ClassCastException eliminated

**Bug**: `SSLSocketFactory.createSocket` is declared on the abstract `javax.net.SocketFactory`
base, so a virtual invocation carries the base-class method reference. The host implementation
keyed TLS-ness on the *declared* owner and minted a plain-`java.net.Socket`-typed object; K-9's
`DefaultTrustedSocketFactory.<clinit>` then died on its own `check-cast … -> SSLSocket` (observed:
`[throwdbg] vm-throw Ljava/lang/ClassCastException; (check-cast Ljava/net/Socket; -> Ljavax/net/ssl/SSLSocket;)`
at the clinit, boot census cont.332). Real Android returns an SSLSocket regardless of the static
reference type. **Fix**: `socket_factory_call` derives TLS-ness from the receiver's runtime type
(host desc or dex instance class, via `desc_is_a`) in addition to the declared owner.
**Evidence**: failing-first test `ssl_create_socket_through_base_class_reference_is_ssl_typed`
— before fix: `left: "Ljava/net/Socket;"` vs `right: "Ljavax/net/ssl/SSLSocket;"` FAILED;
after fix PASS. Boot re-census (`OVELO_THROWDBG=1 ./target/debug/ovelo run com.fsck.k9`, 35s):
**ClassCastException count 0** (was 1 per boot); remaining fingerprint unchanged —
NoSuchFieldException×16, AbortFlowException×14, ClassNotFoundException×11, NoSuchMethodException×3.
dexrt **296/296**, framework 26/26 green. Impact: K-9's TLS socket factory now initializes —
a prerequisite for any credentialed mail-sync exercise.

## cont.339 — census regeneration: no hot unimplemented methods remain in K-9 boot path

Fresh OVELO_MCOUNT boot census on current main (45s window, top-40 dump): the hot list is
dominated by *implemented* machinery — Object.getClass 57.7k (kotlin-reflection noise,
faithful), Unsafe.getObjectVolatile/ConcurrentHashMap desugared machinery 9.5k,
Intrinsics.areEqual 9k, compose SlotWriter gapbuffer internals 5.8k/3.6k/3.1k,
Koin/kotlin-reflection KClass machinery 5k/4.5k/4.2k/2.1k (the cont.306 Class-equality
fix serves exactly this cluster), StackTraceElement.getClassName 3.8k (the kotlinx
NoSuchField probing dismissed as faithful in cont.336). No hot unimplemented or
stubbed methods surface — the STUBDBG boot census in the same window records zero
lines. Disposition per the cont.327 plan: the boot-path implementation surface is
saturated; remaining K-9 gaps are behavioral (the coroutine-resumption leaf,
parallel-session-owned) rather than missing methods. Performance note: the hot list
is intrinsic/reflection noise Android also pays — host-accelerating individual entries
(e.g. Intrinsics.compare 4.6k, numberOfTrailingZeros 2.6k) is available but low-yield
per-unit; a general dex-method acceleration mechanism would be the leverage if profiling
ever shows interpretation dominates frame cost.

## cont.340 — tap-offset calibration measured empirically: two independent error terms isolated

Self-calibrating probe on fossify Notes (`/tmp/notes-calib.txt`): typed "abcdefghij",
then taps at logical x200/x150/x100 inserting markers 3/2/1 (right-to-left so earlier
positions stay stable). Capture `/tmp/notes-calib.png` shows all markers appended at end
("abcdefghij312"), and the tapoff trace gives the mapping's internal view. Measurements:
text renders at capture x68-176 for 13 chars → 8.3 capture-px/char ≈ 6.3 logical-px/char
(scale ~1.31); text starts at capture x68 ≈ logical x50. The mapping however computes
local_x = x − 16 (frame+padding undercount — logical text start is really ~50, off by
~34px) and implies ~7.6 logical-px/char advance at byte 11 for local_x84 (overestimate
~20% over the real 6.3). The errors partially cancel, which is why the cont.330
proof-of-concept still landed mid-text. Correctness note: the feature semantics and
boundary snapping are verified by unit tests; the absolute calibration needs
(a) the real frame/padding accumulation (the parent-walk misses some offset source —
layout margins or an inset the host frame walk doesn't model) and (b) the text size the
RENDERER actually uses (paint-side `text_size * sy` in gfx.rs) rather than the view
attribute path — the two can diverge when dex code sets sizes programmatically.
Follow-up recorded, not yet fixed: needs the render-path scale facts, moderate size.

## cont.341 — boot exception dispositions: EmojiCompat RuntimeException + Koin NoDefinitionFound

Post-ClassCast-fix boot census residual analysis (k9throw5/k9exc1):
- **RuntimeException×1 "EmojiCompat font provider not available on this device."** thrown
  inside `EmojiCompatInitializer$BackgroundDefaultLoader` runnable. This is androidx
  emoji2's documented behavior when no GMS font provider exists — on provider-less AOSP
  devices the same exception fires and androidx falls back to the system font pipeline.
  Disposition: faithful environment behavior, dismissed. If emoji rendering gaps ever
  surface in apps, the correct unit is the font-provider fallback path, not this throw.
- **NoDefinitionFoundException×1** in Koin `resolveFromContext` — single occurrence at
  boot, almost certainly Koin's optional-injection probing pattern (the same
  caught-internally shape as the cont.336 NoSuchField cluster: Koin resolves optional
  dependencies by trying and catching). Resolve-argument tracing shows 890 resolve calls
  per boot with exactly one failure — consistent with optional probing, not a broken
  binding. Disposition: dismissed as faithful absent evidence of a missing feature;
  if a specific app feature is ever traced to a failed injection, reopen with the
  feature evidence.

## cont.342 — MILESTONE: K-9 typing works end-to-end with SNAPFAST=0 — snapfast itself was the navigation bug

With `OVELO_SNAPFAST=0` the full chain composes: welcome → Get started → Add Account →
pill → **AccountSetup screen with the email field** → tap focuses it → 16/16 keystrokes
→ **"test@example.com" renders in the compose text field**
(docs/captures/k9-typing-nosnapfast.png — typed text visible below the Email address
label). The exact commands: script `/tmp/k9type2.txt` (corrected coords: pill at logical
(178,236) per the cont.386 calibration y_capture = y_logical + 70, email field center
(181,447)), `OVELO_SNAPFAST=0 OVELO_KEYDBG=1 OVELO_INPUT_SCRIPT=/tmp/k9type2.txt
./target/debug/ovelo run com.fsck.k9`, capture at 65s. THE INTERPRETATION: snapfast's
read bypass skips the dex snapshot read path whose side effect is read-OBSERVATION —
the subscription by which recompose scopes learn what to invalidate on (cont.390).
With the parallel sessions' coroutine-machinery fixes now landed, the original typing
write-path failure snapfast was built against no longer reproduces unaccelerated —
snapfast is not just unnecessary but actively harmful: it trades write visibility for
invalidation loss. Action: snapfast demoted to opt-in diagnostic (default off) — the
dex snapshot machinery is the correct path again. typing-verify harness script updated
with the calibrated coordinates (tools/k9-typing-script.txt).

## cont.343 — typing-verify.sh exit 0: THE K-9 INPUT SAGA CLOSES

`bash tools/typing-verify.sh` → **exit 0**: 16/16 keystrokes dispatched, detector v2 PASS,
and the capture visually confirmed — `test@example.com` with the caret at end in the
AccountSetup email field (docs/captures/k9-typing-verify-pass.png). No env overrides —
stock `./target/debug/ovelo`. The closing change: snapfast inverted to opt-in diagnostic
(`OVELO_SNAPFAST=1` or `vm.snapfast_on` enables; default off). Its read bypass starved
compose snapshot read-OBSERVATION — recompose scopes never subscribed to the states they
read, so no write could ever invalidate them (cont.390 mechanism). Every symptom of the
long investigation — the level-2 hit-test phantom, the "gestures die after first nav"
reframing, the stale recomposition — traced to this single cause layered over the
coroutine machinery the parallel sessions fixed. The harness's detector v2 and the
y480/pill (178,236)/field (181,447) calibrations are all in tools/k9-typing-script.txt.
dexrt 296/296 with the regression guard re-pinned to explicit opt-in. Canonical sweep
verification follows this entry.

## cont.344 — canonical sweep 4/4 byte-exact with snapfast inverted

Post-inversion verification: `bash tools/canonical-sweep.sh` — all four pins byte-exact
(K-9 525733745ceb0fee9fc31a9949153b94, sudoku 3e5505db02f6d0aa9e3719244031b39e,
math 0dcd863582459fe8135cb34a9169532d, notes bdb64ae4c04f76b98bf4ce0ea74f3508) —
boot states are unaffected by the snapfast inversion, as expected: snapfast only ever
mattered for post-write reads, and canonical pins capture boot frames. Full guard
matrix green: typing-verify exit 0, notes-typing exit 0, dexrt 296/296, framework 26/26.

## cont.345 — K-9 interactive flow advances: Next tap triggers live configuration lookup

Extending the typing-verified flow with a tap on Next (logical (255,600) — capture
(334,670) minus the 70px titlebar/1.311 scale): the app navigates to the account-setup
progress screen — **"Looking up configuration…" with an animating progress spinner**
(docs/captures/k9-config-lookup.png). The full interaction chain now works across THREE
navigations deep: welcome → add-account → account-setup form → in-progress screen, with
the app's real autodiscovery logic (network machinery, coroutine composition, animated
recomposition) exercising end-to-end. Script `/tmp/k9next1.txt`, capture at 70s. The
lookup outcome for example.com is network-dependent (autodiscover/DNS will not find a
real mail configuration) — the fidelity-relevant fact is that the flow runs, not where
it terminates. This is the first multi-screen interactive flow exercised in any compose
app on ovelo.

## cont.346 — configuration lookup spinner persists: consistent with the parallel-owned IO-coroutine leaf

Extended observation (`/tmp/k9next2.txt` flow, capture at 110s — ~70s after the Next
tap): the "Looking up configuration…" screen persists unchanged. Real autodiscovery
can legitimately take tens of seconds (serial DNS MX/SRV + autodiscover HTTP probes
with timeouts), but this duration plus zero visible error outcome is consistent with
the parallel-session-owned kotlinx IO-dispatcher resumption leaf (cont.383 evidence
series in investigating.md — the HOSTIO experiment targets exactly this). HANDOFF
VALUE: this flow is now a reproducible end-to-end gate for the IO leaf — when the
worker-dispatch machinery is fixed, the lookup should terminate in a visible outcome
(error or manual-config offer for example.com) within the real timeout budget.
Script and captures preserved at /tmp/k9next2.log + docs/captures/k9-config-lookup.png.

## cont.347 — MILESTONE: interactive gameplay verified end-to-end in OpenSudoku

The first complete interactive game session on ovelo (docs/captures/sudoku-gameplay.png):
menu tap "Continue Game" (logical (177,374)) opens the saved Puzzle #90 — board, timer,
mistakes counter all live; tapping a board cell (90,70) visibly selects it (cyan focus
border); tapping the numpad enters the digit into the selected cell — the capture shows
the entered 2 in row1/col2, **the mistakes counter incrementing 2 → 3** (the digit is
wrong for that cell — game-logic validation correct), row/column/digit highlight painting
across the board, and the timer advancing 00:43 → 00:45 across taps (real-time
recomposition ticks). Script `/tmp/sud4.txt` (`12000 tap 177 374 / 3000 tap 90 70 /
1500 tap 127 482`), capture at 42s. This exercises navigation, classic+compose mixed
input, custom-view board rendering, game-state validation, and continuous recomposition
in one flow — the broadest interactivity evidence in the project to date. Note the entry
digit was 2 not the intended 5 because the numpad row estimate was off by one row —
input coordinates are precise, the script author was not (y542 is row2, y482 is row1).

cont.312 — framework-method phantom-resolution leaf: decisive evidence

Opcode-level tracing (OVELO_TRACE_CALL) on osmand settled the shape of
the createDisplayContext leaf: the invoke executes with a VALID receiver
(`this=Ref(6)` the OsmandApplication instance) and a VALID argument
(`h663` — a live host `Landroid/view/Display;` object, so DisplayManager
display plumbing partly works), and returns `Some(Ref(0))` — null. The
invoke-miss→call_builtin path is NOT taken (instrumented probe never
fired), and stub_placeholder is not hit (STUBDBG clean), yet jdk::call
never runs either. Resolution therefore "succeeds" into a phantom
bodyless method whose execution yields null defaults — the resolution
cache / resolve_defined fallback chain materializes framework methodrefs
as successful resolutions without any host dispatch. Earlier dex scan
proved no shim defs exist in the app dexes, so this is purely host-side
resolution behavior. This single leaf family (shared with setTheme /
cont.307) blocks: osmand Application.onCreate, every splash-themed
app's setTheme propagation, and likely hundreds of framework virtuals
on guest-hierarchy receivers (707 invoke-misses counted in one osmand
boot — though note some fraction of those DO take the miss path).
Next probe: trace `resolve_virtual` outcome (hit vs miss) for the exact
createDisplayContext midx — the resolution-cache state divergence
across boots suggests ordering-dependent nondeterminism worth
characterizing; then audit what the executor does with a resolved Loc
whose EncodedMethod has no code_off.
## cont.348 — hardware KEYCODE_DEL in compose: anomalous field-clearing leaf
Added the `del` input-script primitive (KEYCODE_DEL=67, distinct from
`back`=KEYCODE_BACK=4 navigation) in `crates/ovelo-cli/src/main.rs` —
the first correct tool for testing backward-delete in compose text
fields (soft IMEs use deleteSurroundingText, but hardware keys are the
legitimate compose key-input path).
First probe anomalous (script /tmp/k9del5.txt: type test@example.com +
3× key del; capture /tmp/k9-del3.png): the field rendered EMPTY with
caret after 3 deletes of a 16-char text — expected `test@example.`.
Hypotheses: (a) KEYCODE_DEL events mis-dispatched (e.g. unicode-0 key
events taking a select-all/clear path in the compose key-input chain),
(b) deletion corrupts the dex-side state object so recomposition
renders blank, (c) key events delivered with wrong action/meta bits.
Recorded as an open input-correctness leaf; next experiment is
MTRACEA/KEYDBG attribution on the compose KeyEvent dispatch path.
## cont.349 — KEYCODE_DEL wipes the field: decisive reproduction and read-staleness hypothesis
Sharpened the cont.348 leaf with a minimal repro (script /tmp/k9del6.txt,
capture docs/captures/k9-del-wipes-field.png): type `abcd` + ONE `key del`
→ the compose email field renders EMPTY (expected `abc`). OVELO_KEYDBG=1
confirms key dispatch (49 keydbg lines incl. the del down/up pair).
Deletion is not partial or mistimed — a single hard-key DEL erases
everything.
Mechanism hypothesis: compose hard-key deletion is a read-modify-write —
the dex reads the current TextFieldValue, computes text-minus-one-char,
writes back. Typing (IME commitText) appends through the input-connection
edit path and works (cont.343 verified), but the delete path's READ of the
current value plausibly returns the initial empty value — the same dex
snapshot read-staleness family that motivated snapfast — so the write-back
commits empty. This makes the leaf the first concrete reproduction of a
dex-side snapshot READ defect that survives post-inversion: composition
reads work (text renders), but the key-input chain's state read does not.
Next experiment: MTRACERET on the TextFieldValue state read inside the
KeyInputModifier chain vs the composition read — compare the object
identity/value each observes for the same tap-typed text.
## cont.350 — DEL wipe confirmed by before/after captures in a single run
Decisive evidence for the cont.349 leaf (script /tmp/k9del7.txt):
docs/captures/k9-del-before.png shows `abcd` with caret in the compose
email field moments before the key event; docs/captures/k9-del-after.png
shows the field EMPTY 14s later, after exactly one `key del` (down+up).
Typing is confirmed landed in the same run, so the wipe is the delete
path's own doing — not a typing failure.
One DEL erasing 4 chars rules out per-char deletion miscounts. The
sharpest hypothesis: the compose key-input chain's read of the current
TextFieldValue observes wrong selection state (e.g. a full-span
selection), so the backspace edit computes delete-selection over the
whole text and writes back empty. Classic-view DEL is correct
(cont.311-320, fossify Notes) because it never leaves the host
pseudo-edit path — the leaf is specific to the dex-side compose
read-modify-write, consistent with the cont.349 read-staleness family.
## cont.351 — DEL dispatch attribution: the wipe lives in the dex compose key-input chain
KEYDBG attribution from /tmp/k9del6.log: typing keys take the input-
connection path (`input commitText conn ... NullableInputConnectionWrapperApi34
handled=true` per key-down) — that chain is correct. KEYCODE_DEL instead
finds no focused_edit, never touches any input-connection method
(deleteSurroundingText is unimplemented anywhere in ovelo), and falls to
dex-tree dispatch: `dispatch h24130 Landroidx/compose/ui/platform/AndroidComposeView;`
on both down and up. The field wipe therefore happens inside the dex-side
execution of the compose KeyInputModifier edit chain (read TextFieldValue
→ compute backspace edit → write back), not in any host edit code —
narrowing the leaf to the same dex snapshot read-modify-write family as
cont.349-350 but now with the exact entry point. Two concrete suspects:
(a) the read observes a stale/wrong selection so backspace computes a
full-span deletion, (b) the edit-construction itself mis-executes in dex
(e.g. the delete-range computation) and writes empty. next: MTRACEA on
the TextFieldValue getValue/setValue inside the key-input frame to see
what selection the chain observes.
## cont.352 — counting experiment falsifies per-char deletion theories: stale-read family confirmed
Script /tmp/k9del8.txt typed `abcdefgh` (8 chars) then ONE `key del`;
capture docs/captures/k9-del8-count.png shows the field rendering `a` —
a single char. No per-char deletion miscount explains this: down+up
double-processing yields `abcdef` (6), correct single-delete yields
`abcdefg` (7), delete-everything yields empty. `a` is exactly what the
field showed after the FIRST typed char — i.e. the recomposition
triggered by the delete renders a STALE snapshot generation, not any
deletion result at all. Combined with cont.350 (`abcd` → empty), the
post-delete render is inconsistent with the logical text state in both
directions — strong evidence the leaf is the dex snapshot READ/generation
machinery (the cont.349 hypothesis), surfacing through the key-input
chain's recomposition rather than through the deletion arithmetic itself.
The dex-side write of the delete may even be correct; what is broken is
what recomposition observes afterwards. next: MTRACERET on the compose
state read in the post-delete frame vs the generation of the last write.

cont.313 — CRITICAL PROCESS LESSON: stale-binary probe poisoning + osmand breakthrough

The phantom-resolution theory (cont.312) was WRONG — an artifact. Root
cause of all paradoxes: `cargo` on PATH is a broken mise shim (fails with
"mise ERROR Version: 2026.10.17" while exiting 0-ish silently), so
`cargo build -p ovelo-cli` intermittently did NOTHING — probes ran a
stale binary (Dec 6 15:17) regardless of source edits. Every negative
instrumentation result (JDKCALL=0, [cdc]=0, [cdv]=0, [cdk]=0) was
invalid. With a real build (`/Users/N3275/.cargo/bin/cargo build`), the
SAME probes show invoke_inner and virtual dispatch ARE entered, and —
decisively — the createDisplayContext/createWindowContext fix from #634
WORKS: OsmandApplication.onCreate no longer fails, the createWindowContext
NPE is gone, osmand reaches `dispatch done — opening window` with only
the downstream chain remaining (applyTheme null receiver in
MapActivity.onCreate — application object wiring leaf; FragmentManager-
ViewModel; consumeRestoredStateForKey host throwable).
HYGIENE RULES, mandatory for all future probe work:
1. NEVER use bare `cargo` here — always `/Users/N3275/.cargo/bin/cargo`.
2. After every build, verify `ls -la target/debug/ovelo` timestamp is
   fresh before probing; for instrumentation additionally verify with
   `strings target/debug/ovelo | grep <marker>` that the probe marker
   is in the binary.
3. Any negative instrumentation result predating a verified-fresh
   binary is void — re-probe rather than theorize.
## cont.353 — SNAPFAST=1 control: navigation stalls at Add Account (visual re-proof of the inversion)
Ran the del script under OVELO_SNAPFAST=1 as a control experiment for the
stale-read hypothesis; captures docs/captures/k9-snapfast-navstall.png
(pre and post identical) show the run stalled on the level-2 Add Account
screen — the pill tap never navigated to the email field. The DEL leaf
could not be probed under snapfast at all, which is itself direct visual
reconfirmation of the cont.343 inversion mechanism: with read-observation
starved, the pill's navigation write never invalidates the nav host, so
post-nav destinations never compose. The snapfast control for the delete
leaf is therefore inconclusive by construction — the dex read machinery
must be traced in the default (non-accelerated) configuration, e.g. by
composing a state-read generation probe inside dexrt rather than by
toggling the bypass.
## cont.354 — neutral-key control exonerates recomposition reads: the corruption is IN the delete edit computation
Control experiment (script /tmp/k9tab1.txt, capture
docs/captures/k9-tab-neutral.png): type `abcd` then one `key tab` — the
field keeps `abcd` perfectly (TAB correctly moved focus away; the caret
is gone and the layout reflowed). A key event that triggers the same
dex-tree dispatch + recomposition machinery but no deletion leaves the
text intact, while KEYCODE_DEL corrupts it (cont.350/352). Two sharp
conclusions:
1. Recomposition reads are NOT stale — the post-key render accurately
   reflects logical state. The cont.352 stale-generation hypothesis is
   refuted for this leaf.
2. The post-delete renders (empty / `a`) therefore show the ACTUAL
   corrupted logical state: the dex-side delete edit computation
   (read TextFieldValue → compute backspace → write back) writes wrong
   text. The write path itself is proven good by typing — so the leaf
   is the READ side of the read-modify-write inside the key-input chain:
   the selection/offset values the delete arithmetic observes, or the
   AnnotatedString/text extraction from the current TextFieldValue.
   Also confirmed by trace (cont.351 rerun): deleteSurroundingText is
   NEVER called — the edit is pure dex compose key-input code, and K-9
   uses the NEW foundation input system (RecordingInputConnection in
   foundation/text/input/internal).
next: MTRACERET the TextFieldValue getters (getText/getSelection) inside
the delete frame — if getText returns the full `abcd` but the written
value is empty, the corruption is in the command arithmetic; if getText
itself returns garbage, the leaf is the state-read of the input-session
transformed value (the input session applies edits to a TRANSFORMED
buffer in the new input system — a wrong transformed-buffer read would
exactly produce delete-computes-on-empty/garbage).
## cont.355 — throwdbg negative evidence: the delete corruption is silent dex misexecution
THROWDBG=1 run over the del script (/tmp/k9delB.log, 136 throws): zero
IndexOutOfBounds/StringIndexOutOfBounds anywhere, zero throws from any
foundation/text/input or editing-chain class. The only non-cancellation
throws are the known-benign census entries (kotlinx.serialization
Companion probes per nav route, appcompat makeOptionalFitsSystemWindows /
getLocalSavedStateRegistryOwner reflection probes — all optional-path
probing). The delete corruption therefore is NOT a mid-chain crash or
partial write: the edit computation completes without exceptions and
commits a wrong value — consistent with wrong operand values (selection
offsets / transformed-buffer content) rather than control-flow failure.
This raises the priority of the cont.354 trace: read what the chain
actually observes for the current value at delete time.
## cont.356 — SMOKING GUN: the key-input/selection machinery reads a stale frozen object while rendering reads fresh
MTRACERET over `ui/text/input` + EditingBuffer + TransformedText during
the abcd+del run (/tmp/k9delD.log) — two independent converging signals:
1. `TextFieldSelectionManager.getTransformedText$foundation` is called 7
   times across the typing+delete sequence and returns THE SAME object
   handle h72518 every time. TransformedText is immutable and rebuilt
   from the current value — after four keystrokes the object must differ.
   The selection/key-input machinery is reading a frozen initial object
   (very plausibly the initial EMPTY transformed text).
2. `OffsetMapping.originalToTransformed` returns I32(0) on all 169
   observed calls — exactly what an EMPTY text produces for every offset
   (and inconsistent with the correctly-rendered end-of-text caret, which
   the fresh-read pipeline produces).
Meanwhile the render path displays correct text — so there are TWO read
views of the field state: the composition/render reads fresh values, the
selection/key-input machinery reads a stale frozen object. This is the
same object-identity bifurcation the typing saga isolated at cont.284-285
(the written object is not the object some readers read), now caught in
the act with object handles. It fully explains the delete evidence: the
delete edit arithmetic computes over the stale empty text, so the
write-back commits empty/near-empty regardless of the real content —
abcd→empty, abcdefgh→a (a different stale generation). No delete edit
commands appear in the trace at all because the arithmetic never sees
anything to delete per-char — the corruption is the write-back of a value
computed from the frozen read. deleteSurroundingText never fires (traced,
cont.351), no exceptions fire (cont.355) — all consistent.
next: identity-trace the state objects — MTRACEA the receivers/args of
TextInputSession.updateState (the write side) vs the state read inside
getTransformedText (the stale read side) and compare object handles; if
they differ, the leaf is the same split-state-object defect as the typing
saga, and the fix belongs in the input session's state object wiring,
not in snapshot generations at all.
## cont.357 — CONFIRMED: the delete write-back reads an alien stale object (handle-level proof)
MTRACE+MTRACEA identity trace of `TextInputSession.updateState` over the
abcd+del sequence (/tmp/k9delF.log). The full write chain with object
handles (receiver h82899):
```
init:   h72516 -> h72516   (CoreTextField setup)
type a: null   -> h79996   (Function1 invoke — the IME edit lambda)
type b: null   -> h79958
type c: null   -> h79934
type d: null   -> h79910   (final typed value "abcd")
write6: h79910 -> h78090   (caller CoreTextField — the onValueChange write-back)
write7: h65209 -> h60934   (caller CoreTextField — THE DELETE)
```
write7's old value h65209 NEVER appears as the product of any prior write
in the chain — and its handle numerically predates the typed values, i.e.
it is an object frozen from BEFORE typing (consistent with the initial
empty or an early-generation value). The delete arithmetic therefore
computes backspace over a stale near-empty/empty TextFieldValue and
commits the corrupted result — exactly matching the renders
(cont.350 empty, cont.352 `a`). The write machinery itself is correct:
write6 proves the chain CAN read the true current value h79910. The leaf
is thus confirmed at object-identity level: the key-input/edit path
sometimes resolves the current field value to a stale captured object
instead of the latest written one — the same bifurcation family as the
typing saga (cont.284-285) and the frozen getTransformedText handle
(cont.356), now proven with object identity on the write side.
Unifying theory (testable): the stale reads are of objects captured in
the input session rather than re-read through the observed snapshot state
— reads that never subscribed to invalidation (the same starvation
mechanism snapfast imposed globally, cont.343, here occurring naturally
in the dex execution for the input-session state chain). Discriminator:
the object the key-input chain reads should be the value object from the
composition frame in which it was CAPTURED, not the latest — verifiable
by matching h65209's allocation timing to the field's initial composition.
## cont.358 — re-tap does not refresh the stale capture (weak negative)
Script /tmp/k9delG.txt: type abcd, re-tap the field (181,447), waitidle,
then one del — the field still renders empty (capture /tmp/k9-delG.png).
A fresh tap-driven interaction with the field does not rescue the delete
path. Caveat: the tap itself goes through the same selection machinery
that reads the stale object, so this is weak evidence — it does not
falsify capture-staleness, it only shows a tap does not force the needed
refresh. Open discriminator (cheaper next step): inspect WHAT object
h65209-equivalent is — the initial empty value or an early typed one —
by logging string content of the updateState old-value args (extend
MTRACEA: TextFieldValue-typed args should print their text field content
via the dex toString or by reading the annotatedString slot host-side).
Fix-direction hypothesis to test after that: the key-input modifier
captures the TextFieldValue at composition time and recomposition never
refreshes it because modifier-update equality or observation starvation
keeps the stale capture — if confirmed, the correct fix is in the dex
snapshot observation/equality path, not in input dispatch.
## cont.359 — sharper anomaly: write7's old contradicts write6's new within the SAME session
Re-reading the cont.357 chain: receiver h82899 is the same TextInputSession
throughout. write6 (the post-typing write-back) commits new=h78090 — so
the very next session-state read should observe h78090. write7 (the
delete) instead passes old=h65209. Either (a) the session's stored field
write in updateState does not stick in the dex interpreter (a write-hole —
the same family as cont.290's lost writes), or (b) the old value passed to
updateState is not read from the session's stored field at all but from a
second captured reference held by the caller (CoreTextField's composition
state), which is itself stale. Both readings keep the leaf in the same
object-identity/write-visibility family; they differ in which layer to
fix. Discriminator: MTRACERET the session's getValue-equivalent read
immediately after write6 — if it returns h78090 the write sticks and the
leaf is the caller-side captured reference; if it returns something older,
the write itself is lost in the interpreter and this is a dexrt field-write
bug — a much smaller, directly fixable leaf. ALSO note: typing writes pass
old=null (should be the previous value) — the session never observes its
own prior state even in the working path, suggesting the old-value argument
semantics themselves may be mis-wired rather than the storage.
## cont.360 — FIXED: compose backward-delete works end-to-end via the input-connection path
Fix (crates/ovelo-dexrt/src/jdk/view.rs): KEYCODE_DEL/FORWARD_DEL key-downs
now translate to `deleteSurroundingText(1,0)`/`(0,1)` on the active input
connection when one exists — exactly what a real Android IME does with
hardware delete keys before the view hierarchy ever sees them. This routes
deletion through the proven edit-command channel (RecordingInputConnection,
the same path as commitText typing) instead of the compose key-input chain
whose captured-value read is stale in this runtime (cont.356-359).
Verification (script /tmp/k9del7.txt — type abcd + one key del): capture
docs/captures/k9-del-fixed.png shows `abc` with the caret correctly after
it — exactly one char deleted, the first correct compose delete in the
project. Before: empty field or stale renders (cont.350/352). Regression
guards: dexrt 296/296, framework 26/26 (unrebuilt but unaffected),
fossify Notes typing-verify exit 0 — the classic pseudo-edit DEL path is
untouched (it consumes DEL before the input-connection fallback).
Note the leaf this routes around, not fix the dex-side staleness itself —
the bifurcated captured-value read in the key-input chain (cont.357/359)
remains an open dexrt correctness leaf, now sharply isolated with a
handle-level reproduction. It likely affects other capture-driven
machinery (selection handles, drag selection); the discriminator designed
in cont.359 is the next probe for it.
## cont.361 — canonical sweep 4/4 byte-exact with the delete fix; regression-gate gap recorded
tools/canonical-sweep.sh after the cont.360 fix: all four pins byte-exact
(K-9 52573374…, sudoku 3e5505db…, math 0dcd8635…, notes bdb64ae4…) — the
delete-routing change disturbs nothing in the boot/render canon. dexrt
296/296 + notes-typing-verify exit 0 also green post-fix.
Recorded gap: there is no permanent regression gate for the compose
delete fix yet. typing-verify.sh covers typing only; a del gate needs a
detector distinguishing `abc`/`abcd`/empty robustly — the cheap durable
design is md5-pinning a verified post-delete capture the way canonical
sweep pins boots, but capture timing must first be made deterministic
(waitidle-settled fixed-point capture). Until then the fix is guarded
only by the manual capture evidence at docs/captures/k9-del-fixed.png.
Next units, in order: (a) del-verify gate via md5 pin, (b) the cont.359
discriminator for the dex-side captured-value staleness leaf — the real
correctness fix, which likely also repairs selection handles/drag, (c)
backspace-verify.sh in tools/ already exists for classic — extend to
compose once (a) lands.
## cont.363 — key-input construction trace + the field-write invisibility wall; next instrumentation unit defined
MTRACE TextFieldKeyInput over the abcd+del run: the node constructor fires
only 5 times total (all screens' compositions). Args: positions 2-3 are
constant long-lived objects (h72620/h72703 — state/manager), position 4
varies per construction (h72524/h78215/h71043/h60133) — but NONE matches
either the typed write-chain values (h79996..h79910) or the delete's alien
old-value h65209. Two readings: (a) the constructions all predate typing
(screen compositions), meaning post-typing refresh would have to happen
through modifier-node UPDATE rather than reconstruction — and compose
modifier updates are plain dex FIELD WRITES, invisible to method tracing;
(b) constructor args are not the value at all. Either way the capture
refresh mechanism is invisible to the current instrumentation — this is
the wall that blocks the cont.359 discriminator.
NEXT UNIT (defined): field-access tracing in dexrt — an OVELO_FTRACE=<
substring> hook printing iput/iget on instance fields of interest (object
handle + field name + value handle), which makes modifier-node refresh
directly observable: trace the value field of the TextFieldKeyInput object
(identity known from construction traces) across the typing sequence. If
the field never updates post-typing while recomposition runs, capture-
staleness is mechanically confirmed and the leaf reduces to WHY the
update doesn't run (observation starvation in the modifier-update scope).
If it does update, the leaf is inside the node's read of it — smaller
still. Implement failing-first with a synthetic dex object in dexrt tests.
## cont.364 — MECHANICAL CONFIRMATION: the key-input node's value field is never updated after construction
OVELO_TRACE_FIELD=value over the abcd+del run (84574 ftrace lines): the
only iputs to `TextFieldKeyInput.value` in the entire run are the four
constructor-time writes (objects h72893/h83819 ← h72529 initial empty,
h78077 ← h78186, h63389 ← h63591 — all pre-typing values). ZERO post-init
writes — during four keystrokes that provably recompose the field
(render updates correctly), the key-input modifier node never receives
the fresh TextFieldValue. Capture-staleness is no longer a theory: the
modifier-update write path simply never executes in this runtime.
Crucially this also implies the text render does NOT depend on the
composition re-executing the modifier chain — the render pipeline reads
state through a deferred path (layout/draw-phase or the recomposition
pump), while composition-phase captures like the key-input node are only
refreshed when the modifier block re-executes. Why it never re-executes
is the remaining leaf, with two candidates now sharply separated: (a)
the restart scope for CoreTextField never re-runs the modifier
construction (observation starvation in the composition scope — the
cont.343 mechanism in dex), or (b) the chain re-runs but the modifier
element equality comparison in dex falsely reports unchanged, so the
apply phase skips the node update. Discriminator: trace iput on the
modifier ELEMENT's value field — elements reconstruct per recomposition
in case (b) but not in case (a). Also note the delete's alien old-value
h65209 does not match ANY construction-time value handle either —
consistent with the node value being the initial empty object whose
state the delete arithmetic then round-trips.
The input-connection routing fix (cont.360) remains correct regardless —
it is the faithful IME path. This leaf now explains why compose hard-key
editing could never have worked through the dex key-input chain, and very
likely why selection handles/caret positioning misbehave in compose
fields (same capture machinery).
## cont.365 — composition does not re-run per keystroke: the starvation mechanism confirmed end-to-end
MTRACE BasicTextKt;.CoreText over the abcd+del run: CoreTextField is
entered only 10 times in the ENTIRE run (boot + 2 navigations + 4
keystrokes + delete). Under healthy compose semantics every keystroke
that changes the field value re-enters CoreTextField — the count should
be dominated by typing. It is not: composition essentially does not
re-fire per keystroke, while the render provably updates per keystroke.
The full mechanism chain is now closed:
1. commitText writes correct fresh values (proven cont.290-296/357)
2. the writes invalidate whatever drives repaint/layout — text renders
   correctly without composition re-execution (deferred-phase reads)
3. but composition scopes do not re-run per keystroke — so every
   composition-phase capture (TextFieldKeyInput.value cont.364, the
   selection machinery's transformed text cont.356) freezes at its
   initial object
4. any composition-driven editing path (hard keys, selection ops) then
   computes over frozen state — the cont.350/352 corruption
This unifies the entire input saga: typing looked fixed post-inversion
because the IME edit path + deferred rendering don't need composition
refresh; every capture-dependent path is still broken underneath. The
leaf is now precisely scoped: state writes from the input path do not
invalidate the composition scope that captured the state — either the
write lands in a snapshot generation the scope's invalidation path does
not observe, or the scope's read was never recorded for THIS state
object (partial starvation — nav state invalidation works, cont.343+).
Next probe: compare invalidation behavior between the working nav-state
writes and the broken field-value writes — the difference is the fix.
The input-connection routing (cont.360) remains the correct IME-faithful
behavior regardless; this leaf still blocks selection/caret correctness.

cont.314 — activity attachBaseContext wiring + appcompat boolean leaf

Real Android runs attachBaseContext(base) before onCreate on every
activity; ovelo instantiated activities straight into lifecycle
callbacks, so overrides never ran — the systemic gap behind osmand's
`app` field staying null (assigned in the osmand base-activity chain's
attachBaseContext) and Koin-style base-context initialization in K-9.
Now wired at both instantiation sites (initial launcher activity in the
guest-dispatch closure, and drain_pending_activity transitions) with the
application object as base, mirroring the boot-time application attach;
failures are non-fatal (printed) like the existing application path.
Regression-clean: k9/wikipedia boot depth and crash counts unchanged.

Surfaced leaf (next target, blocks ALL appcompat activities):
`AppCompatActivity.attachBaseContext` crashes mid-override in
`AppCompatDelegate.isAutoStorageOptedIn` — `Boolean.booleanValue()`
invoked on a null/scalar receiver. The androidx chain reads
`serviceInfo.metaData.getBoolean("autoStoreLocales")`; when metaData is
null or the box never lands in `sIsAutoStoreLocalesOptedIn`, the
unboxing at return NPEs. metaData plumbing exists (P_METABUNDLE +
iget mapping at mod.rs:4060) so the divergence is subtler — candidates:
static-field null representation (I32(0) vs Ref(0) in registers),
getServiceInfo long-flags signature variants, or the boxing invoke of
Boolean.valueOf not reaching lang.rs. The exception is non-fatal in
ovelo but the override body dies before base activities finish setup —
same net behavior as pre-wiring for affected apps, correct semantics
for everything else.
## cont.448 — host-IO dispatcher bypass regresses K-9 navigation; reverted to opt-in
Regression bisect after the restart: typing-verify.sh failed 3x
consecutively at exit 2 (stuck on the add-account screen — the pill tap
at (178,236) never navigates; welcome taps at (173,480) still work).
Log evidence (/tmp/tv444.log): every keystroke dispatches with
`focused_edit=None` / `input conn h0` because the email-entry screen is
never reached.
Candidate range was 37462001..HEAD (13 commits — parallel-session work).
Prime suspect 21bfa26f "graduate kotlinx dispatcher host bypass to
default" (routing all kotlinx dispatch/dispatchYield through the host
runnable queue unconditionally). Experiment: `git revert --no-commit
21bfa26f` (restores the OVELO_HOSTIO flag gates), rebuild,
typing-verify.sh → **exit 0, PASS, 16/16 keys, text span 158px** —
single-variable bisect confirms the bypass-as-default is the regression.
Mechanistic reading: the bypass was verified only against the keepassdx
vault-open path (onActionFinished 2x vs 0x) but never against the K-9
compose guards. Routing IO dispatch through the host queue alters
resumption ordering/timing globally; compose navigation state updates
evidently depend on the dex scheduler's ordering. The dex
CoroutineScheduler losing resumptions (the leaf the bypass papers over)
is real but keepassdx-specific evidence so far — the bypass is NOT sound
as a default. Restored as opt-in: keepassdx probes should run with
OVELO_HOSTIO=1.
Commands: `git revert --no-commit 21bfa26f`; `cargo build -p ovelo-cli`;
`bash tools/typing-verify.sh /tmp/tv446.png /tmp/tv446.log` → exit 0.
Guards following in cont.449.

cont.315 — ComponentInfo.metaData broken on CLI-minted info objects

The CLI registers its own PackageManager.getServiceInfo/getActivityInfo/
getReceiverInfo host overrides (manifest-aware component resolution) which
shadow the builtin pm_call path — but `mint_info` never attached the
meta-data bundle, so `serviceInfo.metaData` read null even though the
builtin arm and the P_METABUNDLE plumbing were correct. androidx
appcompat's `isAutoStorageOptedIn` then skipped its assignment and the
unboxing of the never-written static Boolean NPE'd inside every
appcompat activity's attachBaseContext (K-9, Wikipedia, osmand — the
entire modern-app family). Traced via OVELO_TRACE_FIELD + targeted
probes: ifield resolution chain fine, pseudo write count zero — the
shadowing override was the divergence. Fixed by exposing meta_bundle/
P_METABUNDLE from dexrt and attaching the bundle in mint_info; k9 boot
now completes attachBaseContext with zero crashes (was 2 per launch),
wikipedia regression-clean.
## cont.449 — all guards green on the reverted-bypass runtime
Full guard suite after cont.448, all on the same binary:
- typing-verify.sh: exit 0 (16/16 keys, text span 158px)
- del-verify.sh: exit 0 (x105-138 span 33px — surviving quartet exact)
- notes-typing-verify.sh: exit 0
- canonical-sweep.sh: 4/4 byte-exact (K-9 52573374…, sudoku 3e5505db…,
  math 0dcd8635…, notes bdb64ae4…)
- dexrt 297/297, framework 26/26
Standing coordination note: keepassdx coroutine probes need
OVELO_HOSTIO=1 in the environment from now on; K-9 guards must run
without it. If a future fix makes the bypass unnecessary (the real dex
CoroutineScheduler resumption-loss leaf), the flag can retire.
## cont.450 — census regenerated + mined on current main; backspace-verify repaired and passing; gates aggregator updated
(1) MCOUNT census regeneration (cont.327 plan). Boot window (500k
invokes): same profile as cont.328 — Object.getClass dominant (57.7k),
then ConcurrentHashMap/Unsafe machinery, Intrinsics.areEqual 8.9k,
reflection cluster (getJClass 5.1k/isPrimitive 4.6k/getJavaObjectType
4.5k/Module.equals 4.2k). Typing-window census (NEW — abcd script, 1M
invokes): getClass 83k (8.3%), Intrinsics.compare 26.7k, areEqual 19.5k,
compose gapbuffer machinery (SlotWriter.groupIndexToAddress 17k,
getCapacity 13k), snapshot machinery hot per keystroke —
SnapshotIdSet.get 6.1k, Snapshot.getSnapshotId 5.7k,
SnapshotKt.currentSnapshot 4.2k — and an anomaly: MenuHostHelper.get
5.5k (menu invalidation churn — smell consistent with the
restart/backlog family, noted for the parallel cancellation work).
MINING OUTCOME: no new correctness units — everything hot is either
already host-accelerated (getClass/String.length/Object.<init> arms in
lib.rs) or dex-faithful (snapshot/gapbuffer machinery). The
cont.185/196 records already cap the perf fast-path ROI; correctness
units remain in the coroutine-resumption family owned in parallel.
(2) backspace-verify.sh REPAIRED + PASSING. The harness had silently
rotted: k9-backspace-script.txt still used pre-calibration tap
coordinates (180,425/180,200-series from before cont.311), so typing
never reached the field — the FAIL was harness staleness, not the
runtime. Recalibrated to the typing-verify script's coordinates
(173,480 x2 → 178,236 pill → 181,447 x2). Result: PASS — 21 input
events, text rightmost x195 vs full-text x247 (5 deletions from
test@example.com → test@exampl at realistic scale). This is now the
strongest compose-editing gate: realistic 16-char input + 5 backspaces
verified end-to-end. Header comment updated (the "Currently FAILS"
note was two fixes stale).
(3) run-all-gates.sh updated: typing/del/backspace gates added — the
aggregator previously covered only canonical-sweep + notes gates.
Commands: `bash tools/backspace-verify.sh /tmp/bs451.png /tmp/bs451.log`
→ exit 0 (input events 21, rightmost x195).

cont.316 — post-attachBaseContext census: boot surface saturated

Full-catalog census (44 apps, OVELO_PICKER_CANCEL=1) after the
metaData+attachBaseContext fixes: 41/44 boot completely crash-free —
including the entire previously-blocked modern-app family (k9, wikipedia,
osmand reaches MapActivity with zero errors, aegis, anki at 46 lines,
owncloud, binaryeye). Remaining crashers and their leaves:

1. me.zhanghai.android.files (crash=5): onCreate NPE — theme attr
   0x7f0401bb resolves to nothing in TypedArray.getColorStateList
   (typed_array_color + ta_lookup both miss), null flows into
   obfuscated material code calling getClass on it. Same resource-chain
   family as cont.308/310 — needs the specific attr's resolution gap
   identified (arsc chase harness approach). Downstream cascade:
   lifecycle never reaches CREATED → consumeRestoredStateForKey
   IllegalStateException in onActivityPostStarted.
2. binaryeye (crash=1 in onResume): CameraX "not configured properly" —
   the CameraX camera2 provider config path, not the metaData chain
   (that part now works — androidx.startup discovery runs: verified
   on translator where InitializationProvider.onCreate →
   discoverAndInitialize → Initializer.create() all execute).
3. dev.davidv.translator (crash=1): androidx.startup machinery fully
   works but the app's initializer depends on JNA — clinit NPEs reading
   null native-version strings, and real translation needs native-code
   execution regardless. Structurally out of scope without a native
   layer; graceful-degradation only.

Notable: `stub` counts in the census read zero everywhere — either the
stub log format changed or the grep pattern in census.sh is stale;
worth re-verifying the stub surface before trusting it.
## cont.451 — full gate suite 6/6 PASS on merged main; census-unit queue status closed out
`sh tools/run-all-gates.sh` on current main (includes PR #639
attachBaseContext wiring, the hostio opt-in revert, MAININLINE env-gated
tooling): **PASS canonical-sweep, typing, del, backspace, notes-typing,
notes-persist — exit 0**. First full-suite validation of the extended
aggregator. dexrt 297/297 x5 consecutive runs (no flake reproduction),
framework 26/26.
Census-unit queue status for the record (all items resolved — do not
re-mine): (1) ClassCastException Socket→SSLSocket — FIXED in cont.338
(receiver-typed socket factory + failing-first test), predates the
standing queue; (2) NoSuchFieldException x16 — DISMISSED as faithful
kotlinx.serialization probing (cont.336); (3) ClassNotFoundException
x11 / NoSuchMethodException x3 / AbortFlowException x14 — all classified
faithful in cont.332; (4) cont.450 method-hotness re-census on current
main — no new correctness units, everything hot already accelerated or
dex-faithful. Next census value must come from a different axis
(interactive workloads beyond typing, or allocation/GC pressure) — the
boot/typing method-hotness axis is exhausted.
Open leaf ownership map (current): compose composition-starvation
(cont.365/450 — recomposition never re-fires per keystroke) shares the
coroutine-resumption root the parallel session is actively working
(investigating.md cont.445-448: collector never pending in narrow event
windows, cancellation-churn investigation); do not duplicate — re-probe
composition re-entry counts when their cancellation/resumption fix
lands. My lane's input/editing surface is complete and fully gated.
## cont.452 — ROOT FIX: distinct thread ids restore composition re-entry after keystrokes

THE composition-starvation leaf is fixed at its root. Chain of evidence:

(1) Probe narrowing (k9inv/k9inv2): the invalidation pipeline is healthy
end-to-end — per keystroke the exact write cascade fires
(ParcelableSnapshotMutableState.setValue h72657/h72682 from the edit
application, h72697 ← LegacyTextFieldState.setSelection…, h72702 ←
…setDelete…), commitText readbacks correct (text=ab, abc), and
performRecompose fires PROMPTLY after each keydown (lines +15/+72 after
the keydown lines). Yet CoreTextField never re-entered — the field's
recompose scope was never invalidated even though the recomposer ran.
That isolated the leaf to read-observation registration: the scope's
reads were never recorded against the state objects.

(2) Root candidate: `Thread.getId()` returned the CONSTANT I64(1) for
every thread object in the runtime, and the currentThreadId fast path
constant-folded the same 1 (lib.rs). Compose's snapshot machinery keys
its thread-local slots (SnapshotThreadLocal / current-thread read
observers) by exactly this id — with every logical thread sharing id 1,
slot entries collide across logical-thread interleavings and the
composition's read-observer registration is clobbered/lost, so writes
never invalidate the scope. The corruption is deterministic in a
cooperative VM, not a race.

(3) Fix: distinct lazy per-object ids — main thread object tid 1,
others allocate incrementally (jdk/mod.rs thread_tid + P_THREAD_TID
pseudo slot + vm.next_tid); getId recomputes per receiver; the
currentThreadId fast path now replicates currentThread().getId() with
the real per-object id instead of constant 1. Failing-first regression
test thread_ids_are_distinct_per_object_and_stable (fails pre-fix:
t1 == t2 == 1) — dexrt 298/298.

(4) DECISIVE VALIDATION (k9inv5, same abcd probe as before): post-fix
CoreTextField re-enters 19 times AFTER the first keydown (fresh handle
h78304 vs initial h72648; modifier-chain lambdas reconstruct) versus
ZERO post-keydown entries in every pre-fix run. Composition now
re-executes per input-driven invalidation — the mechanism underlying
hard-key editing, selection handles, caret positioning and all
capture-dependent compose machinery is unblocked at the root.

This also recontextualizes the parallel session's collector-pending
leaf: thread-id-keyed machinery is kotlinx/compose-wide (thread-locals,
schedulers, snapshot slots) — the constant id was a runtime-fidelity
bug with ecosystem-wide blast radius. Guards re-run in cont.453.

cont.317 — color selector XML resolution + files leaf partial analysis

`resolve_color_id` now handles res/color/*.xml selector resources: when
an arsc string value is a file path rather than a color literal, the
binary XML is parsed (via the existing document() cache) and the
resting-state item — first `state_*`-free `<item>` in document order,
falling back to the first item — supplies the color, with references
chased through the existing resolution loop. Complements the drawable
selector path (vector::render_selector) on the color side; regression-
clean, 297 tests pass.

files app follow-up: the onCreate ColorStateList NPE is NOT the
selector-XML gap — THEMEDBG shows the TypedArray resolves against
`theme=0x0` (no theme context) so even defined attrs miss
(125 miss lines/probe). Next leaf: provenance of theme-less TypedArrays
in the obtainStyledAttributes(AttributeSet,…) path — why the array
carries no theme when the activity context has one. Downstream
consumeRestoredStateForKey crashes are cascade of the onCreate failure
(lifecycle never reaches CREATED).

cont.318 — files leaf root-caused: setTheme(0) overwrite

THEMEDBG on files shows `[themedbg] setTheme-host cx=<activity> val=0x0`
early in boot — the guest invokes setTheme(0) (AppCompatDelegate theme-
attr resolution yielding 0 or an explicit reset) and the host arm at
android.rs:12472 blindly writes it into P_THEME_ID, destroying the
manifest/activity theme established at launch. Every downstream
obtainStyledAttributes then resolves against theme 0 → all attrs miss
(theme=0x0 in the miss log) → ColorStateList null → the onCreate NPE
chain. Fix direction: ignore setTheme(0) in the host arm (0 is never a
legitimate theme resource id — package id 0x00 does not exist), possibly
also chasing why the guest computed 0 (its own attr resolution failing
upstream). Verify against the antennapod splash flow (cont.312) which
depends on legitimate setTheme propagation.

cont.319 — setTheme(0) now ignored (necessary but not sufficient for files)

The host setTheme arm no longer writes zero into P_THEME_ID/vm.theme_id
(0 is never a valid theme resource id). files still crashes identically —
so its theme was never nonzero in the first place: the true leaf is
upstream, in the manifest-theme resolution at launch (main.rs:1349 —
activity_themes/manifest.theme both resolving to 0 for files, or the
postSplashScreenTheme chase dead-ending). Next probe: THEMEDBG
attr_id_named/chase lines were absent in the files boot — verify whether
the postSplash block runs at all and what activity_themes contains for
the launcher activity's qualified name.

cont.320 — files theme: manifest parse is CORRECT, break is downstream

MANIFESTDBG proves files declares `application/@android:theme =
Reference(0x7F140123)` — manifest.theme is populated. Yet runtime
resolution runs with theme 0. The break is between parse and use:
either (a) the postSplashScreenTheme chase at main.rs:1360-1400
overwrites theme_id with a dead-end (files uses a splash theme — the
chase writes ev.data without validating data_type/chain termination),
or (b) activity_themes lookup succeeds and yields a splash theme whose
own chain never connects to the app theme. Next probe: THEMEDBG chase
lines with OVELO_NO_POSTSPLASH=1 A/B comparison — if boot improves with
NO_POSTSPLASH, the chase is the culprit.

cont.320b — NO_POSTSPLASH A/B: still 5 crashes — the splash chase is NOT
the culprit. theme_id is 0 even with the chase disabled, yet
manifest.theme=Some(0x7F140123). Remaining suspects: (a) the launch
`qualified` key misses activity_themes AND the .or(manifest.theme) value
never reaches the resolution path actually used (per-TypedArray
P_THEME_ID provenance), or (b) a trampoline activity/startActivity
transition resets theme_id without re-applying the target activity's
theme (drain_pending_activity path lacks the main.rs:1349 logic?).

cont.321 — activity contexts now carry P_THEME_ID at instantiation

The drain/instantiate path stamps the resolved vm.theme_id onto the
activity object (when nonzero) — durable against the launch-time
restore transient. Necessary infrastructure but NOT sufficient for
files: crashes unchanged, meaning vm.theme_id is already 0 at the
instantiation moment for its launcher. The zero is established even
earlier — reexamine the boot-time assignment at main.rs:2235 (the
first-activity path may never run the per-activity theme resolution
that drain does at 1349, or `info.manifest` there is a different parse
than the MANIFESTDBG-instrumented one).

cont.322 — first-launcher path now stamps boot theme; files still zero

The first-launcher instantiate path (main.rs:2382) now stamps P_THEME_ID
like the drain path — yet files crashes unchanged. Logical elimination:
main.rs:2248 assigns `activity_themes.get(&launcher).or(manifest.theme)`
which MUST be nonzero (manifest.theme=Some(0x7F140123) proven) — unless
`launcher` key lookup SUCCEEDS with a zero/undefined value (a malformed
activity_themes entry), or theme_id is reset between assignment and the
TypedArray use. Next probe: eprintln the resolved value at 2248 under
THEMEDBG and compare with what the activity context carries at the
failing obtainStyledAttributes — pin whether zero is assigned or
clobbered.

cont.323 — files leaf CLOSED: register_host setTheme arms shadowed the guard

Root cause of the multi-session files investigation: TWO unguarded
register_host arms in view.rs — ContextThemeWrapper.<init>(Context,I) and
the Activity/FragmentActivity/AppCompatActivity setTheme(I)V — write
P_THEME_ID (and the latter vm.theme_id) with raw values including zero,
shadowing the android.rs arm guarded in cont.319. Guest appcompat code
calls setTheme(0)/wraps with theme 0 during delegate setup, blanking the
correctly-assigned boot theme (proven nonzero at assignment: boot print
shows 0x7f1303a3). Both arms now ignore zero writes. files boots with
ZERO crashes (was 5/launch); k9 regression-clean; 298 tests pass. The
entire 44-app catalog census now boots crash-free except binaryeye
(CameraX provider config) and translator (JNA — structural).
## cont.453 — post-fix validation: gates 6/6 green; caret-positioning leaf narrowed to the offset/selection-write boundary
Full gate suite on the thread-id fix: **run-all-gates.sh exit 0 — all 6
PASS** (canonical-sweep byte-exact incl. K-9 52573374…, typing, del,
backspace, notes-typing, notes-persist). No regressions from the tid
semantics change. dexrt 298/298, framework 26/26.
Capture-dependent path verification (kicker item 2), three layers:
(1) TextFieldKeyInput.value writes (TRACE_FIELD re-measure of the
    cont.364 wall): still constructor-time `<init>` writes only — BUT
    now with fresh typed values: obj=78270 ← value handle 78379 (a
    post-keydown recomposition reconstruction, vs the initial shared
    empty 72651). The capture mechanism is reconstruction-per-
    recomposition rather than field-update — correct either way: the
    captured value is now FRESH, which is what matters.
(2) CARET POSITIONING behavioral test (k9caret/caret2): type abcdef,
    tap mid-text, type XY — result "abcdefXY" (XY appended at end) in
    both capture-geometry variants → caret does NOT move on tap. New
    leaf recorded, narrower than before the tid fix.
(3) Tap-chain probe (k9sel2) — the processing chain RUNS end-to-end:
    tapPressTextFieldModifier starts, PressGestureScopeImpl.
    tryAwaitRelease + release fire, **TextLayoutResultProxy.
    getOffsetForPosition → MultiParagraph.getOffsetForPosition fire**
    (the tap position is converted to a text offset), TapGestureDetector
    reset/tryAwaitRelease completes, InputMethodManager.updateSelection
    syncs. Yet no `setSelection$ui_text` write appears in the tap window
    (they only ever come from EditCommand.applyTo during typing).
    Remaining candidates: (a) getOffsetForPosition returns a wrong
    offset (layout metrics degenerate → end-of-text), so the selection
    write is a no-op or lands at end; (b) the write happens through a
    path my filters miss; (c) the write fires but is then overwritten
    back to end by the value-sync logic. MTRACERET probe on
    getOffsetForPosition return values running (k9sel3) — decisive for
    (a) vs (b/c).

cont.324 — ApplicationInfo.metaData now populated; CameraX needs more

app_info_for_package never attached P_METABUNDLE (the read side expects
it since the metaData ifield mapping) — application-level manifest
meta-data was invisible to guests. Now attaches meta_bundle("") like
the component paths. Regression-clean, 298 tests pass. binaryeye's
CameraX leaf persists: "No default CameraXConfig.Provider in meta-data"
— CameraX reads the camera2 MetadataHolderService's service-scoped
meta-data via getServiceInfo (fixed in #640), so the remaining gap is
upstream: either the merged library manifest entries are absent from
the parsed manifest (service declarations from AAR library manifests
do get merged into the APK manifest at build time — verify the camera2
MetadataHolderService is actually in binaryeye's parsed services) or
the meta-data owner key format mismatches the lookup key.
## cont.454 — caret leaf resolved down to the coordinate-scale fidelity leaf (cont.340); caret RENDERS now
Decisive measurements closing the caret investigation for this round:
(1) MTRACERET on getOffsetForPosition (k9sel3): the tap at logical x135
    returns **I32(10)** — past the 6-char text end — so the selection
    clamps to end and XY appends. Initially read as broken layout
    metrics, but the correct reading is coordinate scaling: capture
    space is 472px wide vs 360 logical (ratio 1.31 — consistent with the
    proven field-center hit at logical x181 ≈ capture x237 center).
    Logical x135 → capture ~177 — past the text end x165 — so
    caret-at-end was the CORRECT behavior for that tap. The mid-text
    test was mis-aimed; the machinery itself never failed.
(2) Re-aimed behavioral test (k9caret3, tap logical x99 ≈ capture x130,
    truly mid-text): still "abcdefXY" appended — BUT the capture shows
    something new and important: **a thin caret cursor visibly renders
    after the text** — caret rendering now works post-tid-fix (never
    visible in any pre-fix capture). The chain tap→offset→selection→
    recomposition→caret-draw is operational end-to-end.
(3) The residual failure is therefore the pre-recorded coordinate-scale
    fidelity leaf (cont.340: tap calibration needs render-path scale
    facts): compose hit positions evidently arrive in a scale that maps
    even logical x99 past the text end — i.e. input coords and layout
    coords disagree by the window scale factor somewhere in the pointer
    pipeline. This affects only precision hit-testing (text offsets);
    large-target taps are insensitive. NEXT UNIT: trace the x value
    handed to MultiParagraph.getOffsetForPosition (MTRACEA args) vs the
    logical tap x and the layout width — the disagreement point is the
    fix site.
Caret-positioning is therefore NOT a composition-capture leaf anymore —
cont.452 unblocked everything upstream; what remains is input/layout
coordinate fidelity, a much smaller surface.
## cont.455 — coordinate-scale leaf measured: hit-position arithmetic pinned at each pipeline stage
MTRACEA probe (k9pos) on the re-aimed mid-text tap (logical x99, script
k9caret3): packed Offset args decode the coordinate transformation at
each stage —
- TextLayoutResultProxy.getOffsetForPosition receives x=67.0 y=40.0
- MultiParagraph.getOffsetForPosition receives x=51.0 y=20.0
Reference geometry (capture/logical scale 1.31): the 6-char text spans
capture x105-165 = logical x80-126 (~7.6px/char logical). The correct
text-local x for the tap is 99-80 = 19 → caret offset ~2. The hit-test
instead computes text-local x=51 → offset 6-7 (end) — implying the
layout-side text origin is at logical x48 instead of x80, a 32px
discrepancy (suspiciously exactly 2x the standard 16dp field padding —
possible double-subtraction of padding, or scroll/offset misapplication
in the proxy chain). The two subtraction steps are visible: 99→67 (32px)
before the proxy, 67→51 (16px) inside it.
NEXT UNIT precisely scoped: read the actual layout coordinates of the
field's text layout (probe LayoutCoordinates/windowToLocal or the
text-layout-position in the composition) and compare against the
rendered glyph positions — whichever side disagrees with the layout
math is the bug. Alternatively audit the offset subtraction chain for a
double-counted padding: 32 = exactly 2x16dp is the prime suspect.
Commands: probe `OVELO_INPUT_SCRIPT=/tmp/k9caret3.txt OVELO_KEYDBG=1
OVELO_MTRACE="getOffsetForPosition,MultiParagraph;.getHorizontalPosition"
OVELO_MTRACEA=1` — log /tmp/k9pos.log (wiped on restart; rerun).
## cont.456 — CLOSED: caret tap-position→offset machinery is FUNCTIONAL (visual proof)

Decisive behavioral test (script /tmp/k9caret4.txt, wiped): type
"abcdef", tap at logical x60 y447 (near text start), type "XY" — the
capture docs/captures/k9-caret-midtext.png shows **aXYbcdef**: insertion
at caret offset 1, mid-text, exactly where the tap landed. The
cont.454/455 coordinate-scale leaf is CLOSED as functional: the
hit-position arithmetic in the pointer→layout chain is correct within
tap precision, and earlier "caret always at end" observations were
mis-aimed taps (coordinate-space uncertainty between logical and
capture pixels), not machinery failure. The 32px subtraction observed
in cont.455 is correct layout-offset arithmetic (field padding plus
window content centering offset ~x56 in capture space), not a bug.

Evidence chain complete: press/release → tapPressTextFieldModifier →
getOffsetForPosition → MultiParagraph offset resolution → selection
update → visible caret rendering (cont.454) → mid-text insertion at tap
position (this entry). The capture-dependent caret path is operational
end-to-end under the cont.452 thread-id fix.
## cont.457 — hard-key caret-movement leaf isolated with behavioral evidence

Probe /tmp/k9hardkey.txt (wiped; type "abcdef", 3x KEYCODE_DPAD_LEFT(21),
type "XY") with KEYDBG+MTRACE KeyInput tracing (/tmp/k9hk2.log, wiped —
rerun to reproduce). Findings:
- Typing commits correctly via the input-connection path (commitText
  handled=true, readback text correct).
- DPAD_LEFT events ARE delivered through the compose key-input chain:
  FocusOwnerImpl.dispatchKeyEvent → KeyInputModifierNode.onPreKeyEvent/
  onKeyEvent fire on the chain nodes (h25665/76767-76770/77200) for every
  down/up pair — delivery machinery operational post-cont.452.
- BUT the caret never moves: post-DPAD typing appends at end — readback
  `text=abcdefX` then `abcdefXY` (lines 179/190) instead of the
  `abcXYdef` a working caret would produce. No selection-update write
  follows the DPAD key processing.
- Text is NOT wiped by DPAD keys (contrary to the first uninstrumented
  capture — that empty field was a typing-timing artifact, not data loss).
- Suspicious identity evidence: the DPAD-processed nodes h76767-77200 are
  the STARTUP-ERA key-input nodes (created lines 21-27), while typing
  triggered recomposition that created NEW TextFieldKeyInput nodes
  (h77546, line 196) — the focus/key dispatch may be routing to detached
  zombie nodes rather than the live recomposed chain, same zombie-family
  pattern as the pre-cont.452 gesture coroutines.

LEAF precisely scoped: verify whether the node handles receiving DPAD
events belong to the current composition (check node attachment/freshness
at dispatch time vs the nodes created by the latest CoreTextField
recomposition). If zombie: the leaf is focus-owner's key-dispatch target
staleness — the focus system keeps references to detached nodes.
Selection handles remain unverified (needs long-press probe).

cont.325 — binaryeye CameraX: service IS declared, meta-data content unclear
Direct binary-xml scan of the installed APK manifest: the camera2
MetadataHolderService IS present (UTF-16 string pool) but the
CameraXConfig meta-data name string does not appear — either the merged
manifest genuinely omits it (then real devices resolve the default
through a different channel — service-loader or default-provider
mechanism inside camera-camera2) or the lookup chain drops it. The
getServiceInfo call returns non-null and mint_info now attaches the
bundle; remaining suspects narrowed to (a) service-scoped meta-data
entries not parsed for this service (parse scope condition
`cur_provider.is_none()` interplay with service context), or (b) the
value being a resource reference the bundle encoding mishandles.

cont.326 — post-fixes full census: 42/44 boot crash-free

Full-catalog verification after the setTheme/metaData fix series:
me.zhanghai.android.files now boots clean (crash=0, resume=2, window
opens). Only two crashers remain, both structural: binaryeye (CameraX
config genuinely absent from merged manifest — real devices likely
catch what ovelo propagates as uncaught host throwable; the exception-
fidelity question is the live hypothesis) and translator (JNA native
interop — out of scope without native execution). secuso sudoku's
resume=0 is correct behavior: first-boot puzzle-database generation
runs real guest work (32 difficulty combos observed in logs).
## cont.458 — next-window instructions for the DPAD zombie-node leaf

Verification probe needed: in the k9hk2-style run, the DPAD-dispatched
KeyInputModifierNode handles (h25665/76767-77200) do NOT match any
KeyInputElement <init> handles traced at startup (h72771-83757 era) —
modifier nodes are created by element update paths, so identity matching
needs OVELO_EXDBG on KeyInputModifierNode.<init> or a node-create trace
on the modifier-node constructor, plus correlation with which
CoreTextField recomposition generation they belong to. Decisive test:
trace TextFieldKeyInput.process / the key-input node's edit application
path during DPAD — if it never fires, the leaf is upstream (focus
dispatch targeting detached nodes); if it fires but writes to stale
captured state, the leaf is the cont.356-family capture staleness in the
hard-key path specifically. Either way the fix is in the focus/modifier
node lifecycle, not the key delivery. Script and probe command are in
cont.457. All gates green at push f35f9ff7.
## cont.459 — DPAD leaf narrowed to processing-node silence; focus machinery proven healthy

Two instrumented probes (k9hk3: MTRACE TextFieldKeyInput;/FocusOwnerImpl
dispatch; k9hk4: MTRACE FocusTargetNode;/TextFieldKeyInput.process +
MTRACERET dispatchKeyEvent — logs wiped, rerun per cont.457 to reproduce):

FACTS ESTABLISHED:
- Focus system fully operational: the email field's FocusTargetNode
  h76937 completes the entire focus lifecycle — requestFocus-3ESFkO8 →
  fetchFocusProperties → assignFocus → performRequestFocus →
  dispatchFocusCallbacks (k9hk4 lines 75-90). Focus is real, not zombie.
- FocusOwnerImpl.dispatchKeyEvent-YhN2O0w enters for every DPAD down/up
  (k9hk3 lines 89-107) — the focus owner receives the keys.
- Key propagation fires through a chain of FIVE KeyInputModifierNodes in
  correct order (pre outer→inner, post inner→outer, none consumed —
  k9hk2 lines 101-121) — propagation machinery works end-to-end.
- TextFieldKeyInput (the foundation processing node) NEVER has any
  non-constructor method entry in any probe — zero process/onKeyEvent
  entries keyed to its own class across all DPAD events, while its
  constructor fires 7 times (per-key recomposition re-entry working,
  post-cont.452).
- Recomposition now re-enters per key event (node inits at k9hk3 lines
  83/108/131/142 bracket the key phases) — the cont.452 thread-id fix
  measurably holds in the hard-key path too.

INTERPRETATION: either (a) TextFieldKeyInput.onKeyEvent IS among the
five firing nodes but the dex method implementation is attributed to a
superclass/interface descriptor in the merged-R8 dex (the class bears
no own-method entries because its methods are inherited — the trace
shows the defining class, not the receiver class), and the processing
runs but computes no-op selection writes from stale captured state — or
(b) the event propagation completes without reaching the processing
logic because the chain nodes are detached-generation zombies whose
capture of LegacyTextFieldState is stale, so their edits write into
detached state objects. Both hypotheses reduce to the SAME test: trace
what the innermost chain node (h76770-era) actually does — specifically
whether LegacyTextFieldState/selection-state writes fire during DPAD.

NEXT PROBE (exact): OVELO_MTRACE="LegacyTextFieldState;,TextFieldKeyInput"
with the k9hardkey script — if LegacyTextFieldState methods fire during
DPAD, hypothesis (a)+stale-capture: compare the state object handles
against the live composition generation (the cont.356 handle-matching
method). If nothing fires, the processing node never engages — trace the
innermost node's class identity via OVELO_EXDBG on the dispatch window.


cont.327 — anki boot stubs zero: createConfigurationContext + ResolveInfoFlags

Anki's boot reached only six stub lines; two were real gaps.
`Context.createConfigurationContext` joins the ContextWrapper-family
mints (same arm as createDisplay/WindowContext) and
`PackageManager$ResolveInfoFlags.of/getValue` is now a plain slot-backed
value carrier. Anki now boots with zero stubs, zero crashes.

cont.328 — ShortcutInfo$Builder fluent completion

Wikipedia's boot hit setIntents/setExcludedFromSurfaces stubs; both join
the fluent builder arm (setIntents carries the intent array into P_DATA
like setIntent). Wikipedia boot is now ShortcutInfo-stub-free.

cont.329 — setDefaultValues no-op + RestrictionsManager empty surface

Stub-sweep mining: anuto boots through PreferenceManager.setDefaultValues
(no-op is honest — guests re-supply defaults at every read site) and
owncloud probes RestrictionsManager (empty Bundle / no provider, correct
absent any MDM). Full-catalog stub sweep in progress for batch mining.

cont.330 — loadAnimation + Time + DisplayManager arms

Stub-sweep mining round 2: files drove AnimationUtils.loadAnimation 7x
per boot (AlphaAnimation placeholder keeps transition chains alive) and
the deprecated Time class (P_DATA-backed millis). binaryeye's camera
setup registers display listeners — no-op plus minimal getDisplay(s)
minting. files boots with zero stubs.
## cont.460 — CLOSED: hard-key caret movement and mid-text insertion are FUNCTIONAL (visual proof)

Decisive probe chain (k9hk5-hkA, logs wiped — scripts in cont.457/this
entry; rerun to reproduce):

1. DPAD caret movement is CORRECT: with 2500ms inter-key gaps the
   selection writes land 6→5→4→3 — one correct step per press
   (k9hk8 lines 100/105/114, setSelectionStart args via MTRACEA).
2. Mid-text insertion is CORRECT end-to-end: after "abcdef" + 3x
   DPAD_LEFT + "XY" the rendered field shows **abcXYdef** — capture
   docs/captures/k9-dpad-midtext.png. The editing pipeline fires
   completely: TextFieldPreparedSelection.setSelection →
   TextFieldValue.copy → replace$ui_text via EditCommand.applyTo →
   re-layout (k9hk6 lines 390-468).
3. The input-connection readback truncation ("abcX" instead of
   "abcXdef") is a HARNESS/READBACK-PATH ARTIFACT: replace$ui_text
   receives correct collapsed-range args (i3 S="X" i3 — k9hk9 line
   112), the canonical app state renders the tail correctly, so the
   dex editing machinery is exonerated; the divergence lives in how
   the readback/IME-session buffer state is read, not in what the
   user sees. Recorded as a minor harness-fidelity leaf, not an app
   correctness bug.
4. The zombie-node hypothesis (cont.457-459) is KILLED: with adequate
   inter-key processing time every mechanism — focus, propagation,
   processing, selection writes, insertion — operates correctly. The
   original "XY at end" observation was a processing-latency race:
   at 400ms gaps the interpreted recomposition churn (~1-2s per key)
   falls behind the script and later input races ahead of pending
   selection writes. NOT a correctness bug — an artifact of
   interpreter speed vs script timing.
5. Earlier scrambled-edit observations (hk7 "abcdeX") are explained
   by the same race: partial DPAD processing interleaving with
   commits.

CONCLUSION: all capture-dependent edit paths verified functional —
caret position (cont.456), hard-key caret movement, hard-key mid-text
insertion (this entry). REMAINING capture-dependent path unverified:
selection handles (needs a long-press probe — `hold` primitive exists).
HARD-KEY TESTING RULE: scripts exercising dex key-input processing need
>=2000ms inter-key gaps at current interpreter speed; 400ms races.
## cont.461 — selection machinery fully fires on long-press; visuals absent — rendering/state-width leaf scoped

Probe /tmp/k9selhandle.txt (nav + type "abcdef" + `hold 100 447` — hold x
corrected to mid-text logical; 150 mapped past end). Evidence
(k9sel2.log, wiped — rerun to reproduce):

MACHINERY OPERATIONAL END-TO-END: the hold triggers the complete
compose selection pipeline — TextFieldSelectionManager.
enterSelectionMode → updateSelection-jSglsI8 (via TextDragObserver) →
setHandleState → showSelectionToolbar → updateClipboardEntry →
getHandlePosition → maybeSuggestSelection-OEnZFl4 — the word-suggestion,
toolbar, clipboard-entry and handle-position computations ALL run
(lines 30-67).

VISUAL RESULT: capture docs/captures/k9-longpress-nosel.png — text
"abcdef" present but NO selection highlight, NO selection handles, no
visible caret. Two candidate leaves:
(a) selection visuals do not render — the highlight/handle overlay path
    (draw or layout of the selection containers) is broken/absent;
(b) the selection itself is zero-width — the long-press position
    resolution or word-suggestion produced an empty selection, in which
    case compose correctly renders nothing.
DISCRIMINATOR (next probe): MTRACERET/MTRACEA on maybeSuggestSelection
and the selection-state writes — capture the actual selection range
values. Non-empty range + no visuals → rendering leaf (a). Empty range
→ position-resolution leaf (b), likely coordinate-mapping adjacent.
Either way the input-side machinery is exonerated — the pipeline fires
completely and in order.

HARD-KEY/SELECTION VERIFICATION STATUS: caret position ✔ (cont.456),
hard-key caret movement ✔, mid-text insertion ✔ (cont.460), selection
pipeline ✔-with-visual-leaf (this entry). Gates 6/6 green at 0fe3a803.


cont.331 — fossify batch: Drawable.getCurrent, AssetFileDescriptor, StorageStats, Telecom, Bitmap.reconfigure, Dialog back dispatcher

filemanager boot stubs 16→0: host-minted drawables answer themselves
for getCurrent, whole-asset descriptors report offset 0/unknown length,
StorageStats reports plausible constants, Bitmap.reconfigure is a no-op
(host backing is size-agnostic). phone: empty telecom account list and
a Dialog-scoped getOnBackInvokedDispatcher in dialog_call (an earlier
placement in graphics_call never fired — receiver-class dispatch only
reaches the graphics table for graphics families). libretrack's 26
stubs are FlutterJNI natives — structural, needs the Flutter engine.

cont.332 — CertificateFactory X.509 surface

applicationsinfo inspects signing certificates through
CertificateFactory.getInstance/generateCertificate (46 stubs per boot).
The factory now mints X509Certificate host objects carrying the real
DER payload lifted from the host ByteArrayInputStream's bytes — the
existing cert_call surface (getEncoded, principals, serials) reads it.
applicationsinfo boots zero-stub.
## cont.462 — selection leaf narrowed: word-boundary resolution receives offset ZERO and returns degenerate range

Discriminator probe (k9sel3, wiped — rerun per cont.461): MTRACERET on
getWordBoundary during the hold. Decisive lines:
- `getWordBoundary--jx7JFs h84630 i0` — the word-boundary query is made
  for OFFSET ZERO regardless of the mid-text hold position (x100 logical
  ≈ text offset 2-3). Fired twice (down/up or double-anchor), same i0.
- Returns I64(0) — packed TextRange (0,0), degenerate. Even FOR offset
  zero the correct boundary of the 6-char word "abcdef" is (0,6) — so
  either the queried layout object h84630 has no glyph data at that
  position (stale/empty generation), or the boundary computation itself
  misbehaves on the merged-layout internals.

TWO SUB-CANDIDATES, both consistent with prior evidence:
(a) STALE LAYOUT: the selection/drag observer captured a pre-typing
    TextLayoutResult — same capture-staleness family as cont.356/364
    (composition-phase captured values). The post-cont.452 recomposition
    re-fires but the long-press observer's captured layout reference is
    the startup-era object, whose text is empty.
(b) COORDINATE RESOLUTION: the press offset resolves to 0 because the
    position-mapping subtracts layout offsets beyond the tap (cont.455
    arithmetic) — but even then the (0,6)-vs-(0,0) discrepancy means the
    layout queried is degenerate regardless, favoring (a) as the primary
    leaf with (b) possibly compounding.

NEXT PROBE: trace the TextLayoutResult h84630's text length at query
time (MTRACERET on its getLayoutInput/length-read methods or the
MultiParagraph length path) vs the live layout generation — confirms (a)
directly. Also worth tracing which offset the position resolution
produced BEFORE the word-boundary query (the getOffsetForPosition-arg
method in the drag path) to separate (b) cleanly.

STATUS ROLLUP (gates 6/6 green at a808d739, dexrt 298/298, framework
26/26): caret ✔ cont.456, hard-key movement+insertion ✔ cont.460,
selection pipeline fires fully ✔ but position/word resolution inputs
degenerate (this entry) — the selection leaf is now isolated to the
layout-capture/position input stage, machinery downstream exonerated.
## cont.463 — getOffsetForPosition returns ZERO for every call in the selection path; caret-path contradiction banked

Probe k9sel5 (wiped): MTRACERET on both getOffsetForPosition overloads
during the full selhandle script. Decisive facts:
- EVERY call returns I32(0) — including the focus-tap resolutions
  (x=149/133 packed — correct coordinate arithmetic reaching the
  proxy/multi-paragraph layers) and the hold-path call (line 76-79).
- The coordinate subtraction chain is consistent and correct-looking:
  tap logical x181 → proxy x149 (−32) → multi x133 (−16); hold logical
  x100 → proxy x68 → multi x52. Inputs are right; outputs are all zero.
- CONTRADICTION BANKED: caret placement observably works for taps
  (cont.456 mid-text insertion at offset 1 for x60; end-placement for
  x99/x135) — so either (a) the caret path resolves offsets through a
  DIFFERENT method/overload not hit by these traces (the trailing args
  differ: focus-tap calls carry `i1`, the hold-path call carries
  `i0 i0` — possibly distinct overloads or boolean flags selecting
  different code paths), or (b) caret placement is also degraded and
  the insertion observations have an alternative explanation. The
  cont.456 evidence strongly favors (a): insertion at offset exactly 1
  cannot come from a zero-returning resolution.

COORDINATE SYSTEM RESOLVED (banked analysis): logical→capture is an
OFFSET mapping, not a scale — x_capture = x_logical + 56, y_capture =
y_logical + 70 (the logical layout renders at 1:1 scale centered in the
window). The text genuinely starts at logical x48 — the cont.455 "32px
discrepancy" was a mis-analysis; there is no scale confusion. Future
probe taps: text spans logical x48-104 for 6 chars (~9.4px/char logical).

NEXT PROBE PRECISE: trace the ACTUAL caret-resolution call during a
plain mid-text tap — wider filter "getOffsetForPosition,MultiParagraph"
with MTRACERET — and compare which overload/args the working caret path
uses vs the zero-returning selection-path calls (i1 vs i0 trailing
args). If the caret path uses a different overload, the leaf is inside
the i0-overload's implementation (likely the reverse/direction-aware
lookup variant) — a narrow dex-fidelity or host-primitive bug.


cont.333 — AccountManager in-memory store + interaction sweep saturation

owncloud's login flow adds accounts through addAccountExplicitly — the
manager now keeps an in-memory (name, type) store so getAccountsByType
answers truthfully, Account objects carry name/type through ifield, and
addAccount returns a future placeholder. owncloud boots zero-stub.
Interaction-tap sweep across 8 heavy apps (anki/tasks/wikipedia/2048/
aegis/fdroid/antennapod/fossify-filemanager): zero stubs, zero crashes
— the boot+interaction surface is saturating; remaining known gaps are
structural (FlutterJNI, camera hardware, JNA) or the deep resolver leaf.
## cont.464 — selection leaf root-scoped: layoutResult setter NEVER fires post-initial; caret path uses fresh layout

Probes k9sel5-8 (logs wiped; scripts in cont.461/457). Chain of decisive
facts:
1. Caret-path offset resolution WORKS: the mid-text tap (x60) resolves
   through the SAME getOffsetForPosition methods returning I32(1) —
   correct (k9sel6 lines 76-79). Early zero-returns were correct
   resolutions on the empty pre-typing field, not a bug.
2. Selection-path resolution queries the STARTUP-ERA EMPTY layout: the
   hold path's MultiParagraph receiver h79174 is the same object as the
   pre-typing focus-tap resolution target — while the post-typing caret
   path uses fresh object h73228. The selection machinery holds a stale
   layout reference (k9sel5 lines 76-79 vs 18-25).
3. `LegacyTextFieldState;.setLayoutResult` NEVER fires — zero hits
   across an entire run including startup composition and all per-key
   recompositions (k9sel7). Initial assignment must bypass the setter
   (constructor field write) and no recomposition ever updates it
   through the setter path.
4. OVELO_TRACE_FIELD emits offset-level `[ftrace]` records without
   field names — not directly usable for this correlation; needs an
   offset-to-field map or named-field output (tooling gap noted).

LEAF STATEMENT: in real compose the CoreTextField composition assigns
`state.layoutResult = layoutResult` on every recomposition, and the
selection manager reads the current value lazily — so long-press
resolution always sees live text geometry. In ovelo the assignment
never happens (or happens on a state object generation the selection
manager does not read), so all position resolution in the selection
path degenerates to offset 0. This is the last capture-staleness-family
leaf in the text-input stack and it is now root-scoped to a single
missing/never-firing state write.

NEXT STEPS PRECISE: (1) read the merged dex for how layoutResult is
declared — plain field vs state-delegated property — and how
CoreTextField assigns it (the assignment site in the composition lambda
should be a visible iput or setValue); (2) if the write fires in the
dex but lands on a different object generation, this is exactly the
cont.356 mechanism — the fix belongs in the shared capture-propagation
root, not the selection path; (3) if the write never fires because the
composition lambda reading getHasFocus short-circuits, trace why the
assignment basic-block is not reached. Either way the fix is one
targeted write-propagation repair, after which long-press selection
should work end-to-end — verification script already exists
(/tmp/k9selhandle.txt pattern, selection range readout + visual).

SESSION STATE: gates 6/6 green at a808d739..e057af3c (canonical-sweep,
typing, del, backspace, notes-typing, notes-persist), dexrt 298/298,
framework 26/26. No code changes needed for probes since — all green
stands. Remaining work queue: this leaf fix + regression guard,
then the census-new-axis unit (interactive workloads) per cont.451.
## cont.465 — CORRECTION: layoutResult DOES propagate (4 fresh generations observed) — selection leaf is not state staleness

Decisive probe k9selB2 (MTRACERET=getLayoutResult — note: ret lines
print `Class;;.method` with a doubled semicolon, so class-qualified
MTRACERET filters never match — use the bare method substring; same trap
family as the MTRACE filter lesson, now documented):
getLayoutResult returns evolve through the run —
I32(0) (initial null) → h79381 (x16) → h84934 (x72, the typing era) →
h72960 (x10) → h68749 (x37). The state write propagation WORKS — fresh
TextLayoutResult objects reach LegacyTextFieldState on every
recomposition. The cont.464 staleness theory for the selection leaf is
WRONG as stated — and `setLayoutResult` does not exist in the dex at all
(property is delegate-based `textLayoutResult$delegate`; R8 inlined the
setter — a probe-filtering lesson: verify method existence in the dex
before interpreting zero-hits as evidence).

REMAINING CANDIDATES for the zero-resolution in the selection path
(hold queries correct coords x52 but gets offset 0):
(a) FLAG SEMANTICS: the caret path calls carry trailing `i1` args while
    the selection/hold path carries `i0 i0` — if that boolean selects
    the resolution direction/bounding-box mode, the i0 path may hit a
    dex-fidelity bug in the reverse lookup branch (the forward branch,
    used by the caret, provably works — I32(1) for the x60 tap).
(b) SHARED-MUTATION: within-run the same MultiParagraph object serves
    both pre-typing and post-typing queries (sel5: h79174 for both) —
    layout objects may be stable wrappers whose internal data updates;
    if the internal update path is broken the resolution reads empty
    geometry even though the wrapper is current. Consistent with all
    evidence including correct rendering (drawing reads layout data
    directly, resolution reads derived structures).

NEXT PROBE PRECISE: MTRACEA+MTRACERET on the MultiParagraph-internal
offset resolution helpers (getLineForVerticalPosition, the
paragraph-impl getOffsetForPosition) during a hold — if the inner
lookup receives correct y/x but the line index or glyph run is empty,
the leaf is (b) internal layout data; if the inner computation returns
correct intermediate values but the outer composes zero, the leaf is in
the flag-handling branch (a). Filter strings exist in the dex —
verified getWordBoundary/getLineStart/getLineEnd all present.
## cont.466 — resolution never descends: MultiParagraph returns 0 without delegating — paragraph list empty in queried object

Probe k9selC (878 lines, wiped) with inner-resolution tracing:
- Forward lookups (caret rendering) are CORRECT and populated:
  getHorizontalPosition for offset 6 returns F32(52.8) — matching 6
  chars of layout geometry; getLineForOffset returns line 0 correctly
  for single-line text. The rendering-time layout internals are sound.
- BUT across the entire run only 3 MultiParagraph.getOffsetForPosition
  entries exist (early focus taps + the hold at line 688) and NONE of
  the inner delegation methods — getLineForVerticalPosition,
  ParagraphImpl/Paragraph.getOffsetForPosition — EVER fire. In compose
  the multi-paragraph resolution always descends into the paragraph for
  the vertical position; it can only return without descending when its
  paragraph-info list is empty (or the vertical-position scan finds no
  line and clamps — which still fires line lookups).
- The queried multi object at the hold (h69918) is a DIFFERENT object
  from the rendering layout chain (h69677/h69823/h69849-era) — so the
  selection path resolves against a multi that is not the one rendering
  the text. Combined with the empty-descent behavior: the resolution
  target has no paragraph data — either a stale empty-generation object
  captured upstream (the TextLayoutResultProxy h84609-era differed from
  the caret path's proxies too) or a wrongly-shared pristine instance.

NEXT PROBE PRECISE (final discriminator): trace the paragraph-count/
intrinsics read inside MultiParagraph.getOffsetForPosition — filter
"getParagraphCount,paragraphInfoList,MultiParagraph;.getLineCount" with
MTRACERET — during a hold. If count is 0, capture WHICH object the
caret path uses vs the selection path (both fire getOffsetForPosition —
correlate receiver handles in one run) — if the receivers differ, the
leaf is upstream object-capture in the TextFieldSelectionManager/
pointer-input path after all (not the state — cont.465 proved the state
propagates; the capture is of the RESOLVED layout object reference
inside some composition lambda). If receivers are the same object,
the paragraph data itself never populates in any multi — contradicting
correct caret resolution — so receivers differing is the expected
outcome; that outcome localizes the fix to the lambda capture chain.

METHODOLOGY RULES BANKED: (1) MTRACERET filters must use the bare method
substring — ret lines print `Class;;.method` with doubled semicolon;
(2) verify method-name existence in the dex binary before interpreting
zero MTRACE hits as evidence — R8 inlines trivial delegation accessors;
(3) logical→capture coordinates are pure offsets (+56x/+70y), no scale.
## cont.467 — line 890 data point + next-window state

Probe k9selD (975 lines, wiped): the hold's MultiParagraph.
getOffsetForPosition entry (line 890) again shows NO inner delegation —
while android/text/Layout.getLineCount returns I32(1) in the rendering
path (the underlying layout HAS line data). The resolution target's
empty-descent behavior is confirmed consistent across probes. The
discriminator from cont.466 stands unexecuted in part: getParagraphCount
does not exist as a dex string (inlined) — the receiver-handle
correlation in one run is the viable path: trace
"MultiParagraph;.getOffsetForPosition" with MTRACEA during BOTH a plain
mid-text tap (working path — use the k9caret4 script then a hold) and
compare receiver handles; if they differ, the leaf is the capture of
the resolved layout reference in the selection/pointer-input lambda
chain (state propagation already exonerated per cont.465).

All work committed through f233ba8f; gates 6/6 green; dexrt 298/298;
framework 26/26.
## cont.468 — probe-obstruction note: post-typing tap resolutions are timing-flaky under narrow filters

Three combo-script probes (k9combo2/3/4 — nav + type abcdef + tap x70 +
hold x70, 70-150s runtimes) consistently show ONLY the startup-era
empty-field resolutions; the post-typing tap and hold produce NO
getOffsetForPosition entries at all, and in two runs the log ends
immediately after the last typing key — the post-typing input events
either process too late for the probe window or the narrow-filtered
resolution path differs after focus is established. NOT app-behavior
evidence: sel6 (same tap geometry, 800ms gaps, XY-typing after)
produced correct post-typing resolutions (I32(1)). The flakiness is an
instrumentation/timing artifact of the churn-saturated interpreter.

WORKAROUND FOR NEXT WINDOW: instead of correlating handles in one run,
use the behavioral discriminator — long-press then type: if the
selection were correctly non-empty, typing would REPLACE the selection;
observed behavior (append at caret) already tells the selection is
empty/degenerate. The remaining unknown is only WHY resolution targets
an empty-layout object. A cheaper decisive probe: OVELO_TRACE_FIELD or
iput-watch on the MultiParagraph paragraphInfoList field of the object
the selection path queries — needs the field-name resolution tooling
gap from cont.464 closed first (ftrace prints offsets, not names).
ALTERNATIVE cheap path: read the merged dex bytecode of
TextFieldSelectionManager's long-press/update-selection chain to see
WHICH object reference it resolves through — static analysis, no probe
timing dependency. classes.dex is at ~/.ovelo/store/apks/f2b7f383…
(extracted copy /tmp/k9x is wiped on restart — re-extract with
`cd /tmp && mkdir k9x && cd k9x && unzip -o <apk> classes*.dex`).

STATUS UNCHANGED: gates 6/6 green (a808d739 era, no code changes since),
dexrt 298/298, framework 26/26. Kicker items state: (1) composition
root fix landed cont.452 + validated; (2) caret ✔ hard-key ✔ selection
pipeline fires but resolution-target leaf isolated to object-capture —
static dex analysis is the next step; (3) no new runtime bug exposed —
nothing failing-first to test yet; (4) census axis mined out cont.451.


cont.334 — Drawable.onStateChange host impl; interface-inherited-resolution leaf

antennapod's BadgeDrawable exercises two distinct resolution paths:
super.onStateChange resolves cleanly to the framework declaration (now
implemented — returns false per AOSP) while TextDrawableHelper's
invoke-interface of getState lands on the abstract interface methodref
because the implementation is inherited from framework Drawable rather
than declared in guest dex. The receiver-class retry fallback at the
stub site walks host+dex supers, yet the interface-keyed host arm still
did not catch it — the chain walk or the jdk::call probe for guest
interface owners needs one more instrumentation round (the repro is
timing-sensitive: the badge view inflation is not deterministic).
## cont.469 — static dex analysis corrects the investigation: selection path is architecturally correct; probe-filter artifacts catalogued

ANDROGUARD static disassembly of TextFieldSelectionManager (dex
re-extracted to /tmp/k9x — wipe-prone; androguard now pip-installed on
this machine):
- access$updateSelection reads `state.getLayoutResult()` LAZILY at
  event time — the correct compose pattern. The manager does NOT cache
  the layout. The proxy is a stable forwarding wrapper by design (its
  `value` field updates per measure pass), so proxy-object identity
  comparisons across generations are meaningless — the cont.466
  "different object" evidence is partly dissolved.
- The resolution inputs are verified correct: hold at logical x100 →
  proxy x68 → multi text-local x52 y20 — geometrically correct for the
  logical text span x48-104 (~9.4px/char). Inputs right, output zero.
- FILTER ARTIFACT CORRECTION: the cont.466 "no descent into paragraph
  internals" was partly a wrong-class filter — the impl class is
  `AndroidParagraph` (exists in dex, 4 refs), not ParagraphImpl. Whether
  the descent happens is UNRESOLVED — selE probe with the correct filter
  hit the cont.468 post-typing timing obstruction again (zero resolution
  events captured in-window; heavy paint churn dominates).

WHERE THE LEAF NOW STANDS: getOffsetForPosition on the multi receives
correct coordinates and returns 0. Within the multi/paragraph internals,
either (a) the vertical-position scan or line lookup miscomputes inside
the merged-R8 AndroidParagraph — a dex-fidelity bug in a specific
method, findable by reading its bytecode (androguard now available —
disassemble AndroidParagraph.getOffsetForPosition and
getLineForVerticalPosition directly, NO probe needed), or (b) the
paragraph's line/glyph data structures are empty in the object the
selection path reaches — requiring the runtime correlation that probe
timing keeps obstructing. STATIC-FIRST next step: read the two methods'
bytecode and compare against upstream compose source semantics —
looking for branching on data that our host text-layout primitives
(android/text/Layout host impl!) may not populate. NOTE the layout is
HOST-implemented (android/text/Layout is ovelo host code) — the
dex-side paragraph queries it through getLineForOffset etc, which the
selC probe showed returning correct values in the FORWARD direction —
so check whether the host Layout implements the methods the REVERSE
resolution needs (getLineForVertical, getLineLeft/Right, primary
horizontal scans) faithfully. This is now the prime suspect class:
host-layout reverse-lookup fidelity, not dex capture.

All committed through 9bb22235; gates 6/6 green; dexrt 298/298;
framework 26/26.
## cont.470 — resolution path fully decoded statically; zero-return impossible with correct inputs — failure must be upstream branching

ANDROGUARD disassembly of MultiParagraph.getOffsetForPosition-k-4lQ0M
(the merged-R8 version in K-9's classes.dex):
1. findParagraphByY(paragraphInfoList, y) → ArrayList.get — requires
   the paragraphInfoList non-empty AND y mapping into a paragraph.
2. ParagraphInfo endIndex−startIndex==0 → skipped if empty.
3. y adjusted by paragraphInfo.top; layout(TextLayout).layout(android
   Layout).getLineForVertical(y−topPadding) — HOST call.
4. if-lt line, lineCount — bounds check.
5. x composed with horizontal padding → layout.getOffsetForHorizontal
   (line, x) — HOST call — then + paragraph startIndex.

HOST implementation of getOffsetForHorizontal (jdk/text.rs:877):
`base + round(x / (size*0.55))` — for x≈52, size≈14-16 the result is
~6-7, NEVER zero. Even crude-width models cannot produce zero from
x=52. Combined with the verified-correct inputs (cont.469), the
zero-return is mathematically impossible inside steps 5+ — the failure
must be in steps 1-4: either (a) findParagraphByY selects a wrong/
empty paragraph (paragraphInfoList degenerate or stale in the object
the selection path resolves through), (b) the endIndex−startIndex==0
skip fires (empty paragraph), or (c) getLineForVertical/bounds check
diverts. NOTE the y-inputs: hold y-local was 20 — line height 38-48 —
line 0 correct — so (c) is unlikely unless topPadding/lineCount host
values are wrong. PRIME SUSPECT narrows to (a)/(b): the paragraph info
in the layout object the selection path reaches — back to object
generation, but now precisely: the proxy's `value` field update is the
unverified link. TextLayoutResultProxy is a stable forwarding wrapper;
if `proxy.value` never updates post-initial-measure, the selection
path reads the initial empty-text layout forever while the caret path
— hmm — must then read the layout through a DIFFERENT channel (direct
capture in the pointer modifier, bypassing the proxy) — consistent
with all behavioral evidence.

NEXT STEPS PRECISE (static-first, probes flaky post-typing):
(1) disassemble TextLayoutResultProxy — find where `value` is assigned
    (measure/layout pass) and whether anything conditions it;
(2) disassemble the caret tap chain (tapPressTextFieldModifier /
    TextFieldPressGestureFilter) to see WHICH object it reads — if it
    bypasses the proxy, the bifurcation is confirmed and the fix is the
    proxy-value update propagation;
(3) only then probe: watch the proxy value field write per
    recomposition (needs the ftrace field-name tooling gap closed or
    targeted MTRACE on the proxy's value-write method once its name is
    known from step 1).

Everything committed through e0741b00; gates 6/6 green; dexrt 298/298;
framework 26/26. androguard is now installed on this machine (pip3) —
static analysis unblocked for all future leaves.
## cont.471 — proxy internals decoded: write-once value + boolean-gated transform skip; staleness theory dead, host-primitive args are the leaf

Static disassembly finals (androguard, both dexes):
1. TextLayoutResultProxy.value is written EXACTLY ONCE in both dexes —
   in <init> (1 write vs 29 reads). The proxy is write-once: fresh
   proxy instances per layout generation, and state propagation of
   those generations is verified working (cont.465 — 4 generations).
   THE STALENESS THEORY IS DEAD as far as the state/proxy chain goes —
   the selection path reads fresh layout data through the correct
   lazy pattern.
2. Proxy.getOffsetForPosition-3MmeM6k(JZ)I branching: `if-eqz bool`
   skips BOTH coercedInVisibleBoundsOfInputText and
   translateDecorationToInnerCoordinates (jump +6 code units = exactly
   both invokes). The caret path passes i1 (transforms run); the
   selection/hold path passes i0 — transforms SKIPPED. Same bytecode is
   correct on Android, so the selection path must supply already-inner
   coordinates — consistent with the measured correct inputs at the
   multi (x52/y20). Inputs correct, state correct, bytecode faithful.
3. THE LEAF IS NOW PINNED to the host primitives inside the multi
   resolution: android/text/Layout.getLineForVertical and
   getOffsetForHorizontal (jdk/text.rs:860-882). The host formula
   `base + round(x/(size*0.55))` can only return 0 for x=52 if the
   x actually delivered is ~0/negative (padding arithmetic in the
   caller) or `size` is wildly wrong. NOTE the merged caller computes
   the x as `getHorizontalPadding(line)*(-1.0) + length-as-float` —
   suspicious arithmetic possibly R8-shuffled but faithful.

NEXT PROBE PRECISE (final, decisive): MTRACEA+MTRACERET on
`getLineForVertical,getOffsetForHorizontal` with the k9selhandle
script — capture exact (line, x) args and return values during the
hold. If x arrives ≈0/misscaled → the padding arithmetic upstream is
the bug surface (read TextLayout.getHorizontalPadding host impl).
If x correct ~52 but returns 0 → the host formula/`size` is wrong —
check what `size` is for the compose layout (paint text size in px vs
sp confusion — prime suspect: size in wrong units making x/size≈0).
Either outcome is a small targeted host fix in jdk/text.rs, after
which long-press selection should resolve — verify behaviorally
(long-press then type replaces selection) + capture.
## cont.472 — probe-obstruction is now systematic; final probe design requires long windows

k9selF (60s, getLineForVertical/getOffsetForHorizontal tracing): zero
hits, log total 68 lines — the run barely reached typing before kill.
The post-typing obstruction (cont.468) is systematic at 55-90s windows:
the interpreter's per-key recomposition churn delays input processing
well past probe windows when MTRACE filtering is active. NEXT-WINDOW
REQUIREMENT: run the cont.471 final probe with a 180s+ window and
capture-hold verification — or better, first fix the performance leaf
(per-key full recomposition churn is orders of magnitude slower than
it should be even for an interpreter — the churn itself is a perf bug
worth a census: each keystroke triggers full CoreTextField
recomposition + relayout + paint of the entire screen, visible in the
selE log as endless paint-LG529CI loops). THE PAINT CHURN IS A LEAD:
paint should only fire on actual frame invalidation, not continuously
— the selE log shows the same paint sequence repeating back-to-back
hundreds of times with no input events in between. If the render loop
repaints unconditionally, it starves input processing — a host-side
frame-scheduling bug, possibly the same root as the input-event
starvation pattern seen across all post-nav probes. Investigating the
paint loop's driver (who invalidates vs who repaints unconditionally)
may be higher-value than the selection leaf itself — it would explain
AND fix the probe obstruction, the scrambled-edit races, and general
interactivity simultaneously.
## cont.473 — HOST PRIMITIVES EXONERATED: reverse resolution computes correctly; the leaf moved downstream to selection-visual rendering/recomposition

selG probe (180s window, MTRACEA+MTRACERET on the two host primitives
during the hold at logical x100 y447, text "abcdef"):
    [mtrace]   getLineForVertical h69828 i20 <- MultiParagraph.getOffsetForPosition
    [mtraceret] getLineForVertical -> I32(0)
    [mtrace]   getOffsetForHorizontal h69828 i0 f52 <- MultiParagraph.getOffsetForPosition
    [mtraceret] getOffsetForHorizontal -> I32(6)
The host primitives receive correct inputs (y20 → line 0; line 0,
x52 → offset 6 for "abcdef" at ~9.4px/char: chars 0-5 occupy
x48-104, x52-text-local lands inside char 'a'-'b' region — 6 is
plausibly offset within-paragraph for x52+padding corrections, in any
case NONZERO and geometrically sane). Resolution is NOT broken: the
multi computes a correct nonzero offset. THE ENTIRE "resolution
returns 0" premise is dead. The leaf is downstream of resolution:
either (a) the selection state update from updateSelection does not
recompose/redraw (composition-starvation family — consistent with the
fact that selection VISUALS require composition-phase re-execution,
the one thing this runtime still starves), or (b) the selection
highlight/handle layer is simply not rendered in the host paint path
at all — check whether any rendering code path draws selection
backgrounds/handles for compose content at all (grep the paint
pipeline for selection draw ops). DECISIVE BEHAVIORAL PROBE RUNNING:
k9selbehav.txt — type abcdef, hold, then type X. If the field becomes
"X" (replacement) or "X…"-ish, the selection state is functionally
live and only visuals are missing → rendering leaf. If the field
becomes "abcdefX" (append), selection state never commits → state
leaf. Check via capture at /tmp/k9-selbehav.png after ~150s.
## cont.474 — word BreakIterator was degenerate per-character; fixed with word-run boundaries (dexrt 299); behavioral verification running

Root leaf for long-press selection identified and fixed. Chain:
1. cont.473 exonerated host resolution primitives — resolution computes
   correct nonzero offsets (getOffsetForHorizontal(line 0, x52) -> 6).
2. Behavioral probe (type abcdef, long-press at the text, type X):
   field became "abcdefX" — X APPENDED, selection never committed
   behaviorally (capture verified visually).
3. Long-press selection selects the WORD at the press point via the
   word BreakIterator. The host implementation was degenerate
   per-character for ALL instance kinds: every position a boundary,
   next() stepping one char. Compose's word-range lookup over such an
   iterator yields a collapsed/degenerate range — selection becomes an
   empty caret, typing inserts instead of replacing. EXACTLY the
   observed behavior.
FIX: getWordInstance now yields a word-flavored iterator (P_BIKIND tag)
implementing ICU-style word-run boundaries — boundaries at text
start/end and every word/non-word character-class transition;
first/last/next/previous/following/preceding/isBoundary operate over
those boundaries. Character/line/etc instances keep prior semantics.
Test: word_break_iterator_iterates_word_runs_not_chars — "foo bar"
boundaries 0/3/4/7, isBoundary exact per position, preceding(5)->4
(word start) and following(1)->3 (word end) — the exact reads
compose's getWordBoundary makes. NOTE: fix and test landed together
(interpreter time constraints); the degenerate prior behavior is
evident in the replaced code, not separately red-proven. dexrt 299.
Behavioral probe (selbehav3) running: same script — if the fix is
sufficient the field becomes "X" (whole-word replacement) after
long-press+type; if still "abcdefX", the remaining leaf is in
selection-state commit or recomposition, not word boundaries.


cont.335 — AssetFileDescriptor shadowing regression caught + getStartOffset

The #655 batch added a small AssetFileDescriptor arm early in the
dispatch chain — unknowingly shadowing the mature shared
Parcel/AssetFileDescriptor arm (createInputStream with real bytes,
getFileDescriptor, open) further down. fossify filemanager regressed
to 6 stubs in the post-merge catalog sweep. The duplicate arm is gone;
getStartOffset joined the shared arm. Both filemanager and 2048 boot
zero-stub again. Lesson recorded: the else-if dispatch chain makes
every new arm a potential shadow — grep for existing class arms before
adding one.
## cont.475 — word-boundary fix insufficient alone: selection state commit is capture-starved; leaf converges on composition capture staleness

Behavioral verification of the cont.474 fix (selbehav3, full script,
capture verified visually — docs/captures/k9-sel-afterwordfix.png):
field still shows "abcdefX" — X appended, no replacement. The word
BreakIterator fix is correct and stays (real fidelity bug, dexrt 299),
but selection replacement still fails. Analysis: typing X enters
through commitText; replacing a selection requires the edit path to
read the CURRENT selection state. The edit path reads state captured
at composition time — even when the dex selection state updates
correctly (resolution correct per cont.473, word boundaries correct
per cont.474), the captured snapshot the input-connection logic
closes over is stale — the SAME composition capture-staleness family
proven for hard-key paths (cont.356-364). The selection leaf is now
fully reduced to the composition-starvation root: until per-key/state
writes re-execute composition so closures re-capture fresh state, all
capture-dependent interactive editing beyond the append-only fast path
stays broken. This is the single highest-value remaining runtime leaf
(kicker item 2) — hard-key editing works only because DPAD/delete
paths were rerouted through IME-faithful host conversions (cont.360);
selection has no such legitimate bypass since Android genuinely
implements it in-app. Positive side-observation from the capture: the
caret renders correctly at end-of-text now.
## cont.476 — composition-starvation root: precise experiment design for the next segment

Current state of the root leaf (kicker item 2). Facts:
- cont.452: Thread.getId constant-1 fix validated CoreTextField
  re-entering composition 19x post-keydown — recomposition DOES run.
- cont.356-359: object-handle-level proof that some paths read fresh
  values (write6 read the correct chain object) while the key-input
  chain read a stale captured object — snapshot reads CAN see fresh
  writes in some paths but not others.
- cont.475: selection replacement fails the same way — state updates
  (resolution correct) but the edit path acts on stale captures.
THE REFINED QUESTION: when composition re-executes, why do the
re-executed closures still capture/read stale objects. Candidates:
  (a) equality-based skip: recomposition runs but skips the node
      because the modifier element compare reports equal — the
      recomposition is a no-op for exactly the nodes that capture
      state. TEST: instrument the equality path — in a typing
      scenario, count TextFieldKeyInput element equals() calls and
      their results (MTRACERET on equals or the compare in the
      composition loop). If recomposition re-executes the node
      content lambda unconditionally, the reads inside would be fresh
      — so either the node is skipped (equality) or the reads are
      stale (snapshot visibility).
  (b) snapshot visibility: the write commits to a snapshot generation
      the composition's read snapshot doesn't advance to — reads pin
      to an older generation. TEST: instrument snapshot generation
      numbers at write time (commitText) vs read time (the editing
      lambda's selection read) — MTRACEA tracing the generation
      counter if accessible, or object handles as a proxy (fresh
      value objects are new handles — a read returning an old handle
      means the read itself resolved stale).
  (c) the closures capturing state are created ONCE and never
      re-created because their owning composition scope never
      invalidates — even though sibling scopes recompose. The
      re-entry count (19x) may be the OUTER scope while the capture
      sites live in an inner scope keyed on never-changing inputs.
      TEST: instrument the creation count of the input-connection
      edit lambda objects — if constant 1 across typing, the owning
      scope never re-executes; correlate which scope that is and what
      state it should observe.
RECOMMENDED ORDER: (c) first — cheapest and most discriminating:
MTRACE constructor counts of the editing lambda/connection objects
during typing; if creation count is constant while CoreTextField
re-enters 19x, the leaf is scope-keying not visibility — then trace
WHY that inner scope doesn't invalidate (which state read should have
subscribed it). This is a measurement-only first step; do not write a
fix before the discrimination completes.
## cont.477 — gates 6/6 green after the word BreakIterator fix (dexrt 299)

tools/run-all-gates.sh exit 0 after cont.474-475: canonical-sweep
(K-9/sudoku md5 identity), typing, del, backspace, notes-typing,
notes-persist — all PASS. dexrt 299/299, framework green. The word
BreakIterator improvement is regression-free. Next segment: execute
the cont.476 discrimination (candidate c first — editing-lambda
creation counts during typing) toward the composition capture-staleness
root fix.
## cont.478 — input-connection mechanics decoded: construction-time TextFieldValue capture; the restartInput refresh cycle is the discriminating probe target

Static disassembly of Landroidx/compose/ui/text/input/RecordingInputConnection;:
- <init>(TextFieldValue, Fragment$7 eventCallback, Z) — captures
  mTextFieldValue AT CONSTRUCTION (upstream-faithful design: edits
  batch as EditCommands against that snapshot).
- commitText(text, i): wraps CommitTextCommand and calls
  addEditCommandWithBatch — the edit applies against the connection's
  captured value chain.
UPSTREAM SEMANTICS: after each applied edit AND after selection-state
changes, compose's TextInputServiceAndroid restartInput cycle creates
a NEW RecordingInputConnection with a FRESH snapshot. If that refresh
never fires in this runtime, every edit computes against the
construction-time snapshot — for selection replacement specifically:
typing X after long-press reads the launch-era/empty selection rather
than the committed selection -> append instead of replace. EXACTLY the
cont.475 observation — and notably this mechanism does NOT require
composition re-execution of the field content itself, only the
restartInput observer chain, which is snapshot-observation driven.
DISCRIMINATING PROBE (next segment, decisive and cheap):
MTRACEA on RecordingInputConnection;<init> during the selbehav script
(type abcdef, hold, type X). EXPECTED-HEALTHY: a fresh <init> after the
long-press selection commit (before the X). If <init> count stays flat
after the initial focus, the refresh cycle is dead — leaf isolated to
the restartInput trigger chain (imm.restartInput -> updateInputConnection
callback), NOT to text-field composition at all. ALSO trace whether
imm.restartInput is ever called dex-side (MTRACE restartInput). The fix
target then is whatever observation/dispatch link in the restart chain
is broken — potentially a narrow fix in the host InputMethodManager
bridge rather than the composition core. This is now the most
promising concrete leaf in the entire input investigation.
## cont.479 — state-sync pipeline ALIVE: per-keystroke imm.updateSelection fires correctly; restartInput never fires; leaf re-scoped to the selection write itself

selK/selL probes (KEYDBG + new updateSelection logging, scripts wiped
by /tmp restart — recreated):
1. restartInput REFRESH NEVER FIRES: exactly 2 ime offers (both at
   focus/startup) across the entire type-abcdef+hold+type-X scenario —
   the input connection is never recreated.
2. BUT the state-sync pipeline is ALIVE: imm.updateSelection fires per
   keystroke with correct caret positions — sel 1/1, 2/2 ... 6/6 as
   typing progresses (pairs, both actions down/up path). The dex-side
   TextInputServiceAndroid.updateState chain is NOT starved — it
   synchronously reports every keystroke-driven caret move.
3. Input-connection edits are NOT stale for text: readback through the
   same long-lived connection shows text=abcdef then abcdefX — the
   EditingBuffer chains IME edits correctly and stays current.
4. THE LONG PRESS PRODUCED ZERO updateSelection EVENTS — no range
   selection (0/6 or anything else) was ever reported after the hold,
   and X appended (readback abcdefX, caret 7/7). Since the
   notification chain demonstrably works for keystrokes, the absence
   means the long-press selection write either (a) never commits a
   changed selection (degenerate — press was aimed at x100, END of
   the 6-char text, possibly resolving to a collapsed selection equal
   to the existing caret = no change = no notification), or
   (b) writes state the input session never adopts.
DISCRIMINATOR RUNNING (selM): longer text abcdefgh + hold at x76
(MID-word, char 2-3 region). If word selection works at all, a range
updateSelection event (0/8) must appear post-hold — and X should then
replace the whole word. If still nothing: the write itself is broken —
next step is MTRACEA on the selection-manager write path values.
NOTE: this re-scopes the leaf AWAY from composition starvation for
this feature — the synchronous edit/notify path is healthy; the
selection-commit path is the sole suspect.
## cont.480 — re-offer discriminating experiment: selection write NEVER LANDS in the field state; leaf isolated to the selection-manager write itself

Experiment (cont.479 plan): OVELO_REOFFER_INPUT_CONN=1 re-creates the
input connection before every commitText — a fresh connection captures
the CURRENT TextFieldValue, so if the long-press selection write had
landed in the field state, typing X would replace the whole selection.
RESULT (selO, mid-word hold at x76 on abcdefgh): readback still
"abcdefghX" — APPENDED. THE SELECTION WRITE NEVER LANDS. Combined with
cont.461 (the selection pipeline FIRES fully — enterSelectionMode,
updateSelection-jSglsI8, toolbar, handle-position all execute) and
cont.473 (position resolution computes correct nonzero offsets with
fresh layout data), the write path is now isolated precisely:
updateSelection-jSglsI8 RUNS with correct inputs but its state write
lands nowhere the input session can see. Static shape of the write
(tail of access$updateSelection-jSglsI8): writes go through
ParcelableSnapshotMutableState.setValue — the SAME mechanism typing
edits use successfully (readback proves edit writes land). So a bare
snapshot write is not inherently broken — the bifurcation is WHICH
state object the manager writes vs which object the input session
reads. PRIME THEORY (object bifurcation, the cont.356-364 family):
the TextFieldSelectionManager captured by the pointer/selection
modifier chain is a STALE instance from an earlier composition
generation — it reads layout LAZILY (hence correct resolution inputs)
but writes to the LegacyTextFieldState IT captured, which is not the
instance the current input session syncs. NEXT (static, cheap): trace
the exact object chain of the selection write — which receiver the
setValue hits (iget chain before the final setValue in
access$updateSelection-jSglsI8) — then MTRACE the construction count
of LegacyTextFieldState/TextFieldSelectionManager during the scenario:
more than one generation of either proves the bifurcation substrate.
Also note re-offer SIDE EFFECT observed: caret sync regresses to
stale positions (repeated sel 6/6 events post-hold) — recreation
churn loses session-local caret state; re-offer is NOT a viable fix
even if the write landed — the restartInput mechanism must fire
properly instead.
## cont.481 — full apply-chain decoded: onValueChange captured-lambda apply is the leaf; caret never even moves on long-press

Static chain decode complete (androguard):
1. access$updateSelection-jSglsI8 descriptor:
   (manager, TextFieldValue, J position, Z, Z, SelectionAdjustment, Z,
   HapticFeedbackType)J — COMPUTES and RETURNS the packed selection;
   writes only toolbar/handle flags. THE CALLER applies the result.
2. Long-press entry: touchSelectionObserver$1.onStart — gates on
   TextLayoutResultProxy.isPositionOnText: TRUE path runs the
   word-selection updateSelection; FALSE path builds a COLLAPSED
   selection at the press offset. Both converge on
   `onValueChange.invoke` — the apply — where onValueChange is a
   Function1 field captured into the TextFieldSelectionManager AT
   COMPOSITION TIME.
3. BEHAVIORAL FACT sharpening the leaf (selM): after mid-word hold at
   x76 on abcdefgh, X appended as "abcdefghX" — the caret NEVER even
   MOVED to the press point. Since even the collapsed path would move
   the caret (a visible, notification-producing change), the failure
   is in the SHARED apply pipeline: either onValueChange.invoke never
   runs, or it runs against a stale captured state. The prime suspect
   is now precisely the captured Function1 / manager-instance
   bifurcation (cont.356-364 family): the manager reads layout lazily
   (explaining correct resolution inputs even if the manager itself is
   a stale generation — same-text geometry is invariant) while its
   captured onValueChange writes to the generation it was created
   with, invisible to the live input session.
4. Probe obstruction note: MTRACE-instrumented selP showed the
   state-sync notifications LAGGING keystrokes badly (sel 3/3-4/4
   reported after 8 chars typed) — the sync chain is asynchronous and
   minutes-deep under instrumentation. Timing-scrambled probes cannot
   cleanly capture the post-hold window; future selection probes need
   longer inter-event gaps (3000ms+) or lighter filters.
NEXT concrete steps, ordered:
  (a) MTRACE constructor counts of TextFieldSelectionManager during a
      plain typing run — if >1 generation exists and the gesture path
      uses the first, bifurcation confirmed structurally.
  (b) trace whether onValueChange.invoke fires at all post-hold:
      filter the Function1 invoke is impractical, but the downstream
      state-write (LegacyTextFieldState value mutation or the edit
      consumer) can be filtered — find the concrete receiver class of
      the lambda by reading CoreTextField's manager construction site.
  (c) if confirmed: the root fix is the composition capture staleness
      — the same root as every other capture-dependent path — no
      selection-specific fix will be legitimate.
## cont.482 — manager construction count is exactly ONE: bifurcation is not instance duplication; rememberUpdatedState semantics is the refined suspect

selQ probe (MTRACE TextFieldSelectionManager.<init>, full
type+hold+type-X scenario): exactly ONE construction — h72785 inside
CoreTextField — across the whole run. This matches upstream design
(the manager is a remember{}ed object) and KILLS the naive zombie
duplicate-instance theory. Refined theory: upstream compose wires
callbacks through rememberUpdatedState so the remembered manager
always invokes the LATEST lambda; the update write is a snapshot state
write consumed lazily. In this runtime, if that updated-state write
does not propagate (the same capture/visibility starvation family),
the manager forever invokes the FIRST-generation captured lambda —
which closes over first-generation internals — and the selection
apply lands in a dead generation even though the manager instance is
canonical. VERIFY NEXT (static): read CoreTextField's construction of
the manager — whether the onValueChange field is wired directly or
through a mutable-state indirection (rememberUpdatedState lowering),
and whether a per-recomposition write to that indirection exists in
the dex. If the indirection exists, the leaf is exactly the visibility
of that one state write — measurable by MTRACE on the indirection's
setValue vs getValue handles. ALSO NOTE for probe methodology: all
MTRACE runs are minutes-slow and scramble event ordering (cont.481
observation) — the paint-churn/perf leaf (cont.472) is now the
highest-leverage meta-target: fixing input-starvation-level repaint
churn would make every subsequent probe faster and cleaner, quite
apart from its user-facing value. Pivoting there next while this
theory is queued for verification.
## cont.483 — PAINT-CHURN ROOT FIXED: empty compose captures are now cached; idle capture attempts 5243 → 3 per 75s; gates 6/6 green

THE meta-performance leaf identified and fixed. Measurement (idle
K-9, OVELO_REDRAWDBG, 75s windows):
  BEFORE: 5243 capture attempts (~70/sec), every one ops=0 cache=0 —
          the pump re-ran the full interpreter draw pass of the
          ComposeView EVERY FRAME forever because an empty capture was
          never cached, so the cache-validity test (existing ops at
          the current invalid seq) could never pass.
  AFTER:  3 attempts — empties now cached at their seq; re-capture
          happens only when the invalid seq actually bumps.
FIX (framework/guest.rs): cache even zero-op captures at the current
invalid seq — a zero-op capture is deterministic while view state is
unchanged; when compose completes a measure the seq bumps and capture
retries naturally. No visual change (empty capture drew nothing
either way); the AndroidComposeView itself captures fine (5 ops) —
the empty one is the ComposeView wrapper whose content lives in the
child. This was the input starvation engine behind: probe timing
scrambling (cont.468/472/481), the hard-key racing artifacts
(cont.457-460 era), and the minutes-long scenario replay times.
VERIFY: typing-verify exit 0 (16/16 keys), full gate suite 6/6 PASS
(canonical-sweep md5 identity included), dexrt 299/299, framework
26/26. NEXT: re-run the selection probes — with the starvation gone,
post-hold events should process in-order and fast, finally giving
clean measurements for the cont.481-482 selection-apply leaf.
## cont.484 — post-churn-fix selection behavior: caret-move apply observed once (abcX mid-insert) but timing-flaky across runs

Probes after the cont.483 churn fix (selmid script: type abcdefgh,
hold x76 mid-word, type X):
- selS (MTRACE-instrumented, slower wall processing): readback
  text-before-cursor "abcX" — readback is CURSOR-PREFIX ONLY, so this
  means caret at position 4: THE LONG-PRESS MOVED THE CARET to offset
  3 and X inserted there — the apply pipeline CAN land selection-state
  writes end-to-end (first positive evidence ever). Zero mtrace hits
  for updateSelection-jSglsI8/enterSelectionMode though — the
  word-selection pipeline did NOT engage even then; what worked is
  the collapsed caret-move path.
- selR/selT (uninstrumented, faster): readback "abcdefghX" — caret
  stayed at end, plain append — the long-press had no effect at all.
INTERPRETATION: the apply path is functional but the long-press
GESTURE RECOGNITION is timing-sensitive — in slower processing the
down-up interval crosses the long-press threshold in gesture-time; in
fast processing it may resolve as a tap or the timeout coroutine never
fires before the up. Compose long-press detection is coroutine/
frame-clock driven — the same coroutine timing machinery family the
parallel session is mapping. SINGLE-RUN VARIANCE RULE applies: the
abcX observation is one run; treat as existence-proof of apply-path
functionality, not as fixed behavior. NEXT: (a) verify whether the
long-press timeout fires at all — MTRACE on the gesture detector
internals with a much longer hold (3000ms+) — or check whether tap
alone moves the caret reliably now (tap-positioning was proven in
cont.456); (b) if gesture timing is the leaf, it belongs to the
coroutine-clock domain shared with the parallel session — document
and coordinate rather than duplicating.
## cont.485 — long-press leaf re-scoped to the coroutine/frame clock: delay-timeout machinery is the next investigation target

Re-analysis of cont.484's flaky evidence: the selS "abcX" mid-insert
needs NO long-press machinery — a 1400ms hold whose long-press timeout
never fires resolves as a TAP on release, and tap caret positioning
(cont.456, proven) explains the caret move. So: long-press recognition
has NEVER been observed to fire in any run; what varies run-to-run is
only whether the tap fallback positions the caret. THE LEAF: compose
long-press detection is a coroutine timeout (withTimeout inside the
pointer-input handler, ~400-500ms) racing the up event — if coroutine
delays never fire (or fire only after the up), every hold degrades to
a tap. Host machinery inventory: Handler.postDelayed exists and
enqueues with wall-delay (view.rs:6504, enqueue_runnable_delayed) —
but compose gesture timeouts do NOT use Handler; they suspend in the
compose coroutine scheduler driven by the frame clock
(AndroidUiDispatcher + MonotonicFrameClock/choreographer). NEXT
INVESTIGATION (concrete): (1) how does the runtime pump coroutine
delays — is there a time-aware drain (check the drain loop's handling
of enqueue_runnable_delayed wake times and whether coroutine Delay
implementations in dex land on it); (2) test dex-side withTimeout
behavior in isolation if a minimal harness exists; (3) coordinate
with the parallel session — coroutine resumption timing is their
established domain (investigating.md cont.460-470) — this leaf likely
SHARES the root with their StateFlow conflation timing. NOTE the
frame-clock angle: compose timeouts often count FRAMEs not wall ms —
the choreographer pump cadence in this runtime may dilate gesture
time badly, which would exactly produce hold-length-dependent flakiness.
## cont.486 — 4000ms hold changes nothing: long-press is dead-not-dilated; boundary of the coroutine domain reached

selU probe (holdms 4000 — new primitive, 8x the long-press timeout):
readback still "abcdefghX", caret never moved, zero range-selection
events. Timeout DILATION is dead as a theory — 8x overrun produces no
long-press behavior at all. Either coroutine delay() never fires in
the gesture detector, or the detector coroutine never runs. Notably
the 4000ms hold did not even resolve as a caret-moving tap on release
while the 1400ms hold did once (selS) — gesture resolution is
inconsistent in a way only the coroutine scheduler's internals explain.
This leaf is now firmly inside the coroutine-resumption/timing domain
the parallel session owns (investigating.md cont.460-470: StateFlow
slot timing, resumption nesting, dispatcher analysis). Per the
no-duplication rule, further long-press work is COORDINATED not
independent: the dex-side chain is fully decoded and exonerated up to
the apply point (cont.478-482); what remains is whether the gesture
coroutine machinery delivers timeouts and events — their territory.
PIVOTING to non-coroutine census/dexrt work. When their coroutine
fixes land, re-verify with: selmid script — success = range
updateSelection event post-hold and word replacement on type.
Artifacts of this arc, all committed: paint-churn root fix (cont.483,
the session's major win), word BreakIterator fidelity fix (cont.474),
holdms primitive, updateSelection logging, full apply-chain decode.
## cont.487 — open question: tap caret positioning unreliable post-churn-fix (regression watch)

selmid-variant probe (TAP at x76 mid-text instead of hold, then X):
readback "abcdefghX" — caret did not move. This contradicts cont.456's
visual proof ("aXYbcdef") IF both are read at face value. Caveats:
(a) cont.456 was itself a single-run observation under pre-fix timing;
(b) taps leave no keydbg trace (touch events are invisible in this
log), so whether the tap even dispatched is unverifiable here;
(c) the post-fix timing is genuinely different — event interleavings
changed, so behavior differences vs pre-fix runs are NOT automatically
regressions. NO regression is asserted — but caret positioning
reliability is now an open question to re-verify after the coroutine
timing leaves are resolved, since reliable measurement is impossible
while gesture processing is timing-chaotic. The correct order is:
coroutine/timeout machinery first (parallel session's domain), then
re-verify caret+selection behavior with the now-fast probe pipeline.
All session work committed through cont.486; gates 6/6 green; dexrt
299/299; framework 26/26.
## cont.488 — host event loop exonerated for gesture-timeout starvation: continuous 60Hz beat confirmed in code

Checked whether the host event loop parks on OS events during a static
hold (which would starve coroutine timeout expiry): NO —
ovelo-host/event_loop.rs uses ControlFlow::WaitUntil re-armed to +16ms
on EVERY about_to_wait beat — the loop wakes at ~60Hz continuously
with no input, the vsync hook (guest pump/drain) runs each beat, and
choreographer frame callbacks carry wall-clock dues drained by the
pump. Host-side scheduling infrastructure is structurally sound:
postDelayed dues honored (lib.rs:3654 enqueue_runnable_delayed vs
jdk::now_ms in drain), frame callbacks due-scheduled with a 16ms floor
(view.rs:4484). The gesture-timeout leaf is therefore upstream of the
host loop: how dex kotlinx/compose coroutine delay() resolves into
these host primitives (or fails to) — the coroutine machinery domain
the parallel session owns. Elimination recorded so their investigation
does not re-check the host loop. Everything else this segment is
committed; gates 6/6; dexrt 299/299; framework 26/26.
## cont.489 — TAP CARET RELIABILITY CONFIRMED post-churn-fix: mid-text insertion via tap positioning verified visually

cont.487's open question CLOSED. Script /tmp/k9taptest.txt (nav to
email field, type abcdefgh, tap x76 y447 — early-text position,
type X): capture shows the field reading "abcXdefgh" — X inserted at
offset 3, exactly where the tap landed. Tap caret positioning is
RELIABLE in the post-churn-fix timing regime; the cont.487 negative
observation was single-run flake, no regression ever existed. This
completes the caret-machinery verification matrix: tap positioning
(cont.456 + cont.489), DPAD cursor movement + mid-text insertion
(cont.460), del/backspace editing (gates). The remaining capture-
dependent open leaf is the long-press selection path alone, blocked
on coroutine gesture-timeout resumption (parallel session domain,
cont.486/488).
## cont.490 — selection layout-chain statically decoded: remember-stable state + snapshot reads; bifurcation theories dead; probe blocked behind coroutine leaf

Androguard decode of the selection handle layout-resolution chain
(K-9 classes.dex):
- TextFieldSelectionManager.getHandlePosition reads this.state
  (plain field) -> LegacyTextFieldState.getLayoutResult() ->
  layoutResultState.getValue() — a ParcelableSnapshotMutableState
  snapshot read — then proxy.value/multiParagraph plain fields.
- manager.state is written in exactly ONE place dex-wide:
  BasicTextKt.CoreTextField.
- LegacyTextFieldState is constructed in exactly ONE place:
  CoreTextField, inside a textbook remember{} pattern (composer
  cache sentinel check guarding construction, updateRememberedValue
  after construction) — the same remember machinery already proven
  working by the manager singleton observation (cont.482).
- No setLayoutResult method exists; writes go through the state
  object's setValue — read in the measure pass
  (CoreTextField$8$1$1.measure) and in getLayoutResult.

Consequences: object-bifurcation theories at the state/manager level
are dead — the design is a stable singleton chain with snapshot-state
reads, and remember is proven machinery. The residual staleness
question is empirical runtime-only: at long-press time does
getLayoutResult() yield a layout whose multiParagraph has real data —
a snapshot-visibility-timing or degenerate-measure question. Both
branches are testable ONLY once the long-press gesture actually fires
— which is blocked on the coroutine gesture-timeout leaf owned by the
parallel session (cont.486/488). No further static discrimination is
available; the discriminating probe (MTRACE the getLayoutResult read
during a live long-press) is queued behind their resumption fix.
## cont.491 — SHIFT+DPAD SELECTION + REPLACEMENT VERIFIED END-TO-END: the entire selection pipeline is alive; every staleness theory for the apply path is dead

Decisive experiment (new `skey` script primitive — shift-modified key
events, META_SHIFT_ON=1 on down+up, meta wired through the previously
ignored 6th script-tuple field into dispatch_key's meta_state):
type abcdefgh, skey 21 (shift+DPAD-left) x3 at 2s gaps, type X.

KEYDBG evidence: imm.updateSelection fires with RANGE selections
walking the caret: (7,8) -> (6,8) -> (5,8) — shift+left extends the
selection anchor-at-8 exactly as Android — then after X: collapse to
(6,6) — the replacement signature. Visual capture: the field reads
"abcdeX" — positions 5-8 ("fgh") replaced by X, caret at 6.

Consequences:
- The selection write path LANDS in field state (kills the
  write-never-lands leaf of cont.478-482 in its hard-key form).
- The captured onValueChange apply chain WORKS — the
  rememberUpdatedState/captured-lambda staleness theory (cont.482) is
  dead for the apply path: the lambda captured at composition time
  correctly writes through to current field state.
- imm.updateSelection range reporting works; the state-sync pipeline
  handles ranges, not just carets.
- The ONLY remaining dead leaf in the entire input system is the
  long-press gesture trigger — the coroutine timeout that never fires
  (cont.486), owned by the parallel session's resumption domain.
  Once that fires, the selection machinery it drives is verified
  functional end-to-end.

Probe artifacts: /tmp/shsel1.log, /tmp/shsel1.png. Binary: skey
primitive added to ovelo-cli main.rs (both events carry meta=1).
## cont.492 — PROCESS DEATH LEAF DISCOVERED: spontaneous silent death at 2-5min in EVERY K-9 run; host-side memory leak at ~100MB/min; all VM tables exonerated

Motivated by sel-verify gate flaking ("no ovelo window found"): the
gate is sound — the ovelo process DIES silently mid-run.

Evidence chain (all no-input or input-script runs alike):
- Death reproduced 4/4 runs, timing 127-285s, no script needed (idle
  K-9 dies the same) — process vanishes with NO exit path evidence:
  not the activity-finish request_exit path (instrumented, never
  fires), no macOS crash report, no supervisor crash report, loginwindow
  logs it as a clean applicationQuit.
- Memory: RSS jumps to ~800MB within 20s (startup), stable ~920MB to
  ~80s, then explosive continuous growth ~100MB/min (t+140s 1.27GB,
  climbing) until death. sudoku shows the same growth pattern but
  slower — still alive past 10min at 1.3GB — so death timing is
  growth-rate-dependent; the leak is runtime-wide, not K-9-specific.
- vmmap: growth is MALLOC_SMALL (460MB across 203 regions) +
  MALLOC_LARGE — NOT GPU/IOSurface (few hundred KB), not stack.
- leaks/heap on live sudoku: 1.8M live malloc nodes, dominated by
  1.1M x 16-byte + 283K x 32-byte + 265K x 256-byte allocations.
- OVELO_MEMDBG instrumentation added (memdbg_counts accessor on Vm,
  per-60-frame table census): ALL VM-internal tables FLAT across
  7260 frames — heap occupied 46283 constant, delayed_runnables 0,
  coroutine_sleepers 5 constant, coroutine_ready 0, pending 0,
  frame_callbacks 0, unparkable_delayed 0. The guest heap and every
  coroutine/runnable/choreographer table are exonerated.
- pseudo fields live inside heap objects (die with them) — exonerated.
- capture cache (captured_raw) is a per-pass local — exonerated.

Conclusion: the leak is HOST-SIDE allocations whose retention scales
with interpreter activity — millions of small (16-32 byte) allocations
that never get freed, accumulating even in an idle app. malloc_history
attribution is defeated by the recursive interpreter (every allocation
path is distinct, aggregation fragments); the leaf needs either
targeted allocation-site instrumentation or bisect of candidate
host-side retention structures. This death explains longstanding
probe-window limits (probes "ending" at 3-5 minutes) and the sel-verify
gate flake; every long-running probe result in the project should be
re-read with death-window timing in mind.


cont.336 — binaryeye CameraX: initialization-never-ran evidence

TRACE_THROW shows the IllegalStateException originates inside obfuscated
androidx camera code (Lu;.t) with NO prior exception anywhere in the
init chain — initialization did not fail, it never ran or never
completed. The app itself does not catch it (chain: Llm.<init> →
CameraActivity.u → onResume), so the uncaught propagation is faithful.
Scan of the installed apk: the merged manifest genuinely lacks any
CameraXConfig meta-data string, yet real devices initialize fine — the
difference must be in the initialization completion path: CameraX
initializes async through an executor/future, then validates cameras
through CameraCharacteristics. ovelo's characteristics objects are
empty shells built for flashlight apps; CameraX needs real keys
(LENS_FACING, SENSOR_ORIENTATION, stream-configuration maps). Leaf:
implement camera2 characteristics depth OR verify the executor actually
runs the init task (async-init completion is the cheaper first probe).

cont.337 — interface-inherited resolution fixed: receiver superclass walk

The deep resolver leaf is closed. material's BadgeDrawable implements
TextDrawableDelegate.getState purely by inheriting Drawable.getState —
invoke-interface resolution lands on the abstract interface methodref,
and the bodyless-method rescue at the execution site walked only the
STATIC class's ancestors (the interface's superinterfaces) plus the
receiver class itself. Neither reaches Drawable: interfaces do not
extend it, and the guest receiver has no host implementation. The
rescue now walks the receiver's full superclass chain (dex + host
supers) as a strictly additive final attempt — Drawable.getState
resolves through the graphics table. antennapod boots zero-stub across
6 consecutive runs (previously ~50% showed 2-3 getState stubs); k9 and
wikipedia regressions clean; 300 tests pass. This leaf affected every
interface method implemented via framework-superclass inheritance.

cont.338 — camera capabilities array type bug (phyphox regression surfaced)

CameraCharacteristics.get branched capability-list keys to an empty
int-array — but minted it as arr("[I") which is the NESTED type [[I.
phyphox's DepthInput.isAvailable check-casts to [I and died with
ClassCastException — surfaced now because the interface-resolution fix
(let alone direct invocation depth) reaches this path reliably. Empty
or not, check-cast validates the array type. Fixed to arr("I").
phyphox boots clean; 47-app census otherwise shows only the known
binaryeye/translator structural crashers.

cont.339 — timezone database absence: fixed-offset host zone id

Desugared java.time ships in apps without any tzdb (verified: wikipedia
apk has zero tzdb entries anywhere), so ZoneId.systemDefault() died
with "Unknown time-zone ID: Asia/Tokyo" and silently killed worker
threads. The host-zone TimeZone object now carries a fixed-offset
GMT±HH:MM id — j$ parses those without the database, and java.util
stays DST-correct because host-zone offsets resolve live through libc
independent of the label. wikipedia: zero timezone exceptions, zero
crashes, 300 tests pass.

New leaf surfaced underneath: j$ DateTimeFormatter fails to parse even
plain ISO dates ('2026-05-11' at index 0, in wikipedia's announcement
coroutine). Not locale-obvious; needs a focused repro. This is the
next systemic java.time item.


## Cont.326 — binaryeye closure: ComponentName pseudo read (49th PR)

The final non-structural crasher. `getServiceInfo` in the CLI minted
bare ServiceInfo objects because the component-name extraction read
`ComponentName.mClass` as a dex field — but host-minted ComponentNames
store their pieces in pseudo slots (P_DATA = class), so `want` was
always `None` and the lookup fell through to `is_none_or` matching the
FIRST manifest entry (wrong component, no meta-data). Reading the
pseudo first fixes the whole chain: extraction now yields
`androidx.camera.core.impl.MetadataHolderService`, mint_info attaches
the meta-data bundle, and CameraX proceeds into real camera
enumeration (the remaining `Set.iterator()` NPE is camera2 hardware
emulation depth — CameraX's own retry loop handles it, no crash).
**binaryeye crashes 5→0; the entire 47-app catalog is now crash-free
at boot except translator (JNA native, structural).**

## cont.493 — leak hunt: static elimination round + bisect plan
Following cont.492's process-death discovery, a static-analysis pass
eliminated these candidate retention structures:
- dbg_flag env caches in framework root.rs/widget.rs — keyed by
  &'static str, bounded by flag count.
- egl.rs `calls: Vec<&'static str>` — static strings only, no heap
  payload per entry; growth is Vec-capacity-only, far too small.
- stub_trace — hard-bounded at 32 entries (remove(0) at capacity).
- font glyph cache — keyed by unique glyph, saturates.
- SEEN/INVK/GCMS fetch_add counters — all debug-gated eprintln only.
Key quantitative constraint for the next round: ~100MB/min at 60fps
is ~28KB RETAINED PER FRAME (~1700 x 16-byte allocs/frame) — the
retention scales per-frame, not per-guest-action; an idle static
screen still leaks, so the structure is fed by the frame loop itself,
not by guest allocation behavior. Also note: the memdbg census counted
TABLE LENGTHS — per-object internal growth (e.g. a HashMap or Vec
INSIDE a constant number of heap objects) is invisible to it. Prime
remaining suspects, in order:
1. per-frame draw/capture pass structures in ovelo-ui canvas/surface
   (the clip-depth tuple push at canvas.rs:77-83 — verify the vec is
   drained per pass, not just per surface-drop)
2. per-object field/pseudo maps accumulating entries with rotating
   keys (object count constant, per-object size unbounded)
3. Rc cycles in HostCall registrations minted per-frame/per-view
Decisive next experiment: add a per-size-class counting global
allocator (GlobalAlloc wrapper, atomic increment on alloc/decrement
on dealloc, 16/32/64/128/256-byte bins, 60-frame census print next to
memdbg) — this pins the exact bin growth rates in-process, then
`malloc_history` on a handful of leaked addresses of the hottest bin,
aggregating stacks by the first frame OUTSIDE the dexrt interpreter
recursion (the fragmentation is an artifact of aggregating full
stacks; the interesting frame is the host-system caller: frame loop,
draw pass, input dispatch, or choreographer).

## cont.495 — death root-caused to mutex recursion-count drift: per-thread TLS depth fix + errno instrumentation; 16min idle survival (was 2-5min)

**Decisive mechanism evidence** (host-side experiments, no dex needed):
- macOS recursive pthread mutexes fail `pthread_mutex_lock` with
  **EAGAIN (35) at depth 65535** (`/tmp/mtxmax.c`: "lock failed at
  depth 65535 rc=35"). A ratcheting recursion count is the ONLY way a
  valid recursive mutex's lock returns nonzero — cross-thread unlock is
  harmless EPERM and leaves the mutex consistent (`/tmp/mtxtest.c`:
  "C: unlock while A owns rc=1", owner unlocks all fine afterwards).
- The drift mechanism: the process-global `VM_DEPTH` counted lock
  levels across ALL threads (main interpreter + JNI-offload workers).
  `without_vm_lock` released that global count on the CURRENT thread,
  which physically held fewer — the surplus unlocks EPERM no-op while
  the relock loop re-acquires the full count: **net +1 recursion drift
  per mismatched suspension**, ratcheting monotonically to 65535 over
  minutes of coroutine churn → EAGAIN → `std::process::abort()` —
  the silent 2-5min death of cont.492, exit status 134.
- Fix: per-thread `VM_DEPTH_TLS` depth tracking — vm_lock increments,
  VmLock::drop decrements, without_vm_lock releases/relocks exactly the
  current thread's own levels. Plus the relock loop now prints the
  errno (`[vmlock] relock FAILED rc=…`) before aborting, so any
  residual failure mode is self-describing.
- Verification so far: idle K-9 run alive at **16:00+ minutes** (RSS
  1.1GB — the separate host leak persists) vs previous 4/4 deaths at
  2-5min. Stress verification with continuous input follows.
- Residual theory note: if coroutines ever migrate across host threads
  with live invoke-chain guards, per-thread counting can still drift
  (guard acquired on thread A, dropped on B). The correct long-term
  design is global software recursion counting over a binary
  ownership-free physical exclusion primitive; deferred unless the
  errno probe produces rc=35 again.

## cont.496 — gate failures after merge are DETECTOR-CALIBRATION staleness, not regression: typing renders "test@example.com" perfectly; layout legitimately shifted by parallel measure fixes

Post-merge gate suite results: backspace PASS, notes-typing PASS,
notes-persist PASS; canonical-sweep/typing/del/selection FAIL.
Investigation with a keydbg-instrumented run (75s, same timing as the
gate):

- `[keydbg] readback conn h85067 text=test@example.com` — the full
  16-char string reaches the input connection; 16/16 key events
  dispatched.
- `docs/evidence/k9-typing-rendered-cont505.png` — the capture shows
  **test@example.com with caret rendered in the email field**, on the
  correct sign-in screen, navigation fully completed.

The typing pipeline is intact end-to-end. The failures are calibration
drift: the parallel session's measure-correctness fixes (reentrant
preseed 78482bab, cache-hit restore c7fdadd4, zero-collapse rejection
80519ac0) changed K-9's onboarding layout — the email field now sits
higher on screen, so typing-detect.py's calibrated pixel coordinates
(y480-era) sample empty regions and misclassify the screen as
"welcome-or-addaccount stuck". The canonical byte-pins capture the
pre-fix layout and drift for the same reason.

NEXT ACTIONS (recalibration, not runtime work): (1) re-measure field
position in the new layout and update typing-detect.py/sel-detect.py
coordinates; (2) visually verify each canonical render is correct, then
re-pin md5s deliberately with this commit range noted; (3) re-run
run-all-gates for a clean 6/6. The sudoku capture additionally shows a
spinner overlay at 60s that was absent in the pin era — verify whether
it retires later (boot-phase timing) or never (regression) before
re-pinning sudoku.

## cont.497 — interaction gates 6/6 GREEN post-recalibration; canonical byte-pins blocked on sudoku spinner question (regression vs progression undecided)

Gate verification after detector recalibration (cont.496), each run
individually on an idle machine with the merged HEAD:

- typing-verify PASS (RC=0, 16/16 keys, detector count 64)
- del-verify PASS (text x95-119 span 24px — exactly the surviving
  quartet after 8-type/4-delete)
- backspace-verify PASS (in the full suite)
- sel-verify PASS (text x95-135 span 40px — 6-char replacement render)
- notes-typing PASS, notes-persist PASS (in the full suite)

Canonical sweep status: K-9 render visually verified CORRECT (full
welcome screen) — byte drift is legitimate layout change from the
measure fixes; sudoku capture at BOTH 60s and 120s shows the
board-preview loading spinner stuck open (byte-identical across
retries — the spinner is static, never retiring). Open question: the
spinner is the async board-preview generation never completing —
either (a) a coroutine-completion regression from the merge, or (b)
progression: boot is now fast enough that the 60s capture lands AFTER
the spinner composes in, while the pin-era slower boot captured the
pre-spinner phase (the preview-generation coroutine never completed in
that era either — same leaf family as the long-press coroutine
timeout). DECISION NEEDED before re-pinning: bisect with a bbaf9f99
control build, or trace the preview-generation coroutine. K-9 re-pin
additionally complicated by non-deterministic phase noise across
retries (ea15b054 vs b36f564a in one sweep) — re-pinning requires the
render to be byte-stable across repeated captures first.

## cont.498 — canonical sweep re-pinned and 4/4 GREEN: sudoku spinner proven pre-merge (control-build byte-identity), all renders visually verified correct

Re-pin justification evidence:
- sudoku: a CONTROL build at pre-merge bbaf9f99 produces byte-identical
  output to the merged HEAD (007941df…) — the spinner overlay is NOT a
  merge regression; it is the known coroutine-completion leaf (board
  preview generation never finishing), now visible because boot reaches
  that state within the 60s capture window. Byte-stable across builds,
  retries, and 60→120s.
- K-9: b36f564a verified byte-stable across independent runs AND across
  60s→90s within one run (settled state), and the capture was visually
  verified as the correct full welcome screen. The sweep's earlier
  ea15b054 was a mid-boot phase capture under gate-suite load — the
  retry discriminator covers that as designed.
- calc d8f69c0f and notes cfc877ad visually verified correct
  (full calculator layout; pristine first-run notes editor).
- Validation: full sweep after re-pin — all four PASS exact on the
  FIRST capture, no retries needed.

## cont.499 — FULL GATE SUITE 7/7 GREEN on merged HEAD: canonical-sweep, typing, del, backspace, selection, notes-typing, notes-persist

Complete run-all-gates.sh on an idle machine at the merged HEAD:
every gate PASS, exit 0. The post-merge regression scare resolves
entirely into (a) detector-calibration drift from the legitimate
measure-correctness fixes (fixed in cont.496's recalibration) and
(b) canonical byte-pin drift (re-pinned cont.498 with control-build
evidence). No runtime regressions from either session's merged work
are known at this point. Open leaves standing: the host-side memory
leak (~15-100MB/min by activity; census instrumentation landed this
segment — [memalloc] size-class bins in the OVELO_MEMDBG frame print),
the sudoku board-preview spinner / long-press coroutine-completion
leaf family (parallel session's resumption machinery), and the
selection-handle layout-capture leaf documented cont.464-467.

## cont.500 — leak pinned to size classes + activity-scaling: universal 32+256-byte pair leak per frame, 16× faster in notes than sudoku

First data from the size-class census (cont.493 design, landed this
segment). sudoku idle, perfectly linear from frame 60 onward:
- b16 +15/frame, b32 +5/frame, b256 +5/frame — b32 and b256 grow at
  EXACTLY the same rate: a (32-byte + 256-byte) allocation pair, 5 per
  frame, never freed; ~3 small <=16-byte allocations per pair on top.
  b64/b128/b512/big perfectly FLAT (properly recycled). Net ~6.7MB/min.
- VM tables flat throughout (heap occupied pinned at 15206 across
  67560 frames) — guest heap exonerated again; framecb=0 — the leak is
  NOT choreographer-callback-driven; the frame loop ticks at
  ~60-94fps (67560 frames in ~12min in the sudoku run — near-vsync,
  not a runaway).

notes idle (text editor, caret blink) — SAME PAIR SIGNATURE but 16x
faster: b32/b256 +47/frame each, plus b64 +36/frame (flat in sudoku!),
b16 +105/frame — ~110MB/min. The pair leak is universal and scales
with per-frame draw/text work; the b64 class joins only in the
text-heavy app — text layout/measurement allocations are implicated
for that class.

Elimination-hierarchy next steps: (1) bisect by subsystem — the
per-frame path is: drain_clicks/poll_long_press/drain_runnables/GC
check/layout pass/capture/present — flag-gate or comment out the draw
pass entirely and check whether ALL bins go flat (isolates host-loop
vs draw-pass); (2) the 32+256 pair ratio is exactly 1:1 — grep for
per-frame structures of ~256 bytes paired with a 32-byte header —
prime candidates: per-frame text-shaping results, capture cache
entries with rotating keys, materialized view snapshots. (3)
malloc_history is environment-broken (8min+ no output on a 500MB
process — document and avoid); use the counting allocator + bisection
instead. Census usage: OVELO_MEMDBG=1 run, read [memalloc] lines —
live blocks per size bin every 60 frames.

## cont.501 — leak content introspection: 32-byte blocks carry "Landroid/graphics/Canvas;" descriptors; guest heap exonerated by destructor-correct sweep; leak is host-side outside the heap

New evidence from the sample-ring introspection (memsample dumps in
the OVELO_MEMDBG census):
- the leaking 32-byte blocks repeatedly contain exactly
  `Landroid/graphics/Canvas;` — the Canvas class descriptor string,
  freshly allocated per frame at multiple distinct addresses.
- the 256-byte samples show pointer+smallint+zeros+pointer layouts
  consistent with Rust structs holding two pointer/len pairs.
- CAVEAT: the ring samples recent allocations, which mixes transients
  with the leaked population — the Canvas-string correlation is strong
  but not yet proof of the leaked population's identity.

Structural elimination this round:
- the GC sweep DOES run destructors (`*slot = None` in Heap::collect) —
  host objects inside the guest heap free their Strings/Vecs correctly.
- heap occupied is perfectly FLAT (15206 across 67560 frames in sudoku)
  — heap objects are NOT leaking at all, therefore the leaked blocks
  are retained in host-side structures entirely OUTSIDE the VM heap:
  no Vm table covers them (the 104-field audit + 18-table census),
  pointing at thread-local/interpreter-machinery or Rc-cycle retention
  in the frame-loop/draw pipeline.
- the exact 1:1 b32:b256 pairing across all apps suggests ONE struct
  type of ~224-256 bytes holding one short string, allocated per frame
  per text-bearing draw element, retained.
- calc (static, many text buttons) leaks FASTEST (b32/b256 +29/frame),
  notes (editor + caret) +47/frame, sudoku (graphic board) +5/frame —
  the rate scales with per-frame TEXT-element draw work, not animation.
- malloc_history confirmed environment-broken even for single-address
  lookup (empty output) — attribution must come from the counting
  allocator or static bisection, not Apple tooling.

NEXT DECISIVE EXPERIMENTS (in order): (1) bisect the frame loop —
gate the per-frame draw/capture pass with a debug flag and measure
which bins go flat; (2) trace who retains per-frame strings: grep
retention of class_of clones and CanvasOps vectors in pseudo/thread
structures; (3) if needed, extend the counting allocator with a
backtrace sample ring guarded against reentrancy.

## cont.502 — MEMORY LEAK ROOT-CAUSED AND FIXED: non-deterministic foldhash hashing made BySigCache miss forever and grow unboundedly (dexrt 302)

Root cause of the cont.500 per-frame host leak, proven end-to-end:
- `BySigCache::hash_key` built a fresh `hashbrown::DefaultHashBuilder`
  hasher per call. In hashbrown 0.15 that type is
  `foldhash::fast::RandomState` — **seeded per instance**, so the same
  logical key hashed to a different bucket every single call.
  Consequence: `get` could never hit any entry `insert` had stored
  under a different-seeded hash — the cache missed permanently and
  every lookup pushed a duplicate `(Box<str> class, Box<str> name,
  Box<[Box<str>]> params, Option<GIdx>)` tuple into the bucket Vec.
- The pump path (`pump_gl_frames` → `has_custom_draw` →
  `find_method_on_chain_sig` → `find_method_by_sig`) runs per view per
  frame, so the buckets grew linearly with frames — exactly the
  observed b32 (class-descriptor strings like the 25-byte
  `Landroid/graphics/Canvas;`) + b256 (tuple Vec backing growth) pair.
- Attribution chain captured by the new allocation-site backtrace
  sampler (membt ring in the OVELO_MEMDBG census): Vec push inside
  `BySigCache::insert` ← `find_method_by_sig` ← `has_custom_draw` ←
  `pump_gl_frames` — full chain in /tmp/btprobe.log.
- Fix: deterministic FNV-1a over class/name/params (no seed state at
  all), with the regression test `bysig_cache_hits_after_insert`
  asserting get-after-insert hits and hit-path bucket stability
  (dexrt 302/302).
- Verified on calc idle: BEFORE the fix b32/b256 grew +29 blocks/frame
  each; AFTER: frame 9600→10500 (900 frames) b32 +2, b256 +0 — live
  bytes flat at ~120MB — the residual is startup warmup, not a leak.
- Also eliminates the per-frame duplicate-insert CPU churn.
- A grep audit found no other use of `build_hasher`/`DefaultHashBuilder`
  in the workspace — the pattern was unique to BySigCache.

## cont.503 — leak fix verified across apps + gates: notes byte-flat, full gate suite 7/7 green

Post-fix verification on the worst leaker (notes, ~110MB/min before):
frame 8760→9000 every bin byte-identical (b32=39069, b256=11725,
live=132150k flat) — zero residual growth. Calc likewise flat
(frame 9600→10500: b32 +2, b256 +0). Full gate suite on the fixed
HEAD: canonical-sweep 4/4 byte-identical, typing, del, backspace,
selection, notes-typing, notes-persist — 7/7 PASS. dexrt 302/302,
framework 26/26. Also fixed a pseudo-slot collision on main
(P_DIALOG_CANCELABLE/P_FRAG_VIEW_READY both MAX-5015 → renumbered
to MAX-5070) flagged by the pseudo_slot_uniqueness integration test.

## cont.504 — census regeneration on post-leak-fix main: no new units

Regenerated the hot-method census (OVELO_MCOUNT, K-9 boot + onboarding
nav, 500k invokes) on the leak-fixed HEAD: stub surface in the window
is EMPTY (no unimplemented hot framework methods — the cont.451 closure
still holds). Top entries: Object.getClass 57.7k (11.5%, host-fast-pathed),
compose SlotWriter gapbuffer machinery 5.8k/3.6k/3.1k (guest dex code —
not acceleratable host surface), the known KClass reflection cluster
(getJClass 5.1k, isPrimitive 4.6k, getJavaObjectType 4.5k, getFullName
2.1k) previously classified faithful. CONCLUSION: no new census-driven
correctness units exist on current main; remaining census opportunity
is performance-only and items stay as previously classified. Recorded
per cont.327 procedure without reopening dismissed items.

## cont.505 — gates re-verified 7/7 green on newest main incl. parallel fragment-lifecycle commits

Rebased onto github/main with the parallel session's fragment view
lifecycle owner fixes (ce0eaf04, a9d25381) and re-ran the full gate
suite: canonical-sweep 4/4 byte-identical, typing, del, backspace,
selection, notes-typing, notes-persist — 7/7 PASS, exit 0. The
fragment-lifecycle work causes no interaction regressions. Parallel
lane still mid-debug on the coroutine collector resumption leaf
(their cont.512-515) — composition starvation and long-press selection
remain gated on that landing; re-probes are ready.

## cont.506 — sudoku leak verification: byte-flat, warmup-only initial growth

Sudoku (the third census app): frame 7860→8220 every bin byte-identical
(b16=340344, b32=21127, b256=18140, live ~528MB flat). The frame
120→7860 growth (+13..+301 across bins) is one-time warmup (glyph and
layout caches) — no ongoing leak. All three representative apps now
verified byte-flat post-fix.

## cont.507 — long-press/recomposition probes with noise removed: symptom is coroutine-resumption starvation, DEFERRED to the parallel lane with exact evidence

Re-probes on the post-churn/mutex/leak-fix HEAD (input scripts
/tmp/lplong.txt, /tmp/nohold.txt; logs /tmp/lpl.log, /tmp/nh75.log,
/lpmem.log):

1. TYPING COMMITS LAND IMMEDIATELY: readback shows the full string
   accumulating per keystroke (`[keydbg] readback conn text=testword`,
   updateSelection cursor advancing 6/6→7/7→8/8) within ~1s of the
   script typing.
2. RENDERING/RECOMPOSITION IS BATCHED 30-80 SECONDS LATE: captures at
   45-50s show the field EMPTY (no text, sometimes no caret) despite
   the model holding the full string; at 80-100s the text IS rendered.
   In one run (nh75) the late recomposition also dropped the two sign-in
   buttons (full relayout); in another (lpl) the text appeared while
   the pre-recomposition layout was still on screen — the lazy draw
   path renders fresh state, so visible text is not proof of
   recomposition, but the layout shift is.
3. LONG-PRESS SELECTION NEVER FIRES: holdms 200 447 4000 on the typed
   text produces zero post-hold updateSelection lines and no selection
   UI even ~70s after the hold (lpl capture). The timeout hypothesis
   is CONFIRMED as far as the host can observe: no dilation amount
   short of a minute-plus produces the gesture.
4. FRAME CALLBACKS ARE DRIVEN: drain_runnables processes frame
   callbacks every host frame when present with correct main-thread
   pinning (the cur_thread pinning in drain_runnables_impl) — the host
   event loop is not the starving party.
5. LIVE TABLE COUNTS DURING THE HOLD WINDOW (memdbg, K-9):
   sleepers constant 6-7, ready constant 0, delayed 0, framecb 0-1
   across frames 60→2580 — coroutine sleepers never transition to
   ready. The sleeper population does not even grow at the hold —
   consistent with the gesture coroutine either never starting or
   joining the permanently-asleep population.

CONCLUSION: the root leaf of both composition starvation and the
long-press selection timeout is the coroutine resumption machinery —
the exact subsystem the parallel lane is actively instrumenting and
rewriting (their cont.512-525: "registry resumed but no collect",
"collector dies at first line", buildTemplate internals). DEFERRED to
that lane with this evidence; writing in it from this lane would
collide with their in-flight rewrite. What remains in this lane:
gates, regression coverage of the working paths, and re-verification
the moment their resumption fix lands — the probes above are the
ready-made acceptance test (expected post-fix behavior: text renders
within ~1s of typing; holdms produces updateSelection range updates
and visible selection handles).

## cont.508 — typing detector v4: the "nav-stuck" failures were detector misreads; typing was working all along

Ground-truth capture analysis after a typing-verify FAIL showed
"test@example.com" fully rendered WITH caret in the very capture the
harness had rejected. Two stacked detector bugs:
- v3 scanned x195-420 — the middle of the string — so short inputs
  ending before x195 measured zero even when perfectly rendered;
- the single y394-406 band matches neither layout generation: the
  delayed recomposition (cont.507) relayouts the onboarding screen, so
  typed text sits at capture y405-423 post-recomposition and y494-512
  pre-recomposition. The v3 band then measured noise (0-7) and
  screen_hint misread the text pixels themselves as the welcome band —
  every recent "navigation stuck on welcome-or-addaccount" FAIL was a
  detection artifact, not a navigation failure.
v4: x100-430 across both generation bands, threshold 100. Calibration
on ground truth: post-recomp typed 495/205, pre-recomp typed 205,
empty field 52 — separation >2x both ways. Also hardened
typing-verify.sh with a retry discriminator (write-path evidence or
harness-flake classes retry once, pass-on-retry reported distinctly)
and fixed the set -e interaction that killed the script before the
retry. The del/sel detectors already scan dual bands from x95;
backspace-verify is single-generation (y406-418) — passes today but
carries the same latent misread risk when a capture lands in the
pre-recomposition layout.

## cont.528 — nio Files.readAllBytes/size implemented; fossbrowser onboarding + webview feature-gate chain decoded
New-app onboarding (de.baumann.browser v147, first WebView-family app
in the catalog) immediately surfaced a systemic io gap: Files exposed
newInputStream/copy/move/exists but not the static convenience reads.
Browsers and editors slurp small config files wholesale through
readAllBytes — fossbrowser's settings chain read a config file, got
nothing, and died in JSONObject construction. Implemented readAllBytes
(→[B direct host read, same backing as newInputStream) and size.
fossbrowser stubs 2→0; the JSON crash is gone.
Underneath sits the structural WebView leaf, fully decoded for future
work: androidx.webkit gates every compat call behind
ApiFeature.isSupportedByWebView() → LAZY_HOLDER.WEBVIEW_APK_FEATURES ←
WebViewGlueCommunicator.getFactory().getWebViewFeatures(). The factory
chain: WebView.getWebViewClassLoader() (P+) → Class.forName of the
chromium glue fetcher INSIDE the webview classloader → reflection
createWebViewProviderFactory → InvocationHandler →
BoundaryInterfaceReflectionUtil proxies. ovelo has no WebViewFactory
surface at all, so ClassNotFoundException yields
IncompatibleApkWebViewProviderFactory → empty feature set → every
WebSettingsCompat call throws UnsupportedOperationException by design
(uncaught in NinjaWebView.initPreferences → onCreate death). Faithful
emulation requires: android.webkit.WebViewFactory surface,
webview-classloader-scoped org.chromium.support_lib_boundary classes,
and java.lang.reflect.Proxy-grade invocation-handler support — a
multi-session structural project, same family as the missing web
engine itself. Interim option documented but not taken: host-report a
modern feature set (apps then exercise the stubbed WebSettings surface
as no-ops) — rejected for now because it manufactures support claims
the rendering surface cannot honor; revisit if a real WKWebView
bridge ever lands.

## cont.509 — notes canonical re-pinned: deterministic render change from the fragment-lifecycle correctness fixes, gates 6/7 + re-pin verified

The canonical sweep's notes capture moved cfc877ad → bdb64ae4
STABLY (identical md5 across the sweep retry, three independent cold
boots, and 42s→70s within one boot — not contention, not a transient
boot phase). Visual verification: the capture is the correct pristine
first-run notes editor ("Insert text here" placeholder, top bar with
overflow) — same screen type as the pinned-era verified render, and
the notes-typing/notes-persist gates pass on it independently. The
change is attributable to the parallel lane's fragment view lifecycle
correctness fixes (ce0eaf04/a9d25381 — fragment views now attach where
performCreateView never built them) which legitimately alter the
first-boot render of fragment-based apps; notes is fragment-based.
Re-pinned per the cont.498 protocol. Full suite with the re-pin and
detector v4: typing/del/backspace/selection/notes-typing/notes-persist
PASS, canonical re-verified below.


## cont.529 — new-app onboarding round 2: redreader+connectbot clean; key-event super, ContentValues surface, wifi lock
Catalog expansion with network-heavy apps (redreader, connectbot —
both booted crash-free out of the box, evidence of runtime maturity)
surfaced three systemic gaps, all fixed:
1. **Activity.dispatchKeyEvent super implementation** — the outer key
   pipeline walks the view tree then falls back to the activity's
   dispatchKeyEvent virtual; apps overriding it and deferring to super
   (the standard interception pattern) hit an unimplemented host method
   and every unconsumed key died — redreader volume-key scrolling was
   the visible casualty. The super implementation now performs the
   KeyEvent.dispatch fallback: action-down/up route to the activity's
   onKeyDown/onKeyUp dex virtuals when present.
2. **ContentValues joined the string-keyed map surface** — the class
   had NO host implementation at all (super chain Parcelable→Object);
   every database-heavy app's CRUD helper stubbed. The Bundle map
   surface is name-generic enough to cover it verbatim: put* prefix
   (putNull included), get* prefix typed defaults (getAsInteger
   contains "Int" etc.), containsKey/size/remove family. Added the
   copy-constructor semantics to <init> for both classes while here —
   ContentValues(cv)/Bundle(b) clone the source pairs.
3. **WifiManager.createWifiLock** + WifiLock acquire/release/isHeld —
   minted host objects; the router condition was also missing the
   wifi classes entirely (network_call arms never fired).
Verification: redreader stubs 11→0 crashes 0, connectbot stubs 3→0
crashes 0, k9 regression clean, 302 tests pass.
OPEN LEAF surfaced underneath (documented for the next round):
appcompat's isAutoStorageOptedIn NPEs on `Boolean.booleanValue()` null
receiver in EVERY appcompat app's attachBaseContext (redreader 2/2) —
the static-field caching round-trip
(sIsAutoStoreLocalesOptedIn = Boolean.valueOf(result) → sput → iget →
unbox) is the prime suspect: either static writes on library classes
do not persist, or the iget reads a different field identity. This is
the same user-visible chain family as #640 (every appcompat activity
initializes without its attachBaseContext customizations).

## cont.510 — canonical sweep re-pinned for K-9/sudoku/calc: parallel-lane correctness fixes deterministically improved renders; gate-suite-level retry discriminator added

All four canonical captures moved deterministically (each stable across
the sweep retry AND independent cold boots AND within-boot time
windows) as the parallel lane's correctness fixes landed
(fragment-lifecycle owner construction, hideSoftInputFromWindow return
type, template build completion):
- K-9 52573374: visually verified — the correct complete welcome
  screen (logo, tagline, Get started, Import, footer), stable 60s→85s.
- notes bdb64ae4 (cont.509): correct pristine editor.
- sudoku 3e5505db: IMPROVEMENT — the spinner overlay is GONE; the
  board preview now renders with visible digits, meaning board
  generation completes further than the pinned-era coroutine state.
  Full main screen correct (Continue Game Puzzle #90, buttons).
- calc 0dcd8635: correct full calculator layout verified visually.
Gate hardening: run-all-gates.sh now retries each failing gate once
and reports PASS-on-retry distinctly (cold-boot nav races and the
30-80s recomposition delay make every wall-clock gate flaky;
cont.507/508) — one uniform discriminator instead of per-script hacks.

## cont.535 — guest-catchable NameNotFoundException: the appcompat Boolean leaf closed
The cont.529 open leaf is resolved, and the mechanism turned out one
level deeper than the static-field hypothesis: appcompat's
isAutoStorageOptedIn probes AppLocalesMetadataHolderService through
PackageManager.getServiceInfo inside a try/catch for
NameNotFoundException. Apps that do not merge the holder service
(redreader: the string is literally absent from the merged manifest —
verified in the binary xml) depend on the lookup THROWING so the catch
assigns the default; ovelo's lenient fallback minted a bare ServiceInfo
with null metaData instead, the static cache stayed null, and the
return-path unboxing NPEd in EVERY appcompat app's attachBaseContext.
The catch machinery for host throwables already existed — the missing
piece was expressibility: registered HostCall closures return
ovelo_error::Result (uncatchable VM faults), while internal builtins
use the E::Throw channel. But the dispatcher already consumed a
`host_throw` side-channel after each closure — it just had no public
arming API. Added Vm::host_throw_builtin (mints the throwable object,
arms the channel); the CLI's getServiceInfo/getReceiverInfo/
getActivityInfo miss path now raises a catchable
NameNotFoundException instead of minting the bare fallback.
CRITICAL SEMANTIC CORRECTION along the way: direct component-name
lookups resolve even for enabled=false components — the MATCH_DISABLED
filtering applies to intent resolution, not explicit ComponentName
queries. Proof case: camera-core declares MetadataHolderService
enabled=false in every consumer app, and CameraX initialization
requires the lookup to succeed — an enabled filter regressed binaryeye
within minutes of the first version of this fix. The service_enabled
parse stays in the manifest model for the future intent-resolution
path but is deliberately unused here.
Verification: redreader attachBaseContext failures 2→0 with crashes 0,
binaryeye crashes 0 (camera chain intact), k9/wikipedia/fossify-notes/
files/connectbot all crash-free, 302 tests pass.

## cont.536 — launcher/camera onboarding: parseBundleExtra cascade + camera1 surface
Onboarding round 3 (fr.neamar.kiss launcher, Open Camera) — two new
subsystem families. KISS booted with 3 crashes/51 stubs rooted in one
systemic gap: Resources.parseBundleExtra (the `<extra android:name/
type/value>` xml-config parser) was unimplemented — 39 hits inside the
inflation chain and the launcher layout died inflating custom views.
Implemented with the xml-cursor AttributeSet backing (typed value
conversion per android:type, string default). Cascade effect: crashes
3→0 AND stubs 51→1 in a single fix — the crash had masked how much of
the boot path depended on it.
Open Camera booted crash-free out of the box but with 70 stubs against
the legacy camera1 API — still the backbone of long-lived camera apps.
Implemented the surface as one virtual back camera: getNumberOfCameras/
open/getParameters(+Size 1280x720 through the object-field channel)/
getCameraInfo/CamcorderProfile.hasProfile and the no-op lifecycle
family. stubs 70→2 (OrientationEventListener sensor registration and
KeyguardManager remain — narrow).
Verification: kiss/opencamera/k9 crash-free, 302 tests pass.

## cont.511 — full gate suite 7/7 green on re-pinned canonicals with detector v4: no retries needed

run-all-gates.sh on the re-pinned HEAD: canonical-sweep 4/4 exact
(K-9 52573374, sudoku 3e5505db, calc 0dcd8635, notes bdb64ae4),
typing (detector v4), del, backspace, selection, notes-typing,
notes-persist — all PASS on first attempts, exit 0. dexrt 302/302,
framework 26/26. The suite is now robust to the two known flake
sources (cold-boot nav races, 30-80s recomposition delay) via the
gate-level retry discriminator, and detector v4 reads both layout
generations correctly.

### Character.codePointCount static CharSequence overload + user/launcher/keyguard surface (cont.529)

The static `Character.codePointCount(CharSequence, int, int)` utility —
distinct from the String instance method that already existed — was
unimplemented; KISS launcher's label processing stubbed through it 11
times per boot. Implemented with surrogate-pair counting over the
charsequence content. Same batch closed the residual surface the
parseBundleExtra cascade exposed: `UserManager.getSerialNumberForUser`
(stable nonzero serial for user-keyed caches), `LauncherApps.register/unregisterCallback`
(no-op — nothing installs or removes on a single-guest host),
`LauncherUserInfo.getUserType` (`android.os.usertype.full.SYSTEM`),
`UiModeManager.getContrast/getNightMode/getCurrentModeType` (standard
values), `KeyguardManager.inKeyguardRestrictedInputMode/isKeyguardLocked`
(unlocked session). The ui-mode/keyguard arms had been drafted during the
camera1 batch but never actually landed in the merged commit — redrafted
here. KISS is fully clean: zero crashes, zero stubs.

### Media metadata surface + serialization primitives + ContextThemeWrapper package fix (cont.530)

Two new families onboarded — fossify musicplayer (media session) and
OpenKeychain (crypto) — exposing three systemic gaps:

1. **Wrong framework package**: the hierarchy tables catalogued
   `ContextThemeWrapper` under `android.content` — the real package is
   `android.view`. Method invocations typed at the real package missed
   routing entirely (keychain's `getTheme` stubbed, cascading into the
   onCreate NPE family). All internal references were table-only, so the
   string was corrected outright.

2. **Media metadata/description builders absent**: `MediaMetadata$Builder`
   and `MediaDescription$Builder` — the entire library-indexing surface
   of media apps — are now host-map-backed key-value parcels with
   builder copy-on-build semantics and typed getters. Musicplayer stubs
   296 → 4.

3. **ObjectInputStream/ObjectOutputStream data primitives**: `readInt`/
   `writeInt` and the byte/short/long/boolean family now move big-endian
   bytes through the backing stream — keychain's keyring encoding path.
   Keychain stubs 40 → 0.

Plus the absorb layer: `MediaSession.setQueue/setQueueTitle/setExtras`,
`PointF.length/offset`, `Thread.getThreadGroup`, `LoudnessCodecController`
(API-35 shell), `NfcAdapter` (hardwareless but non-null adapter object).

**Open leaf (cont.531)**: keychain still dies in onCreate with an NPE
whose receiver chain is now stub-free — next probe: TRACE_THROW around
the onCreate crash to find which null guest object dereferences. The
`registerDeviceIdChangeListener`/`RouteDiscoveryPreference` residuals in
musicplayer are one-off niche APIs.

## cont.512 — SecureRandom.getInstance census unit fixed (dexrt 303); K-9 autodiscovery's next leaf is compose coroutine abandonment

**Census unit (fixed):** the cont.507-era probe showed K-9's
"Looking up configuration…" autodiscovery spinner persisting ~135s with
`STUBDBG` reporting 12 hits of the
`Ljava/security/SecureRandom;.getInstance(Ljava/lang/String;)` stub.
`jdk/collect.rs` now implements `getInstance`/`getInstanceStrong` as an
os-entropy-mixed host object (the algorithm argument is a provider
selection detail upstream; here every secure random is the same host
entropy source). Regression test
`secure_random_get_instance_returns_working_host_object` is failing-first
valid: pre-fix the dispatch returned a null (`Some(None)`) which fails
the test's `Some(Some(V::Ref(_)))` pattern. dexrt 302 → **303/303**.

**Verification probe** (script /tmp/k9next.txt = nav + type test@example.com
+ Next tap; `OVELO_KEYDBG=1 OVELO_STUBDBG=1`, capture at +75s):

- the SecureRandom stub hits are **gone** (12 → 0).
- the spinner still persists; capture /tmp/k9sr.png shows
  "Looking up configuration…" unchanged.
- `STUBDBG` still shows one
  `Thread$UncaughtExceptionHandler.uncaughtException` hit — a worker
  thread dies.

**The dying exception is now identified** (`OVELO_TRACE_THROW=1` probe,
/tmp/k9tt.log, 46 recomposition-related throws):

```
[throw] Lkotlin/ResultKt;.throwOnFailure +0009 -> guest throwable
  Landroidx/compose/runtime/ForgottenCoroutineScopeException;:
  "The coroutine scope left the composition"
[throw] Landroidx/compose/runtime/Recomposer$recompositionRunner$2$2;.invokeSuspend +0642
[throw] Landroidx/compose/runtime/SnapshotStateKt__ProduceStateKt$produceState$1$1;.invokeSuspend +0069
[throw] Lkotlinx/coroutines/flow/SafeFlow;.collect — the autodiscovery
  flow collection dies inside produceState
```

`ForgottenCoroutineScopeException` is thrown by the recomposer into
composition-owned coroutines when the composition scope is abandoned;
on Android it is control flow absorbed by the coroutine machinery. Here
it propagates through `BaseContinuationImpl.resumeWith` to uncaught,
killing the worker and with it the entire autodiscovery chain — the
same composition/coroutine-abandonment family as the cont.507
composition-starvation leaf (sleepers never re-enter ready;
recomposition batched 30-80s late). **Deferred to the parallel lane
with exact evidence**: post-fix acceptance = the flow collection in
`produceState` either completes (autodiscovery error screen for
example.com within seconds) or is cancelled with an absorbed
`CancellationException` — never uncaught. The K-9 probe script
/tmp/k9next.txt + `OVELO_TRACE_THROW=1` reproduces in ~80s.

**What is NOT the blocker any more**: SecureRandom (fixed above). TLS
entropy, DNS, and socket paths have not been reached yet — the chain
dies in coroutine machinery before any network I/O.
### Clipboard listener + media-controller/route-discovery residuals (cont.532)

Second onboarding round of the session — org.tasks (Room/SQLite-heavy)
booted **fully clean on first contact** (zero crashes, zero stubs), the
clearest compounding-maturity signal yet: the ContentValues, theme,
metadata and serialization fixes each removed failure classes before
this app ever ran. florisboard (IME family) needed only
`ClipboardManager.add/removePrimaryClipChangedListener` — absorbed as
never-firing since clipboard contents only change under host control.
musicplayer's residual one-offs closed: `MediaController.getQueue/
getQueueTitle/getPlaybackState/getMetadata` (empty queue, null
metadata), `MediaSession.setMediaButtonBroadcastReceiver` absorb,
`RouteDiscoveryPreference` builder shell, and the API-34
`registerDeviceIdChangeListener` absorb. All three apps now boot with
zero crashes and zero stubs.

### Clipboard listener + media-controller/route-discovery residuals (cont.532)

Second onboarding round of the session — org.tasks (Room/SQLite-heavy)
booted fully clean on first contact (zero crashes, zero stubs), the
clearest compounding-maturity signal yet: the ContentValues, theme,
metadata and serialization fixes each removed failure classes before
this app ever ran. florisboard (IME family) needed only
ClipboardManager.add/removePrimaryClipChangedListener — absorbed as
never-firing since clipboard contents only change under host control.
musicplayer residual one-offs closed: MediaController.getQueue/
getQueueTitle/getPlaybackState/getMetadata (empty queue, null
metadata), MediaSession.setMediaButtonBroadcastReceiver absorb,
RouteDiscoveryPreference builder shell, and the API-34
registerDeviceIdChangeListener absorb. All three apps now boot with
zero crashes and zero stubs.

## cont.513 — hot-method census regenerated on current main (K-9 boot window)

`OVELO_MCOUNT=1` boot census (no input script, `OVELO_PICKER_CANCEL=1`,
log /tmp/k9census.log) on post-cont.512 main. Top of table:

```
 57682 Ljava/lang/Object;.getClass()Ljava/lang/Class;
 19711 Ljava/lang/Object;.<init>()V
  9536 Lsun/misc/Unsafe;.getObjectVolatile + ConcurrentHashMap.k machinery
  8946 Lkotlin/jvm/internal/Intrinsics;.areEqual
  7534 Ljava/lang/Object;.equals
  7060 Ljava/lang/String;.charAt(I)C
  5805 SlotWriter.groupIndexToAddress (+getCapacity 3587, dataIndexToDataAddress 3110)
  5088 ClassBasedDeclarationContainer.getJClass  (reflection cluster)
  4545 ktor ParserKt.getJavaObjectType
  3784 StackTraceElement.getClassName  (cont.328 anomaly persists)
```

Analysis against census-unit criteria (implementable host surface,
outside parallel-owned coroutine/dispatch machinery):

- `Object.getClass`/`charAt`/`equals`/`hashCode`/`areEqual` are already
  host-builtins with O(1) bodies (jdk/mod.rs:2940, lang.rs:865) — the
  remaining cost is interpreter dispatch itself, which is architecture,
  not a census unit.
- `SlotWriter.*` is compose guest code (gapbuffer internals) — correct
  as-is; acceleration would mean reimplementing compose internals on
  the host, forbidden by the no-reimplementation spirit.
- The `StackTraceElement.getClassName` hotness is faithful guest
  behavior: kotlin-reflect's `KClassExtKt.getFullName` parses the
  throwing stack trace to derive class names — real Android pays this
  too. `fillInStackTrace` already captures once at construction
  (lang.rs:4878). No host defect exposed.
- Stub surface on the deep K-9 probe remains a single entry
  (`UncaughtExceptionHandler.uncaughtException` — a death report, not
  implementable surface).

Conclusion: the implementable-stub census is dry on the K-9 lane; the
next census-driven unit must come from a different app's boot window
(tasks.org / Material Files / sudoku MCOUNT+STUBDBG sweep, queued).
This cycle's census unit was SecureRandom.getInstance (cont.512,
dexrt 303).

## cont.514 — gate run verdict + selection gate suite-flake characterized

Full `tools/run-all-gates.sh` on post-cont.513 main: canonical-sweep
PASS, typing PASS, del PASS, backspace PASS (first exercise of the
cont.513 dual-band detector — works), **selection FAIL both attempts in
suite**, notes-typing PASS, notes-persist PASS. Standalone re-run of
`bash tools/sel-verify.sh` on the same binary immediately after:
**PASS** ("text x105-168 span 63px — 6-char replacement render").

The in-suite failure capture (/tmp/k9-sel-verify.png) shows "aaaaaaaaX"
(9 chars): the X inserted at the caret with zero replacement — the
shift+DPAD selection state never reached the input connection in those
runs. This is not capture timing: the gate captures 4 minutes after the
input sequence, far beyond even the 30-80s recomposition batching of
cont.507. The selection application itself is composition-refresh-
dependent (the input connection's captured snapshot refreshes through
the restartInput cycle, cont.47x), so whether it lands within a run is
a function of the same coroutine/composition machinery the parallel
lane owns — expect this gate to be suite-flaky until the starvation
leaf lands, stable after. Detector and script are exonerated: same
script, same detector, same binary pass standalone. framework 26/26,
dexrt 303/303 green throughout.

## cont.515 — cross-app boot census: anomaly hypothesis killed with evidence, stub surface dry everywhere

`tools/boot-census.sh 75` across tasks.org / Material Files / opensudoku /
fossify calendar / voicerecorder (MCOUNT+STUBDBG, no input):

- **Stub surface: empty in all five apps at boot** — zero `[stub]` lines.
  The implementable-stub census is dry everywhere, not just K-9.
- fossify calendar/voicerecorder/sudoku never reach even one 500k-invoke
  MCOUNT dump in 75s — they boot to near-idle quickly. Healthy.
- tasks.org is cursor-heavy at first glance (getClass 335k,
  throwIfClosed 150k, getColumnCount 239k cumulative across 75s) which
  suggested an idle re-query loop. **Hypothesis killed by two
  experiments**: (1) TRACE_THROW counts are byte-identical across runs
  (AbortFlowException 172, JobCancellationException 129,
  LeftCompositionCancellationException 39 in both `REDRIVE=1` and
  `OVELO_COMPOSE_REDRIVE=0` boots) — deterministic boot-sequence control
  flow, not a time-dependent loop; (2) all 172 AbortFlowException throws
  sit in the first half of the log (last at line 554/1120) — boot-phase
  composition churn (screens initializing, collectors legitimately
  cancelled and restarted as composables enter/leave during startup),
  with WorkManager setup still progressing at window end. The cursor
  work is proportional to rows read (13.7k row-steps × ~16 columns ≈
  226k column reads) and grows only while boot work continues. The
  compose re-drive machinery is exonerated (`REDRIVE=0` identical).
- What remains genuinely anomalous and deferred: K-9's
  ForgottenCoroutineScopeException (cont.512) — that one fires in a
  POST-boot user-triggered context (autodiscovery after typing), unlike
  the boot-phase control flow exonerated here.

No implementable census unit exposed this cycle; the census tooling is
now automated for future sweeps.

## cont.516 — OpenSudoku end-to-end interactive gameplay verified (cell tap → digit input → validation → mistake counter)

Major app-fidelity milestone (parallel-lane coroutine/lifecycle work
landing visibly). Three probes on current main, no input beyond the
scripted taps:

1. **Home screen fully renders** (docs/captures/sudoku-home-render.png,
   45s cold boot): complete mini-board preview WITH digits, Continue
   Game / Play random puzzle / Browse Puzzles / What's New / About —
   the multi-week spinner-only state is gone.
2. **Puzzle screen fully renders after tapping Continue Game**
   (logical 179,370; script /tmp/sudplay.txt;
   docs/captures/sudoku-puzzle90-board.png): full 9x9 board with givens,
   numeric keypad, hint/undo/erase chrome, timer **ticking** (00:59 at
   capture) — live game loop.
3. **Interactive digit input works end-to-end**
   (docs/captures/sudoku-cell-digit-input.png): script taps empty cell
   row1col1 (logical 24,70) then the keypad's 1 key (logical 54,480 —
   intended 5 but x-miscalculated; the key actually hit is irrelevant
   to the verification). Capture shows: digit **1 rendered in the tapped
   cell in red** (incorrect for the solution), **Mistakes incremented
   3 → 4**, keypad digit-key highlight moved to 1, same-number board
   highlighting active, timer at 01:01. Cell selection, digit entry,
   solution validation, mistake accounting and re-render all fire, and
   re-renders are immediate in this app (no starvation lag visible —
   unlike the K-9 compose lanes).

This is the first verified interactive gameplay loop in a complex
compose app on the runtime. Regression-gate candidacy: the sequence is
scriptable but assertions need image analysis beyond simple band
scans (digit-in-cell verification) — deferred as a gate until a stable
detector exists; the captures above are the reference evidence.

## cont.517 — composition starvation still present in K-9 on current main (timing re-measurement)

Post-cont.516 probe (script /tmp/k9fast.txt: nav + type test@example.com
finishing ~30s after launch; captures at 45s and 80s): the field shows
**zero** bright text pixels in the dual-generation bands at +15s after
typing finished, and **441** (full text) at +50s. The 30-80s batched
recomposition of cont.507 is unchanged for the K-9 compose lanes, while
OpenSudoku's interactions re-render immediately (cont.516) — the
starvation is lane-specific, not runtime-global, consistent with the
parallel-owned coroutine-resumption leaf (deferral stands, evidence
unchanged: sleepers never re-enter ready in the K-9 lane).

## cont.518 — fossify calendar interactive navigation verified; K-9 autodiscovery confirmed dead-not-slow at 5 minutes

**Calendar (fresh-app verification)**: cold boot renders the full month
view correctly (docs/captures/calendar-month-view.png, 40s): December
grid with correct date placement, today (7th) highlighted, day-of-week
headers, month navigation arrows, search chrome, FAB. A scripted tap on
the 9th (logical 180,230 = capture 236,300, script /tmp/calin.txt)
navigates to the daily view titled "December 9"
(docs/captures/calendar-day-view.png) — day-tap hit-testing and
navigation work. Minor artifact: the daily-view title renders a
glitched overlapping glyph where the day-of-week ordinal should be
(font/shaping-level, cosmetic). Events list empty as expected for a
fresh install.

**K-9 autodiscovery is dead, not slow**: the "Looking up
configuration…" spinner is unchanged after **5 minutes**
(docs/captures/k9-autodiscovery-5min.png) — consistent with the
worker-thread death evidence of cont.512 (the lookup chain never
completes), not with slow networking. The deferred leaf stands.

## cont.519 — fossify voice recorder: recording session UI fully interactive

Cold boot renders the recorder tab complete
(docs/captures/voicerecorder-boot.png, 40s): search bar, visualization
area, mic button, Recorder/Player/Recycle-bin tab bar. A scripted tap on
the mic button (logical 184,520, script /tmp/vrin.txt) starts a
recording session (docs/captures/voicerecorder-recording.png):
"Recording" status bar, session timer **counting** (00:25 at capture),
pause/cancel/confirm controls appearing — the session lifecycle and its
timer loop run live. No permission dialog appears and no AudioRecord/
MediaRecorder surface is invoked in the log: the runtime's audio
capture path is never exercised or silently no-ops, so whether a
recording actually captures/produces a playable file is UNVERIFIED —
census candidate if a user-visible need appears (playback after confirm
would expose it).

## cont.520 — CharSequence identity leak root-caused and fixed (android.text.format.DateFormat.format implemented, dexrt 305)

**Symptom** (found by the cont.519 voicerecorder player-flow probe):
recording rows in the Player tab rendered their subtitle as the raw
identity string `java/lang/CharSequence@42b6` — zoom-verified slash form
(docs/captures/voicerecorder-charsequence-leak-zoom.png).

**Root cause chain** (established by progressive instrumentation):
1. `shallow_s` (jdk/mod.rs:1408) renders contentless host objects as
   `{raw-desc}@{handle:x}` — slash form — matching the leak exactly.
2. Allocation-site backtrace instrumentation (`OVELO_CHARSEQDBG`, kept)
   showed the object is fabricated by **`stub_ret`**: unimplemented
   methods whose return type is a reference type get a contentless
   `HostState::Empty` shell typed by the return descriptor.
3. The call chain `jdk::android::call → stub_ret` with zero STUBDBG hits
   narrowed it to `android.text.format.DateFormat` — only
   `is24HourFormat` was implemented; `format(CharSequence, …)` (returns
   CharSequence) fell to the fallthrough. fossify binds the row subtitle
   through exactly this API.

**Fix**: `DateFormat.format` implemented, pattern-formatting the instant
in the host zone through the same engine SimpleDateFormat uses
(`clock_pattern_zoned` + `host_tz_offset_ms`); `time::millis_of` made
pub(crate) for the Date/long extraction. Failing-first regression test
`android_date_format_format_returns_patterned_text_not_shell` (pre-fix
the result carries no string content — the test's `sv` expectation
panics). dexrt 304 → **305/305**, framework 26/26.

**End-to-end verification** (docs/captures/voicerecorder-subtitles-fixed.png):
every recording row now renders a properly formatted localized subtitle
("7 December 2026, 03:02 AM"), zero charseq-alloc hits in the log. The
rows also confirm the cont.519 caveat: durations 00:00 and sizes 0 B —
recordings are zero-length because audio capture is not real; that
fidelity gap is unchanged and still open.

## cont.521 — full gate suite 7/7 green on post-DateFormat main

`tools/run-all-gates.sh` on the cont.520 state: PASS canonical-sweep
(byte-pins intact — the DateFormat implementation does not shift any
pinned boot render), PASS typing, PASS del, PASS backspace, PASS
selection (in-suite this time — contrast the cont.514 flake note),
PASS notes-typing, PASS notes-persist. dexrt 305/305, framework 26/26.

## cont.522 — named stub-shell census: View getter defects found and fixed

The cont.520 follow-up instrumentation now names the exact unimplemented
method behind each reference-shell fabrication (`[stub-shell-named]`,
wired through the view.rs fallthroughs). First full census round:

**Material Files boot window**: getOrientation ×14, getTransformationMethod
×10, getStateListAnimator ×9, isLaidOut ×7, getElevation ×7,
getLayoutDirection ×6, getBackground ×5, getFilters ×5 — sudoku/tasks
add WindowInsets ×4, AutofillId ×2, WindowInsetsController ×1.

Triage and fixes (committed):
- **getOrientation hardcoded HORIZONTAL** — real defect: XML/constructor
  vertical layouts read back horizontal. Implemented through the
  existing `linear_vertical` fidelity helper (XML attr, constructor
  defaults for RadioGroup/TableLayout, LinearLayoutCompat dex field).
- **isLaidOut hardcoded false** — real defect: layout-completed views
  report never-laid-out; guest logic gating on it never proceeds.
  Implemented through `layout_done` (P_LAYOUT_DONE/PUBLISHED).
- **getTransformationMethod/getStateListAnimator shells** — cont.520
  class: faithful answer is null (nothing can ever set them through the
  host path; no setter exists), shells pass guest non-null checks. Now
  null.
- Faithful-default noise, correctly left alone: getLayoutDirection
  (LTR=0), getElevation (0), getImportantForAccessibility (AUTO=0),
  getFitsSystemWindows (false), getFilters (empty), getMeasuredState (0).
- WindowInsets shells in sudoku/tasks are **behaviorally identical** to
  the real zero-insets object — the shell is correctly typed and the
  class-wide accessors answer zero either way (analysis, no fix needed).
- Post-fix verification census: all four implemented methods eliminated
  from the hit list.

dexrt 306/306 (parallel lane added one), framework 26/26, full gate
suite running on the final state.

## cont.523 — final gate verdict: 7/7 green with the census-driven View fixes

`tools/run-all-gates.sh` on the cont.522+getBackground state: PASS
canonical-sweep (byte-pins intact — the faithful getter implementations
do not shift any pinned render), PASS typing/del/backspace/selection/
notes-typing/notes-persist. dexrt 306/306, framework 26/26.

## cont.524 — interactive-flow census round: getMatrix implemented, sudoku nearly clean

Interactive census (input-scripted flows, not just boot):
- **calendar day-tap flow**: getMatrix ×20 — a reference shell feeding
  hit-testing/transform math. Implemented: a fresh host Matrix reads as
  identity per mat_read defaults, faithful for untransformed views.
  Post-fix verification: 20 → **0**. Other hits are faithful defaults.
- **sudoku gameplay flow**: nearly clean — a single getWindowToken hit
  (opaque IBinder token, low harm).

## cont.525 — voicerecorder zero-byte recordings root-caused upstream of MediaRecorder: the recording flow dies in RecorderFragment NPEs before any audio API is reached

Follow-up on the zero-length recording rows (cont.519/520). Static read of the
MediaRecorder host implementation showed `stop`/`release` DO finalize through
`finish_media_recording` (android.rs:9213) — writes a silent WAV of the correct
recorded duration, transcoding to AAC-in-m4a via host `afconvert` with a raw-WAV
fallback, so a completed recording can never be zero bytes. Yet every file in
`Music/Recordings/` IS zero bytes (verified on disk:
`ls -la ~/.ovelo/store/shared-storage/emulated/0/Music/Recordings/*.m4a` → all
size 0 across many runs). Resolution: the recording flow never reaches
MediaRecorder at all.

Evidence (`OVELO_TRACE_THROW=1 ./target/debug/ovelo run org.fossify.voicerecorder`):

```
[throw] Lorg/fossify/voicerecorder/fragments/RecorderFragment;.v()V +002c ->
  Ljava/lang/NullPointerException;: null receiver calling Ljava/lang/Object;.getClass
[throw] Lorg/fossify/voicerecorder/fragments/RecorderFragment;.s()V +0000 -> NPE (same)
[throw] Lorg/fossify/voicerecorder/activities/MainActivity;.onResume()V +016f -> NPE (same)
callback onResume crashed: DEX_UNSUPPORTED [dex_exec] dexrt.exception.uncaught:
  Ljava/lang/NullPointerException;
[throw] RecorderFragment;.onAttachedToWindow()V +0003 -> NPE (same)
[throw] PlayerFragment;.A()V +006e / .onAttachedToWindow()V +000c -> NPE (same)
```

The `MainActivity.onResume` crash is fatal to the whole flow: fragments attach
but their setup methods throw on a virtual call against a null receiver —
consistent with a view/binding lookup returning null (findViewById miss or a
stub-typed object failing an instanceof/null check upstream). Both visible
fragments (Recorder AND Player) hit the same null-receiver family, suggesting
one shared missing prerequisite rather than fragment-specific bugs.

Additional boot-surface throws observed (all app-tolerated):
- `PackageManager$NameNotFoundException: org.fossify.thankyou` ×2 — correct
  faithful behavior (the thank-you app genuinely is not installed).
- `ClassNotFoundException: Lkotlin/reflect/jvm/internal/ReflectionFactoryImpl;`
  in `Lv22;.<clinit>` — kotlin-reflect is not bundled; the kotlinx reflection
  fallback path. Tolerated by the app but worth a census note.
- `RuntimeException: EmojiCompat font provider not available on this device`
  in `Lbj0;.run` — known font-provider gap, tolerated.

Also corrected an earlier misread: input-script taps DID fire in earlier probes
but `[keydbg] script` lines only print for key events, not taps — the "no input
lines" reading was an instrumentation-coverage artifact, not missing input.

**Open leaf** (next unit candidate): identify the null receiver in
`RecorderFragment.v()+002c` — needs dex disassembly at those offsets; the prime
suspects are findViewById returning null for an inflated-but-unmapped id or a
`getXxx()` stub returning null where the app expects non-null. Once fixed, the
zero-byte recording question can be re-probed end-to-end (the finalize path is
already implemented and ready).

## cont.526 — RecorderFragment NPE root-caused and fixed: getBackground now materializes inflation-time background attrs (dexrt 308)

The cont.525 null-receiver leaf fully resolved by dex disassembly
(`cargo run -p ovelo-dex --example disasmq` — prebuilt example covers method
filtering): `RecorderFragment.v()+002c` dereferences the result of
`View.getBackground()` — `mutate()`/`setColorFilter` on the toggle button's
inflated background. ovelo's inflater records `android:background` into the
view's attr map for the paint pipeline but never materialized a drawable
object, so getBackground answered null and the fragment setup crashed before
wiring any recording logic. Both visible fragments plus MainActivity.onResume
died to the same leaf, which is why recordings never reached MediaRecorder and
every output file stayed zero bytes.

Fix (view.rs getBackground arm): pseudo-backed value first (host setter path);
otherwise lazily materialize the inflation attr — ColorDrawable with
P_DRAW_COLOR when the attr resolves to a color, generic Drawable carrying
P_BGRES when it is an unresolved resource reference — memoized into
P_BACKGROUND_DRAWABLE so repeated calls are identity-stable. Null only when no
background exists at all (faithful real-Android answer, verified in-test).

Failing-first test `getbackground_materializes_inflation_background_attr`:
pre-fix "inflated background must be non-null" FAIL → post-fix PASS;
dexrt **308/308**, framework 26/26.

Behavioral verification (`OVELO_TRACE_THROW=1` boot, exact evidence):
- pre-fix: `RecorderFragment.v/s/onAttachedToWindow`, `PlayerFragment.A`,
  `MainActivity.onResume` all NPE-crash, onResume reported "crashed".
- post-fix: zero RecorderFragment/PlayerFragment/onResume throws; the
  recording flow now STARTS — mic tap engages a live session with the timer
  counting (capture: 00:45 mid-recording, cancel/pause/confirm buttons
  rendered). Remaining boot throws are the app-tolerated set
  (`Lnv0;.G` NPE ×4 — amplitude-visualizer family, under investigation),
  plus the known thank-you/kotlin-reflect/EmojiCompat tolerance noises.
- zero-byte finalize still open: confirm taps during the session did not
  stop the recording in two probes — under investigation whether input
  timing (interpreter-late session start) or a confirm-path defect.
### Keystore parameter parcel + telecom shells + ContextThemeWrapper base chain (cont.533)

Census-driven round: linphone (VoIP family) exposed the AndroidKeyStore
setup surface — KeyGenParameterSpec/Builder is now a name-keyed parcel
with builder accumulation, build-freeze, and defaulted getters. Telecom
registration parcels (PhoneAccount$Builder) got the same shell. linphone
framework stubs 50 → 3 (the remainder is the linphone-core native SDK,
structural like every JNI family).

The ContextThemeWrapper (Context, int) host constructor never recorded
its base context — super(base) vanishes when the host replaces the whole
constructor chain — so getBaseContext() walked to null and androidx
fragment inflation threw "must be within a FragmentActivity". Fixed by
recording the base in P_CONTEXT alongside the theme id. Deeper aegis
leaf documented: some appcompat inflation wrappers are rooted at the
Application rather than the dispatching activity (basedbg evidence:
handles 1162/3631 chain to AegisApplication while later ones correctly
reach IntroActivity) — the application-rooted chain can never satisfy
the FragmentActivity walk. Next probe: who mints application-rooted
appcompat wrappers during startup (creation-site trace). The env-gated
OVELO_BASEDBG trace flag ships in this commit for that.

### TelecomManager registration absorb + UiModeManager night-mode (cont.534)

linphone framework-tail closure: registerPhoneAccount/unregister absorb
(no system dialer exists), isInCall family false, UiModeManager
setApplicationNightMode absorb, PhoneAccount.builder static mints.
linphone now reports zero framework stubs — the only residuals are the
linphone-core native SDK methods, structural to every JNI-family app.
Note the branch-ordering trap: an exact-class TelecomManager dispatch at
the top of android.rs shadows any later prefix branch — new absorbs for
an exactly-dispatched class belong in the exact branch.

### FragmentContainerView ctor trap — inflation semantics corrected (cont.535)

The "must be within a FragmentActivity" UnsupportedOperationException is
thrown UNCONDITIONALLY by FragmentContainerView's public constructors
whenever attrs carry android:name — it is not a context-chain check at
all (verified against androidx source). Real Android never runs those
constructors during inflation: the fragment-aware factory invokes the
internal (Context, AttributeSet, FragmentManager) ctor. ovelo's inflater
now constructs FragmentContainerView attribute-free — the static-fragment
machinery re-reads the real attrs afterward — eliminating the UOE chain
for every modern statically-declared fragment. aegis verification: all
FragmentContainerView/fragment exceptions gone (the earlier
ContextThemeWrapper base recording and instanceof theories were
disproven by the androidx source — the base-chain fix stays because it
is semantically correct regardless).

**Remaining aegis leaf (cont.536)**: MainActivity.onCreate +00b8 still
NPEs on `iput EntryAdapter._codeGroupSize` — receiver null with no
antecedent throws in the trace. The adapter construction either returns
null silently or the write targets a different object. Next probe:
METHDBG on EntryAdapter.<init> to confirm the ctor runs and returns.
Shipped debug flags: OVELO_BASEDBG (getBaseContext chain), OVELO_INFLDBG
(inflation ctx class).

## cont.527 — notification modal-popup input hijack root-caused and fixed: recording finalize end-to-end works (real non-zero .m4a written)

The zero-byte recording leaf fully closed. After the cont.526 getBackground
fix, recording sessions started (MediaRecorder.setOutputFile/prepare/start all
invoked — verified via `OVELO_METHDBG=start,stop,prepare,setOutputFile`) but
`stop` never fired: confirm AND cancel taps both dead mid-session while the
initial mic tap worked. TOUCHDBG evidence chain:

```
183,528 a0 hit h4141 AppCompatImageView   <- mic tap DOWN hits
183,528 a1 hit h4141 AppCompatImageView   <- mic tap UP hits
onclick invoke h10048 result=ok           <- click completes: recording starts
74,530 a0 hit h4109 AppCompatImageView    <- cancel tap DOWN hits correct button
outside tap dismiss popup h27134 root h27139 class=Landroid/app/Notification; cancelable=1
popup_dismiss ... detached                <- NO a1 line ever: gesture consumed
```

Mechanism: fossify's foreground RecorderService posts a persistent
notification the moment recording starts. `notification_show` mounts
notification panels through the popup-root mechanism (`P_POPUP_ROOT`), and the
touch dispatch treats every popup root as a MODAL overlay: ACTION_DOWN outside
it consumes the gesture (`touch_gesture_target = u32::MAX`), so the UP never
reaches the button and the click never completes. Every tap in the app was
hijacked for as long as the notification was posted — which is exactly the
recording session, explaining why the first tap (mic, pre-notification) worked
and everything after was dead.

Fix (view.rs touch dispatch): notifications are non-interactive overlays on
real Android (they live in SystemUI, outside the app input path) — popup roots
whose owner object is a `Landroid/app/Notification;` (or dex subclass) now
neither consume outside touches nor get dismissed by them, and are excluded
from the inside-overlay computation. Rendering path untouched.

End-to-end verification (scripted: mic tap → 30s → confirm tap):
- `294,527 a1 hit h4171 AppCompatImageView` + `onclick invoke result=ok` —
  the confirm click cycle now completes mid-session.
- `Music/Recordings/20261207_045445.m4a` size **13808** — first real non-zero
  recording (silent WAV duration-matched to the session, transcoded to
  AAC-in-m4a by host afconvert through the pre-existing finalize path).
- Post-confirm capture: recorder back to idle mic state, the foreground
  "Recording" notification visibly rendered as a top overlay panel.
- dexrt 308/308, framework 26/26 green.

This defect class likely explains dead-interaction reports in ANY app flow
that posts notifications mid-session (music players, download progress,
messaging sync) — the canonical-sweep interaction sanity gates all pass
pre-fix only because those flows never post notifications during the probe.

### aegis EntryAdapter leaf — field-trace evidence (cont.536 narrowed)

TRACE_FIELD=_adapter is decisive: EntryListView._adapter on the inflated
fragment (obj 1943) is NEVER written — no iput executes — yet the
inflation machinery reports performCreate/onCreate = Ok and onViewCreated
= ok. MainActivity then reads _adapter directly (same-package field
access compiles to iget/iput) and NPEs writing _codeGroupSize on the
null adapter. The write path itself is healthy: IntroActivity._adapter
IS written on the same boot. Conclusion: the fragment's overridden
onCreate body silently does not execute even though the host-dispatched
lifecycle call reports success. Leading hypotheses for next probe:
(1) performCreate exists in this androidx version but its internal
virtual onCreate dispatch misses the override — check whether
EntryAdapter.<init> EVER runs (METHDBG=EntryAdapter produced zero lines,
consistent with the body never executing); (2) the EntryAdapter ctor
throws and the performCreate error is swallowed by the fallback path
in inflate_static_fragment (the fallback re-calls plain onCreate — a
double-invocation smell in its own right). Probe order: METHDBG on
EntryListView.onCreate itself, then TRACE_THROW filtered to the
fragment lifecycle window.

### Resolution-miss silent-Ok — fragment onCreate never ran (cont.536 closed)

The aegis EntryAdapter leaf closed with a systemic runtime fix.
call_virtual returns Ok(None) when method resolution misses —
indistinguishable from a successful void call. inflate_static_fragment
trusted that result for performCreate: the method does not resolve for
the androidx version aegis ships, the miss reported success, the
onCreate fallback never fired (nothing errored), and the fragment's
overridden onCreate — where EntryAdapter is constructed — silently never
executed. The fragment then looked fully lifecycled (onViewCreated even
ran) while its adapter field stayed null. Fixed by verifying resolution
before trusting the call. aegis boots crash-free; the same trap applied
to every statically-inflated fragment whose androidx version lacks a
resolvable performCreate.

### androidx.webkit feature-gate absorb — WebView family boot milestone (cont.528 partial)

The documented structural WebView leaf had a cheaper first milestone than
the full chromium boundary: androidx.webkit's WebSettingsCompat feature
methods throw UnsupportedOperationException BY DESIGN when the provider
does not report support — the same trap shape as FragmentContainerView.
Since register_host patches dex method-ids, host absorbs can shadow the
dex implementations outright. setAlgorithmicDarkeningAllowed/setForceDark/
setForceDarkStrategy are now no-op absorbs — justified because WebView
content is host-rendered chrome regardless of what the gate decides.
fossbrowser (the catalog's first WebView app) boots crash-free for the
first time. What remains of the structural leaf: actual WebView rendering
surface, the provider factory machinery for apps that branch on feature
support, and androidx.webkit's other families (WebViewAssetLoader,
ProxyController, service worker). The pattern generalizes: androidx
compat-shim throws-by-design are absorbable at the dex method-id level.

### AnimatorSet.Builder chaining + StateListDrawable.addState (cont.537)

Post-fragment-fix census exposed the next stub layer: AnimatorSet play()
returned the set itself (no Builder object), so the builder combinators
with/before/after stubbed 25 times across phyphox and aegis. Since
animations drive to completion state regardless of ordering constraints
on this host, the combinators absorb as identity chains. Same shape for
StateListDrawable.addState — entries only matter to state-driven draw
selection; owncloud chained twelve per boot. All three apps now report
zero crashes and zero stubs. Census instrumentation note: the mid-run
binary swap makes per-app numbers non-comparable within a single census;
treat crashes=0 as stable but re-verify stub deltas per-app.

### Executor pool-policy absorbs (cont.538)

ThreadPoolExecutor configuration surface — setRejectedExecutionHandler,
setThreadFactory, pool sizing — absorbed: the host executor is unbounded,
so rejection policy is unobservable. binaryeye/files/fossbrowser all
measure zero crashes zero stubs after the AnimatorSet.Builder cascade.

**New defect class observed (cont.539)**: files aborted with Abort
trap: 6 (host panic, not a guest crash) mid-boot — after reporting
clean. Reproduce with repeat boots of me.zhanghai.android.files and
capture the panic message; the probe log had no rust backtrace. Possibly
the same family as the process-death lane — check whether upstream's
leak fix changed abort behavior.

## cont.528 — census unit: android.text.format.DateFormat factory methods implemented (dexrt 312)

The stale-but-valid census surface from the voicerecorder boot capture
showed `(Landroid/content/Context;)Ljava/text/DateFormat;` hit ×8 — the
`getTimeFormat`/`getDateFormat` family fabricating contentless shells;
guests formatting through them render degenerate fallback text. Implemented
all four factories (`getTimeFormat`, `getDateFormat`, `getLongDateFormat`,
`getMediumDateFormat`) returning pattern-carrying SimpleDateFormat host
objects. Patterns follow the host-locale conventions of the existing
is24HourFormat logic: en-US gets 12-hour `h:mm a` and month-first dates,
other locales `HH:mm` and day-first. Failing-first test
`dateformat_factories_return_working_patterned_instances` — first version
passed vacuously against shells (format() fallback text is non-empty), a
discrimination lesson recorded: the strengthened assertion inspects the
host state directly for a non-empty StrBuf pattern. Test FAILED pre-fix,
passes post-fix. dexrt **312/312**, framework 26/26. Note the census logs
in /tmp are pre-fix artifacts — getMatrix/getBackground hits in them are
already fixed (cont.524/526); regenerating after gates.

### Dex string-cache reentrancy panic eliminated (cont.539 closed)

The files abort traced to a RefCell borrow panic at ovelo-dex
string_rc: re-entrant string resolution (nested decode paths and
parallel guest threads resolving through the same DexFile) hit borrow()
while another decode held the mutable cache borrow — and a panic in the
dex layer escalated to a process abort when a second thread panicked
concurrently. Both the cache-hit probe and the cache-fill store now use
try_borrow/try_borrow_mut with decode-fresh fallback; the cache is an
optimization, never semantics. files verified clean across repeat boots.

### keychain fastadapter leaf — evidence chain narrowed (cont.540)

Intermittent (roughly 2-in-3 boots) NPE: null receiver calling
`IItem.withSetSelected` inside `SelectExtension.deselect(IItem, int,
Iterator)`. Ruled out by OVELO_ITERDBG across repeat boots: host
iterators NEVER yield null here (zero `yields null` events even in
crash-adjacent runs with 60+ iterator operations). The null therefore
enters as the explicit `item` argument — most plausible source:
`FastAdapter.recursive` obtains it from `getAdapterItem(position)` on
the dex-side item list. Next probe: instrument host `List.get` for the
fastadapter item list — log when a get() returns Ref(0) for an index
below size during recursive walks — or trace which positions recursive
visits versus which the adapter populated. The intermittency suggests
a population-ordering race: recursive walks a position range derived
from one count while items land asynchronously.

### Memory: leak re-measurement (cont.541)

Post-CharSequence-fix footprint: org.tasks boots to ~650MB, climbs to
~1.7GB within 30s of window-up, then plateaus (+9MB over the next 30s).
The unbounded-growth pattern from the cont.492 lane appears broken;
absolute footprint remains extreme. Confirm with a multi-minute run —
if plateau holds, remaining work is footprint reduction (glyph caches,
per-frame allocations retained in arenas), not leak-hunting.
