//! C.41 (Story 5.11): the PC preview, `ocb_core::preview`. Tones come from
//! the compiled timeline (press → release, re-presses audible, nothing for
//! notes the timeline does not play) in song time (the modifier lead is
//! removed); the synth renders them chunk by chunk from any start point,
//! deterministic, bounded, with no clicks. Pure: no clock, no thread.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use std::path::PathBuf;

use ocb_core::pipeline::{self, Compiled, FitInput};
use ocb_core::preview::{self, RELEASE_US, Synth, Tone};
use ocb_core::profile::{self, Profile};
use ocb_core::score::Note;

const RATE: u32 = 48_000;

fn oot() -> Profile {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../profiles/oot-switch2-1.1.1.toml");
    profile::parse(&std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")).unwrap()
}

/// A frame at 60 Hz in µs, rounded.
fn f(k: u64) -> u64 {
    (k * 1_000_000 + 30) / 60
}

fn notes(n: &[(u8, u64, u64)]) -> Vec<Note> {
    n.iter()
        .map(|&(pitch, on, len)| Note {
            pitch,
            start_us: f(on),
            duration_us: f(on + len) - f(on),
        })
        .collect()
}

fn compile(n: &[Note], p: &Profile) -> Compiled {
    let fit = pipeline::fit(
        &pipeline::mono(n),
        &FitInput {
            score_transpose: 0,
            manual: Some(0),
        },
        p,
    );
    pipeline::compile(&fit, p)
}

fn render(tones: &[Tone], from_us: u64) -> Vec<f32> {
    let mut s = Synth::new(tones.to_vec(), from_us, RATE);
    let mut out = Vec::new();
    let mut buf = [0.0f32; 1000];
    loop {
        let n = s.fill(&mut buf);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    out
}

fn frame_of(us: u64) -> usize {
    (u128::from(us) * u128::from(RATE) / 1_000_000) as usize
}

fn peak(s: &[f32]) -> f32 {
    s.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn c41_tones_in_song_time() {
    let p = oot();
    // D5, B5, A5 at frames 30, 60, 90, each 20 frames long.
    let c = compile(&notes(&[(74, 30, 20), (83, 60, 20), (81, 90, 20)]), &p);
    let t = preview::tones(&c.timeline, &p);
    assert_eq!(
        t.iter().map(|t| t.pitch).collect::<Vec<_>>(),
        vec![74, 83, 81]
    );
    // The modifier lead (1 frame at 60 Hz) is removed: tones start where
    // the notes start (±1 µs of rounding).
    for (tone, on) in t.iter().zip([30u64, 60, 90]) {
        assert!(tone.start_us.abs_diff(f(on)) <= 1, "{tone:?} vs {}", f(on));
        assert!(tone.end_us > tone.start_us);
        assert!(tone.end_us <= f(on + 20) + 1, "{tone:?}");
    }
    // One tone per press event.
    let presses = c
        .timeline
        .events
        .iter()
        .filter(|e| e.note.is_some())
        .count();
    assert_eq!(t.len(), presses);
}

#[test]
fn c41_repressed_note_is_two_tones() {
    let p = oot();
    // 7 s of D5: longer than max_sustain_ms = 6000, so it is re-pressed.
    let c = compile(&notes(&[(74, 30, 420)]), &p);
    assert!(!c.report.repressed.is_empty());
    let t = preview::tones(&c.timeline, &p);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|t| t.pitch == 74));
    assert!(t[0].end_us <= t[1].start_us);
}

#[test]
fn c41_only_what_the_timeline_plays() {
    let p = oot();
    // A G2 is far below the range: folded, so still played; an empty
    // timeline gives no tone.
    let c = compile(&notes(&[]), &p);
    assert!(preview::tones(&c.timeline, &p).is_empty());
    // Notes the timeline drops (too short at this spacing) give no tone:
    // the tone count equals the timeline's presses, never the notes.
    let c = compile(&notes(&[(74, 30, 1), (83, 31, 1), (81, 32, 1)]), &p);
    let presses = c
        .timeline
        .events
        .iter()
        .filter(|e| e.note.is_some())
        .count();
    assert!(presses < 3, "some must be too short: {presses}");
    assert_eq!(preview::tones(&c.timeline, &p).len(), presses);
}

fn two_tones() -> Vec<Tone> {
    vec![
        Tone {
            start_us: 100_000,
            end_us: 400_000,
            pitch: 81,
        },
        Tone {
            start_us: 1_500_000,
            end_us: 1_800_000,
            pitch: 86,
        },
    ]
}

#[test]
fn c41_synth_shape() {
    let t = two_tones();
    let a = render(&t, 0);
    // Deterministic.
    assert_eq!(a, render(&t, 0));
    // The length is the last tone's end plus the release tail.
    assert_eq!(a.len(), frame_of(1_800_000 + RELEASE_US));
    // Bounded, and audible.
    assert!(peak(&a) <= 1.0);
    assert!(peak(&a) > 0.2, "{}", peak(&a));
    // Silence before the first tone and between the tones.
    assert_eq!(peak(&a[..frame_of(100_000)]), 0.0);
    assert_eq!(
        peak(&a[frame_of(400_000 + RELEASE_US) + 1..frame_of(1_500_000)]),
        0.0
    );
    // No click: the first 1 ms of a tone and the last 1 ms of its release
    // stay small.
    let on = frame_of(100_000);
    assert!(peak(&a[on..on + 48]) < 0.05, "{}", peak(&a[on..on + 48]));
    let off = frame_of(400_000 + RELEASE_US);
    assert!(
        peak(&a[off - 48..off]) < 0.05,
        "{}",
        peak(&a[off - 48..off])
    );
    // The pitch: zero crossings over the sustained part of A5 (880 Hz in
    // MIDI 81 → 880 Hz) match within 2 %.
    let mid = &a[frame_of(200_000)..frame_of(300_000)];
    let ups = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
    let hz = ups / 0.1;
    assert!((hz - 880.0).abs() / 880.0 < 0.02, "{hz}");
}

#[test]
fn c41_synth_from_any_point() {
    let t = two_tones();
    let whole = render(&t, 0);
    // From the middle of the first tone: the same samples after a short
    // fade-in, starting small.
    let from = 250_000;
    let part = render(&t, from);
    let skip = frame_of(from);
    assert_eq!(part.len(), whole.len() - skip);
    assert!(part[0].abs() < 0.01, "{}", part[0]);
    let fade = frame_of(4_000);
    // The first quarter of the fade-in stays well under the full level.
    assert!(peak(&part[..fade / 4]) < 0.3 * peak(&whole[skip..skip + fade]));
    assert_eq!(&part[fade..], &whole[skip + fade..]);
    // From between the tones: silence first, then the second tone.
    let gap = render(&t, 1_000_000);
    assert_eq!(peak(&gap[..frame_of(400_000)]), 0.0);
    assert!(peak(&gap) > 0.2);
    // From the end: nothing.
    assert!(render(&t, 1_800_000 + RELEASE_US).is_empty());
    assert!(render(&t, 60_000_000).is_empty());
    // Nothing to play: nothing.
    assert!(render(&[], 0).is_empty());
}

#[test]
fn c41_synth_position() {
    let mut s = Synth::new(two_tones(), 1_000_000, RATE);
    assert_eq!(s.position_frames(), 0);
    let mut buf = [0.0f32; 480];
    assert_eq!(s.fill(&mut buf), 480);
    assert_eq!(s.position_frames(), 480);
    assert_eq!(s.rate(), RATE);
}
