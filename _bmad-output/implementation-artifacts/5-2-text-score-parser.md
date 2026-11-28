---
baseline_commit: 4a1c987
---

# Story 5.2: Text score parser

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to write a melody as a text score and have it parsed into notes,
so that I can play hand-written melodies (FR-02).

Source: `epics.md` › Epic 5 › Story 5.2; CAP-1; conventions "integer µs everywhere downstream of score import". Host tests only: no bench, no manual step, nothing sent to the Switch.

## Acceptance Criteria

1. **Common note model.** A new module `ocb_core::score` defines the note model shared by every importer (this story's text score, Story 5.3's MIDI). A `Note { pitch: u8, start_us: u64, duration_us: u64 }` uses MIDI pitch (scientific pitch notation, C4 = 60, written pitch; no ocarina octave shift) and integer µs from the score start. A `Score { title: Option<String>, tempo_bpm: u32, tempos: Vec<TempoMark>, transpose: i8, notes: Vec<Note> }` holds the initial tempo plus every tempo change (`TempoMark { at_us, bpm }`), the score's own transpose and the notes in time order. Rests leave gaps, not notes.
2. **Grammar** (D1–D9; final text in `docs/score-format-and-mapping.md`). `ocb_core::score::text::parse(&str)` accepts:
   - **Notes:** `<name><accidental?><octave>/<denominator>[.]`. The name is A–G (any case), the accidental `#` or `b` (one at most), the octave 0–9, the denominator 1, 2, 4, 8 or 16, and an optional `.` makes it dotted (×1.5).
   - **Rests:** `r/N[.]`.
   - **Raw durations:** `E4:250` and `r:250` (ms, 1–60 000).
   - **Bar checks:** an optional `|`.
   - **Directives:** `tempo N` anywhere (quarter notes per minute, 20–400) and `transpose N` (−24…+24, once, before the first note).
   - **Comments:** a `#` at the start of a token begins a comment that runs to the end of the line. `# title: X` (the first one) sets the title.
3. **Times are exact.** Within a tempo segment the time of a position is computed from the segment start (`start + units × 3_750_000 / bpm`, with units in 1/64 of a whole note, rounded down), never by summing rounded durations. A tempo change, or a raw `ms` note or rest, starts a new segment. A note's `duration_us = next_position_time − start_us`. Over a long score the total drift is therefore 0.
4. **Errors for the editor.** Every error has a `line` (1-based), a column span (`col_start..col_end`, 1-based Unicode scalar columns, end exclusive, inside the line), a `message` and a `fix` line. Example: "Unknown note length “q”." / "Use 1, 2, 4, 8 or 16, e.g. D5/4." The message table is in Dev Notes › Error copy, and every row has a test.
5. **Invalid files.** `parse` never panics. It returns `Parsed { score, errors }`:
   - `errors` lists every error found, in text order (parsing goes on after an error, token by token);
   - `score` is the last valid parse: everything before the first error's line and column (notes, tempo, transpose, title).
   - With no error, `score` is the whole file.
   - A `proptest` case on arbitrary text and on random edits of valid scores confirms there is no panic, every error span lies inside its line, and every `score` note list is sorted with positive durations.
6. **Bar checks.** `|` lines up bars. Bar 1 may be a pickup (shorter), and the last bar may be shorter. Every other bar must have the same length as the first full bar. A bar that contains a raw `ms` note or rest is not checked. A mismatch is an error on the `|` that closes the bar.
7. **Limits.** Pitch 0–127; a score at most 2^31 − 1 µs long (about 35 min), so the timeline's `u32` time limit (AD-15) cannot be hit by a valid score; at most 100 000 notes and rests. Over a limit: one error, then parsing stops.
8. **Docs.** `docs/score-format-and-mapping.md` › Text score format describes the final grammar: no longer "draft", with examples, the error list and the octave convention (written pitch, C4 = 60; the range fit of Story 5.4 moves it into the ocarina range). The `Common internal model` sentence says integer µs (it now says float seconds). `docs/test-plan.md` gets C.32. `app/README.md` lists `ocb_core::score`.
9. **Green, no new flake.** fmt, clippy `-D warnings`, `cargo test --workspace` (two runs) and deny all pass. CI is green on three OS. Every new test has a red proof in the Debug Log (E4-A3).

### AC → measurement (retro action E3-A1)

| AC | Measured by (host) | Field / result |
|---|---|---|
| 1 | C.32 `c32_note_model` | Ode to Joy excerpt → exact `(pitch, start_us, duration_us)` list, title, tempo, transpose |
| 2 | C.32 one case per token kind | notes, accidentals, octaves, dotted, rests, ms, bars, directives, comments, title |
| 3 | C.32 `c32_no_drift` | 10 000 sixteenths at 7 different BPMs: last note end = exact rational value floored |
| 4 | C.32 `c32_error_table` | every row of Error copy: message, fix and span |
| 5 | C.32 `c32_last_valid_parse` + proptest | prefix notes equal; no panic in 512 cases × 2 strategies |
| 6 | C.32 `c32_bar_checks` | pickup, short last bar, mismatch at bar 3, ms bar skipped |
| 7 | C.32 `c32_limits` | pitch 128, 35-min overflow, 100 001 tokens |
| 8 | review | doc text |
| 9 | local + CI | green |

## Tasks / Subtasks

- [x] **Task 1: Red-first C.32 (AC: all)** — write `app/core/tests/score_text.rs` against the planned API; record the failing run.
- [x] **Task 2: `ocb_core::score` (AC: 1, 3, 7)** — `score/mod.rs` with `Note`, `TempoMark`, `Score`, constants; `score/text.rs` parser.
- [x] **Task 3: Parser and errors (AC: 2, 4, 5, 6)** — tokenizer with line/column, directive handling, segment time arithmetic, bar checks, error table, last valid parse.
- [x] **Task 4: Proptest (AC: 5)**.
- [x] **Task 5: Docs (AC: 8)**.
- [x] **Task 6: Red proofs (AC: 9; E4-A3)** — Dev Notes › Red proofs.
- [ ] **Task 7: Green (AC: 9)** — fmt, clippy, two workspace runs, deny; push; CI green on three OS.

## Dev Notes

### Scope in one paragraph

A pure parser in the core: text in, a `Score` (integer µs) and editor-ready errors out. No UI (Epic 9's editor and Story 5.7's open both call it later), no pipeline (5.4 applies transpose and range fit), no MIDI (5.3 reuses `Note` and `Score`). The `tempo` and `transpose` values are returned, not applied twice: notes are already in µs at the score's own tempo, and 5.10's tempo control rescales them.

### Decisions taken at story creation (change only with a reason in the Debug Log)

- **D1 Octave convention.** Written pitch in scientific notation (C4 = 60, A4 = 69), the same as MIDI files, so the CAP-1 golden test (5.3) compares like with like. The ocarina sounds one octave above the community chart. That is the profile's business (sounding pitch, range B4–F6) and the range fit's (5.4), not the parser's. The doc says it plainly.
- **D2 Time unit.** 1/64 of a whole note: a 1/16 is 4 units, a dotted 1/16 is 6, a whole note is 64. One unit at `bpm` lasts `3_750_000 / bpm` µs (60 000 000 µs per quarter × 4 quarters / 64). Positions are computed from the segment start with `u64` / `u128` arithmetic, so there is no drift and no overflow (bounded by AC 7).
- **D3 `u64` µs in the note model.** Import keeps `u64`; AD-15's `u32 < 2^31` is the timeline's limit. AC 7 caps a valid text score below 2^31 µs anyway, but `Note` stays `u64` because 5.3's MIDI files may be longer before mono reduction or trimming.
- **D4 Tempo.** Quarter notes per minute, integer 20–400. The default is 120 when no `tempo` comes before the first note (the MIDI default). `tempo_bpm` is the tempo in force at the first note, and `tempos` lists every change with its `at_us` (the first entry at 0).
- **D5 Transpose.** Once only, before the first note (a second one, or one after a note, is an error). It is returned, not applied: the range fit (5.4) adds it to the user's transpose.
- **D6 Comments vs sharps.** `#` starts a comment only at the start of a token (after whitespace or at the start of a line); inside a token it is a sharp (`C#5/4`). `# title:` is matched after trimming; the first one wins and later ones are ordinary comments.
- **D7 Tokens.** Whitespace-separated (space, tab, newline, CR). `|` may touch its neighbours (`E4/4|F4/4` is three tokens), because bar lines are often written without spaces. `tempo` and `transpose` are keywords (any case) followed by an integer token on the same line.
- **D8 Error recovery.** A bad token is reported and skipped, and parsing goes on to collect every error (the editor underlines all). The last valid parse stops at the first error's position. A bar-check error does not stop the token stream either.
- **D9 Raw `ms`.** `E4:250` / `r:250`: integer ms 1–60 000. It closes the current metric segment, and the next metric note starts a new segment at the current time. A bar containing a raw duration is not bar-checked.
- **D10 Columns.** Unicode scalar values (`char`s), 1-based, end exclusive: what an egui text edit (Epic 9) maps to a char range. CRLF counts as one line break, and a CR is never a column.

### Error copy (AC 4; `message` / `fix`; `“”` are the typographic quotes, as in UX-DR copy)

| Case | Message | Fix |
|---|---|---|
| unknown length `q` (`D5/q`) | Unknown note length “q”. | Use 1, 2, 4, 8 or 16, e.g. D5/4. |
| length 3 (`D5/3`) | Unknown note length “3”. | Use 1, 2, 4, 8 or 16, e.g. D5/4. |
| unknown name (`H4/4`) | Unknown note “H4/4”. | Write a note like D5/4, a rest like r/4, or tempo 120. |
| missing octave (`D/4`) | Note “D/4” has no octave. | Add an octave from 0 to 9, e.g. D5/4. |
| octave out of range (`D10/4`) | Octave “10” is out of range. | Use an octave from 0 to 9, e.g. D5/4. |
| pitch > 127 (`A9/4`) | Note “A9” is above the highest MIDI note (G9). | Use a lower octave. |
| missing length (`D5`) | Note “D5” has no length. | Add a length, e.g. D5/4. |
| double accidental (`C##4/4`) | Only one sharp or flat per note: “C##4/4”. | Use one # or b, e.g. C#4/4. |
| ms out of range (`E4:0`, `E4:70000`) | Duration “0” ms is out of range. | Use 1 to 60000 ms, e.g. E4:250. |
| tempo missing number (`tempo` at end of line) | “tempo” needs a number. | Write e.g. tempo 120. |
| tempo out of range (`tempo 10`) | Tempo “10” is out of range. | Use 20 to 400, e.g. tempo 120. |
| transpose missing number | “transpose” needs a number. | Write e.g. transpose -12. |
| transpose out of range (`transpose 30`) | Transpose “30” is out of range. | Use -24 to 24, e.g. transpose -12. |
| transpose twice / after a note | Transpose can only be set once, before the first note. | Move it to the top of the score. |
| bar mismatch (on the closing `|`) | Bar 3 is 3/4 long; the first full bar is 4/4. | Check the note lengths in bar 3. |
| too long | The score is longer than 35 minutes. | Split it into shorter scores. |
| too many notes | The score has more than 100000 notes and rests. | Split it into shorter scores. |

Bar lengths are printed in quarters as a reduced fraction of the beat (`3/4` = three quarters, `7/8`, `4/4`). Use the exact strings above in the code, and the tests compare against literals (Story 5.0's lesson: never against the code's own constants).

### Anti-flake rules (E4-A4)

Pure tests, no clock, no thread, no wall-clock bound. Proptest with a fixed case count (512 per strategy), and no regression file committed unless it is a real bug fixed in this story.

### E4-A5

Not concerned (no release or STOP logic).

### Red proofs (E4-A3; minimum list for the Debug Log)

Break one rule, run C.32, paste the failure, restore:
- accidentals off by one (`b` +1);
- octave base 0 instead of C4 = 60;
- dotted ×2;
- durations summed instead of positions from the segment start (the drift test catches it);
- no new segment at a tempo change;
- no new segment after a ms note;
- comment `#` inside a token (`C#5` read as a comment);
- the first `# title:` replaced by a later one;
- parsing stopping at the first error (only one error reported);
- the last valid parse including notes after the first error;
- the pickup bar checked;
- the ms bar checked;
- each error row's message or fix changed;
- a span off by one;
- the 35-minute limit or the 100 000-token limit off;
- a panic on a rare input (proptest finds it).

### Testing standards

`cargo test -p ocb-core` (`app/core/tests/score_text.rs`, C.32). `proptest = "=1.12.0"` is already a dev-dependency. The core purity gate (C.4) applies: no banned identifiers in `score/` (watch `fs`, `io`, `os`, `env`, `File`, `process`, `Command`, even in comments and strings). Use `#[must_use]`, no `unwrap` / indexing in library code (workspace lints).

### Previous story intelligence

- 5.1: core module + C.30 pattern (bundled text pinned by literals, one test per rule, proptest on arbitrary and edited text, red proofs by mutation script); the purity gate bans `io` even in strings (the 5.1 reason became `read`); proptest writes `*.proptest-regressions` for a mutated build, which must be deleted after a red proof.
- 5.0: compare against literals; a red proof that stays green means the test is weak → strengthen it and record both runs.

### Git intelligence

Last: Story 5.1 (PR #56) merged before this story is developed; branch `story/5-2-text-score-parser` from `main`.

### Architecture compliance

AD-15 (µs integers downstream of import; timeline limit), AD-18 (core pure), conventions (module `score`; "float seconds only inside import": this parser needs none, integer arithmetic throughout).

### File structure

- New: `app/core/src/score/mod.rs`, `app/core/src/score/text.rs`, `app/core/tests/score_text.rs`.
- Changed: `app/core/src/lib.rs`, `docs/score-format-and-mapping.md`, `docs/test-plan.md`, `app/README.md`, `_bmad-output/implementation-artifacts/sprint-status.yaml`, `_bmad-output/implementation-artifacts/5-1-mapping-profile-module.md` (status done).

### Project Context Rules

No `project-context.md`. English in the repo; never stage `_bmad/`, `.claude/`, bmad-*/gds-* skills.

### Open questions for the owner

None: D1–D10 are technical defaults; the draft format and UX copy are followed where they say something.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.2]
- [Source: docs/score-format-and-mapping.md#Text score format (draft)]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md] editor error example, Text editor
- [Source: _bmad-output/planning-artifacts/architecture/architecture-bonooru-2026-11-19/ARCHITECTURE-SPINE.md] AD-15, conventions (time units)

### Review Findings (2026-11-28)

Code review of `4a1c987..e33593d` (layers: blind, edge case, acceptance). Every claim below was reproduced with a scratch binary against `ocb_core::score::text::parse`. C.32, purity and clippy are green as committed.

- [x] [Review][Decision] **Which bar is the reference ("the first full bar")** (Medium) — `text.rs:450-476`, `544-549`. The reference is always bar 2, so a wrong bar 2 is never reported and the error lands on bar 1 and on every correct bar after it. `C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 |` gives "Bar 1 is 4/4 long; the first full bar is 3/4." plus the same error on bars 3 and 4, and nothing on bar 2. A long bar 2 does the same: `C4/1 | C4/1 C4/4 | C4/1 | C4/1 |` flags bars 3 and 4 ("… the first full bar is 5/4"). Because a bar error cuts the last valid parse, the live editor (Story 9.2) loses every note after bar 1 while the user is still typing bar 2. With only bar 1 and an unclosed last bar, nothing is checked: `C4/1 | C4/1 C4/1 C4/1` has no error. Options: (a) when bar 1 ≥ bar 2, bar 1 is the reference and bar 2 is flagged (a pickup can only be shorter); (b) the most common length among the closed bars 2…n−1 is the reference, and every other bar is flagged; (c) keep "bar 2" as documented and accept the cascade. Also decide whether a bar-check error should cut the last valid parse (AC 5 says yes today). → **Resolved (Claude, technical).** The reference is the most common length among the closed, checked bars from bar 2 on (ties: the earliest). Bar 1 and the last bar may be shorter, never longer. A bar-length error no longer cuts the last valid parse, because its notes are valid. Docs updated. Red proofs N1, N2.
- [x] [Review][Patch] **A bar with a bad token is still bar-checked, and can become the reference** (Medium) [`text.rs:483-489`] — `C4/4 C4/4 C4/4 C4/4 | C4/4 Q4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 |` gives 4 errors: the real "Unknown note “Q4/4”." plus three bogus ones ("Bar 1 is 4/4 long; the first full bar is 3/4.", bars 3 and 4), and the cut moves to bar 1's `|`. Fix: set a `bar_bad` flag when a token fails to parse and treat that bar like an ms bar (not checked, never `first_bar` or `reference`), reset on `|`. → Fixed. A bar holding a bad token is unchecked and never the reference. Red proof N3.
- [x] [Review][Patch] **Empty bars are counted** (Medium) [`text.rs:450-481`] — a final `||`, a leading `|`, or a line ending with `|` and the next one starting with `|` make an empty bar. `C4/1 | C4/1 ||` → "Bar 3 is 0/4 long; the first full bar is 4/4."; `C4/1 |\n| C4/1 |` → "Bar 1 is 4/4 long; the first full bar is 0/4." and a bar 3 error; `| C4/1 | C4/1 | C4/1 C4/4 |` reports "Bar 4" for what the user reads as bar 3. Fix: a `|` with no note or rest since the previous `|` (or since the start) is ignored: no bar number, no check. Add a C.32 case for each form. → Fixed. An empty bar is not a bar: no number, no check. Red proof N4.
- [x] [Review][Patch] **A limit stop is followed by the final bar check** (Low) [`text.rs:506-529`, `543-549`] — AC 7 says one error, then stop. `tempo 20` + `C4/1 |` × 177 + `C4/1 C4/1 C4/1` gives two errors: "Bar 178 is 8/4 long …" (its length includes the refused 179th note) on the 178th note, then "The score is longer than 35 minutes."; the cut lands on the bar error, so the score has 177 notes instead of 178. Fix: remember that parsing stopped at a limit and skip the final bar check (or add the units to `bar_units` only after the limit check). → Fixed. After a limit stop no bar check runs, and the units of the refused note are not added. The test now has an open last bar of 8/4. Red proof N5 (it stayed green at first, because the old test's last bar was 4/4).
- [x] [Review][Patch] **A non-integer number after a keyword gives two errors** (Low) [`text.rs:391-404`] — `tempo 120.5 C4/4` → "“tempo” needs a number." and "Unknown note “120.5”."; same for `transpose -3.5`. Fix: when the next token starts with a digit or a sign, consume it with the keyword error (span over the number), so it is not parsed as a note. → Fixed. A number-like token after a keyword is part of the keyword error. Red proof N6.
- [x] [Review][Patch] **An empty title is kept** (Low) [`text.rs:84-87`, `380-384`] — `# title:\nC4/4` → `title = Some("")`. Fix: ignore an empty `# title:` (so `None`, or a later non-empty one wins); add a C.32 case. → Fixed. An empty title is ignored, so a later title counts. Red proof N7.
- [x] [Review][Patch] **A lone CR is a column** (Low) [`text.rs:376-380`, `80`] — D10 says "a CR is never a column", but `C4/4\rH4/4` reports `H4/4` at column 6 (the CR counted as whitespace in the same line). Fix: treat a lone CR as a line break (like CRLF) or skip it without counting a column; pin it in C.32. → Fixed. LF, CRLF and a lone CR each end a line. Red proof N8.
- [x] [Review][Patch] **Two tests measure less than the AC table says** (Low) [`app/core/tests/score_text.rs:194`, `526-537`] — `c32_no_drift` uses 2 000 sixteenths (AC 3 row: 10 000; the test plan says 2 000); AC 5 asks for "random edits of valid scores", but the second strategy is a token soup, not edits of a valid score. Fix: 10 000 sixteenths (or change the AC row with a reason), and a strategy that inserts, deletes or replaces random characters in `ODE`. → Fixed. `c32_no_drift` uses 10 000 sixteenths, or as many as fit in 35 minutes at that tempo (the AC row's 10 000 does not fit at 20–60 bpm). Added `c32_fuzz_edits`, which makes random character edits of the Ode excerpt. Red proof N9.
- [x] [Review][Patch] **Red proof M2 has no failure line** (Low) [Debug Log, M2 row] — rc=101 with an empty "First failure" cell (E4-A3 asks for the pasted failure). Fix: re-run M2 and paste the first failure. → Fixed. M2 was re-run with every mutation on the final code (Debug Log, second table).
- [x] [Review][Defer] **Error collection is unbounded** [`text.rs:483-488`] — deferred to Story 9.2 (live reparse on every keystroke) / 5.7 (file size cap): 500 000 tokens `x ` (1 MB) give 500 000 errors, 116 MB RSS and 0.63 s in a debug build. AC 7 caps notes and rests only. A cap on errors or on input size (with a new error row) belongs with the editor.

Dismissed (5): `tempo fast` giving two errors (both true); MIDI pitches 0–10 unreachable (octave 0–9 by AC 2, lowest Cb0 = 11); Unicode whitespace (NBSP, U+2028) splitting tokens; the unreachable `u8::try_from` fallback; error ordering (sorted, checked by the proptest).

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

**Red-first run.** C.32 before the module existed: `error[E0432]: unresolved import ocb_core::score`.

**Test inputs fixed while going green (not code bugs):**
- the CRLF case first had a third bar longer than the first full bar, and the parser rightly reported it;
- the bar-mismatch column was 45 (the `|`), not 41 as written at first;
- the 7/8 case used `C4/2..`, which is not in the grammar;
- the column case had a second bad token on the line.

**Purity:** the first C.4 run flagged `fs` (a local name, `(f, fs)`) in `text.rs`; it was renamed to `first_span`.

**Red proofs (E4-A3).** Each mutation was applied to `core/src/score/text.rs` by a scratch script, C.32 was run, and the file was restored. The proptest regression files the mutated builds wrote were deleted.

| # | Mutation | rc | First failure |
|---|---|---|---|
| M1 | flat adds a semitone | rc=101 | thread 'c32_tokens' (51489676) panicked at core/tests/score_text.rs:97:5: |
| M2 | octave base C0 = 0 | rc=101 |  |
| M3 | dotted x2 | rc=101 | thread 'c32_note_model' (51490547) panicked at core/tests/score_text.rs:21:5: |
| M4 | durations summed (drift) | rc=101 | thread 'c32_segments' (51490991) panicked at core/tests/score_text.rs:179:5: |
| M5 | no new segment at a tempo change | rc=101 | thread 'c32_segments' (51491543) panicked at core/tests/score_text.rs:158:5: |
| M6 | no new segment after an ms note | rc=101 | thread 'c32_segments' (51492071) panicked at core/tests/score_text.rs:179:5: |
| M7 | # inside a token starts a comment | rc=101 | thread 'c32_tokens' (51492505) panicked at core/tests/score_text.rs:21:5: |
| M8 | the last title wins | rc=101 | thread 'c32_tokens' (51493136) panicked at core/tests/score_text.rs:147:5: |
| M9 | parsing stops at the first error | rc=101 | thread 'c32_last_valid_parse' (51493631) panicked at core/tests/score_text.rs:368:5: |
| M10 | the prefix keeps notes after the error | rc=101 | thread 'c32_last_valid_parse' (51494027) panicked at core/tests/score_text.rs:361:5: |
| M11 | the pickup bar is checked | rc=101 | thread 'c32_bar_checks' (51494569) panicked at core/tests/score_text.rs:21:5: |
| M12 | an ms bar is checked | rc=101 | thread 'c32_bar_checks' (51495011) panicked at core/tests/score_text.rs:21:5: |
| M13 | a message changed | rc=101 | thread 'c32_error_table' (51495449) panicked at core/tests/score_text.rs:271:9: |
| M14 | a fix changed | rc=101 | thread 'c32_error_table' (51495803) panicked at core/tests/score_text.rs:271:9: |
| M15 | span end off by one | rc=101 | thread 'c32_error_table' (51496174) panicked at core/tests/score_text.rs:271:9: |
| M16 | the 35-minute limit off | rc=101 | thread 'c32_limits' (51496548) panicked at core/tests/score_text.rs:439:5: |
| M17 | the 100000-event limit off | rc=101 | thread 'c32_limits' (51497015) panicked at core/tests/score_text.rs:447:5: |
| M18 | a panic on a rare input | rc=101 | thread 'c32_tokens' (51497458) panicked at core/src/score/text.rs:357:30: |
| M19 | a long last bar not checked | rc=101 | thread 'c32_bar_checks' (51497764) panicked at core/tests/score_text.rs:40:5: |
| M20 | errors not sorted | rc=101 | thread 'c32_fuzz_tokens' (51498266) panicked at core/tests/score_text.rs:478:5: |
| M21 | tempo floor 10 | rc=101 | thread 'c32_error_table' (51498609) panicked at core/tests/score_text.rs:40:5: |
| M22 | transpose twice accepted | rc=101 | thread 'c32_error_table' (51498957) panicked at core/tests/score_text.rs:40:5: |
| M23 | tempo marks at the same time not merged | rc=101 | thread 'c32_segments' (51499335) panicked at core/tests/score_text.rs:166:5: |
| M24 | bar 1 longer than the first full bar accepted | rc=0 |  |

M24 (bar 1 longer than the first full bar) **stayed green at first**: no test covered it. `c32_bar_checks` gained `C4/1 C4/4 | C4/1 | C4/1 |` → "Bar 1 is 5/4 long; the first full bar is 4/4." on the first `|` (column 11). Re-run: M24 fails at `score_text.rs:40` (`left: 0 right: 1`), and M11 still fails.

**Green runs (macOS, 2026-11-28):**
- fmt ok; clippy `-D warnings` ok.
- `cargo test --workspace` twice: 573 passed, 0 failed (Story 5.1 ended at 563: +10 C.32).
- deny ok.

**Review fixes (2026-11-28): red proofs re-run on the final code.** Some mutations target code the review rewrote: M4, M9, M12 and M20 became M4b, M9b, M12b and M20b, and P1 and P2 replace M11, M19 and M24, which are marked "PATTERN NOT FOUND" below. The first M20 stayed green, because a second sort still ordered the output. M20b removes that output sort and fails.

| # | Mutation | rc | First failure |
|---|---|---|---|
| P1 | bar 1 checked exactly (no pickup) | rc=101 | thread 'c32_bar_checks' (51753290) panicked at core/tests/score_text.rs:21:5: |
| P2 | a long bar 1 or last bar accepted | rc=101 | thread 'c32_bar_checks' (51753749) panicked at core/tests/score_text.rs:40:5: |
| N1 | reference is bar 2, not the most common length | rc=101 | thread 'c32_bar_checks' (51754228) panicked at core/tests/score_text.rs:40:5: |
| N2 | a bar error cuts the parse | rc=101 | thread 'c32_bar_checks' (51754715) panicked at core/tests/score_text.rs:40:5: |
| N3 | a bar with a bad token is checked | rc=101 | thread 'c32_bar_checks' (51755163) panicked at core/tests/score_text.rs:456:5: |
| N4 | empty bars counted | rc=101 | thread 'c32_bar_checks' (51755576) panicked at core/tests/score_text.rs:21:5: |
| N5 | bar check after a limit stop | rc=101 | thread 'c32_limits' (51756209) panicked at core/tests/score_text.rs:492:5: |
| N6 | decimal after a keyword gives two errors | rc=101 | thread 'c32_tokens' (51756604) panicked at core/tests/score_text.rs:40:5: |
| N7 | an empty title kept | rc=101 | thread 'c32_tokens' (51757013) panicked at core/tests/score_text.rs:150:5: |
| N8 | a lone CR is a column | rc=101 | thread 'c32_tokens' (51757395) panicked at core/tests/score_text.rs:157:5: |
| N9 | a panic on edited scores | rc=101 | thread 'c32_fuzz_edits' (51757902) panicked at core/src/score/text.rs:431:49: |
| M1 | flat adds a semitone | rc=101 | thread 'c32_tokens' (51758296) panicked at core/tests/score_text.rs:97:5: |
| M2 | octave base C0 = 0 | rc=101 |  |
| M3 | dotted x2 | rc=101 | thread 'c32_tokens' (51759228) panicked at core/tests/score_text.rs:102:5: |
| M4 | durations summed (drift) | PATTERN NOT FOUND |  |
| M5 | no new segment at a tempo change | rc=101 | thread 'c32_segments' (51759624) panicked at core/tests/score_text.rs:170:5: |
| M6 | no new segment after an ms note | rc=101 | thread 'c32_tokens' (51760082) panicked at core/tests/score_text.rs:117:5: |
| M7 | # inside a token starts a comment | rc=101 | thread 'c32_tokens' (51760586) panicked at core/tests/score_text.rs:21:5: |
| M8 | the last title wins | rc=101 | thread 'c32_tokens' (51761080) panicked at core/tests/score_text.rs:147:5: |
| M9 | parsing stops at the first error | PATTERN NOT FOUND |  |
| M10 | the prefix keeps notes after the error | rc=101 | thread 'c32_last_valid_parse' (51761603) panicked at core/tests/score_text.rs:374:5: |
| M11 | the pickup bar is checked | PATTERN NOT FOUND |  |
| M12 | an ms bar is checked | PATTERN NOT FOUND |  |
| M13 | a message changed | rc=101 | thread 'c32_error_table' (51762056) panicked at core/tests/score_text.rs:284:9: |
| M14 | a fix changed | rc=101 | thread 'c32_error_table' (51762568) panicked at core/tests/score_text.rs:284:9: |
| M15 | span end off by one | rc=101 |  |
| M16 | the 35-minute limit off | rc=101 | thread 'c32_limits' (51763558) panicked at core/tests/score_text.rs:482:5: |
| M17 | the 100000-event limit off | rc=101 | thread 'c32_limits' (51764031) panicked at core/tests/score_text.rs:498:5: |
| M18 | a panic on a rare input | rc=101 | thread 'c32_tokens' (51764523) panicked at core/src/score/text.rs:431:30: |
| M19 | a long last bar not checked | PATTERN NOT FOUND |  |
| M20 | errors not sorted | rc=0 |  |
| M21 | tempo floor 10 | rc=101 | thread 'c32_error_table' (51765504) panicked at core/tests/score_text.rs:40:5: |
| M22 | transpose twice accepted | rc=101 | thread 'c32_error_table' (51766027) panicked at core/tests/score_text.rs:40:5: |
| M23 | tempo marks at the same time not merged | rc=101 | thread 'c32_note_model' (51766428) panicked at core/tests/score_text.rs:59:5: |
| M24 | bar 1 longer than the first full bar accepted | PATTERN NOT FOUND |  |
| M4b | durations summed (drift) | rc=101 | thread 'c32_segments' (51767287) panicked at core/tests/score_text.rs:191:5: |
| M9b | parsing stops at the first error | rc=101 | thread 'c32_last_valid_parse' (51767778) panicked at core/tests/score_text.rs:381:5: |
| M12b | an ms bar is checked | rc=101 | thread 'c32_bar_checks' (51768322) panicked at core/tests/score_text.rs:21:5: |
| M20b | output errors not sorted | rc=101 | thread 'c32_fuzz_edits' (51768749) panicked at core/tests/score_text.rs:530:5: |

**Green runs after the review fixes (macOS):** fmt and clippy `-D warnings` ok; `cargo test --workspace` twice, 574 passed and 0 failed (+1 `c32_fuzz_edits`); deny ok. The proptest regression files that the mutated builds wrote were deleted.

**Deferred** (from the review): error collection is unbounded; cap it at Story 9.2 or 5.7, when the editor re-parses on every keystroke.

### Completion Notes List

- **`ocb_core::score`** (`score/mod.rs`): `Note { pitch, start_us, duration_us }` (u64 µs), `TempoMark`, `Score { title, tempo_bpm, tempos, transpose, notes }`, `MAX_SCORE_US` = 2^31 − 1 and `MAX_EVENTS` = 100 000.
- **`ocb_core::score::text`** (`score/text.rs`):
  - a per-line tokenizer: `|` splits tokens, `#` starts a comment only at a token start, the first `# title:` wins;
  - directives with the number on the same line;
  - positions in 1/64 units per tempo segment with `u128` arithmetic;
  - bar checks: pickup allowed, the reference is bar 2 or the first checkable bar after it, bar 1 must not be longer, the last bar may be shorter;
  - the error table copied from Dev Notes;
  - every item recorded with its position, so the last valid parse is cut at the first error after sorting the errors.
- **Docs:** the text score section is final (tokens, pitch convention, time, bar checks, limits, error table). The doc's example gained `|` at the line ends, because it ran two bars together; the common model sentence now says µs. README and test plan C.32 updated.
- **Not wired anywhere yet:** Story 5.7 calls the parser when a file is opened, and Epic 9's editor uses the errors.

### File List

- `app/core/src/score/mod.rs` (new)
- `app/core/src/score/text.rs` (new)
- `app/core/tests/score_text.rs` (new, C.32)
- `app/core/src/lib.rs`
- `app/README.md`
- `docs/score-format-and-mapping.md`
- `docs/test-plan.md`
- `_bmad-output/implementation-artifacts/5-2-text-score-parser.md`
- `_bmad-output/implementation-artifacts/5-1-mapping-profile-module.md` (status done)
- `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-28: story created (ready-for-dev).
- 2026-11-28: implemented (`ocb_core::score`, the text parser, C.32, docs); 24 red proofs (one weak test strengthened); status review.
- 2026-11-28: code review (1 decision, 8 patches, 1 defer) handled: the bar reference is the most common length, a bar error no longer cuts the parse, unchecked bars with bad tokens, empty bars, no bar check after a limit stop, a decimal after a keyword, an empty title, a lone CR; drift test at 10 000 notes and an edits fuzz.
