//! `ocb-audio`: the audio adapter (Story 5.11, AD-16, AD-18). One thread
//! (`bonooru-audio`) owns the output device and plays the core's preview
//! synth ([`ocb_core::preview::Synth`]). The UI talks to it only through
//! non-blocking calls on [`AudioHandle`]: commands in, [`Event`]s out, and
//! the position read from atomics (the clock is the count of frames the
//! synth has produced).
//!
//! - Every play carries an id that its events echo, so the UI never mixes
//!   up a late event with a newer play.
//! - State events are never dropped: when the UI's queue is full they wait
//!   in a backlog. Notes (route changes, underruns) are rate-limited and
//!   dropped first.
//! - The output opens lazily, on the first play, so a run that never plays
//!   (the headless smoke tests) never touches a device, and it closes again
//!   after a while idle.
//! - An open failure, a fatal stream error, or a stream that stops calling
//!   back (the watchdog) while playing is reported as [`Event::Failed`],
//!   never hidden: nothing plays without an output.
//! - While failed, the thread polls the default output device about every
//!   second and reopens when it changes (or, after a stream failure, as
//!   soon as a device is there).
//!
//! [`Backend`] hides the device library: [`RodioBackend`] is the real one,
//! and the `fake` feature adds [`fake::FakeBackend`] for tests.

#[cfg(feature = "fake")]
pub mod fake;
mod rodio_backend;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError, bounded};
use ocb_core::preview::{Synth, Tone};

pub use rodio_backend::RodioBackend;

/// Commands or events waiting; more are refused (commands) or held back
/// (state events).
pub const QUEUE: usize = 16;
/// How often a failed output looks for a new default device.
pub const DEVICE_POLL: Duration = Duration::from_secs(1);
/// A playing stream whose clock has not moved for this long has stopped
/// (sleep and wake, a Bluetooth drop-out): the play fails.
pub const STALL_LIMIT: Duration = Duration::from_secs(3);
/// An idle output closes after this long (it reopens on the next play).
pub const IDLE_CLOSE: Duration = Duration::from_secs(30);
/// At most one note event per this long; the rest are counted.
pub const NOTE_EVERY: Duration = Duration::from_secs(1);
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

/// Where an output reports its stream errors. Never blocks: the messages
/// go through a bounded channel (dropped when full), and a fatal error also
/// sets a flag, so it is seen even when the channel is full.
#[derive(Clone, Debug)]
pub struct ErrorSink {
    tx: Sender<StreamError>,
    fatal: Arc<AtomicBool>,
}

impl ErrorSink {
    /// Reports one stream error.
    pub fn report(&self, fatal: bool, text: String) {
        if fatal {
            self.fatal.store(true, Ordering::Relaxed);
        }
        let _ = self.tx.try_send(StreamError { fatal, text });
    }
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
    /// The play the clock counts for: a source counts only while this is
    /// its own generation, so a stopped or replaced source (still fading
    /// out) never moves the clock.
    pub generation: AtomicU64,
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

    /// Counts `n` frames for the play of generation `generation`.
    pub fn count(&self, generation: u64, n: u64) {
        if self.generation.load(Ordering::Relaxed) == generation {
            self.frames.fetch_add(n, Ordering::Relaxed);
        }
    }
}

/// An open output device.
pub trait Output: Send {
    /// Its frame rate.
    fn rate(&self) -> u32;
    /// Plays `synth` at `volume`; the source counts its frames into `clock`
    /// for `generation`. Replaces anything playing.
    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>, generation: u64);
    /// Changes the volume of what plays now (Story 5.13 D4).
    fn set_volume(&mut self, volume: f32);
    /// Stops what plays (with a short fade-out, no click).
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
    fn open(&mut self, errors: ErrorSink) -> Result<Box<dyn Output>, String>;
    /// The default output device's id, if there is one.
    fn default_device(&mut self) -> Option<String>;
    /// How long a playing clock may stand still before the play fails
    /// (`None`: never).
    fn stall_limit(&self) -> Option<Duration> {
        Some(STALL_LIMIT)
    }
    /// How long an idle output stays open (`None`: always).
    fn idle_close(&self) -> Option<Duration> {
        Some(IDLE_CLOSE)
    }
}

/// What the UI asks for.
#[derive(Clone, Debug)]
pub enum Command {
    /// Play `tones` from `from_us` (opens the output when needed); `id`
    /// comes back in the play's events.
    Play {
        id: u64,
        tones: Vec<Tone>,
        from_us: u64,
        volume: f32,
    },
    /// Play one countdown tick (Story 6.4, [`Synth::wood_block`]) from its
    /// onset; `id` comes back in its events like a preview play's. It
    /// replaces anything playing.
    Tick { id: u64, volume: f32 },
    /// Stop what plays.
    Stop,
    /// Change the volume (0.0–1.0) of what plays now; the next `Play`
    /// brings its own (Story 5.13 D4).
    SetVolume(f32),
    /// End the thread.
    Shutdown,
}

/// What the thread reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The output opened at this frame rate.
    Opened { rate: u32 },
    /// Play `id` started.
    Started { id: u64, from_us: u64 },
    /// Play `id` was stopped on request at `at_us`.
    Stopped { id: u64, at_us: u64 },
    /// Play `id` reached the end; `at_us` is the last position.
    Ended { id: u64, at_us: u64 },
    /// The output could not open, or its stream failed. `play` is the play
    /// that was running (`(id, at_us)`), or the play that could not start
    /// (`(id, from_us)`).
    Failed {
        reason: String,
        play: Option<(u64, u64)>,
    },
    /// After a failure, the output opened again on its own.
    Reopened,
    /// A stream message that needs no action (a route change, an underrun,
    /// a stream lost while idle). Rate-limited.
    Note { text: String },
}

/// The UI's side of the audio thread. Every call is non-blocking except
/// [`AudioHandle::shut_down`], which is bounded.
pub struct AudioHandle {
    commands: Option<Sender<Command>>,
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
        match self.commands.as_ref().map(|t| t.try_send(c)) {
            Some(Ok(())) => true,
            Some(Err(TrySendError::Full(_) | TrySendError::Disconnected(_))) | None => false,
        }
    }

    /// Asks to play; false when the queue is full or the thread is gone.
    pub fn try_play(&self, id: u64, tones: Vec<Tone>, from_us: u64, volume: f32) -> bool {
        self.submit(Command::Play {
            id,
            tones,
            from_us,
            volume,
        })
    }

    /// Asks to play one countdown tick (Story 6.4); false when the queue is
    /// full or the thread is gone.
    pub fn try_tick(&self, id: u64, volume: f32) -> bool {
        self.submit(Command::Tick { id, volume })
    }

    /// Asks to stop; false when the queue is full or the thread is gone.
    pub fn try_stop(&self) -> bool {
        self.submit(Command::Stop)
    }

    /// Asks to change the volume of what plays now (clamped to 0.0–1.0);
    /// false when the queue is full or the thread is gone (Story 5.13 D4).
    pub fn try_set_volume(&self, volume: f32) -> bool {
        self.submit(Command::SetVolume(clamp_volume(volume)))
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

    /// Ends the thread within `limit` (true when it ended). The command
    /// channel is closed too, so the thread ends even when its queue was
    /// full. A thread that does not end in time is left running.
    pub fn shut_down(&mut self, limit: Duration) -> bool {
        if let Some(tx) = self.commands.take() {
            let _ = tx.try_send(Command::Shutdown);
        }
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
        if let Some(tx) = self.commands.take() {
            let _ = tx.try_send(Command::Shutdown);
        }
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
        commands: Some(cmd_tx),
        events: ev_rx,
        clock,
        join: Some(join),
    })
}

/// The play running now.
#[derive(Clone, Copy, Debug)]
struct Playing {
    id: u64,
    /// The clock's frames at the last check, and when they last moved.
    frames: u64,
    moved: Instant,
}

/// A volume in 0.0–1.0 (NaN is silence).
fn clamp_volume(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

struct AudioThread {
    backend: Box<dyn Backend>,
    clock: Arc<Clock>,
    events: Sender<Event>,
    /// State events the UI's queue had no room for, in order.
    backlog: VecDeque<Event>,
    waker: Box<dyn Fn() + Send>,
    output: Option<Box<dyn Output>>,
    errors_tx: Sender<StreamError>,
    errors_rx: Receiver<StreamError>,
    fatal: Arc<AtomicBool>,
    playing: Option<Playing>,
    /// When the output went idle.
    idle_since: Instant,
    /// Set after a failure: the default device seen then (`None` after a
    /// stream failure: any device reopens), and when to look again.
    failed: Option<(Option<String>, Instant)>,
    /// The last note sent, and the notes held back since.
    last_note: Option<Instant>,
    notes_held: u32,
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
            backlog: VecDeque::new(),
            waker,
            output: None,
            errors_tx,
            errors_rx,
            fatal: Arc::new(AtomicBool::new(false)),
            playing: None,
            idle_since: Instant::now(),
            failed: None,
            last_note: None,
            notes_held: 0,
        }
    }

    /// Queues a state event: never dropped, held back while the UI's queue
    /// is full.
    fn emit(&mut self, e: Event) {
        self.backlog.push_back(e);
        self.flush();
    }

    /// Sends what the backlog holds, in order, while there is room.
    fn flush(&mut self) {
        let mut sent = false;
        while let Some(e) = self.backlog.pop_front() {
            match self.events.try_send(e) {
                Ok(()) => sent = true,
                Err(TrySendError::Full(e)) => {
                    self.backlog.push_front(e);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.backlog.clear();
                    break;
                }
            }
        }
        if sent {
            (self.waker)();
        }
    }

    /// A note: at most one per [`NOTE_EVERY`], only when nothing waits and
    /// the queue is at most half full; the rest are counted into the next.
    fn note(&mut self, text: String) {
        let now = Instant::now();
        let due = self
            .last_note
            .is_none_or(|t| now.duration_since(t) >= NOTE_EVERY);
        let room = self.backlog.is_empty() && self.events.len() < QUEUE / 2;
        if !(due && room) {
            self.notes_held = self.notes_held.saturating_add(1);
            return;
        }
        let text = if self.notes_held > 0 {
            format!("{text} (+{} more)", self.notes_held)
        } else {
            text
        };
        self.notes_held = 0;
        self.last_note = Some(now);
        if self.events.try_send(Event::Note { text }).is_ok() {
            (self.waker)();
        }
    }

    fn run(&mut self, commands: &Receiver<Command>) {
        loop {
            let tick = if self.playing.is_some() || !self.backlog.is_empty() {
                TICK_PLAYING
            } else {
                TICK_IDLE
            };
            match commands.recv_timeout(tick) {
                Ok(Command::Play {
                    id,
                    tones,
                    from_us,
                    volume,
                }) => self.play(id, from_us, volume, |rate| Synth::new(tones, from_us, rate)),
                Ok(Command::Tick { id, volume }) => self.play(id, 0, volume, Synth::wood_block),
                Ok(Command::Stop) => self.stop(),
                Ok(Command::SetVolume(v)) => self.set_volume(v),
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
            self.watchdog();
            self.close_idle();
            self.poll_device();
            self.flush();
        }
    }

    fn sink(&self) -> ErrorSink {
        ErrorSink {
            tx: self.errors_tx.clone(),
            fatal: Arc::clone(&self.fatal),
        }
    }

    /// Drops what an earlier output reported.
    fn clear_errors(&mut self) {
        while self.errors_rx.try_recv().is_ok() {}
        self.fatal.store(false, Ordering::Relaxed);
    }

    /// Opens the output if needed; `Err(reason)` when it can't.
    fn ensure_open(&mut self) -> Result<(), String> {
        if self.output.is_some() {
            return Ok(());
        }
        self.clear_errors();
        let o = self.backend.open(self.sink())?;
        let rate = o.rate();
        self.output = Some(o);
        self.failed = None;
        self.emit(Event::Opened { rate });
        Ok(())
    }

    /// Enters the failed state. After a stream failure (`stream`) any
    /// default device reopens; after an open failure only a new one.
    fn fail(&mut self, reason: String, play: Option<(u64, u64)>, stream: bool) {
        self.output = None;
        self.playing = None;
        self.bump_generation();
        let seen = if stream {
            None
        } else {
            self.backend.default_device()
        };
        self.failed = Some((seen, Instant::now() + DEVICE_POLL));
        self.emit(Event::Failed { reason, play });
    }

    /// Freezes the clock: no source counts into it any more. Returns the
    /// new generation.
    fn bump_generation(&self) -> u64 {
        self.clock
            .generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
    }

    /// Plays the synth `make` builds for the output's rate (a preview or a
    /// countdown tick) under `id`, from `from_us`.
    fn play(&mut self, id: u64, from_us: u64, volume: f32, make: impl FnOnce(u32) -> Synth) {
        if self.playing.is_some() {
            self.stop_quietly();
        }
        if let Err(reason) = self.ensure_open() {
            self.fail(reason, Some((id, from_us)), false);
            return;
        }
        let generation = self.bump_generation();
        let Some(out) = self.output.as_mut() else {
            return;
        };
        let rate = out.rate();
        self.clock.frames.store(0, Ordering::Relaxed);
        self.clock.from_us.store(from_us, Ordering::Relaxed);
        self.clock.rate.store(rate, Ordering::Relaxed);
        let volume = clamp_volume(volume);
        out.play(make(rate), volume, Arc::clone(&self.clock), generation);
        self.playing = Some(Playing {
            id,
            frames: 0,
            moved: Instant::now(),
        });
        self.emit(Event::Started { id, from_us });
    }

    /// Applies `volume` to what plays now (a `Play` brings its own).
    fn set_volume(&mut self, volume: f32) {
        let v = clamp_volume(volume);
        if self.playing.is_some()
            && let Some(o) = self.output.as_mut()
        {
            o.set_volume(v);
        }
    }

    fn stop_quietly(&mut self) {
        self.bump_generation();
        if let Some(o) = self.output.as_mut() {
            o.stop();
        }
        self.playing = None;
        self.idle_since = Instant::now();
    }

    fn stop(&mut self) {
        let Some(p) = self.playing else {
            return;
        };
        let at_us = self.clock.position_us();
        self.stop_quietly();
        self.emit(Event::Stopped { id: p.id, at_us });
    }

    fn stream_errors(&mut self) {
        let mut fatal_text = None;
        while let Ok(e) = self.errors_rx.try_recv() {
            if e.fatal {
                fatal_text.get_or_insert(e.text);
            } else {
                self.note(e.text);
            }
        }
        // The flag survives a full channel.
        if self.fatal.swap(false, Ordering::Relaxed) || fatal_text.is_some() {
            let text = fatal_text.unwrap_or_else(|| "the audio stream failed".to_owned());
            match self.playing {
                Some(p) => {
                    let at = self.clock.position_us();
                    if let Some(o) = self.output.as_mut() {
                        o.stop();
                    }
                    self.fail(text, Some((p.id, at)), true);
                }
                // Lost while idle: nothing to fail; the next play reopens.
                None => {
                    self.output = None;
                    self.note(text);
                }
            }
            // Errors after the fatal one belong to the dropped stream.
            self.clear_errors();
        }
    }

    fn check_end(&mut self) {
        let Some(p) = self.playing else {
            return;
        };
        if self.output.as_ref().is_some_and(|o| o.finished()) {
            let at_us = self.clock.position_us();
            self.playing = None;
            self.idle_since = Instant::now();
            self.emit(Event::Ended { id: p.id, at_us });
        }
    }

    /// A playing clock that stands still for the stall limit: the stream
    /// stopped calling back. The play fails.
    fn watchdog(&mut self) {
        let (Some(p), Some(limit)) = (self.playing, self.backend.stall_limit()) else {
            return;
        };
        let frames = self.clock.frames.load(Ordering::Relaxed);
        let now = Instant::now();
        if frames != p.frames {
            self.playing = Some(Playing {
                frames,
                moved: now,
                ..p
            });
        } else if now.duration_since(p.moved) >= limit {
            let at = self.clock.position_us();
            if let Some(o) = self.output.as_mut() {
                o.stop();
            }
            self.fail(
                "the audio output stopped".to_owned(),
                Some((p.id, at)),
                true,
            );
        }
    }

    fn close_idle(&mut self) {
        if self.playing.is_some() || self.output.is_none() {
            return;
        }
        if let Some(limit) = self.backend.idle_close()
            && self.idle_since.elapsed() >= limit
        {
            self.output = None;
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
            self.clear_errors();
            match self.backend.open(self.sink()) {
                Ok(o) => {
                    let rate = o.rate();
                    self.output = Some(o);
                    self.idle_since = Instant::now();
                    self.emit(Event::Opened { rate });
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
