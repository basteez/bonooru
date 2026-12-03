//! The Roll view (Story 5.8, UX-DR21): the song as a piano roll on the
//! profile's lanes (B4–F6 for the bundled profile), with a lane header per
//! pitch (note name and fingering), a ruler pinned at the top, note bars,
//! the playhead at the shared cursor, and pan and zoom.
//!
//! The pure part (C.38) is the view math: lane heights, the time ↔ x
//! mapping, the zoom anchor, the clamps, the visible-range search, the
//! ruler ticks, the lane fingerings and the texts. [`show`] draws it.
//!
//! Time is song time (D1): the fit notes' µs, 0 at the score's start.

use std::ops::Range as Span;

use ocb_core::pipeline::{Compiled, FitStatus};
use ocb_core::profile::{Dpad, Fingering, Profile, Range, StickDir};
use ocb_core::score::TempoMark;

use crate::song::Song;

use egui::{Color32, Painter, PointerButton, Rect, Sense, StrokeKind, Ui, pos2, vec2};

use super::paint;
use super::symbols::{self, Symbol};
use super::theme::{
    self,
    components::{
        fold_target as ft, ghost_note as gn, lane as ln, lane_header as lh, leader as ld,
        note_bar as nb, official_song_group as og, official_song_label as ol,
        out_of_range_zone as oz, playhead as ph, ruler as ru,
    },
};

/// The zoom range and default, pt per second (D6; the mock's 2 s = 100 pt).
pub const ZOOM_MIN: f32 = 4.0;
pub const ZOOM_MAX: f32 = 800.0;
pub const ZOOM_DEFAULT: f32 = 50.0;
/// Where a followed playhead lands after a page: this share of the span in
/// from the left edge (Story 5.11).
pub const FOLLOW_LEAD: f64 = 0.1;

/// Ruler ticks closer than this are thinned (D5).
pub const TICK_MIN_GAP: f32 = 6.0;
/// Ruler labels closer than this are thinned (D5).
pub const LABEL_MIN_GAP: f32 = 40.0;
/// The label step before thinning, µs.
pub const LABEL_STEP_US: u64 = 2_000_000;

const US_PER_S: f64 = 1_000_000.0;

/// The Roll's view: zoom, the time at the lane area's left edge and the
/// vertical scroll (D6). Held by `App`, changed by the Roll's input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollView {
    pub px_per_s: f32,
    pub start_us: u64,
    pub scroll_y: f32,
}

impl Default for RollView {
    fn default() -> Self {
        Self {
            px_per_s: ZOOM_DEFAULT,
            start_us: 0,
            scroll_y: 0.0,
        }
    }
}

/// The number of lanes of `range` (19 for B4–F6).
#[must_use]
pub fn lane_count(range: Range) -> usize {
    usize::from(range.high.saturating_sub(range.low)) + 1
}

/// The lane height for a lane area `area_h` tall (AC 5): whole points,
/// `lane-height` when there is room, down to `lane-height-min`.
#[must_use]
pub fn lane_height(area_h: f32, lanes: usize, max: f32, min: f32) -> f32 {
    let n = lanes.max(1) as f32;
    let (lo, hi) = (min.min(max), max.max(min));
    let h = (area_h / n).floor();
    if h.is_nan() { lo } else { h.max(lo).min(hi) }
}

/// The vertical scroll clamped to the lanes' overflow (AC 5).
#[must_use]
pub fn clamp_scroll(scroll: f32, lanes: usize, lane_h: f32, area_h: f32) -> f32 {
    let over = (lanes as f32 * lane_h - area_h).max(0.0);
    if scroll.is_finite() {
        scroll.clamp(0.0, over)
    } else {
        0.0
    }
}

/// The time span the lane area shows, µs.
#[must_use]
pub fn span_us(width: f32, px_per_s: f32) -> u64 {
    let s = f64::from(width.max(0.0)) / f64::from(px_per_s.max(ZOOM_MIN));
    to_us(s * US_PER_S)
}

/// The view's start clamped to `[0, max(0, duration − span)]` (AC 3).
#[must_use]
pub fn clamp_start(start_us: f64, duration_us: u64, span_us: u64) -> u64 {
    let max = duration_us.saturating_sub(span_us);
    to_us(start_us).min(max)
}

/// The x of `t_us`, in points from the lane area's left edge.
#[must_use]
pub fn x_of(t_us: u64, view: &RollView) -> f32 {
    let dt = t_us as f64 - view.start_us as f64;
    (dt / US_PER_S * f64::from(view.px_per_s)) as f32
}

/// The time (µs, may be negative) at `dx` points right of the lane area's
/// left edge.
#[must_use]
pub fn t_of(dx: f32, view: &RollView) -> f64 {
    view.start_us as f64 + f64::from(dx) / f64::from(view.px_per_s.max(ZOOM_MIN)) * US_PER_S
}

/// Zooms by `factor` around `anchor_dx` (points from the lane area's left):
/// the time under the anchor stays under it (AC 3). The start is clamped
/// by the caller.
#[must_use]
pub fn zoom_about(view: &RollView, factor: f32, anchor_dx: f32) -> (f32, f64) {
    let t = t_of(anchor_dx, view);
    let px = if factor.is_finite() && factor > 0.0 {
        (view.px_per_s * factor).clamp(ZOOM_MIN, ZOOM_MAX)
    } else {
        view.px_per_s
    };
    (px, t - f64::from(anchor_dx) / f64::from(px) * US_PER_S)
}

/// µs from a float, saturating at 0 and `u64::MAX`.
fn to_us(v: f64) -> u64 {
    if v.is_nan() || v <= 0.0 {
        0
    } else if v >= u64::MAX as f64 {
        u64::MAX
    } else {
        v.round() as u64
    }
}

/// What a bar shows (Story 5.9 D2): an in-range note is a solid bar, a
/// folded note's proposed place a dashed fold target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarKind {
    #[default]
    Solid,
    Target,
}

/// One drawable note: song time, its lane (0 = top) and pitch; its index
/// in the fit's line, what it shows and whether it belongs to an
/// official-song group (filled ember, Story 5.9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bar {
    pub start_us: u64,
    pub end_us: u64,
    pub lane: usize,
    pub pitch: u8,
    pub fit_index: usize,
    pub kind: BarKind,
    pub ember: bool,
}

/// A song's drawable notes, sorted by start, and the longest one (the
/// visible-range search widens its window by it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bars {
    pub bars: Vec<Bar>,
    pub longest_us: u64,
}

/// The bars of `song`: every fit note with a pitch in `range` (AC 2).
#[must_use]
pub fn bars(song: &Song, range: Range) -> Bars {
    let mut bars: Vec<Bar> = song
        .fit
        .notes
        .iter()
        .filter_map(|n| {
            let p = n.pitch?;
            (range.low..=range.high).contains(&p).then(|| Bar {
                start_us: n.start_us,
                end_us: n.start_us.saturating_add(n.duration_us),
                lane: usize::from(range.high - p),
                pitch: p,
                fit_index: n.index,
                kind: match n.status {
                    FitStatus::Folded { .. } => BarKind::Target,
                    _ => BarKind::Solid,
                },
                ember: false,
            })
        })
        .collect();
    bars.sort_by_key(|b| b.start_us);
    let longest_us = bars
        .iter()
        .map(|b| b.end_us - b.start_us)
        .max()
        .unwrap_or(0);
    Bars { bars, longest_us }
}

/// The candidate bars for `[t0, t1]` (AC 6): two binary searches on start,
/// the left one widened by the longest note, so every bar that overlaps
/// the window is inside the returned index range; the few in it that end
/// before `t0` are skipped by the caller.
#[must_use]
pub fn visible(bars: &Bars, t0: u64, t1: u64) -> Span<usize> {
    window(&bars.bars, |b| b.start_us, bars.longest_us, t0, t1)
}

/// The search behind [`visible`] for any list sorted by start.
fn window<T>(
    items: &[T],
    start: impl Fn(&T) -> u64,
    longest: u64,
    t0: u64,
    t1: u64,
) -> Span<usize> {
    let lo_start = t0.saturating_sub(longest);
    let lo = items.partition_point(|b| start(b) < lo_start);
    let hi = items.partition_point(|b| start(b) <= t1);
    lo..hi.max(lo)
}

/// Which out-of-range zone a ghost sits in (Story 5.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Above,
    Below,
}

/// A note whose shifted pitch lies outside the range, drawn dimmed in its
/// zone (UX-DR23): its time, its zone, its label and its fold target's lane
/// (none when dropped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ghost {
    pub start_us: u64,
    pub end_us: u64,
    pub zone: Zone,
    pub label: Vec<Piece>,
    pub target_lane: Option<usize>,
}

/// A song's ghosts, sorted by start, and the longest one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ghosts {
    pub ghosts: Vec<Ghost>,
    pub longest_us: u64,
}

impl Ghosts {
    /// Whether a zone holds a ghost (open at 30 pt, else 6 pt).
    #[must_use]
    pub fn zones(&self) -> Zones {
        Zones {
            above: self.ghosts.iter().any(|g| g.zone == Zone::Above),
            below: self.ghosts.iter().any(|g| g.zone == Zone::Below),
        }
    }

    /// The ghosts that may overlap `[t0, t1]`.
    #[must_use]
    pub fn visible(&self, t0: u64, t1: u64) -> Span<usize> {
        window(&self.ghosts, |g| g.start_us, self.longest_us, t0, t1)
    }
}

/// Which zones are open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Zones {
    pub above: bool,
    pub below: bool,
}

impl Zones {
    /// The zones' heights (top, bottom): `out-of-range-zone-height` when
    /// open, `out-of-range-zone-collapsed` when empty.
    #[must_use]
    pub fn heights(self) -> (f32, f32) {
        use super::theme::spacing as sp;
        let h = |open: bool| {
            if open {
                sp::OUT_OF_RANGE_ZONE_HEIGHT
            } else {
                sp::OUT_OF_RANGE_ZONE_COLLAPSED
            }
        };
        (h(self.above), h(self.below))
    }
}

/// The ghost label (UX-DR23, D5): "G6 · out of range — proposed: fold to
/// G5", "… — dropped"; no note name for a shifted pitch off the MIDI scale.
#[must_use]
pub fn ghost_label(shifted: i16, target: Option<u8>) -> Vec<Piece> {
    let mut v = match u8::try_from(shifted).ok().filter(|p| *p <= 127) {
        Some(p) => {
            let mut v = name_pieces(p);
            v.push(Piece::Text(" \u{b7} out of range \u{2014} ".to_owned()));
            v
        }
        None => vec![Piece::Text("out of range \u{2014} ".to_owned())],
    };
    match target {
        Some(t) => {
            v.push(Piece::Text("proposed: fold to ".to_owned()));
            v.extend(name_pieces(t));
        }
        None => v.push(Piece::Text("dropped".to_owned())),
    }
    v
}

/// The ghosts of `song` (UX-DR23): every fit note whose shifted pitch lies
/// outside `range`, in the zone on its side.
#[must_use]
pub fn ghosts(song: &Song, range: Range) -> Ghosts {
    let mut ghosts: Vec<Ghost> = song
        .fit
        .notes
        .iter()
        .filter(|n| n.status != FitStatus::InRange)
        .map(|n| {
            let target = match n.status {
                FitStatus::Folded { target } => Some(target),
                _ => None,
            };
            Ghost {
                start_us: n.start_us,
                end_us: n.start_us.saturating_add(n.duration_us),
                zone: if n.shifted > i16::from(range.high) {
                    Zone::Above
                } else {
                    Zone::Below
                },
                label: ghost_label(n.shifted, target),
                target_lane: target
                    .filter(|t| (range.low..=range.high).contains(t))
                    .map(|t| usize::from(range.high - t)),
            }
        })
        .collect();
    ghosts.sort_by_key(|g| g.start_us);
    let longest_us = ghosts
        .iter()
        .map(|g| g.end_us - g.start_us)
        .max()
        .unwrap_or(0);
    Ghosts { ghosts, longest_us }
}

/// An official-song group (UX-DR24): the song's title, its notes' bar
/// indexes (each once) and their span in time and lanes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    pub members: Vec<usize>,
    pub start_us: u64,
    pub end_us: u64,
    pub lane_min: usize,
    pub lane_max: usize,
}

/// The groups of `compiled`'s official-song hits over `bars`, marking the
/// member bars ember. A hit's repeated indexes count once (Story 5.6); a
/// hit with no drawable note is skipped.
#[must_use]
pub fn groups(compiled: &Compiled, bars: &mut Bars) -> Vec<Group> {
    let mut out = Vec::new();
    for hit in &compiled.report.songs {
        let members: Vec<usize> = bars
            .bars
            .iter()
            .enumerate()
            .filter(|(_, b)| hit.notes.contains(&b.fit_index))
            .map(|(i, _)| i)
            .collect();
        let mut span: Option<(u64, u64, usize, usize)> = None;
        for &i in &members {
            if let Some(b) = bars.bars.get_mut(i) {
                b.ember = true;
                span = Some(match span {
                    None => (b.start_us, b.end_us, b.lane, b.lane),
                    Some((s, e, lo, hi)) => (
                        s.min(b.start_us),
                        e.max(b.end_us),
                        lo.min(b.lane),
                        hi.max(b.lane),
                    ),
                });
            }
        }
        if let Some((start_us, end_us, lane_min, lane_max)) = span {
            out.push(Group {
                title: hit.title.clone(),
                members,
                start_us,
                end_us,
                lane_min,
                lane_max,
            });
        }
    }
    merge_overlapping(out)
}

/// Overlapping hits of the same song (Story 5.6 reports every occurrence,
/// so a sequence that repeats its own start overlaps itself) become one
/// group, so washes and tabs never stack (review 2026-11-29).
fn merge_overlapping(mut groups: Vec<Group>) -> Vec<Group> {
    groups.sort_by_key(|g| g.start_us);
    let mut out: Vec<Group> = Vec::new();
    for g in groups {
        match out
            .iter_mut()
            .find(|o| o.title == g.title && g.start_us < o.end_us && o.start_us < g.end_us)
        {
            Some(o) => {
                for m in g.members {
                    if !o.members.contains(&m) {
                        o.members.push(m);
                    }
                }
                o.members.sort_unstable();
                o.start_us = o.start_us.min(g.start_us);
                o.end_us = o.end_us.max(g.end_us);
                o.lane_min = o.lane_min.min(g.lane_min);
                o.lane_max = o.lane_max.max(g.lane_max);
            }
            None => out.push(g),
        }
    }
    out
}

/// The group rect around its notes' union (D6): 5 pt left and right, 7 pt
/// up and down.
#[must_use]
pub fn group_rect(union: Rect) -> Rect {
    use super::theme::components::official_song_group as g;
    Rect::from_min_max(
        pos2(union.left() - g::PAD_X, union.top() - g::PAD_Y),
        pos2(union.right() + g::PAD_X, union.bottom() + g::PAD_Y),
    )
}

/// The label tab's rect for a group (D7): 1 pt above its top-left, or 1 pt
/// under its bottom-left when above would start before `limit_top`.
#[must_use]
pub fn tab_rect(group: Rect, width: f32, limit_top: f32) -> Rect {
    use super::theme::components::official_song_label as t;
    let above = Rect::from_min_size(
        pos2(group.left(), group.top() - t::GAP - t::HEIGHT),
        vec2(width, t::HEIGHT),
    );
    if above.top() >= limit_top {
        above
    } else {
        Rect::from_min_size(
            pos2(group.left(), group.bottom() + t::GAP),
            vec2(width, t::HEIGHT),
        )
    }
}

/// Whether a ghost label starting at `x` is drawn after one that ended at
/// `prev_end` (D4).
#[must_use]
pub fn keep_label(prev_end: Option<f32>, x: f32) -> bool {
    use super::theme::components::ghost_note as gn;
    prev_end.is_none_or(|e| x >= e + gn::LABEL_SKIP_GAP)
}

/// The beat ticks in `[t0, t1]` (AC 2, D5): one per quarter note of the
/// tempo map, every 2nd, 4th, … beat when beats are closer than
/// [`TICK_MIN_GAP`] points. A tempo change restarts the grid at its mark;
/// a tick closer than [`TICK_MIN_GAP`] to the one before it is dropped, so
/// a MIDI tempo ramp (many marks) does not draw a band (review 2026-11-29).
#[must_use]
pub fn beat_ticks(tempos: &[TempoMark], t0: u64, t1: u64, px_per_s: f32) -> Vec<u64> {
    let mut out = Vec::new();
    let first = TempoMark { at_us: 0, bpm: 120 };
    let marks: Vec<TempoMark> = if tempos.first().is_some_and(|m| m.at_us == 0) {
        tempos.to_vec()
    } else {
        std::iter::once(
            tempos
                .first()
                .map_or(first, |m| TempoMark { at_us: 0, ..*m }),
        )
        .chain(tempos.iter().copied())
        .collect()
    };
    for (i, m) in marks.iter().enumerate() {
        let end = marks.get(i + 1).map_or(u64::MAX, |n| n.at_us);
        if end <= t0 || m.at_us > t1 || m.bpm == 0 || end <= m.at_us {
            continue;
        }
        let beat = 60_000_000 / u64::from(m.bpm);
        if beat == 0 {
            continue;
        }
        let beat_px = beat as f64 / US_PER_S * f64::from(px_per_s);
        let mut step = beat;
        let mut k = 1.0;
        while beat_px * k < f64::from(TICK_MIN_GAP) && step < u64::MAX / 2 {
            step *= 2;
            k *= 2.0;
        }
        let from = t0.max(m.at_us);
        let n0 = (from - m.at_us).div_ceil(step);
        let mut t = m.at_us.saturating_add(n0.saturating_mul(step));
        while t <= t1 && t < end {
            let gap = out.last().map_or(f64::INFINITY, |&l: &u64| {
                (t - l) as f64 / US_PER_S * f64::from(px_per_s)
            });
            if gap >= f64::from(TICK_MIN_GAP) {
                out.push(t);
            }
            t = match t.checked_add(step) {
                Some(v) => v,
                None => break,
            };
        }
    }
    out
}

/// The labelled (long) ticks in `[t0, t1]` and their step (AC 2, D5):
/// every 2 s, doubled until labels are [`LABEL_MIN_GAP`] points apart.
#[must_use]
pub fn label_ticks(t0: u64, t1: u64, px_per_s: f32) -> (u64, Vec<u64>) {
    let mut step = LABEL_STEP_US;
    while (step as f64 / US_PER_S * f64::from(px_per_s)) < f64::from(LABEL_MIN_GAP)
        && step < u64::MAX / 2
    {
        step *= 2;
    }
    let mut out = Vec::new();
    let mut t = t0.div_ceil(step).saturating_mul(step);
    while t <= t1 {
        out.push(t);
        t = match t.checked_add(step) {
            Some(v) => v,
            None => break,
        };
    }
    (step, out)
}

/// The fingering each lane shows (D2), indexed by lane (0 = top): the one
/// most presses of that pitch use in the compiled timeline (ties to the
/// earliest in profile order); for a pitch never pressed, the profile's
/// chart fingering, else its first.
#[must_use]
pub fn lane_fingerings(compiled: &Compiled, profile: &Profile) -> Vec<Option<Fingering>> {
    let range = profile.range;
    let mut counts = vec![0usize; profile.fingerings.len()];
    for r in compiled.timeline.events.iter().filter_map(|e| e.note) {
        if let Some(i) = profile.fingerings.iter().position(|f| *f == r.fingering)
            && let Some(c) = counts.get_mut(i)
        {
            *c += 1;
        }
    }
    (0..lane_count(range))
        .map(|lane| {
            let pitch = range.high.checked_sub(u8::try_from(lane).ok()?)?;
            let mut best: Option<(usize, &Fingering)> = None;
            for (i, f) in profile.fingerings.iter().enumerate() {
                let c = counts.get(i).copied().unwrap_or(0);
                if f.pitch == pitch && c > 0 && best.is_none_or(|(b, _)| c > b) {
                    best = Some((c, f));
                }
            }
            best.map(|(_, f)| *f).or_else(|| {
                profile
                    .fingerings_for(pitch)
                    .find(|f| f.chart)
                    .or_else(|| profile.fingerings_for(pitch).next())
                    .copied()
            })
        })
        .collect()
}

/// A piece of a lane header text: plain text or a painted symbol
/// (DESIGN.md:643: ♯ and the arrows are painted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Sharp,
    Up,
    Down,
}

const NAMES: [(&str, bool); 12] = [
    ("C", false),
    ("C", true),
    ("D", false),
    ("D", true),
    ("E", false),
    ("F", false),
    ("F", true),
    ("G", false),
    ("G", true),
    ("A", false),
    ("A", true),
    ("B", false),
];

/// Whether `pitch` is an accidental (a sharp lane).
#[must_use]
pub fn is_accidental(pitch: u8) -> bool {
    NAMES.get(usize::from(pitch % 12)).is_some_and(|n| n.1)
}

fn octave(pitch: u8) -> i16 {
    i16::from(pitch / 12) - 1
}

/// The note name as pieces (C4 = MIDI 60): "D", ♯, "5".
#[must_use]
pub fn name_pieces(pitch: u8) -> Vec<Piece> {
    let (letter, sharp) = NAMES
        .get(usize::from(pitch % 12))
        .copied()
        .unwrap_or(("?", false));
    let mut v = vec![Piece::Text(letter.to_owned())];
    if sharp {
        v.push(Piece::Sharp);
    }
    v.push(Piece::Text(octave(pitch).to_string()));
    v
}

/// The note name as text, "D♯5" (the accessible form).
#[must_use]
pub fn name_text(pitch: u8) -> String {
    pieces_text(&name_pieces(pitch))
}

/// The note name in plain words for AccessKit (a node name has no symbol
/// characters, Story 4.2): "D sharp 5".
#[must_use]
pub fn spoken_name(pitch: u8) -> String {
    let (letter, sharp) = NAMES
        .get(usize::from(pitch % 12))
        .copied()
        .unwrap_or(("?", false));
    if sharp {
        format!("{letter} sharp {}", octave(pitch))
    } else {
        format!("{letter}{}", octave(pitch))
    }
}

/// The fingering as pieces (D2): the button, then `+D↑`/`+D↓`, then
/// `+S↑`/`+S↓` ("X+D↑+S↑").
#[must_use]
pub fn fingering_pieces(f: &Fingering) -> Vec<Piece> {
    let mut v = vec![Piece::Text(format!("{:?}", f.button))];
    match f.dpad {
        Dpad::None => {}
        Dpad::Up => v.extend([Piece::Text("+D".to_owned()), Piece::Up]),
        Dpad::Down => v.extend([Piece::Text("+D".to_owned()), Piece::Down]),
    }
    match f.stick {
        StickDir::None => {}
        StickDir::Up => v.extend([Piece::Text("+S".to_owned()), Piece::Up]),
        StickDir::Down => v.extend([Piece::Text("+S".to_owned()), Piece::Down]),
    }
    v
}

/// Pieces as plain text, with ♯ ↑ ↓.
#[must_use]
pub fn pieces_text(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Text(t) => t.as_str(),
            Piece::Sharp => "\u{266f}",
            Piece::Up => "\u{2191}",
            Piece::Down => "\u{2193}",
        })
        .collect()
}

/// The Canvas node's name (AC 7): "Roll view, 42 notes, B4 to F6", the
/// pitches in plain words ("D sharp 5").
#[must_use]
pub fn summary(bars: &Bars) -> String {
    let n = bars.bars.len();
    let noun = if n == 1 { "note" } else { "notes" };
    let lo = bars.bars.iter().map(|b| b.pitch).min();
    let hi = bars.bars.iter().map(|b| b.pitch).max();
    match (lo, hi) {
        (Some(lo), Some(hi)) => format!(
            "Roll view, {n} {noun}, {} to {}",
            spoken_name(lo),
            spoken_name(hi)
        ),
        _ => format!("Roll view, {n} {noun}"),
    }
}

/// The Canvas name with the Story 5.9 counts (AC 5): ", N out of range"
/// and ", N official-song sequences" when not zero.
#[must_use]
pub fn summary_full(bars: &Bars, out_of_range: usize, songs: usize) -> String {
    let mut s = summary(bars);
    if out_of_range > 0 {
        s.push_str(&format!(", {out_of_range} out of range"));
    }
    if songs > 0 {
        let noun = if songs == 1 { "sequence" } else { "sequences" };
        s.push_str(&format!(", {songs} official-song {noun}"));
    }
    s
}

/// What the Roll needs of a song, computed once per song (Story 5.8
/// performance notes): the bars, the lane fingerings, the AccessKit name,
/// the lanes, the tempo map and the length.
#[derive(Clone, Debug)]
pub struct RollSong {
    pub bars: Bars,
    /// The out-of-range notes (Story 5.9).
    pub ghosts: Ghosts,
    /// The official-song groups (Story 5.9).
    pub groups: Vec<Group>,
    pub fingerings: Vec<Option<Fingering>>,
    pub summary: String,
    pub range: Range,
    pub tempos: Vec<TempoMark>,
    pub duration_us: u64,
}

impl RollSong {
    /// The Roll's data for `song` compiled with `profile`.
    #[must_use]
    pub fn new(song: &Song, profile: &Profile) -> Self {
        let mut bars = bars(song, profile.range);
        let groups = groups(&song.compiled, &mut bars);
        let ghosts = ghosts(song, profile.range);
        let summary = summary_full(&bars, ghosts.ghosts.len(), groups.len());
        let bars_end = bars
            .bars
            .iter()
            .map(|b| b.end_us)
            .chain(ghosts.ghosts.iter().map(|g| g.end_us))
            .max()
            .unwrap_or(0);
        Self {
            ghosts,
            groups,
            fingerings: lane_fingerings(&song.compiled, profile),
            summary,
            bars,
            range: profile.range,
            tempos: song.score.tempos.clone(),
            // The longer of the timeline and the last bar: notes the
            // compile drops (too short, past the limit) stay reachable
            // (review 2026-11-29).
            duration_us: song.duration_us().max(bars_end),
        }
    }
}

/// What the Roll reports for the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RollOutput {
    /// The view after this frame's pan and zoom.
    pub view: RollView,
    /// A ruler click set the cursor here (song µs).
    pub cursor: Option<u64>,
    /// The note bars drawn this frame (AC 6).
    pub drawn: usize,
    /// The ghosts drawn this frame (Story 5.9).
    pub ghosts: usize,
}

/// Fixed line heights (whole points, at least every galley's height at
/// pixel densities 1–2, G.30), so nothing moves with the density (G.1).
pub mod heights {
    /// `lane-name` (12 pt / 700).
    pub const NAME: f32 = 17.0;
    /// `lane-fingering` (10.5 pt) and the corner label.
    pub const FINGERING: f32 = 15.0;
    /// `ruler` (10.5 pt).
    pub const RULER: f32 = 15.0;
    /// A ghost's label (11 pt / 600, Story 5.9).
    pub const GHOST_LABEL: f32 = 16.0;
    /// An official-song tab's label (`note-label` 11.5 pt / 700).
    pub const TAB_LABEL: f32 = 16.0;
}

/// The parts of the Roll's body: the ruler (its corner over the headers),
/// the headers' column and the lane area, and the lane height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub ruler: Rect,
    pub corner: Rect,
    pub headers: Rect,
    /// The scrolling area right of the headers: top zone, lanes, bottom
    /// zone.
    pub lanes: Rect,
    pub lane_h: f32,
    /// The out-of-range zones' heights (Story 5.9).
    pub top_zone: f32,
    pub bottom_zone: f32,
}

impl Layout {
    /// The top of `lane` (0 = the top lane) at vertical scroll `scroll`.
    #[must_use]
    pub fn lane_top(&self, lane: usize, scroll: f32) -> f32 {
        self.lanes.top() + self.top_zone + lane as f32 * self.lane_h - scroll
    }

    /// The height the lanes get: the area minus the two zones.
    #[must_use]
    pub fn lanes_area(&self) -> f32 {
        (self.lanes.height() - self.top_zone - self.bottom_zone).max(0.0)
    }
}

/// The Roll's layout in `body` (the card under its header) for `lanes`
/// lanes and the open `zones` (AC 2, AC 5; Story 5.9 AC 3).
#[must_use]
pub fn layout(body: Rect, lanes: usize, zones: Zones) -> Layout {
    let (top_zone, bottom_zone) = zones.heights();
    use super::theme::spacing as sp;
    let ruler_h = sp::RULER_HEIGHT.min(body.height());
    let header_w = sp::LANE_HEADER_WIDTH.min(body.width());
    let ruler = Rect::from_min_max(body.min, pos2(body.right(), body.top() + ruler_h));
    let corner = Rect::from_min_max(ruler.min, pos2(body.left() + header_w, ruler.bottom()));
    let headers = Rect::from_min_max(
        pos2(body.left(), ruler.bottom()),
        pos2(corner.right(), body.bottom()),
    );
    let lanes_rect = Rect::from_min_max(pos2(corner.right(), ruler.bottom()), body.max);
    Layout {
        ruler,
        corner,
        headers,
        lanes: lanes_rect,
        lane_h: lane_height(
            (lanes_rect.height() - top_zone - bottom_zone).max(0.0),
            lanes,
            sp::LANE_HEIGHT,
            sp::LANE_HEIGHT_MIN,
        ),
        top_zone,
        bottom_zone,
    }
}

/// Draws the Roll over `body` and applies this frame's pan, zoom and ruler
/// click (AC 2–7). One AccessKit node, `Role::Canvas`, not focusable.
pub fn show(
    ui: &mut Ui,
    body: Rect,
    song: &RollSong,
    view: RollView,
    cursor_us: u64,
) -> RollOutput {
    show_with_playhead(ui, body, song, view, cursor_us, None)
}

/// [`show`] while the preview plays (Story 5.11): the playhead is drawn at
/// `playhead_us` instead of the cursor, and the view follows it: when it
/// leaves the visible span, the view pages so it sits 10 % in from the
/// left edge.
pub fn show_with_playhead(
    ui: &mut Ui,
    body: Rect,
    song: &RollSong,
    view: RollView,
    cursor_us: u64,
    playhead_us: Option<u64>,
) -> RollOutput {
    let n = lane_count(song.range);
    let lay = layout(body, n, song.ghosts.zones());
    let mut view = view;
    if !view.px_per_s.is_finite() {
        view.px_per_s = ZOOM_DEFAULT;
    }
    view.px_per_s = view.px_per_s.clamp(ZOOM_MIN, ZOOM_MAX);
    // Not focusable (D3): the click and drag senses only.
    let resp = ui.allocate_rect(body, Sense::CLICK | Sense::DRAG);
    let summary = song.summary.clone();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, &summary));
    let mut cursor = None;
    if resp.hovered() {
        let (scroll, zoom, ptr) = ui.input(|i| {
            (
                i.smooth_scroll_delta(),
                i.zoom_delta(),
                i.pointer.hover_pos(),
            )
        });
        if zoom != 1.0 {
            let anchor = ptr.map_or(0.0, |p| (p.x - lay.lanes.left()).max(0.0));
            let (px, start) = zoom_about(&view, zoom, anchor);
            view.px_per_s = px;
            view.start_us = clamp_start(start, song.duration_us, span_us(lay.lanes.width(), px));
        }
        if scroll.x != 0.0 {
            let start =
                view.start_us as f64 - f64::from(scroll.x) / f64::from(view.px_per_s) * US_PER_S;
            view.start_us = clamp_start(
                start,
                song.duration_us,
                span_us(lay.lanes.width(), view.px_per_s),
            );
        }
        if scroll.y != 0.0 {
            view.scroll_y -= scroll.y;
        }
    }
    if resp.dragged_by(PointerButton::Middle) {
        let d = resp.drag_delta();
        let start = view.start_us as f64 - f64::from(d.x) / f64::from(view.px_per_s) * US_PER_S;
        view.start_us = clamp_start(
            start,
            song.duration_us,
            span_us(lay.lanes.width(), view.px_per_s),
        );
        view.scroll_y -= d.y;
    }
    view.scroll_y = clamp_scroll(view.scroll_y, n, lay.lane_h, lay.lanes_area());
    let span = span_us(lay.lanes.width(), view.px_per_s);
    view.start_us = clamp_start(view.start_us as f64, song.duration_us, span);
    if resp.clicked_by(PointerButton::Primary)
        && let Some(p) = resp.interact_pointer_pos()
        && p.y < lay.ruler.bottom()
        && p.x >= lay.lanes.left()
    {
        let t = to_us(t_of(p.x - lay.lanes.left(), &view)).min(song.duration_us);
        cursor = Some(t);
    }
    // The view follows the playhead, after the click (which maps to the
    // view the user saw) and not in a frame where the user moved the view.
    let moved = (resp.hovered()
        && ui.input(|i| i.smooth_scroll_delta() != egui::Vec2::ZERO || i.zoom_delta() != 1.0))
        || resp.dragged_by(PointerButton::Middle);
    if let Some(p) = playhead_us
        && !moved
        && (p < view.start_us || p >= view.start_us.saturating_add(span))
    {
        view.start_us = clamp_start(p as f64 - span as f64 * FOLLOW_LEAD, song.duration_us, span);
    }
    let cursor_now = playhead_us
        .or(cursor)
        .unwrap_or(cursor_us)
        .min(song.duration_us);
    let (drawn, ghosts) = paint_roll(ui, &lay, song, &view, n, cursor_now);
    RollOutput {
        view,
        cursor,
        drawn,
        ghosts,
    }
}

fn clipped(ui: &Ui, rect: Rect) -> Painter {
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()))
}

fn paint_roll(
    ui: &Ui,
    lay: &Layout,
    song: &RollSong,
    view: &RollView,
    n: usize,
    cursor_us: u64,
) -> (usize, usize) {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let lane_top = |lane: usize| lay.lane_top(lane, view.scroll_y);
    let lanes_bottom = lane_top(n).min(lay.lanes.bottom());
    let lanes_top = lane_top(0).max(lay.lanes.top());
    let t0 = view.start_us;
    let t1 = t0.saturating_add(span_us(lay.lanes.width(), view.px_per_s));
    let x = |t: u64| lay.lanes.left() + x_of(t, view);
    let lanes_p = clipped(ui, lay.lanes);
    let head_p = clipped(ui, lay.headers);
    // The out-of-range zones (Story 5.9), over the headers and the lanes.
    let zones = song.ghosts.zones();
    let top_zone = Rect::from_min_max(
        pos2(lay.headers.left(), lay.lanes.top() - view.scroll_y),
        pos2(lay.lanes.right(), lane_top(0)),
    );
    let bottom_zone = Rect::from_min_max(
        pos2(lay.headers.left(), lane_top(n)),
        pos2(lay.lanes.right(), lane_top(n) + lay.bottom_zone),
    );
    let zone_p = clipped(
        ui,
        Rect::from_min_max(pos2(lay.headers.left(), lay.lanes.top()), lay.lanes.max),
    );
    let divider = paint::stroke(oz::DIVIDER, oz::DIVIDER_COLOR, ppp);
    for (rect, open, edge, word, pitch) in [
        (
            top_zone,
            zones.above,
            top_zone.bottom() - 0.5,
            "above ",
            song.range.high,
        ),
        (
            bottom_zone,
            zones.below,
            bottom_zone.top() + 0.5,
            "below ",
            song.range.low,
        ),
    ] {
        zone_p.rect_filled(rect, 0, oz::FILL);
        zone_p.extend(egui::Shape::dashed_line(
            &[pos2(rect.left(), edge), pos2(rect.right(), edge)],
            divider,
            oz::DIVIDER_DASH,
            oz::DIVIDER_GAP,
        ));
        if open {
            let mut pieces = vec![Piece::Text(word.to_owned())];
            pieces.extend(name_pieces(pitch));
            paint_pieces(
                &head_p,
                pos2(
                    rect.left() + oz::LABEL_X,
                    rect.center().y - heights::FINGERING / 2.0,
                ),
                &pieces,
                &theme::LANE_FINGERING,
                oz::LABEL,
                ppp,
            );
        }
    }
    // Lanes and their separators.
    for lane in 0..n {
        let top = lane_top(lane);
        if top > lay.lanes.bottom() || top + lay.lane_h < lay.lanes.top() {
            continue;
        }
        let pitch = song
            .range
            .high
            .saturating_sub(u8::try_from(lane).unwrap_or(u8::MAX));
        let fill = if is_accidental(pitch) {
            ln::FILL_ACCIDENTAL
        } else {
            ln::FILL
        };
        lanes_p.rect_filled(
            Rect::from_min_size(
                pos2(lay.lanes.left(), top),
                vec2(lay.lanes.width(), lay.lane_h),
            ),
            0,
            fill,
        );
        if lane > 0 {
            lanes_p.line_segment(
                [pos2(lay.lanes.left(), top), pos2(lay.lanes.right(), top)],
                paint::stroke(ln::SEPARATOR, ln::SEPARATOR_COLOR, ppp),
            );
        }
    }
    // The beat grid.
    let beats = beat_ticks(&song.tempos, t0, t1, view.px_per_s);
    let grid = paint::stroke(1.0, ru::GRID.gamma_multiply(ru::GRID_OPACITY), ppp);
    for &b in &beats {
        let bx = x(b).round() + 0.5;
        lanes_p.line_segment([pos2(bx, lanes_top), pos2(bx, lanes_bottom)], grid);
    }
    let bar_h = (lay.lane_h - 2.0 * nb::MARGIN_Y).max(1.0);
    let bar_rect = |b: &Bar| {
        let top = lane_top(b.lane) + nb::MARGIN_Y;
        let x0 = x(b.start_us) + nb::INSET_X;
        let x1 = (x(b.end_us) - nb::INSET_X).max(x0 + nb::MIN_WIDTH);
        Rect::from_min_max(pos2(x0, top), pos2(x1, top + bar_h))
    };
    // The official-song groups, under the bars (Story 5.9).
    let group_rects: Vec<(Rect, &Group)> = song
        .groups
        .iter()
        .filter_map(|g| {
            let union = g
                .members
                .iter()
                .filter_map(|&i| song.bars.bars.get(i))
                .map(bar_rect)
                .reduce(|a, b| a.union(b))?;
            Some((group_rect(union), g))
        })
        .collect();
    for (r, _) in &group_rects {
        lanes_p.rect_filled(*r, theme::corner(og::RADIUS), og::FILL);
        paint::paint_dashed_rect(
            &lanes_p,
            *r,
            og::RADIUS,
            paint::stroke(og::BORDER, og::BORDER_COLOR, ppp),
            og::DASH,
            og::DASH_GAP,
        );
    }
    // The note bars and fold targets.
    let mut drawn = 0;
    let border = paint::stroke(nb::BORDER, nb::BORDER_COLOR, ppp);
    let target_stroke = paint::stroke(ft::BORDER, ft::BORDER_COLOR, ppp);
    for bar in song
        .bars
        .bars
        .get(visible(&song.bars, t0, t1))
        .unwrap_or(&[])
    {
        if bar.end_us < t0 {
            continue;
        }
        let r = bar_rect(bar);
        if r.top() > lay.lanes.bottom() || r.bottom() < lay.lanes.top() {
            continue;
        }
        match bar.kind {
            BarKind::Solid => {
                let fill = if bar.ember { og::NOTE_FILL } else { nb::FILL };
                lanes_p.add(egui::epaint::RectShape::new(
                    r,
                    theme::corner(nb::RADIUS),
                    fill,
                    border,
                    StrokeKind::Inside,
                ));
            }
            BarKind::Target => {
                if bar.ember {
                    lanes_p.rect_filled(r, theme::corner(ft::RADIUS), og::NOTE_FILL);
                }
                outline(
                    &lanes_p,
                    r,
                    ft::RADIUS,
                    target_stroke,
                    ft::DASH,
                    ft::DASH_GAP,
                );
            }
        }
        drawn += 1;
    }
    // The ghosts, their leaders and labels (Story 5.9).
    let mut ghosts_drawn = 0;
    let ghost_stroke = paint::stroke(gn::BORDER, gn::BORDER_COLOR, ppp);
    let leader = paint::stroke(ld::WIDTH, ld::COLOR.gamma_multiply(ld::OPACITY), ppp);
    let mut label_end: [Option<f32>; 2] = [None, None];
    let mut leader_x: [Option<f32>; 2] = [None, None];
    let mut labels: Vec<(&Ghost, Rect)> = Vec::new();
    for g in song
        .ghosts
        .ghosts
        .get(song.ghosts.visible(t0, t1))
        .unwrap_or(&[])
    {
        if g.end_us < t0 {
            continue;
        }
        let top = match g.zone {
            Zone::Above => top_zone.top() + gn::INSET_Y,
            Zone::Below => bottom_zone.bottom() - gn::INSET_Y - gn::HEIGHT,
        };
        let x0 = x(g.start_us) + nb::INSET_X;
        let x1 = (x(g.end_us) - nb::INSET_X).max(x0 + nb::MIN_WIDTH);
        let r = Rect::from_min_max(pos2(x0, top), pos2(x1, top + gn::HEIGHT));
        lanes_p.rect_filled(r, theme::corner(gn::RADIUS), gn::FILL);
        outline(
            &lanes_p,
            r,
            gn::RADIUS,
            ghost_stroke,
            gn::DASH,
            gn::DASH_GAP,
        );
        let zone_slot = usize::from(g.zone == Zone::Below);
        if let Some(lane) = g.target_lane
            && leader_x
                .get(zone_slot)
                .copied()
                .flatten()
                .is_none_or(|lx| r.center().x >= lx + LEADER_MIN_GAP)
        {
            if let Some(lx) = leader_x.get_mut(zone_slot) {
                *lx = Some(r.center().x);
            }
            let t_top = lane_top(lane) + nb::MARGIN_Y;
            let (a, b) = match g.zone {
                Zone::Above => (r.bottom(), t_top),
                Zone::Below => (r.top(), t_top + bar_h),
            };
            lanes_p.extend(egui::Shape::dashed_line(
                &[pos2(r.center().x, a), pos2(r.center().x, b)],
                leader,
                ld::DASH,
                ld::DASH_GAP,
            ));
        }
        labels.push((g, r));
        ghosts_drawn += 1;
    }
    // The labels after every ghost, so no ghost covers a label
    // (review 2026-11-29).
    for (g, r) in labels {
        let slot = usize::from(g.zone == Zone::Below);
        let lx = r.right() + gn::LABEL_GAP;
        let prev = label_end.get(slot).copied().flatten();
        if keep_label(prev, lx) {
            let w = pieces_width(&ctx, &g.label, &theme::GHOST_LABEL);
            paint_pieces(
                &lanes_p,
                pos2(lx, r.center().y - heights::GHOST_LABEL / 2.0),
                &g.label,
                &theme::GHOST_LABEL,
                gn::LABEL_COLOR,
                ppp,
            );
            if let Some(e) = label_end.get_mut(slot) {
                *e = Some(lx + w);
            }
        }
    }
    // The groups' label tabs, over the bars.
    let mut tabs: Vec<Rect> = Vec::new();
    for (r, g) in &group_rects {
        let text = format!("Triggers {}", g.title);
        let galley = paint::layout_line(&ctx, &theme::NOTE_LABEL, &text, ol::FG);
        let w = galley.rect.width().ceil() + 2.0 * ol::PADDING_X;
        let mut tab = tab_rect(*r, w, lane_top(0));
        // A group that starts left of the view keeps its tab in sight
        // while any of it shows (review 2026-11-29).
        if tab.left() < lay.lanes.left() && r.right() > lay.lanes.left() {
            tab = tab.translate(vec2(
                (lay.lanes.left() - tab.left())
                    .min(r.right() - tab.right())
                    .max(0.0),
                0.0,
            ));
        }
        // A tab that would overprint an earlier one is skipped, as labels
        // are (review 2026-11-29).
        if tabs.iter().any(|t| t.intersects(tab)) {
            continue;
        }
        tabs.push(tab);
        lanes_p.rect_filled(tab, theme::corner(ol::RADIUS), ol::FILL);
        lanes_p.galley(
            pos2(
                tab.left() + ol::PADDING_X,
                tab.center().y - heights::TAB_LABEL / 2.0,
            ),
            galley,
            ol::FG,
        );
    }
    // The lane headers.
    for lane in 0..n {
        let top = lane_top(lane);
        if top > lay.headers.bottom() || top + lay.lane_h < lay.headers.top() {
            continue;
        }
        let pitch = song
            .range
            .high
            .saturating_sub(u8::try_from(lane).unwrap_or(u8::MAX));
        let fill = if is_accidental(pitch) {
            lh::FILL_ACCIDENTAL
        } else {
            lh::FILL
        };
        let row = Rect::from_min_size(
            pos2(lay.headers.left(), top),
            vec2(lay.headers.width(), lay.lane_h),
        );
        head_p.rect_filled(row, 0, fill);
        let cy = row.center().y;
        paint_pieces(
            &head_p,
            pos2(row.left() + lh::NAME_X, cy - heights::NAME / 2.0),
            &name_pieces(pitch),
            &theme::LANE_NAME,
            lh::NAME_COLOR,
            ppp,
        );
        if let Some(f) = song.fingerings.get(lane).copied().flatten() {
            let pieces = fingering_pieces(&f);
            let w = pieces_width(&ctx, &pieces, &theme::LANE_FINGERING);
            paint_pieces(
                &head_p,
                pos2(
                    row.right() - lh::FINGERING_RIGHT - w,
                    cy - heights::FINGERING / 2.0,
                ),
                &pieces,
                &theme::LANE_FINGERING,
                lh::FINGERING_COLOR,
                ppp,
            );
        }
    }
    // The ruler: corner, fill, ticks, labels.
    let p = ui.painter();
    p.rect_filled(lay.corner, 0, ru::CORNER_FILL);
    let corner_label = paint::layout_line(
        &ctx,
        &theme::LANE_FINGERING,
        ru::CORNER_LABEL,
        ru::CORNER_LABEL_COLOR,
    );
    clipped(ui, lay.corner).galley(
        pos2(
            lay.corner.left() + ru::CORNER_LABEL_X,
            lay.corner.center().y - heights::FINGERING / 2.0,
        ),
        corner_label,
        ru::CORNER_LABEL_COLOR,
    );
    let ruler_lanes = Rect::from_min_max(pos2(lay.lanes.left(), lay.ruler.top()), lay.ruler.max);
    let ruler_p = clipped(ui, ruler_lanes);
    ruler_p.rect_filled(ruler_lanes, 0, ru::FILL);
    let beat_stroke = paint::stroke(1.0, ru::TICK.gamma_multiply(ru::BEAT_OPACITY), ppp);
    for &b in &beats {
        let bx = x(b).round() + 0.5;
        ruler_p.line_segment(
            [
                pos2(bx, ruler_lanes.bottom() - ru::BEAT_TICK),
                pos2(bx, ruler_lanes.bottom()),
            ],
            beat_stroke,
        );
    }
    let long = paint::stroke(1.0, ru::TICK, ppp);
    let (_, labels) = label_ticks(t0, t1, view.px_per_s);
    for &l in &labels {
        let lx = x(l).round() + 0.5;
        ruler_p.line_segment(
            [
                pos2(lx, ruler_lanes.bottom() - ru::LONG_TICK),
                pos2(lx, ruler_lanes.bottom()),
            ],
            long,
        );
        let g = paint::layout_line(&ctx, &theme::RULER, &crate::song::clock(l), ru::TICK);
        ruler_p.galley(
            pos2(lx + ru::LABEL_X, ruler_lanes.top() + ru::LABEL_TOP),
            g,
            ru::TICK,
        );
    }
    // The playhead at the cursor.
    let cx = x(cursor_us);
    if cx >= lay.lanes.left() - ph::HANDLE_WIDTH && cx <= lay.lanes.right() + ph::HANDLE_WIDTH {
        lanes_p.line_segment(
            [
                pos2(cx, lay.lanes.top()),
                pos2(cx, (lane_top(n) + lay.bottom_zone).min(lay.lanes.bottom())),
            ],
            paint::stroke(ph::WIDTH, ph::COLOR, ppp),
        );
        let hw = ph::HANDLE_WIDTH / 2.0;
        let (top, bottom) = (ruler_lanes.top() + 4.0, ruler_lanes.bottom());
        let _ = paint::fill_convex(
            &ruler_p,
            vec![
                pos2(cx - hw, top),
                pos2(cx + hw, top),
                pos2(cx + hw, bottom - hw),
                pos2(cx, bottom),
                pos2(cx - hw, bottom - hw),
            ],
            ph::COLOR,
            egui::Stroke::NONE,
        );
    }
    (drawn, ghosts_drawn)
}

/// A dashed outline, or a plain one when `r` is too narrow for the dashes
/// to read (Story 5.9 D8: at a far zoom-out hundreds of dashed outlines
/// would cost a frame).
fn outline(painter: &Painter, r: Rect, radius: f32, stroke: egui::Stroke, dash: f32, gap: f32) {
    if r.width() < DASH_MIN_WIDTH {
        painter.rect_stroke(r, theme::corner(radius), stroke, StrokeKind::Inside);
    } else {
        paint::paint_dashed_rect(painter, r, radius, stroke, dash, gap);
    }
}

/// Below this width an outline is drawn plain (D8).
pub const DASH_MIN_WIDTH: f32 = 6.0;
/// A leader closer than this to the previous one is skipped (D8).
pub const LEADER_MIN_GAP: f32 = 3.0;

/// The box a symbol takes in a line of `style` text: the symbol's height
/// is 85 % of the font size, its width from the symbol's aspect.
fn symbol_size(piece: &Piece, style: &theme::TypeStyle) -> egui::Vec2 {
    let h = style.size * 0.85;
    let aspect = match piece {
        Piece::Sharp => 12.0 / 14.0,
        _ => 10.0 / 14.0,
    };
    vec2((h * aspect).ceil(), h)
}

/// The width of `pieces` in `style`.
#[must_use]
pub fn pieces_width(ctx: &egui::Context, pieces: &[Piece], style: &theme::TypeStyle) -> f32 {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Text(t) => paint::layout_line(ctx, style, t, Color32::BLACK)
                .rect
                .width()
                .ceil(),
            other => symbol_size(other, style).x + 1.0,
        })
        .sum()
}

/// Paints `pieces` from `pos` (top-left of a line of `style`): text as
/// galleys, ♯ and the arrows as painted symbols.
pub(crate) fn paint_pieces(
    painter: &Painter,
    pos: egui::Pos2,
    pieces: &[Piece],
    style: &theme::TypeStyle,
    color: Color32,
    ppp: f32,
) {
    let ctx = painter.ctx().clone();
    let mut x = pos.x;
    for piece in pieces {
        match piece {
            Piece::Text(t) => {
                let g = paint::layout_line(&ctx, style, t, color);
                let w = g.rect.width().ceil();
                painter.galley(pos2(x, pos.y), g, color);
                x += w;
            }
            other => {
                let s = symbol_size(other, style);
                let sym = match other {
                    Piece::Sharp => Symbol::Sharp,
                    Piece::Down => Symbol::ArrowDown,
                    _ => Symbol::ArrowUp,
                };
                // Centred on the text's own line box, as the galleys sit.
                let line = paint::layout_line(&ctx, style, "0", color).rect.height();
                let top = pos.y + (line - s.y) / 2.0;
                symbols::paint_symbol(
                    painter,
                    Rect::from_min_size(pos2(x + 0.5, top), s),
                    sym,
                    color,
                    ppp,
                );
                x += s.x + 1.0;
            }
        }
    }
}
