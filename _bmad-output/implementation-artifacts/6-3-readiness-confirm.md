---
baseline_commit: 65cb2cc
---

# Story 6.3: Readiness confirm

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a short checklist before every Play,
so that I don't start a song when the ocarina isn't out or my hands are on the controller (FR-24).

Source:
- `epics.md` › Epic 6, Story 6.3 (FR-24; UX-DR42). Later stories own: the countdown after the confirm (6.4), STOP live, the locks and the gear disabled during Play (6.5), Resume through the confirm (6.6), the end card (6.7).
- Story 6.2 (merged, `6-2-play-from-cursor-and-full-play-gating.md`): `App::play(from, trigger)` is the single entry for both buttons and both shortcuts; its Deferred list: "The readiness confirm (6.3) and the countdown (6.4) slot in between the click/shortcut and `WorkerCommand::Play` (keep `App::play` the single entry so 6.3 can wrap it)".
- Story 4.3 (`ui::modal`: `Modals`, `ModalSpec`, `ModalBody::Checklist`, the arming rule, Esc contract), Story 4.6 (the firmware dialog through `Modals`), Story 5.12/5.13 (`ocb_services::settings`, the Settings modal).
- UX: `EXPERIENCE.md:82` (component), `:131` (microcopy), `:192` (behaviour: Play initial focus, Enter = Play, Esc = Cancel + STOP harmless when idle), `:241`, `:306–308` (Play sequence, confirm suppression), `:81`/`:199` (Settings: reset "Don't ask again", deferred to Epic 6); `DESIGN.md:490–513` (`modal-dialog` tokens), `:549–554` (`checkbox` tokens), `:744–749` (Modal dialog prose, Readiness confirm, Checkbox), `:751–753` (Settings modal); mock `mockups/key-dialogs.html` (`.mrow`, `.cbox`: checkbox left on the action row, 8 px gap, 13.5 px muted label, then Cancel ghost, Play primary focused).
- Architecture: `ARCHITECTURE-SPINE.md` AD-16 (UI ↔ worker by messages only), AD-17 (settings file apart from profiles).
- Retro rules in force: E4-A4 (anti-flake), E4-A5 (release/STOP logic in `App::logic`), E5-A2 (new-crate check), E5-A3 (red proof that cannot go red), E5-A4 (every async result carries the id of its request), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.46):** the owner checks the dialog on the Switch with OoT (look, Enter/Esc, Don't ask again, the Settings reset). Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **The dialog (UX-DR42).** An enabled Play action (Play from cursor, Play from start, Cmd/Ctrl+Enter, Cmd/Ctrl+Shift+Enter) that passes Story 6.2's guards (`stop`, `dialog`, `play_refusal`) opens the "Ready to play?" modal through the shared `Modals` host: title "Ready to play?", the checklist "The ocarina is out in free play." · "Don’t touch the controller until the song ends." · "Don’t dock the Switch." (the `ModalBody::Checklist` look of Story 4.3), a "Don’t ask again" checkbox left on the action row, Cancel (ghost) and Play (primary, initial focus) right-aligned. Nothing is sent to the worker while it is open.
2. **Answers.** Enter (Play focused) or a Play click → the confirmed Play runs through `App::play(from, trigger)` (it re-checks the guards: a reason that appeared meanwhile is refused with its line, nothing sent). Cancel → nothing played. Esc → Cancel; the Esc is also STOP (Story 4.7, read at frame start; harmless when idle). A held or repeating Enter/Esc from before the dialog opened never answers it (Story 4.3 arming).
3. **Don't ask again.** Ticking the checkbox and answering Play stores `skip_ready_confirm = true` in `settings.toml` (the Story 5.12 saver thread); Cancel or Esc never stores it, nor does a Play answer refused for a STOP of the same frame (review 2026-12-01). From then on (also after a restart) an enabled Play skips the dialog and plays at once. The checkbox starts unticked every time the dialog opens.
4. **Settings reset.** The Settings modal gains a row "Ready to play?" with a `button-small` "Reset “Don’t ask again”", enabled only while `skip_ready_confirm` is true; a click stores `false` and the next Play shows the dialog again. The row's explanation reads "Asked before every Play." or, while skipped, "Skipped: “Don’t ask again” is ticked."
5. **Checkbox (DESIGN Checkbox).** 14 pt `well` box, 1 pt `rim` border, `rounded.xs`, the amber check drawn as a two-segment stroke when ticked; the label in `text-muted` at 8 pt from the box; toggled by a click on the box or the label, or Enter while it has keyboard focus (Space never activates widgets, keyboard contract); focus ring on the box; AccessKit `Role::CheckBox` named "Don’t ask again" with its toggled state. Tab moves box → Cancel → Play inside the dialog; the primary keeps focus only when no control of the dialog has it.
6. **Ids (E5-A4).** Each confirm request has a sequence number; the dialog's egui id is derived from it and the app reads only the outcome of the pending request's id. Log kind `confirm`: `shown seq=<n> from=<cursor|start> trigger=<button|shortcut>`, `answered seq=<n> answer=<play|cancel|esc> dont_ask=<bool>`, `skipped from=<f> trigger=<t>`. The `play` lines of Story 6.1/6.2 are unchanged.
7. **E4-A5.** No new release or STOP logic: STOP stays on Esc's frame-start path; the playback state still moves only in `play_drain` (`logic`). The confirm is UI state answered by user input in `ui`.
8. **Tests:**
   - **C.48** (`app/services/tests/settings.rs`, temp dirs): `skip_ready_confirm` missing → false; true/false parse; a non-boolean ignored with its reason; `with_skip_ready_confirm` replaces the line or appends it, keeps the others; log fields `song_rail=<b> countdown_s=<n> preview_volume=<n> skip_ready_confirm=<b>`; the ignored-file rewrite writes all four keys.
   - **G.47** (`app/gui/tests/modal.rs` additions, the harness on `Modals`): the readiness dialog spec (title, three rows, checkbox label, Play primary / Cancel secondary, ids from the seq); the checkbox look (box rect 14 pt left on the action row, `well` fill, `rim` border, no check when unticked, the amber two-segment check when ticked, label `text-muted`), click toggles, Enter on the focused checkbox toggles and does not answer, AccessKit CheckBox node and toggled state, Tab order, the outcome carries the checked state (`take_outcome_checked`); the gallery's readiness sample is the real dialog.
   - **G.48** (`app/gui/tests/confirm_app.rs`, the app on a fake worker as G.44/G.46, settings in a temp dir): click Play from start → dialog, nothing sent, `confirm shown`; Enter → plays (controller `enqueued == wire()`), `confirm answered … answer=play dont_ask=false`; Cancel → nothing sent; Esc → nothing sent and a `stop requested source=esc dialog=open` line; Cmd+Enter → dialog with `trigger=shortcut` and the cursor's start; tick + Play → `skip_ready_confirm = true` in the file, next Play skipped (`confirm skipped`, plays at once); after reopening the app with that file → still skipped; tick + Cancel → not stored; Settings reset → file false, next Play shows the dialog; a guard that appears while open (STATUS `console_ready` 0) → Play answered → `play refused reason=blocked`, nothing sent.
   - Changed rows: G.44/G.46 rigs (`play_app.rs`) run with `skip_ready_confirm = true` in a temp settings file so their lines stay as they are (they test streaming, not the confirm); C.42/C.43 and G.40/G.42 log lines gain ` skip_ready_confirm=false`; G.41 (`settings_modal_ui.rs`) the new row; G.12 if the modal layout changes for dialogs without a checkbox (it must not); G.3 `checkbox` tokens row in `design_tokens.rs`.
   - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
9. **Manual (owner; H.46, Switch + OoT).** See Dev Notes › H.46.
10. **Docs:** `docs/test-plan.md` rows C.48, G.47, G.48, H.46 (result cell empty) and the changed rows' notes; `app/README.md` (the confirm, `skip_ready_confirm`, the `confirm` log lines, the Settings reset); `EXPERIENCE.md` Settings rows: the "Don't ask again" reset is no longer deferred.

## Dev Notes

### Decisions

- **D1 Where the confirm sits.** In `ui`, the Play request (click or shortcut, Story 6.2 D1/D2) keeps its checks in order: `stop` → `dialog` → then a new `App::request_play(from, trigger)`: `play_refusal` → `play refused …` (unchanged, same as today's first line of `App::play`); else `skip_ready_confirm` → `confirm skipped …` + `App::play(from, trigger)`; else open the confirm. `App::play` stays the one place that sends `WorkerCommand::Play` and re-checks the guards (6.4's countdown and 6.6's Resume slot in through `request_play`).
- **D2 Pending request.** `App.confirm: Option<PendingConfirm { seq: u64, from: PlayFrom, trigger: PlayTrigger }>`, `confirm_seq: u64`. The spec `play::readiness_dialog(seq)` (in a new `ui::confirm` module next to `ui::firmware`) has id `Id::unique(("readiness-confirm", seq))`; `ui::confirm::dialog_id(seq)` gives it back. After `Modals::show`, the app takes only `dialog_id(pending.seq)`'s outcome (`take_outcome_checked`). Play from cursor's start position is read when Play is answered (the cursor cannot move while the modal is open), i.e. in `App::play` as today.
- **D3 Answers.** (Review 2026-12-01: "Don't ask again" is stored only when the Play answer is not refused for a STOP of the same frame; `dont_ask` in the line is what is stored.) `Primary` → if checked: `settings_file.with_skip_ready_confirm(true)` + `save_settings()`; `confirm answered seq=<n> answer=play dont_ask=<b>`; then `self.play(from, trigger)` (re-checks the guards). Defensive: Primary with a STOP requested in the same frame → `play refused reason=stop`, nothing stored, `dont_ask=false`. `Secondary` → `answer=cancel`; `Dismissed` → `answer=esc` (STOP was requested at frame start, `stop requested source=esc dialog=open`). The checked state is ignored for Cancel and Esc.
- **D4 Modal checkbox (`ui::modal`).** `ModalSpec.checkbox: Option<String>` + `with_checkbox(label)`; `Open.checked: bool` (false on open); drawn left on the action row (the buttons stay right-aligned as today; a dialog without a checkbox draws exactly as before, G.12). `Modals` keeps `(Id, ModalOutcome, bool)`; `take_outcome(id)` unchanged (drops the bool); new `take_outcome_checked(id) -> Option<(ModalOutcome, bool)>`. The primary's focus rule counts the checkbox as "inside". Checkbox id: `spec.id.with("checkbox")`.
- **D5 Checkbox widget (`widgets::checkbox`).** `fn checkbox(ui, rect, id, label, checked: bool) -> Response` (`Sense::click()` over box + gap + label; `response.clicked()` toggles in the caller). Look from `theme::components::checkbox { BOX = 14, BORDER_WIDTH = 1, RADIUS = rounded::XS, GAP = 8, CHECK = AMBER, FILL = WELL, BORDER = RIM, LABEL = TEXT_MUTED, CHECK_WIDTH = 1.5 }`; label style: the closest existing small/body style at ~13.5 px (`theme::SMALL` if 13 px; record which); check path two segments, e.g. (0.22, 0.52) → (0.42, 0.72) → (0.78, 0.30) of the box. Hover/pressed: the shared state layer on the box. Focus ring on the box (`paint::paint_focus_ring`). AccessKit: `Role::CheckBox`, label, `toggled` (egui `WidgetInfo::selected(WidgetType::Checkbox, enabled, checked, label)`).
- **D6 Settings key (`ocb_services::settings`).** `SKIP_READY_CONFIRM = "skip_ready_confirm"`, bool, default false; `UiSettings.skip_ready_confirm`; `with_skip_ready_confirm`; `with_value` writes all four keys for an ignored file; `check_known`/`parse` bool rule ("skip_ready_confirm must be true or false"); `log_fields` appends ` skip_ready_confirm=<b>` (update every test that matches the `loaded`/`saved` line).
- **D7 Settings modal row (`ui::settings_modal`).** After Preview volume (`sm::ROW_GAP`), a row: label "Ready to play?" (`theme::BODY`), explanation "Asked before every Play." / "Skipped: “Don’t ask again” is ticked.", right-aligned `button-small` "Reset “Don’t ask again”" (`reset_confirm_id()`), vertically centred, enabled iff skipped. `SettingsView.skip_ready_confirm: bool`; `SettingsOutput.reset_confirm: bool`; the app: `with_skip_ready_confirm(false)` + save. Strings as `pub const` (`READY_ROW`, `READY_ASKED`, `READY_SKIPPED`, `RESET_CONFIRM`).
- **D8 Copy (in `play.rs` `COPY` for the banned-words check where `play.rs` holds it; dialog strings in `ui::confirm`).** Title "Ready to play?"; rows "The ocarina is out in free play.", "Don’t touch the controller until the song ends.", "Don’t dock the Switch." (U+2019, as the gallery sample and the mock); "Don’t ask again"; "Play"; "Cancel". The gallery's `readiness_dialog()` becomes the real `ui::confirm::readiness_dialog(0)`.
- **D9 Edge cases.** A firmware dialog requested while the confirm is open queues behind it (FIFO, Story 4.3). A Play shortcut while the confirm is open is refused `dialog` (6.2). The dialog does not close by itself when a guard turns blocking while it is open; the Play answer re-checks and logs `play refused reason=<r>`, and the bottom bar then shows the tooltip (accepted: the owner sees the disabled buttons after the dialog).

### Where things go

- `app/services/src/settings.rs`: D6.
- `app/gui/src/ui/modal.rs`: D4; `app/gui/src/ui/widgets.rs`: D5; `app/gui/src/ui/theme.rs`: `components::checkbox`.
- `app/gui/src/ui/confirm.rs` (new, registered in `ui/mod.rs`): spec, ids, copy (D2, D8); `gallery.rs` uses it.
- `app/gui/src/app.rs`: `request_play`, `PendingConfirm`, outcome handling after `Modals::show`, settings output (D1–D3, D7).
- `app/gui/src/ui/settings_modal.rs`: D7.
- Tests: `services/tests/settings.rs` (C.48 + C.42/C.43 lines), `gui/tests/modal.rs` (G.47), `gui/tests/confirm_app.rs` (G.48, new), `play_app.rs` (rig with skip), `settings_app.rs`/`song_rail_app.rs` (log lines), `settings_modal_ui.rs` (G.41 row), `design_tokens.rs` (G.3 checkbox), `gallery.rs` if it checks the sample.

### Existing code to reuse (read before writing)

- `ui/modal.rs` whole file (`contents`, `checklist`, focus rule), `ui/firmware.rs` (spec + id pattern), `gallery.rs:43–57`.
- `app.rs`: `ui()` Play block (~`:2445–2475`), the `Modals::show` + `take_outcome(firmware::dialog_id())` block (~`:2555–2580`), `play`, `play_refusal`, `settings_output`, `save_settings`, `settings_store`.
- `services/src/settings.rs`: `with_value`, `check_known`, `parse`, `log_fields`.
- `widgets.rs`: `button_sense`, `ButtonState`, `text_button_enabled`, `TextButtonLook::button_small`; `paint::paint_focus_ring`, `paint::stroke`.
- Tests: `play_app.rs` rig/pump/shortcut/esc helpers; `settings_app.rs` (store in a temp dir, Settings opened by the gear); `modal.rs` (G.12 harness on `Modals`).

### What must keep working

- Story 6.1/6.2 end to end (G.44, G.46) with the confirm skipped; Esc = STOP always (G.20, G.26); the firmware dialog (G.18, Story 4.6) and the gallery samples; the Settings modal (G.41, G.42), settings file round trips (C.42, C.43, G.40).
- G.12: dialogs without a checkbox draw exactly as before.
- `ocb-core` untouched.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 dialog | G.47 spec + look; G.48 shown on click and shortcut, nothing sent; H.46 eye check |
| 2 answers | G.48 Enter/Play, Cancel, Esc (+ STOP line), guard re-check; G.47 arming unchanged (G.12) |
| 3 don't ask again | C.48 key; G.48 tick+Play stored, skipped, survives restart, tick+Cancel not stored; H.46 |
| 4 Settings reset | G.41 row; G.48 reset → dialog again; H.46 |
| 5 checkbox | G.47 look, toggle, Enter, AccessKit, Tab; G.3 tokens; H.46 |
| 6 ids | G.48 `shown`/`answered` seq lines; G.47 ids from seq |
| 7 E4-A5 | G.44 source assertion unchanged (only `play_drain` calls `observe`) |

### H.46 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru`, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT with the ocarina out in free play; start with `skip_ready_confirm` absent or false in `~/Library/Application Support/<config dir>/settings.toml` (the Settings reset does it). Steps and log lines: see the H.46 row in `docs/test-plan.md` (written by the dev agent: dialog look vs `mockups/key-dialogs.html`, Esc cancels with a STOP line, Enter plays, tick + Play skips the next time, Settings reset brings it back).

### Anti-flake (E4-A4)

- App tests: bounded polls on log lines and snapshot fields (Story 6.1's `pump`), assertions on sets of lines, keyboard events as fresh press/release pairs (the modal's arming needs every answer key up once after opening: step a frame after opening before Enter).
- Settings file checks: wait for the `settings saved …` line before reading the file.

### E4-A5

No new release or STOP logic: STOP is Esc's frame-start path (unchanged); playback moves only in `play_drain`. The G.44 source assertion must still hold.

### E5-A2 (new dependencies)

No new crate expected: `egui`, std and the workspace crates. Expected `Cargo.lock` diff: none. **Actual (dev, 2026-12-01):** no new crate, so no crates.io dependency page to check; `git diff -- app/Cargo.lock` is empty (0 new entries).

### Previous story intelligence (6.2)

- Keep one Play entry and refusals as a pure table; the guards are re-checked when acting.
- Disabled looks fade every colour to 45 %: compare against faded colours.
- `cargo fmt` reflows code: take red-proof patterns from formatted source.
- G.44/G.46 rigs: one at a time (static lock), `pump` with `catch_up`; Windows CRLF-safe source checks.
- Deprecated `ui.id()`: use `ui.scope_id()`.
- A `settings_app.rs` race (G.42) was fixed by waiting for the log line; do the same for every log read after an action.

### Git intelligence (last commits)

`65cb2cc` merged 6.2 (PR #74); `8235e73` G.42 CI fix (wait for the stop line); `39c4f11` G.44/G.46 CI fix (`catch_up`). No dependency change in Epic 6 so far.

### Latest tech information

No library change: egui/eframe/kittest stay at the pinned versions (`app/gui/Cargo.toml`). egui's `WidgetInfo::selected(WidgetType::Checkbox, …)` sets the AccessKit toggled state; `Modal` keeps focus inside the top modal layer. Toolchain 1.100.0 (`app/rust-toolchain.toml`).

### Deferred, not in this story

The countdown after the confirm (6.4), Resume through the confirm (6.6), the gear disabled during Play (6.5).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (untouched), `ocb-services` (settings only), `ocb-app` (`gui/`), `ocb-sim` (test-only). Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.3; FR-24; UX-DR42]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:81–82, 131, 192, 199, 241, 306–308]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:490–513, 549–554, 744–753; mockups/key-dialogs.html]
- [Source: _bmad-output/implementation-artifacts/6-2-play-from-cursor-and-full-play-gating.md (D1, D2, Deferred)]
- [Source: app/gui/src/ui/modal.rs, firmware.rs, gallery.rs, settings_modal.rs, widgets.rs, theme.rs; app/gui/src/app.rs; app/services/src/settings.rs]

## Tasks / Subtasks

- [x] Task 1: Settings key (AC 3, 4): `skip_ready_confirm` in `ocb_services::settings`; C.48 and the C.42/C.43/G.40/G.42 line updates
- [x] Task 2: Modal checkbox (AC 1, 5): theme tokens, `widgets::checkbox`, `ModalSpec::with_checkbox`, `take_outcome_checked`, focus rule; `ui::confirm` spec and ids; gallery; G.47, G.3
- [x] Task 3: App flow (AC 1–3, 6, 7): `request_play`, `PendingConfirm`, outcomes, `confirm` lines; G.44/G.46 rigs skip; G.48
- [x] Task 4: Settings reset row (AC 4): `settings_modal` row, app output; G.41, G.48 reset case
- [x] Task 5: Docs (test-plan C.48/G.47/G.48/H.46 and notes, README, EXPERIENCE), red proofs with `tools/red-proof.sh`, all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5), story coordinator resumed 2026-12-01 from the WIP of 2026-11-30 (Task 1 half done: the key, `with_skip_ready_confirm`, the C.42/C.43/G.40/G.42 line updates).

### Debug Log References

- Resume 2026-12-01: the WIP compiled; `c43_rewrite_of_an_ignored_file_uses_the_session` failed (its last assertion still expected three keys after a rewrite that had written the fourth), fixed with the fourth line; stale "all three keys" comments updated.
- `free play` is in `leds::BANNED_WORDS`; the first checklist row is the UX copy (`EXPERIENCE.md:131`) and an instruction to the owner, so G.47 exempts exactly that row (as the gamepad caption, Story 4.8 D13).
- Tab order: with the action row laid out right to left (primary registered first) Tab went box → Cancel → box and never reached Play (egui's wrap from the last-registered widget plus the primary's focus rule). The row is now laid out left to right after a leading space (same rects, G.12 geometry unchanged), registering checkbox → Cancel → Play; Tab cycles box → Cancel → Play → box (G.47, M3).
- `confirm answered … dont_ask=<b>`: `true` only with Play (what is stored); a ticked box with Cancel or Esc logs `false` (D3: the checked state is ignored for Cancel and Esc).
- D3 STOP-frame guard (`confirm_answer(stop_frame)`): a Play answer in a frame that also requested STOP logs `play refused reason=stop`. A G.48 case pressing Enter and Esc in one harness step did not reach it: the harness delivered the Esc STOP after the Play was sent (`stop requested … dialog=none`, then `play idle … reason=stopped`), so the play is stopped at once anyway. The guard is kept as defensive code and has no red proof (E5-A3: not observable in the kittest rig; alternative: code review of the branch, and the play is stopped by the STOP in every observed order).
- `g12_esc_backdrop_tab` (changed: accepts the checkbox as inside the dialog): the change only widens the accepted set, so no production mutation turns it red that the original Story 4.3 proof did not; the run before the edit failed on exactly that (`focus left the dialog: ["Don’t ask again"]`), which is the "-old" evidence (E5-A3).
- Red proofs with `tools/red-proof.sh`, spec `spec63.sh` split in chunks (each run under the Bash time limit): 38 of 38 as expected, `.rs` checksums matched every run. A2, A3, A4, A5, A8, A10 go red at the 90 s bounded wait of `pump` (an `assert!` on the elapsed time), the intended failure of a line that never comes.

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| S1 | settings.rs `check_known`: `SONG_RAIL \| SKIP_READY_CONFIRM if` → `SONG_RAIL if` | c48_non_boolean_is_ignored | RED (assertion), as expected |
| S2 | `parse`: the `skip_ready_confirm` value not read | c48_skip_ready_confirm_loads | RED (assertion), as expected |
| S3 | `with_value`: the fourth key dropped | c48_writer, c48_log_fields_and_ignored_rewrite, c42_rewrite_keeps_other_lines, c42_rewrite_of_an_ignored_file_loads, c43_writers, c43_rewrite_of_an_ignored_file_uses_the_session | RED (assertion), as expected |
| S4 | `log_fields`: `!self.skip_ready_confirm` | c42_missing_file_is_the_defaults, c42_reads_song_rail, c42_log_lines, c43_countdown_and_volume_load, c43_round_trip_and_log_lines, c48_log_fields_and_ignored_rewrite, c48_skip_ready_confirm_loads | RED (assertion), as expected |
| S5 | `with_skip_ready_confirm`: always `true` | c48_writer | RED (assertion), as expected |
| S6 | as S4 | g42_gear_countdown_and_fresh_app, g42_volume_while_playing | RED (assertion), as expected |
| S7 | as S4 | g40_chevrons_collapse_expand_and_save, g40_fresh_app_and_bad_file | RED (assertion), as expected |
| S8 | as S3 | g40_fresh_app_and_bad_file | RED (assertion), as expected |
| W1 | checkbox box fill `cb::FILL` → `cb::BORDER_COLOR` | g47_checkbox_look | RED (assertion), as expected |
| W2 | label gap + 4 pt | g47_checkbox_look | RED (assertion), as expected |
| W3 | check never drawn | g47_click_toggles | RED (assertion), as expected |
| W4 | `WidgetInfo::labeled` (no toggled state) | g47_click_toggles | RED (assertion), as expected |
| W5 | focus ring around the whole rect, not the box | g3_every_focusable_node_shows_its_ring | RED (assertion), as expected |
| M1 | `Modals`: a toggle never flips `checked` | g47_click_toggles, g47_enter_tab_and_outcome_checked | RED (assertion), as expected |
| M2 | the primary's focus rule ignores the checkbox | g47_enter_tab_and_outcome_checked | RED (assertion), as expected |
| M3 | secondary registered after the primary (Tab order) | g47_enter_tab_and_outcome_checked | RED (assertion), as expected |
| M4 | outcome stored with `false` | g47_enter_tab_and_outcome_checked | RED (assertion), as expected |
| M5 | `Open::new` starts ticked | g47_click_toggles | RED (assertion), as expected |
| C1 | `readiness_dialog` without the checkbox | g47_readiness_spec_and_ids | RED (assertion), as expected |
| C2 | `dialog_id` ignores the seq | g47_readiness_spec_and_ids | RED (assertion), as expected |
| C3 | `shown_line` format | ui::confirm::tests::lines (lib) | RED (assertion), as expected |
| C4 | gallery sample without the checkbox | g3_every_focusable_node_shows_its_ring | RED (assertion), as expected |
| T1 | `checkbox::BOX` 15 | g3_checkbox_tokens | RED (assertion), as expected |
| R1 | reset button always enabled | g41_ready_row | RED (assertion), as expected |
| R2 | explanation always "Asked before every Play." | g41_ready_row | RED (assertion), as expected |
| R3 | reset button 10 pt left of the edge | g41_ready_row | RED (assertion), as expected |
| A1 | `request_play`: skip always | g48_click_enter_cancel_esc | RED (assertion), as expected |
| A2 | `request_play`: never skip | g48_dont_ask_again_and_reset | RED (assertion), as expected |
| A3 | `request_play`: never skip (G.44 rig with the skip file) | g44_play_from_start_streams_the_song | RED (assertion), as expected |
| A4 | `confirm_answer`: never store | g48_dont_ask_again_and_reset | RED (assertion), as expected |
| A5 | `dont_ask = checked` (also for Cancel/Esc) | g48_tick_and_cancel_is_not_stored | RED (assertion), as expected |
| A6 | Cancel plays (only Esc returns) | g48_click_enter_cancel_esc | RED (assertion), as expected |
| A7 | `confirm_seq` never advances (seq 0) | g48_click_enter_cancel_esc, g48_shortcut_opens_the_dialog | RED (assertion), as expected |
| A8 | Settings reset ignored | g48_dont_ask_again_and_reset | RED (assertion), as expected |
| A9 | `SettingsView.skip_ready_confirm` always false | g48_dont_ask_again_and_reset | RED (assertion), as expected |
| A10 | `App::play` guard re-check removed | g48_guard_while_open_refuses_the_answer | RED (assertion), as expected |
| A11 | the Play block calls `play` (no confirm) | g48_click_enter_cancel_esc, g48_shortcut_opens_the_dialog | RED (assertion), as expected |
| K1 | keyboard: `SpaceConsume` rule removed | g48_space_never_toggles | RED (assertion), as expected |

### Review 1 (2026-12-01, gds-code-review in a fresh subagent; no blocker)

Fixed:
- R1 (should-fix): a firmware dialog queued behind the confirm opened one frame late and unlogged until then. Now, in the first pass, when `Modals::show` closed a dialog and the firmware dialog is next, `firmware_shows` logs it and requests the discard and `Modals::show` draws it once (its sizing pass), so it is drawn and logged in that frame (as after Settings). `g18_queued_behind_another_dialog` now asserts the title in the closing frame (V1).
- R2 (should-fix, **D3 changed**): a Play answer refused for a STOP of the same frame no longer stores "Don't ask again"; `dont_ask` (logged and stored) is true only for a Play answer that is not refused for STOP. Not observable in the kittest rig (see the STOP-frame note above; E5-A3).
- R3: the confirm requests a discard when it opens, so it is drawn in the frame of the click (G.48 asserts it, V2).
- R4: a toggle counts only once the dialog is armed (as the comment says); unobservable (the box cannot be focused before arming), no proof (E5-A3).
- R5: a `debug_assert!` that the checkbox leaves room for the buttons.
- R7, R8: gallery comment on seq 0, typo. R9: the Settings row's label height follows its wrapped lines.
- R10: G.47 asserts Play's right edge at the content edge (V3); the lib test `confirm::tests::spec_and_ids` has a proof (V4). G.46 tests share the changed `play_app.rs` rig that A3 proves (A3 is one test because each red run waits the 90 s bound).

Not changed: R6 (the Listen preview keeps playing behind the dialog and stops when Play is answered, as `App::play` does; the `play requested … from_us=` line records the actual start, so D2's "cursor fixed" note is only approximate while a user preview stop is in flight; accepted).

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| V1 | firmware dialog not drawn after the closing dialog | g18_queued_behind_another_dialog | RED (assertion), as expected |
| V2 | no discard when the confirm opens | g48_click_enter_cancel_esc | RED (assertion), as expected |
| V3 | leading space 8 pt short | g47_checkbox_look | RED (assertion), as expected |
| V4 | `readiness_dialog` without the checkbox | ui::confirm::tests::spec_and_ids (lib) | RED (assertion), as expected |

### Review 2 (2026-12-01, fresh subagent on the fixes; no blocker)

- Comments corrected: the second `Modals::show` in the closing frame does read the frame's input again; why it cannot answer the new firmware dialog is now written next to it (and the accepted edge: an Esc pressed and released inside one frame after a mouse close, as on the direct firmware path).
- AC 3 gains the clause for the STOP-frame case and D3 is reworded (**AC 3 changed**).
- New `g18_queued_behind_a_dialog_closed_by_esc`: the dialog ahead closed with Esc, the firmware dialog is drawn, `dialog shown` once, no `closed` line. Red proof V5 stayed GREEN twice (mutations: the same-frame draw block off; the closing dialog not consuming Esc): in the kittest rig the Esc is still down during that frame, so the arming rule alone keeps the firmware dialog open, and that frame is drawn either way. Declared (E5-A3): kept as a regression guard for the Esc path; the same-frame draw itself is proven by V1 (mouse close).
- `confirm_app.rs` uses `common::shapes_flat` (V2 rerun: RED).
- R9 (Settings row label height from its wrapped lines): no proof; "Ready to play?" never wraps at the modal's fixed width, so the change is unobservable (E5-A3). R5 is a `debug_assert!`, no test.
- Not changed: the redundant `armed` checks in `show_dialog` (harmless), the other Settings rows' fixed label height.

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| V2 (rerun) | no discard when the confirm opens | g48_click_enter_cancel_esc | RED (assertion), as expected |
| V5 | same-frame draw block off / Esc not consumed | g18_queued_behind_a_dialog_closed_by_esc | GREEN (declared above) |

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- AC 1–8, 10 implemented and tested (C.48, G.47, G.48, G.41 row, G.3 tokens; G.44/G.46 rigs skip the confirm); AC 9 (H.46) is manual: PASS on the Switch with OoT, macOS, 2026-12-02, all 16 steps (owner; result in `docs/test-plan.md`).
- No new crate; `Cargo.lock` unchanged. fmt, clippy (`-D warnings`) and the whole workspace test suite green on macOS.

### File List

- app/services/src/settings.rs, app/services/tests/settings.rs
- app/gui/src/app.rs, app/gui/src/ui/confirm.rs (new), app/gui/src/ui/mod.rs, app/gui/src/ui/modal.rs, app/gui/src/ui/widgets.rs, app/gui/src/ui/paint.rs, app/gui/src/ui/theme.rs, app/gui/src/ui/settings_modal.rs, app/gui/src/ui/gallery.rs
- app/gui/tests/confirm_app.rs (new), app/gui/tests/firmware_app.rs, app/gui/tests/modal.rs, app/gui/tests/design_tokens.rs, app/gui/tests/gallery.rs, app/gui/tests/settings_modal_ui.rs, app/gui/tests/play_app.rs, app/gui/tests/settings_app.rs, app/gui/tests/song_rail_app.rs
- docs/test-plan.md, app/README.md, _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md
- _bmad-output/implementation-artifacts/sprint-status.yaml, this story file

## Change Log

- 2026-11-30: Story 6.3 created (ready-for-dev).
- 2026-12-01: implemented (dev), red proofs 38/38; two reviews, fixes and proofs V1–V5; AC 3 and D3 amended; status review.
- 2026-12-02: H.46 PASS (owner, all 16 steps); status done.
