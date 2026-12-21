# APK compatibility snapshot

Curated on 2026-12-08 from the compatibility evidence landed on `main` up to
that date. This file is the current orientation document, not a certification
matrix. Most rows are manual, point-in-time results; only the small gate
subset below is exercised deterministically.

The pre-cleanup chronology — including probe evidence, corrections, fixed-bug
postmortems, and superseded hypotheses — is archived in
[`docs/archive/compat-journal-2026-12-08.md`](archive/compat-journal-2026-12-08.md).
Do not treat the archive as current truth.

## Status meanings

- 🟢 **verified milestone** — at least one real, non-trivial UI or data flow
  rendered/worked end-to-end in a recorded probe. This does **not** imply
  feature completeness or that every input path works.
- 🟡 **partial** — installs and runs guest code, sometimes with real UI, but
  the core flow is blocked, unreliable, or unverified.
- 🔴 **blocked** — cannot reach a useful UI flow in the current runtime.
- ⛔ **out of scope** — depends on surface the runtime intentionally does not
  support (GMS/Play Integrity, Flutter/Dart UI, DRM, or similar).

## Deterministic regression coverage

`tools/run-all-gates.sh` currently covers only:

- canonical boot captures for K-9 Mail, Open Sudoku, Fossify Calculator, and
  Fossify Notes;
- K-9 typing, delete, backspace, and shift-selection replacement;
- Fossify Notes typing and persistence across relaunch;
- Fossify Voice Recorder recording finalization.

Everything else in the table is the latest recorded manual milestone, not a
continuously verified guarantee. The selection and Voice Recorder gates are
additionally known to be timing/composition flaky in some boots even without
a product-code regression; the Voice Recorder failure mode was root-confirmed
as pre-tap composition collapse in a 7/8-green gate run.

## Cross-cutting limits and active risks

- **No GMS/Play Integrity/DRM substitute.** Apps that require them remain out
  of scope.
- **Native code support is partial.** ARM64 ELF loading and JNI execute real
  code for selected libraries, but arbitrary JNA/uniffi-style native interop
  is not supported.
- **GL support is partial and split by path.** Dex-side GLES compatibility is
  interpreted/flattened through the CPU/2D pipeline, while selected native
  renderers can forward GL calls to macOS OpenGL through a CGL/FBO bridge.
  Neither path is a complete EGL/GLES/Vulkan implementation.
- **WebView is partial.** Enough structure exists for some simple content and
  find requests, but there is no general Chromium-compatible WebView.
- **Compose is partial.** Several Compose apps render real screens, but
  recomposition timing, transitions, measure reentrancy, and coroutine-driven
  state progression still produce app-specific stalls.
- **The kotlinx coroutine machinery itself is exonerated** — scheduler,
  dispatch, and resume semantics all verified live; every stall root-caused
  so far was a host-defect cascade (socket semantics, type versioning,
  identity gaps). K-9's full autodiscovery arc completes end-to-end. The
  tasks.org detail navigation is verified working end-to-end: row tap →
  StateFlow write → GlobalSnapshotManager apply drain → recomposition →
  LaunchedEffect/detail composition (cont.919).
- **KeePassDX entry fields populate and render end-to-end.** Username and
  password values draw in the entry screen (kp759 evidence): the final leaf
  was `View.findViewWithTag`, which had no host implementation at all —
  every row lookup returned null and the writes silently no-op'd. Before
  that, dex-allocated `SpannableStringBuilder` mutations were fixed to
  carry the buffer in the P_DATA lane. Entry rows lay out correctly after
  programmatic `RelativeLayout.addRule` interception plus lp-aware measure
  specs, empty rows hide correctly, and the kp201 TLS freeze is fixed.
  Title duplicate draw, TIL box outlines, white bars, the `[icon]`
  ImageSpan placeholder, and unlock-card collapse remain.
- **Composition/layout state can vary across boots.** Voice Recorder and the
  selection gate have both observed collapsed or stale compositions without a
  corresponding product-code regression; treat single gate failures as signals
  to retry, not proof.
- **Silent method-resolution misses remain a correctness hazard.**
  `OVELO_RESMISS` is useful instrumentation, but the OpenKeychain fastadapter
  crash initially correlated with misses was ultimately root-caused to host
  SparseArray ordering/`indexOfKey` complement semantics and fixed. Treat
  correlation evidence as a hypothesis, not proof.
- **Microphone/audio-input capture is unimplemented.** `AudioRecord` returns
  valid silent input and `MediaRecorder` finalization writes silent output even
  when the host has audio hardware, so waveform or microphone-driven behavior
  is absent.
- **Idle CPU is still nonzero.** A settled Fossify Notes window was measured
  around 10–14% of one core; damage-driven frame scheduling is deliberately
  deferred because it interacts with timing-sensitive probes.

## dexrt unit-correctness program

Alongside the app-level evidence below, the JDK compatibility layer carries a
probe-driven unit-correctness program in `ovelo-dexrt`'s `#[cfg(test)]` suite
(~3690 tests as of 2026-11-20, all green on main). The method: write the java
contract as a failing-first pin, then fix the runtime — 326 runtime defects
have been found and fixed this way (silent clamps, constant-stand-in answers,
argument starvation, contract violations, hash-index corruption), each pinned
against regression. The same program now includes invariant-fuzz lanes that
differential-test the collections/string/bitset/regex/buffer surfaces against
oracle models over hundreds of randomized rounds. Dispatch-allocation
censuses (scalar/reference/exception lanes) run in the same suite and hold
their floors. Deep implementation notes and per-defect
evidence live in `docs/investigating.md`; this section is the stable summary.
Known documented deviations (typed holes the probes deliberately do not
assert): full Java serialization, NIO nonblocking selector internals,
guest-side TLS/SSLEngine, JDBC — all deferred as out of the Android-app
corpus or requiring redesign.

## Verified app snapshot

| App | Package | Status | Latest curated notes |
|-----|---------|--------|----------------------|
| Applications Info | `com.oF2pks.applicationsinfo` | 🟡 | Broad legacy-UI coverage verified: package list/detail, dialogs, search, manifest viewing, sorting, scrolling, and some cross-app launches. Still feature-incomplete and visually rough. |
| GPS Locker | `com.github.mrrar.gps_locker` | 🟢 | Simple main UI renders correctly: Enable GPS button, Lock GPS checkbox, and icon. |
| Sleep Timer | `fr.smarquis.sleeptimer` | ⚪ | Tile-only app — the manifest declares no launcher activity (services/receivers only, cont.1648); nothing to launch even on a real device without the quick-settings tile surface. |
| HashDroid | `com.hobbyone.HashDroid` | 🟢 | Main hash UI renders correctly with tabs, algorithm selector, input field, checkbox, and Calculate button. |
| Fossify Calculator | `org.fossify.math` | 🟢 | Keypad/display render correctly, scripted `7 + 8 =` writes `15`, and division is exact (`159 ÷ 2 = 79.5`); append-after-equals behavior is source-verified as faithful Fossify behavior. |
| Fossify Messages | `org.fossify.messages` | 🟢 | Real first-run UI renders: green toolbar, empty state, conversation CTA, and FAB. |
| Fossify Music Player | `org.fossify.musicplayer` | 🟢 | Real UI renders including toolbar, track count, now-playing bar, seeded track, controls, and tabs; startup is slow because media/session initialization is expensive. |
| Fossify Keyboard | `org.fossify.keyboard` | 🟢 | Settings/onboarding UI renders. The Android IME itself is not usable as a host keyboard. |
| Fossify Phone | `org.fossify.phone` | 🟢 | Real initial UI renders: toolbar actions, empty contacts state, permission dialogs, and bottom tabs. |
| Mod DH Keyboard | `io.github.colemakmods.mod_dh` | 🟡 | Lifecycle and some instruction UI render, but layout is partly obscured; IME use is outside the current host integration. |
| Fossify Notes | `org.fossify.notes` | 🟢 | Note list/editor render, typed text is regression-gated, and a note persists across relaunch. Deletion was manually verified; deterministic delete/backspace gates currently target K-9 rather than Notes. |
| Fossify Gallery | `org.fossify.gallery` | 🟢 | Folder grid and real item counts render; Glide fetch/decode/transform/draw works for the verified fixture. |
| Fossify Voice Recorder | `org.fossify.voicerecorder` | 🟢 | Recorder/player UI, SAF listing, recording finalization, durations, seek position, and playback state are verified. Recorded audio is silent because microphone/audio-input capture is unimplemented; gate boots can still hit composition/layout collapse flake. |
| Fossify Calendar | `org.fossify.calendar` | 🟢 | Month grid renders real calendar structure. Day view is device-faithful: it is an events list (not an hour grid), so with zero events the content area is correctly empty. Write path verified end-to-end (cont.6979): FAB → speed-dial → event editor renders correctly → typing lands → save → upstream reminder-warning dialog → event persists into events.db and the async read chain (db query → callback → runOnUiThread → adapter) fires. The event row renders correctly in the day list (cont.6980). Residual: cosmetic text-advance overlap, minor dialog title/body spacing. |
| Fossify Paint | `org.fossify.paint` | 🟢 | Toolbar/tools/color controls render and canvas input is pixel-accurate in the verified upper-canvas area; minor layout overlap remains. |
| Fossify Contacts | `org.fossify.contacts` | 🟢 | Empty-state contacts UI, toolbar, filter action, FAB, and bottom tabs render correctly. |
| Fossify File Manager | `org.fossify.filemanager` | 🟢 | Internal-storage listing with real folder names/counts, file size, FAB, and bottom tabs renders correctly. |
| Fossify Documents | `org.fossify.documents` | 🟡 | Lifecycle completes, but the Compose document UI does not yet have a useful render path. |
| Fossify Home | `org.fossify.home` | 🟢 | Correct clean-install empty grid state renders. |
| BMI Calculator | `com.github.characterdog.bmicalculator` | 🟡 | ConstraintLayout form labels and fields render, but layout remains rough. |
| Bouncy (pinball, libGDX) | `com.dozingcatsoftware.bouncy` | 🟡 | Menu-to-table flow is playable in the GLES shim and box2d native physics runs; performance and GL coverage are limited. |
| Open Sudoku | `org.moire.opensudoku` | 🟢 | Full flow verified end-to-end: launcher renders fully, compose card navigation works (Browse Puzzles folder list with real solve counts/progress), and Continue Game opens the real in-progress puzzle — board with live game state (mistake-highlighted cells, running timer, input pad with digit selection) and working cell-selection interaction (tap moves the highlight, timer advances live). The compose-measure launcher leaf is closed. |
| Tiny Weather Forecast Germany | `de.kaffeemitkoffein.tinyweatherforecastgermany` | 🟢 | Welcome pager renders correctly. |
| NewPipe | `org.schabi.newpipe` | 🟢 | Live kiosk tab can fetch and render real Innertube titles/channels/thumbnails; subscription-dependent empty tabs are expected. |
| F-Droid | `org.fdroid.fdroid` | 🟢 | Repository index sync, Discover rows, icons, and search input work; startup/sync/composition remain slow. |
| Foxy Droid | `nya.kitsunyan.foxydroid` | 🟢 | Repository sync populates the local database and the Available tab renders real application rows with icons end-to-end; search, details, and install interaction remain unverified. |
| 2048 (AndStatus) | `org.andstatus.game2048` | 🟡 | Splash textures render through the GLES pipeline, but text batching/gameplay are very slow under interpretation. |
| Snakes (drugi) | `red.drugi.snakes` | 🟡 | Godot lifecycle completes, but the verified window remains blank/GL-limited and lifecycle error surface remains. |
| Aegis Authenticator | `com.beemdevelopment.aegis` | 🟢 | Intro wizard and logo/content render with ViewPager2 materialization; header overlap remains. |
| Binary Eye | `de.markusfisch.android.binaryeye` | 🟢 | Scanner chrome, flash control, zoom slider, and scan frame render; preview is black because camera hardware is absent. |
| Decred Widget | `com.simpledecredwidget` | 🟡 | Widget-provider app: ACRA initializes cleanly (annotationType reflection fixed, cont.1733), zero exceptions; the configurator activity finishing immediately is app-intended widget-only behavior — no launcher UI flow exists to verify. |
| Pie Launcher | `de.markusfisch.android.pielauncher` | 🟢 | Fully working: indexing completes and the edge-swipe pie menu renders installed-app icons (backing-scan sibling exclusion + insertWithOnConflict conflict algorithms). |
| Orgzly Revived | `com.orgzlyrevived` | 🟢 | Main notebook list renders real seeded content; drawer/editor interactions are still unverified and minor UI glitches remain. |
| Notes (billthefarmer) | `org.billthefarmer.notes` | 🟢 | Full toolbar, editor surface, and FAB render; empty content is correct for a fresh install. |
| Fossify Camera | `org.fossify.camera` | 🟡 | Camera chrome renders, but mode labels overlap and preview is black without camera hardware. |
| Privacy Friendly 2048 | `org.secuso.privacyfriendly2048` | 🟢 | Main menu and animated content render after the alpha/resource fixes; in-game interaction is unverified. |
| Privacy Friendly Memory | `org.secuso.privacyfriendlymemory` | 🟢 | Main menu renders fully with onboarding bypassed. |
| Privacy Friendly To-Do List | `org.secuso.privacyfriendlytodolist` | 🟢 | Main screen, empty state, and FAB render with onboarding bypassed; some icons are imperfect. |
| KeePassDX | `com.kunzisoft.keepass.libre` | 🟢 | Vault creation, write/read roundtrip, unlock, database parse, group/entry-list display, and entry navigation verified. Entry field values populate and render end-to-end (username/password visible; password masked per PasswordTransformationMethod display semantics). ImageSpan placeholders blank instead of rendering `[icon]` literals; widget defaults resolve per-context so ContextThemeWrapper-based borderless buttons no longer paint opaque white. The measure-collapse family (full-height TabLayout occlusion, TIL/unlock vertical collapse) is fixed at the root — child measure specs now follow AOSP getChildMeasureSpec semantics — and the group screen renders its title bar, menu text, rows, and FABs. The file-select screen renders faithful green toolbars end-to-end: the white band/slab family is fixed at the root (image/textless buttons no longer fall back to the legacy gray face; layer-list intrinsic sizes honor XML `<size>`/insets). The entry screen renders its green-tinted background uniformly with correct username/password rows and copy icons (kpbg1 evidence); remaining caveats: icon fill/tint chain artifacts at toolbar and CTL positions (the vector-tint PorterDuff SRC_IN masking lane is implemented and the white-slab family is closed; the icon-frame artifact is attribution-resolved: the painted CTL icon views are programmatic (style-arm) instances whose amber oval background is design-correct and now renders as a circle rather than a box — the remaining divergence is layering/positioning, not color), The CTL expansion measure-collapse is fixed at the root (host container measure now floors at minWidth/minHeight per AOSP — the entry detail renders its expanded 180dp header with centered circular icon) and the selector rest-state mining fix restored the bottom tab bar to its surface color; remaining caveats: toolbar title width compression, the entry-icon composition (the nested-group vector transform fix — double-composed stack matrices plus pre-scale translation ordering — repaired the whole SVG-converted icon family at the root: the collapsed 32x32 glyph now rasterizes into the bitmap, color lane open; the expanded 96x96 white-flood lane is open and generation-side). The toolbar-icon primary-resolution family is fixed at the root: vector path data compiled by aapt into string-resource references now resolves through the arsc string table (design_ic_visibility / m3_password_eye / mtrl_switch_thumb all rasterize), animated-selector roots rasterize their resting-state item, homeAsUpIndicator falls back to the appcompat abc back arrow (kpfn138 evidence), and the bitmap deepscan no longer escapes drawable object graphs into shared context/resources territory (the three-toolbar-views-sharing-one-card-raster cross-contamination, cont.1199), both collapsed and expanded titles visible simultaneously (the material crossfade/expansion-fraction lane). The vector glyph draw-time parse lane is fixed at the root: android.util.PathParser (the mini-language androidx VectorDrawableCompat parses every path through) is implemented end-to-end with smooth-curve reflection and relative accumulation — the password-row visibility eye renders for the first time (kpfn142 evidence, pathdata_parser regression). Icon tint lanes are plumbed end-to-end (xml attr, setImageTintList, legacy ImageView.setColorFilter int, drawable setTint/setTintList, and a dex object-graph ColorStateList scan for DrawableCompat dex-side tints); the entry-row copy/eye icons verifiably tint to the material colorControlNormal value per their dex behavior (kpfn158 dxt evidence) — the amber-of-production divergence is attribution-resolved as entry-type colorConfig lanes/version skew rather than a missing tint mechanism. The wrap/wrap icon measure-collapse is fixed at the root (host leaf desired now seeds from the adopted bitmap dims per AOSP ImageView intrinsic-size resolution — the appbar expands to 180px with the key glyph rendering at content size, kpfn126 evidence; the white-flood bitmap generation lane and the empty-blitter-source family remain open). The zero-tint invisibility family is fixed at the root: API-34/Compose packed-long color filters had their ARGB truncated to the zero low word, tinting 183 bitmap draws transparent black — colors now unpack the high word and previously invisible toolbar icons begin painting (kpfn195 evidence), FAB/end positioning offsets, white status strip, incomplete edit/save coverage. The framework-image non-painting lane is fixed at the root: ImageView src content (host BitmapDrawable, no dex draw anywhere) never reached the flattened display stream — the capture now synthesizes the bitmap op directly, and the key glyph paints inside the icon circle with toolbar/row icons visible (kpfn123 evidence); OVELO_NIGHTMODE=1 renders the entry detail production-near in dark theme (kpfn124 evidence). The fragment-lifecycle crash chain is fixed at the root (child FragmentManager mNonConfig backfill in both inflation and programmatic attach paths — zero onStart/onResume crashes across full navigation) and the CTL expanded title renders its full text (degenerate StaticLayout width now reads unbounded — kpfn93/kpfn97 before/after evidence). The options-menu crash/dedup family is fixed at the root (size-gated re-inflation of dex menus — findItem NPE cascade zero, duplicate overlapping item artifacts gone, kpfn209 evidence) and the action-icon paint family is fixed at the root end-to-end: setCompoundDrawables now requests layout+invalidation per AOSP (menu items no longer freeze at 0x0 measure), ActionMenuItemView honors icon-only display semantics, and the TextView draw lane paints the extracted compound-icon image slot — copy/eye/bottom-bar icons and white menu glyphs render (kpfn219/kpfn239 evidence); remaining divergence in the toolbar is positioning/tint detail (icons render left-clustered vs right-spread), the expanded-header icon glyph color lane (empty-entry-Color parse/fallback family), and the bottom-left lock-button amber slab. The overflow-menu lane is fixed end-to-end at the root: constructor-time style-src resolution was gated by a class_descriptor_of coverage hole (plain-instance receivers returned nothing) and the framework-internal actionOverflowButtonStyle chain was missing — both repaired with AOSP-verified values and the ⋮ glyph rasterizes at the toolbar far-right (kpfn299 evidence); appcompat constructor src resolution now additionally fires because getDrawable honors the AOSP null-when-unset contract (a global unlock for every style-driven appcompat widget). The fragment-lifecycle cascade family is fixed at the root: host wiring lanes keyed androidx fragment field writes by the concrete Impl types while the dex declares them abstractly — exact (name,type) resolution silently dropped every write, NPEing each child fragment's performAttach — field resolution now falls back to name-only matching and the probe census went 12→0 with transformative healing (white-circle artifacts gone, eye/copy icons correctly positioned, green pencil FAB rendering; kpfn314/kpfn315 evidence). Dead-activity popup roots no longer composite (overlay lane owner-filtered). Remaining divergence: nondeterministic menu-icon tint (white/black variance across identical runs — cfnew creation census is deterministic, so the variance is downstream in generation-overlap compositing), title duplication, the frameless Title-row lane, and the key-glyph color remainder. ColorStateList resting-state resolution is fixed at the root — positive state bits no longer match at rest per AOSP StateSet, so material3 statelists resolve their default row and entry-list labels paint their correct dark color instead of the state_selected white (cont.1770 evidence); the ?attr/-typed item-color lane resolves through theme attribute chains. The double attachController family is fixed at the root — the host static-inflate compensation no longer re-invokes attachController on dex-attached managers, so second-activity fragment chains complete end-to-end instead of dying mid-setContentView (cont.1790); TreeSet/TreeMap sorted insertion is binary (cont.1796) and natural string comparison resolves without class-resolution allocation (cont.1799). The entry-open freeze family is fixed at the root: quantum suspension was suppressed inside static initializers, so the Nbvcxz entropy-dictionary clinit starved the drain — clinit suspension is now default-on and EntryFragment/EntryHistoryFragment both reach onViewCreated with the drain live throughout (cont.1880-1882 evidence; measured entropy build span ~510ms in docs/evidence/nbvcxz-wallclock-cont1885.md); scripted test1234 input verifiably lands in the unlock field end-to-end; scripted editing lands EDITED end-to-end through save+back navigation. The icon/color cosmetic family is fixed at the root end-to-end: content-less ripple/selectable backgrounds no longer paint as opaque accent blocks (theme-reference chains through appcompat attrs are chased), tint lanes no longer write RGB into transparent pixels, and ColorStateList resting colors resolve `?attr` references instead of leaking raw resource ids as fills — copy/eye glyphs render correctly and the edit-form bottom bar shows correct tonal button colors (cont.1936-1939 evidence). Open: the editor screen's editable field never materializes — PasswordTextFieldView inflates without its EditText child (cont.1887 scanroot evidence); the empty-dialog white-box lane is fixed at the root end-to-end — the appcompat dex layout chain positions dialog decor in window coordinates and compensates the centered panel position by subtraction, shifting fully-populated content outside the panel; write-site enforcement in frame_set closes it structurally and the discard-changes dialog renders fully populated with CANCEL/DISCARD buttons (cont.1942-1943 evidence). Dialog measure churn is fixed at the root as a throughput family: the layout-input mutation generation (structural_gen) now excludes frame/measure output bookkeeping that flooded view_gen at ~7700 bumps/sec, cutting dialog measure passes 24937→110 per probe (-99.6%) with rendering verified identical (cont.1950-1953 evidence). Remaining cosmetic divergences are minor (appbar icon-tile glyph tonal details); the FAB-margin, key-glyph tint, defStyle orange, eye-icon and dark-remnant lanes are evidence-closed as correct rendering. |
| `org.tasks` | 🟢 | Full flow regression-gated: boots end-to-end — MainActivity lifecycle completes, WorkManager jobs run to SUCCESS, sqlite JNI loads — and the compose onboarding screen renders correctly (Add account / Continue without sync / Import backup buttons); tapping import even drives the host file picker end-to-end (cont.1981-1983 evidence). Past onboarding the main task list renders, the FAB opens the task editor (firstboot navigation regression-gated), and typed task creation round-trips into the sqlite store (regression-gated, tasks-create-verify). Only stub surface is ShortcutBadger badge-count (harmless). |
| OpenKeychain | `org.sufficientlysecure.keychain` | 🟡 | The intermittent fastadapter startup crash is closed by correct SparseArray key ordering and bitwise-complement `indexOfKey` semantics (0/6 crashes in verification). No dependable key-management UI/data-flow milestone is recorded yet. |
| Simple File Explorer | `com.martinmimigames.simplefileexplorer` | 🟢 | Real directory listing, breadcrumb, filter box, and storage statistics render. |
| TripleCamel | `com.ebaschiera.triplecamel` | 🟢 | Fully working — the info page is the complete correct behavior for direct launch (share-target-only utility, cont.1649). |
| Calculator (simplemobiletools) | `com.simplemobiletools.calculator` | 🟡 | Boots cleanly after the savedstate lifecycle-ordering fix, but no concrete UI/data-flow milestone is recorded yet. |
| AnySoftKeyboard | `com.menny.android.anysoftkeyboard` | 🟡 | Boots cleanly after IME-enumeration and gesture-surface fixes, but no concrete UI/data-flow milestone is recorded and it is not integrated as a host IME. |
| dev.davidv.translator | `dev.davidv.translator` | 🔴 | Blocked architecturally by uniffi/JNA native interop requirements. |
| phyphox | `de.rwth_aachen.phyphox` | 🔴 | Blocked by the deep experiment asset/XML parsing failure. |
| Signboard | `com.veszelovszki.signboard` | 🟢 | Correct initial black display with centered long-press prompt. |
| TextPad (maxistar) | `com.maxistar.textpad` | 🟢 | Editor surface and toolbar render in correct AOSP order (back arrow, title, search, overflow). |
| Chess Clock | `com.chessclock.android` | 🟢 | Dual timer UI renders correctly. |
| Money Tracker (e_kanivets) | 🟡 | 426 | Add-expense form opens with live date/time; multi-field text input verified (price 42, title lunch land in their fields). Caveats: category dropdown renders a raw androidx object toString leak instead of category names (fmt-leak family), confirm never completes — category validation presumably blocked by the broken dropdown; main-list content area renders mostly black. |
| FillMeUp! Water Reminder | 🟡 | 427 | Multi-page onboarding completes end-to-end (unit selection, Basic/Customized choice, schedule choice) reaching the main tracker with 0/1500ml intake and quick-add/remove pills. Caveats: quick-add taps do not register (in-content dead-clickables family), FAB/vector icons render as solid magenta blobs — vector-tint fidelity defect. |
| Notepad (deepanjanxyz) | 🟡 | 428 | Beautiful material3 dark UI — search bar, color filters, empty state. FAB tap opens the Create Note bottom sheet (Text/Checklist/Drawing options render perfectly). Caveats: sheet item selection is dead — in-content-trigger wedge family instance (cheap repro: FAB works, sheet items don't); editor never reached. |
| Computational Demonology | 🟢 | 429 | PROTECT tap launches the Rosencraft toroidal sequence — spiky cyan torus renders on the live canvas with scrolling algorithmic text; full-screen intro text renders richly. quaap-family input path healthy. |
| MinimaList | 🟢 | 430 | Full list flow: + FAB creates a new item in edit mode, typed text lands in-place (eggs visible in its row), existing items persist across restarts (milk from a prior session still listed). |
| Leafpad | 🟢 | 431 | Full note CRUD verified: MAKE A NOTE opens the editor, title+body input lands in their fields, validation correctly blocks save without a title (Title required dialog with DISCARD/OK), saved note mytitle appears at the top of the list; prior Test note persists across restarts. Caveats: date strings render with digit dropout (mangled formatting). |
| French Calendar | 🟢 | 432 | Live Revolutionary-calendar conversion verified against ground truth: today (2026-12-21) shows 30/3/235 with the correct daily object (L'outil: Pelle); tapping the date control recomputes to the calendar epoch 1/1/1 = 1792-09-22 with La plante: Raisin — historically exact. |
| Tuty Fruty Slot | 🟡 | 433 | SPIN button works — reel symbols randomize across spins (dice/gems/bells -> stars/coins/butterflies), rich casino render with fruit artwork. Caveats: BET/LINES/CREDIT numeric values never render next to their labels (empty stat fields), portrait-in-landscape layout misfit. |
| Tri Peaks Solitaire | 🟢 | 434 | Full gameplay loop verified: NEW GAME deals the three-peaks table with face-up row/stock/waste; stock taps draw new waste cards, scoring updates live (Lost: 10, Session Winings: -$10), Cards Remaining decrements, automatic redeal. Caveats: stats text overlapping/cramped layout. |
| Memory (quelltext) | 🟢 | 435 | Core loop verified: level select opens a dealt board of face-down paper cards on wood texture; tapping cards flips them face-up (2 and 5 revealed on the two taps) — flip mechanics, non-match handling live. |
| 12345 Coloring Book | 🟢 | 440 | Core mechanic verified end-to-end: GO opens the coloring canvas with palette; selecting red then tapping a region flood-fills it red (whole background filled — aim landed outside the star, correct app behavior). |
| Privacy Friendly Ludo | 🟡 | 441 | Menu -> NEW GAME -> player setup verified: add-player rows appear, color picker opens per player. Start Game never fires (possibly empty-name validation; second row name stays blank). Rows overlap slightly (layout fidelity caveat). |
| Privacy Friendly Interval Timer | 🟢 | 442 | Timer state machine verified live: play -> 'START IN 4' pre-countdown ticking in real time -> transitions to WORKOUT phase screen (Set: 1/6, 60s) — CountDownTimer ticks and phase transitions work end-to-end. |
| Randomly/Die | 🟢 | 443 | Capacitor/WebView dice roller verified with REAL host clicks (cliclick): tap-to-roll produces two dice (5+1), Total: 7 computed, timestamped, Roll history (1) — full roll+history data flow. NOTE: synthesized harness taps do not reach WebView content (known lane); real CGEvent clicks work. |
| BLACKBOX | 🟢 | 444 | Capacitor encrypted vault verified end-to-end with real host clicks: 4-digit PIN setup -> confirm -> vault opens with full feature dashboard (Secrets/Journal/Auth/Privacy/Voice Notes, AES-256-GCM). In-page JS state machine fully functional. Fidelity caveat: ghost duplicate keypad rendering artifact. |
| OpenKeep | 🟢 | 445 | Capacitor notes app verified end-to-end with real host clicks+typing: + FAB -> Text note -> typed text lands in the note body -> back -> note card persists in the list ('hello ov'). Full create-save-list data flow incl. LocalStorage. Caveat: some keystrokes drop during fast typing. |
| yatoo | 🟢 | 446 | Capacitor todo app verified end-to-end: + opens the add sheet, typed 'buy milk #home' is parsed — todo appears in the list with the hashtag extracted into a 'home' tag chip. Full create-parse-persist flow. |
| Subz | 🟢 | 447 | Capacitor subscription tracker verified end-to-end: + -> Add subscription form (rich: billing cycles, contract terms) -> typed Name 'Netflix' + Costs '9.99' -> save -> blue tile in overview with computed cost '9.99 € / M' and derived contract countdowns (30 D / 639 D). Full form-validation-persist-compute flow. |
| Open Pros & Cons | 🟢 | 448 | Capacitor decision app verified end-to-end: + -> name a list -> split Pros/Cons board -> add a Pro ('great food') -> reason card persists and Pros counter increments to 1. Full multi-step create flow. |
| Solar System Orrery | 🟢 | 449 | Capacitor orrery verified: skip tour -> zoomed-out inner system with control bar -> zoom + twice -> close-up of the textured Sun with orbiting textured planets (Mars/Venus/Earth/Moon labeled) and a 'Sun · Details' selection chip. Canvas-heavy WebView renders beautifully; zoom+selection interactions live. |
| Ghest | 🟢 | 450 | Capacitor loan tracker verified end-to-end: + -> rich commitment form (calendar systems incl. Solar/Lunar Hijri, frequency, interest) -> filled 'Car loan' 250×24 -> save -> overview computes derived totals: 'Total left to repay £5,750.00', '23 of 24 left · ends November 2028' with progress bar. Full financial compute flow. |
| Geoperion | 🟢 | 451 | Capacitor flag-quiz verified: Guess Country -> quiz with rendered flag + 4 options -> correct answer (BRAZIL) scores, progress bar advances to 1/10, NEXT loads the next question. Full quiz loop. |
| StudyDesk | 🟢 | 452 | Capacitor study planner verified: + COUNTER -> form (units pages/chapters/hours, counts overall/per-day) -> 'Physics' created with +/- steppers -> three + taps increment the counter to '3 pages'. Full create+persist+increment flow. |
| RadioScout | 🟡 | 453 | Capacitor radio browser: live network catalog renders richly (69.9K stations, real station names/listener counts, genre chips). Station tap -> player bar 'Tuning in...' interaction chain works, but playback ends in a format error — audio streaming lane dead. |
| Hexodus | 🟢 | 454 | Capacitor 3D minesweeper-on-a-hexsphere verified: tapping a cell triggers a reveal cascade — large region flips black with mine-count hints (1s/2s) rendered in cells, game timer starts (0->1). Rich canvas rendering + full game interaction. |
| Datum | 🟢 | 455 | Capacitor offline-maps app verified: live Leaflet map renders world satellite/topo tiles over network with trail/land overlays (Europe dense red), dialog dismissal works, vertical drag pans the map (Antarctica scrolls into view) with tiles loading live. Map interaction fully functional. |
| hkTransport | 🟢 | 456 | Capacitor HK transit verified end-to-end: language select -> quick tour -> Bus Routes -> typed search '1A' returns real KMB routes -> route tap shows full stop list with LIVE ETA data per stop ('3, 23, 38 min'). Real-time networked transit data fully working. |
| Tally Expenses | 🟢 | 457 | Plain-webview expense tracker verified end-to-end: Groceries category -> Spent sheet -> typed 12.50 -> Save -> balance recomputes US\$1,000.00 to US\$987.50, donut chart fills 'Groceries 100%' around '\$12.50', '1 entry' history, undo toast. Full financial data flow. |
| King Pong | 🟢 | 458 | Plain-webview pong verified end-to-end: CAMPAIGN -> arena loads with paddles/arena -> TAP TO SERVE puts the ball in live play -> drag moves the player paddle (visible position change) -> CPU AI rallies and scores to 3 -> 'LEVEL FAILED' with retry flow. Full game loop: physics, AI, scoring, level state machine. |
| RapidSplit | 🟢 | 459 | Plain-webview trip expense splitter verified end-to-end: persisted trip opens -> multi-tab navigation (Trip basics/Legs/Currencies) -> Expenses tab lists entries with per-person splits (EUR69/12 people = EUR5.75/person etc.) -> Summary computes totals, participant/kilometer stats, and the full 'Who pays whom' debt settlement with amounts. Complete financial pipeline. |
| Vitosha Decision Maker | 🟢 | 436 | ROLL spins the decision wheel and lands on an answer — the YES sector highlights bright cyan over the forest-photo wheel. Decision flow working. |
| Hanuman Chalisa | 🟢 | 437 | Multi-level navigation verified: fullscreen religious artwork -> BHAJANS opens the bhajan list -> entry opens the player with Bhajan/Lyrics tabs, repeat-count controls and media buttons -> Lyrics tab renders the full authentic Chalisa verses in correct orange/gold styling. |
| Voyager (Lemmy) | 🟡 | 438 | Live fediverse network flow verified end-to-end: real Lemmy posts fetched and richly rendered — post text, embedded comic/image media, community handles, vote counts (1.0K/463), comment counts, relative timestamps; feed content changes across runs (dynamic loading). Caveats: post taps and bottom-nav Search taps dead — compose in-content wedge family; comment/thread navigation unreachable. |
| PackageExplorer | 🟡 | 439 | Package inventory lane verified: lists the installed-store packages with correct per-package names; tapping an entry navigates to its detail page titled correctly (Stanley / dev.x56.verify). Caveats: detail content renders blank (package-info query lane empty), install dates show 1969 epoch-zero. |
| FOSS Browser | `de.baumann.browser` | 🟢 | Functional browser: boots end-to-end through the full androidx.webkit chain, fetches and renders real web content in the native WKWebView, and the bottom toolbar (title, url, bookmark/security FABs) exposes correctly through edge-clip compositing — the z-order leaf is resolved (cont.7069, cont.7081: the winit content view is y-flipped, so the frame pass-through must not convert). The chromium support-lib glue is emulated end-to-end: reflection-loaded factory, dynamic-proxy boundary dispatch, settings round-trip, real client getters, and document-start user scripts install through the versioned `DOCUMENT_START_SCRIPT:1` feature advertisement into the WK user content controller. CookieManager round-trips through a genuine jar AND forwards into the WK cookie store; custom UA / JS-enable / text-zoom settings reach the native browser. Navigation failures deliver onReceivedError (modern+legacy). Regression-gated (tools/fossbrowser-verify.sh, six evidence counters). Remaining: ad-blocking hosts.txt is absent from the F-Droid apk itself (device-faithful), shouldInterceptRequest/shouldOverrideUrlLoading vetoes are impossible synchronously by design, multi-tab albums share one native overlay (primary-webview model), and the one-line toolbar FAB strip center-left renders without its icon glyph. |
| Feeder | `com.nononsenseapps.feeder` | 🟢 | Search chain completes end-to-end (cont.7497): feed search -> network fetch (real TLS, gzip) -> host gofeed parse -> jsoup post-processing -> result card VISUALLY RENDERED, DB populated. Boot sync of the default feed renders the article list with correct dates (strict ISO java.time, cont.7502) and clean plaintext snippets (PushbackReader unread root fix, cont.7600 — tagsoup no longer leaks tag interiors or eats leading characters). Chain of root fixes: kotlin-reflect circular-lazy-init phantom mirror (cont.7263), ClassLoader identity singleton, host gofeed parser replacing the svc-blocked Go runtime, Collectors.toCollection supplier execution. Post-sync in-process repopulation FIXED (cont.7746): idle executor workers wedged the whole cooperative scheduler via non-suspending Condition.await — the months-long post-sync freeze is root-fixed, the list repopulates live, frames animate, input responsive. Add-feed chain VERIFIED end-to-end (cont.7858): URL input -> search -> fetch -> parse -> result card -> Edit feed -> OK confirm -> feed row in rssDatabase, sync pulling articles live. Article reader VERIFIED end-to-end (cont.7874/7875): title/author/date/read-time header plus the COMPLETE body — every bullet item with correct wrapping and link coloring; the li-loss leaf was host unmodifiableList wrappers being opaque to list_snapshot, emptying every jsoup children() call runtime-wide. Harness caveats: OK was visible without scrolling (IME-inset compression); frame_texts positions for scrolling content are virtual raster-space, not visual (tapview unreliable there — input-harness README). Performance: reader time-to-content improved minutes -> 2-4 SECONDS (cont.8227 era: env-walk memoization + HotFlags consolidation of ~700 debug gates + invoke scaffolding 496->279ns); article list interaction is responsive. |
| Markor | `net.gsantner.markor` | 🟢 | Documents list with real entries/dates, preview pane, FAB, and bottom navigation render. |
| AnkiDroid | `com.ichi2.anki` | 🟡 | First-run onboarding completes end-to-end and the DeckPicker renders. The study flow works: deck select → question in a real WKWebView → answer flip → grading strip with backend-computed intervals → scheduling write, regression-gated (tools/reviewer-verify.sh) after the cont.7031-7050 spin-starvation, park-paced accept() and WebViewClient milestone delivery fixes. Boot-to-content is 3-4s (cont.7028). See the `.a` variant row for the deeper add/edit verification; remaining gaps are cosmetic (collapsed-FAB resting width, animator-driven) or dormant (menu-state NPE, 0/8 boots since the worker-only drain default). |
| Tasks.org | `org.tasks` | 🟢 | Setup, main list, detail navigation, title editing, and task creation with persistence are all verified end-to-end. Row tap recomposes into the detail editor (cont.919); keystrokes route through the real dex watcher chain (cont.923); the classic FAB in compose interop opens the creation editor and typed input lands (cont.925). The multi-week transition freeze was the drain-order inversion (fixed, cont.948) and the cosmetic-only persistence dead-end was the AndroidViewsHandler hit-test interception (fixed, cont.958): with both fixes the save chain — compose IconButton click, lifecycleScope coroutine, Room insert, editor-close navigation — completes and new tasks reach the sqlite database. First-boot creation navigation is now also verified end-to-end without quantum overrides: FAB tap creates a non-null Task state and opens the fully rendered creation editor in 3/3 deterministic probes (cont.6346). Known remainder: the discard-confirmation compose dialog cannot be escaped by tapping its buttons — taps reach the dialog's AndroidComposeView but the teardown misfires (cont.959). |
| AnkiDroid.A | `com.ichi2.anki.a` | 🟡 | arm64-backend parallel variant boots into the DeckPicker and renders the correct empty-collection state. The Add flow now opens a working note editor with visible Front/Back fields, type/deck selectors, card template text, and formatting toolbar after the cont.6397 main-thread coroutine park fix. Backend collection opening, protobuf deck-tree parsing, backup completion, pthread join, and note construction are verified. Saving a real card is verified end-to-end (cont.6406): Front/Back input + Save round-trips into collection.anki2 with zero crashes after the invoke-super Object.toString infinite-recursion fix (the post-save host segfault). The deck-list dark-scrim leaf is fixed at the root (cont.6509): BottomFadeFrameLayout's DST_OUT blend is now captured and replayed as a destination-alpha fade instead of a src-over black fill — the content area renders white with visible deck counts, review summary and toolbar. The deck-row text leaf is fixed at the root (cont.6527): TypedArray.getColor returned arsc string-pool indexes for XML color resources instead of expanding them through the color-state-list resolution, painting the deck name in garbage-alpha colors — rows now render the deck name and counts. The measure-collapse leaf is fixed at the root (cont.6535): AOSP RelativeLayout measures match_parent children with EXACTLY(available) even when itself wrap_content — its private spec computation, not the shared ViewGroup contract — and ovelo's host match→wrap downgrade workaround was destroying the match information before any spec computation; the deck list now lays out exactly like on-device (row at top with right-aligned counts, review summary footer at bottom, fade band correct). Remaining gaps: the FAB cosmetics are in-flight (theme-overlay color resolution fixed at the root — layered fall-through, cont.6585; per-context theme-chain compositing landed — overlay-first resolution through TypedArray/theme-object lanes, cont.6597, with ContextThemeWrapper constructor emulation cont.6598; icon extraction, corner-radius precedence fixes landed and visually verified — the fab_main transparent text-color lane is closed as device-faithful, not a defect: upstream `DeckPickerFloatingActionMenu.init` collapses fab_main with `isExtended = false` on device too, so the circular +-only resting state with transparent text is correct — verified from the upstream source and the dex state machine end-to-end, cont.6879; residual divergence is the collapsed-FAB resting width only (wrap-measured wide pill vs 56dp circle — the pixel collapse is animator-driven on device and framework animator starts never fire in the boot flow, cont.6942-6943; position is correct — earlier misposition reads were parent-relative frame misreadings); save-completion continuous-adding is verified upstream-correct behavior, not a defect (cont.6504); a timing-sensitive menu-state NPE dialog fires on some boots (root-caused to reentrant coroutine resumption mid-inflation, cont.6507 — fix is the nested-drain scheduler project; telemetry: 0/8 boots since the worker-only drain default). Boot-to-content is 3-4s uncontended (cont.7028 — the earlier "slow idle-dominated boot" picture was a cap.swift harness artifact). The study/review flow's crash cascade is fixed at the root (cont.7031-7032): Reviewer.onCreate spin-starved in NanoHTTPD's start() bind-wait because Thread.start only queued the listener and the spinning main activation never drained it — Thread.start now inline-pumps the child's first quantum slices (bounded, reentrancy-guarded), the listener binds and parks in accept(), and the reviewer starts and stays alive with zero budget-exceeded crashes. The study flow is now verified end-to-end (cont.7048-7050): the full loop — deck select → question render in the real WKWebView → Show answer flip → grading strip (Again/Hard/Good/Easy with backend-computed intervals) → Ease press → backend scheduling write → session end → picker return — works live, regression-gated as the 16th suite gate (tools/reviewer-verify.sh). Two structural fixes closed it: WebViewClient milestone delivery (setWebViewClient was an unimplemented stub; the reviewer injects cards only after onPageFinished — real WKNavigationDelegate in the host overlay now delivers didStart/didFinish into dex, cont.7046-7047) and park-paced accept() (the listener's accept slept the host thread inside the main pump's drain, freezing the event loop in a perfect deadlock — now paced through worker-coroutine suspension like the UDP/connect paths, cont.7048). Evidence: `docs/evidence/ankidroid-empty-collection-cont6379.png`, `docs/evidence/ankidroid-note-editor-fields-cont6395.png` |
| KISS Launcher | `fr.neamar.kiss` | 🟢 | Onboarding overlay, search bar, and vector graphics render without crashes (desugar delegate-wrapper backing scan, cont.1681). |
| Material Files | `me.zhanghai.android.files` | 🟢 | Boots reliably and renders the real file listing (root storage folders with correct icons/metadata); interactive folder navigation verified — tapping a folder enters it with breadcrumb, contents and back navigation rendering correctly. The boot-time crash was root-caused to VM mutex depth accounting corrupting across guest-TLS windows (thread-local storage resolves to guest memory when TPIDR_EL0 is swapped) and fixed by keying recursion depth by pthread id in plain memory. |
| K-9 Mail | `com.fsck.k9` | 🟢 | Onboarding and account-setup navigation render; compose text input, deletion, backspace, and selection replacement are gated. The floating text-selection toolbar works end-to-end through real dex listeners: longpress selection raises the Cut/Copy/Select all strip with correct labels, copy writes the clipboard, re-selection after session close works, and copy→paste was verified end-to-end (field reads "hello worldworld" after the full cycle). Compose button clicks are verified working end-to-end (Next click triggers click-fired validation with correct error display, cont.887). Networking works end-to-end through real dex-driven flows: autodiscovery reaches the configuration-lookup screen and fetches the real ISPDB autoconfig XML for gmail.com (DNS+TLS+HTTP+body delivery all host-verified, cont.889); okhttp response construction is fixed for okhttp5 apps (cont.890). Autodiscovery COMPLETES end-to-end (cont.902): real iterative DNS resolution walks root servers, the thunderbird autoconfig fetches and parses, the orchestrator merge terminates, and the UI advances to the OAuth sign-in screen ("Configuration found" / "Sign in with Google") — the upstream-designed outcome for gmail.com. The fix chain spanned InetAddress versioned typing, UDP endpoint resolution, receive throw propagation, DatagramPacket address capture, and getByAddress byte-array semantics. Account completion past the OAuth screen requires real Google credentials (human-deferred). |
| Tusky | `com.keylesspalace.tusky` | 🟢 | Login screen renders fully (mascot, instance field, login button) — framework `colorBackground` default unblocked startup. |
| FairEmail | `eu.faircode.email` | 🟢 | Welcome screen and EULA content render; minor theme contrast artifacts remain. |
| Neumorphic Calculator | `com.neumorphic.calculator` | ⛔ | Flutter/Dart UI runs in native `libflutter.so`, outside the dex runtime scope. |
| AntennaPod | `de.danoeh.antennapod` | 🟢 | Welcome screen renders centered real content after RxJava/Handler startup fixes. |
| Privacy Friendly Solitaire | `org.secuso.privacyfriendlysolitaire` | 🟢 | Welcome onboarding renders correctly. |
| NetTools | `xyz.pisoj.og.nettools` | 🟡 | Preferences controls render, but window layering overlaps the main UI. |
| Gurgle (billthefarmer) | `org.billthefarmer.gurgle` | 🟢 | Wordle-style grid and keyboard render correctly. |
| Diary (billthefarmer) | `org.billthefarmer.diary` | 🟡 | Toolbar chrome renders; fresh empty content is plausible but real entry behavior is unverified. |
| PF Sudoku | `org.secuso.privacyfriendlysudoku` | 🟢 | Onboarding SKIP click navigates to MainActivity (cont.908); first-run level generation verifiably RUNS and produces puzzles (93+ Easy, 43+ Moderate logged in one probe) — the zero-count log lines are interim reports while generation is in progress, not a defect. On the post-AOT runtime the full 20-complement generation (6x6 Easy through 16x16 Challenge) completes and GameActivity starts within a 180s probe using only ~16s CPU; gameplay interaction remains unmeasured. |
| PF Tape Measure | `org.secuso.privacyfriendlytapemeasure` | 🟢 | Welcome screen renders fully. |
| FreeOTP | `org.fedorahosted.freeotp` | 🟢 | Welcome onboarding renders after the ViewPager2 path fix. |
| Little Music Player | `com.martinmimigames.littlemusicplayer` | 🟢 | Setup screen renders correctly. |
| SubRead Dictionary | `space.subread.dictionary` | 🟢 | Setup screen renders correctly. |
| Flashlight (simplemobiletools) | `com.simplemobiletools.flashlight` | 🟢 | Compose UI renders correctly positioned end-to-end (SOS centered, top-bar actions placed) after the isHardwareAccelerated lane fix — the structural unlock for R8-obfuscated compose apps; interaction depth still unverified. |
| Counter (tsukanov) | `me.tsukanov.counter` | 🟡 | Swipe increment and timestamp rendering work; menu items overlap the toolbar. |
| Melodeon (billthefarmer) | `org.billthefarmer.melodeon` | 🟢 | Custom instrument UI renders correctly. |
| Gridle (billthefarmer) | `org.billthefarmer.gridle` | 🟢 | Word-search grid, highlights, score, and toolbar render correctly. |
| Specie (billthefarmer) | `org.billthefarmer.specie` | 🟢 | Currency list, flags, rates, and timestamp render correctly. |
| Buses (billthefarmer) | `org.billthefarmer.buses` | 🟢 | Live OpenStreetMap tiles and map chrome render correctly. |
| Scope (billthefarmer) | `org.billthefarmer.scope` | 🟢 | Oscilloscope graticule and controls render; waveform input is silent because AudioRecord capture is unimplemented. |
| Print (billthefarmer) | `org.billthefarmer.print` | 🟢 | Formatted help text renders correctly. |
| RPN Calculator | `com.ath0.rpn` | 🟢 | Fully working: license dialog renders/dismisses, keypad grid, display renders digits correctly right-aligned (cont.1641). |
| Signal Generator | `org.billthefarmer.siggen` | 🟡 | Controls draw, but proportions remain wrong with oversized knob and overlapping labels. |
| Hayago | `com.biotstoiq.hayago` | 🟢 | Dual timer digits and control strip render; minor middle-row overlap remains. |
| Scribe4 | `eu.veldsoft.scribe4` | 🟢 | Splash/menu art and Play button render; in-game UI (game mode banner, turn indicator) renders. |
| Bad Pixels | `tk.al54.dev.badpixels` | 🟢 | Correct initial fullscreen instructions render. |
| Libra | `de.markusfisch.android.libra` | 🟡 | First-run empty state and preferences action render; the FAB circle now paints correctly (cont.1567: extraction-flapping fix — a failed background re-extraction no longer overwrites the established fill on alternate frames). |
| Tiny Music Player | `com.martinmimigames.tinymusicplayer` | 🟡 | Window opens cleanly, but the app depends on SAF folder picking for content and remains blank. |
| Shader Editor | `de.markusfisch.android.shadereditor` | 🟢 | Compose chrome renders correctly positioned (toolbar, 1/32 counter, action icons, bottom bracket keys) after the isHardwareAccelerated lane fix; shader text/GL surface depth unverified. |
| WaveLines | `de.markusfisch.android.wavelines` | 🟡 | Dark canvas and FAB render; audio-reactive content cannot be verified. |
| Solver | `org.billthefarmer.solver` | 🟢 | Word-solver grid, input, and action bar render. |
| Alarm Klock | `com.angrydoughnuts.android.alarmclock` | 🟢 | Empty alarm list, title bar, overflow, and add button render. |
| Next (pcinpact) | `com.pcinpact` | 🟡 | Sync chain fully verified working — the empty article list matches real-device behavior (the legacy app's selectors target pre-rebrand pcinpact.com markup that no longer exists on next.ink, cont.1622). Residual: About dialog text/buttons overlap, first-row white card chrome. |
| Shorty (billthefarmer) | `org.billthefarmer.shorty` | 🟢 | Shortcut creation form renders coherently. |
| Privacy Friendly Notes | `org.secuso.privacyfriendlynotes` | 🟢 | Welcome onboarding renders correctly. |
| Privacy Friendly Sketching | `org.secuso.privacyfriendlysketching` | 🟢 | Welcome onboarding renders correctly. |
| Privacy Friendly Password Generator | `org.secuso.privacyfriendlypasswordgenerator` | 🟢 | Welcome onboarding renders correctly. |
| Accordion (billthefarmer) | `org.billthefarmer.accordion` | 🟢 | Instrument board, background, spinner, and settings icon render correctly. |
| Crossword (billthefarmer) | `org.billthefarmer.crossword` | 🟢 | Toolbar, letter count, and anagram rows render correctly. |
| Tuner (billthefarmer) | `org.billthefarmer.tuner` | 🟢 | Tuner chrome and scope grids render; audio input is unavailable. Startup race no longer reproduces in the recorded 14/14 sample. |
| Editor (billthefarmer) | `org.billthefarmer.editor` | 🟢 | First contact is zero-crash/zero-stub; toolbar, overflow menu, and plain-text editing surface render. |
| Privacy Friendly Dicer (secuso) | `org.secuso.privacyfriendlydicer` | 🟢 | Welcome onboarding renders completely. |
| Currency (billthefarmer) | `org.billthefarmer.currency` | 🟢 | Currency list, flags, rates, names, toolbar, and timestamp render; network refresh is unverified. |
| Clock (fossify) | `org.fossify.clock` | 🟢 | Live clock/date, FAB, and bottom tabs render; timer-driven updates work. |
| OpenCamera | `net.sourceforge.opencamera` | 🟡 | First-run help UI renders, but measurement overflows; preview is black without camera hardware. |
| Jellyfin | `org.jellyfin.mobile` | 🟡 | Launches and shows sparse dialog chrome only; the core WebView UI is unsupported. |

| StudyDesk | `com.StudyDesk.app` | 🟢 | 4-step onboarding completed via real taps, course-name typed input, main screen with accurate live date. Capacitor/WebView family. |
| hkTransport | `app.hkTransport` | 🟢 | Language select → route search "1A" → real KMB data → live bus ETAs — async network IO completes end-to-end. |
| Jergas Colombia | `app.tujice.jergasColombia` | 🟢 | Dictionary navigation, alphabetical word list, row-tap definition accordion. |
| simplevoicetool | `simplevoicetool` | 🟢 | 4-step animated onboarding, formant/pitch analysis charts render. |
| iTrack/FitTrack | `iTrack` | 🟢 | Routine-create dialog → name input → list reflection (storage persistence fixed since). |
| backlogtracker | `backlogtracker` | 🟢 | 3-step tour, entry creation, backlog counter cards. |
| randomlydie | `randomlydie` | 🟢 | Dice roll arithmetic exact (3+2 → Total: 5). |
| mooneva | `mooneva` | 🟢 | 7-step onboarding, cycle calculation consistent with inputs. |
| blackbox | `blackbox` | 🟢 | TOTP codes bit-identical with independent computation. |
| subz | `subz` | 🟢 | Subscription entry with exact derived values (next bill etc). |
| how2vote | `how2vote` | 🟢 | 29-question political quiz fully answered → review → party-match computation (ALP 47%/Liberal 37%), fully offline deterministic. |
| yatoo | `yatoo` | 🟢 | TODO creation with tag parsing (#tag → chip); storage persists across process kill after deterministic-port fix. |
| babbypaint | `babbypaint` | 🟢 | Canvas drawing stroke/color accurate. |
| wortmuehle | `wortmuehle` | 🟢 | German word game — letter selection, construction, validation, rejection mechanics. |
| localcrop | `localcrop` | 🟢 | Live OSM map, zoom fetches new tiles. |
| blorpblorp | `blorpblorp` | 🟢 | Lemmy client — real posts, images, comment screens over network. |
| calyx | `calyx` | 🟢 | Multi-stage modals with validation, environment card creation. |
| superproductivity | `superproductivity` | 🟢 | Flagship productivity app — task creation with syntax parsing (t30m/#work). |
| plungetracker | `plungetracker` | 🟢 | Timer ticks accurately to wall clock. |
| geoperion | `geoperion` | 🟢 | Flag quiz correct-answer judgment. |
| pulse | `pulse` | 🟢 | Workout completion checks update progress bar, strikethrough, reordering. |
| ghest | `ghest` | 🟢 | Loan calculator — £250×24 terms, balance £5,750, end-date math all exact. |
| boky | `boky` | 🟢 | Malagasy liturgy — 3-level navigation to accurate psalm typography. |
| datum | `datum` | 🟢 | Leaflet map with live satellite+terrain tiles, menu expansion. |
| trailence | `trailence` | 🟢 | Zoom world map → street level with linked scale bar. |
| radioscout | `radioscout` | 🟢 | 69.3K-station live search → station details (votes/codec/check dates live). |
| wordtracer | `wordtracer` | 🟢 | Swipe word construction — EA→T places EAT correctly on board. |
| onespend | `onespend` | 🟢 | Full finance chain — account creation → income entry → exact balance math. |
| voyager | `voyager` | 🟢 | Lemmy federation — communities → post threads with live votes/times. |
| secretsanta | `secretsanta` | 🟢 | Participant input → seeded assignment generation → individual links. |
| hexodus | `hexodus` | 🟢 | Spherical minesweeper — tap cascade reveal + number calculation. |
| openear | `openear` | 🟢 | Music ear-training answer-scoring loop. |
| orrery | `orrery` | 🟢 | Live ephemeris (accurate date/moon phase), sun zoom, real astronomical data cards. |
| chogan | `chogan` | 🟢 | 109 offline games collection — minesweeper cascade + live timer. |
| leradar | `leradar` | 🟢 | Live news, follow-toggle state changes. |
| disrootapp | `disrootapp` | 🟢 | Service grid → in-app webview live-loads real pages. |
| chess.clock | `chess.clock` | 🟢 | Complete chess-clock loop — countdown accurate to wall clock, side alternation, move counter. Fidelity caveat: top clock not rotated 180° (view-rotation compositing wedge, officially verified against F-Droid screenshots). |
| me.zakharenka.sudoku | `me.zakharenka.sudoku` | 🟢 | Pencil-sketch sudoku — error judgment fires accurately, same-digit highlight, remaining-count keypad, live timer. |
| OpenSudoku | `org.moire.opensudoku` | 🟢 | ESC dismisses changelog dialog (BACK dispatch), random puzzle, mistake counting, undo activation. |
| scramblednet | `scramblednet` | 🟢 | Difficulty select → board render → tile rotation with move counter and wall-clock timer. |
| palatschinkencounter | `palatschinkencounter` | 🟢 | +FAB count increment, derived dates, persistence across process kill. |
| barakah | `barakah` | 🟢 | 4-page onboarding → offline city search → accurate Hijri conversion + live prayer-time countdown. |
| mewori | `mewori` | 🟢 | Weekday-accurate calendar → diary pages → typed input. |
| naqbu | `naqbu` | 🟢 | Larn-like roguelike — char creation → procedural town map → arrow-key movement with live HP/inventory HUD. |
| openkeep | `openkeep` | 🟢 | FAB speed-dial → note creation → save → list reflection. |
| masterclock | `masterclock` | 🟢 | Chess-clock full loop — both clocks independently accurate, tap alternation. |
| local1st.files | `local1st.files` | 🟢 | Real-filesystem tree filer — accurate enumeration/dates/live storage stats, tap expansion. |
| sikka | `sikka` | 🟢 | UPI payment QR — 3-field input → dense UPI QR generation from inputs. |
| phonegolf | `phonegolf` | 🟢 | 18-hole complete scorecard — exact PAR values, handicap integration, real date math, auto-persistence. |
| blackjackcounter | `blackjackcounter` | 🟢 | Mathematically ground-truthed — running/true count, remaining decks, penetration all exact. |
| largetext | `largetext` | 🟢 | Input → fullscreen giant text rendering. |
| quickword | `quickword` | 🟢 | Offline dictionary — incremental prefix search live, negative cases accurate. |
| goodtime | `goodtime` | 🟢 | Pomodoro — 4-page onboarding, countdown accurate to wall clock. |
| epmobile | `epmobile` | 🟢 | Medical calculator — BMI exact for imperial path; metric path blocked by checkbox-state propagation wedge. |
| jwtc chess | `jwtc` | 🟢 | Complete chess — e2-e4 input → engine e7-e5 response, notation, opening classification, position readout all accurate. |
| matrixrain | `app.matrixrain` | 🟢 | Live wallpaper — matrix digital rain animates, settings navigation. |
| KeePassDroid | `com.android.keepass` | 🟢 | Create → password input → real encrypted .kdbx written to storage → unlock → group view. |
| pillmate | `com.d4vram.pillmate` | 🟢 | Medication tracker — state mutation persisted (40→41), history navigation. |
| Unit Converter Ultimate | `com.physphil.android.unitconverterultimate` | 🟢 | Legacy-view converter — typed input accepted, conversion math exact (1.05 km² → 1,050,000 m²). |
| Kana Quiz | `com.noprestige.kanaquiz` | 🟢 | Hiragana quiz — correct answers advance deterministically, score tracking engages. |

| ReallyBasicVocab | `de.herrmann_engel.rbv` | 🟢 | Deck/pack creation chain — form input → Room commit (db ground truth) → cross-restart persistence → list reflection. Card-level creation unverified; form text overlap fidelity issues. |
| Chubby Click | `agrigolo.chubbyclick` | 🟢 | Metronome — +1 taps increment tempo exactly (100→103), tempo persists across reboot, START→STOP state machine, live beat-slot animation. Tap-tempo untested. |
| Perceived Stress Scale | `biz.binarysolutions.stress` | 🟢 | Full 10-question PSS quiz — reverse-scoring math bit-exact (all-'sometimes' → exactly 20/40). Radio+progression correct; question text horizontally clipped (fidelity note). |
| Mindful Attention Scale | `biz.binarysolutions.mindfulscale` | 🟢 | Full 15-question MAAS quiz — mean scoring bit-exact (all-'somewhat frequently' → exactly 3.00/6.0). Radio+progression correct; labels clipped (fidelity note). |
| Nounours | `ca.rmen.nounours` | 🟢 | Teddy-bear touch toy — taps trigger animation state changes (arms-down baseline → arms-raised waving pose). Toolbar renders. |
| Six Shooter | `dk.dustytales.sixshooter` | 🟢 | Spin! tap rotates the revolver cylinder to a new position (before/after captures). High-fidelity parchment/wood rendering. |
| CountAway | `com.santiagorodriguez.countaway` | 🟢 | Compose event countdown — compose text fields accept typed input, SAVE persists, day-math exact (1-day countdown shown), cold-boot persistence verified. |
| Skill App | `com.theskillapp.skillapp` | 🟢 | Skill creation chain — + → form → typed name → SAVE → list reflection; db ground truth row present; cold-boot read-back verified (slow async load ~80s). Minor label-overlap fidelity issues. |
| Eval (dudeofx) | `dudeofx.eval` | 🟢 | Expression evaluator — typed `2+3*4` → `14.0` exact with operator precedence. |
| Weckmich | `io.github.anka1981.weckmich` | 🟢 | Alarm clock — + FAB opens Material time picker, dial selection commits, alarm card lists with exact countdown math, expanded detail panel renders fully, cold-boot persistence verified with live countdown recomputation. Minor AM/PM column clipping. |
| Dice Overflow | `eu.veldsoft.dice.overflow` | 🟢 | Legacy dice-grid territory game vs AI — options-menu New Game chain works, tapping own die increments pips, overflow at 7 spreads one pip to each orthogonal neighbor (verified in capture), AI opponent plays and overflows on its own turn. Board is legacy ImageView grid — input fully functional. |
| Vitosha Decision Maker | `eu.veldsoft.vitoshadm` | 🟢 | Decision wheel — ROLL spins the wheel and lands on a random segment which highlights solid (GO verified). Wheel renders translucently over the forest photo as designed. |
| GameMaster Dice | `de.duenndns.gmdice` | 🟢 | RPG dice roller — dice buttons roll correctly (1d6: 5, 3D20: 10·6·4, all in range), roll history accumulates, big display mirrors last roll. UI renders faithfully. |
| Maze Squirrel | `com.maze_squirrel` | 🟢 | Maze game — D-pad taps move the squirrel through the maze, star collected (HUD counter x0→x1), HUD/maze/controls all render faithfully in landscape. |
| Blokish | `org.scoutant.blokish` | 🟢 | Blokus clone — pieces drag from tray onto the board and stay placed (multiple pieces committed at corner), tray/board/AI indicators render faithfully. |
| Number Guesser | `com.numguesser.tonio_rpchp.numberguesser` | 🟢 | Number guessing game — type a guess, GUESS decrements Tries and shows a correct higher/lower hint. HUD and prompt render faithfully. |
| Dodge | `com.dozingcatsoftware.dodge` | 🟢 | Falling-dot dodging game — NEW GAME starts live gameplay (player ball + falling enemies animating, Level/Lives HUD). |
| GravityPlay | `com.gravityplay` | 🟢 | Space gravity game — taps fire (ammo x111→x88 consumed), score/lives counters change, asteroids drift; HUD and field render faithfully. |
| Naqbu | `com.naqbu.app` | 🟢 | Roguelike — keypress begins a new game (fresh Human Warrior, level/location banner "100 ft · Ganzir"), character sheet and ASCII dungeon render faithfully. |
| Same | `de.mlex.same` | 🟢 | Tile-matching puzzle — taps mutate each circle icon (palette/circle/box states cycle), stats panel tracks attempts. |
| Privacy Friendly Memory | `org.secuso.privacyfriendlymemory` | 🟡 | Memory matching — NEW GAME deals cards, taps flip them face-up, Tries counter increments. Honest caveat: card grid collapses to a single column (layout wedge). |
| Ugaday | `ru.zxalexis.ugaday` | 🟢 | Number guessing — type a number, PUT THE NUMBER evaluates it ('Undershoot!' for a low guess). |
| Privacy Friendly 2048 | `org.secuso.privacyfriendly2048` | 🟡 | 2048 — START NEW GAME deals a board, swipes move/merge tiles and score updates (Points 20). Honest caveat: spawned tiles after merges may render sparsely. |
| ConnectFour Studio | `io.github.patrickric.connectfourstudio` | 🟢 | Connect Four with engine — drop a piece in a column, the AI replies ('Computer played 4 in 0.00 s'), move counter and analysis panel (Level/Depth/Value) update. |
| Life Counter | `fr.nogafam.lifecounter` | 🟢 | MTG-style life counter — taps adjust each player's total independently (left 20->17, right 20->18), history digits show the count trail. |
| Enchanted Fortress | `hr.kravarscan.enchantedfortress` | 🟢 | Turn-based strategy — END TURN advances exactly one turn (Turn:1->3 over two taps), population/research/strength grow per rules. |
| Eidetic | `io.github.hathibelagal.eidetic` | 🟢 | Number-memory game — taps consume the shown digit set and the game deals the next round (digits changed 2,9,4,1,3,6 -> 5,4,1,2,8,7), lives tracked. |
| Twist Cubee | `io.github.zk_haunt.twistcubee` | 🟢 | 3D Rubik cube — PLAY enters the game, swipe gestures turn layers (moves counter 0 -> 2 matches the two swipes exactly), live timer, high-fidelity cube rendering. |
| 12345 - Learn Counting | `eu.quelltext.counting` | 🟢 | Counting-with-pictures kids game (HTML5/WebView) — menu -> level select -> question photos -> correct answer advances to the next question. NOTE: WebView apps respond to real input but not to synthesized javascript-eval taps; earlier inert verdicts for WebView games are harness false negatives. |
| Block'Buster | `org.asafonov.blockbuster` | 🟢 | Breakout (HTML5/WebView) — Start enters gameplay, ball/paddle/blocks live, score accrues on block hits, game-over screen with high-score tracking and New game. |
| King Pong | `com.kingalex.kingpong` | 🟢 | Pong vs CPU (HTML5/WebView) — CAMPAIGN enters Training Circuit, tap serves, live rally with ball and paddles, timer running. |
| Memory (quelltext) | `eu.quelltext.memory` | 🟢 | Number-memory matching (HTML5/WebView) — level select enters the board, cards flip on click revealing digits/dot-counts. |
| Scrambled Net | `com.jsearra.scramblednet` | 🟢 | Network-tile rotation puzzle (HTML5/WebView) — NOVICE enters the board, tile clicks rotate tiles with Moves counter incrementing exactly, live timer. |
| BreakThrough | `com.halftab.breakthrough` | 🟢 | Auto-runner (HTML5/WebView) — START enters the run, distance counter live, wall collision ends the run with score/high-score and restart prompt. |
| Space Trader Classic | `io.github.lunchwine.spacetraderclassic` | 🟢 | Space-trading classic — START -> New Commander dialog (skill-point validation enforced, allocation +/- exact) -> universe generated, System Info for the starting system rendered. |
| Spass | `org.asafonov.spass` | 🟢 | Password manager (HTML5/WebView) — New item -> name input (keyboard works) -> Save -> entry persisted in the list. |
| Monly | `org.asafonov.monly` | 🟡 | Money tracker (HTML5/WebView) — add account creates Account796 instantly, transaction form opens with correct date and category dropdowns. Caveat: numeric amount entry garbles keystroke ordering (webview key-forwarding fidelity issue). |
| mobapp.game | `io.github.vipaol.mobapp.game` | 🟢 | Line-track vehicle game — Play enters the track, touch-and-hold propels the vehicle, world scrolls, score increments. |
| Chogan | `io.github.choganhq.chogan` | 🟢 | 109-game collection (compose) — full onboarding chain, game library with search/categories, Minesweeper: first tap flood-fills with correct numbers, live timer, no-guessing logic. High-fidelity UI. |
| minimal primitives | `com.oneimpossiblethingatatime.minimalprimitives` | 🟢 | 8-puzzle collection (Slant, Notan, Akari, Balance, Towers, Hexsweeper…) — menu enters puzzles, tap places a slant line, correct-solution detection fires, level progression 1x1→1x2 with clue numbers. |
| Bhagavad Gita | `eu.quelltext.gita` | 🟢 | Offline scripture reader — chapter list opens chapter 1 with full verse text. Caveat: chapter numbers concatenate with titles in the list (minor fidelity). |
| Diceware Password Generator | `com.aptasystems.dicewarepasswordgenerator` | 🟢 | Offline passphrase generator — NEW PASSWORD regenerates a fresh word sequence, wordlist source selection (REINHOLD/EFF variants), random-source selection. |
| ZazenTimer | `at.priv.graf.zazentimer` | 🟢 | Meditation timer — session selection starts a live meditation: circular progress ring, section elapsed counter, phase labels (Preparation/Zazen). |
| uNote | `app.varlorg.unote` | 🟢 | Note app — create note with title+body typing, SAVE persists to the main list. Dark UI renders correctly. |
| Kotlin Quiz | `com.example.kotlinquiz` | 🟢 | Quiz app — name entry starts the quiz, answer selection + SUBMIT scores and advances to GET NEXT QUESTION state. |
| Notepad (farmerbb) | `com.farmerbb.notepad` | 🟡 | Note app — New Note editor, save persists with title derived from content. Caveat: fast typing drops characters (key-event loss under load). |
| My Notes | `com.aa.mynotes` | 🟢 | Note app — New note editor, flawless typing, back-arrow saves to list. |
| DozenCalc | `com.example.dozencalc` | 🟢 | Dozenal (base-12) calculator — 5+7 evaluates to 10 (dozenal-correct), keypad with X/E digits fully usable. Caveat: display text clips at the right edge. |
| Alarm Klock | `com.angrydoughnuts.android.alarmclock` | 🟢 | Alarm clock — + creates an alarm card, minute arrows adjust time (1:59→1:00 rollover), duration label recomputes correctly (23 hours 1 minute). |
| The Kana Quiz | `com.noprestige.kanaquiz` | 🟢 | Kana learning quiz — correct answer advances to the next question with score tracking. |
| Tally | `app.tally.expenses` | 🟢 | Expense tracker (compose) — currency picker bottom sheet, full account creation form (colour grid, type chips, name/balance input), account persists with US\$1,000.00 total, category wheel. High fidelity throughout. |
| Journalize | `com.example.journal` | 🟢 | Markdown journal — permission dialog dismisses, guide entry renders markdown headers/paragraphs, live text editing inserts inline with re-render, tag rows. |
| Dozenal Clock | `com.example.dozenalclock` | 🟢 | Dozenal time clock — live ticking display verified (digits advance in real time). Caveat: bare layout, small top-left text. |
| Privacy Friendly Yahtzee Dice | `org.secuso.privacyfriendlyyahtzeedicer` | 🟢 | Yahtzee dice roller — ROLL THE DICE rolls five dice with correct pip rendering, round counter increments exactly once per roll tap (Round:0→2 over two taps). Dice, layout and controls render faithfully. |
| Ithaka Board Game | `eu.veldsoft.ithaka.board.game` | 🟢 | 4x4 abstract board game — SINGLE PLAYER GAME enters the board, tapping a piece then a destination moves it (before/after arrangement verified), AI responds. Pieces render crisply in correct quadrant colors. Minor caveat: player-label text overlaps the top-left corner. |
| Nonocross | `com.picross.nonocross` | 🟢 | Nonogram puzzle — random-level dialog (rows/columns/difficulty sliders) generates a 10x10 puzzle, cell taps place X elimination marks at the exact tapped cells, game timer counts live. Grid, row/column clues and toolbar render faithfully. |
| Juvavum | `io.github.martinschneider.juvavum` | 🟢 | Misère domino-placement board game — NEW GAME resets the board, board taps place tiles at the tapped cell, CONFIRM MOVE evaluates the move through the rule engine and surfaces an "Invalid move" dialog for illegal placements. Board, wooden-table background and piece colors render faithfully. |
| Fish Rings | `eu.veldsoft.fish.rings` | 🟢 | Ring-rotation puzzle — options-menu Shuffle redistributes beads (before/after verified), tapping a ring arrow rotates the ring cycling bead positions. Rings, beads and rotation arrows render faithfully. |
| Brainstonz | `eu.veldsoft.brainstonz` | 🟢 | Legacy 4x4 board game vs AI — options-menu New Game chain works, tile taps place black stones, computer opponent answers with white stones on a background thread, turn/move text updates. Post-move dex work is slow (needs multi-second input gaps). |
| Colors Overflow | `eu.veldsoft.colors.overflow` | 🟢 | Text menu renders and NEW GAME enters the 8x8 board — tapping a cell places your colored ball and AI opponents answer with theirs (before/after verified: empty board gains red player piece plus blue/purple/green/yellow AI pieces). Board compressed to the upper half (family density caveat). |
| eu.veldsoft.tri.peaks | Tri Peaks Solitaire | 🟢 (395) | stock-tap verified: score/remaining counters respond; layout compressed per authored fixed-dp geometry (faithful on 360dp) |
| eu.veldsoft.tuty.fruty.slot | Tuty Fruty Slot | 🟢 | slot machine spins verified — BET/SPIN real-tap interaction, reels rearrange (input must use window-absolute coords) |
| Vitosha Blackjack | `eu.veldsoft.vitosha.blackjack` | 🟢 | Blackjack table renders at boot — player/dealer scores, chip buttons (1/5/10/25/100), DEAL/HIT/DOUBLE/STAND, wager prompt. Chip tap places a bet: balance drops 100→90 and the prompt confirms "Thank you for your bet of $10.0" (before/after verified). Layout compressed to the upper half (family density caveat). |
| Vitosha Poker Odds | `eu.veldsoft.vitosha.poker.odds` | 🟢 | Preflop odds chain verified end-to-end: hole cards A♥/K♥ selected through both player-hand spinners, CALCULATE runs the monte-carlo simulation and Chance% reads 67.3267 — matches the theoretical ~67% for AKs heads-up. Caveats: hand spinners collapse/overlap after selection (measurement-collapse family), selected card invisible in the closed spinner, dropdown clamps at 32 rows (spades unreachable). 🟢 (400) |
| Complica4 | `eu.veldsoft.complica4` | 🟢 | Connect-4-variant board fully renders: 7x7 grid of translucent white cell discs compositing correctly over the roleri.net logo background. Column taps drop pieces and the bots answer — multiple player colors cycle and render. First beneficiary of the paletted-PNG silhouette-filter fix. 🟢 (401) |
| Kechi | `eu.veldsoft.kechi` | 🟢 | Maze-board fully renders after the paletted-PNG fix — white track cells, magenta/blue pieces at authentic intersections. Move chain verified end-to-end: tap RED piece (4,0) selects it, tap adjacent AVAILABLE cell (4,1) moves it — pixel diff confirms the piece disc relocates and the origin cell empties. Input→game logic→re-render loop fully live. 🟢 (402) |
| neutriNote CE | `com.appmindlab.nano` | 🟡 | Note list renders persisted notes with correct titles/dates/previews; tapping a note opens the editor with correct full content and toolbars — open-persisted-data flow verified end-to-end. Fidelity caveats: note cards render black-background artifacts, relative-time templates leak raw tokens (HourPastPrefix/HourPattern — fmt-leak family), text editing unverified. 🟡 (403) |
| Listmaker | `com.harr1424.listmaker` | 🟢 | Full add-item flow verified end-to-end: FAB tap opens the Add List Item dialog, field tap focuses, typed text lands (milk), Add tap commits — the new item renders in the list AND persists across restarts (sqlite-backed store confirmed via prior-session items surviving). Input->dialog->text-entry->db-commit->re-render loop fully live. Fidelity caveats: dialog renders inline rather than modal-centered, EditText thin, no scrim. 🟢 (404) |
| deadmanshot | `com.javimetallab.deadmanshot` | 🟡 | Full render (power ring, status, toggle, deadline picker, bottom nav). Toggle tap verified live: tapping the In-operation switch produces the app's own validation warning (recipient/subject/account required) — input delivery + app logic + recomposition loop confirmed; the toggle staying off is correct product behavior with no email configured, not a runtime defect. Full activation flow (email account form) unverified. 🟡 (405) |
| nexnote | `io.github.r0x4nk.nexnote` | 🟡 | Rich render: notes list with empty-state illustration, bottom nav bar, FAB speed-dial fan. Verified live: bottom-nav taps navigate to the fully-rendered Template browser (6 template cards with icons/chips/dates, correct selected-tab state) — navigation + rich lazy content composition confirmed. Caveats: note-editor creation is wedged — template-picker dialog items and Use-template links dismiss/dead-end without opening the editor (Navigation-component in-content trigger lane, cont.9929); text entry unverified. 🟡 (406) |
| Voclet | `com.github.mwiest.voclet` | 🟡 | Rich render: wordlist cards, practice-mode cards with icons, hard-words slider. Verified live: Sample Wordlist card tap checks its checkbox AND expands the practice section with 4 mode cards — input→state→recomposition loop confirmed. Caveats: practice-mode navigation wedged (Flashcard flip card taps land dead-center but no navigation — shared nav-component in-content trigger lane, cont.9929); practice sessions unreachable. 🟡 (407) |
| PsyJournal | 🟢 | 408 | Multi-level in-content compose navigation verified end-to-end: FAB → searchable substance picker → substance detail → multi-screen safer-use/interactions wizard (4-5 distinct screens across independent runs, taps navigate correctly throughout). Complex data-driven rendering high-fidelity (color-coded interaction matrix, unicode glyphs). Caveat: ingestion save/persistence flow not yet verified — wizard is long; fidelity visually strong but unmeasured. |
| Wishday | 🟡 | 409 | Quick-add bottom sheet opens on tap (previously wedged — now fires), focused text-field input verified working end-to-end (typed text lands in the field), validation correctly rejects incomplete entries. Caveats: focus does not move to Day/Year fields on tap (all keystrokes stay in the first field — focus-switch wedge under investigation, may share the compose in-content family); save flow therefore unverified. |
| Leftovers | 🟡 | 410 | Full onboarding navigation verified: currency selection → Continue → home screen reached with feature coachmark (multi-screen compose navigation in one tap chain). Caveats: the coachmark's 'Got it' dismissal tap fires (INPUTDBG-verified) but does not dismiss — in-content effect wedge instance; core spend-logging data flow unverified. |
| Chompass | 🟡 | 411 | Deep compose onboarding navigation verified end-to-end (~10 screens: gender/birthday pickers, BMI-computed goal suggestion, rich custom gauge/macros/food-log preview rendering at high fidelity). Caveats: the 'Bring Your Own AI' screen's 'Skip for now' clickable text does not respond across 5+ coordinate-aimed tap variants despite INPUTDBG-verified delivery — in-content wedge instance blocking the main app; tapview frame-text resolution also fails for that label. |
| BitAC | 🟢 | 412 | Full network data flow verified end-to-end: CHECK ADDRESS form, typed bitcoin address lands in field, CHECK performs a live network balance query (107.94218326 BTC for the genesis address), naming+SAVE persists the entry, and a scriptless relaunch shows the saved entry auto-refreshing its balance over the network. Caveats: minor icon rendering artifacts (white-box hamburger, duplicated close glyphs). |
| My Kanji | 🟢 | 413 | Kanji quiz loop verified end-to-end: high-fidelity render (cat mascot, ruby text, flower-icon answer buttons), tapping the correct meaning advances to the next kanji with freshly generated options. |
| Board Game Clock (secuso) | 🟡 | 414 | Main menu to New Game setup form navigation verified: mode spinner, chess-clock checkbox, game/round time pickers, validation-gated CONFIRM all render. Caveats: significant label/field overlap compression in the form layout; full game-start flow unverified. |
| Weather Radar | 🟢 | 415 | Live network data flow verified: real map tiles + NOAA radar precipitation overlay composited and rendered (visible precipitation over the Gulf Coast/Pacific Northwest), location labels, legend bar, frame counter 20/20, advancing timestamp. Caveats: animation playback does not advance frames (timer-starvation family); some taps unverified. |
| Planetario | 🟢 | 416 | Interactive astronomy verified: world-map location tap transitions to a full sky panorama — savanna landscape with compass labels, the sun positioned correctly in the west, planet labels (Uranus), sky coordinates, today's date in the time controls. Real positional astronomy computation rendering end-to-end. Caveats: zoom/time control interactions unverified. |
| Chip Defense | 🟡 | 417 | Menu navigation chain verified: START NEW GAME -> instructions -> level menu with PLAY LEVEL 1, 7-segment display lighting state transitions. Caveats: menu surface renders wider than the window (button labels clipped at right edge); level entry taps land but the game does not enter the level — canvas input-mapping suspect. |
| Doda The Exploda | 🟡 | 418 | Menu chain verified end-to-end: BLOW STUFF UP -> difficulty menu -> live game screen with HUD (lives 3/3, score, Find: target letter) and animated canvas objects repositioning across captures — the game loop runs. Caveats: tap-to-explode interaction unverified (moving targets, blind aim); object clustering suggests possible sprite-positioning artifacts. |
| Primary (quaap) | 🟢 | 419 | Kids math quiz loop verified end-to-end: user/subject selection -> GO -> level list -> quiz with multiple-choice answers; tapping the correct answer (1 for 0+1) advances to the next problem with freshly generated choices. Caveats: Total points counter did not visibly increment; left panel layout cramped. |
| Seafood Berserker | 🟢 | 420 | Full gameplay verified end-to-end: menu -> ARCADE STYLE -> live fruit-ninja-style game loop (fish arcing through the air, lives axes, snowy landscape) — swipe slashes slice fish and the score increments 0 -> 160 across four scripted swipes. Landscape window renders correctly. |
| Dice App (swee) | 🟢 | 421 | Roll loop verified: ROLL tap replaces the prompt with a die result, repeated rolls produce different values (1 then 5 across sessions) — RNG-to-display flow working end-to-end with dice/sides configuration fields rendered. |
| Palatschinkencounter | 🟢 | 422 | Counter flow verified end-to-end: + tap increments the pancake count 3 -> 4, the last-counted date updates to today, and the count persists across process restarts (boot state was the previous session's 3). |
| Tichu Counter | 🟢 | 423 | Full scoring flow verified end-to-end: numeric keypad digit entry, score validation, round commit — totals recompute correctly (75+55=130, 25+45=70) and the round advances to Round 3 with per-round history. High-fidelity material3 render, persisted game state. KEY FINDING: focus transfer works via TAB key but NOT via touch — touch-to-focus is a distinct broken path (wishday-family). |
| Warpclock | 🟢 | 424 | Stepper flow verified: + taps increment hours 7->8 and minutes 0->10 independently, and the choice persists across process restarts (fresh boot shows 8h 10m) — SharedPreferences write/read working. |
| Chess Clock (com.chess.clock) | 🟢 | 425 | Full clock flow verified: first tap starts the opponent clock, per-second countdown ticks live (10:00 -> 9:43 in real time), tapping the active half switches turns — Moves counters increment to 1 on both sides, the inactive clock freezes at its exact remaining time (9:45) while the newly active one ticks (9:59). NOTABLE: disproves universal timer starvation — Handler-based per-second ticks work fine; the HIIT never-posted-work shape is app-specific. |
| House of Cards | `eu.veldsoft.house.of.cards` | 🟢 | Full play verified — menu tap enters game, suit-button taps deal cards (55→53 left), suit score increments (0→6 pts), house columns build. Density-compression caveat (family-wide). |
| Free Klondike | `eu.veldsoft.free.klondike` | 🟢 | Four-column klondike variant verified end-to-end: menu → NEW GAME chain, layout pixel-faithful to the authored XML (2x2 foundations, authored 13px cascade overlap), stock tap flips a card to the waste, and cascade card tap enters the highlight state (TOUCHDBG: GameActivity$4 listener fires; the tapped card alone renders the gray highlighted variant while sibling columns stay white). Settled CPU 4%. Evidence: `docs/app-screenshots/app-klondike-highlight-verified-c1c725670.png` |
| Hungarian Rings | `eu.veldsoft.hungarian.rings` | 🟢 | Ring-rotation puzzle verified — arrow taps rotate rings, beads cycle positions visibly (red beads rotate into the green section). Caveats: ebingo banner renders rotated-vertical; ring clipped at right edge (density authoring). |
| No Thanks | `eu.veldsoft.no.thanks` | 🟢 | Full game loop verified — menu chain via legacy KEYCODE_MENU (SINGLE PLAYER GAME -> options menu New Game -> Players -> Done), live board renders (card + chips + TAKE CARD/NO THANKS! buttons), action taps advance the game (card 10 -> 28 dealt). |
| Svarka Odds Calculator | `eu.veldsoft.svarka.odds.calculator` | 🟢 (399) | Full calculation chain verified end-to-end: legacy spinner dropdowns open on tap (after the clickable-row hit-resolution fix), item selection updates spinner state (A♥/K♥/Q♥ + 2 players), CALCULATE runs the monte-carlo simulation in dex and writes real odds — Win 94.69 / Svarka 4.7 / Lose 0.61 (sums to 100.0). Caveat: spinners measure collapsed (6-11px wide, dropdown chrome missing) though fully functional. Evidence: `docs/app-screenshots/app-svarka-calculate-verified-0281f4256.png` |
| Politrics | `eu.veldsoft.politrics` | 🟢 (398) | Board-game piece selection verified — splash auto-redirects into the 9x9 board (red/pink/blue cells, dark/light lineups render faithful to authored margins), tapping the dark president switches it to the lavender selected variant (before/after capture pair). Lineup pieces and field cells are click-listener ImageViews with exact XML frame geometry. Cramped fixed-dp authoring caveat. Evidence: `docs/app-screenshots/app-politrics-selection-verified-3736d2873.png` |
| Broker | `eu.veldsoft.broker` | 🟢 | Full chain verified — menu -> KEYCODE_MENU options -> New Game -> player-enable checkboxes -> Done; stock board renders live (A-D company columns, price ladders 10-250, player markers at start positions). Board taller than window (authored for legacy screens). |

## Degraded host paths

| Path | Status | Current note |
|------|--------|--------------|
| `fcntl(F_DUPFD)` on virtual fds | Benign | Fails only for ovelo virtual stand-in fds; guests treat it as non-fatal. A full virtual-fd duplication layer has no observed consumer. |
| Shizuku/root-service absence | Graceful | Apps probing Shizuku receive clean absence; root-required features remain unavailable. |
| Compose cancellation baseline | Needs Android baseline | A physical-device or emulator baseline is still needed before treating startup cancellation counts as definitive runtime defects. |

## Famous apps — assessment

These need surface the runtime does not provide yet, ordered roughly by how
much new work they imply.

| App | Status | Missing surface |
|-----|--------|-----------------|
| Signal | 🔴 | WebRTC, SQLCipher native path, push architecture |
| Telegram (FOSS) | 🔴 | tgnet native library and JNI hot path |
| Discord | ⛔ | GMS/FCM push, WebRTC voice, native codecs |
| WhatsApp | ⛔ | GMS and native crypto/media stack |
| YouTube | ⛔ | GMS and ExoPlayer native codec stack |
| Google Maps | ⛔ | GMS by definition |
| Spotify | ⛔ | GMS and native audio engine |
| Twitter/X | ⛔ | GMS and dynamic feature delivery |
| Netflix | ⛔ | Widevine DRM, which cannot be legally substituted |
| Banking apps (typical) | ⛔ | Play Integrity/SafetyNet attestation |

## Game engines

| Engine | Status | Current note |
|--------|--------|--------------|
| libGDX | 🟡 | View-layer menu and simple GLES geometry can render; full EGL/GL behavior and performance are missing. |
| KorGE | 🟡 | GLES2 texture/vertex pipeline has rendered the 2048 splash; interpreter cost limits frame workloads. |
| Godot | 🟡 | Lifecycle can complete, but engine `.so`/GL integration is incomplete. |
| Unity | 🔴 | Requires substantial native engine `.so` JNI plus real GL surface behavior. |

## Methodology

`ovelo install` verifies an APK Signature Scheme v2 block when present and
otherwise falls back to the v1/JAR chain, then commits the APK to the
content-hash store. v3/v3.1 blocks are detected for reporting but are not
independently verified yet. `ovelo run` merges every `classes*.dex` into one
VM, registers compatibility shims, runs startup initializers and
`Application.onCreate`, then drives the launcher Activity lifecycle on a
supervised worker. `ovelo diagnose` records a ledger entry under
`~/.ovelo/store/ledger/`.

When updating this file, keep rows short and outcome-focused. Put long causal
chains, screenshots, probe commands, and superseded theories in a dated
investigation note — not in the table. `docs/archive/` is immutable historical
evidence, not a destination for new findings.
