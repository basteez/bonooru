//! The end-of-song card as data (Story 6.7; UX-DR46; E5-A4): the card shown
//! when the app's play ends `Done` ([`EndCard`], named by its seq), its
//! detail line ("m:ss · N notes · on time", [`detail`]), its 6 s timer that
//! pauses while hovered ([`EndCard::tick`]) and the `endcard` log lines.
//! Pure: no egui (G.58 checks the source).

use ocb_core::pipeline::TimedState;

use crate::play::PlayFrom;

/// The card closes by itself after this much time not hovered (6 s).
pub const AUTO_DISMISS_US: u64 = 6_000_000;
/// The played duration is "on time" within this of the expected one: three
/// STATUS periods (AD-19, 50 ms) absorb a `PLAYBACK_DONE` seen by a STATUS
/// rise instead of its EVENT, and the START's delivery (D2).
pub const ON_TIME_US: u64 = 150_000;
/// The repaint asked while the pointer is over the card (Story 6.7 review
/// 1 L10): a hover only counts until the next `logic` pass, so a window
/// hidden with the pointer last over the card bills at most this much of
/// the gap as hovered (a hidden window gets no `ui()` pass to clear it).
pub const HOVER_WAKE_US: u64 = 250_000;

/// The title before the song name (ink).
pub const TITLE_PREFIX: &str = "You played ";
/// The title after the song name (ink).
pub const TITLE_SUFFIX: &str = "!";
/// The verdict within [`ON_TIME_US`].
pub const ON_TIME: &str = "on time";
/// The ink-fill button: the finished run's Play again.
pub const PLAY_AGAIN: &str = "Play again";
/// The ink-outline button.
pub const CLOSE: &str = "Close";
/// The separator of the detail line (U+00B7 with spaces, as the mock).
pub const SEPARATOR: &str = " \u{b7} ";

/// The fixed strings of the card (the banned-words check also runs on
/// every [`detail`] and [`verdict_text`]).
pub const COPY: [&str; 5] = [TITLE_PREFIX, TITLE_SUFFIX, ON_TIME, PLAY_AGAIN, CLOSE];

/// The played duration against the expected one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Within [`ON_TIME_US`].
    OnTime,
    /// Longer than expected, in tenths of a second (at least 2).
    Late(u64),
    /// Shorter than expected, in tenths of a second (at least 2).
    Early(u64),
}

impl Verdict {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OnTime => "on_time",
            Self::Late(_) => "late",
            Self::Early(_) => "early",
        }
    }
}

/// The verdict for a play that lasted `actual_us` against `expected_us`
/// (D2): within ±[`ON_TIME_US`] on time; else the difference in tenths of
/// a second, rounded half up, at least 2.
#[must_use]
pub fn verdict(actual_us: u64, expected_us: u64) -> Verdict {
    let d = actual_us.abs_diff(expected_us);
    if d <= ON_TIME_US {
        return Verdict::OnTime;
    }
    // Above 150 ms the rounding gives at least 2 tenths.
    let tenths = d.saturating_add(50_000) / 100_000;
    if actual_us > expected_us {
        Verdict::Late(tenths)
    } else {
        Verdict::Early(tenths)
    }
}

/// The verdict as painted: "on time", "0.4 s late", "1.2 s early".
#[must_use]
pub fn verdict_text(v: Verdict) -> String {
    let (t, word) = match v {
        Verdict::OnTime => return ON_TIME.to_owned(),
        Verdict::Late(t) => (t, "late"),
        Verdict::Early(t) => (t, "early"),
    };
    format!("{}.{} s {word}", t / 10, t % 10)
}

/// "N notes" ("1 note").
fn notes_text(notes: usize) -> String {
    if notes == 1 {
        "1 note".to_owned()
    } else {
        format!("{notes} notes")
    }
}

/// The detail line (D2): "m:ss · N notes · <verdict>", `m:ss` the actual
/// duration rounded down to the second; with no actual time (should not
/// happen) "m:ss · N notes" from the expected one.
#[must_use]
pub fn detail(actual_us: Option<u64>, expected_us: u64, notes: usize) -> String {
    match actual_us {
        Some(a) => format!(
            "{}{SEPARATOR}{}{SEPARATOR}{}",
            crate::song::clock(a),
            notes_text(notes),
            verdict_text(verdict(a, expected_us))
        ),
        None => format!(
            "{}{SEPARATOR}{}",
            crate::song::clock(expected_us),
            notes_text(notes)
        ),
    }
}

/// The notes a run played: the distinct `NoteRef.index` of its events (a
/// sustain re-press counts once).
#[must_use]
pub fn notes_played(events: &[TimedState]) -> usize {
    let mut seen: Vec<usize> = events
        .iter()
        .filter_map(|e| e.note.map(|n| n.index))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

/// The card up, named by its sequence number (E5-A4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndCard {
    /// Its sequence number: Play again and Close act only on the card they
    /// were drawn with.
    pub seq: u64,
    /// The play it celebrates (`PlayEnd.id` = `PlayRun.id`).
    pub play_id: u64,
    /// The song's display name (amber-ink in the title).
    pub song: String,
    /// The detail line.
    pub detail: String,
    /// The Play button the finished run came from: Play again plays it.
    pub again: PlayFrom,
    /// The time left before it closes by itself, µs (UI clock).
    pub left_us: u64,
    /// The UI-clock time of the last [`EndCard::tick`].
    pub last_tick_us: u64,
    /// The pointer was over it at the last tick (its timer paused).
    pub hovered: bool,
}

impl EndCard {
    /// A new card shown at `now_us` (UI clock) with the full
    /// [`AUTO_DISMISS_US`].
    #[must_use]
    pub fn new(
        seq: u64,
        play_id: u64,
        song: String,
        detail: String,
        again: PlayFrom,
        now_us: u64,
    ) -> Self {
        Self {
            seq,
            play_id,
            song,
            detail,
            again,
            left_us: AUTO_DISMISS_US,
            last_tick_us: now_us,
            hovered: false,
        }
    }

    /// Advances the timer to `now_us`: the time since the last tick counts
    /// only when the pointer is not over the card (`hovered`, as the last
    /// frame drew it). True when the time is up.
    pub fn tick(&mut self, now_us: u64, hovered: bool) -> bool {
        let dt = now_us.saturating_sub(self.last_tick_us);
        self.last_tick_us = self.last_tick_us.max(now_us);
        if !hovered {
            self.left_us = self.left_us.saturating_sub(dt);
        }
        self.hovered = hovered;
        self.left_us == 0
    }

    /// The time to the next `logic` pass this card needs, µs: the time
    /// left, or [`HOVER_WAKE_US`] at most while hovered.
    #[must_use]
    pub fn wake_us(&self) -> u64 {
        if self.hovered {
            self.left_us.min(HOVER_WAKE_US)
        } else {
            self.left_us
        }
    }

    /// An action drawn with `seq` acts on this card.
    #[must_use]
    pub fn acts_on(&self, seq: u64) -> bool {
        self.seq == seq
    }

    /// The whole title: "You played <song>!".
    #[must_use]
    pub fn title(&self) -> String {
        format!("{TITLE_PREFIX}{}{TITLE_SUFFIX}", self.song)
    }
}

/// Whether a play's end shows the card (AC 1, E5-A4): only a `Done` whose
/// end names the app's run (`end_id == run_id`), settled for that same
/// run (`idle_id`). A `Done` for a play the app no longer runs (a stale
/// id) shows none.
#[must_use]
pub fn shows_card(done: bool, end_id: u64, run_id: u64, idle_id: Option<u64>) -> bool {
    done && end_id == run_id && idle_id == Some(run_id)
}

/// An action drawn with `seq` acts on the card up, if it has that seq.
#[must_use]
pub fn acts_on(up: Option<&EndCard>, seq: u64) -> bool {
    up.is_some_and(|c| c.acts_on(seq))
}

/// Why the card closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseBy {
    /// Its Close button.
    Close,
    /// Esc (which also sends its STOP).
    Esc,
    /// [`AUTO_DISMISS_US`] of time not hovered.
    Timeout,
    /// A Play started (`begin_play`, `play_at`).
    Play,
    /// Its Play again, accepted.
    Again,
    /// A new song.
    Song,
    /// A banner shown while it was up.
    Banner,
}

impl CloseBy {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Esc => "esc",
            Self::Timeout => "timeout",
            Self::Play => "play",
            Self::Again => "again",
            Self::Song => "song",
            Self::Banner => "banner",
        }
    }
}

fn or_dash(v: Option<u64>) -> String {
    v.map_or_else(|| "-".to_owned(), |n| n.to_string())
}

/// `shown seq=<n> play_id=<id> actual_us=<a|-> expected_us=<e> notes=<n>
/// verdict=<on_time|late|early|->` (no song name: `opened` names it).
#[must_use]
pub fn shown_line(
    card: &EndCard,
    actual_us: Option<u64>,
    expected_us: u64,
    notes: usize,
) -> String {
    format!(
        "shown seq={} play_id={} actual_us={} expected_us={expected_us} notes={notes} verdict={}",
        card.seq,
        card.play_id,
        or_dash(actual_us),
        actual_us.map_or("-", |a| verdict(a, expected_us).as_str())
    )
}

/// `closed seq=<n> by=<…>`.
#[must_use]
pub fn closed_line(seq: u64, by: CloseBy) -> String {
    format!("closed seq={seq} by={}", by.as_str())
}

/// `again seq=<n> from=<start|cursor>`.
#[must_use]
pub fn again_line(seq: u64, from: PlayFrom) -> String {
    format!("again seq={seq} from={}", from.as_str())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use ocb_core::pipeline::NoteRef;
    use ocb_core::profile::{Button, Dpad, Fingering, StickDir};
    use ocb_core::protocol::NEUTRAL;

    /// G.58 (AC 2): the verdict's boundaries.
    #[test]
    fn g58_verdict_boundaries() {
        let e = 20_000_000;
        assert_eq!(verdict(e, e), Verdict::OnTime);
        assert_eq!(verdict(e + 150_000, e), Verdict::OnTime);
        assert_eq!(verdict(e - 150_000, e), Verdict::OnTime);
        assert_eq!(verdict(e + 150_001, e), Verdict::Late(2));
        assert_eq!(verdict(e + 151_000, e), Verdict::Late(2));
        assert_eq!(verdict(e - 150_001, e), Verdict::Early(2));
        assert_eq!(verdict(e + 249_999, e), Verdict::Late(2));
        assert_eq!(verdict(e + 250_000, e), Verdict::Late(3));
        assert_eq!(verdict(e - 400_000, e), Verdict::Early(4));
        assert_eq!(verdict(e + 1_249_999, e), Verdict::Late(12));
        assert_eq!(verdict(e + 1_250_000, e), Verdict::Late(13));
        assert_eq!(verdict(0, e), Verdict::Early(200));
        assert_eq!(verdict(u64::MAX, 0), Verdict::Late(u64::MAX / 100_000));
        assert_eq!(verdict_text(Verdict::OnTime), "on time");
        assert_eq!(verdict_text(verdict(e + 151_000, e)), "0.2 s late");
        assert_eq!(verdict_text(verdict(e + 250_000, e)), "0.3 s late");
        assert_eq!(verdict_text(verdict(e - 400_000, e)), "0.4 s early");
        assert_eq!(verdict_text(Verdict::Late(13)), "1.3 s late");
        assert_eq!(
            [
                Verdict::OnTime.as_str(),
                Verdict::Late(2).as_str(),
                Verdict::Early(2).as_str()
            ],
            ["on_time", "late", "early"]
        );
    }

    /// G.58 (AC 2): the detail line, its m:ss (rounded down), "1 note",
    /// and the line without an actual time.
    #[test]
    fn g58_detail() {
        assert_eq!(
            detail(Some(108_999_999), 108_900_000, 62),
            "1:48 \u{b7} 62 notes \u{b7} on time"
        );
        assert_eq!(
            detail(Some(59_999_999), 59_500_000, 1),
            "0:59 \u{b7} 1 note \u{b7} 0.5 s late"
        );
        assert_eq!(
            detail(Some(60_000_000), 61_000_000, 2),
            "1:00 \u{b7} 2 notes \u{b7} 1.0 s early"
        );
        assert_eq!(detail(None, 23_016_667, 37), "0:23 \u{b7} 37 notes");
        assert_eq!(SEPARATOR, " \u{b7} ");
    }

    /// G.58 (review 1 L3, E5-A4): the card only for a `Done` naming the
    /// app's run.
    #[test]
    fn g58_shows_card_only_for_its_run() {
        assert!(shows_card(true, 4, 4, Some(4)));
        assert!(!shows_card(false, 4, 4, Some(4)), "not Done");
        assert!(!shows_card(true, 3, 4, Some(4)), "a stale end id");
        assert!(!shows_card(true, 4, 4, Some(3)), "settled for another run");
        assert!(!shows_card(true, 4, 4, None), "no id");
    }

    /// G.58 (review 1 L10): while hovered the next `logic` pass is asked
    /// at most 250 ms ahead; unhovered, when the card would expire.
    #[test]
    fn g58_hover_wake_is_short() {
        let mut c = EndCard::new(1, 7, "Ode".to_owned(), String::new(), PlayFrom::Start, 0);
        assert_eq!(c.wake_us(), AUTO_DISMISS_US);
        assert!(!c.tick(1_000_000, true));
        assert_eq!(c.wake_us(), HOVER_WAKE_US, "hovered: a short wake");
        assert!(!c.tick(2_000_000, false));
        assert_eq!(c.wake_us(), 5_000_000, "unhovered: the time left");
        assert!(!c.tick(6_900_000, false));
        assert!(!c.tick(6_900_000, true));
        assert_eq!(c.left_us, 100_000);
        assert_eq!(c.wake_us(), 100_000, "never past the expiry");
    }

    /// G.58 (AC 1): the timer counts only unhovered time; 6 s of it
    /// expire; the clock never runs backwards.
    #[test]
    fn g58_tick_pauses_while_hovered() {
        let mut c = EndCard::new(
            1,
            7,
            "Ode".to_owned(),
            String::new(),
            PlayFrom::Start,
            1_000,
        );
        assert_eq!(c.left_us, 6_000_000);
        assert!(!c.tick(1_000 + 5_999_999, false));
        assert_eq!(c.left_us, 1);
        assert!(c.tick(1_000 + 6_000_000, false));
        // Hovered for 10 s, then 6 s unhovered.
        let mut c = EndCard::new(2, 7, "Ode".to_owned(), String::new(), PlayFrom::Start, 0);
        assert!(!c.tick(2_000_000, false));
        for t in 1..=10 {
            assert!(!c.tick(2_000_000 + t * 1_000_000, true));
            assert!(c.hovered);
        }
        assert_eq!(c.left_us, 4_000_000, "hovered time never counts");
        assert!(!c.tick(15_999_999, false));
        assert!(!c.hovered);
        assert!(c.tick(16_000_000, false));
        // A clock read earlier than the last tick counts nothing.
        let mut c = EndCard::new(
            3,
            7,
            "Ode".to_owned(),
            String::new(),
            PlayFrom::Start,
            5_000,
        );
        assert!(!c.tick(4_000, false));
        assert_eq!((c.left_us, c.last_tick_us), (6_000_000, 5_000));
    }

    /// G.58 (AC 3, E5-A4): only the card up with that seq.
    #[test]
    fn g58_acts_on_its_seq() {
        let c = EndCard::new(4, 9, "Ode".to_owned(), String::new(), PlayFrom::Cursor, 0);
        assert!(c.acts_on(4));
        assert!(!c.acts_on(3));
        assert!(acts_on(Some(&c), 4));
        assert!(!acts_on(Some(&c), 5));
        assert!(!acts_on(None, 4));
        assert_eq!(c.title(), "You played Ode!");
    }

    /// G.58: the lines.
    #[test]
    fn g58_lines() {
        let c = EndCard::new(3, 12, "Ode".to_owned(), String::new(), PlayFrom::Start, 0);
        assert_eq!(
            shown_line(&c, Some(20_100_000), 20_000_000, 30),
            "shown seq=3 play_id=12 actual_us=20100000 expected_us=20000000 notes=30 verdict=on_time"
        );
        assert_eq!(
            shown_line(&c, Some(20_400_000), 20_000_000, 30),
            "shown seq=3 play_id=12 actual_us=20400000 expected_us=20000000 notes=30 verdict=late"
        );
        assert_eq!(
            shown_line(&c, None, 20_000_000, 30),
            "shown seq=3 play_id=12 actual_us=- expected_us=20000000 notes=30 verdict=-"
        );
        let all = [
            CloseBy::Close,
            CloseBy::Esc,
            CloseBy::Timeout,
            CloseBy::Play,
            CloseBy::Again,
            CloseBy::Song,
            CloseBy::Banner,
        ];
        let lines: Vec<String> = all.iter().map(|b| closed_line(3, *b)).collect();
        assert_eq!(
            lines,
            [
                "closed seq=3 by=close",
                "closed seq=3 by=esc",
                "closed seq=3 by=timeout",
                "closed seq=3 by=play",
                "closed seq=3 by=again",
                "closed seq=3 by=song",
                "closed seq=3 by=banner"
            ]
        );
        assert_eq!(again_line(3, PlayFrom::Cursor), "again seq=3 from=cursor");
        assert_eq!(again_line(3, PlayFrom::Start), "again seq=3 from=start");
    }

    /// G.58 (AC 2): N counts each note once (a sustain re-press too).
    #[test]
    fn g58_notes_played() {
        let f = Fingering {
            button: Button::A,
            dpad: Dpad::None,
            stick: StickDir::None,
            pitch: 81,
            chart: true,
        };
        let ev = |t: u32, index: Option<usize>| TimedState {
            t_us: t,
            state: NEUTRAL,
            note: index.map(|index| NoteRef {
                index,
                pitch: 81,
                fingering: f,
            }),
        };
        let events = [
            ev(0, Some(0)),
            ev(10, None),
            ev(20, Some(2)),
            ev(30, None),
            ev(40, Some(2)),
            ev(50, Some(5)),
            ev(60, None),
        ];
        assert_eq!(notes_played(&events), 3);
        assert_eq!(notes_played(&[]), 0);
    }

    /// G.58: the copy, the detail lines and the verdicts never use a
    /// banned word; the copy is exact.
    #[test]
    fn g58_copy() {
        assert_eq!(COPY, ["You played ", "!", "on time", "Play again", "Close"]);
        let mut all: Vec<String> = COPY.iter().map(|s| (*s).to_owned()).collect();
        all.push(detail(Some(1_000_000), 2_000_000, 3));
        all.push(detail(Some(3_000_000), 2_000_000, 1));
        all.push(detail(None, 2_000_000, 3));
        for s in &all {
            assert_eq!(crate::leds::banned_word(s), None, "{s}");
        }
    }

    /// G.58: the model is pure (no egui).
    #[test]
    fn g58_model_is_pure() {
        let src = include_str!("endcard.rs");
        let code: String = src
            .lines()
            .take_while(|l| !l.starts_with("#[cfg(test)]"))
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(code.contains("pub fn tick"), "the right file");
        for w in ["egui", "eframe", "epaint", "crate::ui"] {
            assert!(!code.contains(w), "endcard.rs uses {w}");
        }
    }
}
