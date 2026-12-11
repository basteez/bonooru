---
baseline_commit: 67af5cb
---

# Story 6.5: Playing state and live gamepad view

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to see where the song is and what is being pressed while it plays,
so that I can follow along and trust what the console is receiving.

Source:
- `epics.md` › Epic 6, Story 6.5 (UX-DR38, UX-DR44). Later stories own: the interruption banner, STOP on a lost link and Resume (6.6), the end card and A.1 (6.7).
- Owner, H.44 bench (Story 6.1): the red playhead does not move during a Switch play. Making it follow the play live is the main visible outcome of this story.
- Story 6.4 (merged, `6-4-countdown.md`): `App::busy()` (countdown or play not idle) already drives STOP live, the gamepad block (`Block::Playing`), the song panel drawn disabled with its edits/track/Open… ignored, and the note view's Open…, example chips, ▶/■/Retry and ruler cursor ignored. This story adds the live view, the playhead from STATUS, and the remaining UX-DR44 locks (drop, Cmd/Ctrl+O, the gear).
- Deferred items assigned to 6.5 by earlier stories (each decided below, "Deferred items"):
  - 6.1 Deferred / D9: locking the song panel during a play (UX-DR44).
  - 6.1 review 1 L14: a hung controller with the port open keeps the play active until STOP.
  - 6.1 review 2 L8: the play ends when STOP is sent, not ACKed, so the gate reopens while the session is still `Stopping` (a Play then waits up to 500 ms; the gamepad's first press may be dropped `stopping`).
  - 6.2 / 6.3 / 6.4 Deferred: the live gamepad view, the "Locked · live view" chip, lit keys and caption, the playhead, the note view read-only during Play, drop/Open… ignored and the gear disabled during Play.
- UX: `EXPERIENCE.md:141` (gamepad hint while playing "until Story 6.5's live view"), `:174` (the Roll follows the playhead during preview and Play), `:187` (Virtual gamepad: during countdown and Play locked, `chip-locked`, live visualizer from the compiled timeline at the interpolated time), `:197` (Song panel during Play: locked; note view read-only, scroll allowed; drop and Open… ignored, Cmd/Ctrl+O disabled), `:244` (Playing state row), `:426` (STATUS `now_us`: interpolate locally from the last `now_us` plus elapsed time, resync on each STATUS, 0 during the lead; the visualizer reads the timeline at the same time), `:429` (`NAK BUSY` should not happen); `DESIGN.md:308–310` (`playhead`: ember 2 px), `:367–370` (`gamepad-control-lit`: amber fill, ink foreground, amber-glow), `:396–400` (`chip-locked`: well fill, text-muted, 1 px rule-strong border, rounded.full), `:623` (amber = lit keys while playing), `:675` (glow on lit gamepad buttons: rounded rects and circles; the D-pad arms as rects, Home its bounding rounded rect), `:726`, `:729` (Lit-key visualizer: chip "Locked · live view", lit controls, caption "Now: Y + D↑ (C5)"); mock `mockups/directions-oot-2026-11-20.html` direction 3 › "Secondary state · countdown with STOP live and the gamepad as visualizer" (`.ph em.locked` 11.5 px, padding 2/8, radius 10; lit Y and D↑ with `feGaussianBlur stdDeviation=3`; the caption under the pad "Lights up with what the Switch receives. Now: Y + D↑ (C5).").
- Protocol: `docs/link-protocol.md:128` (STATUS mode IDLE/DIRECT/PLAYING), `:398` (a STATUS covers START once its `last_seq` covers the START frame), `:409` (STATUS `now_us`: µs since t0, 0 when IDLE or during the lead).
- Architecture: AD-15 (the timeline is the contract; the firmware has no notion of tempo), AD-16 (UI ↔ worker by messages only), AD-19 (the mode comes from STATUS).
- Retro rules in force: E4-A4 (anti-flake: a fake-clock test advances the fake clock while waiting, never waits in real time for a fake-clock event; 6.4 G.51 CI lesson), E4-A5 (release/STOP logic in `App::logic`), E5-A2 (new-crate check), E5-A3 (a red proof that cannot go red is declared), E5-A4 (every async result carries the id of its request: here the STATUS that moves the playhead names the play it belongs to), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.48):** the owner checks the live playhead, the Roll following, the lit keys and caption, and the locks on the Switch with OoT. Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **The STATUS clock names its play (E5-A4, D1).** The worker stamps the running play with the last STATUS it may use: `ActivePlay.clock: Option<PlayClock { now_us, rx_us }>` is set only from a STATUS with mode PLAYING that arrived while that play's streamer runs and after the session saw a STATUS cover the play's START (`Session::start_covered()`); it is `None` before. A STATUS of an earlier play therefore never lands on a later play's id. The first stamp of each play writes one line `play clock id=<n> now_us=<first now_us> port=<p>`.
2. **Playhead and time (UX-DR44, D2, D3).** While a play is not idle (requested, playing, stopping, settling) the note view's playhead and header time show the song position of the play: `from_us + max(0, t − song_offset_us)`, where `t` is the play's timeline time and `song_offset_us` the timeline's modifier-lead offset (`pipeline::song_offset_us(profile)` at the click). `t` = 0 while there is no stamp or the stamp's `now_us` is 0 (the lead); else `now_us + elapsed`, elapsed being (snapshot `now_us` − `rx_us`) + UI time since the snapshot arrived, capped at 150 ms (`LIVE_HOLD_US`: a silent controller freezes the playhead, it never runs on). Each new STATUS resyncs it. Only a stamp whose id equals the app's play id is used. While stopping/settling the last shown position is held. When the play is idle again the playhead is the cursor (unchanged; the cursor does not move in this story).
3. **The Roll follows (UX-DR44).** The Roll pages to keep the play's playhead in view exactly as for the preview (Story 5.11: when it leaves the visible span, the view pages so it sits 10 % in; not in a frame where the user scrolls or zooms). Vertical scroll stays free; the ruler click stays ignored (6.4).
4. **The live gamepad view (UX-DR38, D4, D5).** While busy (a countdown or a play not idle), the gamepad panel shows the chip "Locked · live view" (`chip-locked`) in the chip slot; every control the timeline presses at `t` is drawn `gamepad-control-lit` (amber fill, ink letter or symbol, amber glow `Shadow blur 6px`, from the mock's σ = 3); a stick whose value is off centre is drawn lit with its knob at that value; unlit controls keep their look with no hover or pressed tint; the caption under the tab reads "Lights up with what the Switch receives."; the slot of the inline hint (under the legend, under the grid in the compact variant) shows "Now: <controls> (<note>)" with the controls joined by " + " (buttons first, then the D-pad, then the stick: "Y + D↑", "X + D↓ + S↑") and the pitch of the note being pressed, ↑ ↓ ♯ painted, or "Now: –" when nothing is pressed. AccessKit: the chip a `Label` node "Locked · live view", the caption line a `Label` node "Now: Y + D-pad up (C5)" (words, no symbol characters). The panel accepts no input: the gate already blocks it (`pad ignored … reason=playing`), nothing is sent. Same in both variants. **Review 2026-12-03:** the controls and the "Now:" line show the timeline at `t` only while the play is requested or playing; once STOP is asked for (stopping, settling) nothing is lit and the line reads "Now: –" (the controller is neutral), while the playhead holds (AC 2).
5. **Locks while a play is not idle (UX-DR44, D6).** STOP live, the song panel locked, the note view read-only with scroll allowed (all from 6.4, kept); and while `playback` is not idle: a dropped file is ignored and the drop highlight is not drawn (line `play locked action=drop`); Cmd/Ctrl+O does nothing (line `play locked action=open`); the gear is disabled (drawn at the disabled opacity, AccessKit disabled, tooltip/description "Settings are off while a song plays."). During the countdown these three keep 6.4's behaviour (a drop or Cmd/Ctrl+O loads/opens and cancels it `updating`/`dialog`, the gear opens Settings and cancels it `dialog`).
6. **The play settles before the gate reopens (6.1 L8, D7).** When the worker ends a play while the session is `Stopping` (its STOP not yet ACKed), the app's playback goes to `Settling { id }` (still busy: STOP live, locks, gamepad blocked, Play refused `busy`) until the snapshot leaves `Stopping` or 500 ms on the UI clock have passed (`SETTLE_LIMIT`); then one line `play settled id=<n> after_us=<n> by=<ack|port|timeout>` and the existing `play idle id=<n> reason=… detail=…` line, unchanged. An end with the session not `Stopping` is idle at once, with one `play settled id=<n> after_us=0 by=<ack|port>` line (`ack` when `Connected`, else `port`) before the `idle` line (amended 2026-12-11, H.48 triage: every end logs `settled`). The settle runs in `play_drain` (`logic`, E4-A5).
7. **Ids (E5-A4).** The playhead and the live view use only the `ActivePlay` whose `id` equals the app's `PlayRun.id` (the id of the `WorkerCommand::Play` the app sent); a snapshot naming another id (or none) shows the held or start position. `PlayRun` (id, from, `from_us`, `song_offset_us`, the timeline events with their notes, as an `Arc`) is built at the Play that was queued and dropped at idle.
8. **Tests:**
   - **C.51** (`app/core/tests/` link session tests + `app/core/tests/pipeline_*.rs` + `app/services/tests/worker.rs`): `Session::start_covered()` false with no piece, after START is queued, for a STATUS whose `last_seq` is before the START frame; true once a STATUS covers it; false again after STOP and on a new piece; `pipeline::song_offset_us` = `round(lead_frames × 10^6 / fr)` on the bundled profile and a 50 Hz test profile; worker on `SimRig`: `ActivePlay.clock` `None` until the first covering PLAYING STATUS, then that STATUS's `now_us` and arrival time, updated by later ones; a second play after STOP has `clock == None` until its own START is covered; one `play clock` line per play.
   - **G.52** (pure model `app/gui/src/live.rs`, lib unit tests): `timeline_now` (0 with no stamp, 0 with `now_us` 0, interpolation, the 150 ms cap); `song_us` (offset, before the offset, `from_us`, clamp to the song end); `state_at` (neutral at 0 and before the first event, the event at exactly `t`, between events, the END event neutral); `pitch_at` (the pitch of the last pressing event while its button is held, `None` between notes and during a modifier lead, a sustain re-press); `lit_controls` (every button bit, the eight hat values, neutral); `stick_lit`; the caption pieces, text and spoken forms; `live.rs` has no `egui` (source check).
   - **G.53** (`app/gui/tests/gamepad_live_ui.rs`, the `Drawn` harness on `ui::gamepad::show` with a `PadView.live`): the chip text, rect in the chip slot, fill `well`, border 1 pt `rule-strong`, text `text-muted`, `rounded.full`; a lit control's fill `amber`, its letter/arrow `ink`, a glow under it; an unlit control's fill unchanged; a lit stick knob amber at the state's offset; the top caption text; the "Now:" line with painted arrows (no ↑/↓/♯ character in any galley) and its node name; "Now: –" for neutral; the compact variant; no hover tint while live. `design_tokens.rs` (G.3): `chip_locked`, `gamepad_control_lit`, `glow::GAMEPAD_LIT = 6` with DESIGN.md updated to name it.
   - **G.54** (`app/gui/tests/live_app.rs`, the app on a fake worker with an `ocb-sim` controller as G.44, the fake UI clock, temp settings `countdown_s = 0`, `skip_ready_confirm = true`): Play from start: `play_view()` (test hook: `(id, t, song_us, state)`) during the lead has `t = 0`, position 0 and nothing lit; after a covering PLAYING STATUS the position equals `song_us(t)`, `t` within `[now_us, now_us + 150 ms]` of the snapshot's stamp, the lit state equals `state_at(wire, t)` and the gamepad's lit nodes / caption agree; advancing the UI clock 20 ms with no new snapshot moves `t` by 20 ms, by at most 150 ms in all; the `play clock id=1` line; the Roll's `start_us` moves forward while the playhead passes the span (a narrow zoom); Esc → `Settling` then `play settled … by=ack` before `play idle`; a muted controller after Esc → `by=timeout` after 500 ms of UI clock; a second play (from cursor) shows its own `from_us` until its own stamp (never the first play's position); gear AccessKit disabled while playing and enabled after; a dropped file during the play loads nothing and writes `play locked action=drop`; Cmd/Ctrl+O during the play opens no picker and writes `play locked action=open`; the E4-A5 source check (the settle only in `play_drain`).
   - Changed rows: G.44/G.46 (`play_app.rs`), G.48 (`confirm_app.rs`), G.51 (`countdown_app.rs`) if the settle or the live view changes what they wait for; gamepad tests that match the caption or the hint while blocked by `playing`; `status_strip.rs`/`settings_modal_ui.rs` callers of `status_strip::show` (signature kept).
   - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
9. **Manual (owner; H.48, Switch + OoT).** See Dev Notes › H.48.
10. **Docs:** `docs/test-plan.md` rows C.51, G.52, G.53, G.54, H.48 (result cell empty) and the changed rows' notes; `app/README.md` (the live playhead, the live view, the locks, the `play clock`/`play settled`/`play locked` lines); `EXPERIENCE.md` rows 141 (the hint is replaced by the live view), 187, 197, 244 (what Story 6.5 implements); `DESIGN.md` `gamepad-control-lit` glow value.

## Dev Notes

### Decisions

- **D1 STATUS stamp (core + services).** `ocb_core::link::Session`: `Piece` gains `start_covered: bool`, set in `on_status` when `piece.started`, `start_abs` is `Some` and the mapped `last_seq` covers it (the same condition as the lost-START check, `at >= start`); `pub fn start_covered(&self) -> bool`. Reset with the piece (`Piece::default()` on open/stop/abandon). `ocb_services::stream`: `pub struct PlayClock { pub now_us: u32, pub rx_us: u64 }` (Copy, Eq); `ActivePlay.clock: Option<PlayClock>`; `Streamer::observe_status(&mut self, v: &StatusView, rx_us: u64, covered: bool) -> bool` (true on the first stamp) sets it when `covered && v.mode == Mode::Playing`; `view()` copies it. Worker `on_link_event` `Status` branch: after storing `self.status`, if a stream runs, call it with `c.session.start_covered()`, log `play clock …` on the first stamp. `dirty` is already set per STATUS. `pipeline::song_offset_us(p: &Profile) -> u32` = `time_of(modifier_lead_frames, frame_rate)` (re-exported).
- **D2 Model (`app/gui/src/live.rs`, new, pure, no egui).** `pub const LIVE_HOLD_US: u64 = 150_000;` `pub struct PlayRun { pub id: u64, pub from: PlayFrom, pub from_us: u64, pub offset_us: u64, pub events: Arc<[TimedState]>, pub held_t: u64 }`; `pub fn timeline_now(clock: Option<PlayClock>, snapshot_now_us: u64, ui_since_snapshot_us: u64) -> u64`; `pub fn song_us(run, t, end_us) -> u64`; `pub fn state_at(events, t) -> State` (t == 0 → `NEUTRAL`; the last event with `t_us ≤ t`; an END state → `NEUTRAL`); `pub fn pitch_at(events, t) -> Option<u8>` (the note of the last event with `t_us ≤ t` that has `note`, when the state at `t` still holds a button); `pub fn lit_controls(state) -> u32` (bits of `ui::gamepad::control_bit` order = `Control::ALL` index; the hat's diagonals light two arms); `pub fn stick_values(state) -> [(u8, u8); 2]`; caption builders `now_pieces(state, pitch) -> Vec<Piece>` and `now_spoken(state, pitch) -> String` (they may live in `ui::gamepad` if `Piece` must stay in `ui::roll`; record where). Constants: `LIVE_CAPTION = "Lights up with what the Switch receives."`, `NOW_PREFIX = "Now: "`, `NOW_NOTHING = "\u{2013}"`, `CHIP_LOCKED = "Locked \u{b7} live view"`, `SETTINGS_OFF_PLAYING = "Settings are off while a song plays."`; all in the banned-words check.
- **D3 App.** `play_run: Option<PlayRun>` set in `play_at` when the command is `Queued` (events = the timeline sent, its `events` with notes), offset from `self.profile.profile` then. `fn live_t(&mut self) -> Option<u64>`: `None` without a run; the stamp only from `snapshot.play.active` with `id == run.id`; while `Playing` with a stamp: compute and store `held_t`; else (requested, stopping, settling, no stamp) `held_t`. **Review 2026-12-03:** `held_t = max(held_t, t)` while playing: the playhead never goes back within a play (a late STATUS would resync the extrapolated time back by its delay). `pub fn play_view(&self) -> Option<(u64, u64, u64, State)>` test hook (id, t, song_us, state) from `held_t`. In `ui()` first pass: `live_t` once per frame, then the note view gets `playhead_us = song_us` (a `SongView.play_head_us`, merged in `main_screen` as `play_head_us.or(preview.playhead_us)`), the gamepad `PadView.live = Some(LiveView { state, pitch })` while `busy()` (NEUTRAL during the countdown). While a play is not idle request a repaint every `PREVIEW_FRAME` (every pass, as the preview). The run is dropped when the playback becomes idle.
- **D4 Live panel (`ui::gamepad`).** `PadView.live: Option<LiveView>` (`LiveView { state: State, pitch: Option<u8> }`, Copy). With `live`: header chip = the locked chip (its own measured width, `chip_rect`), the top caption = `LIVE_CAPTION`, the hint slot = the "Now:" line (pieces painted with the Roll's piece painter made `pub(crate)`, `theme::SMALL`, `TEXT`; one `Label` node with the spoken text), the controls painted lit per `lit_controls` (fill `AMBER`, letters/arrows/bars/house `INK`, glow `paint::paint_glow` with `glow::GAMEPAD_LIT` converted like every glow, on the control's rounded rect or circle; the D-pad arm rect; Home its bounding rounded rect), sticks per `stick_values` (knob amber when off centre), `view.enabled` forced false (no tints). The "Keys active" chip never shows in live mode.
- **D5 Theme.** `components::chip_locked { FILL = WELL, FOREGROUND = TEXT_MUTED, BORDER = RULE_STRONG, BORDER_WIDTH = 1.0, RADIUS = rounded::FULL, PADDING_X = 8.0, PADDING_Y = 1.0 }` (mock `.ph em` padding 2/8; the keys-active chip's 1 pt vertical padding keeps both chips one size); `components::gamepad_control_lit { FILL = AMBER, FOREGROUND = INK, GLOW = AMBER_GLOW }`; `glow::GAMEPAD_LIT = 6` and its `glow_tokens` row; `DESIGN.md` `gamepad-control-lit.glow: 'Shadow blur 6px {colors.amber-glow}'` (the mock's `stdDeviation=3`, σ = n / 2).
- **D6 Locks.** In `ui()` first pass, `let playing = self.playback.active();`: `dropped` ignored with a `play locked action=drop` line (once per drop), `hovering` false; `Shortcut::Open` ignored with `play locked action=open`; `status_strip::show_with(ui, rect, leds, gear_enabled)` (`show` keeps calling it with true), `SongView.gear_enabled = !playing`; `out.status.open_settings` ignored while playing (belt and braces). Countdown: unchanged (6.4 AC 6 keeps working).
- **D7 Settle (`play.rs` + `play_drain`).** (Review 2026-12-03: the settle branch runs before the snapshot check, so the 500 ms limit holds with no snapshot; no snapshot counts as `by=port`.) `Playback::Settling { id }` (`id()` Some, `active()` true; `observe` never called on it). `play_drain`: on `Settling`, end when `snapshot.phase != Stopping` (`by=ack` for `Connected`, `by=port` otherwise) or `clock.now() − since ≥ SETTLE_LIMIT` (500 ms, `by=timeout`): `settled` line, then the stored end's `idle` line, `Idle`, run dropped. On an end from `observe`: if the snapshot's phase is `Stopping` → `Settling` with the end and `since = now`; else `settled … after_us=0 by=ack` (`Connected`) or `by=port` (other phases), then `Idle` + `idle` line (amended 2026-12-11, H.48 triage). A gone worker ends it (`worker_gone`). `request_stop` in `Settling`: STOP sent as always; state unchanged.
- **D8 Edge cases.** A Play shortcut while settling → `refused reason=busy`. The playhead after idle: the cursor (6.6 moves the cursor to the stop point). A song edit during the play cannot happen through the UI (locked); the run's events are its own copy (6.1 D9). A worker snapshot without the play (`active` None) while `Playing` (its end on the way): `held_t`.

### Deferred items (from earlier stories)

| Item | Decision |
|---|---|
| 6.1 D9 / Deferred: lock the song panel during a play | Done: 6.4 locks it for "countdown or play not idle"; this story adds drop, Cmd/Ctrl+O and the gear (AC 5). |
| 6.1 L8: the play ends at STOP send, the gate reopens while `Stopping` | Done: AC 6 / D7 (`Settling` until the ACK, bounded 500 ms). |
| 6.1 L14: a hung controller with the port open keeps the play active until STOP | Partly here, rest re-deferred to 6.6: the playhead freezes 150 ms after the last STATUS (AC 2) so the view never runs ahead of a silent controller; stopping on a lost link with the cause shown is the interruption flow of 6.6 (STOP + banner + Resume), which needs the banner to tell the owner why. |
| 6.1 L15: a stalled worker keeps the app non-idle | Not assigned to 6.5; stays with 6.6. |

### Where things go

- `app/core/src/link/mod.rs` (D1), `app/core/src/pipeline/timing.rs` + `mod.rs` (`song_offset_us`); tests in `app/core/tests/` (C.51).
- `app/services/src/stream.rs`, `app/services/src/worker.rs` (D1); `app/services/tests/worker.rs` (C.51).
- `app/gui/src/live.rs` (new; `lib.rs`), `app/gui/src/play.rs` (`Settling`), `app/gui/src/app.rs` (D3, D6, D7), `app/gui/src/ui/gamepad.rs` (D4), `app/gui/src/ui/roll.rs` (piece painter `pub(crate)`), `app/gui/src/ui/main_screen.rs` (`play_head_us`, `gear_enabled`), `app/gui/src/ui/status_strip.rs` (`show_with`), `app/gui/src/ui/theme.rs` (D5).
- Tests: `gui/tests/gamepad_live_ui.rs` (G.53), `gui/tests/live_app.rs` (G.54), `gui/tests/design_tokens.rs` (G.3), the lib tests of `live.rs` (G.52).

### Existing code to reuse (read before writing)

- `app.rs`: `play_at` (where the run is built), `play_drain`, `request_stop`, `busy`, `gate`, `leds()` (how the STATUS age is computed from the snapshot and `last_snapshot_at`), `preview_position_us` and the `PREVIEW_FRAME` repaint, the `ui()` first-pass block (drop, `Shortcut::Open`, `out.status.open_settings`).
- `play.rs` `Playback`, `observe`; `ocb_services::stream::{ActivePlay, PlayView, Streamer}`; worker `on_link_event`, `end_play`, `snapshot`.
- `ui/roll.rs` `show_with_playhead` (the follow rule), `Piece`, `paint_pieces`, `pieces_width`, `name_pieces`, `spoken_name`; `ui/note_view.rs` (header time from `playhead_us`).
- `ui/gamepad.rs` `show_full`/`show_compact`, `paint_header`, `chip_rect`, `sense_and_paint`, `paint_controls`, `control_bit`, `knob_offset`; `widgets::inline_hint`, `widgets::text_node_colored`, `widgets::icon_button` (`enabled`); `paint::paint_glow`, `paint::feather_from_css_blur`.
- `gamepad::Control::{ALL, effect}`, `Effect`, `Dir`; `ocb_core::protocol::consts::{BTN_*, HAT_*, STICK_CENTER}`.
- Tests: `play_app.rs` rig (fake worker + `ocb-sim`, `pump` with `catch_up`, `ONE_AT_A_TIME`, temp settings), `countdown_app.rs` `advance_ui` (moves the worker clock until a fresh STATUS), `gamepad.rs`/`listen_ui.rs` `Drawn` patterns, `FakePort::mute_at`.

### What must keep working

- 6.1–6.4 end to end (G.44, G.46, G.48, G.51); Esc = STOP always; the countdown's locks and cancels.
- The preview playhead and its follow (G.35–G.37), `Synth`, the audio thread.
- The gamepad's idle look, focus, keys, gate hints when blocked by a link reason (G.21–G.25); the compact variant.
- The link session's lost-START check (C-rows of the session), `Streamer` behaviour (C.44-ish rows of 6.1), the worker's play lines.
- G.13 (no blocking in `gui/src`), the `ocb-core` purity gate (C.4), G.25 tab counts (a disabled gear leaves the Tab ring only while playing).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 stamp | C.51 session + worker; G.54 `play clock` line; H.48 log line |
| 2 playhead | G.52 formulas; G.54 position vs stamp and UI clock; H.48 eye check (the playhead moves with the song) |
| 3 Roll follows | G.54 `start_us` moves; H.48 (a long example pages) |
| 4 live view | G.52 lit/caption; G.53 look; G.54 lit vs timeline; H.48 eye check vs mock |
| 5 locks | G.54 drop, Cmd/Ctrl+O, gear; H.48 |
| 6 settle | G.54 `by=ack`, `by=timeout`; H.48 log after STOP |
| 7 ids | C.51 second play `clock None`; G.54 second play position |

### H.48 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru` at the PR head, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT running with the ocarina out in free play. Owner's settings: `countdown_s = 4`, `skip_ready_confirm = false`. Steps and log lines: the H.48 row in `docs/test-plan.md` (written by the dev agent), all with bundled examples.

### Anti-flake (E4-A4)

- App tests: the worker clock and the UI clock are fake; waits move the fake clocks (`pump`, `advance_ui`) and are bounded; never a real-time wait for a fake-clock event (6.4 G.51 CI lesson). Positions are checked against the app's own snapshot and the formula, not against wall time.
- Worker tests: `SimRig` on the fake clock.

### E4-A5

The settle (`Settling` → idle) runs in `play_drain` (`logic` first pass). The live view and playhead are drawing only (no state that a hidden window needs). A source assertion in G.54.

### E5-A2 (new dependencies)

No new crate expected: std, `egui`, the workspace crates. Expected `Cargo.lock` diff: none. **Actual (dev, 2026-12-03):** no new crate, so no crates.io dependency page to check; `git diff -- app/Cargo.lock` is empty (0 new entries).

### Previous story intelligence (6.4)

- `cargo fmt` reflows code: take red-proof patterns from formatted source; prefer assertions that fail fast over a 90 s bounded wait.
- G.51's CI fix: a UI-clock jump must hold a fresh STATUS (the LEDs judge STATUS age partly on the UI clock); `advance_ui` moves the worker clock 1 ms per try until a STATUS at most 100 ms old is held. Reuse it for the 20 ms interpolation steps.
- The app rigs run one at a time (static lock) with `catch_up`; temp settings need `countdown_s = 0` and `skip_ready_confirm = true`.
- New copy goes through `leds::BANNED_WORDS` (the banned-words test).
- `ui.scope_id()` instead of the deprecated `ui.id()`.

### Git intelligence (last commits)

`67af5cb` merged 6.4 (PR #76): `countdown.rs`, `ui/countdown.rs`, `busy()`, STOP live, the song panel lock; `9b0a5ce` G.51 CI fix (advance the worker clock until a fresh STATUS). No dependency change in Epic 6.

### Latest tech information

No library change: egui/eframe/kittest 0.37, rodio 0.23 at their pins; toolchain 1.100.0. egui 0.37 `epaint::Shadow` draws the glow (`paint::paint_glow`); a disabled widget (`Sense` without click/focus when `enabled` false, as `widgets::button_sense`) is out of the Tab ring.

### Project Structure Notes

- Workspace `app/`: `ocb-core` (link session, pipeline; purity gate), `ocb-services` (stream, worker), `ocb-app` (`gui/`), `ocb-sim` (test-only). Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.5; UX-DR38, UX-DR44]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:141, 174, 187, 197, 244, 426, 429]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:308–310, 367–370, 396–400, 623, 675, 726, 729; mockups/directions-oot-2026-11-20.html (direction 3, secondary state)]
- [Source: docs/link-protocol.md:128, 398, 409]
- [Source: _bmad-output/implementation-artifacts/6-4-countdown.md (D3, D8, Deferred); 6-1 (D9, Deferred, reviews L8, L14, L15)]
- [Source: app/core/src/link/mod.rs; app/core/src/pipeline/timing.rs; app/services/src/{stream,worker}.rs; app/gui/src/{app,play}.rs; app/gui/src/ui/{gamepad,roll,note_view,main_screen,status_strip,theme}.rs]

## Tasks / Subtasks

- [x] Task 1: STATUS stamp (AC 1, 7): `Session::start_covered`, `PlayClock`/`ActivePlay.clock`, worker stamp and `play clock` line, `pipeline::song_offset_us` (C.51)
- [x] Task 2: Model (AC 2, 4): `live.rs` (G.52)
- [x] Task 3: App (AC 2, 3, 5–7): `PlayRun`, `live_t`, `play_view`, playhead into the note view, `Settling`, locks, gear (G.54)
- [x] Task 4: Live panel and theme (AC 4): `ui::gamepad` live mode, tokens, DESIGN.md glow (G.53, G.3)
- [x] Task 5: Docs (test-plan C.51, G.52–G.54, H.48 and notes; README; EXPERIENCE; DESIGN); red proofs with `tools/red-proof.sh`; all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5), story coordinator, 2026-12-03.

### Debug Log References

- `Session::start_covered` is set in `on_status` right after the STATUS is mapped (the same `at >= start` condition as the lost-START check); `Piece::default()` resets it on open, STOP, abandon. The worker reads it after `handle_rx` (the whole read's frames are applied first), so a batch with an uncovering and a covering STATUS stamps only the PLAYING one.
- The live caption builders (`now_pieces`, `now_spoken`) live in `ui::gamepad` (they need `ui::roll::Piece`); `live.rs` keeps the pure time and state model. `roll::paint_pieces` is now `pub(crate)`.
- The live panel paints the sticks from the live state (not `PadView.sticks`), so the app only sets `PadView.live`.
- `SongView.gear_locked` (not `gear_enabled`): `SongView` derives `Default`, so the false default must mean "enabled".
- The playhead goes through `PreviewView.playhead_us` in `main_screen` (`play_head_us.or(preview)`), so the note view's time and the Roll's follow need no change.
- Red proofs with `tools/red-proof.sh`, specs `spec65a`–`spec65d` (51 rows below, all as expected after the test fixes listed). K2 first stayed GREEN on the sim tests (the sim never delivers a STATUS built before START after START was sent); `c51_status_one_behind_start_is_not_covering` injects one (20 ms latency) and goes red. S1 (both guards of `observe_status` removed) first stayed GREEN on `SimRig` (the first STATUS after a play starts is already PLAYING and covering there); `c51_observe_status_guards` tests the guards directly and S1/S1b/S1c go red. U10, A6 and A10 first failed at a kittest query panic / `panic!` (not counted); the tests now assert on `query_by_role_and_label(..).is_some()` and on positions.
- Declared (E5-A3): the app's id filter in `live_t` (`snap.play.active.filter(|a| a.id == run.id)`) has no proof of its own: the snapshot names one play at a time and the worker resets the clock per play (C.51, S-proofs), so a stamp of another id cannot reach the app in the rig; alternative: code review and C.51. The 16 ms repaint while playing is not observable in kittest (it steps frames itself); alternative: code review. The G.54 UI-clock assertions run only while the snapshot is unchanged (`Arc::ptr_eq`); A2 shows that branch executes.

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| K1 | coverage never set | c51_* (sim, 4 tests) | RED (assertion), as expected |
| K2 | `at + 1 >= start` | c51_status_one_behind_start_is_not_covering | RED (assertion), as expected |
| K2b | no `at >= start` | c51_status_one_behind_start_is_not_covering | RED (assertion), as expected |
| K3 | frame rate + 1 | c51_song_offset_us | RED (assertion), as expected |
| S1 | `observe_status` ignores `covered` | c51_observe_status_guards | RED (assertion), as expected |
| S1b | ignores the mode | c51_observe_status_guards | RED (assertion), as expected |
| S1c | every stamp "first" | c51_observe_status_guards | RED (assertion), as expected |
| S2 | wrong `rx_us` | c51_play_clock_names_its_play | RED (assertion), as expected |
| S3 | `play clock` line without the port | c51_play_clock_names_its_play | RED (assertion), as expected |
| S4 | `view()` drops the clock | c51_play_clock_names_its_play | RED (assertion), as expected |
| S5 | worker passes `!start_covered` | c51_play_clock_names_its_play | RED (assertion), as expected |
| L1 | no 150 ms cap | g52_timeline_now | RED (assertion), as expected |
| L2 | no lead rule | g52_timeline_now | RED (assertion), as expected |
| L3 | no song offset | g52_song_us | RED (assertion), as expected |
| L4 | END not neutral | g52_state_and_pitch_at | RED (assertion), as expected |
| L5 | pitch without a held button | g52_state_and_pitch_at | RED (assertion), as expected |
| L6 | up-right lights one arm | g52_lit_controls_and_sticks | RED (assertion), as expected |
| L7 | any button lights all | g52_lit_controls_and_sticks | RED (assertion), as expected |
| L8 | `use egui` in `live.rs` | g52_live_rs_is_pure | RED (assertion), as expected |
| U1 | chip fill `panel` | g3_live_view_tokens | RED (assertion), as expected |
| U1b | chip fill `panel` | g53_full_live_look | RED (assertion), as expected |
| U2 | no lit fill | g53_full_live_look, g53_compact_live | RED (assertion), as expected |
| U3 | no lit glow | g53_full_live_look | RED (assertion), as expected |
| U4 | no ink letters | g53_full_live_look | RED (assertion), as expected |
| U5 | live caption not swapped | g53_full_live_look | RED (assertion), as expected |
| U6 | no "Now:" line (full) | g53_full_live_look, g53_now_line_forms | RED (assertion), as expected |
| U7 | hover tint while live | g53_no_hover_tint | RED (assertion), as expected |
| U8 | stick never lit | g53_stick_lit | RED (assertion), as expected |
| U9 | D-pad down drawn ↑ | g53_now_line_forms | RED (assertion), as expected |
| U10 | no "Now:" line (compact) | g53_compact_live | RED (assertion), as expected |
| U11 | "online" in the caption | g53_copy | RED (assertion), as expected |
| T1 | `GAMEPAD_LIT` 8 | g3_glow_tokens | RED (assertion), as expected |
| A1 | `live_t` never moves | g54_playhead_and_live_view_follow_the_stamp | RED (assertion), as expected |
| A2 | UI age ignored | g54_playhead_and_live_view_follow_the_stamp | RED (assertion), as expected |
| A3 | no play playhead to the note view | g54_roll_follows_the_playhead | RED (assertion), as expected |
| A4 | never settles | g54_settles_until_the_stop_ack | RED (assertion), as expected |
| A5 | settle limit × 4 | g54_settle_times_out | RED (assertion), as expected |
| A6 | `Connected` → `by=port` | g54_settles_until_the_stop_ack | RED (assertion), as expected |
| A7 | drop not locked | g54_locks_while_playing | RED (assertion), as expected |
| A8 | Cmd/Ctrl+O not locked | g54_locks_while_playing | RED (assertion), as expected |
| A9 | gear never locked | g54_locks_while_playing | RED (assertion), as expected |
| A10 | no live view | g54_playhead_and_live_view_follow_the_stamp | RED (assertion), as expected |
| A11 | `Settling` entered differently | g54_settle_lives_in_logic | RED (assertion), as expected |
| A12 | run kept at idle and its time reused | g54_second_play_never_uses_the_first_stamp | RED (assertion), as expected |

### Review 1 (2026-12-03, gds-code-review in a fresh subagent; no high finding)

Fixed:
- M1: the G.54 UI-clock checks could be skipped when a new snapshot arrived; `ui_step_on_same_snapshot` retries (bounded) until a pair of frames shares one snapshot and always asserts.
- M2 (E4-A4): the settle tests depended on the end and the ACK landing in different app frames; the controller is now muted before Esc and unmuted once `Settling` is seen (`by=ack`), so the order is deterministic.
- L3 (**AC 4 changed**): after STOP the live view shows nothing lit and "Now: –" (the controller is neutral); the playhead still holds. Asserted in `g54_settles_until_the_stop_ack`.
- L4 (**D3 changed**): `held_t = max(held_t, t)` while playing (no backward step on a late STATUS). Declared (E5-A3): the rig has no deterministic late STATUS; alternative: code review.
- L5 (**D7 changed**): the settle branch runs before the snapshot check (no snapshot → `by=port`, the limit holds). Declared (E5-A3): a settling play with no snapshot is not reachable in the rig (the snapshot that ended the play exists); alternative: code review.
- L6: the second-play test also asserts play 2's own start position (0) before its stamp. Declared: Play from cursor's `from_us` in the run is the value of the `play requested … from_us` line (G.46) and `song_us` is G.52; a ruler click in this rig is not needed for the id rule.
- L8: new `g54_settle_ends_when_the_port_goes` (`by=port`, the port leaves the listing while settling). Declared (E5-A3): the drop highlight hidden while playing (`hovering` false) has no test (the hover outline is not reachable through the kittest file-hover input in this rig); the gear's `&& !playing` in the app is defensive (the disabled gear never reports a click), proven only together with A9; alternative: code review.
- L9: `locked_chip_rect` uses the `chip_locked` padding tokens; G.53 checks the chip's width and height from them (U12).
- L7, declared (E5-A3): `c51_not_covered_before_the_start_frame_is_handled` and `c51_a_late_status_does_not_cover_start` are smoke tests of the sim (red only under K1, "coverage never set"); the "one behind START" rule is proven by `c51_status_one_behind_start_is_not_covering` (K2, K2b).
- Recorded (L9): the focus ring and "Keys active" chip are not drawn in live mode (the locked chip takes the slot); "D-pad left/right" and a raw stick value are words for controls the ocarina never uses; `live_t` runs on every pass (idempotent); the C.51 tests live in `sim/tests/start_covered.rs` (the session needs a controller) and `services/tests/play.rs`.

Proofs of the review fixes (specs `spec65e`, `spec65f`; A1, A2, A4–A6, A12 rerun on the changed tests; A4 goes red at the 90 s bounded wait of `pump`, an assertion; A14 first stayed GREEN because the held time could fall between notes, the test now waits for a held note and asserts it):

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| A1 | `live_t` never moves | g54_playhead_and_live_view_follow_the_stamp | RED (assertion), as expected |
| A2 | UI age ignored | g54_playhead_and_live_view_follow_the_stamp | RED (assertion), as expected |
| A4 | never settles | g54_settles_until_the_stop_ack | RED (assertion, bounded wait), as expected |
| A5 | settle limit × 4 | g54_settle_times_out | RED (assertion), as expected |
| A6 | `Connected` → `by=port` | g54_settles_until_the_stop_ack | RED (assertion), as expected |
| A12 | run kept at idle and its time reused | g54_second_play_never_uses_the_first_stamp | RED (assertion), as expected |
| A14 | the live view lit while settling | g54_settles_until_the_stop_ack | RED (assertion), as expected |
| A15 | port gone → `by=ack` | g54_settle_ends_when_the_port_goes | RED (assertion), as expected |
| U12 | `chip_locked.PADDING_X` 10 | g53_full_live_look | RED (assertion), as expected |

### Review 2 (2026-12-03, fresh subagent on the fix commit; no high or medium finding)

- The test helpers `unmute()` and the port-gone block assert that an open window exists before closing it (as `FakePort::unmute_at`).
- New proof U13 for the chip-height assertion (`chip_locked.PADDING_Y` 2 → G.53 RED (assertion), as expected).
- `play_view()`'s doc says it returns the timeline's state at the held time (the panel is neutral after STOP).

### H.48 triage (2026-12-11): `play settled` on every end

H.48 PASSED; its finding: `play settled … by=ack` was logged for ids 1 and 9 but not for the Esc stops of ids 4–8. Cause: when the app first sees a play's end in a snapshot already `Connected` (the STOP's ACK came before the next app frame), `play_drain` went straight to `play idle` without the settled line; behaviour was right (the app unlocked at once). Fix (log only; the state transitions and the unlock are unchanged): every end of a play now logs exactly one `play settled` line before `play idle`; an end first seen already `Connected` logs `after_us=0 by=ack`, one seen neither `Stopping` nor `Connected` logs `after_us=0 by=port`. New tests `g54_settled_logged_when_the_ack_came_first` (no app frame until the worker logged `stop acked` and its published-snapshot counter moved past the ACK) and `g54_settled_logged_when_the_port_goes_while_playing` (`after_us=0 by=port`, never `Settling`); 15/15 local runs green. `by=ack` with `after_us=0` also covers a play that ended with no STOP pending (documented on `SettledBy::Ack`). Review 3 (fresh subagent, no high finding): M1 slow-runner flake risk fixed (published counter instead of a fixed sleep), M2 AC 6/D7 amended, M3 the `by=port` immediate arm tested (A15d/A15e), L1 documented. No H.48 rerun needed (the unlock logic is untouched). Red proofs (spec `spec65h`):

| Proof | Mutation | Test | Result |
|---|---|---|---|
| A15 | `Connected` end → idle without the settled line (the old path) | g54_settled_logged_when_the_ack_came_first | RED (assertion), as expected |
| A15b | `Connected` end → `by=port` | g54_settled_logged_when_the_ack_came_first | RED (assertion), as expected |
| A15c | `Connected` end → `after_us=1000` | g54_settled_logged_when_the_ack_came_first | RED (assertion), as expected |
| A15d | other-phase end → `by=ack` | g54_settled_logged_when_the_port_goes_while_playing | RED (assertion), as expected |
| A15e | other-phase end → idle without the settled line | g54_settled_logged_when_the_port_goes_while_playing | RED (assertion), as expected |

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- AC 1–8, 10 implemented and tested (C.51, G.52, G.53, G.54, G.3 tokens); AC 9 (H.48) is manual, row written with an empty result cell.
- Deferred items: 6.1 D9 done (6.4 + this story's drop/Cmd+O/gear); 6.1 L8 done (`Settling`); 6.1 L14 partly (playhead freezes 150 ms after the last STATUS), the rest re-deferred to 6.6 (STOP + banner on a lost link); L15 stays with 6.6.
- No new crate; `Cargo.lock` unchanged. fmt, clippy (`-D warnings`) and the whole workspace test suite green on macOS.

### File List

- app/core/src/link/mod.rs, app/core/src/pipeline/timing.rs, app/core/src/pipeline/mod.rs, app/core/tests/pipeline_compile.rs
- app/sim/tests/start_covered.rs (new)
- app/services/src/stream.rs, app/services/src/worker.rs, app/services/tests/play.rs
- app/gui/src/live.rs (new), app/gui/src/lib.rs, app/gui/src/play.rs, app/gui/src/app.rs, app/gui/src/ui/gamepad.rs, app/gui/src/ui/roll.rs, app/gui/src/ui/main_screen.rs, app/gui/src/ui/status_strip.rs, app/gui/src/ui/theme.rs
- app/gui/tests/gamepad_live_ui.rs (new), app/gui/tests/live_app.rs (new), app/gui/tests/design_tokens.rs
- docs/test-plan.md, app/README.md, _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md, _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md
- _bmad-output/implementation-artifacts/sprint-status.yaml, this story file

## Change Log

- 2026-12-03: Story 6.5 created (ready-for-dev).
- 2026-12-03: implemented (dev), red proofs 51/51 after four test fixes; status review.
- 2026-12-03: review 1 fixes (deterministic settle tests, same-snapshot UI-clock check, live view neutral after STOP, monotonic playhead, settle limit without a snapshot, `by=port` test, chip padding tokens); AC 4, D3, D7 amended.
- 2026-12-03: review 2 fixes (helper asserts, U13, test-hook doc).
- 2026-12-11: H.48 PASS; triage of its finding: every play end logs `play settled` (log only); review 3 fixes; AC 6, D7 amended; status done.
