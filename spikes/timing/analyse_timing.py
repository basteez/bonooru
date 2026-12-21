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
import pathlib
import re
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
        if not t_text.isdigit():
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
    drift_ms_per_min: float
    drift_total_ms: float
    extra: list[tuple[float, int]]     # (WAV s, pitch) onsets with no scheduled note
    first: int | None                  # list position of the first matched note

    @property
    def matched(self) -> int:
        return sum(r.onset is not None for r in self.notes)

    @property
    def missed(self) -> list[NoteResult]:
        return [r for r in self.notes if r.onset is None]

    def stats(self) -> dict[str, float]:
        e = self.ioi_err_ms
        if e.size < MIN_PAIRS:
            return {}
        a = np.abs(e)
        return {"mean_ms": float(np.mean(e)), "sigma_ms": float(np.std(e, ddof=1)),
                "p95_ms": float(np.percentile(a, 95)), "max_ms": float(np.max(a))}


def _envelopes(x: np.ndarray, sr: int, pitches: Sequence[int], p: AnalysisParams):
    xb = lt.bandpass(x, sr, 250.0, 4000.0)
    env: dict[int, np.ndarray] = {}
    t = np.zeros(0)
    for m in pitches:
        t, env[m] = lt.tone_env_db(xb, sr, lt.expected_hz(m), 0.0, x.size / sr, p.win, p.hop)
        env[m] = np.where(np.isfinite(env[m]), env[m], -200.0)
    return t, env


def analyse(x: np.ndarray, sr: int, notes: Sequence[Note], p: AnalysisParams = AnalysisParams()) -> Analysis:
    pitches = sorted({n.pitch for n in notes})
    t, env = _envelopes(x, sr, pitches, p)
    empty = Analysis([NoteResult(n, None, math.nan, math.nan) for n in notes], math.nan, np.zeros(0),
                     [None] * len(notes), math.nan, math.nan, [], None)
    if t.size < 3:
        return empty
    stack = np.vstack([env[m] for m in pitches])
    if len(pitches) > 1:
        dom = {}
        for i, m in enumerate(pitches):
            dom[m] = env[m] - np.max(np.delete(stack, i, axis=0), axis=0)
    else:
        dom = {pitches[0]: env[pitches[0]] - np.percentile(env[pitches[0]], 10)}
    floor = {m: float(np.percentile(env[m], 10)) for m in pitches}

    def idx(tt):
        return np.clip(np.round((np.asarray(tt) - t[0]) / p.hop).astype(int), 0, t.size - 1)

    sched = np.array([n.t for n in notes])
    rows = np.array([pitches.index(n.pitch) for n in notes])
    domstack = np.vstack([dom[m] for m in pitches])
    dur = x.size / sr

    # One alignment for the run: the shift at which the scheduled pitches rise the most at their
    # scheduled times (a tone's own envelope jumps at its onset), plus how much they dominate the
    # others just after it. Coarse, then fine.
    r = max(1, round(p.rise / p.hop))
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

    lo, hi = -sched[0], dur - sched[0]
    coarse = np.arange(lo, hi, p.coarse)
    if coarse.size == 0:
        return empty
    best = float(coarse[int(np.argmax(score(coarse)))])
    fine = np.arange(best - p.coarse, best + p.coarse + p.hop / 2, p.hop)
    shift = float(fine[int(np.argmax(score(fine)))])

    hold = max(1, round(p.extra_hold / p.hop))
    on_note = {m: (env[m] - floor[m] >= p.min_snr_db) & (dom[m] >= p.min_dom_db) for m in pitches}
    results: list[NoteResult] = []
    for j, n in enumerate(notes):
        e = n.t + shift
        i0, i1 = int(idx(e - p.before)), int(idx(e + p.after))
        if i1 - i0 < 3 or e - p.before < 0 or e + p.after > dur:
            results.append(NoteResult(n, None, math.nan, math.nan))
            continue
        lo, hi = i0, i1
        # A repeat of the same pitch (the console is monophonic, so only the neighbours can sound in
        # the window): the neighbour's sustain is as loud as this note. Look for this note's peak only
        # between the release dips that separate it from a same-pitch neighbour (the envelope minimum
        # from halfway between the two scheduled times to just after the later one); a dropped repeat
        # then finds no peak instead of the neighbour's sustain.
        if j > 0 and notes[j - 1].pitch == n.pitch:
            d0 = max(i0, int(idx((notes[j - 1].t + n.t) / 2.0 + shift)))
            d1 = max(d0 + 1, min(i1 - 2, int(idx(e + p.dip_after))))
            lo = d0 + int(np.argmin(env[n.pitch][d0:d1]))
        if j + 1 < len(notes) and notes[j + 1].pitch == n.pitch:
            d0 = max(lo + 1, int(idx((n.t + notes[j + 1].t) / 2.0 + shift)))
            d1 = max(d0 + 1, int(idx(notes[j + 1].t + shift + p.dip_after)))
            hi = min(i1, d0 + int(np.argmin(env[n.pitch][d0:d1])))
        if hi - lo < 1:
            results.append(NoteResult(n, None, math.nan, math.nan))
            continue
        k = lo + int(np.argmax(env[n.pitch][lo:hi]))
        d = float(dom[n.pitch][k])
        snr = float(env[n.pitch][k] - floor[n.pitch])
        # Sounding, not a click: dominant and above the floor for most of `extra_hold` around the peak.
        h0 = max(0, k - round(p.hold_lead * hold))
        ok = d >= p.min_dom_db and snr >= p.min_snr_db and np.mean(on_note[n.pitch][h0: h0 + hold]) >= p.hold_frac
        results.append(NoteResult(n, lt.half_crossing(t, env[n.pitch], k) if ok else None, d, snr))

    got = [r.onset for r in results]
    pairs = [(i, i + 1) for i in range(len(results) - 1) if got[i] is not None and got[i + 1] is not None]
    err = np.array([((got[j] - got[i]) - (sched[j] - sched[i])) * 1000.0 for i, j in pairs])
    keep = [i for i, g in enumerate(got) if g is not None]
    first = keep[0] if keep else None
    cum: list[float | None] = [None] * len(results)
    for i in keep:
        cum[i] = ((got[i] - got[first]) - (sched[i] - sched[first])) * 1000.0
    if len(keep) >= 3:
        slope = float(np.polyfit(sched[keep], [cum[i] for i in keep], 1)[0])  # ms per s
        span = float(sched[keep[-1]] - sched[keep[0]])
        drift_min, drift_total = slope * 60.0, slope * span
    else:
        drift_min = drift_total = math.nan

    # Extra onsets: a pitch rising above its threshold after quiet, with no scheduled note of that pitch.
    extra: list[tuple[float, int]] = []
    gap = max(1, round(p.extra_gap / p.hop))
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
    return Analysis(results, shift, err, cum, drift_min, drift_total, extra, first)


# ---------------------------------------------------------------------------
# Report (pure)
# ---------------------------------------------------------------------------


def verdict_lines(a: Analysis) -> list[str]:
    st = a.stats()
    if not st:
        return [f"NFR-04: not judged (fewer than {MIN_PAIRS} matched note pairs)"]
    p95, mx = st["p95_ms"] / FRAME_MS, st["max_ms"] / FRAME_MS
    drift = abs(a.drift_total_ms) / FRAME_MS
    def pf(ok: bool) -> str:
        return "PASS" if ok else "FAIL"
    return [f"NFR-04 IOI error p95 {p95:.3f} frames <= {NFR_P95_FRAMES}: {pf(p95 <= NFR_P95_FRAMES)}",
            f"NFR-04 IOI error max {mx:.3f} frames <= {NFR_MAX_FRAMES}: {pf(mx <= NFR_MAX_FRAMES)}",
            f"NFR-04 drift over the piece {drift:.3f} frames < {NFR_DRIFT_FRAMES}: {pf(drift < NFR_DRIFT_FRAMES)}"]


def report_lines(a: Analysis, meta: dict[str, str]) -> list[str]:
    out = ["# Timing analysis", ""]
    out += [f"- {k}: {v}" for k, v in meta.items()]
    n = len(a.notes)
    out += [f"- notes scheduled: {n}, matched: {a.matched}, missed: {len(a.missed)}, extra onsets: {len(a.extra)}",
            f"- alignment: WAV time = schedule time + {a.shift:.3f} s; times below are relative to the first "
            f"matched note (index {a.notes[a.first].note.index if a.first is not None else '-'})", "",
            "## IOI error (measured minus scheduled, consecutive matched notes)", ""]
    st = a.stats()
    if st:
        out += [f"- {k[:-3]}: {v:.2f} ms ({v / FRAME_MS:.3f} frames)" for k, v in st.items()]
        out.append(f"- pairs: {a.ioi_err_ms.size}")
    else:
        out.append(f"- fewer than {MIN_PAIRS} matched pairs: no statistics")
    out += ["", "## Drift (cumulative error vs time, linear fit)", "",
            f"- slope: {a.drift_ms_per_min:+.3f} ms per minute",
            f"- over the piece: {a.drift_total_ms:+.2f} ms ({a.drift_total_ms / FRAME_MS:+.3f} frames)", "",
            "## Verdict (NFR-04)", ""]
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
        out += ["| s from the first matched note | pitch |", "|---|---|"]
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
    """Recordings and reports are game audio: inside the repo only under spikes/recordings/."""
    p = path.resolve()
    try:
        p.relative_to(repo.resolve())
    except ValueError:
        return True
    try:
        p.relative_to(recordings.resolve())
        return True
    except ValueError:
        return False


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
    for line in report_lines(a, meta)[2:]:
        if line.startswith("- ") or line.startswith("## "):
            print(line)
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
        if tl is not None and not tl.is_file():
            print(f"analyse_timing: {tl}: no such file", file=sys.stderr)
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
