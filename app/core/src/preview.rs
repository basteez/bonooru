//! The PC preview (Story 5.11, AD-16, CAP-9): the compiled timeline turned
//! into tones and an original synthesised ocarina-like timbre. The audio
//! adapter plays what [`Synth::fill`] writes; this module only computes
//! samples.
//!
//! - [`tones`]: one [`Tone`] per press in the timeline, so the preview plays
//!   what the Switch would get (re-presses audible, nothing for notes the
//!   timeline drops), in song time (the modifier lead removed).
//! - [`Synth`]: mono `f32` samples, chunk by chunk from any start point, so
//!   a long song never needs one big buffer. Every sample is a function of
//!   its time, which keeps the output deterministic and seekable.
//!
//! The timbre: a sine with a weak 2nd and 3rd harmonic, a 20 ms
//! raised-cosine attack and a 40 ms release, a gentle vibrato that fades in
//! after 150 ms, and a soft breath noise during the attack.
//!
//! [`Synth::wood_block`] (Story 6.4) is the countdown's tick: an original
//! synthesised soft wood-block sound, two exponentially decaying inharmonic
//! partials after a 1 ms attack, with a short noise click at the onset.

use crate::pipeline::{Timeline, button_bit};
use crate::profile::Profile;

/// One sounding note of the preview, in song time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone {
    pub start_us: u64,
    /// The release: the release tail starts here.
    pub end_us: u64,
    /// The sounding MIDI pitch.
    pub pitch: u8,
}

/// The release tail after a tone's end, µs.
pub const RELEASE_US: u64 = 40_000;
/// The attack, µs.
pub const ATTACK_US: u64 = 20_000;
/// The fade-in when the preview starts inside a tone, µs.
pub const FADE_IN_US: u64 = 4_000;

// The purity gate (C.4) allows no `std` float module, so π is spelled out.
#[allow(clippy::approx_constant)]
const PI: f64 = 3.141_592_653_589_793;
const TAU: f64 = 2.0 * PI;
const GAIN: f64 = 0.5;
const H2: f64 = 0.12;
const H3: f64 = 0.05;
const VIBRATO_HZ: f64 = 5.0;
const VIBRATO_DEPTH: f64 = 0.0025;
const VIBRATO_DELAY_S: f64 = 0.15;
const VIBRATO_RAMP_S: f64 = 0.25;
const BREATH: f64 = 0.03;
const BREATH_S: f64 = 0.06;

/// The countdown tick's length, µs (Story 6.4): silent after this.
pub const WOOD_BLOCK_US: u64 = 150_000;
/// The tick's main partial, Hz.
pub const WOOD_BLOCK_HZ: f64 = 1_000.0;
/// The second (inharmonic) partial, as a ratio of the first.
const WB_RATIO2: f64 = 2.61;
/// Its level relative to the first.
const WB_LEVEL2: f64 = 0.35;
/// Decay time constants of the two partials, s.
const WB_TAU1_S: f64 = 0.025;
const WB_TAU2_S: f64 = 0.010;
/// The raised-cosine attack, s.
const WB_ATTACK_S: f64 = 0.001;
/// The noise click at the onset: length (s) and level.
const WB_CLICK_S: f64 = 0.003;
const WB_CLICK: f64 = 0.15;
/// The overall level (peak well under 1.0).
const WB_GAIN: f64 = 0.45;

/// What a [`Synth`] sounds like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timbre {
    /// The preview's ocarina-like voice (Story 5.11).
    Ocarina,
    /// The countdown's wood-block tick (Story 6.4).
    WoodBlock,
}

/// The tones of a compiled timeline. A tone starts at an event that
/// presses a note and ends at the first later event that releases that
/// note's button or presses another note. Times move back by the profile's
/// modifier lead, so they match the Roll's song time.
#[must_use]
pub fn tones(timeline: &Timeline, p: &Profile) -> Vec<Tone> {
    let lead = u64::from(p.modifier_lead_us());
    let at = |t: u32| u64::from(t).saturating_sub(lead);
    let events = &timeline.events;
    let mut out = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let Some(n) = e.note else { continue };
        let bit = button_bit(n.fingering.button);
        let end = events
            .iter()
            .skip(i + 1)
            .find(|x| x.note.is_some() || x.state.buttons & bit == 0)
            // No releasing event (not possible for a compiled timeline,
            // which ends with every button up): the timeline's last event.
            .or(events.last())
            .map_or(e.t_us, |x| x.t_us);
        if end > e.t_us {
            out.push(Tone {
                start_us: at(e.t_us),
                end_us: at(end),
                pitch: n.pitch,
            });
        }
    }
    out
}

/// A tone in frames, with its frequency.
#[derive(Clone, Copy, Debug)]
struct Voice {
    start: u64,
    end: u64,
    hz: f64,
}

/// The preview's sample source: mono `f32` at `rate`, from `from_us` on.
#[derive(Clone, Debug)]
pub struct Synth {
    voices: Vec<Voice>,
    rate: u32,
    /// The absolute frame of the next sample.
    pos: u64,
    /// The first frame written.
    from: u64,
    /// One past the last frame with sound.
    end: u64,
    /// The first voice that may still sound.
    first: usize,
    timbre: Timbre,
}

fn frames(us: u64, rate: u32) -> u64 {
    let v = u128::from(us) * u128::from(rate) / 1_000_000;
    u64::try_from(v).unwrap_or(u64::MAX)
}

fn hz_of(pitch: u8) -> f64 {
    440.0 * ((f64::from(pitch) - 69.0) / 12.0).exp2()
}

/// Raised cosine from 0 (x ≤ 0) to 1 (x ≥ 1).
fn ramp(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    0.5 - 0.5 * (PI * x).cos()
}

/// A deterministic value in −1..1 from an integer (a mixing hash).
fn noise(n: u64) -> f64 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // The top 53 bits as a fraction.
    let frac = (z >> 11) as f64 / (1u64 << 53) as f64;
    frac * 2.0 - 1.0
}

impl Synth {
    /// A synth for `tones` starting at `from_us`, at `rate` frames per
    /// second (at least 1).
    #[must_use]
    pub fn new(tones: Vec<Tone>, from_us: u64, rate: u32) -> Self {
        let rate = rate.max(1);
        let release = frames(RELEASE_US, rate);
        let mut voices: Vec<Voice> = tones
            .iter()
            .map(|t| {
                let start = frames(t.start_us, rate);
                Voice {
                    start,
                    // A malformed tone (end before start) is empty.
                    end: frames(t.end_us, rate).max(start),
                    hz: hz_of(t.pitch),
                }
            })
            .collect();
        voices.sort_by_key(|v| v.start);
        let end = voices
            .iter()
            .map(|v| v.end.saturating_add(release))
            .max()
            .unwrap_or(0);
        let from = frames(from_us, rate);
        Self {
            voices,
            rate,
            pos: from,
            from,
            end,
            first: 0,
            timbre: Timbre::Ocarina,
        }
    }

    /// One countdown tick (Story 6.4): the wood-block sound from its
    /// onset, [`WOOD_BLOCK_US`] long, at `rate` frames per second (at
    /// least 1). Every sample is a function of its time.
    #[must_use]
    pub fn wood_block(rate: u32) -> Self {
        let rate = rate.max(1);
        let end = frames(WOOD_BLOCK_US, rate);
        Self {
            voices: vec![Voice {
                start: 0,
                end,
                hz: WOOD_BLOCK_HZ,
            }],
            rate,
            pos: 0,
            from: 0,
            end,
            first: 0,
            timbre: Timbre::WoodBlock,
        }
    }

    /// The frame rate.
    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Whether every sample has been written (the next fill writes 0).
    #[must_use]
    pub fn finished(&self) -> bool {
        self.pos >= self.end
    }

    /// Frames written so far.
    #[must_use]
    pub fn position_frames(&self) -> u64 {
        self.pos.saturating_sub(self.from)
    }

    /// Writes the next samples into `out` and returns how many were
    /// written; 0 means the end.
    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        if self.timbre == Timbre::WoodBlock {
            return self.fill_wood_block(out);
        }
        let release = frames(RELEASE_US, self.rate);
        let fade = frames(FADE_IN_US, self.rate).max(1);
        let mut n = 0;
        for slot in out.iter_mut() {
            if self.pos >= self.end {
                break;
            }
            // Skip voices whose release is over.
            while self
                .voices
                .get(self.first)
                .is_some_and(|v| v.end.saturating_add(release) <= self.pos)
            {
                self.first += 1;
            }
            let mut v = 0.0;
            for voice in self.voices.iter().skip(self.first) {
                if voice.start > self.pos {
                    break;
                }
                v += self.voice_at(voice, release);
            }
            let since = self.pos.saturating_sub(self.from);
            if since < fade {
                v *= since as f64 / fade as f64;
            }
            *slot = v.clamp(-1.0, 1.0) as f32;
            self.pos += 1;
            n += 1;
        }
        n
    }

    /// [`Synth::fill`] for the wood-block tick.
    fn fill_wood_block(&mut self, out: &mut [f32]) -> usize {
        let rate = f64::from(self.rate);
        let mut n = 0;
        for slot in out.iter_mut() {
            if self.pos >= self.end {
                break;
            }
            let t = self.pos as f64 / rate;
            let attack = ramp(t / WB_ATTACK_S);
            let p1 = (-t / WB_TAU1_S).exp() * (TAU * WOOD_BLOCK_HZ * t).sin();
            let p2 =
                WB_LEVEL2 * (-t / WB_TAU2_S).exp() * (TAU * WOOD_BLOCK_HZ * WB_RATIO2 * t).sin();
            let click = WB_CLICK * (1.0 - ramp(t / WB_CLICK_S)) * noise(self.pos);
            let v = WB_GAIN * (attack * (p1 + p2) + click) / (1.0 + WB_LEVEL2);
            *slot = v.clamp(-1.0, 1.0) as f32;
            self.pos += 1;
            n += 1;
        }
        n
    }

    /// One voice's sample at the current frame.
    fn voice_at(&self, voice: &Voice, release: u64) -> f64 {
        let rate = f64::from(self.rate);
        let k = self.pos.saturating_sub(voice.start);
        let tau = k as f64 / rate;
        // Envelope: attack, then the release from the end.
        let attack = ramp(tau / (ATTACK_US as f64 / 1e6));
        let amp = if self.pos < voice.end {
            attack
        } else {
            let into = (self.pos - voice.end) as f64 / release.max(1) as f64;
            let level = ramp(
                voice.end.saturating_sub(voice.start) as f64 / rate / (ATTACK_US as f64 / 1e6),
            );
            level * (1.0 - ramp(into))
        };
        if amp <= 0.0 {
            return 0.0;
        }
        // Vibrato as phase modulation, faded in after a delay.
        let depth = VIBRATO_DEPTH * ramp((tau - VIBRATO_DELAY_S) / VIBRATO_RAMP_S);
        let wobble = depth * voice.hz / VIBRATO_HZ * (TAU * VIBRATO_HZ * tau).sin();
        let phase = TAU * voice.hz * tau + wobble;
        let tone = phase.sin() + H2 * (2.0 * phase).sin() + H3 * (3.0 * phase).sin();
        let breath = BREATH * (1.0 - ramp(tau / BREATH_S)) * noise(voice.start ^ (k << 20));
        GAIN * amp * (tone + breath) / (1.0 + H2 + H3)
    }
}
