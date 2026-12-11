//! G.54 (Story 6.5 AC 1–7): the playing state in the real app on a fake
//! worker thread (an `ocb-sim` controller behind a fake bridge), the fake
//! UI clock and the fake audio backend: the playhead from the play's own
//! STATUS stamp (0 during the lead, interpolated, capped, never another
//! play's), the live gamepad view against the timeline, the Roll following
//! the playhead, the settle after STOP (by ACK and by timeout), the gear,
//! drop and Cmd/Ctrl+O locks, and the E4-A5 source rule. The temp settings
//! skip the confirm and the countdown (G.48, G.51 test them). Waits move the
//! fake clocks and are bounded (E4-A4); positions are checked against the
//! app's own snapshot and the formula, never wall time.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use common::{TestClock, Wake};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::live::{self, LIVE_HOLD_US};
use ocb_app::play::{PLAY_START_LABEL, Playback};
use ocb_app::song::EXAMPLES;
use ocb_app::ui::gamepad;
use ocb_app::ui::layout::regions;
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::pipeline::TimedState;
use ocb_core::protocol::{Mode as CtrlMode, NEUTRAL};
use ocb_services::log::{LogHandle, Logger, MemorySink};
use ocb_services::settings::Store;
use ocb_services::sim::{Device, FakeBackend, FakePort};
use ocb_services::worker::FakeClock;
use ocb_sim::{ControllerConfig, FakeController};

const CU: &str = "/dev/cu.usbmodem2101";
const SERIAL: &str = "53032847189C2E9C";
const LIMIT: Duration = Duration::from_secs(90);
const TICK_US: u64 = 25_000;
const W: f32 = 1280.0;
const H: f32 = 800.0;

#[derive(Debug, Default)]
struct HoldPicker {
    held: Arc<std::sync::Mutex<usize>>,
    replies: Vec<std::sync::mpsc::SyncSender<ocb_app::loader::Picked>>,
}

impl ocb_app::loader::FilePicker for HoldPicker {
    fn open(
        &mut self,
        _: &eframe::Frame,
        reply: std::sync::mpsc::SyncSender<ocb_app::loader::Picked>,
        _: Box<dyn Fn() + Send>,
    ) {
        *self.held.lock().unwrap() += 1;
        self.replies.push(reply);
    }
}

#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not read here".to_owned())
    }
}

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct SettingsDir(std::path::PathBuf);

impl Drop for SettingsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    h: Harness<'static, App>,
    clock: FakeClock,
    ui: TestClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    picks: Arc<std::sync::Mutex<usize>>,
    /// Snapshots the worker has published.
    published: Arc<AtomicU64>,
    _audio: FakeControl,
    _logger: Logger,
    _settings: SettingsDir,
    _serial: std::sync::MutexGuard<'static, ()>,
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
    let audio = FakeControl::new();
    let audio_b = audio.clone();
    let dir = std::env::temp_dir().join(format!("ocb-live-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = dir.join("settings.toml");
    std::fs::write(&store, "countdown_s = 0\nskip_ready_confirm = true\n").unwrap();
    let picker = HoldPicker::default();
    let picks = Arc::clone(&picker.held);
    let mut picker = Some(picker);
    let published = Arc::new(AtomicU64::new(0));
    let pub_w = Arc::clone(&published);
    let (c, b, u) = (clock.clone(), backend.clone(), ui.clone());
    let mut slot = Some(b);
    let mut h = Harness::builder()
        .with_size(vec2(W, H))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            let handle = common::fake_worker_logged(
                &cc.egui_ctx,
                slot.take().unwrap(),
                c.clone(),
                Arc::clone(&pub_w),
                Wake::App,
                log.clone(),
            );
            App::with_link(cc, Mode::Main, handle)
                .ui_clock(u.ui_clock())
                .led_log(log.clone())
                .audio_backend(audio_b.backend())
                .file_picker(Box::new(picker.take().unwrap()))
                .settings_store(Store::at(store.clone()))
        });
    h.step();
    Rig {
        h,
        clock,
        ui,
        backend,
        sink,
        log: app_log,
        picks,
        published,
        _audio: audio,
        _logger: logger,
        _settings: SettingsDir(dir),
        _serial: serial,
    }
}

impl Rig {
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

    /// Moves the worker clock `tick` per frame until `f` holds (bounded).
    fn pump(&mut self, what: &str, tick: u64, mut f: impl FnMut(&mut Self) -> bool) {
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

    fn ctrl_mut(&self, f: impl FnOnce(&mut FakeController)) {
        let mut st = self.backend.state();
        match &mut st.ports[0].device {
            Device::Controller(c) => f(c),
            Device::Silent => panic!("no controller"),
        }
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

    fn click_play(&mut self) {
        self.h
            .get_by_role_and_label(Role::Button, PLAY_START_LABEL)
            .click();
        self.h.step();
    }

    fn esc(&mut self) {
        self.h.event(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        self.h.event(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        self.h.step();
    }

    fn timeline(&self) -> Vec<TimedState> {
        self.h
            .state()
            .song()
            .unwrap()
            .compiled
            .timeline
            .events
            .clone()
    }

    /// The active play's stamp in the app's snapshot, if it names `id`.
    fn stamp(&self, id: u64) -> Option<ocb_services::stream::PlayClock> {
        self.h
            .state()
            .link_snapshot()
            .and_then(|s| s.play.active)
            .filter(|a| a.id == id)
            .and_then(|a| a.clock)
    }

    /// A frame, then `us` of UI clock and a frame, both on the same
    /// snapshot (retried, bounded): `check(t before, t after, stamp now_us
    /// + LIVE_HOLD_US)`.
    fn ui_step_on_same_snapshot(&mut self, us: u64, check: impl Fn(u64, u64, u64)) {
        for _ in 0..200 {
            self.h.step();
            let snap = Arc::clone(self.h.state().link_snapshot().unwrap());
            let Some(c) = snap.play.active.and_then(|a| a.clock) else {
                continue;
            };
            let base = self.h.state().play_view().unwrap().1;
            self.ui.advance_us(us);
            self.h.step();
            if Arc::ptr_eq(&snap, self.h.state().link_snapshot().unwrap()) {
                let t = self.h.state().play_view().unwrap().1;
                check(base, t, u64::from(c.now_us) + LIVE_HOLD_US);
                return;
            }
        }
        panic!("no two frames on one snapshot");
    }

    /// Cuts the controller off (its replies too) from now on.
    fn mute(&self) {
        use ocb_services::worker::Clock as _;
        let now = self.clock.now_us();
        self.backend.state().ports[0].mutes.push((now, None));
    }

    /// Ends the open mute now.
    fn unmute(&self) {
        use ocb_services::worker::Clock as _;
        let now = self.clock.now_us();
        let mut st = self.backend.state();
        let open = st.ports[0].mutes.iter_mut().rev().find(|w| w.1.is_none());
        assert!(open.is_some(), "no open mute");
        if let Some(m) = open {
            m.1 = Some(now);
        }
    }

    fn has_label(&self, label: &str) -> bool {
        self.h.query_by_role_and_label(Role::Label, label).is_some()
    }

    fn gear_enabled(&self) -> bool {
        let n = self.h.get_by_role_and_label(Role::Button, "Settings");
        !n.accesskit_node().is_disabled()
    }

    fn until_idle(&mut self) {
        self.pump("idle", TICK_US, |r| {
            r.h.state().playback() == Playback::Idle
        });
    }
}

fn note_card() -> Rect {
    regions(Rect::from_min_size(Pos2::ZERO, vec2(W, H))).note_card
}

/// AC 1, 2, 4, 7: during the lead nothing moves; once the play's own stamp
/// says PLAYING the time is the stamp's `now_us` plus its age (capped at
/// 150 ms), the playhead is `song_us(t)`, the live view shows the timeline
/// at `t`; the UI clock alone moves it on, up to the cap.
#[test]
fn g54_playhead_and_live_view_follow_the_stamp() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    let events = r.timeline();
    r.click_play();
    // The Play is acted on after the panel was drawn: the live view shows
    // from the next frame.
    r.h.step();
    // Before any stamp: t = 0, the playhead at the start, nothing lit.
    let view = r.h.state().play_view().expect("a run");
    assert_eq!(view.0, 1);
    assert_eq!((view.1, view.2, view.3), (0, 0, NEUTRAL));
    assert!(r.has_label(live::CHIP_LOCKED), "the locked chip");
    assert!(r.has_label("Now: nothing"), "nothing lit");
    // A stamp with a running clock.
    r.pump("a stamp past the lead", TICK_US, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 1 })
            && r.stamp(1).is_some_and(|c| c.now_us > 100_000)
    });
    r.h.step();
    let snap = Arc::clone(r.h.state().link_snapshot().unwrap());
    let c = snap.play.active.unwrap().clock.unwrap();
    let (_, t, us, state) = r.h.state().play_view().unwrap();
    let want = u64::from(c.now_us) + snap.now_us.saturating_sub(c.rx_us).min(LIVE_HOLD_US);
    assert_eq!(t, want, "t from the stamp");
    let offset = u64::from(ocb_core::pipeline::song_offset_us(
        r.h.state().mapping_profile(),
    ));
    assert_eq!(us, t - offset, "the song position");
    assert_eq!(state, live::state_at(&events, t), "the timeline at t");
    let spoken = gamepad::now_spoken(&state, live::pitch_at(&events, t));
    assert!(r.has_label(&spoken), "the Now line: {spoken}");
    // The UI clock alone moves it on, up to the cap: checked on a pair of
    // frames that share one snapshot (retried until one does; review
    // 2026-12-03: never skipped).
    r.ui_step_on_same_snapshot(20_000, |base, t, cap| {
        assert_eq!(t, (base + 20_000).min(cap), "the UI clock moves t");
    });
    r.ui_step_on_same_snapshot(1_000_000, |_, t, cap| {
        assert_eq!(t, cap, "capped");
    });
    let play = r.kind("play");
    assert!(
        play.iter()
            .any(|l| l.starts_with("clock id=1 now_us=") && l.ends_with(&format!("port={CU}"))),
        "{play:?}"
    );
}

/// AC 3: zoomed in, the Roll pages forward while the playhead passes.
#[test]
fn g54_roll_follows_the_playhead() {
    let mut r = rig();
    r.until_ready();
    r.load_example(1);
    let card = note_card();
    r.h.event(Event::PointerMoved(card.center()));
    r.h.event(Event::Zoom(8.0));
    r.h.step();
    r.h.step();
    let zoomed = r.h.state().roll_view();
    assert!(zoomed.px_per_s > 100.0, "zoomed in: {zoomed:?}");
    r.h.event(Event::PointerMoved(Pos2::new(5.0, 5.0)));
    r.h.step();
    let start = r.h.state().roll_view().start_us;
    r.click_play();
    let mut moved = false;
    r.pump("the Roll paged", TICK_US, |r| {
        moved = r.h.state().roll_view().start_us > start + 500_000;
        moved || r.h.state().playback() == Playback::Idle
    });
    assert!(moved, "the view never followed the playhead");
    let (_, _, us, _) = r.h.state().play_view().unwrap();
    let v = r.h.state().roll_view();
    assert!(us >= v.start_us, "the playhead is in view");
}

/// AC 6 (6.1 L8): Esc mid-piece settles until the STOP's ACK (busy all the
/// while), then `play settled … by=ack` before `play idle`.
#[test]
fn g54_settles_until_the_stop_ack() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    // Mid-note: the timeline holds a button at the shown time.
    r.pump("a note held", TICK_US, |r| {
        r.stamp(1).is_some() && r.h.state().play_view().is_some_and(|v| v.3.buttons != 0)
    });
    // The controller's ACK is held back until the app is seen settling
    // (review 2026-12-03: the end and the ACK could land between two app
    // frames on a slow runner), then released.
    r.mute();
    r.esc();
    r.pump("settling", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Settling { id: 1 })
    });
    assert!(r.h.state().busy(), "busy while settling");
    assert!(r.h.state().gate().play.is_some(), "Play gated");
    // Live view after STOP: nothing lit (the controller is neutral), the
    // playhead held at a time the timeline holds a note.
    r.h.step();
    assert_ne!(
        r.h.state().play_view().unwrap().3.buttons,
        0,
        "held at a note (the check below is not vacuous)"
    );
    assert!(r.has_label("Now: nothing"), "nothing lit after STOP");
    r.unmute();
    r.pump("idle", 1_000, |r| r.h.state().playback() == Playback::Idle);
    let play = r.kind("play");
    let settled = play
        .iter()
        .position(|l| l.starts_with("settled id=1 after_us=") && l.ends_with(" by=ack"))
        .unwrap_or(usize::MAX);
    let idle = play
        .iter()
        .position(|l| l == "idle id=1 reason=stopped detail=-")
        .unwrap_or(usize::MAX);
    assert!(settled < idle && idle < play.len(), "{play:?}");
    assert!(r.h.state().play_view().is_none(), "the run dropped at idle");
    assert!(r.gear_enabled(), "the gear back");
}

/// H.48 triage: an end first seen after the STOP's ACK (no frame in
/// between) still logs `play settled id=… after_us=0 by=ack` before
/// `play idle`, and never passes through `Settling`.
#[test]
fn g54_settled_logged_when_the_ack_came_first() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("playing", TICK_US, |r| r.stamp(1).is_some());
    r.esc();
    // No app frame until the worker has the ACK and has published after it
    // (every snapshot after the ACK is `Connected` and carries the end).
    let start = Instant::now();
    let acked_at = loop {
        let p = r.published.load(Ordering::SeqCst);
        if r.kind("stop").iter().any(|l| l.starts_with("acked ")) {
            break p;
        }
        assert!(start.elapsed() < LIMIT, "the STOP was never acked");
        r.clock.advance(1_000);
        r.catch_up();
        std::thread::sleep(Duration::from_millis(1));
    };
    while r.published.load(Ordering::SeqCst) <= acked_at {
        assert!(start.elapsed() < LIMIT, "no snapshot after the ACK");
        r.clock.advance(1_000);
        std::thread::sleep(Duration::from_millis(1));
    }
    r.h.step();
    assert_eq!(r.h.state().playback(), Playback::Idle, "no settle needed");
    let play = r.kind("play");
    let settled = play
        .iter()
        .position(|l| l == "settled id=1 after_us=0 by=ack")
        .unwrap_or(usize::MAX);
    let idle = play
        .iter()
        .position(|l| l == "idle id=1 reason=stopped detail=-")
        .unwrap_or(usize::MAX);
    assert!(settled < idle && idle < play.len(), "{play:?}");
}

/// H.48 triage: the port leaving mid-play (no Esc, never `Stopping`) ends
/// the play with `play settled id=1 after_us=0 by=port` before `play idle`.
#[test]
fn g54_settled_logged_when_the_port_goes_while_playing() {
    use ocb_services::worker::Clock as _;
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("playing", TICK_US, |r| r.stamp(1).is_some());
    {
        let now = r.clock.now_us();
        let mut st = r.backend.state();
        let open = st.ports[0].present.iter_mut().rev().find(|w| w.1.is_none());
        assert!(open.is_some(), "the port is not listed");
        if let Some(w) = open {
            w.1 = Some(now);
        }
    }
    let mut settled_seen = false;
    r.pump("idle", 1_000, |r| {
        settled_seen |= matches!(r.h.state().playback(), Playback::Settling { .. });
        r.h.state().playback() == Playback::Idle
    });
    assert!(!settled_seen, "never Stopping: no settle");
    let play = r.kind("play");
    let settled = play
        .iter()
        .position(|l| l == "settled id=1 after_us=0 by=port")
        .unwrap_or(usize::MAX);
    let idle = play
        .iter()
        .position(|l| l.starts_with("idle id=1 "))
        .unwrap_or(usize::MAX);
    assert!(settled < idle && idle < play.len(), "{play:?}");
}

/// AC 6: with the controller silent after Esc, the settle ends after 500 ms
/// of UI clock (`by=timeout`).
#[test]
fn g54_settle_times_out() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("playing", TICK_US, |r| r.stamp(1).is_some());
    r.mute();
    r.esc();
    r.pump("settling", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Settling { id: 1 })
    });
    r.ui.advance_us(400_000);
    r.h.step();
    assert!(matches!(
        r.h.state().playback(),
        Playback::Settling { id: 1 }
    ));
    r.ui.advance_us(100_000);
    r.h.step();
    assert_eq!(r.h.state().playback(), Playback::Idle);
    let play = r.kind("play");
    assert!(
        play.iter()
            .any(|l| l.starts_with("settled id=1 after_us=") && l.ends_with(" by=timeout")),
        "{play:?}"
    );
}

/// AC 7: a second play shows its own start until its own stamp, never the
/// first play's position.
#[test]
fn g54_second_play_never_uses_the_first_stamp() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("play 1 running", TICK_US, |r| {
        r.h.state().play_view().is_some_and(|v| v.1 > 300_000)
    });
    r.esc();
    r.until_idle();
    r.pump("STOP acked", 1_000, |r| {
        r.h.state()
            .link_snapshot()
            .is_some_and(|s| s.phase == Phase::Connected)
            && r.h.state().gate().play.is_none()
    });
    r.click_play();
    let mut frames = 0;
    r.pump("play 2's stamp", TICK_US, |r| {
        let v = r.h.state().play_view().expect("play 2's run");
        assert_eq!(v.0, 2);
        if r.stamp(2).is_none() {
            assert_eq!(v.1, 0, "no stamp of play 2 yet: t = 0");
            assert_eq!(v.2, 0, "play 2's own start");
            frames += 1;
        }
        r.stamp(2).is_some_and(|c| c.now_us > 0)
    });
    assert!(frames > 0, "play 2 was seen before its stamp");
}

/// AC 5: while playing the gear is disabled with its description, a drop
/// and Cmd/Ctrl+O do nothing (`play locked` lines); after the play they
/// work again.
#[test]
fn g54_locks_while_playing() {
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    assert!(r.gear_enabled());
    r.click_play();
    r.pump("playing", TICK_US, |r| r.stamp(1).is_some());
    assert!(!r.gear_enabled(), "gear disabled");
    let gear = r.h.get_by_role_and_label(Role::Button, "Settings");
    assert_eq!(
        gear.accesskit_node().description().as_deref(),
        Some(live::SETTINGS_OFF_PLAYING)
    );
    gear.click();
    r.h.step();
    assert!(!r.h.state().settings_open(), "Settings stayed closed");
    let title = r.h.state().song().unwrap().display_name().to_owned();
    let other = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../examples")
        .join(EXAMPLES[2].file);
    r.h.input_mut()
        .dropped_files
        .push(Arc::new(Dropped(other.clone())));
    r.h.step();
    r.h.step();
    assert!(!r.h.state().loading(), "the drop loaded nothing");
    assert_eq!(r.h.state().song().unwrap().display_name(), title);
    for pressed in [true, false] {
        r.h.input_mut().events.push(Event::Key {
            key: Key::O,
            physical_key: Some(Key::O),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
    }
    r.h.step();
    r.h.step();
    assert_eq!(*r.picks.lock().unwrap(), 0, "no picker while playing");
    let play = r.kind("play");
    assert!(play.contains(&"locked action=drop".to_owned()), "{play:?}");
    assert!(play.contains(&"locked action=open".to_owned()), "{play:?}");
    r.esc();
    r.until_idle();
    assert!(r.gear_enabled(), "gear back");
    for pressed in [true, false] {
        r.h.input_mut().events.push(Event::Key {
            key: Key::O,
            physical_key: Some(Key::O),
            pressed,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
    }
    r.h.step();
    r.h.step();
    assert_eq!(*r.picks.lock().unwrap(), 1, "Cmd/Ctrl+O works again");
}

/// E4-A5: the settle lives in `play_drain` (called from `logic` only), and
/// `Playback::Settling` is entered nowhere else. Story 6.6 review 1 M2: a
/// worker that ends mid-settle settles it in `play_worker_gone` (reached
/// from `play_drain`) with the held end.
#[test]
fn g54_settle_lives_in_logic() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let code = common::code_only(&src);
    let drain = code.find("fn play_drain(").expect("fn play_drain");
    let drain_end = drain + code[drain..].find("\n    fn ").unwrap();
    assert_eq!(
        code.matches("Playback::Settling { id };").count(),
        1,
        "entered once"
    );
    assert!(code[drain..drain_end].contains("Playback::Settling { id };"));
    assert!(code[drain..drain_end].contains("play::settled_line("));
    let gone = code
        .find("fn play_worker_gone(")
        .expect("fn play_worker_gone");
    let gone_end = gone + code[gone..].find("\n    fn ").unwrap();
    assert!(code[gone..gone_end].contains("play::settled_line("));
    assert_eq!(code.matches("play::settled_line(").count(), 2);
}

/// AC 6: the port leaving the listing while the play settles ends the
/// settle with `by=port`.
#[test]
fn g54_settle_ends_when_the_port_goes() {
    use ocb_services::worker::Clock as _;
    let mut r = rig();
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("playing", TICK_US, |r| r.stamp(1).is_some());
    r.mute();
    r.esc();
    r.pump("settling", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Settling { id: 1 })
    });
    {
        let now = r.clock.now_us();
        let mut st = r.backend.state();
        let open = st.ports[0].present.iter_mut().rev().find(|w| w.1.is_none());
        assert!(open.is_some(), "the port is not listed");
        if let Some(w) = open {
            w.1 = Some(now);
        }
    }
    r.pump("idle", 1_000, |r| r.h.state().playback() == Playback::Idle);
    let play = r.kind("play");
    assert!(
        play.iter()
            .any(|l| l.starts_with("settled id=1 after_us=") && l.ends_with(" by=port")),
        "{play:?}"
    );
}
