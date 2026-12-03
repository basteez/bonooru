//! C.51 (Story 6.5, E5-A4): `Session::start_covered`, the fact the worker
//! needs before a STATUS in mode PLAYING may move a play's playhead: false
//! with no piece, after START is queued and before a STATUS covers the START
//! frame; true once one does; false again after STOP and for a new piece.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use ocb_core::link::LinkEvent;
use ocb_core::protocol::Mode;
use ocb_sim::ControllerConfig;

fn queue_piece(s: &mut ocb_sim::Sim, n: u32) {
    for i in 0..n {
        s.session
            .queue_event(10_000 + i * 10_000, common::note(i as usize))
            .unwrap();
    }
    s.session
        .queue_event(10_000 + n * 10_000, common::end())
        .unwrap();
}

#[test]
fn c51_start_covered_follows_the_piece() {
    let mut s = common::connected(ControllerConfig::default());
    assert!(!s.session.start_covered(), "no piece");
    queue_piece(&mut s, 40);
    s.run_for(100_000);
    assert!(!s.session.start_covered(), "queued, no START");
    s.session.start(200_000).unwrap();
    assert!(!s.session.start_covered(), "START queued, not sent");
    // Until a STATUS covers START: never covered while the controller has
    // not handled it (its STATUS still says IDLE).
    let covered = s.run_until(1_000_000, |s| s.session.start_covered());
    assert!(covered, "a STATUS covered START");
    let st = s.session.status().unwrap();
    assert_eq!(st.mode, Mode::Playing, "the covering STATUS is PLAYING");
    s.session.stop().unwrap();
    assert!(!s.session.start_covered(), "STOP ends the piece");
    assert!(common::wait_event(&mut s, 1_000_000, |e| matches!(
        e,
        LinkEvent::Stopped
    )));
    // A new piece: not covered until its own START is.
    queue_piece(&mut s, 10);
    s.session.start(200_000).unwrap();
    assert!(!s.session.start_covered(), "a new piece starts uncovered");
    assert!(s.run_until(1_000_000, |s| s.session.start_covered()));
}

/// Every STATUS the session saw before the covering one had a `last_seq`
/// behind START, and none of them said PLAYING (the STATUS that covers
/// START is the first of the piece).
#[test]
fn c51_not_covered_before_the_start_frame_is_handled() {
    let mut s = common::connected(ControllerConfig::default());
    let mut saw_uncovered_status = false;
    queue_piece(&mut s, 5);
    s.session.start(300_000).unwrap();
    let limit = s.now + 1_000_000;
    while s.now < limit && !s.session.start_covered() {
        s.step();
        if !s.session.start_covered()
            && let Some(st) = s.session.status()
        {
            assert_ne!(st.mode, Mode::Playing, "PLAYING before covered");
            saw_uncovered_status = true;
        }
    }
    assert!(s.session.start_covered());
    assert!(saw_uncovered_status, "some STATUS came before coverage");
}

/// With 20 ms of latency each way a STATUS the controller built before it
/// handled START arrives after START was sent: it must not count as
/// covering START (its `last_seq` is behind the START frame).
#[test]
fn c51_a_late_status_does_not_cover_start() {
    use ocb_core::link::SessionConfig;
    use ocb_sim::{Channel, Sim};
    let mut s = Sim::with_channels(
        SessionConfig::default(),
        ControllerConfig::default(),
        Channel::clean(20_000),
        Channel::clean(20_000),
    );
    assert!(s.connect(), "no connection");
    queue_piece(&mut s, 30);
    s.run_for(200_000);
    s.session.start(300_000).unwrap();
    let limit = s.now + 2_000_000;
    while s.now < limit && !s.session.start_covered() {
        s.step();
    }
    assert!(s.session.start_covered(), "covered in the end");
    let st = s.session.status().unwrap();
    assert_eq!(
        st.mode,
        Mode::Playing,
        "the STATUS that covers START says PLAYING"
    );
}

/// A hand-made STATUS whose `last_seq` is one behind the START frame (the
/// controller built it before it handled START) does not cover START; one
/// whose `last_seq` is the START frame does. 20 ms of latency keep the
/// controller's own answer away while the two are injected.
#[test]
fn c51_status_one_behind_start_is_not_covering() {
    use ocb_core::link::SessionConfig;
    use ocb_core::protocol::consts::{MSG_START, MSG_STATUS, STATUS_CONSOLE_READY, STATUS_LINK_OK};
    use ocb_core::protocol::{EventCode, Status, encode_frame};
    use ocb_sim::{Channel, Sim};
    let mut s = Sim::with_channels(
        SessionConfig::default(),
        ControllerConfig::default(),
        Channel::clean(20_000),
        Channel::clean(20_000),
    );
    assert!(s.connect(), "no connection");
    queue_piece(&mut s, 5);
    s.run_for(300_000);
    s.session.start(300_000).unwrap();
    let limit = s.now + 100_000;
    let start_seq = loop {
        assert!(s.now < limit, "START never sent");
        s.step();
        if let Some(&(_, _, seq)) = s.tx_frames().iter().find(|f| f.1 == MSG_START) {
            break seq;
        }
    };
    let status = |last_seq: u8, mode: Mode| {
        let body = Status {
            free: 400,
            now_us: 0,
            last_seq,
            mode,
            abort_count: 0,
            last_event: EventCode::None,
            flags: STATUS_LINK_OK | STATUS_CONSOLE_READY,
            extra: Vec::new(),
        }
        .encode()
        .unwrap();
        encode_frame(MSG_STATUS, 0, &body).unwrap()
    };
    let now = s.now;
    s.session
        .handle_rx(&status(start_seq.wrapping_sub(1), Mode::Idle), now);
    assert!(!s.session.start_covered(), "one behind START");
    s.session.handle_rx(&status(start_seq, Mode::Playing), now);
    assert!(s.session.start_covered(), "the START frame covered");
}
