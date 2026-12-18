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
    BTN_A, BTN_L, BTN_R, BTN_X, BTN_Y, MSG_QUEUE_EVENT, MSG_START, MSG_STOP, PROTO_VERSION,
    STATE_FLAG_END,
};
use ocb_core::protocol::{Mode, NEUTRAL, NakReason, RxSide, State, decode_frame};
use ocb_services::log::{Logger, MemorySink};
use ocb_services::sim::{Device, FakeBackend, FakePort, SimRig};
use ocb_services::stream::{PlayEnd, PlayEndReason, Refusal, Watchdog};
use ocb_services::worker::{Clock as _, FakeClock, WorkerCommand};
use ocb_services::worker::{PLAY_WAIT_US, PLAY_WATCHDOG_US};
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

    /// The `play` and `stop` lines in log order, each as `<kind> <text>`.
    fn play_and_stop_lines(mut self) -> Vec<String> {
        let sink = self.sink.clone();
        let logger = self.logger.take().unwrap();
        drop(self);
        logger.stop();
        sink.lines()
            .iter()
            .filter(|l| matches!(l.split(' ').nth(2), Some("play" | "stop")))
            .map(|l| l.splitn(3, ' ').nth(2).unwrap_or("").to_owned())
            .collect()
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
    assert_eq!((end.id, end.reason), (7, PlayEndReason::Done));
    assert!(
        end.elapsed_us.is_some(),
        "a Done end carries its elapsed time"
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
    let lines = g.play_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("end id=5 reason=abandoned detail=Nak(NotReady) queued=")),
        "{lines:?}"
    );
}

fn refused(g: &mut Rig, id: u64, events: &Arc<[(u32, State)]>) -> PlayEndReason {
    g.play(id, events);
    g.until_end(id, 100_000).reason
}

/// The refusals: each one ends the play at once with its id and reason and
/// writes one `play refused` line; nothing reaches the controller
/// (`stopping` and `no_credit` wait first: see the next test; `bad_event`,
/// `start_refused` and a mid-feed local error need an invalid timeline the
/// pipeline never produces: declared untested, E5-A3).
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

    // Incompatible: a controller of another protocol version.
    let mut g = Rig::new(vec![
        FakePort::bridge(CU, S, Some("Bonooru Bridge")).controller(ControllerConfig {
            proto_ver: PROTO_VERSION.wrapping_add(1),
            ..ControllerConfig::default()
        }),
    ]);
    let limit = g.r.clock.now_us() + 2_000_000;
    while g
        .r
        .snapshot
        .as_ref()
        .is_none_or(|s| s.phase != Phase::Incompatible)
    {
        assert!(g.r.clock.now_us() < limit, "never incompatible");
        g.r.step();
    }
    assert_eq!(
        refused(&mut g, 8, &piece(4)),
        PlayEndReason::Refused(Refusal::Incompatible)
    );
}

/// Review 2026-11-30: a Play right after INFO (no STATUS yet, so no credit
/// base) or while a STOP waits for its ACK waits (one `play waiting` line)
/// and then plays; it is refused only when the wait runs out
/// (`PLAY_WAIT_US`); a STOP while it waits ends it `stopped`.
#[test]
fn c46_play_waits_for_credit_and_stop_ack() {
    // No credit yet: connected, no STATUS since INFO.
    let mut g = Rig::new(vec![bridge()]);
    let limit = g.r.clock.now_us() + 2_000_000;
    while g
        .r
        .snapshot
        .as_ref()
        .is_none_or(|s| s.phase != Phase::Connected)
    {
        assert!(g.r.clock.now_us() < limit, "never connected");
        g.r.step();
    }
    let snap = g.r.snapshot.clone().unwrap();
    assert!(
        snap.status
            .zip(snap.connected_us)
            .is_none_or(|((_, rx), c)| rx <= c),
        "a STATUS after INFO already arrived"
    );
    let events = piece(6);
    g.play(7, &events);
    assert_eq!(g.until_end(7, 3_000_000).reason, PlayEndReason::Done);
    g.ctrl(|c| assert_eq!(c.log().applied, events.to_vec()));
    let lines = g.play_lines();
    assert!(
        lines.contains(&format!("waiting id=7 reason=no_credit port={CU}")),
        "{lines:?}"
    );

    // A Stop and a Play in the same pass: the Play waits for the ACK.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.send(WorkerCommand::Stop);
    g.play(6, &events);
    assert_eq!(g.until_end(6, 3_000_000).reason, PlayEndReason::Done);
    let lines = g.play_lines();
    assert!(
        lines.contains(&format!("waiting id=6 reason=stopping port={CU}")),
        "{lines:?}"
    );

    // No ACK ever (the controller cut off): refused when the wait ends.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let now = g.r.clock.now_us();
    g.r.backend.state().ports[0].mutes.push((now, None));
    g.send(WorkerCommand::Stop);
    g.play(9, &events);
    let t0 = g.r.clock.now_us();
    assert_eq!(
        g.until_end(9, 2_000_000).reason,
        PlayEndReason::Refused(Refusal::Stopping)
    );
    assert!(g.r.clock.now_us() - t0 >= PLAY_WAIT_US);

    // No credit for the whole wait (the controller cut off right after
    // INFO): refused `no_credit`; a second Play while one waits: `busy`.
    let mut g = Rig::new(vec![bridge()]);
    let limit = g.r.clock.now_us() + 2_000_000;
    while g
        .r
        .snapshot
        .as_ref()
        .is_none_or(|s| s.phase != Phase::Connected)
    {
        assert!(g.r.clock.now_us() < limit, "never connected");
        g.r.step();
    }
    let now = g.r.clock.now_us();
    g.r.backend.state().ports[0].mutes.push((now, None));
    g.play(15, &events);
    g.r.step();
    g.play(16, &events);
    assert_eq!(
        g.until_end(16, 100_000).reason,
        PlayEndReason::Refused(Refusal::Busy)
    );
    assert_eq!(
        g.until_end(15, 2_000_000).reason,
        PlayEndReason::Refused(Refusal::NoCredit)
    );

    // A STOP while it waits ends it `stopped`.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let now = g.r.clock.now_us();
    g.r.backend.state().ports[0].mutes.push((now, None));
    g.send(WorkerCommand::Stop);
    g.play(10, &events);
    g.r.run_until(g.r.clock.now_us() + 50_000);
    g.send(WorkerCommand::Stop);
    assert_eq!(g.until_end(10, 100_000).reason, PlayEndReason::Stopped);
}

/// The STOP frames written to the bridge, with their times.
fn stop_writes(g: &Rig) -> Vec<u64> {
    let st = g.r.backend.state();
    let mut out = Vec::new();
    for (t, _, bytes) in &st.writes {
        for enc in bytes.split(|&b| b == 0).filter(|f| !f.is_empty()) {
            if decode_frame(RxSide::Controller, enc).is_ok_and(|f| f.ty == MSG_STOP) {
                out.push(*t);
            }
        }
    }
    out
}

/// A shutdown mid-piece ends the play `closed` in the last snapshot and
/// writes a STOP before the port closes (review 2026-11-30: a PLAYING
/// controller does not abort on the DTR edge); a Play in the shutdown's
/// batch ends `closed` under its id.
#[test]
fn c46_shutdown_mid_piece_is_closed() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(12, &piece(100));
    g.r.run_until(g.r.clock.now_us() + 200_000);
    assert!(stop_writes(&g).is_empty());
    let t = g.r.clock.now_us();
    g.send(WorkerCommand::Shutdown);
    let end = g.until_end(12, 100_000);
    assert_eq!(end.reason, PlayEndReason::Closed);
    assert!(
        stop_writes(&g).iter().any(|&w| w >= t),
        "no STOP before the close"
    );
    let stops = g.lines("stop");
    assert!(stops.contains(&format!("sent port={CU}")), "{stops:?}");

    // A Play in the shutdown's batch, also while another play runs: its
    // end is the one the last snapshot keeps.
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(13, &piece(100));
    g.r.run_until(g.r.clock.now_us() + 100_000);
    g.play(14, &piece(10));
    g.send(WorkerCommand::Shutdown);
    assert_eq!(g.until_end(14, 100_000).reason, PlayEndReason::Closed);
}

/// Review 2026-11-30 (D11 widened): a gamepad NEUTRAL refused `not_ready`
/// during a play (console_ready dropped) is dropped, never a STOP that
/// would leave the play without an end; the piece plays to the end.
#[test]
fn c46_pad_refusal_during_play_is_never_a_stop() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(40);
    g.play(13, &events);
    g.r.run_until(g.r.clock.now_us() + 100_000);
    g.ctrl_mut(|c| c.set_console_ready(false));
    g.r.run_until(g.r.clock.now_us() + 120_000);
    assert!(
        g.r.snapshot
            .as_ref()
            .and_then(|s| s.status)
            .is_some_and(|(v, _)| !v.console_ready),
        "the STATUS flag did not drop"
    );
    g.send(WorkerCommand::SetState(NEUTRAL));
    g.r.run_until(g.r.clock.now_us() + 100_000);
    g.ctrl(|c| assert_eq!(c.log().stops, 0, "a gamepad refusal stopped the piece"));
    g.ctrl_mut(|c| c.set_console_ready(true));
    assert_eq!(g.until_end(13, 5_000_000).reason, PlayEndReason::Done);
    let pad = g.lines("pad");
    assert!(
        pad.contains(&format!("dropped reason=not_ready port={CU}")),
        "{pad:?}"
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

/// C.51 (Story 6.5, E5-A4): the play's clock is `None` until a STATUS in
/// mode PLAYING covers its START, then the last such STATUS (`now_us` and
/// its arrival time), never a STATUS of an earlier play; one `play clock`
/// line per play.
#[test]
fn c51_play_clock_names_its_play() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(100);
    g.play(1, &events);
    let mut first = None;
    let limit = g.r.clock.now_us() + 2_000_000;
    let later = loop {
        assert!(g.r.clock.now_us() < limit, "no PLAYING clock");
        g.r.step();
        let snap = g.r.snapshot.clone().unwrap();
        let Some(a) = snap.play.active else { continue };
        assert_eq!(a.id, 1);
        match (a.clock, first) {
            (None, Some(_)) => panic!("the clock went away"),
            (None, None) => {
                // No clock yet: the controller has not reported PLAYING for
                // this START.
            }
            (Some(c), None) => {
                // The clock is the snapshot's STATUS.
                let (v, rx) = snap.status.unwrap();
                assert_eq!(v.mode, Mode::Playing);
                assert_eq!((c.now_us, c.rx_us), (v.now_us, rx));
                first = Some(c);
            }
            (Some(c), Some(f)) => {
                if c.rx_us > f.rx_us && c.now_us > 0 {
                    assert!(c.now_us >= f.now_us, "the clock goes forward");
                    break c;
                }
            }
        }
    };
    assert!(later.now_us > 0 && first.is_some());
    g.send(WorkerCommand::Stop);
    let _ = g.until_end(1, 1_000_000);
    g.r.run_until(g.r.clock.now_us() + 300_000);
    // A second play: no clock until its own START is covered, even though
    // the last STATUS of the first play said PLAYING.
    g.play(2, &events);
    let limit = g.r.clock.now_us() + 2_000_000;
    let mut saw_none = false;
    loop {
        assert!(g.r.clock.now_us() < limit, "no clock for play 2");
        g.r.step();
        let snap = g.r.snapshot.clone().unwrap();
        let Some(a) = snap.play.active else { continue };
        assert_eq!(a.id, 2);
        match a.clock {
            None => saw_none = true,
            Some(c) => {
                let (v, rx) = snap.status.unwrap();
                assert_eq!(v.mode, Mode::Playing);
                assert!(rx >= c.rx_us);
                break;
            }
        }
    }
    assert!(saw_none, "play 2 started with play 1's clock");
    let lines = g.play_lines();
    let clocks: Vec<&String> = lines.iter().filter(|l| l.starts_with("clock ")).collect();
    assert_eq!(clocks.len(), 2, "{lines:?}");
    assert!(clocks[0].starts_with("clock id=1 now_us="), "{clocks:?}");
    assert!(clocks[1].starts_with("clock id=2 now_us="), "{clocks:?}");
    assert!(clocks[1].ends_with(&format!(" port={CU}")), "{clocks:?}");
}

/// C.51 (E5-A4): `Streamer::observe_status` keeps a STATUS only when it
/// covers START and says PLAYING; the first kept one is reported once.
#[test]
fn c51_observe_status_guards() {
    use ocb_core::link::{SessionConfig, StatusView};
    use ocb_core::protocol::EventCode;
    use ocb_services::stream::{PlayClock, Streamer};
    let mut sim = ocb_sim::Sim::new(SessionConfig::default(), ControllerConfig::default());
    assert!(sim.connect());
    let mut st = Streamer::start(4, piece(5), LEAD_US, &mut sim.session).unwrap();
    let v = |mode: Mode, now_us: u32| StatusView {
        free: 100,
        now_us,
        last_seq: 0,
        mode,
        abort_count: 0,
        last_event: EventCode::None,
        link_ok: true,
        console_ready: true,
    };
    assert!(
        !st.observe_status(&v(Mode::Playing, 5_000), 10, false),
        "not covered"
    );
    assert_eq!(st.view().clock, None);
    assert!(
        !st.observe_status(&v(Mode::Idle, 0), 20, true),
        "not PLAYING"
    );
    assert_eq!(st.view().clock, None);
    assert!(
        st.observe_status(&v(Mode::Playing, 0), 30, true),
        "the first"
    );
    assert_eq!(
        st.view().clock,
        Some(PlayClock {
            now_us: 0,
            rx_us: 30
        })
    );
    assert!(
        !st.observe_status(&v(Mode::Playing, 50_000), 80, true),
        "not the first"
    );
    assert_eq!(
        st.view().clock,
        Some(PlayClock {
            now_us: 50_000,
            rx_us: 80
        })
    );
    assert!(!st.observe_status(&v(Mode::Idle, 0), 90, true));
    assert_eq!(
        st.view().clock.unwrap().rx_us,
        80,
        "an IDLE STATUS kept nothing"
    );
}

// ------------------------------------------------------------ C.52 watchdog

impl Rig {
    /// The controller behind the port is cut off from now on.
    fn mute(&self) {
        let now = self.r.clock.now_us();
        self.r.backend.state().ports[0].mutes.push((now, None));
    }

    /// The last STATUS's arrival time (worker clock) in the snapshot.
    fn status_rx(&self) -> u64 {
        self.r.snapshot.as_ref().unwrap().status.unwrap().1
    }

    /// The end of play `id` in the snapshot, if any.
    fn ended(&self, id: u64) -> Option<PlayEndReason> {
        self.r
            .snapshot
            .as_ref()
            .and_then(|s| s.play.last_end)
            .filter(|e| e.id == id)
            .map(|e| e.reason)
    }

    /// Steps until a STATUS says `pred`; returns its arrival time.
    fn until_status(&mut self, pred: impl Fn(&ocb_core::link::StatusView) -> bool) -> u64 {
        let limit = self.r.clock.now_us() + 500_000;
        loop {
            assert!(self.r.clock.now_us() < limit, "no such STATUS");
            self.r.step();
            if let Some((v, rx)) = self.r.snapshot.as_ref().and_then(|s| s.status)
                && pred(&v)
            {
                return rx;
            }
        }
    }

    /// AC 2, E4-A4: steps on the fake clock to 1 µs before `since +
    /// PLAY_WATCHDOG_US` (play `id` still running), then to the limit
    /// itself (play `id` ended): returns that end.
    fn at_the_limit(&mut self, id: u64, since: u64) -> PlayEndReason {
        let limit = since + PLAY_WATCHDOG_US;
        self.r.run_until(limit - 1_000);
        self.r.tick_us = 999;
        self.r.step();
        self.r.tick_us = 1;
        self.r.step(); // at limit - 1 µs
        assert_eq!(self.r.clock.now_us(), limit);
        assert_eq!(self.ended(id), None, "ended before the limit");
        self.r.tick_us = 1_000;
        self.r.step(); // at the limit
        let end = self.ended(id);
        assert!(end.is_some(), "not ended at the limit");
        end.unwrap()
    }
}

/// C.52 (Story 6.6 AC 2, 5, 10): a controller muted mid-play (unplugged
/// from the Switch, hung, the Switch asleep): exactly `PLAY_WATCHDOG_US`
/// after the last STATUS the play ends `watchdog no_status` under its id,
/// a STOP frame is written, and one `play watchdog` line says why.
#[test]
fn c52_watchdog_no_status_mid_play() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(21, &piece(200));
    g.r.run_until(g.r.clock.now_us() + 300_000);
    assert!(g.r.snapshot.as_ref().unwrap().play.active.is_some());
    g.mute();
    let muted = g.r.clock.now_us();
    g.r.run_until(muted + 100_000);
    let last = g.status_rx();
    assert!(last <= muted, "a STATUS after the mute");
    let end = g.at_the_limit(21, last);
    assert_eq!(end, PlayEndReason::Watchdog(Watchdog::NoStatus));
    let t = g.r.clock.now_us();
    g.r.run_until(t + 10_000);
    assert!(
        stop_writes(&g).iter().any(|&w| w >= t - 1_000),
        "no STOP after the watchdog"
    );
    let lines = g.play_and_stop_lines();
    let dog: Vec<usize> = (0..lines.len())
        .filter(|&k| lines[k].starts_with("play watchdog"))
        .collect();
    assert_eq!(dog.len(), 1, "{lines:?}");
    assert_eq!(
        lines[dog[0]],
        format!("play watchdog id=21 cause=no_status after_us={PLAY_WATCHDOG_US} port={CU}"),
        "{lines:?}"
    );
    // H.49 F2: the watchdog's STOP is logged like a STOP command's, right
    // before its `play watchdog` line.
    assert!(dog[0] > 0, "{lines:?}");
    assert_eq!(
        lines[dog[0] - 1],
        format!("stop sent port={CU}"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("play end id=21 reason=watchdog detail=no_status ")),
        "{lines:?}"
    );
}

/// C.52: muted from the START on (no STATUS after it): the limit counts
/// from the play's start, not from the older STATUS.
#[test]
fn c52_watchdog_counts_from_the_start() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.r.run_until(g.r.clock.now_us() + 40_000);
    let before = g.status_rx();
    g.mute();
    let started = g.r.clock.now_us();
    assert!(before < started);
    g.play(22, &piece(200));
    let end = g.at_the_limit(22, started);
    assert_eq!(end, PlayEndReason::Watchdog(Watchdog::NoStatus));
}

/// C.52: `console_ready` 0 in every STATUS for the limit → `not_ready`;
/// 450 ms then back to 1 → no end (the piece plays to the end).
#[test]
fn c52_watchdog_not_ready() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(23, &piece(200));
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.ctrl_mut(|c| c.set_console_ready(false));
    let since = g.until_status(|v| !v.console_ready);
    let end = g.at_the_limit(23, since);
    assert_eq!(end, PlayEndReason::Watchdog(Watchdog::NotReady));
    // The watchdog's STOP reached the controller (AC 5; review 1 L8).
    g.r.run_until(g.r.clock.now_us() + 10_000);
    g.ctrl(|c| assert_eq!(c.log().stops, 1, "the watchdog's STOP"));
    let lines = g.play_lines();
    assert!(
        lines.contains(&format!(
            "watchdog id=23 cause=not_ready after_us={PLAY_WATCHDOG_US} port={CU}"
        )),
        "{lines:?}"
    );

    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(100);
    g.play(24, &events);
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.ctrl_mut(|c| c.set_console_ready(false));
    let since = g.until_status(|v| !v.console_ready);
    g.r.run_until(since + 450_000);
    g.ctrl_mut(|c| c.set_console_ready(true));
    g.until_status(|v| v.console_ready);
    assert_eq!(g.ended(24), None);
    assert_eq!(g.until_end(24, 5_000_000).reason, PlayEndReason::Done);
    g.ctrl(|c| assert_eq!(c.log().applied, events.to_vec()));
    let lines = g.play_lines();
    assert!(
        !lines.iter().any(|l| l.starts_with("watchdog")),
        "{lines:?}"
    );
}

/// C.52: `link_ok` 0 in every STATUS (no abort rise, so the session does
/// not abandon) for the limit → `no_link`.
#[test]
fn c52_watchdog_no_link() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(25, &piece(200));
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.ctrl_mut(|c| c.set_link_flag(false));
    let since = g.until_status(|v| !v.link_ok);
    let end = g.at_the_limit(25, since);
    assert_eq!(end, PlayEndReason::Watchdog(Watchdog::NoLink));
    g.r.run_until(g.r.clock.now_us() + 10_000);
    g.ctrl(|c| assert_eq!(c.log().stops, 1, "the watchdog's STOP"));
}

/// C.52: no watchdog without a play, nor once a STOP ended the play
/// (the session waits for the STOP's ACK).
#[test]
fn c52_no_watchdog_without_a_play() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.mute();
    g.r.run_until(g.r.clock.now_us() + 2 * PLAY_WATCHDOG_US);
    assert!(stop_writes(&g).is_empty());

    let mut g2 = Rig::new(vec![bridge()]);
    g2.ready();
    g2.play(26, &piece(200));
    g2.r.run_until(g2.r.clock.now_us() + 200_000);
    g2.mute();
    g2.send(WorkerCommand::Stop);
    assert_eq!(g2.until_end(26, 100_000).reason, PlayEndReason::Stopped);
    g2.r.run_until(g2.r.clock.now_us() + 2 * PLAY_WATCHDOG_US);
    assert_eq!(g2.ended(26), Some(PlayEndReason::Stopped));
    for lines in [g.play_lines(), g2.play_lines()] {
        assert!(
            !lines.iter().any(|l| l.starts_with("watchdog")),
            "{lines:?}"
        );
    }
}

/// C.52 (review 1 L2): the limit is per cause. `link_ok` 0 for 300 ms,
/// then `link_ok` 1 with `console_ready` 0: no end 500 ms after the first
/// bad STATUS; `not_ready` exactly 500 ms after the first STATUS that said
/// `console_ready` 0, with that `after_us`.
#[test]
fn c52_watchdog_cause_change_starts_over() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(27, &piece(200));
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.ctrl_mut(|c| c.set_link_flag(false));
    let first = g.until_status(|v| !v.link_ok);
    g.r.run_until(first + 300_000);
    g.ctrl_mut(|c| {
        c.set_link_flag(true);
        c.set_console_ready(false);
    });
    let since = g.until_status(|v| v.link_ok && !v.console_ready);
    assert!(since > first + 250_000, "{since} {first}");
    g.r.run_until(first + PLAY_WATCHDOG_US + 1_000);
    assert_eq!(g.ended(27), None, "the first cause's time was kept");
    let end = g.at_the_limit(27, since);
    assert_eq!(end, PlayEndReason::Watchdog(Watchdog::NotReady));
    let lines = g.play_lines();
    assert!(
        lines.contains(&format!(
            "watchdog id=27 cause=not_ready after_us={PLAY_WATCHDOG_US} port={CU}"
        )),
        "{lines:?}"
    );
}

/// Story 6.6 review 1 L4: a Play with a STOP after it in the same command
/// batch (a stalled worker's STOP queued behind the Play) never starts: it
/// ends `stopped` under its id, no START reaches the controller, and the
/// STOP still goes out.
#[test]
fn c52_play_then_stop_in_one_batch_never_starts() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    g.play(28, &piece(50));
    g.send(WorkerCommand::Stop);
    let end = g.until_end(28, 100_000);
    assert_eq!(end.reason, PlayEndReason::Stopped);
    g.r.run_until(g.r.clock.now_us() + 200_000);
    g.ctrl(|c| {
        assert!(c.log().starts.is_empty(), "no START");
        assert!(c.log().enqueued.is_empty(), "no QUEUE_EVENT");
        assert_eq!(c.log().stops, 1, "the STOP");
    });
    let lines = g.play_lines();
    assert!(
        lines.contains(&"end id=28 reason=stopped detail=unstarted queued=0 total=50".to_owned()),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("start id=28 ")),
        "{lines:?}"
    );
}

/// C.53 (Story 6.7 AC 2, D2): a `Done` end carries the worker-clock time
/// from START sent to `PLAYBACK_DONE`: the START lead plus the END's
/// `t_us`, and the link's few ms; every other end carries `None`.
#[test]
fn c53_done_carries_its_elapsed_time() {
    let mut g = Rig::new(vec![bridge()]);
    g.ready();
    let events = piece(100);
    let end_t = u64::from(events[events.len() - 1].0);
    g.play(7, &events);
    let end = g.until_end(7, 10_000_000);
    assert_eq!((end.id, end.reason), (7, PlayEndReason::Done));
    let elapsed = end.elapsed_us.unwrap_or(0);
    let expected = u64::from(LEAD_US) + end_t;
    assert!(
        elapsed >= expected && elapsed < expected + 50_000,
        "elapsed {elapsed} µs, expected {expected} µs + the link's delay"
    );
    // A STOP mid-piece: no elapsed time.
    g.r.run_until(g.r.clock.now_us() + 600_000);
    g.play(8, &events);
    g.r.run_until(g.r.clock.now_us() + 600_000);
    g.send(WorkerCommand::Stop);
    let end = g.until_end(8, 1_000_000);
    assert_eq!((end.reason, end.elapsed_us), (PlayEndReason::Stopped, None));
}
