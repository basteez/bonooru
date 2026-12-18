//! G.56 (Story 6.6 AC 8, 9): the interruption banner drawn by
//! `ui::note_view::show`: the name tab and the text, the action row (Resume
//! in the primary `.bb.p` look, Dismiss in the ghost look, centred as a
//! group with a 10 pt gap), the "Details" link at the row's right end,
//! Resume disabled (45 %, no click, not focusable, its tooltip on hover) and
//! enabled (one click reported with the banner's seq), Dismiss and Details
//! reported with the seq, the AccessKit nodes, and the import banner still
//! Dismiss-only (G.28). The tokens against `DESIGN.md` are G.3's.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Event, Key, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::interruption::{self, Cause, DETAILS, TAB_STOPPED, Tab};
use ocb_app::ui::layout::regions;
use ocb_app::ui::note_view::{
    self, BANNER_TAB, BannerView, DISMISS, NoteViewOutput, NoteViewView, ResumeView,
};
use ocb_app::ui::theme::{self, components::banner_dialogue as bd};

const RESUME: &str = "Resume from 1:12";
const TIP_ON: &str = "Play the song on the Switch from 1:12.";
const TIP_OFF: &str = "Play needs all three lights on.\nSwitch: turn on Pro Controller Wired Communication, wake the Switch, check the cable.";

#[derive(Clone, Debug)]
struct Drawn {
    card: Rect,
    /// Every action reported, in frame order.
    resume: Vec<u64>,
    dismiss: Vec<u64>,
    details: Vec<u64>,
}

#[derive(Clone, Copy)]
enum Kind {
    Play { enabled: bool },
    Import,
}

fn text() -> String {
    interruption::text(Cause::UsbSuspended, Tab::Stopped, 72_000_000)
}

fn screen(w: f32, h: f32, kind: Kind) -> Harness<'static, Drawn> {
    let text = text();
    let mut hn = Harness::builder()
        .with_size(vec2(w, h))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, d: &mut Drawn| {
                let card = regions(ui.max_rect()).note_card;
                d.card = card;
                let banner = match kind {
                    Kind::Play { enabled } => BannerView {
                        seq: 7,
                        tab: TAB_STOPPED,
                        text: &text,
                        resume: Some(ResumeView {
                            label: RESUME,
                            enabled,
                            tooltip: if enabled { TIP_ON } else { TIP_OFF },
                        }),
                        details: true,
                    },
                    Kind::Import => BannerView::import(3, "Couldn\u{2019}t open x.mid."),
                };
                let out: NoteViewOutput = note_view::show(
                    ui,
                    card,
                    &NoteViewView {
                        song: None,
                        hovering: false,
                        banner: Some(banner),
                        roll: None,
                        view: ocb_app::ui::roll::RollView::default(),
                        cursor_us: 0,
                        preview: ocb_app::ui::main_screen::PreviewView::default(),
                        end_card: None,
                    },
                );
                d.resume.extend(out.resume);
                d.dismiss.extend(out.dismiss);
                d.details.extend(out.details);
            },
            Drawn {
                card: Rect::NOTHING,
                resume: Vec::new(),
                dismiss: Vec::new(),
                details: Vec::new(),
            },
        );
    hn.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    hn.run();
    hn
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

/// The banner's rect, from its fill.
fn banner_rect(h: &Harness<'static, Drawn>) -> Rect {
    let flat = common::shapes_flat(&h.output().shapes);
    flat.iter()
        .find_map(|f| match &f.shape {
            Shape::Rect(r) if r.fill == bd::FILL => Some(r.rect),
            _ => None,
        })
        .expect("the banner's fill")
}

/// AC 8: tab, text, Resume (primary look), Dismiss (ghost), the group
/// centred with a 10 pt gap, Details at the row's right end (13 pt,
/// `text-muted`, an underline under it, a Link node).
#[test]
fn g56_layout_and_looks() {
    for (w, hgt) in [(1024.0, 680.0), (1280.0, 800.0)] {
        let h = screen(w, hgt, Kind::Play { enabled: true });
        let ctx = format!("{w}x{hgt}");
        let b = banner_rect(&h);
        let card = h.state().card;
        assert!(near(b.left(), card.left() + bd::INSET_X), "{ctx}");
        assert!(near(b.bottom(), card.bottom() - bd::INSET_BOTTOM), "{ctx}");
        // The tab and the text.
        let tab = h.get_by_role_and_label(Role::Label, TAB_STOPPED).rect();
        assert!(tab.top() < b.top() && tab.bottom() > b.top(), "{ctx}: tab");
        let t = h.get_by_role_and_label(Role::Label, &text()).rect();
        assert!(near(t.center().x, b.center().x), "{ctx}: text centred");
        assert!(
            t.width() <= b.width() - 2.0 * bd::PADDING_X + 0.5,
            "{ctx}: text wrapped to the padding"
        );
        // Resume and Dismiss.
        let resume = h.get_by_role_and_label(Role::Button, RESUME).rect();
        let dismiss = h.get_by_role_and_label(Role::Button, DISMISS).rect();
        assert_eq!(resume.height(), 32.0, "{ctx}");
        assert_eq!(dismiss.height(), 32.0, "{ctx}");
        assert!(
            near(dismiss.left() - resume.right(), bd::ACTION_GAP),
            "{ctx}"
        );
        assert!(near(resume.top(), dismiss.top()), "{ctx}");
        let group = resume.union(dismiss);
        assert!(near(group.center().x, b.center().x), "{ctx}: centred");
        let flat = common::shapes_flat(&h.output().shapes);
        assert!(
            flat.iter().any(|f| matches!(&f.shape,
                Shape::Rect(r) if common::rect_eq(r.rect, resume, 0.5)
                    && r.fill == bd::PRIMARY_FILL)),
            "{ctx}: Resume's parchment fill"
        );
        assert!(
            flat.iter().any(|f| matches!(&f.shape,
                Shape::Text(t) if t.galley.text() == RESUME && t.fallback_color == bd::PRIMARY_FOREGROUND)),
            "{ctx}: Resume's ink text"
        );
        assert!(
            flat.iter().any(|f| matches!(&f.shape,
                Shape::Rect(r) if common::rect_eq(r.rect, dismiss, 0.5)
                    && r.stroke.color == bd::GHOST_BORDER && r.stroke.width == 1.0)),
            "{ctx}: Dismiss's ghost border"
        );
        // Details: a Link node at the row's right end inside the padding,
        // 13 pt `text-muted`, underlined.
        assert!(
            h.query_by_role_and_label(Role::Link, DETAILS).is_some(),
            "{ctx}: a Link node"
        );
        let link = h.get_by_role_and_label(Role::Link, DETAILS).rect();
        assert!(near(link.right(), b.right() - bd::PADDING_X), "{ctx}");
        assert!(near(link.center().y, resume.center().y), "{ctx}");
        let (_, ink, _) = common::texts(&flat)
            .into_iter()
            .find(|(s, _, _)| s == DETAILS)
            .expect("Details painted");
        assert!(
            flat.iter().any(|f| matches!(&f.shape,
                Shape::Text(t) if t.galley.text() == DETAILS
                    && t.fallback_color == bd::DETAILS_COLOR
                    && t.galley.rows[0].row.glyphs[0].font_height > 12.0)),
            "{ctx}: Details in text-muted"
        );
        assert!(
            flat.iter().any(|f| matches!(&f.shape,
                Shape::LineSegment { points, stroke }
                    if stroke.color == bd::DETAILS_COLOR
                        && near(points[0].x, ink.left()) && near(points[1].x, ink.right())
                        && points[0].y > ink.bottom() - 4.0 && points[0].y < link.bottom() + 1.0)),
            "{ctx}: the underline"
        );
        // The ▾ and the click-eating area still there; no import tab.
        assert!(h.query_by_label(BANNER_TAB).is_none());
    }
}

/// AC 8: Details is 13 pt body text (`DETAILS_SIZE`), its line height
/// fits its fixed height at pixel densities 1–2 (G.1).
#[test]
fn g56_details_size() {
    assert_eq!(theme::BANNER_LINK.size, bd::DETAILS_SIZE);
    assert_eq!(theme::BANNER_LINK.family, theme::Family::Body);
    assert_eq!(theme::BANNER_LINK.weight, 400.0);
    let h = screen(1280.0, 800.0, Kind::Play { enabled: true });
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        h.ctx.set_pixels_per_point(ppp);
        let g = ocb_app::ui::paint::layout_line(
            &h.ctx,
            &theme::BANNER_LINK,
            DETAILS,
            egui::Color32::BLACK,
        );
        assert!(g.rect.height() <= bd::DETAILS_HEIGHT, "{ppp}");
    }
}

/// AC 8, 9: enabled, Resume is reported once with the banner's seq, has
/// its tooltip as description, and is in the Tab ring; Dismiss and Details
/// are reported with the seq.
#[test]
fn g56_enabled_actions() {
    let mut h = screen(1280.0, 800.0, Kind::Play { enabled: true });
    let node = h.get_by_role_and_label(Role::Button, RESUME);
    assert!(!node.accesskit_node().is_disabled());
    assert_eq!(node.accesskit_node().description().as_deref(), Some(TIP_ON));
    node.click();
    h.run();
    assert_eq!(h.state().resume, vec![7], "one click, the seq");
    h.get_by_role_and_label(Role::Button, DISMISS).click();
    h.run();
    assert_eq!(h.state().dismiss, vec![7]);
    h.get_by_role_and_label(Role::Link, DETAILS).click();
    h.run();
    assert_eq!(h.state().details, vec![7]);
    assert_eq!(h.state().resume, vec![7], "still one");
    // The Tab ring: Resume, Dismiss and Details are focusable.
    let mut seen = Vec::new();
    for _ in 0..12 {
        h.key_press(Key::Tab);
        h.run();
        seen.push(h.ctx.memory(|m| m.focused()));
    }
    assert!(seen.contains(&Some(note_view::resume_id())), "{seen:?}");
    assert!(seen.contains(&Some(note_view::details_id())), "{seen:?}");
}

/// AC 8, 9 (review 1 L12): Details turns amber while hovered and while
/// focused, with the focus ring around it when focused; Resume with the
/// focus takes Enter (one click with the seq).
#[test]
fn g56_details_hot_and_resume_enter() {
    let mut h = screen(1280.0, 800.0, Kind::Play { enabled: true });
    let details_in = |h: &Harness<'static, Drawn>, c: egui::Color32| {
        let flat = common::shapes_flat(&h.output().shapes);
        flat.iter().any(|f| {
            matches!(&f.shape,
            Shape::Text(t) if t.galley.text() == DETAILS && t.fallback_color == c)
        })
    };
    assert!(details_in(&h, bd::DETAILS_COLOR), "muted at rest");
    let link = h.get_by_role_and_label(Role::Link, DETAILS).rect();
    h.event(Event::PointerMoved(link.center()));
    h.run();
    assert!(details_in(&h, bd::DETAILS_HOT_COLOR), "amber while hovered");
    h.event(Event::PointerMoved(Pos2::new(2.0, 2.0)));
    h.run();
    assert!(details_in(&h, bd::DETAILS_COLOR), "muted again");
    h.ctx
        .memory_mut(|m| m.request_focus(note_view::details_id()));
    h.run();
    assert!(details_in(&h, bd::DETAILS_HOT_COLOR), "amber while focused");
    let flat = common::shapes_flat(&h.output().shapes);
    assert!(
        flat.iter().any(|f| matches!(&f.shape,
            Shape::Rect(r) if r.stroke.color == theme::AMBER
                && r.rect.contains_rect(link)
                && r.rect.width() < link.width() + 12.0)),
        "the focus ring around Details"
    );
    assert!(h.state().resume.is_empty());
    h.ctx
        .memory_mut(|m| m.request_focus(note_view::resume_id()));
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().resume, vec![7], "Enter on the focused Resume");
}

/// AC 8: disabled, Resume is drawn at 45 %, takes no click, is not in the
/// Tab ring, and shows Play from cursor's disabled tooltip on hover (and as
/// its description).
#[test]
fn g56_disabled_resume() {
    let mut h = screen(1280.0, 800.0, Kind::Play { enabled: false });
    let node = h.get_by_role_and_label(Role::Button, RESUME);
    assert!(node.accesskit_node().is_disabled());
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some(TIP_OFF)
    );
    assert!(
        !node
            .accesskit_node()
            .data()
            .supports_action(egui::accesskit::Action::Focus)
    );
    let r = node.rect();
    let flat = common::shapes_flat(&h.output().shapes);
    let dim = theme::components::stepper_button::DISABLED_OPACITY;
    assert_eq!(dim, 0.45);
    assert!(
        flat.iter().any(|f| matches!(&f.shape,
            Shape::Rect(x) if common::rect_eq(x.rect, r, 0.5)
                && x.fill == bd::PRIMARY_FILL.gamma_multiply(dim))),
        "45 %"
    );
    h.get_by_role_and_label(Role::Button, RESUME).click();
    h.run();
    assert!(h.state().resume.is_empty(), "no click");
    let mut seen = Vec::new();
    for _ in 0..12 {
        h.key_press(Key::Tab);
        h.run();
        seen.push(h.ctx.memory(|m| m.focused()));
    }
    assert!(!seen.contains(&Some(note_view::resume_id())), "{seen:?}");
    // The tooltip on hover.
    h.event(Event::PointerMoved(r.center()));
    let mut shown = false;
    for _ in 0..12 {
        h.step();
        let flat = common::shapes_flat(&h.output().shapes);
        if common::texts(&flat).iter().any(|(t, _, _)| t == TIP_OFF) {
            shown = true;
            break;
        }
    }
    assert!(shown, "the disabled tooltip on hover");
    h.event(Event::PointerMoved(Pos2::new(2.0, 2.0)));
    h.run();
}

/// G.28 unchanged: the import banner keeps "Couldn’t open" and Dismiss
/// alone (no Resume, no Details); Dismiss reports its seq.
#[test]
fn g56_import_banner_dismiss_only() {
    let mut h = screen(1280.0, 800.0, Kind::Import);
    assert!(h.query_by_role_and_label(Role::Label, BANNER_TAB).is_some());
    assert!(h.query_by_label(RESUME).is_none());
    assert!(h.query_by_label(DETAILS).is_none());
    assert_eq!(h.query_all_by_role(Role::Link).count(), 0);
    let d = h.get_by_role_and_label(Role::Button, DISMISS).rect();
    let b = banner_rect(&h);
    assert!(near(d.center().x, b.center().x), "Dismiss centred alone");
    h.get_by_role_and_label(Role::Button, DISMISS).click();
    h.run();
    assert_eq!(h.state().dismiss, vec![3]);
}
