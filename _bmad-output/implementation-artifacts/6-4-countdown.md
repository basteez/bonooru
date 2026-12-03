---
baseline_commit: cc540fc
---

# Story 6.4: Countdown

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a visible 3·2·1 countdown before the song starts,
so that I can take my eyes to the console in time.

Source:
- `epics.md` › Epic 6, Story 6.4 (UX-DR43). Later stories own: the "Locked · live view" chip, the lit-key visualizer, the playhead, the read-only note view during Play, drop/Open… ignored and the gear disabled during Play (6.5), the interruption banner that shows the countdown's cancel cause and Resume (6.6), the end card (6.7).
- Story 6.3 (merged, `6-3-readiness-confirm.md`) D1: `App::request_play(from, trigger)` → refusal / `confirm skipped` + `App::play` / the confirm; `confirm_answer` → `App::play`. "6.4's countdown and 6.6's Resume slot in through `request_play`". `App::play` stays the one place that sends `WorkerCommand::Play` and re-checks the guards.
- Story 6.2 Deferred: "STOP live look, the locks during play and the live gamepad view (6.5)". The 6.4 AC asks for STOP live and the gamepad and song-panel locks during the countdown; this story implements them for "countdown or a play not idle" (one condition), so 6.5 only adds the chip, the live view and the rest of UX-DR44.
- Story 5.13 (`ocb_services::settings`: `countdown_s` 0–5, default 3, `COUNTDOWN_MAX`; the Settings modal row), Story 5.11 (`ocb-audio`: one thread, one source at a time, ids echoed in events; `ocb_core::preview::Synth`).
- UX: `EXPERIENCE.md:132` (copy "Starting from 0:12 · hands off the controller"), `:186` (Listen disabled during countdown/Play), `:187` (gamepad locked during countdown and Play), `:191` (STOP `button-stop-live` during countdown and Play), `:194` (Countdown component), `:242–243` (states), `:306` (Play sequence), `:324` (no information only by sound), `:424–435` (signals: `link_ok` 0, `console_ready` 0, port gone → cancel); `DESIGN.md:56` (`veil` `#16110ccc`), `:77–81` (`typography.countdown` Cormorant 700 128 px lh 1), `:442–446` (`button-stop-live`: ember fill, on-ember text, `Shadow blur 18px` ember, `rounded.xl`), `:472–479` (`countdown-veil`, `countdown-numeral`), `:606` (original synthesised tick), `:623` (amber = the countdown halo), `:675` (glow in egui), `:677` (overlay order), `:732` (STOP live in the bottom bar), `:740` (Countdown prose: veil 80 % over the note-view card only, cream numeral with 2 px `frame` outline (8 offset draws), soft amber rounded-rect halo behind it, sub-line 14 px semibold cream); mock `mockups/directions-oot-2026-11-20.html` › direction 3 › "Secondary state · countdown" (`.cd-card`, `.cd-veil`, `.cd-num`, `.cd-sub{margin-top:4px}`, `.big.stop.live`; the mock's amber numeral and 55 % veil are superseded by DESIGN.md:740 and the `veil` token).
- Architecture: `ARCHITECTURE-SPINE.md` AD-15 (START with the profile's `start_lead_ms`; the countdown is UI time before the Play command, separate from it), AD-16 (UI ↔ worker and audio thread by messages only, never blocking).
- Retro rules in force: E4-A4 (anti-flake), E4-A5 (release/STOP logic in `App::logic`), E5-A2 (new-crate check), E5-A3 (red proof that cannot go red), E5-A4 (every async result carries the id of its request; the countdown is named in the checklist), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.47):** the owner checks the countdown on the Switch with OoT (look, tick, Esc, a link drop, the song starting after it). Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **Where the countdown starts (D1).** A confirmed Play (the confirm answered Play, or skipped by "Don't ask again") starts the countdown with the length `countdown_s` from Settings at that moment (0–5 s, default 3); nothing is sent to the worker while it runs. With `countdown_s = 0` there is no countdown: the Play is sent at once, exactly as in Story 6.3. The countdown start re-checks the Play guards (a reason that appeared meanwhile is refused with its `play refused` line, no countdown). When it runs out, the Play goes through `App::play` from the start the overlay showed (review 2026-12-02) (one `WorkerCommand::Play` with the timeline's own `lead_us`: the countdown is separate from the technical `start_lead_ms`).
2. **The overlay (UX-DR43, DESIGN Countdown).** While it runs, over the note-view card only: `countdown-veil` (`veil`, 80 %) filling the card with its `rounded.xl` corners; the numeral (`n`, `countdown_s`…1, one per second) centred in `typography.countdown`, cream (`text`) with a 2 pt `frame` outline drawn as 8 offset copies under it, and a soft amber (`amber-glow`) rounded-rect halo behind it; 4 pt below it the sub-line "Starting from <m:ss> · hands off the controller" (14 pt semibold, cream), `<m:ss>` being where the Play starts (Play from cursor: `song::play_start_us` of the cursor, as its button's sub-line; Play from start: 0:00). The numeral-plus-sub-line block is centred in the card. The veil takes every click, drag and hover on the card (the note view under it gets none); the scroll wheel still reaches it. AccessKit: one `Role::Label` node with the numeral and one with the sub-line.
3. **The tick (UX-DR43, DESIGN:606).** Each numeral, when it appears, plays one original synthesised wood-block tick through the audio thread at the preview volume (Settings). A numeral that is skipped entirely (no frame during its second) has no tick. The tick never blocks: a full audio queue or no audio thread logs it and the countdown goes on silently (the numerals are the information, `EXPERIENCE.md:324`). A preview playing when the countdown starts is stopped first (`preview end … reason=play`).
4. **Locks while it runs (and while a play is not idle).** STOP shows `button-stop-live` (ember fill, `on-ember` foreground, ember glow `Shadow blur 18px`, `rounded.xl`, no 75 % fade; state layer on hover/pressed; idle look unchanged). The gamepad is blocked (gate reason `playing`, its hint; holds are released as for any block). The song panel is locked: drawn disabled (egui's disabled fade) and its edits, track choice and Open… are ignored by the app (the collapse chevron still works). Listen, Space, the header ▶ and both Play buttons are disabled ("A song is playing."). A Play shortcut is refused `busy`.
5. **Esc or STOP cancels.** Esc or the STOP button during the countdown cancels it: no `WorkerCommand::Play` is sent (the controller gets no START), the overlay goes, the locks lift. STOP is still requested as always (Story 4.7, harmless when idle).
6. **A drop cancels.** While it runs, every frame re-checks the Play guards against the live gate (without the countdown's own `playing` block): `link_ok` 0 (Bridge↔Controller), `console_ready` 0 (Switch not ready), the port gone (no bridge), a stalled/ended worker or a firmware block → cancelled, nothing sent, and the cause logged (the gate block's name); any other refusal (e.g. a new song loading: `updating`) cancels it too with that reason. A dialog, the Settings modal or the file picker opening cancels it (`dialog`). The banner that shows the cause is Story 6.6.
7. **Ids (E5-A4).** Each countdown has a sequence number. Log kind `countdown`: `start seq=<n> from=<cursor|start> trigger=<button|shortcut> seconds=<s> from_us=<n>`; `tick seq=<n> n=<k> sound=<queued|no_audio|queue_full>`; `cancelled seq=<n> reason=<stop|blocked|updating|no_song|too_short|invalid_score|busy|pad|dialog> detail=<esc|button|<gate block>|->`; `done seq=<n>` (then the `play requested …` line of 6.1/6.2, unchanged); `skipped from=<f> trigger=<t>` for `countdown_s = 0`. Only the pending countdown (by seq) can tick, cancel or fire; each tick is an audio play with its own id from the preview's id counter, so its audio events never touch the preview's state. The `confirm` and `play` lines of 6.1–6.3 are unchanged.
8. **E4-A5.** The countdown advances (ticks, the drop check, the fire into `App::play`) in `App::logic` (first pass), so a hidden window still starts or cancels on time; the cancel by Esc/STOP is in `request_stop` (the existing STOP path). The playback state still moves only in `play_drain`.
9. **Tests:**
   - **C.49** (`app/core/tests/preview.rs` additions): `Synth::wood_block(rate)` at 44.1 and 48 kHz: deterministic (two runs equal), finite, never above 1.0 in magnitude, not silent, ends (`finished`) within `WOOD_BLOCK_US`, the energy of its last 20 ms below 5 % of its first 20 ms (it decays), its dominant frequency within ±15 % of `WOOD_BLOCK_HZ` (zero crossings over the first 20 ms); `Synth::new` (the preview timbre) unchanged (the existing C rows stay green).
   - **C.50** (`app/audio/tests/audio_thread.rs` additions, fake backend): `try_tick(id, volume)` opens the output when needed, plays (+1 play), emits `Started { id, from_us: 0 }` and, after the fake time passes `WOOD_BLOCK_US`, `Ended { id }`; a tick replaces a playing preview (the preview's events stop at its `Stopped`/replacement as for a new `Play`); queue full → false.
   - **G.49** (`app/gui/tests/countdown_ui.rs`, the `Drawn`/kittest harness on `ui::countdown::show`): veil shape = the card rect, `veil` fill, `rounded.xl`; the numeral text, font (`Display` 128) and colour `text`; 8 outline copies in `frame` offset by 2 pt around it; the halo shadow (amber-glow) behind, under the numeral; the sub-line text and style; the block centred, the sub-line 4 pt under the numeral; AccessKit labels; a button under the veil gets no click while the overlay is drawn.
   - **G.50** (`app/gui/tests/bottom_bar.rs` / `button_states.rs` additions): STOP live look (ember fill, on-ember label and ■, the glow, full opacity), hover/pressed state layer; the idle look unchanged (G.20 rows stay green); `components::button_stop_live` tokens in `design_tokens.rs` (G.3).
   - **G.51** (`app/gui/tests/countdown_app.rs`, the app on a fake worker with an `ocb-sim` controller as G.44/G.48, the fake UI clock, the fake audio backend, settings in a temp dir with `skip_ready_confirm = true` unless a case needs the confirm): `countdown_s = 3` → click Play from start → `countdown start … seconds=3 from_us=0`, nothing sent (controller `starts` empty), gate `gamepad_reason=playing`, STOP live (the bar's view), song panel edits ignored, Listen/Space ignored; advancing the UI clock in 1 s steps → `tick n=3`, `n=2`, `n=1` (fake audio plays 3), then `countdown done` and `play requested … lead_us=<timeline lead>`, controller `starts == [lead_us]`; Esc at n=2 → `cancelled reason=stop detail=esc`, no `play requested`, starts empty, locks lifted; the STOP button → `detail=button`; the fake controller's `console_ready` drop → `reason=blocked detail=switch_not_ready`; the port unplugged → `detail=no_bridge`; Settings opened (the gear) → `reason=dialog`; `countdown_s = 0` → `countdown skipped` and played at once; the confirm path (no skip) → Enter → countdown starts; Play from cursor → `from_us` and the sub-line from the cursor; a hidden-window run is checked by a source assertion (declared E5-A3 alternative as G.44: `countdown_drain` is called once, from `logic`, and is the only caller of the fire).
   - Changed rows: G.44/G.46 (`play_app.rs`) and G.48 (`confirm_app.rs`) rigs write `countdown_s = 0` in their temp settings files so their lines stay as they are; any test that matches the STOP button's paint or the song panel's colours while a play is active; G.17 if the gate gains nothing new (it must not: the countdown reuses `Block::Playing`).
   - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
10. **Manual (owner; H.47, Switch + OoT).** See Dev Notes › H.47.
11. **Docs:** `docs/test-plan.md` rows C.49, C.50, G.49, G.50, G.51, H.47 (result cell empty) and the changed rows' notes; `app/README.md` (the countdown, its `countdown` log lines, the tick, STOP live, the locks); `EXPERIENCE.md` Countdown row: what Story 6.4 implements (and that the cancel cause is only logged until 6.6).

## Dev Notes

### Decisions

- **D1 Where the countdown sits.** New `App::begin_play(from, trigger)` called where 6.3 calls `App::play` (the `confirm skipped` branch of `request_play` and the Play answer of `confirm_answer`): re-check `play_refusal` (refused → `play refused` line, return); **review 2026-12-02:** also refuse `too_short` when the slice from the cursor would drop a note (`slice_too_short`, the check `App::play` already makes, now before the countdown); `countdown_s == 0` → `countdown skipped …` + `App::play`; else stop the preview (`StopReason::Play`), `countdown_seq += 1`, `self.countdown = Some(Countdown { seq, from, trigger, seconds, from_us, started: clock.now(), ticked: None })`, `countdown start …` line, request a repaint. `from_us` = `play_cursor_start_us()` for Cursor, 0 for Start. **Review 2026-12-02:** the first numeral ticks at once in `begin_play` (`ticked = Some(seconds)`); for Play from cursor `cursor_taken()` keeps a preview stop on its way from moving the cursor; the fire plays from the countdown's `from_us` (`App::play_at(from, trigger, Some(from_us))`), so the time shown is the time played.
- **D2 Advance (`countdown_drain`, in `logic` first pass, after `play_drain`).** With a pending countdown: (a) cancel when `any_dialog_open() || self.dialog.is_open()` → `reason=dialog`; (b) cancel when `play_refusal` against `gate_with(false)` (the live link gate without the countdown's `playing` block; playback is idle by invariant while counting) and `active = false` is `Some(r)` → `reason=<r>`, `detail=<gate.play block name>` for `Blocked`, else `-`; (c) `k = (now − started).as_secs()`; `k ≥ seconds` → take the countdown, `countdown done seq=<n>`, `App::play_at(from, trigger, Some(from_us))` (review 2026-12-02; first `App::play(from, trigger)`); (d) else the numeral `n = seconds − k`; if `ticked != Some(n)` → `ticked = Some(n)`, send one tick, `tick` line; (e) `ctx.request_repaint_after(next whole second − elapsed)` (min 1 ms) so the next numeral and the fire land on time; **review 2026-12-02:** the delay is kept in `countdown_wake` and asked again on every `ui` pass (a discarded first pass loses its request, as `last_pad_wake`).
- **D3 Busy.** `App::busy() = playback.active() || countdown.is_some()`. `gate()` = `gate_with(self.busy())` (adds `Block::Playing` to gamepad and play as today); `play_refusal` uses `active: self.busy()`; `preview_allowed()` uses `!self.busy()`. `App::play` is called only after the countdown was taken (else its own re-check would see `Playing` and refuse).
- **D4 Cancel by STOP.** In `request_stop` (before the existing play handling): a pending countdown is taken and logged `cancelled seq=<n> reason=stop detail=<StopSource>`; the STOP command is sent as always. Add a `fn countdown_cancel(&mut self, reason: &str, detail: &str)` shared by D2/D4.
- **D5 Tick sound (`ocb-core` + `ocb-audio`).** `ocb_core::preview`: `pub const WOOD_BLOCK_US: u64 = 150_000`, `pub const WOOD_BLOCK_HZ: f64` (~1000), `Synth::wood_block(rate)`: a `Timbre::{Ocarina, WoodBlock}` field on `Synth` (`new` keeps `Ocarina`, its samples bit-identical); the wood-block sample is a function of time only: two exponentially decaying partials (≈1 kHz τ≈25 ms, ≈2.6 kHz τ≈10 ms, the second ≈0.35 of the first), a ≈1 ms raised-cosine attack and a ≈3 ms deterministic noise click (`noise`), scaled to a peak well under 1.0; `finished` after `WOOD_BLOCK_US`. Original, no sample data (DESIGN:606). Keep the C.4 purity gate green (no `std::f64::consts`; methods like `exp`, `sin` are used already). `ocb-audio`: `Command::Tick { id, volume }`, `AudioHandle::try_tick(id, volume) -> bool`; the thread's `play` is split so `Tick` plays `Synth::wood_block(rate)` from 0 with the same `Started`/`Ended`/`Failed`/watchdog handling as a preview play. The app: `self.play_id += 1` (the preview id counter, so tick ids never equal a preview id; `audio_drain` already ignores events of other ids, a `Failed` for a tick only logs `preview device error` and sets the header line, as for any audio failure).
- **D6 Overlay (`ui::countdown`, new; `components::countdown` in `theme.rs`).** `pub struct CountdownView { pub numeral: u8, pub from_us: u64 }`, `pub fn show(ui, card: Rect, view)`, `pub fn sub_line(from_us) -> String` (`format!("Starting from {} · hands off the controller", song::clock(from_us))`, U+00B7), `pub const SUB_SUFFIX` for the banned-words check. Theme: `components::countdown { VEIL = theme::VEIL, RADIUS = rounded::XL, NUMERAL = TEXT, OUTLINE = FRAME, OUTLINE_WIDTH = 2.0, OUTLINE_COPIES = 8, HALO = AMBER_GLOW, HALO_BLUR = 24 (mock `.cd-num` text-shadow 24 px; converted with `paint::feather_from_css_blur` as every glow), HALO_PAD (the halo rect = the numeral's ink rect grown by a few pt, rounded), SUB_GAP = 4.0, SUB_STYLE = Body 14 / 600, SUB = TEXT }`. Draw order: veil, halo (`paint::paint_glow`), 8 outline galleys at (±2, 0), (0, ±2), (±√2, ±√2)·… (or the 8 compass offsets of 2 pt), the cream numeral, the sub-line. The veil's blocker: `ui.interact(card, Id::new("countdown-veil"), Sense::click_and_drag())` registered after the note view (so it is on top in hit-testing); never focusable. In `main_screen::show_with`: `SongView.countdown: Option<CountdownView>`, drawn after `note_view::show` in the note-view region's scope.
- **D7 STOP live (`widgets::stop_button(ui, rect, live)`).** `BarView.stop_live: bool` (= `busy()`); live: `paint::paint_glow(rect, rounded.xl, glow::STOP_LIVE, EMBER)`, fill `state.tint(EMBER)`, no border, ■ and labels in `ON_EMBER`, sub-line at `SUB_OPACITY`, no `STOP_IDLE_OPACITY`; `theme::components::button_stop_live { FILL, FG, GLOW_COLOR }`. Same id, node and description in both looks. A gallery live sample is optional (only if the gallery tests allow it without churn).
- **D8 Locks.** `SongView.locked: bool` (= `busy()`); **review 2026-12-02:** `SongPanelView.locked`: `song_panel::show` disables its `Ui` right after the collapse chevron (so the chevron still works; first implemented with the whole region disabled); the song rail is not locked. In `ui()` first pass, when `busy()`: ignore `out.song_panel.{edit, track, open}` (keep `collapse`, keep `bpm_draft` as reported), `out.note_view.{open, example, play, stop, retry, roll.cursor}` (keep `roll.view`: scroll), `keys.listen`, `out.listen_clicked`. Listen and the header ▶ already follow `preview_allowed()`.
- **D9 Repaint.** While counting, `ui()` also requests a repaint at the next second boundary (the veil must change numeral without input; `countdown_wake`, review 2026-12-02); `logic` does the same for a hidden window (D2 e).
- **D10 Edge cases.** A Play shortcut while counting → `play refused reason=busy`. A firmware dialog requested while counting comes with a firmware gate block → D2 (b) cancels first (`blocked detail=firmware_update`) or (a) `dialog`, whichever comes first; both are fine. A STOP the worker's queue refused while counting: the countdown is already cancelled, and `play_stop_retry` only applies to an active play (unchanged). Quitting while counting sends nothing (no Play was sent).

### Where things go

- `app/core/src/preview.rs`: D5 (wood block); `app/core/tests/preview.rs`: C.49.
- `app/audio/src/lib.rs` (+ `fake.rs` only if the fake needs nothing new): D5; `app/audio/tests/audio_thread.rs`: C.50.
- `app/gui/src/app.rs`: `Countdown`, `countdown`, `countdown_seq`, `busy`, `gate_with`, `begin_play`, `countdown_drain`, `countdown_cancel`, `request_stop`, the `ui()` locks and views (D1–D4, D8, D9); a read-only test hook `countdown() -> Option<(u64, u8)>` (seq, numeral) if the tests need it.
- `app/gui/src/countdown.rs` (new, pure, no egui: `Countdown`, the line builders, `numeral_at(elapsed)`, `cancelled_line`…; add it to the "no egui" source check that covers `play.rs`) or inside `play.rs` — dev's choice, recorded.
- `app/gui/src/ui/countdown.rs` (new, `ui/mod.rs`), `ui/main_screen.rs`, `ui/bottom_bar.rs`, `ui/widgets.rs`, `ui/theme.rs`.
- Tests: `gui/tests/countdown_ui.rs` (G.49), `gui/tests/countdown_app.rs` (G.51), `bottom_bar.rs`/`button_states.rs` (G.50), `design_tokens.rs` (G.3), `play_app.rs` and `confirm_app.rs` rigs (`countdown_s = 0`).

### Existing code to reuse (read before writing)

- `app.rs`: `request_play`, `confirm_answer`, `play`, `play_drain`, `play_refusal`, `gate`, `request_stop`, `preview_stop`, `preview_start` (the audio call pattern), `audio_drain`, `preview_volume`, the `ui()` Play block and `logic`.
- `play.rs`: `first_refusal`, `Facts`, `Refused::as_str`, `refused_line`; `gating::Block::as_str`; `song::clock`, `song::play_start_us`.
- `ui/widgets.rs` `stop_button`/`paint_stop`, `ButtonState`; `paint::paint_glow`, `paint::layout_line`, `widgets::text_node_colored`; `theme::COUNTDOWN`, `VEIL`, `AMBER_GLOW`, `glow::STOP_LIVE`.
- `ocb_core::preview::{Synth, noise, ramp, frames}`; `ocb-audio` `AudioThread::play`, the fake backend's `plays()`/`advance_us`.
- Tests: `confirm_app.rs` / `play_app.rs` rigs (fake worker, `TestClock` UI clock with `advance_us`, `FakeControl` audio, temp settings), `common::line_matches`, the G.44 source assertion; `bottom_bar.rs` STOP idle look tests; `listen_ui.rs` `Drawn` pattern; how `gamepad_app.rs` drops `console_ready` / unplugs the port in the fake controller/backend.

### What must keep working

- 6.1–6.3 end to end (G.44, G.46, G.48) with `countdown_s = 0` in their rigs; Esc = STOP always (G.20, G.26); STOP's idle look and node (G.20, gallery samples).
- The preview (G.35–G.37): ticks never change the preview state; `Synth::new` samples unchanged.
- The gamepad gate and holds (G.21–G.24); `Block::samples()` unchanged (no new variant).
- G.13 (no blocking in `gui/src`), G.25 tab counts (the veil is never focusable; a disabled song panel removes its widgets from the tab order only while busy).
- `ocb-core` purity gate (C.4).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 start | G.51 start/skip/confirm path/guard; done → `play requested … lead_us` = the timeline's; H.47 |
| 2 overlay | G.49 look, centring, labels, blocker; G.51 sub-line from the cursor; H.47 eye check vs direction 3 |
| 3 tick | C.49 synth; C.50 thread; G.51 three plays and `tick` lines; H.47 by ear |
| 4 locks | G.50 STOP live; G.51 gate line, panel edits ignored, Listen/Space ignored; H.47 |
| 5 Esc/STOP | G.51 Esc and button cancels, no START; H.47 |
| 6 drop | G.51 `console_ready` drop, unplug, dialog; H.47 cable pull |
| 7 ids | G.51 seq in every line; tick ids from the preview counter (preview tests green) |
| 8 E4-A5 | G.51 source assertion (`countdown_drain` only from `logic`); G.44 assertion unchanged |

### H.47 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru` at the PR head, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT running with the ocarina out in free play. Owner's settings: `countdown_s = 4`, `skip_ready_confirm = false` (the confirm appears before each Play). Steps and log lines: the H.47 row in `docs/test-plan.md` (written by the dev agent): the countdown look vs direction 3 (veil over the note view only, cream numeral with outline and halo, sub-line), 4·3·2·1 with a tick each, STOP ember and the gamepad/song panel locked, then the song plays from the start; Play from cursor shows its time in the sub-line; Esc at "2" cancels (no song); a cable pull of the controller from the Switch during the countdown cancels with the cause in the log; Settings countdown 0 plays at once (then back to 4).

### Anti-flake (E4-A4)

- App tests: the UI clock is the test's `TestClock` (advanced by whole seconds plus a margin, never wall time); bounded polls on log lines (`pump`), assertions on sets of lines; keyboard events as press/release pairs; the fake controller's `starts` read after the `play requested` line and a bounded wait.
- Audio tests: the fake backend's time (`advance_us`), bounded waits for events.

### E4-A5

The countdown's fire, ticks and drop check run in `App::logic` (D2); the STOP cancel is on the existing `request_stop` path. A source assertion in G.51 keeps it so.

### E5-A2 (new dependencies)

No new crate expected: std, `egui`, the workspace crates. Expected `Cargo.lock` diff: none. **Actual (dev, 2026-12-02):** no new crate, so no crates.io dependency page to check; `git diff -- app/Cargo.lock` is empty (0 new entries).

### Previous story intelligence (6.3)

- `free play` and other words are in `leds::BANNED_WORDS`: check the new copy ("hands off the controller") with the banned-words test; add the sub-line's fixed parts to the checked copy.
- A new area in egui's first pass is drawn invisibly (sizing pass); the countdown overlay is a plain painter + interact in an existing scope, not a new `Area`, so it shows in the frame it starts.
- The G.44/G.46/G.48 rigs run one at a time (static lock), `pump` with `catch_up`; their temp settings files need `countdown_s = 0` now.
- `cargo fmt` reflows code: take red-proof patterns from formatted source. A red run that waits a 90 s bound is a valid assertion failure but slow: prefer assertions that fail fast.
- Deprecated `ui.id()`: use `ui.scope_id()`.

### Git intelligence (last commits)

`cc540fc` merged 6.3 (PR #75); `afb1d54` the confirm (`request_play`, `confirm_answer`, `Modals` checkbox); no dependency change in Epic 6 so far; CI fixes in 6.2 were about rig timing (`catch_up`, one rig at a time, waiting for log lines).

### Latest tech information

No library change: egui/eframe/kittest 0.37 and rodio 0.23 stay at their pins. egui 0.37: `UiBuilder::disabled()` / `Ui::disable()` make widgets non-interactive and fade the painter by `disabled_alpha`; disabled widgets are not interested in focus. `epaint::Shadow` draws the glow (the app's `paint_glow`). Toolchain 1.100.0.

### Deferred, not in this story

The "Locked · live view" chip, lit keys and caption, the playhead, the note view read-only during Play, drop/Open… ignored and the gear disabled during Play (6.5); the banner with the cancel cause and Resume (6.6).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (`preview.rs` only, purity gate), `ocb-audio` (tick command), `ocb-services` (untouched), `ocb-app` (`gui/`), `ocb-sim` (test-only). Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.4; UX-DR43]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:132, 186–194, 242–243, 306, 324, 424–435]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:56, 77–81, 442–446, 472–479, 606, 623, 675–677, 732, 740; mockups/directions-oot-2026-11-20.html (direction 3, countdown)]
- [Source: _bmad-output/implementation-artifacts/6-3-readiness-confirm.md (D1–D3); 6-2 (Deferred); 6-1 (D6, D8, D10, D12, D13)]
- [Source: app/gui/src/app.rs; app/gui/src/play.rs; app/gui/src/ui/{widgets,bottom_bar,main_screen,theme,paint}.rs; app/core/src/preview.rs; app/audio/src/lib.rs; app/services/src/settings.rs]

## Tasks / Subtasks

- [x] Task 1: Wood-block tick (AC 3): `Synth::wood_block` in `ocb_core::preview` (C.49); `Command::Tick`/`try_tick` in `ocb-audio` (C.50)
- [x] Task 2: App flow (AC 1, 5–8): `Countdown`, `begin_play`, `countdown_drain` in `logic`, `countdown_cancel`, `request_stop`, `busy`/`gate_with`, lines; `play_app.rs`/`confirm_app.rs` rigs `countdown_s = 0`
- [x] Task 3: Overlay (AC 2): `ui::countdown`, theme tokens, `main_screen` wiring, repaint (G.49)
- [x] Task 4: STOP live and locks (AC 4): `stop_button(live)`, `BarView.stop_live`, song panel disabled scope, ignored outputs (G.50, G.3)
- [x] Task 5: G.51 app tests; docs (test-plan C.49, C.50, G.49–G.51, H.47 and notes, README, EXPERIENCE); red proofs with `tools/red-proof.sh`; all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5), story coordinator, 2026-12-02.

### Debug Log References

- Pure model in `app/gui/src/countdown.rs` (`Countdown`, `Phase`, the lines and the sub-line copy; no egui, checked by G.51), the overlay in `app/gui/src/ui/countdown.rs`.
- `App::play_refusal_with(gate, active)` and `App::gate_with(busy)` let the countdown's drop check see the live link gate without its own `playing` block (D2, D3).
- The countdown starts in the frame of the answer (ui) with its first tick (review 1; first implemented a frame later in `logic`); the next ticks and the repaint at the next whole second are in `countdown_drain` (`logic`).
- G.51's UI clock moves in 20 ms steps, each after the app holds a STATUS at most 80 ms old (the LEDs judge STATUS age partly on the UI clock: a bare 1 s jump would read as a stale link and cancel the countdown).
- G.51's unplug case accepts `no_bridge`, `bridge_not_ready` or `controller_link` (whichever LED changes first when the port leaves the listing).
- Red proofs with `tools/red-proof.sh`, specs `spec64a`–`spec64d` run in chunks: 50 of 50 as expected (after three test fixes below), `.rs` checksums matched every run. P5 first stayed GREEN (`noise(n)`: the click lasts 3 ms, inside the first chunk of both renders, so it cannot differ); a mutation of the time base (`t` from the chunk index) goes red. V1 first failed at an `unwrap` (not counted); the test now counts the veil rects. V8 first stayed GREEN (one Tab focused the widget under the veil first); the test now tabs three times. B4, B5 and R1 go red at the 90 s bounded wait of `pump` (an assertion on the elapsed time: the line or state never comes).
- Declared (E5-A3): the tick's audio id from the preview counter (`self.play_id += 1` in `countdown_tick`) has no proof: a reused id is not observable (the preview is stopped or idle when a tick starts, and `audio_drain` ignores a tick's events either way); alternative: code review. The song-panel lock (B11) and the veil over the ruler (B12) are each two layers (egui's disabled scope / the veil blocker, and the app ignoring the outputs while busy): each proof removes both layers; the app-side filters of the note view's Open…, example chips, ▶ / ■ / Retry while busy have no test of their own (the veil already takes those clicks, V5/V5b); alternative: code review.

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| P1 | wood block τ1 25 → 250 ms | c49_wood_block_tick | RED (assertion), as expected |
| P2 | length `WOOD_BLOCK_US × 2` | c49_wood_block_tick | RED (assertion), as expected |
| P3 | gain 0.45 → 2.5 | c49_wood_block_tick | RED (assertion), as expected |
| P4 | main partial × 1.5 | c49_wood_block_tick | RED (assertion), as expected |
| P5 | time from the chunk index (`n`) | c49_wood_block_chunks | RED (assertion), as expected |
| A1 | `Tick` plays an empty preview synth | c50_tick_plays_the_wood_block | RED (assertion), as expected |
| A2 | `try_tick` halves the volume | c50_tick_plays_the_wood_block | RED (assertion), as expected |
| U1 | phase: numeral 1 counts as done | countdown::tests::phase_counts_down_then_done (lib) | RED (assertion), as expected |
| U2 | `start` line field renamed | countdown::tests::lines_and_copy (lib) | RED (assertion), as expected |
| V1 | veil in `scrim` | g49_overlay_look | RED (assertion), as expected |
| V2 | outline offsets 1 pt | g49_overlay_look | RED (assertion), as expected |
| V3 | halo transparent | g49_overlay_look | RED (assertion), as expected |
| V4 | sub-line gap 8 pt | g49_overlay_look | RED (assertion), as expected |
| V5, V5b | veil blocker removed | g49_labels_and_blocker | RED (assertion), as expected |
| V6 | block centred without the sub-line | g49_overlay_look | RED (assertion), as expected |
| V7 | sub-line painted without its node | g49_labels_and_blocker | RED (assertion), as expected |
| V8 | veil sense focusable (`click_and_drag`) | g49_labels_and_blocker | RED (assertion), as expected |
| S1 | live fill `stop-idle-fill` | g50_stop_live_look | RED (assertion), as expected |
| S2 | glow in amber | g50_stop_live_look | RED (assertion), as expected |
| S3 | live fill without the state layer | g50_stop_live_hover | RED (assertion), as expected |
| S4 | bar never live | g50_stop_live_look | RED (assertion), as expected |
| S5 | ■ in `text` | g50_stop_live_look | RED (assertion), as expected |
| T1 | `HALO_BLUR` 20 | g3_stop_live_and_countdown_tokens | RED (assertion), as expected |
| T2 | live FG `text` | g3_stop_live_and_countdown_tokens | RED (assertion), as expected |
| B1 | `countdown_s` always skipped | g51_countdown_then_play | RED (assertion), as expected |
| B2 | never skipped | g51_zero_confirm_and_cursor | RED (assertion), as expected |
| B3 | no dialog cancel | g51_drops_cancel | RED (assertion), as expected |
| B4 | no guard re-check while counting | g51_drops_cancel | RED (assertion, bounded wait), as expected |
| B5 | no gate detail | g51_drops_cancel | RED (assertion, bounded wait), as expected |
| B6 | tick never sent | g51_countdown_then_play | RED (assertion), as expected |
| B7 | a tick every frame | g51_countdown_then_play | RED (assertion), as expected |
| B8 | STOP does not cancel | g51_esc_and_stop_cancel | RED (assertion), as expected |
| B9 | gate ignores the countdown | g51_countdown_then_play | RED (assertion), as expected |
| B10 | preview allowed while counting | g51_countdown_then_play | RED (assertion), as expected |
| B11 | song panel not disabled and edits applied | g51_countdown_then_play | RED (assertion), as expected |
| B12 | no veil blocker and ruler cursor applied | g51_zero_confirm_and_cursor | RED (assertion), as expected |
| B13 | STOP never live in the app | g51_countdown_then_play | RED (assertion), as expected |
| B14 | no overlay view | g51_countdown_then_play | RED (assertion), as expected |
| B15 | no Play at the end | g51_countdown_then_play | RED (assertion), as expected |
| B16 | `from_us` 0 for Play from cursor | g51_zero_confirm_and_cursor | RED (assertion), as expected |
| B17 | `begin_play` guard removed | g51_guard_at_the_answer | RED (assertion), as expected |
| B18 | `countdown_drain` called twice | g51_logic_only_and_copy | RED (assertion), as expected |
| R1 | G.44 rig `countdown_s = 3` | g44_play_from_start_streams_the_song | RED (assertion, bounded wait), as expected |
| R2 | G.48 rig `countdown_s = 3` | g48_click_enter_cancel_esc | RED (assertion), as expected |

### Review 1 (2026-12-02, gds-code-review in a fresh subagent; no blocker)

Fixed:
- R1 (should-fix, **D8 changed**): the collapse chevron was locked with the rest of the panel; now `song_panel::show` disables its `Ui` after the chevron. New `g51_chevron_while_counting` (1100 pt window): the chevron collapses the panel while counting (F1).
- R2 (should-fix, **D1 changed**): a too-short slice from the cursor was refused only after the countdown; `begin_play` now refuses it at once (`slice_too_short`). No test: no bundled song gives a too-short slice (as in 6.2, where the same guard in `App::play` was declared); alternative: code review, the guard is the one `App::play` uses.
- R3 (should-fix, **AC 1, D1 changed**): the sub-line's time and the played start could differ when a preview stop landed during the countdown; the fire plays from the countdown's `from_us` and `begin_play` calls `cursor_taken()` for Play from cursor. Declared (E5-A3): the race (a preview's `Stopped` during the countdown) is not reproducible in the kittest rig; B15b/B16b prove the fire and the `from_us` path.
- R4 (should-fix, **D2/D9 changed**): the next-second repaint is kept in `countdown_wake` and asked on every `ui` pass. Declared: kittest steps frames itself, so a lost repaint request is not observable.
- R5: G.51 waits (bounded) for the fake audio's play count (`until_plays`) instead of reading it after one frame; the zero case checks that no `tick` line exists.
- R6: C.50 checks that a full queue refuses the tick (the thread held inside a preview's stop; A3).
- Nits taken: the first tick in `begin_play` (declared: one frame earlier is not observable with the rig's two-frame click); no tick while a refused preview stop is still to be resent (`queue_full`; declared: needs a full audio queue during a preview, not reachable in G.51).
- Missing proofs added: V9 (`g49_sub_line`), R2b/R2c (the other G.48 tests on the changed rig), R1b (a G.46 test on the changed rig), L1–L3 (the remaining parts of `g51_logic_only_and_copy`); B6, B7, B11, B15, B16 rerun on the changed code. `a11y.rs` `g10_stop_is_a_described_button`: only the call's new `live: false` argument changed (mechanical; its assertions and their Story 4.7 proof unchanged), no new proof.

Not changed: the tautological token asserts (kept as documentation of the mapping); a tick's audio failure still sets the header's audio line while the tick line says `queued` (D5: the line says what became of the command); `ticks=0` on a countdown that ran with no frame and the overlay a frame ahead of the tick at a boundary (cosmetic).

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| F1 | whole song region disabled again | g51_chevron_while_counting | RED (assertion), as expected |
| B11b | panel never disabled and edits applied | g51_countdown_then_play | RED (assertion), as expected |
| B6b | drain tick never sent | g51_countdown_then_play | RED (assertion, bounded wait), as expected |
| B7b | a tick every frame | g51_countdown_then_play | RED (assertion), as expected |
| B15b | no Play at the end | g51_countdown_then_play | RED (assertion), as expected |
| B16b | `from_us` 0 for Play from cursor | g51_zero_confirm_and_cursor | RED (assertion), as expected |
| L1 | a second `done_line` call | g51_logic_only_and_copy | RED (assertion), as expected |
| L2 | "online" in the copy | g51_logic_only_and_copy | RED (assertion), as expected |
| L3 | `use egui` in `countdown.rs` | g51_logic_only_and_copy | RED (assertion), as expected |
| V9 | sub-line suffix without U+00B7 | g49_sub_line | RED (assertion), as expected |
| A3 | `try_tick` always true | c50_tick_plays_the_wood_block | RED (assertion), as expected |
| R2b | G.48 rig `countdown_s = 3` | g48_tick_and_cancel_is_not_stored | RED (assertion), as expected |
| R2c | G.48 rig `countdown_s = 3` | g48_dont_ask_again_and_reset | RED (assertion, bounded wait), as expected |
| R1b | G.44/G.46 rig `countdown_s = 3` | g46_play_from_cursor_streams_from_the_cursor | RED (assertion, bounded wait), as expected |

### Review 2 (2026-12-02, fresh subagent on the fix commit; no blocker)

- The changed "no tick" assertion of `g51_zero_confirm_and_cursor` gets its own proof (B2c; B2b reran "never skipped", red one assertion earlier).
- C.50 and G.51 rows in `docs/test-plan.md` describe the queue-full case, the chevron case, the first tick at the start and the fire from the shown start.
- `App::play_at` uses `slice_too_short` (one too-short guard for both places).
- Stale spec text fixed (Debug Log first-tick line, D2 (c)); the `cursor_taken()` comment says when it matters.
- Accepted: a first numeral that finds a preview stop still to be resent stays silent (`tick … sound=queue_full`, logged).

| Proof | Mutation | Test(s) | Result |
|---|---|---|---|
| B2b | `countdown_s = 0` never skipped | g51_zero_confirm_and_cursor | RED (assertion), as expected |
| B2c | a tick line on the skipped path | g51_zero_confirm_and_cursor | RED (assertion), as expected |

### CI fix (2026-12-02, macOS push run at `d76e84b`)

`g51_countdown_then_play` failed with "no fresh STATUS": `advance_ui` waited in real time for a STATUS at most 80 ms old while the fake clock stood still, so a STATUS due a little later on the fake clock never came (E4-A4). The helper now moves the worker clock on 1 ms per try until a STATUS at most 100 ms old is held (100 + the 20 ms UI step stays under the LEDs' 150 ms), and dumps the snapshot and the last log lines if it still times out. Only the helper's wait changed, no assertion: the G.51 red proofs stand (declared, E5-A3; no mutation of the helper can make a correct app fail except by the bounded wait itself).

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- Two reviews (no blocker), fixes and proofs recorded above (66 proofs in all).
- AC 1–8, 11 implemented and tested (C.49, C.50, G.49, G.50, G.51, G.3 tokens; G.44/G.46/G.48 rigs on `countdown_s = 0`); AC 10 (H.47) is manual: PASS on the Switch with OoT, macOS, 2026-12-03, all 10 steps (owner; result in `docs/test-plan.md`).
- No new crate; `Cargo.lock` unchanged. fmt, clippy (`-D warnings`) and the whole workspace test suite green on macOS.

### File List

- app/core/src/preview.rs, app/core/tests/preview.rs
- app/audio/src/lib.rs, app/audio/tests/audio_thread.rs
- app/gui/src/countdown.rs (new), app/gui/src/lib.rs, app/gui/src/app.rs, app/gui/src/ui/countdown.rs (new), app/gui/src/ui/mod.rs, app/gui/src/ui/main_screen.rs, app/gui/src/ui/song_panel.rs, app/gui/src/ui/bottom_bar.rs, app/gui/src/ui/widgets.rs, app/gui/src/ui/theme.rs
- app/gui/tests/countdown_app.rs (new), app/gui/tests/countdown_ui.rs (new), app/gui/tests/bottom_bar.rs, app/gui/tests/design_tokens.rs, app/gui/tests/a11y.rs, app/gui/tests/play_app.rs, app/gui/tests/confirm_app.rs
- docs/test-plan.md, app/README.md, _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md
- _bmad-output/implementation-artifacts/sprint-status.yaml, this story file

## Change Log

- 2026-12-02: Story 6.4 created (ready-for-dev).
- 2026-12-02: implemented (dev), red proofs 50/50 with three test fixes; status review.
- 2026-12-02: review 1 fixes (chevron, too-short slice before the countdown, shown start played, repaint every pass, test waits, C.50 queue full) and 14 more proofs; AC 1, D1, D2, D8, D9 amended.
- 2026-12-02: review 2 fixes (shared too-short guard, docs and spec text) and proofs B2b, B2c.
- 2026-12-03: H.47 PASS (owner, all 10 steps); status done.
