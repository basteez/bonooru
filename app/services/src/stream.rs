//! The streamer (Story 6.1; AD-15, AD-6): plays one compiled timeline
//! through the serial worker's link `Session`. It prefills the controller's
//! queue up to the credit of the last STATUS, sends `START lead_us`, then
//! queues the rest greedily; the session sends each `QUEUE_EVENT` as credit
//! allows (at most `min(credit, 64 − unacked)`, AD-6). Events are queued in
//! timeline order, each exactly once: nothing is edited, dropped or
//! reordered.
//!
//! Every play is named by the id of the `WorkerCommand::Play` that asked
//! for it, and gets exactly one [`PlayEnd`] carrying that id (E5-A4).

use std::sync::Arc;

use ocb_core::link::{AbandonReason, CommandError, Phase, Session, StatusView};
use ocb_core::protocol::{Mode, State};

/// The most `QUEUE_EVENT`s kept queued in the session and not yet written
/// (the go-back-N window). The session writes them only when credit
/// exists, so this bounds memory, not the wire.
pub const STREAM_BACKLOG: usize = 64;

/// Why a play was refused before anything was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No port is open.
    NoPort,
    /// The session waits for INFO.
    Opening,
    /// The controller speaks another protocol version.
    Incompatible,
    /// A STOP waits for its ACK.
    Stopping,
    /// No STATUS, or `link_ok` 0.
    NoLink,
    /// `console_ready` 0.
    NotReady,
    /// A play is already running.
    Busy,
    /// The timeline has no event.
    Empty,
    /// The last STATUS left no credit for even one event.
    NoCredit,
    /// The session refused an event locally (the timeline is invalid).
    BadEvent,
    /// The session refused START locally.
    StartRefused,
}

impl Refusal {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoPort => "no_port",
            Self::Opening => "opening",
            Self::Incompatible => "incompatible",
            Self::Stopping => "stopping",
            Self::NoLink => "no_link",
            Self::NotReady => "not_ready",
            Self::Busy => "busy",
            Self::Empty => "empty",
            Self::NoCredit => "no_credit",
            Self::BadEvent => "bad_event",
            Self::StartRefused => "start_refused",
        }
    }
}

/// Why the worker's play watchdog ended a play (Story 6.6 AC 2): for
/// `PLAY_WATCHDOG_US` no STATUS came, or every STATUS said `console_ready`
/// 0, or every STATUS said `link_ok` 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watchdog {
    /// No STATUS (the controller unplugged or hung, the Switch asleep).
    NoStatus,
    /// `console_ready` 0 in every STATUS.
    NotReady,
    /// `link_ok` 0 in every STATUS.
    NoLink,
}

impl Watchdog {
    /// The log value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoStatus => "no_status",
            Self::NotReady => "not_ready",
            Self::NoLink => "no_link",
        }
    }
}

/// How a play ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayEndReason {
    /// `PLAYBACK_DONE`: the END event was applied.
    Done,
    /// A `Stop` command.
    Stopped,
    /// The session abandoned the piece and sent STOP (a semantic NAK on
    /// QUEUE_EVENT or START, a controller abort, a lost link or a reboot).
    Abandoned(AbandonReason),
    /// The session refused an event locally while streaming; STOP sent.
    Failed(CommandError),
    /// The port failed or left the listing.
    PortLost,
    /// The worker closed the port itself (probe window, shutdown).
    Closed,
    /// Refused before anything was sent.
    Refused(Refusal),
    /// The worker's play watchdog sent STOP (Story 6.6 AC 2).
    Watchdog(Watchdog),
}

impl PlayEndReason {
    /// The log value.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::Abandoned(_) | Self::Failed(_) => "abandoned",
            Self::PortLost => "port_lost",
            Self::Closed => "closed",
            Self::Refused(_) => "refused",
            Self::Watchdog(_) => "watchdog",
        }
    }

    /// The detail of the log lines: the abandon reason, the local error or
    /// the refusal; `-` otherwise.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::Abandoned(r) => format!("{r:?}"),
            Self::Failed(e) => format!("local:{e:?}"),
            Self::Refused(r) => r.as_str().to_owned(),
            Self::Watchdog(w) => w.as_str().to_owned(),
            Self::Done | Self::Stopped | Self::PortLost | Self::Closed => "-".to_owned(),
        }
    }
}

/// The last STATUS a play may use for its playhead (Story 6.5, E5-A4): a
/// STATUS in mode PLAYING that arrived after a STATUS covered this play's
/// START, so it describes this play and never an earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayClock {
    /// The STATUS `now_us` (µs since t0; 0 during the lead).
    pub now_us: u32,
    /// When it arrived (worker clock, µs).
    pub rx_us: u64,
}

/// The play the worker runs now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivePlay {
    /// The id of its `Play` command.
    pub id: u64,
    /// Events handed to the session so far.
    pub queued: usize,
    /// Events in the timeline.
    pub total: usize,
    /// This play's last usable STATUS (`None` until one covers its START).
    pub clock: Option<PlayClock>,
}

/// The end of a play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayEnd {
    /// The id of its `Play` command.
    pub id: u64,
    /// How it ended.
    pub reason: PlayEndReason,
    /// The worker-clock time from START sent to the end (Story 6.7 D2):
    /// `Some` only for [`PlayEndReason::Done`] (the app subtracts the START
    /// lead to get the played duration for the end card).
    pub elapsed_us: Option<u64>,
}

/// What the snapshot says about playback. The app compares ids: a play
/// `id` runs while `active` names it and is over once `last_end` names it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayView {
    /// The running play.
    pub active: Option<ActivePlay>,
    /// The last play that ended.
    pub last_end: Option<PlayEnd>,
}

/// One running play.
#[derive(Debug, Clone)]
pub struct Streamer {
    id: u64,
    events: Arc<[(u32, State)]>,
    next: usize,
    prefill: usize,
    credit: i64,
    clock: Option<PlayClock>,
}

impl Streamer {
    /// Starts a play on `session`: the checks, the prefill of
    /// `min(events, credit)` events, then START with `lead_us`. A local
    /// refusal after something was queued stops the session (nothing of a
    /// refused play stays queued).
    ///
    /// # Errors
    /// Why the play cannot start.
    pub fn start(
        id: u64,
        events: Arc<[(u32, State)]>,
        lead_us: u32,
        session: &mut Session,
    ) -> Result<Self, Refusal> {
        match session.phase() {
            Phase::Connected => {}
            Phase::Opening => return Err(Refusal::Opening),
            Phase::Closed => return Err(Refusal::NoPort),
            Phase::Incompatible => return Err(Refusal::Incompatible),
            Phase::Stopping => return Err(Refusal::Stopping),
        }
        match session.status() {
            Some(s) if !s.link_ok => return Err(Refusal::NoLink),
            None => return Err(Refusal::NoLink),
            Some(s) if !s.console_ready => return Err(Refusal::NotReady),
            Some(_) => {}
        }
        if session.is_playing() {
            return Err(Refusal::Busy);
        }
        if events.is_empty() {
            return Err(Refusal::Empty);
        }
        let credit = match session.credit() {
            Some(c) if c >= 1 => c,
            _ => return Err(Refusal::NoCredit),
        };
        let prefill = usize::try_from(credit)
            .unwrap_or(usize::MAX)
            .min(events.len());
        let mut s = Self {
            id,
            events,
            next: 0,
            prefill,
            credit,
            clock: None,
        };
        while s.next < prefill {
            if s.queue_next(session).is_err() {
                let _ = session.stop();
                return Err(Refusal::BadEvent);
            }
        }
        if session.start(lead_us).is_err() {
            let _ = session.stop();
            return Err(Refusal::StartRefused);
        }
        Ok(s)
    }

    fn queue_next(&mut self, session: &mut Session) -> Result<(), CommandError> {
        let Some(&(t_us, state)) = self.events.get(self.next) else {
            return Ok(());
        };
        session.queue_event(t_us, state)?;
        self.next += 1;
        Ok(())
    }

    /// Queues the next events, in order, while the session's unsent
    /// backlog is below [`STREAM_BACKLOG`]; nothing while the session's
    /// piece is not playing (it ended: its event is on its way). Returns
    /// whether anything was queued.
    ///
    /// # Errors
    /// A local refusal of the session (the caller stops and ends the play).
    pub fn feed(&mut self, session: &mut Session) -> Result<bool, CommandError> {
        if !session.is_playing() {
            return Ok(false);
        }
        let mut added = false;
        while self.next < self.events.len() && session.events_unsent() < STREAM_BACKLOG {
            self.queue_next(session)?;
            added = true;
        }
        Ok(added)
    }

    /// A STATUS `v` that arrived at `rx_us` (worker clock), `covered` being
    /// the session's [`Session::start_covered`] after it: kept as the play's
    /// clock when it covers START and says PLAYING (E5-A4). Returns whether
    /// it is the play's first clock.
    pub fn observe_status(&mut self, v: &StatusView, rx_us: u64, covered: bool) -> bool {
        if !covered || v.mode != Mode::Playing {
            return false;
        }
        let first = self.clock.is_none();
        self.clock = Some(PlayClock {
            now_us: v.now_us,
            rx_us,
        });
        first
    }

    /// The id of its `Play` command.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Events queued before START.
    #[must_use]
    pub fn prefill(&self) -> usize {
        self.prefill
    }

    /// The credit the prefill was sized from.
    #[must_use]
    pub fn credit(&self) -> i64 {
        self.credit
    }

    /// What the snapshot shows.
    #[must_use]
    pub fn view(&self) -> ActivePlay {
        ActivePlay {
            id: self.id,
            queued: self.next,
            total: self.events.len(),
            clock: self.clock,
        }
    }
}
