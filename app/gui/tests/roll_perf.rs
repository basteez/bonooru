//! G.31b (Story 5.8 AC 6): the Roll with about 2,000 notes on screen.
//!
//! - `g31b_counted_draws` (runs in CI): only the notes in the window are
//!   drawn, by count; no clock is read.
//! - `g31b_frame_time` (`#[ignore]`, a measurement, not a gate, E4-A4):
//!   600 frames of pan and zoom over a synthetic 2,000-note song, timing
//!   each frame's UI pass plus tessellation, printing p50/p95/max. Run it
//!   in release on the owner's Mac:
//!   `cargo test --release -p ocb-app --test roll_perf -- --ignored --nocapture`

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::{Arc, Mutex};
use std::time::Instant;

use egui::vec2;
use egui_kittest::Harness;
use ocb_app::app::WorkerHealth;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::song::{self, Song};
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::roll::{self, RollSong, RollView, ZOOM_MIN};
use ocb_services::profiles;

const NOTES: usize = 2000;

fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

/// A one-track SMF: `NOTES` notes of 10 ticks (50 ms at 120 bpm, 100 ppq)
/// walking the 19 lanes; 100 s in all.
fn synthetic() -> (Song, RollSong) {
    synthetic_with(|i| 71 + (i % 19) as u8)
}

/// Every third note is C8 (folded, a ghost in the top zone; Story 5.9 D8).
fn ghostly() -> (Song, RollSong) {
    synthetic_with(|i| if i % 3 == 2 { 108 } else { 71 + (i % 19) as u8 })
}

fn synthetic_with(key: impl Fn(usize) -> u8) -> (Song, RollSong) {
    let mut data = Vec::new();
    for i in 0..NOTES {
        let k = key(i);
        data.extend(vlq(0));
        data.extend([0x90, k, 90]);
        data.extend(vlq(10));
        data.extend([0x80, k, 0]);
    }
    data.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(100u16.to_be_bytes());
    bytes.extend(b"MTrk");
    bytes.extend((data.len() as u32).to_be_bytes());
    bytes.extend(data);
    let p = profiles::bundled_only().profile;
    let s = song::from_bytes("synthetic.mid", &bytes, &p).unwrap();
    let r = RollSong::new(&s, &p);
    (s, r)
}

type Shared = Arc<Mutex<RollView>>;

fn harness(s: &'static (Song, RollSong), view: Shared) -> Harness<'static, MainOutput> {
    Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, out: &mut MainOutput| {
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: Some(&s.0),
                    roll: Some(&s.1),
                    view: *view.lock().unwrap(),
                    ..SongView::default()
                };
                *out = main_screen::show_with(
                    ui,
                    &leds,
                    &Gate::default(),
                    &ocb_app::ui::gamepad::PadView::default(),
                    &sv,
                );
            },
            MainOutput::default(),
        )
}

/// AC 6: zoomed out, all 2,000 notes are drawn; zoomed in, only the window.
#[test]
fn g31b_counted_draws() {
    let s: &'static (Song, RollSong) = Box::leak(Box::new(synthetic()));
    assert_eq!(s.1.bars.bars.len(), NOTES);
    let view: Shared = Arc::new(Mutex::new(RollView {
        px_per_s: ZOOM_MIN,
        ..RollView::default()
    }));
    let mut h = harness(s, view.clone());
    h.run();
    assert_eq!(
        h.state().note_view.roll.unwrap().drawn,
        NOTES,
        "all on screen"
    );
    // 50 pt/s from 20 s: only the notes overlapping the window.
    *view.lock().unwrap() = RollView {
        px_per_s: 50.0,
        start_us: 20_000_000,
        scroll_y: 0.0,
    };
    h.run();
    let out = h.state().note_view.roll.unwrap();
    // The lane area as the Roll laid it out (review 2026-11-29).
    let content = h.ctx.content_rect().shrink(8.0);
    let card = ocb_app::ui::layout::regions(content).note_card;
    let body = egui::Rect::from_min_max(
        egui::pos2(
            card.left(),
            ocb_app::ui::note_view::header_rect(card).bottom(),
        ),
        card.max,
    );
    let lanes = roll::layout(body, 19, roll::Zones::default()).lanes;
    let t0 = out.view.start_us;
    let t1 = t0 + roll::span_us(lanes.width(), out.view.px_per_s);
    let drawn = out.drawn;
    assert!(drawn > 0 && drawn < NOTES / 4, "{drawn}");
    let visible =
        s.1.bars
            .bars
            .iter()
            .filter(|b| b.end_us >= t0 && b.start_us <= t1)
            .count();
    assert_eq!(drawn, visible, "drawn = the bars overlapping the window");
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i]
}

/// AC 6: the frame-time measurement (ignored in CI; prints the numbers).
#[test]
#[ignore = "a measurement: run in release on the owner's Mac"]
fn g31b_frame_time() {
    let s: &'static (Song, RollSong) = Box::leak(Box::new(synthetic()));
    let view: Shared = Arc::new(Mutex::new(RollView {
        px_per_s: ZOOM_MIN,
        ..RollView::default()
    }));
    let mut h = harness(s, view.clone());
    h.run();
    let ppp = h.ctx.pixels_per_point();
    let mut ms = Vec::new();
    let mut max_drawn = 0;
    for f in 0..600 {
        // Zoom swinging between 4 and ~120 pt/s, panning as it goes.
        let t = f as f32 / 60.0;
        let px = ZOOM_MIN * 30f32.powf(0.5 - 0.5 * (t * 1.5).cos());
        *view.lock().unwrap() = RollView {
            px_per_s: px,
            start_us: (f as u64 * 100_000) % 60_000_000,
            scroll_y: 0.0,
        };
        let t0 = Instant::now();
        h.step();
        let shapes = h.output().shapes.clone();
        let _ = h.ctx.tessellate(shapes, ppp);
        ms.push(t0.elapsed().as_secs_f64() * 1e3);
        max_drawn = max_drawn.max(h.state().note_view.roll.unwrap().drawn);
    }
    ms.sort_by(f64::total_cmp);
    println!(
        "G.31b frame (UI pass + tessellate), 600 frames, up to {max_drawn} notes drawn: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        pct(&ms, 0.5),
        pct(&ms, 0.95),
        ms[ms.len() - 1]
    );
    assert!(
        max_drawn >= 1900,
        "the stress must put ~2,000 notes on screen"
    );
}

/// Story 5.9 AC 7: ghosts are culled like bars (counted, no clock).
#[test]
fn g31b_ghosts_counted() {
    let s: &'static (Song, RollSong) = Box::leak(Box::new(ghostly()));
    let n_ghosts = s.1.ghosts.ghosts.len();
    assert!(n_ghosts > NOTES / 4, "{n_ghosts}");
    let view: Shared = Arc::new(Mutex::new(RollView {
        px_per_s: ZOOM_MIN,
        ..RollView::default()
    }));
    let mut h = harness(s, view.clone());
    h.run();
    assert_eq!(h.state().note_view.roll.unwrap().ghosts, n_ghosts);
    *view.lock().unwrap() = RollView {
        px_per_s: 50.0,
        start_us: 20_000_000,
        scroll_y: 0.0,
    };
    h.run();
    let out = h.state().note_view.roll.unwrap();
    let content = h.ctx.content_rect().shrink(8.0);
    let card = ocb_app::ui::layout::regions(content).note_card;
    let body = egui::Rect::from_min_max(
        egui::pos2(
            card.left(),
            ocb_app::ui::note_view::header_rect(card).bottom(),
        ),
        card.max,
    );
    let lanes = roll::layout(body, 19, s.1.ghosts.zones()).lanes;
    let t0 = out.view.start_us;
    let t1 = t0 + roll::span_us(lanes.width(), out.view.px_per_s);
    let visible =
        s.1.ghosts
            .ghosts
            .iter()
            .filter(|g| g.end_us >= t0 && g.start_us <= t1)
            .count();
    assert!(out.ghosts > 0);
    assert_eq!(out.ghosts, visible);
}

/// Story 5.9 D8: the ghost-heavy frame-time measurement (ignored in CI).
#[test]
#[ignore = "a measurement: run in release on the owner's Mac"]
fn g31b_frame_time_ghosts() {
    let s: &'static (Song, RollSong) = Box::leak(Box::new(ghostly()));
    let view: Shared = Arc::new(Mutex::new(RollView {
        px_per_s: ZOOM_MIN,
        ..RollView::default()
    }));
    let mut h = harness(s, view.clone());
    h.run();
    let ppp = h.ctx.pixels_per_point();
    let mut ms = Vec::new();
    let mut max_drawn = 0;
    for f in 0..600 {
        let t = f as f32 / 60.0;
        let px = ZOOM_MIN * 30f32.powf(0.5 - 0.5 * (t * 1.5).cos());
        *view.lock().unwrap() = RollView {
            px_per_s: px,
            start_us: (f as u64 * 100_000) % 60_000_000,
            scroll_y: 0.0,
        };
        let t0 = Instant::now();
        h.step();
        let shapes = h.output().shapes.clone();
        let _ = h.ctx.tessellate(shapes, ppp);
        ms.push(t0.elapsed().as_secs_f64() * 1e3);
        let o = h.state().note_view.roll.unwrap();
        max_drawn = max_drawn.max(o.drawn + o.ghosts);
    }
    ms.sort_by(f64::total_cmp);
    println!(
        "G.31b ghosts (UI pass + tessellate), 600 frames, up to {max_drawn} bars + ghosts drawn: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        pct(&ms, 0.5),
        pct(&ms, 0.95),
        ms[ms.len() - 1]
    );
}
