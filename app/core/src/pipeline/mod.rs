//! The pipeline (AD-15, CAP-2, CAP-3): the only code that turns notes into
//! what the controller plays. Story 5.4 brings mono reduction and the range
//! fit ([`fit`]); Story 5.5 fingering and the timing rules ([`compile`]),
//! which produce the [`Timeline`], and official-song detection (Story
//! 5.6, [`SongHit`] in the compile report). Story 7.1 moves the app's
//! score → timeline path here ([`build`], [`from_cursor`]) so the app and
//! the bench export share one copy.

mod build;
mod fingering;
mod fit;
mod timing;

pub use build::{
    BuildSettings, Built, TEMPO_DEFAULT, TEMPO_MAX, TEMPO_MIN, TEMPO_STEP, bpm_for, build,
    from_cursor, play_start_us, scale_score,
};
pub use fit::{
    Fit, FitInput, FitNote, FitReport, FitStatus, SHIFT_MAX, fit, mono, percent_in_range,
};
pub(crate) use timing::button_bit;
pub use timing::{
    CompileReport, Compiled, NoteRef, SongHit, T_US_LIMIT, TimedState, Timeline, compile,
    song_offset_us,
};
