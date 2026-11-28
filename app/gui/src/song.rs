//! The loaded song as plain data (Story 5.7; UX-DR14, UX-DR15, UX-DR49):
//! no egui. It turns a file's bytes or a bundled example into a compiled
//! song (import → mono → fit → compile, `ocb_core`), picks the likely
//! melody row of a MIDI file, writes the track picker's rows, the banner
//! text and the `song` log lines. File names only, never paths.

use std::sync::Arc;

use ocb_core::pipeline::{self, Compiled, Fit, FitInput};
use ocb_core::profile::Profile;
use ocb_core::score::midi::{self, MidiError, MidiImport};
use ocb_core::score::{Note, Score, text};

/// A bundled public-domain example (owner decision 2026-11-28, UX OQ-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Example {
    pub title: &'static str,
    pub file: &'static str,
    pub text: &'static str,
}

/// The four bundled examples, in chip order.
pub const EXAMPLES: [Example; 4] = [
    Example {
        title: "Ode to Joy",
        file: "ode-to-joy.txt",
        text: include_str!("../../examples/ode-to-joy.txt"),
    },
    Example {
        title: "Greensleeves",
        file: "greensleeves.txt",
        text: include_str!("../../examples/greensleeves.txt"),
    },
    Example {
        title: "Frère Jacques",
        file: "frere-jacques.txt",
        text: include_str!("../../examples/frere-jacques.txt"),
    },
    Example {
        title: "Twinkle Twinkle",
        file: "twinkle-twinkle.txt",
        text: include_str!("../../examples/twinkle-twinkle.txt"),
    },
];

/// Where a song came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongKind {
    Midi,
    Text,
    Example,
}

impl SongKind {
    /// The log value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Midi => "midi",
            Self::Text => "text",
            Self::Example => "example",
        }
    }
}

/// A formats the app does not read (UX-DR49: suggest exporting to MIDI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    MusicXml,
    Abc,
}

/// Why a song could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The MIDI import's reason (Story 5.3).
    Midi(MidiError),
    /// Neither MIDI nor a text score with notes.
    NotSong,
    /// The file was moved or deleted.
    Missing,
    /// Over 16 MiB.
    TooLarge,
    /// The OS refused (not shown verbatim; logged as `read`).
    Unreadable,
    Unsupported(Unsupported),
}

impl LoadError {
    /// The reason after "Couldn't open <file>: " (no final period).
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            Self::Midi(e) => e.to_string(),
            Self::NotSong => "not a MIDI file or score".to_owned(),
            Self::Missing => "the file was moved or deleted".to_owned(),
            Self::TooLarge => "the file is too large".to_owned(),
            Self::Unreadable => "the file can't be read".to_owned(),
            Self::Unsupported(Unsupported::MusicXml) => {
                "MusicXML isn't supported \u{2013} export it to MIDI".to_owned()
            }
            Self::Unsupported(Unsupported::Abc) => {
                "ABC isn't supported \u{2013} export it to MIDI".to_owned()
            }
        }
    }

    /// The log value.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Midi(MidiError::NotMidi) | Self::NotSong => "not_song",
            Self::Midi(MidiError::Damaged) => "damaged",
            Self::Midi(MidiError::NoNotes) => "no_notes",
            Self::Midi(MidiError::TooLong) => "too_long",
            Self::Missing => "missing",
            Self::TooLarge => "too_large",
            Self::Unreadable => "read",
            Self::Unsupported(Unsupported::MusicXml) => "musicxml",
            Self::Unsupported(Unsupported::Abc) => "abc",
        }
    }
}

/// The banner text (UX-DR49): "Couldn't open <file>: <reason>."
#[must_use]
pub fn banner_text(file: &str, error: &LoadError) -> String {
    format!("Couldn\u{2019}t open {file}: {}.", error.reason())
}

/// One track-picker row of a MIDI file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub channel: u8,
    pub notes: usize,
    /// `pipeline::percent_in_range`.
    pub percent: u8,
}

impl Row {
    /// "<name> · ch <N> · <N> notes · <N> % in range" (UX-DR15).
    #[must_use]
    pub fn label(&self) -> String {
        format!(
            "{} \u{b7} ch {} \u{b7} {} notes \u{b7} {} % in range",
            self.name, self.channel, self.notes, self.percent
        )
    }
}

/// A loaded, compiled song.
#[derive(Clone, Debug)]
pub struct Song {
    /// The file name (an example's file name for examples).
    pub file: String,
    pub kind: SongKind,
    /// The score's title, else the track name, else none.
    pub title: Option<String>,
    /// MIDI rows (empty for text scores).
    pub rows: Vec<Row>,
    /// The chosen MIDI row.
    pub track: Option<usize>,
    pub score: Score,
    pub fit: Fit,
    pub compiled: Compiled,
    midi: Option<Arc<MidiImport>>,
}

impl Song {
    /// The song's length: the timeline's last event (µs from START).
    #[must_use]
    pub fn duration_us(&self) -> u64 {
        self.compiled
            .timeline
            .events
            .last()
            .map_or(0, |e| u64::from(e.t_us))
    }

    /// The display name: the title, else the file name.
    #[must_use]
    pub fn display_name(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.file)
    }

    /// The chosen row's label (the track picker's value).
    #[must_use]
    pub fn track_label(&self) -> Option<String> {
        self.track.and_then(|i| self.rows.get(i)).map(Row::label)
    }

    /// This song with MIDI row `i` (recompiled); `None` for a text score or
    /// an index past the rows.
    #[must_use]
    pub fn with_track(&self, i: usize, profile: &Profile) -> Option<Song> {
        let import = self.midi.as_ref()?;
        let score = import.score(i)?;
        let mut song = build(self.file.clone(), self.kind, score, profile);
        song.rows = self.rows.clone();
        song.track = Some(i);
        song.midi = Some(Arc::clone(import));
        Some(song)
    }

    /// `song opened …` (without the kind tag).
    #[must_use]
    pub fn opened_line(&self) -> String {
        format!(
            "opened file=\"{}\" kind={} rows={} track={} notes={} played={} too_short={}",
            clean(&self.file),
            self.kind.as_str(),
            self.rows.len(),
            self.track.map_or_else(|| "-".to_owned(), |t| t.to_string()),
            self.fit.notes.len(),
            self.compiled.report.played,
            self.compiled.report.too_short.len()
        )
    }

    /// `song track …` (without the kind tag).
    #[must_use]
    pub fn track_line(&self) -> String {
        format!(
            "track file=\"{}\" track={}",
            clean(&self.file),
            self.track.map_or_else(|| "-".to_owned(), |t| t.to_string())
        )
    }
}

/// `song error …` (without the kind tag).
#[must_use]
pub fn error_line(file: &str, error: &LoadError) -> String {
    format!("error file=\"{}\" reason={}", clean(file), error.kind())
}

/// A file name for a log line: control characters as spaces, quotes and
/// backslashes escaped.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '"' => "\\\"".to_owned(),
            '\\' => "\\\\".to_owned(),
            c if c.is_control() => " ".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

fn build(file: String, kind: SongKind, score: Score, profile: &Profile) -> Song {
    let line = pipeline::mono(&score.notes);
    let fit = pipeline::fit(
        &line,
        &FitInput {
            score_transpose: score.transpose,
            manual: None,
        },
        profile,
    );
    let compiled = pipeline::compile(&fit, profile);
    Song {
        file,
        kind,
        title: score.title.clone(),
        rows: Vec::new(),
        track: None,
        score,
        fit,
        compiled,
        midi: None,
    }
}

/// The number of notes that overlap another note (the track picker's
/// "least polyphony"). A sweep in start order, O(n log n): a note overlaps
/// an earlier one when it starts before the latest end so far, and a later
/// one when it ends after the next start (review 2026-11-28: a dense file
/// must not stall the loader).
#[must_use]
pub fn polyphony(notes: &[Note]) -> usize {
    let mut sorted: Vec<(u64, u64)> = notes
        .iter()
        .map(|n| (n.start_us, n.start_us.saturating_add(n.duration_us)))
        .collect();
    sorted.sort_unstable();
    let mut count = 0;
    let mut max_end: Option<u64> = None;
    for (i, &(start, end)) in sorted.iter().enumerate() {
        let after_earlier = max_end.is_some_and(|m| start < m);
        let before_later = sorted.get(i + 1).is_some_and(|&(next, _)| end > next);
        if after_earlier || before_later {
            count += 1;
        }
        max_end = Some(max_end.map_or(end, |m| m.max(end)));
    }
    count
}

/// The likely melody row (D3): the most mono notes in range after the auto
/// shift, then the least polyphony, then the first in file order.
#[must_use]
pub fn pick_track(import: &MidiImport, profile: &Profile) -> usize {
    let mut best: Option<(usize, usize, usize)> = None; // (in range, poly, i)
    for (i, t) in import.tracks.iter().enumerate() {
        let line = pipeline::mono(&t.notes);
        let in_range = pipeline::fit(&line, &FitInput::default(), profile)
            .report
            .in_range;
        let poly = polyphony(&t.notes);
        let better = match best {
            None => true,
            Some((r, p, _)) => in_range > r || (in_range == r && poly < p),
        };
        if better {
            best = Some((in_range, poly, i));
        }
    }
    best.map_or(0, |b| b.2)
}

/// An unsupported format, from the file's extension.
fn unsupported(file: &str) -> Option<Unsupported> {
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".musicxml") || lower.ends_with(".mxl") || lower.ends_with(".xml") {
        Some(Unsupported::MusicXml)
    } else if lower.ends_with(".abc") {
        Some(Unsupported::Abc)
    } else {
        None
    }
}

/// Loads a song from a file's bytes: MIDI when the bytes start with
/// `MThd`, an unsupported format by its extension, else a text score with
/// notes (its last valid parse, D7).
pub fn from_bytes(file: &str, bytes: &[u8], profile: &Profile) -> Result<Song, LoadError> {
    if bytes.starts_with(b"MThd") {
        let import = midi::import(bytes).map_err(LoadError::Midi)?;
        let rows: Vec<Row> = import
            .tracks
            .iter()
            .map(|t| Row {
                name: t.name.clone(),
                channel: t.channel,
                notes: t.notes.len(),
                percent: pipeline::percent_in_range(&t.notes, 0, profile),
            })
            .collect();
        let track = pick_track(&import, profile);
        let score = import
            .score(track)
            .ok_or(LoadError::Midi(MidiError::NoNotes))?;
        let mut song = build(file.to_owned(), SongKind::Midi, score, profile);
        song.rows = rows;
        song.track = Some(track);
        song.midi = Some(Arc::new(import));
        return Ok(song);
    }
    if let Some(u) = unsupported(file) {
        return Err(LoadError::Unsupported(u));
    }
    let Ok(source) = std::str::from_utf8(bytes) else {
        return Err(LoadError::NotSong);
    };
    // Notepad's UTF-8 BOM (review 2026-11-28).
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let parsed = text::parse(source);
    if parsed.score.notes.is_empty() {
        return Err(LoadError::NotSong);
    }
    Ok(build(
        file.to_owned(),
        SongKind::Text,
        parsed.score,
        profile,
    ))
}

/// Loads bundled example `e`.
#[must_use]
pub fn example(e: &Example, profile: &Profile) -> Song {
    let parsed = text::parse(e.text);
    let mut score = parsed.score;
    if score.title.is_none() {
        score.title = Some(e.title.to_owned());
    }
    build(e.file.to_owned(), SongKind::Example, score, profile)
}

/// `m:ss` for the header time.
#[must_use]
pub fn clock(us: u64) -> String {
    let s = us / 1_000_000;
    format!("{}:{:02}", s / 60, s % 60)
}
