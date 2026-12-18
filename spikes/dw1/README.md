# spikes/dw1: bench spike for the dropped notes (issue #80, DW-1)

Story 7.0, the first application of the Epic 6 retrospective's E6-A1 ("reproduce first, then fix"). Some notes of the bundled "Greensleeves" never sound on the Switch, with nothing in the log (H.49 F1, H.50). This spike streams the exact timeline the app streams through `ocb-dev`, from start offsets a fraction of a frame apart, with `modifier_lead_frames` 1 and 2, and records which notes drop. **No app code, no firmware, no profile change and no fix here.**

Bench-only tooling: not shipped, not in CI. Nothing under `app/` or `firmware/` is changed by this spike.

## Contents

| Path | What |
|---|---|
| `gen/` | `dw1-gen`, a standalone Rust crate (outside the `app/` workspace, own `Cargo.lock`, toolchain pinned like `app/`). It depends only on `ocb-core` (and `ocb-dev` for its tests) by path: no crates.io dependency of its own, `app/Cargo.lock` unchanged |
| `timelines/` | The generated files (committed; regenerate, do not edit by hand) |
| `timelines/greensleeves-mlf1-plus{00,04,08,12}ms.csv` | Greensleeves with the bundled profile (`modifier_lead_frames = 1`), start lead 500 ms + δ |
| `timelines/greensleeves-mlf2-plus{00,04,08,12}ms.csv` | The same with `modifier_lead_frames = 2` (`profile::with_timing` on the bundled profile text) |
| `timelines/greensleeves-mlf1-cursor2990.csv` | The H.50 cursor case: the app's Play from the cursor at 0:02.99 (`from_cursor`, `from_us = 2 990 000`), `modifier_lead_frames = 1`, δ = 0 |
| `timelines/notes-mlf1.md`, `notes-mlf2.md` | Listening sheets: one row per press with its index, START-relative time, bar, pitch, fingering and the issue #80 phrase markers (P1, P2); `notes-mlf1.md` also has the cursor slice's times |

## How the timelines are made

The generator compiles `app/examples/greensleeves.txt` with `app/profiles/oot-switch2-1.1.1.toml` exactly like the app does for the bundled example (`app/gui/src/song.rs`: `example` → `build_with` at tempo 100 %, no manual transpose → `score::text::parse` → `pipeline::mono` → `pipeline::fit` → `pipeline::compile`; `from_cursor` for the cursor slice). It mirrors those few lines; it does not import `ocb-app`.

Each CSV is `Timeline::to_csv()` byte for byte, with two changes only: a first comment line naming the variant, the offset, the source commit (the last commit that touched `app/core`, the example or the profile) and the generator command, and the `# start_lead_us:` line set to `500000 + δ`. Shifting the start lead moves every event by δ relative to START and keeps their spacing (Story 7.0 D2).

Regenerate from the repo root (toolchain 1.100.0):

```
cargo run --manifest-path spikes/dw1/gen/Cargo.toml
```

Tests (no hardware), from `spikes/dw1/gen/`: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`. They check that the committed files equal a fresh run, that `ocb-dev` parses every CSV (lead `500000 + δ`), that the `mlf1` timeline holds the issue #80 excerpt (decoded from the bytes) and has 72 events, and how `mlf2` differs from `mlf1`.

### Facts the tests pinned down

- **Issue #80's times are timeline `t_us`** (µs from START as written in the CSV), not START-relative. The excerpt rows are at `t_us` 4 500 000 … 6 516 667; START-relative (`t_us + start_lead_us`) they are 5.000 … 7.017 s, the "0:06" of the issue. The listening sheets show START-relative times.
- **72 events** for `mlf1`, the pre-fix count of H.50.
- **The second phrase (P2, 16.5 to 18.5 s `t_us`) repeats the first six excerpt rows exactly** (B5 G5 A5 B5 with both direct swaps), but not the last two: it reaches C6 as Y + D-pad up (Y released at 18.4333 s, D-pad up at 18.5000 s), not X + stick down. The issue's "the same inputs" holds for the B5 G5 A5 B5 part only.
- **`mlf2` shifts the whole song one frame later relative to START.** The lead offset before the first note is `modifier_lead_frames` frames, so with 2 every press and release is 16.7 ms later in `t_us`; in song time (`t_us` minus `song_offset_us`) the presses are unchanged and only the modifier-change rows move, one frame earlier. Same 72 events, same states, same order. When reading the table, an `mlf2` row is therefore also "+16.7 ms" relative to the matching `mlf1` row.

## Bench (Part B, the owner)

Rig as in `docs/test-plan.md` (Test environment, H.50): macOS, Switch 2 with OoT 1.1.1, controller in the Switch's top USB-C port, Pro Controller Wired Communication On, bridge at the single `/dev/cu.usbmodem*` (H.50: `/dev/cu.usbmodem101`), controller and bridge firmware as at H.49/H.50, not reflashed. E3-A3: console auto-sleep off; both boards plugged before any tool starts; Ctrl+C only to the tool's own process.

Binaries (release, built from this branch; `app/` is unchanged from `main`):

```
cargo build --release -p ocb-dev     # in app/ -> app/target/release/ocb-dev
cargo build --release                # in app/ -> app/target/release/bonooru
```

Order of the rows (D3, D4, D5):

1. **C0, the app (2 runs).** `app/target/release/bonooru`, open the bundled "Greensleeves", Play from the start. Mark the silent notes on `timelines/notes-mlf1.md`. The agent reads the `profile loaded … source=` line in `~/Library/Logs/Bonooru/bonooru.log`: if a user copy is active and its `[timing]` differs from the bundled one, the difference is recorded here and the timelines are regenerated with the same values (D7). Quit the app before `ocb-dev` (it holds the port).
2. **`mlf1`, δ = 0, 4, 8, 12 ms (3 runs each, 12 runs).** `app/target/release/ocb-dev /dev/cu.usbmodem101 spikes/dw1/timelines/greensleeves-mlf1-plus00ms.csv` (then `plus04ms`, `plus08ms`, `plus12ms`). Follow the tool's prompts (dismiss any controller screen with the Joy-Con, reopen the ocarina, Enter). Mark silent notes on `notes-mlf1.md` by index.
3. **`mlf2`, δ = 0, 4, 8, 12 ms (2 runs each, 8 runs)**, the `greensleeves-mlf2-plus…ms.csv` files, on `notes-mlf2.md`.
4. **Cursor (3 runs)**: `greensleeves-mlf1-cursor2990.csv`; its notes are `notes-mlf1.md` #5 to the end, at the times of the "Cursor 2.99" column.

Each `ocb-dev` run ends with `SUMMARY:` and `PASS`/`FAIL`. Exit 0 means the controller played the timeline; it says nothing about what the game heard (the ear decides, D6). A phone or Mac recording for the owner's own replay may be kept in `spikes/recordings/` (git-ignored); it is never committed or posted.

## Run table

Filled after the bench (Part C). Silent notes are listening-sheet indexes with their pitch (e.g. `8 G5`), or `none`.

Environment: _to fill (macOS version, Switch 2 system and OoT version, bridge port, INFO `fw_ver` / `bridge_ver`, `ocb-dev` commit, profile source at C0)_

| Run | Row | File | mlf | δ (ms) | Rep | Silent notes (index pitch) | Phrase 0:05-0:07 | Phrase 0:17-0:19 | `ocb-dev` verdict / SUMMARY | Notes |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | C0 | app, Play from start | 1 | – | 1 | | | | – | |
| 2 | C0 | app, Play from start | 1 | – | 2 | | | | – | |
| 3 | mlf1 | `greensleeves-mlf1-plus00ms.csv` | 1 | 0 | 1 | | | | | |
| 4 | mlf1 | `greensleeves-mlf1-plus00ms.csv` | 1 | 0 | 2 | | | | | |
| 5 | mlf1 | `greensleeves-mlf1-plus00ms.csv` | 1 | 0 | 3 | | | | | |
| 6 | mlf1 | `greensleeves-mlf1-plus04ms.csv` | 1 | 4 | 1 | | | | | |
| 7 | mlf1 | `greensleeves-mlf1-plus04ms.csv` | 1 | 4 | 2 | | | | | |
| 8 | mlf1 | `greensleeves-mlf1-plus04ms.csv` | 1 | 4 | 3 | | | | | |
| 9 | mlf1 | `greensleeves-mlf1-plus08ms.csv` | 1 | 8 | 1 | | | | | |
| 10 | mlf1 | `greensleeves-mlf1-plus08ms.csv` | 1 | 8 | 2 | | | | | |
| 11 | mlf1 | `greensleeves-mlf1-plus08ms.csv` | 1 | 8 | 3 | | | | | |
| 12 | mlf1 | `greensleeves-mlf1-plus12ms.csv` | 1 | 12 | 1 | | | | | |
| 13 | mlf1 | `greensleeves-mlf1-plus12ms.csv` | 1 | 12 | 2 | | | | | |
| 14 | mlf1 | `greensleeves-mlf1-plus12ms.csv` | 1 | 12 | 3 | | | | | |
| 15 | mlf2 | `greensleeves-mlf2-plus00ms.csv` | 2 | 0 | 1 | | | | | |
| 16 | mlf2 | `greensleeves-mlf2-plus00ms.csv` | 2 | 0 | 2 | | | | | |
| 17 | mlf2 | `greensleeves-mlf2-plus04ms.csv` | 2 | 4 | 1 | | | | | |
| 18 | mlf2 | `greensleeves-mlf2-plus04ms.csv` | 2 | 4 | 2 | | | | | |
| 19 | mlf2 | `greensleeves-mlf2-plus08ms.csv` | 2 | 8 | 1 | | | | | |
| 20 | mlf2 | `greensleeves-mlf2-plus08ms.csv` | 2 | 8 | 2 | | | | | |
| 21 | mlf2 | `greensleeves-mlf2-plus12ms.csv` | 2 | 12 | 1 | | | | | |
| 22 | mlf2 | `greensleeves-mlf2-plus12ms.csv` | 2 | 12 | 2 | | | | | |
| 23 | cursor | `greensleeves-mlf1-cursor2990.csv` | 1 | 0 | 1 | | – | | | |
| 24 | cursor | `greensleeves-mlf1-cursor2990.csv` | 1 | 0 | 2 | | – | | | |
| 25 | cursor | `greensleeves-mlf1-cursor2990.csv` | 1 | 0 | 3 | | – | | | |

The owner may add runs where a row is ambiguous (append rows, keep the numbering).

## Reading the table

START is sent by the host and is not phase-locked to the console's 8 ms HID poll or to the game's frames, so every run already starts at a random phase; a constant δ only adds a known shift on top of it. Hence several runs per offset, and these rules:

- Same notes silent in every run of every offset: deterministic. The cause is in the timeline content or the game's response to that input sequence, not in phase. Next: which input transition (the rows around the silent notes).
- Silent notes change between runs at the same offset: phase-dependent (the random start phase against the 8 ms poll and the game frame). Offsets then add little; say so.
- Silent notes change with δ but are stable within an offset: phase is not random per run (something locks START to the console). Record it; it would be a surprise worth stating.
- `mlf2` clears the drops (or reduces them): the 1-frame modifier-lead states are implicated (U7: 1 frame sounds only 16-18/20). Remember that `mlf2` also moves every press one frame later relative to START.
- P2 (0:17-0:19) drops too, or not: the drop is context-independent, or not (P2 repeats P1's B5 G5 A5 B5 inputs, not its C6).
- C0 drops and no `ocb-dev` row does: the app path differs from `ocb-dev` (worker streaming, countdown, live gamepad, first input), which is itself the answer (D5).
- No row drops anything, C0 included: DW-1 did not reproduce today. Record the rig and stop; the fix story cannot be written yet.

## Conclusion

_To fill after the bench (Part C): the cause, or the hypotheses left with what each run ruled out, and the reproduction a fix story must turn from failing to passing (exact CSV, offset, run count, expected silent notes)._
