//! G.37 (Story 5.11): the audio thread with the fake backend. Lazy open,
//! play, stop, end, open failure, fatal and harmless stream errors, the
//! default-device poll after a failure, play after a failure (Retry), and a
//! bounded shutdown. Events are awaited with a bounded poll (20 s,
//! `yield_now`), never a sleep (E4-A4); the clock moves only when the test
//! advances the fake.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};

use ocb_audio::fake::{FAKE_RATE, FakeControl};
use ocb_audio::{AudioHandle, Event, spawn};
use ocb_core::preview::{RELEASE_US, Tone};

fn tones() -> Vec<Tone> {
    vec![
        Tone {
            start_us: 0,
            end_us: 300_000,
            pitch: 81,
        },
        Tone {
            start_us: 500_000,
            end_us: 800_000,
            pitch: 86,
        },
    ]
}

fn rig() -> (AudioHandle, FakeControl) {
    let fake = FakeControl::new();
    let h = spawn(fake.backend(), Box::new(|| {})).unwrap();
    (h, fake)
}

/// The next event, waiting at most 20 s.
fn next(h: &AudioHandle) -> Event {
    let start = Instant::now();
    loop {
        if let Some(e) = h.try_take() {
            return e;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no event");
        std::thread::yield_now();
    }
}

/// Waits until `cond` holds for the fake, at most 20 s.
fn until(what: &str, cond: impl Fn() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::yield_now();
    }
}

#[test]
fn g37_lazy_open_play_and_end() {
    let (mut h, fake) = rig();
    // Nothing opens before the first play.
    assert!(h.try_take().is_none());
    assert_eq!(fake.opens(), 0);
    assert!(h.try_play(tones(), 0, 0.8));
    assert_eq!(next(&h), Event::Opened { rate: FAKE_RATE });
    assert_eq!(next(&h), Event::Started { from_us: 0 });
    assert_eq!(fake.opens(), 1);
    assert!((fake.volume() - 0.8).abs() < f32::EPSILON);
    // The clock follows the frames played.
    fake.advance_us(250_000);
    assert_eq!(h.position_us(), 250_000);
    // Past the end: Ended at the last position (the release tail included).
    fake.advance_us(2_000_000);
    assert_eq!(
        next(&h),
        Event::Ended {
            at_us: 800_000 + RELEASE_US
        }
    );
    // A second play reuses the open output.
    assert!(h.try_play(tones(), 500_000, 0.8));
    assert_eq!(next(&h), Event::Started { from_us: 500_000 });
    assert_eq!(fake.opens(), 1);
    assert_eq!(h.position_us(), 500_000);
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_stop_reports_the_position() {
    let (mut h, fake) = rig();
    h.try_play(tones(), 100_000, 1.0);
    assert_eq!(next(&h), Event::Opened { rate: FAKE_RATE });
    assert_eq!(next(&h), Event::Started { from_us: 100_000 });
    fake.advance_us(150_000);
    assert!(h.try_stop());
    assert_eq!(next(&h), Event::Stopped { at_us: 250_000 });
    until("stopped", || !fake.playing());
    // Stop while idle: no event.
    assert!(h.try_stop());
    // A replay while playing starts again with no Stopped event.
    h.try_play(tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Started { from_us: 0 });
    h.try_play(tones(), 200_000, 1.0);
    assert_eq!(next(&h), Event::Started { from_us: 200_000 });
    assert_eq!(fake.plays(), 3);
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_open_failure_then_device_change() {
    let (mut h, fake) = rig();
    fake.fail_open(Some("no device"));
    h.try_play(tones(), 0, 1.0);
    assert_eq!(
        next(&h),
        Event::Failed {
            reason: "no device".to_owned(),
            at_us: None
        }
    );
    assert!(!fake.playing());
    assert_eq!(fake.plays(), 0);
    // The same default device: no reopen. A new one: reopened (the poll
    // runs about every second; the 20 s bound is generous).
    fake.fail_open(None);
    // Two and a half polls on the same device: nothing (a negative check,
    // so the real time it waits can only make it pass late, never flake).
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2_500) {
        let e = h.try_take();
        assert!(e.is_none(), "reopened on the same device: {e:?}");
        std::thread::yield_now();
    }
    assert_eq!(fake.opens(), 0);
    fake.set_device(Some("headphones"));
    assert_eq!(next(&h), Event::Reopened);
    assert_eq!(fake.opens(), 1);
    // Nothing plays after a reopen until asked.
    assert!(!fake.playing());
    h.try_play(tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Started { from_us: 0 });
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_play_after_a_failure_retries() {
    let (mut h, fake) = rig();
    fake.fail_open(Some("busy"));
    h.try_play(tones(), 0, 1.0);
    assert!(matches!(next(&h), Event::Failed { at_us: None, .. }));
    fake.fail_open(None);
    // Retry is a play: it opens again and starts.
    h.try_play(tones(), 300_000, 1.0);
    assert_eq!(next(&h), Event::Opened { rate: FAKE_RATE });
    assert_eq!(next(&h), Event::Started { from_us: 300_000 });
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_stream_errors() {
    let (mut h, fake) = rig();
    h.try_play(tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Opened { rate: FAKE_RATE });
    assert_eq!(next(&h), Event::Started { from_us: 0 });
    // A harmless one is a note and the play goes on.
    fake.stream_error(false, "route changed");
    assert_eq!(
        next(&h),
        Event::Note {
            text: "route changed".to_owned()
        }
    );
    assert!(fake.playing());
    // A fatal one fails the play at its position and drops the output.
    fake.advance_us(100_000);
    fake.stream_error(true, "stream invalidated");
    assert_eq!(
        next(&h),
        Event::Failed {
            reason: "stream invalidated".to_owned(),
            at_us: Some(100_000)
        }
    );
    // The next play opens a new output.
    h.try_play(tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Opened { rate: FAKE_RATE });
    assert_eq!(fake.opens(), 2);
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_shutdown_is_bounded() {
    let (mut h, _fake) = rig();
    let start = Instant::now();
    assert!(h.shut_down(Duration::from_secs(5)));
    assert!(start.elapsed() < Duration::from_secs(5));
    // Calls after the end are refused, never blocking.
    assert!(!h.try_play(tones(), 0, 1.0) || h.try_take().is_none());
}
