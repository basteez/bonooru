//! `ocb-audio`: the audio adapter (Story 5.11, AD-16, AD-18). One thread
//! (`bonooru-audio`) owns the output device and plays the core's preview
//! synth ([`ocb_core::preview::Synth`]). The UI talks to it only through
//! non-blocking calls on [`AudioHandle`]: commands in, [`Event`]s out, and
//! the position read from atomics (the clock is the count of frames the
//! synth has produced).
//!
//! - The output opens lazily, on the first play, so a run that never plays
//!   (the headless smoke tests) never touches a device.
//! - An open failure or a fatal stream error is reported as
//!   [`Event::Failed`] and never hidden: nothing plays without an output.
//! - While failed, the thread polls the default output device about every
//!   second and reopens when it changes ([`Event::Reopened`]).
//!
//! [`Backend`] hides the device library: [`RodioBackend`] is the real one,
//! and the `fake` feature adds [`fake::FakeBackend`] for tests.

#[cfg(feature = "fake")]
pub mod fake;
mod rodio_backend;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, TrySendError, bounded};
use ocb_core::preview::{Synth, Tone};

pub use crossbeam_channel::Sender;
pub use rodio_backend::RodioBackend;

/// Commands or events waiting; more are refused.
pub const QUEUE: usize = 16;
/// How often a failed output looks for a new default device.
pub const DEVICE_POLL: Duration = Duration::from_secs(1);
/// How often the thread checks for the end of a playing preview.
const TICK_PLAYING: Duration = Duration::from_millis(10);
const TICK_IDLE: Duration = Duration::from_millis(100);

/// A stream error reported by the device library (on its own thread).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamError {
    /// The stream is gone and the output must be reopened.
    pub fatal: bool,
    pub text: String,
}

/// The playing state shared by the thread, the output and the handle.
#[derive(Debug, Default)]
pub struct Clock {
    /// Frames the synth has produced since the play started.
    pub frames: AtomicU64,
    /// Where the play started, µs.
    pub from_us: AtomicU64,
    /// The output's frame rate.
    pub rate: AtomicU32,
}

impl Clock {
    /// The position, µs: `from_us + frames × 1e6 / rate`.
    #[must_use]
    pub fn position_us(&self) -> u64 {
        let from = self.from_us.load(Ordering::Relaxed);
        let frames = u128::from(self.frames.load(Ordering::Relaxed));
        let rate = u128::from(self.rate.load(Ordering::Relaxed).max(1));
        let into = u64::try_from(frames * 1_000_000 / rate).unwrap_or(u64::MAX);
        from.saturating_add(into)
    }
}

/// An open output device.
pub trait Output: Send {
    /// Its frame rate.
    fn rate(&self) -> u32;
    /// Plays `synth` at `volume`; the source adds each frame to
    /// `clock.frames`. Replaces anything playing.
    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>);
    /// Stops what plays.
    fn stop(&mut self);
    /// True once the synth has run out.
    fn finished(&self) -> bool;
}

/// Opens outputs and names the default device.
pub trait Backend: Send + 'static {
    /// Opens the default output; stream errors go to `errors`.
    ///
    /// # Errors
    ///
    /// The reason, in words, when the device cannot be opened.
    fn open(&mut self, errors: Sender<StreamError>) -> Result<Box<dyn Output>, String>;
    /// The default output device's id, if there is one.
    fn default_device(&mut self) -> Option<String>;
}

/// What the UI asks for.
#[derive(Clone, Debug)]
pub enum Command {
    /// Play `tones` from `from_us` (opens the output when needed).
    Play {
        tones: Vec<Tone>,
        from_us: u64,
        volume: f32,
    },
    /// Stop what plays.
    Stop,
    /// End the thread.
    Shutdown,
}

/// What the thread reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The output opened at this frame rate.
    Opened { rate: u32 },
    /// A play started.
    Started { from_us: u64 },
    /// A play was stopped on request at `at_us`.
    Stopped { at_us: u64 },
    /// A play reached the end; `at_us` is the last position.
    Ended { at_us: u64 },
    /// The output could not open, or its stream failed. `at_us` is set
    /// when a play was running.
    Failed { reason: String, at_us: Option<u64> },
    /// After a failure, the output opened again on a new default device.
    Reopened,
    /// A stream message that needs no action (a route change, an underrun).
    Note { text: String },
}

/// The UI's side of the audio thread. Every call is non-blocking except
/// [`AudioHandle::shut_down`], which is bounded.
pub struct AudioHandle {
    commands: Sender<Command>,
    events: Receiver<Event>,
    clock: Arc<Clock>,
    join: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for AudioHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioHandle").finish_non_exhaustive()
    }
}

impl AudioHandle {
    fn submit(&self, c: Command) -> bool {
        match self.commands.try_send(c) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }

    /// Asks to play; false when the queue is full or the thread is gone.
    pub fn try_play(&self, tones: Vec<Tone>, from_us: u64, volume: f32) -> bool {
        self.submit(Command::Play {
            tones,
            from_us,
            volume,
        })
    }

    /// Asks to stop; false when the queue is full or the thread is gone.
    pub fn try_stop(&self) -> bool {
        self.submit(Command::Stop)
    }

    /// The next event, if one is ready.
    pub fn try_take(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// The position of the current (or last) play, µs.
    #[must_use]
    pub fn position_us(&self) -> u64 {
        self.clock.position_us()
    }

    /// Ends the thread within `limit` (true when it ended). A thread that
    /// does not end in time is left running.
    pub fn shut_down(&mut self, limit: Duration) -> bool {
        let _ = self.commands.try_send(Command::Shutdown);
        let Some(join) = self.join.take() else {
            return true;
        };
        let start = Instant::now();
        while !join.is_finished() {
            if start.elapsed() >= limit {
                self.join = Some(join);
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        join.join().is_ok()
    }
}

impl Drop for AudioHandle {
    fn drop(&mut self) {
        let _ = self.commands.try_send(Command::Shutdown);
    }
}

/// Starts the audio thread with `backend`; `waker` is called after each
/// event (the UI's repaint request).
///
/// # Errors
///
/// When the OS cannot start a thread.
pub fn spawn(
    backend: Box<dyn Backend>,
    waker: Box<dyn Fn() + Send>,
) -> std::io::Result<AudioHandle> {
    let (cmd_tx, cmd_rx) = bounded::<Command>(QUEUE);
    let (ev_tx, ev_rx) = bounded::<Event>(QUEUE);
    let clock = Arc::new(Clock::default());
    let shared = Arc::clone(&clock);
    let join = std::thread::Builder::new()
        .name("bonooru-audio".to_owned())
        .spawn(move || {
            let mut t = AudioThread::new(backend, shared, ev_tx, waker);
            t.run(&cmd_rx);
        })?;
    Ok(AudioHandle {
        commands: cmd_tx,
        events: ev_rx,
        clock,
        join: Some(join),
    })
}

struct AudioThread {
    backend: Box<dyn Backend>,
    clock: Arc<Clock>,
    events: Sender<Event>,
    waker: Box<dyn Fn() + Send>,
    output: Option<Box<dyn Output>>,
    errors_tx: Sender<StreamError>,
    errors_rx: Receiver<StreamError>,
    playing: bool,
    /// Set after a failure: the default device seen then, and when to look
    /// again.
    failed: Option<(Option<String>, Instant)>,
}

impl AudioThread {
    fn new(
        backend: Box<dyn Backend>,
        clock: Arc<Clock>,
        events: Sender<Event>,
        waker: Box<dyn Fn() + Send>,
    ) -> Self {
        let (errors_tx, errors_rx) = bounded::<StreamError>(QUEUE);
        Self {
            backend,
            clock,
            events,
            waker,
            output: None,
            errors_tx,
            errors_rx,
            playing: false,
            failed: None,
        }
    }

    fn emit(&self, e: Event) {
        // A full queue drops the event rather than block the audio thread;
        // the UI drains every frame.
        let _ = self.events.try_send(e);
        (self.waker)();
    }

    fn run(&mut self, commands: &Receiver<Command>) {
        loop {
            let tick = if self.playing {
                TICK_PLAYING
            } else {
                TICK_IDLE
            };
            match commands.recv_timeout(tick) {
                Ok(Command::Play {
                    tones,
                    from_us,
                    volume,
                }) => self.play(tones, from_us, volume),
                Ok(Command::Stop) => self.stop(),
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                    if let Some(o) = self.output.as_mut() {
                        o.stop();
                    }
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.stream_errors();
            self.check_end();
            self.poll_device();
        }
    }

    /// Opens the output if needed; false (with `Failed` sent) when it can't.
    fn ensure_open(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        // Drop stale errors from an earlier output.
        while self.errors_rx.try_recv().is_ok() {}
        match self.backend.open(self.errors_tx.clone()) {
            Ok(o) => {
                let rate = o.rate();
                self.output = Some(o);
                self.failed = None;
                self.emit(Event::Opened { rate });
                true
            }
            Err(reason) => {
                self.fail(reason, None);
                false
            }
        }
    }

    fn fail(&mut self, reason: String, at_us: Option<u64>) {
        self.output = None;
        self.playing = false;
        let device = self.backend.default_device();
        self.failed = Some((device, Instant::now() + DEVICE_POLL));
        self.emit(Event::Failed { reason, at_us });
    }

    fn play(&mut self, tones: Vec<Tone>, from_us: u64, volume: f32) {
        if self.playing {
            self.stop_quietly();
        }
        if !self.ensure_open() {
            return;
        }
        let Some(out) = self.output.as_mut() else {
            return;
        };
        let rate = out.rate();
        self.clock.frames.store(0, Ordering::Relaxed);
        self.clock.from_us.store(from_us, Ordering::Relaxed);
        self.clock.rate.store(rate, Ordering::Relaxed);
        out.play(
            Synth::new(tones, from_us, rate),
            volume,
            Arc::clone(&self.clock),
        );
        self.playing = true;
        self.emit(Event::Started { from_us });
    }

    fn stop_quietly(&mut self) {
        if let Some(o) = self.output.as_mut() {
            o.stop();
        }
        self.playing = false;
    }

    fn stop(&mut self) {
        if !self.playing {
            return;
        }
        let at_us = self.clock.position_us();
        self.stop_quietly();
        self.emit(Event::Stopped { at_us });
    }

    fn stream_errors(&mut self) {
        while let Ok(e) = self.errors_rx.try_recv() {
            if e.fatal {
                let at = self.playing.then(|| self.clock.position_us());
                if let Some(o) = self.output.as_mut() {
                    o.stop();
                }
                self.fail(e.text, at);
                // Errors after the fatal one belong to the dropped stream.
                while self.errors_rx.try_recv().is_ok() {}
                return;
            }
            self.emit(Event::Note { text: e.text });
        }
    }

    fn check_end(&mut self) {
        if self.playing && self.output.as_ref().is_some_and(|o| o.finished()) {
            self.playing = false;
            let at_us = self.clock.position_us();
            self.emit(Event::Ended { at_us });
        }
    }

    fn poll_device(&mut self) {
        let Some((seen, next)) = self.failed.take() else {
            return;
        };
        if Instant::now() < next {
            self.failed = Some((seen, next));
            return;
        }
        let now = self.backend.default_device();
        if now.is_some() && now != seen {
            while self.errors_rx.try_recv().is_ok() {}
            match self.backend.open(self.errors_tx.clone()) {
                Ok(o) => {
                    self.output = Some(o);
                    self.emit(Event::Reopened);
                    return;
                }
                Err(_) => {
                    self.failed = Some((now, Instant::now() + DEVICE_POLL));
                    return;
                }
            }
        }
        self.failed = Some((now, Instant::now() + DEVICE_POLL));
    }
}
