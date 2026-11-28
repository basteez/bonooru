//! MIDI import (Story 5.3, FR-01, CAP-1): a standard MIDI file (format 0,
//! 1 or 2; metrical or SMPTE timing) read with `midly` (alloc only) into
//! the common note model, one row per (track, channel) with notes.
//!
//! - **Tempo:** formats 0 and 1 merge every tempo event into one map by
//!   tick; format 2 gives each track its own. 500 000 µs per quarter (120
//!   bpm) until the first tempo event. Ticks become µs per tempo segment,
//!   from the segment start, so nothing drifts. SMPTE timing has a fixed
//!   tick length and ignores tempo events.
//! - **Notes:** Note On (velocity > 0) to the matching Note Off or Note On
//!   velocity 0 on the same channel and key; a Note On on a sounding key
//!   ends it there and starts a new one; an unmatched Note Off is ignored;
//!   a note still open ends at its track's last event; zero-length notes
//!   are dropped; channel 10 (percussion) is skipped.
//! - **Limits:** at most 16 MiB of input and 100 000 notes.

use std::collections::BTreeMap;
use std::fmt;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use super::{MAX_EVENTS, Note, Score, TempoMark};

/// The largest file read (a hostile file must not allocate without bound).
pub const MAX_MIDI_BYTES: usize = 16 * 1024 * 1024;

/// µs per quarter until the first tempo event (120 bpm).
const DEFAULT_TEMPO_US: u64 = 500_000;

/// The MIDI channel index of percussion (channel 10).
const PERCUSSION: u8 = 9;

/// Why a file cannot be imported. `Display` is the reason Story 5.7 shows
/// in "Couldn't open <file>: <reason>."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiError {
    NotMidi,
    Damaged,
    NoNotes,
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotMidi => "not a MIDI file or score",
            Self::Damaged => "the file is damaged",
            Self::NoNotes => "the MIDI file has no notes",
        })
    }
}

impl std::error::Error for MidiError {}

/// The notes of one channel of one track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiTrack {
    /// The track's name, or "Track N" (1-based).
    pub name: String,
    /// 1–16, as people read it.
    pub channel: u8,
    /// Sorted by start, then pitch.
    pub notes: Vec<Note>,
    /// The tempo map this row was timed with.
    pub tempos: Vec<TempoMark>,
}

/// An imported file: its rows and the global tempo map (format 2: the
/// first track's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiImport {
    pub tracks: Vec<MidiTrack>,
    pub tempos: Vec<TempoMark>,
}

impl MidiImport {
    /// Row `i` as a [`Score`]: title = the track name, the tempo at its
    /// first note (rounded to the nearest bpm), its tempo map, transpose 0.
    #[must_use]
    pub fn score(&self, i: usize) -> Option<Score> {
        let t = self.tracks.get(i)?;
        let first = t.notes.first().map_or(0, |n| n.start_us);
        let tempo_bpm = t
            .tempos
            .iter()
            .rev()
            .find(|m| m.at_us <= first)
            .map_or(120, |m| m.bpm);
        Some(Score {
            title: Some(t.name.clone()),
            tempo_bpm,
            tempos: t.tempos.clone(),
            transpose: 0,
            notes: t.notes.clone(),
        })
    }
}

/// One channel's notes while a track is read: the open notes (key → start
/// tick) and the closed ones (start tick, end tick, key).
#[derive(Debug, Default)]
struct ChannelNotes {
    open: BTreeMap<u8, u64>,
    closed: Vec<(u64, u64, u8)>,
}

/// How ticks become µs.
#[derive(Clone, Debug)]
enum Clock {
    /// Ticks per quarter and the tempo segments `(tick, us, us_per_quarter)`.
    Metrical {
        ppq: u64,
        segments: Vec<(u64, u64, u64)>,
    },
    /// Ticks per second.
    Timecode { per_second: u64 },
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
            let at = u0.saturating_add(span(tick - t0, q0, ppq));
            if tick == t0 {
                segments.pop();
                segments.push((t0, u0, tempo));
            } else {
                segments.push((tick, at, tempo));
            }
        }
        Self::Metrical { ppq, segments }
    }

    fn us(&self, tick: u64) -> u64 {
        match self {
            Self::Metrical { ppq, segments } => {
                let seg = segments
                    .iter()
                    .rev()
                    .find(|s| s.0 <= tick)
                    .copied()
                    .unwrap_or((0, 0, DEFAULT_TEMPO_US));
                seg.1.saturating_add(span(tick - seg.0, seg.2, *ppq))
            }
            Self::Timecode { per_second } => span(tick, 1_000_000, *per_second),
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

/// Imports a standard MIDI file. Never panics.
pub fn import(bytes: &[u8]) -> Result<MidiImport, MidiError> {
    if !bytes.starts_with(b"MThd") {
        return Err(MidiError::NotMidi);
    }
    if bytes.len() > MAX_MIDI_BYTES {
        return Err(MidiError::Damaged);
    }
    let smf = Smf::parse(bytes).map_err(|_| MidiError::Damaged)?;
    // midly (without its `strict` feature) skips unknown chunks and stops
    // quietly at a truncated one: fewer tracks than the header declares
    // means a damaged file.
    let declared = match (bytes.get(10), bytes.get(11)) {
        (Some(&hi), Some(&lo)) => usize::from(u16::from_be_bytes([hi, lo])),
        _ => 0,
    };
    if smf.tracks.len() < declared {
        return Err(MidiError::Damaged);
    }
    // Absolute ticks per event, per track.
    let tracks: Vec<Vec<(u64, TrackEventKind<'_>)>> = smf
        .tracks
        .iter()
        .map(|t| {
            let mut tick = 0u64;
            t.iter()
                .map(|e| {
                    tick = tick.saturating_add(u64::from(e.delta.as_int()));
                    (tick, e.kind)
                })
                .collect()
        })
        .collect();
    let tempo_changes = |t: &[(u64, TrackEventKind<'_>)]| -> Vec<(u64, u64)> {
        t.iter()
            .filter_map(|(tick, k)| match k {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    Some((*tick, u64::from(us.as_int()).max(1)))
                }
                _ => None,
            })
            .collect()
    };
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
                let per_second = u64::from(fps.as_int()) * u64::from(sub);
                if per_second == 0 {
                    return Err(MidiError::Damaged);
                }
                Ok(Clock::Timecode { per_second })
            }
        }
    };
    let per_track = matches!(smf.header.format, midly::Format::Sequential);
    let global = clock_for(tracks.iter().flat_map(|t| tempo_changes(t)).collect())?;
    let global_tempos = match (per_track, tracks.first()) {
        (true, Some(t)) => clock_for(tempo_changes(t))?.tempos(),
        _ => global.tempos(),
    };
    let mut rows = Vec::new();
    let mut total = 0usize;
    for (i, t) in tracks.iter().enumerate() {
        let clock = if per_track {
            clock_for(tempo_changes(t))?
        } else {
            global.clone()
        };
        let name = t
            .iter()
            .find_map(|(_, k)| match k {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                    Some(String::from_utf8_lossy(n).trim().to_owned())
                }
                _ => None,
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Track {}", i + 1));
        let last_tick = t.last().map_or(0, |e| e.0);
        let mut channels: BTreeMap<u8, ChannelNotes> = BTreeMap::new();
        for (tick, k) in t {
            let TrackEventKind::Midi { channel, message } = k else {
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
                    if let Some(start) = open.insert(key, *tick) {
                        closed.push((start, *tick, key));
                    }
                }
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    let key = key.as_int();
                    if let Some(start) = open.remove(&key) {
                        closed.push((start, *tick, key));
                    }
                }
                _ => {}
            }
        }
        for (ch, ChannelNotes { open, mut closed }) in channels {
            for (key, start) in open {
                closed.push((start, last_tick, key));
            }
            let mut notes: Vec<Note> = closed
                .into_iter()
                .filter(|(s, e, _)| e > s)
                .map(|(s, e, key)| {
                    let start_us = clock.us(s);
                    Note {
                        pitch: key,
                        start_us,
                        duration_us: clock.us(e).saturating_sub(start_us),
                    }
                })
                .filter(|n| n.duration_us > 0)
                .collect();
            if notes.is_empty() {
                continue;
            }
            total = total.saturating_add(notes.len());
            if total > MAX_EVENTS {
                return Err(MidiError::Damaged);
            }
            notes.sort_by_key(|n| (n.start_us, n.pitch));
            rows.push(MidiTrack {
                name: name.clone(),
                channel: ch + 1,
                notes,
                tempos: clock.tempos(),
            });
        }
    }
    if rows.is_empty() {
        return Err(MidiError::NoNotes);
    }
    Ok(MidiImport {
        tracks: rows,
        tempos: global_tempos,
    })
}
