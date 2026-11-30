//! G.43 (Story 6.1 AC 2): Play from start drawn by the main screen in the
//! bottom bar's second slot: the `button-play-secondary` look, the painted
//! ⏮ (a bar and a triangle, no node), "Play from start" over "0:00",
//! enabled and disabled states, the tooltip as its description, not
//! focusable when disabled; the copy and `play.rs` checks.
//!
//! G.45 (Story 6.2 AC 1, 3): Play from cursor in the first slot
//! (`button-play-primary`: amber, glow, painted ▶, the position as its
//! sub-line), disabled without glow, and the full gating order with the
//! shared disabled tooltip and its fix line.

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
    self, PLAY_CURSOR_LABEL, PLAY_OFF_LINKS, PLAY_OFF_NO_SONG, PLAY_START_LABEL, PLAY_START_SUB,
    PLAY_START_TOOLTIP,
};
use ocb_app::ui::bottom_bar::{self, PlayButtonView};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::{paint, theme};

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

fn screen(view: PlayButtonView<'static>, ppp: f32) -> Harness<'static, Drawn> {
    screen2(off_cursor(), view, ppp)
}

/// Play from cursor disabled (no song): the default of the G.43 screens.
fn off_cursor() -> PlayButtonView<'static> {
    PlayButtonView {
        enabled: false,
        tooltip: PLAY_OFF_NO_SONG,
        sub: "0:00",
    }
}

fn screen2(
    cursor: PlayButtonView<'static>,
    view: PlayButtonView<'static>,
    ppp: f32,
) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    play_cursor: cursor,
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

fn on() -> PlayButtonView<'static> {
    PlayButtonView {
        enabled: true,
        tooltip: PLAY_START_TOOLTIP,
        sub: PLAY_START_SUB,
    }
}

fn off(tooltip: &'static str) -> PlayButtonView<'static> {
    PlayButtonView {
        enabled: false,
        tooltip,
        sub: PLAY_START_SUB,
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
    // (Play from cursor's sub-line can be "0:00" too: the one in this slot.)
    let sub = texts
        .iter()
        .find(|(t, r, _)| t == PLAY_START_SUB && s.contains_rect(*r))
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

// ---------------------------------------------------------------- G.45
//
// Story 6.2: Play from cursor in slot 0 (`button-play-primary`) and the
// full gating order with its tooltips.

fn cursor_on(sub: &'static str, tooltip: &'static str) -> PlayButtonView<'static> {
    PlayButtonView {
        enabled: true,
        tooltip,
        sub,
    }
}

/// The Play from cursor slot of the drawn screen.
fn slot0(h: &Harness<'_, Drawn>) -> Rect {
    let bar = regions(h.state().content).bottom;
    bottom_bar::layout(bar, bottom_bar::stop_width(&h.ctx)).play_cursor
}

/// AC 1: in slot 0 (190×60 at 16 pt from the bar's left) with the primary
/// look: the amber glow behind an amber fill with no border, the ▶ at
/// 22 pt in `ink`, "Play from cursor" over the position, one Button node
/// with the tooltip as description, focusable.
#[test]
fn g45_play_cursor_look() {
    let tip = "Play the song on the Switch from 0:42.";
    let h = screen2(cursor_on("0:42", tip), on(), 1.0);
    let s = slot0(&h);
    let bar = regions(h.state().content).bottom;
    assert!(near(s.left(), bar.left() + 16.0));
    assert!(near(s.width(), 190.0) && near(s.height(), 60.0));
    let node = h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL);
    assert!(near(node.rect().left(), s.left()) && near(node.rect().right(), s.right()));
    assert!(!node.accesskit_node().is_disabled());
    assert_eq!(node.accesskit_node().description().as_deref(), Some(tip));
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
    assert!(
        flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.fill == theme::AMBER && r.blur_width == 0.0)),
        "the amber fill"
    );
    assert!(
        !flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.stroke.width > 0.0 && r.stroke.color.a() > 0)),
        "no border"
    );
    // The glow: a blurred `amber-glow` rect around the button, before it.
    let glow = flat.iter().position(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if r.fill == theme::AMBER_GLOW && r.blur_width > 0.0
            && r.rect.contains_rect(s.shrink(1.0)))
    });
    let fill = flat.iter().position(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5) && r.fill == theme::AMBER)
    });
    assert!(glow.is_some() && glow < fill, "the glow under the fill");
    let texts = common::texts(&flat);
    let label = texts
        .iter()
        .find(|(t, _, _)| t == PLAY_CURSOR_LABEL)
        .unwrap()
        .1;
    let sub = texts.iter().find(|(t, _, _)| t == "0:42").unwrap().1;
    assert!(s.contains_rect(label) && s.contains_rect(sub));
    assert!(sub.top() >= label.top());
    let icon = Rect::from_min_size(
        egui::pos2(s.left() + 22.0, s.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    assert!(label.left() >= icon.right() + 12.0 - 1.0, "{label:?}");
    // The ▶: one filled triangle in `ink` inside the icon box.
    let triangle = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Path(p) if p.closed && p.fill == theme::INK
            && icon.expand(1.0).contains_rect(f.shape.visual_bounding_rect()))
    });
    assert!(triangle, "the painted ▶");
}

/// AC 1: disabled: `button-disabled` at 45 % (faded `panel-raised`, never
/// amber), no glow, not focusable, no click; enabled: a click is reported.
#[test]
fn g45_play_cursor_disabled() {
    let mut h = screen2(off_cursor(), on(), 1.0);
    let s = slot0(&h);
    let node = h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL);
    assert!(node.accesskit_node().is_disabled());
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some(PLAY_OFF_NO_SONG)
    );
    assert!(
        !node
            .accesskit_node()
            .data()
            .supports_action(egui::accesskit::Action::Focus)
    );
    let flat = common::shapes_flat(&h.output().shapes);
    let dim = theme::components::button_play_primary::DISABLED_OPACITY;
    assert!(flat.iter().any(|f| matches!(&f.shape,
        Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
            && r.fill == theme::PANEL_RAISED.gamma_multiply(dim))));
    assert!(!flat.iter().any(|f| matches!(&f.shape,
        Shape::Rect(r) if (r.fill == theme::AMBER || r.fill == theme::AMBER.gamma_multiply(dim)
            || r.fill == theme::AMBER_GLOW || r.fill == theme::AMBER_GLOW.gamma_multiply(dim))
            && r.rect.intersects(s))));
    h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    h.step();
    assert!(!h.state().out.play_cursor_clicked);
    let mut h = screen2(cursor_on("0:00", "x"), on(), 1.0);
    h.get_by_role_and_label(Role::Button, PLAY_CURSOR_LABEL)
        .click();
    h.step();
    assert!(h.state().out.play_cursor_clicked);
    assert!(!h.state().out.play_start_clicked);
}

/// G.1: "Play from cursor" and a long position fit the slot at ppp 1–2.
#[test]
fn g45_label_fits() {
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen2(cursor_on("59:59", "x"), on(), ppp);
        let m = |st: &theme::TypeStyle, t: &str| {
            paint::layout_line(&h.ctx, st, t, egui::Color32::BLACK).rect
        };
        let both = m(&theme::BUTTON_LG, PLAY_CURSOR_LABEL).height()
            + m(&theme::BUTTON_LG_SUB, "59:59").height();
        assert!(both <= 60.0, "{ppp}");
        let w = 22.0 + 16.0 + 12.0 + m(&theme::BUTTON_LG, PLAY_CURSOR_LABEL).width();
        assert!(
            w <= slot0(&h).width(),
            "{ppp}: the label overflows the slot"
        );
    }
}

fn led(label: &'static str, ok: bool, tooltip: &[&str]) -> leds::Led {
    leds::Led {
        state: if ok {
            leds::LedState::Ok
        } else {
            leds::LedState::Error
        },
        label,
        detail: None,
        tooltip: tooltip.iter().map(|t| (*t).to_owned()).collect(),
        reason: leds::Reason::Start,
        status_age_us: None,
        session_age_us: None,
    }
}

/// LEDs with a fix line on each (the strip's own strings).
fn leds_with_fixes() -> leds::Leds {
    leds::Leds {
        pc_bridge: led(
            "Bridge",
            false,
            &["No bridge found.", "Plug the bridge into your PC."],
        ),
        bridge_controller: led(
            "Controller",
            false,
            &["No answer from the controller.", "Check the three wires."],
        ),
        switch: led(
            "Switch",
            false,
            &[
                "Switch – not ready",
                "Turn on Pro Controller Wired Communication, wake the Switch, check the cable.",
                "Undock the Switch.",
            ],
        ),
        next_change_in_us: None,
    }
}

/// AC 3, D4, D6: the first refusal in the order link/firmware › playing ›
/// no song › updating › too-short › invalid score › a STOP still to be
/// resent › the gamepad's hold,
/// each later fact set too (so the earlier one wins), and the shared
/// tooltip of both buttons with its fix line.
#[test]
fn g45_gating_order_and_tooltips() {
    use ocb_app::gating::Block;
    use ocb_app::play::{
        Facts, PLAY_CURSOR_TOOLTIP_PREFIX, PLAY_OFF_FIRMWARE, PLAY_OFF_INVALID_SCORE,
        PLAY_OFF_PLAYING, PLAY_OFF_UPDATING, PlayFrom, Refused, button, first_refusal,
    };
    let fixes = leds_with_fixes();
    let all_bad = Facts {
        gate: Some(Block::SwitchNotReady),
        song: false,
        current: false,
        too_short: 3,
        score_errors: 2,
        active: true,
        pad: true,
        stop_pending: true,
    };
    let ok = Facts {
        gate: None,
        song: true,
        current: true,
        too_short: 0,
        score_errors: 0,
        active: false,
        pad: false,
        stop_pending: false,
    };
    let fw = Block::FirmwareUpdate {
        controller_proto: 2,
        app_proto: 1,
    };
    let links = |fix: &str| format!("{PLAY_OFF_LINKS}\n{fix}");
    let rows: Vec<(Facts, Option<Refused>, Option<String>)> = vec![
        (
            Facts {
                gate: Some(Block::Worker),
                ..all_bad
            },
            Some(Refused::Blocked),
            Some(links("Bridge: plug the bridge into your PC.")),
        ),
        (
            Facts {
                gate: Some(Block::NoBridge),
                ..all_bad
            },
            Some(Refused::Blocked),
            Some(links("Bridge: plug the bridge into your PC.")),
        ),
        (
            Facts {
                gate: Some(fw),
                ..all_bad
            },
            Some(Refused::Blocked),
            Some(format!("{PLAY_OFF_FIRMWARE}\n{}", leds::REQUIRED_FIX)),
        ),
        (
            Facts {
                gate: Some(Block::ControllerLink),
                ..all_bad
            },
            Some(Refused::Blocked),
            Some(links("Controller: check the three wires.")),
        ),
        (
            all_bad,
            Some(Refused::Blocked),
            Some(links(
                "Switch: turn on Pro Controller Wired Communication, wake the Switch, check the cable.",
            )),
        ),
        (
            Facts {
                gate: Some(Block::Playing),
                ..all_bad
            },
            Some(Refused::Busy),
            Some(PLAY_OFF_PLAYING.to_owned()),
        ),
        (
            Facts {
                gate: None,
                active: false,
                stop_pending: false,
                ..all_bad
            },
            Some(Refused::NoSong),
            Some(PLAY_OFF_NO_SONG.to_owned()),
        ),
        (
            Facts {
                song: true,
                current: false,
                too_short: 3,
                score_errors: 2,
                pad: true,
                ..ok
            },
            Some(Refused::Updating),
            Some(PLAY_OFF_UPDATING.to_owned()),
        ),
        (
            Facts {
                too_short: 3,
                score_errors: 2,
                pad: true,
                ..ok
            },
            Some(Refused::TooShort),
            Some("3 notes too short \u{2013} slow down to play.".to_owned()),
        ),
        (
            Facts { too_short: 1, ..ok },
            Some(Refused::TooShort),
            Some("1 note too short \u{2013} slow down to play.".to_owned()),
        ),
        (
            Facts {
                score_errors: 2,
                pad: true,
                ..ok
            },
            Some(Refused::InvalidScore),
            Some(PLAY_OFF_INVALID_SCORE.to_owned()),
        ),
        // A STOP still to be resent: after the song reasons (nothing
        // plays), before the pad's hold (review 2026-11-30).
        (
            Facts {
                stop_pending: true,
                pad: true,
                ..ok
            },
            Some(Refused::Busy),
            Some(PLAY_OFF_PLAYING.to_owned()),
        ),
        // The gamepad's hold leaves both enabled (6.1 D8).
        (Facts { pad: true, ..ok }, Some(Refused::Pad), None),
        (ok, None, None),
    ];
    for (f, want, off) in rows {
        let r = first_refusal(f);
        assert_eq!(r, want, "{f:?}");
        let c = button(PlayFrom::Cursor, r, f.gate, &fixes, 42_000_000, f.too_short);
        let st = button(PlayFrom::Start, r, f.gate, &fixes, 42_000_000, f.too_short);
        assert_eq!(c.sub, "0:42");
        assert_eq!(st.sub, PLAY_START_SUB);
        match off {
            Some(tip) => {
                assert!(!c.enabled && !st.enabled, "{f:?}");
                assert_eq!(c.tooltip, tip, "{f:?}");
                assert_eq!(st.tooltip, tip, "the same tooltip on both");
            }
            None => {
                assert!(c.enabled && st.enabled, "{f:?}");
                assert_eq!(c.tooltip, format!("{PLAY_CURSOR_TOOLTIP_PREFIX}0:42."));
                assert_eq!(st.tooltip, PLAY_START_TOOLTIP);
            }
        }
    }
    // An LED with no fix line: "<Label>: wait a moment.".
    let checking = leds::evaluate(None, 0, WorkerHealth::Running);
    let r = Some(Refused::Blocked);
    let c = button(
        PlayFrom::Cursor,
        r,
        Some(Block::BridgeNotReady),
        &checking,
        0,
        0,
    );
    assert_eq!(c.tooltip, links("Bridge: wait a moment."));
}
