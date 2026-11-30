//! `ocb-services` (Story 4.4, AD-16, AD-18): what the app does besides
//! drawing. No egui/eframe. Modules: `port` (the `serialport` adapter and
//! the traits the worker talks to), `log` (the rotating file log on its own
//! thread), `worker` (the serial worker: one thread owns the port and the
//! link session), `jobs` (Story 5.7: the background job thread and the
//! bounded song-file read), `profiles` (Story 5.1: the bundled mapping profile, the
//! config dir, the user copies, the `profile` log lines; Story 5.13: the
//! user-copy writer, its worker thread and "Open profile file"), `settings` (Story
//! 5.12: the app settings file, its atomic save job and the `settings` log
//! lines; Story 5.13 adds the countdown and the preview volume) and, with the
//! dev-only feature `sim`, `sim` (fake backends for tests and dry runs).

mod atomic;
pub mod jobs;
pub mod log;
pub mod port;
pub mod profiles;
pub mod settings;
#[cfg(feature = "sim")]
pub mod sim;
pub mod stream;
pub mod worker;
