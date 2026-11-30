//! G.43 (Story 6.1 AC 2): Play from start drawn by the main screen in the
//! bottom bar's second slot: the `button-play-secondary` look, the painted
//! ⏮ (a bar and a triangle, no node), "Play from start" over "0:00",
//! enabled and disabled states, the tooltip as its description, not
//! focusable when disabled; the copy and `play.rs` checks.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::play::{
    self, PLAY_OFF_LINKS, PLAY_OFF_NO_SONG, PLAY_START_LABEL, PLAY_START_SUB, PLAY_START_TOOLTIP,
};
use ocb_app::ui::bottom_bar::{self, PlayStartView};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::{paint, theme};

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

fn screen(view: PlayStartView, ppp: f32) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    play_start: view,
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

fn on() -> PlayStartView {
    PlayStartView {
        enabled: true,
        tooltip: PLAY_START_TOOLTIP,
    }
}

fn off(tooltip: &'static str) -> PlayStartView {
    PlayStartView {
        enabled: false,
        tooltip,
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

/// The Play from start slot of the drawn screen.
fn slot(h: &Harness<'_, Drawn>) -> Rect {
    let bar = regions(h.state().content).bottom;
    bottom_bar::layout(bar, bottom_bar::stop_width(&h.ctx)).play_start
}

/// AC 2: in slot 1 (190×60 at `16 + 1 × (190 + 14)` from the bar's left)
/// with the secondary look, the ⏮ at 22 pt, the label over "0:00" right of
/// it, one Button node with the tooltip as description.
#[test]
fn g43_play_start_look() {
    let h = screen(on(), 1.0);
    let s = slot(&h);
    let bar = regions(h.state().content).bottom;
    assert!(near(s.left(), bar.left() + 16.0 + 190.0 + 14.0));
    assert!(near(s.width(), 190.0) && near(s.height(), 60.0));
    let node = h.get_by_role_and_label(Role::Button, PLAY_START_LABEL);
    assert!(near(node.rect().left(), s.left()) && near(node.rect().right(), s.right()));
    assert!(near(node.rect().top(), s.top()) && near(node.rect().height(), 60.0));
    assert!(!node.accesskit_node().is_disabled());
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some(PLAY_START_TOOLTIP)
    );
    assert!(
        node.accesskit_node()
            .data()
            .supports_action(egui::accesskit::Action::Focus)
    );
    let flat = common::shapes_flat(&h.output().shapes);
    let frame = |f: &&common::Flat| {
        matches!(&f.shape,
        Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
            && near(f32::from(r.corner_radius.nw), theme::rounded::XL))
    };
    assert!(flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.fill == theme::WELL)));
    assert!(flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.stroke.color == theme::RIM)));
    let texts = common::texts(&flat);
    let label = texts
        .iter()
        .find(|(t, _, _)| t == PLAY_START_LABEL)
        .unwrap()
        .1;
    let sub = texts
        .iter()
        .find(|(t, _, _)| t == PLAY_START_SUB)
        .unwrap()
        .1;
    assert!(s.contains_rect(label) && s.contains_rect(sub));
    assert!(sub.top() >= label.top());
    let icon = Rect::from_min_size(
        egui::pos2(s.left() + 22.0, s.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    assert!(label.left() >= icon.right() + 12.0 - 1.0, "{label:?}");
    // The ⏮: a bar (rect) and a triangle (a filled path), in `text`.
    let in_icon = |r: Rect| icon.expand(1.0).contains_rect(r);
    let bar_shape = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if r.fill == theme::TEXT && in_icon(r.rect))
    });
    let triangle = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Path(p) if p.closed && p.fill == theme::TEXT
            && in_icon(f.shape.visual_bounding_rect()))
    });
    assert!(bar_shape && triangle, "the painted ⏮");
    assert_eq!(
        h.query_all_by_role(Role::Image)
            .filter(|n| s.intersects(n.rect()))
            .count(),
        0,
        "no node for the icon"
    );
}

/// AC 2: disabled: `button-disabled` (45 %, muted), not focusable, the
/// given reason as its description; no click reported.
#[test]
fn g43_play_start_disabled() {
    for tip in [PLAY_OFF_NO_SONG, PLAY_OFF_LINKS] {
        let mut h = screen(off(tip), 1.0);
        let s = slot(&h);
        let node = h.get_by_role_and_label(Role::Button, PLAY_START_LABEL);
        assert!(node.accesskit_node().is_disabled());
        assert_eq!(node.accesskit_node().description().as_deref(), Some(tip));
        assert!(
            !node
                .accesskit_node()
                .data()
                .supports_action(egui::accesskit::Action::Focus)
        );
        let flat = common::shapes_flat(&h.output().shapes);
        assert!(flat.iter().any(|f| matches!(&f.shape,
            Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
                && r.fill.a() < 255 && r.fill.r() < 60)));
        // `button-disabled`: the `panel-raised` fill at 45 %, never the
        // enabled `well`.
        let dim = theme::components::button_play_secondary::DISABLED_OPACITY;
        assert!(flat.iter().any(|f| matches!(&f.shape,
            Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
                && r.fill == theme::PANEL_RAISED.gamma_multiply(dim))));
        assert!(!flat.iter().any(|f| matches!(&f.shape,
            Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
                && (r.fill == theme::WELL || r.fill == theme::WELL.gamma_multiply(dim)))));
        h.get_by_role_and_label(Role::Button, PLAY_START_LABEL)
            .click();
        h.step();
        assert!(!h.state().out.play_start_clicked);
    }
    // Enabled: a click is reported.
    let mut h = screen(on(), 1.0);
    h.get_by_role_and_label(Role::Button, PLAY_START_LABEL)
        .click();
    h.step();
    assert!(h.state().out.play_start_clicked);
}

/// G.1: the label and sub-line fit the big button at ppp 1–2.
#[test]
fn g43_fixed_heights_fit() {
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen(on(), ppp);
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&h.ctx, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        let both =
            m(&theme::BUTTON_LG, PLAY_START_LABEL) + m(&theme::BUTTON_LG_SUB, PLAY_START_SUB);
        assert!(both <= 60.0, "{ppp}");
        let s = slot(&h);
        let w = 22.0
            + 16.0
            + 12.0
            + paint::layout_line(
                &h.ctx,
                &theme::BUTTON_LG,
                PLAY_START_LABEL,
                egui::Color32::BLACK,
            )
            .rect
            .width();
        assert!(w <= s.width(), "{ppp}: the label overflows the slot");
    }
}

/// The copy passes the banned-words check, and `play.rs` has no egui.
#[test]
fn g43_copy_and_purity() {
    for s in play::COPY {
        assert_eq!(leds::banned_word(s), None, "{s}");
    }
    assert_eq!(PLAY_START_LABEL, "Play from start");
    assert_eq!(PLAY_START_SUB, "0:00");
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/play.rs"),
    )
    .unwrap();
    assert!(src.contains("pub enum Playback"), "the right file");
    let code = common::code_only(&src);
    let hits: Vec<&str> = code
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| matches!(*w, "egui" | "eframe" | "epaint" | "egui_kittest"))
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
}

/// AC 2, D8 (review 2026-11-30): the first refusal in the order link or
/// firmware › no song › updating › playing › the gamepad's hold, and the
/// enabled state and tooltip for each.
#[test]
fn g43_play_start_reasons_and_tooltips() {
    use ocb_app::gating::Block;
    use ocb_app::play::{
        Facts, PLAY_OFF_FIRMWARE, PLAY_OFF_PLAYING, PLAY_OFF_UPDATING, Refused, first_refusal,
        start_view,
    };
    let ok = Facts {
        gate: None,
        song: true,
        current: true,
        active: false,
        pad: false,
        stop_pending: false,
    };
    let fw = Block::FirmwareUpdate {
        controller_proto: 2,
        app_proto: 1,
    };
    let rows: [(Facts, Option<Refused>, bool, &str); 10] = [
        (
            Facts {
                stop_pending: true,
                pad: true,
                ..ok
            },
            Some(Refused::Busy),
            false,
            PLAY_OFF_PLAYING,
        ),
        (ok, None, true, PLAY_START_TOOLTIP),
        (
            Facts {
                gate: Some(Block::SwitchNotReady),
                song: false,
                active: true,
                ..ok
            },
            Some(Refused::Blocked),
            false,
            PLAY_OFF_LINKS,
        ),
        (
            Facts {
                gate: Some(fw),
                song: false,
                ..ok
            },
            Some(Refused::Blocked),
            false,
            PLAY_OFF_FIRMWARE,
        ),
        (
            Facts {
                song: false,
                current: false,
                active: true,
                ..ok
            },
            Some(Refused::NoSong),
            false,
            PLAY_OFF_NO_SONG,
        ),
        (
            Facts {
                current: false,
                active: true,
                gate: Some(Block::Playing),
                ..ok
            },
            Some(Refused::Updating),
            false,
            PLAY_OFF_UPDATING,
        ),
        (
            Facts {
                active: true,
                pad: true,
                ..ok
            },
            Some(Refused::Busy),
            false,
            PLAY_OFF_PLAYING,
        ),
        (
            Facts {
                gate: Some(Block::Playing),
                ..ok
            },
            Some(Refused::Busy),
            false,
            PLAY_OFF_PLAYING,
        ),
        (
            Facts { pad: true, ..ok },
            Some(Refused::Pad),
            true,
            PLAY_START_TOOLTIP,
        ),
        (
            Facts {
                gate: Some(Block::Worker),
                ..ok
            },
            Some(Refused::Blocked),
            false,
            PLAY_OFF_LINKS,
        ),
    ];
    for (f, want, enabled, tip) in rows {
        let r = first_refusal(f);
        assert_eq!(r, want, "{f:?}");
        assert_eq!(start_view(f.gate, r), (enabled, tip), "{f:?}");
    }
}
