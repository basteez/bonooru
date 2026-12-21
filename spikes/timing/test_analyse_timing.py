"""Tests for analyse_timing.py with synthetic audio only: no microphone, no port, no console.

SPDX-License-Identifier: MIT (the project licence, see LICENSE at the repo root).
Run: uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys

import pytest

np = pytest.importorskip("numpy")

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
_spec = importlib.util.spec_from_file_location("analyse_timing", HERE / "analyse_timing.py")
at = importlib.util.module_from_spec(_spec)
sys.modules["analyse_timing"] = at
_spec.loader.exec_module(at)
lt = at.lt

SR = 16000  # every pitch is below 1.5 kHz; the band-pass stops at 4 kHz
METRONOME = REPO / "app/core/tests/fixtures/scores/metronome-120.timeline.csv"
FRAME_MS = 1000.0 / 60.0


def synth_csv(times_s, pitches) -> str:
    """A `to_csv`-shaped timeline: a press row after each `# note` line, a release row, END."""
    out = ["# start_lead_us: 500000", "t_us,state"]
    for i, (t, m) in enumerate(zip(times_s, pitches)):
        out.append(f"# note {i} pitch {m} A/None/None")
        out.append(f"{round(t * 1e6)},0400088080808000")
        out.append(f"{round(t * 1e6) + 30000},0000088080808000")
    out.append(f"{round(times_s[-1] * 1e6) + 60000},0000088080808001")
    return "\n".join(out) + "\n"


def render(notes, start=1.0, latency=0.06, jitter=None, drift_ms_per_s=0.0, drop=(), extra=(), noise=0.003,
           tail=1.0, seed=7):
    """The console as a synthetic WAV: each note a tone at the game's pitch from its scheduled time plus a
    fixed start and latency, its own jitter (s) and a linear drift; it lasts until 20 ms before the next
    press (at most 0.3 s). `drop`: indexes left silent. `extra`: (s, pitch) attacks with no note."""
    rng = np.random.default_rng(seed)
    end = start + latency + notes[-1].t + tail
    x = rng.normal(0.0, noise, int(end * SR))
    jit = np.zeros(len(notes)) if jitter is None else np.asarray(jitter)
    on = [start + latency + n.t + jit[i] + drift_ms_per_s * n.t / 1000.0 for i, n in enumerate(notes)]

    def tone(t0, length, m):
        a0, n = int(t0 * SR), int(length * SR)
        tt = np.arange(n) / SR
        ramp = np.minimum(1.0, np.minimum(tt, tt[::-1]) / 0.003)
        x[a0: a0 + n] += 0.3 * ramp * np.sin(2 * np.pi * lt.expected_hz(m) * tt)

    for i, n in enumerate(notes):
        if i in drop:
            continue
        nxt = on[i + 1] if i + 1 < len(notes) else on[i] + 0.3
        tone(on[i], min(0.3, nxt - on[i] - 0.02), n.pitch)
    for t, m in extra:
        tone(start + latency + t, 0.08, m)
    return x, on


def expected_ioi(notes, on, drop=()):
    keep = [i for i in range(len(notes)) if i not in drop]
    return np.array([((on[i + 1] - on[i]) - (notes[i + 1].t - notes[i].t)) * 1000.0
                     for i in range(len(notes) - 1) if i in keep and i + 1 in keep])


def summary(e):
    a = np.abs(e)
    return float(np.percentile(a, 95)), float(np.max(a)), float(np.std(e, ddof=1))


def metronome():
    return at.parse_timeline(METRONOME.read_text())


# ---- the timeline file


def test_parse_the_exported_metronome():
    # The committed golden equals `ocb-dev export` (C.54), with the export's header line on top.
    text = "# ocb-dev export: score=metronome-120.txt profile=bundled tempo=100\n" + METRONOME.read_text()
    notes = at.parse_timeline(text)
    assert len(notes) == 360
    assert notes[0] == at.Note(0, 74, "L/None/None", 0.016667)
    assert [n.pitch for n in notes[:8]] == [74, 77, 81, 83, 86, 83, 81, 77]
    assert notes[120].t == pytest.approx(30.016667, abs=1e-6)  # the sixteenths start at 30 s
    assert notes[121].t - notes[120].t == pytest.approx(0.125, abs=0.017)


@pytest.mark.parametrize("text", ["", "t_us,state\n0,00\n", "# start_lead_us: 1\nt_us,state\n0,00\n",
                                  "# start_lead_us: 1\nhello\n"])
def test_parse_rejects_bad_files(text):
    with pytest.raises(at.TimelineError):
        at.parse_timeline(text)


# ---- the analysis


def test_exact_playback_has_no_error():
    notes = metronome()[:120]  # the eighths, 30 s
    x, _ = render(notes)
    a = at.analyse(x, SR, notes)
    assert a.matched == 120 and not a.missed and not a.extra
    p95, mx, sd = summary(a.ioi_err_ms)
    assert mx < 0.5 and sd < 0.3
    assert abs(a.drift_total_ms) < 0.5
    assert all(line.endswith("PASS") for line in at.verdict_lines(a))


def test_jitter_is_measured():
    notes = metronome()
    rng = np.random.default_rng(3)
    jit = rng.normal(0.0, 0.008, len(notes))  # sigma 8 ms per onset
    x, on = render(notes, latency=0.083, jitter=jit, start=2.37)
    a = at.analyse(x, SR, notes)
    assert a.matched == len(notes)
    exp = expected_ioi(notes, on)
    got = summary(a.ioi_err_ms)
    want = summary(exp)
    assert a.ioi_err_ms.size == exp.size
    assert got[0] == pytest.approx(want[0], abs=1.0)  # p95
    assert got[1] == pytest.approx(want[1], abs=1.0)  # max
    assert got[2] == pytest.approx(want[2], abs=0.5)  # sigma
    assert np.max(np.abs(a.ioi_err_ms - exp)) < 1.5


def test_drift_is_measured():
    notes = metronome()
    x, _ = render(notes, drift_ms_per_s=0.5)  # 30 ms per minute, ~30 ms over the piece
    a = at.analyse(x, SR, notes)
    assert a.drift_ms_per_min == pytest.approx(30.0, abs=1.0)
    assert a.drift_total_ms == pytest.approx(0.5 * (notes[-1].t - notes[0].t), abs=1.0)
    assert any("drift" in line and line.endswith("FAIL") for line in at.verdict_lines(a))


def test_missed_and_extra_are_reported():
    notes = metronome()[:120]
    # Note 90 (A5) left silent and a D5 sounding in its place, 0.5 s from the nearest scheduled D5.
    x, on = render(notes, drop=(37, 90), extra=[(notes[90].t, 74)])
    a = at.analyse(x, SR, notes)
    assert [r.note.index for r in a.missed] == [37, 90]
    assert [m for _, m in a.extra] == [74]
    assert a.extra[0][0] == pytest.approx(1.0 + 0.06 + notes[90].t, abs=0.03)
    exp = expected_ioi(notes, on, drop=(37, 90))
    assert a.ioi_err_ms.size == exp.size == 119 - 4
    md = "\n".join(at.report_lines(a, {}))
    assert "| 37 | G#5 (80) |" not in md  # the pitch printed is the note's own
    assert f"| 37 | {at.note_name(notes[37].pitch)} ({notes[37].pitch}) | {notes[37].t:.3f} |" in md
    assert "## Extra onsets" in md and "| D5 (74) |" in md


def test_short_notes_70ms():
    # ~70 ms notes (4 frames + a bit), rotating over the five buttons: Ode to Joy never gets this short.
    pitches = [74, 77, 81, 83, 86] * 24
    times = [0.0167 + i * 0.070 for i in range(len(pitches))]
    notes = at.parse_timeline(synth_csv(times, pitches))
    rng = np.random.default_rng(11)
    jit = rng.normal(0.0, 0.004, len(notes))
    x, on = render(notes, jitter=jit)
    a = at.analyse(x, SR, notes)
    assert a.matched == len(notes) and not a.extra
    exp = expected_ioi(notes, on)
    assert np.max(np.abs(a.ioi_err_ms - exp)) < 2.0
    assert summary(a.ioi_err_ms)[2] == pytest.approx(summary(exp)[2], abs=0.7)


def test_noisy_recording_at_48k():
    notes = metronome()[100:200]
    notes = [at.Note(n.index, n.pitch, n.fingering, n.t - notes[0].t + 0.0167) for n in notes]
    global SR
    sr0, SR = SR, 48000
    try:
        x, _ = render(notes, noise=0.02, latency=0.1)
        a = at.analyse(x, SR, notes)
    finally:
        SR = sr0
    assert a.matched == len(notes)
    assert summary(a.ioi_err_ms)[1] < 1.5


# ---- reports and the command line


def test_cli_writes_reports(tmp_path, capsys):
    notes = metronome()[:40]
    x, _ = render(notes)
    wav = tmp_path / "rec.wav"
    lt.write_wav(wav, x, SR)
    tl = tmp_path / "tl.csv"
    tl.write_text(METRONOME.read_text())
    assert at.main([str(wav), str(tl)]) == 0
    md = (tmp_path / "rec-timing.md").read_text()
    assert "notes scheduled: 360, matched: 40, missed: 320" in md  # the recording stops after 40 notes
    rows = (tmp_path / "rec-timing.csv").read_text().splitlines()
    assert rows[0].startswith("index,pitch,note,fingering,sched_s,onset_wav_s")
    assert len(rows) == 361
    assert "report:" in capsys.readouterr().out


def test_cli_errors(tmp_path):
    wav = tmp_path / "rec.wav"
    lt.write_wav(wav, np.zeros(1600), SR)
    bad = tmp_path / "bad.csv"
    bad.write_text("nothing\n")
    assert at.main([]) == 2
    assert at.main([str(wav)]) == 2
    assert at.main([str(wav), str(tmp_path / "missing.csv")]) == 2
    assert at.main([str(wav), str(bad)]) == 2
    notwav = tmp_path / "x.wav"
    notwav.write_text("not a wav")
    assert at.main([str(notwav), str(METRONOME)]) == 2
    assert at.main(["--bogus"]) == 2
    assert at.main(["--record", str(tmp_path / "r.wav"), str(wav)]) == 2
    assert at.main(["--record", str(tmp_path / "r.wav"), "--timeline", str(tmp_path / "missing.csv")]) == 2


def test_outputs_stay_in_recordings(tmp_path):
    rec = REPO / "spikes/recordings"
    assert at.allowed_output(rec / "a.wav")
    assert at.allowed_output(rec / "sub/a.wav")
    assert at.allowed_output(tmp_path / "a.wav")  # outside the repo
    assert not at.allowed_output(REPO / "spikes/timing/a.wav")
    assert not at.allowed_output(REPO / "a.wav")
    # Refused before anything is opened or written.
    assert at.main(["--record", str(REPO / "spikes/timing/a.wav")]) == 2
    assert not (REPO / "spikes/timing/a.wav").exists()
    assert at.main([str(REPO / "app/README.md"), str(METRONOME)]) == 2


def test_record_then_analyse(tmp_path, monkeypatch, capsys):
    # The recorder is listen_trial's (make_recorder); here a fake writes a synthetic take.
    notes = metronome()[:24]
    x, _ = render(notes)

    class FakeRecorder:
        def __init__(self, backend, device, sr, path, *rest):
            self.args, self.path, self.total, self.overflows = (backend, device, sr), path, 0, 0

        def start(self):
            lt.write_wav(self.path, x, SR)
            self.total = x.size

        def stop(self):
            return ""

    made = []
    monkeypatch.setattr(lt, "make_recorder", lambda *a: made.append(a) or FakeRecorder(*a))
    monkeypatch.setattr("builtins.input", lambda *a: "")
    tl = tmp_path / "tl.csv"
    tl.write_text(METRONOME.read_text())
    out = tmp_path / "take.wav"
    assert at.main(["--record", str(out), "--timeline", str(tl), "--backend", "ffmpeg", "--device", "2",
                    "--sample-rate", str(SR)]) == 0
    assert made[0][:3] == ("ffmpeg", "2", SR)
    assert "matched: 24" in (tmp_path / "take-timing.md").read_text()
    assert "recorded" in capsys.readouterr().out
