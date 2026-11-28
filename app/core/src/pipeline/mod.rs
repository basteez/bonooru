//! The pipeline (AD-15, CAP-2, CAP-3): the only code that turns notes into
//! what the controller plays. Story 5.4 brings its first steps, mono
//! reduction and the range fit ([`fit`]); fingering and the timing rules
//! (Story 5.5) and official-song detection (Story 5.6) follow.

mod fit;

pub use fit::{
    Fit, FitInput, FitNote, FitReport, FitStatus, SHIFT_MAX, fit, mono, percent_in_range,
};
