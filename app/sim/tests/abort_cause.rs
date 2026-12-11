//! C.52 (Story 6.6 AC 1): a controller abort names the EVENT the session
//! acted on, so the app can say why playback stopped. The session's
//! behaviour (abandon + STOP, AD-6) is unchanged.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use ocb_core::link::{AbandonReason, LinkEvent};
use ocb_core::protocol::EventCode;
use ocb_core::protocol::consts::MSG_STOP;
use ocb_sim::{ControllerConfig, Sim};

/// A started piece long enough to be interrupted (40 notes, 50 ms apart).
fn playing() -> Sim {
    let mut s = common::connected(ControllerConfig::default());
    for i in 0..40u32 {
        s.session
            .queue_event(10_000 + i * 50_000, common::note(i as usize))
            .unwrap();
    }
    s.session
        .queue_event(10_000 + 40 * 50_000, common::end())
        .unwrap();
    s.run_for(50_000);
    s.session.start(10_000).unwrap();
    s.run_for(200_000);
    s
}

fn abandoned(s: &Sim) -> Vec<AbandonReason> {
    s.events()
        .into_iter()
        .filter_map(|e| match e {
            LinkEvent::PieceAbandoned { reason } => Some(reason),
            _ => None,
        })
        .collect()
}

/// The abort with `event` ends the piece with `expected`, then STOP.
fn check(event: Option<EventCode>, expected: AbandonReason) {
    let mut s = playing();
    let t = s.now;
    s.ctrl.force_abort(event);
    assert!(common::wait_event(&mut s, 500_000, |e| *e
        == LinkEvent::PieceAbandoned { reason: expected }));
    assert_eq!(abandoned(&s), vec![expected], "one abandon, this reason");
    assert!(common::wait_event(&mut s, 500_000, |e| *e == LinkEvent::Stopped));
    assert!(
        s.tx_frames().iter().any(|f| f.0 >= t && f.1 == MSG_STOP),
        "STOP sent after the abort"
    );
    assert!(!s.ctrl.aborted(), "STOP cleared the latch");
    common::assert_clean(&s);
}

#[test]
fn c52_underrun_names_its_event() {
    check(
        Some(EventCode::Underrun),
        AbandonReason::ControllerAborted {
            event: Some(EventCode::Underrun),
        },
    );
}

#[test]
fn c52_late_names_its_event() {
    check(
        Some(EventCode::Late),
        AbandonReason::ControllerAborted {
            event: Some(EventCode::Late),
        },
    );
}

#[test]
fn c52_usb_suspended_names_its_event() {
    check(
        Some(EventCode::UsbSuspended),
        AbandonReason::ControllerAborted {
            event: Some(EventCode::UsbSuspended),
        },
    );
}

#[test]
fn c52_an_abort_without_event_names_none() {
    check(None, AbandonReason::ControllerAborted { event: None });
}

#[test]
fn c52_link_lost_stays_link_lost() {
    check(Some(EventCode::LinkLost), AbandonReason::LinkLost);
}

#[test]
fn c52_an_injected_underrun_event_names_its_event() {
    // The EVENT alone (no latch on the controller): the session acts on it.
    let mut s = playing();
    let t = s.now;
    s.ctrl.inject_event(EventCode::Underrun.to_u8());
    assert!(common::wait_event(&mut s, 500_000, |e| *e
        == LinkEvent::PieceAbandoned {
            reason: AbandonReason::ControllerAborted {
                event: Some(EventCode::Underrun)
            }
        }));
    assert!(common::wait_event(&mut s, 500_000, |e| *e == LinkEvent::Stopped));
    assert!(s.tx_frames().iter().any(|f| f.0 >= t && f.1 == MSG_STOP));
}
