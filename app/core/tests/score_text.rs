//! C.32 (Story 5.2): the text score parser `ocb_core::score::text`. The
//! note model in integer µs, every token kind, exact segment arithmetic
//! (no drift), the editor error table (message, fix, span), every error
//! collected with the last valid parse before the first one, bar checks,
//! limits, and a fuzz case. Pure: no clock, no thread. Expected values are
//! literals, never the module's own constants.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use ocb_core::score::text::{self, Parsed, ScoreError};
use ocb_core::score::{Note, TempoMark};
use proptest::prelude::*;

fn ok(src: &str) -> Parsed {
    let p = text::parse(src);
    assert_eq!(p.errors, vec![], "{src}");
    p
}

fn notes(src: &str) -> Vec<(u8, u64, u64)> {
    ok(src)
        .score
        .notes
        .iter()
        .map(|n| (n.pitch, n.start_us, n.duration_us))
        .collect()
}

fn pitches(src: &str) -> Vec<u8> {
    ok(src).score.notes.iter().map(|n| n.pitch).collect()
}

fn one_error(src: &str) -> ScoreError {
    let p = text::parse(src);
    assert_eq!(p.errors.len(), 1, "{src}: {:?}", p.errors);
    p.errors[0].clone()
}

const ODE: &str = "# title: Ode to Joy (excerpt)
tempo 120          # quarter notes per minute
transpose 0
E4/4 E4/4 F4/4 G4/4 | G4/4 F4/4 E4/4 D4/4 |
C4/4 C4/4 D4/4 E4/4 | E4/4. D4/8 D4/2 |
r/4                # rest
";

/// AC 1: the doc's example → the exact note model.
#[test]
fn c32_note_model() {
    let p = ok(ODE);
    let s = &p.score;
    assert_eq!(s.title.as_deref(), Some("Ode to Joy (excerpt)"));
    assert_eq!(s.tempo_bpm, 120);
    assert_eq!(s.tempos, vec![TempoMark { at_us: 0, bpm: 120 }]);
    assert_eq!(s.transpose, 0);
    let pitch = [64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62];
    let mut want = Vec::new();
    for (i, p) in pitch.iter().take(12).enumerate() {
        want.push(Note {
            pitch: *p,
            start_us: i as u64 * 500_000,
            duration_us: 500_000,
        });
    }
    want.push(Note {
        pitch: 64,
        start_us: 6_000_000,
        duration_us: 750_000,
    });
    want.push(Note {
        pitch: 62,
        start_us: 6_750_000,
        duration_us: 250_000,
    });
    want.push(Note {
        pitch: 62,
        start_us: 7_000_000,
        duration_us: 1_000_000,
    });
    assert_eq!(s.notes, want);
}

/// AC 2: every token kind.
#[test]
fn c32_tokens() {
    // Octave convention: C4 = 60, A4 = 69; names in any case.
    assert_eq!(
        pitches("C4/4 A4/4 c4/4 a0/4 G9/4 C0/4"),
        [60, 69, 60, 21, 127, 12]
    );
    // Accidentals.
    assert_eq!(
        pitches("C#4/4 Db4/4 Bb3/4 B#3/4 Cb4/4 Fb4/4 E#4/4"),
        [61, 61, 58, 60, 59, 64, 65]
    );
    // Lengths and dots at 60 bpm (a quarter is 1 s).
    assert_eq!(
        notes("tempo 60 C4/1 C4/2 C4/4 C4/8 C4/16 C4/2. C4/4. C4/8. C4/16."),
        [
            (60, 0, 4_000_000),
            (60, 4_000_000, 2_000_000),
            (60, 6_000_000, 1_000_000),
            (60, 7_000_000, 500_000),
            (60, 7_500_000, 250_000),
            (60, 7_750_000, 3_000_000),
            (60, 10_750_000, 1_500_000),
            (60, 12_250_000, 750_000),
            (60, 13_000_000, 375_000),
        ]
    );
    // Rests leave gaps; raw ms notes and rests.
    assert_eq!(
        notes("tempo 60 C4/4 r/4 D4/4 R/8 E4:250 r:500 F4/4"),
        [
            (60, 0, 1_000_000),
            (62, 2_000_000, 1_000_000),
            (64, 3_500_000, 250_000),
            (65, 4_250_000, 1_000_000),
        ]
    );
    // Bars touching their neighbours; tabs, CRLF; comments after tokens.
    assert_eq!(
        pitches("C4/4|D4/4\t| E4/4 # a comment\r\n| F4/4"),
        [60, 62, 64, 65]
    );
    // `#` inside a token is a sharp; at a token start it is a comment.
    assert_eq!(pitches("C#5/4 #C5/4 D5/4\nE5/4"), [73, 76]);
    // Directives in any case.
    let p = ok("TEMPO 90\nTranspose -12\nC4/4");
    assert_eq!((p.score.tempo_bpm, p.score.transpose), (90, -12));
    // Default tempo 120; tempo before the first note replaces it.
    assert_eq!(
        ok("C4/4").score.tempos,
        vec![TempoMark { at_us: 0, bpm: 120 }]
    );
    assert_eq!(
        ok("tempo 90 tempo 100 C4/4").score.tempos,
        vec![TempoMark { at_us: 0, bpm: 100 }]
    );
    // The first title wins; later ones are comments.
    let p = ok("#   title:  First  \n# title: Second\nC4/4");
    assert_eq!(p.score.title.as_deref(), Some("First"));
    assert_eq!(ok("C4/4").score.title, None);
    // Review 2026-11-28: an empty title is ignored (a later one counts).
    assert_eq!(ok("# title:\nC4/4").score.title, None);
    assert_eq!(
        ok("# title:\n# title: Later\nC4/4").score.title.as_deref(),
        Some("Later")
    );
    // A lone CR ends a line (never a column).
    let e = one_error("C4/4\rH4/4");
    assert_eq!((e.line, e.col_start), (2, 1));
    // A decimal after a keyword is one error, not two.
    let e = one_error("tempo 120.5 C4/4");
    assert_eq!(e.message, "“tempo” needs a number.");
    // Empty and comment-only scores.
    assert!(ok("").score.notes.is_empty());
    assert!(ok("# just a comment\n\n").score.notes.is_empty());
}

/// AC 3: tempo changes and ms notes start new segments.
#[test]
fn c32_segments() {
    let p = ok("tempo 60 C4/4 tempo 120 C4/4 C4/4");
    assert_eq!(
        p.score
            .notes
            .iter()
            .map(|n| (n.start_us, n.duration_us))
            .collect::<Vec<_>>(),
        [(0, 1_000_000), (1_000_000, 500_000), (1_500_000, 500_000)]
    );
    assert_eq!(
        p.score.tempos,
        vec![
            TempoMark { at_us: 0, bpm: 60 },
            TempoMark {
                at_us: 1_000_000,
                bpm: 120
            }
        ]
    );
    assert_eq!(p.score.tempo_bpm, 60);
    // At 47 bpm a sixteenth is 3_750_000 * 4 / 47 = 319_148.9 µs; after an
    // ms note the next metric note starts its own segment.
    assert_eq!(
        notes("tempo 47 C4/16 C4/16 E4:1 C4/16 C4/16"),
        [
            (60, 0, 319_148),
            (60, 319_148, 319_149),
            (64, 638_297, 1_000),
            (60, 639_297, 319_148),
            (60, 958_445, 319_149),
        ]
    );
}

/// AC 3: positions come from the segment start, so there is no drift.
#[test]
fn c32_no_drift() {
    for bpm in [20u64, 47, 60, 97, 120, 333, 400] {
        // 10 000 sixteenths, or as many as fit in the 35-minute limit.
        let n: u64 = 10_000u64.min(((1u64 << 31) - 1) * bpm / 15_000_000);
        let src = format!("tempo {bpm}\n{}", "C4/16 ".repeat(n as usize));
        let s = ok(&src).score;
        assert_eq!(s.notes.len() as u64, n);
        for (i, note) in s.notes.iter().enumerate() {
            let i = i as u64;
            assert_eq!(note.start_us, i * 4 * 3_750_000 / bpm, "bpm {bpm} note {i}");
        }
        let last = s.notes.last().unwrap();
        assert_eq!(
            last.start_us + last.duration_us,
            n * 4 * 3_750_000 / bpm,
            "bpm {bpm}"
        );
    }
}

/// AC 4: the error table; the bad token sits at line 2, column 6.
#[test]
fn c32_error_table() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "D5/q",
            "Unknown note length “q”.",
            "Use 1, 2, 4, 8 or 16, e.g. D5/4.",
        ),
        (
            "D5/3",
            "Unknown note length “3”.",
            "Use 1, 2, 4, 8 or 16, e.g. D5/4.",
        ),
        (
            "r/7",
            "Unknown note length “7”.",
            "Use 1, 2, 4, 8 or 16, e.g. D5/4.",
        ),
        (
            "H4/4",
            "Unknown note “H4/4”.",
            "Write a note like D5/4, a rest like r/4, or tempo 120.",
        ),
        (
            "D/4",
            "Note “D/4” has no octave.",
            "Add an octave from 0 to 9, e.g. D5/4.",
        ),
        (
            "D10/4",
            "Octave “10” is out of range.",
            "Use an octave from 0 to 9, e.g. D5/4.",
        ),
        (
            "A9/4",
            "Note “A9” is above the highest MIDI note (G9).",
            "Use a lower octave.",
        ),
        ("D5", "Note “D5” has no length.", "Add a length, e.g. D5/4."),
        (
            "C##4/4",
            "Only one sharp or flat per note: “C##4/4”.",
            "Use one # or b, e.g. C#4/4.",
        ),
        (
            "E4:0",
            "Duration “0” ms is out of range.",
            "Use 1 to 60000 ms, e.g. E4:250.",
        ),
        (
            "E4:70000",
            "Duration “70000” ms is out of range.",
            "Use 1 to 60000 ms, e.g. E4:250.",
        ),
        ("tempo", "“tempo” needs a number.", "Write e.g. tempo 120."),
    ];
    for (bad, message, fix) in cases {
        let e = one_error(&format!("tempo 120\nD5/4 {bad}\nE5/4"));
        assert_eq!(
            (
                e.line,
                e.col_start,
                e.col_end,
                e.message.as_str(),
                e.fix.as_str()
            ),
            (2, 6, 6 + bad.chars().count(), *message, *fix),
            "{bad}"
        );
    }
    // A number token after a keyword: the span is the number.
    let e = one_error("C4/4 tempo 10");
    assert_eq!(
        (
            e.line,
            e.col_start,
            e.col_end,
            e.message.as_str(),
            e.fix.as_str()
        ),
        (
            1,
            12,
            14,
            "Tempo “10” is out of range.",
            "Use 20 to 400, e.g. tempo 120."
        )
    );
    let e = one_error("transpose 30\nC4/4");
    assert_eq!(
        (
            e.line,
            e.col_start,
            e.col_end,
            e.message.as_str(),
            e.fix.as_str()
        ),
        (
            1,
            11,
            13,
            "Transpose “30” is out of range.",
            "Use -24 to 24, e.g. transpose -12."
        )
    );
    let e = one_error("transpose\nC4/4");
    assert_eq!(
        (
            e.line,
            e.col_start,
            e.col_end,
            e.message.as_str(),
            e.fix.as_str()
        ),
        (
            1,
            1,
            10,
            "“transpose” needs a number.",
            "Write e.g. transpose -12."
        )
    );
    for src in [
        "C4/4 transpose 2",
        "transpose 1\ntranspose 2\nC4/4",
        "r/4 transpose 2",
    ] {
        let e = one_error(src);
        assert_eq!(
            (e.message.as_str(), e.fix.as_str()),
            (
                "Transpose can only be set once, before the first note.",
                "Move it to the top of the score."
            ),
            "{src}"
        );
        assert_eq!(e.col_end - e.col_start, 9, "{src}: the keyword's span");
    }
    // Columns count characters, not bytes.
    let e = one_error("# “é”\nÉ4/4");
    assert_eq!((e.line, e.col_start, e.col_end), (2, 1, 5));
}

/// AC 5: every error is reported; the score is the valid prefix.
#[test]
fn c32_last_valid_parse() {
    let p = text::parse("tempo 60 C4/4 D4/4 H4/4 E4/4 tempo 90 F4/4");
    assert_eq!(p.errors.len(), 1);
    assert_eq!(
        p.score.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [60, 62]
    );
    assert_eq!(p.score.tempos, vec![TempoMark { at_us: 0, bpm: 60 }]);
    // Several errors, in text order, across lines.
    let p = text::parse("C4/4 Q4/4 D4/4\nZ4/4 E4:0\n# title: Late\nC4/4");
    assert_eq!(
        p.errors
            .iter()
            .map(|e| (e.line, e.col_start))
            .collect::<Vec<_>>(),
        [(1, 6), (2, 1), (2, 6)]
    );
    assert_eq!(
        p.score.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [60]
    );
    assert_eq!(
        p.score.title, None,
        "a title after the first error is not in the prefix"
    );
    // A title and a transpose before the first error are kept.
    let p = text::parse("# title: T\ntranspose -3\nC4/4 X");
    assert_eq!(
        (p.score.title.as_deref(), p.score.transpose),
        (Some("T"), -3)
    );
    assert_eq!(p.score.notes.len(), 1);
}

/// AC 6: bar checks.
#[test]
fn c32_bar_checks() {
    // A pickup and a short last bar are fine.
    ok("C4/4 | C4/4 C4/4 C4/4 C4/4 | C4/2 C4/2 | C4/4");
    // 3/4 time throughout.
    ok("C4/4 C4/4 C4/4 | C4/2. | C4/4 C4/2 |");
    // Bar 3 one quarter short, reported on its closing bar.
    let e = one_error("C4/4 C4/4 C4/4 C4/4 | C4/1 | C4/4 C4/4 C4/4 | C4/1 |");
    assert_eq!(
        (
            e.line,
            e.col_start,
            e.col_end,
            e.message.as_str(),
            e.fix.as_str()
        ),
        (
            1,
            45,
            46,
            "Bar 3 is 3/4 long; the first full bar is 4/4.",
            "Check the note lengths in bar 3."
        )
    );
    // 7/8 vs 6/8 wording.
    let e = one_error(
        "C4/8 C4/8 C4/8 C4/8 C4/8 C4/8 | C4/8 C4/8 C4/8 C4/8 C4/8 C4/8 | C4/2 C4/4 C4/8 |",
    );
    assert_eq!(e.message, "Bar 3 is 7/8 long; the first full bar is 3/4.");
    // Bar 1 may be shorter (a pickup), never longer: reported on its `|`
    // once the first full bar is known.
    let e = one_error("C4/1 C4/4 | C4/1 | C4/1 |");
    assert_eq!(e.message, "Bar 1 is 5/4 long; the first full bar is 4/4.");
    assert_eq!((e.line, e.col_start, e.col_end), (1, 11, 12));
    // Review 2026-11-28 (D1): the reference is the most common length
    // from bar 2 on, so a wrong bar 2 is the one reported.
    let e = one_error(
        "C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 |",
    );
    assert_eq!(e.message, "Bar 2 is 3/4 long; the first full bar is 4/4.");
    let e = one_error("C4/1 | C4/1 C4/4 | C4/1 | C4/1 |");
    assert_eq!(e.message, "Bar 2 is 5/4 long; the first full bar is 4/4.");
    // A bar error does not cut the last valid parse.
    let p = text::parse("C4/1 | C4/2 | C4/1 | C4/1 | D4/4");
    assert_eq!(p.errors.len(), 1);
    assert_eq!(p.score.notes.len(), 5);
    // A bar with a bad token is not checked (only the token's error).
    let p = text::parse(
        "C4/4 C4/4 C4/4 C4/4 | C4/4 Q4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 | C4/4 C4/4 C4/4 C4/4 |",
    );
    assert_eq!(p.errors.len(), 1);
    assert_eq!(p.errors[0].message, "Unknown note “Q4/4”.");
    // Empty bars are not bars: no error, no number taken.
    ok("C4/1 | C4/1 ||");
    ok("C4/1 |\n| C4/1 |");
    let e = one_error("| C4/1 | C4/1 | C4/1 C4/4 |");
    assert_eq!(e.message, "Bar 3 is 5/4 long; the first full bar is 4/4.");
    // With no closed bar from bar 2 on, nothing is checked.
    ok("C4/1 | C4/1 C4/1 C4/1");
    // A bar with a raw ms note is not checked.
    ok("C4/4 C4/4 C4/4 C4/4 | C4:250 | C4/1 |");
    // A last bar longer than the first full bar is an error, on its last token.
    let e = one_error("C4/4 C4/4 C4/4 C4/4 | C4/1 | C4/1 C4/4");
    assert_eq!(e.message, "Bar 3 is 5/4 long; the first full bar is 4/4.");
    assert_eq!((e.col_start, e.col_end), (35, 39));
    // A bar check error does not stop the parse: later notes are still read.
    let p = text::parse("C4/1 | C4/1 | C4/2 | C4/1 Q4/4");
    assert_eq!(p.errors.len(), 2);
}

/// AC 7: limits.
#[test]
fn c32_limits() {
    // 178 whole notes at 20 bpm fit (2 136 000 000 µs), the 179th does not.
    let src = format!("tempo 20\n{}", "C4/1 ".repeat(179));
    let p = text::parse(&src);
    assert_eq!(p.errors.len(), 1);
    assert_eq!(p.errors[0].message, "The score is longer than 35 minutes.");
    assert_eq!(p.errors[0].fix, "Split it into shorter scores.");
    assert_eq!(p.score.notes.len(), 178);
    ok(&format!("tempo 20\n{}", "C4/1 ".repeat(178)));
    // A limit stop is one error: no bar check runs after it.
    // The open last bar holds two whole notes (8/4) before the third one
    // hits the limit: without the stop rule it would also be a bar error.
    let src = format!("tempo 20\n{}C4/1 C4/1 C4/1", "C4/1 | ".repeat(176));
    let p = text::parse(&src);
    assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
    assert_eq!(p.errors[0].message, "The score is longer than 35 minutes.");
    assert_eq!(p.score.notes.len(), 178);
    // 100 000 notes and rests fit, the 100 001st does not.
    let src = "C4:1 ".repeat(100_001);
    let p = text::parse(&src);
    assert_eq!(p.errors.len(), 1);
    assert_eq!(
        p.errors[0].message,
        "The score has more than 100000 notes and rests."
    );
    assert_eq!(p.score.notes.len(), 100_000);
}

fn check_invariants(src: &str, p: &Parsed) {
    // LF, CRLF and a lone CR each end a line (D10).
    let lines: Vec<&str> = src
        .split("\r\n")
        .flat_map(|l| l.split(['\n', '\r']))
        .collect();
    for e in &p.errors {
        assert!(e.line >= 1 && e.line <= lines.len(), "{e:?}");
        let len = lines[e.line - 1].chars().count();
        assert!(
            e.col_start >= 1 && e.col_start < e.col_end && e.col_end <= len + 1,
            "{e:?} in {:?}",
            lines[e.line - 1]
        );
        assert!(!e.message.is_empty() && !e.fix.is_empty());
    }
    let mut prev = 0;
    for n in &p.score.notes {
        assert!(n.start_us >= prev, "unsorted");
        assert!(n.duration_us > 0);
        prev = n.start_us;
    }
    let mut sorted = p.errors.clone();
    sorted.sort_by_key(|e| (e.line, e.col_start));
    assert_eq!(sorted, p.errors, "errors in text order");
}

const VOCAB: &[&str] = &[
    "C4/4",
    "D#5/8.",
    "Eb3/16",
    "r/2",
    "R/1.",
    "A4:250",
    "r:30",
    "|",
    "tempo",
    "90",
    "transpose",
    "-7",
    "#",
    "# title: x",
    "\n",
    "\r\n",
    "H4/4",
    "D5/q",
    "C##4/4",
    "A9/4",
    "E4:0",
    "tempo 10",
    "é",
    "/",
    ":",
    ".",
    "",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// AC 5: arbitrary text never panics; errors and notes are well-formed.
    #[test]
    fn c32_fuzz_arbitrary(src in "(?s).{0,300}") {
        let p = text::parse(&src);
        check_invariants(&src, &p);
    }

    /// AC 5: random character edits of a valid score.
    #[test]
    fn c32_fuzz_edits(edits in prop::collection::vec((any::<prop::sample::Index>(), any::<char>()), 1..10)) {
        let mut chars: Vec<char> = ODE.chars().collect();
        for (i, c) in edits {
            let at = i.index(chars.len());
            chars[at] = c;
        }
        let src: String = chars.into_iter().collect();
        let p = text::parse(&src);
        check_invariants(&src, &p);
    }

    /// AC 5: token soup from valid and invalid tokens.
    #[test]
    fn c32_fuzz_tokens(picks in prop::collection::vec((0..VOCAB.len(), 0..3usize), 0..80)) {
        let mut src = String::new();
        for (i, sep) in picks {
            src.push_str(VOCAB[i]);
            src.push_str([" ", "\t", "\n"][sep]);
        }
        let p = text::parse(&src);
        check_invariants(&src, &p);
    }
}
