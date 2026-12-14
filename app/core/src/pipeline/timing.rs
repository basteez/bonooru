//! Timing rules and the timeline (Story 5.5, FR-05, FR-05a; AD-8, AD-9,
//! AD-10, AD-15). Everything works on integer frame indices at the
//! profile's frame rate; µs appear only in the timeline.
//!
//! - Onset and end frames are `round(µs × fr / 1 000 000)`; a frame's time
//!   is `round(k × 1 000 000 / fr)` µs (the `gen_test_timeline.py`
//!   convention), plus a lead offset of `L` frames so the first note's
//!   modifiers can lead it (timeline time 0 = START).
//! - Onsets never move. Modifiers change `L` frames before an onset when
//!   they differ from the previous note's, and stay set until the next
//!   change (neutral only at the end).
//! - Steal time: a note is released at `min(max(end, onset + P), next
//!   onset − need)`, `need` = `G` for the same button (`max(G, L)` with a
//!   modifier change), and for another button `Go` (the profile's
//!   `min_gap_other_button_frames`, Story 6.7, DW-1: the game missed a
//!   note button pressed in the frame another was released), `max(Go, L)`
//!   with a modifier change. A note that cannot get `P`
//!   frames is too short: it is not played, and the rest is timed again
//!   without it (the fingering included).
//! - Sustain: a press lasts at most `S` frames; then `G` frames off and a
//!   re-press of the same fingering. The last press ends at the note's
//!   release and lasts at least `P` frames (the split before it moves).

use super::fingering;
use super::fit::{Fit, FitStatus};
use crate::profile::{Button, Dpad, Fingering, Profile, StickDir};
use crate::protocol::consts::{
    BTN_A, BTN_L, BTN_R, BTN_X, BTN_Y, HAT_DOWN, HAT_NEUTRAL, HAT_UP, STATE_FLAG_END, STICK_CENTER,
};
use crate::protocol::{NEUTRAL, State};

/// A played press's annotation: never sent (AD-15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteRef {
    /// The note's index in the fit's line.
    pub index: usize,
    /// The sounding pitch.
    pub pitch: u8,
    pub fingering: Fingering,
}

/// One timeline event: a full canonical state from `t_us` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedState {
    /// µs from START, strictly increasing, below 2^31.
    pub t_us: u32,
    pub state: State,
    /// Set on the event that presses a note's button.
    pub note: Option<NoteRef>,
}

/// The compiled timeline: the app↔device contract (AD-15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timeline {
    /// `START lead_us` (the profile's start lead).
    pub lead_us: u32,
    /// The last one is `NEUTRAL|END`.
    pub events: Vec<TimedState>,
}

impl Timeline {
    /// What is sent: `(t_us, state)`, no annotations.
    #[must_use]
    pub fn wire(&self) -> Vec<(u32, State)> {
        self.events.iter().map(|e| (e.t_us, e.state)).collect()
    }

    /// The `ocb-dev` timeline file (Story 3.4 D5): `# start_lead_us: N`,
    /// `t_us,state` rows with the 8 wire bytes in hex, and each press's
    /// annotation as a `# note …` comment line before its row.
    #[must_use]
    pub fn to_csv(&self) -> String {
        let mut out = format!("# start_lead_us: {}\nt_us,state\n", self.lead_us);
        for e in &self.events {
            if let Some(r) = e.note {
                out.push_str(&format!(
                    "# note {} pitch {} {:?}/{:?}/{:?}\n",
                    r.index, r.pitch, r.fingering.button, r.fingering.dpad, r.fingering.stick
                ));
            }
            let hex: String = e
                .state
                .to_bytes()
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            out.push_str(&format!("{},{hex}\n", e.t_us));
        }
        out
    }
}

/// An official song found in the played line (Story 5.6, FR-05b): the game
/// would recognise it and end free play. A warning only: no fingering
/// avoids it (the game matches by pitch).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongHit {
    /// The song's title from the profile (the only game names, UX-DR63).
    pub title: String,
    /// The fit-line indexes of the matching presses, in order (an index
    /// repeats when a long note's re-press is part of the song).
    pub notes: Vec<usize>,
}

/// What the compile reports (indexes into the fit's line).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompileReport {
    pub played: usize,
    /// "N notes too short" (Play gating, Epic 6).
    pub too_short: Vec<usize>,
    /// "N long notes re-pressed".
    pub repressed: Vec<usize>,
    /// Dropped by the fit (never played).
    pub dropped: usize,
    /// Not played because the timeline would reach 2^31 µs (AD-15): the
    /// lead offset, the minimum press and rounding can push a note of a
    /// valid score just past the limit.
    pub beyond_limit: Vec<usize>,
    /// Official songs in the played line, every occurrence, by first note.
    pub songs: Vec<SongHit>,
}

/// A timeline and its report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compiled {
    pub timeline: Timeline,
    pub report: CompileReport,
}

/// `round(us × fr / 1 000 000)`.
fn frame_of(us: u64, fr: u64) -> i64 {
    let v = (u128::from(us) * u128::from(fr) + 500_000) / 1_000_000;
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// Every `t_us` stays below this (AD-8, AD-15).
pub const T_US_LIMIT: u64 = 1 << 31;

/// `round(k × 1 000 000 / fr)` µs, saturating to `u32`.
fn time_of(k: i64, fr: u64) -> u32 {
    let k = u128::try_from(k.max(0)).unwrap_or(0);
    let fr = u128::from(fr.max(1));
    let v = (k * 1_000_000 + fr / 2) / fr;
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// The timeline time of song time 0 (Story 6.5): every press is at
/// `time_of(onset + lead)`, so song µs = timeline µs − this offset (within
/// a µs of rounding). `round(modifier_lead_frames × 10^6 / frame_rate)`.
#[must_use]
pub fn song_offset_us(p: &Profile) -> u32 {
    time_of(
        i64::from(p.timing.modifier_lead_frames),
        u64::from(p.frame_rate),
    )
}

pub(crate) fn button_bit(b: Button) -> u16 {
    match b {
        Button::L => BTN_L,
        Button::R => BTN_R,
        Button::A => BTN_A,
        Button::Y => BTN_Y,
        Button::X => BTN_X,
    }
}

/// The modifier part of a state: (hat, lx, ly).
fn mods(f: &Fingering, p: &Profile) -> (u8, u8, u8) {
    let hat = match f.dpad {
        Dpad::None => HAT_NEUTRAL,
        Dpad::Up => HAT_UP,
        Dpad::Down => HAT_DOWN,
    };
    let (lx, ly) = match f.stick {
        StickDir::None => (STICK_CENTER, STICK_CENTER),
        StickDir::Up => (p.modifiers.stick_lx, p.modifiers.stick_up_ly),
        StickDir::Down => (p.modifiers.stick_lx, p.modifiers.stick_down_ly),
    };
    (hat, lx, ly)
}

fn state_of(buttons: u16, m: (u8, u8, u8)) -> State {
    State {
        buttons,
        hat: m.0,
        lx: m.1,
        ly: m.2,
        ..NEUTRAL
    }
}

/// A candidate note: its fit index, pitch and onset/end frames.
#[derive(Clone, Copy, Debug)]
struct Cand {
    index: usize,
    pitch: u8,
    onset: i64,
    end: i64,
}

/// The release gap a transition from `a` to `b` needs (frames): `G` for
/// the same button, `Go` for another button, and at least `L` with a
/// modifier change (Story 6.7, D7).
fn need(a: &Fingering, b: &Fingering, p: &Profile, rules: &Rules) -> i64 {
    let same = a.button == b.button;
    let change = mods(a, p) != mods(b, p);
    match (same, change) {
        (true, true) => rules.gap.max(rules.lead),
        (true, false) => rules.gap,
        (false, true) => rules.gap_other.max(rules.lead),
        (false, false) => rules.gap_other,
    }
}

/// Release frames for the candidates with their fingerings (steal time).
fn releases(c: &[Cand], fings: &[Fingering], p: &Profile, rules: &Rules) -> Vec<i64> {
    c.iter()
        .enumerate()
        .map(|(i, n)| {
            let wanted = n.end.max(n.onset + rules.press);
            match (c.get(i + 1), fings.get(i), fings.get(i + 1)) {
                (Some(next), Some(a), Some(b)) => wanted.min(next.onset - need(a, b, p, rules)),
                _ => wanted,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Rules {
    press: i64,
    gap: i64,
    /// `Go`: all-released frames between two different note buttons.
    gap_other: i64,
    lead: i64,
    sustain: i64,
}

/// The presses of one note from `onset` to `release` (sustain splits).
fn pieces(onset: i64, release: i64, r: &Rules) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    let mut t = onset;
    while t < release {
        let e = (t + r.sustain).min(release);
        out.push((t, e));
        t = e + r.gap;
    }
    let ok = out
        .last()
        .is_some_and(|&(s, e)| e == release && e - s >= r.press);
    if !ok {
        // The last press: [release − P, release); earlier ones end G
        // before it and keep at least P (else they go).
        let last_start = release - r.press;
        // Never the first press: it holds the onset (the profile
        // validator keeps S ≥ 2P + G, so it always has room).
        while out.len() > 1
            && out
                .last()
                .is_some_and(|&(s, _)| s + r.press > last_start - r.gap)
        {
            out.pop();
        }
        if let Some(last) = out.last_mut() {
            last.1 = last.1.min(last_start - r.gap);
        }
        out.push((last_start, release));
    }
    out
}

/// Every occurrence of an official song as consecutive presses (exact
/// sounding pitches, any tempo, any fingering; a sustain re-press is a
/// press of its own, review 2026-11-28), ordered by its first press, then
/// by the profile's song order. It never changes the timeline.
fn detect_songs(played: &[(usize, u8)], p: &Profile) -> Vec<SongHit> {
    let mut hits: Vec<(usize, usize, SongHit)> = Vec::new();
    for (k, song) in p.songs.iter().enumerate() {
        let n = song.pitches.len();
        if n == 0 || n > played.len() {
            continue;
        }
        for (i, window) in played.windows(n).enumerate() {
            if window.iter().map(|c| c.1).eq(song.pitches.iter().copied()) {
                hits.push((
                    i,
                    k,
                    SongHit {
                        title: song.title.clone(),
                        notes: window.iter().map(|c| c.0).collect(),
                    },
                ));
            }
        }
    }
    hits.sort_by_key(|h| (h.0, h.1));
    hits.into_iter().map(|h| h.2).collect()
}

/// Compiles a fitted line into a timeline (see the module doc).
#[must_use]
pub fn compile(fit: &Fit, p: &Profile) -> Compiled {
    let fr = u64::from(p.frame_rate.max(1));
    let rules = Rules {
        press: i64::from(p.timing.min_press_frames),
        gap: i64::from(p.timing.min_gap_same_button_frames),
        gap_other: i64::from(p.timing.min_gap_other_button_frames),
        lead: i64::from(p.timing.modifier_lead_frames),
        sustain: i64::from(p.timing.max_sustain_ms) * i64::try_from(fr).unwrap_or(60) / 1000,
    };
    let mut report = CompileReport {
        dropped: fit.report.dropped,
        ..CompileReport::default()
    };
    let mut cands: Vec<Cand> = fit
        .notes
        .iter()
        .filter(|n| n.status != FitStatus::Dropped)
        .filter_map(|n| {
            Some(Cand {
                index: n.index,
                pitch: n.pitch?,
                onset: frame_of(n.start_us, fr),
                end: frame_of(n.start_us.saturating_add(n.duration_us), fr),
            })
        })
        .collect();
    // Too short notes go, one at a time (the latest first), and the rest
    // is fingered and timed again (review 2026-11-28: removing all of them
    // at once dropped notes that would fit).
    let need_of = |a: &Fingering, b: &Fingering| need(a, b, p, &rules);
    let (fingerings, rel) = loop {
        let pitches: Vec<u8> = cands.iter().map(|c| c.pitch).collect();
        let onsets: Vec<i64> = cands.iter().map(|c| c.onset).collect();
        let timing = fingering::Timing {
            onsets: &onsets,
            press: rules.press,
            need: &need_of,
        };
        let fings = fingering::path(&pitches, p, Some(&timing)).unwrap_or_default();
        if fings.len() != cands.len() {
            // A pitch without a fingering (not possible for a validated
            // profile and a fitted line): nothing is played.
            report.too_short.extend(cands.iter().map(|c| c.index));
            cands.clear();
            break (Vec::new(), Vec::new());
        }
        let rel = releases(&cands, &fings, p, &rules);
        // A note whose release would reach 2^31 µs goes first (a tail).
        let limit = cands
            .iter()
            .zip(&rel)
            .position(|(_, r)| u64::from(time_of(r + rules.lead, fr)) >= T_US_LIMIT);
        if let Some(i) = limit {
            report
                .beyond_limit
                .extend(cands.iter().skip(i).map(|c| c.index));
            cands.truncate(i);
            continue;
        }
        let short = cands
            .iter()
            .zip(&rel)
            .rposition(|(c, r)| *r - c.onset < rules.press);
        let Some(i) = short else {
            break (fings, rel);
        };
        if let Some(c) = cands.get(i) {
            report.too_short.push(c.index);
        }
        cands.remove(i);
    };
    report.beyond_limit.sort_unstable();
    report.too_short.sort_unstable();
    report.played = cands.len();
    // State changes per frame, in order; a later change at a frame wins.
    let mut changes: Vec<(i64, State, Option<NoteRef>)> = Vec::new();
    let mut cur = (HAT_NEUTRAL, STICK_CENTER, STICK_CENTER);
    let mut last_release = 0i64;
    // Every press in order (a sustain re-press counts again: the game hears
    // it as another note), for official-song detection.
    let mut presses: Vec<(usize, u8)> = Vec::new();
    for ((c, f), r) in cands.iter().zip(&fingerings).zip(&rel) {
        let m = mods(f, p);
        if m != cur {
            changes.push((c.onset - rules.lead, state_of(0, m), None));
            cur = m;
        }
        let ps = pieces(c.onset, *r, &rules);
        if ps.len() > 1 {
            report.repressed.push(c.index);
        }
        for (s, e) in ps {
            presses.push((c.index, c.pitch));
            let note = NoteRef {
                index: c.index,
                pitch: c.pitch,
                fingering: *f,
            };
            changes.push((s, state_of(button_bit(f.button), m), Some(note)));
            changes.push((e, state_of(0, m), None));
            last_release = e;
        }
    }
    report.songs = detect_songs(&presses, p);
    let end = State {
        flags: STATE_FLAG_END,
        ..NEUTRAL
    };
    let mut events: Vec<TimedState> = Vec::new();
    let mut prev = NEUTRAL;
    for (k, s, note) in changes {
        let t_us = time_of(k + rules.lead, fr);
        if let Some(last) = events.last_mut()
            && last.t_us == t_us
        {
            last.state = s;
            last.note = note;
            prev = s;
            continue;
        }
        if s == prev {
            continue;
        }
        events.push(TimedState {
            t_us,
            state: s,
            note,
        });
        prev = s;
    }
    // Then END. (Equal neighbours cannot appear: a change equal to the
    // state before is skipped above, and same-frame overrides always
    // change the buttons or the modifiers.)
    let end_t = time_of(last_release + rules.lead, fr);
    match events.last_mut() {
        Some(last) if last.t_us == end_t && last.state.buttons == 0 => {
            last.state = end;
            last.note = None;
        }
        _ => events.push(TimedState {
            t_us: if cands.is_empty() { 0 } else { end_t },
            state: end,
            note: None,
        }),
    }
    Compiled {
        timeline: Timeline {
            lead_us: p.start_lead_us(),
            events,
        },
        report,
    }
}
