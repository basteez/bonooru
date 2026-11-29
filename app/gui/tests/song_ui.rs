//! G.28 (Story 5.7 AC 1, 4, 6, 8): the empty state, the song panel, the
//! banner and the track picker: geometry from the mock, the copy, the
//! AccessKit nodes, and the fixed line heights that keep the layout the
//! same at every pixel density (G.1). The tokens against `DESIGN.md` are
//! G.3's (`design_tokens.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::app::{App, Mode};
use ocb_app::song::EXAMPLES;
use ocb_app::ui::layout::regions;
use ocb_app::ui::note_view::{self, DROP_TITLE};
use ocb_app::ui::song_panel::{self, NO_SONG, OPEN};
use ocb_app::ui::{paint, theme};

fn app(w: f32, h: f32, ppp: f32) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(vec2(w, h))
        .with_pixels_per_point(ppp)
        .build_eframe(|cc| App::without_link(cc, Mode::Main));
    h.run_steps(2);
    h
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

/// AC 1: the empty state's layout, copy and nodes at both window sizes.
#[test]
fn g28_empty_state() {
    for (w, hgt) in [(1024.0, 680.0), (1280.0, 800.0)] {
        let h = app(w, hgt, 1.0);
        let r = regions(h.ctx.content_rect());
        let card = r.note_card;
        let ctx = format!("{w}x{hgt}");
        // Header time, fixed-width digits, "0:00 / 0:00".
        let time = h.get_by_role_and_label(Role::Label, "0:00 / 0:00").rect();
        assert!(
            time.center().y > card.top() && time.center().y < card.top() + 40.0,
            "{ctx}"
        );
        // The drop zone: 470 wide, centred in the card under the header.
        let title = h.get_by_role_and_label(Role::Label, DROP_TITLE).rect();
        let (zone, group) = note_view::empty_layout(
            card,
            note_view::heights::DROP_TITLE,
            note_view::heights::LABEL,
            25.0,
        );
        assert_eq!(zone.width(), 470.0, "{ctx}");
        assert!(near(zone.center().x, card.center().x), "{ctx}");
        assert!(zone.top() > card.top() + 40.0, "{ctx}");
        assert!(common::inside(title, zone, 0.0), "{ctx}: title in zone");
        assert!(near(title.center().x, zone.center().x), "{ctx}");
        // The dashed border: parchment-grid strokes 2 pt wide on the zone.
        let flat = common::shapes_flat(&h.output().shapes);
        let dashes: Vec<_> = flat
            .iter()
            .filter(|f| common::stroke_color(&f.shape) == Some(theme::PARCHMENT_GRID))
            .filter(|f| common::stroke_width(&f.shape) == Some(2.0))
            .collect();
        assert!(dashes.len() > 20, "{ctx}: {} dashes", dashes.len());
        for d in &dashes {
            assert!(
                common::inside(d.shape.visual_bounding_rect(), zone, 1.5),
                "{ctx}"
            );
        }
        // Two Open… buttons: the pill (song panel) and the ink one (zone).
        let opens: Vec<Rect> = h
            .get_all_by_role_and_label(Role::Button, OPEN)
            .map(|n| n.rect())
            .collect();
        assert_eq!(opens.len(), 2, "{ctx}");
        let (pill, ink) = (opens[0], opens[1]);
        assert!(common::inside(pill, r.song, 0.0), "{ctx}");
        assert!(near(pill.right(), r.song.right() - 14.0), "{ctx}");
        assert_eq!(pill.height(), 18.0 + 2.0 * 3.0, "{ctx}: pill");
        assert!(common::inside(ink, zone, 0.0), "{ctx}");
        assert_eq!(ink.height(), 32.0, "{ctx}");
        assert!(near(ink.bottom(), zone.bottom() - 26.0), "{ctx}");
        // The label and the four chips, in order, in the group.
        let label = h
            .get_by_role_and_label(Role::Label, "OR TRY AN EXAMPLE")
            .rect();
        assert!(near(label.left(), group.left()), "{ctx}");
        let mut x = group.left();
        for e in &EXAMPLES {
            let c = h.get_by_role_and_label(Role::Button, e.title).rect();
            assert!(common::inside(c, group, 0.0), "{ctx}: {}", e.title);
            assert_eq!(c.height(), 25.0, "{ctx}");
            assert!(near(c.left(), x), "{ctx}: {}", e.title);
            x = c.right() + 8.0;
        }
        // No "New song", no "Recent" (Epic 9, 10).
        assert!(h.query_by_label("New song").is_none());
        assert!(h.query_by_label("RECENT").is_none());
        // The song panel: tab, "No song loaded", the footer hint.
        let _ = h.get_by_role_and_label(Role::Label, "Song");
        let none = h.get_by_role_and_label(Role::Label, NO_SONG).rect();
        assert!(near(none.left(), r.song.left() + 14.0), "{ctx}");
        let hint = h
            .get_by_role_and_label(Role::Label, song_panel::hint_text(false))
            .rect();
        assert!(near(hint.left(), r.song.left() + 14.0), "{ctx}");
        assert!(near(hint.bottom(), r.song.bottom() - 12.0), "{ctx}");
        assert!(h.query_all_by_role(Role::ComboBox).next().is_none());
    }
}

/// G.1 discipline: every text the layout places fits its fixed line
/// height at pixel densities 1–2 (so nothing moves with the density).
#[test]
fn g28_fixed_heights_fit() {
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = app(1280.0, 800.0, ppp);
        let c = h.ctx.clone();
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&c, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        for (what, got, max) in [
            (
                "tab",
                m(&theme::PANEL_TAB, "Song"),
                song_panel::heights::TAB + 0.5,
            ),
            (
                "file",
                m(&theme::FILENAME, "Ode.mid"),
                song_panel::heights::FILE,
            ),
            ("none", m(&theme::BODY, NO_SONG), song_panel::heights::FILE),
            (
                "label",
                m(&theme::LABEL, "TRACK"),
                song_panel::heights::LABEL,
            ),
            (
                "hint",
                m(&theme::PANEL_HINT, song_panel::hint_text(false)),
                song_panel::heights::HINT,
            ),
            ("pill", m(&theme::BUTTON_SMALL, OPEN), 18.0),
            ("chip", m(&theme::EXAMPLE_CHIP, "Frère Jacques"), 19.0),
            ("button", m(&theme::BUTTON_MD, OPEN), 20.0),
            (
                "time",
                m(&theme::BODY_STRONG, "0:00 / 0:00"),
                note_view::heights::TIME,
            ),
            (
                "drop",
                m(&theme::DROP_TITLE, DROP_TITLE),
                note_view::heights::DROP_TITLE,
            ),
        ] {
            assert!(got <= max, "ppp {ppp}: {what} {got} > {max}");
        }
    }
}

/// AC 6: the banner's place over the card (24 pt from the sides, 18 pt
/// from the bottom), its height from the mock's padding.
#[test]
fn g28_banner_geometry() {
    let card = Rect::from_min_size(pos2(266.0, 50.0), vec2(708.0, 656.0));
    let b = note_view::banner_rect(card, 21.0);
    assert_eq!(b.left(), card.left() + 24.0);
    assert_eq!(b.right(), card.right() - 24.0);
    assert_eq!(b.bottom(), card.bottom() - 18.0);
    assert_eq!(b.height(), 20.0 + 2.0 + 21.0 + 12.0 + 32.0 + 18.0);
    assert_eq!(note_view::header_rect(card).height(), 40.0);
}

/// D8 copy; AC 8: the header time.
#[test]
fn g28_copy() {
    assert_eq!(
        song_panel::hint_text(false),
        "Mapping profile: Default \u{b7} Switch 2"
    );
    assert_eq!(
        song_panel::hint_text(true),
        "Mapping profile: Custom \u{b7} Switch 2"
    );
    assert_eq!(note_view::time_text(None, 0), "0:00 / 0:00");
    assert_eq!(OPEN, "Open\u{2026}");
    assert_eq!(note_view::BANNER_TAB, "Couldn\u{2019}t open");
    assert_eq!(note_view::DISMISS, "Dismiss");
    assert_eq!(note_view::EXAMPLES_LABEL, "Or try an example");
}
