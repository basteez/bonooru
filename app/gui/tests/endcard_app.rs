//! G.59 (Story 6.7 AC 1–3): the end-of-song card in the real app on a fake
//! worker thread (an `ocb-sim` controller behind a fake bridge), the fake
//! UI clock and a temp settings file. A play that reaches `PLAYBACK_DONE`
//! shows the card after `play settled` and `play idle`, with its line and
//! its AccessKit nodes; Close, Esc, the 6 s timeout (paused while hovered),
//! a Play, Play again, a new song and a banner close it with their cause;
//! Play again plays the finished run's Play through the gating and the
//! confirm; a STOP or a banner end shows no card; the card makes no sound;
//! the E4-A5 source rule. Waits move the fake clocks and are bounded
//! (E4-A4); the card's timer moves only with the fake UI clock.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{TestClock, Wake};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::app::{App, Mode};
use ocb_app::endcard::{self, CLOSE, PLAY_AGAIN};
use ocb_app::play::{PLAY_CURSOR_LABEL, PLAY_START_LABEL, Playback};
use ocb_app::song::EXAMPLES;
use ocb_audio::fake::FakeControl;
use ocb_core::link::Phase;
use ocb_core::protocol::{EventCode, Mode as CtrlMode};
use ocb_services::log::{LogHandle, Logger, MemorySink};
use ocb_services::settings::Store;
use ocb_services::sim::{Device, FakeBackend, FakePort};
use ocb_services::worker::{Clock as _, FakeClock};
use ocb_sim::{ControllerConfig, FakeController};

const CU: &str = "/dev/cu.usbmodem2101";
const SERIAL: &str = "53032847189C2E9C";
const LIMIT: Duration = Duration::from_secs(90);
const TICK_US: u64 = 25_000;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// No countdown, no confirm.
const QUICK: &str = "countdown_s = 0\nskip_ready_confirm = true\n";
/// No countdown, the confirm asked.
const CONFIRM: &str = "countdown_s = 0\n";

/// A short text score: three notes, about 1.5 s.
const TINY: &str = "# title: Tiny\ntempo 120\nA5/4 B5/4 C6/4\n";

struct TempDir(PathBuf);

impl Drop for TempDir {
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
    let dir = std::env::temp_dir().join(format!("ocb-endcard-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = dir.join("settings.toml");
    std::fs::write(&store, settings).unwrap();
    let published = Arc::new(AtomicU64::new(0));
    let (c, b, u) = (clock.clone(), backend.clone(), ui.clone());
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
        });
    h.step();
    Rig {
        h,
        clock,
        ui,
        backend,
        sink,
        log: app_log,
        audio,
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

    /// Moves the worker clock `tick` per frame until `f` holds (bounded;
    /// the UI clock stays).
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

    /// Opens the tiny text score.
    fn open_tiny(&mut self) {
        self.open_text("tiny.txt", TINY);
    }

    /// Opens a text score (bounded wait for it).
    fn open_text(&mut self, name: &str, text: &str) {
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

    fn click(&mut self, role: Role, label: &str) {
        self.h.get_by_role_and_label(role, label).click();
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

    /// Until the play is idle (the worker clock only).
    fn until_idle(&mut self) {
        self.pump("idle", TICK_US, |r| {
            r.h.state().playback() == Playback::Idle && r.ctrl_is_idle()
        });
        self.h.step();
    }

    fn ctrl_is_idle(&self) -> bool {
        let st = self.backend.state();
        match &st.ports[0].device {
            Device::Controller(c) => c.mode() == CtrlMode::Idle,
            Device::Silent => false,
        }
    }

    /// Ready, the tiny score loaded, Play `label` clicked, played to its
    /// end: the end card is up.
    fn played(&mut self, label: &str) {
        self.until_ready();
        self.open_tiny();
        self.click(Role::Button, label);
        self.until_idle();
        assert!(self.h.state().end_card_view().is_some(), "no end card");
    }

    /// Clicks the roll's ruler `dx` pt right of the lanes' left edge; the
    /// cursor after it.
    fn ruler(&mut self, dx: f32) -> u64 {
        use egui::PointerButton;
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

    /// Moves the UI clock by `us` and draws a frame.
    fn ui_advance(&mut self, us: u64) {
        self.ui.advance_us(us);
        self.h.step();
    }

    /// Moves the worker clock and the UI clock together in 25 ms steps,
    /// each step waiting (bounded) for a STATUS no older than 100 ms so the
    /// link stays fresh on the UI's side.
    fn both(&mut self, us: u64) {
        let mut left = us;
        while left > 0 {
            let d = left.min(TICK_US);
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
                assert!(
                    start.elapsed() < LIMIT,
                    "no fresh STATUS at {now}:\n{}",
                    self.all_now().join("\n")
                );
                // As countdown_app (E4-A4): the fake clock keeps moving while
                // we wait, so a worker that needs time to pass is never
                // starved on a slow runner.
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

    /// The centre of the end card (the note view's centre column, 52 %
    /// down the note-view card).
    fn card_centre(&self) -> egui::Pos2 {
        let card = ocb_app::ui::layout::regions(self.h.ctx.content_rect()).note_card;
        pos2(card.center().x, card.top() + card.height() * 0.52)
    }

    fn endcard_lines(&self) -> Vec<String> {
        self.kind("endcard")
    }
}

/// The value of `key=` in `line`.
fn field(line: &str, key: &str) -> String {
    line.split(' ')
        .find_map(|w| w.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("no {key}= in {line}"))
        .to_owned()
}

/// AC 1, 2: `PLAYBACK_DONE` → `play settled` → `play idle` → `endcard
/// shown` with the played time, the expected time, the notes and the
/// verdict; the card's title, detail and buttons in the AccessKit tree;
/// its timer asked as one repaint 6 s ahead; no banner, no sound.
#[test]
fn g59_done_shows_the_card() {
    let mut r = rig(QUICK);
    let plays = r.audio.plays();
    r.played(PLAY_START_LABEL);
    let all = r.all_now();
    let at = |prefix: &str| {
        all.iter()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no `{prefix}`:\n{}", all.join("\n")))
    };
    let settled = at("play settled id=1 ");
    let idle = at("play idle id=1 reason=done detail=-");
    let shown = at("endcard shown seq=1 play_id=1 ");
    assert!(settled < idle && idle < shown, "{all:?}");
    let line = all[shown].clone();
    let song = r.h.state().song().unwrap();
    let expected = song
        .compiled
        .timeline
        .events
        .last()
        .map(|e| u64::from(e.t_us))
        .unwrap();
    let notes = endcard::notes_played(&song.compiled.timeline.events);
    assert_eq!(notes, 3);
    assert_eq!(field(&line, "expected_us"), expected.to_string());
    assert_eq!(field(&line, "notes"), "3");
    let actual: u64 = field(&line, "actual_us").parse().unwrap();
    assert!(
        actual.abs_diff(expected) <= endcard::ON_TIME_US,
        "{actual} vs {expected}"
    );
    assert_eq!(field(&line, "verdict"), "on_time");
    let card = r.h.state().end_card_view().unwrap().clone();
    assert_eq!(card.seq, 1);
    assert_eq!(card.play_id, 1);
    assert_eq!(card.song, "Tiny");
    assert_eq!(card.detail, endcard::detail(Some(actual), expected, 3));
    assert_eq!(card.detail, "0:01 \u{b7} 3 notes \u{b7} on time");
    assert!(
        r.h.query_by_role_and_label(Role::Group, "You played Tiny!")
            .is_some()
    );
    assert!(r.h.query_by_label(&card.detail).is_some());
    assert!(
        r.h.query_by_role_and_label(Role::Button, PLAY_AGAIN)
            .is_some()
    );
    assert!(r.h.query_by_role_and_label(Role::Button, CLOSE).is_some());
    assert_eq!(
        r.h.state().end_card_wake(),
        Some(Duration::from_secs(6)),
        "one repaint when it would expire"
    );
    assert!(r.h.state().banner_view().is_none());
    assert_eq!(r.audio.plays(), plays, "the card makes no sound");
    assert!(!r.audio.playing());
}

/// AC 3: Close closes it `by=close`.
#[test]
fn g59_close() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.click(Role::Button, CLOSE);
    assert!(r.h.state().end_card_view().is_none());
    assert!(r.has("endcard", "closed seq=1 by=close"));
    assert!(
        r.h.query_by_role_and_label(Role::Button, PLAY_AGAIN)
            .is_none()
    );
}

/// AC 1: 6 s of the fake UI clock close it `by=timeout`; the repaint is
/// asked for the time left (not polled).
#[test]
fn g59_timeout() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.ui_advance(2_000_000);
    assert_eq!(r.h.state().end_card_wake(), Some(Duration::from_secs(4)));
    r.ui_advance(3_999_999);
    assert!(r.h.state().end_card_view().is_some());
    assert_eq!(r.h.state().end_card_wake(), Some(Duration::from_micros(1)));
    assert!(!r.endcard_lines().iter().any(|l| l.starts_with("closed")));
    r.ui_advance(1);
    assert!(r.h.state().end_card_view().is_none());
    assert!(r.has("endcard", "closed seq=1 by=timeout"));
    assert_eq!(r.h.state().end_card_wake(), None);
}

/// AC 1: the timer pauses while the pointer is over the card and goes on
/// where it stopped: 10 s hovered, then it closes after 6 s unhovered.
#[test]
fn g59_hover_pauses_the_timer() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.ui_advance(1_000_000);
    let centre = r.card_centre();
    r.h.event(Event::PointerMoved(centre));
    r.h.step();
    r.h.step();
    for _ in 0..10 {
        r.ui_advance(1_000_000);
    }
    let card = r.h.state().end_card_view().cloned();
    assert!(card.is_some(), "still up after 10 s hovered");
    let card = card.unwrap();
    assert!(card.hovered, "hovered");
    assert_eq!(card.left_us, 5_000_000, "hovered time does not count");
    // Review 1 L10: while hovered, the next pass is asked 250 ms ahead.
    assert_eq!(
        r.h.state().end_card_wake(),
        Some(Duration::from_micros(endcard::HOVER_WAKE_US))
    );
    r.h.event(Event::PointerMoved(pos2(5.0, 5.0)));
    r.h.step();
    r.h.step();
    r.ui_advance(4_999_999);
    assert!(r.h.state().end_card_view().is_some());
    assert!(!r.h.state().end_card_view().unwrap().hovered);
    assert_eq!(r.h.state().end_card_wake(), Some(Duration::from_micros(1)));
    r.ui_advance(1);
    assert!(r.has("endcard", "closed seq=1 by=timeout"));
}

/// AC 3: Play again (the confirm skipped) plays the finished run's Play
/// with `trigger=again`; the card closes `by=again` after it.
#[test]
fn g59_play_again_plays_the_same_play() {
    let mut r = rig(QUICK);
    r.played(PLAY_CURSOR_LABEL);
    assert!(
        r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=1 from=cursor from_us=0 trigger=button ")),
        "{:?}",
        r.kind("play")
    );
    r.click(Role::Button, PLAY_AGAIN);
    assert!(r.h.state().end_card_view().is_none());
    assert_eq!(
        r.endcard_lines()
            .iter()
            .filter(|l| !l.starts_with("shown"))
            .cloned()
            .collect::<Vec<_>>(),
        ["again seq=1 from=cursor", "closed seq=1 by=again"]
    );
    assert!(r.has("confirm", "skipped from=cursor trigger=again"));
    assert!(
        r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=2 from=cursor from_us=0 trigger=again ")),
        "{:?}",
        r.kind("play")
    );
    // The new play ends with its own card.
    r.until_idle();
    assert!(r.has("endcard", "closed seq=1 by=again"));
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(2));
    assert_eq!(r.h.state().end_card_view().map(|c| c.play_id), Some(2));
}

/// AC 3: with the confirm asked, Play again opens it (`trigger=again`)
/// and the card closes `by=again`.
#[test]
fn g59_play_again_through_the_confirm() {
    let mut r = rig(CONFIRM);
    r.until_ready();
    r.open_tiny();
    r.click(Role::Button, PLAY_START_LABEL);
    r.click(Role::Button, ocb_app::ui::confirm::PLAY);
    r.until_idle();
    assert!(r.h.state().end_card_view().is_some());
    r.click(Role::Button, PLAY_AGAIN);
    assert!(r.has("endcard", "again seq=1 from=start"));
    assert!(r.has("confirm", "shown seq=2 from=start trigger=again"));
    assert!(r.has("endcard", "closed seq=1 by=again"));
    assert!(r.h.state().end_card_view().is_none());
}

/// AC 3: Play again while Play is gated (the Switch not ready) is
/// refused like the Play button; the card stays.
#[test]
fn g59_play_again_gated_keeps_the_card() {
    use ocb_app::gating::Block;
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.ctrl_mut(|c| c.set_console_ready(false));
    r.pump("the Switch not ready", 1_000, |r| {
        r.h.state().gate().play == Some(Block::SwitchNotReady)
    });
    r.h.step();
    r.click(Role::Button, PLAY_AGAIN);
    assert!(r.has("endcard", "again seq=1 from=start"));
    assert!(r.has("play", "refused reason=blocked from=start trigger=again"));
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(1));
    assert!(!r.endcard_lines().iter().any(|l| l.starts_with("closed")));
    assert_eq!(r.h.state().playback(), Playback::Idle);
}

/// AC 3 (review 1 M1): with the confirm skipped, a Play again that
/// `begin_play` refuses (the slice from the cursor would drop a note) starts
/// nothing and leaves the card up: no `closed … by=again`.
#[test]
fn g59_play_again_refused_too_short_keeps_the_card() {
    // A score whose slice from some cursors drops a note (frame rounding),
    // while the whole song plays every note (G.57's).
    const CUT: &str = "tempo 120\nA#5/16 G#5/16 D5/16 C5/16 D#5/16 C#6/4\n";
    let mut r = rig(QUICK);
    r.until_ready();
    r.open_text("cut.txt", CUT);
    assert_eq!(r.h.state().song().unwrap().too_short_count(), 0);
    r.click(Role::Button, PLAY_CURSOR_LABEL);
    r.until_idle();
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(1));
    // A cursor whose slice is too short (bounded search along the ruler).
    let p = ocb_services::profiles::bundled_only().profile;
    let mut dx = 1.0;
    loop {
        assert!(dx < 600.0, "no too-short cursor found");
        let c = r.ruler(dx);
        let s = r.h.state().song().unwrap();
        let from = ocb_app::song::play_start_us(s, c);
        if from > 0
            && ocb_app::song::from_cursor(s, from, &p)
                .is_some_and(|x| !x.report.too_short.is_empty())
        {
            break;
        }
        dx += 1.0;
    }
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(1));
    r.click(Role::Button, PLAY_AGAIN);
    assert!(
        r.has("play", "refused reason=too_short from=cursor trigger=again"),
        "{:?}",
        r.kind("play")
    );
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(1));
    assert!(
        !r.endcard_lines().iter().any(|l| l.starts_with("closed")),
        "{:?}",
        r.endcard_lines()
    );
    assert!(!r.has("confirm", "skipped from=cursor trigger=again"));
    assert_eq!(r.h.state().playback(), Playback::Idle);
}

/// AC 3: Esc closes it `by=esc` and still sends its STOP.
#[test]
fn g59_esc_closes_and_stops() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    let stops_before = r
        .kind("stop")
        .iter()
        .filter(|l| l.starts_with("requested source=esc"))
        .count();
    r.esc();
    assert!(r.has("endcard", "closed seq=1 by=esc"));
    assert!(r.h.state().end_card_view().is_none());
    let stops = r
        .kind("stop")
        .iter()
        .filter(|l| l.starts_with("requested source=esc"))
        .count();
    assert_eq!(stops, stops_before + 1, "{:?}", r.kind("stop"));
}

/// AC 3: a Play started while the card is up closes it `by=play`.
#[test]
fn g59_play_closes_it() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.click(Role::Button, PLAY_START_LABEL);
    assert!(r.has("endcard", "closed seq=1 by=play"));
    assert!(
        r.kind("play")
            .iter()
            .any(|l| l.starts_with("requested id=2 from=start from_us=0 trigger=button ")),
    );
}

/// AC 3, D6: a countdown's start closes it `by=play` (the countdown
/// never shows with a card).
#[test]
fn g59_countdown_start_closes_it() {
    let mut r = rig("countdown_s = 3\nskip_ready_confirm = true\n");
    r.until_ready();
    r.open_tiny();
    r.click(Role::Button, PLAY_START_LABEL);
    // The countdown runs on the UI clock: both clocks move together.
    r.both(3_500_000);
    r.until_idle();
    assert_eq!(
        r.h.state().end_card_view().map(|c| c.seq),
        Some(1),
        "{}",
        r.all_now().join("\n")
    );
    r.click(Role::Button, PLAY_START_LABEL);
    assert!(r.has("endcard", "closed seq=1 by=play"));
    assert!(r.h.state().countdown().is_some(), "the countdown runs");
    assert!(r.h.state().end_card_view().is_none());
    let all = r.all_now();
    let closed = all
        .iter()
        .position(|l| l == "endcard closed seq=1 by=play")
        .unwrap();
    let start = all
        .iter()
        .rposition(|l| l.starts_with("countdown start "))
        .unwrap();
    assert!(closed < start, "{all:?}");
}

/// AC 3: a new song closes it `by=song`; a banner shown while it is up
/// (a failed open) closes it `by=banner`.
#[test]
fn g59_song_and_banner_close_it() {
    let mut r = rig(QUICK);
    r.played(PLAY_START_LABEL);
    r.open_text(EXAMPLES[1].file, EXAMPLES[1].text);
    assert!(r.has("endcard", "closed seq=1 by=song"));
    assert!(r.h.state().end_card_view().is_none());
    // A second card, then a failed open.
    r.open_tiny();
    r.click(Role::Button, PLAY_START_LABEL);
    r.until_idle();
    assert_eq!(r.h.state().end_card_view().map(|c| c.seq), Some(2));
    let missing = r.dir.0.join("missing.mid");
    r.h.state_mut().open_path(missing);
    r.pump("the banner", 1_000, |r| r.h.state().banner_view().is_some());
    r.h.step();
    assert!(r.has("endcard", "closed seq=2 by=banner"));
    let all = r.all_now();
    let closed = all
        .iter()
        .position(|l| l == "endcard closed seq=2 by=banner")
        .unwrap();
    let shown = all
        .iter()
        .position(|l| l.starts_with("banner shown seq=1 kind=import"))
        .unwrap();
    assert!(closed < shown, "{all:?}");
}

/// AC 1: a STOP (Esc mid-play) and an interruption end show no card.
#[test]
fn g59_other_ends_show_no_card() {
    let mut r = rig(QUICK);
    r.until_ready();
    r.open_tiny();
    r.click(Role::Button, PLAY_START_LABEL);
    r.pump("playing", TICK_US, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 1 })
    });
    r.esc();
    r.until_idle();
    assert!(r.has("play", "idle id=1 reason=stopped detail=-"));
    assert!(r.h.state().end_card_view().is_none());
    r.click(Role::Button, PLAY_START_LABEL);
    r.pump("playing", TICK_US, |r| {
        matches!(r.h.state().playback(), Playback::Playing { id: 2 })
    });
    r.ctrl_mut(|c| c.inject_event(EventCode::Underrun.to_u8()));
    r.pump("the banner", 1_000, |r| {
        r.h.state().playback() == Playback::Idle && r.h.state().banner_view().is_some()
    });
    r.h.step();
    assert!(r.h.state().end_card_view().is_none());
    assert!(
        !r.endcard_lines().iter().any(|l| l.starts_with("shown")),
        "{:?}",
        r.endcard_lines()
    );
}

/// E4-A5: the card's timer, expiry and repaint run in `App::logic`
/// (`endcard_drain`), never in `ui()`; it is shown only from
/// `play_idle_with`; the model is pure.
#[test]
fn g59_endcard_lives_in_logic() {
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
    let within = |i: usize, (a, b): (usize, usize)| a < i && i < b;
    let logic = body("logic");
    let ui = code.find("fn ui(").unwrap();
    let drain: Vec<usize> = code
        .match_indices("self.endcard_drain(")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(drain.len(), 1);
    assert!(within(drain[0], logic), "endcard_drain from logic");
    let d = body("endcard_drain");
    let ticks: Vec<usize> = code.match_indices("card.tick(").map(|(i, _)| i).collect();
    assert_eq!(ticks.len(), 1);
    assert!(within(ticks[0], d), "the tick in endcard_drain");
    let timeouts: Vec<usize> = code
        .match_indices("CloseBy::Timeout")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(timeouts.len(), 1);
    assert!(within(timeouts[0], d), "the timeout in endcard_drain");
    assert!(code[d.0..d.1].contains("request_repaint_after(left)"));
    let shown: Vec<usize> = code
        .match_indices("self.show_end_card(")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(shown.len(), 1);
    assert!(within(shown[0], body("play_idle_with")));
    // `ui()` only reports: no tick, no expiry.
    let ui_body = &code[ui..ui + code[ui..].find("\n    fn ").unwrap()];
    assert!(!ui_body.contains(".tick("), "a tick in ui()");
    assert!(!ui_body.contains("Timeout"), "an expiry in ui()");
    let model = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/endcard.rs"),
    )
    .unwrap();
    assert!(model.contains("pub fn tick"), "the right file");
    let hits: Vec<String> = common::code_only(&model)
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| matches!(*w, "egui" | "eframe" | "epaint" | "egui_kittest"))
        .map(str::to_owned)
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
}
