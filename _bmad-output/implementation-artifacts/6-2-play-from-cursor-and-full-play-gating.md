---
baseline_commit: be5f588
---

# Story 6.2: Play from cursor and full Play gating

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to play from the cursor and see exactly why Play is disabled when it is,
so that I never start a song when something isn't ready (FR-24).

Source:
- `epics.md` › Epic 6, Story 6.2 (FR-24; UX-DR39, UX-DR40, UX-DR61; OQ-4). Later stories own: the readiness confirm (6.3), the countdown (6.4), STOP live, the locks and the live gamepad view (6.5), the interruption banner and Resume (6.6, Resume reuses this story's gating), the end card and A.1 (6.7).
- Story 6.1 (merged, `6-1-play-from-start-streams-the-song-to-the-switch.md`): the streamer, `WorkerCommand::Play { id, events, lead_us }`, `LinkSnapshot.play`, `play.rs` (`Playback`, `Facts`, `first_refusal`, `start_view`), `App::play_from_start`, `play_drain` in `logic`, `Block::Playing`, Play from start in slot 1. Its "Deferred" list hands this story: Play from cursor, full gating with fix lines, Cmd/Ctrl+Shift+Enter.
- UX: `EXPERIENCE.md:138` (Play disabled tooltip, Voice), `:139` (Play buttons copy), `:149, 234` (too-short), `:187–189` (Play from cursor, Play from start, Play gating), `:220–222` (not ready / link lost), `:263–270` (global shortcuts), `:477` (OQ-3/OQ-4 resolved); `DESIGN.md:401–406` (`button-play-primary`), `:426–430` (`button-disabled`), `:443–449` (big button), `:732` (bottom bar prose); mock `mockups/key-editor-staff.html:108–115` (`.big.primary`).
- Architecture: `ARCHITECTURE-SPINE.md` AD-15 (the app compiles; the streamer never edits a timeline), AD-16 (UI ↔ worker by messages only).
- Retro rules in force: E4-A4 (anti-flake), E4-A5 (release/STOP logic in `App::logic`), E5-A2 (new-crate check), E5-A3 (red proof that cannot go red), E5-A4 (every async result carries the id of its request), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.45):** the owner plays from the cursor on the Switch with OoT and checks the gating tooltips and the primary button's look. Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **Play from cursor in the bottom bar (UX-DR39).** In the reserved `play_cursor` slot (slot 0, 190×60 at `16 + 0 × (190 + 14)`): `button-play-primary` (`amber` fill, no border, `ink` foreground, `rounded.xl`, an amber glow `Shadow blur 16px amber-glow` behind it), the painted **▶** (`Symbol::Play`, 16 pt) at 22 pt from the left, 12 pt gap, "Play from cursor" (`button-lg`) over the cursor position as `m:ss` (`button-lg-sub` at 85 %, `song::clock`), e.g. "0:42".
   - **Disabled** look: `button-disabled` (`panel-raised` fill, 1 pt `rule-strong` border, `text-muted`, everything at 45 %, **no glow**), not focusable; the hover/pressed state layer only while enabled (as Play from start).
   - AccessKit: one `Role::Button` "Play from cursor" with the tooltip as its description.
   - The sub-line is the position Play from cursor will start from (D3): the cursor, or "0:00" when no played note starts at or after the cursor (**amended in review 2026-11-30:** also when the cursor is at or before the first played note, e.g. inside a leading rest: then the song's own timeline plays, AC 2).
2. **Compiles from that offset (UX-DR39, AD-15).** Play from cursor sends a timeline compiled from the cursor (D3): the fit's notes that start at or after the start position, shifted so that position is time 0, compiled with the current profile; `lead_us` is the profile's start lead as for Play from start. It goes through the same streamer, play ids, STOP, NAK and idle paths as Play from start (Story 6.1 AC 1, 3, 4, unchanged). Cursor at 0 (or before the first note) gives exactly the song's own timeline (`wire()` equal).
3. **Full gating (UX-DR40).** Both Play buttons are disabled when any of these holds: a LED not ok, a required firmware update pending, no song loaded, notes too short (`Song::too_short_count() > 0`), an invalid text score (D5), or playback in progress (Story 6.1's `Block::Playing`, or a STOP still to be resent). The tooltip of a disabled Play button names **only the first** blocking reason and its fix, in the order **Bridge › firmware update › Controller › Switch › playing › no song › updating › too-short notes › invalid score** (D4; **amended in review 2026-11-30**: the epic's Bridge › Controller › Switch › firmware order is replaced by the gate's own order from Story 4.8, where a required update outranks the Controller and Switch reasons because no STATUS is trusted then; `EXPERIENCE.md` updated), with the Voice-table strings (D6), e.g. "Play needs all three lights on." + "Switch: turn on Pro Controller Wired Communication, wake the Switch, check the cable.".
   - Listen and the preview stay available under every link, firmware, too-short and invalid-score reason (they keep their own rules: a song loaded and nothing playing, Story 5.11/6.1 D12).
   - Both buttons always show the same enabled/disabled state and the same disabled tooltip; the enabled tooltips differ (D6).
4. **Global shortcuts (UX-DR61).** Cmd/Ctrl+Enter triggers Play from cursor and Cmd/Ctrl+Shift+Enter Play from start, in every focus context (also while the gamepad panel has focus or a text field is focused), subject to the same gating: a blocked shortcut writes `play refused reason=<r> from=<cursor|start> trigger=shortcut` and does nothing else. Once Play acts on them their events are **consumed** at frame start (`Shortcut::keeps_event` false for both), so they never fake-click a focused button nor reach the gamepad. With a dialog open the shortcut is refused (`reason=dialog`; **amended in review 2026-11-30**: "a dialog" includes the Settings modal and the native file picker, and a click is refused the same way). A STOP in the same frame refuses it (`reason=stop`), as for the click.
5. **OQ-4 rule (Story 3.5).** Gating uses the decided rules through the LEDs, unchanged: Switch ok only while STATUS `console_ready` = 1 (the controller's 100 ms console-polling stall rule) and Controller `error` after 150 ms without a STATUS (`leds::STATUS_STALE_US`). A stale STATUS or `console_ready` = 0 disables both Play buttons with the Controller or Switch reason.
6. **Threads and ids (E4-A5, E5-A4).** Nothing new is asynchronous: the from-cursor compile runs synchronously in the click/shortcut handler (D3, a pure function of the loaded song, cheap: one Viterbi pass and one timing pass); the play id, the snapshot transitions in `play_drain` (`logic`) and the STOP retry are Story 6.1's, unchanged.
7. **Tests:**
   - **C.47** (`app/gui/tests/song_model.rs` `c47_*`, pure): `song::from_cursor` (D3): cursor 0 → `wire()` equal to the song's; for each bundled example and several cursors (a note onset, mid-note, between notes, after the last onset), the slice's pressed pitches equal the suffix of the full timeline's pressed pitches from the first note starting at or after the cursor, `too_short` stays empty, the first press is at `lead`-offset time from 0 (start position at time 0), events strictly increasing, last `NEUTRAL|END`; after the last onset → `None` (Play falls back to 0); `Song::score_errors` (D5) for a text score with an error and without.
   - **G.45** (`app/gui/tests/play_button_ui.rs`, `Drawn` harness): AC 1 (rect in slot 0, amber fill and glow, no border, ▶ shape, label/sub with a cursor time, enabled/disabled look with no glow, not focusable when disabled, AccessKit node "Play from cursor" with the tooltip), the label fits the slot at ppp 1–2; the pure tooltip table (D4/D6): one row per reason in order, each with its exact text (link fix lines from LEDs of each block, firmware line, too-short singular/plural, invalid score, playing, no song, updating), and "first reason wins" for every adjacent pair; copy banned-words check; `play.rs` still has no egui; `design_tokens.rs` gains the `button-play-primary` row (G.3).
   - **G.46** (`app/gui/tests/play_app.rs`, the app on a fake worker with an `ocb-sim` controller): AC 2–5 end to end: set the cursor (ruler click or the test hook), Play from cursor → the controller's `enqueued` equals `song::from_cursor(...)`'s `wire()` and `starts == [lead_us]`, `play requested … from=cursor from_us=<cursor> trigger=button …`; Cmd+Enter → Play from cursor, Cmd+Shift+Enter → Play from start (`trigger=shortcut`), also with the gamepad panel focused (no pad line, no DIRECT, the event consumed); a shortcut while blocked (no song, LEDs not ok) → `play refused reason=… trigger=shortcut`, nothing sent; a too-short tempo (raise the tempo on an example until `too_short > 0`) disables both buttons with the too-short tooltip and Listen stays enabled; a text score with an error loaded from disk → both disabled with the invalid-score tooltip, Listen enabled; Switch not ready (STATUS `console_ready` 0) → tooltip names the Switch with its fix line; both buttons share the disabled tooltip; cursor after the last note → plays from 0 (**amended in review 2026-11-30**: not in G.46, no test hook moves the cursor past the visible Roll; covered by C.47's `play_start_us` → 0 and `from_cursor` → `None`, the app path being Play from start's).
   - Changed rows: G.43 (Play from start now uses the shared view; its tooltip table follows D4/D6; `start_view` callers), G.44 (`play requested` line gains `from=start` and `trigger=button`), G.17 if `Block` strings change (they should not), G.18/G.19 node lists (a disabled "Play from cursor" Button exists without a song), G.25 tab counts where a test has a song and the gate open, the keyboard table test for `keeps_event` (G.?? in `keyboard.rs` tests), `bottom_bar.rs` G-tests that assert slot 0 is empty.
   - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
8. **Manual (owner; H.45, Switch + OoT).** See Dev Notes › H.45.
9. **Docs:** `docs/test-plan.md` rows C.47, G.45, G.46, H.45 (result cell empty) and the changed G.43/G.44/G.18/G.19 notes; `app/README.md` (Play from cursor, the shortcuts, the new `play` log fields, the gating order); `EXPERIENCE.md` Voice row for the Play tooltips updated to the implemented strings (marked draft) and a note that the firmware fix line names the `.uf2` steps until Epic 8's "Set up / Reflash…" exists.

## Dev Notes

### Decisions

- **D1 One Play entry.** `App::play_from_start()` becomes `App::play(from: PlayFrom, trigger: PlayTrigger)` with `PlayFrom::{Cursor, Start}` (`as_str` `cursor`/`start`) and `PlayTrigger::{Button, Shortcut}` (`button`/`shortcut`), both in `play.rs`. It re-checks the guards (`play_refusal`), builds the events (D3), then sends `WorkerCommand::Play` exactly as today (no worker change). Log lines (kind `play`): `requested id=<n> from=<cursor|start> from_us=<n> trigger=<t> events=<n> lead_us=<n> command=<…>`; `refused reason=<r> from=<f> trigger=<t>`. The click path keeps Story 6.1's order: acted on after `pad_input` + `pad_flush`, never in a STOP frame (`reason=stop`).
- **D2 Shortcuts.** `Shortcut::keeps_event` returns false for `PlayFromCursor` and `PlayFromStart` (consumed at frame start: egui would otherwise fake-click a focused button on Enter whatever the modifiers, `keyboard.rs:76–78`). The pad already leaves Cmd/Ctrl combos alone (`pad_route` → `PadCommand`), and once consumed the pad never sees the press. In `ui`, first pass only, after the pad's input and send (same place as the click): for each Play shortcut of `keys.shortcuts` (at most one Play per frame: the first wins; a click and a shortcut in the same frame → one Play, the click's), `stop_done` → `refused reason=stop`; `self.any_dialog_open()` → `refused reason=dialog`; else `self.play(from, PlayTrigger::Shortcut)`. Update the `keyboard.rs` module doc (the "Note for the Play stories" paragraph) and the routing table row. **Review 2026-11-30:** `dialog` covers the Settings modal and the file picker (`self.dialog.is_open()`) for both triggers. Accepted asymmetry: with the gamepad panel focused and a pad key held, a shortcut is refused `pad` (the buttons stay enabled), while a click first takes the focus and so releases the hold; Play shortcuts in the debug gallery are consumed with no line. A Play from cursor queued while a user preview stop is still on its way calls `cursor_taken()`, so that stop no longer moves the cursor (Play from start leaves the stop's cursor rule alone, second review).
- **D3 From the cursor (`song.rs`).** `pub fn from_cursor(song: &Song, from_us: u64, profile: &Profile) -> Option<Compiled>`: clone `song.fit`, keep the notes with `start_us >= from_us` (any status: dropped notes stay dropped in the compile), subtract `from_us` from each kept `start_us`, `pipeline::compile(&fit, profile)`; `None` when no kept note has a pitch and status other than `Dropped` (nothing to play). `NoteRef.index` keeps the fit index. `pub fn play_start_us(song: &Song, cursor_us: u64) -> u64`: `cursor_us` if a played note (pitch `Some`, status not `Dropped`) starts at or after it, else 0 (the preview's "cursor at the end → from the start" rule, generalised). `App::play(Cursor)`: `from_us = play_start_us(...)`; `from_us == 0` → the song's own `compiled.timeline` (no recompile); else `from_cursor(...)`, and if it returns `None` (should not happen after `play_start_us`) → from 0. The cursor is in song time (the Roll's and the preview's, `core::preview::tones` subtracts the modifier lead), the fit's `start_us` too, so no lead correction is needed. Why recompile rather than slice the compiled timeline: a slice would start mid-state (a held modifier or a released button of the previous note); compiling the suffix gives the first note its own modifier lead. **Amended in review 2026-11-30:** a suffix of a zero-too-short song can, in theory, get a too-short note: `compile` rounds each onset to a frame from the new time 0, so a gap can come out one frame shorter. Not seen on the bundled songs (C.47; the reviewer's probe: every example, tempos 50–150 %, 9 cursors per onset, 8 883 cases, none), so `App::play` refuses such a slice with `play refused reason=too_short` instead of sending it with a note dropped (the button gives no visible feedback in that case, only the line). `play_start_us` also returns 0 when the cursor is at or before the first played note (the song's own timeline, AC 2). Cost: one fingering pass + one timing pass on the UI thread at the click, no I/O (G.13 allows CPU work; measure a 2 000-note song once in the Debug Log).
- **D4 Order of reasons (`play::first_refusal`).** `Facts` gains `too_short: usize`, `score_errors: usize`. Order: (1) the gate's link/firmware block (`gate.play` other than `Playing`, already ordered Worker › NoBridge › BridgeNotReady › FirmwareUpdate › ControllerLink › SwitchNotReady by `gating::evaluate`) → `Blocked`; (2) playing: `active || gate == Some(Playing) || stop_pending` → `Busy`; (3) `!song` → `NoSong`; (4) `!current` → `Updating` (a load or recompile on its way: the too-short and error counts are of the old song); (5) `too_short > 0` → `TooShort`; (6) `score_errors > 0` → `InvalidScore`; (7) `pad` → `Pad`. **Amended in review 2026-11-30:** a STOP still to be resent (`stop_pending`) moved from (2) to just before `pad` (still `Busy`, "A song is playing."): nothing plays then, so the song reasons come first; `current` is also false while the BPM field holds a typed value other than the song's BPM (not yet committed), so a shortcut in the focused field is refused `updating` instead of playing the old tempo. Accepted (second review): while a typed BPM is pending both buttons show "Wait for the song to update."; a click on one only moves the focus, which commits the BPM, and a second click plays. **Change from 6.1:** "playing" moves before "no song"/"updating" (6.1: after) — while a song plays, "A song is playing." is the blocker the owner needs to read even when a tempo edit during the play (D9 of 6.1) is recompiling; the UX order does not place "during Play", and it is a gate `Block` evaluated with the link reasons. `Refused` gains `TooShort` (`too_short`), `InvalidScore` (`invalid_score`), `Dialog` (`dialog`).
- **D5 Invalid text score.** `Song` gains `pub score_errors: usize`: `text::parse(...).errors.len()` for a text score opened from disk (`from_bytes`), 0 for MIDI and examples (C.37 checks the examples parse clean); `with_settings`/`with_track` keep it. Every parser error counts, bar-length errors included (they are errors of the score; Story 9.2's editor shows them). Until Epic 9 there is no editor: the owner fixes the file in a text editor and opens it again. The song loads and previews its last valid parse as today (Story 5.7 D7); only Play is blocked. Add ` errors=<n>` at the end of the `song opened …` line (check the tests that match that line).
- **D6 Copy (draft, in `play.rs`, all in `COPY` for the banned-words check).**
  - Labels: `PLAY_CURSOR_LABEL = "Play from cursor"`; sub-line `song::clock(play_start_us)`; `PLAY_START_LABEL`/`PLAY_START_SUB` unchanged.
  - Enabled tooltips: Play from start `"Play the song on the Switch from the start."` (unchanged); Play from cursor `format!("Play the song on the Switch from {m:ss}.")` (`PLAY_CURSOR_TOOLTIP_PREFIX = "Play the song on the Switch from "`; the position appears in the tooltip too, `EXPERIENCE.md:187`).
  - Disabled (shared by both buttons), lines joined with `\n`:
    - link block: `"Play needs all three lights on."` + fix line `"<Label>: <fix>"` where `<Label>` is the LED named by the block (`Worker`, `NoBridge`, `BridgeNotReady` → `leds.pc_bridge`; `ControllerLink` → `leds.bridge_controller`; `SwitchNotReady` → `leds.switch`) and `<fix>` is that LED's first fix line (`led.tooltip.get(1)`) with its first letter lowercased; an LED with no fix line (e.g. "Waiting for the bridge.", "Checking…") → `"<Label>: wait a moment."` (`PLAY_FIX_WAIT = "wait a moment."`). The LED strings are the single source (no copy duplicated); e.g. `"Switch: turn on Pro Controller Wired Communication, wake the Switch, check the cable."`, `"Bridge: plug the bridge into your PC."`, `"Controller: check the three wires between the boards and that the controller is plugged into the Switch."`.
    - firmware: `"Play needs a firmware update."` + `leds::REQUIRED_FIX` (make it `pub`): `"Update both boards: hold BOOT, plug in, drag the matching .uf2 onto the RPI-RP2 drive."`. The Voice table's "Open Set up / Reflash… to update both boards." names a button that arrives with Epic 8; Epic 8 swaps the line.
    - playing: `"A song is playing."`; no song: `"Load a song to enable Play."`; updating: `"Wait for the song to update."` (unchanged).
    - too-short: `"N notes too short – slow down to play."` (en dash U+2013, `EXPERIENCE.md:138`), singular `"1 note too short – slow down to play."` (reuse `song::too_short_text(n)` + `" – slow down to play."`).
    - invalid score: `"Fix the score errors to enable Play."`.
  - No shortcut hint in the tooltips (not specified; Cmd vs Ctrl would need per-OS copy).
- **D7 View.** Replace `PlayStartView` with `PlayButtonView { enabled: bool, tooltip: String, sub: String }` (`BarView` loses `Copy`; keep `Clone`), `BarView { play_cursor, play_start, … }`; `play::button_view(from, refusal, gate_block, leds, play_start_us, too_short) -> PlayButtonView` (pure). **As built (review 2026-11-30):** `play::button(...) -> play::PlayButton` (owned strings) and `bottom_bar::PlayButtonView<'a>` (borrowed, `Copy`, built by the app each frame); 6.6 Resume reuses `play::first_refusal` and `play::button`. A gamepad hold (`Refused::Pad`) leaves both enabled with their own tooltip (6.1 D8 amendment); `Refused::Stop`/`Dialog` are never returned by `first_refusal`. `BottomBarOutput.play_cursor_clicked`; `bottom_bar::play_cursor_id()` (`Id::unique("bottom-bar-play-cursor")`); bottom-bar module doc: slot 0 is no longer empty.
- **D8 Widget.** `widgets::play_cursor_button(ui, rect, &PlayButtonView)`: enabled: glow first (`paint::paint_glow(painter, rect, theme::rounded::XL, theme::glow::PLAY_PRIMARY, theme::AMBER_GLOW)`), then the amber fill tinted by the state layer, no stroke; ▶ (`Symbol::Play`) and text in `ink`. Disabled: exactly Play from start's disabled look. Add `theme::components::button_play_primary { FILL = AMBER, FG = INK, RADIUS = rounded::XL, GLOW_COLOR = AMBER_GLOW, DISABLED_OPACITY = 0.45 }`. Play from start's widget takes `&PlayButtonView` too; its look and nodes must not change (G.43). Listen's look must not change (G.35). If "Play from cursor" with 22 + 16 + 12 pt plus the label exceeds the 190 pt slot at any ppp in G.45, stop and report (do not silently widen the slots: DESIGN fixes 190 min width and the layout from the mock).
- **D9 Preview.** Unchanged: Play (either) stops a running preview with `StopReason::Play` once the command is queued. Play from cursor reads `cursor_us` before that stop; `StopReason::Play` is not `by_user`, so the preview's stop leaves the cursor where it is.

### Where things go

- `app/gui/src/play.rs`: `PlayFrom`, `PlayTrigger`, `Facts` (+2 fields), `Refused` (+3), `first_refusal` (D4), `button_view` (D6/D7, replaces `start_view`), copy and `COPY`, `requested_line`/`refused_line` (D1).
- `app/gui/src/song.rs`: `score_errors`, `from_cursor`, `play_start_us` (D3, D5), `opened` line.
- `app/gui/src/leds.rs`: `pub const REQUIRED_FIX` (and nothing else).
- `app/gui/src/app.rs`: `play(from, trigger)`, `play_refusal` with the new facts, the two button views, the click and shortcut handling (D1, D2).
- `app/gui/src/ui/keyboard.rs`: `keeps_event`, module doc.
- `app/gui/src/ui/bottom_bar.rs`, `widgets.rs`, `theme.rs`, `main_screen.rs`: D7, D8.
- Tests: `song_model.rs` (C.47), `play_button_ui.rs` (G.45 + G.43 edits), `play_app.rs` (G.46 + G.44 edits), `design_tokens.rs` (G.3 row), `keyboard.rs`, `bottom_bar.rs`, `a11y.rs`/`main_screen.rs` (G.18/G.19 lists), G.25 where needed.

### Existing code to reuse (read before writing)

- `play.rs` whole file (Story 6.1): `first_refusal`, `start_view`, the line builders, `COPY`.
- `app.rs:1186–1320` (`preview_allowed`, `song_current`, `play_refusal`, `play_start_view`, `play_from_start`, `play_drain`, `play_worker_gone`), `:2390–2420` (click handling after `pad_flush`), `gate()` `:1621`.
- `song.rs`: `build_with` (`:317`, the fit + compile chain), `from_bytes` (`:412`, `text::parse` returns `errors`), `clock` (`:468`), `too_short_text` (`:696`), `too_short_count`.
- `core::pipeline::{compile, Fit, FitNote, FitStatus}`; `core::preview::tones` (song time = timeline time − modifier lead).
- `leds.rs`: `Led.tooltip` (line 0 detail/tip, then fixes), `Leds::{pc_bridge, bridge_controller, switch}`, `Led.label`, `NOT_READY_FIX`, `NO_ANSWER_FIX`, `NOT_FOUND_FIX`, `STATUS_STALE_US`.
- `gating.rs`: `Block`, `evaluate` (links/firmware order), `Block::Playing` (6.1).
- `widgets::play_start_button` (`:791`), `listen_button`, `button_sense`, `ButtonState`, `paint::paint_glow`, `paint::paint_focus_ring`, `symbols::Symbol::Play`; gallery "Play 16" glow sample (`gallery.rs:471–477`).
- `keyboard.rs`: `Shortcut`, `keeps_event`, `frame_route`, `frame_start`, `pad_route`.
- Tests: `play_button_ui.rs` (G.43 `Drawn`, `slot`, `screen`), `play_app.rs` (G.44 `rig`, `until_ready`, `load_example`, `click_play`, `wire`, `until_idle`, `pump`), `song_edit_app.rs` (tempo edits, waiting for the recompile), `gamepad_keys_app.rs` (focusing the pad, key events with modifiers), `keyboard.rs` tests (route table), `status_app.rs`/`leds.rs` (STATUS `console_ready` 0 and stale STATUS via the fake controller).

### What must keep working

- Story 6.1 end to end (G.44): Play from start streams, Esc stops, NAK abandons, tempo recompiles, the preview stops on Play, idle via `logic` only, a click releases a pad hold first.
- STOP/Esc (G.20, G.26); Space/Listen (G.35–G.37) — Space is not touched; Cmd+Space rules unchanged.
- Cmd/Ctrl+O (Open) stays consumed; Save/Undo/Redo stay left in the input.
- The gamepad keys (G.21–G.24, Story 4.9): plain Enter (no Cmd) is still the pad's ↵ while the panel has focus.
- G.25 tab counts with no song (both Play buttons disabled → not focusable).
- `ocb-core` untouched (C.4): `from_cursor` lives in the GUI crate's `song.rs` and only calls `pipeline::compile`.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 button | G.45 rect/look/glow/▶/label/sub/disabled/AccessKit; H.45 eye check |
| 2 from cursor | C.47 slice vs full timeline; G.46 controller `enqueued == from_cursor(...).wire()`, `from_us` in the line; H.45 by ear |
| 3 gating | G.45 tooltip table + order; G.46 too-short, invalid score, Switch not ready, shared tooltip, Listen enabled; H.45 tooltips on hardware |
| 4 shortcuts | G.46 Cmd+Enter / Cmd+Shift+Enter, with pad focus, blocked → refused; keyboard table test (`keeps_event`) |
| 5 OQ-4 | G.46 `console_ready` 0 → Switch reason; G.45 table rows from LEDs built with a stale STATUS (Controller reason) |
| 6 threads/ids | G.44 unchanged (idle via `logic`), G.46 play ids in the lines |
| 8 manual | H.45 |

### H.45 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru`, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT with the ocarina out in free play; the agent reads `~/Library/Logs/Bonooru/bonooru.log` (this run's lines after its `start` line). Steps: (1) no song: both Play buttons disabled, tooltip "Load a song to enable Play."; Listen disabled. (2) Load "Ode to Joy": Play from cursor (amber, glow, ▶, "0:00") enabled; eye check against `mockups/key-editor-staff.html`. (3) Click the ruler mid-song (e.g. ~0:08): the sub-line follows; press Play from cursor: the song plays from that point to the end on the ocarina; log `play requested … from=cursor from_us=<n> trigger=button`, `play idle … reason=done`. (4) Cmd+Enter: plays from the cursor again; Esc stops it. (5) Cmd+Shift+Enter: plays from the start; Esc. (6) Click the gamepad panel (Keys active), Cmd+Enter: plays from the cursor, no pad press on the Switch; Esc. (7) Raise the tempo until "N notes too short" shows: both disabled with "N notes too short – slow down to play."; Listen still works; reset the tempo. (8) Switch's Wired Communication Off (or undock-equivalent): both disabled, tooltip "Play needs all three lights on." + "Switch: turn on Pro Controller Wired Communication, …"; turn it back On. (9) Optional: open a text score with an error (`app/examples`-style file with a bad token): "Fix the score errors to enable Play.".

### Anti-flake (E4-A4)

- App tests: bounded polls on log lines and snapshot fields (Story 6.1's `pump`), `yield_now`, high `max_steps`; time references before the action; assert on sets of lines, not cross-thread order. The fake controller plays in fake time: advance until `PLAYBACK_DONE`.
- Keyboard events in kittest: build `Event::Key` with `modifiers: Modifiers::COMMAND` (and `SHIFT`), `physical_key: Some(Key::Enter)`; the same helper as `gamepad_keys_app.rs`.

### E4-A5

No new release or STOP logic: the playback state still moves only in `play_drain` (`logic`), the STOP retry too. Play is started from `ui` input (click, shortcut) as in 6.1; the G.44 source assertion must still hold (only `play_drain` calls `Playback::observe`).

### E5-A2 (new dependencies)

No new crate expected: everything uses `ocb-core`, `egui` and std already in the GUI crate. Expected `Cargo.lock` diff: none. The dev agent records the actual diff here.

### Previous story intelligence (6.1)

- Every async result carries an id (play id in command and snapshot); the app compares ids, never counts events.
- Reasons as a pure function (`first_refusal`) with a table test made review cheap; extend the table, keep one function.
- The click is acted on after `pad_input` + `pad_flush` (a click that took focus from the panel released its hold first); keep the shortcut in the same place.
- Disabled-look tests must compare against the faded colours (red proof U4 in 6.1 went green first because the painter fades every colour to 45 %).
- `cargo fmt` reflows code: take red-proof patterns from the formatted source; the script refuses a pattern that does not match exactly once.
- New Buttons that exist with no song change the G.18/G.19 lists; disabled buttons are not focusable (G.25).
- G.44 CI on Windows: CRLF-safe source checks; fake ticks of 25 ms and a 90 s bound only for stuck waits.
- Deprecated `ui.id()`: use `ui.scope_id()`.

### Git intelligence (last commits)

`be5f588` merged 6.1 (PR #73); `6537fea` G.44 CI fix (CRLF, tick speed); `45cf262` third review fixes (shutdown STOP). Files most touched: `app/gui/src/app.rs`, `play.rs`, `services/src/worker.rs`, `gui/tests/play_app.rs`. No dependency change in Epic 6 so far.

### Latest tech information

No library change: egui/eframe and kittest stay at the pinned versions (`app/gui/Cargo.toml`); `Modifiers::command` is Cmd on macOS and Ctrl elsewhere (already used by `keyboard::shortcut`). Toolchain 1.100.0 (`app/rust-toolchain.toml`).

### Deferred, not in this story

The readiness confirm (6.3) and the countdown (6.4) slot in between the click/shortcut and `WorkerCommand::Play` (keep `App::play` the single entry so 6.3 can wrap it); STOP live look, the locks during play and the live gamepad view (6.5); Resume (6.6) reuses `first_refusal`/`button`; showing the score errors in the app (Epic 9 editor); the "Set up / Reflash…" fix line (Epic 8).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure; untouched), `ocb-services` (untouched in this story), `ocb-audio`, `ocb-app` (`gui/`), `ocb-sim` (test-only), `tools/*`. Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.2; FR-24; UX-DR39, UX-DR40, UX-DR61; OQ-4]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:138–139, 149, 187–189, 220–222, 234, 263–270, 477]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:401–449, 732; mockups/key-editor-staff.html:108–115]
- [Source: _bmad-output/implementation-artifacts/6-1-play-from-start-streams-the-song-to-the-switch.md (D6–D13, Deferred)]
- [Source: app/gui/src/play.rs, app.rs, song.rs, leds.rs, gating.rs, ui/keyboard.rs, ui/bottom_bar.rs, ui/widgets.rs, ui/theme.rs; app/core/src/pipeline/timing.rs, preview.rs]

## Tasks / Subtasks

- [x] Task 1: Model (AC 2, 3, 5): `song::from_cursor`, `play_start_us`, `score_errors` (+ opened line), `play.rs` facts/refusals/order/view/copy, `leds::REQUIRED_FIX` pub; C.47 and the G.45 table part
- [x] Task 2: App (AC 2–4, 6): `App::play(from, trigger)`, both views, shortcuts consumed and acted on, lines (D1, D2)
- [x] Task 3: UI (AC 1): `button_play_primary` theme, `play_cursor_button`, bottom bar slot 0, Play from start on the shared view; G.45 look part, G.3 row
- [x] Task 4: G.46 and the changed rows (G.43, G.44, G.18/G.19, G.25, keyboard, bottom bar)
- [x] Task 5: Docs (test-plan C.47/G.45/G.46/H.45 and notes, README, EXPERIENCE), red proofs with `tools/red-proof.sh`, all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

- E5-A2: no new crate; `app/Cargo.lock` diff: none.
- D3 cost: `song::from_cursor` on a 2 000-note text score from note 10: 0.39 ms per call in a release build (4.3 ms in a debug build), measured with a throwaway test (not committed).
- G.19 `g19_drawn_geometry`: the "nothing drawn and no node in the Play from cursor slot" check is removed on purpose (the slot is filled now); a removed check has nothing to red-proof, the rest of the test is unchanged. G.18/G.19 button lists gain the disabled "Play from cursor" on purpose.

Red proofs with `tools/red-proof.sh`, rerun on the code after the review fixes: the full spec (35 proofs plus R1–R4 for the review fixes; 37 of 39 as expected, `.rs` checksums matched), then a second spec for the two that were not: P6 (its pattern changed with the dialog fix: ERROR, not found) and R4 (GREEN: every bundled example starts with a note at 0, so the before-the-first-note rule was unobservable there; a new test `c47_cursor_before_the_first_note` with a leading rest now goes red), plus M3 again on the final `play_start_us`; 3 of 3 as expected; then P5, P6 and P10 on `g46_blocked_shortcut_is_refused` after it gained the file-picker case (3 of 3); then P11 after the second review added a click with the picker open (1 of 1; the extra assertion comes after the ones P5, P6 and P10 failed at). The rows below are the final ones (line numbers of earlier rows can be off by a few lines after that test edit). No proof had to be declared un-reddable among the tests. P4 is K1's mutation run against G.46: with the Play shortcuts left in the input, Cmd+Enter fake-clicks the focused Play from start button.

Review fixes without a test (E5-A3, declared): (a) the too-short safety net in `App::play` for a from-cursor slice: no input that triggers it is known (the reviewer's probe of 8 883 cases on the examples found none), so a test cannot reach it; the alternative is the D3 note and the `play refused reason=too_short` line; (b) `cursor_taken()` when a Play is queued during a pending user preview stop: needs the audio thread's stop report to arrive after the Play in a fake-audio run, an order the fake backend does not let a test hold; the code is one line next to the existing `preview_stop(StopReason::Play)`. The file picker as a dialog is tested (G.46, a picker that never answers; P10).

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| M1 | red | RED | ok | failed: c47_from_cursor; assertion `left == right` failed: Ode to Joy (at gui/tests/song_model.rs:645:9) |
| M2 | red | RED | ok | failed: c47_from_cursor; Ode to Joy from 9600000: first press at 9616667 µs, want ~16667 (at gui/tests/song_model.rs:702:13) |
| M3 | red | RED | ok | failed: c47_from_cursor; assertion `left == right` failed (at gui/tests/song_model.rs:712:9) |
| M4 | red | RED | ok | failed: c47_score_errors; assertion `left == right` failed (at gui/tests/song_model.rs:728:5) |
| M5 | red | RED | ok | failed: c47_score_errors; assertion `left == right` failed (at gui/tests/song_model.rs:736:5) |
| M6 | red | RED | ok | failed: c37_text_and_lines; assertion `left == right` failed (at gui/tests/song_model.rs:257:5) |
| U1 | red | RED | ok | failed: g45_play_cursor_look; the glow under the fill (at gui/tests/play_button_ui.rs:349:5) |
| U2 | red | RED | ok | failed: g45_play_cursor_look; the amber fill (at gui/tests/play_button_ui.rs:329:5) |
| U3 | red | RED | ok | failed: g45_play_cursor_look; the painted ▶ (at gui/tests/play_button_ui.rs:370:5) |
| U4 | red | RED | ok | failed: g45_play_cursor_disabled; assertion failed: flat.iter().any(\|f\| (at gui/tests/play_button_ui.rs:393:5) |
| U5 | red | RED | ok | failed: g45_play_cursor_disabled; assertion failed: h.state().out.play_cursor_clicked (at gui/tests/play_button_ui.rs:408:5) |
| U6 | red | RED | ok | failed: g45_label_fits; 1: the label overflows the slot (at gui/tests/play_button_ui.rs:424:9) |
| T1 | red | RED | ok | failed: g3_listen_tokens; assertion `left == right` failed (at gui/tests/design_tokens.rs:1577:9) |
| U7 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: Some(Playing), song: false, current: false, too_short: 3, score_errors: 2, active: true, pad: true, stop_pending: true } (at gui/tests/play_button_ui.rs |
| U8 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: None, song: true, current: true, too_short: 3, score_errors: 2, active: false, pad: true, stop_pending: false } (at gui/tests/play_button_ui.rs:622:9) |
| U9 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: None, song: true, current: true, too_short: 0, score_errors: 2, active: false, pad: true, stop_pending: false } (at gui/tests/play_button_ui.rs:622:9) |
| U10 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: Some(Worker), song: false, current: false, too_short: 3, score_errors: 2, active: true, pad: true, stop_pending: true } (at gui/tests/play_button_ui.rs: |
| U11 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed (at gui/tests/play_button_ui.rs:651:5) |
| U12 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: Some(FirmwareUpdate { controller_proto: 2, app_proto: 1 }), song: false, current: false, too_short: 3, score_errors: 2, active: true, pad: true, stop_pe |
| U13 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: Some(SwitchNotReady), song: false, current: false, too_short: 3, score_errors: 2, active: true, pad: true, stop_pending: true } (at gui/tests/play_butto |
| U14 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed (at gui/tests/play_button_ui.rs:635:17) |
| G1 | red | RED | ok | failed: g43_play_start_look; assertion failed: flat.iter().filter(frame).any(\|f\| (at gui/tests/play_button_ui.rs:147:5) |
| B1 | red | RED | ok | failed: g19_accesskit; assertion `left == right` failed: STOP is the only button besides the gamepad's (at gui/tests/bottom_bar.rs:481:9) |
| B2 | red | RED | ok | failed: g18_modal_on_mismatch; assertion `left == right` failed (at gui/tests/firmware_app.rs:276:5) |
| K1 | red | RED | ok | failed: g26_shortcuts g26_rule_table; assertion `left == right` failed: Enter Modifiers { command: true } (at gui/tests/keyboard.rs:374:9) |
| K2 | red | RED | ok | failed: g25_modifiers_and_consumption; assertion `left == right` failed: Enter Modifiers { mac_cmd: true, command: true } stays in the input (Cmd+Enter: consumed) (at gui/tests/gamepad_keys_app.rs:998:9) |
| P1 | red | RED | ok | failed: g44_play_from_start_streams_the_song; ["requested id=1 from=start from_us=0 via=button events=67 lead_us=500000 command=queued", "start id=1 port=/dev/cu.usbmodem2101 events=67 prefill=67 credit=512 lead_us=500000", "end id=1 reason=done  |
| P2 | red | RED | ok | failed: g46_play_from_cursor_streams_from_the_cursor; assertion `left == right` failed: the song from the cursor, exactly (at gui/tests/play_app.rs:622:9) |
| P3 | red | RED | ok | failed: g46_shortcuts_play_from_cursor_and_from_start; 2: ["requested id=1 from=cursor from_us=3000000 trigger=shortcut events=56 lead_us=500000 command=queued", "start id=1 port=/dev/cu.usbmodem2101 events=56 prefill=56 credit=512 lead_us=500000", "end i |
| P4 | red | RED | ok | failed: g46_shortcuts_play_from_cursor_and_from_start; 3: ["requested id=1 from=cursor from_us=3000000 trigger=shortcut events=56 lead_us=500000 command=queued", "start id=1 port=/dev/cu.usbmodem2101 events=56 prefill=56 credit=512 lead_us=500000", "end i |
| P5 | red | RED | ok | failed: g46_blocked_shortcut_is_refused; ["refused reason=blocked from=cursor trigger=button", "refused reason=no_song from=start trigger=button"] (at gui/tests/play_app.rs:768:5) |
| P6 | red | RED | ok | failed: g46_blocked_shortcut_is_refused; ["refused reason=blocked from=cursor trigger=shortcut", "refused reason=no_song from=start trigger=shortcut", "requested id=1 from=cursor from_us=0 trigger=shortcut events=67 lead_us=500000 command=qu |
| P7 | red | RED | ok | failed: g46_too_short_and_invalid_score_disable_play; assertion `left == right` failed (at gui/tests/play_app.rs:799:5) |
| P8 | red | RED | ok | failed: g46_too_short_and_invalid_score_disable_play; assertion `left == right` failed (at gui/tests/play_app.rs:809:5) |
| P9 | red | RED | ok | failed: g46_switch_not_ready_names_the_switch; assertion `left == right` failed (at gui/tests/play_app.rs:847:5) |
| P10 | red | RED | ok | failed: g46_blocked_shortcut_is_refused; ["refused reason=blocked from=cursor trigger=shortcut", "refused reason=no_song from=start trigger=shortcut", "refused reason=dialog from=cursor trigger=shortcut", "requested id=1 from=start from_us=0 |
| P11 | red | RED | ok | failed: g46_blocked_shortcut_is_refused; ["refused reason=blocked from=cursor trigger=shortcut", "refused reason=no_song from=start trigger=shortcut", "refused reason=dialog from=cursor trigger=shortcut", "refused reason=dialog from=start tr |
| S1 | red | RED | ok | failed: g42_esc_close_focus_and_space; timed out waiting for the stop line; settings ["loaded song_rail=false countdown_s=3 preview_volume=80"] profile ["loaded name=\"OoT Switch 2\" game_version=\"1.1.1\" schema=2 source=bundled file=-",  |
| R1 | red | RED | ok | failed: g46_shortcut_in_the_bpm_field_and_with_esc; ["requested id=1 from=cursor from_us=0 trigger=shortcut events=67 lead_us=500000 command=queued", "start id=1 port=/dev/cu.usbmodem2101 events=67 prefill=67 credit=512 lead_us=500000"] (at gui/tests/p |
| R2 | red | RED | ok | failed: g46_shortcut_in_the_bpm_field_and_with_esc; ["refused reason=updating from=cursor trigger=shortcut", "requested id=1 from=cursor from_us=0 trigger=shortcut events=67 lead_us=500000 command=queued", "waiting id=1 reason=stopping port=/dev/cu.usb |
| R3 | red | RED | ok | failed: g45_gating_order_and_tooltips; assertion `left == right` failed: Facts { gate: None, song: true, current: true, too_short: 0, score_errors: 0, active: false, pad: true, stop_pending: true } (at gui/tests/play_button_ui.rs:622:9) |
| R4 | red | RED | ok | failed: c47_cursor_before_the_first_note; assertion `left == right` failed: cursor 1 (at gui/tests/song_model.rs:732:9) |

- CI (PR #74, push run, macOS, 2026-11-30): first run failed in `settings_app.rs::g42_esc_close_focus_and_space` (an older test reading the log sink without waiting for the log thread: a race, not touched by this story); the one rerun failed in `play_app.rs` (`g44_play_from_start_streams_the_song` and `g46_play_from_cursor_streams_from_the_cursor`: `abandoned detail=ControllerAborted`, the fake controller ended the piece because the real-time worker fell behind the test's fake clock with six more streaming rigs in parallel). Fix: the `play_app.rs` rigs take a static lock, so its tests run one at a time; that alone still failed once on macOS (`g46_play_from_cursor…` `ControllerAborted`: the fake controller applies one event per tick and aborts LATE when an event is later than one report period, and the worker's few port services per 25 ms clock step on a slow runner let that happen), so `pump` now also ticks the fake controller at the new time after each clock step while a piece plays (at most 8 ticks, nothing sent by the test). Local stress: 8 copies of the binary in parallel, 8 × 13 green. The G.42 race failed again on the next macOS run, so `g42_esc_close_focus_and_space` now waits for its `stop requested source=esc dialog=open` line (E4-A4) instead of reading the sink once; red proof S1. A timing flake cannot be red-proofed (E5-A3); the alternative is the CI runs on all three OSes after the fix.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `play.rs`: `PlayFrom`, `PlayTrigger`, `Facts` (+`too_short`, `score_errors`), `Refused` (+`TooShort`, `InvalidScore`, `Dialog`), `first_refusal` in the D4 order (playing moved before no song/updating), `link_fix_line` (the named LED's first fix, lowercased; "wait a moment." without one), `off_tooltip`, `button` (replaces `start_view`), copy in `COPY`, `requested_line`/`refused_line` with `from=` and `trigger=`.
- `song.rs`: `from_cursor` (fit suffix shifted to 0, recompiled), `play_start_us`, `Song::score_errors` (text scores from disk; kept by settings and track recompiles), `song opened … errors=<n>`. `leds::REQUIRED_FIX` is public.
- App: `App::play(from, trigger)` is the one entry for both buttons and both shortcuts; the shortcuts are consumed at frame start (`keeps_event`), acted on after the pad's input and send, one Play per frame (click first), refused `stop` in a STOP frame and `dialog` with a dialog open.
- UI: `theme::components::button_play_primary`, `widgets::play_cursor_button` (glow, amber, ▶) sharing `big_play_button` with Play from start (look and nodes unchanged, G.43 green); `PlayButtonView<'a>` (enabled, tooltip, sub) for both; slot 0 filled.
- Tests: C.47 (2 tests), G.45 (4 tests), G.46 (5 tests); changed G.43, G.44, G.18, G.19, G.25, G.26, C.37, G.3. Full workspace: fmt, clippy `-D warnings`, all tests green.
- Not tested in the app: the cursor after the last note (Play from cursor then plays from 0): no test hook sets the cursor past the visible Roll; covered by C.47 (`play_start_us` → 0, `from_cursor` → `None`) and the code path is the Play from start one.

- Code review (fresh subagent, gds-code-review, 2026-11-30): 0 high, 3 medium, 8 low. Fixed: M1 (a from-cursor slice with a too-short note is refused, not sent; D3 rationale corrected), M2 (a typed, uncommitted BPM counts as updating: Cmd+Enter in the BPM field is refused), M3 (AC 3 order amended to the gate's Bridge › firmware › Controller › Switch; EXPERIENCE and README aligned), L4 (cursor at or before the first note plays the song's own timeline; new C.47 test), L5 (a pending STOP retry after the song reasons), L6 (`cursor_taken()` on a queued Play), L7 (the file picker counts as a dialog for both triggers; the pad-hold asymmetry of the shortcut documented in D2), L8 (G.46: BPM field and Esc+Cmd+Enter in one frame; AC 7 scope for "cursor after the last note" amended), L9 (test-plan G.19/G.25/G.26/H.45, EXPERIENCE, README), L10 (D7 as built). Accepted: L11 (shortcuts in the debug gallery give no line), L8's stale-STATUS row (AC 5 is measured by G.14's staleness boundary and G.17 plus G.46's `console_ready` case, the fix strings by G.46's real Switch LED).
- Second code review (fresh subagent, fix commit only, 2026-11-30): 0 high, 0 medium, 5 low. Fixed: L2 (`cursor_taken()` only for Play from cursor), L3 (AC 1 sub-line amended for a cursor before the first note), L4 (G.46: a click with the picker open is refused `dialog`, proof P11). Accepted and noted: L1 (a click while a typed BPM is pending commits it and the next click plays; D4), L5 (the too-short slice refusal gives no visible feedback; D3).

### File List

- app/gui/src/play.rs
- app/gui/src/song.rs
- app/gui/src/leds.rs
- app/gui/src/app.rs
- app/gui/src/ui/keyboard.rs
- app/gui/src/ui/bottom_bar.rs
- app/gui/src/ui/main_screen.rs
- app/gui/src/ui/theme.rs
- app/gui/src/ui/widgets.rs
- app/gui/tests/play_button_ui.rs
- app/gui/tests/play_app.rs
- app/gui/tests/song_model.rs
- app/gui/tests/design_tokens.rs
- app/gui/tests/bottom_bar.rs
- app/gui/tests/firmware_app.rs
- app/gui/tests/gamepad_keys_app.rs
- app/gui/tests/keyboard.rs
- app/README.md
- docs/test-plan.md
- _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md
- _bmad-output/implementation-artifacts/6-2-play-from-cursor-and-full-play-gating.md
- _bmad-output/implementation-artifacts/sprint-status.yaml

## Change Log

- 2026-11-30: Story 6.2 created (ready-for-dev).
- 2026-11-30: Story 6.2 implemented (Play from cursor, full gating with fix lines, shortcuts, C.47, G.45, G.46, H.45 row); status review.
- 2026-11-30: Code review fixes (AC 3 order, AC 4 dialog, AC 7 G.46 scope, D2, D3, D4, D7 amended; see Completion Notes).
- 2026-11-30: Second review fixes (AC 1 sub-line amended; D2, D3, D4 notes).
- 2026-11-30: H.45 PASS on the Switch (owner); H.45 step 7 uses a score with ~70 ms notes for too-short; status done.
