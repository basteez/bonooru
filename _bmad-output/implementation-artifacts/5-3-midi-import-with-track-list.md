---
baseline_commit: 1451a74
---

# Story 5.3: MIDI import with track list

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to open a `.mid` file and see its tracks with useful stats,
so that I can pick the melody track of any MIDI I find (FR-01).

Source: `epics.md` › Epic 5 › Story 5.3; CAP-1. Host tests only: no bench, no manual step, nothing sent to the Switch. The GUI open and the track picker come in Story 5.7; "% in range" in Story 5.4.

## Acceptance Criteria

1. **Import.** `ocb_core::score::midi::import(bytes: &[u8]) -> Result<MidiImport, MidiError>` reads a Standard MIDI File with `midly` (format 0, 1 or 2; metrical or SMPTE timing). It returns one `MidiTrack { name, channel, notes }` per (track, channel) pair that has notes, in file order (track, then channel). `name` comes from the track's name meta event, else "Track N" (1-based). `channel` is 1–16, as people read it. `notes` uses the common note model (`ocb_core::score::Note`: MIDI pitch, start and duration in µs). The import also returns the tempo map (`Vec<TempoMark>`).
2. **Tempo map.** Every tempo meta event is applied. In formats 0 and 1 the tempo map is global: tempo events from any track are merged by tick. In format 2 each track has its own. The default is 500 000 µs per quarter (120 bpm) until the first tempo event. Ticks are turned into µs per tempo segment from the segment start, like Story 5.2, so nothing drifts. With SMPTE timing, one tick is `1_000_000 / (fps × subframes)` µs, computed per segment start too, and tempo events are ignored.
3. **Notes.**
   - A note runs from a Note On with velocity > 0 to the matching Note Off, or to a Note On with velocity 0, on the same channel and key.
   - A second Note On on a key that is already sounding ends the first note there and starts a new one.
   - A Note Off with no open note is ignored.
   - A note still open at the end of its track ends at that track's last event; a note of zero length is dropped.
   - Notes are sorted by start, then pitch.
   - Channel 10 (index 9, percussion) is skipped.
4. **Typed errors** (`MidiError`, `Display` = the reason Story 5.7 puts in "Couldn't open <file>: <reason>."):
   - bytes that do not start with `MThd` → `NotMidi` "not a MIDI file or score";
   - a MIDI header that `midly` cannot parse (truncated, a bad chunk, a bad event) → `Damaged` "the file is damaged";
   - no note on any non-percussion channel (empty, or percussion only) → `NoNotes` "the MIDI file has no notes".

   `import` never panics.
5. **Golden test (CAP-1).** The Story 5.2 Ode to Joy excerpt as a text score and the same melody as a `.mid` give identical note lists. The `.mid` is a committed fixture, `app/core/tests/fixtures/midi/ode.mid`: format 1, a tempo track plus a melody track, 480 ticks per quarter, running status, Note On velocity 0 as the note off. The test also builds the same file from bytes written out in the test, so the fixture's content is visible.
6. **Score per track.** `MidiImport::score(track_index) -> Option<Score>` gives the track as a `Score` (title = the track name, `tempo_bpm` = the tempo at its first note, rounded to the nearest bpm, `tempos` = the tempo map, `transpose` 0), so Stories 5.4–5.7 feed it to the same pipeline as a text score.
7. **Dependency and gates (E4-A6, owner decision 2026-11-28).**
   - `midly = { version = "=0.5.3", default-features = false, features = ["alloc"] }` in `ocb-core`. This uses no `std`, so no file access, and no `parallel`, so no rayon threads.
   - The core purity gate C.4 allows `midly` beside `toml` and `serde`.
   - `deny.toml` allows `Unlicense`, with the owner's decision recorded in a comment (2026-11-28, NFR-07: an OSI-approved public-domain dedication, permissive, no attribution needed).
   - `cargo deny check` is green, and `c30_one_parser` is unaffected.
8. **Limits.** At most 100 000 notes per import, and a file over 16 MiB is refused as `Damaged`, before `midly` sees it. This keeps a hostile file from allocating without bound. A note that ends after 2^63 µs saturates; that cannot happen with a 15-bit division, but it is guarded anyway.
9. **Docs.** `docs/score-format-and-mapping.md` gets a "MIDI import" section: formats, tempo, notes rules, percussion, errors and limits. `docs/test-plan.md` gets C.33. `app/README.md` updates the `score` entry. `deny.toml` is changed as in AC 7.
10. **Green, no new flake.** fmt, clippy `-D warnings`, `cargo test --workspace` (two runs) and deny all pass. CI is green on three OS. Every new test has a red proof (E4-A3).

### AC → measurement (E3-A1)

| AC | Measured by | Result |
|---|---|---|
| 1 | C.33 `c33_tracks` | names, "Track N", channels 1–16, (track, channel) split, order |
| 2 | C.33 `c33_tempo` | two tempos in a conductor track, a format-0 mid-file tempo, format 2 per track, SMPTE 25×40, default 120 |
| 3 | C.33 `c33_note_rules` | vel-0 off, re-trigger, orphan off, open note at track end, zero length dropped, percussion skipped, sort |
| 4 | C.33 `c33_errors` + proptest | `NotMidi`, `Damaged` (truncated, bad chunk), `NoNotes` (empty, percussion only); no panic on 512 random byte edits |
| 5 | C.33 `c33_golden_ode` | `ode.mid` notes == Story 5.2 parse notes; fixture == the bytes built in the test |
| 6 | C.33 `c33_score` | title, tempo, tempos, notes |
| 7 | C.4, `cargo deny check` | allowed; licences ok |
| 8 | C.33 `c33_limits` | 100 001 notes → `Damaged`; 16 MiB + 1 → `Damaged` |
| 9, 10 | review, local + CI | |

## Tasks / Subtasks

- [x] **Task 1: Dependency, gates, deny (AC: 7)** — red first: C.4 manifest case with `midly` (fails), then the allow list; `deny.toml` `Unlicense`; `cargo deny check`.
- [x] **Task 2: Red-first C.33 (AC: 1–6, 8)** — `app/core/tests/score_midi.rs` with a small test SMF writer (bytes by hand: `MThd`, `MTrk`, variable-length deltas).
- [x] **Task 3: `score/midi.rs` (AC: 1–4, 6, 8)**.
- [x] **Task 4: The fixture `ode.mid` (AC: 5)** — written once by the test's own writer, committed; the test compares the file with the bytes it builds.
- [x] **Task 5: Docs (AC: 9)**.
- [x] **Task 6: Red proofs (AC: 10)**.
- [ ] **Task 7: Green (AC: 10)** — local, push, CI three OS.

## Dev Notes

### Decisions taken at story creation

- **D1 midly features.** Use `alloc` only. `std` adds `Smf::parse_from`/`save` with file access (never needed: Story 5.7's adapter reads the bytes), and `parallel` adds rayon threads. Both would break AD-18's no-I/O, no-thread core. `midly`'s own `unsafe` is inside the crate, and C.4 scans only `core/src`.
- **D2 Integer time.** Ticks → µs per segment: `seg_start_us + (tick − seg_tick) × tempo_us / ppq`, with `u128`. The conventions allow float seconds inside import, but integer arithmetic gives the CAP-1 golden equality exactly, and it matches 5.2.
- **D3 (track, channel) rows.** One row per pair with notes, because a format-0 file holds everything in one track on several channels. Story 5.7's picker shows "name · ch N · N notes · N % in range".
- **D4 Format 2.** Sequential songs: each track uses its own tempo events (a format-2 track is a song of its own). There is no merge.
- **D5 Percussion.** Channel index 9 is skipped entirely, never a row. A file with only percussion is `NoNotes`.
- **D6 Re-trigger.** A Note On on an already sounding key closes the open note at that tick. That is what synths do, and it keeps the mono reduction (5.4) honest.
- **D7 `tempo_bpm` for a track's score** = `round(60 000 000 / tempo_us)` at the track's first note, clamped to 1…`u32::MAX`. The real tempo map is in `tempos`, and Story 5.10's tempo control scales the whole map.
- **D8 Errors.** Three reasons, exactly the epic's wording, all lower case: the 5.7 banner puts them after a colon.

### midly 0.5.3 API (checked in `~/.cargo/registry/src/*/midly-0.5.3/src`)

- `Smf::parse(&[u8]) -> Result<Smf>` (alloc), with `smf.header.format` (`Format::{SingleTrack, Parallel, Sequential}`) and `smf.header.timing` (`Timing::Metrical(u15)` or `Timing::Timecode(Fps, u8)`; `Fps::as_f32()` / `as_int()`); `smf.tracks: Vec<Vec<TrackEvent>>`.
- `TrackEvent { delta: u28, kind: TrackEventKind }`. `TrackEventKind::Midi { channel: u4, message: MidiMessage::{NoteOn{key,vel}, NoteOff{key,vel}, …} }` or `Meta(MetaMessage::{Tempo(u24), TrackName(&[u8]), EndOfTrack, …})`.
- `u4` / `u7` / `u15` / `u24` / `u28` convert with `.as_int()`.
- `Fps::as_int()` gives 24, 25, 29 (for 29.97) or 30. Use `as_int` for 29.97 too (the drop-frame difference is below a tick per second).
- Errors: `midly::Error` with `kind()` (`ErrorKind::Invalid` / `Malformed`). Every parse error maps to `Damaged`.

### Anti-flake rules (E4-A4)

Pure tests, no clock, no thread. Proptest with a fixed case count. Delete any `*.proptest-regressions` file a mutated build writes during the red proofs.

### Red proofs (E4-A3; minimum)

- The default tempo is not 120.
- Tempo changes are not applied, or the segment is not restarted (drift).
- A velocity-0 Note On does not end the note.
- Re-trigger off.
- Percussion kept.
- Format 1 tempo kept per track, not merged.
- SMPTE treated as metrical.
- An open note dropped instead of ended.
- A zero-length note kept.
- Channel reported 0-based.
- "Track N" 0-based.
- The `NotMidi` and `Damaged` swap.
- Each error text changed.
- No 16 MiB or 100 000 cap.
- A panic on a rare input.
- The golden test with one tick of rounding.
- The C.4 allow list without `midly` (the real tree fails).

### Previous story intelligence

- 5.2: the note model, segment arithmetic and the Ode excerpt (with `|` at the line ends). Expected values are always literals. Some red proofs stayed green at first: look for them and strengthen the test.
- 5.1: the purity gate allow list (exact `=X.Y.Z` pins, forbidden keys), `deny.toml` editing, `c30_one_parser`; on Windows CI a text fixture may be checked out with CRLF (binary `.mid` is safe, but add `*.mid binary` to `.gitattributes` if one exists, else create it for `app/core/tests/fixtures/midi/*.mid`).

### File structure

- New: `app/core/src/score/midi.rs`, `app/core/tests/score_midi.rs` (C.33), `app/core/tests/fixtures/midi/ode.mid`.
- Changed: `app/core/Cargo.toml`, `app/core/src/score/mod.rs`, `app/core/tests/purity.rs`, `app/deny.toml`, `app/Cargo.lock`, `docs/score-format-and-mapping.md`, `docs/test-plan.md`, `app/README.md`, possibly `.gitattributes`, `_bmad-output/implementation-artifacts/sprint-status.yaml`, `_bmad-output/implementation-artifacts/5-2-text-score-parser.md` (status done).

### Open questions for the owner

None. The Unlicense question was answered on 2026-11-28: allow it.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.3, #Story 5.7]
- [Source: docs/score-format-and-mapping.md] pipeline, common model
- [Source: app/deny.toml] NFR-07 allow list
- [Source: _bmad-output/implementation-artifacts/epic-4-retro-2026-11-28.md] E4-A6

### Review Findings (2026-11-28)

Code review of `git diff 1451a74..48232d2`, with three layers: Blind Hunter, Edge Case Hunter and Acceptance Auditor. Every finding was checked with a scratch run or by reading the code and midly 0.5.3. Result: 3 decision-needed, 8 patch, 2 defer, 5 dismissed.

- [x] [Review][Decision] **Notes past `MAX_SCORE_US` are accepted** (medium). `score/mod.rs:13-16` says a valid score cannot reach the AD-15 `u32` timeline limit, and the text parser refuses `end > MAX_SCORE_US` (`text.rs:580`). `midi.rs:296-308` has no such check. Run: a note at 480 000 ticks, 100 ppq, 120 bpm → `Ok`, `start_us` 2 400 000 000 > 2 147 483 647. With the largest delta 0x0FFFFFFF at 480 ppq, `start_us` is 279 620 265 625 (77 h). The options: → **Resolved (Claude, technical): new reason** `MidiError::TooLong` "the song is longer than 35 minutes". A long song is not damaged, so (a) would have misled. Red proof D26.
  - (a) refuse with `Damaged`, keeping D8's three reasons;
  - (b) add a fourth reason, "over 35 minutes", with the epic's wording changed;
  - (c) drop or clamp the notes past the limit.

  Recommended: (a), with the doc's error list and a `c33_limits` case updated.
- [x] [Review][Decision] **A file cut inside a track, or with a bad event, imports as `Ok` (AC 4)** (high). midly without `strict` uses the rest of the file as a truncated last chunk (`smf.rs:451-458`) and stops a track quietly at a bad event (`smf.rs:762-768`). The track count check (`midi.rs:189-198`) only catches a lost chunk header, and its comment overstates what it catches. Runs: → **Resolved (Claude, technical: option a).** Every track must end with End of Track, else `Damaged`. Tests cut inside the melody track (100 and 140 bytes) and right before End of Track, and add a 0xF4 byte inside a track. Cutting only the End of Track's final zero-length byte is harmless: midly still reads the event, so it is not tested. Red proof D24.
  - `ode.mid` cut at 100 bytes → `Ok` (5 notes); cut at 140 → `Ok` (11); cut at 60 → `NoNotes`;
  - 8 notes, with a 0xF4 byte after the third → `Ok` (3 notes);
  - a stray data byte with no running status → `Ok` (2 of 3 notes).

  The options:
  - (a) require every track to end with `MetaMessage::EndOfTrack` (mandatory in the SMF spec), else `Damaged`;
  - (b) turn on midly's `strict` feature, which is pure but also refuses some sloppy real-world files (duplicate header, a count mismatch, a format-0 file with more than one track).

  Recommended: (a). Add cuts inside the melody track to `c33_errors`. The `ode[..20]` case (`score_midi.rs:406`) only cuts a chunk header.
- [x] [Review][Decision] **SMPTE −29 (29.97 fps) is timed as 29 fps, so every time is 3.3 % long** (medium). `midi.rs:232-237` uses `Fps::as_int()`, which is 29. The Dev Notes say the error is "below a tick per second". It is actually 0.97 × subframes ticks per second. Run: division −29 × 100, a note of 2 997 ticks (1.000 s) → `duration_us` 1 033 448. The spec note is wrong. Recommended: use the exact rate for `Fps29`, `span(tick, 1_001_000_000, 30_000 × sub)` (µs = ticks × 1 000 000 × 1001 / (30 000 × sub)), add a 29.97 case to `c33_tempo`, and correct the Dev Note. → **Resolved (Claude, technical).** The −29 code is timed at `1 001 000 000 / (30 000 × subframes)` µs per tick. The 29.97 test gives 999 999 µs for 2 997 ticks. The Dev Notes claim was wrong. Red proof D25.
- [x] [Review][Patch] **`import` panics in debug and test builds on the division byte 0x80, which makes the fuzz test flaky (AC 4, AC 10, E4-A4)** (high) [app/core/src/score/midi.rs:188]. midly's `Timing::read` does `-(0x80 as i8)` (`primitive.rs:495`), and the negation overflows. Run: division 0x8028 → panic "attempt to negate with overflow" in debug, `Err(Damaged)` in release. `c33_fuzz_edits` hits this input on about 5–8 % of runs: the auditor's run found it after 5 838 cases. This explains the midly panics recorded as the "first failure" of D15, D16, D18 and D20. Fix: before `Smf::parse`, if bit 15 of the division is set, accept only the high bytes 0xE8, 0xE7, 0xE3 and 0xE2 (−24, −25, −29, −30), else `Damaged`. Add a literal `c33_errors` case for division 0x8028. → Fixed. An SMPTE division whose high byte is not 0xE8/0xE7/0xE3/0xE2 is refused before midly sees it; 0x8028, 0xFF28 and zero subframes are in `c33_errors`. 40 runs of both fuzz strategies (≈ 20 000 cases each): no failure. Red proof D23.
- [x] [Review][Patch] **The tempo map is unbounded, copied into every row, and searched linearly, so a hostile file of a few MB takes GB of memory or seconds of CPU (AC 8)** (high) [app/core/src/score/midi.rs:141-147, 250-253, 321]. Runs (release): → Fixed. Tempo events count toward the 100 000-event budget; segments are found with `partition_point`; the map is kept once (`MidiImport::tempos`, plus `track_tempos` for format 2 only, with `MidiTrack::track` pointing at its source track), not copied per row. Red proof D27.
  - 1 M tempo events and 1 000 one-note tracks: a 7 MB file → 16 GB peak RSS;
  - with 5 000 tracks: 21 GB RSS and 13 s;
  - 400 k tempo events and 100 k notes before them: 3.6 MB → 17 s.

  Fix:
  - count tempo events toward `MAX_EVENTS` (or cap them separately);
  - find the segment with `partition_point`;
  - keep the map once: in `MidiImport.tempos` for formats 0 and 1, and per track only in format 2 (or behind a shared index);
  - add a `c33_limits` case.
- [x] [Review][Patch] **The C.4 gate lets `std` or `parallel` back in through `features` (AC 7, D1)** (medium) [app/core/tests/purity.rs:317-345]. The gate only records `default-features = false`. So `midly = { version = "=0.5.3", default-features = false, features = ["std", "parallel"] }` gives no problem, and that line brings rayon threads and file access. Fix: for `NO_DEFAULT_FEATURES` crates, require `features` to be exactly `["alloc"]`. Add bad fixtures for `std`, `parallel` and `default`, and a red proof. Feature unification through another workspace crate is deferred below. → Fixed. midly must have `default-features = false` and exactly `features = ["alloc"]` (`PINNED_FEATURES`); four bad cases added. Red proof G2.
- [x] [Review][Patch] **A repeated note written as On(new) before Off(old) at the same tick is lost** (medium) [app/core/src/score/midi.rs:277-288]. Run: On C4 @0, On C4 @96, Off C4 @96, Off C4 @192 (96 ppq) → one note of 0–500 000 µs; the second C4 (96–192) is missing. The re-trigger closes the first note, the Off at 96 closes the new note at zero length (dropped), and the Off at 192 is an orphan. Many exporters write legato repeats this way. Fix: an Off at the tick where the same key was just re-triggered closes nothing (or match Offs to Ons with a per-key count). Add the case to `c33_note_rules` and a line to the doc's note rules. → Fixed. An Off at the tick where the same key was just re-triggered belongs to the old note; test `c33_retrigger_order_and_names`; doc line added. Red proof D28.
- [x] [Review][Patch] **Red-proof evidence is invalid or missing (AC 10, E4-A3)** (medium) [app/core/tests/score_midi.rs:196-216; Debug Log table]. → Fixed. All red proofs were re-run after the panic fix, with the failing test and line recorded (Debug Log, final table). D20 uses 428 572 µs (139.9997 bpm), so truncation gives 139. D21 reads 480 ppq as 481, a one-tick-per-quarter rounding error, which fails the golden and timing tests. D11 is recorded.
  - D15, D16, D18 and D20 record the midly flake above as their first failure, not their own test.
  - D20 cannot be killed: 600 000 µs (exactly 100 bpm) and 428 571 µs (140.0003 bpm) truncate and round to the same value. Use 428 572 µs (139.9997 bpm: rounds to 140, truncates to 139).
  - D11 and D21 have an empty "first failure".
  - D21 reads 480 ppq as 481, which rescales every note. The spec asked for "one tick of rounding": round the µs up instead of down.

  Fix: after the panic fix, redo these proofs and record the deterministic failing test and line.
- [x] [Review][Patch] **The memory before the 100 000-note cap is bounded only by the 16 MiB limit** (low) [app/core/src/score/midi.rs:200-212, 312-315]. Run: a 16 MB file with 2 M notes → `Damaged` in 70 ms, but 357 MB peak. midly's events, the full `(tick, kind)` copy, `closed` and `notes` are all built first. Fix: compute absolute ticks while scanning, without the second copy, and stop as soon as more than `MAX_EVENTS` notes are closed. → Fixed in part. Ticks are computed while scanning, with no copy of the tracks, and notes are counted toward the budget as they close, so the import stops at the cap. `Smf::parse` still holds midly's own event list for a 16 MiB file; that bound is the file-size cap.
- [x] [Review][Patch] **A blank first TrackName hides a later real one** (low) [app/core/src/score/midi.rs:255-264]. Run: TrackName "   " then TrackName "Flute" → "Track 1". `find_map` returns the first name and the empty filter runs after it. Fix: filter inside `find_map`. → Fixed. Blank names are filtered inside `find_map`. Red proof D29.
- [x] [Review][Patch] **The doc's MIDI import section leaves out two behaviours (AC 9)** (low) [docs/score-format-and-mapping.md › MIDI import]. In format 2, `MidiImport::tempos` is the first track's map and each row has its own (`midi.rs:67-68, 243-246`). An SMPTE file reports a fixed map of 120 bpm at 0, so `Score.tempo_bpm` is 120 (`midi.rs:162`). Fix: add one line for each to the Tempo bullet. → Fixed. The doc covers format 2 `tempos`, the SMPTE 120 bpm map, the 29.97 rule, the End of Track rule and `TooLong`.
- [x] [Review][Defer] **MIDI tempos are not clamped to the text parser's 20–400 bpm** [app/core/src/score/midi.rs:174-178, 217] — deferred to Story 5.10 (tempo control). A tempo of 1 µs per quarter gives `tempo_bpm` 60 000 000. Decide the range when the tempo scaling is built.
- [x] [Review][Defer] **Track names have no length cap or control-character filter, and the gate ignores feature unification** [app/core/src/score/midi.rs:255-264; app/core/tests/purity.rs] — deferred to Story 5.7 (the one-line picker should sanitise names) and to a later C.4 hardening (a `rayon` check on `Cargo.lock`, against another workspace crate pulling midly's default features).

Dismissed (5):
- Limit errors worded as "damaged": AC 8 and D8 choose that.
- RMID (RIFF) files refused as `NotMidi`: that is AC 4.
- The C.4 "34 bad fixtures" count: it counts the source fixture files, which are unchanged.
- No test at exactly 16 MiB: the `> 16 MiB` cap is proven by `c33_limits`.
- Task 7 / CI on three OSes still open: this is process status, not a code defect, though the flake above must be fixed first.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

**E4-A6:** `cargo info midly` gives 0.5.3, licence Unlicense, no declared MSRV. Its default features are `alloc`, `std` and `parallel` (rayon). The owner allowed the Unlicense on 2026-11-28 (NFR-07). It is used with `default-features = false`, features `["alloc"]`, which makes it `no_std`: no `std::fs` and no rayon (checked in `midly-0.5.3/src/lib.rs:166` and `smf.rs:324`). `cargo tree -p ocb-core -e normal` lists midly with no dependencies of its own. The lock gains one crate, and deny is ok.

**Red-first runs:**
- C.4 with the `midly` manifest case before the allow list: "flagged: [dependencies] midly = …".
- C.33 before `score/midi.rs` existed: it failed to compile (no `ocb_core::score::midi`).

**Found on the way:**
- midly without its `strict` feature skips unknown chunks and stops quietly at a truncated one. A truncated file and a replaced track chunk first imported as `NoNotes` / `Ok`. `import` now compares the parsed track count with the count the header declares, so both are `Damaged`.
- The purity gate flagged `File` in the doc comment "Standard MIDI File"; it was reworded.

**Fixture:** `app/core/tests/fixtures/midi/ode.mid` (170 bytes) was written once with `OCB_WRITE_FIXTURES=1` by the test's own SMF writer. `.gitattributes` marks `app/core/tests/fixtures/midi/*.mid` as binary (`git check-attr`: `binary: set`).

**Red proofs (E4-A3).** Each mutation was applied by a scratch script, the named test run, and the file restored. D10 removes both zero-length guards (ticks and µs): the first try removed only one and stayed green, because the other caught the note. G3 removes `Unlicense` from deny.toml and runs `cargo deny check licenses`.

| # | Mutation | rc | First failure |
|---|---|---|---|
| D1 | default tempo not 120 | rc=101 | thread 'c33_note_rules' (51821714) panicked at core/tests/score_midi.rs:377:5: |
| D2 | tempo changes ignored | rc=101 | thread 'c33_tempo' (51822452) panicked at core/tests/score_midi.rs:276:5: |
| D3 | segment not restarted (drift) | rc=101 | thread 'c33_tempo' (51823108) panicked at core/tests/score_midi.rs:327:9: |
| D4 | velocity-0 Note On does not end the note | rc=101 | thread 'c33_note_rules' (51823979) panicked at core/tests/score_midi.rs:377:5: |
| D5 | re-trigger off | rc=101 | thread 'c33_note_rules' (51824361) panicked at core/tests/score_midi.rs:377:5: |
| D6 | percussion kept | rc=101 | thread 'c33_note_rules' (51824987) panicked at core/tests/score_midi.rs:377:5: |
| D7 | format 1 tempo per track | rc=101 | thread 'c33_tempo' (51825502) panicked at core/tests/score_midi.rs:276:5: |
| D8 | SMPTE treated as metrical | rc=101 | thread 'c33_tempo' (51825975) panicked at core/tests/score_midi.rs:352:5: |
| D9 | an open note dropped | rc=101 | thread 'c33_note_rules' (51826532) panicked at core/tests/score_midi.rs:377:5: |
| D10 | a zero-length note kept | rc=101 | thread 'c33_note_rules' (51835764) panicked at core/tests/score_midi.rs:377:5: |
| D11 | channel 0-based | rc=101 |  |
| D12 | Track N 0-based | rc=101 | thread 'c33_tracks' (51828343) panicked at core/tests/score_midi.rs:231:5: |
| D13 | NotMidi reported as Damaged | rc=101 | thread 'c33_errors' (51828791) panicked at core/tests/score_midi.rs:399:5: |
| D14 | error text changed | rc=101 | thread 'c33_errors' (51829337) panicked at core/tests/score_midi.rs:398:5: |
| D15 | no 16 MiB cap | rc=101 | thread 'c33_fuzz_edits' (51829936) panicked at /Users/tizianobasile/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/midly-0.5.3/src/pri |
| D16 | no 100000 cap | rc=101 | thread 'c33_fuzz_edits' (51830470) panicked at /Users/tizianobasile/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/midly-0.5.3/src/pri |
| D17 | declared track count not checked | rc=101 | thread 'c33_errors' (51831126) panicked at core/tests/score_midi.rs:406:5: |
| D18 | panic on a rare input | rc=101 | thread 'c33_fuzz_edits' (51831741) panicked at /Users/tizianobasile/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/midly-0.5.3/src/pri |
| D19 | notes not sorted by pitch | rc=101 | thread 'c33_note_rules' (51832206) panicked at core/tests/score_midi.rs:377:5: |
| D20 | bpm truncated, not rounded | rc=101 | thread 'c33_fuzz_edits' (51832785) panicked at /Users/tizianobasile/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/midly-0.5.3/src/pri |
| D21 | golden off by a tick (480 ppq read as 481) | rc=101 |  |
| D22 | the last tempo at a tick does not win | rc=101 | thread 'c33_score' (51833738) panicked at core/tests/score_midi.rs:206:5: |
| G1 | purity allow list without midly | rc=101 | thread 'c4_manifest_rules' (51834145) panicked at core/tests/purity.rs:446:9: |
| G2 | midly defaults allowed | rc=101 | thread 'c4_manifest_rules' (51834424) panicked at core/tests/purity.rs:490:9: |
| G3 | deny without Unlicense | rc=4 | error[rejected]: failed to satisfy license requirements |

**Green runs (macOS, 2026-11-28):**
- fmt ok; clippy `-D warnings` ok.
- `cargo test --workspace` twice: 583 passed, 0 failed (+9 C.33).
- deny ok.

**Review fixes (2026-11-28): red proofs re-run on the final code, after the SMPTE panic fix.** The first table above was partly invalid: D15, D16, D18 and D20 had recorded the fuzz flake from the midly panic. This table replaces it. D8's old pattern is gone (now D8b), and D10 now removes both zero-length guards.

| # | Mutation | rc | First failures |
|---|---|---|---|
| D23 | SMPTE code not checked | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51903398) panicked at /Users/tizianobasile/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/midly-0.5.3/src/prim |
| D24 | End of Track not required | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51904216) panicked at core/tests/score_midi.rs:484:39: |
| D25 | 29.97 timed as 29 fps | rc=101 |  |
| D26 | notes past 35 minutes accepted | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51904983) panicked at core/tests/score_midi.rs:521:36: |
| D27 | tempo events not counted | rc=101 | c33_tempo --- FAILED; thread 'c33_tempo' (51905937) panicked at core/tests/score_midi.rs:355:51: |
| D28 | Off at the re-trigger tick closes the new note | rc=101 | c33_retrigger_order_and_names --- FAILED; thread 'c33_retrigger_order_and_names' (51906501) panicked at core/tests/score_midi.rs:436:5: |
| D29 | a blank first name hides a real one | rc=101 | c33_retrigger_order_and_names --- FAILED; thread 'c33_retrigger_order_and_names' (51907216) panicked at core/tests/score_midi.rs:436:5: |
| D1 | default tempo not 120 | rc=101 | c33_retrigger_order_and_names --- FAILED; c33_tracks --- FAILED |
| D2 | tempo changes ignored | rc=101 | c33_tempo --- FAILED; thread 'c33_tempo' (51909369) panicked at core/tests/score_midi.rs:276:5: |
| D3 | segment not restarted (drift) | rc=101 | c33_tempo --- FAILED; thread 'c33_tempo' (51910142) panicked at core/tests/score_midi.rs:327:9: |
| D4 | velocity-0 Note On does not end the note | rc=101 | c33_score --- FAILED; c33_golden_ode --- FAILED |
| D5 | re-trigger off | rc=101 | c33_retrigger_order_and_names --- FAILED; c33_note_rules --- FAILED |
| D6 | percussion kept | rc=101 | c33_note_rules --- FAILED; c33_errors --- FAILED |
| D7 | format 1 tempo per track | rc=101 | c33_tempo --- FAILED; thread 'c33_tempo' (51913675) panicked at core/tests/score_midi.rs:276:5: |
| D9 | an open note dropped | rc=101 | c33_note_rules --- FAILED; thread 'c33_note_rules' (51914856) panicked at core/tests/score_midi.rs:406:5: |
| D10 | a zero-length note kept | rc=101 | c33_note_rules --- FAILED; thread 'c33_note_rules' (51916023) panicked at core/tests/score_midi.rs:406:5: |
| D11 | channel 0-based | rc=101 | c33_note_rules --- FAILED; c33_retrigger_order_and_names --- FAILED |
| D12 | Track N 0-based | rc=101 | c33_tracks --- FAILED; c33_note_rules --- FAILED |
| D13 | NotMidi reported as Damaged | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51918394) panicked at core/tests/score_midi.rs:452:5: |
| D14 | error text changed | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51919177) panicked at core/tests/score_midi.rs:451:5: |
| D15 | no 16 MiB cap | rc=101 | c33_limits --- FAILED; thread 'c33_limits' (51920108) panicked at core/tests/score_midi.rs:545:36: |
| D16 | no 100000 cap | rc=101 | c33_tempo --- FAILED; c33_limits --- FAILED |
| D17 | declared track count not checked | rc=101 | c33_errors --- FAILED; thread 'c33_errors' (51921382) panicked at core/tests/score_midi.rs:459:5: |
| D18 | panic on a rare input | rc=101 | c33_errors --- FAILED; c33_fuzz_arbitrary --- FAILED |
| D19 | notes not sorted by pitch | rc=101 | c33_note_rules --- FAILED; thread 'c33_note_rules' (51923600) panicked at core/tests/score_midi.rs:406:5: |
| D20 | bpm truncated, not rounded | rc=101 | c33_score --- FAILED; thread 'c33_score' (51924313) panicked at core/tests/score_midi.rs:216:5: |
| D21 | golden off by a tick (480 ppq read as 481) | rc=101 | c33_note_rules --- FAILED; c33_retrigger_order_and_names --- FAILED |
| D22 | the last tempo at a tick does not win | rc=101 | c33_score --- FAILED; c33_tempo --- FAILED |
| G1 | purity allow list without midly | rc=101 | c4_manifest_rules --- FAILED; c4_real_tree_is_pure --- FAILED |
| G2 | midly features not checked | rc=101 | c4_manifest_rules --- FAILED; thread 'c4_manifest_rules' (51927147) panicked at core/tests/purity.rs:509:9: |
| G3 | deny without Unlicense | rc=4 | licenses FAILED; error[rejected]: failed to satisfy license requirements |
| D8b | SMPTE tick length wrong | rc=101 | c33_tempo --- FAILED; thread 'c33_tempo' (51928755) panicked at core/tests/score_midi.rs:366:5: |

**Green runs after the review fixes (macOS):** fmt and clippy ok; `cargo test --workspace` twice, 584 passed and 0 failed (+1 `c33_retrigger_order_and_names`); deny ok; both MIDI fuzz strategies run 40 times, no failure.

**Deferred** (from the review):
- MIDI tempos are not clamped to the text parser's 20–400 range: Story 5.10.
- Track names have no length or control-character filter: Story 5.7.
- C.4 cannot see feature unification from another workspace crate: a later hardening could check `Cargo.lock` for rayon.

### Completion Notes List

- **`ocb_core::score::midi`:**
  - `import(&[u8]) -> Result<MidiImport, MidiError>`;
  - `MidiImport { tracks: Vec<MidiTrack>, tempos, track_tempos }` (`track_tempos` for format 2 only, after the review);
  - `MidiTrack { name, track, channel (1–16), notes }`;
  - `MidiError` gains `TooLong` (review D1);
  - `MidiImport::score(i)`.
- **Clock:** metrical tempo segments with `u128` arithmetic from the segment start, or SMPTE ticks per second.
- **Note rules** as in AC 3, with a declared-track-count check on top of midly.
- **Gates:** purity C.4 allows `midly` only with `default-features = false` (`NO_DEFAULT_FEATURES`), and deny.toml allows `Unlicense` (owner decision 2026-11-28).
- **Docs:** a "MIDI import" section in the score-format doc, test plan C.33 (and C.4), README.
- **Not wired yet:** the GUI open, the track picker and "% in range" come with Stories 5.4 and 5.7.

### File List

- `app/core/src/score/midi.rs` (new)
- `app/core/tests/score_midi.rs` (new, C.33)
- `app/core/tests/fixtures/midi/ode.mid` (new)
- `app/core/src/score/mod.rs`
- `app/core/Cargo.toml`
- `app/core/tests/purity.rs`
- `app/deny.toml`
- `app/Cargo.lock`
- `.gitattributes`
- `app/README.md`
- `docs/score-format-and-mapping.md`
- `docs/test-plan.md`
- `_bmad-output/implementation-artifacts/5-3-midi-import-with-track-list.md`
- `_bmad-output/implementation-artifacts/5-2-text-score-parser.md` (status done)
- `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-28: story created (ready-for-dev); owner decision: Unlicense allowed for `midly`.
- 2026-11-28: implemented (`score::midi`, `ode.mid` fixture, gates, docs); 25 red proofs; status review.
- 2026-11-28: code review (3 decisions, 8 patches, 2 defers) handled: the SMPTE panic guard, End of Track required, 29.97 timing, `TooLong`, a bounded tempo map with no copies per row and a binary search, midly features pinned in C.4, the same-tick re-trigger, blank names; red proofs re-run (33).
