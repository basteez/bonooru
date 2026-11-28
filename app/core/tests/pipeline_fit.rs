//! C.34 (Story 5.4): mono reduction and range fit, `ocb_core::pipeline`.
//! Skyline and overlaps, the auto transpose search and its tie-breaks
//! (owner decision 2026-11-28: natural notes before shift size), manual
//! override, octave folds and drops, the report, "% in range", and
//! invariants on random input. Pure: no clock, no thread. Expected values
//! are literals.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ocb_core::pipeline::{self, FitInput, FitStatus};
use ocb_core::profile::{self, Profile};
use ocb_core::score::{Note, text};
use proptest::prelude::*;

fn bundled_text() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../profiles/oot-switch2-1.1.1.toml");
    std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")
}

fn oot() -> Profile {
    profile::parse(&bundled_text()).unwrap()
}

/// A narrow test profile: range 71–80 (10 semitones, less than an octave),
/// keeping only the fingerings inside it.
fn narrow() -> Profile {
    let b = bundled_text().replacen("high = 89", "high = 80", 1);
    // The songs table (Story 5.6) has pitches above 80: cut it, and add one
    // test song inside the narrow range after the kept fingerings.
    let b = b[..b.find("\n# Official songs").unwrap()].to_owned();
    let mut parts = b.split("[[fingerings]]");
    let mut out = parts.next().unwrap().to_owned();
    for block in parts {
        let pitch: u8 = block
            .lines()
            .find_map(|l| l.trim().strip_prefix("pitch = "))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        if pitch <= 80 {
            out.push_str("[[fingerings]]");
            out.push_str(block);
        }
    }
    out.push_str("\n[[songs]]\ntitle = \"Test\"\npitches = [71, 72]\n");
    let p = profile::parse(&out).unwrap();
    assert_eq!((p.range.low, p.range.high), (71, 80));
    p
}

fn n(pitch: u8, start_us: u64, duration_us: u64) -> Note {
    Note {
        pitch,
        start_us,
        duration_us,
    }
}

fn auto() -> FitInput {
    FitInput {
        score_transpose: 0,
        manual: None,
    }
}

/// AC 2: skyline and overlaps.
#[test]
fn c34_mono() {
    // A chord keeps its highest note.
    assert_eq!(
        pipeline::mono(&[n(60, 0, 1000), n(67, 0, 1000), n(64, 0, 1000)]),
        [n(67, 0, 1000)]
    );
    // An overlap cuts the earlier note.
    assert_eq!(
        pipeline::mono(&[n(60, 0, 1000), n(62, 500, 1000)]),
        [n(60, 0, 500), n(62, 500, 1000)]
    );
    // A note inside a longer one: the long one is cut, never resumed.
    assert_eq!(
        pipeline::mono(&[n(60, 0, 3000), n(64, 1000, 1000)]),
        [n(60, 0, 1000), n(64, 1000, 1000)]
    );
    // Equal start, equal pitch: the first in input order stays.
    assert_eq!(
        pipeline::mono(&[n(60, 0, 500), n(60, 0, 1000)]),
        [n(60, 0, 500)]
    );
    // Unsorted input comes out sorted; a mono line is unchanged.
    assert_eq!(
        pipeline::mono(&[n(62, 1000, 500), n(60, 0, 500)]),
        [n(60, 0, 500), n(62, 1000, 500)]
    );
    let line = [n(60, 0, 400), n(62, 500, 400), n(64, 1000, 400)];
    assert_eq!(pipeline::mono(&line), line);
    // A chord whose highest note is overlapped by the next start.
    assert_eq!(
        pipeline::mono(&[n(60, 0, 2000), n(72, 0, 2000), n(65, 1000, 500)]),
        [n(72, 0, 1000), n(65, 1000, 500)]
    );
    assert!(pipeline::mono(&[]).is_empty());
    // A zero-length input note is dropped, before the chord and overlap
    // passes (review 2026-11-28): it neither wins a chord nor cuts a note.
    assert_eq!(pipeline::mono(&[n(60, 0, 0), n(62, 10, 5)]), [n(62, 10, 5)]);
    assert_eq!(
        pipeline::mono(&[n(60, 0, 500), n(72, 0, 0)]),
        [n(60, 0, 500)]
    );
    assert_eq!(
        pipeline::mono(&[n(60, 0, 1000), n(72, 500, 0)]),
        [n(60, 0, 1000)]
    );
    // No overflow at the end of time.
    assert_eq!(
        pipeline::mono(&[n(60, u64::MAX - 1, 10), n(62, u64::MAX, 1)]),
        [n(60, u64::MAX - 1, 1), n(62, u64::MAX, 1)]
    );
}

/// AC 3: the search and its tie-breaks.
#[test]
fn c34_auto_transpose() {
    let p = oot();
    // Already in range (B4–F6): shift 0.
    let inside = [n(72, 0, 100), n(76, 100, 100), n(79, 200, 100)];
    assert_eq!(pipeline::fit(&inside, &auto(), &p).auto_shift, 0);
    // The Ode excerpt (written C4–G4): every shift from +11 to +22 fits;
    // natural notes come first (owner decision), so +12, not +11.
    let ode = text::parse(
        "E4/4 E4/4 F4/4 G4/4 | G4/4 F4/4 E4/4 D4/4 |\nC4/4 C4/4 D4/4 E4/4 | E4/4. D4/8 D4/2 |",
    )
    .score
    .notes;
    let f = pipeline::fit(&ode, &auto(), &p);
    assert_eq!((f.auto_shift, f.shift, f.manual), (12, 12, false));
    assert_eq!(f.report.in_range, 15);
    // Too high (C6 D6 E6 G6, 84–91): −5 (G5 A5 B5 D6), −7 and −12 keep
    // all four natural; the smallest is −5.
    let high = [
        n(84, 0, 100),
        n(86, 100, 100),
        n(88, 200, 100),
        n(91, 300, 100),
    ];
    assert_eq!(pipeline::fit(&high, &auto(), &p).auto_shift, -5);
    // Fewest out of range first: 50 and 100 are 50 apart, no shift fits
    // both; the best keeps one in.
    let wide = [n(50, 0, 100), n(100, 100, 100)];
    let f = pipeline::fit(&wide, &auto(), &p);
    assert_eq!(f.report.folded + f.report.dropped, 1);
    // One stays in either way; −12 (38 D, 88 E) has two naturals, the
    // nearest shifts keeping 50 in (+21 …) have fewer.
    assert_eq!(f.auto_shift, -12);
    // Fewest out comes before natural notes (review 2026-11-28): 66 68 84
    // fit at +5 (71 73 89, one natural); +11 (77 79 95) has three naturals
    // but 95 is out of range.
    assert_eq!(
        pipeline::fit(
            &[n(66, 0, 100), n(68, 100, 100), n(84, 200, 100)],
            &auto(),
            &p
        )
        .auto_shift,
        5
    );
    // Smallest |shift| among equal naturals: a single E4 (64) fits from +7
    // (B4, 71) to +24 (the search bound); +8 is C5 (natural) and +7 is B4 (natural): +7.
    assert_eq!(pipeline::fit(&[n(64, 0, 100)], &auto(), &p).auto_shift, 7);
    // The positive shift on a full tie: one note at 80 (G#5) fits from −9
    // to +9; the naturals at |shift| 1 are 79 (G5, −1) and 81 (A5, +1):
    // +1 wins.
    assert_eq!(pipeline::fit(&[n(80, 0, 100)], &auto(), &p).auto_shift, 1);
    // A manual value replaces the shift; auto is still reported.
    let f = pipeline::fit(
        &ode,
        &FitInput {
            score_transpose: 0,
            manual: Some(24),
        },
        &p,
    );
    assert_eq!((f.auto_shift, f.shift, f.manual), (12, 24, true));
    // Manual values are clamped to ±24.
    let f = pipeline::fit(
        &ode,
        &FitInput {
            score_transpose: 0,
            manual: Some(100),
        },
        &p,
    );
    assert_eq!(f.shift, 24);
    // The score's own transpose is added before the search.
    let f = pipeline::fit(
        &ode,
        &FitInput {
            score_transpose: 12,
            manual: None,
        },
        &p,
    );
    assert_eq!(f.auto_shift, 0);
    assert_eq!(f.notes[0].pitch, Some(76));
}

/// AC 4, 6: octave folds, drops, the report.
#[test]
fn c34_fit_proposal() {
    let p = oot();
    // Manual shift 0 on a two-octave line: 60 below, 95 above.
    let line = [
        n(60, 0, 100),
        n(72, 100, 100),
        n(95, 200, 100),
        n(89, 300, 100),
    ];
    let f = pipeline::fit(
        &line,
        &FitInput {
            score_transpose: 0,
            manual: Some(0),
        },
        &p,
    );
    let s: Vec<_> = f
        .notes
        .iter()
        .map(|x| (x.index, x.written, x.shifted, x.pitch, x.status))
        .collect();
    assert_eq!(
        s,
        vec![
            (0, 60, 60, Some(72), FitStatus::Folded { target: 72 }),
            (1, 72, 72, Some(72), FitStatus::InRange),
            (2, 95, 95, Some(83), FitStatus::Folded { target: 83 }),
            (3, 89, 89, Some(89), FitStatus::InRange),
        ]
    );
    assert_eq!(
        (f.report.in_range, f.report.folded, f.report.dropped),
        (2, 2, 0)
    );
    assert_eq!(f.report.affected, vec![0, 2]);
    // Start and duration unchanged; the fold is whole octaves.
    for (a, b) in f.notes.iter().zip(line.iter()) {
        assert_eq!((a.start_us, a.duration_us), (b.start_us, b.duration_us));
        if let Some(pitch) = a.pitch {
            assert_eq!((i16::from(pitch) - a.shifted).rem_euclid(12), 0);
        }
    }
    // A range narrower than an octave: a pitch class outside it is dropped.
    // 71–80 holds B..G#; A (69, 81) has no octave inside.
    let q = narrow();
    let f = pipeline::fit(
        &[n(81, 0, 100), n(76, 100, 100), n(88, 200, 100)],
        &FitInput {
            score_transpose: 0,
            manual: Some(0),
        },
        &q,
    );
    assert_eq!(
        f.notes
            .iter()
            .map(|x| (x.pitch, x.status))
            .collect::<Vec<_>>(),
        vec![
            (None, FitStatus::Dropped),
            (Some(76), FitStatus::InRange),
            (Some(76), FitStatus::Folded { target: 76 }),
        ]
    );
    assert_eq!(
        (f.report.in_range, f.report.folded, f.report.dropped),
        (1, 1, 1)
    );
    assert_eq!(f.report.affected, vec![0, 2]);
}

/// AC 5: "% in range", consistent with `fit`.
#[test]
fn c34_percent() {
    let p = oot();
    assert_eq!(pipeline::percent_in_range(&[], 0, &p), 0);
    let ode = text::parse("C4/4 D4/4 E4/4 F4/4 G4/4").score.notes;
    assert_eq!(pipeline::percent_in_range(&ode, 0, &p), 100);
    // Three notes 50, 51, 100: the best shift keeps two in (67 %).
    let three = [n(50, 0, 100), n(51, 100, 100), n(100, 200, 100)];
    assert_eq!(pipeline::percent_in_range(&three, 0, &p), 67);
    let f = pipeline::fit(&pipeline::mono(&three), &auto(), &p);
    assert_eq!(f.report.in_range, 2);
    // Mono first: a chord counts as one note.
    let chord = [n(72, 0, 100), n(40, 0, 100), n(41, 0, 100)];
    assert_eq!(pipeline::percent_in_range(&chord, 0, &p), 100);
    // 1 of 8 out → 87.5 → 88 (rounded).
    let mut eight: Vec<Note> = (0..7).map(|i| n(72, i * 100, 100)).collect();
    eight.push(n(120, 700, 100));
    assert_eq!(pipeline::percent_in_range(&eight, 0, &p), 88);
    // 199 of 200 rounds to 100 but is shown as 99: 100 means every note.
    let mut many: Vec<Note> = (0..199).map(|i| n(72, i * 100, 100)).collect();
    many.push(n(120, 19_900, 100));
    assert_eq!(pipeline::percent_in_range(&many, 0, &p), 99);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// AC 7: invariants on random notes.
    #[test]
    fn c34_invariants(
        raw in prop::collection::vec((0u8..128, 0u64..5_000, 0u64..3_000), 0..60),
        manual in prop::option::of(-30i8..30),
        score_transpose in -12i8..12,
        narrow_profile in any::<bool>(),
    ) {
        let notes: Vec<Note> = raw.iter().map(|&(p, s, d)| n(p, s, d)).collect();
        let m = pipeline::mono(&notes);
        for w in m.windows(2) {
            prop_assert!(w[0].start_us < w[1].start_us);
            prop_assert!(w[0].start_us + w[0].duration_us <= w[1].start_us);
        }
        for x in &m {
            prop_assert!(x.duration_us > 0);
            // The skyline: the highest non-zero note starting there.
            let top = notes.iter().filter(|o| o.start_us == x.start_us && o.duration_us > 0).map(|o| o.pitch).max();
            prop_assert_eq!(Some(x.pitch), top);
        }
        let p = if narrow_profile { narrow() } else { oot() };
        let input = FitInput { score_transpose, manual };
        let f = pipeline::fit(&m, &input, &p);
        prop_assert_eq!(f.notes.len(), m.len());
        prop_assert_eq!(f.report.in_range + f.report.folded + f.report.dropped, m.len());
        for (i, (x, src)) in f.notes.iter().zip(&m).enumerate() {
            prop_assert_eq!(x.index, i);
            prop_assert_eq!((x.start_us, x.duration_us, x.written), (src.start_us, src.duration_us, src.pitch));
            match x.status {
                FitStatus::Dropped => prop_assert_eq!(x.pitch, None),
                FitStatus::Folded { target } => {
                    prop_assert_eq!(x.pitch, Some(target));
                    prop_assert_eq!((i16::from(target) - x.shifted).rem_euclid(12), 0);
                }
                FitStatus::InRange => prop_assert_eq!(x.pitch.map(i16::from), Some(x.shifted)),
            }
            if let Some(pitch) = x.pitch {
                prop_assert!((p.range.low..=p.range.high).contains(&pitch));
            }
        }
        // The automatic shift is optimal: no shift has fewer out of range.
        let base: Vec<i16> = m.iter().map(|x| i16::from(x.pitch) + i16::from(score_transpose)).collect();
        let out = |s: i16| base.iter().filter(|&&b| !(i16::from(p.range.low)..=i16::from(p.range.high)).contains(&(b + s))).count();
        let best = (-24..=24).map(out).min().unwrap_or(0);
        prop_assert_eq!(out(i16::from(f.auto_shift)), best);
        // "% in range" agrees with the automatic fit's count.
        let a = pipeline::fit(&m, &FitInput { score_transpose, manual: None }, &p);
        let pct = pipeline::percent_in_range(&m, score_transpose, &p);
        if m.is_empty() {
            prop_assert_eq!(pct, 0);
        } else if a.report.in_range == m.len() {
            prop_assert_eq!(pct, 100);
        } else {
            let want = ((a.report.in_range * 200 + m.len()) / (2 * m.len())).min(99);
            prop_assert_eq!(usize::from(pct), want);
        }
    }
}
