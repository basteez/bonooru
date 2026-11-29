//! G.35 (Story 5.11 AC 2, 3, 5): the preview's controls drawn by the main
//! screen. Listen in its bottom-bar slot (look, the Listen icon's shapes,
//! enabled / disabled, tooltip as description, toggled while playing), the
//! header ▶ / ■ as named Buttons with their enabled states, the audio
//! failure line with Retry, and the fixed line heights at ppp 1–2.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::{Role, Toggled};
use egui::epaint::Shape;
use egui::{Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::preview::{
    AUDIO_ERROR, LISTEN_LABEL, LISTEN_SUB, LISTEN_TOOLTIP, LISTEN_TOOLTIP_OFF, PLAY_PREVIEW, RETRY,
    STOP_PREVIEW,
};
use ocb_app::song::{self, EXAMPLES, Song};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, PreviewView, SongView};
use ocb_app::ui::roll::RollSong;
use ocb_app::ui::{bottom_bar, note_view, paint, theme};
use ocb_services::profiles;

struct Loaded {
    song: Song,
    roll: RollSong,
}

fn example(i: usize) -> &'static Loaded {
    let p = profiles::bundled_only().profile;
    let song = song::example(&EXAMPLES[i], &p);
    let roll = RollSong::new(&song, &p);
    Box::leak(Box::new(Loaded { song, roll }))
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

fn screen(
    l: Option<&'static Loaded>,
    preview: PreviewView<'static>,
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
                    song: l.map(|l| &l.song),
                    roll: l.map(|l| &l.roll),
                    preview,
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

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

fn idle() -> PreviewView<'static> {
    PreviewView {
        allowed: true,
        idle: true,
        ..PreviewView::default()
    }
}

fn playing(at: u64) -> PreviewView<'static> {
    PreviewView {
        allowed: true,
        idle: false,
        playing: true,
        playhead_us: Some(at),
        error: None,
    }
}

/// The Listen slot of the drawn screen.
fn slot(h: &Harness<'_, Drawn>) -> Rect {
    let bar = regions(h.state().content).bottom;
    bottom_bar::layout(bar, bottom_bar::stop_width(&h.ctx)).listen
}

/// AC 3: Listen in its slot with its look, label, sub-line and icon.
#[test]
fn g35_listen_look() {
    use theme::components::listen_icon as li;
    let h = screen(Some(example(1)), idle(), 1.0);
    let s = slot(&h);
    let node = h.get_by_role_and_label(Role::Button, LISTEN_LABEL);
    assert!(near(node.rect().left(), s.left()) && near(node.rect().right(), s.right()));
    assert!(near(node.rect().top(), s.top()) && near(node.rect().height(), 60.0));
    assert!(!node.accesskit_node().is_disabled());
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some(LISTEN_TOOLTIP)
    );
    assert_eq!(node.accesskit_node().data().toggled(), None);
    let flat = common::shapes_flat(&h.output().shapes);
    // The frame: well fill, rim border, rounded.xl (two shapes).
    let frame = |f: &&common::Flat| {
        matches!(&f.shape,
        Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
            && near(f32::from(r.corner_radius.nw), theme::rounded::XL))
    };
    assert!(flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.fill == theme::WELL)));
    assert!(flat.iter().filter(frame).any(|f| matches!(&f.shape,
        Shape::Rect(r) if r.stroke.color == theme::RIM)));
    // The label and the sub-line, right of the icon.
    let texts = common::texts(&flat);
    let label = texts.iter().find(|(t, _, _)| t == LISTEN_LABEL).unwrap().1;
    let sub = texts.iter().find(|(t, _, _)| t == LISTEN_SUB).unwrap().1;
    assert!(s.contains_rect(label) && s.contains_rect(sub));
    assert!(sub.top() >= label.top());
    let icon = Rect::from_min_size(
        egui::pos2(s.left() + 22.0, s.center().y - 11.0),
        vec2(22.0, 22.0),
    );
    assert!(label.left() >= icon.right() + 12.0 - 1.0, "{label:?}");
    // The icon: exactly one pair of wings (two filled convex polygons in
    // the faint cream), the cream core, two amber sparkles, a glow.
    let in_icon = |r: Rect| icon.expand(2.0).contains_rect(r);
    let wing_fill = li::WING_COLOR.gamma_multiply(li::WING_FILL_OPACITY);
    let wings = flat
        .iter()
        .filter(|f| {
            matches!(&f.shape,
            Shape::Path(p) if p.closed && p.fill == wing_fill
                && in_icon(f.shape.visual_bounding_rect()))
        })
        .count();
    assert_eq!(wings, 2, "one pair of wings");
    let circles: Vec<_> = flat
        .iter()
        .filter_map(|f| match &f.shape {
            Shape::Circle(c) if in_icon(f.shape.visual_bounding_rect()) => Some(*c),
            _ => None,
        })
        .collect();
    assert!(
        circles
            .iter()
            .any(|c| c.fill == theme::ON_EMBER && near(c.radius, 3.4))
    );
    assert_eq!(
        circles
            .iter()
            .filter(|c| c.radius <= 1.0 && c.fill.r() > c.fill.b())
            .count(),
        2,
        "two sparkles"
    );
    let glow = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if r.blur_width > 0.0 && icon.expand(8.0).contains(r.rect.center()))
    });
    assert!(glow, "the glow");
    // No node for the icon.
    assert_eq!(
        h.query_all_by_role(Role::Image)
            .filter(|n| s.intersects(n.rect()))
            .count(),
        0
    );
}

/// AC 3: with no song Listen is disabled (45 %, no glow, its own tooltip)
/// and not focusable; while playing it is toggled on.
#[test]
fn g35_listen_states() {
    let h = screen(None, PreviewView::default(), 1.0);
    let s = slot(&h);
    let node = h.get_by_role_and_label(Role::Button, LISTEN_LABEL);
    assert!(node.accesskit_node().is_disabled());
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some(LISTEN_TOOLTIP_OFF)
    );
    assert!(
        !node
            .accesskit_node()
            .data()
            .supports_action(egui::accesskit::Action::Focus)
    );
    let flat = common::shapes_flat(&h.output().shapes);
    let glow = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if r.blur_width > 0.0 && s.contains(r.rect.center()))
    });
    assert!(!glow, "no glow when disabled");
    assert!(flat.iter().any(|f| matches!(&f.shape,
        Shape::Rect(r) if common::rect_eq(r.rect, s, 0.5)
            && r.fill.a() < 255 && r.fill.r() < 60)));
    let h = screen(Some(example(1)), playing(1_000_000), 1.0);
    let node = h.get_by_role_and_label(Role::Button, LISTEN_LABEL);
    assert_eq!(node.accesskit_node().data().toggled(), Some(Toggled::True));
    // The header time shows the playhead while it plays.
    let d = example(1).roll.duration_us;
    let _ = h.get_by_role_and_label(Role::Label, &note_view::time_text(Some(d), 1_000_000));
}

/// AC 2: the header ▶ / ■ are Buttons: ▶ on when a preview can start, ■
/// on while it plays; 26 pt circles after the toggle.
#[test]
fn g35_header_transport() {
    let enabled = |h: &Harness<'_, Drawn>, n: &str| {
        !h.get_by_role_and_label(Role::Button, n)
            .accesskit_node()
            .is_disabled()
    };
    let h = screen(None, PreviewView::default(), 1.0);
    assert!(!enabled(&h, PLAY_PREVIEW) && !enabled(&h, STOP_PREVIEW));
    let h = screen(Some(example(1)), idle(), 1.0);
    assert!(enabled(&h, PLAY_PREVIEW) && !enabled(&h, STOP_PREVIEW));
    let play = h.get_by_role_and_label(Role::Button, PLAY_PREVIEW).rect();
    let stop = h.get_by_role_and_label(Role::Button, STOP_PREVIEW).rect();
    assert!(near(play.width(), 26.0) && near(play.height(), 26.0));
    assert!(near(stop.left(), play.right() + 6.0));
    let header = note_view::header_rect(regions(h.state().content).note_card);
    assert!(near(play.center().y, header.center().y));
    let h = screen(Some(example(1)), playing(0), 1.0);
    assert!(!enabled(&h, PLAY_PREVIEW) && enabled(&h, STOP_PREVIEW));
    // Starting (asked, not started yet; review 2026-11-29): nothing shows
    // as playing: ▶ and ■ off, Listen not toggled.
    let h = screen(
        Some(example(1)),
        PreviewView {
            allowed: true,
            ..PreviewView::default()
        },
        1.0,
    );
    assert!(!enabled(&h, PLAY_PREVIEW) && !enabled(&h, STOP_PREVIEW));
    let listen = h.get_by_role_and_label(Role::Button, LISTEN_LABEL);
    assert_eq!(listen.accesskit_node().data().toggled(), None);
    assert!(!listen.accesskit_node().is_disabled());
}

/// AC 5: the failure line in the header: the ember bar, the message and
/// Retry after the time, inside the header; "Preview · PC only" never
/// overlaps it.
#[test]
fn g35_error_line() {
    use theme::components::header_error as he;
    let h = screen(
        Some(example(1)),
        PreviewView {
            error: Some("busy"),
            ..idle()
        },
        1.0,
    );
    let header = note_view::header_rect(regions(h.state().content).note_card);
    let msg = h.get_by_role_and_label(Role::Label, AUDIO_ERROR).rect();
    let retry = h.get_by_role_and_label(Role::Button, RETRY);
    assert!(!retry.accesskit_node().is_disabled());
    let retry = retry.rect();
    assert!(header.contains_rect(msg) && header.contains_rect(retry));
    assert!(near(retry.left(), msg.right() + he::RETRY_GAP));
    let flat = common::shapes_flat(&h.output().shapes);
    let bar = flat.iter().any(|f| {
        matches!(&f.shape,
        Shape::Rect(r) if r.fill == he::BAR_COLOR
            && near(r.rect.width(), he::BAR_WIDTH)
            && near(r.rect.right() + he::BAR_GAP, msg.left()))
    });
    assert!(bar, "the ember bar");
    if let Some(pv) = h.query_by_label(note_view::PREVIEW) {
        assert!(pv.rect().left() > retry.right(), "Preview over Retry");
    }
    // No line, no Retry without a failure.
    let h = screen(Some(example(1)), idle(), 1.0);
    assert!(h.query_by_label(AUDIO_ERROR).is_none());
    assert!(h.query_by_label(RETRY).is_none());
}

/// G.1: the new texts fit their fixed line heights at ppp 1–2.
#[test]
fn g35_fixed_heights_fit() {
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen(Some(example(0)), idle(), ppp);
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&h.ctx, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        assert!(
            m(&theme::SMALL_STRONG, AUDIO_ERROR) <= note_view::heights::ERROR,
            "{ppp}"
        );
        assert!(m(&theme::SMALL_STRONG, RETRY) <= 18.0, "{ppp}");
        let both = m(&theme::BUTTON_LG, LISTEN_LABEL) + m(&theme::BUTTON_LG_SUB, LISTEN_SUB);
        assert!(both <= 60.0, "{ppp}");
    }
}

/// AC 3 (UX-DR64): no copy refers to the icon's figure.
#[test]
fn g35_no_figure_wording() {
    for s in [
        LISTEN_LABEL,
        LISTEN_SUB,
        LISTEN_TOOLTIP,
        LISTEN_TOOLTIP_OFF,
        PLAY_PREVIEW,
        STOP_PREVIEW,
        AUDIO_ERROR,
        RETRY,
    ] {
        let l = s.to_lowercase();
        for w in ["orb", "fairy", "hey", "navi"] {
            assert!(!l.contains(w), "{s}");
        }
    }
}

/// Review 2026-11-29 (L8): at the minimum window with the longest time
/// readout, Retry stays inside the header (the message gives way).
#[test]
fn g35_retry_fits_a_narrow_header() {
    let p = profiles::bundled_only().profile;
    // The longest song the timeline allows (2^31 µs, about 35:47): one
    // note after 35 minutes of rests.
    let text = format!("tempo 120\n{}B5:500\n", "r:60000 ".repeat(35));
    let song = song::from_bytes("long.txt", text.as_bytes(), &p).unwrap();
    let roll = RollSong::new(&song, &p);
    let l: &'static Loaded = Box::leak(Box::new(Loaded { song, roll }));
    let mut h = Harness::builder()
        .with_size(vec2(1024.0, 680.0))
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: Some(&l.song),
                    roll: Some(&l.roll),
                    preview: PreviewView {
                        error: Some("busy"),
                        playhead_us: None,
                        ..idle()
                    },
                    cursor_us: 2_100_000_000,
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
    let header = note_view::header_rect(regions(h.state().content).note_card);
    let retry = h.get_by_role_and_label(Role::Button, RETRY).rect();
    assert!(
        retry.right() <= header.right() - 30.0 + 0.5,
        "{retry:?} past {header:?}"
    );
}
