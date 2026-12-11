//! The loaded song as plain data (Story 5.7; UX-DR14, UX-DR15, UX-DR49):
//! no egui. It turns a file's bytes or a bundled example into a compiled
//! song (import → mono → fit → compile, `ocb_core`), picks the likely
//! melody row of a MIDI file, writes the track picker's rows, the banner
//! text and the `song` log lines. File names only, never paths.

use std::sync::Arc;

use ocb_core::pipeline::{self, Compiled, Fit, FitInput, FitStatus};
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
    /// The score as played: `base` with the tempo scaling applied.
    pub score: Score,
    /// The score as imported, before the tempo scaling (Story 5.10 D1).
    pub base: Score,
    /// Transpose and tempo (Story 5.10).
    pub settings: Settings,
    pub fit: Fit,
    pub compiled: Compiled,
    /// The text score's parser errors (Story 6.2 D5): Play stays off while
    /// any; 0 for MIDI and the examples.
    pub score_errors: usize,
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
        // A track change keeps the transpose and the tempo (Story 5.10).
        let mut song = build_with(self.file.clone(), self.kind, score, self.settings, profile);
        song.rows = self.rows.clone();
        song.track = Some(i);
        song.midi = Some(Arc::clone(import));
        song.score_errors = self.score_errors;
        Some(song)
    }

    /// This song recompiled with `settings` (Story 5.10): rows, track and
    /// import kept.
    #[must_use]
    pub fn with_settings(&self, settings: Settings, profile: &Profile) -> Song {
        let mut song = build_with(
            self.file.clone(),
            self.kind,
            self.base.clone(),
            settings,
            profile,
        );
        song.title = self.title.clone();
        song.rows = self.rows.clone();
        song.track = self.track;
        song.midi = self.midi.clone();
        song.score_errors = self.score_errors;
        song
    }

    /// "N notes too short" (Play gating reads it in Epic 6).
    #[must_use]
    pub fn too_short_count(&self) -> usize {
        self.compiled.report.too_short.len()
    }

    /// Notes not played because the timeline would pass 2^31 µs (a slowed
    /// long song; review 2026-11-29).
    #[must_use]
    pub fn beyond_count(&self) -> usize {
        self.compiled.report.beyond_limit.len()
    }

    /// The BPM field's value: the base tempo scaled by the tempo %.
    #[must_use]
    pub fn bpm(&self) -> u32 {
        bpm_for(self.base.tempo_bpm, self.settings.tempo_pct)
    }

    /// `song settings …` (without the kind tag).
    #[must_use]
    pub fn settings_line(&self) -> String {
        let r = &self.fit.report;
        format!(
            "settings transpose={} shift={} tempo={} in_range={} folded={} dropped={} too_short={} beyond={}",
            shift_log(self.settings.transpose),
            self.fit.shift,
            self.settings.tempo_pct,
            r.in_range,
            r.folded,
            r.dropped,
            self.too_short_count(),
            self.beyond_count()
        )
    }

    /// `song opened …` (without the kind tag).
    #[must_use]
    pub fn opened_line(&self) -> String {
        format!(
            "opened file=\"{}\" kind={} rows={} track={} notes={} played={} too_short={} errors={}",
            clean(&self.file),
            self.kind.as_str(),
            self.rows.len(),
            self.track.map_or_else(|| "-".to_owned(), |t| t.to_string()),
            self.fit.notes.len(),
            self.compiled.report.played,
            self.compiled.report.too_short.len(),
            self.score_errors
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
    build_with(file, kind, score, Settings::default(), profile)
}

/// Builds from the unscaled `base` with `settings`: the tempo scaling,
/// mono, the fit with the manual shift, the compile (Story 5.10 D1).
fn build_with(
    file: String,
    kind: SongKind,
    base: Score,
    settings: Settings,
    profile: &Profile,
) -> Song {
    let score = scale_score(&base, settings.tempo_pct);
    let line = pipeline::mono(&score.notes);
    let fit = pipeline::fit(
        &line,
        &FitInput {
            score_transpose: score.transpose,
            manual: settings.transpose,
        },
        profile,
    );
    let compiled = pipeline::compile(&fit, profile);
    Song {
        file,
        kind,
        title: base.title.clone(),
        rows: Vec::new(),
        track: None,
        score,
        base,
        settings,
        fit,
        compiled,
        score_errors: 0,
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
    let mut song = build(file.to_owned(), SongKind::Text, parsed.score, profile);
    song.score_errors = parsed.errors.len();
    Ok(song)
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

/// The tempo range and step, % (UX-DR17).
pub const TEMPO_MIN: u16 = 50;
pub const TEMPO_MAX: u16 = 150;
pub const TEMPO_STEP: u16 = 5;
pub const TEMPO_DEFAULT: u16 = 100;

/// Transpose and tempo (Story 5.10): `transpose: None` is Auto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub transpose: Option<i8>,
    pub tempo_pct: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            transpose: None,
            tempo_pct: TEMPO_DEFAULT,
        }
    }
}

/// One change of the song's settings (Story 5.10 AC 4): what Epic 9's undo
/// history records and inverts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongEdit {
    /// `None` = Auto.
    Transpose {
        from: Option<i8>,
        to: Option<i8>,
    },
    Tempo {
        from: u16,
        to: u16,
    },
}

impl SongEdit {
    /// The edit that undoes this one.
    #[must_use]
    pub fn inverse(self) -> Self {
        match self {
            Self::Transpose { from, to } => Self::Transpose { from: to, to: from },
            Self::Tempo { from, to } => Self::Tempo { from: to, to: from },
        }
    }

    /// `settings` with this edit applied (the tempo clamped to 50–150 %,
    /// the shift to ±24).
    #[must_use]
    pub fn apply(self, settings: Settings) -> Settings {
        match self {
            Self::Transpose { to, .. } => Settings {
                transpose: to.map(|t| t.clamp(-pipeline::SHIFT_MAX, pipeline::SHIFT_MAX)),
                ..settings
            },
            Self::Tempo { to, .. } => Settings {
                tempo_pct: to.clamp(TEMPO_MIN, TEMPO_MAX),
                ..settings
            },
        }
    }

    /// This edit as it applies to `current`: `from` is the current value
    /// and `to` the value after the clamp, with the settings it leads to;
    /// `None` when it changes nothing (review 2026-11-29: what is logged
    /// and recorded is the edit that happened).
    #[must_use]
    pub fn normalize(self, current: Settings) -> Option<(Self, Settings)> {
        let next = self.apply(current);
        if next == current {
            return None;
        }
        let edit = match self {
            Self::Transpose { .. } => Self::Transpose {
                from: current.transpose,
                to: next.transpose,
            },
            Self::Tempo { .. } => Self::Tempo {
                from: current.tempo_pct,
                to: next.tempo_pct,
            },
        };
        Some((edit, next))
    }

    /// `song edit …` (without the kind tag).
    #[must_use]
    pub fn line(self) -> String {
        match self {
            Self::Transpose { from, to } => format!(
                "edit transpose from={} to={}",
                shift_log(from),
                shift_log(to)
            ),
            Self::Tempo { from, to } => format!("edit tempo from={from} to={to}"),
        }
    }
}

/// A shift for the log: "auto", "+3", "-5", "0".
fn shift_log(t: Option<i8>) -> String {
    match t {
        None => "auto".to_owned(),
        Some(v) if v > 0 => format!("+{v}"),
        Some(v) => v.to_string(),
    }
}

/// `t × 100 / pct`, rounded, saturating (Story 5.10 D3).
fn scale_us(t: u64, pct: u16) -> u64 {
    let pct = u128::from(pct.max(1));
    let v = (u128::from(t) * 100 + pct / 2) / pct;
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// `score` played at `pct` % (D3): every time × 100 / pct, every bpm ×
/// pct / 100 (at least 1). 100 % is the score itself.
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

/// A time of the song at `old` % as the same musical point at `new` %:
/// `t × old / new`, rounded, saturating (the cursor and the Roll's start
/// on a tempo change, review 2026-11-29).
#[must_use]
pub fn rescale_us(t: u64, old: u16, new: u16) -> u64 {
    let new = u128::from(new.max(1));
    let v = (u128::from(t) * u128::from(old) + new / 2) / new;
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// `base × pct / 100`, rounded, at least 1 (the BPM field, D3).
#[must_use]
pub fn bpm_for(base: u32, pct: u16) -> u32 {
    let v = (u64::from(base) * u64::from(pct) + 50) / 100;
    u32::try_from(v).unwrap_or(u32::MAX).max(1)
}

/// The tempo % for a typed BPM: `round(bpm × 100 / base)` clamped to
/// 50–150 (100 with no base).
#[must_use]
pub fn pct_for(base: u32, bpm: u32) -> u16 {
    if base == 0 {
        return TEMPO_DEFAULT;
    }
    let v = (u64::from(bpm) * 100 + u64::from(base) / 2) / u64::from(base);
    u16::try_from(v.clamp(u64::from(TEMPO_MIN), u64::from(TEMPO_MAX))).unwrap_or(TEMPO_DEFAULT)
}

/// The transpose value: "−5 st" (U+2212), "0 st", "+3 st" (UX-DR16).
#[must_use]
pub fn transpose_text(shift: i8) -> String {
    match shift {
        0 => "0 st".to_owned(),
        s if s < 0 => format!("\u{2212}{} st", -i16::from(s)),
        s => format!("+{s} st"),
    }
}

/// The fit summary as pieces, each with whether it is bold (the counts):
/// "N in range · N folded · N dropped", plus " · N long notes re-pressed"
/// when the compile re-pressed any (distinct notes, D7).
#[must_use]
pub fn fit_summary(fit: &Fit, report: &pipeline::CompileReport) -> Vec<(String, bool)> {
    let r = &fit.report;
    let mut v = vec![
        (r.in_range.to_string(), true),
        (" in range \u{b7} ".to_owned(), false),
        (r.folded.to_string(), true),
        (" folded \u{b7} ".to_owned(), false),
        (r.dropped.to_string(), true),
        (" dropped".to_owned(), false),
    ];
    let mut re = report.repressed.clone();
    re.sort_unstable();
    re.dedup();
    if !re.is_empty() {
        let noun = if re.len() == 1 {
            " long note re-pressed"
        } else {
            " long notes re-pressed"
        };
        v.push((" \u{b7} ".to_owned(), false));
        v.push((re.len().to_string(), true));
        v.push((noun.to_owned(), false));
    }
    v
}

/// Pieces as plain text.
#[must_use]
pub fn plain(pieces: &[(String, bool)]) -> String {
    pieces.iter().map(|p| p.0.as_str()).collect()
}

/// The official-song warning (UX-DR18).
#[must_use]
pub fn warning_text(n: usize) -> String {
    let noun = if n == 1 { "sequence" } else { "sequences" };
    format!("{n} official-song {noun}: could end free play")
}

/// Where Play from cursor starts (Story 6.2 D3): `cursor_us` when a played
/// note (a pitch, not dropped by the fit) starts at or after it and one
/// starts before it, else 0: from the start when no note is left (the
/// preview's "cursor at the end" rule, generalised) and when the cursor is
/// at or before the first note (the song's own timeline, AC 2).
#[must_use]
pub fn play_start_us(song: &Song, cursor_us: u64) -> u64 {
    let played = || {
        song.fit
            .notes
            .iter()
            .filter(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)
    };
    let after = played().any(|n| n.start_us >= cursor_us);
    let before = played().any(|n| n.start_us < cursor_us);
    if after && before { cursor_us } else { 0 }
}

/// Where Resume starts after a play from `from_us` stopped at `stop_us`
/// (song µs; Story 6.6 AC 7): the start of the last played note (a pitch,
/// not dropped by the fit) whose start is in `[from_us, stop_us]`, so the
/// note that was cut plays again; else `from_us` (never before where the
/// play began). Pass `stop_us = from_us` when nothing reached the song.
#[must_use]
pub fn resume_point(song: &Song, from_us: u64, stop_us: u64) -> u64 {
    resume_point_in(&song.fit.notes, from_us, stop_us)
}

/// [`resume_point`] over the fit's notes.
#[must_use]
pub fn resume_point_in(notes: &[pipeline::FitNote], from_us: u64, stop_us: u64) -> u64 {
    notes
        .iter()
        .filter(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)
        .map(|n| n.start_us)
        .filter(|&t| t >= from_us && t <= stop_us)
        .max()
        .unwrap_or(from_us)
}

/// The song compiled from `from_us` (song time, Story 6.2 D3): the fit's
/// notes that start at or after it, shifted so `from_us` is time 0,
/// compiled with `profile` (each first note gets its own modifier lead,
/// which a slice of the compiled timeline would not). `None` when no
/// played note is left. `NoteRef.index` keeps the fit index.
#[must_use]
pub fn from_cursor(song: &Song, from_us: u64, profile: &Profile) -> Option<Compiled> {
    let mut fit = song.fit.clone();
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
    Some(pipeline::compile(&fit, profile))
}

/// "N notes too short" (UX-DR17).
#[must_use]
pub fn too_short_text(n: usize) -> String {
    if n == 1 {
        "1 note too short".to_owned()
    } else {
        format!("{n} notes too short")
    }
}

/// "N notes past the time limit": notes the timeline cannot reach (2^31
/// µs, AD-15), shown under the tempo row (review 2026-11-29).
#[must_use]
pub fn beyond_text(n: usize) -> String {
    if n == 1 {
        "1 note past the time limit".to_owned()
    } else {
        format!("{n} notes past the time limit")
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use ocb_core::pipeline::FitNote;

    fn n(start_us: u64, pitch: Option<u8>, status: FitStatus) -> FitNote {
        FitNote {
            index: 0,
            written: 60,
            shifted: 60,
            pitch,
            start_us,
            duration_us: 200_000,
            status,
        }
    }

    fn notes() -> Vec<FitNote> {
        vec![
            n(0, Some(60), FitStatus::InRange),
            n(500_000, Some(62), FitStatus::InRange),
            n(1_000_000, Some(64), FitStatus::Dropped),
            n(1_200_000, None, FitStatus::InRange),
            n(1_500_000, Some(65), FitStatus::Folded { target: 65 }),
            n(2_000_000, Some(67), FitStatus::InRange),
        ]
    }

    /// G.55 (Story 6.6 AC 7): the resume point.
    #[test]
    fn g55_resume_point() {
        let v = notes();
        // A note in progress: its start.
        assert_eq!(resume_point_in(&v, 0, 600_000), 500_000);
        // Exactly at a note's start: that note.
        assert_eq!(resume_point_in(&v, 0, 500_000), 500_000);
        // Between notes: the last one started (dropped and unpitched notes
        // after it are skipped).
        assert_eq!(resume_point_in(&v, 0, 1_400_000), 500_000);
        assert_eq!(resume_point_in(&v, 0, 1_600_000), 1_500_000);
        // Before the first note after `from_us`: `from_us`.
        assert_eq!(resume_point_in(&v, 700_000, 900_000), 700_000);
        // Nothing reached the song (`stop_us = from_us`).
        assert_eq!(resume_point_in(&v, 700_000, 700_000), 700_000);
        assert_eq!(resume_point_in(&v, 500_000, 500_000), 500_000);
        // Never before `from_us`.
        assert_eq!(resume_point_in(&v, 600_000, 1_400_000), 600_000);
        // Past the end: the last note.
        assert_eq!(resume_point_in(&v, 0, 9_000_000), 2_000_000);
        // No notes.
        assert_eq!(resume_point_in(&[], 300, 9_000), 300);
    }
}
