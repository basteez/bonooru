//! G.44 (Story 6.1 AC 2–7): Play from start in the real app on a fake
//! worker thread (an `ocb-sim` controller behind a fake bridge) with the
//! real loader thread and the fake audio backend. The button's gating, the
//! song streamed exactly (`Timeline::wire()` and `START lead_us`), the
//! `play` lines of the app and the worker in one log, Esc mid-piece back to
//! idle, a semantic NAK, the tempo recompile, the gamepad gate and the
//! preview while playing, and the E4-A5 source rule. Waits are bounded
//! polls on real time (a 90 s bound for stuck waits); the worker's clock is fake and moved by the
//! test. Never the real backend, device or log (G.13).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use common::{TestClock, Wake};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::play::{
    PLAY_OFF_NO_SONG, PLAY_OFF_PLAYING, PLAY_START_LABEL, PLAY_START_TOOLTIP, Playback,
};
use ocb_app::song::{EXAMPLES, SongEdit};
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::protocol::consts::MSG_START;
use ocb_core::protocol::{Mode as CtrlMode, NEUTRAL, NakReason, State};
use ocb_services::log::{LogHandle, Logger, MemorySink};
use ocb_services::sim::{Device, FakeBackend, FakePort};
use ocb_services::worker::FakeClock;
use ocb_sim::{ControllerConfig, FakeController};

const CU: &str = "/dev/cu.usbmodem2101";
const SERIAL: &str = "53032847189C2E9C";
/// A bound for stuck waits only (E4-A4: never a timing check).
const LIMIT: Duration = Duration::from_secs(90);
/// Fake µs per frame while a piece plays: under the fake controller's
/// report period (60 ms here), so no event is ever overdue by more than
/// one (LATE).
const TICK_US: u64 = 25_000;

struct Rig {
    h: Harness<'static, App>,
    clock: FakeClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    fake_audio: FakeControl,
    _logger: Logger,
}

fn rig() -> Rig {
    let clock = FakeClock::at(0);
    let backend = FakeBackend::new(clock.clone()).with(
        FakePort::bridge(CU, SERIAL, Some("Bonooru Bridge")).controller(ControllerConfig {
            report_period_us: 60_000,
            ..ControllerConfig::default()
        }),
    );
    let ui = TestClock::default();
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let app_log = log.clone();
    let fake_audio = FakeControl::new();
    let audio = fake_audio.clone();
    let (c, b) = (clock.clone(), backend.clone());
    let mut slot = Some(b);
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            let handle = common::fake_worker_logged(
                &cc.egui_ctx,
                slot.take().unwrap(),
                c.clone(),
                Arc::new(AtomicU64::new(0)),
                Wake::App,
                log.clone(),
            );
            App::with_link(cc, Mode::Main, handle)
                .ui_clock(ui.ui_clock())
                .led_log(log.clone())
                .audio_backend(audio.backend())
        });
    h.step();
    Rig {
        h,
        clock,
        backend,
        sink,
        log: app_log,
        fake_audio,
        _logger: logger,
    }
}

impl Rig {
    /// Every line so far (`<kind> <text>`), after a marker round trip
    /// through the log thread (FIFO).
    fn all_now(&self) -> Vec<String> {
        let marker = format!("marker-{:?}", Instant::now());
        self.log.log("test", marker.clone());
        let start = Instant::now();
        loop {
            let lines = self.sink.lines();
            if lines.iter().any(|l| l.ends_with(&marker)) {
                return lines
                    .iter()
                    .filter(|l| !l.contains(" test marker-"))
                    .map(|l| l.splitn(3, ' ').nth(2).unwrap_or("").to_owned())
                    .collect();
            }
            assert!(start.elapsed() < LIMIT, "log never flushed");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn kind(&self, kind: &str) -> Vec<String> {
        let head = format!("{kind} ");
        self.all_now()
            .iter()
            .filter_map(|l| l.strip_prefix(&head).map(str::to_owned))
            .collect()
    }

    /// Moves the worker clock `tick` per frame until `f` holds on the app.
    fn pump(&mut self, what: &str, tick: u64, f: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !f(self) {
            assert!(
                start.elapsed() < LIMIT,
                "{what} not reached:\n{}",
                self.all_now().join("\n")
            );
            self.clock.advance(tick);
            std::thread::sleep(Duration::from_millis(1));
            self.h.step();
        }
    }

    /// Connected, a STATUS after INFO, the three LEDs ok.
    fn until_ready(&mut self) {
        self.pump("ready", 1_000, |r| {
            r.h.state().link_snapshot().is_some_and(|s| {
                s.phase == Phase::Connected
                    && s.status
                        .zip(s.connected_us)
                        .is_some_and(|((v, rx), c)| rx > c && v.link_ok && v.console_ready)
            }) && r.h.state().gate().play.is_none()
        });
    }

    fn load_example(&mut self, i: usize) {
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.pump("the example", 1_000, |r| {
            r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn play_button(&self) -> (bool, Option<String>) {
        let n = self.h.get_by_role_and_label(Role::Button, PLAY_START_LABEL);
        let a = n.accesskit_node();
        (!a.is_disabled(), a.description())
    }

    fn click_play(&mut self) {
        self.h
            .get_by_role_and_label(Role::Button, PLAY_START_LABEL)
            .click();
        self.h.step();
    }

    fn ctrl<T>(&self, f: impl FnOnce(&FakeController) -> T) -> T {
        let st = self.backend.state();
        match &st.ports[0].device {
            Device::Controller(c) => f(c),
            Device::Silent => panic!("no controller"),
        }
    }

    fn ctrl_mut(&self, f: impl FnOnce(&mut FakeController)) {
        let mut st = self.backend.state();
        match &mut st.ports[0].device {
            Device::Controller(c) => f(c),
            Device::Silent => panic!("no controller"),
        }
    }

    fn wire(&self) -> (Vec<(u32, State)>, u32) {
        let t = &self.h.state().song().unwrap().compiled.timeline;
        (t.wire(), t.lead_us)
    }

    fn until_idle(&mut self, what: &str) {
        self.pump(what, TICK_US, |r| r.h.state().playback() == Playback::Idle);
    }
}

/// AC 2, 1, 3: disabled with no song, enabled with a song and the LEDs ok;
/// a click streams exactly the song's wire events with its lead; the app
/// and the worker log the play under one id; back to idle on done.
#[test]
fn g44_play_from_start_streams_the_song() {
    let mut r = rig();
    r.until_ready();
    assert_eq!(r.play_button(), (false, Some(PLAY_OFF_NO_SONG.to_owned())));
    r.load_example(0);
    assert_eq!(r.play_button(), (true, Some(PLAY_START_TOOLTIP.to_owned())));
    let (wire, lead) = r.wire();
    r.click_play();
    r.pump("playing", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 1 })
    });
    assert_eq!(r.play_button(), (false, Some(PLAY_OFF_PLAYING.to_owned())));
    r.until_idle("the end of the song");
    r.pump("STOP after done", 1_000, |r| {
        r.ctrl(|c| c.log().stops >= 1 && c.mode() == CtrlMode::Idle)
    });
    r.ctrl(|c| {
        assert_eq!(c.log().starts, vec![lead]);
        assert_eq!(c.log().enqueued, wire, "the song, exactly");
        assert_eq!(c.log().applied, wire);
    });
    let play = r.kind("play");
    let n = wire.len();
    assert!(
        play.contains(&format!(
            "requested id=1 from_us=0 events={n} lead_us={lead} command=queued"
        )),
        "{play:?}"
    );
    assert!(
        play.iter()
            .any(|l| l.starts_with(&format!("start id=1 port={CU} events={n} prefill={n} "))),
        "{play:?}"
    );
    assert!(
        play.contains(&format!(
            "end id=1 reason=done detail=- queued={n} total={n}"
        )),
        "{play:?}"
    );
    assert!(
        play.contains(&"idle id=1 reason=done detail=-".to_owned()),
        "{play:?}"
    );
    // The gamepad and Play were gated while it played (D10).
    let gate = r.kind("gate");
    assert!(
        gate.iter()
            .any(|l| l.contains("gamepad_reason=playing") && l.contains("play_reason=playing")),
        "{gate:?}"
    );
    assert!(r.play_button().0, "enabled again");
}

/// AC 3: Esc mid-piece sends STOP, the controller releases everything and
/// goes idle, the app returns to idle on the worker's end of that id.
#[test]
fn g44_esc_stops_and_returns_to_idle() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("applying", TICK_US, |r| {
        r.ctrl(|c| c.log().applied.len() >= 2)
    });
    r.h.event(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    r.h.step();
    r.until_idle("idle after Esc");
    r.pump("controller idle", 1_000, |r| {
        r.ctrl(|c| c.mode() == CtrlMode::Idle)
    });
    r.ctrl(|c| {
        assert!(c.log().stops >= 1);
        assert_eq!(c.published(), NEUTRAL);
        assert_eq!(c.queue_len(), 0);
    });
    let play = r.kind("play");
    assert!(
        play.contains(&"idle id=1 reason=stopped detail=-".to_owned()),
        "{play:?}"
    );
    assert!(
        r.kind("stop")
            .iter()
            .any(|l| l.starts_with("requested source=esc ")),
    );
    assert!(r.play_button().0, "enabled again");
}

/// AC 4: a semantic NAK on START abandons the piece; the app logs it and
/// returns to idle.
#[test]
fn g44_semantic_nak_abandons() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.ctrl_mut(|c| c.inject_nak(MSG_START, NakReason::NotReady));
    r.click_play();
    r.until_idle("idle after the NAK");
    let play = r.kind("play");
    assert!(
        play.contains(&"idle id=1 reason=abandoned detail=Nak(NotReady)".to_owned()),
        "{play:?}"
    );
    assert!(
        r.kind("nak")
            .iter()
            .any(|l| l == "PieceAbandoned reason=Nak(NotReady)")
    );
    r.ctrl(|c| assert!(c.log().starts.is_empty()));
}

/// AC 5, D9: a tempo change recompiles and Play sends the recompiled
/// timeline; an edit during the play leaves the piece in flight as it was.
#[test]
fn g44_tempo_recompiles_and_the_piece_is_immutable() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    let (before, _) = r.wire();
    let tempo = r.h.state().song().unwrap().settings.tempo_pct;
    r.h.state_mut().apply_edit(SongEdit::Tempo {
        from: tempo,
        to: tempo * 4 / 5,
    });
    r.pump("the recompile", 1_000, |r| {
        r.h.state()
            .song()
            .is_some_and(|s| s.settings.tempo_pct == tempo * 4 / 5)
            && !r.h.state().loading()
    });
    r.h.step();
    let (slow, lead) = r.wire();
    assert_ne!(slow, before, "the tempo changed the timeline");
    assert!(slow.last().unwrap().0 > before.last().unwrap().0);
    r.click_play();
    r.pump("playing", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { .. })
    });
    // An edit during the play: the song recompiles, the piece does not.
    r.h.state_mut().apply_edit(SongEdit::Tempo {
        from: tempo * 4 / 5,
        to: tempo,
    });
    r.until_idle("the end of the slow song");
    r.ctrl(|c| {
        assert_eq!(c.log().enqueued, slow);
        assert_eq!(c.log().starts, vec![lead]);
    });
}

/// AC 6, D12: Play stops a running preview (`reason=play`), and no preview
/// can start while the song plays.
#[test]
fn g44_preview_stops_on_play() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.h.get_by_role_and_label(Role::Button, ocb_app::preview::LISTEN_LABEL)
        .click();
    r.h.step();
    r.pump("preview playing", 1_000, |r| {
        r.h.state().preview().playing()
    });
    r.click_play();
    r.pump("preview end", 1_000, |r| {
        r.kind("preview")
            .iter()
            .any(|l| l.starts_with("end ") && l.ends_with(" reason=play"))
    });
    r.pump("playing", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { .. })
    });
    assert!(!r.h.state().preview_allowed());
    let _ = &r.fake_audio;
}

/// E4-A5 (a declared E5-A3 alternative: a hidden window cannot be
/// emulated in the kittest harness, which always runs `ui`): user input
/// (a click, Esc) starts or stops a play from `ui`, but every change the
/// worker's snapshot drives (Requested → Playing → Idle, worker gone) and
/// the STOP retry happen in `play_drain`, which only `logic`'s first pass
/// calls, and only `play_drain` calls `Playback::observe`.
#[test]
fn g44_snapshot_transitions_live_in_logic() {
    // CRLF on a Windows checkout: normalised.
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let code = common::code_only(&src);
    let logic = code.find("fn logic(").expect("fn logic");
    let ui = code.find("fn ui(").expect("fn ui");
    assert!(logic < ui);
    assert!(
        code[logic..ui].contains("self.play_drain();"),
        "play_drain in logic"
    );
    assert_eq!(code.matches("self.play_drain();").count(), 1, "only there");
    let drain = code.find("fn play_drain(").expect("fn play_drain");
    let drain_end = drain + code[drain..].find("\n    }\n").expect("end of play_drain");
    assert_eq!(code.matches(".observe(&view)").count(), 1);
    assert!(
        code[drain..drain_end].contains("self.playback.observe(&view)"),
        "only play_drain observes the snapshot"
    );
    assert!(
        code[drain..drain_end].contains("self.play_stop_retry"),
        "the STOP retry is in play_drain"
    );
}

/// D8 (review 2026-11-30): a click on Play from start while a gamepad key
/// is held on the focused panel: the click takes the focus from the panel,
/// the hold is released (NEUTRAL sent) and the Play is accepted in the same
/// frame, never refused `pad`.
#[test]
fn g44_play_click_releases_a_gamepad_hold_first() {
    use egui::{PointerButton, Pos2};
    use ocb_app::ui::gamepad::{GROUP_KEYS_ACTIVE, GROUP_KEYS_OFF};
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    let region =
        r.h.query_all_by_role(Role::Group)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l == GROUP_KEYS_OFF || l == GROUP_KEYS_ACTIVE)
            })
            .expect("the gamepad panel")
            .rect();
    let spot = Pos2::new(region.right() - 15.0, region.top() + 15.0);
    for pressed in [true, false] {
        r.h.event(Event::PointerButton {
            pos: spot,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    r.h.step();
    r.h.step();
    r.h.event(Event::Key {
        key: Key::L,
        physical_key: Some(Key::L),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    r.h.step();
    r.pump("the hold reached the controller", 1_000, |r| {
        r.ctrl(|c| c.log().direct.iter().any(|s| s.buttons != 0))
    });
    assert!(r.h.state().pad().is_active());
    r.click_play();
    let play = r.kind("play");
    assert!(
        play.iter().any(|l| l.starts_with("requested id=1 ")),
        "{play:?}"
    );
    assert!(!play.iter().any(|l| l.starts_with("refused ")), "{play:?}");
    r.pump("playing", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 1 })
    });
    r.pump("START reached the controller", 1_000, |r| {
        r.ctrl(|c| !c.log().starts.is_empty())
    });
    // The release went out before the START.
    r.ctrl(|c| assert_eq!(c.log().direct.last(), Some(&NEUTRAL)));
}
