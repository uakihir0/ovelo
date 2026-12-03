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
| Fossify Calculator | `org.fossify.math` | 🟢 | Zero crashes, real UI visually verified — full calculator keypad with operators, display, History/Unit converter tabs |
| Fossify Messages | `org.fossify.messages` | 🟢 | Zero crashes, real UI visually verified — green toolbar, correct empty state with Start-a-conversation CTA, FAB |
| Fossify Music Player | `org.fossify.musicplayer` | 🟢 | androidx media3/ExoPlayer initializes, real UI visually verified — toolbar, track count, now-playing bar with seeded track + play control, full tab bar. Startup slow (~60s+, media session init) |
| Fossify Keyboard | `org.fossify.keyboard` | 🟢 | Zero crashes, real UI visually verified — Settings screen with app bar, Change Keyboard button, onboarding text and OK buttons all render |
| Fossify Phone | `org.fossify.phone` | 🟢 | Zero crashes, real UI visually verified — green toolbar with Search/Sort/Filter, correct empty contacts state, permission dialogs, bottom tab bar with contacts/favorites/recents |
| Fossify Notes | `org.fossify.notes` | 🟡 | Full lifecycle + window render; toolbar and search menu draw; note list rows bind real SQLite data (Burmese text renders with fallback fonts) |
| Fossify Gallery | `org.fossify.gallery` | 🟢 | Real UI visually verified — toolbar (Open camera / Show all folders content), dark-themed folder grid with the actual "Pictures" folder and correct item count (4), loading spinner; Glide fetch→decode→transform→draw chain works |
| Fossify Voice Recorder | `org.fossify.voicerecorder` | 🟢 | Real UI visually verified — green search toolbar, waveform visualization panel, mic FAB, bottom tab bar (Recorder/Player/Recycle Bin) with icons and labels, zero crashes; SAF walk (`DocumentFile`/`DocumentsContract`) lists real recordings on the Player tab |
| Fossify Calendar | `org.fossify.calendar` | 🟢 | **Renders real data**: clean month grid — November title, Sun–Sat headers, day cells with today circled, next-month days greyed; lifecycle crash-free after obfuscated-ring list fix |
| Fossify Clock | `org.fossify.clock` | 🟢 | **Renders real data**: clock page shows live time + date, tab bar (Clock/Alarm/Stopwatch/Timer); alarm list RecyclerViews are legitimately empty |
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
| Privacy Friendly Dicer | `org.secuso.privacyfriendlydicer` | 🟢 | Real UI visually verified — welcome screen with 3D dice vector graphic, heading, themed background and Okay button all render correctly; zero crashes |
| KeePassDX | `com.kunzisoft.keepass.libre` | 🟢 | Real UI visually verified — first-run screen renders KeePass DX branding, padlock-pattern background, Create/Open vault buttons |
| Markor | `net.gsantner.markor` | 🟢 | **Renders real UI**: Documents file list with real entries + dates, preview pane, FAB, bottom nav (Files/To-Do/QuickNote/LinkBox/More) |
| Tasks.org | `org.tasks` | 🟡 | **Setup screen renders fully** (docs/compat-evidence/tasks-setup-render.png): checkmark logo, Add account filled button, Continue without sync / Import Tasks.org backup outlined buttons — all labels visible. The recomposition freeze was unblocked by the scheduler fixes: pipe2 O_NONBLOCK honouring (the blocking-pipe read froze the cooperative main thread — the single largest cause), Unsafe.park permit consumption, wake-gate widening. Lifecycle completes with zero crashes; measure chain fully fixed post-#263; the Room data pipeline executes queries and emits correctly. UPDATE (scheduler-fix verification): the recomposition churn is empirically RESOLVED — step counting shows total dex steps go completely flat within seconds of the setup render (pending=0, ready=0, all CoroutineScheduler workers cleanly parked with due times), i.e. the composition completes once and the runtime reaches true quiescence (before/after: 126k+ failed reads/min spin -> zero); the loop was a starvation symptom, not a dex-side instability. Navigation interactively verified BLOCKED: input injection works end-to-end (the click visibly reacts — the incoming screen's app bar region starts composing) but the enter transition never completes and the main screen never composes (docs/compat-evidence/tasks-post-click.png). The leaf is the transition/destination composition — either the animation progress never reaches completion or GapComposer positional memoization fails to retain the destination. Historical analysis of the freeze mechanism: a self-sustaining recomposition loop — data emission invalidates composition, the NavHost enter transition restarts instead of being retained, the destination composables are torn down and recreated, their flow collectors restart, Room re-queries on each fresh collection, and the new emission re-invalidates. Dedupe never applies because each collector is fresh (verified: one equality comparison in 40s). The exact blocker: composable retention/positional instability inside the new gap-buffer composer (GapComposer — the compose 1.8+ rewrite; classic ComposerImpl absent). Unblocking requires reverse-engineering GapComposer's positional memoization and movable-content anchoring against dex execution; no single broken primitive identified — identityHashCode, collection content equality, snapshot write dedupe, mutex/snapshot/resume machinery all verified correct. On Android the enter transition completes in ~300ms and becomes inert, breaking the loop; in ovelo it never completes. |
| AnkiDroid | `com.ichi2.anki` | 🟢 | Renders real UI — visually verified: introduction screen (logo, headings, description, Get started / Sync from AnkiWeb buttons). Unblocked by #234/#235/#236/#238 (recreate recursion, static fragments); remaining: deck-list depth untested, ExtendedFloatingActionButton ctor |
| KISS Launcher | `fr.neamar.kiss` | 🟢 | Zero crashes, real UI visually verified — onboarding overlay, bottom search bar, vector graphics render correctly |
| Material Files | `me.zhanghai.android.files` | 🟡 | **Renders full app chrome** (after the lenient dex-operand coercion fix): app bar, hamburger, Search, View and sort, "Internal storage" breadcrumb, FAB — screenshot in docs/compat-evidence/mf-render-fixed.png. The blank-screen chain was: strict i32v faulted inside androidx attribute math (`q13.g`) during view construction, leaving the view's ArrayList field null, and `FileListFragment.onStart` NPE'd iterating it. Remaining gap: the file listing does not enumerate. The full enumeration pipeline is verified working at the syscall layer: opendir/readdir read all real entries and each is lstat-ed with correct host paths, repeatedly. Three scheduler-level root causes were fixed this session: JNI sh_pipe2 dropped O_NONBLOCK so empty-pipe reads froze the cooperative main thread (the blank-screen cause); Unsafe.park never consumed unpark permits, losing every unpark-before-park wakeup; blocking Os.poll instant-returned (negative timeouts clamped to zero) so executors hot-spun 126k+ failed reads/minute — now the worker parks for a bounded slice and the spin is zero. UPDATE (this session): the coroutine attribution fix (continuations resume with their enqueue-time thread attribution) unblocked the loader — loading now completes and the churn settles; honest ValueAnimator completion landed. The listing still renders empty: entries complete the native readdir/lstat loop but never appear in the java-visible list — JNI marshalling is now proven complete end-to-end: StructDirent constructors execute fully with real inode/type/name data (ftrace-verified), so correct entry objects exist in the java heap; the exact remaining leaf is the single result-handoff link — the assembled list never reaches the loader's continuation (the enumeration pass runs twice, consistent with a retry after a lost completion), with zero JNI-level exceptions observed; instrumentation: OVELO_DIRDBG/NATDBG/OSDBG/JNISTR/CALLVDBG, field tracing via OVELO_TRACE_FIELD. Earlier verified state: file listing enumerated `/storage/emulated/0` in both root strategies after #181. UPDATE (later session, supersedes the handoff-leaf framing): heap census proves the data pipeline reaches the java side and the list pipeline is alive — item views mass-inflate continuously (DisabledAlphaImageView ×1915 and growing, CheckableForegroundLinearLayout/AutoGoneTextView ×395) in proportion to marshalled ByteStrings (×380). VIEWDBG: the RecyclerView inflates with its real id, and the attach chain RecyclerView→ThemedSwipeRefreshLayout→CoordinatorScrollingFrameLayout→CoordinatorLayout builds upward correctly. MTRACE: the dex androidx RecyclerView machinery executes hot — `onMeasure` ~150×/second perpetually, `RecyclerView.N` ×86k, `checkLayoutParams` ×21k over 24s — the measure loop never converges. Exact remaining leaf: the RecyclerView measure pass never settles, so no layout assigns frames (`frame=None` in the node dump) and no children ever attach in the host view tree (`kids=0`) despite continuous dex-side binding. Root architecture: host-modeled androidx classes execute their dex implementations on host receivers (phantom field execution — internally consistent but divergent from host child bookkeeping; the cross-family invoke guard only catches family-mismatched invokes, not same-name host-modeled classes). What a fix requires: reconcile the dual child bookkeeping — either make RecyclerView's dex-side child attach/detach the single source of truth mirrored into the host tree (attachViewToParent/addView interceptions exist but scrap/transient paths are dex-only by design), or converge measure by pinning measured dimensions consistently across the host/dex boundary. |
| K-9 Mail | `com.fsck.k9` | 🟢 | **Renders real UI, interactive navigation verified** — onboarding screen (envelope logo, "K-9 Mail" title, description, Get started button, Mozilla/Thunderbird footer); clicking Get started navigates to the Add Account screen — compose touch input + navigation work. Feature-flag flow resolves end-to-end (DataStore+protobuf); the text-button phantom-fill bug (label hidden under a stale lavender fill) is FIXED — root cause was unimplemented `Paint.getColorLong`: compose drawscope guards paint writes with a `color != target` readback through the API-34 long getter, so a transparent target compared equal to the zero default and the write was skipped, leaving stale paint on the shared fill paint. Post-#263 regression-verified: three-level interactive navigation — welcome → Get started → Add Account → email-account setup form (Sign in with Thundermail / Scan QR / Email field / Back+Next) — md5 chain f24e40ef→bed4ac76→fb6771ed. Post-fix regression-verified: four-level navigation — welcome → Add Account → account-setup form — with the whole outlined-button family (Sign in with Thundermail / Scan QR code / Back) now rendering borders+labels correctly, md5 31de0f6d for the setup form. Visual fidelity further improved after the Paint stroke cap/join/miter round-trip + DataInputStream primitive-read coverage: the welcome screen now renders the full hero artwork (envelope-robot image), correct dark theme background, and the Import K-9 settings label in visible white-on-dark (md5 52573374) — near-complete first-screen fidelity. |
| Tusky | `com.keylesspalace.tusky` | 🟢 | **Renders real UI**: login screen with vector elephant mascot, "Which instance?" prompt, Login with Tusky button, correct dark theming; MainActivity→LoginActivity flow works — dagger graph initializes fully after #180/#182; remaining: appcompat onPostCreate check, onCreateOptionsMenu |
| FairEmail | `eu.faircode.email` | 🟢 | **Renders real UI**: welcome screen with action bar, intro paragraphs, EULA text after ProcessHandle surface (#184); lifecycle zero crashes — minor theme contrast artifacts (light text on light background) |
| Neumorphic Calculator | `com.neumorphic.calculator` | ⛔ | Flutter app — the entire UI runs in `libflutter.so`'s Dart VM, outside the dex runtime's scope |
| AntennaPod | `de.danoeh.antennapod` | 🟢 | **Renders real UI**: welcome screen centered with app icon, "Welcome to AntennaPod!" text, hint arrow graphic. Splash→MainActivity works (RxJava subscribeOn→observeOn→Handler chain). Fixed: Callable-only drain dispatch, setTheme, generateViewId, foreign-LP wrap, sw600dp qualifier selection |
| Privacy Friendly Solitaire | `org.secuso.privacyfriendlysolitaire` | 🟢 | Real UI visually verified — welcome screen with card suit vector images, headline, description, SKIP/NEXT buttons, page dots |
| NetTools | `xyz.pisoj.og.nettools` | 🟡 | Preferences screen renders — sliders, text values, FAB all present; main UI overlaps behind (window layering) and a spinner shows `object@105` (toString resolution gap); earlier no-window symptom was stale-data flake |
| PF Memory | `org.secuso.privacyfriendlymemory` | 🟢 | Welcome dialog renders over main content — title, game-mode icons, instructions, Okay/View Help buttons (first framework-fragment dialog app) |
| PF Tape Measure | `org.secuso.privacyfriendlytapemeasure` | 🟢 | Welcome screen renders fully — embedded photo image, title, description, Skip/Next buttons, page dots all correct |
| Shorty | `org.billthefarmer.shorty` | 🟡 | Real UI renders — instructions, Play/Stop/Pause/Resume checkboxes, station name/url fields, Cancel/Create buttons — but significant row/control overlap (measure family) |
| FreeOTP | `org.fedorahosted.freeotp` | 🟢 | Real UI visually verified — onboarding renders "Welcome to FreeOTP 2.0" with logo (FragmentStateAdapter/ViewPager2 path fixed) |
| GPS Locker | `com.github.mrrar.gps_locker` | 🟢 | Main screen renders fully — Enable GPS button, Lock GPS checkbox with green checkmark, correct dark-on-light text |
| Little Music Player | `com.martinmimigames.littlemusicplayer` | 🟢 | Full setup screen renders perfectly — headings, instructions, button — since day/night now follows host appearance (#293) |
| SubRead Dictionary | `space.subread.dictionary` | 🟢 | Setup screen renders perfectly — title, multi-paragraph text, section headers, styled buttons, dividers, empty states all correct |
| Flashlight | `com.simplemobiletools.flashlight` | 🟡 | Splash activity dispatches and real content renders (SOS control, dark theme) after the androidx.startup lenient-ctor fix (#310) and lifecycle trilogy (#334/#335/#337) — but children overlap at the top-left corner: layout positions never materialize below the root containers (shared collapse family) |
| Melodeon (billthefarmer) | `org.billthefarmer.melodeon` | 🟢 | Real UI visually verified — full instrument UI: bellows texture background, button rows left+right, toolbar with settings, key label — custom-drawn views render correctly |
| Gridle (billthefarmer) | `org.billthefarmer.gridle` | 🟢 | Real UI visually verified — full word-search game: letter grid renders with correct positions, green/yellow word highlights, score counter, title bar, toolbar icons — pixel-perfect |
| Notes (billthefarmer) | `org.billthefarmer.notes` | 🟡 | Full toolbar renders pixel-perfect (hamburger, add, folder, search, print, share, overflow), dark theme, edit FAB bottom-right — content area empty (fresh-install first note unverified) |
| Print (billthefarmer) | `org.billthefarmer.print` | 🟢 | Real UI visually verified — full formatted help text renders: headings, bold, hyperlinks, bullet lists, correct vertical layout; printer icon; zero exceptions |
| HashDroid | `com.hobbyone.HashDroid` | 🟢 | Real UI visually verified — tab bar lays out horizontally (Hash a text/file, Compare hashes), embedded-activity tab content renders: hash-function selector, input labels, upper-case checkbox, Calculate button |
| RPN Calculator | `com.ath0.rpn` | 🟢 | Real UI visually verified — RPN calculator renders digit pad (7-9/4-6/1-3 correctly placed), 0.00 display, title bar, overflow menu, SWAP/ENTER function keys; side columns clip at window width |
| Signal Generator | `org.billthefarmer.siggen` | 🟡 | Toolbar renders (menu, bookmark, plus, settings icons) but the waveform canvas content is blank — custom-drawn view path gap |
| Hayago | `com.biotstoiq.hayago` | 🟢 | Real UI visually verified — both timer areas render large "10:00" digits (light/dark themed), control strip with settings/reset/help icons and +/- labels; minor middle-row overlap remains (since #303) |
| Packages Info | `com.oF2pks.applicationsinfo` | 🟡 | Action bar + title render; package list empty — ovelo's PackageManager enumerates zero packages (correct for empty inventory, needs enumeration support) |
| Scribe4 | `eu.veldsoft.scribe4` | 🟢 | Splash/menu screen renders fully — rich image content (slot-game art, PLAY NOW button) pixel-complete |
| Simple Chess Clock | `com.chessclock.android` | 🟢 | Real UI visually verified — both player clocks render large white "10:00" digits on the two clock areas (since #300 crash fix + #303 weight-measure fix); minor centering cosmetics remain |
| Bad Pixels | `tk.al54.dev.badpixels` | 🟢 | Correct initial state — black fullscreen, centered white title/instructions/version text |
| Signboard | `com.veszelovszki.signboard` | 🟢 | Big-text display renders exactly right — black fullscreen with centered white placeholder text |
| Libra | `de.markusfisch.android.libra` | 🟢 | Real UI visually verified — first-run screen renders Preferences action, centered "No issues yet." empty-state text, + FAB bottom-right; zero exceptions; strings confirmed genuine app resources |
| Simple File Explorer | `com.martinmimigames.simplefileexplorer` | 🟢 | Real UI visually verified — full file-manager screen renders: path bar, filter field, back/menu buttons, folder rows (Android/Documents/Download/Music/Pictures) with icons, readme.md file entry, real disk stats (Available/Capacity) — live directory enumeration works end-to-end; zero exceptions |
| Tiny Music Player | `com.martinmimigames.tinymusicplayer` | 🟡 | Window opens without exceptions (#319 SAF-cancellation fix) but content area blank — the app depends on SAF folder picking for all content, which ovelo cannot service yet |
| ShaderEditor | `de.markusfisch.android.shadereditor` | 🟡 | Chrome renders — toolbar with 1/32 page indicator, icons, dark theme, bottom editing bar with shader-symbol keys — full lifecycle completes in dex with zero exceptions, but the GLSurfaceView shader preview stays black (GL path) |
| WaveLines | `de.markusfisch.android.wavelines` | 🟡 | Window renders dark canvas + working + FAB, zero exceptions — but the wave-line visualization content is unverifiable (audio-reactive path); cannot confirm whether empty first-run state is correct |
| Solver | `org.billthefarmer.solver` | 🟢 | Real UI visually verified — wordle-solver letter grid with green/yellow rows, cell borders, input text, action bar all render |
| Specie | `org.billthefarmer.specie` | 🟢 | Real UI visually verified — live exchange rates fetched over network (timestamped), pixel-crisp flag images, properly spaced currency rows |
| Scope | `org.billthefarmer.scope` | 🟢 | Real UI visually verified — oscilloscope graticule grid (green lines on black) fills the display, action bar controls render |
| Alarm Klock | `com.angrydoughnuts.android.alarmclock` | 🟢 | Real UI: title bar with overflow menu, correct empty alarm list state, add-alarm button — layout correct |
| Next (pcinpact) | `com.pcinpact` | 🟡 | Real about dialog renders (title, French descriptive text, buttons, actionbar icons) but text/buttons overlap and actionbar title clipped |
| Maxistar Textpad | `com.maxistar.textpad` | 🟡 | Real editor UI (search bar, button, placeholder text) renders; editor surface is dark (DayNight theme) and the top action row is cramped |
| Print | `org.billthefarmer.print` | 🟢 | Real UI visually verified — rich text document with printer image, bold headings, hyperlinks, bulleted lists all render |
| Gurgle | `org.billthefarmer.gurgle` | 🟢 | Real UI visually verified — word-game grid, full QWERTY keyboard, action bar icons all render |
| Gridle | `org.billthefarmer.gridle` | 🟢 | Real UI visually verified — letter grid with green/yellow/grey game-state coloring, score, action bar all render |
| Gurgle (billthefarmer) | `org.billthefarmer.gurgle` | 🟢 | Real UI visually verified — Wordle-style game renders completely: 6×5 letter grid, full QWERTY keyboard rows, toolbar with hamburger/refresh/share icons — custom-drawn game views correct |
| Shorty (billthefarmer) | `org.billthefarmer.shorty` | 🟢 | Real UI visually verified — full shortcut-creation UI: toolbar, Play/Stop/Pause/Resume checkboxes, station name/url input fields, Cancel/Create buttons all render coherently |
| Editor (billthefarmer) | `org.billthefarmer.editor` | 🟡 | Toolbar renders correctly (edit/new/open icons); text editing area blank — unverified whether empty-document state renders correctly |
| Buses | `org.billthefarmer.buses` | 🟢 | Real UI visually verified — full OpenStreetMap tile map renders with city labels, roads, scale bar, attribution, action bar icons, location button |
| Privacy Friendly Notes | `org.secuso.privacyfriendlynotes` | 🟢 | Real UI visually verified — welcome screen with notepad image, headline, description, Skip/Next buttons, page dots |
| Melodeon | `org.billthefarmer.melodeon` | 🟢 | Real UI visually verified — bellows background image, melody + bass button boards, action bar with settings gear and key selector all render |
| Accordion | `org.billthefarmer.accordion` | 🟢 | Real UI visually verified — mother-of-pearl body texture, full melody + bass button boards, action bar with settings gear and layout selector all render |
| Signboard | `com.veszelovszki.signboard` | 🟢 | Correct initial state — black fullscreen board with centered white "Long-press to edit" instruction text |
| Privacy Friendly Sketching | `org.secuso.privacyfriendlysketching` | 🟢 | Real UI visually verified — welcome screen with color-palette image, headline, description, Skip/Next buttons, page dots |
| Privacy Friendly To-Do List | `org.secuso.privacyfriendlytodolist` | 🟢 | Real UI visually verified — welcome screen with todo-list image, headline, description, Skip/Next buttons, page dots |
| Privacy Friendly Sudoku | `org.secuso.privacyfriendlysudoku` | 🟢 | Real UI visually verified — welcome screen with sudoku-grid letter graphic, headline, description, Skip/Next buttons, page dots |
| Privacy Friendly Password Generator | `org.secuso.privacyfriendlypasswordgenerator` | 🟢 | Real UI visually verified — welcome screen with themed background, headline, asterisk graphic, description, SKIP/Next buttons, page dots |
| AnySoftKeyboard | `com.menny.android.anysoftkeyboard` | 🟢 | Real UI visually verified — welcome screen with correct multi-paragraph typography, themed background, setup link; center logo image missing (minor) |
| Accordion (billthefarmer) | `org.billthefarmer.accordion` | 🟢 | Real UI visually verified — photographic bellows background, full 31-button pearlescent button board in correct positions, instrument spinner in action bar, settings icon |
| Crossword (billthefarmer) | `org.billthefarmer.crossword` | 🟢 | Real UI visually verified — toolbar icons, letter-count label, anagram letter rows (green/yellow) all render correctly |
| Currency (billthefarmer) | `org.billthefarmer.currency` | 🟢 | Real UI visually verified — live network rates (dated update stamp) with full-size national flags, codes, symbols, rates, and currency names all legible per row; slight row overlap remains (since #303) |
| TripleCamel | `com.ebaschiera.triplecamel` | 🟡 | Title bar renders; body is a small partial grey/white box, most content missing |
| Diary (billthefarmer) | `org.billthefarmer.diary` | 🟡 | Renders real UI — nav arrows, calendar icon, search field, overflow menu, FAB — but action-bar items overlap the search field (measure defect) |
| Notes (billthefarmer) | `org.billthefarmer.notes` | 🟢 | Real UI visually verified — toolbar vector icons (menu/new/open/search/print/share), overflow menu, FAB, themed surface all render correctly |
| Tuner (billthefarmer) | `org.billthefarmer.tuner` | 🟡 | Flaky startup race: when it survives, the full UI renders — toolbar with temperament dropdown, custom-drawn green oscilloscope grid, panel sections, seekbar — but pre-fix builds intermittently SIGSEGVed in the first frame or never materialized a window (timing-dependent; suppressed by instrumentation) |
| Editor (billthefarmer) | `org.billthefarmer.editor` | 🟢 | Real UI visually verified — toolbar with vector action icons (edit/new/open), overflow menu, themed editing surface all render correctly on first launch |
| Privacy Friendly Dicer (secuso) | `org.secuso.privacyfriendlydicer` | 🟢 | Real UI visually verified — welcome onboarding renders completely: title, isometric 3D die graphic with correct faces and pips, full-bleed color background, Okay button |
| Applications Info | `com.oF2pks.applicationsinfo` | 🟡 | Toolbar with correct title renders; content area empty — installed-package enumeration unimplemented upstream |
| GPS Locker | `com.github.mrrar.gps_locker` | 🟡 | Real UI with live state: Enable GPS row, Lock GPS checkbox, working Toast ("Service Started") — layout degraded (missing app bar, oversized text) |
| Accordion (billthefarmer) | `org.billthefarmer.accordion` | 🟢 | Real UI visually verified — full instrument UI: bellows texture, button grid left+right, toolbar with settings and layout label — custom-drawn views correct |
| Diary (billthefarmer) | `org.billthefarmer.diary` | 🟡 | Toolbar fully renders (navigation, calendar, search, overflow) plus pencil FAB; entry editing area blank — unverified whether empty-entry state is correct |
| Tuner (billthefarmer) | `org.billthefarmer.tuner` | 🔴 | Lifecycle fully dispatches, then host process SIGSEGVs in the render loop — timing/race-dependent crash (does not reproduce under lldb), same family as Crossword |
| Clock (fossify) | `org.fossify.clock` | 🟢 | Real UI visually verified — live ticking clock with correct current time + date, FAB, bottom tab bar (Clock/Alarm/Stopwatch/Timer) — androidx app rendering essentially perfectly, timer-driven updates work |
| Paint (fossify) | `org.fossify.paint` | 🟢 | Real UI visually verified — Save/Clear/Share toolbar, tool icons, color picker swatch, canvas area, brush-size slider all render correctly |
| Voice Recorder (fossify) | `org.fossify.voicerecorder` | 🟢 | Real UI visually verified — search header, empty recording list (correct initial state), mic FAB, bottom tabs (Recorder/Player/Recycle Bin) |
| OpenCamera | `net.sourceforge.opencamera` | 🟡 | Runs and renders real UI — first-run help dialog with correct text and buttons — but layout measurement is visibly wrong (button labels overlap/overflow); camera preview black (no guest camera hardware) |
| Jellyfin | `org.jellyfin.mobile` | 🟡 | Launches without crashes; renders only a sparse dialog (Cancel button) — the app's core UI is WebView-based, which the runtime does not provide |

## Degraded host paths

Non-fatal degradations observed across apps, with exact status:

| Path | Status | Detail |
| --- | --- | --- |
| `fcntl(F_DUPFD)` EINVAL | benign — no fix needed | arises only for ovelo's virtual stand-in fds (pipes/sockets that have no host fd); guests treat the error as non-fatal and fall back. Correct behavior would require a full virtual-fd duplication layer with no observed consumer |
| Shizuku root-service absence | graceful | apps that probe for Shizuku (root workflow helper) receive clean absence; root-required features stay unavailable, everything else works. Truly external: requires a rooted-Android-equivalent privilege model ovelo does not emulate |
| `FileSystemException` message fidelity | deferred — needs repro harness | empty detail-message slots lose the syscall path/reason strings; printStackTrace already falls back to virtual getMessage (#187). Exact requirement: a repro harness that traces constructor field writes vs getMessage reads for a thrown instance to pin down which constructor variant loses the detail |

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
