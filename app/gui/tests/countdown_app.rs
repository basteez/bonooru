//! G.51 (Story 6.4 AC 1–8): the countdown in the real app on a fake worker
//! thread (an `ocb-sim` controller behind a fake bridge, as G.44/G.48),
//! with the fake UI clock, the fake audio backend and the settings file in
//! a temp dir. A confirmed Play counts `countdown_s`…1 with a tick each and
//! sends nothing until it runs out; then the Play goes with the timeline's
//! own lead. STOP is live and the gamepad and the song panel are locked
//! meanwhile. Esc, the STOP button, a link drop, the port going and a
//! dialog cancel it (no START). `countdown_s = 0` plays at once. The UI
//! clock moves only in small steps after a fresh STATUS (so the LEDs never
//! see a stale link, E4-A4); every other wait is a bounded poll on log
//! lines and app state. Never the real backend, device, settings or log
//! (G.13).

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
use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::app::{App, Mode};
use ocb_app::play::{PLAY_START_LABEL, Playback};
use ocb_app::song::EXAMPLES;
use ocb_app::ui::{bottom_bar, confirm, settings_modal, song_panel, status_strip, theme};
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::protocol::Mode as CtrlMode;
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
/// The UI clock's step: well under the LEDs' 150 ms STATUS staleness.
const UI_STEP_US: u64 = 20_000;

/// One rig at a time (as G.44/G.48).
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A fresh temp dir holding `settings.toml` with `text`, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str, text: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ocb-g51-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("settings.toml"), text).unwrap();
        Self(d)
    }

    fn settings(&self) -> PathBuf {
        self.0.join("settings.toml")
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
    ui: TestClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    audio: FakeControl,
    _logger: Logger,
    _serial: std::sync::MutexGuard<'static, ()>,
}

fn rig(d: &Dir) -> Rig {
    rig_w(d, 1280.0)
}

/// [`rig`] on a window `w` pt wide (800 high).
fn rig_w(d: &Dir, w: f32) -> Rig {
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
    let (c, b, u) = (clock.clone(), backend.clone(), ui.clone());
    let mut slot = Some(b);
    let mut h = Harness::builder()
        .with_size(vec2(w, 800.0))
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
                .ui_clock(u.ui_clock())
                .led_log(log.clone())
                .audio_backend(audio.backend())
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
        audio: fake_audio,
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

    /// Moves the worker clock `tick` per frame until `f` holds on the app
    /// (the UI clock stands still).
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

    /// Moves both clocks forward by `us` in [`UI_STEP_US`] steps: the
    /// worker's first, then, once the app holds a STATUS at most 100 ms old
    /// on the worker clock, the UI's, then one frame. The LEDs (150 ms
    /// staleness) never see a stale link from the test's own clock steps.
    /// While no such STATUS has come, the worker clock moves on 1 ms per
    /// try (the next STATUS is due on the fake clock: waiting in real time
    /// alone could wait for ever, macOS CI 2026-12-02).
    fn advance_ui(&mut self, us: u64) {
        use ocb_services::worker::Clock as _;
        let mut left = us;
        while left > 0 {
            let d = left.min(UI_STEP_US);
            self.clock.advance(d);
            self.catch_up();
            let start = Instant::now();
            let mut tries = 0u32;
            loop {
                self.h.step();
                let now = self.clock.now_us();
                let fresh = self
                    .h
                    .state()
                    .link_snapshot()
                    .and_then(|s| s.status)
                    .is_some_and(|(_, rx)| rx + 100_000 >= now);
                if fresh {
                    break;
                }
                if start.elapsed() >= LIMIT {
                    let snap = self.h.state().link_snapshot().map(|s| {
                        (
                            s.now_us,
                            s.phase,
                            s.status.map(|(v, rx)| (v.link_ok, v.console_ready, rx)),
                        )
                    });
                    let lines = self.all_now();
                    let tail = &lines[lines.len().saturating_sub(40)..];
                    panic!(
                        "no fresh STATUS: now {now}, snapshot {snap:?}\n{}",
                        tail.join("\n")
                    );
                }
                tries += 1;
                if tries > 5 {
                    self.clock.advance(1_000);
                    self.catch_up();
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            self.ui.advance_us(d);
            self.h.step();
            left -= d;
        }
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

    fn ready_with_song(&mut self) {
        self.until_ready();
        self.h.get_by_label(EXAMPLES[0].title).click();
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

    fn starts(&self) -> Vec<u32> {
        self.ctrl(|c| c.log().starts.clone())
    }

    fn until_idle(&mut self) {
        self.pump("idle", TICK_US, |r| {
            r.h.state().playback() == Playback::Idle && r.ctrl(|c| c.mode() == CtrlMode::Idle)
        });
    }

    fn shapes(&self) -> Vec<common::Flat> {
        common::shapes_flat(&self.h.output().shapes)
    }

    /// The texts drawn in the last frame.
    fn drawn_texts(&self) -> Vec<String> {
        common::texts(&self.shapes())
            .into_iter()
            .map(|(t, _, _)| t)
            .collect()
    }

    /// STOP is drawn with the live look (an ember fill over its rect).
    fn stop_live(&self) -> bool {
        let bar = ocb_app::ui::layout::regions(self.h.ctx.content_rect()).bottom;
        let stop = bottom_bar::layout(bar, bottom_bar::stop_width(&self.h.ctx)).stop;
        self.shapes().iter().any(|f| match &f.shape {
            Shape::Rect(r) => r.fill == theme::EMBER && common::rect_eq(r.rect, stop, 0.5),
            _ => false,
        })
    }

    /// The veil is drawn over the note-view card.
    fn veil_drawn(&self) -> bool {
        let card = ocb_app::ui::layout::regions(self.h.ctx.content_rect()).note_card;
        self.shapes().iter().any(|f| match &f.shape {
            Shape::Rect(r) => r.fill == theme::VEIL && common::rect_eq(r.rect, card, 0.5),
            _ => false,
        })
    }

    /// Waits (bounded) until the fake audio output has started `n` plays
    /// (the audio thread counts them on its own time, E4-A4), then checks
    /// it is exactly `n`.
    fn until_plays(&self, n: u32) {
        let start = Instant::now();
        while self.audio.plays() < n {
            assert!(start.elapsed() < LIMIT, "{n} ticks not played");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(self.audio.plays(), n, "exactly {n} ticks");
    }

    fn lead_us(&self) -> u32 {
        self.h.state().song().unwrap().compiled.timeline.lead_us
    }

    fn requested(&self) -> Vec<String> {
        self.kind("play")
            .into_iter()
            .filter(|l| l.starts_with("requested "))
            .collect()
    }
}

/// AC 1–4, 7: a confirmed Play counts 3·2·1 with a tick each, sends
/// nothing meanwhile (STOP live, gamepad blocked, song panel and preview
/// locked, the veil and the sub-line drawn), then plays with the
/// timeline's own lead; the locks lift at the end.
#[test]
fn g51_countdown_then_play() {
    let d = Dir::new("play", "countdown_s = 3\nskip_ready_confirm = true\n");
    let mut r = rig(&d);
    r.ready_with_song();
    let lead = r.lead_us();
    assert!(!r.stop_live(), "idle look before");
    r.click_play();
    assert!(r.has("confirm", "skipped from=start trigger=button"));
    assert!(r.has(
        "countdown",
        "start seq=1 from=start trigger=button seconds=3 from_us=0"
    ));
    r.h.step();
    assert!(r.has("countdown", "tick seq=1 n=3 sound=queued"));
    r.until_plays(1);
    assert_eq!(r.h.state().countdown(), Some((1, 3)));
    assert!(r.h.state().busy());
    assert_eq!(r.h.state().playback(), Playback::Idle, "nothing sent");
    assert!(r.requested().is_empty());
    assert!(r.stop_live(), "STOP live");
    assert!(r.veil_drawn(), "the veil");
    let texts = r.drawn_texts();
    assert!(texts.iter().any(|t| t == "3"), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t == "Starting from 0:00 \u{b7} hands off the controller"),
        "{texts:?}"
    );
    // The gamepad is blocked (`playing`).
    assert!(
        r.kind("gate")
            .last()
            .is_some_and(|l| l.contains("gamepad_reason=playing")),
        "{:?}",
        r.kind("gate")
    );
    // The song panel is locked: a tempo click changes nothing.
    let before = r.h.state().target_settings();
    r.h.get_by_label(song_panel::INCREASE_TEMPO).click();
    r.h.step();
    r.h.step();
    assert_eq!(r.h.state().target_settings(), before, "panel locked");
    // Space starts no preview.
    r.key(Key::Space, Modifiers::NONE);
    assert_eq!(r.h.state().preview(), ocb_app::preview::Preview::Idle);
    // 2, 1, then the Play.
    r.advance_ui(1_000_000);
    assert!(r.has("countdown", "tick seq=1 n=2 sound=queued"));
    assert_eq!(r.h.state().countdown(), Some((1, 2)));
    assert!(r.drawn_texts().iter().any(|t| t == "2"));
    r.advance_ui(1_000_000);
    assert!(r.has("countdown", "tick seq=1 n=1 sound=queued"));
    assert!(r.requested().is_empty(), "nothing before the end");
    assert!(r.starts().is_empty());
    r.advance_ui(1_000_000);
    r.until_line("countdown", "done seq=1");
    r.until_plays(3);
    let req = r.requested();
    assert_eq!(req.len(), 1, "{req:?}");
    assert!(
        req[0].starts_with("requested id=1 from=start from_us=0 trigger=button ")
            && req[0].ends_with(&format!(" lead_us={lead} command=queued")),
        "{req:?}"
    );
    assert!(!r.veil_drawn(), "the veil goes");
    r.until_idle();
    assert_eq!(r.starts(), vec![lead], "START with the timeline's own lead");
    r.h.step();
    assert!(!r.h.state().busy());
    assert!(!r.stop_live(), "idle look after");
    assert_eq!(r.h.state().countdown(), None);
}

/// AC 5: Esc and the STOP button cancel the countdown: no Play, no START.
#[test]
fn g51_esc_and_stop_cancel() {
    let d = Dir::new("stop", "countdown_s = 3\nskip_ready_confirm = true\n");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    r.advance_ui(1_000_000);
    assert_eq!(r.h.state().countdown(), Some((1, 2)));
    r.key(Key::Escape, Modifiers::NONE);
    assert!(r.has("countdown", "cancelled seq=1 reason=stop detail=esc"));
    assert_eq!(r.h.state().countdown(), None);
    assert!(!r.h.state().busy(), "the locks lift");
    r.advance_ui(3_000_000);
    assert!(r.requested().is_empty());
    assert!(r.kind("countdown").iter().all(|l| !l.starts_with("done ")));
    // The STOP button.
    r.click_play();
    assert!(r.has(
        "countdown",
        "start seq=2 from=start trigger=button seconds=3 from_us=0"
    ));
    r.click(Role::Button, ocb_app::stop::STOP_A11Y_NAME);
    assert!(r.has("countdown", "cancelled seq=2 reason=stop detail=button"));
    r.advance_ui(3_200_000);
    assert!(r.requested().is_empty());
    assert!(r.starts().is_empty(), "no START");
}

/// AC 6: `console_ready` dropping, the port going and a dialog opening
/// cancel the countdown with the cause logged; nothing is sent.
#[test]
fn g51_drops_cancel() {
    let d = Dir::new("drops", "countdown_s = 3\nskip_ready_confirm = true\n");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.until_line(
        "countdown",
        "cancelled seq=1 reason=blocked detail=switch_not_ready",
    );
    assert!(!r.h.state().busy());
    r.ctrl_mut(|c| c.set_console_ready(true));
    r.until_ready();
    // A dialog: the Settings modal (the gear is not locked).
    r.click_play();
    assert!(r.has(
        "countdown",
        "start seq=2 from=start trigger=button seconds=3 from_us=0"
    ));
    r.click(Role::Button, status_strip::SETTINGS);
    assert!(r.h.state().settings_open());
    assert!(r.has("countdown", "cancelled seq=2 reason=dialog detail=-"));
    r.click(Role::Button, settings_modal::CLOSE);
    assert!(!r.h.state().settings_open());
    // The port goes.
    r.click_play();
    assert!(r.has(
        "countdown",
        "start seq=3 from=start trigger=button seconds=3 from_us=0"
    ));
    {
        use ocb_services::worker::Clock as _;
        let now = r.clock.now_us();
        r.backend.state().ports[0].present = vec![(0, Some(now))];
    }
    r.pump("cancelled 3", 1_000, |r| {
        r.kind("countdown")
            .iter()
            .any(|l| l.starts_with("cancelled seq=3 "))
    });
    let line = r
        .kind("countdown")
        .into_iter()
        .find(|l| l.starts_with("cancelled seq=3 "))
        .unwrap();
    assert!(
        [
            "cancelled seq=3 reason=blocked detail=no_bridge",
            "cancelled seq=3 reason=blocked detail=bridge_not_ready",
            "cancelled seq=3 reason=blocked detail=controller_link",
        ]
        .contains(&line.as_str()),
        "{line}"
    );
    assert!(r.requested().is_empty());
    assert!(r.starts().is_empty(), "no START");
}

/// AC 1: `countdown_s = 0` plays at once (`countdown skipped`); with the
/// confirm, the countdown starts after its Play answer; Play from cursor
/// shows the cursor's time; the ruler cannot move the cursor meanwhile.
#[test]
fn g51_zero_confirm_and_cursor() {
    {
        let d = Dir::new("zero", "countdown_s = 0\nskip_ready_confirm = true\n");
        let mut r = rig(&d);
        r.ready_with_song();
        r.click_play();
        assert!(r.has("countdown", "skipped from=start trigger=button"));
        assert_eq!(r.requested().len(), 1);
        assert!(
            r.kind("countdown").iter().all(|l| !l.starts_with("tick ")),
            "no tick"
        );
        r.until_idle();
    }
    let d = Dir::new("confirm", "countdown_s = 2\n");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    assert!(r.has("confirm", "shown seq=1 from=start trigger=button"));
    assert!(r.kind("countdown").is_empty(), "not before the answer");
    r.click(Role::Button, confirm::PLAY);
    assert!(r.has(
        "countdown",
        "start seq=1 from=start trigger=button seconds=2 from_us=0"
    ));
    r.key(Key::Escape, Modifiers::NONE);
    assert!(r.has("countdown", "cancelled seq=1 reason=stop detail=esc"));
    // Play from cursor (Cmd+Enter), answered with Enter.
    let c = set_cursor(&mut r, 150.0);
    assert!(c > 0);
    r.key(Key::Enter, Modifiers::COMMAND);
    assert!(r.has("confirm", "shown seq=2 from=cursor trigger=shortcut"));
    r.key(Key::Enter, Modifiers::NONE);
    assert!(r.has(
        "countdown",
        &format!("start seq=2 from=cursor trigger=shortcut seconds=2 from_us={c}")
    ));
    let sub = format!(
        "Starting from {} \u{b7} hands off the controller",
        ocb_app::song::clock(c)
    );
    assert!(r.drawn_texts().contains(&sub), "{sub}");
    // The veil takes the ruler click.
    let _ = set_cursor(&mut r, 300.0);
    assert_eq!(r.h.state().cursor_us(), c, "the cursor stays");
    r.advance_ui(2_000_000);
    r.until_line("countdown", "done seq=2");
    assert!(
        r.requested()
            .iter()
            .any(|l| l.starts_with(&format!("requested id=1 from=cursor from_us={c} "))),
        "{:?}",
        r.requested()
    );
    r.until_idle();
}

/// AC 1: the countdown start re-checks the Play guards: a block that
/// appeared while the confirm was open refuses its Play answer, and no
/// countdown starts.
#[test]
fn g51_guard_at_the_answer() {
    let d = Dir::new("guard", "countdown_s = 2\n");
    let mut r = rig(&d);
    r.ready_with_song();
    r.click_play();
    assert!(r.has("confirm", "shown seq=1 from=start trigger=button"));
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("blocked", 1_000, |r| r.h.state().gate().play.is_some());
    r.key(Key::Enter, Modifiers::NONE);
    assert!(r.has("confirm", "answered seq=1 answer=play dont_ask=false"));
    assert!(r.has("play", "refused reason=blocked from=start trigger=button"));
    assert!(r.kind("countdown").is_empty(), "no countdown");
    assert!(!r.h.state().busy());
}

/// AC 4, D8: on a compact window the song panel's collapse chevron still
/// works while the countdown locks the rest of the panel.
#[test]
fn g51_chevron_while_counting() {
    let d = Dir::new("chevron", "countdown_s = 3\nskip_ready_confirm = true\n");
    let mut r = rig_w(&d, 1100.0);
    r.ready_with_song();
    r.click_play();
    assert_eq!(r.h.state().countdown(), Some((1, 3)));
    assert!(!r.h.state().rail_collapsed());
    r.click(Role::Button, ocb_app::ui::song_rail::COLLAPSE);
    assert!(r.h.state().rail_collapsed(), "collapsed while counting");
    assert_eq!(r.h.state().countdown(), Some((1, 3)), "still counting");
}

/// Clicks the Roll's ruler `dx` pt into the lanes (as G.46).
fn set_cursor(r: &mut Rig, dx: f32) -> u64 {
    use egui::{PointerButton, pos2};
    use ocb_app::ui::layout::regions;
    use ocb_app::ui::{note_view, roll};
    let card = regions(r.h.ctx.content_rect()).note_card;
    let body = egui::Rect::from_min_max(
        pos2(card.left(), note_view::header_rect(card).bottom()),
        card.max,
    );
    let lay = roll::layout(body, 19, roll::Zones::default());
    let p = pos2(lay.lanes.left() + dx, lay.ruler.center().y);
    r.h.event(Event::PointerMoved(p));
    r.h.step();
    for pressed in [true, false] {
        r.h.event(Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        r.h.step();
    }
    r.h.step();
    r.h.state().cursor_us()
}

/// AC 8 (E4-A5; a declared E5-A3 alternative as G.44: kittest always runs
/// `ui`, a hidden window cannot be emulated): the countdown advances only
/// in `countdown_drain`, called once, from `logic`; the Play after it is
/// sent from there. AC 7: the copy passes the banned-words check and
/// `countdown.rs` has no egui.
#[test]
fn g51_logic_only_and_copy() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
    )
    .unwrap();
    let code = common::code_only(&src);
    let calls: Vec<usize> = code
        .match_indices("self.countdown_drain(")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(calls.len(), 1, "one call");
    let logic = code.find("fn logic(").unwrap();
    let ui = code.find("fn ui(").unwrap();
    assert!(logic < calls[0] && calls[0] < ui, "called from logic");
    assert_eq!(code.matches("countdown::done_line(").count(), 1);
    let drain = code.find("fn countdown_drain(").unwrap();
    let done = code.find("countdown::done_line(").unwrap();
    let next_fn = code[drain + 1..].find("\n    fn ").unwrap() + drain + 1;
    assert!(
        drain < done && done < next_fn,
        "the fire is in countdown_drain"
    );
    for s in ocb_app::countdown::COPY {
        assert_eq!(ocb_app::leds::banned_word(s), None, "{s}");
    }
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/countdown.rs"),
    )
    .unwrap();
    assert!(src.contains("pub struct Countdown"), "the right file");
    let code = common::code_only(&src);
    let hits: Vec<&str> = code
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| matches!(*w, "egui" | "eframe" | "epaint" | "egui_kittest"))
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
}
