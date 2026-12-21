---
baseline_commit: a6d2ede0ba59817468851d6b740387738c0eda10
---

# Story 7.0: Bench spike - reproduce the dropped notes (issue #80)

Status: in-progress

<!-- Created 2026-12-18 by gds-create-story (non-interactive run): every choice the owner was not asked about is listed under "Decisions" with its reason. -->

## Story

As the owner,
I want a reliable reproduction of the notes that never sound on the Switch,
so that the fix is built on a cause, not a guess (Epic 6 retrospective, E6-A1).

## Acceptance Criteria

1. **Given** the Greensleeves passage near 0:06 (issue #80) as an exact `t_us,state` CSV from `Timeline::to_csv`
   **When** `ocb-dev` streams it from start offsets a fraction of a frame apart (+0, +4, +8, +12 ms), several runs each
   **Then** a table "offset → dropped notes" is recorded in `spikes/` and in issue #80
   **And** no app code changes in this spike.
2. **Given** the same runs with `modifier_lead_frames = 2`
   **When** they are played
   **Then** their dropped notes are recorded in the same table.
3. **Given** the table
   **When** the spike ends
   **Then** issue #80 names the cause (or the hypotheses left) and the reproduction that a fix story must turn from failing to passing at the bench; A.1 runs on the bench that closes #80.

## Tasks / Subtasks

Part A (agent, before the bench)

- [x] 1. Timeline generator, bench-only (AC 1, 2; D1, D2, D3)
  - [x] 1.1 Create the standalone crate `spikes/dw1/gen/` (package `dw1-gen`, an empty `[workspace]` table so it is not part of any workspace, `rust-toolchain.toml` with the same pin as `app/rust-toolchain.toml`). Dependencies by path only: `ocb-core = { path = "../../../app/core" }`; `ocb-dev = { path = "../../../app/tools/ocb-dev" }` as a dev-dependency for the parse check. No new crates.io dependency (E5-A2: record "no new crate" and that `app/Cargo.lock` is unchanged). Commit the crate's own `Cargo.lock`. Add `spikes/dw1/gen/target/` to the root `.gitignore`.
  - [x] 1.2 The binary reads `app/examples/greensleeves.txt` and `app/profiles/oot-switch2-1.1.1.toml` and compiles exactly like the app: `score::text::parse` → the score (tempo 100 %, no manual transpose) → `pipeline::mono` → `pipeline::fit(&line, &FitInput { score_transpose: score.transpose, manual: None }, &profile)` → `pipeline::compile`. Mirror `app/gui/src/song.rs` `build_with` (and `from_cursor` for D4) in a few lines; do not import or change `ocb-app`.
  - [x] 1.3 The `modifier_lead_frames = 2` variant: `ocb_core::profile::with_timing(text, TimingField::ModifierLeadFrames, 2)` on the bundled profile text, then `profile::parse`. Nothing else changes.
  - [x] 1.4 Offsets (D2): for each variant write one CSV per offset δ ∈ {0, 4000, 8000, 12000} µs; the rows are byte-identical to `Timeline::to_csv()`, only the `# start_lead_us:` line becomes `lead_us + δ`. Add a first comment line naming the variant, offset, source commit and generator command.
  - [x] 1.5 Also write the cursor slice of D4 (`from_us = 2_990_000`, `modifier_lead_frames = 1`, δ = 0).
  - [x] 1.6 Write a listening sheet per variant (`notes-mlf1.md`, `notes-mlf2.md`): note index, START-relative time (`t_us + lead_us`, in s with 3 decimals), bar, sounding pitch name, fingering (button/dpad/stick), and a marker on the two phrases of issue #80 (around 0:05-0:07 and 0:17-0:19 of START-relative time; confirm the exact indexes from the CSV).
  - [x] 1.7 Output folder `spikes/dw1/timelines/` (committed; regenerate, do not edit by hand, as the other `spikes/samples/` folders). File names: `greensleeves-mlf1-plus00ms.csv`, `…-plus04ms.csv`, `…-plus08ms.csv`, `…-plus12ms.csv`, the same for `mlf2`, and `greensleeves-mlf1-cursor2990.csv`.
- [x] 2. Generator tests (`cargo test` in `spikes/dw1/gen/`, no hardware) (AC 1, 2)
  - [x] 2.1 Every committed CSV equals the generator's fresh output (drift check).
  - [x] 2.2 Every committed CSV parses with `ocb_dev::timeline::parse` (allow-list, END last, < 2^31), and its `lead_us` is 500 000 + δ.
  - [x] 2.3 The `mlf1` timeline contains the issue #80 excerpt: the eight rows at 4.5000, 4.5167, 5.0167, 5.7500, 5.7667, 6.0167, 6.5000, 6.5167 s with the states the issue describes (decode the bytes, do not compare against prose only). If the times in the issue are START-relative (`t_us + lead`) and not `t_us`, say which in the test and in the README. If the excerpt does NOT match, stop and report it: the spike would not be streaming what the app streams.
  - [x] 2.4 The `mlf1` timeline has 72 events (the pre-fix count from H.50). A different count is reported, not "fixed".
  - [x] 2.5 The `mlf2` timeline differs from `mlf1` only in the modifier-lead rows (assert which ones move, by one frame); the note-button press times are the same.
  - [x] 2.6 Red proofs (E3-A2, E4-A3, E5-A3): one per test (mutate the generator or a committed CSV, see an assertion failure, restore). Use `tools/red-proof.sh` if it can run a crate outside `app/`; otherwise do the same steps by hand and list each in the Debug Log with the mutation and the failing assertion.
- [x] 3. Bench documentation (AC 1-3)
  - [x] 3.1 `spikes/dw1/README.md`: purpose (issue #80, E6-A1, no fix here), how to regenerate, how to run each row, the empty results table (below, "Run table"), and the analysis rules (below, "Reading the table").
  - [x] 3.2 Add `spikes/dw1/` (generator, timelines, README) to the index in `spikes/README.md`.
  - [x] 3.3 Add row **H.51** to `docs/test-plan.md` › "Hardware-in-the-loop checks" (after H.50): the spike's bench, rig, steps in short, result `NOT RUN` until the bench.
- [x] 4. Gates before the checklist (foreground only)
  - [x] 4.1 `cargo build --release -p ocb-dev` in `app/` (the bench binary `app/target/release/ocb-dev`); `cargo build --release` of the app too, for the C0 control (`app/target/release/bonooru`).
  - [x] 4.2 `cargo test` and `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` in `spikes/dw1/gen/`.
  - [x] 4.3 `git diff --stat main -- app/ firmware/` is empty (AC 1 "no app code"); `app/Cargo.lock` unchanged.
  - [x] 4.4 No recordings, screenshots or WAVs staged (`spikes/recordings/` stays git-ignored).
- [x] 5. Commit (GPG-signed), push, open the PR (plain-prose title and body that say the bench part is pending); return the owner's bench checklist (Italian, numbered, short) built from "Bench checklist" below.

Part B (owner, at the bench)

- [ ] 6. The owner runs the checklist and reports per run which notes were silent (by listening-sheet index).

Part C (agent, after the bench)

- [ ] 7. Record the results (AC 1-3)
  - [ ] 7.1 Fill the run table in `spikes/dw1/README.md` and the H.51 result in `docs/test-plan.md` (environment line: macOS version, Switch 2 / OoT versions from the test environment, port, firmware commits, `ocb-dev` commit).
  - [ ] 7.2 Write the conclusion with the rules of "Reading the table": the cause, or the hypotheses left with what each run ruled out.
  - [ ] 7.3 Name the reproduction a fix story must turn from failing to passing: the exact CSV(s), offset(s), run count, and the dropped notes expected before the fix (E6-A1 "fails before, passes after, at the bench"). If no run drops a note, say so; the reproduction is then the C0 app control and the next step is the difference between the app and `ocb-dev` (D5).
  - [ ] 7.4 Post the table and the conclusion as a comment on issue #80 (`gh issue comment 80 --body-file …`, English, no emoji). Do not close #80 (it closes with the fix story's bench, which also runs A.1).
  - [ ] 7.5 Update `deferred-work.md` DW-1 `status:` with the spike outcome and a pointer to the issue comment.
  - [ ] 7.6 Propose (do not create) the fix story in the Completion Notes: where it goes in Epic 7 and its one AC. No fix code in this story, even if the cause is obvious.

## Dev Notes

### What this story is (and is not)

- A **bench spike** (E6-A1): reproduce DW-1 with exact timelines and record where it shows. No app code, no firmware code, no profile change in `app/profiles/`, no fix (Story 6.7's fix was built on an unconfirmed hypothesis and failed at H.50: the reason for this story).
- The deliverables: the generator and its committed timelines (bench-only tooling under `spikes/dw1/`), the run table and conclusion in `spikes/dw1/README.md`, the H.51 row, the issue #80 comment.
- `ocb-dev` streams through the same `ocb-core` link session the app uses (Story 3.4), so it isolates the timeline + controller + console path from the GUI, the countdown and the services worker.

### Decisions (made without asking; each can be changed by the owner)

- **D1 Generator as a standalone crate in `spikes/dw1/gen/`**, outside the `app/` workspace. Reason: the AC wants the exact `Timeline::to_csv` output, which only Rust can produce; a crate outside the workspace leaves `app/`, `app/Cargo.lock` and CI untouched ("no app code"). An `ocb-dev` flag for the export is Story 7.1's job, not this one's. Not in CI (throwaway, like the other spikes); its tests run by hand in the gates.
- **D2 Offsets through `start_lead_us` only.** The rows stay byte-identical to `to_csv`; δ moves every event by the same amount relative to START. Caveat to keep in mind when reading the table: START is sent by the host and is not phase-locked to the console's 8 ms HID poll or to the game's frames, so every run already starts at a random phase. A constant δ cannot change the relative spacing of events; it only adds a known shift on top of the random one. That is why each offset is run several times and why the reading rules below compare "same offset, different runs" with "different offsets".
- **D3 Runs per row:** 3 runs per offset for `mlf1` (12 runs), 2 runs per offset for `mlf2` (8 runs). Reason: enough to tell "always the same notes" from "varies run to run" without an all-day session. The owner may add runs where a row is ambiguous.
- **D4 Extra row: the H.50 cursor case** (`from_us = 2.99 s`, `mlf1`, 3 runs). H.50 saw the last note drop from that cursor, but only on the attempted-fix build; this row checks it on the current rules. Note: Greensleeves at 120 BPM has every onset on the 60 Hz grid (an eighth is 15 frames), so the slice compiles to the same relative pattern; any difference from the start rows then points at the timeline's content or length, not at rounding.
- **D5 Control row C0: the app itself,** current `main` release build, Greensleeves from the start, 2 runs, before the `ocb-dev` rows. Reason: confirms DW-1 still reproduces on today's rig. If C0 drops notes and no `ocb-dev` row does, the cause is in what the app does differently from `ocb-dev` (worker streaming, countdown, live gamepad, first input), which is itself the spike's answer.
- **D6 Listening, not measurement.** The owner marks silent notes by ear on the listening sheet (as at H.49/H.50). An optional phone or Mac recording may be kept for the owner's own replay, but it stays in `spikes/recordings/` (git-ignored) and is never committed or posted. Automatic onset analysis is Story 7.1.
- **D7 Profile source.** The generator uses the bundled profile. At C0 the agent reads the `profile loaded … source=` log line; if a user copy is active and its `[timing]` differs from the bundled one, record the difference in the table and regenerate with the same values, so C0 and the `ocb-dev` rows compile the same timeline.
- **D8 E6-A3 / E6-A4 not here.** This story touches no GUI test and no CI file; the shared fake-clock wait helper (E6-A3) goes into the first Epic 7 story that touches GUI tests, and the macOS job timing (E6-A4) into an early story that touches CI (7.1 is the natural candidate).

### Bench rig (from `docs/test-plan.md`; read, never ask)

- macOS host; Switch 2 system 23.5.0, OoT 1.1.1 (test environment block; re-check the system version on the console and record it). Controller in the Switch's top USB-C port, Pro Controller Wired Communication On, OoT running with the ocarina out in free play.
- The H.50 rig: bridge at `/dev/cu.usbmodem101` (take the single `/dev/cu.usbmodem*`), controller and bridge firmware as at H.49/H.50, not reflashed (record the INFO `fw_ver` / `bridge_ver` `ocb-dev` prints).
- `ocb-dev` melody flow (`app/tools/ocb-dev/README.md`): opens the session, waits for `link_ok` and `console_ready`, presses D-pad down 3 times (first-input quirk), then asks the owner to dismiss any controller connection or assignment screen with the Joy-Con, reopen the ocarina and press Enter; it streams, waits for `PLAYBACK_DONE` and prints `SUMMARY:` and `PASS`/`FAIL`. One invocation per run. Exit 0 = the controller played the timeline; it says nothing about what the game heard.
- E3-A3 bench start checklist: console auto-sleep off; boards plugged before tools start; Ctrl+C only to the tool's own process.

### Bench checklist (draft; the dev agent finalises it in Italian after the build, with exact commands and paths)

1. Rig as above; console auto-sleep off; ocarina out in free play.
2. C0: start `app/target/release/bonooru`, open the bundled Greensleeves, Play from start, 2 runs; mark silent notes on `notes-mlf1.md`; close the app (it holds the port).
3. For each `spikes/dw1/timelines/greensleeves-mlf1-plusXXms.csv` (00, 04, 08, 12), 3 runs: `app/target/release/ocb-dev /dev/cu.usbmodem101 <csv>`, follow its prompts, listen, mark silent notes by index.
4. The same for the four `mlf2` files, 2 runs each, on `notes-mlf2.md`.
5. `greensleeves-mlf1-cursor2990.csv`, 3 runs.
6. Send the agent: per run, the silent note indexes (or "none"), the last `SUMMARY:` line, anything odd (a connection screen, a stuck note).

### Run table (to fill in `spikes/dw1/README.md`)

| Run | Row | File | mlf | δ (ms) | Rep | Silent notes (index pitch) | Phrase 0:05-0:07 | Phrase 0:17-0:19 | `ocb-dev` verdict / SUMMARY | Notes |
|---|---|---|---|---|---|---|---|---|---|---|

### Reading the table

- Same notes silent in every run of every offset → deterministic: the cause is in the timeline content or the game's response to that input sequence, not in phase. Next: which input transition (look at the rows around the silent notes).
- Silent notes change between runs at the same offset → phase-dependent (the random start phase vs the 8 ms poll and the game frame). Offsets then add little; say so.
- Silent notes change with δ but are stable within an offset → phase is not random per run (something locks START to the console); record it, it would be a surprise worth stating.
- `mlf2` clears the drops (or reduces them) → the 1-frame modifier-lead states (U7: 1 frame sounds only 16-18/20) are implicated.
- The 0:17-0:19 phrase (same inputs as 0:05-0:07) drops too or not → context-independent or not.
- C0 drops, `ocb-dev` rows never → the app path differs from `ocb-dev` (D5).
- No row drops anything, C0 included → DW-1 did not reproduce today; record the rig and stop (the fix story cannot be written yet).

### AC → measurement (E3-A1)

| AC | Measured by | Field |
|---|---|---|
| 1 | `cargo test` in `spikes/dw1/gen/` (drift, parse, issue excerpt, 72 events); bench rows `mlf1` δ 0/4/8/12 via `ocb-dev`; `git diff --stat main -- app/ firmware/` | owner's silent-note indexes per run; `SUMMARY:`/`PASS`; empty diff |
| 2 | `mlf2` generator test (only modifier-lead rows move); bench rows `mlf2` | silent-note indexes per run |
| 3 | `spikes/dw1/README.md` conclusion; issue #80 comment; H.51 row; DW-1 status | named cause or hypotheses; named reproduction (file, δ, runs, expected silent notes) |

### Existing code to reuse (read, do not change)

- `app/core/src/pipeline/timing.rs`: `compile`, `Timeline::to_csv` (start lead line, `# note` comments, hex rows), frame rounding.
- `app/core/src/pipeline/fit.rs`: `mono`, `fit`, `FitInput`.
- `app/core/src/score/text.rs`: `parse`.
- `app/core/src/profile.rs`: `parse`, `with_timing`, `TimingField::ModifierLeadFrames`.
- `app/gui/src/song.rs`: `build_with` (the app's compile path) and `from_cursor` (the cursor slice): mirror them, do not depend on `ocb-app`.
- `app/tools/ocb-dev/src/timeline.rs`: `parse` (validation used by the tests); `app/tools/ocb-dev/tests/reference_timeline.rs` (C.35) is the precedent for "a compiled timeline is a valid `ocb-dev` file".
- `app/examples/greensleeves.txt`, `app/profiles/oot-switch2-1.1.1.toml` (`frame_rate = 60`, `min_press_frames = 3`, `min_gap_same_button_frames = 5`, `modifier_lead_frames = 1`, `start_lead_ms = 500`).

### What must keep working

- Everything in `app/` and `firmware/`: untouched by this story, so the app CI is unaffected. The PR changes only `spikes/`, `docs/test-plan.md`, `.gitignore` and `_bmad-output/`.

### Manual steps rule

- Build the release binaries before handing over the checklist; the checklist uses only files in the repo. Ode to Joy never hits "too short" and is not used here; Greensleeves is the score of issue #80 and needs no ~70 ms notes (this spike is not about the too-short path).

### Project Structure Notes

- New: `spikes/dw1/gen/` (Cargo.toml, Cargo.lock, rust-toolchain.toml, src/, tests/), `spikes/dw1/timelines/` (generated CSVs and listening sheets), `spikes/dw1/README.md`.
- Updated: `spikes/README.md` (index), `docs/test-plan.md` (H.51), `.gitignore` (`spikes/dw1/gen/target/`), `_bmad-output/implementation-artifacts/deferred-work.md` (DW-1 status, Part C), this story file, `sprint-status.yaml`.
- Never committed: `_bmad/`, skill folders, `.claude/`, `spikes/recordings/`, any audio, video or screenshot of the game.

### Project Context Rules

- No `project-context.md` in the repo. Rules from the retros that apply here: E6-A1 (reproduce first; this story is its first application), E3-A1 (AC → measurement above), E3-A2/E4-A3/E5-A3 (red proofs for the generator tests), E3-A3 (bench start checklist), E5-A2 (no new crate; record it), E5-A6/E6-A5 (bookkeeping, PR title and body match the final scope).
- Repo content in English; commits GPG-signed, no co-author trailer, no emoji, no "closes #N" in commit messages (a closing keyword in 7b544a9 closed #80 by mistake once).

### Previous story intelligence (6.7, H.50)

- The swap probe (`dw1-probe.txt`, removed) played all 17 notes on the pre-fix build: isolated swaps do not reproduce DW-1. Do not rebuild it.
- The attempted fix (one released frame before every change of note button) changed which note dropped but did not remove drops; H.50 never played the same start position on both builds, so build and start position were confounded. This spike keeps the build fixed and varies one thing per row.
- Greensleeves compiled to 72 events before the fix (82 with it).

### Git intelligence

- `main` at `66027dc` (devlog #6). Last code story: 6.7 (PR #79, merged at `e8f019f`), which left the compile rules as in Story 6.6. Nothing in `app/` changed since.

### Latest tech information

- No new library. The generator uses the repo's own crates by path and the pinned toolchain 1.100.0.

### References

- Issue #80 (symptom, compiled events near 0:06, what was tried, hypotheses).
- `_bmad-output/planning-artifacts/epics.md` › Epic 7 › Story 7.0.
- `_bmad-output/implementation-artifacts/epic-6-retro-2026-12-18.md` › 6. Decisions (#80 spike plan), 8. Action items (E6-A1..A5).
- `_bmad-output/implementation-artifacts/deferred-work.md` › DW-1.
- `docs/test-plan.md` › Test environment, 2.1 U7, 2.3 U5, 2.4 onset jitter (two latency clusters one frame apart), `ocb-dev` bench rig (Story 3.4), H.49, H.50, A.1.
- `app/tools/ocb-dev/README.md` (run flow, timeline format, exit codes).

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (gds-dev-story, non-interactive, Part A only)

### Debug Log References

- The generator could not resolve `serde = "=1.0.229"` from crates.io (that version is yanked); the crate's `Cargo.lock` was seeded from `app/Cargo.lock` and pruned by cargo, so it pins exactly the versions the app uses. Every package in `spikes/dw1/gen/Cargo.lock` is also in `app/Cargo.lock` except `dw1-gen` itself (E5-A2: no new crate). `app/Cargo.lock` unchanged.
- Red proofs (E3-A2, E4-A3, E5-A3), `tools/red-proof.sh --cargo-dir spikes/dw1/gen --spec <spec>`: 5 of 5 as expected, .rs checksums matched.

| Proof | Test | Mutation | Result |
|---|---|---|---|
| R1-drift | `dw1_committed_files_match_the_generator` | `timelines/greensleeves-mlf1-plus04ms.csv`: `# start_lead_us: 504000` → `504001` | RED: `assertion left == right failed: greensleeves-mlf1-plus04ms.csv differs from the generator` (tests/timelines.rs:40) |
| R2-parse-lead | `dw1_committed_csvs_parse_with_ocb_dev` | `timelines/greensleeves-mlf2-plus08ms.csv`: `# start_lead_us: 508000` → `508001` | RED: `assertion left == right failed: greensleeves-mlf2-plus08ms.csv: lead` (tests/timelines.rs:81) |
| R3-excerpt | `dw1_mlf1_contains_the_issue_80_excerpt` | `timelines/greensleeves-mlf1-plus00ms.csv`: `5016667,2000088000808000` → `5016667,2400088000808000` (A held with R) | RED: `assertion left == right failed: event at t_us 5016667` (tests/timelines.rs:138) |
| R4-count | `dw1_mlf1_has_72_events` | `timelines/greensleeves-mlf1-plus00ms.csv`: row `5750000,0000088080808000` deleted | RED: `assertion left == right failed` (tests/timelines.rs:177) |
| R5-mlf2 | `dw1_mlf2_moves_only_the_modifier_lead_rows` | `gen/src/lib.rs`: `if mlf == 1 {` → `if mlf <= 2 {` (mlf2 compiled with the bundled lead) | RED: `assertion left == right failed` (tests/timelines.rs:191) |

- `cargo build --release` in `app/` prints a local `rust-objcopy` warning (stripping debug info fails: `libLLVM.dylib` missing in the 1.100.0 toolchain install); the binaries are built. Not related to this story.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created (2026-12-18).
- Part A done (2026-12-18). `spikes/dw1/gen/` (`dw1-gen`) compiles the bundled Greensleeves like the app (`example` → `build_with`, `from_cursor`) and writes 9 CSVs and 2 listening sheets into `spikes/dw1/timelines/`. Tests: drift, `ocb-dev` parse + lead `500000 + δ` + rows byte-identical to `to_csv()`, the issue #80 excerpt decoded from the bytes, 72 events, `mlf2` vs `mlf1`.
- The issue #80 excerpt matches: its times are timeline `t_us` (START-relative +0.5 s, i.e. 5.0 to 7.0 s). `mlf1` has 72 events.
- Finding F1 (issue prose, not the excerpt): the second phrase (16.5 to 18.5 s) repeats only the first six excerpt rows (B5 G5 A5 B5 with both swaps); its C6 is Y + D-pad up, not X + stick down. Pinned in the test and stated in `spikes/dw1/README.md`.
- Finding F2: `mlf2` is not "only the modifier-lead rows move" in raw `t_us`: the song offset grows by one frame, so every press and release is 16.7 ms later relative to START; in song time the presses are unchanged and only the modifier-change rows move one frame earlier. The test asserts it in song time; the README tells the bench reader that an `mlf2` row is also "+16.7 ms".
- Part B (owner bench) and Part C (results, issue #80 comment, DW-1 status, fix story proposal) pending.

### File List

- `.gitignore` (modified: `spikes/dw1/gen/target/`)
- `docs/test-plan.md` (modified: row H.51, NOT RUN)
- `spikes/README.md` (modified: `dw1/` in the index)
- `spikes/dw1/README.md` (new)
- `spikes/dw1/gen/Cargo.toml`, `spikes/dw1/gen/Cargo.lock`, `spikes/dw1/gen/rust-toolchain.toml` (new)
- `spikes/dw1/gen/src/lib.rs`, `spikes/dw1/gen/src/main.rs`, `spikes/dw1/gen/tests/timelines.rs` (new)
- `spikes/dw1/timelines/greensleeves-mlf1-plus00ms.csv`, `-plus04ms.csv`, `-plus08ms.csv`, `-plus12ms.csv` (new, generated)
- `spikes/dw1/timelines/greensleeves-mlf2-plus00ms.csv`, `-plus04ms.csv`, `-plus08ms.csv`, `-plus12ms.csv` (new, generated)
- `spikes/dw1/timelines/greensleeves-mlf1-cursor2990.csv` (new, generated)
- `spikes/dw1/timelines/notes-mlf1.md`, `spikes/dw1/timelines/notes-mlf2.md` (new, generated)
- `_bmad-output/implementation-artifacts/7-0-bench-spike-reproduce-the-dropped-notes-issue-80.md` (this file)
- `_bmad-output/implementation-artifacts/sprint-status.yaml` (7-0 in-progress)

### Change Log

- 2026-12-18: Part A: generator, timelines, listening sheets, README with the empty run table, H.51 row (NOT RUN). Status in-progress (Part B pending).

## Partial bench results (parked 2026-12-21)

The owner parked Part B after two calibration runs and asked to move on with Epic 7. The story stays `in-progress` and PR #83 stays a draft until Part B and Part C are finished.

What was run, on `/dev/cu.usbmodem2101` (the bridge enumerated there, not on `usbmodem101` as at H.50):

| Run | Timeline | ocb-dev result | Silent notes (by ear) |
|-----|----------|----------------|-----------------------|
| cal-1 | greensleeves-mlf1-plus00ms.csv | PASS, 72 events, PLAYBACK_DONE yes, 162 frames, 0 resends, 0 rewinds, NAKs none; debug dropped_bytes=1 watchdog_trips=1 | 11 C6, 13 A5, 22 E6 |
| cal-2 | greensleeves-mlf1-plus00ms.csv | PASS, same counters (dropped_bytes=1 watchdog_trips=1) | some of 11, 13, 22 sounded this time (not itemised) |

Observations so far:
- The drop reproduces with the app out of the loop (ocb-dev only) and is not deterministic: the same timeline at the same offset dropped a different set of notes on two runs, which fits the "START is not phase-locked to the console" note in D2.
- The bridge reports fw_ver and bridge_ver as [0, 0, 0] in the INFO line; worth checking against the expected versions before Part B resumes.
- A mic-based detector (MacBook microphone, pitch per note window) was tried to replace marking by ear. It did not produce usable results on the real recordings (octave and alignment were wrong), so it is not part of the spike; marking by ear stays the method. The recordings are kept locally under the git-ignored `spikes/recordings/`.

Still open: the rest of the run table (C0, the offsets +4/+8/+12 ms, mlf2, the cursor case), Part C (README table, conclusion on issue #80, DW-1 status, proposed fix story).
