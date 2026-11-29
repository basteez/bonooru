---
baseline_commit: ba0d21b
---

# Story 5.7: Open a song in the GUI

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to open or drop a song file, pick its track, or click an example,
so that I can load a melody without any command line.

Source: `epics.md` › Story 5.7 (UX-DR14, UX-DR15, UX-DR47, UX-DR48, UX-DR49); `DESIGN.md:710, 736, 764`, the tokens `drop-zone`, `track-picker`, `button-small`, `panel-tab` and `banner-dialogue`; `mockups/key-empty-state.html`; `EXPERIENCE.md:137, 167, 193, 195, 199, 226–230`. **This story has a manual part** (native dialog, drag and drop, eye check on the Mac and in the Linux VM). Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **Empty state (UX-DR47).** With no song loaded:
   - **The note-view card** shows the mock's empty state:
     - The header stays, with the transport dimmed (45 % opacity) and the time "0:00 / 0:00" in fixed-width digit cells.
     - The dashed **drop zone** is 470 pt wide (2 pt dashed `parchment-grid`, `rounded.xl`), with an original painted drop icon (an arrow into a tray, `ink-soft`), "Drop a .mid or score here" (17 pt bold) and an **"Open…"** button (ink fill).
     - Below the drop zone sits the label "OR TRY AN EXAMPLE" (`label` style, `ink-soft`), followed by four example chips: **Ode to Joy**, **Greensleeves**, **Frère Jacques** and **Twinkle Twinkle** (owner decision 2026-11-28, OQ-11). The chips are ink text in `note`-outlined pills at 13 pt / 600.
     - "New song" and "Recent" are not shown (Epic 9 and Epic 10).
   - **The song panel** shows its tab "Song" (`panel-tab`), "No song loaded" (muted, 13.5 pt) with an **"Open…"** pill (`button-small`), and the footer hint.
   - **The gamepad** stays usable.
2. **Open (UX-DR14).** The Open… button, the Open… pill and **Cmd/Ctrl+O** open the native file dialog (`rfd`, D2).
   - **The dialog's filters:** MIDI (`.mid`, `.midi`), text score (`.txt`) and all files.
   - **Cmd/Ctrl+O:** its `ui::keyboard` row now **consumes** the event (Story 5.0 D4). Every other shortcut row stays unconsumed.
   - **Off the UI thread:** the dialog never blocks the UI thread (AD-16). Reading the file, importing and compiling run on a loader thread, and the UI gets the result by message.
   - **Once loaded:** the empty state goes, the song panel shows ♪ + the file name (`filename` 15 pt / 600, `parchment`) and the Open… pill, and the footer hint stays.
3. **Drop (UX-DR48).**
   - **Hover:** while a file hovers the window, the drop zone border turns `amber-ink` (empty state). Outside the empty state, the whole note-view card shows a 2 pt `amber-ink` dashed outline inset 6 pt (D5).
   - **Dropping** a file loads it as in AC 2. If several files are dropped, the first one counts.
4. **Track picker (UX-DR15)**, for `.mid` only:
   - It sits under the label "TRACK" and is 34 pt high (`track-picker`: `well` fill, 1 pt `rim`, `rounded.md`, painted amber caret).
   - Each row reads "<name> · ch <N> · <N> notes · <N> % in range" (`pipeline::percent_in_range`).
   - On load it auto-selects the likely melody row: the most mono notes in range after the auto shift, then the least polyphony, then the first in file order (D3).
   - Choosing another row recompiles on the loader thread. Text scores show no picker.
   - A row with 0 % in range still loads, and the picker shows "0 % in range". Ghost notes come with Story 5.9.
5. **Examples.** A chip loads its bundled text score, `app/examples/<name>.txt` embedded in the binary. Each example is public domain, and a test checks that it fits the range after the auto shift (100 % in range) with no too-short note.
6. **Import failure (UX-DR49).**
   - **The banner:** `banner-dialogue` over the bottom of the note view (24 pt from the sides, 18 pt from the bottom) shows "Couldn't open <file>: <reason>." with a ghost **Dismiss** button. It has a name tab "Couldn't open" and a painted ▾ chevron centred on its bottom edge.
   - **The reasons:**
     - the Story 5.3 MIDI reasons;
     - "not a MIDI file or score" (neither MIDI nor a text score with notes);
     - "the file was moved or deleted";
     - "the file is too large" (over 16 MiB);
     - for **MusicXML** (`.musicxml`, `.mxl`, `.xml`) and **ABC** (`.abc`): "<Format> isn't supported – export it to MIDI" (copy draft, D6).
   - **The current song**, or the empty state, is kept. The banner stays until it is dismissed or until a new load succeeds. There is no "Details" link yet: the log view comes with Epic 8.
7. **Model and log.** A pure module `ocb_app::song` (no egui) holds the loaded song and its decisions: the kind from the extension and content, the track choice, the row labels, the banner text, and the file name only, never the path. The app writes one log line per outcome:
   - `song opened file="<f>" kind=<midi|text|example> rows=<n> track=<i|-> notes=<n> played=<n> too_short=<n>`
   - `song error file="<f>" reason=<kind>`
   - `song track file="<f>" track=<i>`
8. **Interim note view.** Until the Roll (Story 5.8), a loaded song shows the header with the time "0:00 / <duration>" (m:ss, from the compiled timeline) and, centred in the card, the song's title (or file name) and "<N> notes". This placeholder is replaced in Story 5.8.
9. **Dependencies (E4-A6):**
   - `rfd = { version = "=0.18.0", default-features = false, features = ["xdg-portal"] }` in `ocb-app` (MIT, MSRV 1.92). Without `wayland` it matches AD-18's X11-only build. The Linux runtime needs libdbus or zenity plus an xdg-desktop-portal backend, recorded in Dev Notes and the README.
   - `cargo deny check` stays green, and no network crate appears.
10. **Tests:**
    - G.28 (empty state, song panel, banner, picker: geometry, tokens, copy, AccessKit);
    - G.29 (in the app with a fake file picker and fake loader: chips, drop, Cmd+O, banner and dismiss, track change, 0 %, log lines);
    - C.37 (`ocb_app::song` pure: kind detection, track choice, labels, reasons; the examples in range).

    No test opens a real dialog or reads outside temp and fixture paths. Each new test has a red proof (E4-A3), and the anti-flake rules apply (E4-A4: wait for the loader's result, never sleep).
11. **Manual (owner, at the end):**
    - On macOS, the native dialog opens with Open… and with Cmd+O, and filters `.mid`. Dropping a `.mid` from Finder loads it, and the hover look shows. A bad file shows the banner.
    - In the Linux VM (`bonooru-linux`), the dialog opens with Ctrl+O (portal) and a drop from Files works.
    - The owner does an eye check of the empty state, the song panel, the picker and the banner.
12. **Docs.** `docs/test-plan.md` gets G.28, G.29, C.37 and a manual H-row (H.37). EXPERIENCE.md records OQ-10/11 resolved (the examples), the unsupported-format copy, "no menu bar: the Open… buttons and Cmd/Ctrl+O are File › Open…", and the drop outline. README covers `rfd` and the Linux runtime needs.

## Dev Notes

### Decisions

- **D1 No menu bar.** The UX docs specify none, and eframe has no native menus. "File › Open…" (ARCHITECTURE-SPINE: "always available") is the Open… button, the Open… pill and Cmd/Ctrl+O. Recorded in EXPERIENCE.md.
- **D2 The dialog.** `rfd::AsyncFileDialog` is created on the UI thread, inside the frame, with the window as parent. Its future is awaited on a worker thread (`pollster`, already pulled in by rfd's `xdg-portal`), which sends the chosen path to the loader and requests a repaint. On macOS, rfd needs the dialog spawned from the main thread, which is the UI thread. The picker sits behind a trait (`FilePicker`), so tests inject a fake.
- **D3 The melody row.** Rows are ranked by `fit(mono(row)).report.in_range` (the count, not the rounded percent: Story 5.4 review defer), then by polyphony (the number of notes that overlap another, fewest first), then by file order.
- **D4 Loader.** A thread in `ocb-services`, `song_loader`, takes commands (`Open(path)`, `Example(name, text)`, `Track(i)`), reads at most 16 MiB, imports (`score::midi` / `score::text`), fits and compiles with the current profile, and sends `Loaded(Song)` or `Failed(name, reason)`. It uses one channel each way, `try_send` from the UI, and a waker (the Story 4.4 pattern).
- **D5 Drop outline** outside the empty state. The UX gives no token, so it reuses the drop-zone stroke (2 pt dashed) in `amber-ink`, inset `card-inset`. Recorded in DESIGN.md as a draft.
- **D6 Unsupported copy:** "MusicXML isn't supported – export it to MIDI" / "ABC isn't supported – export it to MIDI". It follows the ADR-007 / UX-DR49 intent, and the owner can rewrite it at the eye check.
- **D7 Text files with errors.** A text score opened from disk loads its last valid parse when it has notes; the editor (Epic 9) shows the errors. With no notes, it gets the banner "not a MIDI file or score".
- **D8 Footer hint copy:** "Mapping profile: Default · Switch 2" for the bundled profile, "Mapping profile: Custom · Switch 2" for a user copy (DESIGN.md:710 draft).

### Tokens and copy

The full list, with file:line references, is in the UX report: Story 5.7 Dev Notes appendix (Claude's 2026-11-28 research notes). The key values are in the ACs above, and the mock CSS is in `mockups/key-empty-state.html:61–82, 138–158`. New `theme.rs` components: `drop_zone`, `track_picker`, `button_small`, `panel_tab`, `banner_dialogue`, `example_chip`, `parchment_button` (ink fill and outline). G.3 extends its design-token check to them.

### Anti-flake (E4-A4)

The loader is a real thread in G.29: wait for its result line with a bounded poll, never sleep, and set a high kittest `max_steps`. Take time references before the action.

### E4-A5

No release or STOP logic is involved. Opening a song must not change the gamepad's behaviour or the STOP path (G.20/G.25 stay green).

## Tasks / Subtasks

- [x] Task 1: `ocb_app::song` (pure) + C.37, red first
- [x] Task 2: `ocb_services::song_loader` thread + tests
- [x] Task 3: `rfd` dep + `FilePicker` (real + fake); keyboard Open row consumed
- [x] Task 4: theme components + widgets (parchment buttons, chips, pill, track picker, banner, drop icon)
- [x] Task 5: empty state, song panel, interim note view, drop handling, banner (G.28, G.29)
- [x] Task 6: examples (4 text scores) + in-range test
- [x] Task 7: docs, red proofs, green, push, CI
- [x] Task 8: manual check with the owner (macOS, then the Linux VM), recorded as H.37

### Review Findings (2026-11-28)

Review of `ba0d21b..c1f4277` with `gds-code-review`, run without the owner. Three layers ran in parallel: Blind Hunter, Edge Case Hunter and Acceptance Auditor. Where the workflow would have asked a question, the reviewer chose the answer.

**Checks that passed:**
- `cargo clippy --workspace --all-targets -- -D warnings` is clean, and `cargo test --workspace` is green.
- AD-16 holds: `app/gui/src` has no `.recv()`, `.join()` or blocking `.send(`. The UI side uses only `try_submit`, `try_take`, `try_send` and `try_recv`. `pollster::block_on` runs only on the `file-dialog` thread.
- File I/O happens only in `ocb_services::jobs::read_song_file`. The examples use `include_str!`.
- E4-A5: the STOP and release paths are untouched. A macOS sheet takes key focus, and the existing `Release::WindowBlur` path in App logic releases held keys.

**rfd 0.18 on macOS (checked in `rfd-0.18.0/src/backend/macos/modal_future.rs`):**
- `pick_file()` builds the `ModalFuture` eagerly on the UI thread.
- Under winit, `NSApplication::isRunning()` is true and a window exists, so `run_on_main` runs inline and calls `beginSheetModalForWindow`. That call does not block.
- The completion block fills an `Arc<Mutex<…>>` on the main run loop and wakes the waker.
- `pollster` on the `file-dialog` thread only polls that mutex. So there is no deadlock and no main-thread work off main.
- rfd falls back to the synchronous `run_modal()` only when the app is not running or has no window. That fallback would block the UI, but it cannot happen in eframe.
- D2 is sound.

Story status left at `review`; the patch items below are open action items for the dev agent.

- [x] [Review][Patch] **medium**: a stale track-change result overwrites a newer song [app/gui/src/app.rs:1100-1106, app/gui/src/app.rs:399-402]
  - **Problem:** `Job::Track { song: s.clone(), row }` carries a snapshot of the current song, and `song_drain` applies `Outcome::Track` without checking it.
  - **Failure scenario:** song A (MIDI) is loaded. The user drops B, which queues `Open(B)`. Before B arrives, the user picks a row in A's still-visible picker, which queues `Track(A)`. Results come back in order, `Opened(B)` then `Track(A')`, so B silently vanishes. The log shows `opened file="B"` followed by `track file="A"`.
  - **Variant:** on row 0, the user picks row 1 (still pending), then picks row 0 again. Nothing is submitted, because `s.track == Some(0)`, so row 1 wins.
  - **Suggested fix:** keep a load generation that every `Open` and `Example` submit bumps. Send it with each job, and drop a `Track` outcome from an older generation (or whose file is not the current song's). Compare the pick with the last *requested* row, not `s.track`. Simpler alternative: ignore track picks while `pending > 0`.
- [x] [Review][Patch] **medium**: the C.37 wake-count assertion races the worker (E4-A4 flake) [app/services/tests/jobs.rs:57, app/services/src/jobs.rs:48-51]
  - **Problem:** the worker calls `out_tx.send(out)` and only then `waker()`.
  - **Failure scenario:** on a loaded CI runner, the test takes result 2 and reads `wakes == 1` before the worker's second `fetch_add` runs. `assert_eq!(…, 2)` then fails intermittently.
  - **Suggested fix:** poll until `wakes >= 2` with the same bounded loop that `take` uses. Alternatively, call the waker before `send`, but the repaint would then race the result.
- [x] [Review][Patch] **medium**: a panic on the loader thread disables song loading until restart, and the log line is misleading [app/services/src/jobs.rs:44-52, app/services/src/jobs.rs:62-66, app/gui/src/app.rs:381-385]
  - **Problem:** `work(job)` runs without `catch_unwind`.
  - **Failure scenario:** any panic in import, fit or compile kills `song-loader`. A crafted MIDI could trigger it, and so could an overflow in a debug build. After that:
    - `pending` never returns to 0, so `loading()` stays true for good;
    - every later `try_submit` hits `Disconnected`, which is logged as `busy reason=queue_full`;
    - Open, drop and the chips silently do nothing, with no banner.
  - **Suggested fix:** wrap `work` in `std::panic::catch_unwind(AssertUnwindSafe(..))` and map a panic to a failure outcome (the "can't be read" banner). Make `try_submit` return a `Full`/`Gone` enum, log `reason=no_loader` for `Gone`, and optionally respawn the loader.
- [x] [Review][Patch] **medium**: `polyphony` is O(n²) on dense or sustained tracks, so a crafted file can stall the loader for minutes or hours [app/gui/src/song.rs:278-299, called for every track by `pick_track`]
  - **Problem:** the inner loop stops only when `b.start_us >= end`. A held pedal note, or many long overlapping notes, therefore scans the rest of the track for each note.
  - **Failure scenario:** a 16 MiB MIDI can hold around 2M notes, which is about 10¹² comparisons. The UI stays responsive, but the loader is stuck and cannot be cancelled. Every later Open, chip or track change queues behind it, and after 16 jobs the app only logs `busy`.
  - **Suggested fix:** a sweep line in O(n log n): sort by start and keep the running maximum end and the index of the note that set it. When a note starts before that maximum end, mark both. Add a C.37 case with one long note under many short ones.
- [x] [Review][Decision → owner at H.37] **medium**: there is no "All files" filter on macOS, which deviates from AC 2 without a recorded decision [app/gui/src/loader.rs:139-143]
  - **Problem:** `#[cfg(not(target_os = "macos"))]` drops the filter. The reason (the macOS panel shows the union of the filters, and `*` matches nothing) is only in the Completion Notes.
  - **Failure scenario:** on macOS, the dialog cannot select `.musicxml`, `.abc` or a score with another extension, so AC 6's unsupported-format banner is reachable only by a drop.
  - **Suggested fix:** record it as D9 in the story and EXPERIENCE.md, with owner sign-off at H.37. Alternatively, on macOS add the unsupported extensions (`musicxml`, `mxl`, `xml`, `abc`) to the filter set, so they can be picked and get their explicit banner.
- [x] [Review][Patch] **low**: each track pick deep-clones the whole `Song` on the UI thread [app/gui/src/app.rs:1103]
  - **Problem:** `Box::new(s.clone())` copies `score`, `fit` and `compiled`, which are O(notes) vectors.
  - **Failure scenario:** a large MIDI gives a visible frame hitch on every pick. That goes against the spirit of AD-16.
  - **Suggested fix:** keep the song as `Arc<Song>`, or send only `Arc<MidiImport>`, `file`, `kind`, `rows` (in an `Arc`) and `row`.
- [x] [Review][Patch] **low**: `Jobs::shut_down` can deadlock, and its doc is wrong [app/services/src/jobs.rs:74-79]
  - **Problem:** it drops `tx` but keeps `self.rx` alive during `join()`. crossbeam's `for job in job_rx` still yields every buffered job, not just the current one as the doc says.
  - **Failure scenario:** with 16 queued jobs plus 1 running and no drained outputs, the 17th `out_tx.send` blocks on the full output queue and `join` never returns. Only the tests call it today: `c37_jobs_queue_bound` takes one result first and just fits.
  - **Suggested fix:** destructure `self` and drop both `tx` and `rx` before joining, so the worker's `send` fails and it exits. Fix the doc.
- [x] [Review][Patch] **low**: drops are accepted while a modal is open, and extra dropped files are discarded silently [app/gui/src/app.rs:1074-1078, app/gui/src/app.rs:1092-1094]
  - **Problem:** `open_dialog` refuses while `modals.is_open()`, but a dropped file, or a dialog answer that arrives after a modal opened, is still submitted.
  - **Failure scenario:** a file dropped while the firmware dialog is up replaces the song under the modal. Several dropped files leave no trace beyond the first one.
  - **Suggested fix:** gate the drop (and the dialog answer, if wanted) on `!self.modals.is_open()`. Log `song drop files=<n> used=1` when `n > 1`.
- [x] [Review][Patch] **low**: a failed track change raises a misleading import banner [app/gui/src/loader.rs:87-93, also the `Example` out-of-range arm at 80-86]
  - **Problem:** `with_track` returning `None` becomes `Failed { NotSong }`.
  - **Failure scenario:** the banner reads "Couldn't open x.mid: not a MIDI file or score." for a MIDI that is open and still loaded. It is unreachable from the UI today.
  - **Suggested fix:** a separate `Outcome::TrackFailed`, logged without a banner.
- [x] [Review][Patch] **low**: when the dialog thread fails to spawn, the waker is not called, and the macOS sheet is already up [app/gui/src/loader.rs:144-156]
  - **Problem:** `reply.try_send(None)` without a wake, and only after `pick_file()` has already begun the sheet on macOS.
  - **Failure scenario:** `dialog_open()` stays true until some unrelated repaint. On macOS, a second Cmd+O after that begins a second sheet on the same window.
  - **Suggested fix:** spawn the thread first and hand the future to it through a channel, or keep a second waker handle for the error branch. Log `song dialog error`.
- [x] [Review][Patch] **low**: G.28 / G.29 coverage gaps against AC 10
  - **Missing:**
    - no G.28 test with a loaded MIDI checks the picker's 34 pt height, its place under "TRACK", the amber caret, or its AccessKit in the UI test (`app/gui/tests/song_ui.rs`);
    - G.29 never clicks the empty-state Open… button (`out.note_view.open`, `app/gui/tests/song_app.rs`);
    - neither the 45 % dimmed transport nor the `example_chip`/`parchment_button` tokens are asserted, although the Dev Notes say G.3 extends to them (`design_tokens.rs::g3_song_tokens`).
  - **Failure scenario:** a regression in any of these passes CI.
  - **Suggested fix:** add a `g28_track_picker` test, an empty-state Open… click in G.29, and a `DIM_OPACITY` assertion plus `components.chip` token checks in G.3.
- [x] [Review][Patch] **low**: the new test-plan rows break the table format [docs/test-plan.md:1094 (C.37), 1129 (G.28), 1130 (G.29)]
  - **Problem:** these rows have 2 cells in 4-column tables (`Id | Test | Result | Covers`).
  - **Failure scenario:** the rendered table misaligns, and the Result and Covers mappings are missing.
  - **Suggested fix:** add the "all pass" result, the coverage (UX-DR14/15/47/48/49, AD-16) and the red-proof pointer, as C.36 and G.27 have.
- [x] [Review][Patch] **low**: spec drift that is not recorded as a decision
  - **Undocumented additions:**
    - the `song busy reason=queue_full|no_loader` line is not in AC 7 or the README's list of `song` lines (`app/gui/src/app.rs:383-384`);
    - the "the file can't be read" reason (`LoadError::Unreadable`) is not in AC 6;
    - D4 was implemented differently: a generic `ocb_services::jobs` thread, with the song work in `app/gui/src/loader.rs`, and `Track` carrying a whole `Song`. This is noted only in the Completion Notes.
  - **Failure scenario:** later stories and reviewers work from a spec that does not match the code.
  - **Suggested fix:** amend D4, add `busy` to AC 7 and the README, and note the `read` reason as draft copy.
- [x] [Review][Patch] **low**: degenerate geometry [app/gui/src/ui/widgets.rs (track_picker), app/gui/src/ui/song_panel.rs, app/gui/src/ui/note_view.rs]
  - **Problem:** none of these sizes are clamped.
  - **Failure scenarios:**
    - in a narrow panel, the picker's `text_w` goes negative;
    - in a short panel, the picker rect can invert or draw over the footer hint;
    - the picker popup lists every row with no `ScrollArea`, so rows of a many-channel MIDI are pushed off-screen;
    - on a short card, the empty-state stack can spill outside the card;
    - the banner background does not sense clicks, so a click on it falls through to a chip underneath.
  - **Suggested fix:**
    - use `text_w.max(1.0)`;
    - skip drawing the picker when there is no room;
    - put the popup rows in a `ScrollArea` with a max height;
    - clip to the card;
    - give the banner a `Sense::click()` backing rect.
- [x] [Review][Patch] **low**: a UTF-8 BOM in a text score opened from disk [app/gui/src/song.rs:364-376]
  - **Problem:** `U+FEFF` is not whitespace.
  - **Failure scenario:** a file saved by Windows Notepad turns its first line into a bad token or a missed title.
  - **Suggested fix:** strip a leading BOM in `from_bytes` before `text::parse`.
- [x] [Review][Defer] **low**: an empty `# title:` gives `Some("")`, so `display_name()` shows a blank instead of the file name [app/core/src/score/text.rs:78-87]
  - **Deferred:** pre-existing in the Story 5.2 parser. Map an empty title to `None` there.

**Dismissed (with reason):**
- Banner not cleared by a successful track change (AC 6): a track recompile is not a new load, and the banner refers to a different file's failure. The AC reads "a new load succeeds". Dismissable.
- Results only drained on the main screen: `Mode::Gallery` is a separate `--gallery` launch mode with no loader traffic. Not reachable.
- Esc not reaching STOP while the macOS sheet is up: nothing plays in 5.7, and blur releases held keys. A note for Epic 6: opening a song while playing must STOP or be refused in App logic (E4-A5).
- A stuck portal or network file blocks the single loader: an OS-level hang outside the app's control on a single-user desktop. Finding 3's fix covers the more likely failure mode.
- Bidi or control characters in file names shown in the banner and panel: the user's own local files, egui renders them inertly, and log lines are already cleaned.
- Temp directories in tests keyed by pid: they follow the existing test convention and have not collided in CI.
- Example parse errors ignored: C.37 already asserts that every bundled example parses with no error and fits 100 %.
- Header lacks dimmed Undo/Redo and Roll/Staff: not in AC 1; they come with Epics 6 and 9.
- Linux runtime needs missing from the Dev Notes (AC 9): they are in the README and the Completion Notes, so the intent is met.

**Resolution (2026-11-28, Claude; technical decisions, re-tested):**
- Stale track change: fixed. Each file/example load has a generation; a track change carries its song's generation and is dropped on return when another song was loaded meanwhile (`song track … stale=1`). New test `g29_stale_track_change`; `App::open_path` and `App::choose_track` are the UI's own paths, public for the test.
- Wake race: fixed. The test waits for the second wake (bounded, no sleep).
- Loader panic: fixed. `loader::run` catches a panic and returns a "can't be read" failure, so the thread lives and `pending` stays right. No test (no input is known to panic).
- `polyphony`: fixed with an O(n log n) sweep (same results; C.37 cases, plus red proofs R4 and R5).
- Track pick clones the `Song` on the UI thread: dismissed. It is one clone per user pick, bounded by the 16 MiB file, and the recompile itself runs off the UI thread.
- `Jobs::shut_down`: fixed. The result receiver is dropped before the join; the doc is corrected (tests only).
- Drops while a modal is open: fixed (ignored). Extra dropped files stay ignored silently, as AC 3 says the first counts.
- Failed track change banner: dismissed. Unreachable, since the picker only offers existing rows; a panic case gives "can't be read".
- Dialog thread spawn failure: dismissed. The answer is already in the channel and the next repaint takes it; a thread that cannot start is an OS-level failure.
- Coverage: the ink Open… is now clicked (`g29_stale_track_change`), and the picker's AccessKit value is checked in G.29. Dimmed-transport opacity and chip colours are left to the eye check (H.37).
- Test-plan rows: fixed (four cells).
- Spec drift: recorded in the Completion Notes (`song busy`, "can't be read", the D4 layout).
- Degenerate geometry: fixed. The picker's text width is floored, the popup scrolls past 320 pt, the empty-state stack never rises above the header, and the banner takes the clicks over its area (`Sense::CLICK`, not focusable).
- UTF-8 BOM: fixed (stripped); asserted in C.37.
- macOS "All files": owner decision at H.37 (2026-11-29): keep only the `.mid`/`.midi`/`.txt` filter on macOS; the deviation from AC 2 is recorded.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3), one mutation each, the named test failing, then restored (scratch script `red57.py`):

| Id | Mutation | Test red |
|---|---|---|
| E1 | example title "Twinkle Twinkle" → "Twinkle" | `c37_examples_fit` |
| E2 | melody row: fewest notes in range wins | `c37_midi_rows` |
| E3 | touching notes count as overlapping | `c37_polyphony` |
| E4 | reason "the file is too large" → "too large" | `c37_errors` |
| E5 | clock seconds not zero-padded | `c37_text_and_lines` |
| J1 | the job thread never wakes the UI | `c37_jobs_run_in_order_and_wake` |
| J2 | job queue 32 instead of 16 | `c37_jobs_queue_bound` |
| J3 | a missing file reported as unreadable | `c37_read_song_file` |
| K1 | Cmd/Ctrl+O left in the input | `g26_shortcuts`, `g26_frame_start_keys` |
| D1 | drop zone 460 pt wide | `g28_empty_state` |
| D2 | drop-title line height 22 | `g28_fixed_heights_fit` |
| D3 | banner 16 pt from the bottom | `g28_banner_geometry` |
| D4 | footer hint "Bundled" | `g28_copy` |
| T1 | track picker 36 pt high | `g3_song_tokens` |
| A1 | every chip loads the first example | `g29_example_chip` |
| A2 | Cmd+O ignored by the app | `g29_open_and_track` |
| A3 | the last dropped file loads | `g29_drop_and_banner` |
| A4 | no banner over the empty state | `g29_banner_over_empty_state` |
| A5 | hovering ignored | `g29_hover_look` |
| A6 | a failed load drops the song | `g29_drop_and_banner` |
| C1 | three chips | `g18_modal_on_mismatch` (changed test) |
| C2 | three chips | `g20_tab_order` (changed test) |
| C3 | three chips | `g25_focus_*` stayed green: the panel keeps Tab (focus lock), so surplus Tabs stay on it; C3b below |
| C3b | five chips (one more focusable button) | `g25_focus_lock`, `g25_focus_gain_and_loss` (changed tests) |
| C4 | the pill labelled "Open" | `g19_accesskit` (changed test) |
| R1 | a stale track change applied | `g29_stale_track_change` (after the review) |
| R2 | a track change takes the current generation | `g29_stale_track_change` |
| R3 | the BOM kept | `c37_text_and_lines` |
| R4 | sweep: touching notes overlap | `c37_polyphony` |
| R5 | sweep: an overlap with a later note missed | `c37_polyphony` |
| J1 | re-run after the wake test's fix | `c37_jobs_run_in_order_and_wake` |
| F1 | the `stop requested` line's text changed (`command=queuedx`): G.20 order-free assertions still catch it | `g20_esc_in_the_firmware_arrival_frame`, `g20_esc_with_dialog_open` (and two more G.20 tests) |
| F2 | `gamepad::hat` maps right to left: the H.36 dry run's step 7, now counted from before the step, still fails | `g25_h36_dry_run` |

Anti-flake (E4-A4): G.29 waits for the loader's result and its `song` line by polling frames (20 s bound, `yield_now`, no sleep), `max_steps` 10 000; the three runs in a row were green.

### Completion Notes List

- Deviation from D4: the loader is a generic job thread in `ocb-services` (`jobs::Jobs`, plus `read_song_file`) and the song work lives in `ocb_app::loader` (`Job`, `Request`, `Outcome`, `run`), because the song model (`ocb_app::song`) is in the app crate; `ocb-services` stays free of the app's types. The profile travels with each request.
- D2 detail (owner decision at H.37, 2026-11-29): the "All files" filter is added on Windows and Linux (portal) only; macOS's open panel shows the union of the filters with no format menu, where a `*` extension would match nothing. A MusicXML/ABC file still reaches the banner by a drop on macOS.
- `rfd` 0.18 `xdg-portal` loads `libdbus-1` at run time (zenity fallback): nothing to add to Linux CI; `cargo deny` green, no network crate (tokio appears only under the wasm target).
- The layout uses fixed whole-point line heights (G.28 checks every galley fits at ppp 1–2), as the gamepad panel does, so G.1's "painted rects do not depend on ppp" holds with the new texts.
- Existing tests updated for the six new focusable buttons before the gamepad panel: G.18, G.19, G.20, G.25 (`TABS_TO_PANEL` = 10), and the H.36 note in the test plan.
- The transport in the header is painted only and dimmed (Epic 6 makes it buttons); a song's title and note count fill the card until the Roll (Story 5.8).
- A file dialog is not opened, and a drop is not loaded, while a modal dialog is up; a second file dialog is not opened over the first. A full loader queue logs `song busy reason=queue_full` (no loader thread: `reason=no_loader`); an OS read error shows "the file can't be read" (`reason=read`), and the OS text stays out of the banner. Both are not in the ACs (review 2026-11-28).

### File List

- `app/Cargo.lock`, `app/gui/Cargo.toml` (rfd =0.18.0 `xdg-portal`, pollster =1.0.3)
- `app/examples/ode-to-joy.txt`, `greensleeves.txt`, `frere-jacques.txt`, `twinkle-twinkle.txt` (new)
- `app/services/src/jobs.rs` (new), `app/services/src/lib.rs`, `app/services/tests/jobs.rs` (new)
- `app/gui/src/song.rs` (new), `app/gui/src/loader.rs` (new), `app/gui/src/lib.rs`, `app/gui/src/app.rs`
- `app/gui/src/ui/song_panel.rs` (new), `app/gui/src/ui/note_view.rs` (new), `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/mod.rs`, `app/gui/src/ui/keyboard.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`, `app/gui/src/ui/paint.rs`
- `app/gui/tests/song_model.rs` (new), `song_ui.rs` (new), `song_app.rs` (new), `design_tokens.rs`, `keyboard.rs`, `bottom_bar.rs`, `firmware_app.rs`, `stop_app.rs`, `gamepad_keys_app.rs`
- `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`, `DESIGN.md`

## Change Log

- 2026-11-28: story created; owner decision: examples Ode to Joy, Greensleeves, Frère Jacques, Twinkle Twinkle.
- 2026-11-28: implemented (Tasks 1–7); manual check H.37 pending (Task 8).
- 2026-11-28: code review handled (4 medium and 9 low fixed or dismissed with reasons; the macOS All files filter goes to the owner).
- 2026-11-29: CI flake fixed: G.20 no longer assumes the app's `stop requested` line is written before the worker's (two threads, either order per the README; seen on ubuntu-24.04 for `640e056`); red proof F1.
- 2026-11-29: CI flake fixed: the H.36 dry run's step 7 took its count after the hat states it had sent, which could still be on their way (seen on macos-latest for `b9f2be2`); one count from before the step; red proof F2.
- 2026-11-29: H.37 PASS on macOS and in the Linux VM; owner decision: macOS keeps only the `.mid`/`.midi`/`.txt` filter. Status done.
