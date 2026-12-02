//! G.37 (Story 5.11): the audio thread with the fake backend. Lazy open,
//! play, stop, end, open failure, fatal and harmless stream errors, the
//! default-device poll after a failure, play after a failure (Retry), the
//! play ids, state events never lost behind notes, the fatal flag through a
//! full error channel, the watchdog, the idle close, and a bounded
//! shutdown. Events are awaited with a bounded poll (20 s, `yield_now`),
//! never a sleep (E4-A4); the clock moves only when the test advances the
//! fake. The few real-time waits are lower bounds (a watchdog limit) or
//! negative checks, which can only pass late, never flake. Story 5.13 D4:
//! the live volume (`try_set_volume`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};

use ocb_audio::fake::{FAKE_RATE, FakeControl};
use ocb_audio::{AudioHandle, Event, QUEUE, spawn};
use ocb_core::preview::{RELEASE_US, Tone, WOOD_BLOCK_US};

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

/// The next event that is not a note.
fn next_state(h: &AudioHandle) -> Event {
    loop {
        let e = next(h);
        if !matches!(e, Event::Note { .. }) {
            return e;
        }
    }
}

/// Waits until `cond` holds, at most 20 s.
fn until(what: &str, cond: impl Fn() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::yield_now();
    }
}

/// No event for `ms` of real time (a negative check).
fn quiet(h: &AudioHandle, ms: u64, what: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        let e = h.try_take();
        assert!(e.is_none(), "{what}: {e:?}");
        std::thread::yield_now();
    }
}

fn opened() -> Event {
    Event::Opened { rate: FAKE_RATE }
}

#[test]
fn g37_lazy_open_play_and_end() {
    let (mut h, fake) = rig();
    // Nothing opens before the first play.
    assert!(h.try_take().is_none());
    assert_eq!(fake.opens(), 0);
    assert!(h.try_play(1, tones(), 0, 0.8));
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    assert_eq!(fake.opens(), 1);
    assert!((fake.volume() - 0.8).abs() < f32::EPSILON);
    // The clock follows the frames played.
    fake.advance_us(250_000);
    assert_eq!(h.position_us(), 250_000);
    // Exactly to the end (the release tail included): Ended at once.
    fake.advance_us(800_000 + RELEASE_US - 250_000);
    assert_eq!(
        next(&h),
        Event::Ended {
            id: 1,
            at_us: 800_000 + RELEASE_US
        }
    );
    // A second play reuses the open output.
    assert!(h.try_play(2, tones(), 500_000, 0.8));
    assert_eq!(
        next(&h),
        Event::Started {
            id: 2,
            from_us: 500_000
        }
    );
    assert_eq!(fake.opens(), 1);
    assert_eq!(h.position_us(), 500_000);
    // Shut down while playing: bounded, and nothing is accepted after.
    assert!(h.shut_down(Duration::from_secs(5)));
    assert!(!h.try_play(3, tones(), 0, 0.8));
    assert!(!h.try_stop());
}

#[test]
fn g37_stop_reports_the_position() {
    let (mut h, fake) = rig();
    h.try_play(7, tones(), 100_000, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(
        next(&h),
        Event::Started {
            id: 7,
            from_us: 100_000
        }
    );
    fake.advance_us(150_000);
    assert!(h.try_stop());
    assert_eq!(
        next(&h),
        Event::Stopped {
            id: 7,
            at_us: 250_000
        }
    );
    until("stopped", || !fake.playing());
    // A stopped play no longer moves the clock.
    fake.advance_us(100_000);
    assert_eq!(h.position_us(), 250_000);
    // Stop while idle: no event.
    assert!(h.try_stop());
    // A replay while playing starts again with no Stopped event.
    h.try_play(8, tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Started { id: 8, from_us: 0 });
    h.try_play(9, tones(), 200_000, 1.0);
    assert_eq!(
        next(&h),
        Event::Started {
            id: 9,
            from_us: 200_000
        }
    );
    assert_eq!(fake.plays(), 3);
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_open_failure_then_device_change() {
    let (mut h, fake) = rig();
    fake.fail_open(Some("no device"));
    h.try_play(1, tones(), 40_000, 1.0);
    assert_eq!(
        next(&h),
        Event::Failed {
            reason: "no device".to_owned(),
            play: Some((1, 40_000))
        }
    );
    assert!(!fake.playing());
    assert_eq!(fake.plays(), 0);
    fake.fail_open(None);
    // Two and a half polls on the same device: nothing.
    quiet(&h, 2_500, "reopened on the same device");
    assert_eq!(fake.opens(), 0);
    fake.set_device(Some("headphones"));
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Reopened);
    assert_eq!(fake.opens(), 1);
    // Nothing plays after a reopen until asked.
    assert!(!fake.playing());
    h.try_play(2, tones(), 0, 1.0);
    assert_eq!(next(&h), Event::Started { id: 2, from_us: 0 });
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_play_after_a_failure_retries() {
    let (mut h, fake) = rig();
    fake.fail_open(Some("busy"));
    h.try_play(1, tones(), 0, 1.0);
    assert!(matches!(
        next(&h),
        Event::Failed {
            play: Some((1, 0)),
            ..
        }
    ));
    fake.fail_open(None);
    // Retry is a play: it opens again and starts.
    h.try_play(2, tones(), 300_000, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(
        next(&h),
        Event::Started {
            id: 2,
            from_us: 300_000
        }
    );
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_stream_errors() {
    let (mut h, fake) = rig();
    h.try_play(1, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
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
            play: Some((1, 100_000))
        }
    );
    // After a stream failure the same device reopens by itself (a sample
    // rate change on the same device, review 2026-11-29).
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Reopened);
    assert_eq!(fake.opens(), 2);
    assert!(h.shut_down(Duration::from_secs(5)));
}

/// Review 2026-11-29 (H1): a flood of notes never pushes out a state
/// event, and a fatal error is seen through a full error channel.
#[test]
fn g37_state_events_survive_a_flood() {
    let (mut h, fake) = rig();
    h.try_play(1, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    // Many underruns, and the UI does not drain meanwhile.
    for _ in 0..(4 * QUEUE) {
        fake.stream_error(false, "underrun");
    }
    fake.advance_us(2_000_000);
    // The end still arrives; the notes are few and counted.
    let mut notes = 0;
    let end = loop {
        match next(&h) {
            Event::Note { .. } => notes += 1,
            e => break e,
        }
    };
    assert!(matches!(end, Event::Ended { id: 1, .. }), "{end:?}");
    assert!(notes <= 2, "{notes} notes");
    // A fatal error behind a full error channel: still a failure.
    h.try_play(2, tones(), 0, 1.0);
    assert_eq!(next_state(&h), Event::Started { id: 2, from_us: 0 });
    for _ in 0..(2 * QUEUE) {
        fake.stream_error(false, "underrun");
    }
    fake.stream_error(true, "stream invalidated");
    assert!(matches!(
        next_state(&h),
        Event::Failed {
            play: Some((2, _)),
            ..
        }
    ));
    assert!(h.shut_down(Duration::from_secs(5)));
}

/// Review 2026-11-29 (M2): a playing clock that stands still past the
/// stall limit fails the play.
#[test]
fn g37_watchdog() {
    let (mut h, fake) = rig();
    fake.set_stall_limit(Some(Duration::from_millis(200)));
    h.try_play(1, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    fake.advance_us(50_000);
    assert_eq!(
        next(&h),
        Event::Failed {
            reason: "the audio output stopped".to_owned(),
            play: Some((1, 50_000))
        }
    );
    assert!(h.shut_down(Duration::from_secs(5)));
}

/// Review 2026-11-29 (M7): a fatal error while idle is a note, not a
/// failure, and an idle output closes and reopens on the next play.
#[test]
fn g37_idle_output() {
    let (mut h, fake) = rig();
    h.try_play(1, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    h.try_stop();
    assert!(matches!(next(&h), Event::Stopped { id: 1, .. }));
    fake.stream_error(true, "stream invalidated");
    assert_eq!(
        next(&h),
        Event::Note {
            text: "stream invalidated".to_owned()
        }
    );
    h.try_play(2, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 2, from_us: 0 });
    assert_eq!(fake.opens(), 2);
    // Idle close.
    fake.set_idle_close(Some(Duration::from_millis(100)));
    h.try_stop();
    assert!(matches!(next(&h), Event::Stopped { id: 2, .. }));
    quiet(&h, 400, "an event while idle");
    h.try_play(3, tones(), 0, 1.0);
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 3, from_us: 0 });
    assert_eq!(fake.opens(), 3);
    assert!(h.shut_down(Duration::from_secs(5)));
}

#[test]
fn g37_shutdown_is_bounded() {
    let (mut h, _fake) = rig();
    let start = Instant::now();
    assert!(h.shut_down(Duration::from_secs(5)));
    assert!(start.elapsed() < Duration::from_secs(5));
    // Calls after the end are refused, never blocking.
    assert!(!h.try_play(1, tones(), 0, 1.0));
    assert!(h.try_take().is_none());
}

/// Review 2026-11-29 (H1): with the UI not draining, more state events
/// than the queue holds all arrive, in order, once it drains.
#[test]
fn g37_backlog_keeps_every_state_event() {
    let (mut h, fake) = rig();
    for id in 1..=12 {
        until("play queued", || h.try_play(id, tones(), 0, 1.0));
        until("stop queued", || h.try_stop());
    }
    until("all handled", || fake.plays() == 12 && !fake.playing());
    let mut got = Vec::new();
    let start = Instant::now();
    while got.len() < 25 {
        assert!(start.elapsed() < Duration::from_secs(20), "{got:?}");
        if let Some(e) = h.try_take() {
            got.push(e);
        } else {
            std::thread::yield_now();
        }
    }
    assert_eq!(got[0], opened());
    for id in 1..=12u64 {
        let i = 1 + 2 * (id as usize - 1);
        assert_eq!(got[i], Event::Started { id, from_us: 0 });
        assert!(matches!(got[i + 1], Event::Stopped { id: s, .. } if s == id));
    }
    assert!(h.shut_down(Duration::from_secs(5)));
}

/// Story 5.13 D4: a volume change while a play runs reaches the output at
/// once, with no new play; it is clamped; the next play brings its own
/// volume; a change while idle touches nothing; at 0 the play still runs.
#[test]
fn g37_set_volume_while_playing() {
    let (mut h, fake) = rig();
    assert!(h.try_play(1, tones(), 0, 0.8));
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    assert!((fake.volume() - 0.8).abs() < f32::EPSILON);
    assert!(h.try_set_volume(0.7));
    until("volume 0.7", || (fake.volume() - 0.7).abs() < f32::EPSILON);
    assert_eq!(fake.plays(), 1, "no new play");
    assert!(fake.playing());
    // Clamped (and NaN is silence).
    assert!(h.try_set_volume(1.5));
    until("volume 1.0", || (fake.volume() - 1.0).abs() < f32::EPSILON);
    assert!(h.try_set_volume(f32::NAN));
    until("volume 0", || fake.volume() == 0.0);
    // Silent, but the play goes on: the clock moves.
    fake.advance_us(100_000);
    assert_eq!(h.position_us(), 100_000);
    assert!(fake.playing());
    assert_eq!(fake.plays(), 1);
    // Stopped: a change while idle does not reach the output.
    assert!(h.try_stop());
    assert_eq!(
        next(&h),
        Event::Stopped {
            id: 1,
            at_us: 100_000
        }
    );
    // Review 2026-11-30: a value of its own (0.3, not the next play's), and
    // the count of changes that reached the output: none while idle (the
    // play after it is a barrier, the thread runs commands in order).
    let changes = fake.volume_changes();
    assert_eq!(changes, 3);
    assert!(h.try_set_volume(0.3));
    // The next play brings the app's current volume.
    assert!(h.try_play(2, tones(), 0, 0.4));
    assert_eq!(next(&h), Event::Started { id: 2, from_us: 0 });
    assert_eq!(
        fake.volume_changes(),
        changes,
        "the idle change reached nothing"
    );
    assert!((fake.volume() - 0.4).abs() < f32::EPSILON);
    assert_eq!(fake.plays(), 2);
    assert!(h.shut_down(Duration::from_secs(5)));
    assert!(!h.try_set_volume(0.5));
}

/// C.50 (Story 6.4 AC 3): a countdown tick is a play of its own id: it
/// opens the output when needed, replaces a playing preview (no `Stopped`
/// for it, as a new `Play`), plays the wood block from 0 at the volume
/// given, and ends after `WOOD_BLOCK_US`.
#[test]
fn c50_tick_plays_the_wood_block() {
    let (mut h, fake) = rig();
    assert!(h.try_tick(1, 0.6));
    assert_eq!(next(&h), opened());
    assert_eq!(next(&h), Event::Started { id: 1, from_us: 0 });
    assert_eq!(fake.plays(), 1);
    assert!((fake.volume() - 0.6).abs() < f32::EPSILON);
    fake.advance_us(WOOD_BLOCK_US);
    assert_eq!(
        next(&h),
        Event::Ended {
            id: 1,
            at_us: WOOD_BLOCK_US
        }
    );
    // A tick while a preview plays replaces it.
    assert!(h.try_play(2, tones(), 0, 0.8));
    assert_eq!(next(&h), Event::Started { id: 2, from_us: 0 });
    fake.advance_us(100_000);
    assert!(h.try_tick(3, 0.8));
    assert_eq!(next(&h), Event::Started { id: 3, from_us: 0 });
    assert_eq!(h.position_us(), 0);
    assert_eq!(fake.plays(), 3);
    assert_eq!(fake.opens(), 1);
    fake.advance_us(WOOD_BLOCK_US);
    assert_eq!(
        next(&h),
        Event::Ended {
            id: 3,
            at_us: WOOD_BLOCK_US
        }
    );
    // A full queue refuses the tick: the thread is held inside the stop of
    // a playing preview, so nothing after the stop is taken (FIFO).
    assert!(h.try_play(5, tones(), 0, 0.8));
    assert_eq!(next(&h), Event::Started { id: 5, from_us: 0 });
    fake.hold_stops();
    assert!(h.try_stop());
    let mut refused = false;
    for i in 0..=QUEUE {
        if !h.try_tick(10 + u64::try_from(i).unwrap(), 0.8) {
            refused = true;
            break;
        }
    }
    assert!(refused, "a full queue refuses the tick");
    fake.release_stops();
    assert!(h.shut_down(Duration::from_secs(5)));
    assert!(!h.try_tick(4, 0.8));
}
