//! G.33 (Story 5.10 AC 1–3, 6): the song panel's transpose stepper, fit
//! summary, official-song warning and tempo control in the harness: the
//! layout against the mock, Auto active, the auto chip, the disabled
//! buttons at the limits, the warning row, the too-short state, the
//! AccessKit nodes and the fixed line heights.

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
use ocb_app::song::{self, EXAMPLES, Settings, Song};
use ocb_app::ui::layout::regions;
use ocb_app::ui::main_screen::{self, MainOutput, SongView};
use ocb_app::ui::roll::RollSong;
use ocb_app::ui::song_panel::{self, AUTO, DECREASE_TEMPO, INCREASE_TEMPO, RESET_TEMPO, STEPS};
use ocb_app::ui::{paint, theme};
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

fn text_song(text: &str) -> &'static Loaded {
    leak(song::from_bytes("t.txt", text.as_bytes(), &profiles::bundled_only().profile).unwrap())
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    out: MainOutput,
    content: Rect,
}

fn screen(l: &'static Loaded, settings: Settings, ppp: f32) -> Harness<'static, Drawn> {
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_pixels_per_point(ppp)
        .with_context_setup(ocb_app::setup)
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                drawn.content = ui.max_rect();
                let leds = leds::evaluate(None, 0, WorkerHealth::Running);
                let sv = SongView {
                    song: Some(&l.song),
                    roll: Some(&l.roll),
                    settings,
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

fn button<'a>(h: &'a Harness<'_, Drawn>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::Button, name)
}

/// AC 1, 2: the blocks' layout and nodes for an example (Auto, 100 %).
#[test]
fn g33_layout_and_nodes() {
    let l = example(1);
    let h = screen(l, Settings::default(), 1.0);
    let panel = regions(h.state().content).song;
    let inner_left = panel.left() + 14.0;
    let label = h.get_by_role_and_label(Role::Label, "TRANSPOSE").rect();
    assert!(near(label.left(), inner_left));
    let value = song::transpose_text(l.song.fit.auto_shift);
    let v = h.get_by_role_and_label(Role::Label, &value).rect();
    assert!(near(v.top(), label.top() + 16.0 + 4.0), "{v:?} {label:?}");
    let _ = h.get_by_role_and_label(Role::Label, "auto");
    // Five equal buttons, 4 pt apart, 28 pt high, 6 pt under the value.
    let mut names: Vec<&str> = STEPS.iter().map(|s| s.0).collect();
    names.push(AUTO);
    let rects: Vec<Rect> = names.iter().map(|n| button(&h, n).rect()).collect();
    for (i, r) in rects.iter().enumerate() {
        assert_eq!(r.height(), 28.0, "{}", names[i]);
        assert!(near(r.top(), v.top() + song_panel::heights::VALUE_LG + 6.0));
        if i > 0 && i < 5 {
            assert!(near(r.left(), rects[i - 1].right() + 4.0), "{}", names[i]);
        }
        // All five, Auto too (review 2026-11-29).
        assert!(near(r.width(), rects[0].width()), "{}", names[i]);
    }
    assert!(near(rects[4].right(), panel.right() - 14.0));
    assert_eq!(
        button(&h, AUTO).accesskit_node().data().toggled(),
        Some(Toggled::True)
    );
    assert_eq!(button(&h, "+1").accesskit_node().data().toggled(), None);
    // The fit summary, its counts bold.
    let plain = song::plain(&song::fit_summary(&l.song.fit, &l.song.compiled.report));
    let s = h.get_by_role_and_label(Role::Label, &plain).rect();
    assert!(near(s.top(), rects[0].bottom() + 8.0));
    let flat = common::shapes_flat(&h.output().shapes);
    let texts = common::texts(&flat);
    let n = l.song.fit.report.in_range.to_string();
    assert!(
        texts
            .iter()
            .any(|(t, r, _)| *t == n && s.contains(r.center()))
    );
    // The counts bold, the words not (review 2026-11-29).
    let font_of = |want: &str| {
        flat.iter()
            .find_map(|f| match &f.shape {
                Shape::Text(t)
                    if t.galley.text() == want
                        && s.contains(t.pos + t.galley.rect.center().to_vec2()) =>
                {
                    let f = &t.galley.job.sections[0].format;
                    Some((f.font_id.clone(), f.coords.clone()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no summary piece {want:?}"))
    };
    // The weight is a variation coordinate, not part of the font id.
    let style_of = |s: &theme::TypeStyle| {
        let g = paint::layout_line(&h.ctx, s, "0", egui::Color32::BLACK);
        let f = &g.job.sections[0].format;
        (f.font_id.clone(), f.coords.clone())
    };
    let r = &l.song.fit.report;
    for count in [r.in_range, r.folded, r.dropped] {
        assert_eq!(font_of(&count.to_string()), style_of(&theme::SMALL_BOLD));
    }
    assert_eq!(font_of(" folded \u{b7} "), style_of(&theme::SMALL));
    assert_ne!(style_of(&theme::SMALL), style_of(&theme::SMALL_BOLD));
    // TEMPO: −, value, +, Reset (disabled at 100 %), the BPM field.
    let _ = h.get_by_role_and_label(Role::Label, "TEMPO");
    let minus = button(&h, DECREASE_TEMPO);
    let plus = button(&h, INCREASE_TEMPO);
    let reset = button(&h, RESET_TEMPO);
    assert!(!minus.accesskit_node().is_disabled());
    assert!(reset.accesskit_node().is_disabled());
    assert_eq!(minus.rect().size(), vec2(28.0, 28.0));
    assert!(near(plus.rect().top(), minus.rect().top()));
    let _ = h.get_by_role_and_label(Role::Label, "100 %");
    let bpm = h.get_by_role(Role::TextInput);
    assert_eq!(bpm.accesskit_node().label().as_deref(), Some("BPM"));
    // The caption and the field never overlap Reset (H.40): the 260 pt
    // panel has no room for both on one row, so the group sits on its own
    // row under the buttons, from the left edge.
    let cap = texts
        .iter()
        .find(|(t, r, _)| *t == "BPM" && r.top() > s.bottom())
        .map(|(_, r, _)| *r)
        .unwrap_or_else(|| panic!("no BPM caption"));
    assert!(!cap.intersects(reset.rect()), "caption over Reset");
    assert!(!bpm.rect().intersects(reset.rect()), "field over Reset");
    assert!(near(cap.left(), minus.rect().left()));
    assert!(near(
        bpm.rect().center().y,
        minus.rect().bottom() + 6.0 + 14.0
    ));
    assert!(bpm.rect().right() <= panel.right() - 14.0);
    let want = l.song.bpm().to_string();
    assert!(
        texts
            .iter()
            .any(|(t, r, _)| *t == want && bpm.rect().expand(4.0).contains(r.center())),
        "BPM {want}"
    );
    // No warning, no too-short line on an example.
    assert!(h.query_by_label_contains("official-song").is_none());
    assert!(h.query_by_label_contains("too short").is_none());
}

/// AC 1, 2: the limits disable their buttons; the auto chip follows the
/// shift.
#[test]
fn g33_limits_and_chip() {
    let l = example(1);
    let auto = l.song.fit.auto_shift;
    let top = screen(
        l,
        Settings {
            transpose: Some(24),
            tempo_pct: 150,
        },
        1.0,
    );
    assert!(button(&top, "+1").accesskit_node().is_disabled());
    assert!(button(&top, "+12").accesskit_node().is_disabled());
    assert!(!button(&top, "\u{2212}1").accesskit_node().is_disabled());
    assert!(button(&top, INCREASE_TEMPO).accesskit_node().is_disabled());
    assert!(!button(&top, RESET_TEMPO).accesskit_node().is_disabled());
    assert_eq!(button(&top, AUTO).accesskit_node().data().toggled(), None);
    let _ = top.get_by_role_and_label(Role::Label, "+24 st");
    let low = screen(
        l,
        Settings {
            transpose: Some(-24),
            tempo_pct: 50,
        },
        1.0,
    );
    assert!(button(&low, "\u{2212}1").accesskit_node().is_disabled());
    assert!(button(&low, "\u{2212}12").accesskit_node().is_disabled());
    assert!(button(&low, DECREASE_TEMPO).accesskit_node().is_disabled());
    let _ = low.get_by_role_and_label(Role::Label, "\u{2212}24 st");
    // A manual shift on the automatic value keeps the chip; another hides it.
    if auto.abs() < 24 {
        let on = screen(
            l,
            Settings {
                transpose: Some(auto),
                tempo_pct: 100,
            },
            1.0,
        );
        let _ = on.get_by_role_and_label(Role::Label, "auto");
        let off = screen(
            l,
            Settings {
                transpose: Some(auto + 1),
                tempo_pct: 100,
            },
            1.0,
        );
        assert!(off.query_by_role_and_label(Role::Label, "auto").is_none());
    }
}

/// AC 3: the official-song warning row.
#[test]
fn g33_warning_row() {
    let l = text_song("tempo 120\nB4/4 F6/4 B5/4 D6/4 A5/4 B5/4 D6/4 A5/4 B5/4\n");
    assert_eq!(l.roll.groups.len(), 1);
    let h = screen(l, Settings::default(), 1.0);
    let text = "1 official-song sequence: could end free play";
    let t = h.get_by_role_and_label(Role::Label, text).rect();
    let panel = regions(h.state().content).song;
    let flat = common::shapes_flat(&h.output().shapes);
    let rects: Vec<(Rect, egui::Color32)> = flat
        .iter()
        .filter_map(|f| match &f.shape {
            Shape::Rect(r) if panel.contains(r.rect.center()) => Some((r.rect, r.fill)),
            _ => None,
        })
        .collect();
    let wash = rects
        .iter()
        .find(|(r, c)| *c == theme::EMBER_WASH && r.contains(t.center()))
        .expect("the wash")
        .0;
    assert!(near(wash.left(), panel.left() + 14.0));
    assert!(rects.iter().any(|(r, c)| *c == theme::EMBER
        && r.width() == 3.0
        && near(r.left(), wash.left())
        && near(r.height(), wash.height())));
    assert!(near(t.left(), wash.left() + 3.0 + 8.0));
}

/// AC 2: too-short notes turn the value red and add the line.
#[test]
fn g33_too_short() {
    let l = text_song("tempo 120\nB5:20 D6:20 A5:20 C6:20 B5:20 D6:20\n");
    let n = l.song.too_short_count();
    assert!(n > 0, "the test score must be too fast");
    let h = screen(l, Settings::default(), 1.0);
    let _ = h.get_by_role_and_label(Role::Label, &song::too_short_text(n));
    let v = h.get_by_role_and_label(Role::Label, "100 %").rect();
    let flat = common::shapes_flat(&h.output().shapes);
    assert!(flat.iter().any(|f| match &f.shape {
        Shape::Text(t) => {
            v.contains(t.pos + t.galley.rect.center().to_vec2())
                && t.galley
                    .job
                    .sections
                    .iter()
                    .any(|s| s.format.color == theme::STATUS_ERROR)
        }
        _ => false,
    }));
}

/// G.1: the new texts fit their fixed line heights at ppp 1–2.
#[test]
fn g33_fixed_heights_fit() {
    let l = example(0);
    for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let h = screen(l, Settings::default(), ppp);
        let c = h.ctx.clone();
        let m = |s: &theme::TypeStyle, t: &str| {
            paint::layout_line(&c, s, t, egui::Color32::BLACK)
                .rect
                .height()
        };
        use song_panel::heights as hh;
        for (what, got, max) in [
            ("value", m(&theme::VALUE_LG, "\u{2212}24 st"), hh::VALUE_LG),
            ("tempo", m(&theme::VALUE_MD, "150 %"), hh::VALUE_MD),
            ("chip", m(&theme::CHIP, "auto"), hh::CHIP),
            ("summary", m(&theme::SMALL_BOLD, "212"), hh::SMALL),
            (
                "warning",
                m(&theme::SMALL_STRONG, "1 official-song sequence"),
                hh::SMALL,
            ),
            ("bpm", m(&theme::BPM_VALUE, "200"), hh::BPM),
            ("label", m(&theme::LABEL, "TRANSPOSE"), hh::LABEL),
        ] {
            assert!(got <= max, "ppp {ppp}: {what} {got} > {max}");
        }
    }
}

/// Review 2026-11-29: a summary that wraps keeps each count with its noun,
/// and its node covers every line.
#[test]
fn g33_summary_wraps_by_count() {
    let l = text_song("tempo 60\nB5:9000 D6:9000 A5:9000\n");
    let pieces = song::fit_summary(&l.song.fit, &l.song.compiled.report);
    assert!(
        pieces.len() > 6,
        "the test score must re-press: {:?}",
        song::plain(&pieces)
    );
    let h = screen(l, Settings::default(), 1.0);
    let node = h
        .get_by_role_and_label(Role::Label, &song::plain(&pieces))
        .rect();
    let flat = common::shapes_flat(&h.output().shapes);
    // The last piece with this text (a count can repeat an earlier one).
    let at = |want: &str| {
        flat.iter()
            .rev()
            .find_map(|f| match &f.shape {
                Shape::Text(t) if t.galley.text() == want && t.pos.y >= node.top() - 0.5 => {
                    Some(t.pos)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no piece {want:?}"))
    };
    let count = at(&pieces[6 + 1].0);
    let noun = at(&pieces[6 + 2].0);
    assert!(count.y > node.top() + 1.0, "the re-pressed count wraps");
    assert!(near(count.y, noun.y), "count and noun on one line");
    assert!(near(count.x, node.left()), "the line starts with the count");
    assert!(
        near(node.height(), 2.0 * song_panel::heights::SMALL),
        "{node:?}"
    );
}

/// Review 2026-11-29: notes past the time limit (a slowed long song) get
/// their own line.
#[test]
fn g33_beyond_line() {
    // 19 one-minute rests, then two notes: 19 min at 100 %, past 2^31 µs
    // (35.8 min) at 50 %.
    let l = text_song(&format!(
        "tempo 60\n{}B5:1000 D6:1000\n",
        "r:60000 ".repeat(19)
    ));
    let p = profiles::bundled_only().profile;
    let slow = leak(l.song.with_settings(
        Settings {
            transpose: None,
            tempo_pct: 50,
        },
        &p,
    ));
    let n = slow.song.beyond_count();
    assert!(n > 0, "the test score must pass the limit at 50 %");
    let h = screen(
        slow,
        Settings {
            transpose: None,
            tempo_pct: 50,
        },
        1.0,
    );
    let _ = h.get_by_role_and_label(Role::Label, &song::beyond_text(n));
    let at100 = screen(l, Settings::default(), 1.0);
    assert!(at100.query_by_label_contains("time limit").is_none());
}
