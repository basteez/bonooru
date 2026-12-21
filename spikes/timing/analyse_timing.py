# /// script
# requires-python = ">=3.10"
# dependencies = ["numpy>=1.26", "sounddevice>=0.5"]
# ///
"""Compare a recording of the console with the exact timeline that was played (Story 7.1, NFR-04).

SPDX-License-Identifier: MIT (the project licence, see LICENSE at the repo root).

SPIKE TOOL. Not shipped, not part of app/ or firmware/. The timeline is the file `ocb-dev export`
writes (the app's `Timeline::to_csv`: `# note <index> pitch <midi> <fingering>` before each press
row), which is the ground truth of what was sent. The recording is the Mac microphone near the
console speaker.

Method (Story 7.1 D4, the row 2.4 jitter analyser of listen_trial.py): one tone envelope per
scheduled pitch (20 ms window, 1 ms hop), one alignment for the whole run (the shift at which each
scheduled note's own pitch dominates the others), each onset at the -6 dB crossing of its pitch's
envelope in [e + L - 70 ms, e + L + 100 ms], kept only if its pitch dominates the others by at least
3 dB and stands 10 dB above that pitch's floor. No generic onset detection (it locked onto wrong
latencies in Story 1.4). Times are reported relative to the first matched note; the IOI error is
alignment-free.

Review #2 additions (spikes/timing/README.md, Method): every strong alignment candidate is matched and
a near-tie is reported ambiguous; a same-pitch repeat's onset never walks back past its release dip;
pitches with a semitone neighbour are decided on a 60 ms window; matches far below the take's note
level (or isolated and not close to it) are rejected as noise; and a drift and an NFR-04 verdict need
MIN_COVERAGE of the notes matched and an unambiguous alignment.

Recordings are game audio and are NEVER committed: they go to spikes/recordings/ (git-ignored),
and so do the report (Markdown) and the per-note CSV written next to the WAV.

Usage: uv run spikes/timing/analyse_timing.py REC.wav TIMELINE.csv
       uv run spikes/timing/analyse_timing.py --record spikes/recordings/REC.wav [--timeline TIMELINE.csv]
              [--backend sounddevice|ffmpeg] [--device NAME|INDEX]
Exit: 0 the analysis ran (pass or fail is in the report), 2 bad input or a recording error (an error
from the recorder or an input overflow: the take is not analysed).
"""

from __future__ import annotations

import argparse
import csv
import importlib.util
import math
import os
import pathlib
import re
import subprocess
import sys
from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

HERE = pathlib.Path(__file__).resolve().parent
SPIKES = HERE.parent
REPO = SPIKES.parent
RECORDINGS = SPIKES / "recordings"


def _load(name: str, path: pathlib.Path):
    if name in sys.modules:
        return sys.modules[name]
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


# The DSP and the recorders of the Story 1.3/1.4 listener (unchanged module).
lt = _load("listen_trial", SPIKES / "listen_trial.py")

FRAME_MS = 1000.0 / 60.0
# NFR-04 (ARCHITECTURE-SPINE Q4): IOI error p95 <= 1 frame, max <= 1.5 frames, drift < 1 frame.
NFR_P95_FRAMES = 1.0
NFR_MAX_FRAMES = 1.5
NFR_DRIFT_FRAMES = 1.0

# Fewer matched consecutive pairs than this: no statistics and no verdict (p95 and sigma are noise).
MIN_PAIRS = 10
# Coverage (review #2 R2-2): an NFR-04 verdict and a drift figure need at least this share of the
# scheduled notes matched. Below it the take is partial (the console stopped, issue #85 cut a hold, a
# wrong timeline), and the drift and the max are no longer measurements of the whole piece.
MIN_COVERAGE = 0.80
# Noise rejection (review #2 R2-2): in a silent stretch a pitch's envelope still rises 15 to 20 dB
# above its floor at random. A match must reach within LEVEL_RANGE_DB of the take's note level (the
# 90th percentile of the matched notes' level above their floor); a match with no matched neighbour
# must reach within half of it.
LEVEL_RANGE_DB = 20.0
# A repeat whose envelope rises less than this from the release dip has no audible re-attack.
MIN_REATTACK_DB = 1.0
# Alignment (review #2 R2-3): candidate shifts whose matched count is within this share (at least one
# note) of the best are a near-tie: the alignment is reported ambiguous and the take gets no verdict.
TIE_SHARE = 0.02

NAMES = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")


def note_name(midi: int) -> str:
    return f"{NAMES[midi % 12]}{midi // 12 - 1}"


# ---------------------------------------------------------------------------
# The timeline file (pure)
# ---------------------------------------------------------------------------

_NOTE_RE = re.compile(r"^#\s*note\s+(\d+)\s+pitch\s+(\d+)\s+(\S+)\s*$")


@dataclass(frozen=True)
class Note:
    index: int       # the fit index (the app's note index)
    pitch: int       # sounding MIDI pitch
    fingering: str   # button/dpad/stick
    t: float         # press time, s from START (the row after the `# note` line)


class TimelineError(ValueError):
    pass


def parse_timeline(text: str) -> list[Note]:
    """The presses of a `Timeline::to_csv` file: each `# note` line and the `t_us` of the next row."""
    notes: list[Note] = []
    pending: tuple[int, int, str] | None = None
    header = False
    lead = False
    text = text.removeprefix("\ufeff")  # a UTF-8 BOM (review #3 L10)
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        if line.startswith("#"):
            if line[1:].strip().startswith("start_lead_us:"):
                lead = True
                continue
            m = _NOTE_RE.match(line)
            if m:
                if pending is not None:
                    raise TimelineError(f"line {n}: a note line without its press row")
                pending = (int(m.group(1)), int(m.group(2)), m.group(3))
            continue
        if not header:
            if line != "t_us,state":
                raise TimelineError(f"line {n}: expected the header t_us,state")
            header = True
            continue
        t_text = line.split(",", 1)[0]
        if not (t_text.isascii() and t_text.isdigit()):  # '1²'.isdigit() is True (review #3 L9)
            raise TimelineError(f"line {n}: bad t_us {t_text!r}")
        if pending is not None:
            notes.append(Note(pending[0], pending[1], pending[2], int(t_text) / 1e6))
            pending = None
    if pending is not None:
        raise TimelineError("the last note line has no press row")
    if not header or not lead:
        raise TimelineError("not a timeline file (no t_us,state header or no start_lead_us)")
    if not notes:
        raise TimelineError("no `# note` lines: export the timeline with `ocb-dev export`")
    return notes


# ---------------------------------------------------------------------------
# Analysis (pure)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class AnalysisParams:
    win: float = 0.020          # tone envelope window (20 ms separates A5 and B5, 110 Hz apart)
    hop: float = 0.001
    before: float = 0.070       # onset search window around the aligned schedule
    after: float = 0.100
    min_dom_db: float = 3.0     # the note's pitch louder than every other scheduled pitch
    min_snr_db: float = 10.0    # and above that pitch's own floor (10th percentile of its envelope)
    peak_probe: float = 0.040   # alignment: the dominance probe after the onset
    rise: float = 0.020         # alignment: the envelope rise over +-this at the onset
    coarse: float = 0.005       # alignment search step, then refined at `hop`
    extra_gap: float = 0.030    # an extra onset must follow this much quiet of its pitch
    extra_ring: float = 0.150   # a rise of a pitch this long after its own window is its ring, not an extra
    extra_hold: float = 0.030   # a note (matched or extra) stays on (dominant, above the floor) this long
    hold_frac: float = 0.5      # a matched note: this share of `extra_hold` on, starting
    hold_lead: float = 0.5      # this share of `extra_hold` before its peak
    dip_after: float = 0.030    # a repeat: its release dip is searched up to this long after the aligned time
    pitch_win: float = 0.060    # the pitch decision for close pitches (review #2 R2-4): a 60 ms window
    pitch_hop: float = 0.002    # separates a semitone at B4 by ~20 dB where the 20 ms window gives ~2 dB


@dataclass(frozen=True)
class NoteResult:
    note: Note
    onset: float | None     # WAV s
    dom_db: float
    snr_db: float


@dataclass(frozen=True)
class Analysis:
    notes: list[NoteResult]
    shift: float                       # WAV s = schedule s + shift (+ the onset's own lag)
    ioi_err_ms: np.ndarray             # consecutive matched pairs: measured minus scheduled IOI
    cum_err_ms: list[float | None]     # per note: (onset - first onset) - (sched - first sched)
    drift_ms_per_min: float            # NaN when the coverage is too low (no drift is claimed)
    drift_total_ms: float              # the fitted slope over the whole piece (first to last scheduled note)
    extra: list[tuple[float, int]]     # (WAV s, pitch) onsets with no scheduled note
    first: int | None                  # list position of the first matched note
    ambiguous: bool = False            # another shift matched (nearly) as many notes
    alternatives: tuple[float, ...] = ()   # those other shifts
    rejected: int = 0                  # candidate matches dropped as noise (level or isolated)
    late_start: bool = False           # the first note falls before the WAV start (review #3 M3)

    @property
    def matched(self) -> int:
        return sum(r.onset is not None for r in self.notes)

    @property
    def missed(self) -> list[NoteResult]:
        return [r for r in self.notes if r.onset is None]

    @property
    def coverage(self) -> float:
        return self.matched / len(self.notes) if self.notes else 0.0

    @property
    def last(self) -> int | None:
        keep = [i for i, r in enumerate(self.notes) if r.onset is not None]
        return keep[-1] if keep else None

    @property
    def verdict_allowed(self) -> bool:
        """An NFR-04 verdict needs enough pairs, enough coverage and an unambiguous alignment."""
        return (self.ioi_err_ms.size >= MIN_PAIRS and self.coverage >= MIN_COVERAGE and not self.ambiguous
                and not self.late_start)

    def stats(self) -> dict[str, float]:
        e = self.ioi_err_ms
        if e.size < MIN_PAIRS:
            return {}
        a = np.abs(e)
        return {"mean_ms": float(np.mean(e)), "sigma_ms": float(np.std(e, ddof=1)),
                "p95_ms": float(np.percentile(a, 95)), "max_ms": float(np.max(a))}


def _envelopes(x: np.ndarray, sr: int, pitches: Sequence[int], win: float, hop: float):
    xb = lt.bandpass(x, sr, 250.0, 4000.0)
    env: dict[int, np.ndarray] = {}
    t = np.zeros(0)
    for m in pitches:
        t, env[m] = lt.tone_env_db(xb, sr, lt.expected_hz(m), 0.0, x.size / sr, win, hop)
        env[m] = np.where(np.isfinite(env[m]), env[m], -200.0)
    return t, env


def _dominance(env: dict[int, np.ndarray], pitches: Sequence[int]) -> dict[int, np.ndarray]:
    """Each pitch's level minus the loudest other scheduled pitch (one pitch: minus its own floor)."""
    if len(pitches) == 1:
        m = pitches[0]
        return {m: env[m] - np.percentile(env[m], 10)}
    stack = np.vstack([env[m] for m in pitches])
    return {m: env[m] - np.max(np.delete(stack, i, axis=0), axis=0) for i, m in enumerate(pitches)}


def onset_crossing(t: np.ndarray, env: np.ndarray, k: int, lo: int = 0, drop_db: float = 6.0,
                   stop: int = 0) -> float | None:
    """The onset before the peak `k`: the rising crossing of (peak - drop_db), never before index `lo`.

    `stop` > 0 bounds the walk-back of a note after a different pitch (review #3 M1): the index where
    this pitch became the loudest scheduled pitch. A semitone neighbour that is still sounding (legato,
    or the game's ring) leaks into this pitch's 20 ms envelope within the -6 dB band, and an unbounded
    walk-back ran into the previous note. When the walk reaches `stop` the onset is `t[stop]`; on a
    legato semitone step it is then within about 6 ms of the true onset (the 20 ms window cannot
    separate the two pitches better while both sound), against about 1 ms after a release.

    `lo` > 0 is the release dip before a same-pitch repeat (review #2 R2-1). The crossing is then the
    amplitude midpoint between the dip and the peak, searched only after the dip: on a clean attack
    (the dip at the noise) that is the -6 dB point, and when reverb or the game's ring fill the release
    it is still the middle of this note's own rise, not the previous note's attack. None when the rise
    from the dip is under MIN_REATTACK_DB (no audible re-attack)."""
    if lo > 0:
        if env[k] - env[lo] < MIN_REATTACK_DB:
            return None
        thr = 20.0 * math.log10((10 ** (env[lo] / 20.0) + 10 ** (env[k] / 20.0)) / 2.0)
    else:
        thr = env[k] - drop_db
    base = max(lo, stop)
    j = k
    while j > base and env[j - 1] >= thr:
        j -= 1
    if stop > lo and j == stop and env[j - 1] >= thr:
        return float(t[j])
    if j == 0 or env[j] == env[j - 1]:
        return float(t[j])
    frac = (thr - env[j - 1]) / (env[j] - env[j - 1])
    return float(t[j - 1] + frac * (t[j] - t[j - 1]))


def analyse(x: np.ndarray, sr: int, notes: Sequence[Note], p: AnalysisParams = AnalysisParams()) -> Analysis:
    notes = list(notes)
    pitches = sorted({n.pitch for n in notes})
    t, env = _envelopes(x, sr, pitches, p.win, p.hop)
    empty = Analysis([NoteResult(n, None, math.nan, math.nan) for n in notes], math.nan, np.zeros(0),
                     [None] * len(notes), math.nan, math.nan, [], None)
    if t.size < 3:
        return empty
    stack = np.vstack([env[m] for m in pitches])
    dom = _dominance(env, pitches)
    floor = {m: float(np.percentile(env[m], 10)) for m in pitches}
    # The pitch decision with a longer window (R2-4), on the same time grid. The onset stays on the
    # 20 ms envelope; this one only says which pitch sounds over the first `pitch_win` of the note.
    tl_, env_l = _envelopes(x, sr, pitches, p.pitch_win, p.pitch_hop)
    if tl_.size >= 2:
        dom_l = {m: np.interp(t, tl_, v) for m, v in _dominance(env_l, pitches).items()}
    else:
        dom_l = {m: np.full_like(t, -200.0) for m in pitches}

    # The envelope's real step (review #3 M2): `tone_env_db` hops a whole number of samples, so at
    # 44.1 kHz the 1 ms hop is 44 samples (0.998 ms). Mapping time with `p.hop` drifted 2.3 ms per s.
    step = float(t[1] - t[0])

    def idx(tt):
        return np.clip(np.round((np.asarray(tt) - t[0]) / step).astype(int), 0, t.size - 1)

    sched = np.array([n.t for n in notes])
    rows = np.array([pitches.index(n.pitch) for n in notes])
    domstack = np.vstack([dom[m] for m in pitches])
    dur = x.size / sr

    # One alignment for the run: the shift at which the scheduled pitches rise the most at their
    # scheduled times (a tone's own envelope jumps at its onset), plus how much they dominate the
    # others just after it. Coarse, then fine, for every strong candidate (a periodic piece of which
    # only a part sounds scores the same at shifts a whole cycle apart: review #2 R2-3).
    r = max(1, round(p.rise / step))
    risestack = np.full_like(stack, 0.0)
    risestack[:, r:-r] = stack[:, 2 * r:] - stack[:, : -2 * r]
    risestack = np.clip(risestack, -10.0, 40.0)
    domclip = np.clip(domstack, -20.0, 20.0)

    def score(shifts: np.ndarray) -> np.ndarray:
        out = np.empty(shifts.size)
        for k in range(0, shifts.size, 512):
            s = shifts[k: k + 512]
            at_ = sched[None, :] + s[:, None]
            inside = (at_ >= 0) & (at_ <= dur)
            v = risestack[rows[None, :], idx(at_)] + 0.5 * domclip[rows[None, :], idx(at_ + p.peak_probe)]
            out[k: k + 512] = np.where(inside, v, -10.0).mean(axis=1)
        return out

    # Shifts down to the one that puts the last note at the WAV start (review #3 M3): a recording started
    # after the playback aligns where its notes really are, not one cycle off with every note inside.
    # The grid stays anchored at -sched[0] (the shifts in the WAV land where they did before M3: the
    # alignment score is jagged and the refinement only looks one coarse step around each candidate).
    back = math.ceil((sched[-1] - sched[0]) / p.coarse) * p.coarse
    coarse = np.arange(-sched[0] - back, dur - sched[0], p.coarse)
    if coarse.size == 0:
        return empty
    sc = score(coarse)
    # The candidate baseline over the shifts that keep the first note inside the WAV, as before M3: the
    # shifts that push notes out score low and would lower the median, admitting weaker candidates.
    inner = sc[coarse >= -sched[0] - p.coarse / 2]
    base, top = float(np.median(inner if inner.size else sc)), float(np.max(sc))
    cands: list[float] = []
    sep = p.before + p.after
    for c in np.argsort(sc)[::-1]:
        if sc[c] < base + 0.5 * (top - base) or len(cands) >= 16:
            break
        if all(abs(coarse[c] - s) > sep for s in cands):
            cands.append(float(coarse[c]))

    def refine(s0: float) -> float:
        fine = np.arange(s0 - p.coarse, s0 + p.coarse + p.hop / 2, p.hop)
        return float(fine[int(np.argmax(score(fine)))])

    hold = max(1, round(p.extra_hold / step))
    close = {m for m in pitches if any(abs(m - o) == 1 for o in pitches)}  # a semitone neighbour is scheduled
    on_note = {m: (env[m] - floor[m] >= p.min_snr_db) & (dom[m] >= p.min_dom_db) for m in pitches}

    def match(shift: float) -> tuple[list[NoteResult], int]:
        results: list[NoteResult] = []
        for j, n in enumerate(notes):
            e = n.t + shift
            i0, i1 = int(idx(e - p.before)), int(idx(e + p.after))
            if i1 - i0 < 3 or e - p.before < 0 or e + p.after > dur:
                results.append(NoteResult(n, None, math.nan, math.nan))
                continue
            lo, hi = i0, i1
            floor_i = 0
            # A repeat of the same pitch (the console is monophonic, so only the neighbours can sound
            # in the window): the neighbour's sustain is as loud as this note. Look for this note's
            # peak, and its onset, only between the release dips that separate it from a same-pitch
            # neighbour (the envelope minimum from halfway between the two scheduled times to just
            # after the later one); a dropped repeat then finds no peak instead of the sustain.
            if j > 0 and notes[j - 1].pitch == n.pitch:
                d0 = max(i0, int(idx((notes[j - 1].t + n.t) / 2.0 + shift)))
                d1 = max(d0 + 1, min(i1 - 2, int(idx(e + p.dip_after))))
                lo = floor_i = d0 + int(np.argmin(env[n.pitch][d0:d1]))
            if j + 1 < len(notes) and notes[j + 1].pitch == n.pitch:
                d0 = max(lo + 1, int(idx((n.t + notes[j + 1].t) / 2.0 + shift)))
                d1 = max(d0 + 1, int(idx(notes[j + 1].t + shift + p.dip_after)))
                hi = min(i1, d0 + int(np.argmin(env[n.pitch][d0:d1])))
            if hi - lo < 1:
                results.append(NoteResult(n, None, math.nan, math.nan))
                continue
            k = lo + int(np.argmax(env[n.pitch][lo:hi]))
            stop = 0
            if j > 0 and abs(notes[j - 1].pitch - n.pitch) == 1:
                # After a semitone neighbour: never walk back past where this pitch became the loudest
                # (M1). Only there: a wider step separates on the 20 ms window (the legato metronome
                # matched 360 of 360 without the bound), so every other onset stays as it was.
                below = np.flatnonzero(dom[n.pitch][i0:k] < 0.0)
                stop = i0 + int(below[-1]) + 1 if below.size else 0
            d = float(dom[n.pitch][k])
            snr = float(env[n.pitch][k] - floor[n.pitch])
            # Sounding, not a click: dominant and above the floor for most of `extra_hold` around the peak.
            h0 = max(0, k - round(p.hold_lead * hold))
            ok = d >= p.min_dom_db and snr >= p.min_snr_db and np.mean(on_note[n.pitch][h0: h0 + hold]) >= p.hold_frac
            onset = onset_crossing(t, env[n.pitch], k, floor_i, stop=stop) if ok else None
            if not ok and snr >= p.min_snr_db and n.pitch in close:
                # A semitone neighbour leaks into the 20 ms envelopes (B4/C5 are 2 dB apart there):
                # decide the pitch on the long window centred on the note's first `pitch_win`, held
                # on that window's dominance and the 20 ms level.
                onset = onset_crossing(t, env[n.pitch], k, floor_i, stop=stop)
                if onset is not None:
                    c = int(idx(onset + p.pitch_win / 2.0))
                    dl = float(dom_l[n.pitch][c])
                    c0 = max(0, c - hold // 2)
                    held = np.mean((dom_l[n.pitch][c0: c0 + hold] >= p.min_dom_db)
                                   & (env[n.pitch][c0: c0 + hold] - floor[n.pitch] >= p.min_snr_db))
                    if dl >= p.min_dom_db and held >= p.hold_frac:
                        d = dl
                    else:
                        onset = None
            if onset is not None and onset < t[i0]:
                onset = None  # the pitch was already sounding before the window: not this note's attack
            results.append(NoteResult(n, onset, d, snr))
        return results

    def take_level(res: list[NoteResult]) -> float:
        levels = [r_.snr_db for r_ in res if r_.onset is not None]
        return float(np.percentile(levels, 90)) if levels else -math.inf

    def reject(results: list[NoteResult], level: float) -> tuple[list[NoteResult], int]:
        # Noise rejection (R2-2): a match far below the take's note level is a random rise of the
        # envelope in a silent stretch, not a note; an isolated one (no matched neighbour: a dropped
        # note on each side, or a silent stretch) must be closer to that level, half the range.
        got = [r_.onset is not None for r_ in results]
        min_level = level - LEVEL_RANGE_DB
        got = [g and results[i].snr_db >= min_level for i, g in enumerate(got)]
        iso = [g and not ((i > 0 and got[i - 1]) or (i + 1 < len(got) and got[i + 1])) for i, g in enumerate(got)]
        got = [g and not (iso[i] and results[i].snr_db < min_level + LEVEL_RANGE_DB / 2) for i, g in enumerate(got)]
        out, rejected = list(results), 0
        for i, r_ in enumerate(results):
            if r_.onset is not None and not got[i]:
                out[i] = NoteResult(r_.note, None, r_.dom_db, r_.snr_db)
                rejected += 1
        return out, rejected

    def first_of(res: list[NoteResult]) -> int:
        return next((i for i, r_ in enumerate(res) if r_.onset is not None), len(res))

    raw = [(s, match(s)) for s in (refine(c) for c in cands)]
    # The take's note level does not depend on the shift: the loudest candidate's (a wrong shift
    # matches a few real notes and much noise, so its own level would be the noise's).
    level = max(take_level(res) for _, res in raw)
    tried = []
    for s, res in raw:
        res, rej = reject(res, level)
        tried.append((s, res, rej, sum(r_.onset is not None for r_ in res)))
    best_n = max(n_ for *_, n_ in tried)
    near = [c for c in tried if c[3] >= best_n - max(1, TIE_SHARE * best_n)] if best_n else tried[:1]
    # Near-tie: assume the take starts at the earliest note the piece allows (the recording is started
    # before the playback), then the most matches.
    shift, results, rejected, _ = min(near, key=lambda c: (first_of(c[1]), -c[3]))
    ambiguous = best_n > 0 and len(near) > 1
    alternatives = tuple(sorted(c[0] for c in near if c[0] != shift))
    # The first note's window starts before the WAV: the recorder started after the playback (or too
    # close to it). The notes before the WAV are lost, so the take gets no drift and no verdict.
    late_start = best_n > 0 and sched[0] + shift - p.before < 0

    got = [r_.onset for r_ in results]
    pairs = [(i, i + 1) for i in range(len(results) - 1) if got[i] is not None and got[i + 1] is not None]
    err = np.array([((got[j] - got[i]) - (sched[j] - sched[i])) * 1000.0 for i, j in pairs])
    keep = [i for i, g in enumerate(got) if g is not None]
    first = keep[0] if keep else None
    cum: list[float | None] = [None] * len(results)
    for i in keep:
        cum[i] = ((got[i] - got[first]) - (sched[i] - sched[first])) * 1000.0
    # Drift only over a take that covers the piece (R2-2): on a partial take the fit runs over a
    # fraction of it, or over noise.
    # The drift is NFR-04's "over the piece" (review #3 L1): the fitted slope times the scheduled length
    # of the whole piece, also when the matched span is shorter (a missing tail).
    if err.size >= MIN_PAIRS and len(keep) >= MIN_COVERAGE * len(notes) and not ambiguous and not late_start:
        slope = float(np.polyfit(sched[keep], [cum[i] for i in keep], 1)[0])  # ms per s
        drift_min, drift_total = slope * 60.0, slope * float(sched[-1] - sched[0])
    else:
        drift_min = drift_total = math.nan

    # Extra onsets: a pitch rising above its threshold after quiet, with no scheduled note of that pitch.
    extra: list[tuple[float, int]] = []
    gap = max(1, round(p.extra_gap / step))
    for m in pitches:
        on = (env[m] - floor[m] >= p.min_snr_db + 6.0) & (dom[m] >= p.min_dom_db)
        quiet = np.convolve((~on).astype(float), np.ones(gap), mode="full")[: on.size]  # quiet samples in the last `gap`
        starts = np.flatnonzero(on[1:] & (quiet[:-1] >= gap)) + 1
        # A note holds for at least `extra_hold` (80 % of it on): a click across the bands is not one.
        held = np.convolve(on.astype(float), np.ones(hold), mode="full")[hold - 1:]  # on samples in [k, k+hold)
        starts = starts[held[starts] >= 0.8 * hold]
        mine = sched[[i for i, n in enumerate(notes) if n.pitch == m]] + shift
        for s in starts:
            ts = float(t[s])
            if not np.any((ts >= mine - p.before) & (ts <= mine + p.after + p.extra_ring)):
                extra.append((ts, m))
    extra.sort()
    return Analysis(results, shift, err, cum, drift_min, drift_total, extra, first, ambiguous, alternatives,
                    rejected, late_start)


# ---------------------------------------------------------------------------
# Report (pure)
# ---------------------------------------------------------------------------


def verdict_lines(a: Analysis) -> list[str]:
    if a.ioi_err_ms.size < MIN_PAIRS:
        return [f"NFR-04: not judged (fewer than {MIN_PAIRS} matched note pairs)"]
    if a.late_start:
        return ["NFR-04: not judged (the recording started after the playback: the first notes fall before "
                "the WAV start; start the recorder first)"]
    if a.coverage < MIN_COVERAGE:
        return [f"NFR-04: not judged (insufficient coverage: {a.matched} of {len(a.notes)} notes matched, "
                f"{a.coverage:.1%}, under {MIN_COVERAGE:.0%}; a partial take is not a timing result)"]
    if a.ambiguous:
        return ["NFR-04: not judged (ambiguous alignment: other shifts match as many notes, or within "
                f"{TIE_SHARE:.0%} of them)"]
    st = a.stats()
    p95, mx = st["p95_ms"] / FRAME_MS, st["max_ms"] / FRAME_MS
    drift = abs(a.drift_total_ms) / FRAME_MS
    def pf(ok: bool) -> str:
        return "PASS" if ok else "FAIL"
    return [f"NFR-04 IOI error p95 {p95:.3f} frames <= {NFR_P95_FRAMES}: {pf(p95 <= NFR_P95_FRAMES)}",
            f"NFR-04 IOI error max {mx:.3f} frames <= {NFR_MAX_FRAMES}: {pf(mx <= NFR_MAX_FRAMES)}",
            f"NFR-04 drift over the piece {drift:.3f} frames < {NFR_DRIFT_FRAMES}: "
            f"{pf(drift < NFR_DRIFT_FRAMES)}"]


def report_lines(a: Analysis, meta: dict[str, str]) -> list[str]:
    out = ["# Timing analysis", ""]
    out += [f"- {k}: {v}" for k, v in meta.items()]
    n = len(a.notes)
    out.append(f"- notes scheduled: {n}, matched: {a.matched} ({a.coverage:.1%}), missed: {len(a.missed)}, "
               f"extra onsets: {len(a.extra)}")
    if a.rejected:
        out.append(f"- rejected as noise: {a.rejected} candidate match(es) (too quiet or with no matched neighbour)")
    if a.late_start:
        out.append("- the recording started after the playback (the first note falls before the WAV start): "
                   "the notes before it are missed; no drift and no NFR-04 verdict")
    if a.coverage < MIN_COVERAGE:
        out.append(f"- coverage under {MIN_COVERAGE:.0%}: a partial take (the console stopped, a cut hold, "
                   "a wrong timeline); no drift and no NFR-04 verdict")
    first = a.notes[a.first].note.index if a.first is not None else "-"
    out.append(f"- alignment: WAV time = schedule time + {a.shift:.3f} s; times below are relative to the first "
               f"matched note (index {first})")
    if a.ambiguous:
        alts = ", ".join(f"{s:+.3f} s" for s in a.alternatives)
        out.append(f"- alignment ambiguous: the shift(s) {alts} match as many notes, or within {TIE_SHARE:.0%} (a periodic piece of which "
                   "only a part sounds); the take is assumed to start at the earliest note; no verdict")
    out += ["", "## IOI error (measured minus scheduled, consecutive matched notes)", ""]
    st = a.stats()
    if st:
        out += [f"- {k[:-3]}: {v:.2f} ms ({v / FRAME_MS:.3f} frames)" for k, v in st.items()]
        out.append(f"- pairs: {a.ioi_err_ms.size}")
        if not a.verdict_allowed:
            out.append("- for information only: the IOIs of the notes that sounded, not a timing result for the piece")
    else:
        out.append(f"- fewer than {MIN_PAIRS} matched pairs: no statistics")
    out += ["", "## Drift (cumulative error vs time, linear fit)", ""]
    if math.isfinite(a.drift_ms_per_min):
        lo, hi = a.notes[a.first], a.notes[a.last]
        out += [f"- slope: {a.drift_ms_per_min:+.3f} ms per minute",
                f"- over the piece ({a.notes[-1].note.t - a.notes[0].note.t:.1f} s; fitted on index "
                f"{lo.note.index} to {hi.note.index}, {hi.note.t - lo.note.t:.1f} s): "
                f"{a.drift_total_ms:+.2f} ms ({a.drift_total_ms / FRAME_MS:+.3f} frames)"]
    else:
        out.append(f"- not measured (needs {MIN_PAIRS} matched pairs, {MIN_COVERAGE:.0%} of the notes matched, an "
                   "unambiguous alignment and a recording started before the playback)")
    out += ["", "## Verdict (NFR-04)", ""]
    out += [f"- {line}" for line in verdict_lines(a)]
    out += ["", "## Missed notes", ""]
    if a.missed:
        out += ["| index | pitch | scheduled s |", "|---|---|---|"]
        out += [f"| {r.note.index} | {note_name(r.note.pitch)} ({r.note.pitch}) | {r.note.t:.3f} |" for r in a.missed]
    else:
        out.append("none")
    out += ["", "## Extra onsets", ""]
    if a.extra:
        t0 = a.notes[a.first].onset if a.first is not None else 0.0
        col = "s from the first matched note" if a.first is not None else "s from the WAV start"
        out += [f"| {col} | pitch |", "|---|---|"]
        out += [f"| {ts - t0:.3f} | {note_name(m)} ({m}) |" for ts, m in a.extra]
    else:
        out.append("none")
    return out


CSV_COLUMNS = ("index", "pitch", "note", "fingering", "sched_s", "onset_wav_s", "cum_err_ms", "ioi_err_ms",
               "dom_db", "snr_db", "matched")


def csv_rows(a: Analysis) -> list[dict[str, str]]:
    rows = []
    prev: int | None = None
    for i, r in enumerate(a.notes):
        ioi = ""
        if r.onset is not None and prev == i - 1 and a.notes[prev].onset is not None:
            ioi = f"{((r.onset - a.notes[prev].onset) - (r.note.t - a.notes[prev].note.t)) * 1000.0:.2f}"
        rows.append({"index": str(r.note.index), "pitch": str(r.note.pitch), "note": note_name(r.note.pitch),
                     "fingering": r.note.fingering, "sched_s": f"{r.note.t:.6f}",
                     "onset_wav_s": "" if r.onset is None else f"{r.onset:.6f}",
                     "cum_err_ms": "" if a.cum_err_ms[i] is None else f"{a.cum_err_ms[i]:.2f}",
                     "ioi_err_ms": ioi, "dom_db": f"{r.dom_db:.1f}", "snr_db": f"{r.snr_db:.1f}",
                     "matched": "yes" if r.onset is not None else "no"})
        if r.onset is not None:
            prev = i
    return rows


def write_reports(wav: pathlib.Path, a: Analysis, meta: dict[str, str]) -> tuple[pathlib.Path, pathlib.Path]:
    md, table = wav.with_name(wav.stem + "-timing.md"), wav.with_name(wav.stem + "-timing.csv")
    md.write_text("\n".join(report_lines(a, meta)) + "\n", encoding="utf-8")
    with table.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=CSV_COLUMNS)
        w.writeheader()
        w.writerows(csv_rows(a))
    return md, table


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def allowed_output(path: pathlib.Path, repo: pathlib.Path = REPO, recordings: pathlib.Path = RECORDINGS) -> bool:
    """Recordings and reports are game audio: inside the repo only under spikes/recordings/.

    Review #3 M4: the paths are compared case-folded (APFS is case-insensitive, so `BONOORU/docs` is the
    repo's docs/), and a path inside any git work tree (another clone, a worktree) must be git-ignored."""
    p = path.resolve()

    def inside(a: pathlib.Path, b: pathlib.Path) -> bool:
        pa, pb = str(a).casefold(), str(b.resolve()).casefold()
        return pa == pb or pa.startswith(pb.rstrip("/\\") + os.sep)

    if inside(p, repo) and not inside(p, recordings):
        return False
    return not _tracked_by_git(p)


def _tracked_by_git(p: pathlib.Path) -> bool:
    """True when `p` is inside a git work tree and not git-ignored there (False when git is missing)."""
    d = p.parent
    while not d.exists() and d != d.parent:
        d = d.parent
    try:
        top = subprocess.run(["git", "-C", str(d), "rev-parse", "--show-toplevel"], capture_output=True,
                             text=True, timeout=10)
        if top.returncode != 0:
            return False
        ign = subprocess.run(["git", "-C", top.stdout.strip(), "check-ignore", "-q", "--no-index", str(p)],
                             capture_output=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return False
    return ign.returncode != 0


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("wav", nargs="?", help="the recording (WAV, 16 or 32-bit PCM)")
    ap.add_argument("timeline", nargs="?", help="the timeline played (ocb-dev export)")
    ap.add_argument("--record", metavar="OUT.wav", help="record the microphone until Enter or Ctrl+C")
    ap.add_argument("--timeline", dest="timeline_opt", metavar="CSV", help="with --record: analyse afterwards")
    ap.add_argument("--backend", default="sounddevice", choices=("sounddevice", "ffmpeg"),
                    help="capture: sounddevice (PortAudio, lossless; default) or ffmpeg avfoundation")
    ap.add_argument("--device", default="MacBook Pro Microphone", help="input device, name or index")
    ap.add_argument("--sample-rate", type=int, default=48000)
    ap.add_argument("--min-dom-db", type=float, default=AnalysisParams.min_dom_db)
    ap.add_argument("--min-snr-db", type=float, default=AnalysisParams.min_snr_db)
    return ap


# The console shows at most this many rows of the missed-note and extra-onset tables (all are in the .md).
CONSOLE_ROWS = 40


def console_lines(a: Analysis, meta: dict[str, str], md: pathlib.Path) -> list[str]:
    """The report for the terminal: every line but the title, the tables capped at CONSOLE_ROWS rows
    with the count left and the report path (review #2 R2-5: an empty `## Missed notes` read as none)."""
    out: list[str] = []
    rows, section = 0, ""
    for line in report_lines(a, meta)[2:]:
        if line.startswith("## "):
            rows, section = 0, line
            out.append(line)
        elif line.startswith("| ") and (line[2:3].isdigit() or line[2:3] == "-"):  # a table row
            rows += 1
            if rows <= CONSOLE_ROWS:
                out.append(line)
            elif rows == CONSOLE_ROWS + 1:
                total = len(a.missed) if "Missed" in section else len(a.extra)
                what = "missed notes" if "Missed" in section else "extra onsets"
                out.append(f"... {total - CONSOLE_ROWS} more {what} in {md}")
        elif line:
            out.append(line)
    return out


def run_analysis(wav: pathlib.Path, timeline: pathlib.Path, p: AnalysisParams) -> int:
    if not allowed_output(wav):
        print(f"analyse_timing: {wav}: recordings stay in spikes/recordings/ (git-ignored)", file=sys.stderr)
        return 2
    try:
        notes = parse_timeline(timeline.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, TimelineError) as e:
        print(f"analyse_timing: {timeline}: {e}", file=sys.stderr)
        return 2
    try:
        x, sr = lt.read_wav(wav)
    except (OSError, EOFError, ValueError) as e:
        print(f"analyse_timing: {wav}: {e}", file=sys.stderr)
        return 2
    except Exception as e:  # noqa: BLE001 - wave.Error, for a file that is not a WAV
        print(f"analyse_timing: {wav}: not a WAV file ({e})", file=sys.stderr)
        return 2
    a = analyse(x, sr, notes, p)
    meta = {"recording": wav.name, "timeline": timeline.name, "sample rate": f"{sr} Hz",
            "recording length": f"{x.size / sr:.1f} s"}
    md, table = write_reports(wav, a, meta)
    print("\n".join(console_lines(a, meta, md)))
    print(f"report: {md}\nper note: {table}")
    return 0


def record(out: pathlib.Path, backend: str, device: str, sr: int) -> int:
    if not allowed_output(out):
        print(f"analyse_timing: {out}: recordings stay in spikes/recordings/ (git-ignored)", file=sys.stderr)
        return 2
    out.parent.mkdir(parents=True, exist_ok=True)
    rec = lt.make_recorder(backend, device, sr, out)
    try:
        rec.start()
    except (RuntimeError, OSError) as e:
        print(f"analyse_timing: {e}", file=sys.stderr)
        return 2
    print(f"recording {out} ({backend}, {device!r}); play the timeline with ocb-dev now, "
          "then press Enter here (or Ctrl+C)", flush=True)
    try:
        input()
    except (KeyboardInterrupt, EOFError):
        pass
    err = rec.stop()
    print(f"recorded {rec.total / sr:.1f} s to {out}")
    bad = False
    if err:
        print(f"analyse_timing: the recorder reported an error: {err}", file=sys.stderr)
        bad = True
    if getattr(rec, "overflows", 0):
        print(f"analyse_timing: {rec.overflows} input overflow(s): samples were lost", file=sys.stderr)
        bad = True
    if bad:
        # A take that lost samples has no valid timing: no analysis, no verdict, exit 2.
        print("analyse_timing: this take is not valid for timing; record it again", file=sys.stderr)
        return 2
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    ap = build_parser()
    try:
        a = ap.parse_args(argv)
    except SystemExit as e:
        return 0 if e.code == 0 else 2
    p = AnalysisParams(min_dom_db=a.min_dom_db, min_snr_db=a.min_snr_db)
    if a.record:
        if a.wav or a.timeline:
            print("analyse_timing: --record takes no positional arguments (use --timeline)", file=sys.stderr)
            return 2
        out = pathlib.Path(a.record)
        tl = pathlib.Path(a.timeline_opt) if a.timeline_opt else None
        if tl is not None:
            # Parse it now (review #2 R2-9): a wrong file is found before a take, not after it.
            try:
                parse_timeline(tl.read_text(encoding="utf-8"))
            except (OSError, UnicodeDecodeError, TimelineError) as e:
                print(f"analyse_timing: {tl}: {e}", file=sys.stderr)
                return 2
        rc = record(out, a.backend, a.device, a.sample_rate)
        if rc != 0 or tl is None:
            return rc
        return run_analysis(out, tl, p)
    if not a.wav or not (a.timeline or a.timeline_opt):
        ap.print_usage(sys.stderr)
        return 2
    return run_analysis(pathlib.Path(a.wav), pathlib.Path(a.timeline or a.timeline_opt), p)


if __name__ == "__main__":
    sys.exit(main())
