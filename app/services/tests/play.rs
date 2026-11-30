//! C.46 (fake clock; Story 6.1 AC 1, 3, 4, 6): the streamer in the serial
//! worker against an `ocb-sim` controller behind a fake bridge, `WorkerCore`
//! stepped 1 ms at a time. Prefill to the credit, `START lead_us`, greedy
//! streaming that never edits, drops or reorders an event, STOP mid-piece,
//! semantic NAKs, every refusal, port loss, the gamepad during a play, and
//! one terminal answer per play id (E5-A4). No real port, no sleeps.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use ocb_core::device::Rules;
use ocb_core::link::{AbandonReason, Phase};
use ocb_core::protocol::consts::{
    BTN_A, BTN_L, BTN_R, BTN_X, BTN_Y, MSG_QUEUE_EVENT, MSG_START, STATE_FLAG_END,
};
use ocb_core::protocol::{Mode, NEUTRAL, NakReason, State};
use ocb_services::log::{Logger, MemorySink};
use ocb_services::sim::{Device, FakeBackend, FakePort, SimRig};
use ocb_services::stream::{PlayEnd, PlayEndReason, Refusal};
use ocb_services::worker::{Clock as _, FakeClock, WorkerCommand};
use ocb_sim::{ControllerConfig, FakeController};

const S: &str = "53032847189C2E9C";
const CU: &str = "/dev/cu.usbmodem101";
const CAP: u16 = 16;
const LEAD_US: u32 = 50_000;

fn bridge() -> FakePort {
    FakePort::bridge(CU, S, Some("Bonooru Bridge")).controller(ControllerConfig {
        queue_cap: CAP,
        ..ControllerConfig::default()
    })
}

/// `n` events 20 ms apart, alternating a note and NEUTRAL, the last one
/// `NEUTRAL|END`: what `Timeline::wire()` looks like.
fn piece(n: usize) -> Arc<[(u32, State)]> {
    let notes = [BTN_A, BTN_L, BTN_R, BTN_X, BTN_Y];
    let mut v: Vec<(u32, State)> = (0..n - 1)
        .map(|i| {
            let state = if i % 2 == 0 {
                State {
                    buttons: notes[(i / 2) % notes.len()],
                    ..NEUTRAL
                }
            } else {
                NEUTRAL
            };
            (10_000 + 20_000 * u32::try_from(i).unwrap(), state)
        })
        .collect();
    let last = 10_000 + 20_000 * u32::try_from(n - 1).unwrap();
    v.push((
        last,
        State {
            flags: STATE_FLAG_END,
            ..NEUTRAL
        },
    ));
    v.into()
}

struct Rig {
    r: SimRig,
    logger: Option<Logger>,
    sink: MemorySink,
}

impl Rig {
    fn new(ports: Vec<FakePort>) -> Self {
        let sink = MemorySink::new();
        let logger = Logger::spawn(Box::new(sink.clone()), false, None);
        let mut b = FakeBackend::new(FakeClock::at(0));
        for p in ports {
            b = b.with(p);
        }
        let r = SimRig::new(b, Rules::MACOS, logger.handle());
        Self {
            r,
            logger: Some(logger),
            sink,
        }
    }

    /// Steps until a STATUS after INFO with `link_ok` and `console_ready`
    /// (or a timeout).
    fn ready(&mut self) {
        let limit = self.r.clock.now_us() + 2_000_000;
        loop {
            assert!(self.r.clock.now_us() < limit, "no ready STATUS");
            self.r.step();
            if self
                .r
                .snapshot
                .as_ref()
                .filter(|s| s.phase == Phase::Connected)
                .and_then(|s| s.status.zip(s.connected_us))
                // A STATUS after INFO: the session's credit base.
                .is_some_and(|((v, rx), c)| rx > c && v.link_ok && v.console_ready)
            {
                return;
            }
        }
    }

    fn send(&self, cmd: WorkerCommand) {
        self.r.ends.commands.try_send(cmd).unwrap();
    }

    fn play(&self, id: u64, events: &Arc<[(u32, State)]>) {
        self.send(WorkerCommand::Play {
            id,
            events: Arc::clone(events),
            lead_us: LEAD_US,
        });
    }

    /// Steps until the snapshot's `last_end` names `id`.
    fn until_end(&mut self, id: u64, limit_us: u64) -> PlayEnd {
        let limit = self.r.clock.now_us() + limit_us;
        loop {
            // An assertion (not a panic): a red proof counts it.
            assert!(
                self.r.clock.now_us() < limit,
                "play {id} did not end within {limit_us} µs"
            );
            self.r.step();
            if let Some(e) = self
                .r
                .snapshot
                .as_ref()
                .and_then(|s| s.play.last_end)
                .filter(|e| e.id == id)
            {
                return e;
            }
        }
    }

    fn ctrl<T>(&self, f: impl FnOnce(&FakeController) -> T) -> T {
        let st = self.r.backend.state();
        match &st.ports[0].device {
            Device::Controller(c) => f(c),
            Device::Silent => panic!("no controller"),
        }
    }

    fn ctrl_mut(&self, f: impl FnOnce(&mut FakeController)) {
        let mut st = self.r.backend.state();
        match &mut st.ports[0].device {
            Device::Controller(c) => f(c),
            Device::Silent => panic!("no controller"),
        }
    }

    /// The lines of `kind` (their text after the kind), after the log
    /// thread wrote everything.
    fn lines(mut self, kind: &str) -> Vec<String> {
        let sink = self.sink.clone();
        let logger = self.logger.take().unwrap();
        drop(self);
        logger.stop();
        sink.lines()
            .iter()
            .filter(|l| l.split(' ').nth(2) == Some(kind))
            .map(|l| l.splitn(4, ' ').nth(3).unwrap_or("").to_owned())
            .collect()
    }

    /// The `play` lines.
    fn play_lines(self) -> Vec<String> {
        self.lines("play")
    }
}

/// AC 1: a piece several times longer than the queue: prefill of exactly
/// the credit (the idle queue's `free`), START with the lead, every event
/// enqueued and applied in order, the queue never over its capacity, no
/// NAK, the end named by the play's id, STOP after PLAYBACK_DONE.
#[test]
fn c46_streams_a_long_piece_in_order() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(100);
    g.play(7, &events);
    let mut saw_active = false;
    let limit = g.r.clock.now_us() + 10_000_000;
    let end = loop {
        assert!(g.r.clock.now_us() < limit, "no end");
        g.r.step();
        let snap = g.r.snapshot.clone().unwrap();
        if let Some(a) = snap.play.active {
            assert_eq!(a.id, 7);
            assert_eq!(a.total, 100);
            saw_active = true;
        }
        if let Some(e) = snap.play.last_end {
            break e;
        }
    };
    assert!(saw_active, "the snapshot never showed the play as active");
    assert_eq!(
        end,
        PlayEnd {
            id: 7,
            reason: PlayEndReason::Done
        }
    );
    g.r.run_until(g.r.clock.now_us() + 200_000);
    let wire = events.to_vec();
    g.ctrl(|c| {
        let log = c.log();
        assert_eq!(log.start_fill, vec![usize::from(CAP)], "prefill = credit");
        assert_eq!(log.starts, vec![LEAD_US]);
        assert_eq!(log.enqueued, wire, "enqueued exactly the timeline");
        assert_eq!(log.applied, wire, "applied exactly the timeline");
        assert!(log.max_fill <= usize::from(CAP), "queue overflow");
        assert!(log.naks.is_empty(), "NAKs: {:?}", log.naks);
        assert_eq!(log.stops, 1, "STOP after PLAYBACK_DONE");
        assert_eq!(c.mode(), Mode::Idle);
    });
    let lines = g.play_lines();
    assert!(
        lines.contains(&format!(
            "start id=7 port={CU} events=100 prefill=16 credit=16 lead_us={LEAD_US}"
        )),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"end id=7 reason=done detail=- queued=100 total=100".to_owned()),
        "{lines:?}"
    );
}

/// AC 1: a piece shorter than the credit is prefilled whole before START.
#[test]
fn c46_short_piece_prefilled_whole() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(5);
    g.play(1, &events);
    let end = g.until_end(1, 5_000_000);
    assert_eq!(end.reason, PlayEndReason::Done);
    g.ctrl(|c| {
        assert_eq!(c.log().start_fill, vec![5]);
        assert_eq!(c.log().applied, events.to_vec());
    });
}

/// AC 3: STOP mid-piece ends the play as `stopped`, the controller stops,
/// publishes NEUTRAL and goes idle, and no QUEUE_EVENT follows the STOP.
#[test]
fn c46_stop_mid_piece() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(100);
    g.play(3, &events);
    g.r.run_until(g.r.clock.now_us() + 600_000);
    assert!(g.r.snapshot.as_ref().unwrap().play.active.is_some());
    g.send(WorkerCommand::Stop);
    let end = g.until_end(3, 1_000_000);
    assert_eq!(end.reason, PlayEndReason::Stopped);
    g.r.run_until(g.r.clock.now_us() + 100_000);
    let enqueued = g.ctrl(|c| c.log().enqueued.len());
    assert!(enqueued < 100);
    g.r.run_until(g.r.clock.now_us() + 1_000_000);
    g.ctrl(|c| {
        assert_eq!(c.log().stops, 1);
        assert_eq!(c.log().enqueued.len(), enqueued, "a QUEUE_EVENT after STOP");
        assert_eq!(c.published(), NEUTRAL);
        assert_eq!(c.mode(), Mode::Idle);
        assert_eq!(c.queue_len(), 0);
    });
    assert!(g.r.snapshot.as_ref().unwrap().play.active.is_none());
    let lines = g.play_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("end id=3 reason=stopped detail=- queued=")),
        "{lines:?}"
    );
}

/// AC 4: a semantic NAK on QUEUE_EVENT abandons the piece and sends STOP.
#[test]
fn c46_semantic_nak_on_queue_event() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.ctrl_mut(|c| c.inject_nak(MSG_QUEUE_EVENT, NakReason::Order));
    let events = piece(100);
    g.play(4, &events);
    let end = g.until_end(4, 2_000_000);
    assert_eq!(
        end.reason,
        PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::Order))
    );
    g.r.run_until(g.r.clock.now_us() + 300_000);
    g.ctrl(|c| {
        assert!(c.log().stops >= 1, "no STOP");
        assert_eq!(c.mode(), Mode::Idle);
    });
    let lines = g.play_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("end id=4 reason=abandoned detail=Nak(Order) queued=")),
        "{lines:?}"
    );
}

/// AC 4: a semantic NAK on START abandons the piece and sends STOP.
#[test]
fn c46_semantic_nak_on_start() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.ctrl_mut(|c| c.inject_nak(MSG_START, NakReason::NotReady));
    let events = piece(10);
    g.play(5, &events);
    let end = g.until_end(5, 2_000_000);
    assert_eq!(
        end.reason,
        PlayEndReason::Abandoned(AbandonReason::Nak(NakReason::NotReady))
    );
    g.r.run_until(g.r.clock.now_us() + 300_000);
    g.ctrl(|c| {
        assert!(c.log().starts.is_empty());
        assert!(c.log().stops >= 1, "no STOP");
        assert!(c.log().applied.is_empty());
    });
}

fn refused(g: &mut Rig, id: u64, events: &Arc<[(u32, State)]>) -> PlayEndReason {
    g.play(id, events);
    g.until_end(id, 100_000).reason
}

/// The refusals: each one ends the play at once with its id and reason and
/// writes one `play refused` line; nothing reaches the controller.
#[test]
fn c46_refusals() {
    // No port at all.
    let mut g = Rig::new(vec![]);
    assert_eq!(
        refused(&mut g, 1, &piece(4)),
        PlayEndReason::Refused(Refusal::NoPort)
    );
    let lines = g.play_lines();
    assert_eq!(lines, vec!["refused id=1 reason=no_port port=-".to_owned()]);

    // Opening: before INFO.
    let mut g = Rig::new(vec![bridge()]);
    g.r.step();
    assert_eq!(
        refused(&mut g, 2, &piece(4)),
        PlayEndReason::Refused(Refusal::Opening)
    );

    // Empty timeline, not ready, no link.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    assert_eq!(
        refused(&mut g, 3, &Arc::from(Vec::new())),
        PlayEndReason::Refused(Refusal::Empty)
    );
    g.ctrl_mut(|c| c.set_console_ready(false));
    g.r.run_until(g.r.clock.now_us() + 300_000);
    assert_eq!(
        refused(&mut g, 4, &piece(4)),
        PlayEndReason::Refused(Refusal::NotReady)
    );
    g.ctrl_mut(|c| c.set_link_ok(false));
    g.r.run_until(g.r.clock.now_us() + 300_000);
    assert_eq!(
        refused(&mut g, 5, &piece(4)),
        PlayEndReason::Refused(Refusal::NoLink)
    );
    g.ctrl(|c| {
        assert!(c.log().enqueued.is_empty());
        assert!(c.log().starts.is_empty());
    });
    let lines = g.play_lines();
    for (id, r) in [(3, "empty"), (4, "not_ready"), (5, "no_link")] {
        assert!(
            lines.contains(&format!("refused id={id} reason={r} port={CU}")),
            "{lines:?}"
        );
    }

    // No credit: connected, but no STATUS since INFO (the session has no
    // credit base yet).
    let mut g = Rig::new(vec![bridge()]);
    while g
        .r
        .snapshot
        .as_ref()
        .is_none_or(|s| s.phase != Phase::Connected)
    {
        g.r.step();
    }
    let snap = g.r.snapshot.clone().unwrap();
    assert!(
        snap.status
            .zip(snap.connected_us)
            .is_none_or(|((_, rx), c)| rx <= c),
        "a STATUS after INFO already arrived"
    );
    assert_eq!(
        refused(&mut g, 7, &piece(4)),
        PlayEndReason::Refused(Refusal::NoCredit)
    );

    // Stopping: a Stop and a Play in the same pass.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.send(WorkerCommand::Stop);
    assert_eq!(
        refused(&mut g, 6, &piece(4)),
        PlayEndReason::Refused(Refusal::Stopping)
    );
}

/// A second Play while one runs is refused `busy` with its own id; the
/// first one is not touched and ends `done` under its id (E5-A4).
#[test]
fn c46_second_play_refused_busy() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(40);
    g.play(10, &events);
    g.r.run_until(g.r.clock.now_us() + 100_000);
    g.play(11, &piece(4));
    let second = g.until_end(11, 100_000);
    assert_eq!(second.reason, PlayEndReason::Refused(Refusal::Busy));
    assert_eq!(g.r.snapshot.as_ref().unwrap().play.active.unwrap().id, 10);
    let first = g.until_end(10, 5_000_000);
    assert_eq!(first.reason, PlayEndReason::Done);
    g.ctrl(|c| assert_eq!(c.log().applied, events.to_vec()));
}

/// The port leaves the listing mid-piece: the play ends `port_lost`.
#[test]
fn c46_port_lost_mid_piece() {
    let mut g = Rig::new(vec![bridge().present(vec![(0, Some(1_500_000))])]);
    g.ready();
    let events = piece(200);
    g.play(8, &events);
    let end = g.until_end(8, 3_000_000);
    assert_eq!(end.reason, PlayEndReason::PortLost);
    assert!(g.r.snapshot.as_ref().unwrap().play.active.is_none());
}

/// AC 6, D11: gamepad states during a play are refused `busy` and dropped,
/// never turned into a STOP; the piece plays to the end.
#[test]
fn c46_set_state_during_play_is_no_stop() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(30);
    g.play(9, &events);
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.send(WorkerCommand::SetState(State {
        buttons: BTN_A,
        ..NEUTRAL
    }));
    g.send(WorkerCommand::SetState(NEUTRAL));
    g.r.run_until(g.r.clock.now_us() + 100_000);
    g.ctrl(|c| assert_eq!(c.log().stops, 0, "a gamepad state stopped the piece"));
    let end = g.until_end(9, 5_000_000);
    assert_eq!(end.reason, PlayEndReason::Done);
    g.ctrl(|c| {
        assert_eq!(c.log().applied, events.to_vec());
        assert!(c.log().direct.is_empty());
    });
    let pad = g.lines("pad");
    assert_eq!(
        pad.iter()
            .filter(|l| l.as_str() == format!("dropped reason=busy port={CU}"))
            .count(),
        2,
        "{pad:?}"
    );
}
