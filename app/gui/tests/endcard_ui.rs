//! G.59 (Story 6.7 AC 1, 3; D4): the end-of-song card drawn by
//! `ui::note_view::show`: about 440 pt wide (clamped on a narrow note
//! view), centred on the note view with its centre at 52 % of its height,
//! the parchment fill, the 6 pt Frame ring, the four corner brackets, the
//! title in two colours (ink, amber-ink, ink), the detail line, Play again
//! (ink fill) left of Close (ink outline) with a 10 pt gap, centred; the
//! AccessKit nodes; its actions reported with its seq, the hover reported;
//! drawn over a banner. The tokens against `DESIGN.md` are G.3's.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Event, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::endcard::{CLOSE, PLAY_AGAIN};
use ocb_app::ui::end_card::{self, EndCardView};
use ocb_app::ui::layout::regions;
use ocb_app::ui::note_view::{self, BannerView, NoteViewView};
use ocb_app::ui::theme::{self, components::end_card as ec};

const DETAIL: &str = "1:48 \u{b7} 62 notes \u{b7} on time";

#[derive(Clone, Debug)]
struct Drawn {
    card: Rect,
    again: Vec<u64>,
    close: Vec<u64>,
    hovered: bool,
}

fn screen(w: f32, h: f32, song: &'static str, banner: bool) -> Harness<'static, Drawn> {
    let mut hn = Harness::builder()
        .with_size(vec2(w, h))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, d: &mut Drawn| {
                let card = regions(ui.max_rect()).note_card;
                d.card = card;
                let out = note_view::show(
                    ui,
                    card,
                    &NoteViewView {
                        song: None,
                        hovering: false,
                        banner: banner
                            .then(|| BannerView::import(3, "Couldn\u{2019}t open x.mid.")),
                        roll: None,
                        view: ocb_app::ui::roll::RollView::default(),
                        cursor_us: 0,
                        preview: ocb_app::ui::main_screen::PreviewView::default(),
                        end_card: Some(EndCardView {
                            seq: 7,
                            song,
                            detail: DETAIL,
                        }),
                    },
                );
                d.again.extend(out.endcard_again);
                d.close.extend(out.endcard_close);
                d.hovered = out.endcard_hovered;
            },
            Drawn {
                card: Rect::NOTHING,
                again: Vec::new(),
                close: Vec::new(),
                hovered: false,
            },
        );
    hn.run();
    hn
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

/// The card's rect, from its parchment fill (the last one painted).
fn card_rect(h: &Harness<'static, Drawn>) -> (Rect, Vec<common::Flat>) {
    let flat = common::shapes_flat(&h.output().shapes);
    let r = flat
        .iter()
        .rev()
        .find_map(|f| match &f.shape {
            Shape::Rect(r) if r.fill == ec::FILL && r.rect.width() < 500.0 => Some(r.rect),
            _ => None,
        })
        .expect("the card's fill");
    (r, flat)
}

/// D4: geometry, ring, brackets, title colours, buttons, nodes.
#[test]
fn g59_layout_and_looks() {
    for (w, hgt) in [(1024.0, 680.0), (1280.0, 800.0)] {
        let h = screen(w, hgt, "Ode to Joy", false);
        let ctx = format!("{w}x{hgt}");
        let (r, flat) = card_rect(&h);
        let note = h.state().card;
        let want_w = ec::WIDTH.min(note.width() - 2.0 * ec::RING);
        assert!(near(r.width(), want_w), "{ctx}: width {}", r.width());
        assert!(near(r.center().x, note.center().x), "{ctx}: centred");
        assert!(
            near(r.center().y, note.top() + note.height() * 0.52),
            "{ctx}: 52 %"
        );
        // The Frame ring, 6 pt around it, painted before the fill.
        let ring = flat
            .iter()
            .find(|f| matches!(&f.shape, Shape::Rect(x) if x.fill == ec::RING_COLOR && near(x.rect.width(), r.width() + 2.0 * ec::RING)))
            .expect("the ring");
        match &ring.shape {
            Shape::Rect(x) => {
                assert!(near(x.rect.top(), r.top() - 6.0), "{ctx}");
                assert!(near(x.rect.left(), r.left() - 6.0), "{ctx}");
            }
            _ => unreachable!(),
        }
        // The four corner brackets (the shared painter), inside the card.
        let brackets: Vec<common::Flat> = flat
            .iter()
            .filter(|f| {
                common::uses(&f.shape, theme::BRACKET)
                    && common::inside(f.shape.visual_bounding_rect(), r, 0.01)
            })
            .cloned()
            .collect();
        common::check_brackets(&brackets, r, &ctx);
        // The nodes.
        let title = h
            .get_by_role_and_label(Role::Group, "You played Ode to Joy!")
            .rect();
        assert!(title.contains_rect(r), "{ctx}: the card's node covers it");
        let t = h
            .get_by_role_and_label(Role::Label, "You played Ode to Joy!")
            .rect();
        assert!(near(t.center().x, r.center().x), "{ctx}: title centred");
        assert!(near(t.top(), r.top() + ec::PADDING_TOP), "{ctx}: title top");
        let d = h.get_by_role_and_label(Role::Label, DETAIL).rect();
        assert!(near(d.center().x, r.center().x), "{ctx}: detail centred");
        assert!(d.top() > t.bottom(), "{ctx}");
        let a = h.get_by_role_and_label(Role::Button, PLAY_AGAIN).rect();
        let c = h.get_by_role_and_label(Role::Button, CLOSE).rect();
        assert!(near(a.top(), c.top()), "{ctx}: one row");
        assert!(near(c.left() - a.right(), ec::BUTTON_GAP), "{ctx}: gap");
        assert!(
            near((a.left() + c.right()) / 2.0, r.center().x),
            "{ctx}: centred group"
        );
        assert!(
            near(a.bottom(), r.bottom() - ec::PADDING_BOTTOM),
            "{ctx}: bottom padding"
        );
        assert!(
            near(a.top(), d.top() + ec::DETAIL_HEIGHT + ec::DETAIL_GAP),
            "{ctx}: detail gap"
        );
        // Play again: ink fill; Close: an ink outline, no fill.
        let fills: Vec<Rect> = flat
            .iter()
            .filter_map(|f| match &f.shape {
                Shape::Rect(x) if x.fill == theme::INK => Some(x.rect),
                _ => None,
            })
            .collect();
        assert!(
            fills.iter().any(|f| f.contains_rect(a.shrink(1.0))),
            "{ctx}: ink fill"
        );
        assert!(
            !fills.iter().any(|f| f.contains_rect(c.shrink(1.0))),
            "{ctx}: Close not filled"
        );
        assert!(
            flat.iter().any(|f| matches!(&f.shape, Shape::Rect(x)
                if x.stroke.color == theme::INK && near(x.rect.width(), c.width()))),
            "{ctx}: Close outlined in ink"
        );
    }
}

/// D4: the title is one galley in three sections: ink, amber-ink, ink.
#[test]
fn g59_title_colours() {
    let h = screen(1280.0, 800.0, "Greensleeves", false);
    let g = end_card::title_galley(&h.ctx, "Greensleeves", 380.0);
    assert_eq!(g.text(), "You played Greensleeves!");
    let colours: Vec<egui::Color32> = g.job.sections.iter().map(|s| s.format.color).collect();
    assert_eq!(colours, [theme::INK, theme::AMBER_INK, theme::INK]);
    assert_eq!(ec::SONG_NAME, theme::AMBER_INK);
    assert_eq!(ec::FOREGROUND, theme::INK);
    assert_eq!(ec::DETAIL, theme::INK_SOFT);
    // A long name wraps inside the card, which grows.
    let long = "A very long song name that does not fit on one line at all";
    let h2 = screen(1280.0, 800.0, long, false);
    let (r, _) = card_rect(&h2);
    let (short, _) = card_rect(&h);
    assert!(r.height() > short.height());
    let t = h2
        .get_by_role_and_label(Role::Label, &format!("You played {long}!"))
        .rect();
    assert!(t.width() <= r.width() - 2.0 * ec::PADDING_X + 0.5);
}

/// AC 3: Play again and Close report the card's seq; the hover is
/// reported over the card only; drawn over a banner.
#[test]
fn g59_actions_and_hover() {
    let mut h = screen(1280.0, 800.0, "Ode to Joy", true);
    let (r, _) = card_rect(&h);
    assert!(h.query_by_label("Couldn\u{2019}t open x.mid.").is_some());
    h.get_by_role_and_label(egui::accesskit::Role::Button, PLAY_AGAIN)
        .click();
    h.run();
    assert_eq!(h.state().again, vec![7]);
    h.get_by_role_and_label(Role::Button, CLOSE).click();
    h.run();
    assert_eq!(h.state().close, vec![7]);
    h.event(Event::PointerMoved(r.center()));
    h.run();
    assert!(h.state().hovered, "over the card");
    h.event(Event::PointerMoved(pos2(r.left() - 3.0, r.top() - 3.0)));
    h.run();
    assert!(h.state().hovered, "over the ring");
    h.event(Event::PointerMoved(Pos2::new(5.0, 5.0)));
    h.run();
    assert!(!h.state().hovered, "away");
}

/// D4: on a note view narrower than 440 + 2 × 6 pt the card shrinks to it.
#[test]
fn g59_narrow_note_view() {
    let note = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 500.0));
    assert!((end_card::width(note) - 388.0).abs() < 0.01);
    let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 500.0));
    assert!((end_card::width(wide) - 440.0).abs() < 0.01);
    let r = end_card::card_rect(wide, ec::TITLE_HEIGHT);
    assert!((r.center().x - 450.0).abs() <= 0.5);
    assert!((r.height() - (24.0 + 29.0 + 4.0 + 18.0 + 16.0 + 32.0 + 20.0)).abs() < 0.01);
    // A short note view keeps the card inside it.
    let short = Rect::from_min_size(pos2(0.0, 100.0), vec2(900.0, 120.0));
    let r = end_card::card_rect(short, ec::TITLE_HEIGHT);
    assert!(r.top() >= 100.0 + ec::RING - 0.5);
}
