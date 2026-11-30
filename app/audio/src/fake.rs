//! A fake backend for tests (feature `fake`; G.36, G.37). The test drives
//! it through [`FakeControl`]: it makes opens fail, raises stream errors,
//! changes the default device and advances the clock by rendering the
//! synth, so nothing depends on real time or a real device.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use std::time::Duration;

use ocb_core::preview::Synth;

use crate::{Backend, Clock, ErrorSink, Output};

/// The fake's frame rate.
pub const FAKE_RATE: u32 = 48_000;

#[derive(Debug, Default)]
struct State {
    fail_open: Option<String>,
    device: Option<String>,
    errors: Option<ErrorSink>,
    opens: u32,
    playing: Option<(Synth, Arc<Clock>, u64)>,
    finished: bool,
    volume: f32,
    volume_changes: u32,
    plays: u32,
    stall_limit: Option<Duration>,
    idle_close: Option<Duration>,
}

/// The test's side of the fake.
#[derive(Clone, Debug, Default)]
pub struct FakeControl(Arc<Mutex<State>>, Arc<AtomicBool>);

impl FakeControl {
    fn lock(&self) -> Option<MutexGuard<'_, State>> {
        self.0.lock().ok()
    }

    /// A control with a default device named "fake".
    #[must_use]
    pub fn new() -> Self {
        let c = Self::default();
        if let Some(mut s) = c.lock() {
            s.device = Some("fake".to_owned());
        }
        c
    }

    /// The backend to give the audio thread.
    #[must_use]
    pub fn backend(&self) -> Box<dyn Backend> {
        Box::new(FakeBackend(self.clone()))
    }

    /// Makes the next opens fail with `reason` (`None`: succeed).
    pub fn fail_open(&self, reason: Option<&str>) {
        if let Some(mut s) = self.lock() {
            s.fail_open = reason.map(str::to_owned);
        }
    }

    /// Sets the default device id (`None`: no device).
    pub fn set_device(&self, id: Option<&str>) {
        if let Some(mut s) = self.lock() {
            s.device = id.map(str::to_owned);
        }
    }

    /// Raises a stream error on the open output, as the device library
    /// would from its own thread.
    pub fn stream_error(&self, fatal: bool, text: &str) {
        let sink = self.lock().and_then(|s| s.errors.clone());
        if let Some(sink) = sink {
            sink.report(fatal, text.to_owned());
        }
    }

    /// Sets the watchdog's stall limit (`None`, the default: off, since the
    /// fake's clock moves only when a test advances it).
    pub fn set_stall_limit(&self, limit: Option<Duration>) {
        if let Some(mut s) = self.lock() {
            s.stall_limit = limit;
        }
    }

    /// Sets how long an idle output stays open (`None`, the default: always).
    pub fn set_idle_close(&self, limit: Option<Duration>) {
        if let Some(mut s) = self.lock() {
            s.idle_close = limit;
        }
    }

    /// Plays `us` of the current synth: renders it and adds the frames to
    /// the clock; the end of the synth marks the play finished.
    pub fn advance_us(&self, us: u64) {
        let Some(mut s) = self.lock() else { return };
        let frames = usize::try_from(u128::from(us) * u128::from(FAKE_RATE) / 1_000_000)
            .unwrap_or(usize::MAX);
        let mut done = false;
        if let Some((synth, clock, generation)) = s.playing.as_mut() {
            let mut buf = [0.0f32; 1024];
            let mut left = frames;
            while left > 0 {
                let want = left.min(buf.len());
                let Some(slot) = buf.get_mut(..want) else {
                    break;
                };
                let n = synth.fill(slot);
                clock.count(*generation, u64::try_from(n).unwrap_or(0));
                left -= n.min(left);
                if n < want {
                    break;
                }
            }
            done = synth.finished();
        }
        if done {
            s.finished = true;
        }
    }

    /// Holds every stop until [`FakeControl::release_stops`]: the audio
    /// thread waits inside the output's stop, so the UI stays in its
    /// "stop on its way" state as long as a test needs.
    pub fn hold_stops(&self) {
        self.1.store(true, Ordering::Relaxed);
    }

    /// Lets held stops (and later ones) through.
    pub fn release_stops(&self) {
        self.1.store(false, Ordering::Relaxed);
    }

    /// Outputs opened so far.
    #[must_use]
    pub fn opens(&self) -> u32 {
        self.lock().map_or(0, |s| s.opens)
    }

    /// Plays started so far.
    #[must_use]
    pub fn plays(&self) -> u32 {
        self.lock().map_or(0, |s| s.plays)
    }

    /// Whether a synth is playing (started, not stopped, not finished).
    #[must_use]
    pub fn playing(&self) -> bool {
        self.lock()
            .is_some_and(|s| s.playing.is_some() && !s.finished)
    }

    /// How many volume changes reached the output (`Output::set_volume`;
    /// a play's own volume is not one).
    #[must_use]
    pub fn volume_changes(&self) -> u32 {
        self.lock().map_or(0, |s| s.volume_changes)
    }

    /// The volume of the last play, or the last volume change while it
    /// played (Story 5.13 D4).
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.lock().map_or(0.0, |s| s.volume)
    }
}

/// The fake backend.
#[derive(Debug)]
pub struct FakeBackend(FakeControl);

impl Backend for FakeBackend {
    fn open(&mut self, errors: ErrorSink) -> Result<Box<dyn Output>, String> {
        let Some(mut s) = self.0.lock() else {
            return Err("fake lock".to_owned());
        };
        if let Some(r) = s.fail_open.clone() {
            return Err(r);
        }
        s.opens += 1;
        s.errors = Some(errors);
        s.playing = None;
        s.finished = false;
        Ok(Box::new(FakeOutput(self.0.clone())))
    }

    fn default_device(&mut self) -> Option<String> {
        self.0.lock().and_then(|s| s.device.clone())
    }

    fn stall_limit(&self) -> Option<Duration> {
        self.0.lock().and_then(|s| s.stall_limit)
    }

    fn idle_close(&self) -> Option<Duration> {
        self.0.lock().and_then(|s| s.idle_close)
    }
}

struct FakeOutput(FakeControl);

impl Output for FakeOutput {
    fn rate(&self) -> u32 {
        FAKE_RATE
    }

    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>, generation: u64) {
        if let Some(mut s) = self.0.lock() {
            s.playing = Some((synth, clock, generation));
            s.finished = false;
            s.volume = volume;
            s.plays += 1;
        }
    }

    fn set_volume(&mut self, volume: f32) {
        if let Some(mut s) = self.0.lock() {
            s.volume = volume;
            s.volume_changes += 1;
        }
    }

    fn stop(&mut self) {
        while self.0.1.load(Ordering::Relaxed) {
            std::thread::yield_now();
        }
        if let Some(mut s) = self.0.lock() {
            s.playing = None;
            s.finished = false;
        }
    }

    fn finished(&self) -> bool {
        self.0.lock().is_some_and(|s| s.finished)
    }
}
