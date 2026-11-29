//! G.30 (Story 5.8 AC 1, 2, 5, 7, 8): the Roll in the harness. The main
//! screen drawn with an example song: the card header (Roll / Staff
//! toggle, dimmed transport, the cursor time, "Preview · PC only"), the 19
//! lanes and their headers, the bars, the ruler, the playhead, the
//! clipping, the vertical fit, the single Canvas node and the fixed line
//! heights at pixel densities 1–2.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::{Action, Role};
use egui::epaint::Shape;
use egui::{Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::song::{self, EXAMPLES, Song};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::note_view::{self, PREVIEW, ROLL, STAFF};
use ocb_app::ui::roll::{self, RollSong, RollView};
use ocb_app::ui::{paint, theme};
use ocb_services::profiles;

struct Loaded {
    song: Song,
    roll: RollSong,
}

fn loaded(i: usize) -> Loaded {
    let p = profiles::bundled_only().profile;
    let song = song::example(&EXAMPLES[i], &p);
    let roll = RollSong::new(&song, &p);
    Loaded { song, roll }
}

/// The main screen's last output and the rect it was drawn over.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

/// The main screen with `l` (or no song); the state is the last output.
fn screen(
    w: f32,
    hgt: f32,
    ppp: f32,
    l: Option<&'static Loaded>,
    view: RollView,
    cursor_us: u64,
) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(w, hgt))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: l.map(|l| &l.song),
                    roll: l.map(|l| &l.roll),
                    view,
                    cursor_us,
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

fn leak(l: Loaded) -> &'static Loaded {
    Box::leak(Box::new(l))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

fn body(card: Rect) -> Rect {
    Rect::from_min_max(
        egui::pos2(card.left(), note_view::header_rect(card).bottom()),
        card.max,
    )
}

fn filled_rects(h: &Harness<'_, Drawn>, fill: egui::Color32) -> Vec<Rect> {
    common::shapes_flat(&h.output().shapes)
        .into_iter()
        .filter_map(|f| match f.shape {
            Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        })
        .collect()
}

/// AC 1: the header with a song and in the empty state.
#[test]
fn g30_header() {
    let l = leak(loaded(1));
    for song in [Some(l), None] {
        let h = screen(1280.0, 800.0, 1.0, song, RollView::default(), 0);
        let card = regions(h.state().content).note_card;
        let head = note_view::header_rect(card);
        let roll_n = h.get_by_role_and_label(Role::Button, ROLL);
        let staff_n = h.get_by_role_and_label(Role::Button, STAFF);
        assert_eq!(
            roll_n.accesskit_node().data().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert!(staff_n.accesskit_node().is_disabled());
        assert!(
            !roll_n
                .accesskit_node()
                .data()
                .supports_action(Action::Focus)
        );
        assert!(
            !staff_n
                .accesskit_node()
                .data()
                .supports_action(Action::Focus)
        );
        let (r, s) = (roll_n.rect(), staff_n.rect());
        assert!(near(r.left(), card.left() + 30.0), "{r:?}");
        assert_eq!(r.height(), 24.0);
        assert!(near(s.left(), r.right()));
        assert!(near(r.center().y, head.center().y));
        let time = match song {
            Some(l) => format!("0:00 / {}", song::clock(l.song.duration_us())),
            None => "0:00 / 0:00".to_owned(),
        };
        let t = h.get_by_role_and_label(Role::Label, &time).rect();
        // ▶ ■ (26 pt, 6 apart) 14 pt after the toggle, the time 4 pt after.
        assert!(
            near(t.left(), s.right() + 14.0 + 26.0 + 6.0 + 26.0 + 4.0),
            "{t:?}"
        );
        let pv = h.get_by_role_and_label(Role::Label, PREVIEW).rect();
        assert!(near(pv.right(), card.right() - 30.0), "{pv:?}");
        assert_eq!(PREVIEW, "Preview \u{b7} PC only");
    }
}

/// AC 2: 19 lanes F6 (top) to B4, accidental fills, header fills; the
/// headers' note letters in order.
#[test]
fn g30_lanes_and_headers() {
    let l = leak(loaded(1));
    let h = screen(1280.0, 800.0, 1.0, Some(l), RollView::default(), 0);
    let card = regions(h.state().content).note_card;
    let lay = roll::layout(body(card), 19);
    assert_eq!(lay.lane_h, 21.0);
    assert_eq!(lay.headers.width(), 96.0);
    assert_eq!(lay.ruler.height(), 22.0);
    let lane_alt = filled_rects(&h, theme::PARCHMENT_LANE_ALT);
    let head_alt = filled_rects(&h, theme::PARCHMENT_HEADER_ALT);
    // C♯5 D♯5 F♯5 G♯5 A♯5 C♯6 D♯6.
    assert_eq!(lane_alt.len(), 7, "{lane_alt:?}");
    assert_eq!(head_alt.len(), 7);
    let accidental_lanes: Vec<usize> = (0..19)
        .filter(|&i| roll::is_accidental(89 - i as u8))
        .collect();
    for (r, lane) in lane_alt.iter().zip(&accidental_lanes) {
        assert!(
            near(r.top(), lay.lanes.top() + *lane as f32 * 21.0),
            "{r:?}"
        );
        assert_eq!(r.height(), 21.0);
        assert!(near(r.left(), lay.lanes.left()));
    }
    for (r, lane) in head_alt.iter().zip(&accidental_lanes) {
        assert!(near(r.top(), lay.lanes.top() + *lane as f32 * 21.0));
        assert_eq!(r.width(), 96.0);
    }
    // The headers' first text per lane is the note letter, top to bottom.
    let flat = common::shapes_flat(&h.output().shapes);
    let texts = common::texts(&flat);
    for lane in 0..19 {
        let top = lay.lanes.top() + lane as f32 * 21.0;
        let row = Rect::from_min_max(
            egui::pos2(lay.headers.left(), top),
            egui::pos2(lay.headers.left() + 40.0, top + 21.0),
        );
        let first = texts
            .iter()
            .filter(|(_, r, _)| row.contains(r.center()))
            .min_by(|a, b| a.1.left().total_cmp(&b.1.left()))
            .map(|t| t.0.clone());
        let want = match roll::name_pieces(89 - lane as u8)[0].clone() {
            roll::Piece::Text(t) => t,
            other => panic!("{other:?}"),
        };
        assert_eq!(first.as_deref(), Some(want.as_str()), "lane {lane}");
    }
    // The fingering text pieces for the bundled profile's lanes.
    for (lane, f) in l.roll.fingerings.iter().enumerate() {
        let f = f.expect("fingering");
        let pieces = roll::fingering_pieces(&f);
        let roll::Piece::Text(button) = &pieces[0] else {
            panic!()
        };
        let top = lay.lanes.top() + lane as f32 * 21.0;
        let row = Rect::from_min_max(
            egui::pos2(lay.headers.left() + 40.0, top),
            egui::pos2(lay.headers.right(), top + 21.0),
        );
        assert!(
            texts
                .iter()
                .any(|(t, r, _)| t == button && row.contains(r.center())),
            "lane {lane}: {button}"
        );
    }
    // The corner label.
    assert!(
        texts
            .iter()
            .any(|(t, r, _)| t == "note \u{b7} input" && lay.corner.contains(r.center()))
    );
}

/// AC 2, 6: the bars of the visible window, at their rects, clipped.
#[test]
fn g30_bars() {
    let l = leak(loaded(0));
    let view = RollView::default();
    let h = screen(1280.0, 800.0, 1.0, Some(l), view, 0);
    let card = regions(h.state().content).note_card;
    let lay = roll::layout(body(card), 19);
    let bars = filled_rects(&h, theme::NOTE);
    let t1 = roll::span_us(lay.lanes.width(), view.px_per_s);
    let want: Vec<&roll::Bar> = l
        .roll
        .bars
        .bars
        .iter()
        .filter(|b| b.start_us <= t1)
        .collect();
    assert!(!want.is_empty());
    assert_eq!(bars.len(), want.len(), "only the visible bars are drawn");
    assert_eq!(h.state().out.note_view.roll.unwrap().drawn, want.len());
    for (r, b) in bars.iter().zip(want) {
        let x0 = lay.lanes.left() + roll::x_of(b.start_us, &view) + 1.0;
        assert!(near(r.left(), x0), "{r:?} vs {x0}");
        assert_eq!(r.height(), 15.0);
        assert!(near(r.top(), lay.lanes.top() + b.lane as f32 * 21.0 + 3.0));
    }
    // Every bar shape is clipped to the lane area.
    for f in common::shapes_flat(&h.output().shapes) {
        if let Shape::Rect(r) = &f.shape
            && r.fill == theme::NOTE
        {
            assert!(common::inside(f.clip, lay.lanes, 0.5), "{:?}", f.clip);
        }
    }
}

/// AC 2: the ruler's labels every 2 s and the playhead at the cursor.
#[test]
fn g30_ruler_and_playhead() {
    let l = leak(loaded(1));
    let view = RollView::default();
    let h = screen(1280.0, 800.0, 1.0, Some(l), view, 3_000_000);
    let card = regions(h.state().content).note_card;
    let lay = roll::layout(body(card), 19);
    let flat = common::shapes_flat(&h.output().shapes);
    let texts = common::texts(&flat);
    let span = roll::span_us(lay.lanes.width(), view.px_per_s);
    let mut t = 0;
    while t <= span {
        let label = song::clock(t);
        let x = lay.lanes.left() + roll::x_of(t, &view);
        assert!(
            texts.iter().any(|(s, r, _)| *s == label
                && lay.ruler.contains(r.center())
                && (r.left() - (x + 3.0)).abs() < 2.0),
            "label {label} at {x}"
        );
        t += 2_000_000;
    }
    // The playhead: a 2 pt ember line at the cursor through the lanes.
    let px = lay.lanes.left() + roll::x_of(3_000_000, &view);
    let line = flat.iter().any(|f| match &f.shape {
        Shape::LineSegment { points, stroke } => {
            stroke.color == theme::EMBER
                && stroke.width == 2.0
                && near(points[0].x, px)
                && near(points[0].y, lay.lanes.top())
        }
        _ => false,
    });
    assert!(line, "no playhead at {px}");
    let _ = h.get_by_role_and_label(
        Role::Label,
        &format!("0:03 / {}", song::clock(l.song.duration_us())),
    );
}

/// AC 5: short lanes, then a scrolling lane area with the ruler pinned.
#[test]
fn g30_vertical_fit() {
    let l = leak(loaded(1));
    for (hgt, scroll) in [(520.0, 0.0), (520.0, 30.0)] {
        let view = RollView {
            scroll_y: scroll,
            ..RollView::default()
        };
        let h = screen(1280.0, hgt, 1.0, Some(l), view, 0);
        let card = regions(h.state().content).note_card;
        let lay = roll::layout(body(card), 19);
        assert_eq!(lay.lane_h, 18.0, "{}", lay.lanes.height());
        assert!(19.0 * 18.0 > lay.lanes.height());
        let over = 19.0 * 18.0 - lay.lanes.height();
        let applied = h.state().out.note_view.roll.unwrap().view.scroll_y;
        assert_eq!(applied, scroll.min(over));
        // Accidental header rows move with the scroll; bars are 12 pt.
        let head_alt = filled_rects(&h, theme::PARCHMENT_HEADER_ALT);
        let first_alt = (0..19)
            .find(|&i| roll::is_accidental(89 - i as u8))
            .unwrap();
        assert!(near(
            head_alt[0].top(),
            lay.lanes.top() + first_alt as f32 * 18.0 - applied
        ));
        for r in filled_rects(&h, theme::NOTE) {
            assert_eq!(r.height(), 12.0);
        }
        // The ruler is pinned.
        let ruler = filled_rects(&h, theme::PARCHMENT_RULER);
        assert!(ruler.iter().any(|r| near(r.top(), lay.ruler.top())));
    }
}

/// AC 7: one Canvas node with the summary; not focusable; no node per
/// note or lane.
#[test]
fn g30_canvas_node() {
    let l = leak(loaded(1));
    let h = screen(1280.0, 800.0, 1.0, Some(l), RollView::default(), 0);
    let canvases: Vec<_> = h.query_all_by_role(Role::Canvas).collect();
    assert_eq!(canvases.len(), 1);
    let c = &canvases[0];
    assert_eq!(
        c.accesskit_node().label().as_deref(),
        Some(l.roll.summary.as_str())
    );
    assert!(!c.accesskit_node().data().supports_action(Action::Focus));
    assert!(
        c.accesskit_node()
            .label()
            .unwrap()
            .starts_with("Roll view, ")
    );
    assert!(h.query_by_label("F6").is_none(), "no node per lane");
    assert!(h.query_by_label("0:02").is_none(), "no node per tick");
    // No song: no canvas.
    let empty = screen(1280.0, 800.0, 1.0, None, RollView::default(), 0);
    assert_eq!(empty.query_all_by_role(Role::Canvas).count(), 0);
}

/// G.1 discipline: every text the Roll and the header place fits its
/// fixed line height at pixel densities 1–2.
#[test]
fn g30_fixed_heights_fit() {
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen(1280.0, 800.0, ppp, None, RollView::default(), 0);
        let c = h.ctx.clone();
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&c, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        for (what, got, max) in [
            ("name", m(&theme::LANE_NAME, "D5"), roll::heights::NAME),
            (
                "fingering",
                m(&theme::LANE_FINGERING, "X+D"),
                roll::heights::FINGERING,
            ),
            ("ruler", m(&theme::RULER, "0:02"), roll::heights::RULER),
            (
                "segment",
                m(&theme::SEGMENT, STAFF),
                note_view::heights::SEGMENT,
            ),
            (
                "preview",
                m(&theme::PREVIEW_LABEL, PREVIEW),
                note_view::heights::PREVIEW,
            ),
        ] {
            assert!(got <= max, "ppp {ppp}: {what} {got} > {max}");
        }
    }
}
