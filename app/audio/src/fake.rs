//! A fake backend for tests (feature `fake`; G.36, G.37). The test drives
//! it through [`FakeControl`]: it makes opens fail, raises stream errors,
//! changes the default device and advances the clock by rendering the
//! synth, so nothing depends on real time or a real device.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use crossbeam_channel::Sender;
use ocb_core::preview::Synth;

use crate::{Backend, Clock, Output, StreamError};

/// The fake's frame rate.
pub const FAKE_RATE: u32 = 48_000;

#[derive(Debug, Default)]
struct State {
    fail_open: Option<String>,
    device: Option<String>,
    errors: Option<Sender<StreamError>>,
    opens: u32,
    playing: Option<(Synth, Arc<Clock>)>,
    finished: bool,
    volume: f32,
    plays: u32,
}

/// The test's side of the fake.
#[derive(Clone, Debug, Default)]
pub struct FakeControl(Arc<Mutex<State>>);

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
        if let Some(s) = self.lock()
            && let Some(tx) = s.errors.as_ref()
        {
            let _ = tx.try_send(StreamError {
                fatal,
                text: text.to_owned(),
            });
        }
    }

    /// Plays `us` of the current synth: renders it and adds the frames to
    /// the clock; the end of the synth marks the play finished.
    pub fn advance_us(&self, us: u64) {
        let Some(mut s) = self.lock() else { return };
        let frames = usize::try_from(u128::from(us) * u128::from(FAKE_RATE) / 1_000_000)
            .unwrap_or(usize::MAX);
        let mut done = false;
        if let Some((synth, clock)) = s.playing.as_mut() {
            let mut buf = [0.0f32; 1024];
            let mut left = frames;
            while left > 0 {
                let want = left.min(buf.len());
                let Some(slot) = buf.get_mut(..want) else {
                    break;
                };
                let n = synth.fill(slot);
                clock
                    .frames
                    .fetch_add(u64::try_from(n).unwrap_or(0), Ordering::Relaxed);
                left -= n.min(left);
                if n < want {
                    done = true;
                    break;
                }
            }
        }
        if done {
            s.finished = true;
        }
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

    /// The last play's volume.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.lock().map_or(0.0, |s| s.volume)
    }
}

/// The fake backend.
#[derive(Debug)]
pub struct FakeBackend(FakeControl);

impl Backend for FakeBackend {
    fn open(&mut self, errors: Sender<StreamError>) -> Result<Box<dyn Output>, String> {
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
}

struct FakeOutput(FakeControl);

impl Output for FakeOutput {
    fn rate(&self) -> u32 {
        FAKE_RATE
    }

    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>) {
        if let Some(mut s) = self.0.lock() {
            s.playing = Some((synth, clock));
            s.finished = false;
            s.volume = volume;
            s.plays += 1;
        }
    }

    fn stop(&mut self) {
        if let Some(mut s) = self.0.lock() {
            s.playing = None;
            s.finished = false;
        }
    }

    fn finished(&self) -> bool {
        self.0.lock().is_some_and(|s| s.finished)
    }
}
