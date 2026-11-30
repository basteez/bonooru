//! C.37 (Story 5.7 AC 4–7): the song model `ocb_app::song`, no egui. The
//! bundled examples, MIDI rows and the melody-row choice, row labels, the
//! banner reasons, text scores, the log lines. Pure; literals expected.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use ocb_app::song::{self, EXAMPLES, LoadError, SongKind, Unsupported};
use ocb_core::score::Note;
use ocb_core::score::midi::MidiError;
use ocb_services::profiles;

fn profile() -> ocb_core::profile::Profile {
    profiles::bundled_only().profile
}

// A tiny SMF writer (as in C.33).
fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

fn track(events: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (d, b) in events {
        data.extend(vlq(*d));
        data.extend(b);
    }
    data.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

fn smf(tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(100u16.to_be_bytes());
    for t in tracks {
        out.extend(t);
    }
    out
}

fn name(n: &str) -> Vec<u8> {
    let mut v = vec![0xFF, 0x03, n.len() as u8];
    v.extend(n.as_bytes());
    v
}

/// A track of quarter notes (100 ppq) on channel `ch` (0-based).
fn melody(title: &str, ch: u8, keys: &[u8]) -> Vec<u8> {
    let mut ev = vec![(0, name(title))];
    for k in keys {
        ev.push((0, vec![0x90 | ch, *k, 90]));
        ev.push((100, vec![0x80 | ch, *k, 0]));
    }
    track(&ev)
}

/// Chords (all keys together) of quarter notes on channel `ch`.
fn chords(title: &str, ch: u8, chords: &[&[u8]]) -> Vec<u8> {
    let mut ev = vec![(0, name(title))];
    for c in chords {
        for k in *c {
            ev.push((0, vec![0x90 | ch, *k, 90]));
        }
        for (i, k) in c.iter().enumerate() {
            ev.push((if i == 0 { 100 } else { 0 }, vec![0x80 | ch, *k, 0]));
        }
    }
    track(&ev)
}

/// AC 5: every bundled example parses, fits the range (100 %) and plays
/// every note.
#[test]
fn c37_examples_fit() {
    let p = profile();
    assert_eq!(
        EXAMPLES.map(|e| e.title),
        [
            "Ode to Joy",
            "Greensleeves",
            "Frère Jacques",
            "Twinkle Twinkle"
        ]
    );
    for e in &EXAMPLES {
        let parsed = ocb_core::score::text::parse(e.text);
        assert_eq!(parsed.errors, vec![], "{}", e.title);
        assert_eq!(
            ocb_core::pipeline::percent_in_range(&parsed.score.notes, 0, &p),
            100,
            "{}",
            e.title
        );
        let s = song::example(e, &p);
        assert_eq!(s.kind, SongKind::Example);
        assert_eq!(s.display_name(), e.title);
        assert!(s.compiled.report.too_short.is_empty(), "{}", e.title);
        assert_eq!(s.compiled.report.played, s.fit.notes.len(), "{}", e.title);
        assert!(s.rows.is_empty() && s.track.is_none());
        assert!(e.text.contains("Public domain."), "{}", e.title);
    }
}

/// AC 4, D3: rows, labels and the melody row.
#[test]
fn c37_midi_rows() {
    let p = profile();
    // Row 0: a bass line far below the range in chords (polyphonic);
    // row 1: the melody (Ode, in range after the shift); row 2: drums.
    let bass = chords("Bass", 1, &[&[36, 40, 43], &[36, 40, 43], &[41, 45, 48]]);
    let tune = melody("Melody", 0, &[64, 64, 65, 67, 67, 65, 64, 62]);
    let drums = melody("Drums", 9, &[36, 38]);
    let bytes = smf(&[bass, tune, drums]);
    let s = song::from_bytes("song.mid", &bytes, &p).unwrap();
    assert_eq!(s.kind, SongKind::Midi);
    assert_eq!(s.rows.len(), 2, "drums skipped");
    assert_eq!(s.track, Some(1), "the melody row");
    assert_eq!(
        s.rows[1].label(),
        "Melody \u{b7} ch 1 \u{b7} 8 notes \u{b7} 100 % in range"
    );
    assert_eq!(s.rows[0].name, "Bass");
    assert_eq!(s.rows[0].notes, 9);
    assert_eq!(s.track_label().unwrap(), s.rows[1].label());
    assert_eq!(s.display_name(), "Melody");
    // Choosing the other row recompiles it.
    let b = s.with_track(0, &p).unwrap();
    assert_eq!(b.track, Some(0));
    assert_eq!(b.rows, s.rows);
    assert_eq!(b.fit.notes.len(), 3, "mono: one note per chord");
    assert!(s.with_track(5, &p).is_none());
    // Equal in-range counts: the least polyphony wins, then file order.
    let a = melody("A", 0, &[72, 74]);
    let poly = chords("Poly", 1, &[&[72, 76], &[74, 77]]);
    let s = song::from_bytes("x.mid", &smf(&[poly, a]), &p).unwrap();
    assert_eq!(s.rows[s.track.unwrap()].name, "A");
    let a1 = melody("First", 0, &[72, 74]);
    let a2 = melody("Second", 1, &[72, 74]);
    let s = song::from_bytes("x.mid", &smf(&[a1, a2]), &p).unwrap();
    assert_eq!(s.track, Some(0));
    // A row with 0 % in range still loads: one note so low that no shift
    // within ±24 reaches B4 (71): 30 + 24 = 54.
    let low = melody("Low", 0, &[30, 31]);
    let s = song::from_bytes("low.mid", &smf(&[low]), &p).unwrap();
    assert_eq!(s.rows[0].percent, 0);
    assert!(s.rows[0].label().ends_with("0 % in range"));
}

/// The polyphony measure.
#[test]
fn c37_polyphony() {
    let n = |s, d| Note {
        pitch: 60,
        start_us: s,
        duration_us: d,
    };
    assert_eq!(song::polyphony(&[]), 0);
    assert_eq!(
        song::polyphony(&[n(0, 10), n(10, 10)]),
        0,
        "touching is not overlapping"
    );
    assert_eq!(song::polyphony(&[n(0, 20), n(10, 10), n(40, 5)]), 2);
    assert_eq!(song::polyphony(&[n(0, 100), n(10, 5), n(50, 5)]), 3);
}

/// AC 6: reasons and the banner text.
#[test]
fn c37_errors() {
    let p = profile();
    let banner = |f: &str, b: &[u8]| song::banner_text(f, &song::from_bytes(f, b, &p).unwrap_err());
    assert_eq!(
        banner("a.txt", b"hello world"),
        "Couldn\u{2019}t open a.txt: not a MIDI file or score."
    );
    assert_eq!(
        banner("a.bin", &[0xFF, 0xFE, 0x00]),
        "Couldn\u{2019}t open a.bin: not a MIDI file or score."
    );
    assert_eq!(
        banner("bad.mid", b"MThd\x00\x00"),
        "Couldn\u{2019}t open bad.mid: the file is damaged."
    );
    assert_eq!(
        banner("drums.mid", &smf(&[melody("D", 9, &[36])])),
        "Couldn\u{2019}t open drums.mid: the MIDI file has no notes."
    );
    assert_eq!(
        banner("s.musicxml", b"<score-partwise/>"),
        "Couldn\u{2019}t open s.musicxml: MusicXML isn't supported \u{2013} export it to MIDI."
    );
    assert_eq!(
        banner("t.ABC", b"X:1"),
        "Couldn\u{2019}t open t.ABC: ABC isn't supported \u{2013} export it to MIDI."
    );
    for (e, reason, kind) in [
        (
            LoadError::Missing,
            "the file was moved or deleted",
            "missing",
        ),
        (LoadError::TooLarge, "the file is too large", "too_large"),
        (LoadError::Unreadable, "the file can't be read", "read"),
        (LoadError::NotSong, "not a MIDI file or score", "not_song"),
        (
            LoadError::Midi(MidiError::TooLong),
            "the song is longer than 35 minutes",
            "too_long",
        ),
        (
            LoadError::Unsupported(Unsupported::MusicXml),
            "MusicXML isn't supported \u{2013} export it to MIDI",
            "musicxml",
        ),
        (
            LoadError::Unsupported(Unsupported::Abc),
            "ABC isn't supported \u{2013} export it to MIDI",
            "abc",
        ),
    ] {
        assert_eq!((e.reason().as_str(), e.kind()), (reason, kind));
    }
}

/// D7: text scores; the log lines; the clock.
#[test]
fn c37_text_and_lines() {
    let p = profile();
    let s = song::from_bytes("mine.txt", b"# title: Mine\nC5/4 D5/4 E5/4", &p).unwrap();
    assert_eq!(
        (s.kind, s.display_name(), s.rows.len(), s.track),
        (SongKind::Text, "Mine", 0, None)
    );
    // Notepad's UTF-8 BOM is not part of the first line (review 2026-11-28).
    let s = song::from_bytes("bom.txt", "\u{feff}# title: Bom\nC5/4".as_bytes(), &p).unwrap();
    assert_eq!((s.display_name(), s.fit.notes.len()), ("Bom", 1));
    // A text score with an error loads its last valid parse.
    let s = song::from_bytes("err.txt", b"C5/4 D5/4 Q5/4 E5/4", &p).unwrap();
    assert_eq!(s.fit.notes.len(), 2);
    assert_eq!(s.display_name(), "err.txt");
    assert_eq!(
        s.opened_line(),
        "opened file=\"err.txt\" kind=text rows=0 track=- notes=2 played=2 too_short=0 errors=1"
    );
    assert_eq!(s.track_line(), "track file=\"err.txt\" track=-");
    assert_eq!(
        song::error_line("a\"b\nc.mid", &LoadError::Missing),
        "error file=\"a\\\"b c.mid\" reason=missing"
    );
    assert_eq!(song::clock(0), "0:00");
    assert_eq!(song::clock(59_999_999), "0:59");
    assert_eq!(song::clock(61_000_000), "1:01");
    assert_eq!(song::clock(3_600_000_000), "60:00");
    // The duration is the timeline's last event.
    let s = song::example(&EXAMPLES[0], &p);
    assert_eq!(
        s.duration_us(),
        u64::from(s.compiled.timeline.events.last().unwrap().t_us)
    );
}

// --- C.40 (Story 5.10): settings, tempo scaling, texts, edits. ---

use ocb_app::song::{Settings, SongEdit, TEMPO_MAX, TEMPO_MIN};

/// D3: the scaling of notes and the tempo map; 100 % is the identity.
#[test]
fn c40_scale_score() {
    let score = ocb_core::score::Score {
        title: None,
        tempo_bpm: 120,
        tempos: vec![
            ocb_core::score::TempoMark { at_us: 0, bpm: 120 },
            ocb_core::score::TempoMark {
                at_us: 1_000_000,
                bpm: 90,
            },
        ],
        transpose: 0,
        notes: vec![
            Note {
                pitch: 72,
                start_us: 0,
                duration_us: 500_000,
            },
            Note {
                pitch: 74,
                start_us: 1_000_001,
                duration_us: 333_333,
            },
        ],
    };
    assert_eq!(song::scale_score(&score, 100), score);
    let fast = song::scale_score(&score, 150);
    assert_eq!(fast.notes[0].duration_us, 333_333);
    assert_eq!(fast.notes[1].start_us, 666_667);
    assert_eq!(fast.notes[1].duration_us, 222_222);
    assert_eq!(fast.tempos[1].at_us, 666_667);
    assert_eq!(
        (fast.tempos[0].bpm, fast.tempos[1].bpm, fast.tempo_bpm),
        (180, 135, 180)
    );
    let slow = song::scale_score(&score, 50);
    assert_eq!(slow.notes[1].start_us, 2_000_002);
    assert_eq!(slow.tempos[1].bpm, 45);
    assert_eq!(slow.notes[0].pitch, 72, "pitches untouched");
}

/// AC 2: the BPM field ↔ % and the clamps.
#[test]
fn c40_bpm_math() {
    assert_eq!(song::bpm_for(120, 100), 120);
    assert_eq!(song::bpm_for(120, 105), 126);
    assert_eq!(song::bpm_for(100, 55), 55);
    assert_eq!(song::bpm_for(1, 50), 1, "at least 1");
    assert_eq!(song::pct_for(120, 126), 105);
    assert_eq!(song::pct_for(120, 600), TEMPO_MAX);
    assert_eq!(song::pct_for(120, 1), TEMPO_MIN);
    assert_eq!(song::pct_for(0, 90), 100);
    assert_eq!(song::pct_for(100, 87), 87);
}

/// UX-DR16/17/18 texts.
#[test]
fn c40_texts() {
    assert_eq!(song::transpose_text(-5), "\u{2212}5 st");
    assert_eq!(song::transpose_text(0), "0 st");
    assert_eq!(song::transpose_text(3), "+3 st");
    assert_eq!(song::transpose_text(-24), "\u{2212}24 st");
    assert!(!ocb_app::ui::symbols::has_glyph("\u{2212}12"));
    assert_eq!(
        song::warning_text(1),
        "1 official-song sequence: could end free play"
    );
    assert_eq!(
        song::warning_text(2),
        "2 official-song sequences: could end free play"
    );
    assert_eq!(song::too_short_text(1), "1 note too short");
    assert_eq!(song::too_short_text(3), "3 notes too short");
    let p = profile();
    let s = song::example(&EXAMPLES[0], &p);
    let pieces = song::fit_summary(&s.fit, &s.compiled.report);
    let n = s.fit.notes.len();
    assert_eq!(
        song::plain(&pieces),
        format!("{n} in range \u{b7} 0 folded \u{b7} 0 dropped")
    );
    assert!(pieces[0].1 && !pieces[1].1 && pieces[2].1 && pieces[4].1);
    // Re-pressed notes appear only when there are some (distinct).
    let mut report = s.compiled.report.clone();
    report.repressed = vec![3, 3, 7];
    assert!(
        song::plain(&song::fit_summary(&s.fit, &report))
            .ends_with(" \u{b7} 2 long notes re-pressed")
    );
    report.repressed = vec![3];
    assert!(
        song::plain(&song::fit_summary(&s.fit, &report))
            .ends_with(" \u{b7} 1 long note re-pressed")
    );
}

/// AC 4: edits invert and apply with clamps; their log lines.
#[test]
fn c40_edits() {
    let e = SongEdit::Transpose {
        from: None,
        to: Some(-3),
    };
    assert_eq!(
        e.inverse(),
        SongEdit::Transpose {
            from: Some(-3),
            to: None
        }
    );
    assert_eq!(e.inverse().inverse(), e);
    let s = e.apply(Settings::default());
    assert_eq!(s.transpose, Some(-3));
    assert_eq!(s.tempo_pct, 100);
    let t = SongEdit::Tempo { from: 100, to: 200 }.apply(s);
    assert_eq!(t.tempo_pct, TEMPO_MAX);
    assert_eq!(
        SongEdit::Transpose {
            from: Some(0),
            to: Some(99)
        }
        .apply(s)
        .transpose,
        Some(24)
    );
    assert_eq!(e.line(), "edit transpose from=auto to=-3");
    assert_eq!(
        SongEdit::Transpose {
            from: Some(2),
            to: Some(0)
        }
        .line(),
        "edit transpose from=+2 to=0"
    );
    assert_eq!(
        SongEdit::Tempo { from: 100, to: 105 }.line(),
        "edit tempo from=100 to=105"
    );
}

/// D1: `with_settings` equals a fresh build with the manual shift and the
/// scaled tempo; Auto restores the automatic shift; the settings line.
#[test]
fn c40_with_settings() {
    let p = profile();
    let s = song::example(&EXAMPLES[1], &p);
    assert_eq!(s.settings, Settings::default());
    let auto = s.fit.auto_shift;
    let m = s.with_settings(
        Settings {
            transpose: Some(auto - 2),
            tempo_pct: 120,
        },
        &p,
    );
    assert_eq!(m.fit.shift, auto - 2);
    assert!(m.fit.manual);
    assert_eq!(m.fit.auto_shift, auto);
    assert_eq!(m.settings.tempo_pct, 120);
    assert_eq!(m.base, s.base, "the unscaled score is kept");
    let first = s.score.notes.iter().find(|n| n.duration_us > 0).unwrap();
    let scaled = m.score.notes.iter().find(|n| n.duration_us > 0).unwrap();
    assert_eq!(scaled.duration_us, (first.duration_us * 100 + 60) / 120);
    assert!(m.duration_us() < s.duration_us());
    assert_eq!(m.bpm(), song::bpm_for(s.base.tempo_bpm, 120));
    let back = m.with_settings(Settings::default(), &p);
    assert_eq!(back.fit, s.fit);
    assert_eq!(back.compiled, s.compiled);
    assert_eq!(back.title, s.title);
    assert!(m.settings_line().starts_with(&format!(
        "settings transpose={} shift={} tempo=120 in_range=",
        if auto - 2 > 0 {
            format!("+{}", auto - 2)
        } else {
            (auto - 2).to_string()
        },
        auto - 2
    )));
}

/// AC 5: a track change keeps the settings.
#[test]
fn c40_track_keeps_settings() {
    let p = profile();
    let bytes = smf(&[
        melody("A", 0, &[72, 74, 76, 77]),
        melody("B", 1, &[79, 81, 83, 84]),
    ]);
    let s = song::from_bytes("two.mid", &bytes, &p).unwrap();
    let set = Settings {
        transpose: Some(-1),
        tempo_pct: 80,
    };
    let m = s.with_settings(set, &p);
    let other = usize::from(m.track == Some(0));
    let t = m.with_track(other, &p).unwrap();
    assert_eq!(t.settings, set);
    assert_eq!(t.fit.shift, -1);
    assert_eq!(t.track, Some(other));
}

/// Review 2026-11-29: notes that touch still touch after the scaling (the
/// end is scaled, not the duration).
#[test]
fn c40_scale_keeps_touching_notes() {
    let notes: Vec<Note> = (0..40_u64)
        .map(|i| Note {
            pitch: 72,
            start_us: i * 1_000_001 + 1,
            duration_us: 1_000_001,
        })
        .collect();
    let score = ocb_core::score::Score {
        title: None,
        tempo_bpm: 120,
        tempos: vec![ocb_core::score::TempoMark { at_us: 0, bpm: 120 }],
        transpose: 0,
        notes,
    };
    for pct in [50, 55, 95, 105, 135, 150] {
        let s = song::scale_score(&score, pct);
        for w in s.notes.windows(2) {
            assert_eq!(w[0].start_us + w[0].duration_us, w[1].start_us, "pct {pct}");
        }
    }
}

/// Review 2026-11-29: a time at the old tempo as the same musical point at
/// the new one.
#[test]
fn c40_rescale_us() {
    assert_eq!(song::rescale_us(3_000_000, 100, 50), 6_000_000);
    assert_eq!(song::rescale_us(3_000_000, 100, 150), 2_000_000);
    assert_eq!(song::rescale_us(1_000_000, 150, 100), 1_500_000);
    assert_eq!(song::rescale_us(1, 100, 150), 1);
    assert_eq!(song::rescale_us(7, 100, 100), 7);
}

/// Review 2026-11-29: the edit that is logged and recorded is the one that
/// happened: `from` the current settings, `to` clamped; none for no change.
#[test]
fn c40_normalize() {
    let cur = Settings {
        transpose: Some(3),
        tempo_pct: 120,
    };
    let (e, next) = SongEdit::Tempo { from: 7, to: 200 }.normalize(cur).unwrap();
    assert_eq!(e, SongEdit::Tempo { from: 120, to: 150 });
    assert_eq!(next.tempo_pct, 150);
    assert_eq!(next.transpose, Some(3));
    let (e, next) = SongEdit::Transpose {
        from: None,
        to: Some(-99),
    }
    .normalize(cur)
    .unwrap();
    assert_eq!(
        e,
        SongEdit::Transpose {
            from: Some(3),
            to: Some(-24)
        }
    );
    assert_eq!(next.transpose, Some(-24));
    assert!(
        SongEdit::Tempo { from: 1, to: 120 }
            .normalize(cur)
            .is_none()
    );
    assert!(
        SongEdit::Transpose {
            from: None,
            to: Some(3)
        }
        .normalize(cur)
        .is_none()
    );
}

/// Review 2026-11-29: the beyond-the-limit text and its count in the
/// `song settings` line.
#[test]
fn c40_beyond() {
    assert_eq!(song::beyond_text(1), "1 note past the time limit");
    assert_eq!(song::beyond_text(4), "4 notes past the time limit");
    let s = song::example(&EXAMPLES[0], &profile());
    assert_eq!(s.beyond_count(), 0);
    assert!(s.settings_line().ends_with(" too_short=0 beyond=0"));
    // 19 one-minute rests and two notes: past 2^31 µs at 50 %.
    let text = format!("tempo 60\n{}B5:1000 D6:1000\n", "r:60000 ".repeat(19));
    let long = song::from_bytes("long.txt", text.as_bytes(), &profile()).unwrap();
    assert_eq!(long.beyond_count(), 0);
    let slow = long.with_settings(
        Settings {
            transpose: None,
            tempo_pct: 50,
        },
        &profile(),
    );
    let n = slow.beyond_count();
    assert!(n > 0);
    assert!(slow.settings_line().ends_with(&format!(" beyond={n}")));
}

/// Review 2026-11-29: the BPM field's commit rules (D6).
#[test]
fn c40_bpm_commit() {
    use ocb_app::ui::song_panel::{BpmDraft, bpm_commit};
    let d = |t: &str| BpmDraft::from_text(t);
    // Focus and leave: the draft is the BPM shown, even where the
    // round trip is not exact (base 90 at 55 % shows 50 → 56 %).
    assert_eq!(song::bpm_for(90, 55), 50);
    assert_eq!(song::pct_for(90, 50), 56);
    assert_eq!(bpm_commit(true, true, false, d("50"), 90, 55), None);
    assert_eq!(bpm_commit(true, true, false, d("32"), 30, 105), None);
    // A typed value commits once: not on the second lost-focus frame.
    let want = Some(SongEdit::Tempo { from: 100, to: 90 });
    assert_eq!(bpm_commit(true, true, false, d("108"), 120, 100), want);
    assert_eq!(bpm_commit(true, false, false, d("108"), 120, 100), None);
    assert_eq!(bpm_commit(false, true, false, d("108"), 120, 100), None);
    // Esc is STOP, not a commit.
    assert_eq!(bpm_commit(true, true, true, d("108"), 120, 100), None);
    // Empty and 0 are invalid: they revert.
    assert_eq!(bpm_commit(true, true, false, d(""), 120, 100), None);
    assert_eq!(bpm_commit(true, true, false, d("0"), 120, 100), None);
    // Four digits are kept (a base of 700 at 150 % shows 1050).
    assert_eq!(d("1050").value, Some(1050));
    assert_eq!(d("12345").value, Some(1234));
    assert_eq!(
        bpm_commit(true, true, false, d("1050"), 700, 100),
        Some(SongEdit::Tempo { from: 100, to: 150 })
    );
    assert_eq!(bpm_commit(true, true, false, d("1050"), 700, 150), None);
}

/// The presses of `c` as `(fit index, pitch)`, in order.
fn presses(c: &ocb_core::pipeline::Compiled) -> Vec<(usize, u8)> {
    c.timeline
        .events
        .iter()
        .filter_map(|e| e.note.map(|n| (n.index, n.pitch)))
        .collect()
}

/// C.47 (Story 6.2 AC 2, D3): Play from cursor compiles the fit's notes from
/// the cursor on. Cursor 0 is the song's own timeline; for every example
/// and cursors at an onset, mid-note, between notes and on the last onset,
/// the slice presses exactly the full timeline's presses of the notes that
/// start at or after the cursor, with no too-short note, time 0 at the
/// cursor (the first press `lead` after 0, as the full song's first press),
/// increasing times, `NEUTRAL|END` last; after the last onset nothing is
/// left (`None`, and `play_start_us` falls back to 0).
#[test]
fn c47_from_cursor() {
    use ocb_core::protocol::NEUTRAL;
    use ocb_core::protocol::consts::STATE_FLAG_END;
    let p = profile();
    for e in &EXAMPLES {
        let s = song::example(e, &p);
        // Cursor 0: the song's own timeline.
        let zero = song::from_cursor(&s, 0, &p).unwrap();
        assert_eq!(
            zero.timeline.wire(),
            s.compiled.timeline.wire(),
            "{}",
            e.title
        );
        assert_eq!(song::play_start_us(&s, 0), 0);
        let notes: Vec<_> = s.fit.notes.iter().filter(|n| n.pitch.is_some()).collect();
        assert!(notes.len() > 8, "{}", e.title);
        let start_of = |i: usize| s.fit.notes.iter().find(|n| n.index == i).unwrap().start_us;
        let k = notes.len() / 2;
        let mid = notes[k];
        let last = notes.last().unwrap().start_us;
        let cursors = [
            mid.start_us,
            mid.start_us + mid.duration_us / 2,
            mid.start_us + 1,
            notes[2].start_us,
            last,
        ];
        let full = presses(&s.compiled);
        let first_full = s
            .compiled
            .timeline
            .events
            .iter()
            .find(|e| e.note.is_some())
            .unwrap()
            .t_us;
        for c in cursors {
            let sliced = song::from_cursor(&s, c, &p).unwrap();
            let want: Vec<(usize, u8)> = full
                .iter()
                .copied()
                .filter(|(i, _)| start_of(*i) >= c)
                .collect();
            assert!(!want.is_empty());
            assert_eq!(presses(&sliced), want, "{} from {c}", e.title);
            assert!(sliced.report.too_short.is_empty(), "{} from {c}", e.title);
            assert_eq!(sliced.timeline.lead_us, s.compiled.timeline.lead_us);
            let ev = &sliced.timeline.events;
            assert!(ev.windows(2).all(|w| w[0].t_us < w[1].t_us));
            let end = ev.last().unwrap().state;
            assert_eq!(
                end,
                ocb_core::protocol::State {
                    flags: STATE_FLAG_END,
                    ..NEUTRAL
                }
            );
            // Time 0 is the cursor: the first press sits at the first
            // played note's offset from the cursor, plus the same lead as
            // the full song's first press (its note starts at 0 there).
            let first = ev.iter().find(|e| e.note.is_some()).unwrap();
            let offset = start_of(first.note.unwrap().index) - c;
            let first_note_full = start_of(full[0].0);
            let expect = u64::from(first_full) - first_note_full + offset;
            assert!(
                u64::from(first.t_us).abs_diff(expect) <= 20_000,
                "{} from {c}: first press at {} µs, want ~{expect}",
                e.title,
                first.t_us
            );
            assert_eq!(song::play_start_us(&s, c), c);
        }
        // After the last onset: nothing to play.
        assert!(song::from_cursor(&s, last + 1, &p).is_none());
        assert_eq!(song::play_start_us(&s, last + 1), 0);
        assert_eq!(song::play_start_us(&s, u64::MAX), 0);
    }
}

/// C.47 (review 2026-11-30, AC 2): a cursor at or before the first note
/// (here after a leading rest) plays the song's own timeline: start 0.
#[test]
fn c47_cursor_before_the_first_note() {
    let p = profile();
    let s = song::from_bytes("rest.txt", b"tempo 120\nr:2000 C5/4 D5/4 E5/4", &p).unwrap();
    let first = s
        .fit
        .notes
        .iter()
        .find(|n| n.pitch.is_some())
        .unwrap()
        .start_us;
    assert!(first >= 1_000_000, "{first}");
    for c in [0, 1, first / 2, first] {
        assert_eq!(song::play_start_us(&s, c), 0, "cursor {c}");
    }
    assert_eq!(song::play_start_us(&s, first + 1), first + 1);
}

/// C.47 (Story 6.2 D5): a text score's parser errors are counted (Play is
/// blocked by them); a clean score, MIDI and the examples have none, and a
/// settings recompile keeps the count.
#[test]
fn c47_score_errors() {
    let p = profile();
    let s = song::from_bytes("err.txt", b"C5/4 D5/4 Q5/4 E5/4 Z5/4", &p).unwrap();
    assert_eq!(s.score_errors, 2);
    let t = s.with_settings(
        song::Settings {
            tempo_pct: 90,
            ..s.settings
        },
        &p,
    );
    assert_eq!(t.score_errors, 2);
    let s = song::from_bytes("ok.txt", b"C5/4 D5/4 E5/4", &p).unwrap();
    assert_eq!(s.score_errors, 0);
    for e in &EXAMPLES {
        assert_eq!(song::example(e, &p).score_errors, 0, "{}", e.title);
    }
}
