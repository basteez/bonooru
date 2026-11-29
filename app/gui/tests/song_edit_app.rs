//! G.34 (Story 5.10 AC 1–6): transpose and tempo in the app. `App::
//! without_link` with the real loader thread; every wait polls frames
//! until the result's `song` line is in (20 s bound, no sleep, E4-A4).
//! Each control applies one edit (`song edit …`) and recompiles (`song
//! settings …`); the BPM field takes a typed tempo; a result for a
//! replaced song is stale; a new song resets; a track change keeps the
//! settings; typing in the field sends no pad press; Esc there is STOP.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::app::{App, Mode};
use ocb_app::song::{self, EXAMPLES, Settings, SongEdit};
use ocb_app::ui::song_panel::{AUTO, INCREASE_TEMPO, RESET_TEMPO};
use ocb_services::log::{Logger, MemorySink};

struct Rig {
    h: Harness<'static, App>,
    sink: MemorySink,
    _logger: Logger,
}

fn rig() -> Rig {
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| App::without_link(cc, Mode::Main).led_log(log.clone()));
    h.step();
    Rig {
        h,
        sink,
        _logger: logger,
    }
}

impl Rig {
    fn song_lines(&self) -> Vec<String> {
        common::kind_texts(&self.sink.lines(), "song")
    }

    fn lines_starting(&self, head: &str) -> Vec<String> {
        self.song_lines()
            .into_iter()
            .filter(|l| l.starts_with(head))
            .collect()
    }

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

    /// Waits for the `n`-th `song settings` line and an idle loader.
    fn until_settings(&mut self, n: usize) {
        self.until(&format!("{n} settings lines"), |r| {
            r.lines_starting("settings ").len() >= n && !r.h.state().loading()
        });
        self.h.step();
    }

    fn load_example(&mut self, i: usize) {
        let n = self.song_lines().len();
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.until("the example", |r| {
            r.song_lines().len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn click(&mut self, name: &str) {
        self.h.get_by_role_and_label(Role::Button, name).click();
        self.h.step();
    }
}

fn shift_log(v: i8) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

/// AC 1, 4: a transpose button is one edit and one recompile; Auto goes
/// back.
#[test]
fn g34_transpose_buttons() {
    let mut r = rig();
    r.load_example(1);
    let auto = r.h.state().song().unwrap().fit.auto_shift;
    r.click("+1");
    r.until_settings(1);
    assert_eq!(
        r.lines_starting("edit "),
        vec![format!(
            "edit transpose from=auto to={}",
            shift_log(auto + 1)
        )]
    );
    let line = &r.lines_starting("settings ")[0];
    assert!(
        line.starts_with(&format!(
            "settings transpose={} shift={} tempo=100 in_range=",
            shift_log(auto + 1),
            auto + 1
        )),
        "{line}"
    );
    let s = r.h.state().song().unwrap();
    assert_eq!(s.fit.shift, auto + 1);
    assert_eq!(s.settings.transpose, Some(auto + 1));
    let _ =
        r.h.get_by_role_and_label(Role::Label, &song::transpose_text(auto + 1));
    r.click(AUTO);
    r.until_settings(2);
    assert_eq!(r.h.state().song().unwrap().settings.transpose, None);
    assert_eq!(r.h.state().song().unwrap().fit.shift, auto);
    assert_eq!(r.lines_starting("edit ").len(), 2);
    // Auto again changes nothing: no edit.
    r.click(AUTO);
    r.h.step();
    assert_eq!(r.lines_starting("edit ").len(), 2);
    // An edit to the settings already asked for is not an edit (the
    // `apply_edit` guard, also for callers other than the panel).
    r.h.state_mut()
        .apply_edit(SongEdit::Tempo { from: 100, to: 100 });
    r.h.state_mut().apply_edit(SongEdit::Transpose {
        from: None,
        to: None,
    });
    r.h.step();
    assert_eq!(r.lines_starting("edit ").len(), 2);
}

/// AC 2: + and Reset; the tempo scales the song.
#[test]
fn g34_tempo_and_reset() {
    let mut r = rig();
    r.load_example(0);
    let before = r.h.state().song().unwrap().duration_us();
    r.click(INCREASE_TEMPO);
    r.until_settings(1);
    assert_eq!(
        r.lines_starting("edit "),
        vec!["edit tempo from=100 to=105".to_owned()]
    );
    let s = r.h.state().song().unwrap();
    assert_eq!(s.settings.tempo_pct, 105);
    assert!(s.duration_us() < before);
    let _ = r.h.get_by_role_and_label(Role::Label, "105 %");
    r.click(RESET_TEMPO);
    r.until_settings(2);
    assert_eq!(r.h.state().song().unwrap().settings.tempo_pct, 100);
    assert_eq!(r.h.state().song().unwrap().duration_us(), before);
}

/// AC 2, 6: a typed BPM sets the tempo on Enter; typing sends no pad
/// press.
#[test]
fn g34_bpm_entry() {
    let mut r = rig();
    r.load_example(0);
    let base = r.h.state().song().unwrap().base.tempo_bpm;
    let bpm = base * 9 / 10;
    let want = song::pct_for(base, bpm);
    r.h.get_by_role(Role::TextInput).click();
    r.h.step();
    // Select the field's text so the typed number replaces it.
    r.h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    r.h.step();
    r.h.input_mut().events.push(Event::Text(bpm.to_string()));
    r.h.step();
    r.h.key_press(Key::Enter);
    r.h.step();
    r.until_settings(1);
    assert_eq!(
        r.lines_starting("edit "),
        vec![format!("edit tempo from=100 to={want}")]
    );
    assert_eq!(r.h.state().song().unwrap().settings.tempo_pct, want);
    let pads = common::kind_texts(&r.sink.lines(), "pad");
    assert!(pads.iter().all(|l| !l.starts_with("press")), "{pads:?}");
}

/// E4-A5: Esc in the focused BPM field is STOP.
#[test]
fn g34_esc_in_the_field_is_stop() {
    let mut r = rig();
    r.load_example(0);
    r.h.get_by_role(Role::TextInput).click();
    r.h.step();
    r.h.key_press(Key::Escape);
    r.h.step();
    r.until("the stop line", |r| {
        common::kind_texts(&r.sink.lines(), "stop")
            .iter()
            .any(|l| l.starts_with("requested source=esc"))
    });
}

fn write_temp(name: &str, text: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bonooru-g34-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

/// AC 5: a settings result for a replaced song is stale; the new song
/// starts at Auto and 100 %.
#[test]
fn g34_stale_and_reset_on_new_song() {
    let mut r = rig();
    r.load_example(1);
    let path = write_temp("other.txt", EXAMPLES[2].text);
    // In one frame: open another song, then an edit for the current one.
    r.h.state_mut().open_path(path);
    r.h.state_mut()
        .apply_edit(SongEdit::Tempo { from: 100, to: 120 });
    r.until("both results", |r| {
        r.lines_starting("settings ").len() == 1
            && r.h.state().song().is_some_and(|s| s.file == "other.txt")
            && !r.h.state().loading()
    });
    r.h.step();
    let line = &r.lines_starting("settings ")[0];
    assert!(line.ends_with(" stale=1"), "{line}");
    let s = r.h.state().song().unwrap();
    assert_eq!(s.settings, Settings::default());
    assert_eq!(r.h.state().target_settings(), Settings::default());
}

// A tiny SMF writer.
fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

fn melody(ch: u8, keys: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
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

/// AC 5: a track change keeps the transpose and the tempo.
#[test]
fn g34_track_keeps_settings() {
    let mut r = rig();
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(2u16.to_be_bytes());
    bytes.extend(100u16.to_be_bytes());
    bytes.extend(melody(0, &[72, 74, 76, 77, 79]));
    bytes.extend(melody(1, &[79, 81, 83, 84, 86]));
    let d = std::env::temp_dir().join(format!("bonooru-g34-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("two.mid");
    std::fs::write(&path, bytes).unwrap();
    let n = r.song_lines().len();
    r.h.state_mut().open_path(path);
    r.until("the MIDI file", |r| {
        r.song_lines().len() > n && !r.h.state().loading()
    });
    r.h.step();
    r.h.state_mut().apply_edit(SongEdit::Transpose {
        from: None,
        to: Some(-1),
    });
    r.h.state_mut()
        .apply_edit(SongEdit::Tempo { from: 100, to: 90 });
    r.until_settings(2);
    let row = usize::from(r.h.state().song().unwrap().track == Some(0));
    let n = r.lines_starting("track ").len();
    r.h.state_mut().choose_track(row);
    r.until("the track line", |r| {
        r.lines_starting("track ").len() > n && !r.h.state().loading()
    });
    r.h.step();
    let s = r.h.state().song().unwrap();
    assert_eq!(s.track, Some(row));
    assert_eq!(
        s.settings,
        Settings {
            transpose: Some(-1),
            tempo_pct: 90
        }
    );
    assert_eq!(s.fit.shift, -1);
}

/// AC 2: a fast enough tempo shows the too-short state.
#[test]
fn g34_too_short_appears() {
    let mut r = rig();
    let path = write_temp(
        "fast.txt",
        "tempo 120\nB5:70 D6:70 A5:70 C6:70 B5:70 D6:70\n",
    );
    let n = r.song_lines().len();
    r.h.state_mut().open_path(path);
    r.until("the song", |r| {
        r.song_lines().len() > n && !r.h.state().loading()
    });
    r.h.step();
    assert_eq!(r.h.state().song().unwrap().too_short_count(), 0);
    r.h.state_mut()
        .apply_edit(SongEdit::Tempo { from: 100, to: 150 });
    r.until_settings(1);
    let k = r.h.state().song().unwrap().too_short_count();
    assert!(k > 0, "150 % must make 70 ms notes (47 ms) too short");
    assert!(r.lines_starting("settings ")[0].ends_with(&format!("too_short={k}")));
    let _ =
        r.h.get_by_role_and_label(Role::Label, &song::too_short_text(k));
}
