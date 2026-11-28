//! The text score parser (Story 5.2, FR-02). Grammar (final text in
//! `docs/score-format-and-mapping.md`):
//!
//! - notes `<name><accidental?><octave>/<denominator>[.]`: names A–G in
//!   any case, one `#` or `b`, octave 0–9 (C4 = 60), denominator 1, 2, 4,
//!   8 or 16, a `.` makes it dotted;
//! - rests `r/N[.]`; raw durations `E4:250` and `r:250` (ms, 1–60 000);
//! - `|` bar checks (may touch their neighbours); `tempo N` (20–400
//!   quarter notes per minute) anywhere; `transpose N` (−24…+24) once,
//!   before the first note or rest;
//! - `#` at a token start begins a comment to the end of the line; the
//!   first `# title: X` sets the title. Inside a token `#` is a sharp.
//!
//! Times are positions in 1/64 whole-note units from the start of the
//! current tempo segment, converted with integer arithmetic, so nothing
//! drifts; a tempo change or a raw `ms` duration starts a new segment.
//! Parsing goes on after an error to report every one (in text order); the
//! returned score is the last valid parse, everything before the first
//! token or limit error (a bar-length error does not cut it). Never panics.

use super::{MAX_EVENTS, MAX_SCORE_US, Note, Score, TempoMark};

/// µs of one 1/64-note unit at 1 bpm: 60 000 000 µs per quarter × 4
/// quarters per whole note / 64 units per whole note.
const UNIT_US_AT_1_BPM: u128 = 3_750_000;
const DEFAULT_BPM: u32 = 120;
const BPM_MIN: i64 = 20;
const BPM_MAX: i64 = 400;
const TRANSPOSE_MAX: i64 = 24;
const MS_MAX: u64 = 60_000;

/// One error, ready for the editor to underline (Epic 9): 1-based line,
/// 1-based character columns `col_start..col_end` (end exclusive), the
/// message and a fix line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreError {
    pub line: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub message: String,
    pub fix: String,
}

/// The parse: the last valid score (everything before the first error)
/// and every error, in text order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub score: Score,
    pub errors: Vec<ScoreError>,
}

/// A position in the text: (line, column), both 1-based.
type Pos = (usize, usize);

#[derive(Clone, Copy, Debug)]
struct Tok<'a> {
    text: &'a str,
    line: usize,
    col: usize,
}

impl Tok<'_> {
    fn pos(&self) -> Pos {
        (self.line, self.col)
    }

    fn end(&self) -> usize {
        self.col + self.text.chars().count()
    }
}

/// The tokens and the title comment of one line.
fn tokenize(line: &str, line_no: usize) -> (Vec<Tok<'_>>, Option<(Pos, &str)>) {
    let mut toks = Vec::new();
    let mut title = None;
    let mut chars = line.char_indices().peekable();
    let mut col = 0;
    while let Some((at, c)) = chars.next() {
        col += 1;
        if c.is_whitespace() {
            continue;
        }
        if c == '#' {
            let rest = line.get(at + c.len_utf8()..).unwrap_or("").trim();
            if let Some(t) = rest.strip_prefix("title:") {
                title = Some(((line_no, col), t.trim()));
            }
            break;
        }
        if c == '|' {
            toks.push(Tok {
                text: "|",
                line: line_no,
                col,
            });
            continue;
        }
        let start_col = col;
        let mut end = at + c.len_utf8();
        while let Some(&(i, n)) = chars.peek() {
            if n.is_whitespace() || n == '|' {
                break;
            }
            end = i + n.len_utf8();
            col += 1;
            chars.next();
        }
        toks.push(Tok {
            text: line.get(at..end).unwrap_or(""),
            line: line_no,
            col: start_col,
        });
    }
    (toks, title)
}

/// A duration: 1/64 whole-note units, or raw ms.
#[derive(Clone, Copy, Debug)]
enum Dur {
    Units(u64),
    Ms(u64),
}

#[derive(Clone, Copy, Debug)]
enum Item {
    Note(u8, Dur),
    Rest(Dur),
}

type Msg = (String, String);

fn unknown_note(tok: &str) -> Msg {
    (
        format!("Unknown note “{tok}”."),
        "Write a note like D5/4, a rest like r/4, or tempo 120.".to_owned(),
    )
}

fn unknown_length(len: &str) -> Msg {
    (
        format!("Unknown note length “{len}”."),
        "Use 1, 2, 4, 8 or 16, e.g. D5/4.".to_owned(),
    )
}

fn ms_out_of_range(ms: &str) -> Msg {
    (
        format!("Duration “{ms}” ms is out of range."),
        "Use 1 to 60000 ms, e.g. E4:250.".to_owned(),
    )
}

/// The duration after a note or rest head: `/N[.]` or `:ms`.
fn parse_dur(rest: &str, tok: &str) -> Result<Dur, Msg> {
    if let Some(len) = rest.strip_prefix('/') {
        let (core, dotted) = match len.strip_suffix('.') {
            Some(c) => (c, true),
            None => (len, false),
        };
        let units: u64 = match core {
            "1" => 64,
            "2" => 32,
            "4" => 16,
            "8" => 8,
            "16" => 4,
            _ => return Err(unknown_length(core)),
        };
        return Ok(Dur::Units(if dotted { units * 3 / 2 } else { units }));
    }
    if let Some(ms) = rest.strip_prefix(':') {
        let ok = !ms.is_empty() && ms.bytes().all(|b| b.is_ascii_digit());
        let v = if ok { ms.parse::<u64>().ok() } else { None };
        return match v {
            Some(v) if (1..=MS_MAX).contains(&v) => Ok(Dur::Ms(v)),
            _ => Err(ms_out_of_range(ms)),
        };
    }
    if rest.is_empty() {
        return Err((
            format!("Note “{tok}” has no length."),
            "Add a length, e.g. D5/4.".to_owned(),
        ));
    }
    Err(unknown_note(tok))
}

fn semitone(c: char) -> Option<i32> {
    Some(match c.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    })
}

fn parse_item(tok: &str) -> Result<Item, Msg> {
    let mut chars = tok.char_indices();
    let Some((_, head)) = chars.next() else {
        return Err(unknown_note(tok));
    };
    let after_head = tok.get(head.len_utf8()..).unwrap_or("");
    if head == 'r' || head == 'R' {
        return parse_dur(after_head, tok).map(Item::Rest);
    }
    let Some(base) = semitone(head) else {
        return Err(unknown_note(tok));
    };
    let mut rest = after_head;
    let mut acc = 0;
    if let Some(c) = rest.chars().next()
        && (c == '#' || c == 'b')
    {
        acc = if c == '#' { 1 } else { -1 };
        rest = rest.get(1..).unwrap_or("");
        if rest.starts_with(['#', 'b']) {
            return Err((
                format!("Only one sharp or flat per note: “{tok}”."),
                "Use one # or b, e.g. C#4/4.".to_owned(),
            ));
        }
    }
    let digits_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, tail) = rest.split_at(digits_len);
    if digits.is_empty() {
        if tail.is_empty() || tail.starts_with(['/', ':']) {
            return Err((
                format!("Note “{tok}” has no octave."),
                "Add an octave from 0 to 9, e.g. D5/4.".to_owned(),
            ));
        }
        return Err(unknown_note(tok));
    }
    let octave = match digits.parse::<i32>() {
        Ok(o) if o <= 9 => o,
        _ => {
            return Err((
                format!("Octave “{digits}” is out of range."),
                "Use an octave from 0 to 9, e.g. D5/4.".to_owned(),
            ));
        }
    };
    let pitch = (octave + 1) * 12 + base + acc;
    let named = tok.get(..tok.len() - tail.len()).unwrap_or(tok);
    let Ok(pitch) = u8::try_from(pitch) else {
        return Err(unknown_note(tok));
    };
    if pitch > 127 {
        return Err((
            format!("Note “{named}” is above the highest MIDI note (G9)."),
            "Use a lower octave.".to_owned(),
        ));
    }
    let dur = parse_dur(tail, named)?;
    Ok(Item::Note(pitch, dur))
}

/// An integer token (`-12`, `+3`, `120`), `None` if the token is not one.
/// Out-of-range magnitudes saturate (they are refused by range checks).
fn int_token(tok: &str) -> Option<i64> {
    let digits = tok.strip_prefix(['-', '+']).unwrap_or(tok);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v = digits.parse::<i64>().unwrap_or(i64::MAX);
    Some(if tok.starts_with('-') { -v } else { v })
}

/// A bar length (units) as a fraction of a whole note: `48` → `3/4`,
/// `56` → `7/8`, `64` → `4/4`.
fn bar_fraction(units: u64) -> String {
    let (mut n, mut d) = (units, 64u64);
    while d > 4 && n % 2 == 0 {
        n /= 2;
        d /= 2;
    }
    format!("{n}/{d}")
}

/// The time of the current position: segment start + units at the tempo.
#[derive(Clone, Copy, Debug)]
struct Clock {
    seg_start: u64,
    seg_units: u64,
    bpm: u32,
}

impl Clock {
    fn now(&self) -> u64 {
        let span = u128::from(self.seg_units) * UNIT_US_AT_1_BPM / u128::from(self.bpm.max(1));
        self.seg_start
            .saturating_add(u64::try_from(span).unwrap_or(u64::MAX))
    }

    fn restart(&mut self) {
        self.seg_start = self.now();
        self.seg_units = 0;
    }
}

#[derive(Debug, Default)]
struct Builder {
    errors: Vec<ScoreError>,
    notes: Vec<(Pos, Note)>,
    tempos: Vec<(Pos, TempoMark)>,
    title: Option<(Pos, String)>,
    transpose: Option<(Pos, i8)>,
}

impl Builder {
    fn error(&mut self, line: usize, col_start: usize, col_end: usize, msg: Msg) {
        self.errors.push(ScoreError {
            line,
            col_start,
            col_end,
            message: msg.0,
            fix: msg.1,
        });
    }

    fn error_at(&mut self, t: &Tok<'_>, msg: Msg) {
        self.error(t.line, t.col, t.end(), msg);
    }
}

/// A span: (line, col_start, col_end).
type Span = (usize, usize, usize);

/// One bar the user wrote (empty bars, `||`, are not bars).
#[derive(Clone, Copy, Debug)]
struct Bar {
    /// 1-based, counting only non-empty bars.
    number: u64,
    units: u64,
    /// Not checked: it holds a raw `ms` duration or a bad token.
    unchecked: bool,
    /// The closing `|`, or the last token of an unclosed last bar.
    span: Span,
    closed: bool,
}

/// The bar being written.
#[derive(Clone, Copy, Debug, Default)]
struct OpenBar {
    units: u64,
    unchecked: bool,
    has_content: bool,
    last: Option<Span>,
}

fn bar_message(n: u64, units: u64, reference: u64) -> Msg {
    (
        format!(
            "Bar {n} is {} long; the first full bar is {}.",
            bar_fraction(units),
            bar_fraction(reference)
        ),
        format!("Check the note lengths in bar {n}."),
    )
}

/// The bar-check errors (AC 6, review 2026-11-28 D1): the reference is the
/// most common length among the closed, checked bars from bar 2 on (ties:
/// the earliest), so one wrong bar is the one reported. Bar 1 may be
/// shorter (a pickup) and the last, unclosed bar may be shorter; neither
/// may be longer. With no closed bar from bar 2 on, nothing is checked.
fn bar_errors(bars: &[Bar]) -> Vec<ScoreError> {
    let candidates: Vec<&Bar> = bars
        .iter()
        .filter(|b| b.closed && b.number >= 2 && !b.unchecked)
        .collect();
    let mut reference: Option<(u64, usize)> = None;
    for c in &candidates {
        let count = candidates.iter().filter(|o| o.units == c.units).count();
        if reference.is_none_or(|(_, best)| count > best) {
            reference = Some((c.units, count));
        }
    }
    let Some((r, _)) = reference else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for b in bars.iter().filter(|b| !b.unchecked) {
        let wrong = if b.number == 1 || !b.closed {
            b.units > r
        } else {
            b.units != r
        };
        if wrong {
            let (message, fix) = bar_message(b.number, b.units, r);
            out.push(ScoreError {
                line: b.span.0,
                col_start: b.span.1,
                col_end: b.span.2,
                message,
                fix,
            });
        }
    }
    out
}

/// The lines of `src`: LF, CRLF and a lone CR each end a line, so a CR is
/// never a column (D10).
fn lines(src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = src.as_bytes();
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        if c == b'\n' || c == b'\r' {
            out.push(src.get(start..i).unwrap_or(""));
            if c == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    out.push(src.get(start..).unwrap_or(""));
    out
}

/// Parses a text score. Never panics; see the module doc.
#[must_use]
pub fn parse(src: &str) -> Parsed {
    let mut b = Builder::default();
    let mut clock = Clock {
        seg_start: 0,
        seg_units: 0,
        bpm: DEFAULT_BPM,
    };
    b.tempos.push((
        (0, 0),
        TempoMark {
            at_us: 0,
            bpm: DEFAULT_BPM,
        },
    ));
    let mut events = 0usize;
    let mut bars: Vec<Bar> = Vec::new();
    let mut open = OpenBar::default();
    let mut stopped = false;
    'lines: for (i, line) in lines(src).into_iter().enumerate() {
        let line_no = i + 1;
        let (toks, title) = tokenize(line, line_no);
        if let Some((pos, t)) = title
            && b.title.is_none()
            && !t.is_empty()
        {
            b.title = Some((pos, t.to_owned()));
        }
        let mut k = 0;
        while let Some(t) = toks.get(k).copied() {
            k += 1;
            let lower = t.text.to_ascii_lowercase();
            if lower == "tempo" || lower == "transpose" {
                let is_tempo = lower == "tempo";
                let next = toks.get(k).copied();
                let num = next.and_then(|n| int_token(n.text).map(|v| (n, v)));
                let Some((n, v)) = num else {
                    // A number-like token that is not an integer (`120.5`)
                    // belongs to this error, not to a second one.
                    if next.is_some_and(|n| {
                        n.text
                            .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+')
                    }) {
                        k += 1;
                    }
                    let word = if is_tempo { "tempo" } else { "transpose" };
                    let fix = if is_tempo {
                        "Write e.g. tempo 120."
                    } else {
                        "Write e.g. transpose -12."
                    };
                    b.error_at(&t, (format!("“{word}” needs a number."), fix.to_owned()));
                    continue;
                };
                k += 1;
                if is_tempo {
                    let bpm = u32::try_from(v)
                        .ok()
                        .filter(|_| (BPM_MIN..=BPM_MAX).contains(&v));
                    let Some(bpm) = bpm else {
                        b.error_at(&n, tempo_range(n.text));
                        continue;
                    };
                    clock.restart();
                    clock.bpm = bpm;
                    b.tempos.push((
                        t.pos(),
                        TempoMark {
                            at_us: clock.seg_start,
                            bpm,
                        },
                    ));
                } else {
                    if events > 0 || b.transpose.is_some() {
                        b.error_at(
                            &t,
                            (
                                "Transpose can only be set once, before the first note.".to_owned(),
                                "Move it to the top of the score.".to_owned(),
                            ),
                        );
                        continue;
                    }
                    if !(-TRANSPOSE_MAX..=TRANSPOSE_MAX).contains(&v) {
                        b.error_at(
                            &n,
                            (
                                format!("Transpose “{}” is out of range.", n.text),
                                "Use -24 to 24, e.g. transpose -12.".to_owned(),
                            ),
                        );
                        continue;
                    }
                    let tr = i8::try_from(v).unwrap_or(0);
                    b.transpose = Some((t.pos(), tr));
                }
                continue;
            }
            if t.text == "|" {
                // An empty bar (`||`, a leading `|`) is not a bar.
                if open.has_content {
                    bars.push(Bar {
                        number: bars.len() as u64 + 1,
                        units: open.units,
                        unchecked: open.unchecked,
                        span: (t.line, t.col, t.end()),
                        closed: true,
                    });
                }
                open = OpenBar::default();
                continue;
            }
            let item = match parse_item(t.text) {
                Ok(item) => item,
                Err(msg) => {
                    b.error_at(&t, msg);
                    // A bar holding a bad token has an unknown length.
                    open.unchecked = true;
                    open.has_content = true;
                    open.last = Some((t.line, t.col, t.end()));
                    continue;
                }
            };
            events += 1;
            if events > MAX_EVENTS {
                b.error_at(
                    &t,
                    (
                        "The score has more than 100000 notes and rests.".to_owned(),
                        "Split it into shorter scores.".to_owned(),
                    ),
                );
                stopped = true;
                break 'lines;
            }
            let (pitch, dur) = match item {
                Item::Note(p, d) => (Some(p), d),
                Item::Rest(d) => (None, d),
            };
            let start = clock.now();
            let end = match dur {
                Dur::Units(u) => {
                    clock.seg_units += u;
                    clock.now()
                }
                Dur::Ms(ms) => {
                    let end = start.saturating_add(ms * 1000);
                    clock.seg_start = end;
                    clock.seg_units = 0;
                    end
                }
            };
            if end > MAX_SCORE_US {
                b.error_at(
                    &t,
                    (
                        "The score is longer than 35 minutes.".to_owned(),
                        "Split it into shorter scores.".to_owned(),
                    ),
                );
                stopped = true;
                break 'lines;
            }
            match dur {
                Dur::Units(u) => open.units += u,
                Dur::Ms(_) => open.unchecked = true,
            }
            open.has_content = true;
            open.last = Some((t.line, t.col, t.end()));
            if let Some(pitch) = pitch {
                b.notes.push((
                    t.pos(),
                    Note {
                        pitch,
                        start_us: start,
                        duration_us: end - start,
                    },
                ));
            }
        }
    }
    // A limit stops the parse with one error: no bar check after it.
    let mut bar_errs = Vec::new();
    if !stopped {
        if let (true, Some(last)) = (open.has_content, open.last) {
            bars.push(Bar {
                number: bars.len() as u64 + 1,
                units: open.units,
                unchecked: open.unchecked,
                span: last,
                closed: false,
            });
        }
        bar_errs = bar_errors(&bars);
    }
    // The last valid parse is cut at the first token or limit error. A bar
    // length error leaves every note valid, so it does not cut (review
    // 2026-11-28 D1: the editor keeps drawing while a bar is fixed).
    b.errors.sort_by_key(|e| (e.line, e.col_start));
    let cut = b.errors.first().map(|e| (e.line, e.col_start));
    let keep = |pos: &Pos| cut.is_none_or(|c| *pos < c);
    let notes: Vec<Note> = b
        .notes
        .iter()
        .filter(|(p, _)| keep(p))
        .map(|(_, n)| *n)
        .collect();
    let mut tempos: Vec<TempoMark> = Vec::new();
    for (_, m) in b.tempos.iter().filter(|(p, _)| keep(p)) {
        match tempos.last_mut() {
            Some(last) if last.at_us == m.at_us => *last = *m,
            _ => tempos.push(*m),
        }
    }
    let first_start = notes.first().map_or(0, |n| n.start_us);
    let tempo_bpm = tempos
        .iter()
        .rev()
        .find(|m| m.at_us <= first_start)
        .map_or(DEFAULT_BPM, |m| m.bpm);
    let title = b.title.filter(|(p, _)| keep(p)).map(|(_, t)| t);
    let transpose = b.transpose.filter(|(p, _)| keep(p)).map_or(0, |(_, t)| t);
    let mut errors = b.errors;
    errors.extend(bar_errs);
    errors.sort_by_key(|e| (e.line, e.col_start));
    Parsed {
        score: Score {
            title,
            tempo_bpm,
            tempos,
            transpose,
            notes,
        },
        errors,
    }
}

fn tempo_range(n: &str) -> Msg {
    (
        format!("Tempo “{n}” is out of range."),
        "Use 20 to 400, e.g. tempo 120.".to_owned(),
    )
}
