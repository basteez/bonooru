//! Playback as the app sees it (Story 6.1; AD-15, AD-16, E5-A4): the
//! state of the play the app asked for, its transitions from the worker's
//! snapshot (always by play id, never by counting events), the `play` log
//! lines and the copy of Play from start. Pure: no egui (G.43 checks the
//! source).

use ocb_services::stream::{PlayEnd, PlayView};

use crate::gating::Block;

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
}

impl Playback {
    /// The id of the play the state is about.
    #[must_use]
    pub fn id(self) -> Option<u64> {
        match self {
            Self::Idle => None,
            Self::Requested { id } | Self::Playing { id } | Self::Stopping { id } => Some(id),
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

/// Play from start's label (`EXPERIENCE.md:139`).
pub const PLAY_START_LABEL: &str = "Play from start";
/// Play from start's sub-line: always t = 0.
pub const PLAY_START_SUB: &str = "0:00";
/// The enabled tooltip (draft).
pub const PLAY_START_TOOLTIP: &str = "Play the song on the Switch from the start.";
/// Disabled: a link block (`EXPERIENCE.md:138`; the fix lines are Story 6.2).
pub const PLAY_OFF_LINKS: &str = "Play needs all three lights on.";
/// Disabled: a required firmware update (`EXPERIENCE.md:138`).
pub const PLAY_OFF_FIRMWARE: &str = "Play needs a firmware update.";
/// Disabled: no song (`EXPERIENCE.md:138, 225`).
pub const PLAY_OFF_NO_SONG: &str = "Load a song to enable Play.";
/// Disabled: a load or recompile is on its way (draft).
pub const PLAY_OFF_UPDATING: &str = "Wait for the song to update.";
/// Disabled: a song is playing (draft).
pub const PLAY_OFF_PLAYING: &str = "A song is playing.";

/// Every string of Play from start (the banned-words check).
pub const COPY: [&str; 8] = [
    PLAY_START_LABEL,
    PLAY_START_SUB,
    PLAY_START_TOOLTIP,
    PLAY_OFF_LINKS,
    PLAY_OFF_FIRMWARE,
    PLAY_OFF_NO_SONG,
    PLAY_OFF_UPDATING,
    PLAY_OFF_PLAYING,
];

/// Why the app refused a Play request (the `play refused` line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No song is loaded.
    NoSong,
    /// The gate is closed (a link reason or a firmware update).
    Blocked,
    /// A play is already requested, playing or stopping.
    Busy,
    /// The gamepad holds an input (rule 8c would STOP the new piece).
    Pad,
    /// A load or recompile is on its way.
    Updating,
    /// STOP was asked for in the same frame as the click.
    Stop,
}

impl Refused {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoSong => "no_song",
            Self::Blocked => "blocked",
            Self::Busy => "busy",
            Self::Pad => "pad",
            Self::Updating => "updating",
            Self::Stop => "stop",
        }
    }
}

/// The text of the `play requested` line.
#[must_use]
pub fn requested_line(id: u64, events: usize, lead_us: u32, command: &str) -> String {
    format!("requested id={id} from_us=0 events={events} lead_us={lead_us} command={command}")
}

/// The text of the `play refused` line.
#[must_use]
pub fn refused_line(reason: Refused) -> String {
    format!("refused reason={}", reason.as_str())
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

/// The text of the `play idle` line when the worker is gone.
#[must_use]
pub fn worker_gone_line(id: u64) -> String {
    format!("idle id={id} reason=worker_gone detail=-")
}

/// What decides whether Play from start can start (D8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The gate's Play block (a link reason, a firmware update, or
    /// `Block::Playing` while a play is not idle).
    pub gate: Option<Block>,
    /// A song is loaded.
    pub song: bool,
    /// The song is current: no load or recompile on its way.
    pub current: bool,
    /// A play is requested, playing or stopping.
    pub active: bool,
    /// The gamepad holds an input.
    pub pad: bool,
    /// A STOP the worker's queue refused is still to be resent.
    pub stop_pending: bool,
}

/// The first reason Play cannot start, in the order of AC 2: a link or
/// firmware block › no song › updating › playing (or a STOP still to be
/// resent) › the gamepad's hold;
/// `None` when it can.
#[must_use]
pub fn first_refusal(f: Facts) -> Option<Refused> {
    let link = f.gate.filter(|b| *b != Block::Playing);
    if link.is_some() {
        Some(Refused::Blocked)
    } else if !f.song {
        Some(Refused::NoSong)
    } else if !f.current {
        Some(Refused::Updating)
    } else if f.active || f.gate == Some(Block::Playing) || f.stop_pending {
        Some(Refused::Busy)
    } else if f.pad {
        Some(Refused::Pad)
    } else {
        None
    }
}

/// Play from start's `(enabled, tooltip)` for the gate's Play block and the
/// first refusal (AC 2, D7, D8). A gamepad hold leaves it enabled with its
/// own tooltip: the click takes the focus from the panel, which releases
/// the hold first (the click is still refused if the hold remains).
#[must_use]
pub fn start_view(gate: Option<Block>, refusal: Option<Refused>) -> (bool, &'static str) {
    match refusal {
        None | Some(Refused::Pad) => (true, PLAY_START_TOOLTIP),
        Some(Refused::Blocked) => match gate {
            Some(Block::FirmwareUpdate { .. }) => (false, PLAY_OFF_FIRMWARE),
            _ => (false, PLAY_OFF_LINKS),
        },
        Some(Refused::NoSong) => (false, PLAY_OFF_NO_SONG),
        Some(Refused::Updating) => (false, PLAY_OFF_UPDATING),
        Some(Refused::Busy) => (false, PLAY_OFF_PLAYING),
        // Never a refusal of `first_refusal` (a frame's STOP).
        Some(Refused::Stop) => (true, PLAY_START_TOOLTIP),
    }
}
