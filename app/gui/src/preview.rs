//! The PC preview's state and copy (Story 5.11, UX-DR32–34): what plays,
//! why a play stopped, and the strings the header, the Listen button and
//! the log use. The audio itself is `ocb-audio`'s thread; the app drives it
//! through `App` (the triggers, the stops and the cursor rules, D5). The
//! volume is the `preview_volume` setting (Story 5.13).

/// The Listen button's label and sub-line (UX-DR33).
pub const LISTEN_LABEL: &str = "Listen";
pub const LISTEN_SUB: &str = "on this PC";
/// Its tooltip (and AccessKit description) when enabled.
pub const LISTEN_TOOLTIP: &str =
    "Preview the song on this PC (Space). Nothing is sent to the Switch.";
/// Its tooltip when disabled (no song).
pub const LISTEN_TOOLTIP_OFF: &str = "Load a song to enable Listen.";
/// The header transport's AccessKit names (words only).
pub const PLAY_PREVIEW: &str = "Play preview";
pub const STOP_PREVIEW: &str = "Stop preview";
/// The header's audio failure line and its action (UX-DR34, D7).
pub const AUDIO_ERROR: &str = "Can\u{2019}t open the audio device.";
pub const RETRY: &str = "Retry";

/// What started a preview (the `trigger=` of `preview play`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Listen,
    Header,
    Space,
    Retry,
    Ruler,
}

impl Trigger {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Listen => "listen",
            Self::Header => "header",
            Self::Space => "space",
            Self::Retry => "retry",
            Self::Ruler => "ruler",
        }
    }
}

/// Why a preview stopped (the `reason=` of `preview end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The Listen button while playing.
    Listen,
    /// The header ■.
    Header,
    /// Space while playing.
    Space,
    /// Esc or the STOP button.
    Stop,
    /// A new song.
    Song,
    /// A track change.
    Track,
    /// A transpose or tempo change.
    Settings,
    /// A ruler click while playing (a restart from the new cursor follows).
    Ruler,
    /// Play from start sends the song to the Switch (Story 6.1 D12).
    Play,
}

impl StopReason {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Listen => "listen",
            Self::Header => "header",
            Self::Space => "space",
            Self::Stop => "stop",
            Self::Song => "song",
            Self::Track => "track",
            Self::Settings => "settings",
            Self::Ruler => "ruler",
            Self::Play => "play",
        }
    }

    /// A stop the user asked for leaves the cursor at the stop point (D5);
    /// an edit leaves it where it was.
    #[must_use]
    pub fn by_user(self) -> bool {
        matches!(self, Self::Listen | Self::Header | Self::Space | Self::Stop)
    }
}

/// The preview's state in the app. `id` is the play's id, echoed by the
/// audio thread's events (a late event for an older play is ignored).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preview {
    #[default]
    Idle,
    /// Asked to play; nothing shows as playing until the audio thread says
    /// it started (no silent fallback, AC 5).
    Starting {
        id: u64,
        from_us: u64,
        trigger: Trigger,
    },
    Playing {
        id: u64,
        from_us: u64,
        trigger: Trigger,
    },
    /// Asked to stop; the end line waits for the thread's position.
    Stopping {
        id: u64,
        reason: StopReason,
        /// Leave the cursor where it is (an edit, a ruler click, or
        /// something that took the cursor meanwhile).
        keep_cursor: bool,
        /// Start again from the cursor once stopped (a ruler click).
        restart: bool,
        /// It was playing (the playhead stays shown until the end line).
        was_playing: bool,
    },
}

impl Preview {
    /// Starting or playing: Listen, Space and ■ stop it.
    #[must_use]
    pub fn active(self) -> bool {
        matches!(self, Self::Starting { .. } | Self::Playing { .. })
    }

    #[must_use]
    pub fn playing(self) -> bool {
        matches!(self, Self::Playing { .. })
    }
}

/// `preview play from_us=<n> trigger=<t>` (not "start"/"stop": `stop` is
/// a log kind of its own, Story 4.7).
#[must_use]
pub fn start_line(from_us: u64, trigger: Trigger) -> String {
    format!("play from_us={from_us} trigger={}", trigger.name())
}

/// `preview end at_us=<n> reason=<r>`.
#[must_use]
pub fn stop_line(at_us: u64, reason: &str) -> String {
    format!("end at_us={at_us} reason={reason}")
}
