//! The real output: rodio 0.23 on the default device (cpal underneath).
//! Covered by the owner's listening check (H.41), not by CI: CI machines
//! have no audio device. The counting source has unit tests below.

use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ocb_core::preview::Synth;
use rodio::cpal::traits::HostTrait as _;
use rodio::{CpalErrorKind, DeviceSinkBuilder, DeviceTrait as _, MixerDeviceSink, Player, Source};

use crate::{Backend, Clock, ErrorSink, Output};

/// Samples computed per synth call.
const CHUNK: usize = 512;
/// The fade-out when a play is stopped (no click), µs.
pub const FADE_OUT_US: u64 = 10_000;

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
    fn open(&mut self, errors: ErrorSink) -> Result<Box<dyn Output>, String> {
        let builder = DeviceSinkBuilder::from_default_device().map_err(|e| e.to_string())?;
        let mut sink = builder
            .with_error_callback(move |e: rodio::CpalError| {
                // Runs on the device's thread: never blocks.
                let fatal = matches!(
                    e.kind(),
                    CpalErrorKind::StreamInvalidated
                        | CpalErrorKind::DeviceNotAvailable
                        | CpalErrorKind::HostUnavailable
                );
                errors.report(fatal, e.to_string());
            })
            .open_stream()
            .map_err(|e| e.to_string())?;
        sink.log_on_drop(false);
        let rate = sink.config().sample_rate().get();
        Ok(Box::new(RodioOutput {
            sink,
            current: None,
            fading: Vec::new(),
            rate,
        }))
    }

    fn default_device(&mut self) -> Option<String> {
        let device = rodio::cpal::default_host().default_output_device()?;
        device.id().ok().map(|id| id.to_string())
    }
}

/// A play's player and the flags its source shares.
struct Voice {
    player: Player,
    fade: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
}

struct RodioOutput {
    sink: MixerDeviceSink,
    current: Option<Voice>,
    /// Stopped plays still fading out; dropped once their source ends.
    fading: Vec<Voice>,
    rate: u32,
}

impl Output for RodioOutput {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn play(&mut self, synth: Synth, volume: f32, clock: Arc<Clock>, generation: u64) {
        self.stop();
        let fade = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let source = Counting::new(
            synth,
            clock,
            generation,
            Arc::clone(&fade),
            Arc::clone(&ended),
        );
        let player = Player::connect_new(self.sink.mixer());
        player.set_volume(volume);
        player.append(source);
        player.play();
        self.current = Some(Voice {
            player,
            fade,
            ended,
        });
    }

    fn set_volume(&mut self, volume: f32) {
        if let Some(v) = &self.current {
            v.player.set_volume(volume);
        }
    }

    fn stop(&mut self) {
        self.fading.retain(|v| !v.ended.load(Ordering::Relaxed));
        if let Some(v) = self.current.take() {
            // The source fades out and ends by itself (no click).
            v.fade.store(true, Ordering::Relaxed);
            self.fading.push(v);
        }
    }

    fn finished(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|v| v.ended.load(Ordering::Relaxed))
    }
}

impl Drop for RodioOutput {
    fn drop(&mut self) {
        for v in self.current.iter().chain(&self.fading) {
            v.player.stop();
        }
    }
}

/// The synth as a rodio source: it counts the frames it produces into the
/// clock (the preview clock, for its generation only), flags its end, and
/// fades out over [`FADE_OUT_US`] once asked to stop.
struct Counting {
    synth: Synth,
    clock: Arc<Clock>,
    generation: u64,
    fade: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    buf: Vec<f32>,
    len: usize,
    at: usize,
    rate: NonZero<u32>,
    /// Frames left in the fade-out once it started.
    fade_left: Option<u64>,
    fade_len: u64,
}

impl Counting {
    fn new(
        synth: Synth,
        clock: Arc<Clock>,
        generation: u64,
        fade: Arc<AtomicBool>,
        ended: Arc<AtomicBool>,
    ) -> Self {
        let rate = synth.rate();
        let fade_len =
            u64::try_from(u128::from(FADE_OUT_US) * u128::from(rate) / 1_000_000).unwrap_or(1);
        Self {
            synth,
            clock,
            generation,
            fade,
            ended,
            buf: vec![0.0; CHUNK],
            len: 0,
            at: 0,
            rate: NonZero::new(rate).unwrap_or(NonZero::<u32>::MIN),
            fade_left: None,
            fade_len: fade_len.max(1),
        }
    }

    fn end(&self) -> Option<f32> {
        self.ended.store(true, Ordering::Relaxed);
        None
    }
}

impl Iterator for Counting {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.fade_left.is_none() && self.fade.load(Ordering::Relaxed) {
            self.fade_left = Some(self.fade_len);
        }
        let gain = match self.fade_left {
            Some(0) => return self.end(),
            Some(left) => {
                self.fade_left = Some(left - 1);
                left as f32 / self.fade_len as f32
            }
            None => 1.0,
        };
        if self.at >= self.len {
            self.len = self.synth.fill(&mut self.buf);
            self.at = 0;
            if self.len == 0 {
                return self.end();
            }
        }
        let v = self.buf.get(self.at).copied().unwrap_or(0.0);
        self.at += 1;
        self.clock.count(self.generation, 1);
        Some(v * gain)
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use std::sync::atomic::Ordering;

    use ocb_core::preview::Tone;

    use super::*;

    const RATE: u32 = 48_000;

    fn source(generation: u64) -> (Counting, Arc<Clock>, Arc<AtomicBool>, Arc<AtomicBool>) {
        let tones = vec![Tone {
            start_us: 0,
            end_us: 2_000_000,
            pitch: 81,
        }];
        let clock = Arc::new(Clock::default());
        clock.generation.store(generation, Ordering::Relaxed);
        let fade = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let c = Counting::new(
            Synth::new(tones, 0, RATE),
            Arc::clone(&clock),
            generation,
            Arc::clone(&fade),
            Arc::clone(&ended),
        );
        (c, clock, fade, ended)
    }

    /// G.37 (review 2026-11-29): a stop fades out over 10 ms and ends; the
    /// fade's samples stay under a falling line, so there is no click.
    #[test]
    fn g37_stop_fades_out() {
        let (mut c, _clock, fade, ended) = source(1);
        // Into the sustain.
        let before: Vec<f32> = (0..9_600).map(|_| c.next().unwrap()).collect();
        let level = before[4_800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(level > 0.2);
        fade.store(true, Ordering::Relaxed);
        let mut tail = Vec::new();
        for v in c.by_ref() {
            tail.push(v);
            assert!(tail.len() < 10_000, "no end");
        }
        assert!(ended.load(Ordering::Relaxed));
        let n = usize::try_from(FADE_OUT_US * u64::from(RATE) / 1_000_000).unwrap();
        assert_eq!(tail.len(), n);
        for (i, v) in tail.iter().enumerate() {
            let limit = level * (n - i) as f32 / n as f32 + 1e-6;
            assert!(v.abs() <= limit, "{i}: {v} over {limit}");
        }
        assert!(tail.last().unwrap().abs() < 0.01);
    }

    /// G.37: a source counts only for its own generation (a stopped or
    /// replaced play never moves the clock).
    #[test]
    fn g37_counts_for_its_generation_only() {
        let (mut c, clock, _fade, _ended) = source(5);
        for _ in 0..480 {
            c.next();
        }
        assert_eq!(clock.frames.load(Ordering::Relaxed), 480);
        clock.generation.store(6, Ordering::Relaxed);
        for _ in 0..480 {
            c.next();
        }
        assert_eq!(clock.frames.load(Ordering::Relaxed), 480);
    }
}
