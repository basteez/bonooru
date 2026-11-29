//! C.38 (Story 5.8 AC 2–7): the Roll's view math in `ocb_app::ui::roll`,
//! no egui. Lane heights and the vertical fit, time ↔ x and the zoom
//! anchor, the clamps, the visible-range search (against a linear scan),
//! the ruler ticks with thinning and tempo changes, the lane fingerings,
//! the header texts and the AccessKit summary. Pure; literals expected.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use ocb_app::song::{self, EXAMPLES};
use ocb_app::ui::roll::{self, Bar, Bars, Piece, RollView, ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN};
use ocb_core::profile::{Button, Dpad, Fingering, Profile, StickDir};
use ocb_core::score::TempoMark;
use ocb_services::profiles;
use proptest::prelude::*;

fn profile() -> Profile {
    profiles::bundled_only().profile
}

fn view(px: f32, start: u64) -> RollView {
    RollView {
        px_per_s: px,
        start_us: start,
        scroll_y: 0.0,
    }
}

/// AC 5: whole points, 21 with room, down to 18, never below.
#[test]
fn c38_lane_height() {
    for (area, want) in [
        (19.0 * 21.0, 21.0),
        (1000.0, 21.0),
        (19.0 * 20.0, 20.0),
        (19.0 * 19.5, 19.0),
        (19.0 * 18.0, 18.0),
        (19.0 * 17.0, 18.0),
        (0.0, 18.0),
    ] {
        assert_eq!(roll::lane_height(area, 19, 21.0, 18.0), want, "{area}");
    }
    assert_eq!(roll::lane_count(profile().range), 19);
    // Never panics on odd bounds or a NaN area (review 2026-11-29).
    assert_eq!(roll::lane_height(f32::NAN, 19, 21.0, 18.0), 18.0);
    assert_eq!(roll::lane_height(1000.0, 19, 18.0, 21.0), 21.0);
}

/// AC 5: the scroll stays within the overflow; none when the lanes fit.
#[test]
fn c38_scroll_clamp() {
    assert_eq!(roll::clamp_scroll(50.0, 19, 21.0, 500.0), 0.0);
    assert_eq!(roll::clamp_scroll(5.0, 19, 18.0, 300.0), 5.0);
    assert_eq!(roll::clamp_scroll(500.0, 19, 18.0, 300.0), 42.0);
    assert_eq!(roll::clamp_scroll(-3.0, 19, 18.0, 300.0), 0.0);
    assert_eq!(roll::clamp_scroll(f32::NAN, 19, 18.0, 300.0), 0.0);
}

/// AC 3: x ↔ t, the span and the start clamp.
#[test]
fn c38_mapping_and_clamps() {
    let v = view(50.0, 2_000_000);
    assert_eq!(roll::x_of(2_000_000, &v), 0.0);
    assert_eq!(roll::x_of(4_000_000, &v), 100.0);
    assert_eq!(roll::x_of(1_000_000, &v), -50.0);
    assert_eq!(roll::t_of(100.0, &v), 4_000_000.0);
    assert_eq!(roll::span_us(600.0, 50.0), 12_000_000);
    assert_eq!(roll::clamp_start(-5.0, 30_000_000, 12_000_000), 0);
    assert_eq!(roll::clamp_start(5e6, 30_000_000, 12_000_000), 5_000_000);
    assert_eq!(roll::clamp_start(25e6, 30_000_000, 12_000_000), 18_000_000);
    // A song shorter than the span never scrolls.
    assert_eq!(roll::clamp_start(3e6, 10_000_000, 12_000_000), 0);
    assert_eq!(RollView::default(), view(ZOOM_DEFAULT, 0));
}

/// AC 3: zooming keeps the time under the anchor; the zoom is clamped.
#[test]
fn c38_zoom_anchor() {
    let v = view(50.0, 2_000_000);
    let t = roll::t_of(150.0, &v);
    let (px, start) = roll::zoom_about(&v, 2.0, 150.0);
    assert_eq!(px, 100.0);
    let after = RollView {
        px_per_s: px,
        start_us: start.round() as u64,
        scroll_y: 0.0,
    };
    assert!((roll::t_of(150.0, &after) - t).abs() <= 1.0);
    assert_eq!(roll::zoom_about(&v, 1000.0, 0.0).0, ZOOM_MAX);
    assert_eq!(roll::zoom_about(&v, 0.0001, 0.0).0, ZOOM_MIN);
    assert_eq!(roll::zoom_about(&v, f32::NAN, 0.0).0, 50.0);
}

fn bars_of(spec: &[(u64, u64)]) -> Bars {
    let bars: Vec<Bar> = spec
        .iter()
        .map(|&(s, d)| Bar {
            start_us: s,
            end_us: s + d,
            lane: 0,
            pitch: 71,
        })
        .collect();
    let longest_us = spec.iter().map(|s| s.1).max().unwrap_or(0);
    Bars { bars, longest_us }
}

/// AC 6: the window holds every bar that overlaps it, and nothing that
/// starts after it or ends before its widened left edge.
#[test]
fn c38_visible_examples() {
    let b = bars_of(&[(0, 100), (200, 1000), (300, 50), (2000, 10)]);
    assert_eq!(roll::visible(&b, 0, 150), 0..1);
    // The long note started before t0 but still sounds.
    assert_eq!(roll::visible(&b, 1100, 1150), 1..3);
    assert_eq!(roll::visible(&b, 5000, 6000), 4..4);
    assert_eq!(roll::visible(&Bars::default(), 0, 10), 0..0);
}

proptest! {
    #[test]
    fn c38_visible_matches_linear_scan(
        mut spec in prop::collection::vec((0u64..100_000, 1u64..5_000), 0..200),
        t0 in 0u64..110_000,
        w in 0u64..20_000,
    ) {
        spec.sort_by_key(|s| s.0);
        let b = bars_of(&spec);
        let t1 = t0 + w;
        let r = roll::visible(&b, t0, t1);
        for (i, bar) in b.bars.iter().enumerate() {
            let overlaps = bar.end_us >= t0 && bar.start_us <= t1;
            if overlaps {
                prop_assert!(r.contains(&i), "bar {i} {bar:?} missing from {r:?}");
            }
            if r.contains(&i) {
                prop_assert!(bar.start_us <= t1);
                prop_assert!(bar.start_us + b.longest_us >= t0);
            }
        }
    }
}

/// AC 2, D5: beats from the tempo map, thinned at low zoom; a tempo change
/// restarts the grid at its mark.
#[test]
fn c38_beat_ticks() {
    let t120 = [TempoMark { at_us: 0, bpm: 120 }];
    // 120 bpm at 50 pt/s: a beat is 25 pt.
    assert_eq!(
        roll::beat_ticks(&t120, 0, 2_000_000, 50.0),
        vec![0, 500_000, 1_000_000, 1_500_000, 2_000_000]
    );
    assert_eq!(
        roll::beat_ticks(&t120, 600_000, 1_600_000, 50.0),
        vec![1_000_000, 1_500_000]
    );
    // At 8 pt/s a beat is 4 pt: every 2nd (8 pt).
    assert_eq!(
        roll::beat_ticks(&t120, 0, 3_000_000, 8.0),
        vec![0, 1_000_000, 2_000_000, 3_000_000]
    );
    // 60 bpm from 1 s, the grid restarting there.
    let change = [
        TempoMark { at_us: 0, bpm: 120 },
        TempoMark {
            at_us: 1_250_000,
            bpm: 60,
        },
    ];
    assert_eq!(
        roll::beat_ticks(&change, 0, 3_500_000, 50.0),
        vec![0, 500_000, 1_000_000, 1_250_000, 2_250_000, 3_250_000]
    );
    // No mark at 0: the first one's tempo from 0.
    let late = [TempoMark {
        at_us: 1_000_000,
        bpm: 60,
    }];
    assert_eq!(
        roll::beat_ticks(&late, 0, 2_000_000, 50.0),
        vec![0, 1_000_000, 2_000_000]
    );
    // A tempo ramp (a mark every 100 ms, 5 pt at 50 pt/s): no tick closer
    // than 6 pt to the one before (review 2026-11-29).
    let ramp: Vec<TempoMark> = (0..40)
        .map(|i| TempoMark {
            at_us: i * 100_000,
            bpm: 100 + i as u32,
        })
        .collect();
    let ticks = roll::beat_ticks(&ramp, 0, 4_000_000, 50.0);
    assert!(ticks.len() > 5);
    for w in ticks.windows(2) {
        assert!((w[1] - w[0]) as f64 / 1e6 * 50.0 >= 6.0, "{w:?}");
    }
    // A zero tempo draws nothing and does not loop.
    assert!(roll::beat_ticks(&[TempoMark { at_us: 0, bpm: 0 }], 0, 9, 50.0).is_empty());
}

/// AC 2, D5: labels every 2 s, doubled until 40 pt apart.
#[test]
fn c38_label_ticks() {
    assert_eq!(
        roll::label_ticks(0, 6_000_000, 50.0),
        (2_000_000, vec![0, 2_000_000, 4_000_000, 6_000_000])
    );
    assert_eq!(
        roll::label_ticks(1_000_000, 5_000_000, 50.0),
        (2_000_000, vec![2_000_000, 4_000_000])
    );
    // 10 pt/s: 2 s = 20 pt, 4 s = 40 pt.
    assert_eq!(roll::label_ticks(0, 8_000_000, 10.0).0, 4_000_000);
    assert_eq!(roll::label_ticks(0, 0, 4.0).0, 16_000_000);
}

fn f(button: Button, dpad: Dpad, stick: StickDir) -> Fingering {
    Fingering {
        button,
        dpad,
        stick,
        pitch: 0,
        chart: true,
    }
}

/// D2 texts; DESIGN.md:716 examples.
#[test]
fn c38_texts() {
    assert_eq!(roll::name_text(71), "B4");
    assert_eq!(roll::name_text(75), "D\u{266f}5");
    assert_eq!(roll::name_text(89), "F6");
    assert_eq!(roll::name_text(60), "C4");
    assert_eq!(
        roll::name_pieces(75),
        vec![
            Piece::Text("D".into()),
            Piece::Sharp,
            Piece::Text("5".into())
        ]
    );
    assert!(roll::is_accidental(75) && !roll::is_accidental(76));
    let cases = [
        (f(Button::X, Dpad::None, StickDir::None), "X"),
        (f(Button::X, Dpad::Up, StickDir::None), "X+D\u{2191}"),
        (
            f(Button::L, Dpad::Down, StickDir::Down),
            "L+D\u{2193}+S\u{2193}",
        ),
        (
            f(Button::X, Dpad::Up, StickDir::Up),
            "X+D\u{2191}+S\u{2191}",
        ),
        (f(Button::R, Dpad::None, StickDir::Up), "R+S\u{2191}"),
    ];
    for (fing, want) in cases {
        assert_eq!(roll::pieces_text(&roll::fingering_pieces(&fing)), want);
    }
    assert_eq!(
        roll::fingering_pieces(&f(Button::A, Dpad::Down, StickDir::None)),
        vec![
            Piece::Text("A".into()),
            Piece::Text("+D".into()),
            Piece::Down
        ]
    );
}

/// D2: with no song pressed, every lane shows its chart fingering; the
/// lane order is F6 at the top to B4 at the bottom.
#[test]
fn c38_lane_fingerings_chart() {
    let p = profile();
    let empty = ocb_core::pipeline::Compiled {
        timeline: ocb_core::pipeline::Timeline {
            lead_us: 0,
            events: vec![],
        },
        report: ocb_core::pipeline::CompileReport::default(),
    };
    let lanes = roll::lane_fingerings(&empty, &p);
    assert_eq!(lanes.len(), 19);
    for (lane, fing) in lanes.iter().enumerate() {
        let pitch = p.range.high - lane as u8;
        let fing = fing.expect("every lane has a fingering");
        assert_eq!(fing.pitch, pitch, "lane {lane}");
        assert!(fing.chart, "lane {lane}: chart fingering");
    }
    assert_eq!(lanes[0].unwrap().pitch, 89);
    assert_eq!(lanes[18].unwrap().pitch, 71);
}

/// D2: a lane shows the fingering most presses of its pitch use in the
/// timeline, even when it is not the chart one.
#[test]
fn c38_lane_fingerings_from_timeline() {
    let p = profile();
    let alt = p
        .fingerings
        .iter()
        .find(|f| !f.chart)
        .copied()
        .expect("the bundled profile has an alternative fingering");
    let chart = p
        .fingerings_for(alt.pitch)
        .find(|f| f.chart)
        .copied()
        .unwrap();
    let ev = |fing: Fingering| ocb_core::pipeline::TimedState {
        t_us: 0,
        state: ocb_core::protocol::NEUTRAL,
        note: Some(ocb_core::pipeline::NoteRef {
            index: 0,
            pitch: fing.pitch,
            fingering: fing,
        }),
    };
    let compiled = |evs: Vec<Fingering>| ocb_core::pipeline::Compiled {
        timeline: ocb_core::pipeline::Timeline {
            lead_us: 0,
            events: evs.into_iter().map(ev).collect(),
        },
        report: ocb_core::pipeline::CompileReport::default(),
    };
    let lane = usize::from(p.range.high - alt.pitch);
    let two_alt = roll::lane_fingerings(&compiled(vec![alt, alt, chart]), &p);
    assert_eq!(two_alt[lane], Some(alt));
    let more_chart = roll::lane_fingerings(&compiled(vec![alt, chart, chart]), &p);
    assert_eq!(more_chart[lane], Some(chart));
    // A tie goes to the earlier in profile order.
    let tie = roll::lane_fingerings(&compiled(vec![alt, chart]), &p);
    let first = p
        .fingerings
        .iter()
        .find(|f| **f == alt || **f == chart)
        .copied();
    assert_eq!(tie[lane], first);
}

/// AC 2: an example's bars are its in-range fit notes, sorted, in lanes.
#[test]
fn c38_bars_of_an_example() {
    let p = profile();
    let s = song::example(&EXAMPLES[0], &p);
    let b = roll::bars(&s, p.range);
    let played = s.fit.notes.iter().filter(|n| n.pitch.is_some()).count();
    assert_eq!(b.bars.len(), played);
    assert!(b.bars.windows(2).all(|w| w[0].start_us <= w[1].start_us));
    for bar in &b.bars {
        assert_eq!(bar.lane, usize::from(p.range.high - bar.pitch));
        assert!(bar.end_us > bar.start_us);
    }
    assert_eq!(
        b.longest_us,
        b.bars.iter().map(|x| x.end_us - x.start_us).max().unwrap()
    );
}

/// AC 3, 4 (review 2026-11-29): the Roll's length is the later of the
/// timeline's end and the last bar's, so notes the compile drops stay
/// reachable.
#[test]
fn c38_roll_length() {
    let p = profile();
    let mut s = song::example(&EXAMPLES[0], &p);
    let full = roll::RollSong::new(&s, &p);
    assert!(full.duration_us >= s.duration_us());
    let last = full.bars.bars.iter().map(|b| b.end_us).max().unwrap();
    s.compiled.timeline.events.clear();
    assert_eq!(s.duration_us(), 0);
    let cut = roll::RollSong::new(&s, &p);
    assert_eq!(cut.duration_us, last);
}

/// AC 7: the Canvas name.
#[test]
fn c38_summary() {
    let mut b = bars_of(&[(0, 10), (20, 10)]);
    b.bars[0].pitch = 89;
    assert_eq!(roll::summary(&b), "Roll view, 2 notes, B4 to F6");
    b.bars[0].pitch = 75;
    b.bars[1].pitch = 75;
    assert_eq!(
        roll::summary(&b),
        "Roll view, 2 notes, D sharp 5 to D sharp 5"
    );
    assert_eq!(
        roll::summary(&bars_of(&[(0, 1)])),
        "Roll view, 1 note, B4 to B4"
    );
    assert_eq!(roll::summary(&Bars::default()), "Roll view, 0 notes");
    assert!(!ocb_app::ui::symbols::has_glyph(&roll::summary(&b)));
    assert_eq!(roll::spoken_name(70), "A sharp 4");
}
