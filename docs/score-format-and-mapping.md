# Bonooru: Score format and note mapping

*Converted from the author's org-roam notes on 2026-11-19. This file is now the reference in the repo.*

Topic: Bonooru (author's notes)

## Pipeline

```mermaid
flowchart TB
  MID[".mid"] --> NRM
  TXT["text score"] --> NRM["Note list<br/>(pitch, start, dur)"]
  NRM --> MONO["Mono reduction<br/>track/channel, skyline"]
  MONO --> FIT["Range fit<br/>transpose"]
  FIT --> FING["Fingering<br/>min-cost path"]
  FING --> QNT["Timing rules<br/>frame grid, min press/gap"]
  QNT --> TL["Timeline<br/>(t_us, state)"]
  PROF[("Mapping profile")] --> FIT & FING & QNT
```

Common internal model (`ocb_core::score`, Story 5.2): a list of notes `(midi_pitch, start_us, duration_us)` in integer µs from the score start, plus the title, the tempo map and the score's transpose. Both input formats produce it.

## Steps

| Step           | Rule                                                                                                                                                                                     |
|----------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Mono reduction | user picks track/channel; a chord (notes with the same start) → its highest note ("skyline"; among equal pitches the first in input order); overlaps → cut the earlier note at the next start (notes a few ticks apart are an overlap, not a chord); zero-length results dropped (`ocb_core::pipeline::mono`, Story 5.4) |
| Range fit      | base = written pitch + the score's `transpose`; try every shift in −24…+24 semitones and keep the one with the fewest notes outside the profile range. Ties go to the most notes on natural pitch classes (C D E F G A B), then the smallest shift, then the positive one (owner decision 2026-11-28: natural notes before size, so Ode to Joy gets +12, not +11). A manual shift replaces it (clamped to ±24). Left-over notes are octave-folded into the range (up when below, down when above), or dropped when no octave of them lies inside (a range narrower than an octave). Always reported: in range / folded / dropped and every affected note. "% in range" (track picker) = the mono notes in range after the automatic shift, before folds, rounded, and 100 only when every note is in range (99 at most otherwise) (`ocb_core::pipeline::fit`, `percent_in_range`, Story 5.4) |
| Fingering      | each pitch has 1+ input combos; choose the sequence with lowest total cost (Viterbi / DP over the profile's fingerings, the weights below; ties go to the earliest fingering in profile order). A note too short to play (below) is left out, and the path is computed again without it (`ocb_core::pipeline::compile`, Story 5.5) |
| Timing rules   | integer frames at `frame_rate`: onset and end frame = `round(µs × fr / 1 000 000)`, a frame's time = `round(k × 1 000 000 / fr)` µs, and every event is shifted by `modifier_lead_frames` (L) so the first note's modifiers can lead it. Onsets never move. Modifiers (D-pad, stick) change L frames before an onset when they differ from the previous note's, and stay set until the next change (neutral only at the end). Steal time from the previous note: release = `min(max(end, onset + P), next onset − need)`, with need = G (`min_gap_same_button_frames`) for the same button, max(G, L) for the same button with a modifier change, max(Go, L) for different buttons with a modifier change, and Go (`min_gap_other_button_frames`, Story 6.7, DW-1) for different buttons without one. So a note button is never pressed in the frame another one is released when Go ≥ 1 (the bundled value), and Go = 0 gives the timeline of Stories 5.5–6.6 byte for byte. So the shortest onset spacing two different note buttons can be played at is now P + Go frames (P + max(Go, L) with a modifier change; P + max(G, L) for the same button); a closer pair takes another fingering or the later note is too short. At most one note button held (U3). A note that cannot get P (`min_press_frames`) frames is too short (even with the timing-aware fingering): the latest such note is left out, one at a time, counted ("N notes too short"), and the rest is timed again without it. A note longer than S = `max_sustain_ms` in frames (floored) is pressed for S, released for G and pressed again; the last press ends at the note's release and lasts at least P (the split before it moves earlier), and the count is reported (U1) A note whose release would reach 2^31 µs is left out and reported (`beyond_limit`). |
| Timeline       | absolute µs events of full canonical controller states (AD-10; only L R A X Y, D-pad up/down, the left stick: AD-9), strictly increasing and below 2^31; equal consecutive states merged; the last event is `NEUTRAL\|END` at the last release; START `lead_us` = the profile's `start_lead_ms`. Each press carries an annotation (note index, pitch, fingering) that is never sent; `Timeline::to_csv` writes the `ocb-dev` file (annotations as `# note …` lines). See [Link protocol](link-protocol.md) |

### Fingering cost

| Transition                        |                     Cost |
|-----------------------------------|-------------------------:|
| no modifier change                |                        0 |
| D-pad change                      |                        1 |
| stick change                      |                        2 |
| stick passes through centre (↑→↓) |                       +1 |
| same button retriggered           | +1 (needs a release gap) |
| non-natural fingering             |        0.1 (tie breaker) |
| a transition that cannot be timed |                        ∞ |

Weights live in the profile's `[cost]` table (keys `dpad_change`, `stick_change`, `stick_through_centre`, `same_button_retrigger`, `non_natural`; "no modifier change" is 0 and has no key). They are a **design default, not measured**: the data supports only the order no change < D-pad change < stick change (the D-pad steps at once, the stick glides: U4, test plan rows 1.5 and 2.3), not the numbers. Story 5.5 implements them as given (`ocb_core::pipeline::compile`). A transition whose onsets are closer than the minimum press plus the release gap it needs (`min_gap_same_button_frames` for the same button, `min_gap_other_button_frames` for another button, `modifier_lead_frames` for a modifier change, the larger when both apply) cannot be timed and costs infinity, so a fast repeated note takes an alternative fingering, such as A then Y + stick↓ for two A5s 4 frames apart, instead of being dropped as too short. Ties go to the earliest fingering in profile order. The weights are tuned after listening (Story 1.6 material, Epic 7). The reference-piece golden (`app/core/tests/fixtures/scores/reference.timeline.csv`) records what they choose today: 12 of its 37 notes use non-chart fingerings with two modifiers.

## Mapping profile (TOML, one per game version)

Source of truth: [`app/profiles/oot-switch2-1.1.1.toml`](../app/profiles/oot-switch2-1.1.1.toml) (bundled default for OoT 1.1.1, Story 1.5). Every value there has a comment with its test plan row and a tag (`MEASURED`, `MARGIN`, `OWNER CHOICE`, `ESTIMATE`, `DESIGN DEFAULT`, `REFERENCE`: taken from a public source, not played on the console). Shape (abridged; the rules are in › Loading and validation below):

```toml
schema = 3                 # integer (AD-17); 2 since Story 5.6 ([[songs]]); 3 since Story 6.7 (min_gap_other_button_frames)

[profile]
name = "OoT Switch 2"      # (name, game_version) = what a user copy overrides (AD-17)
game_version = "1.1.1"
frame_rate = 60            # U10: frame period 16.67 ms when the picture changes (test plan 2.5)

[buttons]                  # natural pitches, sounding (MIDI numbers, test plan 1.1 / 1.9)
L = 74  # D5
R = 77  # F5
A = 81  # A5
Y = 83  # B5
X = 86  # D6

[modifiers]                # semitone offsets, then the stick as canonical state bytes (AD-10)
dpad_up = 1
dpad_down = -1
stick_up = 2               # only at full travel (U6)
stick_down = -2
stick_up_ly = 0x00         # wire Y 0xE00
stick_down_ly = 0xFF       # wire Y 0x20C
stick_lx = 0x80            # centred: any X component reduces the bend

[range]                    # sounding pitch: the game plays one octave above the community chart
low = 71    # B4
high = 89   # F6

[timing]                   # *_frames = integer frames on the frame grid (ms in the comments); *_ms = ms
min_press_frames = 3            # 50 ms: measured 2 frames (U7, test plan 2.1) + 1 frame margin
min_gap_same_button_frames = 5  # 83.3 ms: owner choice, not a measured limit (U2, test plan 2.2)
min_gap_other_button_frames = 1 # 16.7 ms all released between two different note buttons: margin (DW-1, H.49 F1; H.50)
modifier_lead_frames = 1        # 16.7 ms: measured 0 frames (U5, test plan 2.3) + 1 frame margin
max_sustain_ms = 6000           # measured 6500 ms on A (U1, test plan 1.10) - 500 ms margin; L R Y X assumed equal
start_lead_ms = 500             # design default, not measured

[cost]                     # fingering cost weights, design default (not measured), see above
dpad_change = 1
stick_change = 2
stick_through_centre = 1
same_button_retrigger = 1
non_natural = 0.1

[[fingerings]]             # 45 rows: every button x D-pad x stick combination (test plan 1.9)
button = "L"
dpad = "down"              # none / up / down
stick = "down"             # none / up / down
pitch = 71                 # measured sounding pitch = button + D-pad offset + stick offset
chart = true               # true for the 19 chart fingerings

[[songs]]                  # 12 official songs (Story 5.6); sounding pitches
title = "Song of Time"
pitches = [81, 74, 77, 81, 74, 77]
```

Why these units: the three grid values are integer frames because every measurement is in frames and the pipeline snaps to the frame grid (2 or 5 frames in ms are not integers, so ms would risk off-by-one rounding at the snap). `max_sustain_ms` and `start_lead_ms` are not on the frame grid.

### Loading and validation (Story 5.1)

Only the core `profile` module (`ocb_core::profile`) parses a profile (AD-17); everyone else gets a validated `Profile`. The steps:

1. **TOML.** A syntax error is refused with its line (`reason=parse`).
2. **Schema.** `schema` must be an integer. This version reads schema **3**. An older schema goes through the migration chain, one step `N → N + 1` at a time. The chain has one step, 2 → 3 (Story 6.7): it inserts `timing.min_gap_other_button_frames = 1` and refuses a schema-2 `[timing]` that already has that key (an unknown key at schema 2), so the owner's schema-2 user copy keeps loading (`profile loaded … schema=3 source=user`). Schema 1 has no step (see › Official songs). A newer schema, a missing or non-integer one, or an older one with no path is refused (`reason=schema`) and never guessed.
3. **Shape.** Every key above is required, and an unknown key is refused (a typo such as `min_pres_frames` must not silently fall back to a default). A wrong type is refused too (`reason=invalid`, with the line for a file at the current schema; a migrated file has no line to point to).
4. **Values** (`reason=invalid`, naming the field, the value and the rule):
   - `name` and `game_version` must not be empty or start or end with spaces, and `frame_rate` is 1–240.
   - Button pitches and the range are MIDI 0–127, with `low < high`.
   - Modifier offsets are −12…+12, and stick bytes are 0–255.
   - The timing values are > 0 (the lead, the start lead and `min_gap_other_button_frames` may be 0) and at most 600 frames or 600 000 ms. `min_gap_other_button_frames` has no AD-15 floor and is not a Settings field: Settings keeps its five timing fields, and Reset to defaults leaves this key as it is.
   - `max_sustain_ms` must be above the min press.
   - Cost weights are finite and ≥ 0.
   - Fingerings use a known button, D-pad and stick. Each pitch lies inside the range, no (button, dpad, stick) appears twice, and every pitch of the range has at least one fingering.
5. **Timing floor (AD-15).** `min_press_frames` and `min_gap_same_button_frames` must last at least `2 × max(report_period_us, frame time)`. The frame time is `1 000 000 / frame_rate` µs, rounded down (16 666 at 60 Hz). At load the report period is unknown, so 2 frames is the floor. Once the controller's `INFO.report_period_us` is known, `Profile::check_report_period` applies the full rule (Play gating, Epic 6).

**Official songs (Story 5.6, FR-05b).** `[[songs]]` is required and holds at least one song (an empty list would turn the warning off). Each song has a non-empty, unique `title` and 2–16 sounding `pitches` inside the range. The game recognises a song by its pitch sequence, at any tempo and with any fingering, and the recognised song ends free play (test plan 1.8). So the pipeline reports every occurrence of a song as consecutive **presses** (after the fit, the too-short removal and the time limit; a long note's sustain re-press counts as a press of its own, because the game hears it as another note) as a warning (`CompileReport::songs`: the title and the note indexes). It never changes the fingering or the timeline. The bundled OoT profile lists the 12 official songs: Zelda's Lullaby is measured (test plan 1.8), and the other eleven are taken from a public guide (tag `REFERENCE`). The Scarecrow's Song is composed by the player and is not listed. Song titles appear only in this data and in the warning (UX-DR63). A schema-1 file is refused: a migration would have to invent the songs.

**User copies.** A user copy is any `*.toml` file (extension in any case, not a dot-file such as `._x.toml`) in `<config dir>/profiles/`:
- macOS: `~/Library/Application Support/Bonooru/profiles/`
- Windows: `%APPDATA%\Bonooru\config\profiles\`
- Linux: `$XDG_CONFIG_HOME/bonooru/profiles/` (default `~/.config/bonooru/profiles/`)

The file name is free. A valid copy with the bundled default's `name` and `game_version` overrides the bundled default, and when there are several, the first by file name wins.

A file that cannot be read (not a regular file, larger than 1 MiB, no permission), parsed, migrated or validated is **refused**, and so is a `profiles` folder that cannot be listed. When a refusal leaves the bundled default in use, Settings (Story 5.13) shows "This mapping profile can't be read by this version. Defaults are in use." When another file is the user copy in use, the message is not shown, because it would be false. A valid file with another identity, or a second valid match, is **ignored**.

At start the app writes one `profile` line per file and then the one in use:
- `profile refused file="<f>" reason=<read|parse|schema|invalid> detail="…"`
- `profile ignored file="<f>" reason=<other_identity|duplicate>`
- `profile loaded name="…" game_version="…" schema=… source=<bundled|user> file=<"f"|->`

Logs carry file names only, never paths; names and details are quoted, with control characters turned into spaces, so a file name cannot forge a line. App settings live in a separate file, `<config dir>/settings.toml`, never inside a profile.

**Editing in the app (Story 5.13).** Settings › Advanced edits the five `[timing]` values. The edit is a line edit made by the core `profile` module (`with_timing`): only the value of that key's line in `[timing]` changes; comments, the indentation, a trailing comment and the line ends (LF or CRLF) are kept, and the new text must pass the same validation as a file read at start (so the GUI never writes a profile the app would refuse; a stepper end whose next value would be refused is disabled). Which file is written:
- the user copy in use, if there is one;
- else a new `<config dir>/profiles/oot-switch2-1.1.1.toml`, made from the bundled text with the edit applied;
- a file of that name that exists but is not the one in use (refused, or another `name` / `game_version`) is never overwritten: the edit is refused with "A profile file with this name exists but is not in use."

The write is atomic (a temp file of its own, synced, renamed; a user copy that is a symlink stays one, the file it points to gets the edit, and the file's permissions are kept) and runs on a background thread; the app uses the new values only after the file is written, and recompiles a loaded song with them. "Reset to defaults" writes the bundled values of the five keys into the user copy (the rest of the file untouched). "Open profile file" opens the user copy in the system's default app (creating it from the bundled text first when there is none; with a refused copy, the refused file), or the `profiles` folder when that fails. When a file named `oot-switch2-1.1.1.toml` exists but is not the one in use, it opens the `profiles` folder instead (not that file, which the app ignores) and shows "A profile file with this name exists but is not in use.". A valid user copy whose `[timing]` lines are written so the line edit cannot change them (quoted keys, a dotted key or an inline table) is not edited in the app: Advanced says "This profile's timing can't be edited here. Use Open profile file." and its fields and Reset are disabled. The files are read again each time Settings opens, so a hand edit made with "Open profile file" shows there; an edit in the app then writes the app's version over the file. More lines: `profile saved file="<f>" field=<key> value=<n>` (or `reset=defaults`), `profile error reason="…"`, `profile created file="<f>"`, `profile opened file="<f>"` (or `folder="profiles"` after `profile open error reason="…"`).

## Text score format

Parsed by `ocb_core::score::text` (Story 5.2) into the common note model. Example:

```text
# title: Ode to Joy (excerpt)
tempo 120          # quarter notes per minute
transpose 0
E4/4 E4/4 F4/4 G4/4 | G4/4 F4/4 E4/4 D4/4 |
C4/4 C4/4 D4/4 E4/4 | E4/4. D4/8 D4/2 |
r/4                # rest
```

**Tokens.** Tokens are separated by spaces, tabs or line breaks (LF, CRLF or a lone CR); `|` may touch its neighbours (`E4/4|F4/4`).

| Token | Meaning |
|---|---|
| `D5/4`, `c#4/8.`, `Bb3/16` | a note: `<name><accidental?><octave>/<denominator>[.]`. The name is A–G in any case, at most one `#` or `b`, the octave 0–9, the denominator 1, 2, 4, 8 or 16, and a trailing `.` makes it dotted (× 1.5). |
| `r/4`, `R/2.` | a rest: the same lengths |
| `E4:250`, `r:500` | a raw duration in ms (1–60 000), for non-metric tests |
| `\|` | a bar check |
| `tempo 90` | quarter notes per minute, 20–400, anywhere; the number must be on the same line. The default is 120 until the first `tempo`. |
| `transpose -12` | −24…+24, at most once, before the first note or rest |
| `# …` | a comment to the end of the line, when `#` starts a token. Inside a token, `#` is a sharp: `C#5/4`. |
| `# title: Name` | the title (the first non-empty one; later ones are plain comments) |

**Pitch.** The written pitch in scientific notation: C4 = 60, A4 = 69, MIDI numbers, the same as in `.mid` files. The parser does not move notes into the ocarina's sounding range; the range fit does (Story 5.4), and it adds the score's `transpose` to the user's.

**Time.** A whole note is 64 units. One unit lasts `3 750 000 / bpm` µs. Every position is computed from the start of its tempo segment, so a long score never drifts. A `tempo` change or a raw `ms` duration starts a new segment. Rests are gaps. A note lasts from its start to the next position.

**Bar checks.** The reference length is the most common length among the closed bars from bar 2 on (on a tie, the earliest), so one wrong bar is the one reported. Bar 1 may be a pickup and the last bar may be shorter; neither may be longer. Every other bar must match the reference. A bar that holds a raw `ms` duration or a bad token is not checked. An empty bar (`||`, or a leading `|`) is not a bar and takes no number. With no closed bar from bar 2 on, nothing is checked. A wrong bar is reported on the `|` that closes it, or on the last token of the last bar.

**Limits.** Pitch at most G9 (127). A score lasts at most 2^31 − 1 µs (about 35 minutes; the timeline limit, AD-15) and holds at most 100 000 notes and rests.

**Errors.** The parser never stops at the first error: it reports every error in text order, and its score is the last valid parse, everything before the first token or limit error, so the editor can keep drawing it (Epic 9). A bar-length error leaves every note valid, so it does not cut the score. Each error has a line, a column span (characters, 1-based, end exclusive), a message and a fix line:

| Example | Message | Fix |
|---|---|---|
| `D5/q` | Unknown note length “q”. | Use 1, 2, 4, 8 or 16, e.g. D5/4. |
| `H4/4` | Unknown note “H4/4”. | Write a note like D5/4, a rest like r/4, or tempo 120. |
| `D/4` | Note “D/4” has no octave. | Add an octave from 0 to 9, e.g. D5/4. |
| `D10/4` | Octave “10” is out of range. | Use an octave from 0 to 9, e.g. D5/4. |
| `A9/4` | Note “A9” is above the highest MIDI note (G9). | Use a lower octave. |
| `D5` | Note “D5” has no length. | Add a length, e.g. D5/4. |
| `C##4/4` | Only one sharp or flat per note: “C##4/4”. | Use one # or b, e.g. C#4/4. |
| `E4:0` | Duration “0” ms is out of range. | Use 1 to 60000 ms, e.g. E4:250. |
| `tempo` (no number, or `tempo 120.5`) | “tempo” needs a number. | Write e.g. tempo 120. |
| `tempo 10` | Tempo “10” is out of range. | Use 20 to 400, e.g. tempo 120. |
| `transpose` (no number) | “transpose” needs a number. | Write e.g. transpose -12. |
| `transpose 30` | Transpose “30” is out of range. | Use -24 to 24, e.g. transpose -12. |
| a second `transpose`, or one after a note | Transpose can only be set once, before the first note. | Move it to the top of the score. |
| a short bar 3 | Bar 3 is 3/4 long; the first full bar is 4/4. | Check the note lengths in bar 3. |
| over 35 minutes | The score is longer than 35 minutes. | Split it into shorter scores. |
| over 100 000 notes and rests | The score has more than 100000 notes and rests. | Split it into shorter scores. |

## MIDI import

Read by `ocb_core::score::midi` (Story 5.3) with the `midly` crate (alloc only: no file access, no threads) into the common note model. The result is one row per (track, channel) that has notes. The track picker (Story 5.7) lists these rows as "name · ch N · N notes · N % in range".

- **Files:** Standard MIDI Files, format 0, 1 or 2, with metrical (ticks per quarter) or SMPTE timing.
- **Rows:** `name` is the track's name meta event, else "Track N" (1-based). `channel` is 1–16. Channel 10 (percussion) is skipped.
- **Tempo:** formats 0 and 1 merge the tempo events of every track into one map; format 2 gives each track its own. The default is 120 bpm (500 000 µs per quarter) until the first tempo event. Ticks become µs per tempo segment from the segment start, as for text scores, so nothing drifts. With SMPTE timing a tick has a fixed length (`1 000 000 / (fps × subframes)` µs; code −29 is 29.97 fps exactly, `1 001 000 000 / (30 000 × subframes)`), tempo events are ignored, and the map reports a fixed 120 bpm. In format 2 the import's `tempos` is the first track's map, and each row's score uses its own track's map.
- **Notes:**
  - A Note On (velocity > 0) lasts until the matching Note Off, or a Note On with velocity 0, on the same channel and key.
  - A Note On on a sounding key ends the earlier note and starts a new one. An Off for that key at the same tick belongs to the earlier note, so the new one keeps sounding.
  - An unmatched Note Off is ignored.
  - A note still open at the end of its track ends at the track's last event.
  - Zero-length notes are dropped.
  - Notes are sorted by start, then pitch.
- **A row as a score:** title = the track's first non-blank name; tempo = the tempo at its first note, rounded to the nearest bpm; the tempo map; transpose 0.
- **Errors** (the reason after "Couldn't open <file>: "):
  - "not a MIDI file or score": the bytes do not start with `MThd`;
  - "the file is damaged": `midly` cannot parse the file; it has fewer tracks than its header declares; a track does not end with an End of Track event (the file is cut short, or a track stops at a bad event); it has an SMPTE code other than −24, −25, −29 or −30, or zero subframes or ticks per quarter; it is over 16 MiB; it holds over 100 000 notes and tempo events;
  - "the MIDI file has no notes": no note outside channel 10;
  - "the song is longer than 35 minutes": a note ends after 2^31 − 1 µs (the timeline limit, AD-15).
- **CAP-1 golden test:** the Ode to Joy excerpt as a text score and as `app/core/tests/fixtures/midi/ode.mid` give identical note lists (C.33).

## Live MIDI keyboard (analysis)

| Aspect        | File playback              | Live keyboard                                                                 |
|---------------|----------------------------|-------------------------------------------------------------------------------|
| Fingering     | global optimum, look-ahead | greedy, no look-ahead                                                         |
| Modifier lead | scheduled before the onset | adds lead time to **every** bent note                                         |
| Latency       | irrelevant (pre-scheduled) | key → sound = host + USB + UART + poll + frame + audio ≈ 3–6 frames **[HYPOTHESIS — unverified]** |
| Feel          | exact                      | noticeably late for a player                                                  |

Conclusion: possible as a "fun mode" (real-time `SET_STATE`), after file playback works. Decision: ADR-007 (author's notes).

## Libraries (app)

The app is Rust + egui/eframe (ADR-008):

- `midly` (Unlicense) to read `.mid` files; `midir` (MIT) for live input
- plain Rust for the rest; MusicXML import is not planned (ADR-007)

## Related

- [Ocarina of Time (Switch 2): ocarina input mechanics](ocarina-input-mechanics.md)
- Bonooru: Requirements (author's notes)
