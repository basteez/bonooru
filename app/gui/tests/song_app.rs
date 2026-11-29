//! G.29 (Story 5.7 AC 2–8, 10): opening songs in the app. A fake file
//! picker answers the dialog; the loader is the real thread (it reads temp
//! files written here, never a real dialog). Every wait polls frames until
//! the loader's result and its log line are in, with a generous bound and
//! no sleep (E4-A4).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::loader::{FilePicker, Picked};
use ocb_app::song::SongKind;
use ocb_app::ui::theme;
use ocb_services::log::{Logger, MemorySink};

/// Answers each dialog with the next queued answer (cancelled when none).
#[derive(Clone, Debug, Default)]
struct FakePicker {
    answers: Arc<Mutex<VecDeque<Picked>>>,
    opened: Arc<AtomicUsize>,
}

impl FakePicker {
    fn answer(&self, p: Picked) {
        self.answers.lock().unwrap().push_back(p);
    }
    fn opened(&self) -> usize {
        self.opened.load(Ordering::SeqCst)
    }
}

impl FilePicker for FakePicker {
    fn open(&mut self, _: &eframe::Frame, reply: SyncSender<Picked>, waker: Box<dyn Fn() + Send>) {
        self.opened.fetch_add(1, Ordering::SeqCst);
        let a = self.answers.lock().unwrap().pop_front().flatten();
        let _ = reply.try_send(a);
        waker();
    }
}

/// A dropped file as egui-winit hands it over (path only).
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
    sink: MemorySink,
    picker: FakePicker,
    _logger: Logger,
    dir: PathBuf,
}

/// The rig's temp directory (unique per test).
fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bonooru-g29-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rig(name: &str) -> Rig {
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let picker = FakePicker::default();
    let p = picker.clone();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            App::without_link(cc, Mode::Main)
                .led_log(log.clone())
                .file_picker(Box::new(p.clone()))
        });
    h.step();
    Rig {
        h,
        sink,
        picker,
        _logger: logger,
        dir: temp_dir(name),
    }
}

impl Rig {
    fn song_lines(&self) -> Vec<String> {
        common::kind_texts(&self.sink.lines(), "song")
    }

    /// Steps until `cond` holds (bounded: 20 s, never a sleep).
    fn until(&mut self, what: &str, cond: impl Fn(&Self) -> bool) {
        let t0 = Instant::now();
        while !cond(self) {
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "timed out waiting for {what}; song lines {:?}",
                self.song_lines()
            );
            self.h.step();
            std::thread::yield_now();
        }
    }

    /// Steps until the `n`-th `song` line is logged and the loader is idle.
    fn until_lines(&mut self, n: usize) {
        self.until(&format!("{n} song lines"), |r| {
            r.song_lines().len() >= n && !r.h.state().loading()
        });
        self.h.step();
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn click(&mut self, role: Role, label: &str) {
        self.h
            .get_all_by_role_and_label(role, label)
            .next()
            .unwrap()
            .click();
        self.h.step();
    }

    fn cmd_o(&mut self) {
        self.h.input_mut().events.push(Event::Key {
            key: Key::O,
            physical_key: Some(Key::O),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        self.h.input_mut().events.push(Event::Key {
            key: Key::O,
            physical_key: Some(Key::O),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        self.h.step();
    }

    fn drop_file(&mut self, p: &Path) {
        self.h
            .input_mut()
            .dropped_files
            .push(Arc::new(Dropped(p.to_path_buf())));
        self.h.step();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// A tiny SMF writer (as in C.33 / C.37).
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

fn smf(tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(100u16.to_be_bytes());
    for t in tracks {
        out.extend(t);
    }
    out
}

/// AC 5, 7, 8: a chip loads its example on the loader thread; the empty
/// state goes, the panel shows the file name, the header the duration.
#[test]
fn g29_example_chip() {
    let mut r = rig("chip");
    assert!(r.h.state().song().is_none());
    r.click(Role::Button, "Greensleeves");
    r.until_lines(1);
    let s = r.h.state().song().unwrap();
    assert_eq!(
        (s.kind, s.file.as_str()),
        (SongKind::Example, "greensleeves.txt")
    );
    let line = s.opened_line();
    let dur = ocb_app::song::clock(s.duration_us());
    assert_eq!(r.song_lines(), vec![line]);
    assert!(
        r.song_lines()[0]
            .starts_with("opened file=\"greensleeves.txt\" kind=example rows=0 track=- notes=")
    );
    // The empty state is gone; the panel and (Story 5.8) the Roll show it.
    assert!(
        r.h.query_by_label(ocb_app::ui::note_view::DROP_TITLE)
            .is_none()
    );
    assert!(r.h.query_by_label("Ode to Joy").is_none());
    let _ = r.h.get_by_role_and_label(Role::Label, "greensleeves.txt");
    let _ =
        r.h.get_by_role_and_label(Role::Label, &format!("0:00 / {dur}"));
    let notes = s.fit.notes.iter().filter(|n| n.pitch.is_some()).count();
    let canvas = r.h.get_by_role(Role::Canvas);
    assert!(
        canvas
            .accesskit_node()
            .label()
            .unwrap_or_default()
            .starts_with(&format!("Roll view, {notes} notes, ")),
        "{:?}",
        canvas.accesskit_node().label()
    );
    assert!(r.h.query_by_label("No song loaded").is_none());
    assert!(
        r.h.query_all_by_role(Role::ComboBox).next().is_none(),
        "no picker for text"
    );
    assert_eq!(r.picker.opened(), 0);
}

/// AC 2, 4: Cmd+O (consumed) and the Open… buttons open the dialog; a
/// chosen MIDI file loads with its melody row; the picker changes rows on
/// the loader thread; a cancelled dialog changes nothing.
#[test]
fn g29_open_and_track() {
    let mut r = rig("open");
    let bass = melody("Bass", 1, &[30, 31, 32]);
    let tune = melody("Tune", 0, &[72, 74, 76, 77]);
    let path = r.write("two.mid", &smf(&[bass, tune]));
    r.picker.answer(Some(path));
    r.cmd_o();
    assert_eq!(r.picker.opened(), 1, "Cmd+O opens the dialog");
    r.until_lines(1);
    let s = r.h.state().song().unwrap();
    assert_eq!(
        (s.kind, s.track, s.rows.len()),
        (SongKind::Midi, Some(1), 2)
    );
    assert_eq!(r.song_lines()[0], s.opened_line());
    // The picker: one ComboBox "Track" whose value is the chosen row.
    let label = s.rows[1].label();
    let low = s.rows[0].label();
    assert!(low.ends_with(" 0 % in range"), "{low}");
    let combo = r.h.get_by_role_and_label(Role::ComboBox, "Track");
    assert_eq!(
        combo.accesskit_node().value().as_deref(),
        Some(label.as_str())
    );
    combo.click();
    r.h.step();
    r.h.step();
    r.h.get_by_label(&low).click();
    r.h.step();
    r.until_lines(2);
    assert_eq!(r.h.state().song().unwrap().track, Some(0));
    assert_eq!(r.song_lines()[1], "track file=\"two.mid\" track=0");
    // A cancelled dialog (pill, then the empty state is gone so only the
    // pill exists): nothing changes.
    r.click(Role::Button, "Open\u{2026}");
    for _ in 0..5 {
        r.h.step();
    }
    assert_eq!(r.picker.opened(), 2);
    assert!(!r.h.state().dialog_open());
    assert_eq!(r.song_lines().len(), 2);
    assert_eq!(r.h.state().song().unwrap().file, "two.mid");
}

/// AC 3, 6: a drop loads the first file; a bad file shows the banner and
/// keeps the song; Dismiss closes it; a good load also clears it.
#[test]
fn g29_drop_and_banner() {
    let mut r = rig("drop");
    let good = r.write("tune.txt", b"# title: Tune\nC5/4 D5/4 E5/4");
    let bad = r.write("bad.mid", b"MThd\x00\x00");
    let xml = r.write("score.musicxml", b"<score-partwise/>");
    // Several files at once: the first counts.
    r.h.input_mut()
        .dropped_files
        .push(Arc::new(Dropped(good.clone())));
    r.h.input_mut()
        .dropped_files
        .push(Arc::new(Dropped(bad.clone())));
    r.h.step();
    r.until_lines(1);
    assert_eq!(r.h.state().song().unwrap().file, "tune.txt");
    assert_eq!(r.song_lines().len(), 1);
    r.drop_file(&bad);
    r.until_lines(2);
    assert_eq!(r.song_lines()[1], "error file=\"bad.mid\" reason=damaged");
    let text = "Couldn\u{2019}t open bad.mid: the file is damaged.";
    assert_eq!(r.h.state().banner(), Some(text));
    let _ = r.h.get_by_role_and_label(Role::Label, text);
    let _ =
        r.h.get_by_role_and_label(Role::Label, "Couldn\u{2019}t open");
    assert_eq!(
        r.h.state().song().unwrap().file,
        "tune.txt",
        "the song is kept"
    );
    r.click(Role::Button, "Dismiss");
    assert_eq!(r.h.state().banner(), None);
    r.h.step();
    assert!(r.h.query_by_label("Dismiss").is_none());
    // MusicXML: the export hint; a good load clears the banner.
    r.drop_file(&xml);
    r.until_lines(3);
    assert_eq!(
        r.song_lines()[2],
        "error file=\"score.musicxml\" reason=musicxml"
    );
    assert!(r.h.state().banner().unwrap().contains("export it to MIDI"));
    r.drop_file(&good);
    r.until_lines(4);
    assert_eq!(r.h.state().banner(), None);
    // A missing file.
    let gone = r.dir.join("gone.mid");
    r.drop_file(&gone);
    r.until_lines(5);
    assert_eq!(r.song_lines()[4], "error file=\"gone.mid\" reason=missing");
}

/// The banner over the empty state keeps the empty state (AC 6).
#[test]
fn g29_banner_over_empty_state() {
    let mut r = rig("empty-banner");
    let bad = r.write("x.bin", &[0xFF, 0xFE, 0x00]);
    r.drop_file(&bad);
    r.until_lines(1);
    assert!(r.h.state().song().is_none());
    let _ = r.h.get_by_label(ocb_app::ui::note_view::DROP_TITLE);
    let _ =
        r.h.get_by_label("Couldn\u{2019}t open x.bin: not a MIDI file or score.");
}

/// AC 3: a hovering file turns the drop zone amber-ink (empty state) and
/// outlines the card when a song is loaded.
#[test]
fn g29_hover_look() {
    let mut r = rig("hover");
    let amber = |r: &Rig| {
        common::shapes_flat(&r.h.output().shapes)
            .iter()
            .filter(|f| common::stroke_color(&f.shape) == Some(theme::AMBER_INK))
            .count()
    };
    assert_eq!(amber(&r), 0);
    r.h.input_mut()
        .hovered_files
        .push(egui::HoveredFile::default());
    r.h.step();
    let empty_hover = amber(&r);
    assert!(
        empty_hover > 10,
        "dashed drop zone in amber-ink: {empty_hover}"
    );
    r.h.input_mut().hovered_files.clear();
    r.h.step();
    assert_eq!(amber(&r), 0);
    r.click(Role::Button, "Ode to Joy");
    r.until_lines(1);
    assert_eq!(amber(&r), 0);
    r.h.input_mut()
        .hovered_files
        .push(egui::HoveredFile::default());
    r.h.step();
    assert!(amber(&r) > 10, "the card's dashed outline");
}

/// Review 2026-11-28: a track change queued for a song that a newer load
/// replaced is dropped (`song track … stale=1`), never shown over it; the
/// empty state's ink Open… opens the dialog.
#[test]
fn g29_stale_track_change() {
    let mut r = rig("stale");
    let a = r.write(
        "a.mid",
        &smf(&[
            melody("Low", 1, &[30, 31]),
            melody("Tune", 0, &[72, 74, 76]),
        ]),
    );
    let b = r.write("b.txt", b"# title: B\nC5/4 D5/4");
    r.picker.answer(Some(a));
    // Two Open… in the empty state: the second is the ink one.
    r.h.get_all_by_role_and_label(Role::Button, "Open\u{2026}")
        .nth(1)
        .unwrap()
        .click();
    r.h.step();
    assert_eq!(r.picker.opened(), 1, "the ink Open… opens the dialog");
    r.until_lines(1);
    assert_eq!(r.h.state().song().unwrap().file, "a.mid");
    // B is queued, then a row is picked for A before B comes back (the
    // picker's path, `choose_track`): the results come back as B, then A's
    // row, which is stale.
    {
        let app = r.h.state_mut();
        app.open_path(b);
        app.choose_track(0);
    }
    r.until_lines(3);
    let lines = r.song_lines();
    assert!(lines[1].starts_with("opened file=\"b.txt\""), "{lines:?}");
    assert_eq!(lines[2], "track file=\"a.mid\" track=0 stale=1");
    assert_eq!(r.h.state().song().unwrap().file, "b.txt");
}
