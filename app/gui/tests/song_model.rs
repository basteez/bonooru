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
        "opened file=\"err.txt\" kind=text rows=0 track=- notes=2 played=2 too_short=0"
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
