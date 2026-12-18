//! Playback as the app sees it (Story 6.1; AD-15, AD-16, E5-A4): the
//! state of the play the app asked for, its transitions from the worker's
//! snapshot (always by play id, never by counting events), the `play` log
//! lines, the copy of both Play buttons and the gating order (Story 6.2).
//! Pure: no egui (G.43 checks the source).

use ocb_services::stream::{PlayEnd, PlayView};

use crate::gating::Block;
use crate::leds::Leds;

/// The app's playback state. `id` is the id of the `WorkerCommand::Play`
/// the app sent; the worker's snapshot names the same id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Playback {
    /// Nothing asked for, or the last play ended.
    #[default]
    Idle,
    /// The Play command is in the worker's queue; the snapshot does not
    /// name it yet.
    Requested {
        /// The play's id.
        id: u64,
    },
    /// The snapshot shows the play as active.
    Playing {
        /// The play's id.
        id: u64,
    },
    /// STOP was asked for; the worker's end for this id is awaited.
    Stopping {
        /// The play's id.
        id: u64,
    },
    /// The worker ended the play while the session's STOP still waits for
    /// its ACK (Story 6.5 D7): still busy until the session leaves
    /// `Stopping` or [`SETTLE_LIMIT`] passed. [`Playback::observe`] is not
    /// called in this state.
    Settling {
        /// The play's id.
        id: u64,
    },
}

/// The longest a play stays [`Playback::Settling`] (Story 6.5 D7): the
/// worker's own wait for a STOP's ACK before a Play (`PLAY_WAIT_US`).
pub const SETTLE_LIMIT: std::time::Duration = std::time::Duration::from_millis(500);

/// How a settle ended (the `play settled` line's `by=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettledBy {
    /// The session left `Stopping` for `Connected` (the STOP's ACK), or was
    /// already `Connected` when the play's end was first seen (`after_us=0`:
    /// the ACK came first, or the play ended with no STOP pending).
    Ack,
    /// The session left `Stopping` otherwise (the port went or reopened), or
    /// was neither `Stopping` nor `Connected` at the end (`after_us=0`).
    Port,
    /// [`SETTLE_LIMIT`] passed.
    Timeout,
    /// The worker thread ended while the play settled (Story 6.6 review 2
    /// N4): the end it had already sent is applied.
    Worker,
}

impl SettledBy {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ack => "ack",
            Self::Port => "port",
            Self::Timeout => "timeout",
            Self::Worker => "worker",
        }
    }
}

/// The text of the `play settled` line.
#[must_use]
pub fn settled_line(id: u64, after_us: u64, by: SettledBy) -> String {
    format!("settled id={id} after_us={after_us} by={}", by.as_str())
}

/// The text of the `play locked` line (Story 6.5 D6): an action ignored
/// while a play is not idle (`drop`, `open`).
#[must_use]
pub fn locked_line(action: &str) -> String {
    format!("locked action={action}")
}

impl Playback {
    /// The id of the play the state is about.
    #[must_use]
    pub fn id(self) -> Option<u64> {
        match self {
            Self::Idle => None,
            Self::Requested { id }
            | Self::Playing { id }
            | Self::Stopping { id }
            | Self::Settling { id } => Some(id),
        }
    }

    /// Anything but idle.
    #[must_use]
    pub fn active(self) -> bool {
        self != Self::Idle
    }

    /// The next state for the worker's latest `view`, and the end that
    /// made it idle (if any). Ids decide: an end or an active play of
    /// another id changes nothing.
    #[must_use]
    pub fn observe(self, view: &PlayView) -> (Self, Option<PlayEnd>) {
        let Some(id) = self.id() else {
            return (self, None);
        };
        if let Some(end) = view.last_end.filter(|e| e.id == id) {
            return (Self::Idle, Some(end));
        }
        match self {
            Self::Requested { id } if view.active.is_some_and(|a| a.id == id) => {
                (Self::Playing { id }, None)
            }
            other => (other, None),
        }
    }
}

/// Which Play (Story 6.2 D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayFrom {
    /// Play from cursor (Cmd/Ctrl+Enter).
    Cursor,
    /// Play from start (Cmd/Ctrl+Shift+Enter).
    Start,
}

impl PlayFrom {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Start => "start",
        }
    }
}

/// What asked for the Play (Story 6.2 D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayTrigger {
    /// The bottom-bar button (click, Enter with focus, AccessKit).
    Button,
    /// The global shortcut.
    Shortcut,
    /// The interruption banner's Resume (Story 6.6): a Play from cursor.
    Resume,
    /// The end card's Play again (Story 6.7): the finished run's Play.
    Again,
}

impl PlayTrigger {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Shortcut => "shortcut",
            Self::Resume => "resume",
            Self::Again => "again",
        }
    }
}

/// Play from cursor's label (`EXPERIENCE.md:139`).
pub const PLAY_CURSOR_LABEL: &str = "Play from cursor";
/// Play from cursor's enabled tooltip, before the position and a full
/// stop (draft; the position appears in tooltips too, `EXPERIENCE.md:187`).
pub const PLAY_CURSOR_TOOLTIP_PREFIX: &str = "Play the song on the Switch from ";
/// Play from start's label (`EXPERIENCE.md:139`).
pub const PLAY_START_LABEL: &str = "Play from start";
/// Play from start's sub-line: always t = 0.
pub const PLAY_START_SUB: &str = "0:00";
/// The enabled tooltip (draft).
pub const PLAY_START_TOOLTIP: &str = "Play the song on the Switch from the start.";
/// Disabled: a link block (`EXPERIENCE.md:138`), then the LED's fix line.
pub const PLAY_OFF_LINKS: &str = "Play needs all three lights on.";
/// Disabled: a required firmware update (`EXPERIENCE.md:138`), then
/// `leds::REQUIRED_FIX`.
pub const PLAY_OFF_FIRMWARE: &str = "Play needs a firmware update.";
/// Disabled: no song (`EXPERIENCE.md:138, 225`).
pub const PLAY_OFF_NO_SONG: &str = "Load a song to enable Play.";
/// Disabled: a load or recompile is on its way (draft).
pub const PLAY_OFF_UPDATING: &str = "Wait for the song to update.";
/// Disabled: a song is playing (draft).
pub const PLAY_OFF_PLAYING: &str = "A song is playing.";
/// Disabled: too-short notes, after "N notes too short" (`EXPERIENCE.md:138`).
pub const PLAY_OFF_TOO_SHORT_SUFFIX: &str = " \u{2013} slow down to play.";
/// Disabled: the text score has errors (`EXPERIENCE.md:138`).
pub const PLAY_OFF_INVALID_SCORE: &str = "Fix the score errors to enable Play.";
/// The fix of a link LED that has no fix line yet (draft).
pub const PLAY_FIX_WAIT: &str = "wait a moment.";

/// Every fixed string of the Play buttons (the banned-words check).
pub const COPY: [&str; 14] = [
    PLAY_CURSOR_LABEL,
    PLAY_CURSOR_TOOLTIP_PREFIX,
    PLAY_START_LABEL,
    PLAY_START_SUB,
    PLAY_START_TOOLTIP,
    PLAY_OFF_LINKS,
    PLAY_OFF_FIRMWARE,
    PLAY_OFF_NO_SONG,
    PLAY_OFF_UPDATING,
    PLAY_OFF_PLAYING,
    PLAY_OFF_TOO_SHORT_SUFFIX,
    PLAY_OFF_INVALID_SCORE,
    PLAY_FIX_WAIT,
    crate::leds::REQUIRED_FIX,
];

/// Why the app refused a Play request (the `play refused` line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The gate is closed (a link reason or a firmware update).
    Blocked,
    /// A play is already requested, playing or stopping (or a STOP is
    /// still to be resent).
    Busy,
    /// No song is loaded.
    NoSong,
    /// A load or recompile is on its way.
    Updating,
    /// Notes too short at this tempo.
    TooShort,
    /// The text score has errors.
    InvalidScore,
    /// The gamepad holds an input (rule 8c would STOP the new piece).
    Pad,
    /// STOP was asked for in the same frame.
    Stop,
    /// A dialog, the Settings modal or the file picker is open.
    Dialog,
}

impl Refused {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Busy => "busy",
            Self::NoSong => "no_song",
            Self::Updating => "updating",
            Self::TooShort => "too_short",
            Self::InvalidScore => "invalid_score",
            Self::Pad => "pad",
            Self::Stop => "stop",
            Self::Dialog => "dialog",
        }
    }
}

/// The text of the `play requested` line.
#[must_use]
pub fn requested_line(
    id: u64,
    from: PlayFrom,
    from_us: u64,
    trigger: PlayTrigger,
    events: usize,
    lead_us: u32,
    command: &str,
) -> String {
    format!(
        "requested id={id} from={} from_us={from_us} trigger={} events={events} lead_us={lead_us} command={command}",
        from.as_str(),
        trigger.as_str()
    )
}

/// The text of the `play refused` line.
#[must_use]
pub fn refused_line(reason: Refused, from: PlayFrom, trigger: PlayTrigger) -> String {
    format!(
        "refused reason={} from={} trigger={}",
        reason.as_str(),
        from.as_str(),
        trigger.as_str()
    )
}

/// The text of the `play idle` line for a worker end.
#[must_use]
pub fn idle_line(end: &PlayEnd) -> String {
    format!(
        "idle id={} reason={} detail={}",
        end.id,
        end.reason.as_str(),
        end.reason.detail()
    )
}

/// The text of the `play idle` line when the worker stopped publishing
/// (Story 6.6 AC 3).
#[must_use]
pub fn stalled_line(id: u64) -> String {
    format!("idle id={id} reason=worker_stalled detail=-")
}

/// The text of the `play idle` line when the worker is gone.
#[must_use]
pub fn worker_gone_line(id: u64) -> String {
    format!("idle id={id} reason=worker_gone detail=-")
}

/// What decides whether Play can start (Story 6.1 D8, 6.2 D4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The gate's Play block (a link reason, a firmware update, or
    /// `Block::Playing` while a play is not idle).
    pub gate: Option<Block>,
    /// A song is loaded.
    pub song: bool,
    /// The song is current: no load or recompile on its way.
    pub current: bool,
    /// The song's too-short notes.
    pub too_short: usize,
    /// The text score's errors.
    pub score_errors: usize,
    /// A play is requested, playing or stopping.
    pub active: bool,
    /// The gamepad holds an input.
    pub pad: bool,
    /// A STOP the worker's queue refused is still to be resent.
    pub stop_pending: bool,
}

/// The first reason Play cannot start (Story 6.2 D4): the gate's link or
/// firmware block (Bridge › firmware › Controller › Switch, ordered by
/// `gating::evaluate`) › playing › no song › updating (also a typed BPM not
/// yet committed) › too-short notes › invalid score › a STOP still to be
/// resent (as playing) › the gamepad's hold; `None` when it can.
#[must_use]
pub fn first_refusal(f: Facts) -> Option<Refused> {
    let link = f.gate.filter(|b| *b != Block::Playing);
    if link.is_some() {
        Some(Refused::Blocked)
    } else if f.active || f.gate == Some(Block::Playing) {
        Some(Refused::Busy)
    } else if !f.song {
        Some(Refused::NoSong)
    } else if !f.current {
        Some(Refused::Updating)
    } else if f.too_short > 0 {
        Some(Refused::TooShort)
    } else if f.score_errors > 0 {
        Some(Refused::InvalidScore)
    } else if f.stop_pending {
        // Nothing plays: a STOP still to be resent would stop the new play.
        Some(Refused::Busy)
    } else if f.pad {
        Some(Refused::Pad)
    } else {
        None
    }
}

/// The fix line of a link block (Story 6.2 D6): "<Label>: <fix>", the fix
/// being the first fix line of the LED the block names with its first
/// letter lowercased, or [`PLAY_FIX_WAIT`] when that LED has none.
#[must_use]
pub fn link_fix_line(block: Block, leds: &Leds) -> String {
    let led = match block {
        Block::ControllerLink => &leds.bridge_controller,
        Block::SwitchNotReady => &leds.switch,
        _ => &leds.pc_bridge,
    };
    let fix = led.tooltip.get(1).map_or_else(
        || PLAY_FIX_WAIT.to_owned(),
        |f| {
            let mut c = f.chars();
            c.next().map_or_else(String::new, |first| {
                first.to_lowercase().chain(c).collect::<String>()
            })
        },
    );
    format!("{}: {fix}", led.label)
}

/// The disabled tooltip for `refusal` (Story 6.2 D6), shared by both Play
/// buttons; `None` for a refusal that leaves them enabled (the gamepad's
/// hold, D8 of 6.1) or none.
#[must_use]
pub fn off_tooltip(
    refusal: Option<Refused>,
    gate: Option<Block>,
    leds: &Leds,
    too_short: usize,
) -> Option<String> {
    Some(match refusal? {
        Refused::Blocked => match gate {
            Some(Block::FirmwareUpdate { .. }) => {
                format!("{PLAY_OFF_FIRMWARE}\n{}", crate::leds::REQUIRED_FIX)
            }
            Some(b) => format!("{PLAY_OFF_LINKS}\n{}", link_fix_line(b, leds)),
            None => PLAY_OFF_LINKS.to_owned(),
        },
        Refused::Busy => PLAY_OFF_PLAYING.to_owned(),
        Refused::NoSong => PLAY_OFF_NO_SONG.to_owned(),
        Refused::Updating => PLAY_OFF_UPDATING.to_owned(),
        Refused::TooShort => format!(
            "{}{PLAY_OFF_TOO_SHORT_SUFFIX}",
            crate::song::too_short_text(too_short)
        ),
        Refused::InvalidScore => PLAY_OFF_INVALID_SCORE.to_owned(),
        // Never a refusal of `first_refusal` (`Stop`, `Dialog`), or one that
        // leaves the buttons enabled (`Pad`).
        Refused::Pad | Refused::Stop | Refused::Dialog => return None,
    })
}

/// A Play button as data (Story 6.2 D7).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayButton {
    /// It can start a play now.
    pub enabled: bool,
    /// Its tooltip: what it does, or the first reason it is off and its fix.
    pub tooltip: String,
    /// The sub-line: the start position.
    pub sub: String,
}

/// The Play button `from` for the first refusal (Story 6.2 D6, D7):
/// enabled with its own tooltip, or disabled with the shared reason.
/// `start_us` is where Play from cursor would start (`song::play_start_us`).
#[must_use]
pub fn button(
    from: PlayFrom,
    refusal: Option<Refused>,
    gate: Option<Block>,
    leds: &Leds,
    start_us: u64,
    too_short: usize,
) -> PlayButton {
    let sub = match from {
        PlayFrom::Cursor => crate::song::clock(start_us),
        PlayFrom::Start => PLAY_START_SUB.to_owned(),
    };
    match off_tooltip(refusal, gate, leds, too_short) {
        Some(tooltip) => PlayButton {
            enabled: false,
            tooltip,
            sub,
        },
        None => PlayButton {
            enabled: true,
            tooltip: match from {
                PlayFrom::Cursor => format!("{PLAY_CURSOR_TOOLTIP_PREFIX}{sub}."),
                PlayFrom::Start => PLAY_START_TOOLTIP.to_owned(),
            },
            sub,
        },
    }
}
