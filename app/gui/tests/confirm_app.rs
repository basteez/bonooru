//! G.48 (Story 6.3 AC 1–4, 6): the readiness confirm in the real app on a
//! fake worker thread (an `ocb-sim` controller behind a fake bridge, as
//! G.44/G.46), with the settings file in a temp dir. A Play opens "Ready to
//! play?" and sends nothing; Enter plays, Cancel and Esc do not (Esc is
//! also STOP); the shortcut names its trigger; "Don't ask again" with Play
//! is stored and skips the dialog (also after a relaunch), with Cancel or
//! Esc it is not; the Settings reset brings the dialog back; a guard that
//! appears while the dialog is open refuses the Play answer. Waits are
//! bounded polls on log lines and app state (E4-A4); the settings file is
//! read only after its `settings saved` line. Never the real backend,
//! device, settings or log (G.13).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use common::{TestClock, Wake};
use egui::accesskit::{Role, Toggled};
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::play::{PLAY_START_LABEL, Playback};
use ocb_app::song::EXAMPLES;
use ocb_app::ui::{confirm, settings_modal, status_strip};
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::protocol::{Mode as CtrlMode, State};
use ocb_services::log::{LogHandle, Logger, MemorySink};
use ocb_services::settings::Store;
use ocb_services::sim::{Device, FakeBackend, FakePort};
use ocb_services::worker::FakeClock;
use ocb_sim::{ControllerConfig, FakeController};

const CU: &str = "/dev/cu.usbmodem2101";
const SERIAL: &str = "53032847189C2E9C";
/// A bound for stuck waits only (E4-A4: never a timing check).
const LIMIT: Duration = Duration::from_secs(90);
/// Fake µs per frame while a piece plays (as G.44).
const TICK_US: u64 = 25_000;

/// One rig at a time (as G.44/G.46: the fake controller plays in fake time
/// while the worker thread runs in real time).
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A fresh temp dir for `settings.toml` (`countdown_s = 0`, Story 6.4),
/// removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ocb-g48-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // No countdown (Story 6.4): the confirm's lines stay as they are.
        std::fs::write(d.join("settings.toml"), "countdown_s = 0\n").unwrap();
        Self(d)
    }

    fn settings(&self) -> PathBuf {
        self.0.join("settings.toml")
    }

    fn text(&self) -> Option<String> {
        std::fs::read_to_string(self.settings()).ok()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    h: Harness<'static, App>,
    clock: FakeClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    _audio: FakeControl,
    _logger: Logger,
    _serial: std::sync::MutexGuard<'static, ()>,
}

fn rig(d: &Dir) -> Rig {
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
    let store = d.settings();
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
                .settings_store(Store::at(store.clone()))
        });
    h.step();
    Rig {
        h,
        clock,
        backend,
        sink,
        log: app_log,
        _audio: fake_audio,
        _logger: logger,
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

    fn has(&self, kind: &str, line: &str) -> bool {
        self.kind(kind).iter().any(|l| l == line)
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

    /// As G.44: applies the playing piece's due events at each fake clock
    /// step (no LATE abort on a slow runner).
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

    fn until_line(&mut self, kind: &str, line: &str) {
        let (kind, line) = (kind.to_owned(), line.to_owned());
        self.pump(&format!("{kind} {line}"), 1_000, move |r| {
            r.has(&kind, &line)
        });
    }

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

    /// Connected, the first example loaded.
    fn ready_with_song(&mut self) {
        self.until_ready();
        self.load_example(0);
    }

    fn click_play(&mut self) {
        self.h
            .get_by_role_and_label(Role::Button, PLAY_START_LABEL)
            .click();
        self.h.step();
        // One more frame: every answer key up since the dialog opened.
        self.h.step();
    }

    fn click(&mut self, role: Role, label: &str) {
        self.h.get_by_role_and_label(role, label).click();
        self.h.step();
        self.h.step();
    }

    /// A fresh press and release of `key` with `modifiers`.
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.h.event(Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            });
            self.h.step();
        }
        self.h.step();
    }

    fn confirm_open(&self) -> bool {
        self.h
            .state()
            .modals()
            .open_id()
            .is_some_and(|id| (1..=16).any(|s| id == confirm::dialog_id(s)))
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

    fn starts(&self) -> usize {
        self.ctrl(|c| c.log().starts.len())
    }

    fn wire(&self) -> Vec<(u32, State)> {
        self.h.state().song().unwrap().compiled.timeline.wire()
    }

    /// Plays to the end (the controller idle again).
    fn until_idle(&mut self) {
        self.pump("idle", TICK_US, |r| {
            r.h.state().playback() == Playback::Idle && r.ctrl(|c| c.mode() == CtrlMode::Idle)
        });
    }

    fn checkbox(&self) -> Option<Toggled> {
        self.h
            .get_by_role_and_label(Role::CheckBox, confirm::DONT_ASK)
            .accesskit_node()
            .toggled()
    }
}

/// AC 1, 2, 6: a click on Play from start opens the dialog and sends
/// nothing (`confirm shown`); Enter plays the song exactly; Cancel and Esc
/// play nothing (Esc also requests STOP with the dialog open); each
/// request has its own sequence number.
#[test]
fn g48_click_enter_cancel_esc() {
    let d = Dir::new("answers");
    let mut r = rig(&d);
    r.ready_with_song();
    let wire = r.wire();
    // Drawn in the frame of the click (its sizing pass discarded, review
    // 2026-12-01).
    r.h.get_by_role_and_label(Role::Button, PLAY_START_LABEL)
        .click();
    r.h.step();
    assert!(
        common::shapes_flat(&r.h.output().shapes).iter().any(
            |f| matches!(&f.shape, egui::epaint::Shape::Text(t) if t.galley.text() == confirm::TITLE)
        ),
        "the dialog drawn in the click's frame"
    );
    r.h.step();
    assert!(r.confirm_open(), "the dialog opened");
    assert!(r.has("confirm", "shown seq=1 from=start trigger=button"));
    assert_eq!(r.h.state().playback(), Playback::Idle, "nothing sent");
    assert!(r.kind("play").iter().all(|l| !l.starts_with("requested ")));
    assert_eq!(r.checkbox(), Some(Toggled::False));
    r.key(Key::Enter, Modifiers::NONE);
    r.until_line("confirm", "answered seq=1 answer=play dont_ask=false");
    assert!(!r.confirm_open());
    r.until_idle();
    r.ctrl(|c| assert_eq!(c.log().enqueued, wire, "the song, exactly"));
    assert!(
        r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=1 from=start from_us=0 trigger=button ")),
    );
    // Cancel: nothing played.
    r.click_play();
    assert!(r.has("confirm", "shown seq=2 from=start trigger=button"));
    r.click(Role::Button, confirm::CANCEL);
    r.until_line("confirm", "answered seq=2 answer=cancel dont_ask=false");
    assert!(!r.confirm_open());
    // Esc: nothing played; STOP requested with the dialog open.
    r.click_play();
    assert!(r.has("confirm", "shown seq=3 from=start trigger=button"));
    r.key(Key::Escape, Modifiers::NONE);
    r.until_line("confirm", "answered seq=3 answer=esc dont_ask=false");
    assert!(
        r.kind("stop")
            .iter()
            .any(|l| l.starts_with("requested source=esc dialog=open ")),
        "{:?}",
        r.kind("stop")
    );
    for _ in 0..5 {
        r.h.step();
    }
    assert_eq!(r.starts(), 1, "only the first answer played");
    assert_eq!(
        r.kind("play")
            .iter()
            .filter(|l| l.starts_with("requested "))
            .count(),
        1
    );
    assert_eq!(
        d.text().as_deref(),
        Some("countdown_s = 0\n"),
        "nothing stored"
    );
}

/// AC 1, 6: Cmd/Ctrl+Enter opens the dialog with `trigger=shortcut` and
/// Play from cursor; Enter plays from the cursor.
#[test]
fn g48_shortcut_opens_the_dialog() {
    let d = Dir::new("shortcut");
    let mut r = rig(&d);
    r.ready_with_song();
    r.key(Key::Enter, Modifiers::COMMAND);
    assert!(r.confirm_open());
    assert!(r.has("confirm", "shown seq=1 from=cursor trigger=shortcut"));
    assert_eq!(r.starts(), 0);
    r.key(Key::Enter, Modifiers::NONE);
    r.until_line("confirm", "answered seq=1 answer=play dont_ask=false");
    r.pump("requested", 1_000, |r| {
        r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=1 from=cursor from_us=0 trigger=shortcut "))
    });
    r.until_idle();
    assert_eq!(r.starts(), 1);
}

/// AC 3, 4: "Don't ask again" + Play is stored and skips the dialog from
/// then on, also after a relaunch on the same file; the Settings reset
/// stores `false` and the next Play asks again.
#[test]
fn g48_dont_ask_again_and_reset() {
    let d = Dir::new("dontask");
    {
        let mut r = rig(&d);
        r.ready_with_song();
        r.click_play();
        r.click(Role::CheckBox, confirm::DONT_ASK);
        assert_eq!(r.checkbox(), Some(Toggled::True));
        assert!(r.confirm_open(), "a toggle does not answer");
        r.click(Role::Button, confirm::PLAY);
        r.until_line("confirm", "answered seq=1 answer=play dont_ask=true");
        r.until_line(
            "settings",
            "saved song_rail=false countdown_s=0 preview_volume=80 skip_ready_confirm=true",
        );
        assert_eq!(
            d.text().as_deref(),
            Some("countdown_s = 0\nskip_ready_confirm = true\n")
        );
        r.until_idle();
        // The next Play: no dialog, played at once.
        r.click_play();
        assert!(!r.confirm_open());
        assert!(r.has("confirm", "skipped from=start trigger=button"));
        r.until_idle();
        assert_eq!(r.starts(), 2);
    }
    let mut r = rig(&d);
    assert!(r.has(
        "settings",
        "loaded song_rail=false countdown_s=0 preview_volume=80 skip_ready_confirm=true"
    ));
    r.ready_with_song();
    r.click_play();
    assert!(!r.confirm_open(), "still skipped after a relaunch");
    assert!(r.has("confirm", "skipped from=start trigger=button"));
    r.until_idle();
    // Story 6.7: the finished play's end card closes first (it stays under
    // Settings, and its Close would share the modal's Close label).
    r.click(Role::Button, ocb_app::endcard::CLOSE);
    assert!(r.h.state().end_card_view().is_none());
    // The Settings reset.
    r.click(Role::Button, status_strip::SETTINGS);
    assert!(r.h.state().settings_open());
    assert!(r.h.query_by_label(settings_modal::READY_SKIPPED).is_some());
    r.click(Role::Button, settings_modal::RESET_CONFIRM);
    r.until_line(
        "settings",
        "saved song_rail=false countdown_s=0 preview_volume=80 skip_ready_confirm=false",
    );
    assert_eq!(
        d.text().as_deref(),
        Some("countdown_s = 0\nskip_ready_confirm = false\n")
    );
    assert!(r.h.query_by_label(settings_modal::READY_ASKED).is_some());
    r.click(Role::Button, settings_modal::CLOSE);
    assert!(!r.h.state().settings_open());
    r.click_play();
    assert!(r.confirm_open(), "asked again");
    assert!(r.has("confirm", "shown seq=1 from=start trigger=button"));
    assert!(!r.h.state().ui_settings().skip_ready_confirm);
}

/// AC 3: ticked then Cancel or Esc: nothing stored, the next Play asks,
/// and the box starts unticked again.
#[test]
fn g48_tick_and_cancel_is_not_stored() {
    let d = Dir::new("tickcancel");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    r.click(Role::CheckBox, confirm::DONT_ASK);
    r.click(Role::Button, confirm::CANCEL);
    r.until_line("confirm", "answered seq=1 answer=cancel dont_ask=false");
    r.click_play();
    assert!(r.confirm_open());
    assert_eq!(r.checkbox(), Some(Toggled::False), "unticked on every open");
    r.click(Role::CheckBox, confirm::DONT_ASK);
    r.key(Key::Escape, Modifiers::NONE);
    r.until_line("confirm", "answered seq=2 answer=esc dont_ask=false");
    for _ in 0..5 {
        r.h.step();
    }
    assert!(r.kind("settings").iter().all(|l| !l.starts_with("saved ")));
    assert_eq!(d.text().as_deref(), Some("countdown_s = 0\n"), "unchanged");
    assert!(!r.h.state().ui_settings().skip_ready_confirm);
    assert_eq!(r.starts(), 0);
}

/// AC 5 (keyboard contract): Space on the focused checkbox never toggles
/// it; Enter does, without answering.
#[test]
fn g48_space_never_toggles() {
    let d = Dir::new("space");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    r.h.get_by_role_and_label(Role::CheckBox, confirm::DONT_ASK)
        .focus();
    r.h.step();
    r.h.step();
    r.key(Key::Space, Modifiers::NONE);
    assert_eq!(r.checkbox(), Some(Toggled::False), "Space does nothing");
    assert!(r.confirm_open());
    r.key(Key::Enter, Modifiers::NONE);
    assert_eq!(r.checkbox(), Some(Toggled::True), "Enter toggles");
    assert!(r.confirm_open(), "and does not answer");
}

/// AC 2: a guard that appears while the dialog is open (STATUS
/// `console_ready` 0) refuses the Play answer with its line; nothing sent.
#[test]
fn g48_guard_while_open_refuses_the_answer() {
    use ocb_app::gating::Block;
    let d = Dir::new("guard");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    assert!(r.confirm_open());
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("the Switch not ready", 1_000, |r| {
        r.h.state().gate().play == Some(Block::SwitchNotReady)
    });
    assert!(r.confirm_open(), "the dialog stays open (D9)");
    r.key(Key::Enter, Modifiers::NONE);
    r.until_line("confirm", "answered seq=1 answer=play dont_ask=false");
    r.until_line("play", "refused reason=blocked from=start trigger=button");
    assert_eq!(r.starts(), 0);
    assert_eq!(r.h.state().playback(), Playback::Idle);
}
