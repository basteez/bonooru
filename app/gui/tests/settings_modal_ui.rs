//! G.41 (Story 5.13 AC 1, 2, 5, 6, 7): the Settings gear and modal in the
//! harness at 1024 × 680 and 1440 × 900, ppp 1 and 2 (the harness adds an
//! 8 pt margin, so the content rect is read back, `Drawn`): the gear's rect,
//! node and tooltip; the modal's frame (460 pt wide, centred), title, ×,
//! the two rows with their texts and steppers, the disabled ends; Advanced
//! collapsed, then the five fields with labels, explanations at 60 fps and
//! units; the refused state; the scroll at 1024 × 680 with Advanced open;
//! the outputs; AccessKit names in words; the whole-point text heights.
//! Expected geometry is written as literals, not the constants under test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::{Event, Key, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::leds;
use ocb_app::ui::settings_modal::{self, ProfileView, SettingsModal, SettingsOutput, SettingsView};
use ocb_app::ui::status_strip::{self, StatusOutput};
use ocb_app::ui::{paint, symbols, theme};
use ocb_core::profile::{self, TimingField, USER_REFUSED_MESSAGE};
use ocb_services::profiles::{self, BUNDLED};

struct Drawn {
    modal: SettingsModal,
    profile: ProfileView,
    countdown: u8,
    volume: u8,
    /// "Don't ask again" is set (Story 6.3).
    skip: bool,
    /// Outputs of the first passes, kept until a test takes them.
    out: SettingsOutput,
    status: StatusOutput,
    content: Rect,
}

fn bundled_view() -> ProfileView {
    let r = profiles::bundled_only();
    ProfileView::new(
        &r.text,
        r.profile.timing,
        r.profile.frame_rate,
        r.profile.timing,
        false,
        None,
    )
}

fn view_of(text: &str, user_copy: bool, refused: Option<&'static str>) -> ProfileView {
    let p = profile::parse(text).unwrap();
    let bundled = profiles::bundled_only().profile.timing;
    ProfileView::new(text, p.timing, p.frame_rate, bundled, user_copy, refused)
}

const SIZES: [(f32, f32); 2] = [(1024.0, 680.0), (1440.0, 900.0)];

fn host(w: f32, hgt: f32, ppp: f32, profile: ProfileView, open: bool) -> Harness<'static, Drawn> {
    let mut modal = SettingsModal::default();
    if open {
        modal.open();
    }
    let mut h = Harness::builder()
        .with_size(vec2(w, hgt))
        .with_pixels_per_point(ppp)
        .with_max_steps(10_000)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            |ui, d: &mut Drawn| {
                d.content = ui.max_rect();
                let strip = Rect::from_min_size(d.content.min, vec2(d.content.width(), 44.0));
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let status = status_strip::show(ui, strip, &leds);
                let view = SettingsView {
                    countdown_s: d.countdown,
                    preview_volume: d.volume,
                    skip_ready_confirm: d.skip,
                    profile: &d.profile,
                };
                let out = d.modal.show(ui.ctx(), &view);
                if ui.ctx().current_pass_index() == 0 {
                    d.status.open_settings |= status.open_settings;
                    if status.open_settings {
                        d.modal.open();
                    }
                    d.out.close |= out.close;
                    d.out.countdown = out.countdown.or(d.out.countdown);
                    d.out.volume = out.volume.or(d.out.volume);
                    d.out.timing = out.timing.or(d.out.timing);
                    d.out.reset |= out.reset;
                    d.out.open_profile |= out.open_profile;
                    d.out.reset_confirm |= out.reset_confirm;
                }
            },
            Drawn {
                modal,
                profile,
                countdown: 3,
                volume: 80,
                skip: false,
                out: SettingsOutput::default(),
                status: StatusOutput::default(),
                content: Rect::NOTHING,
            },
        );
    h.run();
    h
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

fn frame_rect(h: &Harness<'_, Drawn>) -> Rect {
    common::dialog_frame_rect(&common::shapes_flat(&h.output().shapes))
}

fn button(h: &Harness<'_, Drawn>, name: &str) -> Rect {
    h.get_by_role_and_label(Role::Button, name).rect()
}

fn disabled(h: &Harness<'_, Drawn>, name: &str) -> bool {
    h.get_by_role_and_label(Role::Button, name)
        .accesskit_node()
        .is_disabled()
}

fn click(h: &mut Harness<'static, Drawn>, name: &str) {
    h.get_by_role_and_label(Role::Button, name).click();
    h.run();
}

fn take(h: &mut Harness<'static, Drawn>) -> SettingsOutput {
    std::mem::take(&mut h.state_mut().out)
}

fn label_rect(h: &Harness<'_, Drawn>, text: &str) -> Rect {
    h.get_by_role_and_label(Role::Label, text).rect()
}

/// AC 1: the gear, 24 × 24, 16 pt from the strip's right edge, centred;
/// a Button "Settings" with the tooltip "Settings" on hover and on focus;
/// a click reports it.
#[test]
fn g41_gear() {
    for (w, hgt) in SIZES {
        for ppp in [1.0, 2.0] {
            let mut h = host(w, hgt, ppp, bundled_view(), false);
            let c = h.state().content;
            let r = button(&h, "Settings");
            assert!(near(r.width(), 24.0) && near(r.height(), 24.0), "{r:?}");
            assert!(near(r.right(), c.right() - 16.0), "{r:?} {c:?}");
            assert!(near(r.center().y, c.top() + 22.0), "{r:?}");
            assert!(!disabled(&h, "Settings"));
            assert_eq!(
                status_strip::gear_rect(Rect::from_min_size(c.min, vec2(c.width(), 44.0))),
                r
            );
            let node = h.get_by_role_and_label(Role::Button, "Settings");
            assert_eq!(
                node.accesskit_node().description().as_deref(),
                Some("Settings")
            );
            // Hover: the tooltip.
            h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
            h.input_mut().events.push(Event::PointerMoved(r.center()));
            h.run();
            assert!(tooltip_text(&h).contains(&"Settings".to_owned()));
            // A click opens the modal.
            click(&mut h, "Settings");
            assert!(h.state().status.open_settings);
            assert!(h.state().modal.is_open());
            assert!(h.query_by_label("Countdown").is_some());
        }
    }
}

/// The texts painted inside tooltip frames.
fn tooltip_text(h: &Harness<'_, Drawn>) -> Vec<String> {
    let flat = common::shapes_flat(&h.output().shapes);
    let frames: Vec<(Rect, usize)> = flat
        .iter()
        .filter_map(|f| match &f.shape {
            egui::epaint::Shape::Rect(r) if r.fill == theme::tooltip_frame().fill => {
                Some((r.rect, f.index))
            }
            _ => None,
        })
        .collect();
    common::texts(&flat)
        .into_iter()
        .filter(|(_, ink, i)| frames.iter().any(|(f, at)| i > at && f.contains_rect(*ink)))
        .map(|(t, _, _)| t)
        .collect()
}

/// AC 1: the gear's tooltip shows while it has keyboard focus.
#[test]
fn g41_gear_tooltip_on_focus() {
    let mut h = host(1440.0, 900.0, 1.0, bundled_view(), false);
    h.ctx
        .memory_mut(|m| m.request_focus(status_strip::gear_id()));
    h.run();
    h.run();
    assert!(tooltip_text(&h).contains(&"Settings".to_owned()));
}

/// AC 2: the frame is 460 pt wide, centred; the title over the flourish;
/// × 24 × 24 at the top-right inner corner (26 pt padding + 1 pt border);
/// the two rows with their texts; the steppers 28 × 28; Advanced collapsed.
#[test]
fn g41_modal_geometry_and_rows() {
    for (w, hgt) in SIZES {
        for ppp in [1.0, 2.0] {
            let h = host(w, hgt, ppp, bundled_view(), true);
            let c = h.state().content;
            let f = frame_rect(&h);
            assert!(near(f.width(), 460.0), "{f:?}");
            assert!(near(f.center().x, c.center().x), "{f:?} {c:?}");
            assert!(near(f.center().y, c.center().y), "{f:?} {c:?}");
            let title = label_rect(&h, "Settings");
            assert!(f.contains_rect(title));
            assert!(near(title.top(), f.top() + 21.0), "{title:?} {f:?}");
            let x = button(&h, "Close");
            assert!(near(x.width(), 24.0) && near(x.height(), 24.0), "{x:?}");
            assert!(near(x.right(), f.right() - 27.0), "{x:?} {f:?}");
            assert!(near(x.center().y, title.center().y), "{x:?} {title:?}");
            for text in [
                "Countdown",
                "Before a song starts on the Switch.",
                "3 s",
                "Preview volume",
                "The Listen preview on this PC.",
                "80 %",
            ] {
                assert!(f.contains_rect(label_rect(&h, text)), "{text}");
            }
            // Label left, control right: the steppers end at the content's
            // right edge (27 pt inside the frame), 28 × 28.
            for name in [
                "Decrease countdown",
                "Increase countdown",
                "Decrease preview volume",
                "Increase preview volume",
            ] {
                let r = button(&h, name);
                assert!(
                    near(r.width(), 28.0) && near(r.height(), 28.0),
                    "{name} {r:?}"
                );
                assert!(!disabled(&h, name), "{name}");
            }
            assert!(near(
                button(&h, "Increase countdown").right(),
                f.right() - 27.0
            ));
            let label = label_rect(&h, "Countdown");
            assert!(near(label.left(), f.left() + 27.0), "{label:?}");
            let expl = label_rect(&h, "Before a song starts on the Switch.");
            assert!(expl.top() >= label.bottom(), "{expl:?} {label:?}");
            // The value sits between its steppers, the same in both rows.
            let v = label_rect(&h, "3 s");
            assert!(v.left() >= button(&h, "Decrease countdown").right());
            assert!(v.right() <= button(&h, "Increase countdown").left());
            assert!(near(
                button(&h, "Decrease countdown").left(),
                button(&h, "Decrease preview volume").left()
            ));
            // Advanced: collapsed, a Button with `expanded` false.
            let adv = h.get_by_role_and_label(Role::Button, "Advanced");
            assert_eq!(adv.accesskit_node().data().is_expanded(), Some(false));
            assert!(h.query_by_label("Min press").is_none());
            assert!(h.query_by_label(settings_modal::RESET).is_none());
        }
    }
}

/// AC 2: the ends of the two steppers are disabled at their bounds.
#[test]
fn g41_disabled_ends() {
    let mut h = host(1440.0, 900.0, 1.0, bundled_view(), true);
    for (c, v, dc, ic, dv, iv) in [
        (0, 0, true, false, true, false),
        (5, 100, false, true, false, true),
        (3, 50, false, false, false, false),
    ] {
        h.state_mut().countdown = c;
        h.state_mut().volume = v;
        h.run();
        assert_eq!(disabled(&h, "Decrease countdown"), dc, "{c}");
        assert_eq!(disabled(&h, "Increase countdown"), ic, "{c}");
        assert_eq!(disabled(&h, "Decrease preview volume"), dv, "{v}");
        assert_eq!(disabled(&h, "Increase preview volume"), iv, "{v}");
        assert!(h.query_by_label(&format!("{c} s")).is_some());
        assert!(h.query_by_label(&format!("{v} %")).is_some());
    }
}

/// AC 2, 3: the steppers report the next value (countdown ±1, volume ±10,
/// within the bounds); × closes.
#[test]
fn g41_outputs() {
    let mut h = host(1440.0, 900.0, 1.0, bundled_view(), true);
    click(&mut h, "Increase countdown");
    assert_eq!(take(&mut h).countdown, Some(4));
    click(&mut h, "Decrease countdown");
    assert_eq!(take(&mut h).countdown, Some(2));
    click(&mut h, "Decrease preview volume");
    assert_eq!(take(&mut h).volume, Some(70));
    click(&mut h, "Increase preview volume");
    assert_eq!(take(&mut h).volume, Some(90));
    h.state_mut().volume = 95;
    h.run();
    click(&mut h, "Increase preview volume");
    assert_eq!(take(&mut h).volume, Some(100));
    assert!(h.state().modal.is_open());
    click(&mut h, "Close");
    assert!(take(&mut h).close);
    assert!(!h.state().modal.is_open());
    assert!(h.query_by_label("Countdown").is_none());
}

/// AC 7: Esc closes the modal (consumed by it); a click on the scrim does
/// not (as `ui::modal`).
#[test]
fn g41_esc_and_scrim() {
    let mut h = host(1440.0, 900.0, 1.0, bundled_view(), true);
    h.input_mut()
        .events
        .push(Event::PointerMoved(pos2(20.0, 600.0)));
    h.run();
    h.get_by_role_and_label(Role::Button, "Close"); // still there
    let scrim = pos2(30.0, 800.0);
    h.input_mut().events.push(Event::PointerMoved(scrim));
    h.input_mut().events.push(Event::PointerButton {
        pos: scrim,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.input_mut().events.push(Event::PointerButton {
        pos: scrim,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert!(h.state().modal.is_open(), "the scrim does not close it");
    assert!(!take(&mut h).close);
    h.key_press(Key::Escape);
    h.run();
    assert!(take(&mut h).close);
    assert!(!h.state().modal.is_open());
    // Opened again: Advanced collapsed again.
    h.state_mut().modal.open();
    h.run();
    click(&mut h, "Advanced");
    assert!(h.state().modal.advanced_open());
    h.state_mut().modal.close();
    h.run();
    h.state_mut().modal.open();
    h.run();
    assert!(!h.state().modal.advanced_open());
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "Advanced")
            .accesskit_node()
            .data()
            .is_expanded(),
        Some(false)
    );
}

const FIELDS: [(&str, &str, &str, &str, &str); 5] = [
    (
        "Min press",
        "Shortest press the game hears (50.0 ms).",
        "3 frames",
        "Decrease min press",
        "Increase min press",
    ),
    (
        "Min gap, same button",
        "Release before pressing the same button again (83.3 ms).",
        "5 frames",
        "Decrease min gap same button",
        "Increase min gap same button",
    ),
    (
        "Modifier lead",
        "D-pad or stick set this early before the note (16.7 ms).",
        "1 frame",
        "Decrease modifier lead",
        "Increase modifier lead",
    ),
    (
        "Max sustain",
        "Longer notes are pressed again.",
        "6000 ms",
        "Decrease max sustain",
        "Increase max sustain",
    ),
    (
        "Start lead",
        "Wait before the first note after START.",
        "500 ms",
        "Decrease start lead",
        "Increase start lead",
    ),
];

/// AC 5: Advanced expanded shows the five fields (label, explanation at
/// 60 fps, value with its unit, steppers), Reset disabled on the bundled
/// default, Open enabled; the outputs; the stepper ends follow the core's
/// rules (D5).
#[test]
fn g41_advanced_fields() {
    for ppp in [1.0, 2.0] {
        let mut h = host(1440.0, 900.0, ppp, bundled_view(), true);
        click(&mut h, "Advanced");
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Advanced")
                .accesskit_node()
                .data()
                .is_expanded(),
            Some(true)
        );
        let f = frame_rect(&h);
        let mut last = 0.0;
        for (label, expl, value, down, up) in FIELDS {
            let l = label_rect(&h, label);
            assert!(f.contains_rect(l), "{label} {l:?} {f:?}");
            assert!(l.top() > last, "{label}: in order");
            last = l.top();
            let e = label_rect(&h, expl);
            assert!(e.top() >= l.bottom() && near(e.left(), l.left()), "{expl}");
            assert!(h.query_by_label(value).is_some(), "{value}");
            assert!(!disabled(&h, down), "{down}");
            assert!(!disabled(&h, up), "{up}");
        }
        assert!(disabled(&h, settings_modal::RESET));
        assert!(!disabled(&h, settings_modal::OPEN_PROFILE));
        click(&mut h, "Increase min press");
        assert_eq!(take(&mut h).timing, Some((TimingField::MinPressFrames, 4)));
        click(&mut h, "Decrease max sustain");
        assert_eq!(take(&mut h).timing, Some((TimingField::MaxSustainMs, 5900)));
        click(&mut h, "Increase start lead");
        assert_eq!(take(&mut h).timing, Some((TimingField::StartLeadMs, 550)));
        click(&mut h, settings_modal::OPEN_PROFILE);
        assert!(take(&mut h).open_profile);
    }
    // At a bound the end is disabled: min press 2 (the AD-15 floor),
    // modifier lead 0, max sustain at the room rule (184 ms with 3 + 3 + 5
    // frames at 60 fps would be 11 frames).
    let text = profile::with_timing(BUNDLED, TimingField::MinPressFrames, 2).unwrap();
    let text = profile::with_timing(&text, TimingField::ModifierLeadFrames, 0).unwrap();
    let text = profile::with_timing(&text, TimingField::MaxSustainMs, 600).unwrap();
    let mut h = host(1440.0, 900.0, 1.0, view_of(&text, true, None), true);
    click(&mut h, "Advanced");
    assert!(disabled(&h, "Decrease min press"));
    assert!(!disabled(&h, "Increase min press"));
    assert!(disabled(&h, "Decrease modifier lead"));
    // 600 ms = 36 frames ≥ 2 × 2 + 5: 500 ms = 30 frames still fits.
    assert!(!disabled(&h, "Decrease max sustain"));
    assert!(h.query_by_label("0 frames").is_some());
    assert!(
        h.query_by_label("Shortest press the game hears (33.3 ms).")
            .is_some()
    );
    // A user copy that differs from the bundled values: Reset enabled.
    assert!(!disabled(&h, settings_modal::RESET));
    click(&mut h, settings_modal::RESET);
    assert!(take(&mut h).reset);
    // The same values in a user copy: Reset disabled.
    let h = host(1440.0, 900.0, 1.0, view_of(BUNDLED, true, None), true);
    let mut h = h;
    click(&mut h, "Advanced");
    assert!(disabled(&h, settings_modal::RESET));
    // Not re-read yet (D2b): the fields, Reset and Open disabled.
    let mut v = view_of(&text, true, None);
    v.ready = false;
    let mut h = host(1440.0, 900.0, 1.0, v, true);
    click(&mut h, "Advanced");
    for (_, _, _, down, up) in FIELDS {
        assert!(disabled(&h, down) && disabled(&h, up), "{down}");
    }
    assert!(disabled(&h, settings_modal::RESET));
    assert!(disabled(&h, settings_modal::OPEN_PROFILE));
    // A write error shows inline.
    let mut v = bundled_view();
    v.error = Some(profiles::BLOCKED_MESSAGE.to_owned());
    let mut h = host(1440.0, 900.0, 1.0, v, true);
    click(&mut h, "Advanced");
    assert!(
        h.query_by_label("A profile file with this name exists but is not in use.")
            .is_some()
    );
}

/// AC 6: a refused user copy: the message in the fit-warning look, the
/// fields with the bundled values disabled, Reset disabled, Open enabled.
#[test]
fn g41_refused() {
    let r = profiles::bundled_only();
    let v = ProfileView::new(
        &r.text,
        r.profile.timing,
        r.profile.frame_rate,
        r.profile.timing,
        false,
        Some(USER_REFUSED_MESSAGE),
    );
    let mut h = host(1440.0, 900.0, 1.0, v, true);
    assert!(
        h.query_by_label(USER_REFUSED_MESSAGE).is_none(),
        "collapsed"
    );
    click(&mut h, "Advanced");
    let msg = label_rect(
        &h,
        "This mapping profile can't be read by this version. Defaults are in use.",
    );
    let flat = common::shapes_flat(&h.output().shapes);
    let wash = flat
        .iter()
        .find_map(|f| match &f.shape {
            egui::epaint::Shape::Rect(r)
                if r.fill == theme::components::fit_warning::FILL && r.rect.contains_rect(msg) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("the ember wash");
    let border = flat.iter().any(|f| match &f.shape {
        egui::epaint::Shape::Rect(r) => {
            r.fill == theme::components::fit_warning::BORDER_COLOR
                && near(r.rect.width(), 3.0)
                && near(r.rect.left(), wash.left())
        }
        _ => false,
    });
    assert!(border, "the 3 pt ember border");
    let warn_top = wash.top();
    for (label, _, value, down, up) in FIELDS {
        assert!(label_rect(&h, label).top() > warn_top);
        assert!(h.query_by_label(value).is_some(), "bundled value {value}");
        assert!(disabled(&h, down) && disabled(&h, up), "{down}");
    }
    assert!(disabled(&h, settings_modal::RESET));
    assert!(!disabled(&h, settings_modal::OPEN_PROFILE));
}

/// The bundled profile refused, with a write error too: the tallest
/// Advanced section.
fn tallest_view() -> ProfileView {
    let r = profiles::bundled_only();
    let mut v = ProfileView::new(
        &r.text,
        r.profile.timing,
        r.profile.frame_rate,
        r.profile.timing,
        false,
        Some(USER_REFUSED_MESSAGE),
    );
    v.error = Some(profiles::BLOCKED_MESSAGE.to_owned());
    v
}

/// AC 2: at 1024 × 680 (the smallest window) with Advanced open the body
/// scrolls inside the modal (window − 2 × 24 pt at most); the title and ×
/// stay put inside the frame; the last row comes into view. (With the
/// bundled profile alone Advanced fits there; the refused message and an
/// error line make it taller.)
#[test]
fn g41_scroll() {
    for ppp in [1.0, 2.0] {
        let mut h = host(1024.0, 680.0, ppp, tallest_view(), true);
        click(&mut h, "Advanced");
        h.run();
        // The window (the harness's 8 pt margin is not the app's): the
        // modal keeps 24 pt from its top and bottom.
        let c = h.ctx.content_rect();
        let f = frame_rect(&h);
        assert!(f.height() <= c.height() - 48.0 + 0.6, "{f:?} {c:?}");
        assert!(
            f.top() >= c.top() + 23.4 && f.bottom() <= c.bottom() - 23.4,
            "{f:?}"
        );
        let title = label_rect(&h, "Settings");
        let close = button(&h, "Close");
        let open = button(&h, settings_modal::OPEN_PROFILE);
        assert!(
            open.bottom() > f.bottom(),
            "the last row is below: {open:?} {f:?}"
        );
        // Scroll down over the body.
        let at = pos2(f.center().x, f.center().y + 40.0);
        for _ in 0..20 {
            h.input_mut().events.push(Event::PointerMoved(at));
            h.input_mut().events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -200.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
            h.run();
        }
        let f2 = frame_rect(&h);
        let open2 = button(&h, settings_modal::OPEN_PROFILE);
        assert!(f2.contains_rect(open2), "{open2:?} in {f2:?}");
        assert_eq!(label_rect(&h, "Settings"), title, "the title stays");
        assert_eq!(button(&h, "Close"), close, "× stays");
        assert!(f2.contains_rect(title) && f2.contains_rect(close));
    }
    // At 1440 × 900 everything fits: nothing below the frame.
    let mut h = host(1440.0, 900.0, 1.0, tallest_view(), true);
    click(&mut h, "Advanced");
    let f = frame_rect(&h);
    assert!(f.contains_rect(button(&h, settings_modal::OPEN_PROFILE)));
}

/// AccessKit: every node of the open modal is named in words (no symbol
/// glyph); the new symbols' names; the whole-point text heights (G.1).
#[test]
fn g41_names_and_heights() {
    let mut h = host(1440.0, 900.0, 1.0, bundled_view(), true);
    click(&mut h, "Advanced");
    let mut n = 0;
    for node in h.root().query_all(egui_kittest::kittest::by()) {
        if let Some(label) = node.accesskit_node().label() {
            assert!(!symbols::has_glyph(&label), "{label}");
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
    assert_eq!(symbols::Symbol::Gear.name(), "Settings");
    assert_eq!(symbols::Symbol::Close.name(), "Close");
    use theme::components::settings_modal as sm;
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        let ctx = egui::Context::default();
        ocb_app::setup(&ctx);
        ctx.set_pixels_per_point(ppp);
        let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (style, want, text) in [
                (theme::BODY, 20.0, "Countdown"),
                (theme::BODY_STRONG, 19.0, "Min gap, same button"),
                (theme::SMALL, 18.0, "Release before pressing (83.3 ms)."),
            ] {
                let g = paint::layout_line(ui.ctx(), &style, text, theme::TEXT);
                assert!(
                    g.rect.height() <= want,
                    "{text} at {ppp}: {}",
                    g.rect.height()
                );
            }
        });
        full.textures_delta.clear();
        assert_eq!(
            (sm::BODY_HEIGHT, sm::LABEL_HEIGHT, sm::SMALL_HEIGHT),
            (20.0, 19.0, 18.0)
        );
    }
}

/// D5: `ProfileView`'s stepper ends, written as literals for hand-chosen
/// profiles (review 2026-11-30: not recomputed with the expression under
/// test): the bundled values, each end valid; min press 2 and modifier lead
/// 0 (down refused); min press 177 (up refused, and max sustain down by the
/// cross-check); max sustain 200 (down refused, and min press up by the
/// cross-check); start lead 0 and min gap 2 (down refused).
#[test]
fn g41_profile_view_ends() {
    use TimingField::{
        MaxSustainMs, MinGapSameButtonFrames, MinPressFrames, ModifierLeadFrames, StartLeadMs,
    };
    let ends = |v: &ProfileView| -> Vec<(bool, bool)> {
        TimingField::ALL
            .iter()
            .map(|f| (v.allowed(*f, false), v.allowed(*f, true)))
            .collect()
    };
    let all = (true, true);
    assert_eq!(ends(&bundled_view()), [all; 5]);
    let edit = |edits: &[(TimingField, u32)]| {
        let mut t = BUNDLED.to_owned();
        for (f, v) in edits {
            t = profile::with_timing(&t, *f, *v).unwrap();
        }
        view_of(&t, true, None)
    };
    let v = edit(&[(MinPressFrames, 2), (ModifierLeadFrames, 0)]);
    assert_eq!(
        ends(&v),
        [(false, true), all, (false, true), all, all],
        "min press 2, lead 0"
    );
    let v = edit(&[(MinPressFrames, 177)]);
    assert_eq!(
        ends(&v),
        [(true, false), all, all, (false, true), all],
        "min press 177"
    );
    let v = edit(&[(MaxSustainMs, 200)]);
    // Min press 4 would need 2 x 4 + 5 = 13 frames (216.7 ms) > 200 ms.
    assert_eq!(
        ends(&v),
        [(true, false), all, all, (false, true), all],
        "sustain 200"
    );
    let v = edit(&[(StartLeadMs, 0), (MinGapSameButtonFrames, 2)]);
    assert_eq!(
        ends(&v),
        [all, (false, true), all, all, (false, true)],
        "start lead 0, gap 2"
    );
    assert!(v.reset_enabled());
    let _ = Pos2::ZERO;
}

/// Story 6.7 review 1 M2: Reset to defaults counts only the five Settings
/// values: a user copy that differs from the bundled one only in
/// `min_gap_other_button_frames` (Reset does not write it) has nothing to
/// reset; one that also differs in a Settings value does.
#[test]
fn c53_reset_ignores_go() {
    let go_only = BUNDLED.replace("\r\n", "\n").replacen(
        "min_gap_other_button_frames = 1\n",
        "min_gap_other_button_frames = 0\n",
        1,
    );
    assert_ne!(go_only, BUNDLED.replace("\r\n", "\n"));
    let v = view_of(&go_only, true, None);
    assert!(v.editable());
    assert!(!v.reset_enabled(), "only Go differs");
    let both = profile::with_timing(&go_only, TimingField::MinPressFrames, 4).unwrap();
    let w = view_of(&both, true, None);
    assert!(w.reset_enabled(), "a Settings value differs too");
    // Reset leaves Go as it is: after it, nothing is left to reset.
    let bundled = profiles::bundled_only().profile.timing;
    let reset = profile::reset_timing(&both, &bundled).unwrap();
    assert!(!view_of(&reset, true, None).reset_enabled());
    assert_eq!(
        profile::parse(&reset)
            .map(|p| p.timing.min_gap_other_button_frames)
            .ok(),
        Some(0)
    );
}

/// Review 2026-11-30 (R7): a valid user copy whose `[timing]` keys are
/// quoted (the line editor does not change those lines): the inline
/// message, every stepper end disabled (the other fields too: the copy is
/// not edited here at all), Reset disabled although the values differ from
/// the bundled ones; Open profile file stays enabled. An editable copy
/// whose reset the core refuses has Reset disabled too.
#[test]
fn g41_copy_not_editable_here() {
    let text = profile::with_timing(BUNDLED, TimingField::MinPressFrames, 4)
        .unwrap()
        .replace("\nmin_press_frames = 4", "\n\"min_press_frames\" = 4");
    assert!(text.contains("\"min_press_frames\" = 4"));
    let v = view_of(&text, true, None);
    assert_eq!(v.timing.min_press_frames, 4);
    assert_eq!(v.not_editable(), Some(settings_modal::NOT_EDITABLE));
    assert_eq!(
        settings_modal::NOT_EDITABLE,
        "This profile's timing can't be edited here. Use Open profile file."
    );
    assert!(!v.reset_enabled());
    // The bundled text and an editable copy show no message.
    assert_eq!(bundled_view().not_editable(), None);
    let ok = profile::with_timing(BUNDLED, TimingField::MinPressFrames, 4).unwrap();
    assert_eq!(view_of(&ok, true, None).not_editable(), None);
    assert!(view_of(&ok, true, None).reset_enabled());
    // Story 6.7 (D8): a schema-2 user copy (no `min_gap_other_button_frames`
    // line, migrated at load) is still editable and resettable here.
    let schema_2 = ok
        .replace("\r\n", "\n")
        .replacen("min_gap_other_button_frames = 1\n", "", 1)
        .replacen("schema = 3", "schema = 2", 1);
    assert!(!schema_2.contains("min_gap_other_button_frames ="));
    let v2 = view_of(&schema_2, true, None);
    assert_eq!(v2.not_editable(), None);
    assert!(v2.editable());
    assert!(v2.reset_enabled());
    // An editable copy where the bundled values are refused (1 fps, min
    // press 2, min gap 2: max sustain 6000 ms holds 2 x 2 + 2 frames, but
    // not the bundled 2 x 3 + 5 = 11 s): Reset disabled, no message, the
    // fields editable.
    let slow = BUNDLED
        .replace("frame_rate = 60", "frame_rate = 1")
        .replace("min_press_frames = 3", "min_press_frames = 2")
        .replace(
            "min_gap_same_button_frames = 5",
            "min_gap_same_button_frames = 2",
        );
    let w = view_of(&slow, true, None);
    assert_eq!(w.not_editable(), None);
    assert!(w.editable());
    assert!(
        !w.reset_enabled(),
        "the bundled values are refused at 1 fps"
    );
    let mut h = host(1440.0, 900.0, 1.0, v, true);
    assert!(
        h.query_by_label(settings_modal::NOT_EDITABLE).is_none(),
        "collapsed"
    );
    click(&mut h, "Advanced");
    let msg = label_rect(&h, settings_modal::NOT_EDITABLE);
    assert!(label_rect(&h, "Min press").top() > msg.top());
    assert!(h.query_by_label("4 frames").is_some());
    for (_, _, _, down, up) in FIELDS {
        assert!(disabled(&h, down) && disabled(&h, up), "{down}");
    }
    assert!(disabled(&h, settings_modal::RESET));
    assert!(!disabled(&h, settings_modal::OPEN_PROFILE));
}

/// G.41, Story 6.3 AC 4 (D7): the "Ready to play?" row after Preview
/// volume: the label and its explanation left, the `button-small` reset
/// right (content edge), vertically centred on the row, enabled only while
/// "Don't ask again" is set; a click reports `reset_confirm`; while asked
/// the explanation says so and the button does nothing.
#[test]
fn g41_ready_row() {
    for (w, hgt) in SIZES {
        for ppp in [1.0, 2.0] {
            let mut h = host(w, hgt, ppp, bundled_view(), true);
            let f = frame_rect(&h);
            let label = label_rect(&h, settings_modal::READY_ROW);
            let expl = label_rect(&h, settings_modal::READY_ASKED);
            assert!(h.query_by_label(settings_modal::READY_SKIPPED).is_none());
            assert!(f.contains_rect(label) && f.contains_rect(expl));
            assert!(near(label.left(), f.left() + 27.0), "{label:?}");
            assert!(expl.top() >= label.bottom(), "{expl:?} {label:?}");
            let volume = label_rect(&h, settings_modal::VOLUME_EXPLANATION);
            assert!(label.top() > volume.bottom(), "after Preview volume");
            let adv = h.get_by_role_and_label(Role::Button, "Advanced").rect();
            assert!(adv.top() > expl.bottom(), "before Advanced");
            let reset = button(&h, settings_modal::RESET_CONFIRM);
            assert!(near(reset.right(), f.right() - 27.0), "{reset:?} {f:?}");
            let row_mid = (label.top() + expl.bottom()) / 2.0;
            assert!(
                (reset.center().y - row_mid).abs() <= 2.0,
                "{reset:?} {row_mid}"
            );
            assert!(reset.left() > expl.right().max(label.right()), "no overlap");
            assert!(
                disabled(&h, settings_modal::RESET_CONFIRM),
                "off while asked"
            );
            click(&mut h, settings_modal::RESET_CONFIRM);
            assert!(!take(&mut h).reset_confirm, "a disabled reset does nothing");
            h.state_mut().skip = true;
            h.run();
            assert!(h.query_by_label(settings_modal::READY_ASKED).is_none());
            assert!(f.contains_rect(label_rect(&h, settings_modal::READY_SKIPPED)));
            assert!(!disabled(&h, settings_modal::RESET_CONFIRM));
            click(&mut h, settings_modal::RESET_CONFIRM);
            assert!(take(&mut h).reset_confirm);
            assert!(h.state().modal.is_open(), "the reset keeps the modal open");
        }
    }
    assert_eq!(settings_modal::READY_ROW, "Ready to play?");
    assert_eq!(settings_modal::READY_ASKED, "Asked before every Play.");
    assert_eq!(
        settings_modal::READY_SKIPPED,
        "Skipped: \u{201c}Don\u{2019}t ask again\u{201d} is ticked."
    );
    assert_eq!(
        settings_modal::RESET_CONFIRM,
        "Reset \u{201c}Don\u{2019}t ask again\u{201d}"
    );
    for s in [
        settings_modal::READY_ROW,
        settings_modal::READY_ASKED,
        settings_modal::READY_SKIPPED,
        settings_modal::RESET_CONFIRM,
    ] {
        assert_eq!(leds::banned_word(s), None, "{s}");
    }
}
