//! Scores (Story 5.2; CAP-1, FR-01, FR-02): the note model every importer
//! produces, in integer µs from the score start (conventions: integer µs
//! downstream of import). The text score parser is [`text`]; MIDI import
//! ([`midi`], Story 5.3) produces the same notes, one row per track and
//! channel, and each row gives a [`Score`].
//!
//! Pitches are MIDI numbers of the **written** pitch (scientific pitch
//! notation, C4 = 60, A4 = 69). Moving a melody into the ocarina's sounding
//! range is the range fit's job (Story 5.4), not the importer's.

pub mod midi;
pub mod text;

/// The longest valid score: `2^31 − 1` µs (about 35 min), so the timeline's
/// `u32` time limit (AD-15) cannot be reached by a valid score.
pub const MAX_SCORE_US: u64 = (1 << 31) - 1;

/// The most notes and rests a text score may hold.
pub const MAX_EVENTS: usize = 100_000;

/// One note: MIDI pitch, start and duration in µs from the score start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub pitch: u8,
    pub start_us: u64,
    pub duration_us: u64,
}

/// A tempo in force from `at_us` (quarter notes per minute).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempoMark {
    pub at_us: u64,
    pub bpm: u32,
}

/// A parsed melody. The tempo and transpose are reported, never applied a
/// second time: the notes are already in µs at the score's own tempo, and
/// the range fit adds `transpose` to the user's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Score {
    pub title: Option<String>,
    /// The tempo in force at the first note.
    pub tempo_bpm: u32,
    /// Every tempo, the first at 0.
    pub tempos: Vec<TempoMark>,
    pub transpose: i8,
    /// In start order; rests are gaps.
    pub notes: Vec<Note>,
}
