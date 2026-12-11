//! G.53 (Story 6.5 AC 4; UX-DR38): the gamepad panel as a live view, drawn
//! alone: the "Locked · live view" chip (`chip-locked`), the controls the
//! song presses drawn `gamepad-control-lit` (amber fill, ink letter, amber
//! glow under them), a deflected stick lit at its value, the live caption,
//! the "Now:" line with painted arrows and its spoken node, both variants,
//! no hover tint while live, the copy's banned words.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Event, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use ocb_app::gamepad::{CAPTION, Control, Stick};
use ocb_app::leds::banned_word;
use ocb_app::live;
use ocb_app::ui::gamepad::{self, LiveView, PadGeometry, PadView, TextHeights, Variant};
use ocb_app::ui::layout::regions;
use ocb_app::ui::theme;
use ocb_core::protocol::consts::{BTN_Y, HAT_UP};
use ocb_core::protocol::{NEUTRAL, State};

const YDUP: State = State {
    buttons: BTN_Y,
    hat: HAT_UP,
    ..NEUTRAL
};

fn region_of(w: f32, h: f32) -> Rect {
    regions(Rect::from_min_size(Pos2::ZERO, vec2(w, h))).gamepad
}

fn live_view(state: State, pitch: Option<u8>, variant: Variant) -> PadView {
    PadView {
        enabled: false,
        live: Some(LiveView { state, pitch }),
        variant,
        ..PadView::default()
    }
}

fn panel(w: f32, h: f32, view: PadView) -> Harness<'static, Rect> {
    let mut hn = Harness::builder()
        .with_size(vec2(w, h))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, region: &mut Rect| {
                *region = region_of(w, h);
                let _ = gamepad::show(ui, *region, &view);
            },
            Rect::NOTHING,
        );
    hn.run();
    hn
}

/// The filled circle centred on `c` with radius `r`, if any: its fill and
/// paint index.
fn circle_at(flat: &[common::Flat], c: Pos2, r: f32) -> Option<(egui::Color32, usize)> {
    flat.iter().find_map(|f| match &f.shape {
        Shape::Circle(k) if k.center.distance(c) < 0.01 && (k.radius - r).abs() < 0.01 => {
            Some((k.fill, f.index))
        }
        _ => None,
    })
}

fn rect_fill(flat: &[common::Flat], rect: Rect) -> Option<(egui::Color32, usize)> {
    flat.iter().find_map(|f| match &f.shape {
        Shape::Rect(r) if common::rect_eq(r.rect, rect, 0.01) && r.blur_width == 0.0 => {
            Some((r.fill, f.index))
        }
        _ => None,
    })
}

/// A glow (a blurred rect in `amber-glow`) around `centre`, painted before
/// `before`.
fn glow_under(flat: &[common::Flat], centre: Pos2, before: usize) -> bool {
    flat.iter().any(|f| {
        f.index < before
            && matches!(&f.shape, Shape::Rect(r)
                if r.blur_width > 0.0 && r.fill == theme::AMBER_GLOW && r.rect.contains(centre))
    })
}

fn text_color(flat: &[common::Flat], text: &str, within: Rect) -> Option<egui::Color32> {
    flat.iter().find_map(|f| match &f.shape {
        Shape::Text(t)
            if t.galley.text() == text
                && within.contains(t.galley.rect.translate(t.pos.to_vec2()).center()) =>
        {
            Some(t.fallback_color)
        }
        _ => None,
    })
}

/// The texts painted inside `rect`, in paint order, joined.
fn joined(flat: &[common::Flat], rect: Rect) -> String {
    common::texts(flat)
        .into_iter()
        .filter(|(_, r, _)| rect.contains(r.center()))
        .map(|(t, _, _)| t)
        .collect()
}

/// Chip, lit controls, caption and the "Now:" line in the full panel.
#[test]
fn g53_full_live_look() {
    let hn = panel(1280.0, 800.0, live_view(YDUP, Some(72), Variant::Full));
    let region = *hn.state();
    let flat = common::shapes_flat(&hn.output().shapes);
    let lay = gamepad::layout(region, TextHeights::measure(&hn.ctx));
    let inner = region.shrink(10.0);
    // The chip: its slot, the tokens, its text and node.
    let chip = gamepad::locked_chip_rect(&hn.ctx, inner.right(), lay.tab);
    assert!((chip.right() - inner.right()).abs() < 0.01, "right-aligned");
    assert!((chip.bottom() - (lay.tab.bottom() - 3.0)).abs() < 0.01);
    // The `chip-locked` padding: 8 pt each side of the text, 1 pt above
    // and below the chip line.
    let text_w = common::texts(&common::shapes_flat(&hn.output().shapes))
        .into_iter()
        .find(|(t, _, _)| t == live::CHIP_LOCKED)
        .map(|(_, r, _)| r.width())
        .unwrap();
    assert!(
        (chip.width() - (text_w.ceil() + 16.0)).abs() <= 1.0,
        "chip width {} for text {text_w}",
        chip.width()
    );
    assert!((chip.height() - (gamepad::CHIP_TEXT_HEIGHT + 2.0)).abs() < 0.01);
    let shape = flat
        .iter()
        .find_map(|f| match &f.shape {
            Shape::Rect(r) if common::rect_eq(r.rect, chip, 0.01) => Some(r.clone()),
            _ => None,
        })
        .expect("the chip rect");
    assert_eq!(shape.fill, theme::WELL);
    assert_eq!(shape.stroke.color, theme::RULE_STRONG);
    assert!((shape.stroke.width - 1.0).abs() < 0.01);
    assert_eq!(
        shape.corner_radius,
        theme::corner(theme::components::chip_locked::RADIUS)
    );
    assert_eq!(
        text_color(&flat, live::CHIP_LOCKED, chip),
        Some(theme::TEXT_MUTED)
    );
    let _ = hn.get_by_role_and_label(Role::Label, live::CHIP_LOCKED);
    // No keys-active chip.
    assert!(text_color(&flat, gamepad::CHIP_KEYS_ACTIVE, region).is_none());
    // The live caption replaces the gamepad caption.
    assert!(text_color(&flat, live::LIVE_CAPTION, lay.caption).is_some());
    assert!(text_color(&flat, CAPTION, region).is_none());
    // Lit: Y and D-pad up; unlit: A, D-pad down.
    let g = PadGeometry::new(lay.pad.min);
    let circle = |c: Control| match g.control(c) {
        gamepad::ControlShape::Circle(k) => k,
        gamepad::ControlShape::Rect(..) => panic!("{c:?} is round"),
    };
    let y = circle(Control::Y);
    let (fill, idx) = circle_at(&flat, y.center, y.radius).expect("Y");
    assert_eq!(fill, theme::AMBER, "Y lit");
    assert!(glow_under(&flat, y.center, idx), "Y glows");
    assert_eq!(
        text_color(&flat, "Y", y.rect()),
        Some(theme::INK),
        "ink letter"
    );
    let a = circle(Control::A);
    let (fill, _) = circle_at(&flat, a.center, a.radius).expect("A");
    assert_eq!(fill, theme::components::gamepad_control::FILL, "A unlit");
    assert!(!glow_under(&flat, a.center, usize::MAX), "A has no glow");
    assert_eq!(text_color(&flat, "A", a.rect()), Some(theme::TEXT));
    let up = g.control(Control::DUp).rect();
    let (fill, idx) = rect_fill(&flat, up).expect("D-pad up");
    assert_eq!(fill, theme::AMBER, "D-pad up lit");
    assert!(glow_under(&flat, up.center(), idx));
    let down = g.control(Control::DDown).rect();
    assert_eq!(
        rect_fill(&flat, down).unwrap().0,
        theme::components::gamepad_control::FILL
    );
    // The "Now:" line: ↑ and ♯ painted (no symbol character in a galley),
    // the words in the node.
    let now = joined(&flat, lay.hint);
    assert_eq!(now, "Now: Y + D (C5)", "arrows painted");
    for t in common::texts(&flat) {
        assert!(
            !t.0.contains(['\u{2191}', '\u{2193}', '\u{266f}']),
            "symbol character in {:?}",
            t.0
        );
    }
    let _ = hn.get_by_role_and_label(Role::Label, "Now: Y + D-pad up (C5)");
}

/// A sharp, the stick, nothing pressed, and the spoken forms.
#[test]
fn g53_now_line_forms() {
    let s = State {
        buttons: BTN_Y,
        hat: ocb_core::protocol::consts::HAT_DOWN,
        ly: 0x00,
        ..NEUTRAL
    };
    assert_eq!(
        ocb_app::ui::roll::pieces_text(&gamepad::now_pieces(&s, Some(73))),
        "Now: Y + D\u{2193} + S\u{2191} (C\u{266f}5)"
    );
    assert_eq!(
        gamepad::now_spoken(&s, Some(73)),
        "Now: Y + D-pad down + stick up (C sharp 5)"
    );
    assert_eq!(
        ocb_app::ui::roll::pieces_text(&gamepad::now_pieces(&NEUTRAL, None)),
        "Now: \u{2013}"
    );
    assert_eq!(gamepad::now_spoken(&NEUTRAL, None), "Now: nothing");
    // A modifier alone (the lead before a note): no pitch.
    let lead = State {
        hat: HAT_UP,
        ..NEUTRAL
    };
    assert_eq!(gamepad::now_spoken(&lead, None), "Now: D-pad up");
    let hn = panel(1280.0, 800.0, live_view(NEUTRAL, None, Variant::Full));
    let region = *hn.state();
    let flat = common::shapes_flat(&hn.output().shapes);
    let lay = gamepad::layout(region, TextHeights::measure(&hn.ctx));
    assert_eq!(joined(&flat, lay.hint), "Now: \u{2013}");
    let _ = hn.get_by_role_and_label(Role::Label, "Now: nothing");
}

/// A deflected stick: its knob lit at the state's value.
#[test]
fn g53_stick_lit() {
    let s = State {
        buttons: BTN_Y,
        ly: 0x00,
        ..NEUTRAL
    };
    let hn = panel(1280.0, 800.0, live_view(s, Some(76), Variant::Full));
    let region = *hn.state();
    let flat = common::shapes_flat(&hn.output().shapes);
    let lay = gamepad::layout(region, TextHeights::measure(&hn.ctx));
    let g = PadGeometry::new(lay.pad.min);
    let well = g.well(Stick::Left);
    let knob = well.center + gamepad::knob_offset(0x80, 0x00);
    let (fill, idx) = circle_at(&flat, knob, g.knob_radius).expect("left knob");
    assert_eq!(fill, theme::AMBER);
    assert!(glow_under(&flat, knob, idx));
    let right = g.well(Stick::Right).center;
    let (fill, _) = circle_at(&flat, right, g.knob_radius).expect("right knob");
    assert_eq!(
        fill,
        theme::components::gamepad_control::FILL,
        "centred: unlit"
    );
}

/// The compact grid: the chip, Y lit, the "Now:" node.
#[test]
fn g53_compact_live() {
    let (w, h) = (1024.0, 680.0);
    let hn = panel(w, h, live_view(YDUP, Some(72), Variant::Compact));
    let region = *hn.state();
    let flat = common::shapes_flat(&hn.output().shapes);
    let lay = gamepad::compact_layout(region, TextHeights::measure(&hn.ctx));
    let g = PadGeometry::compact(lay.grid.min);
    let y = g.control(Control::Y).rect();
    let lit = flat.iter().any(|f| match &f.shape {
        Shape::Circle(k) => y.contains(k.center) && k.fill == theme::AMBER,
        Shape::Rect(r) => common::rect_eq(r.rect, y, 0.01) && r.fill == theme::AMBER,
        _ => false,
    });
    assert!(lit, "Y lit in the grid");
    assert!(text_color(&flat, live::CHIP_LOCKED, region).is_some());
    assert!(text_color(&flat, live::LIVE_CAPTION, lay.caption).is_some());
    assert!(
        hn.query_by_role_and_label(Role::Label, "Now: Y + D-pad up (C5)")
            .is_some(),
        "the Now node"
    );
}

/// No hover tint while live, even with the gate open in the view.
#[test]
fn g53_no_hover_tint() {
    let mut view = live_view(NEUTRAL, None, Variant::Full);
    view.enabled = true;
    let mut hn = panel(1280.0, 800.0, view);
    let region = *hn.state();
    let lay = gamepad::layout(region, TextHeights::measure(&hn.ctx));
    let g = PadGeometry::new(lay.pad.min);
    let a = match g.control(Control::A) {
        gamepad::ControlShape::Circle(k) => k,
        gamepad::ControlShape::Rect(..) => panic!(),
    };
    hn.event(Event::PointerMoved(a.center));
    hn.run();
    let flat = common::shapes_flat(&hn.output().shapes);
    let (fill, _) = circle_at(&flat, a.center, a.radius).unwrap();
    assert_eq!(fill, theme::components::gamepad_control::FILL);
}

/// The copy passes the banned-words check.
#[test]
fn g53_copy() {
    for s in live::COPY {
        assert_eq!(banned_word(s), None, "{s}");
    }
}
