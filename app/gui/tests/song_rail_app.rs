//! G.40 (Story 5.12 AC 1, 2, 4–7): the song rail in the app. `App::
//! without_link` with a settings store in a temp dir (never the real config
//! dir) at 1100 × 800 (compact): the chevrons collapse and expand and save
//! the state on the settings thread, each rail icon expands the panel and
//! focuses its control, a collapse with the focus in the panel moves it to
//! the expand chevron, a fresh app on the same store starts collapsed, from
//! 1280 pt up the full panel shows with the flag kept, the Tab order goes
//! through the rail, and Listen and Esc still work collapsed. Every wait
//! polls frames until the line is in (20 s bound, `yield_now`, never a
//! sleep; E4-A4); lines from other threads are checked by presence, never
//! by their order.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::app::{App, Mode};
use ocb_app::preview::LISTEN_LABEL;
use ocb_app::song::EXAMPLES;
use ocb_app::ui::gallery;
use ocb_app::ui::song_rail::{self, RailItem};
use ocb_audio::fake::FakeControl;
use ocb_services::log::{Logger, MemorySink};
use ocb_services::settings::Store;

/// A fresh temp dir per test, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("bonooru-g40-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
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
    sink: MemorySink,
    fake: FakeControl,
    _logger: Logger,
}

fn rig(path: PathBuf, w: f32) -> Rig {
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let fake = FakeControl::new();
    let backend = fake.clone();
    let mut h = Harness::builder()
        .with_size(vec2(w, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            App::without_link(cc, Mode::Main)
                .led_log(log.clone())
                .audio_backend(backend.backend())
                .settings_store(Store::at(path.clone()))
        });
    h.step();
    let mut r = Rig {
        h,
        sink,
        fake,
        _logger: logger,
    };
    r.until("the settings line", |r| !r.lines("settings").is_empty());
    r
}

impl Rig {
    fn lines(&self, kind: &str) -> Vec<String> {
        common::kind_texts(&self.sink.lines(), kind)
    }

    fn count(&self, kind: &str, line: &str) -> usize {
        self.lines(kind).iter().filter(|l| *l == line).count()
    }

    fn until(&mut self, what: &str, cond: impl Fn(&Self) -> bool) {
        let t0 = Instant::now();
        while !cond(self) {
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "timed out waiting for {what}; settings lines {:?}",
                self.lines("settings")
            );
            self.h.step();
            std::thread::yield_now();
        }
    }

    /// Waits for the `n`-th `kind` line equal to `line`.
    fn until_line(&mut self, kind: &str, line: &str, n: usize) {
        let what = format!("{n} × {kind} {line}");
        self.until(&what, |r| r.count(kind, line) >= n);
    }

    fn click(&mut self, name: &str) {
        self.h.get_by_role_and_label(Role::Button, name).click();
        self.steps();
    }

    /// A focus request lands one frame later: at least two frames.
    fn steps(&mut self) {
        for _ in 0..3 {
            self.h.step();
        }
    }

    fn focused(&self) -> Option<egui::Id> {
        self.h.ctx.memory(|m| m.focused())
    }

    fn load_example(&mut self, i: usize) {
        let n = self.lines("song").len();
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.until("the example", |r| {
            r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn open_midi(&mut self, dir: &Dir) {
        let path = dir.0.join("two.mid");
        std::fs::write(&path, two_tracks()).unwrap();
        let n = self.lines("song").len();
        self.h.state_mut().open_path(path);
        self.until("the MIDI file", |r| {
            r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn rail_shown(&self) -> bool {
        self.h.query_by_label(song_rail::EXPAND).is_some()
    }
}

// A tiny SMF writer (as in G.29).
fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

fn melody(title: &str, ch: u8, keys: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend([0x00, 0xFF, 0x03, title.len() as u8]);
    data.extend(title.as_bytes());
    for k in keys {
        data.extend(vlq(0));
        data.extend([0x90 | ch, *k, 90]);
        data.extend(vlq(100));
        data.extend([0x80 | ch, *k, 0]);
    }
    data.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

fn two_tracks() -> Vec<u8> {
    let tracks = [
        melody("Bass", 1, &[30, 31, 32]),
        melody("Tune", 0, &[72, 74, 76, 77]),
    ];
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(100u16.to_be_bytes());
    for t in &tracks {
        out.extend(t);
    }
    out
}

/// AC 2, 4, 5: the collapse chevron collapses and saves `true` on the
/// settings thread (the file written atomically, other lines kept); the
/// expand chevron expands, saves `false` and focuses the collapse chevron.
#[test]
fn g40_chevrons_collapse_expand_and_save() {
    let d = Dir::new("save");
    std::fs::write(d.settings(), "# mine\nvolume = 80\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    assert_eq!(
        r.lines("settings"),
        ["loaded song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=false"]
    );
    assert!(!r.h.state().rail_collapsed());
    assert!(!r.rail_shown());
    r.click(song_rail::COLLAPSE);
    assert!(r.h.state().rail_collapsed());
    r.until_line(
        "settings",
        "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false",
        1,
    );
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "# mine\nvolume = 80\nsong_rail = true\n"
    );
    assert!(!d.0.join("settings.toml.tmp").exists());
    assert!(r.rail_shown());
    assert!(r.h.query_by_label(song_rail::COLLAPSE).is_none());
    r.click(song_rail::EXPAND);
    assert!(!r.h.state().rail_collapsed());
    r.until_line(
        "settings",
        "saved song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=false",
        1,
    );
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "# mine\nvolume = 80\nsong_rail = false\n"
    );
    assert!(!r.rail_shown());
    assert!(
        r.h.get_by_role_and_label(Role::Button, song_rail::COLLAPSE)
            .is_focused(),
        "the keyboard user stays at the same place"
    );
    assert_eq!(
        r.count(
            "settings",
            "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"
        ),
        1
    );
    assert!(r.lines("settings").iter().all(|l| !l.starts_with("error")));
}

/// AC 4: each icon expands the panel and focuses its control there (Open
/// never opens the file dialog).
#[test]
fn g40_icons_focus_their_controls() {
    let d = Dir::new("icons");
    let mut r = rig(d.settings(), 1100.0);
    r.open_midi(&d);
    for (item, role, name) in [
        (RailItem::Open, Role::Button, "Open\u{2026}"),
        (RailItem::Track, Role::ComboBox, "Track"),
        (RailItem::Transpose, Role::Button, "Auto"),
        (RailItem::Tempo, Role::TextInput, "BPM"),
    ] {
        r.click(song_rail::COLLAPSE);
        assert!(r.rail_shown(), "{item:?}");
        r.click(item.name());
        assert!(!r.h.state().rail_collapsed(), "{item:?}");
        assert!(!r.rail_shown(), "{item:?}");
        assert!(
            r.h.get_by_role_and_label(role, name).is_focused(),
            "{item:?}: {name} not focused ({:?})",
            r.focused()
        );
    }
    assert!(!r.h.state().dialog_open(), "Open does not open the dialog");
    // Leave the BPM field without a commit.
    r.h.key_press(Key::Tab);
    r.steps();
    assert_eq!(r.h.state().target_settings().tempo_pct, 100);
}

/// AC 4: collapsing with the focus inside the panel (a control, or the
/// chevron itself by Enter) moves it to the rail's expand chevron; a
/// mouse collapse with the focus elsewhere leaves it alone.
#[test]
fn g40_collapse_moves_the_focus() {
    let d = Dir::new("focus");
    let mut r = rig(d.settings(), 1100.0);
    r.load_example(0);
    r.h.get_by_role_and_label(Role::Button, "Auto").focus();
    r.steps();
    assert!(r.h.get_by_role_and_label(Role::Button, "Auto").is_focused());
    r.click(song_rail::COLLAPSE);
    assert!(r.rail_shown());
    assert_eq!(r.focused(), Some(song_rail::expand_id()));
    // Enter on the expand chevron: the collapse chevron; Enter on it: the
    // expand chevron again.
    r.h.key_press(Key::Enter);
    r.steps();
    assert!(!r.rail_shown());
    assert!(
        r.h.get_by_role_and_label(Role::Button, song_rail::COLLAPSE)
            .is_focused()
    );
    r.h.key_press(Key::Enter);
    r.steps();
    assert!(r.rail_shown());
    assert_eq!(r.focused(), Some(song_rail::expand_id()));
    // A mouse expand and collapse with nothing focused.
    r.h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    r.click(song_rail::EXPAND);
    r.h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    r.steps();
    r.click(song_rail::COLLAPSE);
    assert!(r.rail_shown());
    assert_eq!(r.focused(), None);
}

/// AC 5: a fresh app on the same store starts collapsed; a bad file is
/// ignored (expanded) and left alone until the owner changes the state.
#[test]
fn g40_fresh_app_and_bad_file() {
    let d = Dir::new("fresh");
    {
        let mut r = rig(d.settings(), 1100.0);
        r.click(song_rail::COLLAPSE);
        r.until_line(
            "settings",
            "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false",
            1,
        );
    }
    let r = rig(d.settings(), 1100.0);
    assert_eq!(
        r.lines("settings"),
        ["loaded song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"]
    );
    assert!(r.h.state().rail_collapsed());
    assert!(r.rail_shown());
    drop(r);
    std::fs::write(d.settings(), "song_rail = maybe\nwhat\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    assert_eq!(
        r.lines("settings"),
        ["ignored reason=\"line 1: song_rail is not a boolean or an integer\""]
    );
    assert!(!r.rail_shown());
    for _ in 0..5 {
        r.h.step();
    }
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "song_rail = maybe\nwhat\n",
        "never overwritten by itself"
    );
    r.click(song_rail::COLLAPSE);
    r.until_line(
        "settings",
        "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false",
        1,
    );
    // Review 2026-11-29 (D1 amended): the line that could not be parsed is
    // kept commented out, so the next launch loads the file; review
    // 2026-11-30: every key is written from the session.
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "song_rail = true\n# ignored: what\ncountdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
    );
    drop(r);
    let r = rig(d.settings(), 1100.0);
    assert_eq!(
        r.lines("settings"),
        ["loaded song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"]
    );
    assert!(r.rail_shown());
    drop(r);
    // A file that cannot be read at all (not UTF-8): moved aside to
    // `settings.toml.bad` on the first save, a fresh file written.
    std::fs::write(d.settings(), [b'#', 0xff, b'\n']).unwrap();
    let mut r = rig(d.settings(), 1100.0);
    assert_eq!(r.lines("settings"), ["ignored reason=\"not UTF-8\""]);
    assert!(!r.rail_shown());
    r.click(song_rail::COLLAPSE);
    r.until_line(
        "settings",
        "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false",
        1,
    );
    assert_eq!(
        r.lines("settings")[1..],
        [
            "moved to=settings.toml.bad reason=\"not UTF-8\"".to_owned(),
            "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"
                .to_owned()
        ]
    );
    assert_eq!(
        std::fs::read(d.0.join("settings.toml.bad")).unwrap(),
        [b'#', 0xff, b'\n']
    );
    drop(r);
    let r = rig(d.settings(), 1100.0);
    assert_eq!(
        r.lines("settings"),
        ["loaded song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"]
    );
}

/// Review 2026-11-29: saves still pending at quit: only the newest is kept
/// and the exit writes it (a bounded wait), so the file holds the state the
/// app showed last.
#[test]
fn g40_exit_writes_the_newest_state() {
    let d = Dir::new("exit");
    let mut r = rig(d.settings(), 1100.0);
    r.click(song_rail::COLLAPSE);
    r.click(song_rail::EXPAND);
    r.click(song_rail::COLLAPSE);
    r.click(song_rail::EXPAND);
    assert!(!r.h.state().rail_collapsed());
    assert!(r.h.state_mut().shut_down_settings(), "ended in time");
    assert_eq!(
        std::fs::read_to_string(d.settings()).unwrap(),
        "song_rail = false\n"
    );
    assert!(r.h.state_mut().shut_down_settings(), "already ended");
}

/// AC 4: no focus request while a dialog is open: an icon activated with a
/// dialog up expands the panel but leaves the focus alone, also after the
/// dialog closes.
#[test]
fn g40_no_focus_request_under_a_dialog() {
    let d = Dir::new("dialog");
    std::fs::write(d.settings(), "song_rail = true\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    r.load_example(0);
    assert!(r.rail_shown());
    // The dialog opens in the frame the icon is clicked (a later click
    // never reaches the rail under the dialog).
    r.h.state_mut()
        .modals_mut()
        .request(gallery::readiness_dialog());
    r.click("Tempo");
    assert!(r.h.state().modals().is_open());
    assert!(!r.h.state().rail_collapsed(), "the expand still happens");
    let bpm = r.h.get_by_role_and_label(Role::TextInput, "BPM");
    assert!(!bpm.is_focused());
    // Close the dialog: the focus request was dropped, not deferred.
    r.h.key_press(Key::Escape);
    r.steps();
    assert!(!r.h.state().modals().is_open());
    r.steps();
    assert!(
        !r.h.get_by_role_and_label(Role::TextInput, "BPM")
            .is_focused(),
        "{:?}",
        r.focused()
    );
}

/// AC 1, D2: from 1280 pt up the full panel shows, with no chevron and the
/// stored flag kept (nothing saved); narrowing again brings the rail back.
#[test]
fn g40_wide_window_keeps_the_flag() {
    let d = Dir::new("wide");
    std::fs::write(d.settings(), "song_rail = true\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    assert!(r.rail_shown());
    r.h.set_size(vec2(1400.0, 800.0));
    r.steps();
    assert!(!r.rail_shown());
    assert!(r.h.query_by_label(song_rail::COLLAPSE).is_none());
    // The panel's pill and the empty state's.
    assert_eq!(
        r.h.query_all_by_role_and_label(Role::Button, "Open\u{2026}")
            .count(),
        2
    );
    assert!(r.h.state().rail_collapsed(), "the flag is kept");
    // The eframe rig at exactly 1280 pt is full width too.
    r.h.set_size(vec2(1280.0, 800.0));
    r.steps();
    assert!(!r.rail_shown());
    assert!(r.h.query_by_label(song_rail::COLLAPSE).is_none());
    r.h.set_size(vec2(1100.0, 800.0));
    r.steps();
    assert!(r.rail_shown());
    for _ in 0..5 {
        r.h.step();
    }
    assert!(
        r.lines("settings").iter().all(|l| !l.starts_with("saved")),
        "{:?}",
        r.lines("settings")
    );
}

/// AC 6: the Tab order: the three LEDs, the Settings gear (Story 5.13, on
/// purpose), then the rail's chevron and Open (the disabled icons skipped
/// with no song), then the note view.
#[test]
fn g40_tab_order_through_the_rail() {
    let d = Dir::new("tab");
    std::fs::write(d.settings(), "song_rail = true\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    let mut seen = Vec::new();
    for _ in 0..7 {
        r.h.key_press(Key::Tab);
        r.h.step();
        r.h.step();
        seen.push(r.focused());
    }
    assert_eq!(
        seen[3],
        Some(ocb_app::ui::status_strip::gear_id()),
        "{seen:?}"
    );
    assert_eq!(seen[4], Some(song_rail::expand_id()), "{seen:?}");
    assert_eq!(seen[5], Some(song_rail::button_id(RailItem::Open)));
    assert!(seen[6].is_some());
    for item in [RailItem::Track, RailItem::Transpose, RailItem::Tempo] {
        assert!(
            !seen.contains(&Some(song_rail::button_id(item))),
            "{item:?}"
        );
    }
    // With a song, all four are stops (Track off for a text score).
    r.load_example(0);
    r.h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    r.steps();
    let mut seen = Vec::new();
    for _ in 0..8 {
        r.h.key_press(Key::Tab);
        r.h.step();
        r.h.step();
        seen.push(r.focused());
    }
    assert_eq!(
        seen[4..8],
        [
            Some(song_rail::expand_id()),
            Some(song_rail::button_id(RailItem::Open)),
            Some(song_rail::button_id(RailItem::Transpose)),
            Some(song_rail::button_id(RailItem::Tempo)),
        ],
        "{seen:?}"
    );
    // A MIDI song: Track is on and a Tab stop between Open and Transpose.
    r.open_midi(&d);
    r.h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    r.steps();
    let mut seen = Vec::new();
    for _ in 0..9 {
        r.h.key_press(Key::Tab);
        r.h.step();
        r.h.step();
        seen.push(r.focused());
    }
    assert_eq!(
        seen[4..9],
        [
            Some(song_rail::expand_id()),
            Some(song_rail::button_id(RailItem::Open)),
            Some(song_rail::button_id(RailItem::Track)),
            Some(song_rail::button_id(RailItem::Transpose)),
            Some(song_rail::button_id(RailItem::Tempo)),
        ],
        "{seen:?}"
    );
}

/// AC 7: collapsed, Listen plays the preview and Esc stops it.
#[test]
fn g40_listen_and_stop_collapsed() {
    let d = Dir::new("listen");
    std::fs::write(d.settings(), "song_rail = true\n").unwrap();
    let mut r = rig(d.settings(), 1100.0);
    r.load_example(1);
    assert!(r.rail_shown());
    r.click(LISTEN_LABEL);
    r.until("the preview", |r| {
        r.lines("preview")
            .iter()
            .any(|l| l == "play from_us=0 trigger=listen")
    });
    assert!(r.fake.playing());
    r.h.key_press(Key::Escape);
    r.h.step();
    r.until("the stop", |r| {
        r.lines("preview")
            .iter()
            .any(|l| l.starts_with("end ") && l.ends_with("reason=stop"))
    });
    assert!(
        r.lines("stop")
            .iter()
            .any(|l| l.starts_with("requested source=esc"))
    );
    assert!(r.rail_shown(), "the rail stays");
    assert!(r.h.state().rail_collapsed());
}
