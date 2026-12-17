---
baseline_commit: 9a6b584
---

# Story 6.7: End-of-song card and reference piece

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a small celebration when a song finishes, and proof the reference piece plays perfectly,
so that the moment the song plays on the Switch feels complete (A.1).

Source:
- `epics.md` › Epic 6, Story 6.7 (UX-DR46, A.1, NFR-08). The last story of Epic 6 (M6).
- `deferred-work.md` DW-1 (high, target 6.7): three notes of "Greensleeves" near 0:06 never sound on the Switch (H.49 F1). It blocks AC 2's "0 wrong notes", so this story takes it in (AC 4–7). DW-2 and DW-3 stay for the Epic 6 retrospective: not in this story. (Reverted after H.50: the DW-1 fix was removed, see #80.)
- Story 6.6 (merged, PR #78): `PlayEnd`, `play_idle_with`, the banner model (`interruption.rs`: seq, `acts_on`), `PlayTrigger::Resume`, `request_play` returning `bool`, `Playback::Settling`, the `play settled` → `play idle` order. Its "Deferred out of this story" holds the DW-1 compiler dump and hypotheses.
- Story 6.5: `PlayRun` (`id`, `from`, `from_us`, `offset_us`, `events`, `held_t`), `PlayClock`, `live::song_us`.
- Story 5.5: the timing rules (`app/core/src/pipeline/timing.rs`), the reference golden (`core/tests/fixtures/scores/reference.txt`, 37 notes, 25 s). Story 5.1: profile schema, migration chain (`MIGRATIONS`, empty today). Story 5.13: the Settings modal edits five `[timing]` keys by line edit.
- UX: `DESIGN.md:485–495` (`end-card` tokens), `:689` (corner brackets), `:748` (End-of-song card), `:629` (amber-ink), `:641` (`card-title` typography); `EXPERIENCE.md:147` (copy), `:196` (component), `:251` (state Done), `:324` (silent), `:432` (EVENT PLAYBACK_DONE → card); `mockups/key-dialogs.html:150–154, 754` (`.endcard`).
- Retro rules in force: E4-A4 (anti-flake), E4-A5 (timers and transitions in `App::logic`), E5-A2 (new-crate check; none expected), E5-A3 (red proofs with `tools/red-proof.sh`; one that cannot go red is declared), E5-A4 (every async result names its request: the play end carries its play id; the card has a seq; Play again/Close act only on the drawn seq), E5-A5 (PR "AC changed" section), E5-A6 (bookkeeping).

**This story has a manual part (H.50 and A.1):** the owner plays the DW-1 probe, "Greensleeves" and the 1-minute reference piece on the Switch with OoT, and checks the end card. Claude stops before it and returns the checklist. (Reverted after H.50: the DW-1 fix was removed, see #80.)

## Acceptance Criteria

1. **End card (UX-DR46, D1–D6).** When the app's running play ends `Done` (`PlayEnd { id, reason: Done }` naming the app's run; EVENT `PLAYBACK_DONE`), after `play idle`, a parchment end card (about 440 pt wide, `rounded.lg`, a 6 pt Frame ring, the four corner brackets) shows centred over the note view only: the title "You played " (ink) + the song name (`amber-ink`) + "!" in `card-title` (Cormorant Garamond 700, 24 pt), the detail line "m:ss · N notes · on time" (`small`, `ink-soft`), and two buttons: Play again (ink fill, parchment text) and Close (ink outline). It auto-dismisses after 6 s; the 6 s counts only while the pointer is not over the card (the timer pauses while hovered and continues where it stopped). It makes no sound. No other end (Stopped, a banner cause, a refusal) shows it.
2. **Detail line (D2).** `m:ss` is the actual duration of the play (worker clock from START sent to `PLAYBACK_DONE`, minus the START lead), `N` the number of notes the run played (distinct `NoteRef.index` in the run's events; a re-press counts once), and the verdict compares actual with expected (the run's END `t_us`): within ±150 ms "on time", else "0.4 s late" / "0.4 s early" (one decimal, rounded half up, at least 0.2). The worker reports the elapsed time with the end: `PlayEnd` gains `elapsed_us: Option<u64>` (`Some` only for `Done`). With `None` (should not happen) the line drops the verdict: "m:ss · N notes" from the expected duration.
3. **Card actions (D3, D4, E5-A4).** The card has a seq (`endcard_seq`, per card). Play again acts as the Play button the finished run came from (`run.from`: Play from start or Play from cursor), with `PlayTrigger::Again` (`as_str` "again"), through `request_play` (gating, readiness confirm, countdown); a refused Play again leaves the card up. Close, Esc (which still sends the usual harmless STOP), the timeout, any Play start (`begin_play`/`play_at`), a song change and a banner closing it log the cause. Play again/Close act only when the output names the drawn seq. All timer logic (start, pause, expiry, repaint scheduling) lives in `App::logic` (E4-A5); `ui()` only reports clicks and hover.
4. **Removed after H.50** (DW-1 not fixed; see the DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80)): ~~**DW-1 fix: a release gap between different note buttons (D7).** The timing rules never press a note button in the same frame another one is released: a transition between two different buttons needs `min_gap_other_button_frames` (new `[timing]` key, bundled value 1) all-buttons-released frames, so `need(a, b)` = `G` for the same button, `max(Go, L)` for different buttons with a modifier change, `Go` for different buttons without one (`G` = same-button gap, `L` = modifier lead, `Go` = the new key). The timing-aware fingering uses the same `need`. With `Go = 0` the timeline is byte-identical to today's (the A/B and the old golden prove it).~~
5. **Removed after H.50** (DW-1 not fixed; see the DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80)): ~~**Profile schema 3 (D8).** `SCHEMA` = 3; the bundled profile has `schema = 3` and `min_gap_other_button_frames = 1` with a tag comment (MARGIN: 0 frames failed in H.49 F1 / DW-1, 1 frame is what every modifier-change transition has had since Story 1.6 and it always sounded). The migration chain gets its first step, 2 → 3, which inserts `timing.min_gap_other_button_frames = 1` (refusing a schema-2 table that already has the key, like any unknown key at schema 2). A schema-2 user copy (the owner has one) loads through it (`profile loaded … schema=3 source=user`). Range 0..=`MAX_FRAMES`. Not a Settings field (D8): `TimingField` keeps its five; Reset to defaults leaves the key as it is.~~
6. **Changed after H.50:** only the 1-minute reference piece remains (`reference-1min.txt`, its golden `reference-1min.timeline.csv` at the Story 6.6 timing rules, C.53 `c53_reference_1min_golden`: 99 notes, 19 pitches, shift 0, no song, nothing too short); the DW-1 probe is removed (see the DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80)). Original: ~~**Test inputs for DW-1 and A.1 (D9, D10).** Committed and pinned: `app/core/tests/fixtures/scores/dw1-probe.txt` (exact text in D9) and `app/core/tests/fixtures/scores/reference-1min.txt` (exact text in D10). Core tests assert: both parse with no error, auto shift 0, no official song in the report, nothing too short; the probe's compiled transitions at `Go = 0` are the DW-1 pattern (A + stick↑ → R + stick↑ pressed in the release frame; A → Y in the release frame; the part-2 swaps A→Y, Y→A, A→Y, Y→R, R→A, A→R in the release frame) and at the bundled `Go = 1` every one of them has exactly one all-released frame; the 1-minute piece fingers all 19 pitches (71..=89), and its timeline equals a committed `reference-1min.timeline.csv` (`OCB_WRITE_FIXTURES=1` to rewrite, as `c35_reference_golden`). The existing `reference.timeline.csv` must not change (it has no direct swap; the golden test proves it).~~
7. **Removed after H.50** (DW-1 not fixed; see the DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80)): ~~**Property tests follow the rule.** The C.35 proptest: different buttons are never pressed in the frame another is released; between presses of different buttons at least `Go` released frames; a too-short note always has a candidate onset closer than `P + max(G, L, Go)`; every existing property still holds.~~
8. **Docs.** `docs/score-format-and-mapping.md` (timing rules with `Go`, the key, schema 3 and the 2 → 3 step), `docs/ocarina-input-mechanics.md` (U3 gains the direct-swap observation with the H.49/H.50 data, as UNVERIFIED until H.50), the profile header comment, `docs/test-plan.md` (C.35 and C.30 updated, new rows C.53, G.58, G.59, H.50; A.1 points to H.50), `EXPERIENCE.md` (End-of-song card: "Story 6.7: implemented" plus the exact copy and close causes), `DESIGN.md` only if a token is added, `app/README.md` (the new lines). **After H.50:** the DW-1 parts (timing rules with Go, the key, schema 3, the 2 → 3 step, the U3 note, the profile header) are reverted; the end card, README, EXPERIENCE and test-plan rows C.53 (reduced), G.58, G.59, H.50, A.1 stay.
9. **Tests (D11).** C.53 (core: AC 4–7), G.58 (end-card model, pure), G.59 (app: AC 1–3 on the fake controller with a fake clock). Red proofs for every new or changed test with `tools/red-proof.sh`, listed in the Debug Log. **After H.50:** C.53 is the 1-minute reference golden and the elapsed-time test only.
10. **Manual (H.50, A.1).** The owner runs the H.50 checklist (macOS, Switch 2 + OoT): the DW-1 A/B with the probe (the pre-fix build vs this build), "Greensleeves" with 0 wrong notes, the 1-minute reference piece with 0 wrong notes (A.1 recorded with the test environment), the end card checks. **After H.50:** H.50 ran (end card PASS, DW-1 not fixed); A.1 deferred, not run, blocked by DW-1 (#80 (https://github.com/basteez/bonooru/issues/80)).

## Dev Notes

### Decisions

- **D1 Model (`app/gui/src/endcard.rs`, new, pure, no egui).** `pub struct EndCard { pub seq: u64, pub play_id: u64, pub song: String, pub detail: String, pub again: PlayFrom, pub left_us: u64, pub last_tick_us: u64 }` (or equivalent; keep it pure and testable). `pub const AUTO_DISMISS_US: u64 = 6_000_000;`, `pub const ON_TIME_US: u64 = 150_000;`, `pub fn detail(actual_us: Option<u64>, expected_us: u64, notes: usize) -> String`, `pub fn verdict(actual_us, expected_us) -> Verdict { OnTime, Late(tenths), Early(tenths) }`, `pub fn tick(&mut self, now_us, hovered: bool) -> bool` (true when expired; hovered time does not count), `pub fn acts_on(&self, seq) -> bool`. Copy constants: `TITLE_PREFIX = "You played "`, `TITLE_SUFFIX = "!"`, `ON_TIME = "on time"`, `PLAY_AGAIN = "Play again"`, `CLOSE = "Close"`, `COPY` array for the banned-words test (`leds::BANNED_WORDS`). Time format: reuse the existing m:ss helper (`song::fmt_time` or whatever 6.2/6.6 use for "0:42" and the banner; do not add a second one). The separator is " · " (U+00B7 with spaces) as in the mock.
- **D2 Elapsed time (worker).** `PlayEnd { id, reason, elapsed_us: Option<u64> }`; `end_play(Done)` sets `Some(now − play_started_us)` (read before it is cleared); every other constructor `None`. `ocb_services::stream` docs updated. The app: `actual_us = elapsed_us.saturating_sub(lead_us)` where `lead_us` is the timeline's `lead_us` (the run keeps it or the app reads it from the compiled timeline it sent; add `lead_us` to `PlayRun` if it is not reachable). `expected_us` = the run's last event `t_us` (END). Duration shown = actual (rounded down to the second, like every other m:ss in the app). The ±150 ms window: three STATUS periods (AD-19, 50 ms) to absorb a `PLAYBACK_DONE` seen by a STATUS rise instead of its EVENT plus the START's delivery; a real drift (Epic 7 measures it) shows as late/early.
- **D3 App wiring.** `App.end_card: Option<EndCard>`, `endcard_seq: u64`, `endcard_hovered: bool` (written by `ui()` from the card's response: `contains_pointer()` of the card rect). Shown in `play_idle_with` when the end is `Done` and names the run, after the `play idle` line (`play settled` → `play idle` → `endcard shown`). A `Done` never shows a play banner; an import banner left from an earlier failed drop stays, and the card is painted after it (countdown veil / banner / end card are siblings over the note view, the card last). `App::logic` each pass: `tick(now, endcard_hovered)`; expired → close `by=timeout`; else `ctx.request_repaint_after(remaining)` (not a busy repaint). Close causes: `close` (button), `esc` (Esc key, which also keeps its STOP), `timeout`, `play` (`begin_play` / `play_at`, also when Play again started it: log `endcard again seq` first, then `closed by=again` when `request_play` accepted), `song` (a new song lands, as 6.6's `by=song`), `banner` (a banner shown while it is up, e.g. a failed drop). Lines (D5). Test hooks: `App::end_card_view()` (seq, title, detail, hovered-paused state) like `banner_view()`.
- **D4 View (`ui::note_view` or a new `ui::end_card` module).** `NoteViewView.end_card: Option<EndCardView<'a>>` `{ seq, song, detail }`; `NoteViewOutput` gains `endcard_again: Option<u64>`, `endcard_close: Option<u64>`, `endcard_hovered: bool`. Paint: parchment fill, `rounded.lg` (check `theme` for the existing `RADIUS_LG`), the 6 pt Frame ring (`card-inset`), corner brackets with the existing painter (the note-view card's brackets, `ui::widgets`/`ui::painting` from Story 4.3: reuse, do not redraw), title as one galley with two colours (`LayoutJob` sections: ink, amber-ink, ink), detail line, the buttons with the existing parchment button pair (ink fill / ink outline, used by the empty state: `TextButtonLook` variants from 5.7 — find and reuse). Centre: the note view's rect centre, top at 52 % as the mock. Width 440 pt, clamped to the note view width minus 2 × card inset on small windows (1024 px minimum: the note view is about 440 px). AccessKit: the card is a `Role::Group`/`Dialog`-like node labelled with the title; buttons labelled. Not modal: no focus stealing, no scrim; Tab reaches its buttons.
- **D5 Lines.** `endcard shown seq=<n> play_id=<id> actual_us=<a|-> expected_us=<e> notes=<n> verdict=<on_time|late|early|->`, `endcard closed seq=<n> by=<close|esc|timeout|play|again|song|banner>`, `endcard again seq=<n> from=<start|cursor>` (then the usual `play requested … trigger=again` or `confirm shown … trigger=again`). No song name in these lines: `opened file="…"` (5.7) already names the song.
- **D6 Edge cases.** A card up and a Play shortcut: the Play closes it (`by=play`). The countdown never shows with a card (its start closes it). Settings or a dialog opened over the card: the card stays under the modal; its timer keeps running only while not hovered (the pointer over the modal is not over the card). Window hidden: `logic` still ticks (hover false) and closes it. Song edited (text score) while the card is up: the card stays (only a song change closes it); Play again then plays the edited song (it goes through `request_play`, which compiles the current song). Tempo/transpose changes: same. A `Done` for a play the app no longer runs (an id mismatch): no card (E5-A4).
- **D7 (reverted after H.50; DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80))** **DW-1 fix (core, `pipeline/timing.rs`).** `Rules` gains `gap_other: i64` from `p.timing.min_gap_other_button_frames`. `need()`: `(true, true) → max(gap, lead)`, `(true, false) → gap`, `(false, true) → max(gap_other, lead)`, `(false, false) → gap_other`. Nothing else in the compile changes: the modifier change still happens `L` frames before the onset (so with `Go = 1`, `L = 1` the old button's release and the modifier change share a frame, exactly the pattern that sounded in every run since Story 1.6), releases still steal time, too-short removal and the timing-aware fingering pick up the new `need` through `need_of`. Module doc and `docs/score-format-and-mapping.md` timing paragraph updated. Why this fix: in the compiled "Greensleeves" the only transitions with no released frame are the direct swaps (10 of them, `A→R` at 5.0167 s, `A→Y` at 6.0167 s, …), while every transition with a 1-frame gap (all of "Ode to Joy", which has no direct swap and has played with 0 wrong notes since H.18) sounds. The H.49 silent run (G5, A5, B5) starts at a direct swap and ends at the first transition after it that is not a swap following that phrase. The A5 between the two swaps (after a 1-frame gap) being silent too is not explained by the swap alone: H.50 records whether it sounds with the fix (the probe's part 1) and the triage decides. Hypotheses (b) R + stick↑ and (c) the 1-frame lead after the stick returns to centre stay open until H.50; "Ode to Joy" already presses R + stick↑ after a released frame and sounds (H.44–H.47), which weakens (b) for a press from silence.
- **D8 (reverted after H.50; DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80))** **Profile.** `RawTiming.min_gap_other_button_frames: i64`; `Timing.min_gap_other_button_frames: u32` (`u32_in(…, 0, MAX_FRAMES)`); `Profile::min_gap_other_button_us()`; the AD-15 floor does not apply (0 is allowed: it is the A/B value; the same-button gap and the min press keep the floor). `SCHEMA = 3`; `MIGRATIONS = &[Migration { from: 2, apply: migrate_2_to_3 }]`: `table["timing"]` must be a table; if it already has `min_gap_other_button_frames` → `ProfileError::invalid` naming the key ("unknown at schema 2"); else insert `Integer(1)`. A schema-1 file still has no path (`reason=schema`). The bundled `oot-switch2-1.1.1.toml`: `schema = 3` with its comment ("3 since Story 6.7 added `timing.min_gap_other_button_frames`; schema 2 migrates"), the new key after `min_gap_same_button_frames` with a MARGIN comment. Not in Settings: the Settings line edit can only change an existing line, and the owner's schema-2 user copy has none, so a sixth field would fail on the owner's own copy; it is a game-mechanics value like `frame_rate`. Recorded in "AC changed" (Story 5.13's "each timing field" now means the five tuning fields). Check every place that builds a profile text in tests (`core/tests/profile.rs`, `gui/tests/settings_modal_ui.rs`, any `schema = 2` fixture) and the "can't be edited here" detection: a migrated schema-2 user copy must still be editable in Settings (the five lines exist).
- **D9 (reverted after H.50; DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80))** **DW-1 probe (exact text, `app/core/tests/fixtures/scores/dw1-probe.txt`).**

  ```text
  # title: DW-1 probe
  # Story 6.7 bench (H.50, DW-1). Written at sounding pitch: the automatic shift is 0.
  tempo 120
  # Part 1, from 0:00: Greensleeves bars 3-4 (its 0:03.5-0:06.5) at sounding pitch:
  # D6, B5 (A + stick up), G5 (R + stick up), A5 (A), B5 (Y), C6.
  D6/2 B5/4 G5/4. A5/8 B5/4 C6/2 r/2
  # Part 2, from 0:05: one note button straight to another, no modifier:
  # A5 B5 A5 B5 (A Y A Y), F5 A5 F5 A5 (R A R A).
  A5/4 B5/4 A5/4 B5/4 F5/4 A5/4 F5/4 A5/4 r/1
  # Part 3, from 0:11: G5 alone after silence, then G5 A5.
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

  No bar checks (`|`): the sections have different bar lengths. If an official song or a too-short note appears at `Go = 1`, change the last three bars only, and record it. (Reverted after H.50: the DW-1 fix was removed, see #80.)
- **D11 Tests.**
  - C.53 (`app/core/tests/pipeline_compile.rs`, plus `core/tests/profile.rs`): AC 4 on exact frames (different buttons, no modifier change: release at `onset − Go`; with a change: `onset − max(Go, L)`, modifier at `onset − L`; `Go = 0` reproduces the old shape; `Go = 3` > `L`); the probe and the 1-minute piece (AC 6); `reference.timeline.csv` unchanged; the migration 2 → 3 (a schema-2 text loads with `Go = 1`, `schema 3` reported; a schema-2 text with the key is refused naming it; a schema-3 text without the key is refused as a missing key; 0 is accepted; `MAX_FRAMES + 1` refused); the proptest additions (AC 7). (Reverted after H.50: the DW-1 fix was removed, see #80.)
  - G.58 (`app/gui/src/endcard.rs` unit tests or `gui/tests/endcard_model.rs`): `detail`/`verdict` boundaries (|Δ| ≤ 150 ms → on time; above it tenths = round_half_up(|Δ| / 100 ms) with a minimum of 2, so 151 ms → "0.2 s late", 250 ms → "0.3 s late", −400 ms → "0.4 s early"), `tick` with hover pausing (hovered time never counts, 6 s of unhovered time expires), `acts_on`, banned words, the m:ss rounding.
  - G.59 (`app/gui/tests/endcard_app.rs`, new; the `interrupt_app.rs`/`live_app.rs` rig with `FakeController`, fake UI clock, kittest where the view matters): a play to `PLAYBACK_DONE` → `play settled` → `play idle` → `endcard shown` with the line's fields, the card's title/detail in the AccessKit tree; Close → `closed by=close`; 6 s of fake time → `by=timeout` (and the repaint scheduled, not polled); hovered for 10 s then unhovered for 6 s → `by=timeout` only after the unhovered 6 s; Play again → `endcard again` + `confirm shown … trigger=again` (or `countdown start … trigger=again` with `skip_ready_confirm`), the card closed `by=again`, and the new play's `from` equals the finished run's; Play again while gated (a LED off) → refused, the card stays; Esc → `by=esc` plus the STOP line; a Stopped end / a banner end → no card; a `Done` with a stale id → no card; no audio queued by the card (the preview/tick sink sees nothing); a new song → `by=song`; a hidden window (no `ui()` passes) still times out (E4-A5 source assertion like G.57's).
- **D12 No new crate (E5-A2).** std, egui/eframe 0.37, the workspace crates, `toml` (already in `ocb-core`). Expected `Cargo.lock` diff: none. If one is added anyway, record `https://crates.io/crates/<name>/<version>/dependencies` and the new `Cargo.lock` entries here.

### Where things go

- Core: `app/core/src/pipeline/timing.rs` (`Rules`, `need`), `app/core/src/profile.rs` (schema 3, migration, field), `app/profiles/oot-switch2-1.1.1.toml`, fixtures `app/core/tests/fixtures/scores/{dw1-probe.txt, reference-1min.txt, reference-1min.timeline.csv}`, tests `app/core/tests/{pipeline_compile.rs, profile.rs}`. (Reverted after H.50: the DW-1 fix was removed, see #80.)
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
- Settings: the five timing fields, Reset, Open profile file, the "can't be edited here" rule, on the owner's schema-2 user copy too. (Reverted after H.50: the DW-1 fix was removed, see #80.)
- Every test that compiles a song (G.4x play tests, the Roll, the too-short gating): onsets never move; a timeline's note count may not change for the bundled examples (assert in C.53 that the four bundled examples play the same number of notes at `Go = 1` as before: Greensleeves 37, Ode to Joy 30, Frère Jacques 32, Twinkle 42; if one changes, stop and record why). (Reverted after H.50: the DW-1 fix was removed, see #80.)

### AC → measurement

| AC | Measured by |
|---|---|
| 1, 3 | G.59 (app rig), H.50 end-card steps |
| 2 | G.58 boundaries, G.59 line fields, H.50 (the owner reads "on time") |
| 4, 7 | removed after H.50 (#80) |
| 5 | removed after H.50 (#80) |
| 6 | C.53 `c53_reference_1min_golden` |
| 8 | review |
| 9 | Debug Log red-proof table |
| 10 | H.50 / A.1 rows in `docs/test-plan.md` |

### H.50 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

Prepared by the coordinator after the review: the release build at the PR head, a pre-fix build of `main` at `9a6b584` (`cargo build --locked --release -p ocb-app --target-dir target/dw1-before`, so `app/target/dw1-before/release/bonooru`) for the A/B, the H.50 row with an empty result. The steps: (A) the probe with the pre-fix build: which notes are silent per part (expected: part 1's G5, A5, B5 and some or all of part 2 if the swap is the cause); (B) the probe with this build: all 17 notes; (C) "Greensleeves" with this build: 0 wrong notes, listening at 0:05–0:07 and 0:17–0:19; (D) the 1-minute reference piece: 0 wrong notes (A.1); (E) end card: shown at the end with "on time", hover pauses, auto-dismiss, Close, Play again, no sound. If (B) still has silent notes: record them, and the triage chooses between `modifier_lead_frames = 2` (hypothesis c) and a fingering rule against R + stick↑ by swap (hypothesis b), tested by editing the user copy (Open profile file) and restarting the app. (Reverted after H.50: the DW-1 fix was removed, see #80.)

### Anti-flake (E4-A4)

Fake clocks advanced while waiting; no wall-clock upper bounds; wait for the log line, not only the state; time references taken before the action; high kittest `max_steps` with a worker thread. The 6 s timeout and the hover pause are tested only with the fake UI clock.

### E4-A5

The card's timer, its expiry and every close except the button/Esc clicks run in `App::logic` (`endcard_drain` or inside `play_drain`'s idle path + a per-pass tick). Add a source assertion like G.57's: the tick/expiry is not in `ui()`.

### Deferred out of this story

- DW-2 (controller reboot after a watchdog seen at the next Play) and DW-3 (automatic way past the controller assignment screen): Epic 6 retrospective.
- A Settings field for `min_gap_other_button_frames`: not planned (D8). (Reverted after H.50: the DW-1 fix was removed, see #80.)

### E5-A2 (new dependencies)

No new crate expected (D12). Record the result here at the end of dev.

Result (dev, 2026-12-14): no new crate. `git diff 9a6b584 -- app/Cargo.lock app/Cargo.toml 'app/*/Cargo.toml'` is empty: `Cargo.lock` and every manifest unchanged.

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

- [x] Task 1: ~~Core DW-1 fix (AC 4, 7)~~ implemented, then reverted after H.50 (DW-1 not fixed): the Story 6.6 timing rules stand
- [x] Task 2: ~~Profile schema 3 (AC 5)~~ implemented, then reverted after H.50: the profile stays schema 2, no migration
- [x] Task 3: Fixtures (AC 6): `reference-1min.txt`, its golden CSV at the 6.6 rules, `c53_reference_1min_golden` (the DW-1 probe removed after H.50)
- [x] Task 4: Worker elapsed time (AC 2): `PlayEnd.elapsed_us`, `end_play`, services tests
- [x] Task 5: End-card model (AC 1–3): `endcard.rs`, G.58
- [x] Task 6: End-card view and app wiring (AC 1–3): tokens, painter, `NoteViewView`/`Output`, `App` state, lines, `PlayTrigger::Again`, `App::logic` timer; G.59
- [x] Task 7: Docs (AC 8) and red proofs (AC 9) with `tools/red-proof.sh`; fmt, clippy, all tests green

## Dev Agent Record

### Agent Model Used

claude-opus-5-5

### Debug Log References

- Red proofs (E5-A3) with `tools/red-proof.sh --spec`: run 1 (spec67, 54 proofs: 48 as expected), run 2 (spec67b: T2 and P5 with `--accept-panic`, T6 again, P2 and A6 after the test fixes, G41 again), run 3 (spec67c: T6c, G41). Every row below ends as expected except the declared T6. `.rs` checksums matched on every run.

| Proof | Test | Mutation | Result |
|---|---|---|---|
| T1 | `c35_timing_rules` | `(false, false) => rules.gap_other` → `0` | RED (test removed after H.50) |
| T2 | `c35_properties` | same | RED: `prop_assert!` "pressed in the release frame" (the script reports a proptest failure whose message is not `assertion …` as PANIC; accepted with `--accept-panic`, run 2) (test removed after H.50) |
| T3 | `c53_gap_other_button_frames` | same | RED (test removed after H.50) |
| T4 | `c53_dw1_probe` | same | RED (at 1 516 667) (test removed after H.50) |
| T5 | `c53_reference_1min_golden` | same | RED (superseded: the test was rewritten after H.50, see H1, H2) |
| T6 | `c53_go_zero_is_the_old_timeline` | `(false, false)` → `gap_other.max(1)` (run 1), `gap_other + 3` (run 2) | GREEN both: declared, see below (test removed after H.50) |
| T6b | `c53_go_zero_is_the_old_timeline` | `(false, true)` → `gap_other + lead` | RED (Go = 1) (test removed after H.50) |
| T6c | `c53_dw1_probe` | `(false, false)` → `gap_other.max(1)` (the Go = 0 rule) | RED (test removed after H.50) |
| T7 | `c53_bundled_examples_keep_their_notes` | `(false, false)` → `0` | RED (test removed after H.50) |
| T8 | `c53_gap_other_button_frames` | `(false, true)` → `rules.lead` | RED (test removed after H.50) |
| P1 | `c53_schema_3_migration` | the migration inserts 2 | RED (test removed after H.50) |
| P2 | `c53_schema_3_migration` | the "unknown at schema 2" refusal never taken | run 1 PANIC (`unwrap_err` on `Ok`); test changed to compare `.err()`; run 2 RED (test removed after H.50) |
| P3 | `c30_schema_and_migration` | the step `from: 1` | RED (test removed after H.50) |
| P4 | `c30_bundled_values` | bundled `min_gap_other_button_frames = 2` | RED (test removed after H.50) |
| P5 | `c30_validation_rules` | Go range up to `MAX_FRAMES + 1` | PANIC in the file's `invalid_field` helper (`panic!("expected Invalid, got Ok…")`, the pattern every C.30 rule uses); accepted with `--accept-panic` (run 2) (test removed after H.50) |
| P6 | `c53_schema_3_migration` | Go range from 1 | RED (test removed after H.50) |
| S1 | `c53_done_carries_its_elapsed_time` | elapsed halved | RED |
| S2 | `c53_done_carries_its_elapsed_time` | elapsed for every end | RED (the STOP end) |
| S3 | `c46_streams_a_long_piece_in_order` | `Done` carries `None` | RED |
| S4 | `c53_schema_2_user_copy_loads` | `MIGRATIONS` empty | RED (test removed after H.50) |
| G41 | `g41_copy_not_editable_here` | run 1: `MIGRATIONS` empty → PANIC (the test's `view_of` unwraps the parse); run 3: `with_timing` refuses a text without a `min_gap_other_button_frames =` line (a sixth Settings line) | RED (run 3) (test removed after H.50) |
| L1 | `g58_verdict_boundaries` | `d <= ON_TIME_US` → `<` | RED |
| L2 | `g58_detail` | "1 notes" | RED |
| L3 | `g58_tick_pauses_while_hovered` | hovered time counts | RED |
| L4 | `g58_acts_on_its_seq` | `seq >=` | RED |
| L5 | `g58_lines` | `cause=` for `by=` | RED |
| L6 | `g58_notes_played` | no dedup | RED |
| L7 | `g58_copy` | "on time (error)" | RED |
| L8 | `g58_model_is_pure` | `use egui as _;` in `endcard.rs` | RED |
| A1 | `g59_done_shows_the_card` | actual without the START lead | RED |
| A2 | `g59_done_shows_the_card` | notes = events | RED |
| A3 | `g59_close` | Close logs `esc` | RED |
| A4 | `g59_timeout` | the wake always 6 s | RED |
| A5 | `g59_timeout` | the timeout logs `close` | RED |
| A6 | `g59_hover_pauses_the_timer` | hover never reported | run 1 PANIC (`unwrap` on the card gone); test asserts `is_some` first; run 2 RED |
| A7 | `g59_play_again_plays_the_same_play` | Play again always from start | RED |
| A8 | `g59_play_again_through_the_confirm` | Play again with `trigger=button` | RED |
| A9 | `g59_play_again_gated_keeps_the_card` | a refused Play again drops the card | RED |
| A10 | `g59_esc_closes_and_stops` | Esc logs `close` | RED |
| A11 | `g59_play_closes_it` | `play_at` leaves the card | RED |
| A12 | `g59_countdown_start_closes_it` | `begin_play` leaves the card | RED |
| A13 | `g59_song_and_banner_close_it` | a new song leaves it | RED |
| A14 | `g59_song_and_banner_close_it` | a banner leaves it | RED |
| A15 | `g59_other_ends_show_no_card` | any end shows the card | RED |
| A16 | `g59_endcard_lives_in_logic` | `endcard_drain` not called | RED |
| A17 | `g59_play_again_plays_the_same_play` | `PlayTrigger::Again` → "button" | RED |
| U1 | `g59_layout_and_looks` | the button group 4 pt off centre | RED |
| U2 | `g59_layout_and_looks` | the gap 12 pt | RED |
| U3 | `g59_layout_and_looks` | the centre at 50 % | RED |
| U4 | `g59_layout_and_looks` | Close filled | RED |
| U5 | `g59_title_colours` | the song name in ink | RED |
| U6 | `g59_actions_and_hover` | Play again reports seq + 1 | RED |
| U7 | `g59_actions_and_hover` | hover on the card only, not the ring | RED |
| U8 | `g59_narrow_note_view` | no ring margin in the clamp | RED |
| D1 | `g3_end_card_tokens` | `SONG_NAME` = ink | RED |
| CF | `g48_dont_ask_again_and_reset` (changed: closes the card first) | Close leaves the card | RED |

- Review 1 red proofs (spec67r1, run 4: 7 of 7 as expected, `.rs` checksums matched):

| Proof | Test | Mutation | Result |
|---|---|---|---|
| R1 | `g59_play_again_refused_too_short_keeps_the_card` | no slice pre-check for Again and `by=again` on `request_play`'s true alone (both M1 fixes undone; either one alone keeps it green) | RED |
| R2 | `c53_reset_ignores_go` | Reset also enabled when only Go differs | RED (test removed after H.50) |
| R3 | `g58_shows_card_only_for_its_run` | the end id not compared | RED |
| R4 | `c53_schema_3_migration` | bundled Go = 2 (the migration still inserts 1) | RED (test removed after H.50) |
| R5 | `g59_play_again_gated_keeps_the_card` | no `endcard again` line in the dispatch | RED |
| R6 | `g58_hover_wake_is_short` | the full time left while hovered | RED |
| R7 | `g59_hover_pauses_the_timer` | `endcard_drain` asks the time left, not `wake_us()` | RED |

```bash
# spec67r1 (run 4, review 1)
A=app/gui/src/app.rs
E=app/gui/src/endcard.rs
M=app/gui/src/ui/settings_modal.rs
B=app/profiles/oot-switch2-1.1.1.toml
proof --id R1 -p ocb-app --test-target endcard_app --test g59_play_again_refused_too_short_keeps_the_card --exact --file $A --old 'if matches!(trigger, PlayTrigger::Resume | PlayTrigger::Again) {' --new 'if trigger == PlayTrigger::Resume {' --file $A --old 'if self.request_play(from, PlayTrigger::Again) && self.play_started() {' --new 'if self.request_play(from, PlayTrigger::Again) {'
proof --id R2 -p ocb-app --test-target settings_modal_ui --test c53_reset_ignores_go --exact --file $M --old 'self.editable() && self.user_copy && differs && self.resettable' --new 'self.editable() && self.user_copy && (differs || self.timing != self.bundled) && self.resettable'
proof --id R3 -p ocb-app --lib --test g58_shows_card_only_for_its_run --file $E --old 'done && end_id == run_id && idle_id == Some(run_id)' --new 'done && idle_id == Some(run_id)'
proof --id R4 -p ocb-core --test-target profile --test c53_schema_3_migration --exact --file $B --old 'min_gap_other_button_frames = 1' --new 'min_gap_other_button_frames = 2'
proof --id R5 -p ocb-app --test-target endcard_app --test g59_play_again_gated_keeps_the_card --exact --file $A --old $'                            self.log.log("endcard", endcard::again_line(seq, f));\n' --new ''
proof --id R6 -p ocb-app --lib --test g58_hover_wake_is_short --file $E --old 'self.left_us.min(HOVER_WAKE_US)' --new 'self.left_us'
proof --id R7 -p ocb-app --test-target endcard_app --test g59_hover_pauses_the_timer --exact --file $A --old 'let left = Duration::from_micros(card.wake_us());' --new 'let left = Duration::from_micros(card.left_us);'
```

- H.50 revert red proofs (spec67h50, run 5: 2 of 2 as expected, `.rs` checksums matched). The regenerated `reference-1min.timeline.csv` (`OCB_WRITE_FIXTURES=1`, 307 lines instead of 326: no released frame between different buttons any more) is not a proof; it is declared, and H1/H2 show the rewritten test still catches a timing or score change:

| Proof | Test | Mutation | Result |
|---|---|---|---|
| H1 | `c53_reference_1min_golden` (rewritten after H.50) | `(false, true) => rules.lead + 1` in `need` | RED (the golden differs) |
| H2 | `c53_reference_1min_golden` | one more note (`F6/2`) in the fixture | RED (99 notes) |

```bash
# spec67h50 (run 5, H.50 revert)
T=app/core/src/pipeline/timing.rs
R=app/core/tests/fixtures/scores/reference-1min.txt
proof --id H1 -p ocb-core --test-target pipeline_compile --test c53_reference_1min_golden --exact --file $T --old '(false, true) => rules.lead,' --new '(false, true) => rules.lead + 1,'
proof --id H2 -p ocb-core --test-target pipeline_compile --test c53_reference_1min_golden --exact --file $R --old 'B5/8 G5/8 E5/8 G5/8 C#5/8 E5/8 A5/8 C#6/8 D6/2 r/2' --new 'B5/8 G5/8 E5/8 G5/8 C#5/8 E5/8 A5/8 C#6/8 D6/2 F6/2 r/2'
```

- Declared (E5-A3):
  - T6 `c53_go_zero_is_the_old_timeline` cannot go red through the Go = 0 rule: `reference.txt` has no transition between different buttons tighter than 3 frames, so any change that only touches tight different-button swaps leaves its timeline as is (that is also why the golden does not change). Alternative: T6c (the probe pins the Go = 0 swaps: `gap_other.max(1)` turns it red) and T6b (the same test goes red at Go = 1).
  - A stale `PlayEnd` id: replaced in review 1 (L3) by the pure `endcard::shows_card` and its G.58 test (R3); the rig still cannot deliver a foreign `Done`, so the app path is the call to it (A15 still covers `reason == Done`).
  - Review 1 L7 (Esc with the native file picker open): the picker cannot be opened in the kittest rig; the condition is now the Play dispatch's (`any_dialog_open() || dialog.is_open()`), the app-dialog half covered as before.
  - Review 1 L6 for the Stop and Dialog refusal paths: a Play again click in a STOP frame or under a modal cannot be produced in the rig (the modal takes the click); the line is logged once in the dispatch before every path, R5 proves it is there.
  - Review 2 (re-review) L2: R1 removes both M1 halves together; the `play_started()` guard alone matters only with the confirm skipped, `countdown_s = 0` and a Play not queued (QueueFull or a worker gone that `play_refusal` did not catch), which the rig cannot produce deterministically. Alternative: the guard is the only close path in `endcard_again` (review reading), and the pre-check half is proven by R1.
  - "No sound" (`g59_done_shows_the_card` asserts `FakeControl::plays()` unchanged): the card has no code path to the audio thread, so no honest mutation adds one. The assertion guards a future regression.
  - A hidden window (no `ui()` pass) still timing out: kittest always runs `ui()`. Alternative: A16 / the G.59 source check (`endcard_drain` only in `logic`'s first pass; no tick or expiry in `ui()`).
  - The schema-literal updates (`core/tests/profile.rs` schema 3 asserts, `pipeline_songs.rs`, `services/tests/profiles.rs`, `gui/tests/profile_app.rs`): they went red on their own when `SCHEMA` became 3 and were updated to the new literal; no separate proof.
- `cargo test -p ocb-services --test …` does not build alone (6.6 note): the services rows run without `-p`.
- Gates at the end: `cargo fmt --all --check` clean; `cargo clippy --locked --workspace --all-targets -- -D warnings` clean; `cargo test --locked --workspace` 112 test binaries, 1016 tests, all pass.
- The proof specs as run (bash, `tools/red-proof.sh --spec`):

```bash
# spec67 (run 1)
T=app/core/src/pipeline/timing.rs
P=app/core/src/profile.rs
B=app/profiles/oot-switch2-1.1.1.toml
W=app/services/src/worker.rs
E=app/gui/src/endcard.rs
A=app/gui/src/app.rs
U=app/gui/src/ui/end_card.rs
H=app/gui/src/ui/theme.rs
X=app/gui/src/ui/widgets.rs
Y=app/gui/src/play.rs
MIGR_OLD=$'pub const MIGRATIONS: &[Migration] = &[Migration {\n    from: 2,\n    apply: migrate_2_to_3,\n}];'
MIGR_NEW='pub const MIGRATIONS: &[Migration] = &[];'
proof --id T1 -p ocb-core --test-target pipeline_compile --test c35_timing_rules --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T2 -p ocb-core --test-target pipeline_compile --test c35_properties --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T3 -p ocb-core --test-target pipeline_compile --test c53_gap_other_button_frames --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T4 -p ocb-core --test-target pipeline_compile --test c53_dw1_probe --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T5 -p ocb-core --test-target pipeline_compile --test c53_reference_1min_golden --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T6 -p ocb-core --test-target pipeline_compile --test c53_go_zero_is_the_old_timeline --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => rules.gap_other.max(1),'
proof --id T7 -p ocb-core --test-target pipeline_compile --test c53_bundled_examples_keep_their_notes --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T8 -p ocb-core --test-target pipeline_compile --test c53_gap_other_button_frames --exact --file $T --old '(false, true) => rules.gap_other.max(rules.lead),' --new '(false, true) => rules.lead,'
proof --id P1 -p ocb-core --test-target profile --test c53_schema_3_migration --exact --file $P --old 'toml::Value::Integer(1));' --new 'toml::Value::Integer(2));'
proof --id P2 -p ocb-core --test-target profile --test c53_schema_3_migration --exact --file $P --old '    if let Some(v) = timing.get(KEY) {' --new '    if let Some(v) = timing.get(KEY).filter(|_| false) {'
proof --id P3 -p ocb-core --test-target profile --test c30_schema_and_migration --exact --file $P --old $'    from: 2,\n    apply: migrate_2_to_3,' --new $'    from: 1,\n    apply: migrate_2_to_3,'
proof --id P4 -p ocb-core --test-target profile --test c30_bundled_values --exact --file $B --old 'min_gap_other_button_frames = 1' --new 'min_gap_other_button_frames = 2'
proof --id P5 -p ocb-core --test-target profile --test c30_validation_rules --exact --file $P --old $'            t.min_gap_other_button_frames,\n            0,\n            MAX_FRAMES,' --new $'            t.min_gap_other_button_frames,\n            0,\n            MAX_FRAMES + 1,'
proof --id P6 -p ocb-core --test-target profile --test c53_schema_3_migration --exact --file $P --old $'            t.min_gap_other_button_frames,\n            0,' --new $'            t.min_gap_other_button_frames,\n            1,'
proof --id S1 --test-target play --test c53_done_carries_its_elapsed_time --exact --file $W --old 'Some(self.clock.now_us().saturating_sub(t))' --new 'Some(self.clock.now_us().saturating_sub(t) / 2)'
proof --id S2 --test-target play --test c53_done_carries_its_elapsed_time --exact --file $W --old '(PlayEndReason::Done, Some(t)) =>' --new '(_, Some(t)) =>'
proof --id S3 --test-target play --test c46_streams_a_long_piece_in_order --exact --file $W --old '(PlayEndReason::Done, Some(t)) => Some(self.clock.now_us().saturating_sub(t)),' --new '(PlayEndReason::Done, Some(_t)) => None,'
proof --id S4 --test-target profiles --test c53_schema_2_user_copy_loads --exact --file $P --old "$MIGR_OLD" --new "$MIGR_NEW"
proof --id G41 -p ocb-app --test-target settings_modal_ui --test g41_copy_not_editable_here --exact --file $P --old "$MIGR_OLD" --new "$MIGR_NEW"
proof --id L1 -p ocb-app --lib --test g58_verdict_boundaries --file $E --old 'if d <= ON_TIME_US {' --new 'if d < ON_TIME_US {'
proof --id L2 -p ocb-app --lib --test g58_detail --file $E --old '"1 note".to_owned()' --new '"1 notes".to_owned()'
proof --id L3 -p ocb-app --lib --test g58_tick_pauses_while_hovered --file $E --old $'        if !hovered {\n            self.left_us' --new $'        if true {\n            self.left_us'
proof --id L4 -p ocb-app --lib --test g58_acts_on_its_seq --file $E --old 'self.seq == seq' --new 'self.seq >= seq'
proof --id L5 -p ocb-app --lib --test g58_lines --file $E --old '"closed seq={seq} by={}"' --new '"closed seq={seq} cause={}"'
proof --id L6 -p ocb-app --lib --test g58_notes_played --file $E --old $'    seen.dedup();\n' --new ''
proof --id L7 -p ocb-app --lib --test g58_copy --file $E --old 'pub const ON_TIME: &str = "on time";' --new 'pub const ON_TIME: &str = "on time (error)";'
proof --id L8 -p ocb-app --lib --test g58_model_is_pure --file $E --old 'use crate::play::PlayFrom;' --new $'use crate::play::PlayFrom;\nuse egui as _;'
proof --id A1 -p ocb-app --test-target endcard_app --test g59_done_shows_the_card --exact --file $A --old 'let actual = elapsed_us.map(|e| e.saturating_sub(u64::from(run.lead_us)));' --new 'let actual = elapsed_us;'
proof --id A2 -p ocb-app --test-target endcard_app --test g59_done_shows_the_card --exact --file $A --old 'let notes = endcard::notes_played(&run.events);' --new 'let notes = run.events.len();'
proof --id A3 -p ocb-app --test-target endcard_app --test g59_close --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Close);' --new 'self.close_end_card(endcard::CloseBy::Esc);'
proof --id A4 -p ocb-app --test-target endcard_app --test g59_timeout --exact --file $A --old 'self.endcard_wake = Some(left);' --new 'self.endcard_wake = Some(Duration::from_secs(6));'
proof --id A5 -p ocb-app --test-target endcard_app --test g59_timeout --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Timeout);' --new 'self.close_end_card(endcard::CloseBy::Close);'
proof --id A6 -p ocb-app --test-target endcard_app --test g59_hover_pauses_the_timer --exact --file $A --old 'self.endcard_hovered = out.note_view.endcard_hovered;' --new 'self.endcard_hovered = false;'
proof --id A7 -p ocb-app --test-target endcard_app --test g59_play_again_plays_the_same_play --exact --file $A --old 'let from = card.again;' --new 'let from = PlayFrom::Start;'
proof --id A8 -p ocb-app --test-target endcard_app --test g59_play_again_through_the_confirm --exact --file $A --old 'if self.request_play(from, PlayTrigger::Again) {' --new 'if self.request_play(from, PlayTrigger::Button) {'
proof --id A9 -p ocb-app --test-target endcard_app --test g59_play_again_gated_keeps_the_card --exact --file $A --old $'        } else {\n            self.end_card = Some(card);\n        }' --new '        }'
proof --id A10 -p ocb-app --test-target endcard_app --test g59_esc_closes_and_stops --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Esc);' --new 'self.close_end_card(endcard::CloseBy::Close);'
proof --id A11 -p ocb-app --test-target endcard_app --test g59_play_closes_it --exact --file $A --old $'            self.close_banner(CloseBy::Play);\n            self.close_end_card(endcard::CloseBy::Play);' --new '            self.close_banner(CloseBy::Play);'
proof --id A12 -p ocb-app --test-target endcard_app --test g59_countdown_start_closes_it --exact --file $A --old $'        // the end card (Story 6.7).\n        self.close_banner(CloseBy::Play);\n        self.close_end_card(endcard::CloseBy::Play);' --new $'        // the end card (Story 6.7).\n        self.close_banner(CloseBy::Play);'
proof --id A13 -p ocb-app --test-target endcard_app --test g59_song_and_banner_close_it --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Song);' --new ''
proof --id A14 -p ocb-app --test-target endcard_app --test g59_song_and_banner_close_it --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Banner);' --new ''
proof --id A15 -p ocb-app --test-target endcard_app --test g59_other_ends_show_no_card --exact --file $A --old $'            && end.reason == ocb_services::stream::PlayEndReason::Done\n' --new ''
proof --id A16 -p ocb-app --test-target endcard_app --test g59_endcard_lives_in_logic --exact --file $A --old '            self.endcard_drain(ctx);' --new ''
proof --id A17 -p ocb-app --test-target endcard_app --test g59_play_again_plays_the_same_play --exact --file $Y --old 'Self::Again => "again",' --new 'Self::Again => "button",'
proof --id U1 -p ocb-app --test-target endcard_ui --test g59_layout_and_looks --exact --file $U --old 'let mut x = (rect.center().x - (again.x + ec::BUTTON_GAP + close.x) / 2.0).round();' --new 'let mut x = (rect.center().x - (again.x + ec::BUTTON_GAP + close.x) / 2.0 + 4.0).round();'
proof --id U2 -p ocb-app --test-target endcard_ui --test g59_layout_and_looks --exact --file $U --old 'x = arect.right() + ec::BUTTON_GAP;' --new 'x = arect.right() + ec::BUTTON_GAP + 2.0;'
proof --id U3 -p ocb-app --test-target endcard_ui --test g59_layout_and_looks --exact --file $U --old 'let cy = note_card.top() + note_card.height() * ec::TOP_FRACTION;' --new 'let cy = note_card.top() + note_card.height() * 0.5;'
proof --id U4 -p ocb-app --test-target endcard_ui --test g59_layout_and_looks --exact --file $X --old $'            fill: None,\n            foreground: pb::FILL,' --new $'            fill: Some(pb::FILL),\n            foreground: pb::FILL,'
proof --id U5 -p ocb-app --test-target endcard_ui --test g59_title_colours --exact --file $U --old '(song, ec::SONG_NAME),' --new '(song, ec::FOREGROUND),'
proof --id U6 -p ocb-app --test-target endcard_ui --test g59_actions_and_hover --exact --file $U --old 'out.again = Some(view.seq);' --new 'out.again = Some(view.seq + 1);'
proof --id U7 -p ocb-app --test-target endcard_ui --test g59_actions_and_hover --exact --file $U --old 'out.hovered = ui.rect_contains_pointer(ring);' --new 'out.hovered = ui.rect_contains_pointer(rect);'
proof --id U8 -p ocb-app --test-target endcard_ui --test g59_narrow_note_view --exact --file $U --old 'ec::WIDTH.min(note_card.width() - 2.0 * ec::RING).max(1.0)' --new 'ec::WIDTH.min(note_card.width()).max(1.0)'
proof --id D1 -p ocb-app --test-target design_tokens --test g3_end_card_tokens --exact --file $H --old 'pub const SONG_NAME: egui::Color32 = super::super::AMBER_INK;' --new 'pub const SONG_NAME: egui::Color32 = super::super::INK;'
proof --id CF -p ocb-app --test-target confirm_app --test g48_dont_ask_again_and_reset --exact --file $A --old 'self.close_end_card(endcard::CloseBy::Close);' --new ''
# spec67b (run 2)
T=app/core/src/pipeline/timing.rs
P=app/core/src/profile.rs
A=app/gui/src/app.rs
proof --id T2 --accept-panic -p ocb-core --test-target pipeline_compile --test c35_properties --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => 0,'
proof --id T6 -p ocb-core --test-target pipeline_compile --test c53_go_zero_is_the_old_timeline --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => rules.gap_other + 3,'
proof --id T6b -p ocb-core --test-target pipeline_compile --test c53_go_zero_is_the_old_timeline --exact --file $T --old '(false, true) => rules.gap_other.max(rules.lead),' --new '(false, true) => rules.gap_other + rules.lead,'
proof --id P2 -p ocb-core --test-target profile --test c53_schema_3_migration --exact --file $P --old '    if let Some(v) = timing.get(KEY) {' --new '    if let Some(v) = timing.get(KEY).filter(|_| false) {'
proof --id P5 --accept-panic -p ocb-core --test-target profile --test c30_validation_rules --exact --file $P --old $'            t.min_gap_other_button_frames,\n            0,\n            MAX_FRAMES,' --new $'            t.min_gap_other_button_frames,\n            0,\n            MAX_FRAMES + 1,'
proof --id G41 -p ocb-app --test-target settings_modal_ui --test g41_copy_not_editable_here --exact --file $P --old $'    check_timing(&new, &[(field, value)])?;\n    Ok(new)' --new $'    check_timing(&new, &[(field, value)])?;\n    if !new.contains("min_gap_other_button_frames") {\n        return Err(ProfileError::invalid("timing", "", "six lines"));\n    }\n    Ok(new)'
proof --id A6 -p ocb-app --test-target endcard_app --test g59_hover_pauses_the_timer --exact --file $A --old 'self.endcard_hovered = out.note_view.endcard_hovered;' --new 'self.endcard_hovered = false;'
# spec67c (run 3)
T=app/core/src/pipeline/timing.rs
P=app/core/src/profile.rs
proof --id T6c -p ocb-core --test-target pipeline_compile --test c53_dw1_probe --exact --file $T --old '(false, false) => rules.gap_other,' --new '(false, false) => rules.gap_other.max(1),'
proof --id G41 -p ocb-app --test-target settings_modal_ui --test g41_copy_not_editable_here --exact --file $P --old $'    check_timing(&new, &[(field, value)])?;\n    Ok(new)' --new $'    check_timing(&new, &[(field, value)])?;\n    if !new.contains("min_gap_other_button_frames =") {\n        return Err(ProfileError::invalid("timing", "", "six lines"));\n    }\n    Ok(new)'
```

### Completion Notes List

- (Reverted after H.50, see the H.50 triage.) Core (AC 4, 7): `Rules.gap_other` from `timing.min_gap_other_button_frames`; `need` = G (same), max(G, L) (same + modifier), max(Go, L) (other + modifier), Go (other). The timing-aware fingering uses the same `need`. With Go = 0 `reference.timeline.csv` is unchanged byte for byte, and with Go = 1 too (no direct swap in it).
- (Reverted after H.50, see the H.50 triage.) Profile (AC 5): `SCHEMA = 3`, the first migration step 2 → 3 (inserts 1, refuses a schema-2 `[timing]` that already has the key, refuses a schema-2 file without `[timing]`), range 0..=600, no AD-15 floor, not a Settings field; `Profile::min_gap_other_button_us()`. The bundled profile `schema = 3`, the key after `min_gap_same_button_frames` with a MARGIN comment. A schema-2 user copy loads (`profile loaded … schema=3 source=user`), stays editable and resettable in Settings; Reset leaves Go as it is. The owner's file under `~/Library/Application Support/Bonooru/profiles/` was not touched.
- Fixtures (AC 6): `dw1-probe.txt` and `reference-1min.txt` with the exact D9/D10 texts; `reference-1min.timeline.csv` generated with `OCB_WRITE_FIXTURES=1`. Probe: 17 notes, shift 0, no song, nothing too short. 1-minute piece: 99 notes, all 19 pitches, shift 0, no song, nothing too short at Go 0 and 1, the last three bars unchanged. The four bundled examples keep 37/30/32/42 notes and their onsets. (Reverted after H.50: the DW-1 fix was removed, see #80.)
- Worker (AC 2): `PlayEnd.elapsed_us`, `Some(now − play_started_us)` only for `Done` (read before the start time is cleared), `None` elsewhere.
- End card (AC 1–3): `endcard.rs` (pure model, G.58), `ui/end_card.rs` (view), `components::end_card` tokens, `TextButtonLook::parchment_outline`, `NoteViewView.end_card` / `NoteViewOutput.endcard_*`, the `App` state and lines, `PlayTrigger::Again`, `PlayRun.lead_us`, the timer in `App::logic` (`endcard_drain`, first pass, after `countdown_drain`). G.59 in `endcard_app.rs` (13 app cases) and `endcard_ui.rs` (4 view cases), `g3_end_card_tokens`.
- Docs (AC 8): `docs/score-format-and-mapping.md`, `docs/ocarina-input-mechanics.md` (U3, UNVERIFIED until H.50), `docs/test-plan.md` (C.30, C.35 updated; C.53, G.58, G.59, H.50 new; A.1 points to H.50), `EXPERIENCE.md`, `app/README.md`. `DESIGN.md` unchanged (no new token: `components.end-card` already lists every value used). (Reverted after H.50: the DW-1 fix was removed, see #80.)
- Not done here (by instruction): H.50 / A.1, the manual run on the Switch. Since recorded: H.50 macOS PARTIAL 2026-12-17 (end card PASS, DW-1 not fixed); A.1 NOT RUN, blocked by #80.

#### Decisions taken during dev

- (Reverted after H.50, see the H.50 triage.) C.53 pins the probe's Go = 0 swaps including one D9 does not name: part 3's control G5 → A5 compiles to A + stick↓ → Y + stick↓ (the stick stays, so no modifier change) at 14 016 667 µs, also a direct swap. All nine are pinned, and at Go = 1 each has one released frame.
- (Reverted after H.50, see the H.50 triage.) The C.35 proptest draws Go in 0..=7 (not only the bundled 1); the "never pressed in the release frame" property is checked when Go ≥ 1 (Go = 0 allows it by definition).
- "1 note" in the singular (the mock only shows the plural).
- The verdict's tenths: `round_half_up(|Δ| / 100 ms)`; above 150 ms that is already at least 2, so the explicit `max(2)` was dropped (same result, G.58 pins 150 001 µs → 0.2).
- The end-card buttons reuse the parchment button pair of the empty state (`parchment_ink`, and a new `parchment_outline` with the same metrics): 16 pt horizontal padding, not the mock's 18 (one button family in the app).
- The card's AccessKit node is a `Role::Group` labelled with the title, covering the card and its ring; it takes clicks on the card (so a click on the card does not reach the roll under it) and steals no focus; Tab reaches Play again and Close.
- The card is drawn inside `note_view::show` after the banner (so over it), not as a separate layer.
- Hover is a flag `ui()` writes and `logic` takes (`mem::take`) each pass: a pass with no `ui()` (hidden window) counts as not hovered.
- The repaint for the expiry is asked in `logic` (`request_repaint_after(left)`) and asked again in `ui()` from the stored wake, as the countdown does (egui keeps the earliest request of a pass).
- Esc closes the card only when no dialog is open (an Esc that belongs to a dialog closes the dialog; the card stays under it, D6). Its STOP is sent as before in both cases.
- A Play again that the confirm then cancels: the card stays closed (`by=again` was logged when `request_play` accepted and opened the confirm).
- The countdown's start closes the card `by=play` (D6 "the countdown never shows with a card"); `play_at` (no countdown) also closes it `by=play`.
- The elapsed time uses the worker clock's `now_us()` when `end_play` runs for the `PLAYBACK_DONE`, not the STATUS `now_us`.
- `confirm_app.rs` `g48_dont_ask_again_and_reset` (Story 6.3) now closes the card the finished play leaves before it opens Settings: the card stays under a dialog (D6), and its Close shares the Settings modal's "Close" label, so the test's by-label query found two nodes.

#### Review 1 (2026-12-14)

- M1: a Play again that `begin_play` refuses after `request_play` accepted it (the slice too short with the confirm skipped; with `countdown_s = 0` a send that is not queued) closed the card with nothing started. Now `request_play` pre-checks the slice for `Again` as for `Resume` (`refused reason=too_short … trigger=again`), and `endcard_again` closes `by=again` only when a confirm, a countdown or a play is under way (`play_started`); otherwise the card stays. G.59 `g59_play_again_refused_too_short_keeps_the_card` (R1).
- (Reverted after H.50, see the H.50 triage.) M2: Reset to defaults compared the whole `Timing`, which now holds Go, so a copy differing only in Go kept Reset enabled forever. `reset_enabled` compares only the five `TimingField::ALL` values. `c53_reset_ignores_go` (R2).
- L3: the show condition is `endcard::shows_card(done, end_id, run_id, idle_id)`, tested in G.58 with a stale end id and a settled id of another run (R3).
- (Reverted after H.50, see the H.50 triage.) L4: comments in `migrate_2_to_3` and in the bundled profile: the migration's inserted value must follow the bundled Go. `schema_2()` now drops the Go line whatever its value and C.53 compares the migrated profile with the bundled one unchanged, so a disagreement fails (R4).
- L6: `endcard again seq=… from=…` is logged in the dispatch before the Stop, Dialog and play paths (R5).
- L7: Esc closes the card only when neither an app dialog nor the native file picker is open (the Play dispatch's condition). Declared (see Debug Log).
- L10: while hovered `logic` asks the next pass `HOVER_WAKE_US` (250 ms) ahead at most (`EndCard::wake_us`), so a window hidden with the pointer last over the card bills at most 250 ms as hovered (R6, R7).
- (Reverted after H.50, see the H.50 triage.) L14: the probe's comments say part 2 from 0:05 and part 3 from 0:11 (fixture and D9); `docs/score-format-and-mapping.md` states the shortest onset spacing between different note buttons is now P + Go frames.
- `endcard_again` also checks the seq itself (`acts_on`), beside the caller's filter.
- Gates: fmt clean, clippy clean, `cargo test --locked --workspace` 112 binaries, 1020 tests, all pass.

#### H.50 triage (2026-12-17)

- H.50 (recorded in `docs/test-plan.md` by `9b906f7`): the end card PASS; DW-1 NOT fixed. The pre-fix build played all 17 notes of the probe, so the probe does not reproduce DW-1 and the direct-swap hypothesis is not confirmed; with Go = 1 notes still drop, and which one depends on where the play starts (owner hypothesis: a phase effect between the play's start and the game's frames). A.1 not run.
- Owner decision: remove the DW-1 fix from this story; DW-1 goes to a GitHub issue (#80 (https://github.com/basteez/bonooru/issues/80)).
- Removed: `timing.min_gap_other_button_frames` (Go), `Rules.gap_other` and the `need` change (back to the Story 6.6 rule), profile schema 3 and the 2 → 3 migration (`SCHEMA = 2`, `MIGRATIONS = &[]`, the field, `min_gap_other_button_us`, the bundled key and comments), review 1 M2's Reset comparison and its test (correct again without Go), the schema-2 check added to `g41_copy_not_editable_here`, `dw1-probe.txt` and every Go test (C.53 frame tests, probe, Go = 0 golden, bundled-examples counts, the proptest's Go additions, the migration tests, the schema literal updates, `c53_schema_2_user_copy_loads`), and the docs (timing rules, key, schema 3, the P + Go line, the U3 note, README's schema sentence; test-plan C.30 and C.35 back to their 6.6 text, C.53 reduced). `git diff main -- app/core/src/pipeline app/core/src/profile.rs app/profiles` is empty.
- Kept: the end card (model, view, wiring, G.58, G.59, tokens), `PlayEnd.elapsed_us` and its tests, `reference-1min.txt` with `c53_reference_1min_golden` (its timeline regenerated at the 6.6 rules; 99 notes, 19 pitches, shift 0, no song, nothing too short still hold), the `g48` change (the end card's "Close" label clash).
- Gates: fmt clean, clippy clean, `cargo test --locked --workspace` 112 binaries, 1013 tests, all pass.

#### AC changed / reinterpreted

- AC 1 / D4: the buttons use the app's parchment button metrics (16 pt padding) instead of the mock's 18 pt.
- AC 3 / D6: Esc closes the card only when no dialog is open; with a dialog open, Esc belongs to the dialog and the card stays (its STOP is still sent).
- AC 3: "any Play start" includes the countdown's start (`begin_play`): the card closes `by=play` before `countdown start`.
- AC 6: ~~the probe's pinned Go = 0 swaps include the part-3 control transition~~ (the probe is removed after H.50).
- AC 4, 5, 7 (H.50): removed, the DW-1 fix reverted (DW-1 issue #80 (https://github.com/basteez/bonooru/issues/80)).
- AC 5 (H.50): no schema change; the profile stays schema 2 with no migration step.
- AC 6 (H.50): only the 1-minute reference piece and its golden remain.
- AC 10 (H.50): A.1 deferred, not run, blocked by DW-1.
- AC 9: T6 declared (see Debug Log); "no sound" and the hidden window are declared with their alternatives; the stale id is tested on `shows_card` since review 1.
- AC 3 (review 1 M1): "a refused Play again leaves the card up" now also covers a refusal inside `begin_play` or a send that is not queued: `by=again` is logged only when a confirm, a countdown or a play started.

### File List

- `app/core/tests/fixtures/scores/reference-1min.txt` (new), `app/core/tests/fixtures/scores/reference-1min.timeline.csv` (new), `app/core/tests/pipeline_compile.rs` (`c53_reference_1min_golden`)
- `app/services/src/stream.rs`, `app/services/src/worker.rs`, `app/services/tests/play.rs`
- `app/gui/src/endcard.rs` (new), `app/gui/src/ui/end_card.rs` (new), `app/gui/src/lib.rs`, `app/gui/src/app.rs`, `app/gui/src/play.rs`, `app/gui/src/live.rs`, `app/gui/src/ui/mod.rs`, `app/gui/src/ui/note_view.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`
- `app/gui/tests/endcard_app.rs` (new), `app/gui/tests/endcard_ui.rs` (new), `app/gui/tests/design_tokens.rs`, `app/gui/tests/banner_ui.rs`, `app/gui/tests/confirm_app.rs`
- `app/README.md`, `docs/test-plan.md`
- `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`
- `_bmad-output/implementation-artifacts/6-7-end-of-song-card-and-reference-piece.md`, `_bmad-output/implementation-artifacts/sprint-status.yaml`, `_bmad-output/implementation-artifacts/deferred-work.md` (coordinator)
- Changed during the story and reverted after H.50 (no diff against `main`): `app/core/src/pipeline/timing.rs`, `app/core/src/profile.rs`, `app/profiles/oot-switch2-1.1.1.toml`, `app/core/tests/profile.rs`, `app/core/tests/pipeline_songs.rs`, `app/services/tests/profiles.rs`, `app/gui/src/ui/settings_modal.rs`, `app/gui/tests/settings_modal_ui.rs`, `app/gui/tests/profile_app.rs`, `docs/score-format-and-mapping.md`, `docs/ocarina-input-mechanics.md`; `app/core/tests/fixtures/scores/dw1-probe.txt` and `app/core/tests/pipeline_compile.proptest-regressions` deleted.

## Change Log

- 2026-12-14: Story 6.7 created (ready-for-dev), DW-1 taken in (AC 4–6).
- 2026-12-14: Dev: DW-1 release gap (Go), profile schema 3 with the 2 → 3 migration, the probe and 1-minute fixtures, `PlayEnd.elapsed_us`, the end-of-song card (model, view, app wiring), C.53/G.58/G.59, docs, red proofs; status review (H.50/A.1 left to the owner).
- 2026-12-14: Review 1 fixes (M1, M2, L3, L4, L6, L7, L10, L14), red proofs R1–R7; status stays review.
- 2026-12-14: Re-review of the review-1 fixes: no must-fix; L1 (a doc line on the wrong function in `endcard.rs`) fixed by the coordinator; L2 declared (above); L3 (a Play again cancelled at the confirm closes the card) kept as D3 says. Status stays review (H.50 pending).
- 2026-12-17: H.50 triage: the DW-1 fix (Go, schema 3, the 2 → 3 migration, the probe, their tests and docs) removed by owner decision (DW-1 not fixed; issue #80 (https://github.com/basteez/bonooru/issues/80)); the 1-minute reference golden regenerated at the 6.6 rules; A.1 deferred; red proofs H1, H2; status stays review.
- 2026-12-17: H.50 triage: the DW-1 fix removed (issue #80); final review after the revert: no code must-fix, the story text marked where it described the removed fix; status done.
- 2026-12-17: CI at `4ae2903`: macOS failed `g59_countdown_start_closes_it` ("no fresh STATUS at 3177000"; the two first macOS jobs hit the 15-minute limit). Cause: the G.59 rig waited for a fresh STATUS in real time without moving the fake clock (E4-A4). The wait in `both()` now advances the fake clock by 1 ms after 5 tries, as `countdown_app.rs` does, and its panic prints the log. A rig helper, not an assertion: no red proof (declared); checked by 8 parallel runs of `endcard_app` on macOS, all green.
