# spikes/timing

Story 7.1 (FR-05c, NFR-04): compare a recording of the console with the exact timeline that was played. Spike tooling, not shipped, not in CI; the tests are run by hand and recorded in the story.

| File | What |
|---|---|
| `analyse_timing.py` | Records the Mac microphone (`--record`) and analyses a WAV against an `ocb-dev export` timeline: per-pitch onsets, IOI error p95 / max / sigma in ms and frames, drift (ms per minute and over the piece), missed notes by index and pitch, extra onsets, the NFR-04 lines |
| `test_analyse_timing.py` | Tests with synthetic audio only (known latency, jitter, drift, a deleted note, an extra attack, noise, ~70 ms notes, the exported metronome timeline) |

## Commands

```
# 1. The ground truth: the timeline the app would send (app/ built with cargo build --release)
app/target/release/ocb-dev export app/core/tests/fixtures/scores/metronome-120.txt -o spikes/recordings/metronome-120.csv

# 2. Terminal A: record (Enter or Ctrl+C stops), then analyse
uv run spikes/timing/analyse_timing.py --record spikes/recordings/metronome-120.wav --timeline spikes/recordings/metronome-120.csv

# 3. Terminal B: play it on the console
app/target/release/ocb-dev /dev/cu.usbmodem101 spikes/recordings/metronome-120.csv

# Analyse an existing recording again
uv run spikes/timing/analyse_timing.py spikes/recordings/metronome-120.wav spikes/recordings/metronome-120.csv

# Tests
uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py
```

Options: `--backend sounddevice` (default, PortAudio, lossless: an input overflow or a recorder error makes the take invalid, and the script then exits 2 without analysing it) or `ffmpeg` (avfoundation, can lose samples); `--device` a name or index (default `MacBook Pro Microphone`); `--min-dom-db`, `--min-snr-db` (3 and 10 dB).

The report (`<wav>-timing.md`) and the per-note table (`<wav>-timing.csv`) are written next to the WAV. Recordings are game audio: inside the repo the script writes only under `spikes/recordings/` (git-ignored) and refuses any other path.

## Method

The row 2.4 jitter analyser of `listen_trial.py` (Story 1.4 Lessons: generic onset detection locked onto wrong latencies), reused through its module: one tone envelope per scheduled pitch at the game's pitch (+27 cents), 20 ms window, 1 ms hop. One alignment for the run: the shift at which the scheduled pitches' envelopes rise the most at their scheduled times and dominate the others just after. Each onset is the -6 dB crossing before the envelope peak in [e + L - 70 ms, e + L + 100 ms], kept when its pitch dominates the other scheduled pitches by 3 dB, stands 10 dB above its own floor and stays so for half of a 30 ms span around the peak (a click is not a note). When the note just before has the same pitch (the console is monophonic, so only a neighbour can still sound), its sustain is as loud as the new note: the peak is searched only after the release dip between the two (the envelope minimum from halfway between the scheduled times to 30 ms after this one), and before the dip that separates it from a same-pitch note right after. A dropped repeat is then missed instead of matched on its neighbour's sustain. A missed note is one without such an onset. An extra onset is a pitch rising after 30 ms of quiet and holding for 30 ms with no scheduled note of that pitch nearby (its own window plus 150 ms of ring).

The IOI error (measured minus scheduled interval between consecutive matched notes) needs no alignment. With fewer than 10 matched consecutive pairs the report gives no statistics and no NFR-04 verdict. Times are relative to the first matched note; the drift is the slope of the cumulative error against the scheduled time.

Checked on the four Story 1.4 row 2.4 recordings (2wiCC, 240 sixteenths, git-ignored): three give the same matched count and the same sigma and p95 as `listen_trial.py --mode jitter` (237/240 sigma 8.07 ms, 240/240 11.67 ms, 239/240 11.65 ms). The fourth (sigma 47.7 ms in the old analyser too, a capture that lost samples) does not align: 78/240 matched, which the report makes obvious. A run with many missed notes and extra onsets is a bad take or a wrong timeline, not a timing result.

## Limitations

- Only the scheduled pitches are tracked. A note that sounds at an unscheduled pitch (a wrong fingering or a missing modifier) is not reported as an extra onset: it shows as a missed note, or as a matched one if a scheduled pitch leaks enough into its envelope.
- Pitches a semitone apart in the low range are hard to separate with the 20 ms window. In a synthetic render of `timing-5min` (pure tones, 8 ms jitter), the C5 and B4 notes (72 and 71, 29 Hz apart) reach only 2 dB of dominance over each other and are reported missed (78 of 634 notes); every other note matches. Check the missed-note table for these pitches before reading a 5-minute result.
