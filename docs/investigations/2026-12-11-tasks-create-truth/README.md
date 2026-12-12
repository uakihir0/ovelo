# tasks.org task-creation ground truth — Revyl Pixel cloud device (2026-12-11)

Real-device truth for the create-task flow, captured on a Revyl cloud Android
device running the byte-identical pinned apk (sha256
`71a9d63461d9e49e29b49517607bc3f9d50ef4851967fe61a3fcf2b6952c6b9f`, served as
`https://f-droid.org/repo/org.tasks_151410.apk` — hash-verified against the
pinned bytes). Device session stopped immediately after capture.

## Captures

| file | screen |
|---|---|
| setup-screen.png | FIRST-BOOT setup screen — tasks.org 15.14.1 opens with "Add account / Continue without sync / Import Tasks.org backup", NOT the task list |
| empty-list.png | "My Tasks" empty state after Continue-without-sync — blue title, settings gear, bottom bar (hamburger/search/sort/mic/overflow) + blue rounded-square FAB bottom-right, inbox placeholder "There are no tasks here." |
| create-editor.png | create editor after FAB tap — checkbox + "Task name" with cursor, save (floppy) icon top-left, rows each with LEADING ICONS: No start date / No due date / Does not repeat / Priority (blue pre-selected) / Default list chip / Add tags / Add subtask / Enable reminders (red, "Reminders are disabled in Android Settings") / Description / Add location; thin dividers between rows; sheet occupies the full height |
| list-after-save.png | after tapping the Save icon — editor CLOSES and the task row appears immediately in the list: "No due date" group header with collapse chevron, checkbox + title row; an "Enable reminders" banner card (Dismiss/Settings) sits above the list |

## Truth facts bearing on ovelo's leaves

1. **The Save icon is the exit path** — the hardware/gesture back button did
   NOT close the editor in two attempts on the real device; the floppy-disk
   Save icon (content-desc "Save", top-left) closes it and the task appears in
   the list instantly. ovelo's probes have been back-tapping at (19,31) — the
   correct target is the save icon. **Any ovelo "persistence leaf" evidence
   gathered through back-navigation may be measuring the wrong path.**
2. **ovelo's editor divergences** (vs create-editor.png): row leading icons
   missing, no checkbox, no "Enable reminders" red banner row, no Add location,
   no row dividers in the frozen mid-transition composite. The fully-open
   ovelo editor (tasks-rearm.png capture) does show the correct row set and
   priority circles — major structures are right.
3. **First-boot setup screen missing in ovelo?** — real first boot shows the
   account setup screen. ovelo boots have always gone straight to "My Tasks".
   Either the setup flow is broken/skipped in ovelo or prior install-store
   state suppresses it — needs a fresh-install ovelo boot to discriminate.
4. The editor is full-height on the real device, not a half-sheet — the
   "mid-transition frozen" composite frames in ovelo interleave list chrome
   with editor rows because the transition there is genuinely stuck partway
   (cont.942), not because the sheet is half-height by design.
