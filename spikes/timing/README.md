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

Options: `--backend sounddevice` (default, PortAudio, lossless: an input overflow is reported and makes the take invalid) or `ffmpeg` (avfoundation, can lose samples); `--device` a name or index (default `MacBook Pro Microphone`); `--min-dom-db`, `--min-snr-db` (3 and 10 dB).

The report (`<wav>-timing.md`) and the per-note table (`<wav>-timing.csv`) are written next to the WAV. Recordings are game audio: inside the repo the script writes only under `spikes/recordings/` (git-ignored) and refuses any other path.

## Method

The row 2.4 jitter analyser of `listen_trial.py` (Story 1.4 Lessons: generic onset detection locked onto wrong latencies), reused through its module: one tone envelope per scheduled pitch at the game's pitch (+27 cents), 20 ms window, 1 ms hop. One alignment for the run: the shift at which the scheduled pitches' envelopes rise the most at their scheduled times and dominate the others just after. Each onset is the -6 dB crossing before the envelope peak in [e + L - 70 ms, e + L + 100 ms], kept when its pitch dominates the other scheduled pitches by 3 dB, stands 10 dB above its own floor and stays so for half of a 30 ms span around the peak (a click is not a note). A missed note is one without such an onset. An extra onset is a pitch rising after 30 ms of quiet and holding for 30 ms with no scheduled note of that pitch nearby (its own window plus 150 ms of ring).

The IOI error (measured minus scheduled interval between consecutive matched notes) needs no alignment. Times are relative to the first matched note; the drift is the slope of the cumulative error against the scheduled time.

Checked on the four Story 1.4 row 2.4 recordings (2wiCC, 240 sixteenths, git-ignored): three give the same matched count and the same sigma and p95 as `listen_trial.py --mode jitter` (237/240 sigma 8.07 ms, 240/240 11.67 ms, 239/240 11.65 ms). The fourth (sigma 47.7 ms in the old analyser too, a capture that lost samples) does not align: 78/240 matched, which the report makes obvious. A run with many missed notes and extra onsets is a bad take or a wrong timeline, not a timing result.
