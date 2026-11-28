---
baseline_commit: 256e424
---

# Story 5.6: Official-song detection

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want the app to spot official song sequences in my melody,
so that a piece doesn't accidentally trigger an in-game effect and end free play (FR-05b, R2).

Source: `epics.md` › Epic 5 › Story 5.6; FR-05b; test plan 1.8 (Spike 1.8: the game matches songs by pitch, at any tempo, so no fingering avoids one); UX-DR63. Host tests only.

## Acceptance Criteria

1. **Songs as profile data (AD-17).** The profile gains a required `[[songs]]` table: `title` (a non-empty string, unique) and `pitches` (2 to 16 sounding MIDI pitches, each inside the range). The bundled OoT profile lists the 12 official songs with their sounding pitches (see Dev Notes › Song data), each with its source tag. The Scarecrow's Song is user-defined in the game, so it is not listed (D3).
2. **Schema 2.** A required table is a shape change, so `profile::SCHEMA` becomes 2 and the bundled file says `schema = 2`. There is no 1 → 2 migration (D2): a schema-1 user copy is refused with the Story 5.1 message and the bundled default is used. The migration mechanism stays tested with a test-only step, now 1 → 2.
3. **Detection.** `compile` reports `CompileReport::songs: Vec<SongHit { title, notes }>`. Each hit is a song whose pitch sequence appears as consecutive **played** notes (in timeline order, after fit, too-short removal and the limit), at any tempo and with any fingering. `notes` holds the fit-line indexes of the affected notes. Every occurrence is reported, overlapping ones included, in order of their first note.
4. **No alternative fingering is tried** (Spike 1.8): detection never changes the fingering path or the timeline. A test proves that the timeline is identical with and without songs in the profile.
5. **Titles (UX-DR63).** Song titles live only in the profile data and in hits. No other code or copy names a game song: a source scan of `app/*/src` for the 12 titles finds them nowhere.
6. **Tests (C.36).**
   - the bundled songs: 12 of them, with their exact pitch lists;
   - the validation: an empty title, a duplicate title, 1 pitch, 17 pitches, a pitch out of range, a missing table;
   - detection: each song alone; inside a longer melody; twice; overlapping; at a slow and a fast tempo; with an alternative fingering (the same pitch on another button); split by a dropped or too-short note (not a hit); a near miss (one pitch off); a transposed melody that only matches after the fit.
   - C.30 is updated: `SCHEMA` = 2, a schema-1 copy refused, a 1 → 2 test step.
7. **Docs.** `docs/score-format-and-mapping.md` gets the `[[songs]]` shape and the detection rule. `docs/test-plan.md` gets C.36, and C.30 changes. README updates the `profile` and `pipeline` entries. The profile header lists the new `REFERENCE` tag.
8. **Green.** fmt, clippy, two workspace runs, deny and CI on three OS all pass. Every new or changed test has a red proof.

## Dev Notes

### Decisions

- **D1 Exact consecutive pitches.** The game keeps the last notes played and checks them against each song (test plan 1.8: a slow performance still triggers it). The app compares exact sounding pitches of consecutive played notes. It does not try to model rests or how long the game buffers notes.
- **D2 No migration 1 → 2.** A step would have to invent the song list: an empty one silently disables a safety warning, and the bundled one is game data that does not belong in code (AD-17). No user copy exists yet (Story 5.13 writes the first ones, already at schema 2), so refusing schema 1 loses nothing.
- **D3 Scarecrow's Song** is composed by the player, so there is nothing fixed to detect. It is documented as out of scope.
- **D4 Where.** Detection runs in `compile` on the final played line, so a note left out as too short or beyond the limit cannot be part of a hit. That matches what the controller will play.

### Song data (bundled profile; buttons from the profile's `[buttons]`: L = 74 D5, R = 77 F5, A = 81 A5, Y = 83 B5, X = 86 D6)

| Song | Switch 2 inputs | Sounding pitches |
|---|---|---|
| Zelda's Lullaby | Y X A Y X A | 83 86 81 83 86 81 |
| Epona's Song | X Y A X Y A | 86 83 81 86 83 81 |
| Saria's Song | R A Y R A Y | 77 81 83 77 81 83 |
| Sun's Song | A R X A R X | 81 77 86 81 77 86 |
| Song of Time | A L R A L R | 81 74 77 81 74 77 |
| Song of Storms | L R X L R X | 74 77 86 74 77 86 |
| Minuet of Forest | L X Y A Y A | 74 86 83 81 83 81 |
| Bolero of Fire | R L R L A R A R | 77 74 77 74 81 77 81 77 |
| Serenade of Water | L R A A Y | 74 77 81 81 83 |
| Requiem of Spirit | L R L A R L | 74 77 74 81 77 74 |
| Nocturne of Shadow | Y A A L Y A R | 83 81 81 74 83 81 77 |
| Prelude of Light | X A X A Y X | 86 81 86 81 83 86 |

Sources:
- Zelda's Lullaby is MEASURED (test plan 1.8: played in free play, matched by pitch, also with an alternative fingering).
- The other eleven are REFERENCE: games.gg, "Ocarina of Time remake songs: all 12 melodies and their inputs" (2026), whose inputs agree with the web search snippets for Song of Time, Nocturne and Prelude.
- None of the eleven has been played on the console. That check is a bench item for Epic 6 / 7 and does not block this story.

### Red proofs (minimum)

- Detection on the fit line instead of the played line (the too-short case).
- Non-consecutive matching.
- Only the first occurrence reported.
- Overlaps skipped.
- A pitch compared modulo 12.
- An empty title, a duplicate title or the pitch-count bounds not checked.
- `SCHEMA` back at 1.
- Detection changing the timeline.
- A song title in `app/*/src`.

## Tasks / Subtasks

- [x] Task 1: red-first tests (C.36, C.30 changes)
- [x] Task 2: profile schema 2 + songs + validation; bundled data
- [x] Task 3: detection in `compile`
- [x] Task 4: docs
- [x] Task 5: red proofs
- [ ] Task 6: green, push, CI

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

**Song data (research before writing, 2026-11-28).**
- A web search confirmed Zelda's Lullaby, Song of Time, Nocturne and Prelude on Switch 2.
- The games.gg page "Ocarina of Time remake songs: all 12 melodies and their inputs" (2026) gave all twelve, in agreement with those snippets. Destructoid and Zelda Dungeon refused automated fetches (403).
- Zelda's Lullaby is also MEASURED on the console (test plan 1.8). The other eleven are tagged REFERENCE: they have not been played on the console yet (a bench item for Epic 6/7).

**Schema 2.** Every test that assumed schema 1 was updated:
- C.30: the schema cases and the migration test step, now 1 → 2;
- C.31 and G.27 log lines (`schema=2`);
- the `narrow()` helpers in C.34 and C.35, which cut the songs table and add an in-range test song;
- the uncovered-pitch case in C.30.

**Found on the way.** `c36_no_titles_in_code` found "Song of Storms" as a typography sample in the hidden gallery (`gui/src/ui/gallery.rs`). It is now "Song title". `gui/tests/fonts.rs` still uses it as a glyph sample, but tests are not app copy.

**Red-first run.** C.36 before detection existed: `CompileReport` had no `songs` field (it did not compile).

**Red proofs (E4-A3).** Each mutation was applied by a scratch script, C.36 + C.30 run, and the file restored.
- S4 (pitch class instead of pitch) **stayed green at first**: no whole song fits the range an octave off. The test gained Saria's song with its B5 played as B4 (71), which is not the song. S4 then failed.
- S4 and S5 first missed their patterns after `cargo fmt`, and were re-run with the formatted text.

| # | Mutation | rc | First failure |
|---|---|---|---|
| S1 | detection on the fit line, not the played line | rc=101 | c36_detection --- FAILED; thread 'c36_detection' (52247824) panicked at core/tests/pipeline_songs.rs:228:5: |
| S2 | only the first occurrence | rc=101 | c36_detection --- FAILED; thread 'c36_detection' (52248455) panicked at core/tests/pipeline_songs.rs:168:5: |
| S3 | overlaps skipped | rc=101 | c36_detection --- FAILED; thread 'c36_detection' (52249152) panicked at core/tests/pipeline_songs.rs:168:5: |
| S6 | duplicate title accepted | rc=101 | c36_validation --- FAILED; thread 'c36_validation' (52249840) panicked at core/tests/pipeline_songs.rs:106:18: |
| S7 | pitch-count bounds not checked | rc=101 | c36_validation --- FAILED; thread 'c36_validation' (52250358) panicked at core/tests/pipeline_songs.rs:106:18: |
| S8 | SCHEMA back at 1 | rc=101 | c36_timeline_unchanged --- FAILED; c36_bundled_songs --- FAILED |
| S9 | detection changes the timeline | rc=101 | c36_timeline_unchanged --- FAILED; thread 'c36_timeline_unchanged' (52251456) panicked at core/tests/pipeline_songs.rs:248:9: |
| S10 | a song title in app code | rc=101 | c36_no_titles_in_code --- FAILED; thread 'c36_no_titles_in_code' (52252114) panicked at core/tests/pipeline_songs.rs:284:5: |
| S11 | song pitch out of range accepted | rc=101 | c36_validation --- FAILED; thread 'c36_validation' (52252640) panicked at core/tests/pipeline_songs.rs:106:18: |
| S12 | empty title accepted | rc=101 | c36_validation --- FAILED; thread 'c36_validation' (52253345) panicked at core/tests/pipeline_songs.rs:106:18: |
| S4 | pitch compared modulo 12 | rc=101 | c36_detection --- FAILED; thread 'c36_detection' (52256861) panicked at core/tests/pipeline_songs.rs:190:5: |
| S5 | non-consecutive matching | rc=101 | c36_detection --- FAILED; c36_timeline_unchanged --- FAILED |

**Green runs (macOS, 2026-11-28):**
- fmt and clippy ok.
- `cargo test --workspace` twice: 602 passed, 0 failed (+5 C.36).
- deny ok.
- Release smoke: `OCB_SMOKE ok`, and the real log has `profile loaded … schema=2 source=bundled`. The `rust-objcopy` warning is a local toolchain issue, unrelated to this story.

### Completion Notes List

- **Profile:**
  - schema 2 with a required `[[songs]]` (`Song { title, pitches }`), validated: non-empty unique titles, 2–16 pitches in range;
  - no 1 → 2 migration (D2);
  - the bundled OoT profile gains 12 songs with source tags, and the header gains the `REFERENCE` tag.
- **Pipeline:** `compile` sets `CompileReport::songs: Vec<SongHit { title, notes }>`. It holds every occurrence of a song as consecutive played notes, by first note, and never changes the timeline.
- **Docs:** the profile shape and the official-song paragraph in the score-format doc, test plan C.36 and the C.30 updates, README.
- **Not wired yet:** Story 5.9 draws the ember group in the Roll, and Story 5.10 the warning row.

### File List

- `app/profiles/oot-switch2-1.1.1.toml` (schema 2, songs, REFERENCE tag)
- `app/core/src/profile.rs`
- `app/core/src/pipeline/timing.rs`
- `app/core/src/pipeline/mod.rs`
- `app/core/tests/pipeline_songs.rs` (new, C.36)
- `app/core/tests/profile.rs`
- `app/core/tests/pipeline_compile.rs`
- `app/core/tests/pipeline_fit.rs`
- `app/services/tests/profiles.rs`
- `app/gui/tests/profile_app.rs`
- `app/gui/src/ui/gallery.rs` (neutral sample text)
- `app/README.md`
- `docs/score-format-and-mapping.md`
- `docs/test-plan.md`
- `_bmad-output/implementation-artifacts/5-6-official-song-detection.md`
- `_bmad-output/implementation-artifacts/5-5-fingering-and-timing-rules-compile-a-timeline.md` (status done)
- `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-28: story created; song data verified online (11 REFERENCE, 1 MEASURED).
- 2026-11-28: implemented (schema 2 with songs, detection in compile, C.36, docs); 12 red proofs (one weak test strengthened); status review.
