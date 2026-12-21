# spikes/timing

Story 7.1 (FR-05c, NFR-04): compare a recording of the console with the exact timeline that was played. Spike tooling, not shipped, not in CI; the tests are run by hand and recorded in the story.

| File | What |
|---|---|
| `analyse_timing.py` | Records the Mac microphone (`--record`) and analyses a WAV against an `ocb-dev export` timeline: per-pitch onsets, IOI error p95 / max / sigma in ms and frames, drift (ms per minute and over the piece), missed notes by index and pitch, extra onsets, the NFR-04 lines |
| `test_analyse_timing.py` | Tests with synthetic audio only (known latency, jitter, drift, a deleted note, an extra attack, noise, ~70 ms notes, the exported metronome timeline) |

> **Until issue #85 is fixed, run the bench (H.52) with `reference-1min.txt`, not `metronome-120.txt`.** Ocarina of Time cuts a continuous hold after about 6.5 s and stays silent until every button is released. `metronome-120` is legato from START to END (no all-released state), so only its first ~6.45 s sound (26 of 360 notes) and the analyser reports insufficient coverage and no verdict. `reference-1min` has no hold longer than 1.48 s. `metronome-120.txt` is kept unchanged: it reproduces #85.

## Commands

```
# 1. The ground truth: the timeline the app would send (app/ built with cargo build --release)
app/target/release/ocb-dev export app/core/tests/fixtures/scores/reference-1min.txt -o spikes/recordings/reference-1min.csv

# 2. Terminal A: record (Enter or Ctrl+C stops), then analyse
uv run spikes/timing/analyse_timing.py --record spikes/recordings/reference-1min.wav --timeline spikes/recordings/reference-1min.csv

# 3. Terminal B: play it on the console
app/target/release/ocb-dev /dev/cu.usbmodem101 spikes/recordings/reference-1min.csv

# Analyse an existing recording again
uv run spikes/timing/analyse_timing.py spikes/recordings/reference-1min.wav spikes/recordings/reference-1min.csv

# Tests
uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py
```

Options: `--backend sounddevice` (default, PortAudio, lossless: an input overflow or a recorder error makes the take invalid, and the script then exits 2 without analysing it) or `ffmpeg` (avfoundation, can lose samples); `--device` a name or index (default `MacBook Pro Microphone`); `--min-dom-db`, `--min-snr-db` (3 and 10 dB).

The report (`<wav>-timing.md`) and the per-note table (`<wav>-timing.csv`) are written next to the WAV. The terminal shows the same report, with the missed-note and extra-onset tables cut after 40 rows (the count left and the report path follow). With `--record`, the timeline is parsed before the take starts, so a wrong file is refused before a recording. Recordings are game audio: inside the repo the script writes only under `spikes/recordings/` (git-ignored) and refuses any other path.

## Method

The row 2.4 jitter analyser of `listen_trial.py` (Story 1.4 Lessons: generic onset detection locked onto wrong latencies), reused through its module: one tone envelope per scheduled pitch at the game's pitch (+27 cents), 20 ms window, 1 ms hop (a whole number of samples: 0.998 ms at 44.1 kHz; times map to the envelope's real grid, so any sample rate aligns).

Alignment: one shift for the run, the shift at which the scheduled pitches' envelopes rise the most at their scheduled times and dominate the others just after. Every strong candidate shift (score at least halfway from the median to the best, up to 16, 170 ms apart) is matched in full, and the one that matches the most notes wins. The search runs down to the shift that puts the last note at the WAV start, so a recording started after the playback aligns where its notes are; when the first note's window then falls before the WAV start, the report says the recording started late and gives no verdict and no drift (the lost notes are listed as missed). When other candidates match as many notes (within 2 %, at least one note), the alignment is **ambiguous**: a periodic piece of which only a part sounds (the metronome repeats an 8-note cycle) matches the same notes at shifts a whole cycle apart. The report then names the other shifts, assumes the take starts at the earliest note the piece allows (the recording starts before the playback), and gives no verdict.

Onsets: each onset is the -6 dB crossing before the envelope peak in [e + L - 70 ms, e + L + 100 ms], kept when its pitch dominates the other scheduled pitches by 3 dB, stands 10 dB above its own floor and stays so for half of a 30 ms span around the peak (a click is not a note), and when the crossing is inside the window (a pitch already sounding before it is not this note's attack). When the note just before has the same pitch (the console is monophonic, so only a neighbour can still sound), its sustain is as loud as the new note: the peak and the onset are searched only after the release dip between the two (the envelope minimum from halfway between the scheduled times to 30 ms after this one), and before the dip that separates it from a same-pitch note right after. The onset of such a repeat is the amplitude midpoint between the dip and the peak: the -6 dB point on a clean attack, and still this note's own rise when reverb or the game's ring keep the release from dropping 6 dB. A rise of less than 1 dB from the dip is no audible re-attack: missed. Pitches with a semitone neighbour in the piece (B4 to D#5 in `reference-1min`, C5/B4 in `timing-5min`) get a second chance on a 60 ms window: the 20 ms window separates them by only ~2 dB, the 60 ms one by ~20 dB. The note is then kept when its pitch dominates by 3 dB on the 60 ms window over its first 60 ms, held for half of 30 ms; the onset still comes from the 20 ms envelope. After a different pitch, the -6 dB walk-back stops where this pitch became the loudest scheduled pitch on the 20 ms envelope: a semitone neighbour still sounding (legato, or the game's ring) sits within the -6 dB band, and an unbounded walk-back ran into the previous note (review #3).

Noise rejection: in a silent stretch a pitch's envelope still rises 15 to 20 dB above its floor at random. A match must reach within 20 dB of the take's note level (the 90th percentile of the matched notes' level above their floor, taken from the candidate shift with the loudest notes, so it does not depend on the shift), and a match with no matched neighbour within 10 dB of it. The report gives how many candidate matches were rejected.

A missed note is one without such an onset. An extra onset is a pitch rising after 30 ms of quiet and holding for 30 ms with no scheduled note of that pitch nearby (its own window plus 150 ms of ring).

The IOI error (measured minus scheduled interval between consecutive matched notes) needs no alignment. Times are relative to the first matched note; the drift is the slope of the cumulative error against the scheduled time (fitted on the matched notes, whose span the report gives), and its total is that slope over the whole piece (first to last scheduled note), as NFR-04 says.

What gets a verdict:

| Condition | Report |
|---|---|
| fewer than 10 matched consecutive pairs | no statistics, no drift, no verdict |
| under 80 % of the scheduled notes matched (coverage) | the IOI statistics, marked for information only; no drift, no verdict ("insufficient coverage") |
| an ambiguous alignment | no drift, no verdict |
| the recording started after the playback (the first note's window before the WAV start) | no drift, no verdict |
| otherwise | IOI statistics, drift, the three NFR-04 lines |

A partial take (the console stopped, issue #85 cut a hold, a wrong timeline) is not a timing result of the piece: its drift and max would come from a fraction of it, or from noise. 80 % leaves room for some notes dropped by issue #80, which the missed-note table then lists.

Checked on the four Story 1.4 row 2.4 recordings (2wiCC, 240 sixteenths, git-ignored): three give the same matched count and the same sigma and p95 as `listen_trial.py --mode jitter` (237/240 sigma 8.07 ms, 240/240 11.67 ms, 239/240 11.65 ms). The fourth (sigma 47.7 ms in the old analyser too, a capture that lost samples) does not align: 69/240 matched, insufficient coverage, no verdict. On the owner's second H.52 metronome take (issue #85: sound only from 11.03 to 17.46 s of the WAV) it matches exactly notes 0 to 25, reports the alignment ambiguous and the coverage insufficient (26 of 360), and gives no verdict and no drift; the IOI sigma of those 25 pairs is 1.47 ms.

## Limitations

- Only the scheduled pitches are tracked. A note that sounds at an unscheduled pitch (a wrong fingering or a missing modifier) is not reported as an extra onset: it shows as a missed note, or as a matched one if a scheduled pitch leaks enough into its envelope.
- Pitches a semitone apart are decided on the 60 ms window (see Method). In synthetic renders (pure tones, 4 to 8 ms jitter) every note of `reference-1min` (99) and `timing-5min` (634) matches, with the IOI error of every pair within 0.1 ms of the truth. Before review #2 the 20 ms window alone missed 12 of 99 in `reference-1min` (B4 to D#5) and 78 of 634 in `timing-5min` (C5/B4). The real console's tone is not a pure tone: if the missed-note table of a bench take lists mostly pitches 71 to 75, suspect the analyser before the console.
- A repeat of one pitch that is fully legato (the release dip under 1 dB) is reported missed: the recording has no re-attack to time.
- A semitone step with no gap (legato, or the previous note's ring under the new one) is matched, but its onset is placed within about 6 ms of the truth instead of about 1 ms: the 20 ms window cannot separate the two pitches better while both sound. In a legato synthetic `reference-1min` render the IOI error is at most 11.4 ms (0.7 frame) on such steps. Story 7.2 checks this on real takes (the console releases a frame before the next press).
- The noise and note levels are relative to each pitch's own floor (10th percentile of its envelope): a pitch that sounds for more than ~90 % of the recording, or a recording of pure noise, is not handled (review #3 L4, L6; neither happens with the test pieces and a recording started before the playback).
