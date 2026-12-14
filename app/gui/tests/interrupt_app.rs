//! G.57 (Story 6.6 AC 1–10): the interruption banner and Resume in the real
//! app on a fake worker thread (an `ocb-sim` controller behind a fake
//! bridge), the fake UI clock, a temp settings file (`countdown_s = 0` and
//! the confirm skipped unless a case needs them), a fake opener on the
//! profile thread and a temp log dir. Each interruption (the controller's
//! EVENTs, an abort with no EVENT, a reboot, the port leaving, a muted
//! controller, a semantic NAK on START, a blocked countdown, a stalled
//! worker) ends the play with its STOP and shows its banner, the cursor at
//! the resume point; Esc and a finished play show none; Resume, Dismiss and
//! Details act on the banner they were drawn with; nothing plays by itself;
//! the E4-A5 source rule. Waits move the fake clocks and are bounded
//! (E4-A4); the stall is reached by holding the worker (its backend lock)
//! while only the UI clock moves.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{TestClock, Wake};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::interruption::{self, Cause, DETAILS, Tab};
use ocb_app::play::{PLAY_CURSOR_LABEL, PLAY_START_LABEL, Playback};
use ocb_app::song::{self, EXAMPLES};
use ocb_app::ui::note_view::DISMISS;
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::protocol::consts::{MSG_START, MSG_STOP, NAK_VERSION};
use ocb_core::protocol::{EventCode, Mode as CtrlMode, NakReason};
use ocb_services::log::{LogHandle, Logger, MemorySink};
use ocb_services::profiles::{self, Opener};
use ocb_services::settings::Store;
use ocb_services::sim::{Device, FakeBackend, FakePort};
use ocb_services::worker::{Clock as _, FakeClock, PLAY_WATCHDOG_US};
use ocb_sim::{ControllerConfig, FakeController};

const CU: &str = "/dev/cu.usbmodem2101";
const SERIAL: &str = "53032847189C2E9C";
const LIMIT: Duration = Duration::from_secs(90);
const TICK_US: u64 = 25_000;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const QUICK: &str = "countdown_s = 0\nskip_ready_confirm = true\n";

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not read here".to_owned())
    }
}

struct Rig {
    h: Harness<'static, App>,
    clock: FakeClock,
    ui: TestClock,
    backend: FakeBackend,
    sink: MemorySink,
    log: LogHandle,
    opened: Arc<Mutex<Vec<PathBuf>>>,
    /// The fake opener fails (with the path in its error) while set.
    open_fails: Arc<AtomicBool>,
    log_dir: PathBuf,
    _audio: FakeControl,
    _logger: Logger,
    dir: TempDir,
    _serial: std::sync::MutexGuard<'static, ()>,
}

fn rig(settings: &str) -> Rig {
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
    let dir = std::env::temp_dir().join(format!("ocb-interrupt-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = dir.join("settings.toml");
    std::fs::write(&store, settings).unwrap();
    let profiles = dir.join("profiles");
    let log_dir = dir.join("logs");
    let opened = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::clone(&opened);
    let open_fails = Arc::new(AtomicBool::new(false));
    let fails = Arc::clone(&open_fails);
    let mut opener: Option<Opener> = Some(Box::new(move |p: &Path| {
        rec.lock().unwrap().push(p.to_path_buf());
        if fails.load(Ordering::SeqCst) {
            Err(format!("no app opens \"{}\"", p.display()))
        } else {
            Ok(())
        }
    }));
    let published = Arc::new(AtomicU64::new(0));
    let (c, b, u, ld) = (clock.clone(), backend.clone(), ui.clone(), log_dir.clone());
    let mut slot = Some(b);
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            let handle = common::fake_worker_logged(
                &cc.egui_ctx,
                slot.take().unwrap(),
                c.clone(),
                Arc::clone(&published),
                Wake::App,
                log.clone(),
            );
            App::with_link(cc, Mode::Main, handle)
                .ui_clock(u.ui_clock())
                .led_log(log.clone())
                .audio_backend(audio_b.backend())
                .settings_store(Store::at(store.clone()))
                .profile_dir(profiles.clone(), opener.take().unwrap())
                .log_dir(ld.clone())
        });
    h.step();
    Rig {
        h,
        clock,
        ui,
        backend,
        sink,
        log: app_log,
        opened,
        open_fails,
        log_dir,
        _audio: audio,
        _logger: logger,
        dir: TempDir(dir),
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

    fn has(&self, kind: &str, line: &str) -> bool {
        self.kind(kind).iter().any(|l| l == line)
    }

    /// Moves the worker clock `tick` per frame (and the UI clock by
    /// `ui_tick`) until `f` holds (bounded).
    fn pump_with(
        &mut self,
        what: &str,
        tick: u64,
        ui_tick: u64,
        mut f: impl FnMut(&mut Self) -> bool,
    ) {
        let start = Instant::now();
        while !f(self) {
            assert!(
                start.elapsed() < LIMIT,
                "{what} not reached:\n{}",
                self.all_now().join("\n")
            );
            self.clock.advance(tick);
            self.ui.advance_us(ui_tick);
            self.catch_up();
            std::thread::sleep(Duration::from_millis(1));
            self.h.step();
        }
    }

    fn pump(&mut self, what: &str, tick: u64, f: impl FnMut(&mut Self) -> bool) {
        self.pump_with(what, tick, 0, f);
    }

    fn catch_up(&self) {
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

    /// The STOP frames written to the bridge at or after `since` (worker
    /// clock µs).
    fn stop_frames_since(&self, since: u64) -> usize {
        let st = self.backend.state();
        st.writes
            .iter()
            .filter(|(t, n, _)| n == CU && *t >= since)
            .map(|(_, _, b)| {
                b.split(|&x| x == 0)
                    .filter(|f| !f.is_empty())
                    .filter(|enc| {
                        ocb_core::protocol::decode_frame(
                            ocb_core::protocol::RxSide::Controller,
                            enc,
                        )
                        .is_ok_and(|f| f.ty == MSG_STOP)
                    })
                    .count()
            })
            .sum()
    }

    fn hellos(&self) -> u32 {
        let st = self.backend.state();
        match &st.ports[0].device {
            Device::Controller(c) => c.log().hellos,
            Device::Silent => 0,
        }
    }

    /// Opens a text score (bounded wait for it).
    fn open_text(&mut self, name: &str, text: &str) {
        // The rig's temp dir, removed with the rig (review 2 N6).
        let path = self.dir.0.join(name);
        std::fs::write(&path, text).unwrap();
        self.h.state_mut().open_path(path);
        self.pump("the file", 1_000, |r| {
            r.h.state()
                .song()
                .is_some_and(|s| s.file == name && !r.h.state().loading())
        });
        self.h.step();
    }

    /// Clicks the Roll's ruler `dx` pt into the lanes (as G.46): returns
    /// the cursor.
    fn ruler(&mut self, dx: f32) -> u64 {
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

    fn stops(&self) -> usize {
        let st = self.backend.state();
        match &st.ports[0].device {
            Device::Controller(c) => c.log().stops as usize,
            Device::Silent => 0,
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
        self.h.step();
    }

    fn esc(&mut self) {
        for pressed in [true, false] {
            self.h.event(Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        self.h.step();
    }

    /// Ready, example 0 loaded, Play from start, then playing well into
    /// the song (past its second note): returns the last song position
    /// shown.
    fn playing_into_the_song(&mut self) -> u64 {
        self.until_ready();
        self.load_example(0);
        self.click_play();
        let mut last = 0;
        self.pump("well into the song", TICK_US, |r| {
            if let Some(v) = r.h.state().play_view() {
                last = v.2;
            }
            matches!(r.h.state().playback(), Playback::Playing { id: 1 }) && last > 1_500_000
        });
        last
    }

    /// Until the play is idle and a banner is up (both clocks move: a
    /// settle without an ACK ends on the UI clock).
    fn until_banner(&mut self) {
        self.pump_with("the banner", 1_000, 1_000, |r| {
            r.h.state().playback() == Playback::Idle && r.h.state().banner_view().is_some()
        });
        self.h.step();
    }

    fn banner(&self) -> (u64, Tab, String, Option<Cause>) {
        let b = self.h.state().banner_view().expect("a banner");
        (
            b.seq,
            b.kind.tab(),
            b.kind.text().to_owned(),
            b.kind.cause(),
        )
    }

    fn resume_label(&self) -> String {
        format!(
            "{}{}",
            interruption::RESUME_PREFIX,
            song::clock(song::play_start_us(
                self.h.state().song().unwrap(),
                self.h.state().cursor_us()
            ))
        )
    }

    fn resume_enabled(&self) -> Option<bool> {
        self.h
            .query_by_role_and_label(Role::Button, &self.resume_label())
            .map(|n| !n.accesskit_node().is_disabled())
    }

    /// The banner's cursor rule (AC 7): the cursor is a resume point at or
    /// after the one of the last position seen (the stop point is never
    /// before it), never past it by more than the playhead's hold, and the
    /// `song cursor … source=play` line names it.
    fn check_cursor(&self, last_seen: u64) -> u64 {
        let s = self.h.state().song().unwrap();
        let at = self.h.state().cursor_us();
        assert_eq!(song::resume_point(s, 0, at), at, "a note start or 0");
        assert!(
            at >= song::resume_point(s, 0, last_seen),
            "{at} {last_seen}"
        );
        assert!(at <= last_seen + 1_000_000, "{at} {last_seen}");
        assert!(at > 0, "the song was reached");
        assert!(
            self.has("song", &format!("cursor us={at} source=play")),
            "{:?}",
            self.kind("song")
        );
        at
    }
}

/// AC 1, 4–7, 10: each controller-side interruption mid-play: the STOP
/// goes out (the controller saw it), the `play idle` detail names the
/// cause, the banner shows "Playback stopped" with the exact text and the
/// stop time, the cursor at the resume point.
#[test]
fn g57_controller_interruptions_show_their_banner() {
    type Act = fn(&mut FakeController);
    let cases: [(&str, Act, &str, Cause); 6] = [
        (
            "underrun",
            |c| c.inject_event(EventCode::Underrun.to_u8()),
            "abandoned detail=ControllerAborted { event: Some(Underrun) }",
            Cause::Underrun,
        ),
        (
            "late",
            |c| c.inject_event(EventCode::Late.to_u8()),
            "abandoned detail=ControllerAborted { event: Some(Late) }",
            Cause::Late,
        ),
        (
            "usb",
            |c| c.inject_event(EventCode::UsbSuspended.to_u8()),
            "abandoned detail=ControllerAborted { event: Some(UsbSuspended) }",
            Cause::UsbSuspended,
        ),
        (
            "link",
            |c| c.inject_event(EventCode::LinkLost.to_u8()),
            "abandoned detail=LinkLost",
            Cause::LinkLost,
        ),
        (
            "abort",
            |c| c.force_abort(None),
            "abandoned detail=ControllerAborted { event: None }",
            Cause::ControllerStopped,
        ),
        (
            // A freshly booted controller; the app's next frame gets NAK
            // VERSION (modelled by the controller sending it, as G.14).
            "reboot",
            |c| {
                c.reboot();
                c.inject_raw_nak(NAK_VERSION, 0, 0);
            },
            "abandoned detail=ControllerRebooted",
            Cause::ControllerRestarted,
        ),
    ];
    for (name, act, detail, cause) in cases {
        let mut r = rig(QUICK);
        let last = r.playing_into_the_song();
        let stops = r.stops();
        let hellos = r.hellos();
        r.ctrl_mut(act);
        r.until_banner();
        let at = r.check_cursor(last);
        let (seq, tab, text, got) = r.banner();
        assert_eq!(got, Some(cause), "{name}");
        assert_eq!(tab, Tab::Stopped, "{name}");
        assert_eq!(text, interruption::text(cause, Tab::Stopped, at), "{name}");
        assert!(
            r.has("play", &format!("idle id=1 reason={detail}")),
            "{name}"
        );
        assert!(
            r.has(
                "banner",
                &format!(
                    "shown seq={seq} kind=play tab=stopped cause={} play_id=1 countdown_seq=- at_us={at}",
                    cause.as_str()
                )
            ),
            "{name}: {:?}",
            r.kind("banner")
        );
        if name == "reboot" {
            // A rebooted controller has no latch; the session's HELLO
            // (which also clears one) reached it (AC 5; review 1 L8).
            r.pump("the HELLO", 1_000, |r| r.hellos() > hellos);
        } else {
            // The session's STOP reached the controller (AD-6).
            r.pump("the STOP", 1_000, |r| r.stops() > stops);
        }
        assert!(
            r.h.query_by_role_and_label(Role::Label, &text).is_some(),
            "{name}: the text drawn"
        );
        drop(r);
    }
}

/// AC 4, 5: the port leaving the listing mid-play → `bridge_unplugged`.
#[test]
fn g57_port_lost_shows_bridge_unplugged() {
    let mut r = rig(QUICK);
    let last = r.playing_into_the_song();
    {
        let now = r.clock.now_us();
        let mut st = r.backend.state();
        let open = st.ports[0].present.iter_mut().rev().find(|w| w.1.is_none());
        assert!(open.is_some(), "the port is not listed");
        if let Some(w) = open {
            w.1 = Some(now);
        }
    }
    r.until_banner();
    let at = r.check_cursor(last);
    let (_, tab, text, cause) = r.banner();
    assert_eq!(cause, Some(Cause::BridgeUnplugged));
    assert_eq!(tab, Tab::Stopped);
    assert_eq!(
        text,
        format!(
            "Playback stopped at {} \u{2013} the bridge was unplugged. Plug it back in, then Resume.",
            song::clock(at)
        )
    );
    assert!(r.has("play", "idle id=1 reason=port_lost detail=-"));
}

/// AC 2, 5: a muted controller mid-play: the worker's watchdog after 500 ms
/// sends STOP (`play watchdog`), the play settles (no ACK: by the UI
/// clock), then the `controller_silent` banner.
#[test]
fn g57_muted_controller_watchdog_banner() {
    let mut r = rig(QUICK);
    let last = r.playing_into_the_song();
    let muted = r.clock.now_us();
    r.backend.state().ports[0].mutes.push((muted, None));
    r.until_banner();
    r.check_cursor(last);
    let (_, tab, _, cause) = r.banner();
    assert_eq!(cause, Some(Cause::ControllerSilent));
    assert_eq!(tab, Tab::Stopped);
    let play = r.kind("play");
    let dog: Vec<&String> = play.iter().filter(|l| l.starts_with("watchdog ")).collect();
    assert_eq!(dog.len(), 1, "{play:?}");
    let after: u64 = dog[0]
        .split("after_us=")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    assert!(dog[0].starts_with("watchdog id=1 cause=no_status after_us="));
    // Only the lower bound (review 1 M3): the worker thread may lag the
    // fake clock on a loaded machine; C.52 pins the exact limit.
    assert!(after >= PLAY_WATCHDOG_US, "{after}");
    assert!(play.contains(&"idle id=1 reason=watchdog detail=no_status".to_owned()));
    // The watchdog's STOP frame was written after the mute (the
    // controller is muted: it never executes it; review 1 L8).
    assert!(
        r.stop_frames_since(muted) > 0,
        "a STOP frame after the mute"
    );
}

/// Review 1 M2 (AC 4, 7): the worker ends while the watchdog's end is
/// settling (the STOP is never ACKed): that end is applied (its `settled`
/// and `idle` lines, the `controller_silent` banner, the cursor rule), not
/// a `worker_gone` with no banner.
#[test]
fn g57_worker_gone_while_settling_keeps_the_end() {
    let mut r = rig(QUICK);
    let last = r.playing_into_the_song();
    let muted = r.clock.now_us();
    r.backend.state().ports[0].mutes.push((muted, None));
    // Only the worker clock moves: the settle (UI clock) never times out.
    r.pump("settling", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Settling { id: 1 })
    });
    assert!(r.h.state_mut().shut_down_link());
    r.h.step();
    r.h.step();
    assert_eq!(r.h.state().playback(), Playback::Idle);
    let up =
        r.h.state()
            .banner_view()
            .map(|b| (b.kind.cause(), b.kind.tab()));
    assert_eq!(up, Some((Some(Cause::ControllerSilent), Tab::Stopped)));
    let play = r.kind("play");
    assert!(
        play.contains(&"idle id=1 reason=watchdog detail=no_status".to_owned()),
        "{play:?}"
    );
    assert!(
        play.iter()
            .any(|l| l.starts_with("settled id=1 ") && l.ends_with(" by=worker")),
        "{play:?}"
    );
    assert!(
        !play.iter().any(|l| l.contains("reason=worker_gone")),
        "{play:?}"
    );
    r.check_cursor(last);
}

/// Review 2 N1 (AC 4, 7): the worker ends while the user's STOP settles
/// (Esc with the controller muted: the STOP is never ACKed): that
/// `stopped` end is applied, `settled … by=worker` (review 2 N4) before
/// `idle id=1 reason=stopped detail=-`, no banner, the cursor at the stop
/// point (Esc's cursor rule). A `Done` end cannot be settling in the rig:
/// a STOP in the worker ends the stream `stopped` before any later
/// PLAYBACK_DONE is read.
#[test]
fn g57_worker_gone_while_stop_settles_no_banner() {
    let mut r = rig(QUICK);
    let last = r.playing_into_the_song();
    let muted = r.clock.now_us();
    r.backend.state().ports[0].mutes.push((muted, None));
    r.esc();
    // Only the worker clock moves: the settle (UI clock) never times out.
    r.pump("settling", 1_000, |r| {
        matches!(r.h.state().playback(), Playback::Settling { id: 1 })
    });
    assert!(r.h.state_mut().shut_down_link());
    r.h.step();
    r.h.step();
    assert_eq!(r.h.state().playback(), Playback::Idle);
    assert!(r.h.state().banner_view().is_none());
    assert!(r.kind("banner").is_empty(), "{:?}", r.kind("banner"));
    let play = r.kind("play");
    let settled = play
        .iter()
        .position(|l| l.starts_with("settled id=1 ") && l.ends_with(" by=worker"));
    let idle = play
        .iter()
        .position(|l| l == "idle id=1 reason=stopped detail=-");
    assert!(
        settled.is_some() && idle.is_some() && settled < idle,
        "{play:?}"
    );
    assert!(
        !play.iter().any(|l| l.contains("reason=worker_gone")),
        "{play:?}"
    );
    r.check_cursor(last);
}

/// AC 4, 6 (6.1 AC 4): a semantic NAK on START → "Playback couldn’t start
/// – the controller refused the song. …", the cursor at the play's start.
#[test]
fn g57_semantic_nak_couldnt_start() {
    let mut r = rig(QUICK);
    r.until_ready();
    r.load_example(0);
    let stops = r.stops();
    r.ctrl_mut(|c| c.inject_nak(MSG_START, NakReason::BadState));
    r.click_play();
    r.until_banner();
    // The session's STOP after the NAK reached the controller (AC 5;
    // review 1 L8).
    r.pump("the STOP", 1_000, |r| r.stops() > stops);
    let (_, tab, text, cause) = r.banner();
    assert_eq!(cause, Some(Cause::Refused));
    assert_eq!(tab, Tab::NotStarted);
    assert_eq!(
        text,
        "Playback couldn\u{2019}t start \u{2013} the controller refused the song. Resume to try again; Details shows the log."
    );
    assert_eq!(r.h.state().cursor_us(), 0);
    assert!(
        r.h.query_by_role_and_label(Role::Label, interruption::TAB_NOT_STARTED)
            .is_some()
    );
}

/// AC 4, 7: a countdown cancelled by the Switch's block → the
/// couldn't-start banner naming the countdown, the cursor at its start;
/// the user's own cancels (Esc) show none.
#[test]
fn g57_blocked_countdown_banner() {
    let mut r = rig("countdown_s = 3\nskip_ready_confirm = true\n");
    r.until_ready();
    r.load_example(0);
    r.click_play();
    assert!(r.has(
        "countdown",
        "start seq=1 from=start trigger=button seconds=3 from_us=0"
    ));
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("the banner", 1_000, |r| r.h.state().banner_view().is_some());
    assert!(r.has(
        "countdown",
        "cancelled seq=1 reason=blocked detail=switch_not_ready"
    ));
    let (seq, tab, text, cause) = r.banner();
    assert_eq!(cause, Some(Cause::SwitchNotReady));
    assert_eq!(tab, Tab::NotStarted);
    assert_eq!(
        text,
        "Playback couldn\u{2019}t start \u{2013} the Switch isn\u{2019}t ready. Wake it, take the ocarina out, then Resume."
    );
    assert!(r.has(
        "banner",
        &format!(
            "shown seq={seq} kind=play tab=not_started cause=switch_not_ready play_id=- countdown_seq=1 at_us=0"
        )
    ));
    assert_eq!(r.h.state().cursor_us(), 0);
    // A user's cancel: no new banner.
    r.ctrl_mut(|c| c.set_console_ready(true));
    r.until_ready();
    r.h.get_by_role_and_label(Role::Button, DISMISS).click();
    r.h.step();
    r.click_play();
    assert!(r.h.state().countdown().is_some());
    r.esc();
    r.h.step();
    assert!(r.has("countdown", "cancelled seq=2 reason=stop detail=esc"));
    assert!(r.h.state().banner_view().is_none(), "no banner for Esc");
}

/// AC 4, 7: Esc mid-play shows no banner and leaves the cursor at the
/// stop point; Play from cursor then starts there.
#[test]
fn g57_esc_moves_the_cursor_without_banner() {
    let mut r = rig(QUICK);
    let last = r.playing_into_the_song();
    r.esc();
    r.pump("idle", 1_000, |r| r.h.state().playback() == Playback::Idle);
    r.h.step();
    assert!(r.h.state().banner_view().is_none());
    assert!(r.kind("banner").is_empty());
    let at = r.check_cursor(last);
    assert!(r.has("play", "idle id=1 reason=stopped detail=-"));
    // Play from cursor starts at the stop point.
    r.until_ready();
    r.h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    r.h.step();
    r.h.step();
    assert!(
        r.kind("play")
            .iter()
            .any(|l| l.starts_with(&format!("requested id=2 from=cursor from_us={at} "))),
        "{:?}",
        r.kind("play")
    );
}

/// AC 4, 7: a finished play shows no banner and leaves the cursor.
#[test]
fn g57_done_play_no_banner() {
    let mut r = rig(QUICK);
    r.until_ready();
    r.load_example(0);
    r.click_play();
    r.pump("done", TICK_US, |r| {
        r.h.state().playback() == Playback::Idle
    });
    r.h.step();
    assert!(r.has("play", "idle id=1 reason=done detail=-"));
    assert!(r.h.state().banner_view().is_none());
    assert_eq!(r.h.state().cursor_us(), 0);
    assert!(
        !r.kind("song").iter().any(|l| l.ends_with("source=play")),
        "the cursor stayed"
    );
}

/// AC 8, 9: Resume (confirm skipped) is a Play from cursor at the resume
/// point with `trigger=resume`; the banner closes `by=resume`.
#[test]
fn g57_resume_plays_from_the_resume_point() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.inject_event(EventCode::Underrun.to_u8()));
    r.until_banner();
    let at = r.h.state().cursor_us();
    let (seq, ..) = r.banner();
    r.pump("Resume enabled", 1_000, |r| {
        r.resume_enabled() == Some(true)
    });
    let label = r.resume_label();
    assert_eq!(label, format!("Resume from {}", song::clock(at)));
    r.h.get_by_role_and_label(Role::Button, &label).click();
    r.h.step();
    r.h.step();
    let banner = r.kind("banner");
    assert!(banner.contains(&format!("resume seq={seq}")), "{banner:?}");
    assert!(
        banner.contains(&format!("closed seq={seq} by=resume")),
        "{banner:?}"
    );
    assert!(r.has("confirm", "skipped from=cursor trigger=resume"));
    assert!(
        r.kind("play").iter().any(|l| l.starts_with(&format!(
            "requested id=2 from=cursor from_us={at} trigger=resume "
        ))),
        "{:?}",
        r.kind("play")
    );
    assert!(r.h.state().banner_view().is_none());
}

/// AC 9: with the confirm on, Resume opens it (`trigger=resume`) and
/// closes the banner; a cancelled confirm leaves it closed.
#[test]
fn g57_resume_through_the_confirm() {
    let mut r = rig("countdown_s = 0\nskip_ready_confirm = false\n");
    r.until_ready();
    r.load_example(0);
    r.ctrl_mut(|c| c.inject_nak(MSG_START, NakReason::BadState));
    // The confirm for the first Play.
    r.click_play();
    r.h.get_by_role_and_label(Role::Button, "Play").click();
    r.h.step();
    r.h.step();
    r.until_banner();
    let (seq, ..) = r.banner();
    r.pump("Resume enabled", 1_000, |r| {
        r.resume_enabled() == Some(true)
    });
    let label = r.resume_label();
    r.h.get_by_role_and_label(Role::Button, &label).click();
    r.h.step();
    r.h.step();
    assert!(
        r.has("confirm", "shown seq=2 from=cursor trigger=resume"),
        "{:?}",
        r.kind("confirm")
    );
    assert!(r.has("banner", &format!("closed seq={seq} by=resume")));
    r.h.get_by_role_and_label(Role::Button, "Cancel").click();
    r.h.step();
    r.h.step();
    assert!(r.h.state().banner_view().is_none(), "stays closed");
}

/// AC 8, 9: Resume while the Switch is not ready: disabled with Play from
/// cursor's tooltip, a click does nothing; the banner persists 100 frames
/// with the link back and nothing plays by itself; Dismiss closes it.
#[test]
fn g57_resume_gated_persists_and_dismiss() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.inject_event(EventCode::UsbSuspended.to_u8()));
    r.until_banner();
    let (seq, ..) = r.banner();
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("Resume disabled", 1_000, |r| {
        r.h.state().gate().play.is_some() && r.resume_enabled() == Some(false)
    });
    let label = r.resume_label();
    let resume = r.h.get_by_role_and_label(Role::Button, &label);
    let play = r.h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL);
    assert!(play.accesskit_node().is_disabled());
    assert_eq!(
        resume.accesskit_node().description(),
        play.accesskit_node().description(),
        "Play from cursor's tooltip"
    );
    assert!(
        resume
            .accesskit_node()
            .description()
            .is_some_and(|d| d.starts_with("Play needs all three lights on.\nSwitch: "))
    );
    r.h.get_by_role_and_label(Role::Button, &label).click();
    r.h.step();
    r.h.step();
    assert!(!r.has("banner", &format!("resume seq={seq}")));
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
    // The link back: Resume enables by itself, nothing plays by itself.
    r.ctrl_mut(|c| c.set_console_ready(true));
    r.pump("Resume enabled", 1_000, |r| {
        r.resume_enabled() == Some(true)
    });
    for _ in 0..100 {
        r.clock.advance(10_000);
        r.ui.advance_us(10_000);
        r.h.step();
    }
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
    assert_eq!(r.h.state().playback(), Playback::Idle);
    assert!(
        !r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=2 ")),
        "no auto-restart"
    );
    // Esc never closes it.
    r.esc();
    r.h.step();
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
    r.h.get_by_role_and_label(Role::Button, DISMISS).click();
    r.h.step();
    assert!(r.h.state().banner_view().is_none());
    assert!(r.has("banner", &format!("closed seq={seq} by=dismiss")));
}

/// AC 9, 10 (D9): Details asks the profile thread to open the log folder;
/// the outcome names the banner's seq; the banner stays up. An outcome
/// that lands after the banner closed changes nothing.
#[test]
fn g57_details_opens_the_log_folder() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.force_abort(None));
    r.until_banner();
    let (seq, ..) = r.banner();
    r.h.get_by_role_and_label(Role::Link, DETAILS).click();
    r.h.step();
    assert!(r.has("banner", &format!("details seq={seq} result=requested")));
    r.pump("opened", 0, |r| {
        r.has("banner", &format!("details seq={seq} result=opened"))
    });
    assert_eq!(*r.opened.lock().unwrap(), [r.log_dir.clone()]);
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
    // Details then Dismiss: the late outcome is logged with its seq only.
    r.h.get_by_role_and_label(Role::Link, DETAILS).click();
    r.h.step();
    r.h.get_by_role_and_label(Role::Button, DISMISS).click();
    r.h.step();
    r.pump("opened twice", 0, |r| {
        r.kind("banner")
            .iter()
            .filter(|l| **l == format!("details seq={seq} result=opened"))
            .count()
            == 2
    });
    assert!(r.h.state().banner_view().is_none());
}

/// Review 1 L9: an opener error is logged with a fixed reason, never the
/// log folder's path (whatever form the error gives it in).
#[test]
fn g57_details_error_never_logs_the_path() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.force_abort(None));
    r.until_banner();
    let (seq, ..) = r.banner();
    r.open_fails.store(true, Ordering::SeqCst);
    r.h.get_by_role_and_label(Role::Link, DETAILS).click();
    r.h.step();
    r.pump("the error", 0, |r| {
        r.has(
            "banner",
            &format!("details seq={seq} result=error reason=\"open failed\""),
        )
    });
    let dir = r.log_dir.to_string_lossy().into_owned();
    let all = r.all_now();
    assert!(!all.iter().any(|l| l.contains(&dir)), "{all:?}");
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
}

/// Review 1 M1 (AC 9): a Resume refused for a slice that would drop a note
/// (`begin_play`'s check) leaves the banner up: no `closed … by=resume`.
#[test]
fn g57_resume_refused_too_short_keeps_the_banner() {
    // A score whose slice from some cursors drops a note (frame rounding),
    // while the whole song plays every note.
    const CUT: &str = "tempo 120\nA#5/16 G#5/16 D5/16 C5/16 D#5/16 C#6/4\n";
    let mut r = rig(QUICK);
    r.until_ready();
    r.open_text("cut.txt", CUT);
    assert_eq!(r.h.state().song().unwrap().too_short_count(), 0);
    r.ctrl_mut(|c| c.inject_nak(MSG_START, NakReason::BadState));
    r.click_play();
    r.until_banner();
    let (seq, ..) = r.banner();
    // A cursor whose slice is too short (bounded search along the ruler).
    let p = profiles::bundled_only().profile;
    let mut dx = 1.0;
    loop {
        assert!(dx < 600.0, "no too-short cursor found");
        let c = r.ruler(dx);
        let s = r.h.state().song().unwrap();
        let from = song::play_start_us(s, c);
        if from > 0
            && song::from_cursor(s, from, &p).is_some_and(|x| !x.report.too_short.is_empty())
        {
            break;
        }
        dx += 1.0;
    }
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
    r.pump("Resume enabled", 1_000, |r| {
        r.resume_enabled() == Some(true)
    });
    let label = r.resume_label();
    r.h.get_by_role_and_label(Role::Button, &label).click();
    r.h.step();
    r.h.step();
    assert!(
        r.has(
            "play",
            "refused reason=too_short from=cursor trigger=resume"
        ),
        "{:?}",
        r.kind("play")
    );
    let banner = r.kind("banner");
    assert!(
        !banner.contains(&format!("closed seq={seq} by=resume")),
        "{banner:?}"
    );
    assert_eq!(r.h.state().banner_view().map(|b| b.seq), Some(seq));
}

/// Review 1 M4, L8 (AC 4, 7; G.51): a Play from cursor whose countdown is
/// cancelled by a link block (not the Switch's): the `link_lost`
/// couldn't-start banner, the cursor moved to the countdown's `from_us`
/// (0 here: the cursor past the last note plays from the start) with its
/// `song cursor … source=play` line.
#[test]
fn g57_blocked_countdown_moves_the_cursor_to_its_start() {
    let mut r = rig("countdown_s = 3\nskip_ready_confirm = true\n");
    r.until_ready();
    r.open_text("short.txt", "C5/4 D5/4 E5/4\n");
    let last_note =
        r.h.state()
            .song()
            .unwrap()
            .fit
            .notes
            .iter()
            .map(|n| n.start_us)
            .max()
            .unwrap();
    let mut dx = 20.0;
    let cursor = loop {
        assert!(dx < 900.0, "no cursor past the last note");
        let c = r.ruler(dx);
        if c > last_note && song::play_start_us(r.h.state().song().unwrap(), c) == 0 {
            break c;
        }
        dx += 20.0;
    };
    r.h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    r.h.step();
    r.h.step();
    assert!(
        r.has(
            "countdown",
            "start seq=1 from=cursor trigger=button seconds=3 from_us=0"
        ),
        "{:?}",
        r.kind("countdown")
    );
    assert_eq!(r.h.state().cursor_us(), cursor);
    r.ctrl_mut(|c| c.set_link_flag(false));
    r.pump("the banner", 1_000, |r| r.h.state().banner_view().is_some());
    assert!(
        r.has(
            "countdown",
            "cancelled seq=1 reason=blocked detail=controller_link"
        ),
        "{:?}",
        r.kind("countdown")
    );
    let (seq, tab, text, cause) = r.banner();
    assert_eq!(cause, Some(Cause::LinkLost));
    assert_eq!(tab, Tab::NotStarted);
    assert_eq!(
        text,
        interruption::text(Cause::LinkLost, Tab::NotStarted, 0)
    );
    assert!(r.has(
        "banner",
        &format!(
            "shown seq={seq} kind=play tab=not_started cause=link_lost play_id=- countdown_seq=1 at_us=0"
        )
    ));
    assert_eq!(r.h.state().cursor_us(), 0, "the cursor at from_us");
    assert!(
        r.has("song", "cursor us=0 source=play"),
        "{:?}",
        r.kind("song")
    );
}

/// Review 2 N2 (AC 7): a Play from a cursor inside the song (`from_us` =
/// the cursor, > 0) whose countdown a link block cancels: the banner and
/// the cursor are at that `from_us`, the cursor not reset (no
/// `source=play` line: it is already there). The song panel is locked
/// while the countdown runs (`busy`), so a `from_us` > 0 is always the
/// cursor; the cursor moves (with its line) only for `from_us` 0, the
/// case of `g57_blocked_countdown_moves_the_cursor_to_its_start`.
#[test]
fn g57_blocked_countdown_keeps_a_mid_song_cursor() {
    let mut r = rig("countdown_s = 3\nskip_ready_confirm = true\n");
    r.until_ready();
    r.load_example(0);
    let mut dx = 200.0;
    let from = loop {
        assert!(dx < 900.0, "no cursor inside the song");
        let c = r.ruler(dx);
        if c > 0 && song::play_start_us(r.h.state().song().unwrap(), c) == c {
            break c;
        }
        dx += 20.0;
    };
    r.h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    r.h.step();
    r.h.step();
    assert!(
        r.has(
            "countdown",
            &format!("start seq=1 from=cursor trigger=button seconds=3 from_us={from}")
        ),
        "{:?}",
        r.kind("countdown")
    );
    // The song panel is locked while the countdown runs.
    assert_eq!(r.ruler(dx + 120.0), from);
    r.ctrl_mut(|c| c.set_link_flag(false));
    r.pump("the banner", 1_000, |r| r.h.state().banner_view().is_some());
    assert!(
        r.has(
            "countdown",
            "cancelled seq=1 reason=blocked detail=controller_link"
        ),
        "{:?}",
        r.kind("countdown")
    );
    let (seq, tab, _, cause) = r.banner();
    assert_eq!((cause, tab), (Some(Cause::LinkLost), Tab::NotStarted));
    assert!(r.has(
        "banner",
        &format!(
            "shown seq={seq} kind=play tab=not_started cause=link_lost play_id=- countdown_seq=1 at_us={from}"
        )
    ));
    assert_eq!(r.h.state().cursor_us(), from, "the cursor at from_us");
    assert!(
        !r.kind("song").iter().any(|l| l.ends_with(" source=play")),
        "{:?}",
        r.kind("song")
    );
}

/// Review 1 L5: a tempo edit with a banner up rescales its time with the
/// cursor: "stopped at" and "Resume from" agree.
#[test]
fn g57_tempo_edit_rescales_the_banner() {
    use ocb_app::song::SongEdit;
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.inject_event(EventCode::Underrun.to_u8()));
    r.until_banner();
    let (seq, ..) = r.banner();
    let before = r.h.state().cursor_us();
    r.h.state_mut()
        .apply_edit(SongEdit::Tempo { from: 100, to: 50 });
    r.pump("the tempo", 1_000, |r| {
        r.h.state()
            .song()
            .is_some_and(|s| s.settings.tempo_pct == 50)
            && !r.h.state().loading()
    });
    r.h.step();
    let at = r.h.state().cursor_us();
    assert!(at > before, "{at} {before}");
    let (seq2, tab, text, cause) = r.banner();
    assert_eq!(seq2, seq, "the same banner");
    assert_eq!(text, interruption::text(cause.unwrap(), tab, at));
    assert!(text.contains(&song::clock(at)), "{text}");
    assert_eq!(r.resume_label(), format!("Resume from {}", song::clock(at)));
}

/// AC 9: a Play that starts closes a banner still up (`by=play`); a new
/// song closes it (`by=song`).
#[test]
fn g57_play_and_song_close_the_banner() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    r.ctrl_mut(|c| c.inject_event(EventCode::Late.to_u8()));
    r.until_banner();
    let (seq, ..) = r.banner();
    r.pump("Play enabled", 1_000, |r| r.h.state().gate().play.is_none());
    r.pump("Resume enabled", 1_000, |r| {
        r.resume_enabled() == Some(true)
    });
    r.click_play();
    assert!(r.has("banner", &format!("closed seq={seq} by=play")));
    r.ctrl_mut(|c| c.inject_event(EventCode::Late.to_u8()));
    r.until_banner();
    let (seq2, ..) = r.banner();
    assert_eq!(seq2, seq + 1);
    let other = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../examples")
        .join(EXAMPLES[2].file);
    r.h.input_mut().dropped_files.push(Arc::new(Dropped(other)));
    r.h.step();
    r.pump("the new song", 1_000, |r| {
        r.h.state().banner_view().is_none()
    });
    assert!(r.has("banner", &format!("closed seq={seq2} by=song")));
}

/// AC 3 (6.1 L15): the worker held (its backend locked) while only the UI
/// clock moves: after `WORKER_STALL_AFTER` a best-effort STOP
/// (`source=stall`), `play idle … reason=worker_stalled`, the `worker`
/// banner.
#[test]
fn g57_stalled_worker_ends_the_play() {
    let mut r = rig(QUICK);
    r.playing_into_the_song();
    {
        let held = r.backend.state();
        // Retried with a fresh 3 s: a snapshot the worker published just
        // before it blocked may land in the first one (bounded).
        let start = Instant::now();
        while r.h.state().playback() != Playback::Idle {
            assert!(start.elapsed() < LIMIT, "never stalled");
            r.ui.advance_us(3_000_000);
            r.h.step();
        }
        r.h.step();
        drop(held);
    }
    let (_, tab, _, cause) = r.banner();
    assert_eq!(cause, Some(Cause::Worker));
    assert_eq!(tab, Tab::Stopped);
    assert!(
        r.kind("stop")
            .iter()
            .any(|l| l.starts_with("requested source=stall ")),
        "{:?}",
        r.kind("stop")
    );
    assert!(r.has("play", "idle id=1 reason=worker_stalled detail=-"));
    // The worker answers again: its end for play 1 changes nothing.
    r.pump("the worker's end", 1_000, |r| {
        r.h.state()
            .link_snapshot()
            .and_then(|s| s.play.last_end)
            .is_some_and(|e| e.id == 1)
    });
    assert_eq!(r.h.state().playback(), Playback::Idle);
    assert_eq!(r.banner().3, Some(Cause::Worker));
}

/// E4-A5 (a declared E5-A3 alternative as G.44/G.54: kittest always runs
/// `ui`, a hidden window cannot be emulated): play banners and the cursor
/// rule are made only in `play_idle_with` and `countdown_drain`;
/// `play_idle_with` is called from `play_drain` and `play_worker_gone`
/// only; `play_drain` and `countdown_drain` are called once, from `logic`.
/// Also G.55: `interruption.rs` has no egui.
#[test]
fn g57_banner_lives_in_logic() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let code = common::code_only(&src);
    let body = |name: &str| -> (usize, usize) {
        let at = code.find(&format!("fn {name}(")).unwrap();
        (at, at + code[at..].find("\n    fn ").unwrap())
    };
    let made: Vec<usize> = code
        .match_indices("BannerKind::play(")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(made.len(), 2, "two places make a play banner");
    let idle = body("play_idle_with");
    let count = body("countdown_drain");
    let within = |i: usize, (a, b): (usize, usize)| a < i && i < b;
    assert!(made.iter().all(|&i| within(i, idle) || within(i, count)));
    let calls: Vec<usize> = code
        .match_indices("self.play_idle_with(")
        .map(|(i, _)| i)
        .collect();
    let drain = body("play_drain");
    let gone = body("play_worker_gone");
    assert!(!calls.is_empty());
    assert!(calls.iter().all(|&i| within(i, drain) || within(i, gone)));
    assert_eq!(code.matches("set_cursor(at, ").count(), 1);
    assert!(within(code.find("set_cursor(at, ").unwrap(), idle));
    let logic = code.find("fn logic(").unwrap();
    let ui = code.find("fn ui(").unwrap();
    for f in ["self.play_drain(", "self.countdown_drain("] {
        let at: Vec<usize> = code.match_indices(f).map(|(i, _)| i).collect();
        assert_eq!(at.len(), 1, "{f}");
        assert!(logic < at[0] && at[0] < ui, "{f} from logic");
    }
    let model = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/interruption.rs"),
    )
    .unwrap();
    assert!(model.contains("pub fn cause_of_end"), "the right file");
    // Review 1 L10: no UI module either.
    assert!(
        !common::code_only(&model).contains("crate::ui"),
        "interruption.rs uses a UI module"
    );
    let hits: Vec<String> = common::code_only(&model)
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| matches!(*w, "egui" | "eframe" | "epaint" | "egui_kittest"))
        .map(str::to_owned)
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
}
