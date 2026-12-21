"""Tests for analyse_timing.py with synthetic audio only: no microphone, no port, no console.

SPDX-License-Identifier: MIT (the project licence, see LICENSE at the repo root).
Run: uv run --with pytest --with numpy pytest spikes/timing/test_analyse_timing.py
"""

from __future__ import annotations

import importlib.util
import math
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
           tail=1.0, seed=7, sr=SR, release=0.02, max_len=0.3, ring=0.0, ring_db=-10.0):
    """The console as a synthetic WAV: each note a tone at the game's pitch from its scheduled time plus a
    fixed start and latency, its own jitter (s) and a linear drift; it lasts until `release` before the
    next press (at most `max_len`). `release=0` with `max_len=inf` is legato (review #3 M1); `ring` adds
    that long a tail at `ring_db` after each tone, under the next note (the game's ring). `drop`: indexes
    left silent. `extra`: (s, pitch) attacks with no note."""
    rng = np.random.default_rng(seed)
    end = start + latency + notes[-1].t + tail
    x = rng.normal(0.0, noise, int(end * sr))
    jit = np.zeros(len(notes)) if jitter is None else np.asarray(jitter)
    on = [start + latency + n.t + jit[i] + drift_ms_per_s * n.t / 1000.0 for i, n in enumerate(notes)]

    def tone(t0, length, m, tail=0.0):
        a0, n, nt = int(t0 * sr), int(length * sr), int(tail * sr)
        tt = np.arange(n + nt) / sr
        amp = np.ones(n + nt)
        amp[n:] = 10 ** (ring_db / 20.0)
        ramp = np.minimum(1.0, np.minimum(tt, tt[::-1]) / 0.003)
        seg = 0.3 * amp * ramp * np.sin(2 * np.pi * lt.expected_hz(m) * tt)
        x[a0: a0 + seg.size] += seg[: max(0, x.size - a0)]

    for i, n in enumerate(notes):
        if i in drop:
            continue
        nxt = on[i + 1] if i + 1 < len(notes) else on[i] + 0.3
        tone(on[i], min(max_len, nxt - on[i] - release), n.pitch, ring)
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
                                  "# start_lead_us: 1\nhello\n",
                                  "# start_lead_us: 1\nt_us,state\n# note 0 pitch 74 A/None/None\n0,00\n"
                                  "# note 1 pitch 74 A/None/None\n"])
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
    # The missed table lists each note with its own pitch and scheduled time, and nothing else.
    missed = md.split("## Missed notes")[1].split("##")[0]
    assert [line for line in missed.splitlines() if line.startswith("| ") and line[2].isdigit()] == [
        f"| {i} | {at.note_name(notes[i].pitch)} ({notes[i].pitch}) | {notes[i].t:.3f} |" for i in (37, 90)]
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


@pytest.mark.parametrize("gap", [0.125, 0.250])
@pytest.mark.parametrize("pattern", [[74], [76, 76, 72, 72]])
def test_repeated_same_pitch(gap, pattern):
    # The same pitch pressed again after a 20 ms release: each onset is its own attack, not the previous
    # note's (timing-5min has 94 such repeats). Review #1 F1.
    pitches = (pattern * 40)[:40]
    notes = at.parse_timeline(synth_csv([0.5 + i * gap for i in range(40)], pitches))
    jit = np.random.default_rng(1).normal(0.0, 0.008, len(notes))
    x, on = render(notes, jitter=jit)
    a = at.analyse(x, SR, notes)
    assert a.matched == len(notes) and not a.extra
    exp = expected_ioi(notes, on)
    assert np.max(np.abs(a.ioi_err_ms - exp)) < 2.0
    assert summary(a.ioi_err_ms)[0] == pytest.approx(summary(exp)[0], abs=1.0)


def test_dropped_repeat_is_missed():
    # A silent press right after a press of the same pitch is missed, not matched on the previous ring.
    notes = at.parse_timeline(synth_csv([0.5 + i * 0.25 for i in range(40)], [74] * 40))
    drop = tuple(range(1, 40, 4))
    x, on = render(notes, drop=drop)
    a = at.analyse(x, SR, notes)
    assert [r.note.index for r in a.missed] == list(drop)
    assert np.max(np.abs(a.ioi_err_ms - expected_ioi(notes, on, drop=drop))) < 2.0


def test_noisy_recording_at_48k():
    notes = metronome()[100:200]
    notes = [at.Note(n.index, n.pitch, n.fingering, n.t - notes[0].t + 0.0167) for n in notes]
    x, _ = render(notes, noise=0.02, latency=0.1, sr=48000)
    a = at.analyse(x, 48000, notes)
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
    assert "notes scheduled: 360, matched: 40 (11.1%), missed: 320" in md  # the recording stops after 40 notes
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


@pytest.mark.parametrize("err,overflows", [("stream error", 0), ("", 3)])
def test_invalid_take_is_not_analysed(tmp_path, monkeypatch, capsys, err, overflows):
    # Review #1 F4: a recorder error or a lost-sample overflow makes the take invalid: exit 2, no report.
    notes = metronome()[:24]
    x, _ = render(notes)

    class BadRecorder:
        def __init__(self, backend, device, sr, path, *rest):
            self.path, self.total, self.overflows = path, 0, overflows

        def start(self):
            lt.write_wav(self.path, x, SR)
            self.total = x.size

        def stop(self):
            return err

    monkeypatch.setattr(lt, "make_recorder", lambda *a: BadRecorder(*a))
    monkeypatch.setattr("builtins.input", lambda *a: "")
    tl = tmp_path / "tl.csv"
    tl.write_text(METRONOME.read_text())
    out = tmp_path / "take.wav"
    assert at.main(["--record", str(out), "--timeline", str(tl), "--sample-rate", str(SR)]) == 2
    assert not (tmp_path / "take-timing.md").exists()
    assert "not valid" in capsys.readouterr().err


def test_too_few_pairs_give_no_verdict():
    # Review #1 F8: below MIN_PAIRS matched pairs there are no statistics and no PASS/FAIL.
    notes = metronome()[:120]
    x, _ = render(notes, drop=tuple(range(at.MIN_PAIRS, 120)))
    a = at.analyse(x, SR, notes)
    assert a.ioi_err_ms.size == at.MIN_PAIRS - 1
    assert a.stats() == {}
    assert at.verdict_lines(a) == [f"NFR-04: not judged (fewer than {at.MIN_PAIRS} matched note pairs)"]


# ---- review #2


def render_legato_repeats(n, gap, dip_db, jitter, start=1.0, latency=0.06, noise=0.003, seed=5):
    """One pitch pressed `n` times `gap` apart with no silence between presses: the 20 ms release before
    each press only lowers the level by `dip_db` (reverb or the game's ring keep it sounding)."""
    rng = np.random.default_rng(seed)
    notes = at.parse_timeline(synth_csv([0.5 + i * gap for i in range(n)], [74] * n))
    on = np.array([start + latency + nt.t + jitter[i] for i, nt in enumerate(notes)])
    end = on[-1] + 1.0
    tt = np.arange(int(end * SR)) / SR
    amp = np.zeros(tt.size)
    low = 10 ** (-dip_db / 20.0)
    for i, t0 in enumerate(on):
        t1 = on[i + 1] - 0.02 if i + 1 < n else t0 + 0.3
        amp[(tt >= t0) & (tt < t1)] = 1.0
        if i + 1 < n:
            amp[(tt >= t1) & (tt < on[i + 1])] = low
    amp = np.convolve(amp, np.ones(48) / 48, mode="same")  # 3 ms ramps
    x = 0.3 * amp * np.sin(2 * np.pi * lt.expected_hz(74) * tt) + rng.normal(0.0, noise, tt.size)
    return notes, x, list(on)


@pytest.mark.parametrize("dip_db", [3.0, 4.5])
def test_shallow_release_dip_keeps_each_onset(dip_db):
    # Review #2 R2-1: when the release between two presses of one pitch dips less than 6 dB, the -6 dB
    # crossing must not walk back into the previous note's attack (a whole IOI of error).
    jit = np.random.default_rng(2).normal(0.0, 0.004, 40)
    notes, x, on = render_legato_repeats(40, 0.25, dip_db, jit)
    a = at.analyse(x, SR, notes)
    assert a.matched == len(notes)
    assert np.max(np.abs(a.ioi_err_ms - expected_ioi(notes, on))) < 3.0


@pytest.mark.parametrize("seed", [1, 2, 3, 7])
def test_partial_take_with_silent_tail_has_no_verdict(seed):
    # Review #2 R2-2 and R2-3: only the first 40 notes of the metronome sound, then the console falls
    # silent (issue #85: the game cuts a hold after ~6.5 s). Noise must not match notes in the silence,
    # the periodic piece must align at its first note, and with most notes missed there is no verdict
    # and no drift.
    notes = metronome()
    x, _ = render(notes, drop=tuple(range(40, len(notes))), seed=seed, start=4.0)
    a = at.analyse(x, SR, notes)
    assert [r.note.index for r in a.notes if r.onset is not None] == list(range(40))
    assert not a.verdict_allowed
    assert math.isnan(a.drift_ms_per_min) and math.isnan(a.drift_total_ms)
    lines = at.verdict_lines(a)
    assert len(lines) == 1 and "not judged" in lines[0] and "coverage" in lines[0]
    md = "\n".join(at.report_lines(a, {}))
    assert "PASS" not in md and "FAIL" not in md and "ms per minute" not in md


def test_periodic_partial_take_is_flagged_ambiguous():
    # Review #2 R2-3: shifts a whole 8-note cycle apart match the same notes; the report says so.
    notes = metronome()
    x, _ = render(notes, drop=tuple(range(100, len(notes))), start=6.0)
    a = at.analyse(x, SR, notes)
    assert a.ambiguous
    assert a.first == 0 and a.matched == 100
    assert "ambiguous" in "\n".join(at.report_lines(a, {}))


def test_full_take_alignment_is_not_ambiguous():
    notes = metronome()
    x, _ = render(notes, start=3.0)
    a = at.analyse(x, SR, notes)
    assert not a.ambiguous and a.verdict_allowed
    assert a.shift == pytest.approx(3.06, abs=0.015)  # plus the envelope's onset lag


def test_reference_1min_close_pitches_match():
    # Review #2 R2-4: semitone neighbours from B4 to D#5 (71 to 75) must be told apart.
    notes = at.parse_timeline((REPO / "app/core/tests/fixtures/scores/reference-1min.timeline.csv").read_text())
    jit = np.random.default_rng(4).normal(0.0, 0.004, len(notes))
    x, on = render(notes, jitter=jit)
    a = at.analyse(x, SR, notes)
    assert [r.note.index for r in a.missed] == []
    assert np.max(np.abs(a.ioi_err_ms - expected_ioi(notes, on))) < 3.0


def test_console_output_lists_missed_notes(tmp_path, capsys):
    # Review #2 R2-5: the missed-note table reaches the terminal, not only the .md file.
    notes = metronome()[:120]
    x, _ = render(notes, drop=(37, 90))
    wav = tmp_path / "rec.wav"
    lt.write_wav(wav, x, SR)
    tl = tmp_path / "tl.csv"
    tl.write_text(synth_csv([n.t for n in notes], [n.pitch for n in notes]))
    assert at.main([str(wav), str(tl)]) == 0
    out = capsys.readouterr().out
    assert "| 37 | " in out and "| 90 | " in out


def test_drift_not_printed_below_min_pairs():
    # Review #2 R2-6: below MIN_PAIRS there is no drift line either.
    notes = metronome()[:120]
    x, _ = render(notes, drop=tuple(range(at.MIN_PAIRS, 120)))
    a = at.analyse(x, SR, notes)
    md = "\n".join(at.report_lines(a, {}))
    assert "ms per minute" not in md


def test_record_checks_the_timeline_before_recording(tmp_path, monkeypatch):
    # Review #2 R2-9: a timeline that does not parse is refused before a take is recorded.
    bad = tmp_path / "bad.csv"
    bad.write_text("# start_lead_us: 1\nt_us,state\n0,00\n")
    made = []
    monkeypatch.setattr(lt, "make_recorder", lambda *a: made.append(a))
    assert at.main(["--record", str(tmp_path / "r.wav"), "--timeline", str(bad)]) == 2
    assert made == []


def test_console_caps_a_long_missed_table(tmp_path, capsys):
    # Review #2 R2-5: a partial take lists the first CONSOLE_ROWS missed notes and says how many more.
    notes = metronome()
    x, _ = render(notes, drop=tuple(range(40, len(notes))))
    wav = tmp_path / "rec.wav"
    lt.write_wav(wav, x, SR)
    assert at.main([str(wav), str(METRONOME)]) == 0
    out = capsys.readouterr().out
    assert "| 40 | D5 (74) | 10.017 |" in out
    assert f"... {320 - at.CONSOLE_ROWS} more missed notes in " in out
    assert "insufficient coverage" in out


# ---- review #3

REFERENCE = REPO / "app/core/tests/fixtures/scores/reference-1min.timeline.csv"


def reference():
    return at.parse_timeline(REFERENCE.read_text())


@pytest.mark.parametrize("style", [dict(release=0.0, max_len=math.inf),
                                   dict(release=0.0, max_len=math.inf, ring=0.15, ring_db=-10.0)])
def test_legato_semitone_steps_match(style):
    # Review #3 M1: with no gap between notes (the console releases one frame before the next press and
    # the game's ring fills it), a semitone step must not walk its onset back into the previous note.
    notes = reference()
    jit = np.random.default_rng(4).normal(0.0, 0.004, len(notes))
    x, on = render(notes, jitter=jit, **style)
    a = at.analyse(x, SR, notes)
    assert [r.note.index for r in a.missed] == []
    # While both pitches sound, the 20 ms window places a semitone onset within ~6 ms (one IOI shares
    # two such onsets): measured 11.4 ms at most here, against 3 ms with a release gap.
    err = np.abs(a.ioi_err_ms - expected_ioi(notes, on))
    assert np.max(err) < 0.75 * FRAME_MS
    assert np.percentile(err, 50) < 3.0


def test_44k1_sample_rate_aligns():
    # Review #3 M2: at 44.1 kHz the 1 ms hop is 44 samples (0.998 ms); time must map to the real grid.
    notes = reference()
    jit = np.random.default_rng(4).normal(0.0, 0.004, len(notes))
    x, on = render(notes, jitter=jit, sr=44100)
    a = at.analyse(x, 44100, notes)
    assert a.matched == len(notes) and a.verdict_allowed
    assert np.max(np.abs(a.ioi_err_ms - expected_ioi(notes, on))) < 3.0


def test_recording_started_late_has_no_verdict():
    # Review #3 M3: the recorder started 2.5 s after the playback (notes 0-10 lost). The take must not
    # align one cycle off and PASS: it is flagged as a late start and gets no verdict.
    notes = metronome()
    x, _ = render(notes, start=0.5)
    x = x[int(3.1 * SR):]
    a = at.analyse(x, SR, notes)
    assert a.late_start
    assert not a.verdict_allowed
    assert a.first == 11 and a.matched == len(notes) - 11
    lines = at.verdict_lines(a)
    assert len(lines) == 1 and "not judged" in lines[0] and "started after" in lines[0]
    md = "\n".join(at.report_lines(a, {}))
    assert "PASS" not in md and "FAIL" not in md


def test_outputs_guard_ignores_case(tmp_path):
    # Review #3 M4: APFS is case-insensitive; a case variant of the repo path is the repo.
    upper = pathlib.Path(str(REPO).upper())
    assert not at.allowed_output(upper / "docs/x.wav")
    assert not at.allowed_output(pathlib.Path(str(REPO).swapcase()) / "spikes/timing/x.wav")
    assert at.allowed_output(pathlib.Path(str(REPO).swapcase()) / "spikes/recordings/x.wav")
    assert at.allowed_output(tmp_path / "a.wav")


def test_drift_needs_min_pairs_at_full_coverage():
    # Review #3 L2: every note matched (coverage 100 %) but only MIN_PAIRS - 1 pairs: no drift, no verdict.
    notes = metronome()[: at.MIN_PAIRS]
    x, _ = render(notes)
    a = at.analyse(x, SR, notes)
    assert a.matched == len(notes) and a.ioi_err_ms.size == at.MIN_PAIRS - 1
    assert math.isnan(a.drift_ms_per_min)
    assert "ms per minute" not in "\n".join(at.report_lines(a, {}))


def test_drift_is_over_the_piece():
    # Review #3 L1: with the tail missing, the drift is extrapolated over the whole piece (NFR-04), not
    # only over the matched span.
    notes = metronome()
    drop = tuple(range(320, len(notes)))
    x, _ = render(notes, drift_ms_per_s=0.5, drop=drop)
    a = at.analyse(x, SR, notes)
    assert a.coverage >= at.MIN_COVERAGE
    assert a.drift_total_ms == pytest.approx(0.5 * (notes[-1].t - notes[0].t), abs=1.5)


@pytest.mark.parametrize("text", ["# start_lead_us: 1\nt_us,state\n# note 0 pitch 74 A/None/None\n1\u00b2,00\n"])
def test_parse_rejects_unicode_digits(text):
    # Review #3 L9: '1²'.isdigit() is True but int() refuses it: a TimelineError (exit 2), not a traceback.
    with pytest.raises(at.TimelineError):
        at.parse_timeline(text)


def test_parse_accepts_a_bom():
    # Review #3 L10: a timeline saved with a UTF-8 BOM parses.
    notes = at.parse_timeline("\ufeff" + METRONOME.read_text())
    assert len(notes) == 360


def test_coverage_line_does_not_round_up():
    # Review #3 L11: 79.7 % must not read "80%, under 80%".
    notes = metronome()[:300]
    x, _ = render(notes, drop=tuple(range(239, 300)))
    a = at.analyse(x, SR, notes)
    assert a.matched == 239
    line = at.verdict_lines(a)[0]
    assert "79.7%" in line and "under 80%" in line
