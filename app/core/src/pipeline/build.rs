//! The score → timeline path (Story 7.1 D2, AD-15): the tempo scaling,
//! mono reduction, the range fit and the compile, in the order the app runs
//! them. One copy, called by the app (`ocb-app`'s `song` module) and by the
//! bench export (`ocb-dev export`), so the ground truth a timing test reads
//! is the timeline the app sends.

use crate::pipeline::{Compiled, Fit, FitInput, FitStatus, compile, fit, mono};
use crate::profile::Profile;
use crate::score::Score;

/// The tempo % that leaves the score as written.
pub const TEMPO_DEFAULT: u16 = 100;
/// The tempo range, % (UX-DR17): the app's slider and its BPM field (which
/// can give any whole % in it), and the bench export.
pub const TEMPO_MIN: u16 = 50;
pub const TEMPO_MAX: u16 = 150;
/// The tempo slider's step, % (the BPM field is not bound to it).
pub const TEMPO_STEP: u16 = 5;

/// What the user can change before a play (Story 5.10): `transpose: None`
/// is Auto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildSettings {
    pub tempo_pct: u16,
    pub transpose: Option<i8>,
}

impl Default for BuildSettings {
    fn default() -> Self {
        Self {
            tempo_pct: TEMPO_DEFAULT,
            transpose: None,
        }
    }
}

/// A built score: the score as played (tempo applied), its fit and the
/// compiled timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub score: Score,
    pub fit: Fit,
    pub compiled: Compiled,
}

/// Builds from the unscaled `base` with `settings`: the tempo scaling,
/// mono, the fit with the manual shift, the compile (Story 5.10 D1).
#[must_use]
pub fn build(base: &Score, settings: BuildSettings, profile: &Profile) -> Built {
    let score = scale_score(base, settings.tempo_pct);
    let line = mono(&score.notes);
    let fit = fit(
        &line,
        &FitInput {
            score_transpose: score.transpose,
            manual: settings.transpose,
        },
        profile,
    );
    let compiled = compile(&fit, profile);
    Built {
        score,
        fit,
        compiled,
    }
}

/// Where Play from cursor starts (Story 6.2 D3): `cursor_us` when a played
/// note (a pitch, not dropped by the fit) starts at or after it and one
/// starts before it, else 0: from the start when no note is left (the
/// preview's "cursor at the end" rule, generalised) and when the cursor is
/// at or before the first note (the song's own timeline).
#[must_use]
pub fn play_start_us(fit: &Fit, cursor_us: u64) -> u64 {
    let played = || {
        fit.notes
            .iter()
            .filter(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)
    };
    let after = played().any(|n| n.start_us >= cursor_us);
    let before = played().any(|n| n.start_us < cursor_us);
    if after && before { cursor_us } else { 0 }
}

/// The song compiled from `from_us` (song time, Story 6.2 D3): the fit's
/// notes that start at or after it, shifted so `from_us` is time 0,
/// compiled with `profile` (each first note gets its own modifier lead,
/// which a slice of the compiled timeline would not). `None` when no
/// played note is left. `NoteRef.index` keeps the fit index.
#[must_use]
pub fn from_cursor(fit: &Fit, from_us: u64, profile: &Profile) -> Option<Compiled> {
    let mut fit = fit.clone();
    fit.notes.retain(|n| n.start_us >= from_us);
    if !fit
        .notes
        .iter()
        .any(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)
    {
        return None;
    }
    for n in &mut fit.notes {
        n.start_us = n.start_us.saturating_sub(from_us);
    }
    Some(compile(&fit, profile))
}

/// `t × 100 / pct`, rounded, saturating (Story 5.10 D3).
fn scale_us(t: u64, pct: u16) -> u64 {
    let pct = u128::from(pct.max(1));
    let v = (u128::from(t) * 100 + pct / 2) / pct;
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// `score` played at `pct` % (Story 5.10 D3): every time × 100 / pct,
/// every bpm × pct / 100 (at least 1). 100 % is the score itself.
#[must_use]
pub fn scale_score(score: &Score, pct: u16) -> Score {
    if pct == TEMPO_DEFAULT {
        return score.clone();
    }
    let mut out = score.clone();
    for n in &mut out.notes {
        // The end is scaled, not the duration, so notes that touch still
        // touch (review 2026-11-29).
        let start = scale_us(n.start_us, pct);
        let end = scale_us(n.start_us.saturating_add(n.duration_us), pct);
        n.start_us = start;
        n.duration_us = end.saturating_sub(start);
    }
    for m in &mut out.tempos {
        m.at_us = scale_us(m.at_us, pct);
        m.bpm = bpm_for(m.bpm, pct);
    }
    out.tempo_bpm = bpm_for(score.tempo_bpm, pct);
    out
}

/// `base × pct / 100`, rounded, at least 1 (the BPM field, Story 5.10 D3).
#[must_use]
pub fn bpm_for(base: u32, pct: u16) -> u32 {
    let v = (u64::from(base) * u64::from(pct) + 50) / 100;
    u32::try_from(v).unwrap_or(u32::MAX).max(1)
}
