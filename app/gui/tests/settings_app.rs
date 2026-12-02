//! G.42 (Story 5.13 AC 1–8): the Settings modal in the app. `App::
//! without_link` with a settings store and a profiles dir in a temp dir
//! (never the real config dir), the fake audio backend and a fake opener
//! (nothing is launched), at 1280 × 800: the gear opens the modal; the
//! countdown and the volume save (the volume also reaches a playing
//! preview); a fresh app on the same store shows them; Advanced writes the
//! user copy, the profile in use changes and a loaded song recompiles;
//! Reset; Open profile file (the copy created first); a refused copy; a
//! file not in use is never overwritten; Esc closes and is STOP, × closes,
//! the focus goes back to the gear; Space does not reach Listen while the
//! modal is open. Every wait polls frames until the line or state is in
//! (20 s bound, `yield_now`, never a sleep; E4-A4); lines from other
//! threads are checked by presence, never by their order.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::preview::LISTEN_LABEL;
use ocb_app::song::{self, EXAMPLES};
use ocb_app::ui::settings_modal;
use ocb_app::ui::status_strip;
use ocb_audio::fake::FakeControl;
use ocb_core::profile::{self, Source, TimingField, USER_REFUSED_MESSAGE};
use ocb_services::log::{Logger, MemorySink};
use ocb_services::profiles::{
    self, BLOCKED_MESSAGE, BUNDLED, BUNDLED_FILE, Opener, ProfileWorker, Writer,
};
use ocb_services::settings::Store;

/// A fresh temp dir per test, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("bonooru-g42-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn settings(&self) -> PathBuf {
        self.0.join("settings.toml")
    }

    fn profiles(&self) -> PathBuf {
        self.0.join("profiles")
    }

    fn copy(&self) -> PathBuf {
        self.profiles().join(BUNDLED_FILE)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Calls = Arc<Mutex<Vec<PathBuf>>>;

/// A fake opener: records each path, opens nothing.
fn fake_opener() -> (Opener, Calls) {
    let calls: Calls = Arc::default();
    let rec = Arc::clone(&calls);
    let open: Opener = Box::new(move |p: &Path| {
        rec.lock().unwrap().push(p.to_path_buf());
        Ok(())
    });
    (open, calls)
}

struct Rig {
    h: Harness<'static, App>,
    sink: MemorySink,
    fake: FakeControl,
    opened: Calls,
    _logger: Logger,
}

/// How the rig's app gets its user profile copies.
enum Prof {
    /// `profile_dir` on the temp dir with the recording fake opener.
    Dir,
    /// `profile_dir` with this opener (the recording one is not used).
    Opener(Opener),
    /// A profile thread the test built (`ProfileWorker::spawn_with`).
    Worker(ProfileWorker),
    /// No profiles dir at all (a platform with no config dir).
    None,
}

fn rig(d: &Dir) -> Rig {
    rig_with(d, Prof::Dir)
}

fn rig_with(d: &Dir, prof: Prof) -> Rig {
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let fake = FakeControl::new();
    let backend = fake.clone();
    let (open, opened) = fake_opener();
    let with_profiles = !matches!(prof, Prof::None);
    let prof = Mutex::new(Some(match prof {
        Prof::Dir => Prof::Opener(open),
        other => other,
    }));
    let (settings, profiles) = (d.settings(), d.profiles());
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            let app = App::without_link(cc, Mode::Main)
                .led_log(log.clone())
                .audio_backend(backend.backend())
                .settings_store(Store::at(settings.clone()));
            match prof.lock().unwrap().take().unwrap() {
                Prof::Opener(open) => app.profile_dir(profiles.clone(), open),
                Prof::Worker(w) => app.profile_dir_with(profiles.clone(), w),
                Prof::Dir | Prof::None => app,
            }
        });
    h.step();
    let mut r = Rig {
        h,
        sink,
        fake,
        opened,
        _logger: logger,
    };
    r.until("the start lines", |r| {
        !r.lines("settings").is_empty() && (!with_profiles || r.loaded_count() >= 1)
    });
    r
}

/// A fake writer for a test-built profile thread (review 2026-11-30):
/// fails the first `fails` calls; waits while `hold` is set; otherwise
/// writes for real. `calls` counts the calls.
struct FakeWriter {
    calls: Arc<AtomicUsize>,
    hold: Arc<AtomicBool>,
}

fn fake_writer(fails: usize) -> (Writer, FakeWriter) {
    let f = FakeWriter {
        calls: Arc::default(),
        hold: Arc::default(),
    };
    let (calls, hold) = (Arc::clone(&f.calls), Arc::clone(&f.hold));
    let w: Writer = Box::new(move |path: &Path, text: &str| {
        let n = calls.fetch_add(1, Ordering::SeqCst);
        while hold.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        if n < fails {
            Err(format!("fail {n}"))
        } else {
            profiles::write_user_copy(path, text)
        }
    });
    (w, f)
}

/// A profile thread on `d`'s profiles dir with `writer`, `retry` delays and
/// a waker that counts its results.
fn worker(d: &Dir, writer: Writer, retry: Vec<Duration>) -> (ProfileWorker, Arc<AtomicUsize>) {
    let (open, _) = fake_opener();
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&wakes);
    let w = ProfileWorker::spawn_with(
        d.profiles(),
        open,
        writer,
        retry,
        Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    (w, wakes)
}

/// Polls `cond` without running a frame (20 s bound, `yield_now`).
fn wait(what: &str, cond: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !cond() {
        assert!(t0.elapsed() < Duration::from_secs(20), "timed out: {what}");
        std::thread::yield_now();
    }
}

impl Rig {
    fn lines(&self, kind: &str) -> Vec<String> {
        common::kind_texts(&self.sink.lines(), kind)
    }

    fn has(&self, kind: &str, line: &str) -> bool {
        self.lines(kind).iter().any(|l| l == line)
    }

    fn loaded_count(&self) -> usize {
        self.lines("profile")
            .iter()
            .filter(|l| l.starts_with("loaded "))
            .count()
    }

    fn until(&mut self, what: &str, cond: impl Fn(&Self) -> bool) {
        let t0 = Instant::now();
        while !cond(self) {
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "timed out waiting for {what}; settings {:?} profile {:?}",
                self.lines("settings"),
                self.lines("profile")
            );
            self.h.step();
            std::thread::yield_now();
        }
    }

    fn until_line(&mut self, kind: &str, line: &str) {
        let what = format!("{kind} {line}");
        self.until(&what, |r| r.has(kind, line));
    }

    fn steps(&mut self) {
        for _ in 0..3 {
            self.h.step();
        }
    }

    fn click(&mut self, name: &str) {
        self.h.get_by_role_and_label(Role::Button, name).click();
        self.steps();
    }

    fn disabled(&self, name: &str) -> bool {
        self.h
            .get_by_role_and_label(Role::Button, name)
            .accesskit_node()
            .is_disabled()
    }

    /// Opens Settings with the gear (no profile thread: nothing to wait for).
    fn open_settings_now(&mut self) {
        self.click(status_strip::SETTINGS);
        assert!(self.h.state().settings_open());
    }

    /// Opens Settings with the gear and waits for the profile re-read.
    fn open_settings(&mut self) {
        let n = self.loaded_count();
        self.click(status_strip::SETTINGS);
        assert!(self.h.state().settings_open());
        self.until("the profile re-read", |r| r.loaded_count() > n);
        self.steps();
    }

    fn load_example(&mut self, i: usize) {
        let n = self.lines("song").len();
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.until("the example", |r| {
            r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn focused(&self) -> Option<egui::Id> {
        self.h.ctx.memory(|m| m.focused())
    }
}

/// AC 1, 3: the gear opens the modal (the profile re-read, D2b); the
/// countdown's + saves `countdown_s=4` on the settings thread (other lines
/// kept); a fresh app on the same store shows the values.
#[test]
fn g42_gear_countdown_and_fresh_app() {
    let d = Dir::new("countdown");
    std::fs::write(d.settings(), "# mine\nsong_rail = false\n").unwrap();
    let mut r = rig(&d);
    assert!(r.has(
        "settings",
        "loaded song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=false"
    ));
    assert!(r.h.query_by_label("Countdown").is_none());
    r.open_settings();
    assert!(r.h.query_by_label("3 s").is_some());
    assert!(r.h.query_by_label("80 %").is_some());
    r.click("Increase countdown");
    r.until_line(
        "settings",
        "saved song_rail=false countdown_s=4 preview_volume=80 skip_ready_confirm=false",
    );
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "# mine\nsong_rail = false\ncountdown_s = 4\n"
    );
    assert!(r.h.query_by_label("4 s").is_some());
    r.click("Decrease preview volume");
    r.until_line(
        "settings",
        "saved song_rail=false countdown_s=4 preview_volume=70 skip_ready_confirm=false",
    );
    assert_eq!(r.h.state().ui_settings().countdown_s, 4);
    assert_eq!(r.h.state().ui_settings().preview_volume, 70);
    drop(r);
    let mut r = rig(&d);
    assert!(r.has(
        "settings",
        "loaded song_rail=false countdown_s=4 preview_volume=70 skip_ready_confirm=false"
    ));
    r.open_settings();
    assert!(r.h.query_by_label("4 s").is_some());
    assert!(r.h.query_by_label("70 %").is_some());
}

/// AC 4: a volume change while the preview plays reaches the playing
/// output (no new play) and is saved; the next play brings it.
#[test]
fn g42_volume_while_playing() {
    let d = Dir::new("volume");
    let mut r = rig(&d);
    r.load_example(1);
    r.click(LISTEN_LABEL);
    r.until("the preview", |r| r.fake.playing());
    assert!((r.fake.volume() - 0.8).abs() < f32::EPSILON);
    r.open_settings();
    assert!(r.fake.playing(), "Settings does not stop the preview");
    r.click("Decrease preview volume");
    r.until("volume 0.7", |r| (r.fake.volume() - 0.7).abs() < 1e-6);
    r.until_line(
        "settings",
        "saved song_rail=false countdown_s=3 preview_volume=70 skip_ready_confirm=false",
    );
    assert_eq!(r.fake.plays(), 1, "no new play");
    // Down to 0: still playing (silent).
    for _ in 0..7 {
        r.click("Decrease preview volume");
    }
    r.until("volume 0", |r| r.fake.volume() == 0.0);
    assert!(r.fake.playing());
    assert!(r.disabled("Decrease preview volume"));
    r.click("Increase preview volume");
    r.until("volume 0.1", |r| (r.fake.volume() - 0.1).abs() < 1e-6);
    r.click(settings_modal::CLOSE);
    // Listen stops it, Listen plays again at 10 %.
    r.click(LISTEN_LABEL);
    r.until("stopped", |r| !r.fake.playing());
    r.until("idle", |r| {
        r.lines("preview").iter().any(|l| l.starts_with("end "))
    });
    r.steps();
    r.click(LISTEN_LABEL);
    r.until("the second play", |r| r.fake.plays() == 2);
    assert!((r.fake.volume() - 0.1).abs() < 1e-6);
}

/// AC 5: Advanced: Min press + writes a new user copy (from the bundled
/// text, one line changed), the profile in use changes and the loaded song
/// recompiles; Reset to defaults writes the bundled values back.
#[test]
fn g42_advanced_writes_the_user_copy() {
    let d = Dir::new("advanced");
    let mut r = rig(&d);
    r.load_example(0);
    assert_eq!(r.h.state().profile_source(), &Source::Bundled);
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    assert!(r.h.query_by_label("3 frames").is_some());
    assert!(r.disabled(settings_modal::RESET), "no user copy yet");
    let songs = r
        .lines("song")
        .iter()
        .filter(|l| l.starts_with("settings "))
        .count();
    r.click("Increase min press");
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" field=min_press_frames value=4",
    );
    r.steps();
    assert_eq!(r.h.state().mapping_profile().timing.min_press_frames, 4);
    assert_eq!(
        r.h.state().profile_source(),
        &Source::User {
            file: BUNDLED_FILE.to_owned()
        }
    );
    let want = profile::with_timing(BUNDLED, TimingField::MinPressFrames, 4).unwrap();
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), want);
    // The loaded song is recompiled with the new profile.
    r.until("the recompile", |r| {
        r.lines("song")
            .iter()
            .filter(|l| l.starts_with("settings "))
            .count()
            > songs
    });
    assert!(r.h.query_by_label("4 frames").is_some());
    assert!(
        r.h.query_by_label("Shortest press the game hears (66.7 ms).")
            .is_some()
    );
    // A second edit on the copy in use.
    r.click("Increase min press");
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" field=min_press_frames value=5",
    );
    // Reset to defaults.
    r.steps();
    assert!(!r.disabled(settings_modal::RESET));
    r.click(settings_modal::RESET);
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" reset=defaults",
    );
    r.steps();
    assert_eq!(r.h.state().mapping_profile().timing.min_press_frames, 3);
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), BUNDLED);
    assert!(r.disabled(settings_modal::RESET));
    assert!(
        r.lines("profile").iter().all(|l| !l.starts_with("error")),
        "{:?}",
        r.lines("profile")
    );
}

/// AC 5 (D2b): a hand edit of the copy is read when Settings opens.
#[test]
fn g42_hand_edit_is_read_on_open() {
    let d = Dir::new("hand");
    std::fs::create_dir_all(d.profiles()).unwrap();
    std::fs::write(d.copy(), BUNDLED).unwrap();
    let mut r = rig(&d);
    let edited = profile::with_timing(BUNDLED, TimingField::StartLeadMs, 750).unwrap();
    std::fs::write(d.copy(), edited).unwrap();
    assert_eq!(r.h.state().mapping_profile().timing.start_lead_ms, 500);
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    assert_eq!(r.h.state().mapping_profile().timing.start_lead_ms, 750);
    assert!(r.h.query_by_label("750 ms").is_some());
}

/// AC 5 (D6): Open profile file creates the copy from the bundled text when
/// there is none, then opens it (the fake opener gets its path); the next
/// time it only opens it.
#[test]
fn g42_open_profile_file() {
    let d = Dir::new("open");
    let mut r = rig(&d);
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    r.click(settings_modal::OPEN_PROFILE);
    r.until_line("profile", "opened file=\"oot-switch2-1.1.1.toml\"");
    assert!(r.has("profile", "created file=\"oot-switch2-1.1.1.toml\""));
    assert_eq!(*r.opened.lock().unwrap(), [d.copy()]);
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), BUNDLED);
    r.steps();
    assert_eq!(
        r.h.state().profile_source(),
        &Source::User {
            file: BUNDLED_FILE.to_owned()
        }
    );
    r.click(settings_modal::OPEN_PROFILE);
    r.until("the second open", |r| r.opened.lock().unwrap().len() == 2);
    r.steps();
    assert_eq!(
        r.lines("profile")
            .iter()
            .filter(|l| l.starts_with("created "))
            .count(),
        1
    );
}

/// AC 6: a refused copy: the message, the bundled values disabled, Reset
/// disabled, Open profile file opens the refused file.
#[test]
fn g42_refused_copy() {
    let d = Dir::new("refused");
    std::fs::create_dir_all(d.profiles()).unwrap();
    let broken = d.profiles().join("broken.toml");
    std::fs::write(&broken, "schema = 99\n").unwrap();
    let mut r = rig(&d);
    assert!(
        r.lines("profile")
            .iter()
            .any(|l| l.starts_with("refused file=\"broken.toml\""))
    );
    r.open_settings();
    assert!(
        r.h.query_by_label(USER_REFUSED_MESSAGE).is_none(),
        "collapsed"
    );
    r.click(settings_modal::ADVANCED);
    assert!(r.h.query_by_label(USER_REFUSED_MESSAGE).is_some());
    assert!(r.h.query_by_label("3 frames").is_some());
    assert!(r.disabled("Increase min press"));
    assert!(r.disabled("Decrease max sustain"));
    assert!(r.disabled(settings_modal::RESET));
    r.click(settings_modal::OPEN_PROFILE);
    r.until("the open", |r| !r.opened.lock().unwrap().is_empty());
    assert_eq!(*r.opened.lock().unwrap(), std::slice::from_ref(&broken));
    r.until_line("profile", "opened file=\"broken.toml\"");
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), "schema = 99\n");
}

/// D2: a file with the bundled name that is not in use (another identity)
/// is never overwritten: the edit is refused with the inline error.
#[test]
fn g42_file_not_in_use_is_kept() {
    let d = Dir::new("blocked");
    std::fs::create_dir_all(d.profiles()).unwrap();
    let other = BUNDLED.replacen("name = \"OoT Switch 2\"", "name = \"Other\"", 1);
    std::fs::write(d.copy(), &other).unwrap();
    let mut r = rig(&d);
    assert_eq!(r.h.state().profile_source(), &Source::Bundled);
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    r.click("Increase min press");
    r.until_line(
        "profile",
        "error reason=\"A profile file with this name exists but is not in use.\"",
    );
    r.steps();
    assert!(
        r.h.query_by_label("A profile file with this name exists but is not in use.")
            .is_some()
    );
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), other);
    assert_eq!(r.h.state().mapping_profile().timing.min_press_frames, 3);
    assert!(r.h.query_by_label("3 frames").is_some());
}

/// AC 7: Esc closes the modal and is STOP (`dialog=open`); × closes; the
/// focus goes back to the gear; Space with the modal open does not start
/// Listen, after it closes it does.
#[test]
fn g42_esc_close_focus_and_space() {
    let d = Dir::new("esc");
    let mut r = rig(&d);
    r.load_example(1);
    r.open_settings();
    r.h.key_press(Key::Escape);
    r.steps();
    assert!(!r.h.state().settings_open());
    // Wait for the log thread (E4-A4; CI 2026-11-30: read before the flush,
    // the line list was empty).
    r.until("the stop line", |r| {
        r.lines("stop")
            .iter()
            .any(|l| l.starts_with("requested source=esc dialog=open"))
    });
    r.until("the focus on the gear", |r| {
        r.focused() == Some(status_strip::gear_id())
    });
    // ×.
    r.open_settings();
    r.click(settings_modal::CLOSE);
    assert!(!r.h.state().settings_open());
    assert!(r.h.query_by_label("Countdown").is_none());
    r.until("the focus on the gear", |r| {
        r.focused() == Some(status_strip::gear_id())
    });
    // Space while open: no preview.
    r.open_settings();
    r.h.key_press(Key::Space);
    r.steps();
    r.steps();
    assert_eq!(r.fake.plays(), 0);
    assert!(r.lines("preview").iter().all(|l| !l.starts_with("play ")));
    assert!(r.h.state().settings_open(), "Space does not close it");
    r.click(settings_modal::CLOSE);
    r.until("the focus on the gear", |r| {
        r.focused() == Some(status_strip::gear_id())
    });
    // Closed: Space plays (the focus on the gear does not take it).
    r.h.key_press(Key::Space);
    r.until("the preview", |r| r.fake.plays() == 1);
}

/// AC 1: Enter on the focused gear opens the modal.
#[test]
fn g42_enter_on_the_gear() {
    let d = Dir::new("enter");
    let mut r = rig(&d);
    r.h.ctx
        .memory_mut(|m| m.request_focus(status_strip::gear_id()));
    r.steps();
    assert_eq!(r.focused(), Some(status_strip::gear_id()));
    let n = r.loaded_count();
    r.h.key_press(Key::Enter);
    r.steps();
    assert!(r.h.state().settings_open());
    r.until("the profile re-read", |r| r.loaded_count() > n);
}

/// D3: one modal at a time: a `Modals` dialog asked for while Settings is
/// open waits until Settings closes, then shows.
#[test]
fn g42_other_dialogs_wait_behind_settings() {
    let d = Dir::new("queue");
    let mut r = rig(&d);
    r.open_settings();
    r.h.state_mut()
        .modals_mut()
        .request(ocb_app::ui::firmware::required_update_dialog());
    r.steps();
    assert!(r.h.state().settings_open());
    assert!(r.h.query_by_label("OK").is_none(), "waits behind Settings");
    assert!(r.h.query_by_label("Countdown").is_some());
    r.click(settings_modal::CLOSE);
    r.steps();
    assert!(r.h.query_by_label("OK").is_some(), "shows after Settings");
    assert!(r.h.state().any_dialog_open());
    // The gear cannot open Settings over it.
    r.h.get_by_role_and_label(Role::Button, status_strip::SETTINGS)
        .click();
    r.steps();
    assert!(!r.h.state().settings_open());
}

/// Review 2026-11-30 (R16): a dialog asked for in the frame the gear is
/// clicked: the gear is drawn before any dialog layer exists, so the click
/// reaches the app; Settings stays closed (the app's guard) and the dialog
/// shows.
#[test]
fn g42_gear_click_in_the_frame_a_dialog_opens() {
    let d = Dir::new("sameframe");
    let mut r = rig(&d);
    r.h.get_by_role_and_label(Role::Button, status_strip::SETTINGS)
        .click();
    r.h.state_mut()
        .modals_mut()
        .request(ocb_app::ui::firmware::required_update_dialog());
    r.steps();
    assert!(!r.h.state().settings_open(), "Settings over a dialog");
    assert!(r.h.query_by_label("OK").is_some());
    assert!(r.h.query_by_label("Countdown").is_none());
}

/// Review 2026-11-30 (R1, owner decision): Open profile file when a file
/// with the bundled name exists but is not in use: the inline message "A
/// profile file with this name exists but is not in use." in Advanced, the
/// `profiles` folder opened (not the file), the file left as it was.
#[test]
fn g42_open_file_not_in_use() {
    let d = Dir::new("openblocked");
    std::fs::create_dir_all(d.profiles()).unwrap();
    let other = BUNDLED.replacen("name = \"OoT Switch 2\"", "name = \"Other\"", 1);
    std::fs::write(d.copy(), &other).unwrap();
    let mut r = rig(&d);
    assert_eq!(r.h.state().profile_source(), &Source::Bundled);
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    assert!(r.h.query_by_label(BLOCKED_MESSAGE).is_none());
    r.click(settings_modal::OPEN_PROFILE);
    r.until_line("profile", "opened folder=\"profiles\"");
    assert!(r.has(
        "profile",
        "open error reason=\"A profile file with this name exists but is not in use.\""
    ));
    r.steps();
    assert_eq!(*r.opened.lock().unwrap(), [d.profiles()]);
    assert!(
        r.h.query_by_label("A profile file with this name exists but is not in use.")
            .is_some()
    );
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), other);
    assert_eq!(r.h.state().profile_source(), &Source::Bundled);
    assert!(
        r.lines("profile")
            .iter()
            .all(|l| !l.starts_with("created ")),
        "{:?}",
        r.lines("profile")
    );
}

/// Review 2026-11-30 (R3): write 1 fails and waits for its retry; write 2
/// (built on write 1's text) cuts the wait short, so write 1 is reported
/// failed while write 2 runs: the newer edit stays shown and the next edit
/// builds on it; nothing is lost.
#[test]
fn g42_failed_older_write_keeps_the_newer_edit() {
    let d = Dir::new("superseded");
    std::fs::create_dir_all(d.profiles()).unwrap();
    std::fs::write(d.copy(), BUNDLED).unwrap();
    let (writer, fake) = fake_writer(1);
    let (w, _) = worker(&d, writer, vec![Duration::from_secs(3600)]);
    let mut r = rig_with(&d, Prof::Worker(w));
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    r.click("Increase min press");
    wait("the first attempt", || {
        fake.calls.load(Ordering::SeqCst) == 1
    });
    fake.hold.store(true, Ordering::SeqCst);
    r.click("Increase min press");
    r.until_line("profile", "error reason=\"fail 0\"");
    r.steps();
    assert!(
        r.h.query_by_label("Shortest press the game hears (83.3 ms).")
            .is_some(),
        "the newer edit (5 frames) is still shown"
    );
    // The next edit builds on it.
    r.click("Increase min press");
    fake.hold.store(false, Ordering::SeqCst);
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" field=min_press_frames value=6",
    );
    r.steps();
    let want = profile::with_timing(BUNDLED, TimingField::MinPressFrames, 6).unwrap();
    assert_eq!(std::fs::read_to_string(d.copy()).unwrap(), want);
    assert_eq!(r.h.state().mapping_profile().timing.min_press_frames, 6);
    assert!(
        r.h.query_by_label("Shortest press the game hears (100.0 ms).")
            .is_some()
    );
}

/// Review 2026-11-30 (R5): the newest write landed but the file re-read
/// after it is not the text written (an outside edit in between): the edit
/// is no longer pending, so the next edit builds on the file as it is.
#[test]
fn g42_saved_ends_the_pending_edit_whatever_the_text() {
    let d = Dir::new("outside");
    std::fs::create_dir_all(d.profiles()).unwrap();
    std::fs::write(d.copy(), BUNDLED).unwrap();
    let first = Arc::new(AtomicBool::new(true));
    let writer: Writer = Box::new(move |path: &Path, text: &str| {
        // The first write is followed by an outside edit of the file.
        let mut t = text.to_owned();
        if first.swap(false, Ordering::SeqCst) {
            t.push_str("# outside edit\n");
        }
        profiles::write_user_copy(path, &t)
    });
    let (w, _) = worker(&d, writer, vec![]);
    let mut r = rig_with(&d, Prof::Worker(w));
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    r.click("Increase min press");
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" field=min_press_frames value=4",
    );
    r.steps();
    r.click("Increase min press");
    r.until_line(
        "profile",
        "saved file=\"oot-switch2-1.1.1.toml\" field=min_press_frames value=5",
    );
    let text = std::fs::read_to_string(d.copy()).unwrap();
    assert!(text.ends_with("# outside edit\n"), "kept: {text}");
    assert_eq!(profile::parse(&text).unwrap().timing.min_press_frames, 5);
}

/// Review 2026-11-30 (R8): the profile thread dies (a panic in the opener)
/// while the fields wait for it: the app stops waiting (a `profile error`
/// line), the fields come back.
#[test]
fn g42_dead_profile_thread_frees_the_fields() {
    let d = Dir::new("dead");
    let open: Opener = Box::new(|_: &Path| panic!("the opener fails hard (a test)"));
    let mut r = rig_with(&d, Prof::Opener(open));
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    r.click(settings_modal::OPEN_PROFILE);
    r.until_line("profile", "error reason=\"profile thread gone\"");
    r.steps();
    assert!(!r.disabled("Increase min press"));
    assert!(!r.disabled(settings_modal::OPEN_PROFILE));
}

/// Review 2026-11-30 (R9): with no config dir, Open profile file writes
/// `profile open error reason="no config directory"` (nothing opens).
#[test]
fn g42_open_without_a_config_dir() {
    let d = Dir::new("noconfig");
    let mut r = rig_with(&d, Prof::None);
    r.open_settings_now();
    r.click(settings_modal::ADVANCED);
    r.click(settings_modal::OPEN_PROFILE);
    r.until_line("profile", "open error reason=\"no config directory\"");
    assert!(r.opened.lock().unwrap().is_empty());
    r.click("Increase min press");
    r.until_line("profile", "error reason=\"no config directory\"");
}

/// Review 2026-11-30 (R4): a song load still on its way when the profile
/// changes was compiled with the old profile: once it lands it is
/// recompiled with the new one.
#[test]
fn g42_song_loaded_during_a_profile_change_is_recompiled() {
    let d = Dir::new("inflight");
    std::fs::create_dir_all(d.profiles()).unwrap();
    std::fs::write(d.copy(), BUNDLED).unwrap();
    let (writer, fake) = fake_writer(0);
    let (w, wakes) = worker(&d, writer, vec![]);
    let mut r = rig_with(&d, Prof::Worker(w));
    r.load_example(0);
    let song_b = d.0.join("b.txt");
    std::fs::write(&song_b, EXAMPLES[1].text).unwrap();
    r.open_settings();
    r.click(settings_modal::ADVANCED);
    fake.hold.store(true, Ordering::SeqCst);
    r.click("Increase start lead");
    wait("the write held", || fake.calls.load(Ordering::SeqCst) == 1);
    // No frame from here until the write's result is in: the load is
    // asked with the old profile, the new one lands before it.
    r.h.state_mut().open_path(song_b);
    let before = wakes.load(Ordering::SeqCst);
    fake.hold.store(false, Ordering::SeqCst);
    wait("the saved result", || wakes.load(Ordering::SeqCst) > before);
    let new =
        profile::parse(&profile::with_timing(BUNDLED, TimingField::StartLeadMs, 550).unwrap())
            .unwrap();
    let want = song::from_bytes("b.txt", EXAMPLES[1].text.as_bytes(), &new)
        .unwrap()
        .compiled
        .timeline;
    r.until("song b on the new profile", |r| {
        !r.h.state().loading()
            && r.h
                .state()
                .song()
                .is_some_and(|s| s.file == "b.txt" && s.compiled.timeline == want)
    });
    assert_eq!(r.h.state().mapping_profile().timing.start_lead_ms, 550);
}
