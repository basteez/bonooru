---
baseline_commit: 66027dc
---

# Story 7.1: Timeline export and measurement tooling

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to export the exact timeline of a song and compare it with a recording,
so that every timing test has a ground truth and a repeatable analysis.

Source:
- `epics.md` › Epic 7, Story 7.1 (FR-05c, AD-15, NFR-04; feeds T.1–T.5 in Stories 7.2 and 7.3).
- `ARCHITECTURE-SPINE.md` › AD-15 (the timeline is the app↔device contract; timeline export CSV `t_us`, pitch, fingering as the M7 ground truth) and Q4 (NFR-04 restated: IOI error p95 ≤ 1 frame, max ≤ 1.5 frames, drift < 1 frame over 5 min).
- Epic 6 retrospective `epic-6-retro-2026-12-18.md` actions E6-A1..A5 (this story takes E6-A4, see D8; E6-A3 moved to Story 7.1b by owner decision on 2026-12-21, see AC 9).
- Story 7.0 (branch `story/7-0-bench-spike-reproduce-the-dropped-notes-issue-80`, parked in-progress by the owner, Part B bench runs incomplete): context only. Its D1 says "an `ocb-dev` flag for the export is Story 7.1's job"; its D8 hands E6-A4 to 7.1. **7.1 does not depend on 7.0's results and contains no fix for issue #80.**

## Acceptance Criteria

1. **Export (FR-05c, AD-15).** **Given** a text score (an `app/examples/*.txt` or a test piece), **when** the owner runs `ocb-dev export <score.txt> [options]` (no port, no hardware), **then** it writes the timeline the app would send for the same score and settings, in the existing `Timeline::to_csv` format: `# start_lead_us:`, `t_us,state` rows, and one `# note <index> pitch <midi> <button>/<dpad>/<stick>` line before each press row (so `t_us`, pitch and fingering per event). The file plays unchanged with `ocb-dev <port> <file>`. Not user-facing: no GUI action (D1).
2. **Same timeline as the app (no drift between tools).** The score → timeline path used by the app (`gui/src/song.rs` `build_with`: tempo scaling, `mono`, `fit`, `compile`; `from_cursor` for a cursor start) lives in `ocb-core` and both the app and `ocb-dev export` call it (D2). A test proves that for every bundled example and every test piece, at tempo 100 % / Auto transpose and at one non-default setting (tempo 80 %, transpose +1 or the nearest valid), `ocb-dev export` output equals the CSV of the app's compiled timeline byte for byte. Existing goldens (`reference.timeline.csv`, `reference-1min.timeline.csv`, C.35, C.53) do not change.
3. **Export options and errors.** Options: `--profile <path>` (default: the bundled `app/profiles/oot-switch2-1.1.1.toml`), `--tempo <pct>` (50..=150, step 5, as the app; changed at review #1, owner decision: any whole % in 50..=150, as the app's BPM field gives through `song::pct_for`), `--transpose <n|auto>`, `--from-ms <ms>` (cursor start, as `from_cursor`; review #1 added `--from-us <us>`, the app's cursor unit), `-o <out.csv>` (default stdout). A header comment line names the score file, profile source, settings and `APP_VERSION`. A summary goes to stderr: notes played, too short, re-pressed, dropped, beyond limit, official songs found, duration. Bad input (unreadable file, parse error, unknown option, out-of-range tempo, cursor after the last note) exits 2 with a one-line message; `ocb-dev` with a port keeps working exactly as today (C.35 and the `ocb-dev` tests stay green).
4. **Analysis script.** **Given** a WAV recording of the console audio and the exported CSV, **when** `uv run spikes/timing/analyse_timing.py REC.wav TIMELINE.csv` runs, **then** it detects the onset of every scheduled note (per-pitch tone envelopes, D4), aligns on the first matched note, and reports: IOI error p95, max and σ in ms and in frames (16.67 ms); drift as the slope of cumulative error vs time (ms per minute) and the total over the piece in frames; missed notes (index, pitch, scheduled time) and extra onsets; the pass/fail lines against NFR-04 (p95 ≤ 1 frame, max ≤ 1.5 frames, drift < 1 frame over the piece). Output: a Markdown report and a per-note CSV next to the WAV in `spikes/recordings/` (git-ignored). Exit 0 when the analysis ran (pass or fail is in the report), 2 on bad input.
5. **Recording helper.** `uv run spikes/timing/analyse_timing.py --record OUT.wav` records the Mac microphone (the `listen_trial.py` recorder backends, `--backend sounddevice|ffmpeg`, `--device`) until Enter or Ctrl+C, while the owner plays the timeline with `ocb-dev` in another terminal, then runs the analysis if a CSV is given. Recordings only under `spikes/recordings/` (git-ignored); the script refuses an output path inside the repo but outside `spikes/recordings/`.
6. **Analysis tests (synthetic audio, no microphone).** `spikes/timing/test_analyse_timing.py` builds WAVs from an exported CSV (sine tones at the scheduled pitches, fixed latency, known jitter per note, a known linear drift, one deleted note, one extra attack, noise) and asserts the reported p95/max/σ, drift, missed and extra within stated tolerances; one case with ~70 ms notes (short-note detection); one with a CSV parsed from a real `ocb-dev export` of the metronome piece. Red proof per D9.
7. **Test pieces.** **Given** the story is done, **then** these text scores exist in `app/core/tests/fixtures/scores/` with committed goldens and core tests (C.54+): `metronome-120.txt` (120 BPM, 8ths then 16ths, about 60 s, rotating pitches, D5), the existing 1-minute reference piece `reference-1min.txt` (unchanged), and `timing-5min.txt` (about 5 minutes, public-domain or original material, D5). Each: parses with no error, auto shift 0, no official song, nothing too short, nothing re-pressed unless intended, golden `*.timeline.csv` equal to `ocb-dev export` output (`OCB_WRITE_FIXTURES=1` to rewrite). The debug-build GPIO toggle per scheduled event stays optional and is not done here (no logic analyser).
8. **E6-A4: macOS CI timeouts from data.** The macOS job durations of recent `app.yml` runs (at least the last 30 runs or 14 days, whichever is more) are measured per job and per step. Each cancelled or slow macOS job is classified as "no runner" (queued: no runner name, no step started, or start minus creation beyond the queue time), "concurrency" (cancelled by a newer push of the same ref, `cancel-in-progress`), or "slow" (a step ran long). The table and the cause go into `docs/test-plan.md` (new section "CI job durations (E6-A4)"), and `app.yml` gets job-level `timeout-minutes` for `app (macos-latest)` and `probe-artifacts` (and step-level where justified) set from the data (for example p95 of successful macOS durations × 1.5, rounded up), with a comment citing the numbers. The existing 15-minute step timeout on the red-proof self-test is kept or changed only with data.
9. **Moved to Story 7.1b (owner decision 2026-12-21), not part of this story's scope.** Original text kept for the hand-off: **E6-A3: one wait helper for GUI test rigs, as a gate.** A shared helper in `app/gui/tests/common/` (module `wait`) that always advances the fake clock on every iteration while it waits for a condition (the `countdown_app.rs` `advance_ui`/`pump` pattern), bounded by an iteration budget with the real-time limit only as a last-resort cap; a separately named helper for the few waits on a real thread with no clock (the log-thread marker flush, a held worker), each with its reason. Every GUI test rig that waits (`confirm_app`, `countdown_app`, `endcard_app`, `firmware_app`, `interrupt_app` and any other found by the gate) uses them; `g57_play_and_song_close_the_banner` (flaked on macOS CI on 2026-12-18, passed on rerun) is among the migrated tests. A source-check test (G.60, `app/gui/tests/wait_gate.rs`, runs in `cargo test` so it is in CI) fails when a file in `app/gui/tests/` outside `common/wait.rs` contains `thread::sleep`, `Instant::now`, `.elapsed()` or a `loop`/`while` around them; red proof per D9.
10. **No regressions.** `cargo fmt --check`, `cargo test --locked --workspace`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo build --locked --release` (app and `ocb-dev`) green; no new crates.io dependency in `app/` (E5-A2; Python deps of the script via the `uv` header only: numpy, plus sounddevice optional as in `listen_trial.py`); `app/Cargo.lock` unchanged unless a path dependency moves (record it).
11. **Manual (H.52, Mac + Switch 2 + OoT, environment in `docs/test-plan.md` › Test environment).** The owner (or the coordinator with the Mac microphone) exports the metronome piece, plays it with `ocb-dev`, records it with the helper, and runs the analysis; then the same for `reference-1min.txt`. Pass for this story = the tooling works end to end (report produced, notes matched, numbers plausible, any silent notes listed by index), **not** the NFR-04 verdict (that is T.1 in Story 7.2). Results go into the H.52 row; recordings stay in `spikes/recordings/`. *(Changed at review #3, owner decision 2026-12-21: while issue #85 is open, the H.52 bench run uses `reference-1min.txt` only, not the metronome piece: `metronome-120` is legato from START to END and the game cuts the hold after about 6.5 s. The metronome run moves to Story 7.1c, the #85 fix, whose AC is that run.)*

## Tasks / Subtasks

- [x] 1. Move the score → timeline build into `ocb-core` (AC 2)
  - [x] 1.1 Add `ocb_core::pipeline::build` (name it to fit the module, e.g. `pipeline::build(&Score, BuildSettings { tempo_pct, transpose: Option<i8> }, &Profile) -> Built { score, fit, compiled }`) holding today's `build_with` logic; move `scale_score` (and its helpers `scale_us`, `bpm_for`) from `gui/src/song.rs` to core next to it; add `pipeline::from_cursor(&Fit, from_us, &Profile) -> Option<Compiled>` with today's `from_cursor` body.
  - [x] 1.2 `gui/src/song.rs`: `build_with` and `from_cursor` call the core functions; keep `pub use` re-exports for `scale_score` so `gui/tests/song_model.rs` and callers compile unchanged. Behaviour-preserving: all GUI and core tests green with no test edits.
  - [x] 1.3 Core purity gate (C.4, `core/tests/purity.rs`) still green.
- [x] 2. `ocb-dev export` (AC 1, 3)
  - [x] 2.1 New module `app/tools/ocb-dev/src/export.rs` (argument parsing, read score, `text::parse`, profile load via `ocb_core::profile`, the core build, `to_csv`, header line, summary). Bundled profile: `include_str!("../../../profiles/oot-switch2-1.1.1.toml")`.
  - [x] 2.2 `main.rs`: `ocb-dev export …` dispatches before the `<port> <what>` path; update `USAGE` and `app/tools/ocb-dev/README.md`.
  - [x] 2.3 Tests `app/tools/ocb-dev/tests/export.rs` (C.54): every example and test piece exports and re-parses with `timeline::parse`; header and summary; each error case exits 2; option ranges.
  - [x] 2.4 Equality with the app (AC 2): a test in `app/gui/tests/` without a harness (e.g. `song_export.rs`, G.61) that compiles each example through `song::example`/`build_with` and compares `to_csv()` with `ocb_dev::export` output for the same inputs (`ocb-dev` as a dev-dependency of `ocb-app` by path; check the "ocb-sim never ships" CI step still passes: `ocb-dev` must not enter the normal graph). If a dev-dependency on `ocb-dev` is unwanted, compare both against the core function and a committed golden instead; record the choice.
- [x] 3. Test pieces (AC 7)
  - [x] 3.1 `metronome-120.txt`, `timing-5min.txt` in `app/core/tests/fixtures/scores/` with header comments (title, purpose, source/licence).
  - [x] 3.2 Goldens `*.timeline.csv` and core tests (C.55, C.56) in `core/tests/pipeline_compile.rs` next to `c53_reference_1min_golden`: parse clean, shift 0, no song, nothing too short, golden equal (`OCB_WRITE_FIXTURES=1`).
- [x] 4. Analysis script and recorder (AC 4, 5, 6)
  - [x] 4.1 `spikes/timing/analyse_timing.py` (uv script header, MIT SPDX line, Python ≥ 3.10, numpy; sounddevice optional). Reuse `listen_trial.py` DSP through its loader pattern (`_load`): `bandpass`, `tone_env_db`, `half_crossing`, `expected_hz`, `read_wav`, `make_recorder`, `count_reattacks`. CSV reader for the `to_csv` format (`# note` lines give index, pitch, fingering; the next row's `t_us` is the press time).
  - [x] 4.2 `spikes/timing/test_analyse_timing.py` (pytest, synthetic only).
  - [x] 4.3 `spikes/README.md` index rows; a short `spikes/timing/README.md` with the commands.
- [x] 5. E6-A4 macOS CI timing (AC 8)
  - [x] 5.1 Collect: `gh run list --workflow app.yml --limit 60 --json databaseId,headBranch,event,conclusion,createdAt,updatedAt`; per run `gh api repos/basteez/bonooru/actions/runs/<id>/jobs` (fields `name`, `conclusion`, `created_at`, `started_at`, `completed_at`, `runner_name`, `steps[].name/started_at/completed_at/conclusion`). Save the raw JSON under `spikes/recordings/ci/` (git-ignored) or the scratch dir; commit only the summary table.
  - [x] 5.2 Classify every non-success macOS job (D8). Table in `docs/test-plan.md` › "CI job durations (E6-A4)": per job, successful duration p50/p95/max, cancellations by cause, the slowest steps.
  - [x] 5.3 `app.yml`: job-level `timeout-minutes` from the data, with a comment citing the table; update the header comment.
- [ ] 6. E6-A3 wait helper and gate (AC 9). **Moved to Story 7.1b (owner decision 2026-12-21); see the hand-off note in the Dev Agent Record.**
  - [ ] 6.1 `app/gui/tests/common/wait.rs` (+ `mod wait;` in `common/mod.rs`): a `Pump`-style helper taking the rig's step closure (advance fake clock(s), catch up the fake controller, `h.step()`), the condition, a `what` label and a diagnostic closure for the panic message; an iteration budget (computed from the fake-clock time the condition can need) and a generous real-time cap; plus `wait::real_thread(what, f)` for the log flush / held worker cases.
  - [ ] 6.2 Migrate every rig wait (search `thread::sleep`, `Instant::now`, `.elapsed()` in `app/gui/tests/*.rs`, not `common/`). Keep each test's assertions; only the waiting changes.
  - [ ] 6.3 G.60 `app/gui/tests/wait_gate.rs`: scan with `common::rs_files` + `common::code_only` (as `core/tests/purity.rs`); good/bad fixtures under `app/gui/tests/fixtures/wait_gate/` (`.rs.txt` so they are not compiled), and the gate run on them too.
  - [ ] 6.4 Flake check: `cargo test -p ocb-app --test interrupt_app` 20 times in a loop and the whole GUI suite 3 times, all green; record the counts.
- [x] 7. Gates, red proofs, release build (AC 10)
  - [x] 7.1 All gates in AC 10; `cargo build --locked --release -p ocb-app -p ocb-dev` (binaries `app/target/release/bonooru`, `app/target/release/ocb-dev`).
  - [x] 7.2 Python: `uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py` and the existing `spikes/test_listen_trial.py` (unchanged module must still pass).
  - [x] 7.3 Red proofs (D9) with `tools/red-proof.sh`, table in the Dev Agent Record (the wait-gate and g57 proofs moved to Story 7.1b with AC 9).
- [x] 8. H.52 checklist (AC 11): add the H.52 row (empty result) to `docs/test-plan.md`; return the checklist (below) to the coordinator; do not run the bench.

## Dev Notes

### Decisions (made at story creation, non-interactive)

- **D1 Export through `ocb-dev`, not the GUI.** The AC allows a hidden Advanced action or an `ocb-dev` flag. `ocb-dev` is the bench tool that plays the file, needs no GUI test, and keeps v1's GUI unchanged (FR-05c "not user-facing in v1"). Form: an `export` subcommand (the first argument), because the existing CLI is positional `<port> <what>` and a flag would collide with that shape. MIDI input is out of scope (track choice and mono reduction need the GUI's track list); the owner converts or uses text scores.
- **D2 One build path in core.** Copying `build_with` into `ocb-dev` would let the two drift, and a ground truth that differs from what the app sends is worthless. `scale_score` and the build sequence are pure (no clock, no I/O), so they fit `ocb-core`'s purity rules. The app keeps its `Song` type; only the computation moves.
- **D3 Format: the existing `Timeline::to_csv`, no new format.** It already carries `t_us`, pitch and fingering per press (the `# note` lines), `ocb-dev` plays it, and C.35/C.53 goldens use it. A second "notes only" CSV would be one more thing to keep in step. The header line added by `export` is a `#` comment, which `timeline::parse` already skips (`#` lines are comments, `app/tools/ocb-dev/src/timeline.rs`); it must not start with `start_lead_us:`.
- **D4 Onsets per pitch, not generic onset detection.** `docs/test-plan.md` › Story 1.4 Lessons: generic onset detection (aubio-style) found 385 onsets for 240 notes and locked onto wrong latencies; per-button tone envelopes with one latency per run worked (row 2.4, σ 0.48–0.70 frame). Reuse `analyse_jitter`'s method (`spikes/listen_trial.py`): one envelope per expected pitch, one latency for the run (best mean dominance), each onset at the −6 dB crossing in [e + L − 70 ms, e + L + 100 ms], kept only if its pitch dominates by ≥ 3 dB. "Aligns on the first note": report times relative to the first matched onset; IOI error is alignment-free. No aubio dependency.
- **D5 Test pieces.** Metronome: 120 BPM, 30 s of 8ths then 30 s of 16ths (125 ms; well above "too short"), pitches rotating over buttons that are far apart in frequency (as `jitter-120bpm-16ths.txt`: an L R A Y X Y A R cycle) so per-pitch envelopes separate; no official song (the core test checks). 5-minute piece: public-domain melodies or original material only, long enough for drift (≥ 4:45), mixed note values including 16ths; checked against the official-song detector. The 1-minute piece is Story 6.7's `reference-1min.txt`, unchanged.
- **D6 Short notes.** Ode to Joy never hits "too short"; any manual or synthetic check that needs short notes uses ~70 ms notes (the synthetic test in AC 6). The H.52 pieces do not depend on short notes.
- **D7 E6-A3 lands here (superseded: moved to Story 7.1b, owner decision 2026-12-21).** The retro says "before or with the first Epic 7 story that touches GUI tests". 7.1's AC 2 equality test is a GUI-crate test (no harness), and the g57 macOS flake of 2026-12-18 hits every Epic 7 PR now; doing it in 7.1 (with E6-A4, the other macOS CI item) means 7.5 and 7.6, which will add GUI rig tests, start on the gate. If the migration turns out much larger than the rigs listed in AC 9, stop and report to the coordinator rather than cut the gate.
- **D8 E6-A4 lands here** (7.0 D8 suggested 7.1). Sample taken at story creation, for orientation only (the dev measures properly): runs `50260854359` (main, 2026-12-18) and `50128696786` (6.7, 2026-12-17) had `app (macos-latest)` and `probe artifact (macos)` both cancelled exactly 15:00 after `started_at`; run `50276889543` cancelled at 6:24, right after a newer push to the same branch (concurrency); a green run `50269620912` took 10:39 for `app (macos-latest)`, 0:51 for the probe. Both jobs ending at the same second hints at a run-level cancel (or no runner), not a slow step: check `runner_name` and the steps.
- **D9 Red proofs (E5-A3, `tools/red-proof.sh`).** At least: export equality (alter one byte of a golden → RED), app-vs-export equality (perturb `scale_score` rounding in a scratch copy → RED), analysis drift (inject 2 ms/s drift with the assertion expecting 0 → RED), missed-note detection (delete a note from the WAV only → reported), wait gate (add `std::thread::sleep` to a rig → G.60 RED; the bad fixture → RED), and a migrated g57 test still red when its condition is broken.

### Where things go

| What | Path |
|---|---|
| Core build path | `app/core/src/pipeline/` (new `build.rs` or in `mod.rs`), re-exported |
| App callers | `app/gui/src/song.rs` (`build_with`, `from_cursor`, `scale_score` re-export) |
| Export | `app/tools/ocb-dev/src/export.rs`, `main.rs`, `README.md`, `tests/export.rs` |
| Test pieces + goldens | `app/core/tests/fixtures/scores/metronome-120.*`, `timing-5min.*` |
| Analysis | `spikes/timing/analyse_timing.py`, `test_analyse_timing.py`, `README.md` |
| Wait helper and gate | `app/gui/tests/common/wait.rs`, `app/gui/tests/wait_gate.rs`, `app/gui/tests/fixtures/wait_gate/` |
| CI | `.github/workflows/app.yml` (timeouts) |
| Docs | `docs/test-plan.md` (CI durations section, H.52 row, test IDs C.54–C.56, G.60–G.61) |

### Existing code to reuse (read before writing)

- `app/core/src/pipeline/timing.rs`: `compile`, `Timeline::to_csv`, `CompileReport`.
- `app/gui/src/song.rs`: `build`, `build_with` (l. ~317–360), `example` (l. ~461), `scale_score` (l. ~596), `from_cursor` (l. ~744), `Settings`, `TEMPO_MIN/MAX/STEP`.
- `app/services/src/profiles.rs`: `BUNDLED`, how the profile is resolved (the app may run a user copy; the export's `--profile` takes it).
- `app/tools/ocb-dev/src/main.rs`, `timeline.rs` (`parse`), `tests/reference_timeline.rs` (C.35, "a compiled timeline is a valid `ocb-dev` file").
- `app/core/tests/pipeline_compile.rs` `c53_reference_1min_golden` and `c35_reference_golden` (golden pattern, `OCB_WRITE_FIXTURES`).
- `spikes/listen_trial.py`: `analyse_jitter`, `tone_env_db`, `half_crossing`, `count_reattacks`, recorder backends, `read_wav`; `spikes/test_listen_trial.py` (synthetic audio style, run command).
- Story 7.0's generator `spikes/dw1/gen/src/lib.rs` on its branch (how it reproduces `build_with` outside the app): once 7.1 merges, 7.0's generator could call the core build instead; do not touch the 7.0 branch from here.
- `app/gui/tests/countdown_app.rs` `pump`, `catch_up`, `advance_ui` (the fake-clock pattern E6-A3 names); `interrupt_app.rs` `pump_with`, `until_banner`, `g57_*`; `common/mod.rs` `rs_files`, `code_only`, `TestClock`, `Scheduler::drive_until`; `core/tests/purity.rs` good/bad fixture red-proof pattern.

### What must keep working

- The app's compiled timelines byte for byte (goldens C.35, C.53 and the GUI tests that read them).
- `ocb-dev <port> <timeline|soak|failsafe|watch>` exactly as today (exit codes 0/1/2/130).
- Every GUI test's assertions; only how they wait changes.
- CI steps "ocb-sim never ships" and the licence gate (no network crate, no new crate).

### H.52 checklist for the coordinator (Italian for the owner, short; the dev agent writes the steps, the coordinator translates)

Until issue #85 is fixed, run steps 1–4 with `reference-1min.txt` only (longest continuous hold 1.48 s): the game cuts a hold after about 6.5 s, and `metronome-120` is legato from START to END, so only its first ~6.45 s (26 of 360 notes) sound and the analyser reports insufficient coverage, no verdict. `metronome-120.txt` stays unchanged: it reproduces #85.

1. `app/target/release/ocb-dev export app/core/tests/fixtures/scores/reference-1min.txt -o spikes/recordings/reference-1min.csv`.
2. Terminal A, first: `uv run spikes/timing/analyse_timing.py --record spikes/recordings/reference-1min.wav --timeline spikes/recordings/reference-1min.csv` (Mac microphone near the console speaker, console volume up). The recorder must start before the playback: a late start is reported and gets no verdict.
3. Terminal B: `app/target/release/ocb-dev /dev/cu.usbmodem101 spikes/recordings/reference-1min.csv` (the port as listed by `ls /dev/cu.usbmodem*`), follow the prompts (dismiss any controller screen, ocarina out, Enter); press Enter in terminal A when `PASS`/`FAIL` is printed.
4. Read the report: notes matched, IOI p95/max/σ, drift, missed/extra. Note silent notes by index if heard.
5. Record the row in H.52 (tooling verdict only; NFR-04 is T.1 in 7.2). Issue #80 drops may show as missed notes: list them, no fix here. The metronome run waits for Story 7.1c (issue #85).

### Anti-flake (E4-A4, now a gate via E6-A3)

No real-time wait in new tests; the analysis tests use synthetic audio; the export tests are pure.

### Deferred out of this story

- Issue #80 (DW-1) cause and fix: Story 7.0 (spike) and a later fix story (E6-A1).
- GPIO toggle per scheduled event: optional, not done (no logic analyser).
- T.1–T.5 runs and the NFR-04 verdict: Stories 7.2 and 7.3. Timeouts and margins from data: 7.4.
- MIDI input to `ocb-dev export` (D1).

### Previous story intelligence (7.0, parked)

- The drop of issue #80 reproduces with `ocb-dev` alone (app out of the loop) and is not deterministic: two runs of the same CSV dropped different notes (START not phase-locked to the console). So H.52 may show missed notes; the analyser must report them clearly by index and pitch.
- 7.0's generator is a standalone crate because 7.0 could not change app code; 7.1 provides the in-tree export it was standing in for.
- 7.0 edits `docs/test-plan.md` (H.51) and `sprint-status.yaml` on its branch: expect a trivial merge conflict in those files when the second of the two merges; resolve by keeping both rows.

### Git intelligence

Last commits on `main`: devlog #6 (#82), Epic 6 retro (#81), Story 6.7 (#79). Conventions: plain-prose commit messages, GPG-signed, no co-author trailers, no "closes #N".

### Latest tech information

No new crate. `uv` script headers pin Python deps; numpy ≥ 1.26 as `listen_trial.py`. GitHub Actions `timeout-minutes` applies at job and step level; a job waiting for a runner is not counted against the job timeout (queue time is separate), which is why "no runner" must be told apart from "slow" before choosing a value.

### Project Structure Notes

- Rust 1.100.0 (`app/rust-toolchain.toml`); put `$(dirname $(rustup which --toolchain 1.100.0 cargo))` first in `PATH`.
- Spikes are throwaway and not in CI; their tests are run by hand and recorded.
- Never commit `_bmad/`, skill folders, `.claude/`, recordings (`spikes/recordings/`) or game screenshots (`imports/`).

### Project Context Rules

No `project-context.md` in the repo. Rules in force: repo content in English; commits GPG-signed, no co-author trailers, no emoji, no "closes #N"; foreground commands only; release build before any manual checklist; manual steps reproducible with repo files; E5-A2 new-crate check; E5-A3 red proofs; E6-A5 PR title/body match the merged scope.

### References

- `_bmad-output/planning-artifacts/epics.md` › Epic 7, Story 7.1; FR-05c, NFR-04.
- `_bmad-output/planning-artifacts/architecture/architecture-bonooru-2026-11-19/ARCHITECTURE-SPINE.md` › AD-15, Q4.
- `_bmad-output/implementation-artifacts/epic-6-retro-2026-12-18.md` › E6-A1..A5.
- `docs/test-plan.md` › Test environment; Spike 2 row 2.4; Story 1.4 field trials › 2.4 Onset jitter, Lessons.
- `app/tools/ocb-dev/README.md`; `spikes/README.md`.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (gds-dev-story, non-interactive)

### Debug Log References

**HALT on AC 9 / Task 6 (E6-A3), per D7.** The real-time waits in `app/gui/tests/` are far more than the five rigs AC 9 lists. `grep -n 'thread::sleep\|Instant::now\|\.elapsed()' app/gui/tests/*.rs` (outside `common/`) hits about 150 lines in 20 files: the five listed (`confirm_app`, `countdown_app`, `endcard_app`, `firmware_app`, `interrupt_app`) plus `gamepad_app`, `gamepad_keys_app`, `live_app`, `play_app`, `preview_app`, `roll_app`, `roll_perf`, `settings_app`, `song_app`, `song_edit_app`, `song_rail_app`, `status_app`, `stop_app`, `window`, `worker`; `common/mod.rs` (`Scheduler::drive_until`) has its own real-time loop too. Several are real-time on purpose and cannot move to a fake clock: `worker.rs` asserts a real backend timer (`elapsed >= 2900 ms`), `roll_perf.rs` measures frame times, `stop_app.rs` (l. ~540, ~975) times a real call, `window.rs` waits on a real window. G.60 as written (no `Instant::now`/`.elapsed()`/`thread::sleep` anywhere outside `common/wait.rs`) would therefore need an allow-list with reasons, which is a design decision the story does not take. So Task 6 (6.1–6.4), the G.60 gate and its red proofs, and the migrated-g57 red proof are not done; everything else in the story is. Options for the coordinator: (a) split E6-A3 into its own story (inventory all 20 files, decide the allow-list for real-time-by-design tests, migrate, gate; recommended); (b) keep it in 7.1 with the scope widened to every file and an explicit allow-list.

**Implementation notes.**
- DA1 (AC 1, 2, D3): the export file is one `# ocb-dev export: score=… profile=… tempo=… transpose=… shift=… from_ms=… version=…` comment line (since review #1: `cursor_us=… start_us=…` in place of `from_ms=…`, F6), then `Timeline::to_csv` unchanged. The goldens and the byte-for-byte checks (C.54, C.55, C.56, G.61) compare that body: the header carries `APP_VERSION`, which changes every commit, so it cannot be in a golden. The score is named by its file name only (no path), as the app logs it.
- DA2 (AC 2, 3): `play_start_us` moved to `ocb_core::pipeline` with `build`, `from_cursor`, `scale_score` and `bpm_for` (`app/core/src/pipeline/build.rs`); `song.rs` keeps thin wrappers and `pub use` re-exports, so no GUI test changed. `--from-ms` follows the app: a cursor at or before the first note plays the whole song; only a cursor after the last played note is an error (exit 2).
- DA3 (Task 2.4): `ocb-dev` is a dev-dependency of `ocb-app` (path), so G.61 calls `ocb_dev::export::export` directly. `app/Cargo.lock` gains one line (`ocb-dev` in `ocb-app`'s dependency list); no new crate. `cargo tree -p ocb-app -e normal --target all -i ocb-sim` and `-i ocb-dev` print nothing (the CI "ocb-sim never ships" check stays green).
- DA4 (AC 7, D5): `timing-5min.txt` is 13 blocks (Ode to Joy, Frère Jacques in F, Twinkle, Greensleeves, scale runs and arpeggios, a mixed bar) at tempo 88–120, 5:16.9, 634 notes. Sixteenths stay at 108 bpm or slower: a probe at 120 bpm made 8 of 56 sixteenths too short (110 bpm: none). The metronome is 360 notes, 1:00.016.
- DA5 (AC 4, D4): `listen_trial.py` aligns with the sender's clock; here nothing tells when the play started in the WAV, so the one alignment is searched over the whole recording: the shift at which each scheduled pitch's envelope rises most at its scheduled time (±20 ms) plus half its dominance 40 ms later (a plateau-only score picked a shift 170 ms late on the first synthetic run). A matched onset must also hold (dominant, 10 dB above its floor) for half of a 30 ms span around its peak, so a click at a tone's end is not a note; an extra onset needs 30 ms of quiet, 30 ms held, and no note of that pitch within its window plus 150 ms (the game's ring). Checked on the four Story 1.4 row 2.4 recordings (git-ignored, 2wiCC, 240 sixteenths) with a timeline built from the trial file: three give exactly the old analyser's numbers (237/240 σ 8.07 ms p95 18.78; 240/240 σ 11.67; 239/240 σ 11.65); the fourth (σ 47.7 ms in the old analyser too, a capture that lost samples) does not align (78/240 then; 69/240 since review #2, see R2-2 and `spikes/timing/README.md`), which the report makes obvious. Default backend `sounddevice` (lossless; an overflow is reported).
- DA6 (AC 8, D8): 35 runs from 2026-12-07 to 2026-12-21 (more than 30). Every 15:00 macOS cancellation is "no runner" (no `runner_name`, no step started; 11 jobs); 3 are concurrency (cancelled 18–25 s after a newer push of the same ref); none slow; 3 test failures. Timeouts: job `app` 20 min (macOS p95 12:17 × 1.5 = 18:26, max × 1.5 = 19:17), job `probe-artifacts` 10 min (p95 × 1.5 under 3 min; max 3:42 on Windows; warm caches only in the sample). Red-proof step keeps 15 min (max 0:46). Raw JSON in the scratch dir, not committed.

**Gates (run locally on this branch, Rust 1.100.0).**

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass (one `manual_is_multiple_of` fixed) |
| `cargo test --locked --workspace` | pass: 1025 tests, 0 failed, 114 binaries |
| `cargo build --locked --release -p ocb-app -p ocb-dev` | pass (`app/target/release/bonooru`, `ocb-dev`); the local `rust-objcopy` strip warning is a toolchain install issue, not the code |
| `cargo tree … -i ocb-sim` / `-i ocb-dev` (normal graph of `ocb-app`) | nothing printed |
| `uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py` | 15 passed |
| `uv run --with pytest --with pyserial --with numpy pytest spikes/test_listen_trial.py` (unchanged module) | 165 passed |
| Existing goldens `reference.timeline.csv`, `reference-1min.timeline.csv` | unchanged (`git status`) |

**Red proofs (E5-A3).** Rust, `tools/red-proof.sh --spec` (6 of 6 as expected, .rs checksums matched):

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| R1 | red | RED | ok | metronome golden, one `t_us` +1 µs: `c54_test_piece_goldens_equal_the_export` fails (`export.rs:119`) |
| R2 | red | RED | ok | 5-minute golden, one state byte: `c56_timing_5min_golden` fails (`pipeline_compile.rs:722`) |
| R3 | red | RED | ok | export ignores `--transpose`: `g61_export_equals_the_app_timeline` fails at ode-to-joy 80 % / +1 (`song_export.rs:83`) |
| R4 | red | RED | ok | export's cursor 1 ms off: `g61_export_from_cursor_equals_play_from_cursor` fails (`song_export.rs:108`) |
| R5 | red | RED | ok | core `scale_us` rounding dropped: `c40_with_settings` fails (`song_model.rs:446`); the app and the export share it, so G.61 alone cannot see a change of the shared code, the existing scaling tests do |
| R6 | red | RED | ok | export error exits 1 instead of 2: `c54_errors_exit_2` fails (`export.rs:295`) |

Python (by hand on copies, the originals restored and green after): P1 2 ms/s drift injected into the exact-playback case, assertion expecting no drift: 1 failed. P2 notes 37 and 90 left in the WAV, assertion expecting them missed: 1 failed. P3 analyser accepting every candidate onset (`ok = True`): 3 failed (silent notes reported as matched). P4 drift slope forced to 0: 1 failed (`test_drift_is_measured`).

Not done here, moved to Story 7.1b with AC 9: G.60 red proofs (sleep in a rig, bad fixture), migrated g57 red proof, 6.4 flake loops.

### Completion Notes List

- Story created with the create-story workflow (non-interactive); decisions D1–D9 taken at creation.
- `ocb-dev export <score.txt> [--profile] [--tempo] [--transpose] [--from-ms | --from-us] [-o]` writes the app's timeline (header line + `to_csv`), summary on stderr, exit 2 on bad input; the port mode is unchanged (AC 1, 3).
- The score → timeline path (`build`, `from_cursor`, `play_start_us`, `scale_score`, `bpm_for`) lives in `ocb_core::pipeline`; the app and the export call it; G.61 checks byte equality for 9 scores × 3 settings, Play from cursor (middle, edges) and the embedded profile; since both sides call the shared build, it guards the glue around it (text loading, settings, cursor edges), not the build itself (AC 2; scope stated after review #1 F3).
- Test pieces `metronome-120.txt` and `timing-5min.txt` with goldens, C.55 and C.56; `reference-1min.txt` unchanged (AC 7).
- `spikes/timing/analyse_timing.py` (analysis + `--record`) and 15 synthetic-audio tests (AC 4, 5, 6); 24 after review #1 (repeated same pitch, dropped repeat, invalid take, too few pairs).
- E6-A4: CI durations table and classification in `docs/test-plan.md`; job timeouts in `app.yml` (AC 8).
- H.52 row added (empty result); checklist returned to the coordinator (AC 11).
- AC 9 / Task 6 (E6-A3 wait helper and G.60 gate) moved to Story 7.1b (owner decision 2026-12-21), after the dev halted on it per D7.

### Review #1 findings and resolutions (2026-12-21)

Review #1 (gds-code-review, three layers) at `7bfdd3f`: 1 high, 3 medium, 9 low. Resolutions:

- **F1 (high, fixed)** the analyser took a repeated same-pitch note's onset from the previous note's attack (argmax of the envelope landed on the previous sustain); `timing-5min` has 94 such repeats, so AC 5/7 and H.52 would have shown false IOI errors of one IOI. Fix in `analyse()`: when the note before (or after) has the same pitch (the console is monophonic, so only a neighbour can still sound), the peak is searched only between the release dips that separate it from that neighbour (envelope minimum from halfway between the scheduled times to 30 ms after the later one). New tests `test_repeated_same_pitch` (40 repeats, 125 and 250 ms apart, pitch 74 alone and the E E C C pattern, 8 ms jitter) and `test_dropped_repeat_is_missed`. Red proof: the 5 new tests failed on the old analyser (`5 failed, 15 passed`), all pass after. Reviewer's probe after the fix: 0 wrong pairs in every case (was 8 to 22 of 39); 60 repeats at 70 and 100 ms: 0 wrong (old: 55 and 43 of 59).
- **F2 (medium, fixed, owner decision)** `--tempo` accepts any whole % in 50..=150 (the app's BPM field gives e.g. 87 through `song::pct_for`). `TEMPO_MIN`, `TEMPO_MAX`, `TEMPO_STEP` moved to `ocb_core::pipeline` next to `TEMPO_DEFAULT`; `song.rs` re-exports them, the export uses them. G.61 now also runs at 87 % / Auto.
- **F3 (medium, fixed)** G.61 cannot see a change in the shared build: the scope is now stated in the test's doc comment, `docs/test-plan.md` (G.61 row, measurement line), the `ocb-dev` README and the PR body (it guards text loading and BOM, settings mapping, cursor edges and the embedded profile; the core goldens C.35/C.53/C.55/C.56 and C.40 guard the build). Added: a song starting with a rest and a BOM, cursor at 0, before and at the first note (whole song, `start_us=0`), cursor after the last note (export refuses, app falls back to the start), a µs cursor in the middle (not rounded to ms), and `g61_bundled_profile_is_the_apps` (the binary's embedded profile equals the app's).
- **F4 (medium, fixed)** `--record`: a recorder error or an input overflow now exits 2 and skips the analysis (no report, no verdict). Test `test_invalid_take_is_not_analysed` (error and overflow).
- **F5 (low, fixed)** too-short notes: a second stderr line "N note(s) too short, the app would refuse this play"; the file is still written, exit 0 (AC 3). Test `c54_too_short_warns`.
- **F6 (low, fixed)** the header gives `cursor_us` (asked) and `start_us` (where the body starts, 0 for the whole song) instead of `from_ms`. The `from_cursor(...).ok_or_else` branch is kept as a commented guard (unreachable after `play_start_us` returned the cursor).
- **F7 (low, fixed)** `--from-us <us>` added (the app's `from_us`); `--from-ms` and `--from-us` are exclusive; G.61 uses a µs cursor.
- **F8 (low, fixed)** `MIN_PAIRS = 10`: below it no statistics and no verdict; report text and threshold agree. Test `test_too_few_pairs_give_no_verdict`.
- **F9 (low, documented)** wrong-pitch notes are not reported as extra: limitation written in `spikes/timing/README.md` (a coarse unscheduled-pitch detector is not worth it before the bench data of 7.2).
- **F10 (low, fixed)** comment on the minimum hold corrected; a trailing `# note` without a press row now raises; the dead `G#5` assertion replaced by an exact check of the missed table; `render()` takes the sample rate (no global `SR` mutation).
- **F11 (low, fixed)** `epics.md` added to the File List. E6-A3/E6-A4 status in `sprint-status.yaml` is left to the bookkeeping phase.
- **F12 (low, fixed)** the CI step "ocb-sim and ocb-dev never ship" also checks `ocb-dev` in `ocb-app`'s normal graph (only `ocb-app` has it in any graph; `cargo tree -i ocb-dev` fails on the others). Run locally: green; red when `ocb-dev` is moved to `[dependencies]`.
- **F13 (low, note)** not waited for: `docs/test-plan.md` notes that PR #84's first macOS `app` run is a cold-cache data point, to be recorded at bookkeeping.

New finding while fixing F1 (fixed at review #2 by R2-4, see below): in a synthetic render of `timing-5min` (pure tones, 8 ms jitter) the C5 and B4 notes (pitches 72 and 71, 29 Hz apart) reach only 2 dB of dominance with the 20 ms window and are reported missed (78 of 634); every other note matches with the right IOI. Same result before and after the F1 fix. Documented in `spikes/timing/README.md` (Limitations); a dominance check on a longer window, or excluding semitone neighbours from it, is a choice for Story 7.2 once real recordings show whether the console's tone behaves the same.

Red proofs of the review fixes (`tools/red-proof.sh`, all as expected): F5 warning removed: `c54_too_short_warns` red; F6 header `start_us` = cursor: `g61_cursor_at_the_edges` red (rest-first song); F7 `--from-us` read as ms: `c54_options_parse` red; F2 step-5 check put back: `c54_options_parse` red ("51"); F3 app cursor rounded to ms: `g61_export_from_cursor_equals_play_from_cursor` red; F3 BOM strip removed from the export: `g61_export_equals_the_app_timeline` red (panic accepted: the export returns its parse error and the test's `unwrap` fails). Python F1: the 5 new tests red on the old analyser.

Gates after the fixes (local, Rust 1.100.0): `cargo fmt --all --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test --workspace` 1028 passed, 0 failed; `cargo build --release` pass; `test_analyse_timing.py` 24 passed; `spikes/test_listen_trial.py` 165 passed; the CI never-ships step run locally: pass.

### Review #2 findings and resolutions (2026-12-21)

Review #2 (three layers) at `9b26e3d`: 2 high, 3 medium, 6 low; the Rust side clean. Resolutions:

- **R2-1 (high, fixed)** a same-pitch repeat's onset could walk back past its release dip into the previous note's attack when the dip is shallower than 6 dB (the F1 fix bounded only the peak search). New `onset_crossing(t, env, k, lo)` in `analyse_timing.py`: for a repeat the crossing never goes before the dip, and its threshold is the amplitude midpoint between the dip and the peak (the -6 dB point on a clean attack); a rise under `MIN_REATTACK_DB` = 1 dB is no re-attack (missed). An onset before its search window is also refused (the pitch was already sounding). Test `test_shallow_release_dip_keeps_each_onset` (40 repeats, 250 ms, 3 and 4.5 dB dips). Red on the old analyser: IOI error 241 to 267 ms on every pair (a whole IOI); after: under 3 ms. Probe after the fix, dips of 2.5 / 4.4 / 10.5 / 40 dB: 40 of 40 matched, IOI error within 0.12 ms of the truth (the old -6 dB crossing gave 2.3 ms at 10.5 dB, now 0.06).
- **R2-2 (high, fixed)** silent stretches produced false matches that set the drift and the verdict. Now: (1) noise rejection: a match must reach within `LEVEL_RANGE_DB` = 20 dB of the take's note level (90th percentile of the matched notes' level above floor, from the candidate shift with the loudest notes, so it does not depend on the shift), and an isolated match (no matched neighbour) within 10 dB; noise peaks are 15 to 20 dB above floor, real notes 40+ on the bench. (2) Coverage: `MIN_COVERAGE` = 80 % of the scheduled notes matched, else "NFR-04: not judged (insufficient coverage ...)", no drift; the IOI statistics stay, marked for information only. (3) The drift is labelled with the span it was measured over (indexes and seconds). The thresholds are documented in `spikes/timing/README.md` (Method, "What gets a verdict"). Test `test_partial_take_with_silent_tail_has_no_verdict` (metronome, only notes 0–39 sound, 4 noise seeds): red on the old analyser (false matches at e.g. 43, 55, 69, 108, first match at index 8 or 1; verdict lines given, e.g. drift 2.512 / 4.354 frames FAIL at 11 % coverage); after: exactly notes 0–39, no verdict, no drift.
- **R2-3 (medium, fixed)** periodic partial takes aligned a whole cycle off. Every strong alignment candidate (up to 16) is now matched in full; the most matches wins; candidates within `TIE_SHARE` = 2 % (at least one note) make the alignment **ambiguous** (reported with the other shifts, no verdict), and the tie goes to the earliest first matched note (the recording starts before the playback). Tests `test_periodic_partial_take_is_flagged_ambiguous` (100 of 360 sound: first match index 0, flagged) and `test_full_take_alignment_is_not_ambiguous`.
- **R2-4 (medium, fixed)** close pitches: pitches with a scheduled semitone neighbour get a second decision on a 60 ms window (`pitch_win`, ~20 dB separation at B4 where 20 ms gives ~2 dB), held for half of 30 ms; the onset stays on the 20 ms envelope. Synthetic renders now match every note: `reference-1min` 99/99 (was 87, misses at 71–75), `timing-5min` 634/634 (was 556), IOI error within 0.1 ms of the truth. Test `test_reference_1min_close_pitches_match` (red before: 12 missed). The README keeps a warning: the real tone is not pure; a missed table full of 71–75 points at the analyser first.
- **R2-5 (medium, fixed)** the terminal now prints the whole report including the missed-note and extra-onset tables, capped at `CONSOLE_ROWS` = 40 rows with "... N more missed notes in <report>". Tests `test_console_output_lists_missed_notes`, `test_console_caps_a_long_missed_table`.
- **R2-6 (low, fixed)** no drift line below `MIN_PAIRS` (the drift now needs `MIN_PAIRS` pairs, the coverage and an unambiguous alignment; the report says "not measured" and why). Test `test_drift_not_printed_below_min_pairs`.
- **R2-7 (low, fixed)** `app/gui/Cargo.toml` comment: the CI tree check covers `ocb-dev` itself and `ocb-sim`.
- **R2-8 (low, fixed)** the CI step tolerates `cargo tree -i ocb-dev` failing with "did not match any packages" (`ocb-dev` absent from the graph: pass); any other failure fails the step. Run locally with `ocb-dev` and with a crate name not in the graph: both pass.
- **R2-9 (low, fixed)** `--record --timeline` parses the timeline before recording; a bad file exits 2 and no recorder is made. Test `test_record_checks_the_timeline_before_recording`.
- **R2-10 (low, fixed)** `export::wants_help` treats `-h`/`--help` as help only in option position; an option's value that starts with `--` or is `-h` is refused as a missing value (exit 2, no file named `--help`). Test `c54_help_only_as_an_option`: red before (exit 0).
- **R2-11 (low, fixed, now confirmed)** a score whose every note the fit drops (a profile whose range is under an octave) exported an END-only timeline with exit 0 (`played=0 dropped=2`). Now exit 2, "no note to play (dropped=… too_short=… beyond_limit=…)". Test `c54_nothing_played_is_an_error`: red before (Ok with `played=0`).
- **F13 (recorded)** cold-cache macOS `app` run of PR #84 (run `50815736591` at `7bfdd3f`): 13:55, under the 20-minute limit; written in `docs/test-plan.md` › CI job durations (E6-A4).
- **E6-A4 extra (recorded)** on PR #84 at `9b26e3d` (runs `50819084679`, `50819098663`) all four macOS jobs were cancelled 15:00 after creation with no runner although the job timeouts are now 20/10. The job annotations give the cause: "The job was not acquired by Runner of type hosted even after multiple attempts" plus GitHub's macOS arm64 capacity notice. Not the job timeout, not `concurrency` (no newer run of the group), no workflow-level timeout or watchdog. Written in `docs/test-plan.md`; the answer stays a re-run.

Real bench check (the owner's second H.52 metronome take, git-ignored): issue #85 (the game cuts a continuous hold after ~6.5 s) means only notes 0–25 sounded (11.03–17.46 s of the WAV). The old analyser reported 40 matched at the wrong indexes (24–49 plus noise), drift -33.38 ms FAIL, max 3.39 frames FAIL. Now: exactly notes 0–25 matched (shift 11.047 s), 9 noise candidates rejected, alignment ambiguous (shifts 2 s apart match as many notes), coverage 26/360 = 7 %: no drift, no verdict; IOI sigma of the 25 pairs 1.47 ms, max 2.35 ms (information only). This take is not a timing failure. The four Story 1.4 row 2.4 recordings: the same numbers as before on three; the fourth (lost samples) 69/240, no verdict. `metronome-120` cannot be used at the bench until #85 is fixed (a separate story, no pipeline change here); H.52 uses `reference-1min` meanwhile (note in the H.52 checklist above, `docs/test-plan.md` H.52 and `spikes/timing/README.md`).

Red proofs: Python, the final test file on the `9b26e3d` analyser: `13 failed, 23 passed` (every new test plus `test_cli_writes_reports`, whose expected text now includes the coverage); after: 37 passed. Rust: `c54_nothing_played_is_an_error` and `c54_help_only_as_an_option` red before the fix, green after.

### Review #3 findings and resolutions (2026-12-21)

Review #3 (three layers) at `f027790`: 0 high, 5 medium, 16 low. Resolutions:

- **M1 (medium, fixed)** a semitone step with no gap (legato, or the game's ring under the next note) walked its -6 dB onset back into the previous note, landed before the window and was refused: 6 of 99 `reference-1min` notes missed in a legato render. After a semitone neighbour the walk-back now stops where this pitch became the loudest scheduled pitch on the 20 ms envelope (`onset_crossing(..., stop=)`); the onset is then within about 6 ms of the truth (documented in the README Limitations). Only after a semitone step: wider steps separate on the 20 ms window. Test `test_legato_semitone_steps_match` (legato, and legato plus a 150 ms ring at -10 dB): red before (missed `[6, 8, 9, 28, 35, 36]` and `[3, 6, 32, 36]`), after 99/99 with IOI error at most 11.4 ms (0.7 frame), median under 3 ms.
- **M2 (medium, fixed)** time was mapped to the envelope index with the nominal 1 ms hop; the real step is a whole number of samples (0.998 ms at 44.1 kHz), 2.3 ms of error per second. `idx()` and the sample counts use the envelope's real step. Test `test_44k1_sample_rate_aligns`: red before (70 of 99 matched), after 99/99 and a verdict.
- **M3 (medium, fixed)** a recording started after the playback aligned one cycle off and could PASS. The alignment search now runs down to the shift that puts the last note at the WAV start (the grid stays anchored where it was, and the candidate baseline is taken over the old range, so in-WAV takes align as before); when the first note's window falls before the WAV start the take is flagged `late_start`: "NFR-04: not judged (the recording started after the playback ...)", no drift. Test `test_recording_started_late_has_no_verdict` (metronome, the first 2.5 s of the playback not recorded): red before (no such flag, three PASS lines), after: aligned at the real notes (first match index 11), no verdict. A first version of this fix moved the coarse grid and changed the owner's H.52 metronome take from notes 0–25 (shift 11.047 s) to a wrong shift (3.035 s, 28 notes with two noise matches); with the anchored grid the take gives exactly the review #2 result again (26 notes, shift 11.047 s, ambiguous, no verdict).
- **M4 (medium, fixed)** `allowed_output` compared paths case-sensitively (APFS is not), so `BONOORU/docs/x.wav` was allowed. It now compares case-folded resolved paths, and a path inside any git work tree (another clone, a worktree) must be git-ignored there (`git check-ignore`). Test `test_outputs_guard_ignores_case`: red before, green after.
- **M5 (decision, done)** owner decision 2026-12-21: while issue #85 is open, H.52 runs `reference-1min` only. AC 11 amended inline; the H.52 checklist rewritten for `reference-1min`; Story 7.1c (the #85 fix, AC: metronome silent after ~6.5 s before, whole 60 s after) added to `epics.md` and `sprint-status.yaml` (backlog).
- **L1 (fixed)** the drift total is the fitted slope over the whole piece (NFR-04 "over the piece"), not over the matched span; the report gives both spans. Test `test_drift_is_over_the_piece` (tail missing): red before (27.5 ms for 29.9), green after.
- **L2 (fixed)** `test_drift_needs_min_pairs_at_full_coverage`: 10 notes all matched, 9 pairs; fails when the `MIN_PAIRS` drift gate is removed (checked), so R2-6 is now covered.
- **L3 (left)** the level from the loudest candidate was chosen at R2-2 so that a wrong shift's noise does not set it; a knock or speech louder than every note is not seen on the bench takes so far. Revisit in 7.2 if a real take shows it.
- **L4 (left)** a take of pure noise gets no verdict (coverage); an absolute level needs calibration on real takes (7.2). README Limitations.
- **L5 (left)** a single-pitch piece with a constant short IOI is not one of the test pieces (the metronome was probed: not affected).
- **L6 (left)** a pitch sounding over ~90 % of the WAV is not one of the test pieces with a recorder started before the playback. README Limitations.
- **L7 (left)** the repeat onset threshold bias is a few ms on a slow attack; measure on real takes in 7.2 (the repeats are compared with repeats in the tests).
- **L8 (left)** `MIN_REATTACK_DB` = 1 dB against vibrato or reverb ripple: check on a real take in 7.2.
- **L9 (fixed)** `parse_timeline` accepts only ASCII digits. Test `test_parse_rejects_unicode_digits`.
- **L10 (fixed)** a leading UTF-8 BOM is stripped. Test `test_parse_accepts_a_bom`.
- **L11 (fixed)** coverage printed with one decimal (79.7 %). Test `test_coverage_line_does_not_round_up`.
- **L12 (fixed)** the ambiguous lines say "as many notes, or within 2 %"; the extra-onset column says "s from the WAV start" when nothing matched.
- **L13 (fixed)** the CI step accepts the `cargo tree` failure only when the message names `` `ocb-dev` `` (checked locally: `-i nonexistent-x` names that crate, so a rename fails the step).
- **L14 (fixed)** `ocb-dev export` to stdout writes through `export::write_stdout`: a closed pipe is an error, exit 2, not a `print!` panic. Test `c54_closed_stdout_is_an_error`.
- **L15 (fixed)** stale text refreshed: the C5/B4 point marked closed by R2-4 (here and in the Change Log), DA5 points to 69/240, the H.52 checklist uses `reference-1min`, the C.54 row in `docs/test-plan.md` names the R2-10, R2-11 and review #3 cases.
- **L16 (fixed)** #85 tracked: Story 7.1c in `epics.md` and `sprint-status.yaml`; the `ocb-dev` README export section warns that holds over ~6.5 s go silent until #85 is fixed.

CI finding at `f027790` (run `50823890134`, `app (windows-latest)`): `c54_nothing_played_is_an_error` failed on Windows only with "missing field `fingerings`". The test narrows the bundled profile by splitting its text on `\n[[` and matching `\npitch = N\n`; the Windows runner checks the profile out with CRLF (`core.autocrlf`), so no fingering block matched, all were dropped and the profile parse refused it. Fixed in the test (the app's parser takes CRLF; nothing shipped is affected): the narrowing is a helper `narrow_profile` that normalises the text to LF first. Guard on every OS: `c54_narrow_profile_is_line_ending_proof` narrows a CRLF copy of the profile and requires the same text as from LF and a profile that parses; red without the normalisation (checked on macOS), green with it.

Red proofs: the review #3 tests on the `f027790` analyser: `test_legato_semitone_steps_match` (both cases), `test_44k1_sample_rate_aligns`, `test_recording_started_late_has_no_verdict`, `test_outputs_guard_ignores_case`, `test_drift_is_over_the_piece`, `test_parse_rejects_unicode_digits`, `test_parse_accepts_a_bom`, `test_coverage_line_does_not_round_up` red; `test_drift_needs_min_pairs_at_full_coverage` green there and red with the gate removed. After: 47 passed.

Gates after the fixes (local, Rust 1.100.0): `cargo fmt --all --check` pass; `cargo clippy --locked --workspace --all-targets -- -D warnings` pass; `cargo test --locked --workspace` 1032 passed, 0 failed, 114 binaries; `cargo build --release --locked` pass; `test_analyse_timing.py` 47 passed; `spikes/test_listen_trial.py` 165 passed; the CI never-ships step run locally: pass. The owner's H.52 metronome take (git-ignored) re-analysed: the same result as at review #2.

### Hand-off to Story 7.1b (E6-A3)

The real scope found during dev, for whoever creates 7.1b:
- About 150 real-time waits (`thread::sleep`, `Instant::now`, `.elapsed()`) in 20 files under `app/gui/tests/` outside `common/`: `confirm_app`, `countdown_app`, `endcard_app`, `firmware_app`, `interrupt_app`, `gamepad_app`, `gamepad_keys_app`, `live_app`, `play_app`, `preview_app`, `roll_app`, `roll_perf`, `settings_app`, `song_app`, `song_edit_app`, `song_rail_app`, `status_app`, `stop_app`, `window`, `worker`. `common/mod.rs` (`Scheduler::drive_until`) has its own real-time loop too.
- Some are real-time on purpose and cannot move to a fake clock: `worker.rs` asserts a real backend timer (`elapsed >= 2900 ms`), `roll_perf.rs` measures frame times, parts of `stop_app.rs` (around l. 540 and 975) time a real call, `window.rs` waits on a real window.
- So G.60 needs a reasoned allow-list (file or line, with the reason) for the real-time-by-design waits, rather than the blanket ban AC 9 describes. Migrate everything else to the shared fake-clock helper, including `g57_play_and_song_close_the_banner`, and keep the red proofs of D9 (sleep in a rig, bad fixture, broken g57 condition) and the Task 6.4 flake loops.

### File List

- `.github/workflows/app.yml` (modified)
- `_bmad-output/implementation-artifacts/7-1-timeline-export-and-measurement-tooling.md` (modified)
- `_bmad-output/implementation-artifacts/sprint-status.yaml` (modified)
- `_bmad-output/planning-artifacts/epics.md` (modified: Story 7.1b and 7.1c sections)
- `app/Cargo.lock` (modified: `ocb-dev` in `ocb-app`'s dependencies)
- `app/core/src/pipeline/build.rs` (new; tempo range constants since review #1)
- `app/core/src/pipeline/mod.rs` (modified)
- `app/core/tests/pipeline_compile.rs` (modified: C.55, C.56)
- `app/core/tests/fixtures/scores/metronome-120.txt` (new)
- `app/core/tests/fixtures/scores/metronome-120.timeline.csv` (new)
- `app/core/tests/fixtures/scores/timing-5min.txt` (new)
- `app/core/tests/fixtures/scores/timing-5min.timeline.csv` (new)
- `app/gui/Cargo.toml` (modified: `ocb-dev` dev-dependency)
- `app/gui/src/song.rs` (modified)
- `app/gui/tests/song_export.rs` (new, G.61)
- `app/tools/ocb-dev/README.md` (modified)
- `app/tools/ocb-dev/src/export.rs` (new)
- `app/tools/ocb-dev/src/lib.rs` (modified)
- `app/tools/ocb-dev/src/main.rs` (modified)
- `app/tools/ocb-dev/tests/export.rs` (new, C.54)
- `docs/test-plan.md` (modified: timing method, CI job durations, C.54–C.56, G.61, H.52)
- `spikes/README.md` (modified)
- `spikes/timing/README.md` (new)
- `spikes/timing/analyse_timing.py` (new)
- `spikes/timing/test_analyse_timing.py` (new)

## Change Log

- 2026-12-21: story created (ready-for-dev).
- 2026-12-21: dev: export, shared core build path, test pieces, analysis script, E6-A4 timeouts, H.52 row; halted on AC 9 (E6-A3 migration much larger than scoped). Status stays in-progress.
- 2026-12-21: owner decision: AC 9 / Task 6 (E6-A3) moved to a new Story 7.1b, done right after 7.1 and before 7.2; hand-off note added; H.52 bench run still pending. Status review.
- 2026-12-21: review #1 fixes: F1 (high, same-pitch repeats in the analyser) with red proof, F2 to F12 fixed or documented, F13 noted for bookkeeping; new open point: semitone neighbours C5/B4 not separated in the synthetic 5-minute render (closed at review #2, R2-4). Status stays review.
- 2026-12-21: review #2 fixes: R2-1 and R2-2 (high) with red proofs, R2-3 to R2-11 fixed; F13 cold-cache run and the cause of the 15-minute macOS cancellations recorded in the test plan; the H.52 metronome take explained by issue #85, H.52 uses reference-1min until #85 is fixed. Status stays review.
- 2026-12-21: review #3 fixes: M1 to M4 with red proofs, M5 owner decision (H.52 on reference-1min while #85 is open; Story 7.1c added for #85), L1, L2, L9 to L16 fixed, L3 to L8 left with reasons; the Windows-only CRLF failure of `c54_nothing_played_is_an_error` fixed with a guard test. Status stays review.
