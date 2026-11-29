//! G.31 (Story 5.8 AC 3, 4): the Roll's gestures in the app.
//! `App::without_link` with the real loader thread; an example or a temp
//! file is loaded first, waiting for its `song` line (bounded, no sleep,
//! E4-A4). Gestures are injected egui events: wheel, Shift+wheel,
//! Cmd/Ctrl+wheel, middle-drag and clicks on the ruler and the lanes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::{App, Mode};
use ocb_app::song::EXAMPLES;
use ocb_app::ui::layout::regions;
use ocb_app::ui::note_view;
use ocb_app::ui::roll::{self, Layout, RollView, ZOOM_DEFAULT};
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

    fn cursor_lines(&self) -> Vec<String> {
        self.song_lines()
            .into_iter()
            .filter(|l| l.starts_with("cursor "))
            .collect()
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

    /// Clicks example chip `i` and waits for its `opened` line.
    fn load_example(&mut self, i: usize) {
        let n = self.song_lines().len();
        self.h.get_by_label(EXAMPLES[i].title).click();
        self.until("the example", |r| {
            r.song_lines().len() > n && r.h.state().song().is_some() && !r.h.state().loading()
        });
        self.h.step();
    }

    fn layout(&self) -> Layout {
        let card = regions(self.h.ctx.content_rect()).note_card;
        let body = egui::Rect::from_min_max(
            pos2(card.left(), note_view::header_rect(card).bottom()),
            card.max,
        );
        roll::layout(body, 19, roll::Zones::default())
    }

    fn view(&self) -> RollView {
        self.h.state().roll_view()
    }

    fn hover(&mut self, p: Pos2) {
        self.h.input_mut().events.push(Event::PointerMoved(p));
        self.h.step();
    }

    fn wheel(&mut self, delta: egui::Vec2, modifiers: Modifiers) {
        self.h.input_mut().events.push(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers,
        });
        // egui spreads a wheel step over a few frames: run them out.
        for _ in 0..240 {
            self.h.step();
            if !self.h.ctx.input(|i| i.is_scrolling()) {
                break;
            }
        }
        self.h.step();
    }

    fn button(&mut self, p: Pos2, button: PointerButton, pressed: bool) {
        self.h.input_mut().events.push(Event::PointerButton {
            pos: p,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.h.step();
    }

    fn click(&mut self, p: Pos2) {
        self.hover(p);
        self.button(p, PointerButton::Primary, true);
        self.button(p, PointerButton::Primary, false);
        self.h.step();
    }
}

/// The time under `dx` pt into the lanes for `view`, µs.
fn t_at(view: &RollView, dx: f32) -> f64 {
    roll::t_of(dx, view)
}

/// AC 3: Shift+wheel pans in time; a horizontal delta too; a vertical
/// wheel does nothing while the lanes fit; outside the Roll nothing moves.
#[test]
fn g31_wheel_pans() {
    let mut r = rig();
    r.load_example(1);
    let lay = r.layout();
    let song_us = r.h.state().song().unwrap().duration_us();
    let span = roll::span_us(lay.lanes.width(), ZOOM_DEFAULT);
    assert!(
        song_us > span + 4_000_000,
        "the example must outlast the view"
    );
    assert_eq!(r.view(), RollView::default());
    r.hover(lay.lanes.center());
    // Wheel down with Shift: 100 pt later, 2 s at 50 pt/s.
    r.wheel(vec2(0.0, -100.0), Modifiers::SHIFT);
    let v = r.view();
    assert!((v.start_us as i64 - 2_000_000).abs() <= 20_000, "{v:?}");
    // A horizontal delta back.
    r.wheel(vec2(100.0, 0.0), Modifiers::NONE);
    assert!(r.view().start_us <= 20_000, "{:?}", r.view());
    // Vertical wheel: the lanes fit at 1280×800, so nothing scrolls.
    r.wheel(vec2(0.0, -80.0), Modifiers::NONE);
    assert_eq!(r.view().scroll_y, 0.0);
    // Outside the Roll (the song panel): nothing moves.
    let before = r.view();
    let panel = regions(r.h.ctx.content_rect()).song;
    r.hover(panel.center());
    r.wheel(vec2(0.0, -100.0), Modifiers::SHIFT);
    assert_eq!(r.view(), before);
}

/// AC 3: Cmd/Ctrl+wheel zooms around the pointer.
#[test]
fn g31_zoom_about_pointer() {
    let mut r = rig();
    r.load_example(1);
    let lay = r.layout();
    let p = pos2(lay.lanes.left() + 300.0, lay.lanes.center().y);
    r.hover(p);
    // Pan a little first so the anchor time is not 0.
    r.wheel(vec2(0.0, -100.0), Modifiers::SHIFT);
    let before = r.view();
    let t = t_at(&before, 300.0);
    r.wheel(vec2(0.0, 60.0), Modifiers::COMMAND);
    let after = r.view();
    assert!(after.px_per_s > before.px_per_s, "{before:?} → {after:?}");
    let tol = 1e6 / f64::from(after.px_per_s) + 2.0;
    assert!(
        (t_at(&after, 300.0) - t).abs() <= tol,
        "{t} → {} (tol {tol})",
        t_at(&after, 300.0)
    );
    // Zoom out past the floor: clamped.
    for _ in 0..20 {
        r.wheel(vec2(0.0, -400.0), Modifiers::COMMAND);
    }
    assert_eq!(r.view().px_per_s, roll::ZOOM_MIN);
}

/// AC 3: middle-drag pans in time.
#[test]
fn g31_middle_drag() {
    let mut r = rig();
    r.load_example(1);
    let lay = r.layout();
    let a = pos2(lay.lanes.left() + 400.0, lay.lanes.center().y);
    let b = pos2(a.x - 100.0, a.y);
    r.hover(a);
    r.button(a, PointerButton::Middle, true);
    for i in 1..=10 {
        r.hover(pos2(a.x - 10.0 * i as f32, a.y));
    }
    r.button(b, PointerButton::Middle, false);
    let v = r.view();
    assert!((v.start_us as i64 - 2_000_000).abs() <= 20_000, "{v:?}");
    assert!(r.cursor_lines().is_empty(), "a middle-drag sets no cursor");
}

/// AC 4: a ruler click sets the cursor (time, playhead, one line); a lane
/// click does nothing.
#[test]
fn g31_ruler_click_sets_cursor() {
    let mut r = rig();
    r.load_example(1);
    let lay = r.layout();
    let dur = r.h.state().song().unwrap().duration_us();
    r.click(pos2(lay.lanes.left() + 150.0, lay.ruler.center().y));
    let want = 3_000_000_i64;
    r.until("the cursor line", |r| !r.cursor_lines().is_empty());
    let c = r.h.state().cursor_us();
    assert!((c as i64 - want).abs() <= 20_000, "{c}");
    assert_eq!(
        r.cursor_lines(),
        vec![format!("cursor us={c} source=ruler")]
    );
    let time = format!(
        "{} / {}",
        ocb_app::song::clock(c),
        ocb_app::song::clock(dur)
    );
    let _ =
        r.h.get_by_role_and_label(egui::accesskit::Role::Label, &time);
    // A lane click: no change, no line.
    r.click(pos2(lay.lanes.left() + 400.0, lay.lanes.center().y));
    r.h.step();
    assert_eq!(r.h.state().cursor_us(), c);
    assert_eq!(r.cursor_lines().len(), 1);
    // A click on the ruler's corner (over the headers): nothing.
    r.click(lay.corner.center());
    assert_eq!(r.cursor_lines().len(), 1);
}

fn write_temp(name: &str, text: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bonooru-g31-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

/// AC 3, 4: a new song resets the view and the cursor.
#[test]
fn g31_new_song_resets() {
    let mut r = rig();
    r.load_example(1);
    let lay = r.layout();
    r.hover(lay.lanes.center());
    r.wheel(vec2(0.0, -100.0), Modifiers::SHIFT);
    r.wheel(vec2(0.0, 60.0), Modifiers::COMMAND);
    r.click(pos2(lay.lanes.left() + 100.0, lay.ruler.center().y));
    r.until("the cursor line", |r| !r.cursor_lines().is_empty());
    assert_ne!(r.view(), RollView::default());
    assert_ne!(r.h.state().cursor_us(), 0);
    let path = write_temp("other.txt", EXAMPLES[2].text);
    let n = r.song_lines().len();
    r.h.state_mut().open_path(path);
    r.until("the other song", |r| {
        r.song_lines().len() > n && !r.h.state().loading()
    });
    r.h.step();
    assert_eq!(r.h.state().song().unwrap().file, "other.txt");
    assert_eq!(r.view(), RollView::default());
    assert_eq!(r.h.state().cursor_us(), 0);
}

// A tiny SMF writer (as in C.33/C.37).
fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

/// A track of quarter notes (100 ppq) on channel `ch`.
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

/// AC 3, 4: a track change keeps the zoom and clamps the cursor.
#[test]
fn g31_track_change_keeps_zoom() {
    let mut r = rig();
    // Row 0: 60 quarter notes (30 s); row 1: 8 (4 s), both in range.
    let long: Vec<u8> = (0..60).map(|i| 72 + (i % 12) as u8).collect();
    let short = [74u8; 8];
    let bytes = smf(&[melody(0, &long), melody(1, &short)]);
    let d = std::env::temp_dir().join(format!("bonooru-g31-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("two.mid");
    std::fs::write(&path, bytes).unwrap();
    let n = r.song_lines().len();
    r.h.state_mut().open_path(path);
    r.until("the MIDI file", |r| {
        r.song_lines().len() > n && !r.h.state().loading()
    });
    r.h.step();
    assert_eq!(r.h.state().song().unwrap().track, Some(0));
    let lay = r.layout();
    r.hover(pos2(lay.lanes.left() + 200.0, lay.lanes.center().y));
    r.wheel(vec2(0.0, 60.0), Modifiers::COMMAND);
    let zoom = r.view().px_per_s;
    assert!(zoom > ZOOM_DEFAULT);
    // The cursor near the long row's end.
    let x = lay.lanes.left() + lay.lanes.width() - 10.0;
    r.click(pos2(x, lay.ruler.center().y));
    r.until("the cursor line", |r| !r.cursor_lines().is_empty());
    let before = r.h.state().cursor_us();
    let n = r.song_lines().len();
    r.h.state_mut().choose_track(1);
    r.until("the track line", |r| {
        r.song_lines().len() > n && !r.h.state().loading()
    });
    r.h.step();
    assert_eq!(r.h.state().song().unwrap().track, Some(1));
    assert_eq!(r.view().px_per_s, zoom, "the zoom stays");
    let dur = r.h.state().song().unwrap().duration_us();
    assert!(
        before > dur,
        "the cursor ({before}) must lie past the short row ({dur})"
    );
    assert_eq!(r.h.state().cursor_us(), dur);
}

/// AC 7, D3 (review 2026-11-29): with a song loaded, Tab never lands on the
/// Roll / Staff toggle or the Roll's canvas.
#[test]
fn g31_tab_skips_roll() {
    let mut r = rig();
    r.load_example(1);
    let summary =
        r.h.get_by_role(egui::accesskit::Role::Canvas)
            .accesskit_node()
            .label()
            .unwrap();
    let mut seen = Vec::new();
    for _ in 0..40 {
        r.h.key_press(egui::Key::Tab);
        r.h.step();
        if let Some(n) = r.h.query_by(|n| n.is_focused()) {
            seen.push(n.accesskit_node().label().unwrap_or_default());
        }
    }
    assert!(!seen.is_empty(), "Tab focused nothing");
    for l in &seen {
        assert!(
            l != note_view::ROLL && l != note_view::STAFF && *l != summary,
            "Tab reached {l:?}; seen {seen:?}"
        );
    }
}
