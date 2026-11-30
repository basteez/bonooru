//! G.39 (Story 5.12 AC 1–4, 6): the song rail and the collapse chevron in
//! the harness at 1024 × 680 and 1279 × 800 (compact; the harness adds an
//! 8 pt margin, so the content rect is read back, `Drawn`), ppp 1 and 2:
//! the chevron only when compact, the rail's rects, the icon colours idle
//! and focused, the tooltips on hover and on focus with the exact texts,
//! the disabled states, the AccessKit names and descriptions, the focus
//! ring, the outputs and the panel's focus targets. Tooltip tests set
//! `tooltip_delay = 0` (E4-A4).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use egui::accesskit::Role;
use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use ocb_app::app::WorkerHealth;
use ocb_app::gamepad::Control;
use ocb_app::gating::Gate;
use ocb_app::leds;
use ocb_app::song::{self, EXAMPLES, Settings, Song};
use ocb_app::ui::gamepad::{self, PadGeometry, TextHeights};
use ocb_app::ui::layout::{is_compact, regions_with};
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::roll::RollSong;
use ocb_app::ui::song_rail::{self, RailItem};
use ocb_app::ui::{song_panel, theme};
use ocb_services::profiles;

struct Loaded {
    song: Song,
    roll: RollSong,
}

fn leak(song: Song) -> &'static Loaded {
    let p = profiles::bundled_only().profile;
    let roll = RollSong::new(&song, &p);
    Box::leak(Box::new(Loaded { song, roll }))
}

fn example(i: usize) -> &'static Loaded {
    leak(song::example(
        &EXAMPLES[i],
        &profiles::bundled_only().profile,
    ))
}

// A tiny SMF writer (as in G.29).
fn vlq(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.insert(0, 0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out
}

fn melody(title: &str, ch: u8, keys: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend([0x00, 0xFF, 0x03, title.len() as u8]);
    data.extend(title.as_bytes());
    for k in keys {
        data.extend(vlq(0));
        data.extend([0x90 | ch, *k, 90]);
        data.extend(vlq(100));
        data.extend([0x80 | ch, *k, 0]);
    }
    data.extend([0x00, 0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

fn midi() -> &'static Loaded {
    let tracks = [
        melody("Bass", 1, &[30, 31, 32]),
        melody("Tune", 0, &[72, 74, 76, 77]),
    ];
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend((tracks.len() as u16).to_be_bytes());
    bytes.extend(100u16.to_be_bytes());
    for t in &tracks {
        bytes.extend(t);
    }
    leak(song::from_bytes("two.mid", &bytes, &profiles::bundled_only().profile).unwrap())
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
    expand: Option<RailItem>,
    collapse: bool,
}

#[derive(Clone, Copy, Default)]
struct Setup {
    song: Option<&'static Loaded>,
    settings: Settings,
    collapsed: bool,
    focus: Option<RailItem>,
}

const COMPACT: [(f32, f32); 2] = [(1024.0, 680.0), (1279.0, 800.0)];

fn screen(w: f32, hgt: f32, ppp: f32, s: Setup) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(w, hgt))
        .with_pixels_per_point(ppp)
        .with_max_steps(64)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: s.song.map(|l| &l.song),
                    roll: s.song.map(|l| &l.roll),
                    settings: s.settings,
                    rail_collapsed: s.collapsed,
                    focus: s.focus,
                    ..SongView::default()
                };
                let out = main_screen::show_with(
                    ui,
                    &leds,
                    &Gate::default(),
                    &ocb_app::ui::gamepad::PadView::default(),
                    &sv,
                );
                // Input reaches the first pass only (the app reads its
                // outputs there too); a discarded pass must not hide it.
                if ui.ctx().current_pass_index() == 0 {
                    drawn.out = out;
                    // Kept until a test takes them (a step may run more
                    // than one frame).
                    drawn.expand = drawn.expand.or(out.rail.expand);
                    drawn.collapse |= out.song_panel.collapse;
                }
            },
            Drawn {
                out: MainOutput::default(),
                content: Rect::NOTHING,
                expand: None,
                collapse: false,
            },
        );
    h.run();
    h
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.51
}

fn rect_near(a: Rect, b: Rect) -> bool {
    near(a.min.x, b.min.x)
        && near(a.min.y, b.min.y)
        && near(a.max.x, b.max.x)
        && near(a.max.y, b.max.y)
}

/// The tooltip frame and its text, if one is on screen.
fn tooltip(h: &Harness<'_, Drawn>) -> Option<(String, Rect)> {
    let flat = common::shapes_flat(&h.output().shapes);
    let (frame, at) = flat.iter().find_map(|f| match &f.shape {
        Shape::Rect(r)
            if r.fill == theme::tooltip_frame().fill
                && r.stroke == theme::tooltip_frame().stroke =>
        {
            Some((r.rect, f.index))
        }
        _ => None,
    })?;
    let text = common::texts(&flat)
        .into_iter()
        .find(|(_, ink, i)| *i > at && frame.contains_rect(*ink))
        .map(|(t, _, _)| t)?;
    Some((text, frame))
}

/// Hovers `p` (tooltip delay 0) and returns the tooltip, if one shows.
fn hover(h: &mut Harness<'static, Drawn>, p: Pos2) -> Option<(String, Rect)> {
    h.input_mut().events.push(Event::PointerMoved(p));
    for _ in 0..12 {
        h.step();
        if let Some(t) = tooltip(h) {
            return Some(t);
        }
    }
    None
}

fn no_delay(h: &Harness<'static, Drawn>) {
    h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
}

fn rect_of(h: &Harness<'_, Drawn>, name: &str) -> Rect {
    h.get_by_role_and_label(Role::Button, name).rect()
}

/// AC 1, 2: the collapse chevron, 24 × 24 at the panel's inner right edge,
/// centred on the tab, only when the content is compact; from 1280 pt up
/// neither the chevron nor the rail, even with the flag set (D2).
#[test]
fn g39_collapse_chevron_only_when_compact() {
    for (w, hgt) in COMPACT {
        for ppp in [1.0, 2.0] {
            let h = screen(
                w,
                hgt,
                ppp,
                Setup {
                    song: Some(example(0)),
                    ..Setup::default()
                },
            );
            let c = h.state().content;
            assert!(is_compact(c), "{w}");
            let song = regions_with(c, false).song;
            let node = h.get_by_role_and_label(Role::Button, "Collapse song panel");
            assert!(!node.accesskit_node().is_disabled());
            let r = node.rect();
            assert!(near(r.width(), 24.0) && near(r.height(), 24.0), "{r:?}");
            assert!(near(r.right(), song.right() - 14.0), "{r:?} {song:?}");
            // The tab: 12 pt under the region's top, its text height + 2.
            let tab_h = song_panel::heights::TAB + 2.0;
            assert!(near(r.center().y, song.top() + 12.0 + tab_h / 2.0), "{r:?}");
            // Nothing in the panel moved: the Open… pill is still there.
            let _ = h.get_by_role_and_label(Role::Button, "Open\u{2026}");
        }
    }
    for collapsed in [false, true] {
        let h = screen(
            1320.0,
            800.0,
            1.0,
            Setup {
                collapsed,
                ..Setup::default()
            },
        );
        assert!(!is_compact(h.state().content));
        assert!(h.query_by_label("Collapse song panel").is_none());
        assert!(h.query_by_label("Expand song panel").is_none());
        let song = regions_with(h.state().content, collapsed).song;
        assert_eq!(song.width(), 260.0);
    }
}

/// AC 3: the rail's rects: the expand chevron 24 × 24 12 pt from the top,
/// the four 36 pt buttons 12 pt under it and 8 pt apart, all centred in
/// the 48 pt column; the panel's controls are gone.
#[test]
fn g39_rail_rects() {
    for (w, hgt) in COMPACT {
        for ppp in [1.0, 2.0] {
            let h = screen(
                w,
                hgt,
                ppp,
                Setup {
                    song: Some(example(0)),
                    collapsed: true,
                    ..Setup::default()
                },
            );
            let c = h.state().content;
            let song = regions_with(c, true).song;
            assert_eq!(song.width(), 48.0);
            let cx = song.left() + 24.0;
            let chevron = rect_of(&h, "Expand song panel");
            assert!(
                rect_near(
                    chevron,
                    Rect::from_min_size(pos2(cx - 12.0, song.top() + 12.0), vec2(24.0, 24.0))
                ),
                "{chevron:?}"
            );
            for (i, name) in ["Open", "Track", "Transpose", "Tempo"].iter().enumerate() {
                let r = rect_of(&h, name);
                let top = song.top() + 12.0 + 24.0 + 12.0 + i as f32 * 44.0;
                assert!(
                    rect_near(
                        r,
                        Rect::from_min_size(pos2(cx - 18.0, top), vec2(36.0, 36.0))
                    ),
                    "{name} {r:?} at {w} ppp {ppp}"
                );
            }
            assert!(h.query_by_label("Collapse song panel").is_none());
            assert!(
                h.query_by_label("Open\u{2026}").is_none(),
                "the pill is gone"
            );
            assert!(h.query_by_label("TRANSPOSE").is_none());
        }
    }
}

/// The shapes painted inside `r` (not the focus ring's).
fn shapes_in(h: &Harness<'_, Drawn>, r: Rect) -> Vec<Shape> {
    common::shapes_flat(&h.output().shapes)
        .into_iter()
        .filter(|f| common::inside(f.shape.visual_bounding_rect(), r, 0.01))
        .map(|f| f.shape)
        .collect()
}

fn ring_around(h: &Harness<'_, Drawn>, r: Rect) -> bool {
    common::shapes_flat(&h.output().shapes)
        .iter()
        .any(|f| match &f.shape {
            Shape::Rect(s) => {
                s.stroke.color == theme::AMBER
                    && s.stroke.width >= 2.0
                    && rect_near(s.rect, r.expand(2.0))
            }
            _ => false,
        })
}

/// AC 3: icons in `text-muted` idle; the focused one in `amber` with the
/// focus ring on dark; the chevrons always amber.
#[test]
fn g39_icon_colours_and_focus_ring() {
    let muted = egui::Color32::from_rgb(0xc4, 0xa6, 0x76);
    assert_eq!(theme::TEXT_MUTED, muted, "the token the spec names");
    for ppp in [1.0, 2.0] {
        let mut h = screen(
            1024.0,
            680.0,
            ppp,
            Setup {
                song: Some(example(0)),
                collapsed: true,
                ..Setup::default()
            },
        );
        for name in ["Open", "Track", "Transpose", "Tempo"] {
            let r = rect_of(&h, name);
            let s = shapes_in(&h, r);
            if name == "Track" {
                // A text score: Track is off (45 %), not muted.
                assert!(!s.iter().any(|x| common::uses(x, muted)), "{name}");
                continue;
            }
            assert!(s.iter().any(|x| common::uses(x, muted)), "{name} idle");
            assert!(!s.iter().any(|x| common::uses(x, theme::AMBER)), "{name}");
            assert!(!ring_around(&h, r), "{name}: no ring unfocused");
        }
        let chevron = rect_of(&h, "Expand song panel");
        assert!(
            shapes_in(&h, chevron)
                .iter()
                .any(|x| common::uses(x, theme::AMBER))
        );
        for name in ["Open", "Transpose", "Tempo"] {
            h.get_by_role_and_label(Role::Button, name).focus();
            h.run();
            h.step();
            let r = rect_of(&h, name);
            assert!(h.get_by_role_and_label(Role::Button, name).is_focused());
            let s = shapes_in(&h, r);
            assert!(
                s.iter().any(|x| common::uses(x, theme::AMBER)),
                "{name} focused"
            );
            assert!(!s.iter().any(|x| common::uses(x, muted)), "{name} focused");
            assert!(ring_around(&h, r), "{name}: the focus ring");
        }
    }
}

/// The tooltip text of each rail button for `setup`, hovered.
fn hovered_tips(setup: Setup) -> Vec<String> {
    let mut h = screen(1024.0, 680.0, 1.0, setup);
    no_delay(&h);
    let mut out = Vec::new();
    for name in ["Open", "Track", "Transpose", "Tempo"] {
        let c = rect_of(&h, name).center();
        let (t, frame) = hover(&mut h, c).unwrap_or_else(|| panic!("{name}: no tooltip"));
        assert!(
            frame.top() >= rect_of(&h, name).top(),
            "{name}: near the button"
        );
        out.push(t);
        // Away, so the next hover starts fresh.
        h.input_mut()
            .events
            .push(Event::PointerMoved(pos2(600.0, 400.0)));
        h.run();
    }
    out
}

/// AC 3: the tooltips on hover with the values (MIDI: the track label;
/// Auto with " (auto)"; tempo % and BPM), a manual transpose and tempo, and
/// the AccessKit descriptions say the same.
#[test]
fn g39_tooltips_on_hover() {
    let m = midi();
    let label = m.song.track_label().unwrap();
    let bpm = song::bpm_for(m.song.base.tempo_bpm, 100);
    let auto = song::transpose_text(m.song.fit.auto_shift);
    let tips = hovered_tips(Setup {
        song: Some(m),
        collapsed: true,
        ..Setup::default()
    });
    assert_eq!(
        tips,
        [
            "two.mid".to_owned(),
            format!("Track: {label}"),
            format!("Transpose: {auto} (auto)"),
            format!("Tempo: 100 % \u{b7} {bpm} BPM"),
        ]
    );
    let settings = Settings {
        transpose: Some(-5),
        tempo_pct: 80,
    };
    let bpm80 = song::bpm_for(m.song.base.tempo_bpm, 80);
    let setup = Setup {
        song: Some(m),
        settings,
        collapsed: true,
        ..Setup::default()
    };
    let tips = hovered_tips(setup);
    assert_eq!(tips[2], "Transpose: \u{2212}5 st");
    assert_eq!(tips[3], format!("Tempo: 80 % \u{b7} {bpm80} BPM"));
    let h = screen(1024.0, 680.0, 1.0, setup);
    for (name, tip) in ["Open", "Track", "Transpose", "Tempo"].iter().zip(&tips) {
        let node = h.get_by_role_and_label(Role::Button, name);
        assert_eq!(
            node.accesskit_node().description().as_deref(),
            Some(tip.as_str())
        );
        assert!(!node.accesskit_node().is_disabled(), "{name}");
    }
}

/// Every text on screen.
fn screen_texts(h: &Harness<'_, Drawn>) -> Vec<String> {
    common::texts(&common::shapes_flat(&h.output().shapes))
        .into_iter()
        .map(|(t, _, _)| t)
        .collect()
}

/// AC 3 (no hover-only information): the tooltip shows while the button
/// has the keyboard focus, with the pointer elsewhere: all four icons
/// (a MIDI song, so Track is on), both compact sizes, ppp 1 and 2; the
/// tooltip sits right under its button (4 pt gap), never over it.
#[test]
fn g39_tooltips_on_focus() {
    let m = midi();
    let label = m.song.track_label().unwrap();
    let bpm = song::bpm_for(m.song.base.tempo_bpm, 100);
    let auto = song::transpose_text(m.song.fit.auto_shift);
    for (w, hgt) in COMPACT {
        for ppp in [1.0, 2.0] {
            let mut h = screen(
                w,
                hgt,
                ppp,
                Setup {
                    song: Some(m),
                    collapsed: true,
                    ..Setup::default()
                },
            );
            h.input_mut()
                .events
                .push(Event::PointerMoved(pos2(600.0, 400.0)));
            h.run();
            assert!(tooltip(&h).is_none(), "no tooltip before");
            for (name, want) in [
                ("Open", "two.mid".to_owned()),
                ("Track", format!("Track: {label}")),
                ("Transpose", format!("Transpose: {auto} (auto)")),
                ("Tempo", format!("Tempo: 100 % \u{b7} {bpm} BPM")),
            ] {
                h.get_by_role_and_label(Role::Button, name).focus();
                h.run();
                h.step();
                let at = format!("{name} at {w} ppp {ppp}");
                let (t, frame) = tooltip(&h).unwrap_or_else(|| panic!("{at}: no tooltip on focus"));
                assert_eq!(t, want, "{at}");
                let r = rect_of(&h, name);
                assert!(
                    frame.top() >= r.bottom() + 3.0 && frame.top() <= r.bottom() + 5.0,
                    "{at}: {frame:?} under {r:?}"
                );
                assert!(
                    frame.left() <= r.right() && frame.right() >= r.left(),
                    "{at}: {frame:?} by {r:?}"
                );
            }
        }
    }
}

/// Review 2026-11-29: a rail icon's focus tooltip does not hide the hover
/// tooltips of other widgets (one tooltip per layer in egui): with Open
/// focused, hovering Tempo (disabled), Listen and a compact gamepad button
/// shows their tooltips too.
#[test]
fn g39_focus_tooltip_leaves_hover_tooltips() {
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            collapsed: true,
            ..Setup::default()
        },
    );
    no_delay(&h);
    h.get_by_role_and_label(Role::Button, "Open").focus();
    h.run();
    h.step();
    assert!(screen_texts(&h).contains(&"No song loaded".to_owned()));
    let region = regions_with(h.state().content, true).gamepad;
    let lay = gamepad::compact_layout(region, TextHeights::measure(&h.ctx));
    let a = PadGeometry::compact(lay.grid.min)
        .control(Control::A)
        .rect()
        .center();
    let gamepad = (a, Control::A.key_hint().to_owned());
    for (p, want) in [
        (
            rect_of(&h, "Tempo").center(),
            "Load a song first.".to_owned(),
        ),
        (
            rect_of(&h, "Listen").center(),
            "Load a song to enable Listen.".to_owned(),
        ),
        gamepad,
    ] {
        h.input_mut().events.push(Event::PointerMoved(p));
        let mut shown = false;
        for _ in 0..12 {
            h.step();
            if screen_texts(&h).contains(&want) {
                shown = true;
                break;
            }
        }
        assert!(shown, "{want:?} hidden by the focus tooltip");
        assert!(
            h.get_by_role_and_label(Role::Button, "Open").is_focused(),
            "{want}"
        );
        assert!(screen_texts(&h).contains(&"No song loaded".to_owned()));
    }
}

/// AC 3: with no song, Track, Transpose and Tempo are disabled (45 %, no
/// click, not focusable) with "Load a song first." on hover; Open is on
/// with "No song loaded"; a text score's Track says it has one track.
#[test]
fn g39_disabled_states() {
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            collapsed: true,
            ..Setup::default()
        },
    );
    no_delay(&h);
    let open = h.get_by_role_and_label(Role::Button, "Open");
    assert!(!open.accesskit_node().is_disabled());
    assert_eq!(
        open.accesskit_node().description().as_deref(),
        Some("No song loaded")
    );
    for name in ["Track", "Transpose", "Tempo"] {
        let node = h.get_by_role_and_label(Role::Button, name);
        assert!(node.accesskit_node().is_disabled(), "{name}");
        assert_eq!(
            node.accesskit_node().description().as_deref(),
            Some("Load a song first."),
            "{name}"
        );
        // Drawn at 45 % as one solid colour (text-muted c4a676 blended
        // over panel 1c150f), so overlapping parts do not stack darker.
        let s = shapes_in(&h, node.rect());
        assert!(!s.is_empty(), "{name}: drawn");
        let blend = |p: u8, t: u8| (f32::from(p) + (f32::from(t) - f32::from(p)) * 0.45).round();
        let want = [blend(0x1c, 0xc4), blend(0x15, 0xa6), blend(0x0f, 0x76)];
        for x in &s {
            let fill = match x {
                Shape::Path(p) => p.fill,
                Shape::Rect(r) => r.fill,
                Shape::Circle(c) => c.fill,
                _ => egui::Color32::TRANSPARENT,
            };
            let colors: Vec<_> = [Some(fill), common::stroke_color(x)]
                .into_iter()
                .flatten()
                .filter(|c| *c != egui::Color32::TRANSPARENT)
                .collect();
            assert!(!colors.is_empty(), "{name}: {x:?}");
            for c in colors {
                assert_eq!(c.a(), 255, "{name}: opaque, not stacked alpha");
                for (got, want) in [c.r(), c.g(), c.b()].into_iter().zip(want) {
                    assert!((f32::from(got) - want).abs() <= 1.0, "{name}: {c:?}");
                }
            }
        }
    }
    let c = rect_of(&h, "Tempo").center();
    let (t, _) = hover(&mut h, c).expect("a disabled tooltip");
    assert_eq!(t, "Load a song first.");
    h.get_by_role_and_label(Role::Button, "Tempo").click();
    h.run();
    assert_eq!(h.state().expand, None, "no click when disabled");
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            song: Some(example(0)),
            collapsed: true,
            ..Setup::default()
        },
    );
    no_delay(&h);
    let track = h.get_by_role_and_label(Role::Button, "Track");
    assert!(track.accesskit_node().is_disabled());
    assert_eq!(
        track.accesskit_node().description().as_deref(),
        Some("A text score has one track.")
    );
    let c = track.rect().center();
    let (t, _) = hover(&mut h, c).expect("tooltip");
    assert_eq!(t, "A text score has one track.");
}

/// AC 4, 6: a click (or Enter with focus) on the chevron or an enabled icon
/// asks to expand with that item; the collapse chevron asks to collapse.
/// Tab goes chevron, Open, then (no song) out of the rail.
#[test]
fn g39_outputs_and_tab_order() {
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            song: Some(example(0)),
            collapsed: true,
            ..Setup::default()
        },
    );
    for (name, item) in [
        ("Expand song panel", RailItem::Chevron),
        ("Open", RailItem::Open),
        ("Transpose", RailItem::Transpose),
        ("Tempo", RailItem::Tempo),
    ] {
        let _ = h.state_mut().expand.take();
        h.get_by_role_and_label(Role::Button, name).click();
        h.run();
        assert_eq!(h.state_mut().expand.take(), Some(item), "{name}");
        assert_eq!(h.state().out.rail.expand, None, "{name}: one frame");
    }
    let _ = h.state_mut().expand.take();
    // Enter with the focus.
    h.get_by_role_and_label(Role::Button, "Tempo").focus();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "Tempo").is_focused());
    h.key_press(Key::Enter);
    let mut got = None;
    for _ in 0..4 {
        h.step();
        got = got.or(h.state_mut().expand.take());
    }
    assert_eq!(got, Some(RailItem::Tempo));
    // The collapse chevron.
    let mut h = screen(1024.0, 680.0, 1.0, Setup::default());
    h.get_by_role_and_label(Role::Button, "Collapse song panel")
        .click();
    h.run();
    assert!(std::mem::take(&mut h.state_mut().collapse));
    assert!(!h.state().out.song_panel.collapse, "one frame");
    // Tab order on the rail with no song: the three LEDs, the gear (Story
    // 5.13, on purpose), the chevron, Open, then out of the song region
    // (Track, Transpose, Tempo skipped).
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            collapsed: true,
            ..Setup::default()
        },
    );
    let mut seen = Vec::new();
    for _ in 0..6 {
        h.key_press(Key::Tab);
        h.run();
        seen.push(h.ctx.memory(|m| m.focused()));
    }
    assert_eq!(
        seen[3],
        Some(ocb_app::ui::status_strip::gear_id()),
        "{seen:?}"
    );
    assert_eq!(seen[4], Some(song_rail::expand_id()), "{seen:?}");
    assert_eq!(seen[5], Some(song_rail::button_id(RailItem::Open)));
    h.key_press(Key::Tab);
    h.run();
    let next = h.ctx.memory(|m| m.focused());
    for item in [RailItem::Track, RailItem::Transpose, RailItem::Tempo] {
        assert_ne!(next, Some(song_rail::button_id(item)));
    }
    assert!(next.is_some());
    // Expanded and compact: the collapse chevron comes after the tab
    // text (and the gear, Story 5.13), before the Open… pill.
    let mut h = screen(1024.0, 680.0, 1.0, Setup::default());
    for _ in 0..5 {
        h.key_press(Key::Tab);
        h.run();
    }
    assert_eq!(
        h.ctx.memory(|m| m.focused()),
        Some(song_panel::collapse_id())
    );
    h.key_press(Key::Tab);
    h.run();
    assert_eq!(
        h.ctx.memory(|m| m.focused()),
        Some(song_panel::open_pill_id())
    );
    let _ = Modifiers::NONE;
}

/// AC 4: the panel focuses the control a rail icon stands for (Open → the
/// Open… pill, Track → the picker, Transpose → Auto, Tempo → the BPM
/// field; the chevron → the collapse chevron), and the rail its expand
/// chevron.
#[test]
fn g39_focus_targets() {
    let m = midi();
    for (item, role, name) in [
        (RailItem::Open, Role::Button, "Open\u{2026}"),
        (RailItem::Track, Role::ComboBox, "Track"),
        (RailItem::Transpose, Role::Button, "Auto"),
        (RailItem::Tempo, Role::TextInput, "BPM"),
        (RailItem::Chevron, Role::Button, "Collapse song panel"),
    ] {
        let mut h = screen(
            1024.0,
            680.0,
            1.0,
            Setup {
                song: Some(m),
                focus: Some(item),
                ..Setup::default()
            },
        );
        h.step();
        assert!(
            h.get_by_role_and_label(role, name).is_focused(),
            "{item:?}: {name} not focused"
        );
    }
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            song: Some(m),
            collapsed: true,
            focus: Some(RailItem::Chevron),
            ..Setup::default()
        },
    );
    h.step();
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(song_rail::expand_id()));
    // The panel says whether the focus is inside it.
    let mut h = screen(
        1024.0,
        680.0,
        1.0,
        Setup {
            song: Some(m),
            ..Setup::default()
        },
    );
    assert!(!h.state().out.song_panel.focus_inside);
    h.get_by_role_and_label(Role::Button, "Auto").focus();
    h.run();
    assert!(h.state().out.song_panel.focus_inside);
}

/// Review 2026-11-29: the Track tooltip never ends empty: a MIDI song with
/// no chosen track says "Track: none".
#[test]
fn g39_track_tooltip_never_empty() {
    let mut s = midi().song.clone();
    let view = |s: &Song| {
        song_rail::state(
            RailItem::Track,
            &song_rail::RailView {
                song: Some(s),
                ..song_rail::RailView::default()
            },
        )
    };
    let label = s.track_label().unwrap();
    assert_eq!(view(&s), (true, format!("Track: {label}")));
    s.track = None;
    assert_eq!(view(&s), (true, "Track: none".to_owned()));
}
