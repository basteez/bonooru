//! The countdown before a song starts on the Switch (Story 6.4, UX-DR43):
//! the pending countdown as data, the numeral at a given time, the copy of
//! the overlay and the `countdown` log lines. Every countdown has a
//! sequence number, named by each of its lines (E5-A4); only the pending
//! one can tick, cancel or fire. The app drives it (`App::begin_play`,
//! `App::countdown_drain` in `logic`). Pure: no egui (G.51 checks the
//! source).

use std::time::Duration;

use crate::play::{PlayFrom, PlayTrigger};

/// The overlay's sub-line before the start time.
pub const SUB_PREFIX: &str = "Starting from ";
/// The overlay's sub-line after the start time (U+00B7 middle dot).
pub const SUB_SUFFIX: &str = " \u{b7} hands off the controller";

/// Every fixed string of the countdown (the banned-words check).
pub const COPY: [&str; 2] = [SUB_PREFIX, SUB_SUFFIX];

/// The overlay's sub-line: "Starting from 0:12 · hands off the controller".
#[must_use]
pub fn sub_line(from_us: u64) -> String {
    format!("{SUB_PREFIX}{}{SUB_SUFFIX}", crate::song::clock(from_us))
}

/// A countdown on its way (Story 6.4 D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Countdown {
    /// Its sequence number.
    pub seq: u64,
    /// The Play it leads to.
    pub from: PlayFrom,
    pub trigger: PlayTrigger,
    /// Its length, whole seconds (1–5).
    pub seconds: u8,
    /// Where the Play starts, song µs (the sub-line).
    pub from_us: u64,
    /// When it started (the UI clock).
    pub started: Duration,
    /// The last numeral that ticked.
    pub ticked: Option<u8>,
}

/// Where a countdown is at a given time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The numeral shown (`seconds`…1) and the time until the next whole
    /// second.
    Count { numeral: u8, next_in: Duration },
    /// It ran out: the Play goes.
    Done,
}

impl Countdown {
    /// Where it is at `now` (the UI clock): the numeral of the current
    /// whole second since the start, or done after `seconds`.
    #[must_use]
    pub fn phase(&self, now: Duration) -> Phase {
        let elapsed = now.saturating_sub(self.started);
        let k = elapsed.as_secs();
        let Some(numeral) = u64::from(self.seconds)
            .checked_sub(k)
            .filter(|n| *n > 0)
            .and_then(|n| u8::try_from(n).ok())
        else {
            return Phase::Done;
        };
        let next = Duration::from_secs(k.saturating_add(1));
        Phase::Count {
            numeral,
            next_in: next.saturating_sub(elapsed).max(Duration::from_millis(1)),
        }
    }
}

/// `countdown start seq=<n> from=<f> trigger=<t> seconds=<s> from_us=<n>`.
#[must_use]
pub fn start_line(c: &Countdown) -> String {
    format!(
        "start seq={} from={} trigger={} seconds={} from_us={}",
        c.seq,
        c.from.as_str(),
        c.trigger.as_str(),
        c.seconds,
        c.from_us
    )
}

/// `countdown tick seq=<n> n=<k> sound=<queued|no_audio|queue_full>`.
#[must_use]
pub fn tick_line(seq: u64, numeral: u8, sound: &str) -> String {
    format!("tick seq={seq} n={numeral} sound={sound}")
}

/// `countdown cancelled seq=<n> reason=<r> detail=<d>`.
#[must_use]
pub fn cancelled_line(seq: u64, reason: &str, detail: &str) -> String {
    format!("cancelled seq={seq} reason={reason} detail={detail}")
}

/// `countdown done seq=<n>`.
#[must_use]
pub fn done_line(seq: u64) -> String {
    format!("done seq={seq}")
}

/// `countdown skipped from=<f> trigger=<t>` (`countdown_s = 0`).
#[must_use]
pub fn skipped_line(from: PlayFrom, trigger: PlayTrigger) -> String {
    format!(
        "skipped from={} trigger={}",
        from.as_str(),
        trigger.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(seconds: u8) -> Countdown {
        Countdown {
            seq: 4,
            from: PlayFrom::Cursor,
            trigger: PlayTrigger::Shortcut,
            seconds,
            from_us: 12_400_000,
            started: Duration::from_secs(10),
            ticked: None,
        }
    }

    #[test]
    fn phase_counts_down_then_done() {
        let cd = c(3);
        let at = |ms: u64| cd.phase(Duration::from_secs(10) + Duration::from_millis(ms));
        assert_eq!(
            at(0),
            Phase::Count {
                numeral: 3,
                next_in: Duration::from_secs(1)
            }
        );
        assert_eq!(
            at(999),
            Phase::Count {
                numeral: 3,
                next_in: Duration::from_millis(1)
            }
        );
        assert_eq!(
            at(1_250),
            Phase::Count {
                numeral: 2,
                next_in: Duration::from_millis(750)
            }
        );
        assert!(matches!(at(2_000), Phase::Count { numeral: 1, .. }));
        assert_eq!(at(3_000), Phase::Done);
        assert_eq!(at(60_000), Phase::Done);
        // A clock before the start counts as the start.
        assert!(matches!(
            cd.phase(Duration::from_secs(1)),
            Phase::Count { numeral: 3, .. }
        ));
    }

    #[test]
    fn lines_and_copy() {
        assert_eq!(
            start_line(&c(3)),
            "start seq=4 from=cursor trigger=shortcut seconds=3 from_us=12400000"
        );
        assert_eq!(tick_line(4, 2, "queued"), "tick seq=4 n=2 sound=queued");
        assert_eq!(
            cancelled_line(4, "blocked", "switch_not_ready"),
            "cancelled seq=4 reason=blocked detail=switch_not_ready"
        );
        assert_eq!(done_line(4), "done seq=4");
        assert_eq!(
            skipped_line(PlayFrom::Start, PlayTrigger::Button),
            "skipped from=start trigger=button"
        );
        assert_eq!(
            sub_line(12_400_000),
            "Starting from 0:12 \u{b7} hands off the controller"
        );
    }
}
