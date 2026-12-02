//! G.49 (Story 6.4 AC 2): the countdown overlay (`ui::countdown::show`)
//! over a note-view card: the veil over the card only, the numeral in
//! `typography.countdown` (cream, 8 `frame` outline copies 2 pt around
//! it, the amber halo behind), the sub-line 4 pt under it, the pair
//! centred, the AccessKit labels, no tab stop, and the veil taking the
//! clicks meant for the note view under it. Checked on the frame shapes at
//! ppp 1 and 2.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::epaint::Shape;
use egui::{Rect, Sense, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::ui::countdown::{self, CountdownView};
use ocb_app::ui::paint::feather_from_css_blur;
use ocb_app::ui::theme::{self, components::countdown as cd};

const CARD: Rect = Rect {
    min: pos2(300.0, 80.0),
    max: pos2(980.0, 600.0),
};

#[derive(Default)]
struct State {
    clicked: bool,
}

/// A clickable "note view" under the overlay, then the overlay.
fn harness(ppp: f32, view: CountdownView) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, s: &mut State| {
                let under = ui.interact(CARD, egui::Id::unique("note-view-under"), Sense::click());
                s.clicked |= under.clicked();
                countdown::show(ui, CARD, &view);
            },
            State::default(),
        );
    h.run();
    h
}

const VIEW: CountdownView = CountdownView {
    numeral: 3,
    from_us: 12_400_000,
};

#[test]
fn g49_overlay_look() {
    for ppp in [1.0_f32, 2.0] {
        let ctx = format!("ppp {ppp}");
        let h = harness(ppp, VIEW);
        let flat = common::shapes_flat(&h.output().shapes);
        // The veil: the card, `veil`, `rounded.xl`, first.
        let veils: Vec<_> = flat
            .iter()
            .filter(|f| matches!(&f.shape, Shape::Rect(r) if r.fill == theme::VEIL))
            .collect();
        assert_eq!(veils.len(), 1, "{ctx}: one veil");
        let veil = veils[0];
        let Shape::Rect(v) = &veil.shape else {
            unreachable!()
        };
        assert!(common::rect_eq(v.rect, CARD, 0.01), "{ctx}: over the card");
        assert_eq!(v.corner_radius, theme::corner(theme::rounded::XL), "{ctx}");
        assert_eq!(cd::VEIL, theme::VEIL);
        // The numeral: one cream copy and 8 frame copies, all "3".
        let threes: Vec<_> = flat
            .iter()
            .filter_map(|f| match &f.shape {
                Shape::Text(t) if t.galley.text() == "3" => Some((f.index, t.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(threes.len(), 9, "{ctx}: 8 outline copies and the numeral");
        let (cream_i, cream) = threes.last().unwrap().clone();
        let font = &cream.galley.job.sections[0].format.font_id;
        assert_eq!(font.size, 128.0, "{ctx}");
        assert_eq!(font.family, theme::Family::Display.egui_family(), "{ctx}");
        let color_of = |t: &egui::epaint::TextShape| {
            t.override_text_color
                .unwrap_or(t.galley.job.sections[0].format.color)
        };
        assert_eq!(color_of(&cream), theme::TEXT, "{ctx}: cream on top");
        let mut offsets: Vec<(i32, i32)> = threes[..8]
            .iter()
            .map(|(_, t)| {
                assert_eq!(color_of(t), theme::FRAME, "{ctx}: frame outline");
                let d = t.pos - cream.pos;
                ((d.x * 10.0).round() as i32, (d.y * 10.0).round() as i32)
            })
            .collect();
        offsets.sort_unstable();
        let mut want: Vec<(i32, i32)> = countdown::outline_offsets(2.0)
            .iter()
            .map(|d| ((d.x * 10.0).round() as i32, (d.y * 10.0).round() as i32))
            .collect();
        want.sort_unstable();
        assert_eq!(offsets, want, "{ctx}: 8 copies at 2 pt");
        assert!(want.iter().all(|(x, y)| x.abs().max(y.abs()) == 20));
        // The halo: a blurred amber-glow rect behind the numeral.
        let halo = flat
            .iter()
            .find(|f| matches!(&f.shape, Shape::Rect(r) if r.blur_width > 0.0))
            .unwrap();
        let Shape::Rect(hr) = &halo.shape else {
            unreachable!()
        };
        assert_eq!(hr.fill, theme::AMBER_GLOW, "{ctx}: amber halo");
        assert_eq!(
            hr.blur_width,
            f32::from(feather_from_css_blur(cd::HALO_BLUR)),
            "{ctx}"
        );
        let ink = ocb_app::ui::paint::ink_rect(&cream.galley, cream.pos);
        assert!(
            hr.rect.contains_rect(ink),
            "{ctx}: the halo around the numeral"
        );
        assert!(
            veil.index < halo.index && halo.index < threes[0].0,
            "{ctx}: order"
        );
        assert!(threes[..8].iter().all(|(i, _)| *i < cream_i));
        // The sub-line: 14 pt semibold cream, 4 pt under the numeral, the
        // pair centred in the card.
        let sub_text = "Starting from 0:12 \u{b7} hands off the controller";
        let sub = flat
            .iter()
            .find_map(|f| match &f.shape {
                Shape::Text(t) if t.galley.text() == sub_text => Some(t.clone()),
                _ => None,
            })
            .unwrap();
        let sf = &sub.galley.job.sections[0].format;
        assert_eq!(sf.font_id.size, 14.0, "{ctx}");
        assert_eq!(color_of(&sub), theme::TEXT, "{ctx}");
        let num_box = cream.galley.rect.translate(cream.pos.to_vec2());
        let sub_box = sub.galley.rect.translate(sub.pos.to_vec2());
        assert!(
            (sub_box.top() - (num_box.bottom() + 4.0)).abs() <= 0.5,
            "{ctx}: 4 pt gap"
        );
        assert!((num_box.center().x - CARD.center().x).abs() <= 0.5, "{ctx}");
        assert!((sub_box.center().x - CARD.center().x).abs() <= 0.5, "{ctx}");
        let block_mid = (num_box.top() + sub_box.bottom()) / 2.0;
        assert!((block_mid - CARD.center().y).abs() <= 0.5, "{ctx}: centred");
    }
}

#[test]
fn g49_labels_and_blocker() {
    let mut h = harness(1.0, VIEW);
    assert!(h.query_by_label("3").is_some(), "the numeral's label");
    assert!(
        h.query_by_label("Starting from 0:12 \u{b7} hands off the controller")
            .is_some()
    );
    // A click in the card (away from the texts) never reaches the widget
    // under the veil.
    let p = pos2(CARD.left() + 30.0, CARD.top() + 30.0);
    h.event(egui::Event::PointerMoved(p));
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
    }
    assert!(!h.state().clicked, "the veil takes the click");
    // Not a tab stop: Tab cycles through the focusable widgets (the one
    // under the veil) and never lands on the veil.
    for _ in 0..3 {
        h.event(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
        assert_ne!(
            h.ctx.memory(|m| m.focused()),
            Some(countdown::veil_id()),
            "the veil is never focused"
        );
    }
}

/// The sub-line's copy.
#[test]
fn g49_sub_line() {
    assert_eq!(
        ocb_app::countdown::sub_line(0),
        "Starting from 0:00 \u{b7} hands off the controller"
    );
    assert_eq!(
        ocb_app::countdown::sub_line(72_000_000),
        "Starting from 1:12 \u{b7} hands off the controller"
    );
}
