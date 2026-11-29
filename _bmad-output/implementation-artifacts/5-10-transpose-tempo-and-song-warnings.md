---
baseline_commit: 0c4bb23
---

# Story 5.10: Transpose, tempo and song warnings

Status: review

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
- **D2 Recompiles go through the loader.** A new `Job::Settings { song, settings }` uses the same thread and the same stale check as `Job::Track` (it carries `song_generation`, and a stale result is logged `stale=1` and dropped). Compiling a long MIDI file can take milliseconds, and keeping it off the UI thread keeps results in order with track changes. The UI applies the new settings to its own copy for display (the chip and the buttons) only when the result arrives. This avoids flicker between pending states, at the cost of one frame of lag.
- **D3 Tempo scaling.** Every note's `start_us` and `duration_us` becomes `round(t × 100 / pct)`, computed in `u128` and saturating. Every `TempoMark.at_us` scales the same way, and each mark's bpm becomes `round(bpm × pct / 100)`, at least 1. `Score::tempo_bpm` scales the same way. The BPM field's base is the unscaled `tempo_bpm`. The roll's beat grid then follows the scaled map automatically.
- **D4 Reset placement.** UX-DR17 lists Reset, but the mock has no Reset. It goes right after **+** as a stepper-button that reads "Reset" and is disabled at 100 %. The BPM group stays right-aligned. This is recorded as a draft in DESIGN.md.
- **D5 What "active" means.** Only Auto has an active state: it is on while the transpose is automatic. ±N apply once and never latch (DESIGN.md: "the active one is amber with glow"; the mock shows Auto on).
- **D6 The BPM field.** It is a single-line `TextEdit` holding digits only, with at most 3 characters. The draft text lives in `App` while the field has focus. Enter or losing focus commits it. Esc is STOP everywhere (Story 4.7) and is not used to cancel. An invalid draft reverts on commit. A commit that maps to the current % is not an edit and writes no line.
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
- [ ] Task 7: manual check with the owner (macOS), recorded as H.40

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
