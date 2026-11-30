//! G.36 (Story 5.11 AC 1–6): the PC preview in the app. `App::
//! without_link` with the real loader and the **fake** audio backend
//! (`ocb_audio::fake`): no device is ever opened and the clock moves only
//! when the test advances it. Every wait polls frames until the `preview`
//! (or `song`) line is in (20 s bound, `yield_now`, never a sleep; E4-A4).
//! The audio thread and the logger write from their own threads, so the
//! checks look for lines, never for their order across threads.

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
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::preview::{AUDIO_ERROR, LISTEN_LABEL, PLAY_PREVIEW, Preview, RETRY, STOP_PREVIEW};
use ocb_app::song::{EXAMPLES, SongEdit};
use ocb_app::ui::layout::regions;
use ocb_app::ui::{note_view, roll};
use ocb_audio::fake::FakeControl;
use ocb_services::log::{Logger, MemorySink};

struct Rig {
    h: Harness<'static, App>,
    sink: MemorySink,
    fake: FakeControl,
    _logger: Logger,
}

fn rig() -> Rig {
    let sink = MemorySink::new();
    let logger = Logger::spawn(Box::new(sink.clone()), false, None);
    let log = logger.handle();
    let fake = FakeControl::new();
    let backend = fake.clone();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(10_000)
        .build_eframe(move |cc| {
            App::without_link(cc, Mode::Main)
                .led_log(log.clone())
                .audio_backend(backend.backend())
        });
    h.step();
    Rig {
        h,
        sink,
        fake,
        _logger: logger,
    }
}

impl Rig {
    fn lines(&self, kind: &str) -> Vec<String> {
        common::kind_texts(&self.sink.lines(), kind)
    }

    fn has(&self, kind: &str, head: &str) -> bool {
        self.lines(kind).iter().any(|l| l.starts_with(head))
    }

    fn count(&self, kind: &str, head: &str) -> usize {
        self.lines(kind)
            .iter()
            .filter(|l| l.starts_with(head))
            .count()
    }

    fn until(&mut self, what: &str, cond: impl Fn(&Self) -> bool) {
        let t0 = Instant::now();
        while !cond(self) {
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "timed out waiting for {what}; preview lines {:?}",
                self.lines("preview")
            );
            self.h.step();
            std::thread::yield_now();
        }
    }

    /// Waits for the `n`-th line starting with `head`.
    fn until_line(&mut self, kind: &str, head: &str, n: usize) {
        let what = format!("{n} × {kind} {head}");
        self.until(&what, |r| r.count(kind, head) >= n);
        self.h.step();
    }

    fn load_example(&mut self, i: usize) {
        let n = self.lines("song").len();
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.until("the example", |r| {
            r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn click(&mut self, name: &str) {
        self.h.get_by_role_and_label(Role::Button, name).click();
        self.h.step();
    }

    fn space(&mut self) {
        self.h.key_press(Key::Space);
        self.h.step();
    }

    /// Plays `us` of the preview and lets the app draw it.
    fn advance(&mut self, us: u64) {
        self.fake.advance_us(us);
        self.h.step();
    }

    fn duration(&self) -> u64 {
        self.h.state().song().unwrap().duration_us()
    }

    /// The Roll's layout at 1280×800 (19 lanes, an example's zones).
    fn ruler_click(&mut self, dx: f32) {
        let card = regions(self.h.ctx.content_rect()).note_card;
        let body = egui::Rect::from_min_max(
            egui::pos2(card.left(), note_view::header_rect(card).bottom()),
            card.max,
        );
        let lay = roll::layout(body, 19, roll::Zones::default());
        let p = egui::pos2(lay.lanes.left() + dx, lay.ruler.center().y);
        self.h.input_mut().events.push(Event::PointerMoved(p));
        self.h.step();
        for pressed in [true, false] {
            self.h.input_mut().events.push(Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.h.step();
        }
    }
}

/// AC 1, 3: Listen starts the preview from the cursor, the playhead and
/// the time follow the audio clock, Listen again stops it and the cursor
/// stays at the stop point; nothing goes to the Switch.
#[test]
fn g36_listen_plays_and_stops() {
    let mut r = rig();
    // No song: Listen is disabled and does nothing.
    r.click(LISTEN_LABEL);
    assert!(r.lines("preview").is_empty());
    assert_eq!(r.fake.plays(), 0);
    r.load_example(1);
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=0 trigger=listen", 1);
    assert!(r.has("preview", "device open rate=48000"));
    assert!(r.h.state().preview().playing());
    assert!(r.fake.playing());
    // The default `preview_volume` (Story 5.13): 80 %.
    assert!((r.fake.volume() - 0.8).abs() < f32::EPSILON);
    // Toggled on while playing.
    let node = r.h.get_by_role_and_label(Role::Button, LISTEN_LABEL);
    assert_eq!(
        node.accesskit_node().data().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    // The clock: 2 s in, the playhead and the header time follow.
    r.advance(2_000_000);
    assert_eq!(r.h.state().preview_position_us(), Some(2_000_000));
    let time = note_view::time_text(Some(r.duration()), 2_000_000);
    let _ = r.h.get_by_role_and_label(Role::Label, &time);
    // The cursor does not move while it plays.
    assert_eq!(r.h.state().cursor_us(), 0);
    r.click(LISTEN_LABEL);
    r.until_line("preview", "end at_us=2000000 reason=listen", 1);
    assert_eq!(r.h.state().preview(), Preview::Idle);
    assert!(!r.fake.playing());
    // A user stop leaves the cursor at the stop point.
    assert_eq!(r.h.state().cursor_us(), 2_000_000);
    assert!(r.has("song", "cursor us=2000000 source=preview"));
    // Nothing went to the Switch: no pad line, no STOP request.
    assert!(r.lines("pad").is_empty(), "{:?}", r.lines("pad"));
    assert!(r.lines("stop").is_empty(), "{:?}", r.lines("stop"));
    // The next Listen continues from there.
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=2000000 trigger=listen", 1);
}

/// AC 2, 4: the header ▶ / ■ and Space start and stop it; ▶ is off while
/// it plays and ■ while idle.
#[test]
fn g36_header_and_space() {
    let mut r = rig();
    r.load_example(1);
    let enabled = |r: &Rig, name: &str| {
        !r.h.get_by_role_and_label(Role::Button, name)
            .accesskit_node()
            .is_disabled()
    };
    assert!(enabled(&r, PLAY_PREVIEW));
    assert!(!enabled(&r, STOP_PREVIEW));
    r.click(PLAY_PREVIEW);
    r.until_line("preview", "play from_us=0 trigger=header", 1);
    assert!(!enabled(&r, PLAY_PREVIEW));
    assert!(enabled(&r, STOP_PREVIEW));
    r.advance(500_000);
    r.click(STOP_PREVIEW);
    r.until_line("preview", "end at_us=500000 reason=header", 1);
    assert!(enabled(&r, PLAY_PREVIEW));
    r.space();
    r.until_line("preview", "play from_us=500000 trigger=space", 1);
    r.advance(250_000);
    r.space();
    r.until_line("preview", "end at_us=750000 reason=space", 1);
    assert_eq!(r.h.state().cursor_us(), 750_000);
}

/// AC 1 (D5): Esc and the STOP button stop the preview and still request
/// STOP.
#[test]
fn g36_esc_stops_the_preview() {
    let mut r = rig();
    r.load_example(1);
    r.space();
    r.until_line("preview", "play from_us=0 trigger=space", 1);
    r.advance(300_000);
    r.h.key_press(Key::Escape);
    r.h.step();
    r.until_line("preview", "end at_us=300000 reason=stop", 1);
    assert!(r.has("stop", "requested source=esc"));
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=300000 trigger=listen", 1);
    r.click("Stop");
    r.until_line("preview", "end at_us=300000 reason=stop", 2);
    assert!(r.has("stop", "requested source=button"));
}

/// AC 1 (D5): the end of the song puts the cursor back where the preview
/// started; a ruler click while it plays restarts from there.
#[test]
fn g36_end_and_ruler_restart() {
    let mut r = rig();
    r.load_example(1);
    r.ruler_click(100.0);
    r.until("the cursor", |r| r.h.state().cursor_us() > 0);
    let from = r.h.state().cursor_us();
    r.click(LISTEN_LABEL);
    r.until_line("preview", &format!("play from_us={from} trigger=listen"), 1);
    // A ruler click while playing: the play ends (`reason=ruler`, the
    // cursor stays at the click) and starts again there.
    r.advance(300_000);
    r.ruler_click(200.0);
    r.until("the new cursor", |r| r.h.state().cursor_us() != from);
    let again = r.h.state().cursor_us();
    r.until_line("preview", &format!("play from_us={again} trigger=ruler"), 1);
    assert!(r.has(
        "preview",
        &format!("end at_us={} reason=ruler", from + 300_000)
    ));
    assert_eq!(r.h.state().cursor_us(), again);
    // Past the end.
    r.advance(10 * r.duration());
    r.until_line("preview", "end at_us=", 2);
    let line = r
        .lines("preview")
        .into_iter()
        .rfind(|l| l.starts_with("end "))
        .unwrap();
    assert!(line.ends_with("reason=ended"), "{line}");
    assert_eq!(r.h.state().cursor_us(), again);
    assert_eq!(r.h.state().preview(), Preview::Idle);
}

/// AC 1: a settings result, a track change or a new song stops the
/// preview; the cursor is not moved by the stop.
#[test]
fn g36_edits_stop_the_preview() {
    let mut r = rig();
    r.load_example(1);
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=0 trigger=listen", 1);
    r.advance(1_000_000);
    r.h.state_mut().apply_edit(SongEdit::Transpose {
        from: None,
        to: Some(0),
    });
    r.until_line("preview", "end at_us=1000000 reason=settings", 1);
    assert_eq!(r.h.state().cursor_us(), 0);
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=0 trigger=listen", 2);
    // A new song (the chips are gone with a song loaded: open a file).
    let dir = std::env::temp_dir().join(format!("bonooru-g36-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("other.txt");
    std::fs::write(&path, EXAMPLES[0].text).unwrap();
    r.h.state_mut().open_path(path);
    r.until_line("preview", "end at_us=0 reason=song", 1);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(r.h.state().preview(), Preview::Idle);
}

/// AC 5: an output that can't open shows the header line with Retry and
/// nothing plays; Retry opens and plays; no playing state without output.
#[test]
fn g36_failure_and_retry() {
    let mut r = rig();
    r.load_example(1);
    r.fake.fail_open(Some("busy"));
    r.click(LISTEN_LABEL);
    r.until_line("preview", "device error reason=busy", 1);
    assert_eq!(r.h.state().audio_error(), Some("busy"));
    assert_eq!(r.h.state().preview(), Preview::Idle);
    assert_eq!(r.count("preview", "play "), 0);
    assert!(!r.fake.playing());
    let _ = r.h.get_by_role_and_label(Role::Label, AUDIO_ERROR);
    let retry = r.h.get_by_role_and_label(Role::Button, RETRY);
    assert!(!retry.accesskit_node().is_disabled());
    // Retry while it still fails: the line stays.
    r.click(RETRY);
    r.until_line("preview", "device error reason=busy", 2);
    r.fake.fail_open(None);
    r.click(RETRY);
    r.until_line("preview", "play from_us=0 trigger=retry", 1);
    assert_eq!(r.h.state().audio_error(), None);
    assert!(r.h.query_by_label(AUDIO_ERROR).is_none());
    assert!(r.h.query_by_label(RETRY).is_none());
    // A stream failure while playing: the play stops, the line comes back.
    r.advance(400_000);
    r.fake.stream_error(true, "stream invalidated");
    r.until_line("preview", "device error reason=stream invalidated", 1);
    assert!(r.has("preview", "end at_us=400000 reason=error"));
    let _ = r.h.get_by_role_and_label(Role::Label, AUDIO_ERROR);
    assert_eq!(r.h.state().preview(), Preview::Idle);
}

/// AC 5: a new default device reopens the output by itself and clears the
/// line, without playing.
#[test]
fn g36_device_change_clears_the_error() {
    let mut r = rig();
    r.load_example(1);
    r.fake.fail_open(Some("gone"));
    r.space();
    r.until_line("preview", "device error reason=gone", 1);
    r.fake.fail_open(None);
    r.fake.set_device(Some("headphones"));
    r.until_line("preview", "device reopened", 1);
    assert_eq!(r.h.state().audio_error(), None);
    assert!(r.h.query_by_label(AUDIO_ERROR).is_none());
    assert!(!r.fake.playing());
    assert_eq!(r.h.state().preview(), Preview::Idle);
}

/// AC 4: Space typed in the BPM field is text, not the preview.
#[test]
fn g36_space_in_the_bpm_field() {
    let mut r = rig();
    r.load_example(0);
    r.h.get_by_role(Role::TextInput).click();
    r.h.step();
    r.h.input_mut().events.push(Event::Key {
        key: Key::Space,
        physical_key: Some(Key::Space),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    r.h.input_mut().events.push(Event::Text(" ".to_owned()));
    r.h.step();
    for _ in 0..4 {
        r.h.step();
    }
    assert!(r.lines("preview").is_empty(), "{:?}", r.lines("preview"));
    assert_eq!(r.fake.plays(), 0);
}

/// AC 1: the Roll's view follows the playhead: past the visible span it
/// pages so the playhead sits 10 % in.
#[test]
fn g36_view_follows_the_playhead() {
    let mut r = rig();
    // A minute-long score, so the page is not held back by the song's end.
    let dir = std::env::temp_dir().join(format!("bonooru-g36v-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("long.txt");
    std::fs::write(
        &path,
        format!("tempo 120\n{}\n", "B5:500 D6:500 ".repeat(60)),
    )
    .unwrap();
    let n = r.lines("song").len();
    r.h.state_mut().open_path(path);
    r.until("the file", |r| {
        r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
    });
    r.h.step();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(r.h.state().roll_view().start_us, 0);
    let card = regions(r.h.ctx.content_rect()).note_card;
    let body = egui::Rect::from_min_max(
        egui::pos2(card.left(), note_view::header_rect(card).bottom()),
        card.max,
    );
    let lay = roll::layout(body, 19, roll::Zones::default());
    let span = roll::span_us(lay.lanes.width(), r.h.state().roll_view().px_per_s);
    let d = r.duration();
    assert!(
        d > span + 1_000_000,
        "the example must be longer than the view"
    );
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=0 trigger=listen", 1);
    r.advance(span + 500_000);
    r.h.step();
    let start = r.h.state().roll_view().start_us;
    let p = r.h.state().preview_position_us().unwrap();
    assert!(start > 0, "the view did not page");
    assert!(p >= start && p < start + span, "{p} not in {start}+{span}");
    // The playhead lands 10 % in (or as far as the end of the song lets
    // the view go).
    let want = roll::clamp_start(p as f64 - span as f64 * 0.1, d, span);
    assert_eq!(start, want);
    assert!(want < d - span, "the end clamped the page");
}

fn vlq(mut v: u32) -> Vec<u8> {
    let mut out = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        out.insert(0, (v & 0x7F) as u8 | 0x80);
        v >>= 7;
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

/// A MIDI file with two melody rows.
fn two_rows() -> Vec<u8> {
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(2u16.to_be_bytes());
    bytes.extend(100u16.to_be_bytes());
    bytes.extend(melody(0, &[72, 74, 76, 77, 79]));
    bytes.extend(melody(1, &[79, 81, 83, 84, 86]));
    bytes
}

/// Review 2026-11-29 (M6): a track change stops the preview and leaves the
/// cursor alone.
#[test]
fn g36_track_change_stops_the_preview() {
    let mut r = rig();
    let dir = std::env::temp_dir().join(format!("bonooru-g36t-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("two.mid");
    std::fs::write(&path, two_rows()).unwrap();
    let n = r.lines("song").len();
    r.h.state_mut().open_path(path);
    r.until("the file", |r| {
        r.lines("song").len() > n && r.h.state().song().is_some() && !r.h.state().loading()
    });
    let _ = std::fs::remove_dir_all(&dir);
    let row = r.h.state().song().unwrap().track.unwrap();
    r.click(LISTEN_LABEL);
    r.until_line("preview", "play from_us=0 trigger=listen", 1);
    r.advance(200_000);
    r.h.state_mut().choose_track(1 - row);
    r.until_line("preview", "end at_us=200000 reason=track", 1);
    r.until("the track", |r| {
        r.h.state().song().unwrap().track == Some(1 - row)
    });
    assert_eq!(r.h.state().cursor_us(), 0);
    assert_eq!(r.h.state().preview(), Preview::Idle);
}

/// Review 2026-11-29 (M5): Space pressed again while the stop is on its
/// way never restarts from the old cursor: every play starts at 0 or at
/// the stop point, and the stop's end line and cursor rule are kept.
#[test]
fn g36_space_during_a_stop() {
    let mut r = rig();
    r.load_example(1);
    r.space();
    r.until_line("preview", "play from_us=0 trigger=space", 1);
    r.advance(600_000);
    // The stop is held on its way: a second press does nothing.
    r.fake.hold_stops();
    r.space();
    r.until("stopping", |r| {
        matches!(r.h.state().preview(), Preview::Stopping { .. })
    });
    r.space();
    for _ in 0..4 {
        r.h.step();
    }
    assert!(matches!(r.h.state().preview(), Preview::Stopping { .. }));
    assert_eq!(r.count("preview", "play "), 1);
    r.fake.release_stops();
    r.until_line("preview", "end at_us=600000 reason=space", 1);
    assert_eq!(r.h.state().cursor_us(), 600_000);
    // The next press continues from the stop point.
    r.space();
    r.until_line("preview", "play from_us=600000 trigger=space", 1);
    let plays: Vec<String> = r
        .lines("preview")
        .into_iter()
        .filter(|l| l.starts_with("play "))
        .collect();
    assert_eq!(plays[0], "play from_us=0 trigger=space");
    for l in &plays[1..] {
        assert!(l.starts_with("play from_us=600000 "), "{plays:?}");
    }
}
