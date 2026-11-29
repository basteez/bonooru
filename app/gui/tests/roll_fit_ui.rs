//! G.32 (Story 5.9 AC 1–5, 8): the fit proposal and the official-song
//! group in the Roll. The main screen drawn with a text score that has a
//! note above and one below the range and Zelda's Lullaby: the two zones
//! open (30 pt) with their labels, the ghosts, their fold targets (no solid
//! bar), leaders and labels; the group rect around the ember notes and its
//! tab; the summary node; the fixed line heights. An example with no
//! out-of-range note keeps both zones shut (6 pt).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::song::{self, EXAMPLES, Song};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::note_view;
use ocb_app::ui::roll::{self, BarKind, Layout, RollSong, RollView};
use ocb_app::ui::{paint, theme};
use ocb_services::profiles;

/// As C.39's: B4, F6, Zelda's Lullaby, C8 (folds), E2 (folds), B5.
const FIT_SCORE: &str = "tempo 120\nB4/4 F6/4 B5/4 D6/4 A5/4 B5/4 D6/4 A5/4 C8/4 E2/4 B5/4\n";

struct Loaded {
    song: Song,
    roll: RollSong,
}

fn fit_song() -> &'static Loaded {
    let p = profiles::bundled_only().profile;
    let song = song::from_bytes("fit.txt", FIT_SCORE.as_bytes(), &p).unwrap();
    let roll = RollSong::new(&song, &p);
    Box::leak(Box::new(Loaded { song, roll }))
}

fn example() -> &'static Loaded {
    let p = profiles::bundled_only().profile;
    let song = song::example(&EXAMPLES[0], &p);
    let roll = RollSong::new(&song, &p);
    Box::leak(Box::new(Loaded { song, roll }))
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

fn screen(l: &'static Loaded, ppp: f32) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: Some(&l.song),
                    roll: Some(&l.roll),
                    view: RollView::default(),
                    ..SongView::default()
                };
                drawn.out = main_screen::show_with(
                    ui,
                    &leds,
                    &Gate::default(),
                    &ocb_app::ui::gamepad::PadView::default(),
                    &sv,
                );
            },
            Drawn {
                out: MainOutput::default(),
                content: Rect::NOTHING,
            },
        );
    h.run();
    h
}

fn lay_of(h: &Harness<'_, Drawn>, l: &Loaded) -> Layout {
    let card = regions(h.state().content).note_card;
    let body = Rect::from_min_max(
        pos2(card.left(), note_view::header_rect(card).bottom()),
        card.max,
    );
    roll::layout(body, 19, l.roll.ghosts.zones())
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

fn filled(h: &Harness<'_, Drawn>, fill: egui::Color32) -> Vec<Rect> {
    common::shapes_flat(&h.output().shapes)
        .into_iter()
        .filter_map(|f| match f.shape {
            Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        })
        .collect()
}

fn bar_rect(lay: &Layout, b: &roll::Bar) -> Rect {
    let view = RollView::default();
    let x0 = lay.lanes.left() + roll::x_of(b.start_us, &view) + 1.0;
    let x1 = (lay.lanes.left() + roll::x_of(b.end_us, &view) - 1.0).max(x0 + 3.0);
    let top = lay.lane_top(b.lane, 0.0) + 3.0;
    Rect::from_min_max(pos2(x0, top), pos2(x1, top + lay.lane_h - 6.0))
}

/// AC 1, 3: the zones open at 30 pt with their labels; shut at 6 pt.
#[test]
fn g32_zones() {
    let l = fit_song();
    let h = screen(l, 1.0);
    let lay = lay_of(&h, l);
    assert_eq!((lay.top_zone, lay.bottom_zone), (30.0, 30.0));
    assert_eq!(lay.lane_h, 21.0, "the lanes still fit at 1280×800");
    let zones = filled(&h, theme::OUT_OF_RANGE_ZONE);
    assert_eq!(zones.len(), 2, "{zones:?}");
    assert!(near(zones[0].top(), lay.lanes.top()) && zones[0].height() == 30.0);
    assert!(near(zones[1].top(), lay.lane_top(19, 0.0)) && zones[1].height() == 30.0);
    assert!(near(zones[0].left(), lay.headers.left()));
    assert!(near(zones[0].right(), lay.lanes.right()));
    let flat = common::shapes_flat(&h.output().shapes);
    let texts = common::texts(&flat);
    for (word, zone) in [("above ", zones[0]), ("below ", zones[1])] {
        assert!(
            texts.iter().any(|(t, r, _)| t == word
                && zone.contains(r.center())
                && lay.headers.contains(r.center())),
            "{word}"
        );
    }
    // An example: both zones shut, no label.
    let e = example();
    let he = screen(e, 1.0);
    let le = lay_of(&he, e);
    assert_eq!((le.top_zone, le.bottom_zone), (6.0, 6.0));
    let shut = filled(&he, theme::OUT_OF_RANGE_ZONE);
    assert_eq!(shut.len(), 2);
    assert!(shut.iter().all(|r| r.height() == 6.0));
    let et = common::texts(&common::shapes_flat(&he.output().shapes));
    assert!(!et.iter().any(|(t, _, _)| t == "above " || t == "below "));
}

/// AC 2: ghosts in their zones, the fold targets in place of solid bars,
/// the leaders and the labels.
#[test]
fn g32_ghosts_targets_leaders_labels() {
    let l = fit_song();
    let h = screen(l, 1.0);
    let lay = lay_of(&h, l);
    let view = RollView::default();
    let ghosts = filled(&h, theme::OUT_OF_RANGE_NOTE);
    assert_eq!(ghosts.len(), 2);
    assert_eq!(h.state().out.note_view.roll.unwrap().ghosts, 2);
    for g in &l.roll.ghosts.ghosts {
        let x0 = lay.lanes.left() + roll::x_of(g.start_us, &view) + 1.0;
        let r = ghosts
            .iter()
            .find(|r| near(r.left(), x0))
            .unwrap_or_else(|| panic!("no ghost at {x0}: {ghosts:?}"));
        assert_eq!(r.height(), 16.0);
        match g.zone {
            roll::Zone::Above => assert!(near(r.top(), lay.lanes.top() + 7.0)),
            roll::Zone::Below => {
                assert!(near(r.bottom(), lay.lane_top(19, 0.0) + 30.0 - 7.0));
            }
        }
        // The leader: dashes on the ghost's centre x toward the target.
        let lane = g.target_lane.unwrap();
        let cx = r.center().x;
        let target_top = lay.lane_top(lane, 0.0) + 3.0;
        let dashes: Vec<[egui::Pos2; 2]> = common::shapes_flat(&h.output().shapes)
            .into_iter()
            .filter_map(|f| match f.shape {
                Shape::LineSegment { points, stroke }
                    if near(points[0].x, cx)
                        && near(points[1].x, cx)
                        && stroke.color == theme::OUT_OF_RANGE_INK.gamma_multiply(0.7) =>
                {
                    Some(points)
                }
                _ => None,
            })
            .collect();
        assert!(dashes.len() > 5, "leader dashes at {cx}: {}", dashes.len());
        // The leader runs from the ghost's inner edge to the target's near
        // edge (review 2026-11-29).
        let ys: Vec<f32> = dashes.iter().flat_map(|p| [p[0].y, p[1].y]).collect();
        let (lo, hi) = (
            ys.iter().copied().fold(f32::INFINITY, f32::min),
            ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        );
        match g.zone {
            roll::Zone::Above => {
                assert!(near(lo, r.bottom()), "{lo} vs {}", r.bottom());
                assert!((hi - target_top).abs() <= 3.5, "{hi} vs {target_top}");
            }
            roll::Zone::Below => {
                let target_bottom = target_top + lay.lane_h - 6.0;
                assert!(near(hi, r.top()), "{hi} vs {}", r.top());
                assert!((lo - target_bottom).abs() <= 3.5, "{lo} vs {target_bottom}");
            }
        }
        // The label starts 5 pt right of its ghost.
        let texts = common::texts(&common::shapes_flat(&h.output().shapes));
        assert!(
            texts
                .iter()
                .any(|(_, tr, _)| (tr.left() - (r.right() + 5.0)).abs() <= 1.5
                    && (tr.center().y - r.center().y).abs() <= 4.0),
            "no label 5 pt right of the ghost at {r:?}"
        );
    }
    // Solid bars: only the in-range notes outside the group (B4, F6, the
    // last B5); the six group notes are ember; the two folded notes are
    // dashed targets with no fill.
    assert_eq!(filled(&h, theme::NOTE).len(), 3);
    assert_eq!(
        l.roll
            .bars
            .bars
            .iter()
            .filter(|b| b.kind == BarKind::Target)
            .count(),
        2
    );
    for b in l
        .roll
        .bars
        .bars
        .iter()
        .filter(|b| b.kind == BarKind::Target)
    {
        let r = bar_rect(&lay, b);
        assert!(
            !filled(&h, theme::NOTE).iter().any(|n| n.intersects(r)),
            "a solid bar at a fold target"
        );
    }
    // The labels.
    let texts = common::texts(&common::shapes_flat(&h.output().shapes));
    assert!(
        texts
            .iter()
            .any(|(t, _, _)| t == " \u{b7} out of range \u{2014} ")
    );
    assert_eq!(
        texts
            .iter()
            .filter(|(t, _, _)| t == "proposed: fold to ")
            .count(),
        2
    );
}

/// AC 4: the group rect around its notes, the ember fills and the tab.
#[test]
fn g32_group() {
    let l = fit_song();
    let h = screen(l, 1.0);
    let lay = lay_of(&h, l);
    assert_eq!(l.roll.groups.len(), 1);
    let g = &l.roll.groups[0];
    let union = g
        .members
        .iter()
        .map(|&i| bar_rect(&lay, &l.roll.bars.bars[i]))
        .reduce(|a, b| a.union(b))
        .unwrap();
    let want = roll::group_rect(union);
    // D6 in absolute points: 5 left and right, 7 up and down.
    assert!(near(want.left(), union.left() - 5.0) && near(want.right(), union.right() + 5.0));
    assert!(near(want.top(), union.top() - 7.0) && near(want.bottom(), union.bottom() + 7.0));
    // Inside the Roll (the song panel's warning row is ember-wash too,
    // Story 5.10).
    let wash: Vec<Rect> = filled(&h, theme::EMBER_WASH)
        .into_iter()
        .filter(|r| lay.lanes.contains(r.center()))
        .collect();
    assert_eq!(wash.len(), 1);
    assert!(
        common::rect_eq(wash[0], want, 0.6),
        "{:?} vs {want:?}",
        wash[0]
    );
    let ember = filled(&h, theme::EMBER);
    let notes: Vec<&Rect> = ember.iter().filter(|r| r.height() == 15.0).collect();
    let tabs: Vec<&Rect> = ember.iter().filter(|r| r.height() == 18.0).collect();
    assert_eq!(notes.len(), 6, "{ember:?}");
    assert_eq!(tabs.len(), 1);
    assert!(near(tabs[0].left(), want.left()));
    assert!(near(tabs[0].bottom(), want.top() - 1.0));
    let texts = common::texts(&common::shapes_flat(&h.output().shapes));
    assert!(
        texts
            .iter()
            .any(|(t, r, _)| t == "Triggers Zelda's Lullaby" && tabs[0].contains(r.center()))
    );
}

/// AC 5: the summary node.
#[test]
fn g32_summary_node() {
    let l = fit_song();
    let h = screen(l, 1.0);
    let c = h.get_by_role(Role::Canvas);
    assert_eq!(
        c.accesskit_node().label().as_deref(),
        Some("Roll view, 11 notes, B4 to F6, 2 out of range, 1 official-song sequence")
    );
}

/// G.1: the zone label, the ghost label and the tab fit their fixed line
/// heights at pixel densities 1–2.
#[test]
fn g32_fixed_heights_fit() {
    let l = fit_song();
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen(l, ppp);
        let c = h.ctx.clone();
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&c, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        for (what, got, max) in [
            (
                "zone",
                m(&theme::LANE_FINGERING, "above F6"),
                roll::heights::FINGERING,
            ),
            (
                "ghost",
                m(
                    &theme::GHOST_LABEL,
                    "G6 \u{b7} out of range \u{2014} proposed: fold to G5",
                ),
                roll::heights::GHOST_LABEL,
            ),
            (
                "tab",
                m(&theme::NOTE_LABEL, "Triggers Zelda's Lullaby"),
                roll::heights::TAB_LABEL,
            ),
        ] {
            assert!(got <= max, "ppp {ppp}: {what} {got} > {max}");
        }
    }
}

/// AC 3 (review 2026-11-29): with both zones open a shorter window shrinks
/// the lanes below 21 pt; the group outline is dashed ember; the playhead
/// starts at the lane area's top (5.8 AC 8).
#[test]
fn g32_short_window_outline_playhead() {
    let l = fit_song();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 640.0))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: Some(&l.song),
                    roll: Some(&l.roll),
                    cursor_us: 1_000_000,
                    ..SongView::default()
                };
                drawn.out = main_screen::show_with(
                    ui,
                    &leds,
                    &Gate::default(),
                    &ocb_app::ui::gamepad::PadView::default(),
                    &sv,
                );
            },
            Drawn {
                out: MainOutput::default(),
                content: Rect::NOTHING,
            },
        );
    h.run();
    let lay = lay_of(&h, l);
    assert!(lay.lane_h < 21.0, "{}", lay.lane_h);
    let flat = common::shapes_flat(&h.output().shapes);
    let ember_dashes = flat
        .iter()
        .filter(|f| {
            common::stroke_color(&f.shape) == Some(theme::EMBER)
                && common::stroke_width(&f.shape) == Some(1.6)
        })
        .count();
    assert!(ember_dashes > 10, "{ember_dashes}");
    let px = lay.lanes.left() + roll::x_of(1_000_000, &RollView::default());
    assert!(flat.iter().any(|f| match &f.shape {
        Shape::LineSegment { points, stroke } =>
            stroke.color == theme::EMBER
                && stroke.width == 2.0
                && near(points[0].x, px)
                && near(points[0].y, lay.lanes.top()),
        _ => false,
    }));
}
