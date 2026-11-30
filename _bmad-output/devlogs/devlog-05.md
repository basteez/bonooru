---
devlog: 5
title: "Bonooru Devlog #5: Teaching it to read music"
date: 2026-11-30
epic: 5
covers: d947123..67b3fb1   # Epic 5 (Stories 5.0–5.13), PRs #54–#68, retro #70
blog_pr: https://github.com/basteez/basteez.github.io/pull/31
blog_url: https://bstz.it/p/bonooru-devlog-5/
next_up: "Bonooru sends the song down the wire: Play from the cursor, a countdown, the gamepad lighting up as the Switch plays, and the reference piece with zero wrong notes."
images: [screenshot of the Bonooru window with a test score in the Roll: fit proposal ghosts, the official-song group and the song panel (cover)]
---

Bonooru can read music now. I drop a MIDI file on the window, it picks the melody track, moves it into the ocarina's nineteen notes, works out which buttons play each note and when to press them, warns me if a phrase would accidentally trigger one of the game's songs, and plays the whole thing back on my Mac with a soft, breathy tone. Nothing goes to the Switch yet. That is the point: everything you hear in the preview is exactly what the console would get.

[Bonooru](https://github.com/basteez/bonooru) is my side project to play arbitrary melodies on the ocarina in *The Legend of Zelda: Ocarina of Time* on Switch 2. It does that by pretending to be a wired controller. The chain is a desktop app on the PC, a "bridge" RP2040 board on USB, a UART link, and a "controller" RP2040 board that the Switch 2 sees as a Pro Controller. [Devlog #0](https://bstz.it/p/bonooru-devlog-0/) explains the idea, [#1](https://bstz.it/p/bonooru-devlog-1/) measures the ocarina, [#2](https://bstz.it/p/bonooru-devlog-2/) is the controller firmware, [#3](https://bstz.it/p/bonooru-devlog-3/) the bridge and the first melody end to end, [#4](https://bstz.it/p/bonooru-devlog-4/) the desktop app with its status lights and on-screen gamepad.

![The Bonooru window with a test score open: the song panel with transpose, fit summary and an official-song warning; the Roll with 19 note lanes and fingerings, an ember group tagged Triggers Zelda's Lullaby, and dashed out-of-range ghosts; the on-screen gamepad on the right](bonooru-roll-fit-proposal.png)
*A test score in the Roll after Epic 5. The song panel shows the auto transpose (0 st), the fit summary (13 in range · 4 folded · 0 dropped) and the official-song warning. In the Roll, each lane header shows the note and its fingering, and the ember group marks six notes that would trigger Zelda's Lullaby. Dashed ghosts in the zones above F6 and below B4 are the out-of-range notes, with leaders down to the octave they were folded into. No bridge plugged in: everything here happens on the PC.*

## Where we were

At the end of Epic 4 the app could drive the Switch, but it had nothing to play. Devlog #4 ended with a promise: "open a song, squeeze it into the ocarina's range, work out the fingering of every note, and play it back on the PC before anything gets near the console."

That is Epic 5, "Load a song and hear it on the PC". In the roadmap it is the first half of milestone M6; the second half, playing it on the console, is Epic 6.

Fourteen stories (5.0 to 5.13), one PR each ([#55](https://github.com/basteez/bonooru/pull/55) to [#68](https://github.com/basteez/bonooru/pull/68)), plus [#54](https://github.com/basteez/bonooru/pull/54) for a Linux VM I'll come back to, and the retrospective ([#70](https://github.com/basteez/bonooru/pull/70)). From 28 to 30 November. The firmware did not change at all: this whole epic is Rust on the PC, and almost all of it lives in `ocb-core`, the crate with no I/O, no threads and no clock.

## The pipeline

Here is the whole thing on one page. Each box is a pure function in `ocb-core`; the GUI only calls them on a loader thread and draws the result.

```mermaid {caption="From a file to a timeline and a sound. Float seconds exist only inside the importers; everything after them is integer microseconds"}
flowchart LR
  MID[".mid file"] --> MI["MIDI import<br/>(midly)"]
  TXT["text score"] --> TP["text parser"]
  MI --> NM["notes<br/>(pitch, start µs, length µs)"]
  TP --> NM
  NM --> MONO["mono reduction<br/>(skyline)"]
  MONO --> FIT["range fit<br/>(shift + octave fold)"]
  FIT --> FING["fingering<br/>(Viterbi)"]
  FING --> TIME["timing rules<br/>(60 fps grid)"]
  TIME --> TL["timeline<br/>+ CompileReport"]
  TIME --> DET["official-song<br/>detection"]
  DET --> TL
  TL --> ROLL["Roll view"]
  TL --> LISTEN["Listen<br/>(PC preview)"]
  TL -. "Epic 6" .-> SW["Switch"]
  PROF["mapping profile<br/>(TOML)"] --> FIT
  PROF --> FING
  PROF --> TIME
  PROF --> DET
```

Every number the pipeline needs (the range, the 45 fingerings, the timing margins, the cost weights, the list of official songs) comes from one TOML file, the **mapping profile**. No game value is written in code. So that is where the epic started.

## The mapping profile: one parser, and a FIFO

Story 5.1 made `ocb_core::profile` the only code in the app allowed to parse a profile. The path is short: TOML into a generic table, read the integer `schema`, run a chain of N→N+1 migrations, deserialize with `deny_unknown_fields` everywhere and no defaults, then validate. Errors are typed and point at the field, like `fingerings[12].pitch`.

Some of the validation rules matter later:

- every pitch from the low to the high end of the range must have at least one fingering;
- no duplicate fingering;
- the minimum press and the minimum gap between two presses of the same button must be at least `2 × max(report period, frame time)` — two frames at load time. A press shorter than that could fall between two USB reports and never reach the game.

The bundled profile for *Ocarina of Time* on Switch 2 says this about the instrument, all measured in [Devlog #1](https://bstz.it/p/bonooru-devlog-1/):

| | |
|---|---|
| Range (sounding pitch) | B4 (MIDI 71) to F6 (MIDI 89), 19 semitones |
| Note buttons | L = D5, R = F5, A = A5, Y = B5, X = D6 |
| Modifiers | D-pad up/down = ±1 semitone; left stick up/down = ±2 semitones (full travel) |
| Fingerings | 45 combinations (5 buttons × D-pad none/up/down × stick none/up/down), 19 of them in the community chart |
| Frame rate | 60 fps |

A user can drop a copy in the config folder to override the bundled one. That is where the review got interesting. A user copy is a file I don't control, so a reviewer tried a FIFO named `p.toml`: the app hung at start. A 200 MB file took 17 seconds and 426 MB of memory. The fix is boring and right: check it's a regular file before opening, and read through `take(1 MiB + 1)`.

```rust
fn read_candidate(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > MAX_PROFILE_BYTES {
        return Err(format!("larger than {MAX_PROFILE_BYTES} bytes"));
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_PROFILE_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    // …and the length is checked again after the read
```
*[`app/services/src/profiles.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/services/src/profiles.rs#L112-L128), trimmed. The type is checked before the file is opened, so a FIFO or a device never blocks.*

Another one: a Unix file name containing a newline could forge a `profile loaded … source=user` line in the log. File names are now quoted and every control character is cleaned.

The core crate has a purity gate (C.4) that checks its `Cargo.toml`: only exact, allow-listed dependencies. The review broke it twice in this epic. First with `toml = { package = "regex", … }` and `toml = "=1"` (which Cargo reads as `>=1, <2`); then, in Story 5.3, with `features = ["std", "parallel"]` on midly. Now the gate wants exactly one `version = "=X.Y.Z"`, refuses `package`, `path`, `git` and friends, and pins the feature list.

## Writing a melody by hand

Story 5.2 is a small text format for melodies, so I can write a tune without a MIDI editor:

```text
# title: Ode to Joy (excerpt)
tempo 120
E4/4 E4/4 F4/4 G4/4 | G4/4 F4/4 E4/4 D4/4 |
C4/4 C4/4 D4/4 E4/4 | E4/4. D4/8 D4/2 |
```

A note is `<name><#|b?><octave>/<1|2|4|8|16>`, a trailing dot makes it 1.5 times longer, `r/4` is a rest, `E4:250` is a raw 250 ms note, `|` is a bar check, and `tempo N` can appear anywhere. The [grammar is in the docs](https://github.com/basteez/bonooru/blob/67b3fb1/docs/score-format-and-mapping.md).

Two details I like. First, time never drifts. The parser counts in units of 1/64 of a whole note, and every position is computed from the start of its tempo segment in `u128`, never by adding up rounded durations:

```rust
const UNIT_US_AT_1_BPM: u128 = 3_750_000;

impl Clock {
    fn now(&self) -> u64 {
        let span = u128::from(self.seg_units) * UNIT_US_AT_1_BPM / u128::from(self.bpm.max(1));
        self.seg_start
            .saturating_add(u64::try_from(span).unwrap_or(u64::MAX))
    }
}
```
*[`app/core/src/score/text.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/score/text.rs#L285-L302), simplified. A test plays 10 000 sixteenths at seven tempos and checks the drift is zero.*

Second, errors are written for the editor that comes in Epic 9: each has a line, a column span, a message and a fix, like "Unknown note length “q”." / "Use 1, 2, 4, 8 or 16, e.g. D5/4." The parser never stops at the first error, never panics (a `proptest` fuzz case checks that), and always returns the last valid parse.

The review found that bar checks blamed the wrong bar. The reference length was always bar 2, so a wrong bar 2 made bar 1 and every correct bar after it look wrong. Now the reference is the most common length among the closed bars, and bar 1 may be a pickup.

## MIDI, and the files that try to hurt you

Story 5.3 imports `.mid` files with [midly](https://crates.io/crates/midly) 0.5.3, `alloc` only: no file access, no rayon threads. Each (track, channel) pair with notes becomes a row in the track picker, in the form "name · ch N · N notes · N % in range". Channel 10, percussion, is skipped. A Note On with velocity 0 ends a note, and a re-trigger closes the note that is still sounding.

midly is released under the Unlicense, which my `cargo deny` config didn't allow. I allowed it: it is a public-domain dedication.

The fuzz test found the best bug of the epic. About 5–8 % of runs failed with "attempt to negate with overflow" inside midly. A division byte of `0x80` in the header is an SMPTE code the standard doesn't define, and midly negates `i8::MIN` on it, which panics in debug builds. Worse, four red proofs (more on those below) had recorded that random panic as their "failure", so they proved nothing. The fix refuses the byte before midly sees it:

```rust
// An SMPTE division with a code the standard does not define makes
// midly 0.5.3 negate an `i8::MIN` (a panic in debug builds): refuse it
// before midly sees it.
if let Some(&hi) = bytes.get(12)
    && hi & 0x80 != 0
    && !SMPTE_CODES.contains(&hi)
{
    return Err(MidiError::Damaged);
}
```
*[`app/core/src/score/midi.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/score/midi.rs#L227-L235)*

The other hostile inputs were about memory. A 7 MB file with a million tempo events spread over 1 000 tracks peaked at **16 GB** of RAM, because the tempo map was copied per track. With 5 000 tracks, 21 GB and 13 seconds. Now tempo events count towards the 100 000-event budget, segments are found by binary search (`partition_point`), and the map is kept once.

Two more that taught me something:

- midly without `strict` quietly imports truncated files. A 170-byte test file cut at 100 bytes came back as "Ok, 5 notes". Every track must now end with its End of Track event.
- 29.97 fps SMPTE was timed as 29, so every time was 3.3 % too long. My own Dev Note claimed it was right.

## One voice, nineteen notes

The ocarina plays one note at a time, in a 19-semitone window. A MIDI melody track can have chords and can sit anywhere on the keyboard. Story 5.4 deals with both.

**Mono reduction** is a skyline: sort by start, keep the highest pitch at each start, cut each note where the next one begins. A chord means exactly the same microsecond; a "near chord" a few ticks apart is an overlap, and the later note wins.

**Range fit** tries every shift from −24 to +24 semitones and keeps the best one by a lexicographic key:

```rust
(
    out,                        // notes still out of range: fewer is better
    std::cmp::Reverse(naturals),// more notes on white keys is better
    s.unsigned_abs(),           // then the smallest shift
    std::cmp::Reverse(s),       // then up rather than down
)
```
*[`app/core/src/pipeline/fit.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/pipeline/fit.rs#L133-L160), comments added.*

Why naturals? The buttons sit on D, F, A, B, D, and every sharp or flat costs a modifier. The epic said "smallest shift" before "naturals", and I flipped it. With the literal order, *Ode to Joy* (written C4–G4) gets +11 semitones, which is B major with five sharps. With mine it gets +12: one octave up, no sharps at all.

Notes still out of range after the shift are folded by octaves into the range (or dropped if no octave fits, which can't happen with a 19-semitone range). The review found that no test told "fewest out" apart from "most naturals": swapping them kept all five tests green. A three-note case (F♯4 G♯4 C6) now expects +5, where the swapped version gives +11.

## Fingering: Viterbi on a Pro Controller

Story 5.5 is my favourite. Each of the 19 pitches can be played by more than one combination of button, D-pad and stick: 45 fingerings in all. D5 is plain L, but it is also R + D-pad down + stick down. Which one to use depends on the notes around it: changing the D-pad is instant, but the stick glides (at Y + stick up, the first 30 ms sound about 29 cents flat, from the [measurements in Devlog #1](https://bstz.it/p/bonooru-devlog-1/)). So the cheapest fingering for a phrase is a shortest-path problem over a layered graph, and the classic answer is the Viterbi algorithm.

```mermaid {caption="Viterbi over fingerings: one layer per note, one state per fingering that plays its pitch. The path with the lowest total cost wins"}
flowchart LR
  subgraph n1["note 1: A5"]
    a1["A"]
    a2["Y + S↓<br/>…"]
  end
  subgraph n2["note 2: B5"]
    b1["Y"]
    b2["A + S↑<br/>…"]
  end
  subgraph n3["note 3: A5"]
    c1["A"]
    c2["Y + S↓<br/>…"]
  end
  a1 --> b1
  a1 --> b2
  a2 --> b1
  a2 --> b2
  b1 --> c1
  b1 --> c2
  b2 --> c1
  b2 --> c2
```

The cost of a step between two fingerings:

```rust
fn transition_cost(a: &Fingering, b: &Fingering, p: &Profile) -> f64 {
    let mut c = 0.0;
    if a.dpad != b.dpad {
        c += p.cost.dpad_change;                 // 1
    }
    if a.stick != b.stick {
        c += p.cost.stick_change;                // 2
        let through = matches!(
            (a.stick, b.stick),
            (StickDir::Up, StickDir::Down) | (StickDir::Down, StickDir::Up)
        );
        if through {
            c += p.cost.stick_through_centre;    // +1
        }
    }
    if a.button == b.button {
        c += p.cost.same_button_retrigger;       // +1: a re-press needs a release gap
    }
    c
}
```
*[`app/core/src/pipeline/fingering.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/pipeline/fingering.rs#L18-L37), weights from the profile shown as comments.*

A fingering outside the community chart costs 0.1 extra, only to break ties. I want to be honest about the weights: they are marked `DESIGN DEFAULT (not measured)` in the profile. The measurements only support the order: no change < D-pad change < stick change.

The first version ignored time, and the review caught it. Four A5 sixteenths at 120 bpm need four presses of A, and there isn't room for the release gap between them, so one note came out "too short". And the app refuses to Play a song with too-short notes. The fix puts timing into the graph: a step whose two onsets are closer than the minimum press plus the gap that step needs costs infinity, so Viterbi routes around it with an alternative fingering.

```rust
for (k, (g, c)) in prev_layer.iter().zip(&cost).enumerate() {
    let fits = gap.is_none_or(|(d, t)| d >= t.press + (t.need)(g, f));
    let step = if fits {
        transition_cost(g, f, p)
    } else {
        f64::INFINITY
    };
    let total = c + step;
    // Strictly better only: ties keep the earliest.
    if best.is_none_or(|(b, _)| total < b) {
        best = Some((total, k));
    }
}
```
*[`app/core/src/pipeline/fingering.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/pipeline/fingering.rs#L86-L98)*

Two A5s four frames apart now become Y + stick down, then A.

### Timing rules

Once every note has a fingering, the timing rules turn notes into controller states on the console's 60 fps grid. They work in whole frames, and microseconds appear only at the end.

| Value | Setting | Where it comes from |
|---|---|---|
| Min press | 3 frames (50 ms) | measured 2, plus 1 frame of margin |
| Gap before re-pressing the same button | 5 frames (83.3 ms) | my choice |
| Modifier lead | 1 frame | measured 0, plus 1 frame of margin |
| Max sustain | 6000 ms | measured 6500 ms, minus 500 ms of margin |

The rules:

- **Onsets never move.** The rhythm is the song.
- **Modifiers go down one frame early** (the lead) and stay put between notes when the next note uses them too.
- **The previous note gives back time.** Its release is `min(end, onset − need)`, where `need` is the re-press gap for the same button, the lead for a modifier change, or zero.
- **Too short:** a note that can't get its 3 frames isn't played, and it is reported. Notes are removed one at a time, latest first, and Viterbi re-runs each time. The first version removed them all at once and dropped notes that would have fitted.
- **Long notes:** the game cuts a held note after about 6.5 s, so a longer note is split into re-presses.

The output is a `Timeline`: a list of `(t_us, controller state)` events, strictly increasing, below 2^31 µs, ending with a neutral END state, plus a `CompileReport` with the counts of played, too-short, re-pressed and dropped notes. The golden test plays all 19 pitches up and down, 37 notes at 90 bpm: 91 events, the last at 25 350 000 µs. Twelve of those 37 notes use non-chart fingerings with two modifiers. Their tuning is within about 11 cents on the measurements, but I haven't heard all of them on the console yet.

## "This will end free play"

Here is a problem specific to this game. If the melody happens to contain the notes of one of the songs Link learns, the game recognises it and plays the song's effect, and that ends free play in the middle of my melody.

Story 5.6 adds the twelve official songs to the profile (not the Scarecrow's Song: the player composes that one). One is measured on the console; the other eleven come from a public reference and were cross-checked in review. Detection is a sliding window over the sounding pitches of what will actually be pressed:

```rust
for (i, window) in played.windows(n).enumerate() {
    if window.iter().map(|c| c.1).eq(song.pitches.iter().copied()) {
        hits.push((i, k, SongHit { title: song.title.clone(),
                                   notes: window.iter().map(|c| c.0).collect() }));
    }
}
```
*[`app/core/src/pipeline/timing.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/pipeline/timing.rs#L267-L278), condensed.*

It runs on **presses**, not notes, and that's a review finding. A note held for 7 seconds is split into two presses, and the game hears two notes. So a melody that holds one note long enough can turn into one of the official songs with no repeated note written in the score. The first version missed it.

The app only warns: Bonooru can't change the melody. A unit test also scans the app's source and fails if any song title appears in code. It found one: a title used as a typography sample in the design gallery.

## Open, Roll, and a result that arrived too late

Stories 5.7 to 5.9 put all this on screen.

**Open (5.7).** Open…, Cmd/Ctrl+O or a drag and drop from the file manager. The file dialog is [rfd](https://crates.io/crates/rfd) with only the `xdg-portal` backend on Linux. Four public-domain examples are built in (*Ode to Joy*, *Greensleeves*, *Frère Jacques*, *Twinkle Twinkle*), and a test checks each one fits the range at 100 % with no too-short notes. Loading runs on a job thread, files are capped at 16 MiB, and MusicXML or ABC get "export it to MIDI".

The review found a race that came back in almost every GUI story after it:

```mermaid {caption="The stale-result bug in Story 5.7. Without an id, the old song's late result overwrote the new one"}
sequenceDiagram
  participant UI
  participant Loader
  UI->>Loader: Open(song A)
  Loader-->>UI: Opened(A)
  UI->>Loader: Open(song B), dropped on the window
  UI->>Loader: Track(A, row 2), picked in A's picker
  Loader-->>UI: Opened(B)
  Loader-->>UI: Track(A')
  Note over UI: A' replaces B: song B is gone
```

The fix is a generation number. Every Open bumps it, every job carries the one it was asked with, and the UI throws away a result for an older generation (and logs `stale=1`). The same shape came back in 5.10 (a tempo edit during a track change), 5.11 (an old preview's events), 5.12 (settings saves) and 5.13 (profile writes). The retrospective turned it into a rule for Epic 6, which is built entirely out of results coming back from other threads.

**The Roll (5.8)** is a piano roll with the ocarina's 19 lanes, F6 at the top and B4 at the bottom. Each lane header shows the note and the fingering most of its presses use, like `L+D↓+S↓`, because Viterbi can pick different fingerings for the same pitch. Pan, zoom around the pointer, a ruler that sets the cursor. Only the bars in the window are drawn, found with a binary search (and a proptest checks that against a linear scan).

The frame time is measured over 600 frames of pan and zoom with 2,000 notes, UI pass plus tessellation, three runs on my Mac:

| Build | p50 | p95 | max |
|---|---|---|---|
| Debug (dry run) | | 8.99 ms | |
| Release, 5.8 | 0.23–0.24 ms | 0.48–0.50 ms | 0.81–0.83 ms |
| Release, 5.9 ghost-heavy case | 0.60–0.63 ms | 1.19 ms | 1.31–1.35 ms |
| Spike target from November | | 1.5 ms | |

Lesson: only release numbers count.

**The fit proposal (5.9)** shows what the range fit did. Notes that were out of range appear as dashed "ghosts" in zones above and below the lanes, with a dashed leader to the lane they were folded into. An official-song hit becomes an ember-coloured group with a tab: "Triggers Zelda's Lullaby". Dashed outlines are expensive: on a synthetic song where every third note is out of range, they became tens of thousands of segments and p95 went to 3.4 ms. Outlines narrower than 6 pt are now drawn plain, and leaders too close together are skipped: 1.19 ms.

My favourite finding there: the playhead line floated 6–30 pt below its handle, and the GUI test for it had been edited to expect the bug.

## Transpose, tempo and the bench that found what tests can't

Story 5.10 adds the song panel controls: transpose by −12, −1, +1, +12 or Auto, tempo from 50 % to 150 % in 5 % steps or by typing a BPM, a fit summary ("N in range · N folded · N dropped") and the official-song warning. Every change is a `SongEdit` with an inverse, applied in one place: that is the seam for undo in Epic 9.

All the host tests were green. Then I ran the manual check (H.40) and saw the "BPM" caption sitting on top of the Reset button: on the 260 pt panel the tempo row needs about 266 pt and has 232. The fix moves the BPM field to its own row when it doesn't fit, and the GUI test now checks the overlap.

egui taught me a few things too: `lost_focus()` is true on two frames in a row, so the BPM commit ran twice; Esc in the field was STOP *and* committed the half-typed value; and Tab through the field changed the tempo, because 90 BPM at 55 % shows 50, and committing 50 gave 56 %.

## Listen: an ocarina that isn't the game's

Story 5.11 is the one I'd been waiting for. Press Listen (or Space) and the song plays on the PC from the cursor, with the playhead moving along.

The sound can't be the game's: that's Nintendo's audio. So it's an original voice, synthesized from scratch in `ocb_core::preview`:

- a sine, plus a 2nd harmonic at 0.12 and a 3rd at 0.05;
- a 20 ms raised-cosine attack and a 40 ms release;
- vibrato as phase modulation, 5 Hz, ±0.25 %, starting after 150 ms and fading in over 250 ms;
- a breath noise at about −30 dB that fades out over the first 60 ms of each note.

```rust
// Vibrato as phase modulation, faded in after a delay.
let depth = VIBRATO_DEPTH * ramp((tau - VIBRATO_DELAY_S) / VIBRATO_RAMP_S);
let wobble = depth * voice.hz / VIBRATO_HZ * (TAU * VIBRATO_HZ * tau).sin();
let phase = TAU * voice.hz * tau + wobble;
let tone = phase.sin() + H2 * (2.0 * phase).sin() + H3 * (3.0 * phase).sin();
let breath = BREATH * (1.0 - ramp(tau / BREATH_S)) * noise(voice.start ^ (k << 20));
GAIN * amp * (tone + breath) / (1.0 + H2 + H3)
```
*[`app/core/src/preview.rs`](https://github.com/basteez/bonooru/blob/67b3fb1/app/core/src/preview.rs#L241-L247). `ramp` is a raised cosine, `0.5 − 0.5·cos(πx)`.*

Every sample is computed on its own from the time, with no running state, so playback starting from any cursor position is deterministic, and the noise is an integer hash of the note and the sample index rather than a random generator. The tones come from the compiled **timeline**, not from the score: dropped and too-short notes are silent, re-presses are audible. If it sounds wrong in the preview, it will be wrong on the Switch.

The audio output is [rodio](https://crates.io/crates/rodio) 0.23 (playback only, no decoders) on top of cpal, which uses ALSA on Linux. I didn't want ALSA anywhere near `ocb-probe`, the small diagnostic tool whose Linux binary is only allowed to link libudev and libc. So rodio lives in its own crate, `ocb-audio`, and nothing else depends on it. The output opens only on the first Listen, so headless tests never touch it.

The playhead follows a counting `rodio::Source`: every sample it hands to the device bumps an atomic counter, tagged with a generation so a stopped source can't move the clock. The review found the worst bug of the story in the event queue: during an underrun storm, the "started/stopped/ended/failed" events could be lost behind a flood of log notes in the 16-slot queue. State events now go through a backlog that is never dropped, and notes are limited to one a second.

At the bench (H.41), on my Mac: a soft ocarina-like tone, no clicks, and the playhead stays with the sound by ear. The step where I switch headphones during a preview wasn't run: I had none at hand. It's an action item for the next bench session.

## A Linux machine inside the Mac

Until this epic, every Linux check waited for a Linux PC I don't have (issue [#43](https://github.com/basteez/bonooru/issues/43)). The Epic 4 retrospective proposed a cheaper route: an Ubuntu 26.04 arm64 VM under [UTM](https://mac.getutm.app/) on the same MacBook, with the bridge board passed through by UTM's USB sharing.

PR [#54](https://github.com/basteez/bonooru/pull/54) ran the port discovery check (H.28) in it:

```text
PORT name=/dev/ttyACM0 usb=2E8A:000A serial=53032847189C2E9C manufacturer="Bonooru" product="Bonooru Bridge" class=ours
OCB_PORTS n=34 ours=1 unconfirmed=0 foreign=0 host=linux
```

After that, Linux stopped being a separate project. The manual checks for Open (portal file dialog, drag and drop from Files), the Roll, Listen (built against `libasound2-dev`) and Settings (`xdg-open`) each ran in the VM in the same session as on macOS. It isn't a physical x64 PC, and Windows is still untested by hand, so #43 stays open. But for most of what an app does, it's enough.

## The last pieces: a rail and a gear

**The song rail (5.12).** Below 1280 pt the song panel collapses into a 48 pt rail with four icons; the Roll gets the space. The state is saved in a small settings file with a hand-written `key = value` parser (the one-parser rule stays: only the profile module may use the TOML crate), an atomic write (temp file, `sync_all`, rename) and a saver that keeps only the newest pending file. A line it can't parse is commented out, not lost.

**Settings (5.13).** A gear opens a modal with the countdown for Epic 6, the preview volume (live while Listen plays, and at the bench, no click going from 80 % to 10 %), and an Advanced section with the profile's five timing fields. Editing them rewrites one line of the user's profile, keeping comments and CRLF, then parses and validates the result. A stepper is enabled only if the next value would pass validation, so the UI can't write a profile the app would refuse. An "Open profile file" button hands it to the system editor.

That button brought the mistake of the epic.

## A dependency picked on the wrong check

Opening a file in the system app is what the [opener](https://crates.io/crates/opener) crate does. Before each story I check new dependencies online: licence, what they pull in. I checked opener, it looked tiny, and I picked 0.9.0.

The check had read the dependency list of a different version. On Linux and Windows, 0.9.0 depends on `url`, which pulls in `idna` and the ICU4X Unicode tables: about **29 new entries** in `Cargo.lock`, for a button that opens a file. 0.8.5 with default features off adds **4** (`opener`, `bstr`, `normpath`, `regex-automata`). I switched.

The rule is now sharper: check `/crates/<name>/<exact version>/dependencies`, measure the `Cargo.lock` diff, and write both numbers in the story.

## Red proofs that stay green

Since Epic 4, every new or changed test needs a **red proof**: a script mutates the code the test is supposed to guard, runs that test, checks it fails, and puts the code back. A test that stays green under the mutation is a test that doesn't test.

In every single story of this epic, at least one red proof stayed green at first. Some examples:

- a test that looped over the very constant being mutated, so it compared the mutation with itself (5.0);
- an "unknown key" test case that also removed a required key, so the missing-key error hid the unknown one (5.1);
- a "pitch modulo 12" mutation that passed because no whole official song fits the range an octave off (5.6);
- two guards that cover each other, so removing one changes nothing (5.5, 5.13).

Each one was fixed by a stronger test. A few can't be made red at all (races, drawing order nobody can observe), and those guards stay as a defence, now with a written reason.

The tool itself had bugs, which is the humbling part:

1. **mtime (5.11).** The script restored the file with its old modification time. Cargo saw no change and kept the *mutated* build for the next "green" run. Now the restore touches the file.
2. **Compile errors (5.12).** A mutation that doesn't compile fails the test run, but that isn't a red proof. Only an assertion failure counts now.
3. **Checksums (5.13).** A checksum of every `.rs` file before and after the run proves the tree came back exactly. And "-old" rows put the old version of a strengthened test back, to show it really missed the mutation.

Until now the script lived in a scratch folder. The first action item for Epic 6 is to put it in the repo.

## What went wrong / what I learned

- **Hostile input is a core concern.** A FIFO, a 200 MB profile, a 7 MB MIDI file that wants 16 GB, a header byte that panics a dependency. All in pure code with no I/O, all found in review or by fuzzing, none by me.
- **Any result from another thread needs an id** saying which request it answers. Five stories, the same bug.
- **Read the exact version.** The opener story cost a dependency switch; it could have cost more.
- **The review sometimes fixed the spec instead of the code.** Acceptance criteria were amended after the fact in most stories, and a few of those calls were made by the reviewer without me. From now on, every PR lists the changed criteria in their own section so I see them.
- **Benches find what tests can't.** H.40 found the BPM caption on Reset; H.38 and H.39 showed that debug frame times are meaningless.
- **egui's details bite**: `lost_focus()` on two frames, Esc clearing focus, tooltips only on hover, focus refused under a modal.

## How it's made

I plan and build Bonooru with the [BMad Method](https://github.com/bmad-code-org/BMAD-METHOD) and AI agents (Claude). Each story gets a file with its acceptance criteria and every open decision. In this epic, more than in the earlier ones, the work ran in **clean-context subagents**: one agent implements the story, a fresh one reviews it with three parallel reviewers (one blind to the spec, one hunting edge cases, one checking the acceptance criteria), and another fixes what they found. None of them carries the previous one's assumptions, and each review found real defects the implementation had missed. That was about 300 review findings over 14 stories (11 to 31 per story), almost all fixed before merge.

What needs eyes and ears is mine: I looked at every screen, listened to every preview, and made the calls the agents shouldn't make alone (the Unlicense, naturals before shift size, opener 0.8.5).

Epic 5 is 14 story PRs, the Linux VM PR and the retrospective, 43 commits. The Rust test suite went from 539 to **829 tests** (`cargo test --workspace`), green on Ubuntu, Windows and macOS at every merge; the firmware and its 44 host tests didn't change. The bench results are in [`docs/test-plan.md`](https://github.com/basteez/bonooru/blob/67b3fb1/docs/test-plan.md).

```mermaid {caption="cargo test --workspace, passed tests at the end of each story (5.7 not recorded)"}
xychart-beta
  title "Rust tests through Epic 5"
  x-axis ["E4 end", "5.0", "5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.8", "5.9", "5.10", "5.11", "5.12", "5.13"]
  y-axis "tests" 500 --> 850
  line [539, 545, 563, 574, 584, 589, 597, 602, 651, 666, 699, 736, 772, 829]
```

## Next up

Everything so far has stayed on the PC. The next epic sends the song down the wire: Play from the cursor, a readiness check, a countdown, the gamepad lighting up as the Switch plays, and a way to resume when something interrupts. It ends with the reference piece, played on the console with zero wrong notes. That closes milestone M6, and it's the moment I've been building towards since Devlog #0.

Five epics in, Bonooru can read a song, decide how to play it, and sing it back to me. Now it has to play it for Link.

---

*This is an unofficial fan project for personal, offline fun. It is not affiliated with, endorsed or sponsored by Nintendo. The Legend of Zelda and Nintendo Switch are trademarks of Nintendo. No game code, assets or console modifications are involved.*
