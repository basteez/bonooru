//! MIDI import (Story 5.3, FR-01, CAP-1): a standard MIDI file (format 0,
//! 1 or 2; metrical or SMPTE timing) read with `midly` (alloc only) into
//! the common note model, one row per (track, channel) with notes.
//!
//! - **Tempo:** formats 0 and 1 merge every tempo event into one map by
//!   tick; format 2 gives each track its own. 500 000 µs per quarter (120
//!   bpm) until the first tempo event. Ticks become µs per tempo segment,
//!   from the segment start, so nothing drifts. SMPTE timing has a fixed
//!   tick length (29.97 fps exactly for the −29 code), ignores tempo events
//!   and reports a fixed 120 bpm map.
//! - **Notes:** Note On (velocity > 0) to the matching Note Off or Note On
//!   velocity 0 on the same channel and key; a Note On on a sounding key
//!   ends it there and starts a new one (an Off for that key at the same
//!   tick then belongs to the old note and closes nothing); an unmatched
//!   Note Off is ignored; a note still open ends at its track's last event;
//!   zero-length notes are dropped; channel 10 (percussion) is skipped.
//! - **Damaged files:** besides `midly`'s own errors, a file with fewer
//!   tracks than its header declares, a track that does not end with an
//!   End of Track event (cut short, or stopped at a bad event), an invalid
//!   SMPTE code, or a zero division.
//! - **Limits:** at most 16 MiB of input and 100 000 notes and tempo events;
//!   no note may end after `MAX_SCORE_US` (about 35 minutes).

use std::collections::BTreeMap;
use std::fmt;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

use super::{MAX_EVENTS, MAX_SCORE_US, Note, Score, TempoMark};

/// The largest file read (a hostile file must not allocate without bound).
pub const MAX_MIDI_BYTES: usize = 16 * 1024 * 1024;

/// µs per quarter until the first tempo event (120 bpm).
const DEFAULT_TEMPO_US: u64 = 500_000;

/// The MIDI channel index of percussion (channel 10).
const PERCUSSION: u8 = 9;

/// The SMPTE division high bytes the standard defines: −24, −25, −29
/// (29.97 drop-frame) and −30 frames per second.
const SMPTE_CODES: [u8; 4] = [0xE8, 0xE7, 0xE3, 0xE2];

/// Why a file cannot be imported. `Display` is the reason Story 5.7 shows
/// in "Couldn't open <file>: <reason>."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiError {
    NotMidi,
    Damaged,
    NoNotes,
    /// A note ends after `MAX_SCORE_US` (the timeline limit, AD-15).
    TooLong,
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotMidi => "not a MIDI file or score",
            Self::Damaged => "the file is damaged",
            Self::NoNotes => "the MIDI file has no notes",
            Self::TooLong => "the song is longer than 35 minutes",
        })
    }
}

impl std::error::Error for MidiError {}

/// The notes of one channel of one track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiTrack {
    /// The track's first non-blank name, or "Track N" (1-based).
    pub name: String,
    /// The source track's index (0-based).
    pub track: usize,
    /// 1–16, as people read it.
    pub channel: u8,
    /// Sorted by start, then pitch.
    pub notes: Vec<Note>,
}

/// An imported file: its rows and its tempo map, kept once (format 2: the
/// first track's map in `tempos`, every track's in `track_tempos`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiImport {
    pub tracks: Vec<MidiTrack>,
    pub tempos: Vec<TempoMark>,
    /// Format 2 only: the tempo map of each source track (empty otherwise).
    pub track_tempos: Vec<Vec<TempoMark>>,
}

impl MidiImport {
    /// The tempo map a row was timed with.
    fn tempos_of(&self, t: &MidiTrack) -> &[TempoMark] {
        self.track_tempos
            .get(t.track)
            .map_or(&self.tempos, Vec::as_slice)
    }

    /// Row `i` as a [`Score`]: title = the track name, the tempo at its
    /// first note (rounded to the nearest bpm), its tempo map, transpose 0.
    #[must_use]
    pub fn score(&self, i: usize) -> Option<Score> {
        let t = self.tracks.get(i)?;
        let tempos = self.tempos_of(t);
        let first = t.notes.first().map_or(0, |n| n.start_us);
        let tempo_bpm = tempos
            .iter()
            .rev()
            .find(|m| m.at_us <= first)
            .map_or(120, |m| m.bpm);
        Some(Score {
            title: Some(t.name.clone()),
            tempo_bpm,
            tempos: tempos.to_vec(),
            transpose: 0,
            notes: t.notes.clone(),
        })
    }
}

/// How ticks become µs.
#[derive(Clone, Debug)]
enum Clock {
    /// Ticks per quarter and the tempo segments `(tick, us, us_per_quarter)`.
    Metrical {
        ppq: u64,
        segments: Vec<(u64, u64, u64)>,
    },
    /// µs = ticks × `num` / `den`.
    Timecode { num: u64, den: u64 },
}

impl Clock {
    fn metrical(ppq: u64, mut changes: Vec<(u64, u64)>) -> Self {
        // Stable by tick; the last change at a tick wins.
        changes.sort_by_key(|c| c.0);
        let mut segments: Vec<(u64, u64, u64)> = vec![(0, 0, DEFAULT_TEMPO_US)];
        for (tick, tempo) in changes {
            let Some(&(t0, u0, q0)) = segments.last() else {
                continue;
            };
            if tick == t0 {
                segments.pop();
                segments.push((t0, u0, tempo));
            } else {
                let at = u0.saturating_add(span(tick - t0, q0, ppq));
                segments.push((tick, at, tempo));
            }
        }
        Self::Metrical { ppq, segments }
    }

    fn us(&self, tick: u64) -> u64 {
        match self {
            Self::Metrical { ppq, segments } => {
                // The last segment starting at or before `tick` (segments
                // are sorted by tick, the first at 0).
                let i = segments.partition_point(|s| s.0 <= tick);
                let seg = i
                    .checked_sub(1)
                    .and_then(|i| segments.get(i))
                    .copied()
                    .unwrap_or((0, 0, DEFAULT_TEMPO_US));
                seg.1.saturating_add(span(tick - seg.0, seg.2, *ppq))
            }
            Self::Timecode { num, den } => span(tick, *num, *den),
        }
    }

    fn tempos(&self) -> Vec<TempoMark> {
        match self {
            Self::Metrical { segments, .. } => segments
                .iter()
                .map(|&(_, at_us, q)| TempoMark {
                    at_us,
                    bpm: bpm_of(q),
                })
                .collect(),
            Self::Timecode { .. } => vec![TempoMark { at_us: 0, bpm: 120 }],
        }
    }
}

/// `ticks × num / den`, floored, saturating.
fn span(ticks: u64, num: u64, den: u64) -> u64 {
    let v = u128::from(ticks) * u128::from(num) / u128::from(den.max(1));
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// The nearest whole bpm of a tempo in µs per quarter (at least 1).
fn bpm_of(us_per_quarter: u64) -> u32 {
    let q = us_per_quarter.max(1);
    let bpm = (60_000_000 + q / 2) / q;
    u32::try_from(bpm.max(1)).unwrap_or(u32::MAX)
}

/// The tempo changes `(tick, µs per quarter)` of one track.
fn tempo_changes(track: &[TrackEvent<'_>]) -> Vec<(u64, u64)> {
    let mut tick = 0u64;
    let mut out = Vec::new();
    for e in track {
        tick = tick.saturating_add(u64::from(e.delta.as_int()));
        if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = e.kind {
            out.push((tick, u64::from(us.as_int()).max(1)));
        }
    }
    out
}

/// One channel's notes while a track is read: the open notes (key →
/// (start tick, re-triggered at that tick)) and the closed ones (start
/// tick, end tick, key).
#[derive(Debug, Default)]
struct ChannelNotes {
    open: BTreeMap<u8, (u64, bool)>,
    closed: Vec<(u64, u64, u8)>,
}

/// Imports a standard MIDI file. Never panics.
pub fn import(bytes: &[u8]) -> Result<MidiImport, MidiError> {
    if !bytes.starts_with(b"MThd") {
        return Err(MidiError::NotMidi);
    }
    if bytes.len() > MAX_MIDI_BYTES {
        return Err(MidiError::Damaged);
    }
    // An SMPTE division with a code the standard does not define makes
    // midly 0.5.3 negate an `i8::MIN` (a panic in debug builds): refuse it
    // before midly sees it.
    if let Some(&hi) = bytes.get(12)
        && hi & 0x80 != 0
        && !SMPTE_CODES.contains(&hi)
    {
        return Err(MidiError::Damaged);
    }
    let smf = Smf::parse(bytes).map_err(|_| MidiError::Damaged)?;
    // midly (without its `strict` feature) skips unknown chunks, takes the
    // rest of a cut file as a short last chunk and stops a track quietly at
    // a bad event: fewer tracks than declared, or a track that does not end
    // with End of Track, is a damaged file.
    let declared = match (bytes.get(10), bytes.get(11)) {
        (Some(&hi), Some(&lo)) => usize::from(u16::from_be_bytes([hi, lo])),
        _ => 0,
    };
    if smf.tracks.len() < declared {
        return Err(MidiError::Damaged);
    }
    let ends_well = |t: &Vec<TrackEvent<'_>>| {
        matches!(
            t.last().map(|e| e.kind),
            Some(TrackEventKind::Meta(MetaMessage::EndOfTrack))
        )
    };
    if !smf.tracks.iter().all(ends_well) {
        return Err(MidiError::Damaged);
    }
    let clock_for = |changes: Vec<(u64, u64)>| -> Result<Clock, MidiError> {
        match smf.header.timing {
            Timing::Metrical(ppq) => {
                let ppq = u64::from(ppq.as_int());
                if ppq == 0 {
                    return Err(MidiError::Damaged);
                }
                Ok(Clock::metrical(ppq, changes))
            }
            Timing::Timecode(fps, sub) => {
                let sub = u64::from(sub);
                if sub == 0 {
                    return Err(MidiError::Damaged);
                }
                // −29 is 29.97 drop-frame: 30 000 / 1 001 frames per second.
                Ok(match fps.as_int() {
                    29 => Clock::Timecode {
                        num: 1_001_000_000,
                        den: 30_000 * sub,
                    },
                    f => Clock::Timecode {
                        num: 1_000_000,
                        den: u64::from(f) * sub,
                    },
                })
            }
        }
    };
    let per_track = matches!(smf.header.format, midly::Format::Sequential);
    // Tempo events count toward the event cap: a map of a million changes
    // must not be built.
    let mut budget = MAX_EVENTS;
    let mut spend = |n: usize| -> Result<(), MidiError> {
        budget = budget.checked_sub(n).ok_or(MidiError::Damaged)?;
        Ok(())
    };
    let mut track_clocks = Vec::new();
    let global = if per_track {
        for t in &smf.tracks {
            let changes = tempo_changes(t);
            spend(changes.len())?;
            track_clocks.push(clock_for(changes)?);
        }
        match track_clocks.first() {
            Some(c) => c.clone(),
            None => clock_for(Vec::new())?,
        }
    } else {
        let mut changes = Vec::new();
        for t in &smf.tracks {
            let c = tempo_changes(t);
            spend(c.len())?;
            changes.extend(c);
        }
        clock_for(changes)?
    };
    let mut rows = Vec::new();
    for (i, t) in smf.tracks.iter().enumerate() {
        let clock = track_clocks.get(i).unwrap_or(&global);
        let name = t
            .iter()
            .find_map(|e| match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                    Some(String::from_utf8_lossy(n).trim().to_owned()).filter(|n| !n.is_empty())
                }
                _ => None,
            })
            .unwrap_or_else(|| format!("Track {}", i + 1));
        let mut channels: BTreeMap<u8, ChannelNotes> = BTreeMap::new();
        let mut tick = 0u64;
        for e in t {
            tick = tick.saturating_add(u64::from(e.delta.as_int()));
            let TrackEventKind::Midi { channel, message } = e.kind else {
                continue;
            };
            let ch = channel.as_int();
            if ch == PERCUSSION {
                continue;
            }
            let ChannelNotes { open, closed } = channels.entry(ch).or_default();
            match message {
                MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                    let key = key.as_int();
                    let retrigger = if let Some((start, _)) = open.get(&key).copied() {
                        closed.push((start, tick, key));
                        spend(1)?;
                        true
                    } else {
                        false
                    };
                    open.insert(key, (tick, retrigger));
                }
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    let key = key.as_int();
                    match open.get(&key).copied() {
                        // The old note's Off at the re-trigger tick: the new
                        // note keeps sounding.
                        Some((start, true)) if start == tick => {
                            open.insert(key, (start, false));
                        }
                        Some((start, _)) => {
                            open.remove(&key);
                            closed.push((start, tick, key));
                            spend(1)?;
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
        let last_tick = tick;
        for (ch, ChannelNotes { open, mut closed }) in channels {
            for (key, (start, _)) in open {
                closed.push((start, last_tick, key));
                spend(1)?;
            }
            let mut notes = Vec::new();
            for (s, e, key) in closed {
                if e <= s {
                    continue;
                }
                let start_us = clock.us(s);
                let end_us = clock.us(e);
                if end_us > MAX_SCORE_US {
                    return Err(MidiError::TooLong);
                }
                if end_us > start_us {
                    notes.push(Note {
                        pitch: key,
                        start_us,
                        duration_us: end_us - start_us,
                    });
                }
            }
            if notes.is_empty() {
                continue;
            }
            notes.sort_by_key(|n| (n.start_us, n.pitch));
            rows.push(MidiTrack {
                name: name.clone(),
                track: i,
                channel: ch + 1,
                notes,
            });
        }
    }
    if rows.is_empty() {
        return Err(MidiError::NoNotes);
    }
    Ok(MidiImport {
        tracks: rows,
        tempos: global.tempos(),
        track_tempos: track_clocks.iter().map(Clock::tempos).collect(),
    })
}
