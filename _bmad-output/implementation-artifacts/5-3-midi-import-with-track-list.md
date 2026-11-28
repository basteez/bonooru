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

**Fixture:** `app/core/tests/fixtures/midi/ode.mid` (264 bytes) was written once with `OCB_WRITE_FIXTURES=1` by the test's own SMF writer. `.gitattributes` marks `app/core/tests/fixtures/midi/*.mid` as binary (`git check-attr`: `binary: set`).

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

### Completion Notes List

- **`ocb_core::score::midi`:**
  - `import(&[u8]) -> Result<MidiImport, MidiError>`;
  - `MidiImport { tracks: Vec<MidiTrack>, tempos }`;
  - `MidiTrack { name, channel (1–16), notes, tempos }`; each row carries the tempo map it was timed with, needed for format 2;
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
