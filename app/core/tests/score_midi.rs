//! C.33 (Story 5.3): MIDI import `ocb_core::score::midi`. Tracks per
//! (track, channel), the tempo map (global in formats 0/1, per track in
//! format 2, SMPTE), the note rules, typed errors, limits, the CAP-1 golden
//! test against the Story 5.2 text score, and a fuzz case. The MIDI files
//! are built here byte by byte (a tiny SMF writer), so every input is
//! visible. Pure: no clock, no thread. Expected values are literals.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ocb_core::score::midi::{self, MidiError, MidiImport};
use ocb_core::score::{TempoMark, text};
use proptest::prelude::*;

// ---- A tiny Standard MIDI File writer (test only) ----

fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

/// A track chunk from (delta ticks, event bytes); end of track appended.
fn track(events: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (delta, bytes) in events {
        data.extend(vlq(*delta));
        data.extend(bytes);
    }
    data.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

fn smf(format: u16, division: u16, tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(format.to_be_bytes());
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(division.to_be_bytes());
    for t in tracks {
        out.extend(t);
    }
    out
}

fn tempo(us: u32) -> Vec<u8> {
    vec![
        0xFF,
        0x51,
        0x03,
        (us >> 16) as u8,
        (us >> 8) as u8,
        us as u8,
    ]
}

fn name(n: &str) -> Vec<u8> {
    let mut v = vec![0xFF, 0x03, n.len() as u8];
    v.extend(n.as_bytes());
    v
}

fn on(ch: u8, key: u8, vel: u8) -> Vec<u8> {
    vec![0x90 | ch, key, vel]
}

fn off(ch: u8, key: u8) -> Vec<u8> {
    vec![0x80 | ch, key, 64]
}

type Row = (String, u8, Vec<(u8, u64, u64)>);

fn rows(m: &MidiImport) -> Vec<Row> {
    m.tracks
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                t.channel,
                t.notes
                    .iter()
                    .map(|n| (n.pitch, n.start_us, n.duration_us))
                    .collect(),
            )
        })
        .collect()
}

// ---- The Ode to Joy excerpt (Story 5.2) as a .mid ----

const ODE_TEXT: &str = "# title: Ode to Joy (excerpt)
tempo 120          # quarter notes per minute
transpose 0
E4/4 E4/4 F4/4 G4/4 | G4/4 F4/4 E4/4 D4/4 |
C4/4 C4/4 D4/4 E4/4 | E4/4. D4/8 D4/2 |
r/4                # rest
";

/// Format 1, 480 ticks per quarter: a tempo track and a melody track that
/// uses running status and Note On velocity 0 as the note off.
fn ode_bytes() -> Vec<u8> {
    let melody: [(u8, u32); 15] = [
        (64, 480),
        (64, 480),
        (65, 480),
        (67, 480),
        (67, 480),
        (65, 480),
        (64, 480),
        (62, 480),
        (60, 480),
        (60, 480),
        (62, 480),
        (64, 480),
        (64, 720),
        (62, 240),
        (62, 960),
    ];
    let mut events = vec![(0, name("Melody"))];
    let mut first = true;
    for (key, len) in melody {
        // Running status after the first Note On: data bytes only.
        let start = if first {
            on(0, key, 100)
        } else {
            vec![key, 100]
        };
        first = false;
        events.push((0, start));
        events.push((len, vec![key, 0]));
    }
    smf(
        1,
        480,
        &[
            track(&[(0, name("Tempo")), (0, tempo(500_000))]),
            track(&events),
        ],
    )
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/midi/ode.mid")
}

/// AC 5 (CAP-1): the text score and the .mid give the same notes; the
/// committed fixture is exactly the bytes built above. Set
/// `OCB_WRITE_FIXTURES=1` once to (re)write it.
#[test]
fn c33_golden_ode() {
    let bytes = ode_bytes();
    if std::env::var_os("OCB_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(fixture_path().parent().unwrap()).unwrap();
        std::fs::write(fixture_path(), &bytes).unwrap();
    }
    let committed = std::fs::read(fixture_path()).unwrap();
    assert_eq!(
        committed, bytes,
        "ode.mid differs from the bytes built in the test"
    );
    let m = midi::import(&committed).unwrap();
    assert_eq!(m.tracks.len(), 1);
    assert_eq!(
        (m.tracks[0].name.as_str(), m.tracks[0].channel),
        ("Melody", 1)
    );
    let parsed = text::parse(ODE_TEXT);
    assert_eq!(parsed.errors, vec![]);
    assert_eq!(m.tracks[0].notes, parsed.score.notes);
    assert_eq!(m.tempos, vec![TempoMark { at_us: 0, bpm: 120 }]);
}

/// AC 6: a track as a Score.
#[test]
fn c33_score() {
    let m = midi::import(&ode_bytes()).unwrap();
    let s = m.score(0).unwrap();
    assert_eq!(s.title.as_deref(), Some("Melody"));
    assert_eq!((s.tempo_bpm, s.transpose), (120, 0));
    assert_eq!(s.tempos, vec![TempoMark { at_us: 0, bpm: 120 }]);
    assert_eq!(s.notes, text::parse(ODE_TEXT).score.notes);
    assert!(m.score(1).is_none());
    // 100 bpm at 600 000 µs per quarter; 140 bpm rounds 428 572 µs (139.9997 bpm, so truncating would give 139).
    let f = smf(
        0,
        100,
        &[track(&[
            (0, tempo(600_000)),
            (0, on(0, 60, 90)),
            (100, off(0, 60)),
        ])],
    );
    assert_eq!(midi::import(&f).unwrap().score(0).unwrap().tempo_bpm, 100);
    let f = smf(
        0,
        100,
        &[track(&[
            (0, tempo(428_572)),
            (0, on(0, 60, 90)),
            (100, off(0, 60)),
        ])],
    );
    assert_eq!(midi::import(&f).unwrap().score(0).unwrap().tempo_bpm, 140);
}

/// AC 1: one row per (track, channel) with notes, names, 1-based numbers.
#[test]
fn c33_tracks() {
    let conductor = track(&[(0, name("Conductor")), (0, tempo(500_000))]);
    let lead = track(&[(0, name("  Lead  ")), (0, on(0, 72, 90)), (100, off(0, 72))]);
    let unnamed = track(&[
        (0, on(1, 60, 90)),
        (0, on(2, 48, 90)),
        (100, off(1, 60)),
        (0, off(2, 48)),
    ]);
    let m = midi::import(&smf(1, 100, &[conductor, lead, unnamed])).unwrap();
    assert_eq!(
        rows(&m),
        vec![
            ("Lead".to_owned(), 1, vec![(72, 0, 500_000)]),
            ("Track 3".to_owned(), 2, vec![(60, 0, 500_000)]),
            ("Track 3".to_owned(), 3, vec![(48, 0, 500_000)]),
        ]
    );
    // Format 0: one track, channels 1 and 16 → two rows.
    let f = smf(
        0,
        100,
        &[track(&[
            (0, on(0, 60, 90)),
            (0, on(15, 62, 90)),
            (50, off(0, 60)),
            (50, off(15, 62)),
        ])],
    );
    let m = midi::import(&f).unwrap();
    assert_eq!(
        rows(&m),
        vec![
            ("Track 1".to_owned(), 1, vec![(60, 0, 250_000)]),
            ("Track 1".to_owned(), 16, vec![(62, 0, 500_000)]),
        ]
    );
}

/// AC 2: the tempo map.
#[test]
fn c33_tempo() {
    // Format 1: a conductor with two tempos; the melody plays across them.
    let conductor = track(&[(0, tempo(500_000)), (192, tempo(1_000_000))]);
    let mel = track(&[
        (0, on(0, 60, 90)),
        (96, off(0, 60)),
        (0, on(0, 62, 90)),
        (96, off(0, 62)),
        (0, on(0, 64, 90)),
        (96, off(0, 64)),
        (0, on(0, 65, 90)),
        (96, off(0, 65)),
    ]);
    let m = midi::import(&smf(1, 96, &[conductor, mel])).unwrap();
    assert_eq!(
        rows(&m)[0].2,
        vec![
            (60, 0, 500_000),
            (62, 500_000, 500_000),
            (64, 1_000_000, 1_000_000),
            (65, 2_000_000, 1_000_000)
        ]
    );
    assert_eq!(
        m.tempos,
        vec![
            TempoMark { at_us: 0, bpm: 120 },
            TempoMark {
                at_us: 1_000_000,
                bpm: 60
            }
        ]
    );
    // Default 120 bpm with no tempo event.
    let f = smf(0, 100, &[track(&[(0, on(0, 60, 90)), (100, off(0, 60))])]);
    assert_eq!(
        rows(&midi::import(&f).unwrap())[0].2,
        vec![(60, 0, 500_000)]
    );
    // Format 0, a tempo change in the middle of the track.
    let f = smf(
        0,
        100,
        &[track(&[
            (0, on(0, 60, 90)),
            (100, off(0, 60)),
            (0, tempo(250_000)),
            (0, on(0, 62, 90)),
            (100, off(0, 62)),
        ])],
    );
    assert_eq!(
        rows(&midi::import(&f).unwrap())[0].2,
        vec![(60, 0, 500_000), (62, 500_000, 250_000)]
    );
    // No drift: 1 000 notes of 7 ticks at 333 333 µs per quarter, 480 ppq.
    let mut ev = vec![(0, tempo(333_333))];
    for _ in 0..1000 {
        ev.push((0, on(0, 60, 90)));
        ev.push((7, off(0, 60)));
    }
    let m = midi::import(&smf(0, 480, &[track(&ev)])).unwrap();
    for (i, n) in m.tracks[0].notes.iter().enumerate() {
        let i = i as u64;
        assert_eq!(n.start_us, i * 7 * 333_333 / 480, "note {i}");
        assert_eq!(
            n.start_us + n.duration_us,
            (i + 1) * 7 * 333_333 / 480,
            "note {i}"
        );
    }
    // Format 2: every track keeps its own tempo.
    let a = track(&[(0, tempo(1_000_000)), (0, on(0, 60, 90)), (100, off(0, 60))]);
    let b = track(&[(0, on(0, 62, 90)), (100, off(0, 62))]);
    let m = midi::import(&smf(2, 100, &[a, b])).unwrap();
    assert_eq!(
        rows(&m).iter().map(|r| r.2[0].2).collect::<Vec<_>>(),
        [1_000_000, 500_000]
    );
    // `tempos` is the first track's map; each row's score uses its own.
    assert_eq!(m.tempos, vec![TempoMark { at_us: 0, bpm: 60 }]);
    assert_eq!(
        (m.score(0).unwrap().tempo_bpm, m.score(1).unwrap().tempo_bpm),
        (60, 120)
    );
    // Tempo events count toward the 100 000-event cap.
    let mut ev = Vec::new();
    for _ in 0..100_001 {
        ev.push((1, tempo(500_000)));
    }
    ev.push((0, on(0, 60, 90)));
    ev.push((1, off(0, 60)));
    assert_eq!(
        midi::import(&smf(0, 100, &[track(&ev)])).unwrap_err(),
        MidiError::Damaged
    );
    // SMPTE 29.97 (code −29) × 100 subframes: 2 997 ticks last 999 999 µs
    // (2 997 × 1 001 000 000 / 3 000 000), not 29 fps.
    let division = (u16::from((-29i8) as u8) << 8) | 100;
    let f = smf(
        0,
        division,
        &[track(&[(0, on(0, 60, 90)), (2_997, off(0, 60))])],
    );
    assert_eq!(
        rows(&midi::import(&f).unwrap())[0].2,
        vec![(60, 0, 999_999)]
    );
    // SMPTE: 25 fps × 40 subframes = 1 000 ticks per second; tempo ignored.
    let division = (u16::from((-25i8) as u8) << 8) | 40;
    let f = smf(
        0,
        division,
        &[track(&[
            (0, tempo(1_000_000)),
            (0, on(0, 60, 90)),
            (250, off(0, 60)),
        ])],
    );
    assert_eq!(
        rows(&midi::import(&f).unwrap())[0].2,
        vec![(60, 0, 250_000)]
    );
}

/// AC 3: the note rules (100 ticks per quarter at 120 bpm: 5 000 µs per tick).
#[test]
fn c33_note_rules() {
    let t = track(&[
        (0, on(0, 60, 90)), // 0
        (0, on(0, 67, 90)), // a chord: sorted by pitch below
        (0, on(0, 64, 90)),
        (96, on(0, 60, 90)), // 96: re-trigger ends the first C4
        (0, off(0, 67)),
        (0, on(0, 64, 0)),    // velocity 0 = note off
        (96, off(0, 60)),     // 192
        (8, off(0, 62)),      // 200: no open D4, ignored
        (100, on(0, 66, 90)), // 300: never closed
        (0, on(9, 36, 90)),   // percussion: skipped
        (0, on(0, 65, 90)),   // 300: zero length
        (0, off(0, 65)),
        (100, off(9, 36)), // 400: the track's last event
    ]);
    let m = midi::import(&smf(0, 100, &[t])).unwrap();
    assert_eq!(
        rows(&m),
        vec![(
            "Track 1".to_owned(),
            1,
            vec![
                (60, 0, 480_000),
                (64, 0, 480_000),
                (67, 0, 480_000),
                (60, 480_000, 480_000),
                (66, 1_500_000, 500_000),
            ]
        )]
    );
}

/// Review 2026-11-28: a repeated note written On(new) before Off(old) at
/// the same tick keeps both notes; a blank first name does not hide a
/// real one.
#[test]
fn c33_retrigger_order_and_names() {
    let t = track(&[
        (0, name("   ")),
        (0, name("Flute")),
        (0, on(0, 60, 90)),
        (96, on(0, 60, 90)),
        (0, off(0, 60)),
        (96, off(0, 60)),
    ]);
    let m = midi::import(&smf(0, 96, &[t])).unwrap();
    assert_eq!(
        rows(&m),
        vec![(
            "Flute".to_owned(),
            1,
            vec![(60, 0, 500_000), (60, 500_000, 500_000)]
        )]
    );
}

/// AC 4: typed errors with the epic's wording.
#[test]
fn c33_errors() {
    assert_eq!(MidiError::NotMidi.to_string(), "not a MIDI file or score");
    assert_eq!(MidiError::Damaged.to_string(), "the file is damaged");
    assert_eq!(MidiError::NoNotes.to_string(), "the MIDI file has no notes");
    assert_eq!(midi::import(b"").unwrap_err(), MidiError::NotMidi);
    assert_eq!(midi::import(b"RIFF....").unwrap_err(), MidiError::NotMidi);
    assert_eq!(
        midi::import(ODE_TEXT.as_bytes()).unwrap_err(),
        MidiError::NotMidi
    );
    let ode = ode_bytes();
    assert_eq!(midi::import(&ode[..20]).unwrap_err(), MidiError::Damaged);
    let mut bad = ode.clone();
    bad[14..18].copy_from_slice(b"XXXX");
    assert_eq!(midi::import(&bad).unwrap_err(), MidiError::Damaged);
    assert_eq!(
        midi::import(&smf(1, 100, &[track(&[(0, tempo(500_000))])])).unwrap_err(),
        MidiError::NoNotes
    );
    let drums = track(&[(0, on(9, 36, 90)), (100, off(9, 36))]);
    assert_eq!(
        midi::import(&smf(0, 100, &[drums])).unwrap_err(),
        MidiError::NoNotes
    );
    assert_eq!(
        midi::import(&smf(1, 100, &[])).unwrap_err(),
        MidiError::NoNotes
    );
    // Review 2026-11-28: cut inside the melody track (midly alone would
    // keep the start of it), a bad status byte inside a track, an SMPTE
    // code the standard does not define (midly 0.5.3 would panic in a
    // debug build), zero subframes.
    // (Cutting only the End of Track's final zero-length byte is harmless
    // and midly still reads the event, so the last cut drops the event.)
    for cut in [100, 140, ode.len() - 4] {
        assert_eq!(
            midi::import(&ode[..cut]).unwrap_err(),
            MidiError::Damaged,
            "cut at {cut}"
        );
    }
    let bad_status = smf(
        0,
        100,
        &[track(&[
            (0, on(0, 60, 90)),
            (10, vec![0xF4]),
            (10, off(0, 60)),
        ])],
    );
    assert_eq!(midi::import(&bad_status).unwrap_err(), MidiError::Damaged);
    for division in [0x8028u16, 0xFF28, 0xE700] {
        let f = smf(
            0,
            division,
            &[track(&[(0, on(0, 60, 90)), (10, off(0, 60))])],
        );
        assert_eq!(
            midi::import(&f).unwrap_err(),
            MidiError::Damaged,
            "{division:#06x}"
        );
    }
    assert_eq!(
        MidiError::TooLong.to_string(),
        "the song is longer than 35 minutes"
    );
    // A note ending after 2^31 − 1 µs: 480 000 ticks at 100 ppq, 120 bpm.
    let late = smf(
        0,
        100,
        &[track(&[(480_000, on(0, 60, 90)), (10, off(0, 60))])],
    );
    assert_eq!(midi::import(&late).unwrap_err(), MidiError::TooLong);
}

/// AC 8: limits.
#[test]
fn c33_limits() {
    let notes = |n: usize| {
        let mut ev = Vec::with_capacity(2 * n);
        for _ in 0..n {
            ev.push((0, on(0, 60, 90)));
            ev.push((1, vec![60, 0]));
        }
        smf(0, 100, &[track(&ev)])
    };
    assert_eq!(
        midi::import(&notes(100_000)).unwrap().tracks[0].notes.len(),
        100_000
    );
    assert_eq!(
        midi::import(&notes(100_001)).unwrap_err(),
        MidiError::Damaged
    );
    let mut huge = ode_bytes();
    huge.resize(16 * 1024 * 1024 + 1, 0);
    assert_eq!(midi::import(&huge).unwrap_err(), MidiError::Damaged);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// AC 4: random byte edits of a valid file never panic.
    #[test]
    fn c33_fuzz_edits(edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12)) {
        let mut b = ode_bytes();
        for (i, v) in edits {
            let at = i.index(b.len());
            b[at] = v;
        }
        let _ = midi::import(&b);
    }

    /// AC 4: arbitrary bytes after a MIDI header never panic.
    #[test]
    fn c33_fuzz_arbitrary(tail in prop::collection::vec(any::<u8>(), 0..400)) {
        let mut b = b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec();
        b.extend(tail);
        let _ = midi::import(&b);
    }
}
