//! The interruption banner as data (Story 6.6; UX-DR45; E5-A4): which play
//! ends and which cancelled countdowns show a banner and with which cause
//! ([`cause_of_end`], [`cause_of_block`]), its tab and text
//! ([`tab_of`], [`text`]), the one banner up ([`Banner`]) and the `banner`
//! log lines. The cursor's resume point is `song::resume_point`. Pure: no
//! egui (G.55 checks the source).

use ocb_core::link::AbandonReason;
use ocb_core::protocol::{EventCode, NakReason};
use ocb_services::stream::{PlayEndReason, Refusal, Watchdog};

use crate::gating::Block;

/// Why playback stopped early or could not start (the banner's cause; its
/// log value is [`Cause::as_str`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// `EVENT UNDERRUN`: the queue ran dry.
    Underrun,
    /// `EVENT LATE`: an event was overdue.
    Late,
    /// The bridge ↔ controller link went down.
    LinkLost,
    /// `EVENT USB_SUSPENDED`: the Switch went to sleep.
    UsbSuspended,
    /// The bridge's port went away.
    BridgeUnplugged,
    /// The bridge is listed but not ready.
    BridgeNotReady,
    /// No STATUS for the play watchdog's limit.
    ControllerSilent,
    /// The console is not ready.
    SwitchNotReady,
    /// The controller latched an abort with no (or an unknown) EVENT.
    ControllerStopped,
    /// The controller rebooted.
    ControllerRestarted,
    /// A semantic NAK, a local refusal, or a lost refusal of START.
    Refused,
    /// The controller needs a firmware update.
    Firmware,
    /// The serial worker stopped publishing (or ended).
    Worker,
}

impl Cause {
    /// Every cause (tests).
    pub const ALL: [Self; 13] = [
        Self::Underrun,
        Self::Late,
        Self::LinkLost,
        Self::UsbSuspended,
        Self::BridgeUnplugged,
        Self::BridgeNotReady,
        Self::ControllerSilent,
        Self::SwitchNotReady,
        Self::ControllerStopped,
        Self::ControllerRestarted,
        Self::Refused,
        Self::Firmware,
        Self::Worker,
    ];

    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Underrun => "underrun",
            Self::Late => "late",
            Self::LinkLost => "link_lost",
            Self::UsbSuspended => "usb_suspended",
            Self::BridgeUnplugged => "bridge_unplugged",
            Self::BridgeNotReady => "bridge_not_ready",
            Self::ControllerSilent => "controller_silent",
            Self::SwitchNotReady => "switch_not_ready",
            Self::ControllerStopped => "controller_stopped",
            Self::ControllerRestarted => "controller_restarted",
            Self::Refused => "refused",
            Self::Firmware => "firmware",
            Self::Worker => "worker",
        }
    }
}

/// The banner's name tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    /// "Playback stopped": the play reached its song.
    Stopped,
    /// "Playback couldn’t start".
    NotStarted,
    /// The import failure's "Couldn’t open" (Story 5.7).
    Import,
}

impl Tab {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::NotStarted => "not_started",
            Self::Import => "import",
        }
    }

    /// The tab's painted text.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stopped => TAB_STOPPED,
            Self::NotStarted => TAB_NOT_STARTED,
            Self::Import => TAB_IMPORT,
        }
    }
}

/// The import failure's tab (Story 5.7; `ui::note_view::BANNER_TAB`
/// re-exports it, so this model needs no UI module: review 1 L10).
pub const TAB_IMPORT: &str = "Couldn\u{2019}t open";
/// The tab of a play that stopped after reaching its song.
pub const TAB_STOPPED: &str = "Playback stopped";
/// The tab of a play that never reached its song.
pub const TAB_NOT_STARTED: &str = "Playback couldn\u{2019}t start";
/// Resume's label before the time ("Resume from 1:12").
pub const RESUME_PREFIX: &str = "Resume from ";
/// The Details link.
pub const DETAILS: &str = "Details";

/// The reason of a failed Details open in its `details … result=error`
/// line: fixed, as the opener's own error may name the log folder (its
/// path holds the user's name; review 1 L9).
pub const DETAILS_OPEN_FAILED: &str = "open failed";

/// The fixed strings of the banner (the banned-words check also runs on
/// every [`cause_text`] and [`fix_text`]).
pub const COPY: [&str; 4] = [TAB_STOPPED, TAB_NOT_STARTED, RESUME_PREFIX, DETAILS];

/// The cause of a play's end, `None` for the ends that show no banner
/// (`Done`: 6.7's end card; `Stopped`: the user's STOP; `Closed`:
/// shutdown or the probe window). Story 6.6 AC 4.
#[must_use]
pub fn cause_of_end(r: &PlayEndReason) -> Option<Cause> {
    Some(match r {
        PlayEndReason::Done | PlayEndReason::Stopped | PlayEndReason::Closed => return None,
        PlayEndReason::Abandoned(a) => match a {
            AbandonReason::ControllerAborted { event } => match event {
                Some(EventCode::Underrun) => Cause::Underrun,
                Some(EventCode::Late) => Cause::Late,
                Some(EventCode::UsbSuspended) => Cause::UsbSuspended,
                _ => Cause::ControllerStopped,
            },
            AbandonReason::LinkLost | AbandonReason::Nak(NakReason::NoLink) => Cause::LinkLost,
            AbandonReason::ControllerRebooted => Cause::ControllerRestarted,
            AbandonReason::Nak(NakReason::NotReady) => Cause::SwitchNotReady,
            AbandonReason::Nak(_) | AbandonReason::NotPlaying => Cause::Refused,
        },
        PlayEndReason::Failed(_) => Cause::Refused,
        PlayEndReason::PortLost => Cause::BridgeUnplugged,
        PlayEndReason::Watchdog(w) => match w {
            Watchdog::NoStatus => Cause::ControllerSilent,
            Watchdog::NotReady => Cause::SwitchNotReady,
            Watchdog::NoLink => Cause::LinkLost,
        },
        PlayEndReason::Refused(f) => match f {
            Refusal::NoLink => Cause::LinkLost,
            Refusal::NotReady => Cause::SwitchNotReady,
            Refusal::NoPort => Cause::BridgeUnplugged,
            Refusal::Incompatible => Cause::Firmware,
            _ => Cause::Refused,
        },
    })
}

/// The cause of a countdown cancelled by a gate block (Story 6.6 AC 4);
/// `None` for `Playing` (never a link reason).
#[must_use]
pub fn cause_of_block(b: Block) -> Option<Cause> {
    Some(match b {
        Block::Worker => Cause::Worker,
        Block::NoBridge => Cause::BridgeUnplugged,
        Block::BridgeNotReady => Cause::BridgeNotReady,
        Block::FirmwareUpdate { .. } => Cause::Firmware,
        Block::ControllerLink => Cause::LinkLost,
        Block::SwitchNotReady => Cause::SwitchNotReady,
        Block::Playing => return None,
    })
}

/// The tab: "couldn’t start" when the play never reached its song
/// (`started` false), else "stopped", whatever the cause (AC 6 as changed
/// by review 1 L1: a refusal mid-song is "Playback stopped at m:ss – the
/// controller refused the song", as its Resume time says).
#[must_use]
pub fn tab_of(_cause: Cause, started: bool) -> Tab {
    if started {
        Tab::Stopped
    } else {
        Tab::NotStarted
    }
}

/// What happened, in the banner's sentence (AC 6; drafts where
/// `EXPERIENCE.md` has none).
#[must_use]
pub const fn cause_text(c: Cause) -> &'static str {
    match c {
        Cause::Underrun => "notes didn\u{2019}t arrive in time",
        Cause::Late => "the timing slipped",
        Cause::LinkLost => "the two boards lost contact",
        Cause::UsbSuspended => "the Switch went to sleep",
        Cause::BridgeUnplugged => "the bridge was unplugged",
        Cause::BridgeNotReady => "the bridge isn\u{2019}t answering",
        Cause::ControllerSilent => "the controller stopped answering",
        Cause::SwitchNotReady => "the Switch isn\u{2019}t ready",
        Cause::ControllerStopped => "the controller stopped the song",
        Cause::ControllerRestarted => "the controller restarted",
        Cause::Refused => "the controller refused the song",
        Cause::Firmware => "the controller needs a firmware update",
        Cause::Worker => "the app stopped hearing from the bridge",
    }
}

/// What to do about it (AC 6).
#[must_use]
pub const fn fix_text(c: Cause) -> &'static str {
    match c {
        Cause::Underrun => "Close heavy apps, then Resume.",
        Cause::Late | Cause::ControllerStopped => "Resume to try again.",
        Cause::LinkLost => "Check the wires, then Resume.",
        Cause::UsbSuspended | Cause::SwitchNotReady => {
            "Wake it, take the ocarina out, then Resume."
        }
        Cause::BridgeUnplugged => "Plug it back in, then Resume.",
        Cause::BridgeNotReady => "Check its USB cable, then Resume.",
        Cause::ControllerSilent => "Check its cable and wake the Switch, then Resume.",
        Cause::ControllerRestarted => {
            "Wake the Switch if it\u{2019}s asleep, take the ocarina out, then Resume."
        }
        Cause::Refused => "Resume to try again; Details shows the log.",
        Cause::Firmware => "Update the firmware, then Resume.",
        Cause::Worker => "Restart the app, then Resume.",
    }
}

/// The banner's text (AC 6): "Playback stopped at m:ss – cause. fix" or
/// "Playback couldn’t start – cause. fix"; `at_us` is the resume point.
#[must_use]
pub fn text(cause: Cause, tab: Tab, at_us: u64) -> String {
    let (c, f) = (cause_text(cause), fix_text(cause));
    match tab {
        Tab::Stopped => format!(
            "Playback stopped at {} \u{2013} {c}. {f}",
            crate::song::clock(at_us)
        ),
        Tab::NotStarted | Tab::Import => {
            format!("Playback couldn\u{2019}t start \u{2013} {c}. {f}")
        }
    }
}

/// What the banner up is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BannerKind {
    /// The import failure (Story 5.7): its text, Dismiss only.
    Import {
        /// The text.
        text: String,
    },
    /// A play that stopped early or could not start.
    Play {
        /// "Playback stopped" or "couldn’t start".
        tab: Tab,
        /// Why.
        cause: Cause,
        /// The text as painted.
        text: String,
        /// The play it explains (`PlayEnd.id` = `PlayRun.id`), if any.
        play_id: Option<u64>,
        /// The countdown it explains, if any.
        countdown_seq: Option<u64>,
        /// The resume point (song µs) its text shows.
        at_us: u64,
    },
}

impl BannerKind {
    /// A play banner for `cause`; `started` says the play reached its song.
    #[must_use]
    pub fn play(
        cause: Cause,
        started: bool,
        at_us: u64,
        play_id: Option<u64>,
        countdown_seq: Option<u64>,
    ) -> Self {
        let tab = tab_of(cause, started);
        Self::Play {
            tab,
            cause,
            text: text(cause, tab, at_us),
            play_id,
            countdown_seq,
            at_us,
        }
    }

    /// The tab.
    #[must_use]
    pub fn tab(&self) -> Tab {
        match self {
            Self::Import { .. } => Tab::Import,
            Self::Play { tab, .. } => *tab,
        }
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Import { text } | Self::Play { text, .. } => text,
        }
    }

    /// The cause (play banners).
    #[must_use]
    pub fn cause(&self) -> Option<Cause> {
        match self {
            Self::Import { .. } => None,
            Self::Play { cause, .. } => Some(*cause),
        }
    }

    /// A play banner (Resume and Details).
    #[must_use]
    pub fn is_play(&self) -> bool {
        matches!(self, Self::Play { .. })
    }

    /// This banner with its resume point moved to `at_us` (a tempo edit
    /// rescales the cursor, review 1 L5): the text follows; an import
    /// banner is unchanged.
    #[must_use]
    pub fn at(self, at_us: u64) -> Self {
        match self {
            Self::Play {
                tab,
                cause,
                play_id,
                countdown_seq,
                ..
            } => Self::Play {
                tab,
                cause,
                text: text(cause, tab, at_us),
                play_id,
                countdown_seq,
                at_us,
            },
            other @ Self::Import { .. } => other,
        }
    }
}

/// Which banners an action drawn with `seq` acts on (AC 9, 10; E5-A4):
/// only the banner up, and only if it has that seq; Resume and Details
/// (`play_only`) only on a play banner. Dismiss closes either kind.
#[must_use]
pub fn acts_on(up: Option<&Banner>, seq: u64, play_only: bool) -> bool {
    up.is_some_and(|b| b.seq == seq && (!play_only || b.kind.is_play()))
}

/// The one banner up, named by its sequence number (E5-A4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// Its sequence number: Resume, Dismiss and Details act only on the
    /// banner they were drawn with.
    pub seq: u64,
    /// What it shows.
    pub kind: BannerKind,
}

/// Why a banner closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseBy {
    /// Its Dismiss.
    Dismiss,
    /// Its Resume (not refused).
    Resume,
    /// Any Play that started.
    Play,
    /// A new song.
    Song,
    /// A new banner.
    Replaced,
}

impl CloseBy {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dismiss => "dismiss",
            Self::Resume => "resume",
            Self::Play => "play",
            Self::Song => "song",
            Self::Replaced => "replaced",
        }
    }
}

fn or_dash(v: Option<u64>) -> String {
    v.map_or_else(|| "-".to_owned(), |n| n.to_string())
}

/// `shown seq=<n> kind=<play|import> tab=<…> cause=<…|-> play_id=<n|->
/// countdown_seq=<n|-> at_us=<n|->`.
#[must_use]
pub fn shown_line(b: &Banner) -> String {
    match &b.kind {
        BannerKind::Import { .. } => format!(
            "shown seq={} kind=import tab=import cause=- play_id=- countdown_seq=- at_us=-",
            b.seq
        ),
        BannerKind::Play {
            tab,
            cause,
            play_id,
            countdown_seq,
            at_us,
            ..
        } => format!(
            "shown seq={} kind=play tab={} cause={} play_id={} countdown_seq={} at_us={at_us}",
            b.seq,
            tab.as_str(),
            cause.as_str(),
            or_dash(*play_id),
            or_dash(*countdown_seq)
        ),
    }
}

/// `closed seq=<n> by=<…>`.
#[must_use]
pub fn closed_line(seq: u64, by: CloseBy) -> String {
    format!("closed seq={seq} by={}", by.as_str())
}

/// `resume seq=<n>`.
#[must_use]
pub fn resume_line(seq: u64) -> String {
    format!("resume seq={seq}")
}

/// `details seq=<n> result=requested|opened`, or `… result=error
/// reason="<text>"` for `Err`.
#[must_use]
pub fn details_line(seq: u64, result: Result<&str, &str>) -> String {
    match result {
        Ok(r) => format!("details seq={seq} result={r}"),
        Err(reason) => format!(
            "details seq={seq} result=error reason=\"{}\"",
            ocb_services::profiles::detail(reason)
        ),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use ocb_core::link::CommandError;

    fn aborted(e: Option<EventCode>) -> PlayEndReason {
        PlayEndReason::Abandoned(AbandonReason::ControllerAborted { event: e })
    }

    /// G.55 (AC 4): every arm of `PlayEndReason`.
    #[test]
    fn g55_cause_of_end_table() {
        use Cause as C;
        let table: Vec<(PlayEndReason, Option<Cause>)> = vec![
            (PlayEndReason::Done, None),
            (PlayEndReason::Stopped, None),
            (PlayEndReason::Closed, None),
            (aborted(Some(EventCode::Underrun)), Some(C::Underrun)),
            (aborted(Some(EventCode::Late)), Some(C::Late)),
            (
                aborted(Some(EventCode::UsbSuspended)),
                Some(C::UsbSuspended),
            ),
            (aborted(None), Some(C::ControllerStopped)),
            (
                aborted(Some(EventCode::Unknown(0xEE))),
                Some(C::ControllerStopped),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::LinkLost),
                Some(C::LinkLost),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::ControllerRebooted),
                Some(C::ControllerRestarted),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::NotReady)),
                Some(C::SwitchNotReady),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::NoLink)),
                Some(C::LinkLost),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::Order)),
                Some(C::Refused),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::Aborted)),
                Some(C::Refused),
            ),
            (
                PlayEndReason::Abandoned(AbandonReason::NotPlaying),
                Some(C::Refused),
            ),
            (PlayEndReason::Failed(CommandError::Order), Some(C::Refused)),
            (PlayEndReason::PortLost, Some(C::BridgeUnplugged)),
            (
                PlayEndReason::Watchdog(Watchdog::NoStatus),
                Some(C::ControllerSilent),
            ),
            (
                PlayEndReason::Watchdog(Watchdog::NotReady),
                Some(C::SwitchNotReady),
            ),
            (PlayEndReason::Watchdog(Watchdog::NoLink), Some(C::LinkLost)),
            (PlayEndReason::Refused(Refusal::NoLink), Some(C::LinkLost)),
            (
                PlayEndReason::Refused(Refusal::NotReady),
                Some(C::SwitchNotReady),
            ),
            (
                PlayEndReason::Refused(Refusal::NoPort),
                Some(C::BridgeUnplugged),
            ),
            (
                PlayEndReason::Refused(Refusal::Incompatible),
                Some(C::Firmware),
            ),
            (PlayEndReason::Refused(Refusal::Busy), Some(C::Refused)),
            (PlayEndReason::Refused(Refusal::Stopping), Some(C::Refused)),
            (PlayEndReason::Refused(Refusal::NoCredit), Some(C::Refused)),
        ];
        for (r, want) in table {
            assert_eq!(cause_of_end(&r), want, "{r:?}");
        }
    }

    /// G.55 (AC 4): every gate block.
    #[test]
    fn g55_cause_of_block_table() {
        let want = [
            Some(Cause::Worker),
            Some(Cause::BridgeUnplugged),
            Some(Cause::BridgeNotReady),
            Some(Cause::Firmware),
            Some(Cause::LinkLost),
            Some(Cause::SwitchNotReady),
            None,
        ];
        for (b, w) in Block::samples().into_iter().zip(want) {
            assert_eq!(cause_of_block(b), w, "{b:?}");
        }
    }

    /// G.55 (AC 6): the tab.
    #[test]
    fn g55_tab_of() {
        // Review 1 L1: a refusal mid-song is "stopped" too.
        for c in Cause::ALL {
            assert_eq!(tab_of(c, false), Tab::NotStarted, "{c:?}");
            assert_eq!(tab_of(c, true), Tab::Stopped, "{c:?}");
        }
        assert_eq!(
            BannerKind::play(Cause::Refused, true, 151_000_000, Some(1), None).text(),
            "Playback stopped at 2:31 \u{2013} the controller refused the song. Resume to try again; Details shows the log."
        );
        assert_eq!(Tab::Stopped.label(), "Playback stopped");
        assert_eq!(Tab::NotStarted.label(), "Playback couldn\u{2019}t start");
        assert_eq!(Tab::Import.label(), "Couldn\u{2019}t open");
    }

    /// G.55 (AC 6): the exact text of every cause, in both forms.
    #[test]
    fn g55_text_exact() {
        let want: [(Cause, &str, &str); 13] = [
            (
                Cause::Underrun,
                "notes didn\u{2019}t arrive in time",
                "Close heavy apps, then Resume.",
            ),
            (Cause::Late, "the timing slipped", "Resume to try again."),
            (
                Cause::LinkLost,
                "the two boards lost contact",
                "Check the wires, then Resume.",
            ),
            (
                Cause::UsbSuspended,
                "the Switch went to sleep",
                "Wake it, take the ocarina out, then Resume.",
            ),
            (
                Cause::BridgeUnplugged,
                "the bridge was unplugged",
                "Plug it back in, then Resume.",
            ),
            (
                Cause::BridgeNotReady,
                "the bridge isn\u{2019}t answering",
                "Check its USB cable, then Resume.",
            ),
            (
                Cause::ControllerSilent,
                "the controller stopped answering",
                "Check its cable and wake the Switch, then Resume.",
            ),
            (
                Cause::SwitchNotReady,
                "the Switch isn\u{2019}t ready",
                "Wake it, take the ocarina out, then Resume.",
            ),
            (
                Cause::ControllerStopped,
                "the controller stopped the song",
                "Resume to try again.",
            ),
            (
                Cause::ControllerRestarted,
                "the controller restarted",
                "Wake the Switch if it\u{2019}s asleep, take the ocarina out, then Resume.",
            ),
            (
                Cause::Refused,
                "the controller refused the song",
                "Resume to try again; Details shows the log.",
            ),
            (
                Cause::Firmware,
                "the controller needs a firmware update",
                "Update the firmware, then Resume.",
            ),
            (
                Cause::Worker,
                "the app stopped hearing from the bridge",
                "Restart the app, then Resume.",
            ),
        ];
        assert_eq!(
            want.iter().map(|w| w.0).collect::<Vec<_>>(),
            Cause::ALL.to_vec()
        );
        for (c, cause, fix) in want {
            assert_eq!(
                text(c, Tab::Stopped, 72_400_000),
                format!("Playback stopped at 1:12 \u{2013} {cause}. {fix}")
            );
            assert_eq!(
                text(c, Tab::NotStarted, 72_400_000),
                format!("Playback couldn\u{2019}t start \u{2013} {cause}. {fix}")
            );
        }
        assert_eq!(
            text(Cause::UsbSuspended, Tab::Stopped, 72_000_000),
            "Playback stopped at 1:12 \u{2013} the Switch went to sleep. Wake it, take the ocarina out, then Resume."
        );
    }

    /// G.55 (AC 6, NFR-06): every string passes the banned-words check.
    #[test]
    fn g55_copy_banned_words() {
        let mut all: Vec<String> = COPY.iter().map(|s| (*s).to_owned()).collect();
        for c in Cause::ALL {
            all.push(cause_text(c).to_owned());
            all.push(fix_text(c).to_owned());
            all.push(text(c, Tab::Stopped, 0));
            all.push(text(c, Tab::NotStarted, 0));
        }
        for s in &all {
            assert_eq!(crate::leds::banned_word(s), None, "{s}");
        }
    }

    /// G.55 (AC 9, 10; review 1 L7): an action acts only on the banner up
    /// with its seq; Resume and Details only on a play banner.
    #[test]
    fn g55_acts_on_its_seq() {
        let play = Banner {
            seq: 4,
            kind: BannerKind::play(Cause::Late, true, 0, Some(1), None),
        };
        let import = Banner {
            seq: 5,
            kind: BannerKind::Import {
                text: "x".to_owned(),
            },
        };
        for play_only in [false, true] {
            assert!(acts_on(Some(&play), 4, play_only));
            assert!(!acts_on(Some(&play), 3, play_only), "an older seq");
            assert!(!acts_on(Some(&play), 5, play_only), "another seq");
            assert!(!acts_on(None, 4, play_only), "no banner up");
        }
        assert!(acts_on(Some(&import), 5, false), "Dismiss on an import");
        assert!(!acts_on(Some(&import), 5, true), "no Resume on an import");
    }

    /// G.55 (review 1 L5): a tempo edit moves the resume point; the text
    /// follows; an import banner stays.
    #[test]
    fn g55_banner_at() {
        let b = BannerKind::play(Cause::Underrun, true, 72_000_000, Some(2), None);
        let moved = b.at(144_000_000);
        assert_eq!(
            moved,
            BannerKind::play(Cause::Underrun, true, 144_000_000, Some(2), None)
        );
        assert!(moved.text().starts_with("Playback stopped at 2:24 "));
        let i = BannerKind::Import {
            text: "x".to_owned(),
        };
        assert_eq!(i.clone().at(5), i);
    }

    /// G.55 (AC 9): the `banner` lines.
    #[test]
    fn g55_lines() {
        let b = Banner {
            seq: 3,
            kind: BannerKind::play(Cause::Underrun, true, 1_500_000, Some(7), None),
        };
        assert_eq!(
            shown_line(&b),
            "shown seq=3 kind=play tab=stopped cause=underrun play_id=7 countdown_seq=- at_us=1500000"
        );
        let c = Banner {
            seq: 4,
            kind: BannerKind::play(Cause::SwitchNotReady, false, 0, None, Some(2)),
        };
        assert_eq!(
            shown_line(&c),
            "shown seq=4 kind=play tab=not_started cause=switch_not_ready play_id=- countdown_seq=2 at_us=0"
        );
        let i = Banner {
            seq: 5,
            kind: BannerKind::Import {
                text: "x".to_owned(),
            },
        };
        assert_eq!(
            shown_line(&i),
            "shown seq=5 kind=import tab=import cause=- play_id=- countdown_seq=- at_us=-"
        );
        assert_eq!(
            closed_line(5, CloseBy::Replaced),
            "closed seq=5 by=replaced"
        );
        assert_eq!(resume_line(3), "resume seq=3");
        assert_eq!(
            details_line(3, Ok("requested")),
            "details seq=3 result=requested"
        );
        assert_eq!(
            details_line(3, Err("no \"app\"")),
            "details seq=3 result=error reason=\"no \\\"app\\\"\""
        );
    }
}
