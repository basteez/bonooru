//! The real output: rodio 0.23 on the default device (cpal underneath).
//! Covered by the owner's listening check (H.41), not by CI: CI machines
//! have no audio device.

use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel::Sender;
use ocb_core::preview::Synth;
use rodio::cpal::traits::HostTrait as _;
use rodio::{CpalErrorKind, DeviceSinkBuilder, DeviceTrait as _, MixerDeviceSink, Player, Source};

use crate::{Backend, Clock, Output, StreamError};

/// Samples computed per synth call.
const CHUNK: usize = 512;

/// The system's default output, through rodio.
#[derive(Debug, Default)]
pub struct RodioBackend;

impl RodioBackend {
    /// The real backend. Opens nothing until the first play.
    #[must_use]
    pub fn system() -> Self {
        Self
    }
}

impl Backend for RodioBackend {
    fn open(&mut self, errors: Sender<StreamError>) -> Result<Box<dyn Output>, String> {
        let builder = DeviceSinkBuilder::from_default_device().map_err(|e| e.to_string())?;
        let mut sink = builder
            .with_error_callback(move |e: rodio::CpalError| {
                // Runs on the device's thread: never block here.
                let fatal = matches!(
                    e.kind(),
                    CpalErrorKind::StreamInvalidated | CpalErrorKind::DeviceNotAvailable
                );
                let _ = errors.try_send(StreamError {
                    fatal,
                    text: e.to_string(),
                });
            })
            .open_stream()
            .map_err(|e| e.to_string())?;
        sink.log_on_drop(false);
        let rate = sink.config().sample_rate().get();
        Ok(Box::new(RodioOutput {
            sink,
            player: None,
            rate,
            ended: Arc::new(AtomicBool::new(false)),
        }))
    }

    fn default_device(&mut self) -> Option<String> {
        let device = rodio::cpal::default_host().default_output_device()?;
        device.id().ok().map(|id| id.to_string())
    }
}

struct RodioOutput {
    sink: MixerDeviceSink,
    player: Option<Player>,
    rate: u32,
    ended: Arc<AtomicBool>,
}

impl Output for RodioOutput {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>) {
        self.stop();
        let ended = Arc::new(AtomicBool::new(false));
        self.ended = Arc::clone(&ended);
        let source = Counting {
            synth,
            clock,
            ended,
            buf: vec![0.0; CHUNK],
            len: 0,
            at: 0,
            rate: NonZero::new(self.rate).unwrap_or(NonZero::<u32>::MIN),
        };
        let player = Player::connect_new(self.sink.mixer());
        player.set_volume(volume);
        player.append(source);
        player.play();
        self.player = Some(player);
    }

    fn stop(&mut self) {
        if let Some(p) = self.player.take() {
            p.stop();
        }
    }

    fn finished(&self) -> bool {
        self.ended.load(Ordering::Relaxed)
    }
}

/// The synth as a rodio source that counts the frames it produces (the
/// preview clock) and flags its end.
struct Counting {
    synth: Synth,
    clock: Arc<Clock>,
    ended: Arc<AtomicBool>,
    buf: Vec<f32>,
    len: usize,
    at: usize,
    rate: NonZero<u32>,
}

impl Iterator for Counting {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.len {
            self.len = self.synth.fill(&mut self.buf);
            self.at = 0;
            if self.len == 0 {
                self.ended.store(true, Ordering::Relaxed);
                return None;
            }
        }
        let v = self.buf.get(self.at).copied();
        self.at += 1;
        self.clock.frames.fetch_add(1, Ordering::Relaxed);
        v
    }
}

impl Source for Counting {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        NonZero::<u16>::MIN
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
