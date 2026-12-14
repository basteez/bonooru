//! G.44 (Story 6.1 AC 2–7): Play from start in the real app on a fake
//! worker thread (an `ocb-sim` controller behind a fake bridge) with the
//! real loader thread and the fake audio backend. The button's gating, the
//! song streamed exactly (`Timeline::wire()` and `START lead_us`), the
//! `play` lines of the app and the worker in one log, Esc mid-piece back to
//! idle, a semantic NAK, the tempo recompile, the gamepad gate and the
//! preview while playing, and the E4-A5 source rule. Waits are bounded
//! polls on real time (a 90 s bound for stuck waits); the worker's clock is fake and moved by the
//! test. Never the real backend, device or log (G.13).
//!
//! G.46 (Story 6.2 AC 1–5): Play from cursor streams the song compiled from
//! the cursor, the Cmd/Ctrl(+Shift)+Enter shortcuts (consumed; also with a
//! button or the gamepad panel focused), blocked shortcuts refused with the
//! first reason, too-short notes, an invalid score and the Switch not ready
//! disabling both buttons with one tooltip while Listen stays.
//!
//! Story 6.3: these rigs test streaming, not the readiness confirm, so each
//! runs on a temp `settings.toml` with `skip_ready_confirm = true` (the
//! confirm is skipped with a `confirm skipped` line; G.48 tests it). Story
//! 6.4: and `countdown_s = 0` (a `countdown skipped` line; G.51 tests the
//! countdown).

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
use ocb_services::settings::Store;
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

/// A file picker that never answers (G.46: the picker stays open). The
/// reply senders are kept so the dialog does not see a disconnect.
#[derive(Debug, Default)]
struct HoldPicker {
    held: Vec<std::sync::mpsc::SyncSender<ocb_app::loader::Picked>>,
}

impl ocb_app::loader::FilePicker for HoldPicker {
    fn open(
        &mut self,
        _: &eframe::Frame,
        reply: std::sync::mpsc::SyncSender<ocb_app::loader::Picked>,
        _: Box<dyn Fn() + Send>,
    ) {
        self.held.push(reply);
    }
}

struct Rig {
    h: Harness<'static, App>,
    clock: FakeClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    fake_audio: FakeControl,
    _logger: Logger,
    /// The temp settings dir (`countdown_s = 0`, `skip_ready_confirm =
    /// true`), removed on drop.
    _settings: SettingsDir,
    /// Held for the whole test: the tests of this file run one at a time.
    _serial: std::sync::MutexGuard<'static, ()>,
}

/// One rig at a time (CI, Story 6.2): the fake controller plays in fake
/// time driven by the test while the worker thread runs in real time; with
/// several rigs streaming in parallel on a slow runner the worker fell
/// behind the fake clock, events went late and the controller aborted the
/// piece (`ControllerAborted`).
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A temp dir holding a `settings.toml` that skips the readiness confirm
/// (Story 6.3) and the countdown (`countdown_s = 0`, Story 6.4), removed on
/// drop. One per rig (the rigs run one at a time).
struct SettingsDir(std::path::PathBuf);

impl SettingsDir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("ocb-play-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("settings.toml"),
            "countdown_s = 0\nskip_ready_confirm = true\n",
        )
        .unwrap();
        Self(d)
    }

    fn file(&self) -> std::path::PathBuf {
        self.0.join("settings.toml")
    }
}

impl Drop for SettingsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn rig() -> Rig {
    let serial = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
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
    let settings = SettingsDir::new();
    let store = settings.file();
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
                .file_picker(Box::new(HoldPicker::default()))
                .settings_store(Store::at(store.clone()))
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
        _settings: settings,
        _serial: serial,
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
            self.catch_up();
            std::thread::sleep(Duration::from_millis(1));
            self.h.step();
        }
    }

    /// Applies every event of a playing piece that is due at the fake
    /// clock's time, as the worker's next port service would (CI, Story
    /// 6.2): the fake controller applies one event per tick, so on a slow
    /// runner the worker's few services per 25 ms jump let events go later
    /// than one report period and the piece aborted LATE. Nothing is sent
    /// here; the worker still carries every frame.
    fn catch_up(&self) {
        use ocb_services::worker::Clock as _;
        let now = self.clock.now_us();
        self.ctrl_mut(|c| {
            for _ in 0..8 {
                if c.mode() == CtrlMode::Playing {
                    c.tick(now);
                }
            }
        });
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
            "requested id=1 from=start from_us=0 trigger=button events={n} lead_us={lead} command=queued"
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

// ---------------------------------------------------------------- G.46
//
// Story 6.2: Play from cursor, the shortcuts and the full gating in the
// app.

impl Rig {
    /// Clicks the Roll's ruler `dx` pt into the lanes: the cursor moves
    /// there (Story 5.8); returns the new cursor.
    fn set_cursor(&mut self, dx: f32) -> u64 {
        use egui::{PointerButton, pos2};
        use ocb_app::ui::layout::regions;
        use ocb_app::ui::{note_view, roll};
        let card = regions(self.h.ctx.content_rect()).note_card;
        let body = egui::Rect::from_min_max(
            pos2(card.left(), note_view::header_rect(card).bottom()),
            card.max,
        );
        let lay = roll::layout(body, 19, roll::Zones::default());
        let p = pos2(lay.lanes.left() + dx, lay.ruler.center().y);
        self.h.event(Event::PointerMoved(p));
        self.h.step();
        for pressed in [true, false] {
            self.h.event(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.h.step();
        }
        self.h.step();
        self.h.state().cursor_us()
    }

    fn button_of(&self, label: &str) -> (bool, Option<String>) {
        let n = self.h.get_by_role_and_label(Role::Button, label);
        let a = n.accesskit_node();
        (!a.is_disabled(), a.description())
    }

    /// A fresh Cmd(+Shift)+Enter press and release.
    fn shortcut(&mut self, shift: bool) {
        let modifiers = if shift {
            Modifiers::COMMAND | Modifiers::SHIFT
        } else {
            Modifiers::COMMAND
        };
        for pressed in [true, false] {
            self.h.event(Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed,
                repeat: false,
                modifiers,
            });
            self.h.step();
        }
    }

    /// A fresh Esc press and its release (a held Esc would make the next
    /// press a repeat, which is no STOP).
    fn esc(&mut self) {
        for pressed in [true, false] {
            self.h.event(Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            self.h.step();
        }
    }

    /// Opens a text score from a temporary file and waits for it.
    fn open_text(&mut self, name: &str, text: &str) {
        let dir = std::env::temp_dir().join(format!("bonooru-g46-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        self.h.state_mut().open_path(path);
        self.pump("the file", 1_000, |r| {
            r.h.state()
                .song()
                .is_some_and(|s| s.file == name && !r.h.state().loading())
        });
        self.h.step();
    }
}

/// AC 1, 2: Play from cursor shows the cursor as its sub-line and in its
/// tooltip, and streams the song compiled from the cursor (exactly
/// `song::from_cursor`'s wire events, with the profile's lead); the line
/// names the start position and the trigger.
#[test]
fn g46_play_from_cursor_streams_from_the_cursor() {
    use ocb_app::play::PLAY_CURSOR_LABEL;
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    let c = r.set_cursor(150.0);
    assert!(c > 0, "the ruler click moved the cursor");
    let song = r.h.state().song().unwrap().clone();
    assert_eq!(ocb_app::song::play_start_us(&song, c), c);
    let clock = ocb_app::song::clock(c);
    assert_eq!(
        r.button_of(PLAY_CURSOR_LABEL),
        (
            true,
            Some(format!("Play the song on the Switch from {clock}."))
        )
    );
    let profile = ocb_services::profiles::bundled_only().profile;
    let want = ocb_app::song::from_cursor(&song, c, &profile).unwrap();
    let (wire, lead) = (want.timeline.wire(), want.timeline.lead_us);
    assert_ne!(wire, song.compiled.timeline.wire(), "a later start");
    r.h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    r.h.step();
    r.until_idle("the end of the song from the cursor");
    r.ctrl(|ctl| {
        assert_eq!(ctl.log().starts, vec![lead]);
        assert_eq!(
            ctl.log().enqueued,
            wire,
            "the song from the cursor, exactly"
        );
    });
    let play = r.kind("play");
    let n = wire.len();
    assert!(
        play.contains(&format!(
            "requested id=1 from=cursor from_us={c} trigger=button events={n} lead_us={lead} command=queued"
        )),
        "{play:?}"
    );
    assert!(
        play.iter().any(|l| l.starts_with("idle id=1 reason=done")),
        "{play:?}"
    );
}

/// AC 4: Cmd+Enter plays from the cursor and Cmd+Shift+Enter from the
/// start (`trigger=shortcut`), also with a Play button focused (consumed:
/// no fake click) and while the gamepad panel has focus (no pad press
/// reaches the controller); Esc stops each.
#[test]
fn g46_shortcuts_play_from_cursor_and_from_start() {
    use egui::{PointerButton, Pos2};
    use ocb_app::ui::gamepad::{GROUP_KEYS_ACTIVE, GROUP_KEYS_OFF};
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    let c = r.set_cursor(150.0);
    assert!(c > 0);
    r.shortcut(false);
    r.pump("playing 1", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 1 })
    });
    r.esc();
    r.until_idle("stopped 1");
    r.shortcut(true);
    r.pump("playing 2", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 2 })
    });
    r.esc();
    r.until_idle("stopped 2");
    // Story 6.6 AC 7: a STOP leaves the cursor at the stop point (play 2
    // began at 0 and stopped in its lead): set it again.
    assert_eq!(r.h.state().cursor_us(), 0, "the cursor at play 2's stop");
    assert_eq!(r.set_cursor(150.0), c);
    // Play from start focused: Cmd+Enter is consumed at frame start, so it
    // never fake-clicks the focused button (one Play, from the cursor).
    r.h.get_by_role_and_label(Role::Button, PLAY_START_LABEL)
        .focus();
    r.h.step();
    r.h.step();
    r.shortcut(false);
    r.pump("playing 3", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 3 })
    });
    r.esc();
    r.until_idle("stopped 3");
    // The gamepad panel focused: Cmd+Enter still plays and presses nothing.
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
    assert!(
        r.h.query_by_label(GROUP_KEYS_ACTIVE).is_some(),
        "the panel has focus"
    );
    let direct_before = r.ctrl(|ctl| ctl.log().direct.len());
    r.shortcut(false);
    r.pump("playing 4", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 4 })
    });
    r.ctrl(|ctl| {
        assert!(
            ctl.log().direct[direct_before..]
                .iter()
                .all(|s| s.buttons == 0),
            "no pad press"
        );
    });
    r.esc();
    r.until_idle("stopped 4");
    let play = r.kind("play");
    for (id, from) in [(1, "cursor"), (2, "start"), (3, "cursor"), (4, "cursor")] {
        let from_us = if from == "cursor" { c } else { 0 };
        assert!(
            play.iter().any(|l| l.starts_with(&format!(
                "requested id={id} from={from} from_us={from_us} trigger=shortcut "
            ))),
            "{id}: {play:?}"
        );
    }
    assert!(!play.iter().any(|l| l.starts_with("refused ")), "{play:?}");
    assert!(
        !r.kind("pad").iter().any(|l| l.contains("enter")),
        "{:?}",
        r.kind("pad")
    );
}

/// AC 3, 4: a blocked shortcut is refused with the first reason and sends
/// nothing: the LEDs not ok yet, then no song, then a dialog open (the
/// Settings modal, then the file picker).
#[test]
fn g46_blocked_shortcut_is_refused() {
    let mut r = rig();
    r.h.step();
    assert!(r.h.state().gate().play.is_some(), "not ready yet");
    r.shortcut(false);
    r.until_ready();
    r.shortcut(true);
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=blocked from=cursor trigger=shortcut".to_owned()),
        "{play:?}"
    );
    assert!(
        play.contains(&"refused reason=no_song from=start trigger=shortcut".to_owned()),
        "{play:?}"
    );
    assert!(
        !play.iter().any(|l| l.starts_with("requested ")),
        "{play:?}"
    );
    // With a dialog open (Settings) a shortcut is refused `dialog`, even
    // with a song and the gate open.
    r.load_example(0);
    r.h.get_by_role_and_label(Role::Button, ocb_app::ui::status_strip::SETTINGS)
        .click();
    r.h.step();
    r.h.step();
    assert!(r.h.state().settings_open());
    r.shortcut(false);
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=dialog from=cursor trigger=shortcut".to_owned()),
        "{play:?}"
    );
    // Settings closed (Esc), then the file picker open (Cmd+O, it never
    // answers): a dialog too (review 2026-11-30).
    r.esc();
    r.h.step();
    assert!(!r.h.state().settings_open());
    for pressed in [true, false] {
        r.h.event(Event::Key {
            key: Key::O,
            physical_key: Some(Key::O),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        r.h.step();
    }
    assert!(r.h.state().dialog_open(), "the picker is open");
    r.shortcut(true);
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=dialog from=start trigger=shortcut".to_owned()),
        "{play:?}"
    );
    // A click with the picker open is refused the same way (the scrim does
    // not cover a native picker).
    r.click_play();
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=dialog from=start trigger=button".to_owned()),
        "{play:?}"
    );
    assert!(
        !play.iter().any(|l| l.starts_with("requested ")),
        "{play:?}"
    );
    r.ctrl(|c| assert!(c.log().starts.is_empty()));
}

/// AC 3: too-short notes and an invalid text score disable both Play
/// buttons with the same tooltip, Listen stays enabled; the shortcut is
/// refused with the reason.
#[test]
fn g46_too_short_and_invalid_score_disable_play() {
    use ocb_app::play::{PLAY_CURSOR_LABEL, PLAY_OFF_INVALID_SCORE};
    let mut r = rig();
    r.until_ready();
    r.open_text(
        "fast.txt",
        "tempo 300\nC5/16 D5/16 C5/16 D5/16 C5/16 D5/16 C5/16 D5/16 C5/16 D5/16\n",
    );
    let n = r.h.state().song().unwrap().too_short_count();
    assert!(n > 0, "a fast score has too-short notes");
    let tip = format!(
        "{} \u{2013} slow down to play.",
        ocb_app::song::too_short_text(n)
    );
    assert_eq!(r.button_of(PLAY_CURSOR_LABEL), (false, Some(tip.clone())));
    assert_eq!(r.button_of(PLAY_START_LABEL), (false, Some(tip)));
    assert!(
        r.button_of(ocb_app::preview::LISTEN_LABEL).0,
        "Listen stays"
    );
    r.shortcut(false);
    r.open_text("bad.txt", "C5/4 D5/4 E5/4 Q5/4 F5/4\n");
    assert!(r.h.state().song().unwrap().score_errors > 0);
    let tip = Some(PLAY_OFF_INVALID_SCORE.to_owned());
    assert_eq!(r.button_of(PLAY_CURSOR_LABEL), (false, tip.clone()));
    assert_eq!(r.button_of(PLAY_START_LABEL), (false, tip));
    assert!(
        r.button_of(ocb_app::preview::LISTEN_LABEL).0,
        "Listen stays"
    );
    r.shortcut(true);
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=too_short from=cursor trigger=shortcut".to_owned()),
        "{play:?}"
    );
    assert!(
        play.contains(&"refused reason=invalid_score from=start trigger=shortcut".to_owned()),
        "{play:?}"
    );
    r.ctrl(|c| assert!(c.log().starts.is_empty()));
}

/// AC 3, 5 (OQ-4): STATUS `console_ready` 0 disables both with the Switch
/// reason and its fix line (the Switch LED's own fix); Listen stays; back
/// to enabled when the console is ready again.
#[test]
fn g46_switch_not_ready_names_the_switch() {
    use ocb_app::gating::Block;
    use ocb_app::play::PLAY_CURSOR_LABEL;
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("the Switch not ready", 1_000, |r| {
        r.h.state().gate().play == Some(Block::SwitchNotReady)
    });
    r.h.step();
    let tip = Some(
        "Play needs all three lights on.\nSwitch: turn on Pro Controller Wired Communication, wake the Switch, check the cable."
            .to_owned(),
    );
    assert_eq!(r.button_of(PLAY_CURSOR_LABEL), (false, tip.clone()));
    assert_eq!(r.button_of(PLAY_START_LABEL), (false, tip));
    assert!(
        r.button_of(ocb_app::preview::LISTEN_LABEL).0,
        "Listen stays"
    );
    r.ctrl_mut(|c| c.set_console_ready(true));
    r.pump("ready again", 1_000, |r| r.h.state().gate().play.is_none());
    r.h.step();
    assert!(r.button_of(PLAY_CURSOR_LABEL).0);
    assert!(r.button_of(PLAY_START_LABEL).0);
}

/// AC 4 (review 2026-11-30): Cmd+Enter in the focused BPM field with a typed
/// value not yet committed is refused `updating` (the field shows another
/// tempo than the song); Esc and Cmd+Enter in one frame: STOP wins, the
/// Play is refused `stop`.
#[test]
fn g46_shortcut_in_the_bpm_field_and_with_esc() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.h.get_by_role(Role::TextInput).click();
    r.h.step();
    r.h.event(Event::Text("7".to_owned()));
    r.h.step();
    r.h.step();
    r.shortcut(false);
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=updating from=cursor trigger=shortcut".to_owned()),
        "{play:?}"
    );
    // Leave the field with Esc (STOP, no commit), then Esc and Cmd+Enter in
    // the same frame.
    r.esc();
    r.h.step();
    for (key, modifiers) in [
        (Key::Escape, Modifiers::NONE),
        (Key::Enter, Modifiers::COMMAND),
    ] {
        // `input_mut` puts both in one frame (`Harness::event` runs a frame
        // per event).
        r.h.input_mut().events.push(Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
    }
    r.h.step();
    let play = r.kind("play");
    assert!(
        play.contains(&"refused reason=stop from=cursor trigger=shortcut".to_owned()),
        "{play:?}"
    );
    assert!(
        !play.iter().any(|l| l.starts_with("requested ")),
        "{play:?}"
    );
    r.ctrl(|c| assert!(c.log().starts.is_empty()));
}
