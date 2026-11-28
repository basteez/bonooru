---
baseline_commit: 9463244
---

# Story 5.4: Mono reduction and range fit

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want any melody reduced to one line and fitted into the ocarina's range,
so that polyphonic or wide songs still become playable, with a clear report (FR-03, FR-04).

Source: `epics.md` › Epic 5 › Story 5.4; CAP-2; `docs/score-format-and-mapping.md` › Steps. Host tests only: no bench, no manual step, nothing sent to the Switch.

## Acceptance Criteria

1. **Module.** A new module `ocb_core::pipeline` (AD-15: only the core pipeline produces the timeline; this story adds its first two steps) with `mono(&[Note]) -> Vec<Note>` and `fit(&[Note], &FitInput, &Profile) -> Fit`. Pure: no I/O, threads or clocks (C.4).
2. **Mono reduction (skyline).** Notes are taken in start order. A chord (notes with the same `start_us`) keeps its highest pitch. An overlap cuts the earlier note at the next note's start. Zero-length results are dropped. The result is sorted, has no overlaps, and no two notes start together. Ties keep the input order (stable).
3. **Auto transpose.**
   - The base pitch is the written pitch plus the score's own `transpose` (Story 5.2's `Score.transpose`; 0 for MIDI).
   - The shift tries every value in −24…+24 semitones and keeps the one with the fewest notes outside the profile range (`range.low..=range.high`, sounding pitch, 71–89 for OoT).
   - Ties go to the most notes on natural pitch classes (C D E F G A B), then to the smallest |shift|, then to the positive shift. **Owner decision, 2026-11-28:** natural notes come before shift size, which reverses the epic's literal order. Taken literally, Ode to Joy would get +11, i.e. B major with 5 sharps; with this order it gets +12, the same key an octave up.
   - A manual value `Some(t)` (−24…+24) replaces the automatic shift. `Fit` reports both `auto_shift` and the shift in use, and whether it is manual.
4. **Fit proposal.**
   - Every note still out of range after the shift is proposed as an **octave fold**: the nearest pitch class in range (move up by octaves if it is below, down if above), with its target pitch.
   - If no octave of it lies in range (a range narrower than 12 semitones), the note is a **drop**.
   - Every note keeps its index in the mono line, its original written pitch, the shifted pitch, the pitch in use (shifted, folded or none) and its status (`InRange`, `Folded { target }`, `Dropped`).
   - The report counts `in_range`, `folded` and `dropped`, and lists every affected note (index, start µs, shifted pitch, target or drop), in order.
5. **"% in range".** `percent_in_range(&[Note], score_transpose, &Profile) -> u8` gives the share of the **mono** notes inside the range after the **auto** shift, before folds: `round(100 × in_range / total)`, and 0 for no notes. It uses the same `mono` and `fit` code, so the track picker (5.7) and the fit summary (5.10) can never disagree.
6. **Folded notes stay audible as the right note class.** A folded note keeps its start and duration. Only the pitch changes, by whole octaves.
7. **Tests (C.34).**
   - **mono:** chords, overlaps, a note inside a longer note, equal starts with equal pitch, already-mono input unchanged.
   - **Transpose:** a melody already in range (shift 0); one an octave low (+12); one a fifth high; tie cases (natural notes first, then |shift|, then positive); manual override.
   - **Fit:** a two-octave melody with folds above and below; a narrow 10-semitone test profile that forces drops.
   - **Report and percent:** the counts and the affected list; percent 0, 100 and a rounded value; percent consistent with `fit`.
   - **Proptest:** for random notes, `mono` output is sorted, has no overlap and no shared start, and every pitch comes from the input. `fit` keeps the note count and every non-dropped pitch in use is inside the range. `in_range + folded + dropped = notes`.
8. **Docs.** `docs/score-format-and-mapping.md` › Steps describes the final mono and range-fit rules (tie-breaks, natural notes, fold direction, drop). `docs/test-plan.md` gets C.34. `app/README.md` lists `ocb_core::pipeline`.
9. **Green, no new flake.** fmt, clippy `-D warnings`, two workspace runs and deny all pass. CI is green on three OS. Every new test has a red proof (E4-A3).

### AC → measurement (E3-A1)

| AC | Measured by | Result |
|---|---|---|
| 1 | C.4 + C.34 builds | pure module |
| 2 | C.34 `c34_mono` | exact outputs per case |
| 3 | C.34 `c34_auto_transpose` | exact shifts for each case |
| 4 | C.34 `c34_fit_proposal` | statuses, targets, drops |
| 5 | C.34 `c34_percent` | 0 / 100 / rounded; equals `fit` counts |
| 6 | C.34 `c34_fit_proposal` | start/duration unchanged, target − shifted ≡ 0 (mod 12) |
| 7 | C.34 proptest | invariants on 512 random inputs |
| 8, 9 | review, local + CI | |

## Tasks / Subtasks

- [x] **Task 1: Red-first C.34 (AC: 2–7)** — `app/core/tests/pipeline_fit.rs`; record the failing run.
- [x] **Task 2: `pipeline/mod.rs` + `pipeline/fit.rs` (AC: 1–6)**.
- [x] **Task 3: Docs (AC: 8)**.
- [x] **Task 4: Red proofs (AC: 9)**.
- [ ] **Task 5: Green (AC: 9)** — local, push, CI three OS.

## Dev Notes

### Decisions taken at story creation

- **D1 Chord = same start µs.** MIDI files often have chords a few ticks apart. Those are overlaps here: the earlier note is cut at the later start, so a near-chord keeps the later note, whatever its pitch. This is simple and predictable. Epic 9's editor and the track picker's "least polyphony" (5.7) give the user control. Documented as such.
- **D2 Natural pitch class** = C, D, E, F, G, A, B (pitch class 0, 2, 4, 5, 7, 9, 11) of the shifted sounding pitch. Fewer accidentals means fewer modifier presses on the ocarina, which is the doc's "most natural notes".
- **D3 Fold direction.** Below range: add octaves until ≥ low. Above: subtract until ≤ high. If the result is still outside (the range is narrower than an octave), it is a drop. With OoT's 19-semitone range a drop never happens; the narrow test profile proves the path.
- **D4 Shift bounds.** The automatic search is −24…+24. A manual value outside that range is clamped (the UI stepper never sends one; the clamp only keeps the core total).
- **D5 Where the shift lives.** `Fit` returns pitches in use (sounding). The written pitch and the score transpose stay as they were. Story 5.10's transpose stepper shows `shift` and the `auto` chip when `!manual` or `shift == auto_shift`.
- **D6 `Profile` access.** Only `range.low` and `range.high` are used here. Fingering (5.5) uses the rest.

### Types (suggested; keep the field names, they are used by 5.5, 5.9, 5.10)

```rust
pub struct FitInput { pub score_transpose: i8, pub manual: Option<i8> }
pub enum FitStatus { InRange, Folded { target: u8 }, Dropped }
pub struct FitNote { pub index: usize, pub written: u8, pub shifted: i16, pub pitch: Option<u8>, pub start_us: u64, pub duration_us: u64, pub status: FitStatus }
pub struct FitReport { pub in_range: usize, pub folded: usize, pub dropped: usize, pub affected: Vec<usize> }
pub struct Fit { pub shift: i8, pub auto_shift: i8, pub manual: bool, pub notes: Vec<FitNote>, pub report: FitReport }
```
`shifted` is `i16` because written 0–127 plus or minus 48 can leave 0–127 before folding.

### Anti-flake (E4-A4)

Pure tests, fixed proptest case count, delete regression files written by mutated builds.

### Red proofs (E4-A3; minimum)

- Chord keeps the lowest.
- Overlap not cut.
- Zero-length kept.
- Search −12…+12 only.
- Natural notes not before |shift| (Ode gets +11).
- Tie goes to the larger |shift|.
- Positive-shift tie-break off.
- Manual ignored.
- The score transpose not added.
- Fold the wrong way, or by a fifth.
- A drop folded anyway.
- Report counts off by one.
- Percent truncated instead of rounded.
- Percent without mono.
- Percent with the manual shift.
- A panic on a rare input.

### Previous story intelligence

- 5.2 and 5.3 give `Score` / `Note` in µs: written pitch, `transpose`. The Ode excerpt is a handy in-range-after-shift melody: written C4–G4, so +12 → C5–G5. Its notes run 60–67 with no B4; its auto shift should be +12, which gives 72–79, all in range. Check this literal in a test.
- 5.1: `Profile` (`range.low` 71, `high` 89); tests can build a narrow profile by editing the bundled text (e.g. `low = 71`, `high = 80`) through `profile::parse`. Fingerings must cover the range, so the edit also needs a matching narrowed fingering set. Simpler: a test-only constructor is **not** allowed in the core API. Use the real parse on a hand-written minimal profile text in the test (19 lines of fingerings are not needed if the range is narrowed to the pitches covered).

### File structure

- New: `app/core/src/pipeline/mod.rs`, `app/core/src/pipeline/fit.rs`, `app/core/tests/pipeline_fit.rs`.
- Changed: `app/core/src/lib.rs`, docs, test plan, README, sprint-status, `5-3-…md` (status done).

### Open questions for the owner

None (D1–D6 technical, following the doc's Steps table).

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.4, #Story 5.7, #Story 5.9, #Story 5.10]
- [Source: docs/score-format-and-mapping.md#Steps]
- [Source: app/core/src/profile.rs] `Range`
- [Source: app/core/src/score/mod.rs] `Note`, `Score`

### Review Findings (2026-11-28)

Code review of `9463244..00aeb69` (Blind Hunter, Edge Case Hunter, Acceptance Auditor). The shipped behaviour meets AC 1–6 and D1–D6. The tie-break key `(out, −naturals, |shift|, −shift)` implements the owner decision, and every literal in C.34 was checked by hand. No panic or overflow path in the pitch math. The findings are a test gap, two `mono` edge cases and docs/evidence fixes.

- [x] [Review][Decision] Percent rounds 199 of 200 up to 100 — AC 5 says `round()`, so `(199·200 + 200) / 400 = 100`: the picker shows "100 % in range" while `fit` folds one note. Options: keep `round` (as the AC says), or floor / cap at 99 unless every note is in range. [app/core/src/pipeline/fit.rs:245] → **Resolved (Claude, technical).** 100 % only when every note is in range, 99 at most otherwise, so the picker never claims a full fit while a note is folded. Test: 199 of 200 → 99. Docs updated. Red proof F22.
- [x] [Review][Patch] (Med) No test separates "fewest out" from "most naturals" — a scratch mutation that swaps the first two keys of the tuple (naturals before out) keeps all five C.34 tests green. Input `[66, 68, 84]` (F#4 G#4 C6) on OoT: correct auto shift +5 (71 73 89, all in, 2 naturals); the mutant gives +11 (77 79 95: 3 naturals, 95 out). Add this case with its exact shift, pin `auto_shift` in the `wide` case too, and add the mutation to the red proofs. [app/core/tests/pipeline_fit.rs:136-140] → Fixed. `[66, 68, 84]` → +5 asserted, and the `wide` case's −12. Red proof F20 (naturals before fewest out) fails.
- [x] [Review][Patch] (Low) A zero-length note wins its chord, then gets dropped — `mono` picks the head of each start before it filters zero durations. `mono(&[n(60,0,500), n(72,0,0)])` gives `[]` instead of `[n(60,0,500)]`. Also, `mono(&[n(60,0,1000), n(72,500,0)])` cuts the 60 to 500 µs for a note that then disappears. The importers can't produce this today; the public API and the Epic 9 editor can. Fix: filter `duration_us > 0` before the chord pass. Same function: the overlap check `start.saturating_add(dur) > next.start` misses an overlap when the sum saturates (`[n(60,u64::MAX−1,10), n(62,u64::MAX,10)]` stays overlapping); compare `duration_us > next.start_us − start_us` instead. [app/core/src/pipeline/fit.rs:86-112] → Fixed. Zero-length notes are filtered before the chord pass, and the overlap test compares `duration > gap`, so it cannot overflow. Tests cover the zero-length chord head, the zero-length cutter and the end of time. The final zero-length guard became dead code and was removed. Red proof F23.
- [x] [Review][Patch] (Low) The proptest leaves out several invariants — it never checks: → Fixed. The proptest covers zero lengths, a score transpose, manual shifts and the narrow profile (the drop path). It checks the skyline, every per-note field, fold = whole octaves, that `auto_shift` is optimal by brute force, and "% in range" against `fit`.
  - that the skyline keeps the highest pitch at each start (a "keep the lowest" mutant passes it);
  - `percent_in_range == round(100 × fit(mono, auto).in_range / len)`, which is AC 5's "never disagree";
  - the drop path, because OoT only;
  - `pitch.is_none() ⇔ Dropped`, `Folded{target} ⇒ pitch == Some(target)`, `(pitch − shifted) % 12 == 0`, start and duration unchanged, `index == position`;
  - a non-zero `score_transpose`.
  
  Add these, plus a brute-force optimality check of `auto_shift` over −24…+24. [app/core/tests/pipeline_fit.rs:276-301]
- [x] [Review][Patch] (Low) Red-proof evidence is stale or incomplete — F4, F8 and F10–F17 cite line numbers 2 lines before the asserts in the committed test file. They ran before the zero-length lines (106-107) were added, and were not re-run. Also, "fold the wrong way" from the minimum list was never mutated: F12 only folds by a fifth. Re-run them on the final file (and add the new mutation from the Med finding above). [5-4-mono-reduction-and-range-fit.md Debug Log] → Fixed. Every red proof was re-run on the final test file (Debug Log, final table). F21 adds the wrong fold direction.
- [x] [Review][Patch] (Low) Docs drift: → Fixed. FR-04 in `epics.md`, the `percent_in_range` and `fit` rustdocs, test plan C.34, the `+24` comment, and the README now mentions the positive-shift tie.
  - `epics.md:42` FR-04 still gives the old tie-break (smallest shift, then natural notes).
  - The `percent_in_range` rustdoc says the 5.10 fit summary "reads it from here". The summary shows `fit`'s counts, and those differ from the percent under a manual shift.
  - The `fit` rustdoc doesn't say that its input must be `mono` output, nor that `report.affected` and `FitNote.index` index into `notes`.
  - C.34 in the test plan leaves out the zero-length case and the chord-cut-by-next-start case.
  - The test comment "to +25" should say +24 (the search bound).
  - The README leaves out the positive-shift tie.
  
  [_bmad-output/planning-artifacts/epics.md:42, app/core/src/pipeline/fit.rs:173-175, 228-231, docs/test-plan.md C.34, app/core/tests/pipeline_fit.rs:142, app/README.md:9]
- [x] [Review][Defer] 5.7 auto-select by "most notes in range" — the rounded u8 percent ties across tracks of different lengths. Rank by `fit(&mono(..)).report.in_range` instead. [app/core/src/pipeline/fit.rs:232] — deferred to Story 5.7
- [x] [Review][Defer] The 5.10 stepper must clamp to ±24 itself — `fit` clamps silently (D4), so the stepper's large value could differ from `fit.shift`. [app/core/src/pipeline/fit.rs:182-184] — deferred to Story 5.10

Dismissed (10):
- Spread or humanized chords become short blips: D1.
- No flag when a manual shift is clamped: D4.
- Equal start and pitch keep the first note, not the longest: AC 2, stable.
- Naturals are also counted on notes that will be dropped: unreachable on OoT, and part of the owner's order.
- A melody already in range in F# major gets −6: a consequence of the owner decision.
- The `narrow()` helper is fragile: its assert guards it.
- The "a fifth high" case is really a fourth: still a valid tie-break test.
- `affected` holds only indexes: the suggested types; the rustdoc fix is in the docs-drift finding.
- `fit` doesn't call `mono` itself: covered by the rustdoc fix.
- The old order in the UX `.working/sources-digest.md`: a working file.

AC 9 (CI on three OS, Task 5) is still open, as expected at `review`.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

**Owner decision (2026-11-28).** Before development started, the literal epic order (smallest shift, then natural notes) turned out to give Ode to Joy +11 (B major). The owner chose natural notes before shift size. AC 3, the `epics.md` Story 5.4 AC and the doc's Steps table now say so.

**Red-first run.** C.34 before `pipeline` existed: it failed to compile (no `ocb_core::pipeline`). The module then passed on its first run.

**Red proofs (E4-A3).** Each mutation was applied to `core/src/pipeline/fit.rs` by a scratch script, C.34 was run, and the file was restored.
- F3 (zero-length kept) **stayed green at first**: the importers never give zero-length notes, and the proptest draws durations ≥ 1. `c34_mono` gained a zero-length input note, and F3 then failed.
- F5–F7 first missed their patterns after `cargo fmt`, and were re-run with the formatted text.

| # | Mutation | rc | First failure |
|---|---|---|---|
| F1 | chord keeps the lowest | rc=101 | c34_mono --- FAILED; c34_percent --- FAILED |
| F2 | overlap not cut | rc=101 | c34_mono --- FAILED; c34_invariants --- FAILED |
| F3 | zero-length kept | rc=101 | c34_mono --- FAILED; thread 'c34_mono' (52016716) panicked at core/tests/pipeline_fit.rs:107:5: |
| F4 | search only -12..+12 | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52008457) panicked at core/tests/pipeline_fit.rs:262:5: |
| F5 | natural notes not before size (Ode +11) | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52017079) panicked at core/tests/pipeline_fit.rs:125:5: |
| F6 | larger |shift| wins | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52017454) panicked at core/tests/pipeline_fit.rs:116:5: |
| F7 | negative wins a full tie | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52017832) panicked at core/tests/pipeline_fit.rs:147:5: |
| F8 | natural classes wrong (A# natural) | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52008926) panicked at core/tests/pipeline_fit.rs:133:5: |
| F9 | manual ignored | rc=101 | c34_auto_transpose --- FAILED; c34_fit_proposal --- FAILED |
| F10 | manual not clamped | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52010362) panicked at core/tests/pipeline_fit.rs:165:5: |
| F11 | score transpose not added | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52010745) panicked at core/tests/pipeline_fit.rs:175:5: |
| F12 | fold by a fifth | rc=101 | c34_fit_proposal --- FAILED; thread 'c34_fit_proposal' (52011171) panicked at core/tests/pipeline_fit.rs:203:5: |
| F13 | a drop folded anyway | rc=101 | c34_fit_proposal --- FAILED; thread 'c34_fit_proposal' (52011569) panicked at core/tests/pipeline_fit.rs:235:5: |
| F14 | folded count off | rc=101 | c34_fit_proposal --- FAILED; c34_auto_transpose --- FAILED |
| F15 | percent truncated | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52012541) panicked at core/tests/pipeline_fit.rs:262:5: |
| F16 | percent without mono | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52012920) panicked at core/tests/pipeline_fit.rs:267:5: |
| F17 | percent with a manual shift | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52013264) panicked at core/tests/pipeline_fit.rs:259:5: |
| F18 | panic on a rare input | rc=101 | c34_invariants --- FAILED; thread 'c34_invariants' (52013654) panicked at core/src/pipeline/fit.rs:87:28: |
| F19 | equal pitches keep the last | rc=101 | c34_mono --- FAILED; thread 'c34_mono' (52014070) panicked at core/tests/pipeline_fit.rs:89:5: |

**Green runs (macOS, 2026-11-28):**
- fmt ok; clippy `-D warnings` ok; purity ok.
- `cargo test --workspace` twice: 589 passed, 0 failed (+5 C.34).
- deny ok.

**Review fixes (2026-11-28): red proofs re-run on the final test file.** F3 is gone: once zero-length notes are filtered up front, the guard it mutated was dead code and was removed. F23 mutates the up-front filter instead. F20–F23 are new.

| # | Mutation | rc | First failure |
|---|---|---|---|
| F20 | naturals before fewest out | rc=101 | c34_auto_transpose --- FAILED; c34_invariants --- FAILED |
| F21 | fold the wrong way (down when below) | rc=101 | c34_fit_proposal --- FAILED; thread 'c34_fit_proposal' (52049281) panicked at core/tests/pipeline_fit.rs:234:5: |
| F22 | percent 100 with a note out | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52049664) panicked at core/tests/pipeline_fit.rs:306:5: |
| F1 | chord keeps the lowest | rc=101 | c34_mono --- FAILED; c34_percent --- FAILED |
| F2 | overlap not cut | rc=101 | c34_mono --- FAILED; c34_invariants --- FAILED |
| F3 | zero-length kept | rc=0 |  |
| F4 | search only -12..+12 | rc=101 | c34_percent --- FAILED; c34_invariants --- FAILED |
| F5 | natural notes not before size (Ode +11) | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52051579) panicked at core/tests/pipeline_fit.rs:139:5: |
| F6 | larger |shift| wins | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52052040) panicked at core/tests/pipeline_fit.rs:130:5: |
| F7 | negative wins a full tie | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52052458) panicked at core/tests/pipeline_fit.rs:176:5: |
| F8 | natural classes wrong (A# natural) | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52052845) panicked at core/tests/pipeline_fit.rs:149:5: |
| F9 | manual ignored | rc=101 | c34_auto_transpose --- FAILED; c34_fit_proposal --- FAILED |
| F10 | manual not clamped | rc=101 | c34_auto_transpose --- FAILED; thread 'c34_auto_transpose' (52053655) panicked at core/tests/pipeline_fit.rs:196:5: |
| F11 | score transpose not added | rc=101 | c34_auto_transpose --- FAILED; c34_invariants --- FAILED |
| F12 | fold by a fifth | rc=101 | c34_fit_proposal --- FAILED; c34_invariants --- FAILED |
| F13 | a drop folded anyway | rc=101 | c34_fit_proposal --- FAILED; c34_invariants --- FAILED |
| F14 | folded count off | rc=101 | c34_fit_proposal --- FAILED; c34_auto_transpose --- FAILED |
| F15 | percent truncated | rc=101 | c34_percent --- FAILED; c34_invariants --- FAILED |
| F16 | percent without mono | rc=101 | c34_percent --- FAILED; thread 'c34_percent' (52056105) panicked at core/tests/pipeline_fit.rs:298:5: |
| F17 | percent with a manual shift | rc=101 | c34_percent --- FAILED; c34_invariants --- FAILED |
| F18 | panic on a rare input | rc=101 | c34_invariants --- FAILED; thread 'c34_invariants' (52056940) panicked at core/src/pipeline/fit.rs:87:28: |
| F19 | equal pitches keep the last | rc=101 | c34_mono --- FAILED; thread 'c34_mono' (52057345) panicked at core/tests/pipeline_fit.rs:89:5: |
| F23 | zero-length notes kept | rc=101 | c34_mono --- FAILED; c34_invariants --- FAILED |

**Green runs after the review fixes (macOS):** fmt and clippy ok; `cargo test --workspace` twice, 589 passed and 0 failed; deny ok.

**Deferred** (from the review):
- Story 5.7: rank tracks by `fit(&mono(..)).report.in_range`, not by the rounded percent.
- Story 5.10: the stepper clamps to ±24 itself (`fit` clamps silently).

### Completion Notes List

- **`ocb_core::pipeline`** (`pipeline/mod.rs`, `pipeline/fit.rs`):
  - `mono`: stable skyline per start, then overlaps cut, zero lengths dropped;
  - `fit`: base = written + score transpose; auto search −24…+24 with the key (out, −naturals, |shift|, −shift); manual override clamped to ±24; octave fold up or down, or drop; `FitReport` with counts and affected indexes;
  - `percent_in_range`: mono → auto fit → rounded share;
  - `SHIFT_MAX` = 24.
- **Docs:** the Steps table (mono and range fit with the final tie-break), test plan C.34, README, `epics.md` Story 5.4 AC.
- **Not wired anywhere yet:** Stories 5.5, 5.7, 5.9 and 5.10 consume `Fit`.

### File List

- `app/core/src/pipeline/mod.rs` (new)
- `app/core/src/pipeline/fit.rs` (new)
- `app/core/tests/pipeline_fit.rs` (new, C.34)
- `app/core/src/lib.rs`
- `app/README.md`
- `docs/score-format-and-mapping.md`
- `docs/test-plan.md`
- `_bmad-output/planning-artifacts/epics.md` (Story 5.4 AC: owner decision)
- `_bmad-output/implementation-artifacts/5-4-mono-reduction-and-range-fit.md`
- `_bmad-output/implementation-artifacts/5-3-midi-import-with-track-list.md` (status done)
- `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-28: story created (ready-for-dev).
- 2026-11-28: owner decision: the auto-transpose tie-break puts natural notes before shift size.
- 2026-11-28: implemented (`ocb_core::pipeline`: mono, fit, percent_in_range; C.34; docs); 19 red proofs (one weak test strengthened); status review.
- 2026-11-28: code review (1 decision, 5 patches, 2 defers) handled: "% in range" shows 100 only for a full fit, zero lengths filtered first, no overflow, the fewest-out-before-naturals test, a stronger proptest, docs; red proofs re-run.
