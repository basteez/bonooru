//! Mono reduction and range fit (Story 5.4, FR-03, FR-04).
//!
//! - [`mono`]: notes in start order; a chord (same start) keeps its highest
//!   pitch; an overlap cuts the earlier note at the next start.
//! - [`fit`]: the base pitch is the written pitch plus the score's own
//!   transpose; the automatic shift tries −24…+24 and keeps the fewest
//!   notes outside the profile range, then the most notes on natural pitch
//!   classes (C D E F G A B; owner decision 2026-11-28: before the shift
//!   size), then the smallest |shift|, then the positive one. A manual
//!   shift replaces it. Notes still outside are octave-folded into the
//!   range (up when below, down when above), or dropped when no octave of
//!   them lies inside (a range narrower than an octave).
//! - [`percent_in_range`]: the share of mono notes inside the range after
//!   the automatic shift, before folds, from the same code.

use crate::profile::Profile;
use crate::score::Note;

/// The automatic search range, and the clamp for a manual shift.
pub const SHIFT_MAX: i8 = 24;

/// What the fit needs besides the notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FitInput {
    /// The score's own transpose (a text score's `transpose`; 0 for MIDI).
    pub score_transpose: i8,
    /// The user's shift, replacing the automatic one.
    pub manual: Option<i8>,
}

/// What happened to one note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitStatus {
    InRange,
    /// Moved by whole octaves to `target`.
    Folded {
        target: u8,
    },
    /// No octave of it lies in the range.
    Dropped,
}

/// One note of the mono line after the fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitNote {
    /// Its index in the mono line.
    pub index: usize,
    /// The written pitch.
    pub written: u8,
    /// Written + score transpose + shift (may lie outside 0–127).
    pub shifted: i16,
    /// The sounding pitch in use; `None` when dropped.
    pub pitch: Option<u8>,
    pub start_us: u64,
    pub duration_us: u64,
    pub status: FitStatus,
}

/// The fit report (FR-04): counts and the affected notes' indexes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FitReport {
    pub in_range: usize,
    pub folded: usize,
    pub dropped: usize,
    /// Indexes of the folded and dropped notes, in order.
    pub affected: Vec<usize>,
}

/// The fit of a mono line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fit {
    /// The shift in use (manual or automatic).
    pub shift: i8,
    /// The automatic shift, always computed.
    pub auto_shift: i8,
    /// Whether `shift` is the user's.
    pub manual: bool,
    pub notes: Vec<FitNote>,
    pub report: FitReport,
}

/// Mono reduction (skyline). Stable: among equal starts and pitches the
/// first in input order stays.
#[must_use]
pub fn mono(notes: &[Note]) -> Vec<Note> {
    // Zero-length notes first: one must not win a chord or cut a real note
    // and then vanish (review 2026-11-28).
    let mut sorted: Vec<Note> = notes
        .iter()
        .copied()
        .filter(|n| n.duration_us > 0)
        .collect();
    sorted.sort_by_key(|n| n.start_us);
    // One note per start: the highest; the first of equal pitches.
    let mut heads: Vec<Note> = Vec::with_capacity(sorted.len());
    for n in sorted {
        match heads.last_mut() {
            Some(last) if last.start_us == n.start_us => {
                if n.pitch > last.pitch {
                    *last = n;
                }
            }
            _ => heads.push(n),
        }
    }
    // An overlap cuts the earlier note at the next start.
    let mut out: Vec<Note> = Vec::with_capacity(heads.len());
    let mut iter = heads.iter().peekable();
    while let Some(n) = iter.next() {
        let mut note = *n;
        if let Some(next) = iter.peek() {
            // `duration > gap`, not `start + duration > next`: no overflow.
            if note.duration_us > next.start_us - note.start_us {
                note.duration_us = next.start_us - note.start_us;
            }
        }
        // Starts are now strictly increasing, so a cut note keeps a
        // positive length.
        out.push(note);
    }
    out
}

fn in_range(p: i16, low: u8, high: u8) -> bool {
    (i16::from(low)..=i16::from(high)).contains(&p)
}

fn natural(p: i16) -> bool {
    matches!(p.rem_euclid(12), 0 | 2 | 4 | 5 | 7 | 9 | 11)
}

/// The automatic shift for `base` pitches (written + score transpose).
fn auto_shift(base: &[i16], low: u8, high: u8) -> i8 {
    let mut best: Option<(usize, usize, i8)> = None;
    for s in -SHIFT_MAX..=SHIFT_MAX {
        let shifted = || base.iter().map(move |b| b + i16::from(s));
        let out = shifted().filter(|&p| !in_range(p, low, high)).count();
        let naturals = shifted().filter(|&p| natural(p)).count();
        let better = match best {
            None => true,
            Some((bo, bn, bs)) => {
                (
                    out,
                    std::cmp::Reverse(naturals),
                    s.unsigned_abs(),
                    std::cmp::Reverse(s),
                ) < (
                    bo,
                    std::cmp::Reverse(bn),
                    bs.unsigned_abs(),
                    std::cmp::Reverse(bs),
                )
            }
        };
        if better {
            best = Some((out, naturals, s));
        }
    }
    best.map_or(0, |b| b.2)
}

/// The octave fold of an out-of-range pitch, if one lies in the range.
fn fold(p: i16, low: u8, high: u8) -> Option<u8> {
    let (low16, high16) = (i16::from(low), i16::from(high));
    let mut q = p;
    while q < low16 {
        q += 12;
    }
    while q > high16 {
        q -= 12;
    }
    if in_range(q, low, high) {
        u8::try_from(q).ok()
    } else {
        None
    }
}

/// Fits a mono line (the output of [`mono`]) into the profile's range (see
/// the module doc). `FitNote::index` and `FitReport::affected` index into
/// `notes`.
#[must_use]
pub fn fit(notes: &[Note], input: &FitInput, profile: &Profile) -> Fit {
    let (low, high) = (profile.range.low, profile.range.high);
    let base: Vec<i16> = notes
        .iter()
        .map(|n| i16::from(n.pitch) + i16::from(input.score_transpose))
        .collect();
    let auto = auto_shift(&base, low, high);
    let shift = input
        .manual
        .map_or(auto, |m| m.clamp(-SHIFT_MAX, SHIFT_MAX));
    let mut report = FitReport::default();
    let fitted = notes
        .iter()
        .zip(&base)
        .enumerate()
        .map(|(index, (n, b))| {
            let shifted = b + i16::from(shift);
            let (pitch, status) = if in_range(shifted, low, high) {
                report.in_range += 1;
                (u8::try_from(shifted).ok(), FitStatus::InRange)
            } else {
                report.affected.push(index);
                match fold(shifted, low, high) {
                    Some(target) => {
                        report.folded += 1;
                        (Some(target), FitStatus::Folded { target })
                    }
                    None => {
                        report.dropped += 1;
                        (None, FitStatus::Dropped)
                    }
                }
            };
            FitNote {
                index,
                written: n.pitch,
                shifted,
                pitch,
                start_us: n.start_us,
                duration_us: n.duration_us,
                status,
            }
        })
        .collect();
    Fit {
        shift,
        auto_shift: auto,
        manual: input.manual.is_some(),
        notes: fitted,
        report,
    }
}

/// The share (0–100) of the mono notes inside the range after the automatic
/// shift, before folds: rounded, but 100 only when every note is in range
/// (99 at most otherwise; review 2026-11-28); 0 for no notes. The track
/// picker (Story 5.7) reads it; the fit summary (5.10) shows `fit`'s counts
/// for the shift in use.
#[must_use]
pub fn percent_in_range(notes: &[Note], score_transpose: i8, profile: &Profile) -> u8 {
    let line = mono(notes);
    if line.is_empty() {
        return 0;
    }
    let f = fit(
        &line,
        &FitInput {
            score_transpose,
            manual: None,
        },
        profile,
    );
    let pct = (f.report.in_range * 200 + line.len()) / (2 * line.len());
    let pct = if f.report.in_range < line.len() {
        pct.min(99)
    } else {
        100
    };
    u8::try_from(pct).unwrap_or(100)
}
