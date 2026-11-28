---
baseline_commit: dcf7383
---

# Story 5.5: Fingering and timing rules compile a timeline

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want every note turned into button + modifier presses on the frame grid,
so that the app produces the exact timeline the controller will play (FR-05, FR-05a).

Source: `epics.md` › Epic 5 › Story 5.5; AD-9, AD-10, AD-15; `docs/score-format-and-mapping.md` › Steps, Fingering cost. Host tests only: no bench and nothing sent to the Switch (Epic 6 streams it; Epic 7 measures it).

## Acceptance Criteria

1. **Compile.** `ocb_core::pipeline::compile(&Fit, &Profile) -> Compiled` turns a fitted mono line (Story 5.4) into a `Timeline` plus a `CompileReport`. Dropped notes (`FitStatus::Dropped`) are not played. Pure: no I/O, threads or clocks.
2. **Fingering (Viterbi / DP).** For the played notes in order, choose one fingering per note among `profile.fingerings_for(pitch)`, minimising the total cost:
   - Each node costs `non_natural` when its fingering is not `chart`.
   - Each transition between consecutive notes costs `dpad_change` if the D-pad differs, plus `stick_change` if the stick differs, plus `stick_through_centre` if the stick goes up ↔ down, plus `same_button_retrigger` if the button is the same.
   - Ties go to the earliest fingering in profile order. Every note gets a fingering, and every played pitch is in range (5.4), so each has at least one.
3. **Frame grid.** Times are frame indices at `profile.frame_rate`. A note's onset frame is `round(start_us × fr / 1 000 000)`, and its end frame is `round(end_us × fr / 1 000 000)`. A frame's time is `round(k × 1 000 000 / fr)` µs, the convention of `firmware/tools/gen_test_timeline.py` and the Story 2.5 test timeline. Every event `t_us` = the frame time of its frame + the **lead offset** (AD-15 timeline time 0 = START; D3).
4. **Timing rules** (in frames; `P` = `min_press_frames`, `G` = `min_gap_same_button_frames`, `L` = `modifier_lead_frames`, `S` = `max_sustain_ms` in frames, floored):
   - **Onsets never move.** A note's button is pressed at its onset frame.
   - **Modifiers** (D-pad and stick) are set `L` frames before the onset whenever they differ from the previous note's. They stay set until the next change, the gap before an unchanged next note included, and return to neutral only at the end.
   - **Steal time from the previous note.**
     - Its release frame becomes `min(its end, onset − need)`. `need` is `G` if the button is the same, `L` if the modifiers change, the larger of the two if both, else 0. This is the only rule that changes a release.
     - A note that ends up shorter than `P` frames this way, or that was shorter than `P` to begin with and cannot reach `P` before the next note's `need`, is **too short**: it is not played and is counted. Its neighbours are timed as if it were absent (D4).
   - **One note button at a time (U3).** No state holds two note buttons. Steal time makes this hold with need 0 for different buttons.
   - **Sustain (U1).** A note longer than `S` frames is pressed for `S` frames, released for `G` frames, pressed again, and so on until its release. A last piece shorter than `P` is merged into the previous press when that stays within `S`, else dropped. The number of re-pressed notes is reported.
5. **Timeline.**
   - `Timeline { lead_us: u32, events: Vec<TimedState> }`. A `TimedState` is `{ t_us: u32, state: State, note: Option<NoteRef> }`, and a `NoteRef` is `{ index, pitch, fingering }`. `index` is the note's index in the fit's line, and the annotation is set on press events only. Annotations are never sent: `Timeline::wire()` gives `(t_us, State)` pairs.
   - `t_us` is strictly increasing and below 2^31. States are full canonical states (AD-10): buttons from the fingering, hat up / down / neutral, `lx`/`ly` from the profile's stick bytes, the right stick centred.
   - Consecutive equal states are merged. The last event is `NEUTRAL|END` (AD-8, AD-15), at the last release, and END appears nowhere else.
   - `lead_us` = `profile.start_lead_us()`.
   - An empty line (every note dropped or too short) gives a single `NEUTRAL|END` event at 0.
6. **Report.** `CompileReport { played, too_short: Vec<usize>, repressed: Vec<usize>, dropped: usize }` holds fit-line indexes. "N notes too short" (5.10, Play gating in Epic 6) is `too_short.len()`, and "N long notes re-pressed" is `repressed.len()`.
7. **Property tests (C.35, proptest, random fitted lines on the OoT profile):**
   - events sorted strictly by `t_us`, all `t_us` < 2^31;
   - onsets never shifted: every played note's first press is at its onset frame + the offset;
   - min press ≥ `P` frames and min gap on the same button ≥ `G` frames;
   - every modifier change is at least `L` frames before the onset it serves, and no note button is held across it;
   - END last and only last; only allow-list inputs (AD-9: buttons L R A X Y, hat up / down / neutral, left stick, right stick centred);
   - at most one note button per state;
   - no press longer than `S` frames.
8. **Golden (reference piece).** `app/core/tests/fixtures/scores/reference.txt` is a text score that plays all 19 pitches B4–F6, chromatic up and down, in quarters at 90 bpm, written at sounding pitch so the auto shift is 0. Its compile is the committed snapshot `reference.timeline.csv`, in the ocb-dev format (`# start_lead_us:` + `t_us,state` + annotations as trailing `#` comments). Every note has a fingering, and the test fails on any difference. `OCB_WRITE_FIXTURES=1` rewrites the snapshot; the Debug Log records why when it changes. The snapshot also parses with `ocb_dev::timeline::parse` (a dev-test in `ocb-dev`), so the existing streamer tool can play it later.
9. **Docs.** `docs/score-format-and-mapping.md` › Steps and Fingering cost describe the final rules (the grid formula, the lead offset, steal time, too short, sustain, merging). `docs/test-plan.md` gets C.35. `app/README.md` updates the `pipeline` entry.
10. **Green, no new flake.** fmt, clippy `-D warnings`, two workspace runs, deny and CI green on three OS. Every new test has a red proof (E4-A3).

### AC → measurement (E3-A1)

| AC | Measured by | Result |
|---|---|---|
| 2 | C.35 `c35_fingering` | hand-computed minimum on small lines (a line where the cheapest single choice is not the cheapest path) |
| 3 | C.35 `c35_grid` | frame/µs rounding at 60 Hz (16 667 rounded, k = 3 → 50 000) and the lead offset |
| 4 | C.35 `c35_timing_rules` | steal, need = G / L / max, too short, sustain split + merge, U3 |
| 5, 6 | C.35 `c35_timeline_shape`, `c35_report` | END, merges, empty line, annotations not in `wire()` |
| 7 | C.35 proptest | all invariants, 512 cases |
| 8 | C.35 `c35_reference_golden` + `ocb-dev` test | snapshot equal; parses |
| 9, 10 | review, local + CI | |

## Tasks / Subtasks

- [x] **Task 1: Red-first C.35** — `app/core/tests/pipeline_compile.rs`.
- [x] **Task 2: `pipeline/fingering.rs`** (AC 2).
- [x] **Task 3: `pipeline/timing.rs` + `pipeline/timeline.rs`** (AC 3–6).
- [x] **Task 4: Reference piece and golden** (AC 8), plus an `ocb-dev` test that parses it.
- [x] **Task 5: Docs** (AC 9).
- [x] **Task 6: Red proofs** (AC 10).
- [ ] **Task 7: Green** — local, push, CI.

## Dev Notes

### Decisions taken at story creation

- **D1 Frames are the unit.** Every rule works on integer frame indices, and µs appear only at the end. This matches the profile (`*_frames`) and the firmware tool's rounding, so `min_press_frames = 3` is exactly 3 frames, never 49 998 µs against 50 000.
- **D2 Rounding.** The onset frame is rounded to the nearest frame, half up. That is the grid snap AD-15 asks for, and it never shifts relative onsets by more than half a frame. Two notes whose onsets round to the same frame: the later one wins (the earlier is a zero-length note, counted too short).
- **D3 Lead offset.** All events are shifted by `L` frames, so the first note's modifiers can lead it. Timeline time 0 is START, and START's own `lead_us` (the profile's `start_lead_ms`) comes before that. Play from cursor (6.2) cuts the line before compiling, so the offset holds there too.
- **D4 Too short = not played.** The property tests require the minimums always to hold, and AD-15 forbids shifting onsets, so a note that cannot get `P` frames is skipped and reported. Epic 6 gates Play on `too_short.len() > 0`, and Story 5.10 shows "N notes too short". The skipped note does not count in the fingering path either: the fingering runs again on the played notes.
- **D5 Modifiers between notes.** After a note is released, its modifiers stay set until the next change. That avoids extra D-pad and stick movement (the stick glides, U4), and a modifier alone sounds nothing. The final event returns everything to neutral.
- **D6 Allow-list.** The fingering's button maps to `BTN_L/R/A/Y/X`. D-pad up/down maps to `HAT_UP` / `HAT_DOWN`. Stick up/down sets `ly` from `stick_up_ly` / `stick_down_ly` and `lx` from `stick_lx`. Otherwise everything is neutral. These are the same bits as `ocb_dev::timeline::allowed`.
- **D7 Sustain split.** `S` = `floor(max_sustain_ms × fr / 1000)` frames (6000 ms → 360 frames). Re-presses happen inside the note, the gap is `G`, and each re-press starts a new press of the same fingering, with no modifier change. Annotations mark every press of the note with the same `index`.

### Reference piece (AC 8; suggested text)

```text
# title: Reference piece (all 19 pitches)
tempo 90
B4/4 C5/4 C#5/4 D5/4 D#5/4 E5/4 F5/4 F#5/4 G5/4 G#5/4 A5/4 A#5/4 B5/4 C6/4 C#6/4 D6/4 D#6/4 E6/4 F6/4
E6/4 D#6/4 D6/4 C#6/4 C6/4 B5/4 A#5/4 A5/4 G#5/4 G5/4 F#5/4 F5/4 E5/4 D#5/4 D5/4 C#5/4 C5/4 B4/2
```

These are written at the sounding pitch: B4 = 71, the profile's low. The auto shift must come out 0 (assert it). At 90 bpm a quarter is 40 frames.

### Existing code to reuse or match

- `ocb_core::protocol::{State, NEUTRAL}` and `consts::{BTN_*, HAT_*, STATE_FLAG_END, STICK_CENTER}`.
- `ocb_core::profile::{Profile, Fingering, Button, Dpad, StickDir}`; `fingerings_for`.
- `ocb_core::pipeline::{Fit, FitNote, FitStatus}` (Story 5.4).
- `app/tools/ocb-dev/src/timeline.rs`: the CSV format, `allowed()`, `neutral_end()`, `T_US_LIMIT`. Write the snapshot in this exact format. The `ocb-dev` test proves it.
- `firmware/tools/gen_test_timeline.py`: `t_us = (frames × 1 000 000 + 30) // 60`.

### Anti-flake (E4-A4)

Pure tests; fixed proptest case count; delete regression files written by mutated builds.

### Red proofs (E4-A3; minimum)

- The cost weight of each transition term removed.
- `non_natural` ignored.
- The tie choosing the last fingering.
- Onset floor instead of round.
- The frame time floored (16 666).
- The lead offset missing (a negative first event, or the first modifier at its onset).
- No steal (two buttons held).
- `need` without `G`; `need` without `L`.
- Too short played anyway.
- No sustain split.
- The last sustain piece kept shorter than `P`.
- Equal states not merged.
- END missing, or END twice.
- Annotations leaking into `wire()`.
- An empty line not ending in `NEUTRAL|END`.
- A panic on a rare input.
- The golden test after one changed weight.

### Previous story intelligence

- 5.4: `Fit` / `FitNote` (`pitch: Option<u8>`, `index`, `start_us`, `duration_us`, `status`).
- 5.1: profile values (3 / 5 / 1 frames, 6000 ms, start lead 500 ms, the cost weights, 45 fingerings).
- 5.2: the text score parser for the reference piece.
- Epic 5 lesson: red proofs often stay green at first because two guards overlap. Mutate both, or note why one is enough.

### File structure

- New: `app/core/src/pipeline/fingering.rs`, `timing.rs`, `timeline.rs`, `app/core/tests/pipeline_compile.rs`, `app/core/tests/fixtures/scores/reference.txt`, `app/core/tests/fixtures/scores/reference.timeline.csv`, and a test in `app/tools/ocb-dev/tests/` that parses the snapshot.
- Changed: `app/core/src/pipeline/mod.rs`, docs, test plan, README, sprint-status, `5-4-…md` (status done).

### Open questions for the owner

None (D1–D7 follow AD-9/10/15 and the doc's rules; D4 follows the epic's "reported as N notes too short").

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

**Red-first run.** C.35 before the module existed: `cannot find function compile in module pipeline` and unresolved `Compiled` / `TimedState`.

**Test expectations corrected before the first green run** (hand-computed against the cost model; the code was right):
- the A5 → A#5 case would take Y+down (1.1), not A+up (2), so the same-button + modifier-change case now uses D5 → D#5 (L → L+up, 2 vs R+stick-down 2.1);
- the reference piece has 37 notes, not 38;
- the proptest's modifier check was rewritten (no note button at a modifier change, and the next press exactly L later).

**Golden:** `reference.timeline.csv` was written once with `OCB_WRITE_FIXTURES=1` and checked by hand against the rules:
- note 0 B4 (L+down+stick-down) has its modifiers at 0 and its press at frame 1 (16 667 µs);
- its release is at frame 36 (600 000 µs), 5 frames before the next L at frame 41, because need = max(G, L);
- the next modifier change is at frame 40;
- the last release carries `NEUTRAL|END` at 25 350 000 µs.

`ocb_dev::timeline::parse` accepts the file. `.gitattributes` keeps `app/core/tests/fixtures/scores/*` at LF.

**Purity:** C.4 flagged `fs` (local names) twice in `timing.rs`. They were renamed to `last_start` and `fings`.

**Red proofs (E4-A3).** Each mutation was applied by a scratch script and C.35 run (`ocb-core --test pipeline_compile`). T23 edits the profile data file.
- T1 (D-pad weight) and T7 (end tie) **stayed green at first**. `c35_fingering` gained D5 → D#5 with `dpad_change` 5 (the stick path wins) and the A5 end tie with `non_natural` 0 (A before Y); both now fail.
- T24 (equal states not merged) **stays green by construction**. With G ≥ 1 and same-frame overrides, no input produces equal consecutive states. The redundant `dedup_by` was removed, the guard that skips an equal change was kept, and the proptest now asserts that consecutive states always differ.

| # | Mutation | rc | First failure |
|---|---|---|---|
| T1 | dpad weight ignored | rc=101 | c35_fingering --- FAILED; thread 'c35_fingering' (52110409) panicked at core/tests/pipeline_compile.rs:159:5: |
| T2 | stick weight ignored | rc=101 | c35_timing_rules --- FAILED; c35_fingering --- FAILED |
| T3 | through-centre weight ignored | rc=101 | c35_reference_golden --- FAILED; thread 'c35_reference_golden' (52099638) panicked at core/tests/pipeline_compile.rs:360:5: |
| T4 | same-button weight ignored | rc=101 | c35_fingering --- FAILED; c35_reference_golden --- FAILED |
| T5 | non_natural ignored | rc=101 | c35_reference_golden --- FAILED; c35_fingering --- FAILED |
| T6 | ties choose the last fingering | rc=101 | c35_reference_golden --- FAILED; thread 'c35_reference_golden' (52100983) panicked at core/tests/pipeline_compile.rs:360:5: |
| T7 | end tie chooses the last | rc=101 | c35_fingering --- FAILED; thread 'c35_fingering' (52110990) panicked at core/tests/pipeline_compile.rs:165:10: |
| T8 | onset floored | rc=101 | c35_grid --- FAILED; c35_timing_rules --- FAILED |
| T9 | frame time floored | rc=101 | c35_grid --- FAILED; c35_reference_golden --- FAILED |
| T10 | no lead offset | rc=101 | c35_timeline_shape --- FAILED; c35_grid --- FAILED |
| T11 | no steal | rc=101 | c35_timing_rules --- FAILED; c35_reference_golden --- FAILED |
| T12 | need without G | rc=101 | c35_timing_rules --- FAILED; c35_properties --- FAILED |
| T13 | need without L | rc=101 | c35_timing_rules --- FAILED; c35_reference_golden --- FAILED |
| T14 | need max without G | rc=101 | c35_reference_golden --- FAILED; c35_timing_rules --- FAILED |
| T15 | too short played anyway | rc=101 | c35_timing_rules --- FAILED; c35_properties --- FAILED |
| T16 | no sustain split | rc=101 | c35_timing_rules --- FAILED; c35_properties --- FAILED |
| T17 | last sustain piece kept short | rc=101 | c35_timing_rules --- FAILED; c35_properties --- FAILED |
| T18 | short note not extended to P | rc=101 | c35_timing_rules --- FAILED; thread 'c35_timing_rules' (52106218) panicked at core/tests/pipeline_compile.rs:253:5: |
| T19 | modifiers never led | rc=101 | c35_timing_rules --- FAILED; c35_timeline_shape --- FAILED |
| T20 | END missing | rc=101 | c35_grid --- FAILED; c35_timing_rules --- FAILED |
| T21 | empty line without END | rc=101 | c35_timeline_shape --- FAILED; c35_properties --- FAILED |
| T22 | panic on a rare input | rc=101 | c35_properties --- FAILED; thread 'c35_properties' (52108149) panicked at core/src/pipeline/timing.rs:233:32: |
| T23 | golden after a changed weight | rc=101 | c35_reference_golden --- FAILED; thread 'c35_reference_golden' (52108498) panicked at core/tests/pipeline_compile.rs:360:5: |
| T24 | equal states not merged | rc=0 |  |

**Green runs (macOS, 2026-11-28):**
- fmt ok; clippy `-D warnings` ok; purity ok.
- `cargo test --workspace` twice: 596 passed, 0 failed (+6 C.35, +1 `ocb-dev` `c35_reference_snapshot_parses`).
- deny ok.

### Completion Notes List

- **`pipeline/fingering.rs`:** `path(pitches, profile)`, a Viterbi with node cost `non_natural` (non-chart) and transition costs D-pad / stick / through-centre / same button. Strict `<` keeps ties on the earliest fingering. Exported as `fingering_path`.
- **`pipeline/timing.rs`:**
  - `compile(&Fit, &Profile) -> Compiled { timeline, report }`;
  - frames: `frame_of` rounds µs to the nearest frame, and `time_of` rounds a frame back to µs;
  - the lead offset of L frames;
  - steal time (`releases`) and an iterative too-short removal, with the path re-run each time;
  - sustain `pieces`, with the tail rule;
  - same-frame overrides, then `NEUTRAL|END` at the last release;
  - `Timeline::wire()` and `to_csv()` in the ocb-dev format; `NoteRef` annotations on presses only.
- **Fixtures:** `app/core/tests/fixtures/scores/reference.txt` and `reference.timeline.csv` (golden). The `ocb-dev` test proves the existing tool can read the output.
- **Docs:** the Steps table (fingering, timing rules, timeline), test plan C.35, README.
- **Not wired yet:** Story 5.6 adds official-song detection to the pipeline output, Story 5.8 draws the fingerings, Epic 6 streams the timeline.

### File List

- `app/core/src/pipeline/fingering.rs` (new)
- `app/core/src/pipeline/timing.rs` (new)
- `app/core/src/pipeline/mod.rs`
- `app/core/tests/pipeline_compile.rs` (new, C.35)
- `app/core/tests/fixtures/scores/reference.txt` (new)
- `app/core/tests/fixtures/scores/reference.timeline.csv` (new, golden)
- `app/tools/ocb-dev/tests/reference_timeline.rs` (new)
- `.gitattributes`
- `app/README.md`
- `docs/score-format-and-mapping.md`
- `docs/test-plan.md`
- `_bmad-output/implementation-artifacts/5-5-fingering-and-timing-rules-compile-a-timeline.md`
- `_bmad-output/implementation-artifacts/5-4-mono-reduction-and-range-fit.md` (status done)
- `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-28: story created (ready-for-dev).
- 2026-11-28: implemented (fingering Viterbi, the timing rules on frames, Timeline with annotations and CSV, reference golden, C.35); 24 red proofs (two weak tests strengthened, one rule unreachable by construction and asserted by the proptest); status review.
