---
baseline_commit: ba0d21b
---

# Story 5.7: Open a song in the GUI

Status: review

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
- [ ] Task 8: manual check with the owner (macOS, then the Linux VM), recorded as H.37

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

Anti-flake (E4-A4): G.29 waits for the loader's result and its `song` line by polling frames (20 s bound, `yield_now`, no sleep), `max_steps` 10 000; the three runs in a row were green.

### Completion Notes List

- Deviation from D4: the loader is a generic job thread in `ocb-services` (`jobs::Jobs`, plus `read_song_file`) and the song work lives in `ocb_app::loader` (`Job`, `Request`, `Outcome`, `run`), because the song model (`ocb_app::song`) is in the app crate; `ocb-services` stays free of the app's types. The profile travels with each request.
- D2 detail: the "All files" filter is added on Windows and Linux (portal) only; macOS's open panel shows the union of the filters with no format menu, where a `*` extension would match nothing. A MusicXML/ABC file still reaches the banner by a drop on macOS.
- `rfd` 0.18 `xdg-portal` loads `libdbus-1` at run time (zenity fallback): nothing to add to Linux CI; `cargo deny` green, no network crate (tokio appears only under the wasm target).
- The layout uses fixed whole-point line heights (G.28 checks every galley fits at ppp 1–2), as the gamepad panel does, so G.1's "painted rects do not depend on ppp" holds with the new texts.
- Existing tests updated for the six new focusable buttons before the gamepad panel: G.18, G.19, G.20, G.25 (`TABS_TO_PANEL` = 10), and the H.36 note in the test plan.
- The transport in the header is painted only and dimmed (Epic 6 makes it buttons); a song's title and note count fill the card until the Roll (Story 5.8).
- A file dialog is not opened while a modal dialog is up or while another file dialog is open; a full loader queue logs `song busy reason=queue_full`.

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
