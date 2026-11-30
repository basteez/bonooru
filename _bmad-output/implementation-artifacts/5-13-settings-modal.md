---
baseline_commit: d450d565e39f4efa0e6f3d5136774a4a94872dd8
---

# Story 5.13: Settings modal

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a Settings dialog for countdown, volume and the mapping-profile timing fields,
so that I can tune the app without editing files by hand.

Source:
- `epics.md:1287–1306` › Story 5.13 (UX-DR58). Last story of Epic 5.
- `EXPERIENCE.md:27` (Settings modal is spine-only, no mock), `:52` (gear in the status strip), `:81` (the Settings row: gear, disabled during Play; contents), `:89` (modal stack depth one; Esc or × closes it), `:183` (preview volume "fixed at 80 % until the Settings modal (Story 5.13)"), `:192` (countdown 3·2·1 by default, Settings 0–5 s, separate from `start_lead`), `:197` (the Settings modal row: Advanced collapsed, the refusal inline), `:238` (mapping profile unmigratable: inline message, defaults in use, "Open profile file"), `:265` (Esc: STOP always, also closes the Settings modal), `:452` (timing fields editable in the GUI).
- `DESIGN.md:490–502` (`modal-dialog` tokens), `:579–586` (`collapsible-header`, `settings-field`), `:252–255` (`button-small`), `:697` (status strip: "the gear arrives with Epic 5 (Settings)"), `:744` (modal dialog prose), `:751` (**Settings modal** prose: plain rows, label left, control right; Advanced under a `collapsible-header`; each field label body-strong, one-line muted explanation, stepper/number field with its unit on the right; "Reset to defaults" and "Open profile file" as `button-small`).
- Architecture: AD-17 (`ARCHITECTURE-SPINE.md:287–296`: only the core `profile` module loads, validates and migrates; user copies in the OS config dir override the bundled default with the same name and game version; a user copy that cannot be migrated is refused with a message; app settings live in a separate file), AD-15 (timing rule), the config-dir adapter (`:28`, `:393`).
- Code already in place:
  - `ocb_services::settings` (Story 5.12): `SettingsFile`, `with_song_rail`, `parse` ("Other keys: kept for Story 5.13", `services/src/settings.rs:265`), `Store`, `Saver`, the `settings` log lines.
  - `ocb_core::profile::USER_REFUSED_MESSAGE` ("Story 5.13 shows it", `core/src/profile.rs:21`) and `Resolved::refusal_message()` (`:744`), unused in the gui today.
  - `preview::PREVIEW_VOLUME = 0.8` ("until Story 5.13 adds the setting", `gui/src/preview.rs:6–7`), passed per `Play` (`app.rs:796`).
  - `status_strip.rs:6–8`: the gear is not drawn "until it works" (Story 4.5 D9).

**This story has a manual part:** an eye check of the modal and a use of each control on the Mac, with the profile file opened in the system app. Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **The gear (UX-DR58).** The status strip's right end gets a **gear** icon button (24×24 pt, painted `Symbol::Gear`, `text-muted`, `amber` on hover/pressed/focus, the dark state tint, focus ring on dark), `status-strip.padding-x` (16 pt) from the right edge, vertically centred.
   - AccessKit: Button "Settings"; tooltip "Settings" on hover and on focus (`widgets::icon_button` already does both).
   - Clicking it (click, Enter with focus, AccessKit click) opens the Settings modal. It is always enabled in this story; "disabled during Play" arrives with Play (Epic 6; D8).
   - Tab order: the gear is the last stop of the status region (after the three LEDs), so the order stays status → song → note view → gamepad → bottom bar. Update the Tab counts that cross the status region on purpose (G.25 `TABS_TO_PANEL` and the comments that depend on it) and say so.
2. **The modal (`modal-dialog`).** Opening shows one modal (stack depth one, D3), centred, `modal-dialog.width` 460 pt, `panel-raised` fill, 1 pt `rim` border, `rounded.lg`, padding 20/26, the `scrim` backdrop. Title "Settings" in `dialog-title` over the flourish (reuse `ui::modal`'s title + flourish drawing). A **× close** button (24×24, painted `Symbol::Close`, `text-muted`, amber on hover/focus, AccessKit "Close") at the top-right inner corner.
   - Rows, label left (`body`) and control right:
     - **Countdown** — a stepper (`stepper_button` −/+, 28×28) around the value "3 s"; 0–5 s, step 1, default 3; − disabled at 0, + at 5. Explanation under the label (muted `small`): "Before a song starts on the Switch." The value is stored only; Epic 6 reads it (`UiSettings::countdown_s`).
     - **Preview volume** — a stepper around "80 %"; 0–100 %, step 10, default 80; − disabled at 0, + at 100. Explanation: "The Listen preview on this PC."
   - Then the **Advanced** `collapsible-header` (uppercase "ADVANCED" in `label`/`text-muted`, amber chevron ▸ collapsed / ▾ expanded; a focusable Button "Advanced" with AccessKit `expanded` state if available, else the toggled state). It starts **collapsed** every time the modal opens.
   - The modal's height follows its content; when the content is taller than the window minus 2 × 24 pt, the body scrolls (vertical `ScrollArea`) and the title and × stay put.
3. **Settings are saved (D1).** Each change writes `<config dir>/settings.toml` through the Story 5.12 `Saver` (newest file wins, retries, bounded exit), keeping the other lines:
   - keys `countdown_s = <0..=5>` and `preview_volume = <0..=100>` (integers); a missing key means the default; a value out of range or of the wrong type makes the line unparseable (the Story 5.12 rules: the file is ignored, lines kept, the bad one commented out on the next rewrite).
   - Log lines: `settings loaded song_rail=<b> countdown_s=<n> preview_volume=<n>` and `settings saved …` with the same three fields (the existing lines gain the fields; update the 5.12 tests that match the old lines on purpose).
   - **Amended in review (2026-11-30, owner decision R2):** when the file was ignored at load (a line could not be parsed) and is rewritten on the first change, the rewrite writes the app's session values for all three keys (`song_rail`, `countdown_s`, `preview_volume`), replacing the file's values (a key line replaced in place, a missing key appended); unparseable lines stay commented out as before. File and session agree, and the `settings saved` line matches the file. A replaced key line keeps its trailing `# comment` (R19).
4. **Volume applies live (D4).** A volume change applies to the next preview **and** to one already playing: the audio thread gets a `Command::SetVolume(f32)` (`AudioHandle::try_set_volume`), applied to the current player at once and kept for the next `Play`. `PREVIEW_VOLUME` goes; the app passes `preview_volume / 100`. At 0 % the preview still runs (silent), the playhead moves.
5. **Advanced: the profile timing fields (D2, D5).** Expanded, Advanced shows the five `[timing]` fields of the profile in use, each a `settings-field`: the label (`body-strong`), one line of explanation (muted `small`), and on the right a stepper with the value and its unit:

   | Label | Field | Unit / step | Explanation |
   |---|---|---|---|
   | Min press | `min_press_frames` | frames, 1 | "Shortest press the game hears (N ms)." |
   | Min gap, same button | `min_gap_same_button_frames` | frames, 1 | "Release before pressing the same button again (N ms)." |
   | Modifier lead | `modifier_lead_frames` | frames, 1 | "D-pad or stick set this early before the note (N ms)." |
   | Max sustain | `max_sustain_ms` | ms, 100 | "Longer notes are pressed again." |
   | Start lead | `start_lead_ms` | ms, 50 | "Wait before the first note after START." |

   (N ms = the frames at the profile's `frame_rate`, one decimal, e.g. "50.0 ms".) Each stepper's − / + is disabled when the next value would be refused by `profile::parse` (bounds and cross-checks, D5), so the UI can never write an invalid profile.
   - **Edits go to the user copy through the core `profile` module (D2):** the core builds the new text with `profile::with_timing(text, field, value) -> Result<String, ProfileError>` (a line edit of the `[timing]` key, comments kept, the result re-parsed and validated); the services adapter writes it atomically to the user copy on a background job; the app adopts the new `Profile` only after the write succeeded and recompiles the loaded song with it (the timeline depends on the timing values). Log lines: `profile saved file="<f>" field=<key> value=<n>` / `profile error reason="<text>"`.
   - **Which file:** the user copy in use (`Source::User { file }`), else a new `<config dir>/profiles/<bundled file name>` (`oot-switch2-1.1.1.toml`) created from the bundled text with the edit applied. A file of that name that exists but was *not* the one in use (refused, or another identity) is never overwritten: the edit is refused with the inline error "A profile file with this name exists but is not in use." (D2).
   - **Reset to defaults** (`button-small`): writes the bundled timing values into the user copy (the five lines; other sections untouched) — enabled only when a user copy is in use and any of its five values differs from the bundled one. **Open profile file** (`button-small`): opens the user copy in the system's default app; with no user copy it first creates it from the bundled text (so the owner edits the right file), then opens it; if the open fails it opens the `profiles` folder instead and logs `profile open error reason="…"` (D6).
   - **Amended in review (2026-11-30):**
     - **R1 (owner decision):** when `<config dir>/profiles/oot-switch2-1.1.1.toml` exists but is not the copy in use, Open profile file shows the inline message "A profile file with this name exists but is not in use." in Advanced and opens the `profiles` folder (not the file); the lines are `profile open error reason="A profile file with this name exists but is not in use."` and `profile opened folder="profiles"`. (When the thread finds that file *is* in use after all, the app's view being older, it opens it.)
     - **R7:** a valid user copy whose `[timing]` lines the line editor cannot change (quoted keys, `["timing"]`, a dotted key, an inline table) shows the inline message "This profile's timing can't be edited here. Use Open profile file." (the fit-warning look), every field and Reset disabled; Open stays enabled.
     - **R6:** a user copy that is a symlink stays one (the file it points to is replaced), and the replaced file's permissions are kept (the shared atomic writer, so the settings file too).
     - With no config dir, Open profile file logs `profile open error reason="no config directory"` (R9).
6. **Refused user profile (Story 5.1 AC 5).** When `Resolved::refusal_message()` is `Some`, Advanced shows the inline message "This mapping profile can't be read by this version. Defaults are in use." (`USER_REFUSED_MESSAGE`, in the `fit-warning` look: ember wash, 3 pt ember left border) with **Open profile file** opening the refused file; the five fields show the bundled values **disabled** (an edit would overwrite or shadow the refused file), Reset is disabled. Advanced still starts collapsed (no auto-expand); the refusal is also in the log (`profile refused …`, Story 5.1).
7. **Closing.** Esc or × closes the modal; Esc **also** sends STOP (one Esc, both, as every dialog: `keyboard` `EscStop` + `DialogEsc`; the `stop requested … dialog=open` line). A click on the scrim closes it too (egui `Modal` default) — keep it consistent with `ui::modal` (D3). *Deviation (dev 2026-11-30): `ui::modal` does not close on a scrim click (Story 4.3 D4), so for consistency the Settings modal does not either.* Closing returns the focus to the gear. No change is lost on close (every change was already submitted). While the modal is open: Space does not trigger Listen (`dialog_open` = true), dropped files are ignored, the rail/focus requests are held (the existing `modals.is_open()` gates extend to the settings modal, D3).
8. **Nothing else changes.** Play/Listen, the preview, the gamepad, Esc/STOP, the song rail and its `song_rail` key, the firmware dialogs and the import banner behave as before.
9. **Tests:**
   - **C.43** (`services/tests/settings.rs`, temp dirs): `countdown_s` and `preview_volume` load (defaults when missing, bounds 0/5 and 0/100 accepted, 6 / 101 / -1 / `true` refused → ignored with the line number), `with_countdown_s` / `with_preview_volume` replace the first line and comment out duplicates like `with_song_rail`, round trip of all three keys, other lines kept.
   - **C.44** (`core/tests/profile.rs`): `with_timing` on the bundled text changes only that key's line (diff = one line; comments and the rest byte-identical), the result parses to the new value; refused when the value breaks a rule (each bound and the `max_sustain_ms` cross-check) or the key is absent; `timing_bounds(profile, field)` (or the stepper's "next value valid" check) agrees with `parse` at each bound. `with_timing` keeps CRLF files CRLF (or documents LF) and leaves a trailing comment on the value line.
   - **C.45** (`services/tests/profiles.rs` or a new file, temp dirs): the user-copy write (atomic, temp removed on failure), the "create from bundled" path, the refusal to overwrite a file not in use, Reset writes the bundled five values, `open_target` picks the file / the folder (the open call itself injected, never run in tests).
   - **G.37** extended (`audio/tests/audio_thread.rs`, fake backend): `SetVolume` while playing changes `FakeControl::volume()` without a new play; the next `Play` uses the latest volume.
   - **G.41** (harness UI, `settings_modal_ui.rs`, ppp 1–2, 1024×680 and 1440×900): the gear's rect and node in the status strip; the modal's rect (460 wide, centred), title, ×, the two rows with their exact texts and steppers, disabled ends; Advanced collapsed by default, expanded shows the five fields with labels, explanations (exact ms text at 60 fps), units; the refused state (warning row, disabled fields, Reset disabled); scrolling at 1024×680 with Advanced open (the × and title stay inside the modal); AccessKit names (words only); new symbols in the symbol tests (G.11 convex, G.12 ink inside the box, the gallery, `distinct_glyphs` 21).
   - **G.42** (in the app, `settings_app.rs`; `App::without_link` with a temp settings store, a temp profiles dir and a fake opener; bounded polls on log lines): gear → modal; countdown + saves `countdown_s=4`; volume − while a fake-backend preview plays → `FakeControl::volume()` 0.7 and `settings saved … preview_volume=70`; a fresh app on the same store shows the values; Advanced → Min press + writes the user copy (`profile saved …`), the app's `profile().timing` changes and a loaded song recompiles; Reset to defaults; Open profile file calls the fake opener with the user copy path (created when missing); a refused copy shows the message and disabled fields and Open targets it; Esc closes **and** logs `stop requested source=esc dialog=open`; × closes; focus back on the gear; Space with the modal open does not start Listen.
   - Each new or changed test has a red proof (E4-A3). The anti-flake rules apply (E4-A4).
10. **Manual (owner; H.43).** macOS release build: the gear opens Settings; countdown and volume steppers (hear the volume change while Listen plays); quit and relaunch (values kept); Advanced: change Min press, see the file written (`profile saved` in the log); Open profile file opens the `.toml` in the system app; Reset to defaults; Esc closes (and STOP in the log); ×; eye check against `DESIGN.md` › Settings modal and `modal-dialog`. Linux VM: Open profile file opens the file or the folder (xdg-open) and nothing crashes.
11. **Docs:** `docs/test-plan.md` (C.43, C.44, C.45, G.37 note, G.41, G.42, H.43; the G.25 count note); `DESIGN.md` (the Settings modal spec, "specified here, no mock", like the song rail; the gear and × symbols; the status strip line `:697` updated); `EXPERIENCE.md` (`:183` volume no longer fixed; `:197` the fields, the refusal behaviour, the deferred items; `:81` what is in this story); `docs/score-format-and-mapping.md` › Mapping profile (the GUI edits the user copy, which file); `app/README.md` (`ocb_services::settings` keys, the profile writer, `ui::settings_modal`, the new log lines, `opener`).

## Dev Notes

### Decisions

- **D1 Settings keys.** Extend `UiSettings` with `countdown_s: u8` (default 3, 0–5) and `preview_volume: u8` (default 80, 0–100). Generalise the Story 5.12 writer instead of copying it three times: a private `with_value(key, text)` that does what `with_song_rail` does (replace the first key line, comment out later duplicates and unparseable lines, append when missing); `with_song_rail`, `with_countdown_s`, `with_preview_volume` call it. `parse` validates the two new keys (integer and range) and keeps every other key verbatim as before. Constants `COUNTDOWN_S`, `PREVIEW_VOLUME` (key names), `COUNTDOWN_MAX = 5`, `VOLUME_MAX = 100`, defaults. The log lines carry all three fields (`log_line`, `saved_line`). *Amended in review (2026-11-30):* `SettingsFile.ignored` (a file read but not understood): `with_value` then writes all three keys from the session's values (R2); a replaced line keeps its trailing comment (R19).
- **D2 Writing the profile (AD-17).** Only `ocb_core::profile` knows the format, so it owns the edit:
  - `pub enum TimingField { MinPressFrames, MinGapSameButtonFrames, ModifierLeadFrames, MaxSustainMs, StartLeadMs }` with `key()`, `ALL`, `get(&Timing)`.
  - `pub fn with_timing(text: &str, field: TimingField, value: u32) -> Result<String, ProfileError>`: find the `[timing]` table header line, then the first `key = …` line inside it (before the next `[` header), replace the value token, keep the indentation and any trailing `# comment`; then `parse(&new)` and return the new text only if it is valid (an error names the field). No `toml_edit`, no serialiser: the line edit keeps the owner's comments (the bundled file is mostly comments). Pure: no I/O, so C.4 stays green (no banned words: no `env`, `io`, `fs`, `os`, `thread`).
  - `pub fn reset_timing(text: &str, bundled: &Timing) -> Result<String, ProfileError>`: five `with_timing`s.
  - **Services** (`profiles.rs`): `user_copy_target(resolved, dir) -> Target { InUse(path) | Create(path) | Blocked(path) }` (Blocked when the default file name exists but is not the source in use); `write_user_copy(path, text) -> Result<(), String>` (atomic: a per-process temp name with `create_new`, `sync_all`, rename, remove the temp on failure — reuse the helper from `settings.rs`, moving it to a shared private module if needed); a `ProfileSaver` on a background thread like `settings::Saver` (newest pending edit wins; the result carries the new text). Then the app re-resolves by parsing the written text (`profile::parse`) and swaps `self.profile`, keeping `Source::User { file }`.
  - **Bundled file name:** add `profiles::BUNDLED_FILE = "oot-switch2-1.1.1.toml"` next to `BUNDLED`.
  - The app keeps the user copy's **text** it loaded (extend `Resolved`/`Source::User` or keep a `profile_text: String` next to the profile) so the edit applies to the file as loaded. If the file changed on disk since (the owner edited it in the text editor opened by "Open profile file"), the write still replaces it with the app's version: acceptable for one user; note it in the docs ("reopen Settings after editing the file by hand" is not needed because the app re-reads on each Settings open — **re-read the user copy when the modal opens** through a background job, D2b).
  - *Amended in review (2026-11-30):* each `ProfileWrite` carries a `seq` that comes back in `Saved` / `WriteFailed`; the app ends a pending edit (and the busy guard) only on the newest write's outcome, whatever the text re-read (R3, R5). A newer write cuts an older one's retry wait short; at shutdown a failed write is still retried within the exit limit (R11). Results go through an unbounded channel (at most one per accepted request or write) and are never dropped; when the thread dies the app stops waiting (`profile error reason="profile thread gone"`, the fields freed; R8). `ProfileWorker::spawn_with` takes the file writer (tests inject a fake), `App::profile_dir_with` a test-built thread. A recompile follows the song: each loader request records the profile generation it compiled with, and a song that lands with an older one is recompiled (also when the full queue refused the first recompile; R4).
  - **D2b Re-read on open:** opening Settings submits a profile reload job (`profiles::load_from(dir)`); the Advanced fields show the reloaded values once it returns (a frame or two; the fields are disabled until then, with no text change). This picks up a hand edit and keeps one source of truth. The `profile loaded …` lines are logged again on each reload (fine; they are what C.31/G.27 expect).
- **D3 One modal at a time.** `ui::modal::Modals` draws only fixed title/body/buttons, so the Settings modal is its own `ui::settings_modal` drawing an `egui::Modal` with the same frame, backdrop and title/flourish (factor `modal::frame()` / `modal::title_with_flourish()` out of `modal.rs` rather than duplicating). The app treats "a dialog is open" as `self.modals.is_open() || self.settings.is_open()` everywhere `modals.is_open()` gates something today (Listen/Space via `keyboard::frame_start(ctx, dialog_open)`, dropped files, `focus_next`, the `stop requested … dialog=` field). Opening Settings while a `Modals` dialog is open is impossible (the scrim blocks the gear); a firmware or other `Modals` request while Settings is open waits in the `Modals` queue until Settings closes (`Modals::show` is skipped while Settings is open). *Amended in review (2026-11-30, R12):* a firmware dialog that waited behind Settings is drawn and logged (`dialog shown`) in the frame Settings closes (that pass discarded, as Story 4.6). Esc uses `keyboard::dialog_takes_esc` with the same top-modal/no-popup guard and the `DialogArming` rule as `modal.rs:273–310`. Clicking the scrim: egui 0.37 `Modal` reports `should_close()` on a backdrop click and on Esc; use only the click part (Esc is ours) or keep scrim-click-closes if `ui::modal` does the same — follow `ui::modal` (read it first).
- **D4 Live volume.** `audio::Command::SetVolume(f32)`; the thread applies it to the playing `Player` (`set_volume`) and stores it for the next `Play`, whose `volume` argument then becomes the stored value (keep `try_play`'s `volume` parameter and have the app pass the current one; `SetVolume` only matters while playing). Fake backend: `FakeControl::volume()` reflects both. Clamp to 0.0–1.0.
- **D5 Valid steps only.** For each field and direction, the stepper is enabled iff `profile::with_timing(text, field, next).is_ok()` (cheap: the profile is small; compute once per frame the modal is open with Advanced expanded — or cache per profile text). This covers the bounds (`MAX_FRAMES 600`, `MAX_MS 600000`, `modifier_lead`/`start_lead` ≥ 0, others ≥ 1) and the cross-check (`max_sustain` vs `2·min_press + min_gap`, `core/src/profile.rs:~670`) without a second rule table. The AD-15 report-period floor (`check_report_period`) is not known at edit time and stays Epic 6's.
- **D6 Opening the file (`opener`, owner decision 2026-11-30).** New dependency `opener = "=0.8.5"` (MIT OR Apache-2.0, published 2026-06-11; first chosen as 0.9.0, changed by the owner on 2026-11-30, see E4-A6) in **ocb-services** with `default-features = false` (no `reveal`, which pulls `zbus` on Linux). `profiles::open_in_system(path) -> Result<(), String>` wraps `opener::open`; on error it tries the parent folder and returns which one opened. The call runs on a background job (it can block on Linux while `xdg-open` starts). C.25's `Command::new` ban stays as is (the crate spawns the process, our code does not). Tests inject the opener (`trait Opener` or a fn pointer in the job) and never launch an app. Run `cargo deny check` (licences, advisories; `multiple-versions = "allow"` already).
- **D7 Copy.** "Settings", "Close", "Countdown", "Before a song starts on the Switch.", "Preview volume", "The Listen preview on this PC.", "Advanced", the five labels and explanations above, "Reset to defaults", "Open profile file", `USER_REFUSED_MESSAGE`, "A profile file with this name exists but is not in use.", "s", "%", "frames", "ms". Units after the value with a space ("3 s", "80 %", "3 frames", "6000 ms"); the value cell has a fixed width so the steppers don't jump.
- **D8 Deferred (not in this story; say so in EXPERIENCE.md `:81`/`:197`):** gear disabled during Play (Epic 6, with Play), reset "Don't ask again" (Epic 6, with the readiness confirm), "Set up / Reflash…" (Epic 8), About + licences, Show log and Copy diagnostics (the Log view, later epic). The countdown value is stored now and read in Epic 6.

### Where things go

- **`app/core/src/profile.rs`:** `TimingField`, `with_timing`, `reset_timing` (+ unit tests); `core/tests/profile.rs` C.44.
- **`app/services/src/settings.rs`:** the two keys, `with_value`, log fields; `services/tests/settings.rs` C.43.
- **`app/services/src/profiles.rs`:** `BUNDLED_FILE`, `user_copy_target`, `write_user_copy`, `ProfileSaver` (or a generic saver shared with settings), `open_in_system`; tests C.45. `services/Cargo.toml`: `opener`.
- **`app/audio/src/lib.rs`, `rodio_backend.rs`, `fake.rs`:** `SetVolume`; G.37.
- **`app/gui/src/ui/symbols.rs`:** `Gear` (a circle ring drawn as a stroke + 6–8 convex teeth rects, or convex teeth around a filled disc with a `panel-raised` hole — convex pieces only, G.11) and `Close` (two 1.5 pt strokes); names "Settings", "Close".
- **`app/gui/src/ui/status_strip.rs`:** the gear (`StatusOutput { open_settings: bool }`), its stable id `status_strip::gear_id()`; update the module doc (D9 → Story 5.13).
- **`app/gui/src/ui/settings_modal.rs`** (new): `SettingsModal { open, advanced_open, … }`, `show(ctx, &SettingsView) -> SettingsOutput { close, countdown: Option<u8>, volume: Option<u8>, timing: Option<(TimingField, u32)>, reset, open_profile }`; `widgets::collapsible_header`; the rows reuse `stepper_button`.
- **`app/gui/src/ui/modal.rs`:** factor out the frame and title/flourish.
- **`app/gui/src/ui/theme.rs`:** `components::settings_modal` (row height, gaps, value cell width, field explanation gap) and `settings_field`; G.3 for the DESIGN-backed tokens (`collapsible-header`, `settings-field`, `modal-dialog`).
- **`app/gui/src/app.rs`:** the settings modal state, `dialog_open()`, the outputs (first pass), the volume/countdown fields from `UiSettings`, the profile jobs and their drain in `logic`, the recompile on a new profile, builder `.profiles_dir(path)` and `.opener(fake)` for tests (`App::new` uses the real ones).
- **`app/gui/src/preview.rs`:** drop `PREVIEW_VOLUME`.

### Existing code to reuse (read before writing)

- `services/src/settings.rs` (`with_song_rail` :66, `parse` :238, `save_to` :397, `temp_path` :341, `Saver` :520, `spawn_saver` :650); `services/src/profiles.rs` (`config_dir` :27, `user_profiles_dir` :37, `load_from` :113, `detail` :164, `log_lines` :188); `core/src/profile.rs` (`Timing` :183, `validate` :561–575, cross-check :~670, `Resolved`/`Source` :686–760, `refusal_message` :744).
- `ui/modal.rs` (`ModalSpec` :71, `Modals` :188, Esc/arming :273–310); `ui/keyboard.rs` (`frame_start` :306, `dialog_takes_esc` :551, `answer_key_down`); `app.rs` STOP path (:1595–1600, `request_stop` :1127, `modals.show` :1802).
- `widgets::icon_button` (:809, tooltip on hover + focus), `stepper_button` (:522), `TextButtonLook::button_small`, the song panel's fit-warning row (Story 5.10) for the refusal look.
- Test rigs: `gui/tests/song_rail_app.rs` (`Dir`, `rig`, `MemorySink`, bounded `until`), `preview_app.rs` (fake audio backend), `song_panel_ui.rs` (`Drawn` harness), C.31 (profile adapter on temp dirs).

### What must keep working

- G.25 Tab counts (the gear adds a stop in the status region: update on purpose); G.18/G.19 Button lists (new Buttons: Settings; Close/Advanced only while open).
- The Story 5.12 settings tests that match `settings loaded song_rail=…` / `settings saved song_rail=…` (now with more fields: update on purpose).
- `c30_one_parser` (no toml/serde outside the core profile module: `with_timing` is text work inside it); C.4 purity; C.25 (no `Command::new`); C.31/G.27 profile lines.
- G.36/G.37 preview behaviour (volume now from settings, default 80 → 0.8 unchanged).
- `Modals` (firmware dialog, Story 4.6): Esc and arming unchanged.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 gear | G.41 rect, node, tooltip; G.42 click opens; G.25 Tab count |
| 2 modal | G.41 geometry, texts, steppers, Advanced collapsed, scroll |
| 3 saved | C.43; G.42 save lines and a fresh app |
| 4 live volume | G.37 `SetVolume`; G.42 volume while playing |
| 5 Advanced | C.44 `with_timing`; C.45 writes, target, reset, open target; G.41 fields; G.42 edit → file, profile, recompile; reset; open |
| 6 refused | G.41 refused look; G.42 Open targets the refused file |
| 7 closing | G.42 Esc (close + STOP line), ×, focus to gear, Space ignored |
| 8 nothing else | existing suites green; G.42 Listen after close |
| 10 manual | H.43 |

### Anti-flake (E4-A4)

Bounded polls (20 s, `yield_now`) on the `settings saved`, `profile saved` and `profile loaded` lines and on `FakeControl::volume()`; no sleeps. Kittest `max_steps` high (10 000). Focus lands a frame after the request: step at least twice. Order-independent assertions on node lists. The `Drawn` pattern for the harness UI (8 pt margin). Temp dirs per test, removed on drop; never the real config dir; the opener is always faked in tests.

### E4-A5

The Esc STOP path is unchanged: Esc is read at frame start before any modal consumes it; the settings modal only adds `DialogEsc` consumption after it. The profile and settings job results are drained in `App::logic`'s first pass (so a hidden window still logs them). No release logic changes.

### E4-A6 (new dependency verified online)

- `opener` 0.8.5 — crates.io: published 2026-06-11, MIT OR Apache-2.0, feature `reveal` only (not enabled). Dependencies without `reveal`: `bstr` 1 (Linux; brings `regex-automata`), `normpath` 1 and `windows-sys` 0.61 (Windows); `url` and `zbus` are optional (reveal). 4 new lock entries (`opener`, `bstr`, `normpath`, `regex-automata`). Version 0.9.0 was dropped: there `url` is not optional on Linux and Windows (about 29 lock entries with `idna` and ICU4X); the first check looked at an older version's dependency list by mistake.

### Previous story intelligence (5.11–5.12)

- The red-proof script restores files with a fresh mtime (`os.utime`), or cargo keeps the mutated build.
- Use literals for expected geometry in tests (5.11 R17), not the constants under test.
- egui refuses focus under a modal (5.12 R19): focus requests while Settings is open do nothing; return focus to the gear on close explicitly.
- Tooltips on focus: `widgets::icon_button` (5.12) does hover and focus with `Popup::from_response(..).kind(PopupKind::Tooltip)`.
- The settings file keeps unparseable lines commented out on a rewrite, and an unreadable file is moved aside (5.12 review): the new keys inherit this.
- Log line names must not collide with other kinds' words (5.11: preview `play`/`end`, not `start`/`stop`).
- New Buttons change G.18/G.19; disabled Buttons still have nodes; AccessKit names are words only.
- A kittest `step()` can run more than one frame: keep outputs until the test takes them.

### Deferred, not in this story

See D8. Also: per-song settings (Epic 10), editing fields other than `[timing]` (buttons, range, fingerings, cost) in the GUI.

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure; C.4), `ocb-services` (fs, the opener), `ocb-audio`, `ocb-app`. Exact pins, no `[workspace.dependencies]`.
- G.13: no `.send(` `.recv()` `.join()` or fs in `gui/src`. G.26: key input only in `ui::keyboard`. G.11: filled paths only in `paint.rs`. G.1: whole-point line heights. Tests never call `App::new(`. Clippy denies unwrap/expect/panic/indexing in library code.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills. No game screenshots on GitHub.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.13; UX-DR58; AD-15; AD-17]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:27, 52, 81, 89, 183, 192, 197, 238, 265, 452; DESIGN.md:252–255, 490–502, 579–586, 697, 744, 751]
- [Source: app/services/src/settings.rs; app/services/src/profiles.rs; app/core/src/profile.rs; app/gui/src/ui/modal.rs; ui/keyboard.rs; ui/status_strip.rs; ui/widgets.rs; app/gui/src/preview.rs; app/audio/src/lib.rs; app/profiles/oot-switch2-1.1.1.toml:70–97]

## Tasks / Subtasks

- [x] Task 1: C.43 settings keys (`countdown_s`, `preview_volume`, `with_value`, log fields) (AC 3)
- [x] Task 2: C.44 core `TimingField`, `with_timing`, `reset_timing` (AC 5)
- [x] Task 3: C.45 services profile writer, target, saver, `open_in_system` with `opener` (E4-A6, deny) (AC 5, 6)
- [x] Task 4: G.37 `SetVolume` in the audio thread and the fake (AC 4)
- [x] Task 5: symbols `Gear`/`Close`, theme tokens and G.3, `modal.rs` factoring, `ui::settings_modal`, the gear in the status strip; G.41 (AC 1, 2, 5, 6)
- [x] Task 6: App wiring — settings values, live volume, profile jobs, re-read on open, recompile, dialog gating, Esc/×/focus; G.42; G.25/G.18/G.19 counts on purpose (AC 1–8)
- [x] Task 7: docs (test plan, DESIGN, EXPERIENCE, score-format-and-mapping, README), red proofs, green, push, CI (AC 11)
- [x] Task 8: manual check with the owner (macOS + Linux VM), recorded as H.43 (AC 10)

### Review Findings (2026-11-30)

Review of `d450d56..5b4059a` with `gds-code-review` (Blind Hunter, Edge Case Hunter, Acceptance Auditor; all three completed), run without the owner. After removing duplicates: 0 high, 4 medium and 17 low findings: 2 decisions, 17 patches, 2 deferrals and 8 dismissals. The owner decided R1 and R2 (2026-11-30); the patch items were handled without the owner.

**Checks that passed:** G.13, G.26, G.11 (`g11_symbols` covers all 21), C.4, C.25, the clippy denies, words-only AccessKit names, the opener only on the `bonooru-profiles` thread and faked in tests. The Edge Case Hunter confirmed `with_timing` on a BOM, CRLF, `x=3`, tabs, `3#c`, `+3`, `[ timing ] # c`, a decoy `[timing]` in a multi-line string (refused by the read-back), quoted keys (refused safely).

**Dismissed (8):**
- **Multi-pass double toggle of Advanced / clicks lost in a second pass:** egui's second pass gets no events; the app reads outputs in the first pass only.
- **Clicks swallowed before the modal is armed:** by design, as `ui::modal`.
- **The modal invisible outside `Mode::Main`:** `mode` never changes while Settings is open.
- **A BOM breaks the `[timing]` header:** disproved (scratch crate).
- **A missing timing key refuses the edit:** specified (C.44); the keys are required by the schema.
- **An out-of-range `countdown_s`/`preview_volume` ignores the whole file:** specified (AC 3, the 5.12 rules).
- **`focus_gear` focuses the gear after a queued firmware dialog closes:** the gear (the last control used) is the intended target.
- **Recorded deviations** (no scrim close, one `ProfileWorker`, the `profile_busy` guard, only the Blocked error inline, D4 with no stored volume, the builder, copy/log changes): accepted as recorded.

- [x] [Review][Decision → owner: open the `profiles` folder with the inline message; AC 5 amended] **medium** (R1): Open profile file opened a file with the bundled name that the app ignores [services/src/profiles.rs `run_request`]
- [x] [Review][Decision → owner: the session's values for all three keys on the first rewrite; AC 3, D1 amended] **medium** (R2): after an ignored settings file is rewritten, the session and the file disagree (the volume jumps after a relaunch) [services/src/settings.rs `with_value`]
- [x] [Review][Patch] **medium** (R3): a failed older profile write cleared the newer pending edit, which could then be lost [app.rs `profile_drain`; profiles.rs retry loop]
- [x] [Review][Patch] **medium** (R4): the recompile after a profile change could be lost (full queue) or go stale (a song load in flight) [app.rs `adopt_profile`, `song_drain`]
- [x] [Review][Patch] **low** (R5): pending cleared only when the re-read text equals the written text [app.rs `profile_drain`]
- [x] [Review][Patch] **low** (R6): writing a symlinked user copy replaced the link and reset the mode [services/src/atomic.rs]
- [x] [Review][Patch] **low** (R7): a user copy the line editor cannot edit gave disabled steppers with no reason, and Reset stayed enabled but failed [ui/settings_modal.rs `ProfileView`]
- [x] [Review][Patch] **low** (R8): a dropped profile result or a dead profile thread left the fields disabled [profiles.rs results channel; app.rs `profile_drain`]
- [x] [Review][Patch] **low** (R9): Open profile file with no config dir did nothing silently; `write_profile` could log the wrong reason [app.rs `settings_output`, `write_profile`]
- [x] [Review][Patch] **low** (R10): a live volume change refused by a full audio queue was lost [app.rs `settings_output`]
- [x] [Review][Patch] **low** (R11): at shutdown the retries of a failing in-flight write were cut, against the doc comment [profiles.rs retry loop]
- [x] [Review][Patch] **low** (R12): a firmware dialog that waited behind Settings showed one frame late [app.rs `ui`]
- [x] [Review][Patch] **low**, weak test (R13): G.37 did not show that an idle `SetVolume` touches nothing [audio/tests/audio_thread.rs]
- [x] [Review][Patch] **low**, weak test (R14): C.45 did not assert that a retry happened, and "newest wins" checked only the final file [services/tests/profile_writer.rs]
- [x] [Review][Patch] **low**, weak test (R15): tautological checks (`g41_profile_view_ends`; `c44_valid_steps_agree_with_parse` and `g41_names_and_heights` dismissed, see below)
- [x] [Review][Patch] **low**, weak test (R16): `g42_other_dialogs_wait_behind_settings` may never reach the `open_settings` guard [gui/tests/settings_app.rs]
- [x] [Review][Patch] **low**, docs (R17): the G.41 scroll is tested on a state the app cannot reach
- [x] [Review][Patch] **low**, docs (R18): README "19 symbols", EXPERIENCE "one-line explanation", the stale "Not committed" Debug Log note
- [x] [Review][Patch] **low** (R19): the settings line writer dropped a trailing comment on the line it replaces [settings.rs `with_value`]
- [x] [Review][Defer] **low** (R20): non-UTF-8 user-copy file names on Linux (`to_string_lossy` since Story 5.1; the fix is keeping `OsString` in `UserFile`/`Source`); macOS forces UTF-8
- [x] [Review][Defer] **low** (R21): an abrupt volume step on rodio may click faintly; cosmetic, H.43's listen check decides whether a ramp is needed. **Closed 2026-11-30:** H.43 heard no click while stepping the volume from 80 % to 10 % during Listen; no ramp needed

#### Resolution (2026-11-30)

**Fixed:**

| Finding | Fix | Red proof |
|---|---|---|
| R1 Open on a file not in use | The `CreateFromBundled` open, when the file exists: re-read; if it is in use after all, open it; else open the `profiles` folder and report `blocked` (`Opened { …, blocked }`); the app shows `BLOCKED_MESSAGE` inline. AC 5 amended. `c45_open_file_not_in_use_opens_the_folder`, `g42_open_file_not_in_use`. | RP1, RP1b |
| R2 Session vs file after an ignored file | `SettingsFile.ignored` (set for a parse failure); `with_value` then writes all three keys from the values (in place, missing ones appended), unparseable lines still commented out; the flag clears. AC 3 and D1 amended. `c43_rewrite_of_an_ignored_file_uses_the_session`; C.42 / G.40 texts updated on purpose. | RP2 |
| R3 Failed older write | `ProfileWrite.seq`, echoed in `Saved` / `WriteFailed`; the app clears pending/busy (and shows the Blocked error) only for `seq == profile_seq`. `c45_superseded_write_reports_its_seq`, `g42_failed_older_write_keeps_the_newer_edit`. | RP3, RP3b |
| R4 Recompile lost or stale | `profile_gen` bumped per change; each loader request records `(profile_gen, song generation)`; `song_profile_gen` set when a song lands; `recompile_if_stale` after a profile change and after each drain asks for a recompile unless a job in flight already brings the song up to date (so a refused one is asked again after the next result). `g42_song_loaded_during_a_profile_change_is_recompiled`. | RP4 |
| R5 Pending kept on a text mismatch | Covered by the `seq`: the newest write's `Saved` ends the pending edit whatever the text. `g42_saved_ends_the_pending_edit_whatever_the_text`. | RP5 |
| R6 Symlinked copy | `atomic::write` follows a symlink at the target (`canonicalize`, the temp file next to the real file) and gives the temp file the old file's permissions before the rename (settings and profiles). `c45_symlinked_copy_stays_a_link`. | RP6, RP6b |
| R7 Copy not editable here | `ProfileView` checks that `with_timing` can set each field to its own value (`line_editable`) and that `reset_timing` works (`resettable`); otherwise `NOT_EDITABLE` is shown inline and the fields and Reset are disabled. Keys are not unquoted (the read-back check keeps refusing what the line editor cannot change). `g41_copy_not_editable_here`. | RP7a–c |
| R8 Dropped result / dead thread | The results channel is unbounded (at most one result per accepted request or write); `ProfileWorker::is_alive`; `profile_drain` frees ready/busy/pending and logs `profile error reason="profile thread gone"` when the thread died. `c45_results_are_never_dropped`, `g42_dead_profile_thread_frees_the_fields`. | RP8, RP8b |
| R9 Silent Open, wrong reasons | `open_profile`: `profile open error reason="no config directory"` / `"profile thread not started"` / `"busy"` / `"gone"`; `write_profile` parses first, then logs `no config directory`, `profile thread not started` or `profile thread gone` as they are. `g42_open_without_a_config_dir`. | RP9, RP9b |
| R10 Lost live volume | `send_volume` keeps `volume_retry` when the audio queue refuses; `audio_drain` sends the current volume again next frame (one coalesced value). | RP10 (stays green, see the Debug Log) |
| R11 Retries cut at shutdown | The retry wait ends early only for a newer write; at shutdown the retries go on (the app's exit limit bounds the wait). Doc and README say so. `c45_shutdown_keeps_retrying`. | RP11 |
| R12 Firmware dialog a frame late | `firmware_shows` (the discard and the `dialog shown` line) also runs right after Settings closes in the first pass. `g18_behind_settings_shows_in_the_closing_frame`. | RP12 |
| R13 G.37 idle volume | The idle change uses 0.3 (not the next play's 0.4) and `FakeControl::volume_changes()` must not move across it (the next play is the barrier). | RP13 (old test green, new red) |
| R14 C.45 retries and newest wins | A fake writer (`spawn_with`): fails twice then works, three calls; while write 1 is held, writes 2 and 3 come, only 1 and 3 run (two `Saved`, `seq` 1 and 3). | RP14 |
| R15 Tautological ends | `g41_profile_view_ends` asserts literal ends for five hand-chosen profiles. | RP15 (old test green, new red) |
| R16 Guard never reached | `g42_gear_click_in_the_frame_a_dialog_opens`: the click and the dialog request in the same frame reach `open_settings`. | RP16 (old test green, new red) |
| R17 Synthetic scroll state | Said in the G.41 deviation and the test plan's G.41 row. | — |
| R18 Stale docs | README "21 symbols"; EXPERIENCE "a short explanation (wrapping…)"; the Debug Log note. | — |
| R19 Trailing comment | `replaced_line` keeps `# …` (and the gap before it). `c43_replaced_line_keeps_its_comment`; `c43_writers`, `c42_rewrite_keeps_other_lines` updated on purpose. | RP19 |

**Dismissed in handling (2):** `c44_valid_steps_agree_with_parse` is not circular: its oracle parses an independent string replacement of the bundled text, and the literal bounds after it pin the values; `g41_names_and_heights` compares the constants with literals, which is the project rule (5.11 R17), not a tautology.

**Deferred:** R20 (non-UTF-8 file names, Story 5.1's lossy names) and R21 (a volume ramp on rodio, if H.43 hears a click).

**No decision left for the owner.**

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation applied to the source, the named tests run, the source restored with a fresh mtime (`os.utime`). Script `red5_13.py` (output `red5_13.out`) in the session scratchpad; a checksum of every `.rs` file before and after the run matched (only the intended C.44 test fix differs). Red means failed at an assertion, never at a compile error.

| # | Mutation | Red test |
|---|----------|----------|
| C1 | `countdown_s` range not checked (255) | `c43_out_of_range_values_are_refused` |
| C2 | `preview_volume` up to 101 | `c43_out_of_range_values_are_refused` |
| C3 | `with_countdown_s` does not clamp | `c43_writers` |
| C4 | the `countdown_s` value not read | `c43_countdown_and_volume_load` |
| C5 | the log fields repeat the countdown for the volume | `c43_round_trip_and_log_lines` |
| C6 | a later duplicate key line replaced too | `c43_writers` |
| C7 | default countdown 0 | `c43_countdown_and_volume_load` |
| K1 | the edit looks in `[cost]` | `c44_with_timing_edits_one_line` |
| K2 | the trailing comment and line end dropped | `c44_with_timing_keeps_comments_and_crlf` |
| K3 | `with_timing` does not validate | `c44_with_timing_refuses_invalid_values` |
| K4 | `reset_timing` validates each step | `c44_reset_timing` (green on the first run: the test's intermediate steps happened to be valid; the case was changed to min press 2 / min gap 2 / max sustain 100 ms, then red) |
| K5 | max sustain step 50 | `c44_timing_fields` |
| K6 | `Resolved.text` empty for the bundled default | `c44_resolved_text` |
| S1 | never `Blocked` | `c45_user_copy_target` |
| S2 | the `profiles` dir not created | `c45_write_user_copy` |
| S3 | no folder fallback | `c45_open_target_and_open_in_system` |
| S4 | the refused file not targeted | `c45_open_target_and_open_in_system` |
| S5 | reloads and opens before the pending write | `c45_worker_writes_and_reloads` |
| S6 | the pending write dropped at shutdown | `c45_worker_retry_and_shutdown` |
| S7 | Open does not create the copy | `c45_worker_open` |
| S8 | the `saved` line wording | `c45_log_lines` |
| A1 | `SetVolume` ignored by the thread | `g37_set_volume_while_playing` |
| A2 | no clamp | `g37_set_volume_while_playing` |
| A3 | the fake's `set_volume` does nothing | `g37_set_volume_while_playing` |
| U1 | the gear 20 pt from the edge | `g41_gear` |
| U2 | no tooltip on the gear | `g41_gear`, `g41_gear_tooltip_on_focus` |
| U3 | the modal 440 wide | `g41_modal_geometry_and_rows` |
| U4 | × 4 pt left | `g41_modal_geometry_and_rows` |
| U5 | countdown − enabled at 0 | `g41_disabled_ends` |
| U6 | volume step 5 | `g41_outputs` |
| U7 | Advanced open on open | `g41_modal_geometry_and_rows` |
| U8 | a scrim click closes | `g41_esc_and_scrim` |
| U9 | Esc ignored | `g41_esc_and_scrim` |
| U10 | ms with no decimal | `g41_advanced_fields` |
| U11 | the stepper ends ignore the core check | `g41_advanced_fields` |
| U12 | refused fields editable | `g41_refused` |
| U13 | no `min_scrolled_height` (the frame never grows) | `g41_advanced_fields` |
| U14 | AccessKit `expanded` always false | `g41_advanced_fields` |
| U15 | Reset enabled with the bundled values | `g41_advanced_fields` |
| U16 | `settings_field::LABEL` = body | `g3_settings_tokens` |
| U17 | Gear's glyph = Metronome's | `distinct_glyphs` |
| U18 | the gear's teeth to radius 13 (outside the box) | `g11_symbols` (radius 11 stayed inside the stroke pad and green; rerun at 13, red) |
| P1 | the countdown not saved | `g42_gear_countdown_and_fresh_app` |
| P2 | the volume not sent to the playing preview | `g42_volume_while_playing` |
| P3 | the preview at a fixed 0.8 | `g42_volume_while_playing` |
| P4 | Space gated by `Modals` only | stayed green with either guard removed alone (`frame_start(ctx, dialog_open)` and the app's `keys.listen` check cover each other); both removed (P4b): `g42_esc_close_focus_and_space` red |
| P5 | `dialog=` from `Modals` only | `g42_esc_close_focus_and_space` |
| P6 | the focus not returned to the gear | `g42_esc_close_focus_and_space` |
| P7 | no re-read on open | `g42_hand_edit_is_read_on_open` |
| P8 | no recompile on a new profile | `g42_advanced_writes_the_user_copy` |
| P9 | `Modals` shown while Settings is open | `g42_other_dialogs_wait_behind_settings` |
| P10 | no inline error for a file not in use | `g42_file_not_in_use_is_kept` |
| P11 | the creating write does not hold the fields (`profile_busy`) | stayed green: it guards a race (a second click before the first write lands) that a test cannot hit deterministically; kept as a defence, noted for review |
| T1 | the gear not focusable (changed Tab tests) | `g40_tab_order_through_the_rail` (and the other Tab-order tests in the run) |
| T2 | the gear named "Gear" (changed Button lists) | `g19_accesskit` (and G.18, G.15 in the run) |
| T3 | `App::new` on the bundled default (changed G.27) | `g27_new_loads_through_the_adapter` |
| T4 | the log fields wrong (changed G.40 lines) | `g40_chevrons_collapse_expand_and_save` |
| T5 | the preview at 0.7 (changed G.36 default) | `g36_listen_plays_and_stops` |

After the implementation: `cargo fmt --all -- --check` ok, `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo test --workspace` 813 passed on two runs (0 failed), `cargo-deny check` ok (advisories, bans, licenses, sources). Committed in `5b4059a` (not pushed); CI not run then.

Review fixes (2026-11-30), red proofs (`red5_13r.py`, output `red5_13r.out`, `red5_13r-2.out` and `red5_13r-3.out` in the session scratchpad; files restored with a fresh mtime, the `.rs` checksums matched before and after the second run; the first run's mismatch was one test file edited by hand during it, see RP7b). Red means failed at an assertion; no compile error counted. "-old" rows put the HEAD (`5b4059a`) version of the test file back to show the old test missed the mutation.

| # | Mutation | Result |
|---|----------|--------|
| RP1 | the open of a file not in use treated as in use (opens the file) | red: `c45_open_file_not_in_use_opens_the_folder`, `g42_open_file_not_in_use` |
| RP1b | the app ignores `blocked` | red: `g42_open_file_not_in_use` |
| RP2 | the rewrite of an ignored file writes only the key set | red: `c43_rewrite_of_an_ignored_file_uses_the_session`, `c43_writers`, `c42_rewrite_of_an_ignored_file_loads`, `g40_fresh_app_and_bad_file` |
| RP3 | any `WriteFailed` clears the pending edit | red: `g42_failed_older_write_keeps_the_newer_edit` |
| RP3b | `WriteFailed` carries `seq` 0 | red: `c45_superseded_write_reports_its_seq`, `c45_worker_retry_and_shutdown` |
| RP4 | no recompile check after a drain | red: `g42_song_loaded_during_a_profile_change_is_recompiled` |
| RP5 | pending cleared only when the re-read text matches | red: `g42_saved_ends_the_pending_edit_whatever_the_text` |
| RP6 | a symlink not followed | red: `c45_symlinked_copy_stays_a_link` |
| RP6b | permissions not kept | red: `c45_symlinked_copy_stays_a_link` |
| RP7a | a not-editable copy keeps its fields enabled | red: `g41_copy_not_editable_here` |
| RP7b | Reset ignores `resettable` | first run green (the quoted-key copy is already not editable, so Reset was off through `editable()`); a case was added (an editable copy at 1 fps with min press 2 and min gap 2, where the bundled values are refused); a first rerun failed at an `unwrap` of that case's own text (min press 1 was invalid at 1 fps: not counted), fixed, and the rerun (`red5_13r-3.out`) is red at the assertion "the bundled values are refused at 1 fps": `g41_copy_not_editable_here` |
| RP7c | the message not drawn | red: `g41_copy_not_editable_here` |
| RP8 | a dead thread not noticed | red: `g42_dead_profile_thread_frees_the_fields` (at its 20 s bound) |
| RP8b | the bounded results channel with `try_send` | red: `c45_results_are_never_dropped` |
| RP9 | no line for Open with no config dir | red: `g42_open_without_a_config_dir` |
| RP9b | an edit with no config dir logs "profile thread gone" | red: `g42_open_without_a_config_dir` |
| RP10 | no volume retry | **stayed green** (`g42_volume_while_playing`): a refused `SetVolume` needs 16 commands queued while a preview plays; the fake can only hold a stop, after which nothing plays and `SetVolume` changes nothing, so no deterministic test reaches it. Kept as a defence (one coalesced value per frame) |
| RP11 | the retry wait ends at shutdown | red: `c45_shutdown_keeps_retrying` |
| RP12 | no firmware check when Settings closes | red: `g18_behind_settings_shows_in_the_closing_frame` |
| RP13-old / RP13 | the audio thread applies `SetVolume` while idle | old G.37 green; new red: `g37_set_volume_while_playing` |
| RP14 | no retries | red: `c45_worker_retry_and_shutdown`. (The old C.45 file does not compile against `seq`; its write always failed, so it was `WriteFailed` with or without retries.) |
| RP15-old / RP15 | `with_timing` does not validate | both red (the old test had one literal case, min press 2) |
| RP15b-old / RP15b | the `max_sustain` cross-check dropped | old `g41_profile_view_ends` green (it recomputed the ends with the same mutated core); new red |
| RP16-old / RP16 | the `open_settings` guard removed | old `g42_other_dialogs_wait_behind_settings` green (the dialog's layer blocks the gear click); new red: `g42_gear_click_in_the_frame_a_dialog_opens` |
| RP19 | the trailing comment dropped | red: `c43_replaced_line_keeps_its_comment`, `c43_writers`, `c42_rewrite_keeps_other_lines` |

After the review fixes: `cargo fmt --all -- --check` ok, `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo test --workspace` 829 passed on two runs (0 failed; 16 new tests), `cargo-deny check` ok (advisories, bans, licenses, sources). G.13, C.25 and the no-new-dependency rule hold (`crossbeam_channel::unbounded` is the existing crate). Not committed, not pushed.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created.
- `ocb_services::settings`: `UiSettings { song_rail, countdown_s, preview_volume }` (defaults false / 3 / 80), `COUNTDOWN_S`, `PREVIEW_VOLUME`, `COUNTDOWN_MAX`, `VOLUME_MAX`, the defaults; a private `with_value` behind `with_song_rail`, `with_countdown_s`, `with_preview_volume` (clamped); the key rules live in `check_line`, so an out-of-range or wrong-type known key is an unparseable line (ignored file, commented out on a rewrite); `log_fields` in the `loaded` / `saved` lines. The atomic write moved to a private `atomic` module shared with the profile writer (`settings::temp_path` re-exported).
- `ocb_core::profile`: `TimingField` (`ALL`, `key`, `get`, `in_frames`, `step`, `next`), `with_timing` (a line edit of the value token in `[timing]`, CRLF and comments kept, then `parse` and a check that the value was read back), `reset_timing` (five edits, validated once), `Resolved.text` (the text in use). C.4 and `c30_one_parser` green.
- `ocb_services::profiles`: `BUNDLED_FILE`, `BLOCKED_MESSAGE`, `Target`/`user_copy_target`, `write_user_copy`, `OpenTarget`/`open_target`, `Opener`/`system_opener` (`opener::open`), `open_in_system` (file, else folder), `ProfileWorker` (`bonooru-profiles`: newest write wins and runs before later reloads/opens, retries, the pending write done at shutdown, a re-read after each write), `saved_line`, `error_line`, `open_lines`.
- `ocb_audio`: `Command::SetVolume`, `AudioHandle::try_set_volume` (clamped, NaN = 0), `Output::set_volume` (rodio: the current player; fake: `FakeControl::volume()`).
- GUI: `Symbol::Gear`, `Symbol::Close` (21 symbols), `components::status_strip` gear tokens, `collapsible_header` geometry, `settings_field`, `settings_modal`; `g3_settings_tokens`; `modal::frame` and `modal::title_with_flourish` shared; `widgets::collapsible_header` (AccessKit `expanded`), `widgets::text_button_enabled`; `ui::settings_modal` (`SettingsModal`, `ProfileView` with the D5 ends computed once per profile change, `SettingsView`, `SettingsOutput`, stable ids); the gear in `status_strip` (`StatusOutput`, `gear_id`, `gear_rect`), `MainOutput.status`.
- App: `profile_dir(dir, opener)` (load + profile thread), `real_profiles` in `App::new`, `any_dialog_open` replaces `modals.is_open()` for Space, drops, focus, the panel focus and the `stop requested` `dialog=` field; Settings drawn before `Modals`, which wait while it is open (the firmware `dialog shown` line too); the outputs in the first pass; the profile results drained in `logic`; a changed profile recompiles a loaded song (`Job::Settings`); the focus returns to the gear for up to four frames after a close; `PROFILE_EXIT_LIMIT` at exit; `preview::PREVIEW_VOLUME` removed (the setting / 100).
- Changed on purpose: G.25 `TABS_TO_PANEL` 10 → 11, G.20 Tab order (the gear is Tab 4), G.39/G.40 rail Tab orders, G.18/G.19 Button lists, G.15 (the gear is now there; renamed `g15_gear_no_setup_link`, 5 nodes in the strip), G.27 (App::new goes through `real_profiles`), the Story 5.12 G.40 and C.42 log lines, G.36's default volume literal.
- **Deviation (AC 7, D3, scrim):** a click on the scrim does not close the modal, consistent with `ui::modal` (Story 4.3 D4), which D3 says to follow; AC 7 annotated.
- **Deviation (D2, services shape):** one `ProfileWorker` thread does writes (newest wins, retries, done at exit), reloads and opens, a pending write always first, instead of a separate saver plus a jobs thread, so a reload never reads a file older than a write asked before it. After a write the thread re-reads the dir (`load_from`) and the app adopts that `Resolved` (instead of parsing the written text itself). `user_copy_target(source, dir)` takes the source, not the whole `Resolved`. The builder is `App::profile_dir(dir, opener)` instead of `.profiles_dir(path)` + `.opener(fake)`.
- **Deviation (D2, race guard):** while a write or an Open that creates the user copy is on its way, the fields, Reset and Open are disabled (`profile_busy`) for the frames until it lands; otherwise a second write, still from the bundled source, would find the new file and be refused as "not in use". Not provable red (P11).
- **Deviation (D2, errors):** only the "not in use" refusal is shown inline (its copy is specified); other write failures go to the log (`profile error reason=…`).
- **Deviation (D4):** the audio thread does not store a volume: `Play` keeps its `volume` argument (the app passes the current setting) and `SetVolume` changes only the playing output, as D4's parenthetical allows.
- **Deviation (E4-A6, dependency tree), resolved:** `opener` 0.9.0 without `reveal` pulled `url` (not optional on Linux and Windows) with `idna` and ICU4X, about 29 lock entries; the owner chose 0.8.5 instead (2026-11-30), where `url` is optional: 4 new lock entries.
- **Deviation (copy and layout):** the explanations wrap to two lines when long (the text column is 250 pt in a 460 pt modal), "1 frame" singular, stepper names "Decrease/Increase <label>" (comma dropped), Reset's line `profile saved file="<f>" reset=defaults`, Open's `created` / `opened` lines besides the specified `open error`.
- **Deviation (G.41 scroll):** with the bundled profile Advanced fits at 1024 × 680 (frame ≈ 570 of 632 pt), so the scroll is tested there with the refused message and an error line (the tallest state). That state is synthetic (review 2026-11-30, R17): with a refusal the fields are disabled, so the app never shows an inline error under it; the test checks the scroll mechanism.
- Retries of a failed profile write are exercised (the failing case reports after its retry) but their count is not asserted. *Review 2026-11-30:* counted now (C.45 with a fake writer).
- **Review 2026-11-30:** `SettingsFile.ignored` and the all-keys rewrite (R2), the kept trailing comment (R19); `ProfileWrite.seq`, `Saved`/`WriteFailed` with `seq`, `Opened.blocked`, `ProfileWorker::spawn_with` / `Writer` / `is_alive`, the unbounded results channel, retries kept at shutdown (R1, R3, R5, R8, R11); the atomic writer follows a symlink and keeps permissions (R6); `ProfileView` `line_editable` / `resettable` / `not_editable()` and `settings_modal::NOT_EDITABLE` (R7); app: `profile_seq`, `profile_gen` / `song_profile_gen` / `song_jobs` and `recompile_if_stale` (R4), `open_profile` with its error lines and split write reasons (R9), `send_volume` with `volume_retry` (R10), `firmware_shows` also after Settings closes (R12), `profile_dir_with` / `profiles_in`; `FakeControl::volume_changes` (R13). Changed on purpose: the C.42 rewrite texts and the G.40 bad-file text (all three keys), `c43_writers` (the comment kept, the flag split), `c42_rewrite_keeps_other_lines` (`# x` kept), G.27 (`profiles_in` is the one loader), the C.45 patterns (`seq`, `blocked`).
- Task 7: docs done, red proofs and the green runs done; push and CI left to the owner (instruction for this run). Task 8 (H.43) passed on 2026-11-30 on macOS and the Linux VM.

### File List

- `app/services/Cargo.toml`, `app/Cargo.lock`, `app/services/src/lib.rs`, `app/services/src/atomic.rs` (new), `app/services/src/settings.rs`, `app/services/src/profiles.rs`, `app/services/tests/settings.rs` (C.43), `app/services/tests/profile_writer.rs` (new, C.45)
- `app/core/src/profile.rs`, `app/core/tests/profile.rs` (C.44)
- `app/audio/src/lib.rs`, `app/audio/src/fake.rs`, `app/audio/src/rodio_backend.rs`, `app/audio/tests/audio_thread.rs` (G.37)
- `app/gui/src/app.rs`, `app/gui/src/preview.rs`, `app/gui/src/ui/mod.rs`, `app/gui/src/ui/settings_modal.rs` (new), `app/gui/src/ui/modal.rs`, `app/gui/src/ui/status_strip.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/symbols.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`
- `app/gui/tests/settings_modal_ui.rs` (new, G.41), `app/gui/tests/settings_app.rs` (new, G.42), (review 2026-11-30: also `app/services/src/atomic.rs`, `app/audio/src/fake.rs`, `app/gui/tests/song_rail_app.rs`, `app/gui/tests/profile_app.rs`, `app/gui/tests/firmware_app.rs`, `app/README.md`, `docs/score-format-and-mapping.md`) `app/gui/tests/design_tokens.rs`, `app/gui/tests/bottom_bar.rs`, `app/gui/tests/firmware_app.rs`, `app/gui/tests/gamepad_keys_app.rs`, `app/gui/tests/preview_app.rs`, `app/gui/tests/profile_app.rs`, `app/gui/tests/song_rail_app.rs`, `app/gui/tests/song_rail_ui.rs`, `app/gui/tests/status_strip.rs`, `app/gui/tests/stop_app.rs`
- `docs/test-plan.md`, `docs/score-format-and-mapping.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`
- `_bmad-output/implementation-artifacts/5-13-settings-modal.md`, `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-30: story created (owner decision: `opener` 0.9.0 for "Open profile file").
- 2026-11-30: implemented Tasks 1–7 (settings keys, the profile timing edit, the user-copy writer and `opener`, live volume, the gear and the Settings modal, the app wiring, C.43, C.44, C.45, G.37, G.41, G.42, docs, red proofs); AC 7 annotated (scrim); H.43 pending (Task 8); not committed.
- 2026-11-30: `opener` pinned to 0.8.5 instead of 0.9.0 (owner decision: 0.9.0 pulls `url`, `idna` and ICU4X on Linux and Windows).
- 2026-11-30: code review handled (R1 and R2 by owner decision, R3–R16 and R18–R19 fixed, R17 documented, R20–R21 deferred, 8 dismissed plus 2 test items; AC 3, AC 5, D1, D2, D3 amended; red proofs RP1–RP19; not committed).
- 2026-11-30: H.43 passed on macOS (release build at `9d2e10b`) and the Linux VM; R21 closed (no click heard); Task 8 done; story done.
