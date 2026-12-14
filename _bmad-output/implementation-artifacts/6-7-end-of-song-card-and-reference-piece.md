---
baseline_commit: 9a6b584
---

# Story 6.7: End-of-song card and reference piece

Status: ready-for-dev

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a small celebration when a song finishes, and proof the reference piece plays perfectly,
so that the moment the song plays on the Switch feels complete (A.1).

Source:
- `epics.md` › Epic 6, Story 6.7 (UX-DR46, A.1, NFR-08). The last story of Epic 6 (M6).
- `deferred-work.md` DW-1 (high, target 6.7): three notes of "Greensleeves" near 0:06 never sound on the Switch (H.49 F1). It blocks AC 2's "0 wrong notes", so this story takes it in (AC 3–6). DW-2 and DW-3 stay for the Epic 6 retrospective: not in this story.
- Story 6.6 (merged, PR #78): `PlayEnd`, `play_idle_with`, the banner model (`interruption.rs`: seq, `acts_on`), `PlayTrigger::Resume`, `request_play` returning `bool`, `Playback::Settling`, the `play settled` → `play idle` order. Its "Deferred out of this story" holds the DW-1 compiler dump and hypotheses.
- Story 6.5: `PlayRun` (`id`, `from`, `from_us`, `offset_us`, `events`, `held_t`), `PlayClock`, `live::song_us`.
- Story 5.5: the timing rules (`app/core/src/pipeline/timing.rs`), the reference golden (`core/tests/fixtures/scores/reference.txt`, 37 notes, 25 s). Story 5.1: profile schema, migration chain (`MIGRATIONS`, empty today). Story 5.13: the Settings modal edits five `[timing]` keys by line edit.
- UX: `DESIGN.md:485–495` (`end-card` tokens), `:689` (corner brackets), `:748` (End-of-song card), `:629` (amber-ink), `:641` (`card-title` typography); `EXPERIENCE.md:147` (copy), `:196` (component), `:251` (state Done), `:324` (silent), `:432` (EVENT PLAYBACK_DONE → card); `mockups/key-dialogs.html:150–154, 754` (`.endcard`).
- Retro rules in force: E4-A4 (anti-flake), E4-A5 (timers and transitions in `App::logic`), E5-A2 (new-crate check; none expected), E5-A3 (red proofs with `tools/red-proof.sh`; one that cannot go red is declared), E5-A4 (every async result names its request: the play end carries its play id; the card has a seq; Play again/Close act only on the drawn seq), E5-A5 (PR "AC changed" section), E5-A6 (bookkeeping).

**This story has a manual part (H.50 and A.1):** the owner plays the DW-1 probe, "Greensleeves" and the 1-minute reference piece on the Switch with OoT, and checks the end card. Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **End card (UX-DR46, D1–D6).** When the app's running play ends `Done` (`PlayEnd { id, reason: Done }` naming the app's run; EVENT `PLAYBACK_DONE`), after `play idle`, a parchment end card (about 440 pt wide, `rounded.lg`, a 6 pt Frame ring, the four corner brackets) shows centred over the note view only: the title "You played " (ink) + the song name (`amber-ink`) + "!" in `card-title` (Cormorant Garamond 700, 24 pt), the detail line "m:ss · N notes · on time" (`small`, `ink-soft`), and two buttons: Play again (ink fill, parchment text) and Close (ink outline). It auto-dismisses after 6 s; the 6 s counts only while the pointer is not over the card (the timer pauses while hovered and continues where it stopped). It makes no sound. No other end (Stopped, a banner cause, a refusal) shows it.
2. **Detail line (D2).** `m:ss` is the actual duration of the play (worker clock from START sent to `PLAYBACK_DONE`, minus the START lead), `N` the number of notes the run played (distinct `NoteRef.index` in the run's events; a re-press counts once), and the verdict compares actual with expected (the run's END `t_us`): within ±150 ms "on time", else "0.4 s late" / "0.4 s early" (one decimal, rounded half up, at least 0.2). The worker reports the elapsed time with the end: `PlayEnd` gains `elapsed_us: Option<u64>` (`Some` only for `Done`). With `None` (should not happen) the line drops the verdict: "m:ss · N notes" from the expected duration.
3. **Card actions (D3, D4, E5-A4).** The card has a seq (`endcard_seq`, per card). Play again acts as the Play button the finished run came from (`run.from`: Play from start or Play from cursor), with `PlayTrigger::Again` (`as_str` "again"), through `request_play` (gating, readiness confirm, countdown); a refused Play again leaves the card up. Close, Esc (which still sends the usual harmless STOP), the timeout, any Play start (`begin_play`/`play_at`), a song change and a banner closing it log the cause. Play again/Close act only when the output names the drawn seq. All timer logic (start, pause, expiry, repaint scheduling) lives in `App::logic` (E4-A5); `ui()` only reports clicks and hover.
4. **DW-1 fix: a release gap between different note buttons (D7).** The timing rules never press a note button in the same frame another one is released: a transition between two different buttons needs `min_gap_other_button_frames` (new `[timing]` key, bundled value 1) all-buttons-released frames, so `need(a, b)` = `G` for the same button, `max(Go, L)` for different buttons with a modifier change, `Go` for different buttons without one (`G` = same-button gap, `L` = modifier lead, `Go` = the new key). The timing-aware fingering uses the same `need`. With `Go = 0` the timeline is byte-identical to today's (the A/B and the old golden prove it).
5. **Profile schema 3 (D8).** `SCHEMA` = 3; the bundled profile has `schema = 3` and `min_gap_other_button_frames = 1` with a tag comment (MARGIN: 0 frames failed in H.49 F1 / DW-1, 1 frame is what every modifier-change transition has had since Story 1.6 and it always sounded). The migration chain gets its first step, 2 → 3, which inserts `timing.min_gap_other_button_frames = 1` (refusing a schema-2 table that already has the key, like any unknown key at schema 2). A schema-2 user copy (the owner has one) loads through it (`profile loaded … schema=3 source=user`). Range 0..=`MAX_FRAMES`. Not a Settings field (D8): `TimingField` keeps its five; Reset to defaults leaves the key as it is.
6. **Test inputs for DW-1 and A.1 (D9, D10).** Committed and pinned: `app/core/tests/fixtures/scores/dw1-probe.txt` (exact text in D9) and `app/core/tests/fixtures/scores/reference-1min.txt` (exact text in D10). Core tests assert: both parse with no error, auto shift 0, no official song in the report, nothing too short; the probe's compiled transitions at `Go = 0` are the DW-1 pattern (A + stick↑ → R + stick↑ pressed in the release frame; A → Y in the release frame; the part-2 swaps A→Y, Y→A, A→Y, Y→R, R→A, A→R in the release frame) and at the bundled `Go = 1` every one of them has exactly one all-released frame; the 1-minute piece fingers all 19 pitches (71..=89), and its timeline equals a committed `reference-1min.timeline.csv` (`OCB_WRITE_FIXTURES=1` to rewrite, as `c35_reference_golden`). The existing `reference.timeline.csv` must not change (it has no direct swap; the golden test proves it).
7. **Property tests follow the rule.** The C.35 proptest: different buttons are never pressed in the frame another is released; between presses of different buttons at least `Go` released frames; a too-short note always has a candidate onset closer than `P + max(G, L, Go)`; every existing property still holds.
8. **Docs.** `docs/score-format-and-mapping.md` (timing rules with `Go`, the key, schema 3 and the 2 → 3 step), `docs/ocarina-input-mechanics.md` (U3 gains the direct-swap observation with the H.49/H.50 data, as UNVERIFIED until H.50), the profile header comment, `docs/test-plan.md` (C.35 and C.30 updated, new rows C.53, G.58, G.59, H.50; A.1 points to H.50), `EXPERIENCE.md` (End-of-song card: "Story 6.7: implemented" plus the exact copy and close causes), `DESIGN.md` only if a token is added, `app/README.md` (the new lines).
9. **Tests (D11).** C.53 (core: AC 4–7), G.58 (end-card model, pure), G.59 (app: AC 1–3 on the fake controller with a fake clock). Red proofs for every new or changed test with `tools/red-proof.sh`, listed in the Debug Log.
10. **Manual (H.50, A.1).** The owner runs the H.50 checklist (macOS, Switch 2 + OoT): the DW-1 A/B with the probe (the pre-fix build vs this build), "Greensleeves" with 0 wrong notes, the 1-minute reference piece with 0 wrong notes (A.1 recorded with the test environment), the end card checks.

## Dev Notes

### Decisions

- **D1 Model (`app/gui/src/endcard.rs`, new, pure, no egui).** `pub struct EndCard { pub seq: u64, pub play_id: u64, pub song: String, pub detail: String, pub again: PlayFrom, pub left_us: u64, pub last_tick_us: u64 }` (or equivalent; keep it pure and testable). `pub const AUTO_DISMISS_US: u64 = 6_000_000;`, `pub const ON_TIME_US: u64 = 150_000;`, `pub fn detail(actual_us: Option<u64>, expected_us: u64, notes: usize) -> String`, `pub fn verdict(actual_us, expected_us) -> Verdict { OnTime, Late(tenths), Early(tenths) }`, `pub fn tick(&mut self, now_us, hovered: bool) -> bool` (true when expired; hovered time does not count), `pub fn acts_on(&self, seq) -> bool`. Copy constants: `TITLE_PREFIX = "You played "`, `TITLE_SUFFIX = "!"`, `ON_TIME = "on time"`, `PLAY_AGAIN = "Play again"`, `CLOSE = "Close"`, `COPY` array for the banned-words test (`leds::BANNED_WORDS`). Time format: reuse the existing m:ss helper (`song::fmt_time` or whatever 6.2/6.6 use for "0:42" and the banner; do not add a second one). The separator is " · " (U+00B7 with spaces) as in the mock.
- **D2 Elapsed time (worker).** `PlayEnd { id, reason, elapsed_us: Option<u64> }`; `end_play(Done)` sets `Some(now − play_started_us)` (read before it is cleared); every other constructor `None`. `ocb_services::stream` docs updated. The app: `actual_us = elapsed_us.saturating_sub(lead_us)` where `lead_us` is the timeline's `lead_us` (the run keeps it or the app reads it from the compiled timeline it sent; add `lead_us` to `PlayRun` if it is not reachable). `expected_us` = the run's last event `t_us` (END). Duration shown = actual (rounded down to the second, like every other m:ss in the app). The ±150 ms window: three STATUS periods (AD-19, 50 ms) to absorb a `PLAYBACK_DONE` seen by a STATUS rise instead of its EVENT plus the START's delivery; a real drift (Epic 7 measures it) shows as late/early.
- **D3 App wiring.** `App.end_card: Option<EndCard>`, `endcard_seq: u64`, `endcard_hovered: bool` (written by `ui()` from the card's response: `contains_pointer()` of the card rect). Shown in `play_idle_with` when the end is `Done` and names the run, after the `play idle` line (`play settled` → `play idle` → `endcard shown`). A `Done` never shows a play banner; an import banner left from an earlier failed drop stays, and the card is painted after it (countdown veil / banner / end card are siblings over the note view, the card last). `App::logic` each pass: `tick(now, endcard_hovered)`; expired → close `by=timeout`; else `ctx.request_repaint_after(remaining)` (not a busy repaint). Close causes: `close` (button), `esc` (Esc key, which also keeps its STOP), `timeout`, `play` (`begin_play` / `play_at`, also when Play again started it: log `endcard again seq` first, then `closed by=again` when `request_play` accepted), `song` (a new song lands, as 6.6's `by=song`), `banner` (a banner shown while it is up, e.g. a failed drop). Lines (D5). Test hooks: `App::end_card_view()` (seq, title, detail, hovered-paused state) like `banner_view()`.
- **D4 View (`ui::note_view` or a new `ui::end_card` module).** `NoteViewView.end_card: Option<EndCardView<'a>>` `{ seq, song, detail }`; `NoteViewOutput` gains `endcard_again: Option<u64>`, `endcard_close: Option<u64>`, `endcard_hovered: bool`. Paint: parchment fill, `rounded.lg` (check `theme` for the existing `RADIUS_LG`), the 6 pt Frame ring (`card-inset`), corner brackets with the existing painter (the note-view card's brackets, `ui::widgets`/`ui::painting` from Story 4.3: reuse, do not redraw), title as one galley with two colours (`LayoutJob` sections: ink, amber-ink, ink), detail line, the buttons with the existing parchment button pair (ink fill / ink outline, used by the empty state: `TextButtonLook` variants from 5.7 — find and reuse). Centre: the note view's rect centre, top at 52 % as the mock. Width 440 pt, clamped to the note view width minus 2 × card inset on small windows (1024 px minimum: the note view is about 440 px). AccessKit: the card is a `Role::Group`/`Dialog`-like node labelled with the title; buttons labelled. Not modal: no focus stealing, no scrim; Tab reaches its buttons.
- **D5 Lines.** `endcard shown seq=<n> play_id=<id> actual_us=<a|-> expected_us=<e> notes=<n> verdict=<on_time|late|early|->`, `endcard closed seq=<n> by=<close|esc|timeout|play|again|song|banner>`, `endcard again seq=<n> from=<start|cursor>` (then the usual `play requested … trigger=again` or `confirm shown … trigger=again`). No song name in these lines: `opened file="…"` (5.7) already names the song.
- **D6 Edge cases.** A card up and a Play shortcut: the Play closes it (`by=play`). The countdown never shows with a card (its start closes it). Settings or a dialog opened over the card: the card stays under the modal; its timer keeps running only while not hovered (the pointer over the modal is not over the card). Window hidden: `logic` still ticks (hover false) and closes it. Song edited (text score) while the card is up: the card stays (only a song change closes it); Play again then plays the edited song (it goes through `request_play`, which compiles the current song). Tempo/transpose changes: same. A `Done` for a play the app no longer runs (an id mismatch): no card (E5-A4).
- **D7 DW-1 fix (core, `pipeline/timing.rs`).** `Rules` gains `gap_other: i64` from `p.timing.min_gap_other_button_frames`. `need()`: `(true, true) → max(gap, lead)`, `(true, false) → gap`, `(false, true) → max(gap_other, lead)`, `(false, false) → gap_other`. Nothing else in the compile changes: the modifier change still happens `L` frames before the onset (so with `Go = 1`, `L = 1` the old button's release and the modifier change share a frame, exactly the pattern that sounded in every run since Story 1.6), releases still steal time, too-short removal and the timing-aware fingering pick up the new `need` through `need_of`. Module doc and `docs/score-format-and-mapping.md` timing paragraph updated. Why this fix: in the compiled "Greensleeves" the only transitions with no released frame are the direct swaps (10 of them, `A→R` at 5.0167 s, `A→Y` at 6.0167 s, …), while every transition with a 1-frame gap (all of "Ode to Joy", which has no direct swap and has played with 0 wrong notes since H.18) sounds. The H.49 silent run (G5, A5, B5) starts at a direct swap and ends at the first transition after it that is not a swap following that phrase. The A5 between the two swaps (after a 1-frame gap) being silent too is not explained by the swap alone: H.50 records whether it sounds with the fix (the probe's part 1) and the triage decides. Hypotheses (b) R + stick↑ and (c) the 1-frame lead after the stick returns to centre stay open until H.50; "Ode to Joy" already presses R + stick↑ after a released frame and sounds (H.44–H.47), which weakens (b) for a press from silence.
- **D8 Profile.** `RawTiming.min_gap_other_button_frames: i64`; `Timing.min_gap_other_button_frames: u32` (`u32_in(…, 0, MAX_FRAMES)`); `Profile::min_gap_other_button_us()`; the AD-15 floor does not apply (0 is allowed: it is the A/B value; the same-button gap and the min press keep the floor). `SCHEMA = 3`; `MIGRATIONS = &[Migration { from: 2, apply: migrate_2_to_3 }]`: `table["timing"]` must be a table; if it already has `min_gap_other_button_frames` → `ProfileError::invalid` naming the key ("unknown at schema 2"); else insert `Integer(1)`. A schema-1 file still has no path (`reason=schema`). The bundled `oot-switch2-1.1.1.toml`: `schema = 3` with its comment ("3 since Story 6.7 added `timing.min_gap_other_button_frames`; schema 2 migrates"), the new key after `min_gap_same_button_frames` with a MARGIN comment. Not in Settings: the Settings line edit can only change an existing line, and the owner's schema-2 user copy has none, so a sixth field would fail on the owner's own copy; it is a game-mechanics value like `frame_rate`. Recorded in "AC changed" (Story 5.13's "each timing field" now means the five tuning fields). Check every place that builds a profile text in tests (`core/tests/profile.rs`, `gui/tests/settings_modal_ui.rs`, any `schema = 2` fixture) and the "can't be edited here" detection: a migrated schema-2 user copy must still be editable in Settings (the five lines exist).
- **D9 DW-1 probe (exact text, `app/core/tests/fixtures/scores/dw1-probe.txt`).**

  ```text
  # title: DW-1 probe
  # Story 6.7 bench (H.50, DW-1). Written at sounding pitch: the automatic shift is 0.
  tempo 120
  # Part 1, from 0:00: Greensleeves bars 3-4 (its 0:03.5-0:06.5) at sounding pitch:
  # D6, B5 (A + stick up), G5 (R + stick up), A5 (A), B5 (Y), C6.
  D6/2 B5/4 G5/4. A5/8 B5/4 C6/2 r/2
  # Part 2, from 0:04: one note button straight to another, no modifier:
  # A5 B5 A5 B5 (A Y A Y), F5 A5 F5 A5 (R A R A).
  A5/4 B5/4 A5/4 B5/4 F5/4 A5/4 F5/4 A5/4 r/1
  # Part 3, from 0:10: G5 alone after silence, then G5 A5.
  G5/2 r/2 G5/2 A5/2
  ```

  Compiled today (Story 6.7 analysis, bundled profile): 17 notes, shift 0, no song, nothing too short; part 1 = Y + D↑ + stick↑ (D6), A + stick↑ (B5), **R + stick↑ in A's release frame** (G5, 1.5167 s), A after a 1-frame gap (A5, 2.2667 s), **Y in A's release frame** (B5, 2.5167 s), Y + D↑ (C6); part 2 = A, then **Y, A, Y, R, A, R each in the previous button's release frame** (5.0167–8.0167 s); part 3 = A + stick↓ / Y + stick↓ (the fingering avoids R + stick↑ there; it is a control, not a test of R + stick↑). The pinned test asserts these shapes at `Go = 0` and the gaps at `Go = 1`. Bench reading: the owner counts the notes heard per part (part 1: 6, part 2: 8, part 3: 3).
- **D10 1-minute reference piece (exact text, `app/core/tests/fixtures/scores/reference-1min.txt`).** The Story 5.5 chromatic run (all 19 pitches, 90 bpm), then "Greensleeves" bars 1–16 at sounding pitch (120 bpm; it holds the DW-1 phrase twice), then three bars of eighths with leaps and direct swaps; 99 notes, about 56 s plus the lead; shift 0, no song, nothing too short (checked at today's rules; re-check at `Go = 1` and keep the assertions):

  ```text
  # title: Reference piece
  # Story 6.7 / A.1: the 1-minute reference piece. All 19 sounding pitches (B4-F6), written at
  # sounding pitch so the automatic shift is 0. Chromatic run at 90 bpm, "Greensleeves"
  # (traditional, public domain) at 120 bpm, then eighths with leaps.
  tempo 90
  B4/4 C5/4 C#5/4 D5/4 D#5/4 E5/4 F5/4 F#5/4 G5/4 G#5/4 A5/4 A#5/4 B5/4 C6/4 C#6/4 D6/4 D#6/4 E6/4 F6/4
  E6/4 D#6/4 D6/4 C#6/4 C6/4 B5/4 A#5/4 A5/4 G#5/4 G5/4 F#5/4 F5/4 E5/4 D#5/4 D5/4 C#5/4 C5/4 B4/2 r/4
  tempo 120
  A5/4 C6/2 D6/4 E6/4. F6/8 E6/4 D6/2 B5/4 G5/4. A5/8 B5/4 C6/2 A5/4 A5/4. G#5/8 A5/4 B5/2 G#5/4 E5/2 A5/4
  C6/2 D6/4 E6/4. F6/8 E6/4 D6/2 B5/4 G5/4. A5/8 B5/4 C6/4. B5/8 A5/4 G#5/4. F#5/8 G#5/4 A5/2 r/4
  A5/8 B5/8 A5/8 G5/8 E5/8 G5/8 B5/8 D6/8 C6/8 A5/8 F#5/8 A5/8 D5/8 F#5/8 A5/8 C6/8
  B5/8 G5/8 E5/8 G5/8 C#5/8 E5/8 A5/8 C#6/8 D6/2 r/2
  ```

  No bar checks (`|`): the sections have different bar lengths. If an official song or a too-short note appears at `Go = 1`, change the last three bars only, and record it.
- **D11 Tests.**
  - C.53 (`app/core/tests/pipeline_compile.rs`, plus `core/tests/profile.rs`): AC 4 on exact frames (different buttons, no modifier change: release at `onset − Go`; with a change: `onset − max(Go, L)`, modifier at `onset − L`; `Go = 0` reproduces the old shape; `Go = 3` > `L`); the probe and the 1-minute piece (AC 6); `reference.timeline.csv` unchanged; the migration 2 → 3 (a schema-2 text loads with `Go = 1`, `schema 3` reported; a schema-2 text with the key is refused naming it; a schema-3 text without the key is refused as a missing key; 0 is accepted; `MAX_FRAMES + 1` refused); the proptest additions (AC 7).
  - G.58 (`app/gui/src/endcard.rs` unit tests or `gui/tests/endcard_model.rs`): `detail`/`verdict` boundaries (|Δ| ≤ 150 ms → on time; above it tenths = round_half_up(|Δ| / 100 ms) with a minimum of 2, so 151 ms → "0.2 s late", 250 ms → "0.3 s late", −400 ms → "0.4 s early"), `tick` with hover pausing (hovered time never counts, 6 s of unhovered time expires), `acts_on`, banned words, the m:ss rounding.
  - G.59 (`app/gui/tests/endcard_app.rs`, new; the `interrupt_app.rs`/`live_app.rs` rig with `FakeController`, fake UI clock, kittest where the view matters): a play to `PLAYBACK_DONE` → `play settled` → `play idle` → `endcard shown` with the line's fields, the card's title/detail in the AccessKit tree; Close → `closed by=close`; 6 s of fake time → `by=timeout` (and the repaint scheduled, not polled); hovered for 10 s then unhovered for 6 s → `by=timeout` only after the unhovered 6 s; Play again → `endcard again` + `confirm shown … trigger=again` (or `countdown start … trigger=again` with `skip_ready_confirm`), the card closed `by=again`, and the new play's `from` equals the finished run's; Play again while gated (a LED off) → refused, the card stays; Esc → `by=esc` plus the STOP line; a Stopped end / a banner end → no card; a `Done` with a stale id → no card; no audio queued by the card (the preview/tick sink sees nothing); a new song → `by=song`; a hidden window (no `ui()` passes) still times out (E4-A5 source assertion like G.57's).
- **D12 No new crate (E5-A2).** std, egui/eframe 0.37, the workspace crates, `toml` (already in `ocb-core`). Expected `Cargo.lock` diff: none. If one is added anyway, record `https://crates.io/crates/<name>/<version>/dependencies` and the new `Cargo.lock` entries here.

### Where things go

- Core: `app/core/src/pipeline/timing.rs` (`Rules`, `need`), `app/core/src/profile.rs` (schema 3, migration, field), `app/profiles/oot-switch2-1.1.1.toml`, fixtures `app/core/tests/fixtures/scores/{dw1-probe.txt, reference-1min.txt, reference-1min.timeline.csv}`, tests `app/core/tests/{pipeline_compile.rs, profile.rs}`.
- Services: `app/services/src/stream.rs` (`PlayEnd.elapsed_us`), `app/services/src/worker.rs` (`end_play`), `app/services/tests/play.rs` (the Done end carries `elapsed_us`; `Some` only for Done).
- App: `app/gui/src/endcard.rs` (new), `app/gui/src/lib.rs`, `app/gui/src/app.rs`, `app/gui/src/play.rs` (`PlayTrigger::Again`), `app/gui/src/ui/note_view.rs` (or `ui/end_card.rs`), `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/theme.rs` (`components::end_card` tokens: `WIDTH = 440`, `RING = 6`, `TOP_FRACTION = 0.52`, paddings 24/30/20 from the mock, title size 24, detail 12.5 → the existing `SMALL`), `app/gui/tests/endcard_app.rs` (new), `app/gui/tests/design_tokens.rs` (new tokens).
- Docs listed in AC 8.

### Existing code to reuse (read before writing)

- `interruption.rs` (6.6): the seq pattern, `acts_on`, line builders, `COPY` + banned words. Mirror it, do not generalise the banner.
- `App::play_idle_with`, `App::request_play` (returns `bool`), `begin_play`, `play_at`, `song_drain` (`by=song`), `close_banner` (6.6) — the card's close calls sit next to the banner's.
- The empty state's ink-fill / ink-outline parchment buttons (Story 5.7) and the note-view corner brackets (Story 4.3 painting helpers).
- `PlayFrom`, `play::first_refusal`, `play::button` (6.2) — Play again is a Play click with another trigger.
- The fake clocks: `UiClock`, the worker's fake clock in `SimRig`; `FakeController` sends `PLAYBACK_DONE` when the END is applied.

### What must keep working

- Every 6.1–6.6 line and its order: `play settled` → `play idle` → then `endcard shown`. The banner rules (persists until acted on) are untouched.
- `reference.timeline.csv`, `ocb-dev`'s `reference_timeline.rs`, H.18's `ode-to-joy-90bpm.csv` (not generated by this compiler: untouched).
- Settings: the five timing fields, Reset, Open profile file, the "can't be edited here" rule, on the owner's schema-2 user copy too.
- Every test that compiles a song (G.4x play tests, the Roll, the too-short gating): onsets never move; a timeline's note count may not change for the bundled examples (assert in C.53 that the four bundled examples play the same number of notes at `Go = 1` as before: Greensleeves 37, Ode to Joy 30, Frère Jacques 32, Twinkle 42; if one changes, stop and record why).

### AC → measurement

| AC | Measured by |
|---|---|
| 1, 3 | G.59 (app rig), H.50 end-card steps |
| 2 | G.58 boundaries, G.59 line fields, H.50 (the owner reads "on time") |
| 4, 7 | C.53 frames and proptest |
| 5 | C.53 profile/migration, H.50 log `profile loaded … schema=3 source=user` |
| 6 | C.53 fixtures |
| 8 | review |
| 9 | Debug Log red-proof table |
| 10 | H.50 / A.1 rows in `docs/test-plan.md` |

### H.50 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

Prepared by the coordinator after the review: the release build at the PR head, a pre-fix build of `main` at `9a6b584` (`cargo build --locked --release -p ocb-app --target-dir target/dw1-before`, so `app/target/dw1-before/release/bonooru`) for the A/B, the H.50 row with an empty result. The steps: (A) the probe with the pre-fix build: which notes are silent per part (expected: part 1's G5, A5, B5 and some or all of part 2 if the swap is the cause); (B) the probe with this build: all 17 notes; (C) "Greensleeves" with this build: 0 wrong notes, listening at 0:05–0:07 and 0:17–0:19; (D) the 1-minute reference piece: 0 wrong notes (A.1); (E) end card: shown at the end with "on time", hover pauses, auto-dismiss, Close, Play again, no sound. If (B) still has silent notes: record them, and the triage chooses between `modifier_lead_frames = 2` (hypothesis c) and a fingering rule against R + stick↑ by swap (hypothesis b), tested by editing the user copy (Open profile file) and restarting the app.

### Anti-flake (E4-A4)

Fake clocks advanced while waiting; no wall-clock upper bounds; wait for the log line, not only the state; time references taken before the action; high kittest `max_steps` with a worker thread. The 6 s timeout and the hover pause are tested only with the fake UI clock.

### E4-A5

The card's timer, its expiry and every close except the button/Esc clicks run in `App::logic` (`endcard_drain` or inside `play_drain`'s idle path + a per-pass tick). Add a source assertion like G.57's: the tick/expiry is not in `ui()`.

### Deferred out of this story

- DW-2 (controller reboot after a watchdog seen at the next Play) and DW-3 (automatic way past the controller assignment screen): Epic 6 retrospective.
- A Settings field for `min_gap_other_button_frames`: not planned (D8).

### E5-A2 (new dependencies)

No new crate expected (D12). Record the result here at the end of dev.

### Previous story intelligence (6.6)

- `play_idle_with` takes the play id from its caller (G.57 found `playback.id()` already `None`): do the same for the card.
- `FakeController::reboot()` needs `inject_raw_nak` to be seen mid-stream; not needed here.
- Kittest: assert on `query_by_role_and_label(..).is_some()`; a panic is not an assertion for the red-proof script.
- Copy through `leds::BANNED_WORDS`; `ui.scope_id()`; `cargo fmt` reflows code (take red-proof patterns from formatted source).
- `cargo test -p ocb-services --test play` does not build alone: run services tests with `--workspace` (also in red-proof specs).
- A disabled app button senses hover only (`widgets::button_sense`).

### Git intelligence (last commits)

`9a6b584` merged 6.6 (PR #78): `interruption.rs`, the worker watchdog, `SettledBy::Worker`, `stop sent` for the watchdog STOP (R29). No dependency change in Epic 6.

### Latest tech information

No library change: egui/eframe/kittest 0.37 (`LayoutJob` for the two-colour title, `Response::contains_pointer`, `Context::request_repaint_after`), `toml` as pinned in `ocb-core`, toolchain 1.100.0.

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure; purity gate), `ocb-services`, `ocb-app` (`gui/`), `ocb-sim` (test-only). Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.
- cargo: `TC=$(rustup which --toolchain 1.100.0 cargo | xargs dirname); PATH="$TC:$PATH" cargo …` in `app/`.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.7; UX-DR46; A.1; NFR-08]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:36, 485–495, 629, 641, 683, 687, 689, 748; EXPERIENCE.md:96, 147, 196, 251, 324, 432; mockups/key-dialogs.html:150–154, 754]
- [Source: _bmad-output/implementation-artifacts/deferred-work.md DW-1; 6-6-interruption-banner-and-resume.md "Deferred out of this story"]
- [Source: docs/ocarina-input-mechanics.md U2, U3, U5, U7, U10; docs/score-format-and-mapping.md timing rules, schema, migration]
- [Source: app/core/src/pipeline/timing.rs; app/core/src/profile.rs; app/services/src/{stream,worker}.rs; app/gui/src/{app,play,live,interruption,song}.rs; app/gui/src/ui/{note_view,main_screen,widgets,theme}.rs]

## Tasks / Subtasks

- [ ] Task 1: Core DW-1 fix (AC 4, 7): `Rules.gap_other`, `need`, module doc; C.53 frame tests and proptest
- [ ] Task 2: Profile schema 3 (AC 5): field, validation, migration 2 → 3, bundled profile, profile tests; Settings still works on a schema-2 user copy
- [ ] Task 3: Fixtures (AC 6): `dw1-probe.txt`, `reference-1min.txt`, its golden CSV, the pinned tests; the four bundled examples' note counts
- [ ] Task 4: Worker elapsed time (AC 2): `PlayEnd.elapsed_us`, `end_play`, services tests
- [ ] Task 5: End-card model (AC 1–3): `endcard.rs`, G.58
- [ ] Task 6: End-card view and app wiring (AC 1–3): tokens, painter, `NoteViewView`/`Output`, `App` state, lines, `PlayTrigger::Again`, `App::logic` timer; G.59
- [ ] Task 7: Docs (AC 8) and red proofs (AC 9) with `tools/red-proof.sh`; fmt, clippy, all tests green

## Dev Agent Record

### Agent Model Used

### Debug Log References

### Completion Notes List

### File List

## Change Log

- 2026-12-14: Story 6.7 created (ready-for-dev), DW-1 taken in (AC 4–6).
