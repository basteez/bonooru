---
baseline_commit: 0c4bb23
---

# Story 5.10: Transpose, tempo and song warnings

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to change transpose and tempo and see the effect at once,
so that I can make a song fit and stay playable.

Source:
- `epics.md` › Story 5.10 (UX-DR16, UX-DR17, UX-DR18).
- `DESIGN.md:710` (song panel), with the tokens `stepper-button`, `stepper-button-active` (glow 10), `chip-auto`, `fit-warning`, `value-lg`, `value-md`, `small` and `label`.
- `EXPERIENCE.md:147, 168, 170, 229–233, 346, 366`.
- Mock: `mockups/key-dialogs.html`, left column. The markup is `.lbl .stepper .val .auto .steps .fit .tempo .sbtn .bpm`, the CSS is at lines 60–80, and the warning row's `.warn` is in `mockups/directions-oot-2026-11-20.html`.

**This story has a manual part:** an eye check on the Mac and use of the controls. Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **Transpose stepper (UX-DR16).** It sits under the Track picker (or under the file row for a text score), following the mock's layout.
   - **Label:** "TRANSPOSE", `label` style (11.5 pt / 700, uppercase, 0.06 em, `text-muted`), with 12 pt above and 4 pt below.
   - **Value row:** the large value in `value-lg` (24 pt / 700, `text`): "−5 st", "0 st" or "+3 st". The minus is a real minus, U+2212.
     - Next to it, 8 pt away on the baseline, is the **`auto` chip** (`chip-auto`: `amber-wash` fill, `amber` text, 11.5 pt / 700, padding 1/7, `rounded.lg`).
     - The chip shows whenever the shift in use equals the automatic shift. That is true with Auto on, and also when a manual shift happens to land on it.
   - **Button row**, 6 pt under the value row: −12 · −1 · +1 · +12 · Auto. The buttons share the width equally, sit 4 pt apart and are 28 pt high.
     - Look: `stepper-button`, which is `well` fill, 1 pt `rule-strong` border, `rounded.md`, label 13 pt / 600 in `text`.
     - **Auto** is active while the transpose is automatic, drawn as `stepper-button-active` (amber fill, ink text, amber glow 10). The ±N buttons are momentary and never stay active.
     - The shift runs from −24 to +24 (`pipeline::SHIFT_MAX`). Its starting point is the shift in use. A button that would leave the range is disabled at 45 %.
   - **Fit summary**, 8 pt under the buttons, in `small` (12.5 pt): "N in range · N folded · N dropped", with the counts in bold.
     - When the compile re-pressed long notes, the summary adds " · N long notes re-pressed" (the distinct count of `report.repressed`).
   - **Every change recompiles the song** through the loader thread (D2). The song panel, the Roll (with its ghosts, zones and groups from Story 5.9) and the header duration all update when the result arrives.
2. **Tempo control (UX-DR17).**
   - **Label:** "TEMPO", in the same style as TRANSPOSE.
   - **Row, left to right:**
     - **−**, a 28×28 `stepper-button`;
     - the value in `value-md` (17 pt / 700, centred, at least 48 pt wide): "100 %";
     - **+**;
     - **Reset**, a `stepper-button` with the text "Reset", disabled at 100 % (D4);
     - then, right-aligned, "BPM" (12.5 pt, `text-muted`) followed by the **BPM field**: 44 pt wide, `well` fill, 1 pt `rim` border, `rounded.sm`, 14 pt / 700, padding 3/6.
   - **The buttons:** −/+ move the tempo by 5 %, kept within 50–150 %, and a button that would leave the range is disabled. Reset returns to 100 %.
   - **The BPM field:**
     - It shows `round(base × % / 100)`, where the base is the score's first tempo (`Score::tempo_bpm` before any scaling).
     - Typing a number and pressing Enter, or moving the focus away, sets `% = round(bpm × 100 / base)` clamped to 50–150. An empty or invalid entry goes back to the current value.
     - Editing it scales the **whole** tempo map (D3).
   - **Every change recompiles** (D2).
   - **Too-short state:** when the compile reports too-short notes (`report.too_short` not empty), two things happen:
     - the value turns `status-error`;
     - a line "N notes too short" (`small`, `status-error`) appears under the row.

     Play gating will read this in Epic 6 through `Song::too_short_count()`.
3. **Official-song warning (UX-DR18).** When the song holds official-song sequences, a row sits under the fit summary, 6 pt below it.
   - **Look:** `fit-warning`, which is `ember-wash` fill, a 3 pt `ember` left border and `ember-text` at 12.5 pt / 600, with padding 5/8.
   - **Text:** "N official-song sequence: could end free play", or "N official-song sequences: …".
   - **Count:** N is the number of groups the Roll draws (`RollSong.groups.len()`, Story 5.9's merged count), so the panel and the Roll always agree.
   - **Effect:** none on Play. It stays enabled; the row is a warning only.
4. **Edit commands (Epic 9 undo).**
   - **The commands:** each control change becomes one `song::SongEdit` value:
     - `Transpose { from: Option<i8>, to: Option<i8> }`, where `None` means Auto;
     - `Tempo { from: u16, to: u16 }`.
   - **Applying:** it goes through `App::apply_edit(edit)`, which is the only path that changes the settings. Epic 9 can then record and invert edits (`SongEdit::inverse`) without touching this code.
   - **One edit per change:** one button click is one edit. A BPM entry is one edit when it is committed.
   - **Log line** for each applied edit: `song edit transpose from=<auto|±n> to=<auto|±n>` or `song edit tempo from=<n> to=<n>`. When the recompiled result arrives the app writes `song settings transpose=<auto|±n> shift=<n> tempo=<n> in_range=<n> folded=<n> dropped=<n> too_short=<n>`.
5. **Settings across songs.**
   - A new song (Opened) starts with Auto and 100 %.
   - A MIDI track change keeps the transpose (a manual shift stays manual) and the tempo, and recompiles the new row with them.
   - A settings result for a song that was replaced in the meantime is dropped as stale, the same way as Story 5.7's track change (`song settings … stale=1`).
6. **Nothing changes when nothing is loaded.** With no song the panel shows only Story 5.7's content, so G.25's `TABS_TO_PANEL = 10` holds.
   - With a song, the new buttons and the BPM field are focusable in reading order, after the Track picker.
   - Typing in the BPM field must not trigger gamepad keys or global shortcuts: the keyboard module already treats a focused text edit as `text_edit` (Space is not consumed). G.26 and G.25 must stay green.
7. **Tests:**
   - **C.40** (pure, in `ocb_app::song`):
     - tempo scaling of notes and of the tempo map (integer, rounded);
     - the BPM ↔ % conversion and its clamps;
     - the value and fit-summary texts (U+2212, re-pressed only when present, singular and plural);
     - `SongEdit::inverse`;
     - `Song::with_settings`, which gives the same result as building with the manual shift;
     - a track change that keeps the settings.
   - **G.33** (harness, `song_panel` with a song):
     - the layout against the mock (label gaps, the 24 pt value, the auto chip, five equal buttons 4 pt apart and 28 pt high);
     - Auto active and the others not;
     - the disabled buttons at ±24 and at 50/150 %;
     - the summary text with bold counts;
     - the warning row (fill, left border, text);
     - the too-short state;
     - AccessKit: Buttons named "−12", "−1", "+1", "+12", "Auto", "Decrease tempo", "Increase tempo", "Reset tempo", and a TextInput "BPM";
     - fixed line heights at ppp 1–2.
   - **G.34** (in the app with the real loader; wait for log lines):
     - each button applies one edit and recompiles, with its `song edit` and `song settings` lines;
     - the Roll's summary changes with the transpose;
     - the BPM entry scales the tempo;
     - a stale settings result is dropped;
     - a new song resets; a track change keeps the settings;
     - too-short appears when the tempo is fast enough;
     - typing in the BPM field sends no pad press.
   - Each new or changed test has a red proof (E4-A3). The anti-flake rules apply (E4-A4): wait for the result's log line, bounded, with no sleep.
8. **Manual (owner; H.40).** On the macOS release build:
   - load an example, use the transpose buttons (watch the Roll and the summary), use Auto, and change the tempo with ± / Reset / the BPM field;
   - load a song that turns too short at 150 % and see the red state;
   - load the H.39 test score and see the official-song warning row;
   - do an eye check against the mock.

   No Linux step: nothing OS-specific changes.
9. **Docs:**
   - `docs/test-plan.md`: C.40, G.33, G.34, H.40;
   - `EXPERIENCE.md`: D2–D6 where they change what you see (Reset placement, settings kept on a track change, the BPM entry rules);
   - `DESIGN.md`: one draft line for the Reset button and the too-short line;
   - `app/README.md`: the `song` and `song_panel` lines and the new log lines.

## Dev Notes

### Decisions

- **D1 Where the work happens.** `Song` gains `settings: Settings { transpose: Option<i8>, tempo_pct: u16 }` (default `None`, 100) and `Song::with_settings(&self, settings, profile) -> Song`. That function rebuilds from the stored unscaled `score`: it scales the times (D3), runs mono, then fit with `manual = settings.transpose`, then compile. `with_track` keeps the song's settings. The pure parts (scaling, texts, BPM math, edits) live in `ocb_app::song` and are covered by C.40. Nothing new goes into `ocb-core`: the scaling is plain integer math on `Score`. If a helper is cleaner in core, it must keep the purity gate (C.4).
- **D2 Recompiles go through the loader.** A new `Job::Settings { song, settings }` uses the same thread and the same stale check as `Job::Track` (it carries `song_generation`, and a stale result is logged `stale=1` and dropped). Compiling a long MIDI file can take milliseconds, and keeping it off the UI thread keeps results in order with track changes. **Amended in review (2026-11-29):** the controls (value, chip, buttons, %, BPM) show the settings asked for (`App.target_settings`) at once, so quick clicks build on each other. The results (fit summary, too-short state, Roll) come from the last compile and follow when it arrives, a few ms later. A Settings job is built on the MIDI row last asked for (`App.target_track`).
- **D3 Tempo scaling.** Every note's `start_us` and `duration_us` becomes `round(t × 100 / pct)`, computed in `u128` and saturating. Every `TempoMark.at_us` scales the same way, and each mark's bpm becomes `round(bpm × pct / 100)`, at least 1. `Score::tempo_bpm` scales the same way. The BPM field's base is the unscaled `tempo_bpm`. The roll's beat grid then follows the scaled map automatically.
- **D4 Reset placement.** UX-DR17 lists Reset, but the mock has no Reset. It goes right after **+** as a stepper-button that reads "Reset" and is disabled at 100 %. The BPM group stays right-aligned. This is recorded as a draft in DESIGN.md.
- **D5 What "active" means.** Only Auto has an active state: it is on while the transpose is automatic. ±N apply once and never latch (DESIGN.md: "the active one is amber with glow"; the mock shows Auto on).
- **D6 The BPM field.** It is a single-line `TextEdit` holding digits only, with at most 4 characters (3 before the review). The draft text lives in `App` while the field has focus. Enter or losing focus commits it, once, and only when it differs from the BPM shown (review). Esc is STOP everywhere (Story 4.7) and is not used to cancel; it does not commit. An empty, 0 or invalid draft reverts on commit. A commit that maps to the current % is not an edit and writes no line.
- **D7 The re-pressed count** is `report.repressed` deduplicated (a note can be re-pressed more than once). The too-short count is `report.too_short.len()`.

### Where things go

- **`app/gui/src/song.rs`:**
  - `Settings` and `Song.settings`;
  - `with_settings`; `with_track` keeps the settings;
  - `scale_score(&Score, pct) -> Score`;
  - `bpm_for(base, pct)` and `pct_for(base, bpm)`;
  - `transpose_text(shift)` ("−5 st") and `fit_summary(&Fit, &CompileReport) -> Vec<(String, bool)>` (the pieces, with bold flags) plus its plain text;
  - `warning_text(n)`;
  - `SongEdit` with `inverse`;
  - `too_short_count`;
  - the `settings_line` / `edit_line` log helpers.
- **`app/gui/src/loader.rs`:** `Job::Settings` and `Outcome::Settings { song, generation }`.
- **`app/gui/src/app.rs`:**
  - `apply_edit(edit)` (public, the Epic 9 seam);
  - the BPM draft;
  - the drain for `Outcome::Settings` (stale check, the `song settings` line, `RollSong` rebuilt);
  - an Opened result resets the settings (a new song starts at Auto and 100 %).
- **`app/gui/src/ui/song_panel.rs`:** the TRANSPOSE and TEMPO blocks, the summary and the warning. `SongPanelView` gains `songs: usize` (from `RollSong.groups.len()`) and `bpm_draft`. `SongPanelOutput` gains `edit: Option<SongEdit>` and `bpm_draft: Option<String>`.
- **`app/gui/src/ui/theme.rs`:** components `stepper_button` (height 28, gap 4, rows gap 6), `stepper_button_active`, `chip_auto` (padding 1/7), `fit_warning` (border 3, padding 5/8) and `bpm_field` (width 44, padding 3/6). New TypeStyles `STEP_LABEL` 13/600 and `BPM_VALUE` 14/700. G.3 checks the DESIGN.md-backed fields.
- **`app/gui/src/ui/widgets.rs`:** reuse `TextButtonLook` and `text_button` where they fit. A `stepper_button(ui, rect, label, a11y_name, active, enabled)` helper, with the state tints and the focus ring, is cleaner than five ad-hoc buttons.
- **Tests:**
  - `app/gui/tests/song_model.rs` (C.40 cases);
  - `app/gui/tests/song_panel_ui.rs` (G.33, new);
  - `app/gui/tests/song_edit_app.rs` (G.34, new).

### Existing code to reuse (read before writing)

- `pipeline::fit` already takes `FitInput.manual` (clamped to ±24) and always computes `auto_shift`. `Fit.manual` says whether the shift is the user's.
- `CompileReport.{too_short, repressed}`.
- 5.7's `loader.rs` `Job::Track` / `Outcome::Track` and the `song_generation` stale check (review 2026-11-28); `App::choose_track`; `song_drain`.
- 5.8/5.9's `RollSong::new` (it must be rebuilt on every settings result); `RollSong.groups`.
- `song_panel.rs` layout pattern: fixed line heights in `mod heights`, `text_node_colored`, `scope_builder` for widgets.
- `ui::keyboard`: the `text_edit` context, so a focused BPM field keeps Space and letters away from the gamepad and shortcuts.
- `paint::paint_glow` for the active Auto glow (`theme::glow::STEPPER_ACTIVE` = 10).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 transpose | G.33 rects and styles vs the mock; G.34 a click → `song edit` + `song settings` lines, the value, chip and summary update; C.40 texts |
| 2 tempo | G.33 rects, the disabled states, the BPM field node; G.34 ± / Reset / BPM entry → `tempo=` in the line and scaled durations; C.40 scaling and BPM math; too-short state in G.33 (built song) and G.34 (fast tempo) |
| 3 warning | G.33 row look and text with C.39's score; C.40 plural |
| 4 edits | C.40 `inverse`; G.34 one edit line per click or commit |
| 5 settings across songs | G.34 new song resets, track change keeps, stale dropped |
| 6 focus | G.25 / G.26 / G.20 green; G.34 typing in BPM sends no `pad press` |
| 8 manual | H.40 |

### Anti-flake (E4-A4)

G.34 drives the real loader. Every assertion waits for the result's `song settings` line with a bounded poll (20 s) and never sleeps. Set a high kittest `max_steps`. Take time references before the action.

### E4-A5

No release or STOP logic is involved. The BPM field must not swallow Esc, so STOP still works from it: G.20-style check in G.34.

### E4-A6

No new dependency.

### Previous story intelligence (5.7–5.9)

- The kittest UI harness has an 8 pt margin; use the `Drawn` pattern.
- `cargo fmt` reflows code, so copy red-proof patterns from the formatted source.
- New Buttons change G.18/G.19 lists only when they exist without a song. These controls exist only with a song, but check the lists anyway.
- AccessKit names are plain words. Name the ± tempo buttons "Decrease tempo" and "Increase tempo", not "−" and "+". The transpose labels "−12" and "−1" use U+2212, which is not one of `symbols::has_glyph`'s symbols (verify).
- 5.9 drew groups per merged hit, and the warning count uses the same `groups.len()`.

### Deferred, not in this story

- Undo/redo itself (Epic 9; this story only provides the `SongEdit` seam).
- Persistence of the settings per song (Epic 10).
- Play gating on too-short notes (Epic 6).
- The song rail (5.12).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure), `ocb-services`, `ocb-app` (egui 0.37, kittest).
- Clippy denies unwrap/expect/panic/indexing in library code.
- G.13 scan: no `.send(`, `.recv()`, `.join()` in `app/gui/src`.
- Tests never call `App::new(`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.10; UX-DR16, UX-DR17, UX-DR18]
- [Source: DESIGN.md:114–122, 239–257, 636, 710; EXPERIENCE.md:147, 168, 170, 229–233]
- [Source: mockups/key-dialogs.html (left column); mockups/directions-oot-2026-11-20.html (`.warn`, `.tagauto`)]
- [Source: app/core/src/pipeline/fit.rs (FitInput, SHIFT_MAX), timing.rs (CompileReport); app/gui/src/song.rs, loader.rs, app.rs, ui/song_panel.rs]

## Tasks / Subtasks

- [x] Task 1: C.40 pure model: settings, scaling, BPM math, texts, edits, `with_settings` (red first)
- [x] Task 2: loader `Job::Settings`, `App::apply_edit`, the drain, resets and the keep-on-track rule, log lines
- [x] Task 3: theme components, styles, G.3; the stepper-button widget
- [x] Task 4: song panel TRANSPOSE, TEMPO (with the BPM field), summary, warning, too-short (G.33)
- [x] Task 5: G.34 in the app (edits, stale, resets, BPM, focus and STOP)
- [x] Task 6: docs (test plan C.40/G.33/G.34/H.40, EXPERIENCE, DESIGN draft line, README), red proofs, green, push, CI
- [x] Task 7: manual check with the owner (macOS), recorded as H.40

### Review Findings (2026-11-29)

Review of `0c4bb23..f8427b9` (PR #65) with `gds-code-review`, run without the owner. Three layers ran in parallel: Blind Hunter, Edge Case Hunter and Acceptance Auditor. Their lists overlap a lot. After removing duplicates there are 17 patch items, 2 decisions and 8 dismissals. Where the workflow would have asked a question, the reviewer chose the answer:
- proceed with the full diff (not chunked);
- resolve the two decision items as written below;
- leave the patch items as action items;
- leave the story status at `review`, and leave `sprint-status.yaml` and `deferred-work.md` untouched (there are no defer items).

**Checks that passed:**
- **Tokens and copy:** the theme values, the U+2212 minus, the Reset placement, the BPM clamps and revert, and the AccessKit names (U+2212 passes `symbols::has_glyph`).
- **Song lifecycle:** the stale line, the reset on Opened, C.40, the test-plan rows; Task 7 done (H.40 passed).
- **Library code rules:** no `unwrap`/`expect`/`panic`/indexing, fixed line heights, no raw filled paths, no blocking calls in `app/gui/src`.
- **Test rules:** the tests are bounded, and none calls `App::new(`.
- **E4-A5:** Esc stays STOP from the field. Typing cannot press pad keys, because pad keys need the gamepad panel's focus.

**Dismissed (8):**
- **A panicking Settings job shows the "can't be read" banner, and the target keeps the failed value.** A Track job behaves the same since 5.7. The job recompiles a song that already compiled, with settings inside their ranges, so only a bug can reach this, and no test can provoke it.
- **The controls have no height limit.** At the minimum window (1024×680) the song panel is 548 pt high. The tallest content is about 494 pt, counting a MIDI picker, a three-line summary, a two-line warning, and both red lines with the footer hint.
- **The BPM draft is dropped on a frame where the panel is not drawn.** The field cannot keep the focus without the panel, so the draft reverts. That is the documented rule for an entry that is not committed.
- **`with_settings` copies only title, rows, track and import.** Every other `Song` field is rebuilt from `base` by `build_with`.
- **Chip padding, baseline, the 12 pt and 6 pt gaps, and the too-short line's position are not asserted.** H.40 step 1 checks them by eye against the mock. G.33 covers the label gaps, the value, the buttons and the summary.
- **No Tab-order test with a song.** The code draws the picker and then the controls in reading order. G.25 and G.26 stay green.
- **G.34 does not check the chip and value after Auto.** G.34 checks the song's settings and shift, and G.33 checks the chip.
- **Leading zeros are rewritten while typing** ("07" shows "7"). The field shows a number, and its value is the same.

- [x] [Review][Patch] **high**: an edit made during a track change brings back the old row [app/gui/src/app.rs:450-466, loader.rs]
  - **Problem:** `apply_edit` clones the loaded song (the old row) into `Job::Settings`, and `with_settings` keeps `song.track`. Both jobs carry `song_generation`, so the Track result lands and the Settings result then replaces it with the old row. `g34_track_keeps_settings` waits before `choose_track`, so no test catches it. This breaks AC 5 and D2.
  - **Suggested fix:** keep `target_track` beside `target_settings` and build the Settings job from it.
- [x] [Review][Patch] **medium**: focusing the BPM field and leaving it changes the tempo [song_panel.rs]
  - **Problem:** the bpm ↔ % round trip is not exact. Base 90 at 55 % shows 50, and the commit gives 56 %. Base 30 at 105 % shows 32 → 107 %. Tabbing through the field triggers it.
  - **Suggested fix:** commit only when the draft differs from the value shown.
- [x] [Review][Patch] **medium**: the commit can run twice [song_panel.rs]
  - **Problem:** egui's `lost_focus()` is true on two frames in a row (`memory/mod.rs:872`). On the second frame the commit can overwrite a stepper click.
  - **Suggested fix:** commit once.
- [x] [Review][Patch] **medium**: Esc in the field is STOP and also commits the draft [song_panel.rs]
  - **Problem:** egui clears the focus on Esc (`memory/mod.rs:598`), so the half-typed draft is committed.
  - **Suggested fix:** no commit when Esc was pressed in the frame. The Esc test should type a digit first.
- [x] [Review][Patch] **medium**: a full loader queue makes the panel and the song diverge [app.rs:450-466]
  - **Problem:** `target_settings` is updated and the edit is logged before the submit. A dropped job then leaves the panel and the song apart for good, and the same edit again is a no-op.
  - **Suggested fix:** update and log only when the submit succeeds.
- [x] [Review][Patch] **medium**: the edit logged is the raw request [app.rs:452-455]
  - **Problem:** the logged edit keeps the caller's `from` and the unclamped `to`.
  - **Suggested fix:** log and record the normalised edit: `from` = the current target, `to` = the value after the clamp.
- [x] [Review][Patch] **medium**: a tempo change keeps the cursor at the same µs [app.rs:492-498]
  - **Problem:** the cursor and `roll_view.start_us` are only clamped, so after the change they point at a different spot in the music.
  - **Suggested fix:** rescale both by old % / new %, then clamp.
- [x] [Review][Patch] **medium**: notes past the 2^31 µs limit are never shown [song_panel.rs, song.rs]
  - **Problem:** slowing a song longer than about 17.9 min to 50 % passes `T_US_LIMIT`. The compile puts the tail in `report.beyond_limit`, and the GUI never shows it.
  - **Suggested fix:** a dedicated line, and `beyond=` in the settings line.
- [x] [Review][Patch] **medium**: tests promised by AC 7 and the AC → measurement table are missing [song_edit_app.rs, song_panel_ui.rs]
  - **Missing:**
    - G.34 never checks that the Roll's summary changes with the transpose;
    - G.33 does not check that the counts are bold;
    - −12, −1, +12 and − are never clicked in the app;
    - the pad-press check only sends `Event::Text`, while pad keys come from Key events.
  - **Edge Case Hunter's missing tests:** track then settings; focus and leave with a base under 100 BPM; Esc with a typed draft; a full queue; the cursor rescale.
- [x] [Review][Patch] **low**: the five transpose buttons are not equal [song_panel.rs:320-339]
  - **Problem:** the width is floored and Auto takes the remainder, so Auto can be up to about 4 pt wider. The test checks only `i < 4`. AC 1 asks for equal buttons.
- [x] [Review][Patch] **low**: a BPM over 999 is cut to three digits [song_panel.rs]
  - **Problem:** `from_text` takes 3 digits and `char_limit(3)`. Base 700 at 150 % shows 1050; leaving the field applies 105, which is 50 %.
- [x] [Review][Patch] **low**: a typed 0 is taken as 50 % [song_panel.rs]
  - **Suggested fix:** treat 0 as invalid, so it reverts.
- [x] [Review][Patch] **low**: a BPM commit overwrites a stepper click in the same frame [song_panel.rs]
  - **Problem:** there is one `out.edit` slot, and the field is drawn after the steppers.
- [x] [Review][Patch] **low**: the focus is lost on a stepper that becomes disabled [widgets.rs]
  - **Problem:** +1 pressed from the keyboard at +23 disables itself.
- [x] [Review][Patch] **low**: the fit summary's node covers one line though the text can wrap [song_panel.rs]
  - **Problem:** it wraps per piece, so a count can be separated from its noun.
- [x] [Review][Patch] **low**: start and duration are scaled separately [song.rs]
  - **Problem:** notes that touch can end up 1 µs apart or overlapping.
- [x] [Review][Patch] **low**: housekeeping [app/README.md:11; song_edit_app.rs]
  - **Problem:** the README lines for `ui::song_panel` and `loader` were not updated (AC 9), and G.34's temp files stay on disk.
- [x] [Review][Decision → reviewer: amend D2] **medium**: the panel mixes the settings asked for with the previous compile's results [app.rs:1225, song_panel.rs:293-296]
  - **Problem:** the value, chip, Auto, limits, % and BPM show the target, while the summary, too-short state and Roll come from the last compile. D2 says the UI applies the settings when the result arrives.
  - **Decision:** keep the code and amend D2. The controls react at once, which matters when several clicks come in quick succession, and the results follow a few ms later. The Completion Notes already called it deliberate.
- [x] [Review][Decision → reviewer: keep] **low**: "1 note too short" (singular) is not in the spec or the DESIGN draft
  - **Decision:** keep it. C.40 already tests singular and plural for every text, and the new "1 note past the time limit" follows the same rule.

#### Resolution (2026-11-29)

**Fixed:**

| Finding | Fix | Red proof |
|---|---|---|
| Edit during a track change | `App.target_track` holds the row last asked for. A track change sets it only when its job was queued. `Job::Settings` carries it, and on another row the loader rebuilds with `with_track` and the new settings. | R1, R2 |
| BPM focus and leave | `song_panel::bpm_commit`: a commit happens only when the entry differs from the BPM shown. | R8, R8b |
| Commit twice | A commit needs a draft from the frame before. The app clears the draft once the field has lost the focus. | R9 |
| Esc commits | No commit on a frame with a fresh Esc (`keyboard::fresh_esc`, G.26: key input stays in `ui::keyboard`). | R10, R10b |
| Full queue | `submit` returns whether the job was queued. `apply_edit` logs and moves the target only then, so there is nothing to roll back. | R3 |
| Raw edit logged | `SongEdit::normalize(current)` returns the edit as applied (or none), and `apply_edit` logs that one. | R4, R4b |
| Cursor on a tempo change | `song::rescale_us` moves the cursor and the Roll's start by old % / new % before the clamp. | R6 |
| Notes past the limit | `beyond=` ends the `song settings` line. A `status-error` line "N notes past the time limit" sits under the too-short line. | R7, R7b |
| Missing tests | Added: G.34 clicks +12, −12, −1 and −, and the Canvas name changes; G.33 compares the counts' variation coordinates (`wght` 700) with the words' (400); the pad letters are sent as Key events with physical keys; G.34 covers track then settings, focus and leave at 55 % of 90 BPM, Esc with a typed draft, 200 edits in one frame, and 50 % doubling the cursor. | R14, R18, plus the rows above |
| Unequal buttons | The width is not floored. All five are equal, and G.33 checks all five. | R13 |
| Three digits | `BPM_DIGITS = 4` (draft and `char_limit`). | R12 |
| Typed 0 | Invalid, so it reverts. | R11 |
| Commit over a click | A stepper click in the same frame wins: the commit fills `out.edit` only when it is empty. | — (one frame; read in the code) |
| Focus on a disabled stepper | While a disabled stepper holds the focus, it stays focusable (`Sense::focusable_noninteractive`). The focus and its ring stay until the focus moves. | R17 |
| Summary wrap | The summary wraps before a count, so a count and its noun move together. The node is as high as every line. | R15, R16 |
| Touching notes | Each note's end is scaled, and the duration is end − start. | R5 |
| Housekeeping | README lines for `song`, `loader` and `ui::song_panel`. G.34's temp files sit in a directory per test, removed on drop. | — |

**Decisions kept as the reviewer chose:**
- **D2 amended:** the controls show the setting asked for at once. The results (summary, too-short state, Roll) follow when the compile arrives. EXPERIENCE.md says the same.
- **Singular copy** kept.

**Notes:**
- **Focus on a disabled stepper:** the Edge Case Hunter expected the focus to stay invisible on the button. In the app, egui actually drops it, because the widget is no longer focusable (the dead-man's switch in `Focus::end_pass`). Either way the fix keeps the focus where the user left it.
- **The pad-letter check:** it now sends real Key events with physical keys. Without a link, though, the gamepad gate is off, so G.34 alone cannot see a pad press. The guard that matters is still G.25's rule that pad keys need the gamepad panel's focus, which this story does not change.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation was applied alone and the named test was run; all were red (`rc=101`), and the source was then restored (`red510.py` in the session scratchpad). A1 first stayed green, because the panel itself never sends a second Auto. G.34 now calls `apply_edit` directly for no-op edits, and the rerun was red. Esc in the field (`g34_esc_in_the_field_is_stop`) checks unchanged STOP behaviour and has no mutation of its own.

| # | Mutation | Red test |
|---|----------|----------|
| S1 | tempo map unscaled | `c40_scale_score` |
| S2 | durations unscaled | `c40_scale_score` |
| S3 | % unclamped | `c40_bpm_math` |
| S4 | ASCII minus | `c40_texts` |
| S5 | re-presses not distinct | `c40_texts` |
| S6 | inverse is the identity | `c40_edits` |
| S7 | tempo unclamped | `c40_edits` |
| S8 | manual shift ignored | `c40_with_settings` |
| S9 | a track change resets the settings | `c40_track_keeps_settings` |
| S9b | the same | `g34_track_keeps_settings` |
| P1 | Auto never active | `g33_layout_and_nodes` |
| P2 | step gap 5 | `g33_layout_and_nodes` |
| P3 | no limits | `g33_limits_and_chip` |
| P4 | chip always shown | `g33_limits_and_chip` |
| P5 | warning border 4 | `g33_warning_row` |
| P6 | too-short value not red | `g33_too_short` |
| P7 | value line height 30 | `g33_fixed_heights_fit` |
| P8 | Reset always enabled | `g33_layout_and_nodes` |
| T1 | chip radius `md` | `g3_song_control_tokens` |
| A1 | no-op edits logged (rerun after the test was strengthened) | `g34_transpose_buttons` |
| A2 | stale result applied | `g34_stale_and_reset_on_new_song` |
| A3 | target settings kept on a new song | `g34_stale_and_reset_on_new_song` |
| A5 | BPM commit off by 10 | `g34_bpm_entry` |
| A6 | tempo step 10 | `g34_tempo_and_reset` |
| F19 | no wash (G.32 scoped to the Roll) | `g32_group` |

Green: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` 685 passed on two runs, `cargo deny check` ok.

Review fixes: each mutation was applied alone and the named test run; all were red (`rc=101`), and the source was then restored (`red511.py` in the session scratchpad). In the first pass R7 and R14 stayed green. C.40 then got a score past the limit, and G.33 compared variation coordinates, because the weight is not part of `FontId`. The reruns were red.

| # | Mutation | Red test |
|---|----------|----------|
| R1 | the loader ignores the target row | `g34_track_then_settings` |
| R2 | the Settings job is built on the loaded row | `g34_track_then_settings` |
| R3 | target and log before the submit | `g34_full_queue_drops_the_edit` |
| R4 | `normalize` keeps the caller's `from` | `c40_normalize` |
| R4b | the raw edit is logged | `g34_tempo_and_reset` |
| R5 | the duration is scaled on its own | `c40_scale_keeps_touching_notes` |
| R6 | the cursor is not rescaled | `g34_tempo_rescales_the_cursor` |
| R7 | no `beyond=` (rerun after the test was strengthened) | `c40_beyond` |
| R7b | no past-the-limit line | `g33_beyond_line` |
| R8 | a commit of the BPM shown | `c40_bpm_commit` |
| R8b | the same, in the app | `g34_focus_and_leave_changes_nothing` |
| R9 | a commit on both lost-focus frames | `c40_bpm_commit` |
| R10 | Esc commits | `c40_bpm_commit` |
| R10b | the same, in the app | `g34_esc_drops_the_draft` |
| R11 | 0 accepted | `c40_bpm_commit` |
| R12 | three digits | `c40_bpm_commit` |
| R13 | Auto 3 pt wider | `g33_layout_and_nodes` |
| R14 | counts not bold (rerun after the test was strengthened) | `g33_layout_and_nodes` |
| R15 | wrap per piece | `g33_summary_wraps_by_count` |
| R16 | the summary node one line high | `g33_summary_wraps_by_count` |
| R17 | a disabled stepper drops the focus | `g34_disabled_stepper_keeps_its_ring` |
| R18 | the Roll is not rebuilt on a settings result | `g34_every_stepper_and_the_roll` |

After the review fixes: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` 699 passed, `cargo deny check` ok.

H.40 (2026-11-29, owner, macOS 27.2.1): the tempo row overlapped "Reset" with the "BPM" caption on the 260 pt panel (the row needs about 266 pt, the panel's inner width is 232 pt). Fix in `fd48a24`: the BPM caption and field move to their own row 6 pt under the tempo row, from the left edge, when they do not fit after Reset. Red proof: G.33 `g33_layout_and_nodes` with the new no-overlap assertions against the old `song_panel.rs` failed with "caption over Reset"; green after the fix. 699 passed, clippy clean.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `song.rs`: `Settings`, `Song.base` (the unscaled score), `Song.settings`, `with_settings`, `build_with`; `with_track` keeps the settings. Also the tempo scaling (`scale_score`, `bpm_for`, `pct_for`), the texts (`transpose_text`, `fit_summary` + `plain`, `warning_text`, `too_short_text`), `SongEdit` (inverse, apply, line), `too_short_count`, `bpm` and `settings_line`.
- `loader.rs`: `Job::Settings` / `Outcome::Settings`, with the Track job's `song_generation` stale check.
- `App`: `apply_edit` (the Epic 9 seam, the only path for settings) and `target_settings`, which the panel shows and which a track change uses. `bpm_draft` holds the field's text while it is edited. An Opened result resets both; a Settings result rebuilds `RollSong` and clamps the cursor.
- `song_panel.rs`: the TRANSPOSE value, auto chip and five buttons; the fit summary with bold counts, wrapping at a piece; the warning row (count = `RollSong.groups.len()`); TEMPO with −/value/+/Reset and the BPM `TextEdit` (`BpmDraft`, digits only, committed on lost focus, the node named "BPM"); the too-short line. `widgets::stepper_button` draws a disabled button at 45 %, with no click and no focus; the active one is amber with its glow.
- G.32's group test now counts only ember-wash rects inside the Roll, because the panel's warning row uses the same fill.
- Too-short probe for G.34: 6 notes at 70 ms are fine at 100 % and too short at 150 %; 60 ms is already too short at 100 % (the release gap).

### File List

- `app/gui/src/song.rs`, `app/gui/src/loader.rs`, `app/gui/src/app.rs`, `app/gui/src/ui/song_panel.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`
- `app/gui/tests/song_model.rs` (C.40), `song_panel_ui.rs` (new, G.33), `song_edit_app.rs` (new, G.34), `design_tokens.rs`, `roll_fit_ui.rs`
- `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`, `DESIGN.md`
- `_bmad-output/implementation-artifacts/5-10-transpose-tempo-and-song-warnings.md`, `sprint-status.yaml`

## Change Log

- 2026-11-29: story created.
- 2026-11-29: implemented (Tasks 1–6); manual check H.40 pending (Task 7).
- 2026-11-29: code review handled (1 high and 8 medium fixed, the low items fixed or dismissed with reasons, D2 amended).
- 2026-11-29: H.40 passed on macOS after moving the BPM group to its own row (it overlapped Reset); story done.
