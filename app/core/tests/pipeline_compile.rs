//! C.35 (Story 5.5): fingering and timing rules compile a timeline,
//! `ocb_core::pipeline::compile`. The fingering path (Viterbi), the frame
//! grid and the lead offset, steal time, too-short notes, sustain splits,
//! the timeline's shape (AD-8/9/10/15), the report, the reference-piece
//! golden snapshot, and the properties of random lines. Pure: no clock, no
//! thread. Expected values are literals.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ocb_core::pipeline::{self, Compiled, FitInput, TimedState};
use ocb_core::profile::{self, Button, Dpad, Profile, StickDir};
use ocb_core::protocol::State;
use ocb_core::protocol::consts::{
    BTN_A, BTN_L, BTN_R, BTN_X, BTN_Y, HAT_DOWN, HAT_NEUTRAL, HAT_UP, STATE_FLAG_END, STICK_CENTER,
};
use ocb_core::score::{Note, text};
use proptest::prelude::*;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scores")
}

fn bundled() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../profiles/oot-switch2-1.1.1.toml");
    std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")
}

fn oot() -> Profile {
    profile::parse(&bundled()).unwrap()
}

/// The OoT profile with one bundled line replaced.
fn oot_with(from: &str, to: &str) -> Profile {
    let b = bundled();
    assert_eq!(b.matches(from).count(), 1, "{from}");
    profile::parse(&b.replacen(from, to, 1)).unwrap()
}

/// The OoT profile with `min_gap_other_button_frames = go` (Story 6.7).
fn with_go(go: u32) -> Profile {
    oot_with(
        "min_gap_other_button_frames = 1\n",
        &format!("min_gap_other_button_frames = {go}\n"),
    )
}

/// A frame at 60 Hz in µs, rounded: the expected grid.
fn f(k: u64) -> u64 {
    (k * 1_000_000 + 30) / 60
}

/// Notes at 60 Hz given in frames: (pitch, onset frame, length frames).
fn frames(notes: &[(u8, u64, u64)]) -> Vec<Note> {
    notes
        .iter()
        .map(|&(pitch, on, len)| Note {
            pitch,
            start_us: f(on),
            duration_us: f(on + len) - f(on),
        })
        .collect()
}

/// Compile sounding pitches already in range (manual shift 0).
fn compile(notes: &[Note], p: &Profile) -> Compiled {
    let fit = pipeline::fit(
        &pipeline::mono(notes),
        &FitInput {
            score_transpose: 0,
            manual: Some(0),
        },
        p,
    );
    pipeline::compile(&fit, p)
}

const NOTE_BUTTONS: u16 = BTN_L | BTN_R | BTN_A | BTN_Y | BTN_X;

/// (frame since the lead offset, buttons, hat, ly) of each event.
fn shape(c: &Compiled, lead_frames: u64) -> Vec<(i64, u16, u8, u8)> {
    c.timeline
        .events
        .iter()
        .map(|e| {
            let k = (0..100_000u64)
                .find(|&k| f(k) == u64::from(e.t_us))
                .unwrap() as i64;
            (
                k - lead_frames as i64,
                e.state.buttons,
                e.state.hat,
                e.state.ly,
            )
        })
        .collect()
}

fn end() -> State {
    State {
        flags: STATE_FLAG_END,
        ..ocb_core::protocol::NEUTRAL
    }
}

/// AC 2: the minimum-cost fingering path.
#[test]
fn c35_fingering() {
    let p = oot();
    // A single note uses its chart fingering (non-chart costs 0.1).
    let c = compile(&frames(&[(81, 0, 30)]), &p);
    let r = c.timeline.events[0].note.unwrap();
    assert_eq!(
        (r.fingering.button, r.fingering.dpad, r.fingering.stick),
        (Button::A, Dpad::None, StickDir::None)
    );
    // C#5 then D5 (73 → 74): chart fingerings L+down then L (a D-pad
    // change, 1, plus the same button again, 1 = 2). The alternative
    // L+up+stick-down then R+down+stick-down costs 0.1 + 1 (D-pad) + 0.1
    // = 1.2, the cheapest path although neither note is the chart one.
    let c = compile(&frames(&[(73, 0, 30), (74, 40, 30)]), &p);
    let fs: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note)
        .map(|r| (r.fingering.button, r.fingering.dpad, r.fingering.stick))
        .collect();
    assert_eq!(
        fs,
        vec![
            (Button::L, Dpad::Up, StickDir::Down),
            (Button::R, Dpad::Down, StickDir::Down)
        ]
    );
    // With non_natural raised to 5, the chart path wins.
    let q = oot_with("non_natural = 0.1", "non_natural = 5");
    let c = compile(&frames(&[(73, 0, 30), (74, 40, 30)]), &q);
    let fs: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note)
        .map(|r| (r.fingering.button, r.fingering.dpad))
        .collect();
    assert_eq!(fs, vec![(Button::L, Dpad::Down), (Button::L, Dpad::None)]);
    // The D-pad weight decides D5 → D#5: L+up (1 + same button 1 = 2)
    // beats R+stick-down (2 + 0.1); with dpad_change 5 the stick wins.
    let pick = |p: &Profile| {
        compile(&frames(&[(74, 0, 30), (75, 40, 30)]), p)
            .timeline
            .events
            .iter()
            .filter_map(|e| e.note)
            .map(|r| (r.fingering.button, r.fingering.dpad, r.fingering.stick))
            .next_back()
            .unwrap()
    };
    assert_eq!(pick(&p), (Button::L, Dpad::Up, StickDir::None));
    let q = oot_with("dpad_change = 1", "dpad_change = 5");
    assert_eq!(pick(&q), (Button::R, Dpad::None, StickDir::Down));
    // A full tie at the end goes to the earliest fingering: with
    // non_natural 0, A5 alone costs 0 as A or as Y+stick-down; A is first.
    let q = oot_with("non_natural = 0.1", "non_natural = 0");
    let r = compile(&frames(&[(81, 0, 30)]), &q).timeline.events[0]
        .note
        .unwrap();
    assert_eq!(r.fingering.button, Button::A);
}

/// AC 3: the grid and the lead offset.
#[test]
fn c35_grid() {
    let p = oot();
    // A5 (A, no modifier) for 30 frames from frame 0: lead offset 1 frame.
    let c = compile(&frames(&[(81, 0, 30)]), &p);
    let w = c.timeline.wire();
    assert_eq!(
        w,
        vec![
            (
                f(1) as u32,
                State {
                    buttons: BTN_A,
                    ..ocb_core::protocol::NEUTRAL
                }
            ),
            (f(31) as u32, end()),
        ]
    );
    assert_eq!(f(1), 16_667);
    assert_eq!(f(3), 50_000);
    assert_eq!(c.timeline.lead_us, 500_000);
    // Onsets are rounded to the nearest frame (24 999 µs → frame 1, 25 001
    // µs → frame 2), then shifted by the 1-frame lead offset (f(2), f(3)).
    let late = [Note {
        pitch: 81,
        start_us: 25_001,
        duration_us: 500_000,
    }];
    assert_eq!(compile(&late, &p).timeline.events[0].t_us, f(3) as u32);
    let early = [Note {
        pitch: 81,
        start_us: 24_999,
        duration_us: 500_000,
    }];
    assert_eq!(compile(&early, &p).timeline.events[0].t_us, f(2) as u32);
}

/// AC 4: steal time, the needs, too short, sustain, U3.
#[test]
fn c35_timing_rules() {
    let p = oot(); // P 3, G 5, Go 1, L 1, S 360
    // Different buttons, same modifiers (A5 then B5 = Y): need Go = 1
    // (Story 6.7), the earlier note is cut one frame before the next
    // onset; never two buttons together.
    let c = compile(&frames(&[(81, 0, 50), (83, 20, 20)]), &p);
    assert_eq!(
        shape(&c, 1),
        vec![
            (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (19, 0, HAT_NEUTRAL, STICK_CENTER),
            (20, BTN_Y, HAT_NEUTRAL, STICK_CENTER),
            (40, 0, HAT_NEUTRAL, STICK_CENTER)
        ]
    );
    // Same button twice (A5 A5): need G = 5, the first is released 5
    // frames before the second.
    let c = compile(&frames(&[(81, 0, 30), (81, 20, 10)]), &p);
    assert_eq!(
        shape(&c, 1),
        vec![
            (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (15, 0, HAT_NEUTRAL, STICK_CENTER),
            (20, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (30, 0, HAT_NEUTRAL, STICK_CENTER)
        ]
    );
    // A modifier change on the same button (D5 = L, then D#5 = L + up,
    // the cheapest path): need max(G, L) = 5; the D-pad goes up L = 1
    // frame before the onset.
    let c = compile(&frames(&[(74, 0, 30), (75, 20, 10)]), &p);
    assert_eq!(
        shape(&c, 1),
        vec![
            (0, BTN_L, HAT_NEUTRAL, STICK_CENTER),
            (15, 0, HAT_NEUTRAL, STICK_CENTER),
            (19, 0, HAT_UP, STICK_CENTER),
            (20, BTN_L, HAT_UP, STICK_CENTER),
            (30, 0, HAT_NEUTRAL, STICK_CENTER),
        ]
    );
    // A modifier change on another button (A5, then C#6 = X + down): need
    // max(Go, L) = 1.
    let c = compile(&frames(&[(81, 0, 30), (85, 20, 10)]), &p);
    assert_eq!(
        shape(&c, 1),
        vec![
            (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (19, 0, HAT_DOWN, STICK_CENTER),
            (20, BTN_X, HAT_DOWN, STICK_CENTER),
            (30, 0, HAT_NEUTRAL, STICK_CENTER),
        ]
    );
    // Too short: onsets 2 frames apart cannot both get P = 3 with any
    // fingering: the earlier one is not played; the report says so.
    let c = compile(&frames(&[(81, 0, 2), (81, 2, 20)]), &p);
    assert_eq!(c.report.too_short, vec![0]);
    assert_eq!(c.report.played, 1);
    assert_eq!(
        shape(&c, 1),
        vec![
            (2, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (22, 0, HAT_NEUTRAL, STICK_CENTER)
        ]
    );
    // Review 2026-11-28: a fast repeated note takes an alternative
    // fingering instead of being dropped. A5 at frames 0 and 4: A and
    // Y + stick down (another button, a modifier change: need 1).
    let c = compile(&frames(&[(81, 0, 4), (81, 4, 20)]), &p);
    assert!(c.report.too_short.is_empty(), "{:?}", c.report);
    let fs: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note)
        .map(|r| (r.fingering.button, r.fingering.stick))
        .collect();
    // Both orders cost 2.1; the tie goes to the earliest fingering of the
    // last note, A.
    assert_eq!(
        fs,
        vec![(Button::Y, StickDir::Down), (Button::A, StickDir::None)]
    );
    // Sixteenths of A5 at 120 bpm (onset frames 0, 8, 15, 23): all play.
    let notes: Vec<Note> = (0..4)
        .map(|i| Note {
            pitch: 81,
            start_us: i * 125_000,
            duration_us: 125_000,
        })
        .collect();
    let c = compile(&notes, &p);
    assert!(c.report.too_short.is_empty(), "{:?}", c.report);
    assert_eq!(c.report.played, 4);
    // One short note at a time, the latest first: L, R, A at frames 0, 2,
    // 4 → only the middle one goes (L keeps frames 0–3, A starts at 4).
    let c = compile(&frames(&[(74, 0, 10), (77, 2, 10), (81, 4, 10)]), &p);
    assert_eq!(c.report.too_short, vec![1]);
    assert_eq!(c.report.played, 2);
    // A short note with room is extended to P (a written 1-frame note).
    let c = compile(&frames(&[(81, 0, 1), (83, 10, 10)]), &p);
    assert!(c.report.too_short.is_empty());
    assert_eq!(shape(&c, 1)[1].0, 3);
    // Sustain: 800 frames of A5 → 360 on, 5 off, 360 on, 5 off, 70 on.
    let c = compile(&frames(&[(81, 0, 800)]), &p);
    assert_eq!(c.report.repressed, vec![0]);
    let presses: Vec<i64> = shape(&c, 1).iter().map(|e| e.0).collect();
    assert_eq!(presses, vec![0, 360, 365, 725, 730, 800]);
    // A tail too short for a press: 727 frames would leave 2 after the
    // second gap, so the second press ends earlier and the last press gets
    // P = 3 frames up to the note's end.
    let c = compile(&frames(&[(81, 0, 727)]), &p);
    let presses: Vec<i64> = shape(&c, 1).iter().map(|e| e.0).collect();
    assert_eq!(presses, vec![0, 360, 365, 719, 724, 727]);
}

/// AC 5, 6: shape of the timeline, report, annotations.
#[test]
fn c35_timeline_shape() {
    let p = oot();
    // Empty line: one NEUTRAL|END at 0.
    let c = compile(&[], &p);
    assert_eq!(c.timeline.wire(), vec![(0, end())]);
    assert_eq!(c.report.played, 0);
    // A stick note (C5 = L + stick down) then a neutral one.
    let c = compile(&frames(&[(72, 0, 20), (74, 30, 20)]), &p);
    let w = c.timeline.wire();
    assert_eq!(w[0].1.ly, 0xFF, "stick down before C5");
    assert_eq!(w[0].1.buttons, 0, "the stick leads without a button");
    assert_eq!(w.last().unwrap().1, end());
    assert_eq!(w.iter().filter(|(_, s)| s.has_end()).count(), 1);
    // Annotations only on presses, never on the wire.
    let notes: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note.map(|r| (r.index, r.pitch)))
        .collect();
    assert_eq!(notes, vec![(0, 72), (1, 74)]);
    for e in &c.timeline.events {
        assert_eq!(
            e.note.is_some(),
            e.state.buttons & NOTE_BUTTONS != 0 && is_press(&c.timeline.events, e)
        );
    }
    // Dropped notes are counted from the fit (narrow ranges only; OoT
    // folds), never played.
    assert_eq!(c.report.dropped, 0);
    // The CSV: start lead, header, one comment per press, END last.
    let csv = c.timeline.to_csv();
    assert!(
        csv.starts_with("# start_lead_us: 500000\nt_us,state\n"),
        "{csv}"
    );
    assert!(csv.trim_end().ends_with("0000088080808001"), "{csv}");
}

fn is_press(events: &[TimedState], e: &TimedState) -> bool {
    let i = events.iter().position(|x| std::ptr::eq(x, e)).unwrap();
    let prev = if i == 0 {
        0
    } else {
        events[i - 1].state.buttons
    };
    e.state.buttons & NOTE_BUTTONS != 0 && prev & NOTE_BUTTONS != e.state.buttons & NOTE_BUTTONS
}

/// A narrow test profile (range 71–80) for the drop path.
fn narrow() -> Profile {
    let b = bundled().replacen("high = 89", "high = 80", 1);
    // The songs table (Story 5.6) has pitches above 80: cut it, and add one
    // test song inside the narrow range after the kept fingerings.
    let b = b[..b.find("\n# Official songs").unwrap()].to_owned();
    let mut parts = b.split("[[fingerings]]");
    let mut out = parts.next().unwrap().to_owned();
    for block in parts {
        let pitch: u8 = block
            .lines()
            .find_map(|l| l.trim().strip_prefix("pitch = "))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        if pitch <= 80 {
            out.push_str("[[fingerings]]");
            out.push_str(block);
        }
    }
    out.push_str("\n[[songs]]\ntitle = \"Test\"\npitches = [71, 72]\n");
    profile::parse(&out).unwrap()
}

/// AC 1, 6: the report: dropped, beyond the 2^31 limit, played.
#[test]
fn c35_report() {
    // A dropped note (A5 has no octave in 71–80) is never played.
    let q = narrow();
    let c = compile(&frames(&[(81, 0, 20), (76, 30, 20)]), &q);
    assert_eq!((c.report.dropped, c.report.played), (1, 1));
    let played: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note.map(|r| (r.index, r.pitch)))
        .collect();
    assert_eq!(played, vec![(1, 76)]);
    // A note that would end past 2^31 µs is not played (review
    // 2026-11-28: no t_us reaches 2^31, no saturation).
    let p = oot();
    let late = [Note {
        pitch: 81,
        start_us: (1 << 31) - 1 - 100_000,
        duration_us: 100_000,
    }];
    let c = compile(&late, &p);
    assert_eq!(c.report.beyond_limit, vec![0]);
    assert_eq!(c.report.played, 0);
    assert_eq!(c.timeline.wire(), vec![(0, end())]);
    let ok = [
        Note {
            pitch: 81,
            start_us: 1_000_000,
            duration_us: 100_000,
        },
        late[0],
    ];
    let c = compile(&ok, &p);
    assert_eq!(
        (c.report.played, c.report.beyond_limit.clone()),
        (1, vec![1])
    );
    assert!(
        c.timeline
            .events
            .iter()
            .all(|e| u64::from(e.t_us) < (1 << 31))
    );
}

/// AC 8: the reference piece, every pitch, against the committed snapshot.
#[test]
fn c35_reference_golden() {
    let src = std::fs::read_to_string(fixtures().join("reference.txt")).unwrap();
    let parsed = text::parse(&src);
    assert_eq!(parsed.errors, vec![]);
    let p = oot();
    let line = pipeline::mono(&parsed.score.notes);
    let fit = pipeline::fit(
        &line,
        &FitInput {
            score_transpose: parsed.score.transpose,
            manual: None,
        },
        &p,
    );
    assert_eq!(fit.auto_shift, 0);
    let c = pipeline::compile(&fit, &p);
    assert_eq!(c.report.played, 37);
    assert!(c.report.too_short.is_empty() && c.report.repressed.is_empty());
    let mut seen: Vec<u8> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note.map(|r| r.pitch))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(
        seen,
        (71..=89).collect::<Vec<u8>>(),
        "all 19 pitches fingered"
    );
    let csv = c.timeline.to_csv();
    let path = fixtures().join("reference.timeline.csv");
    if std::env::var_os("OCB_WRITE_FIXTURES").is_some() {
        std::fs::write(&path, &csv).unwrap();
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        committed, csv,
        "the reference timeline changed: review it, then OCB_WRITE_FIXTURES=1"
    );
}

fn allowed(s: &State) -> bool {
    s.buttons & !NOTE_BUTTONS == 0
        && matches!(s.hat, HAT_UP | HAT_DOWN | HAT_NEUTRAL)
        && s.rx == STICK_CENTER
        && s.ry == STICK_CENTER
        && s.flags & !STATE_FLAG_END == 0
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// AC 7: properties of random lines (pitches in range, frame-aligned).
    #[test]
    fn c35_properties(
        raw in prop::collection::vec((71u8..=89, 1u64..30, 1u64..500), 0..40),
        jitter in prop::collection::vec(0u64..16_000, 40),
        go in 0u32..=7,
    ) {
        // Story 6.7: any `Go`, below, at and above G = 5.
        let p = with_go(go);
        let go = i64::from(go);
        let mut on = 0u64;
        let mut notes = Vec::new();
        for (pitch, gap, len) in raw {
            on += gap;
            notes.push((pitch, on, len));
        }
        // Sub-frame jitter: starts up to 16 ms after their frame.
        let jittered: Vec<Note> = frames(&notes)
            .into_iter()
            .zip(jitter.iter())
            .map(|(mut n, j)| {
                n.start_us += j;
                n
            })
            .collect();
        let fit = pipeline::fit(&pipeline::mono(&jittered), &FitInput { score_transpose: 0, manual: Some(0) }, &p);
        let c = pipeline::compile(&fit, &p);
        let ev = &c.timeline.events;
        prop_assert!(!ev.is_empty());
        for w in ev.windows(2) {
            prop_assert!(w[0].t_us < w[1].t_us);
        }
        prop_assert!(ev.iter().all(|e| e.t_us < (1 << 31)));
        prop_assert_eq!(ev.last().unwrap().state, end());
        prop_assert_eq!(ev.iter().filter(|e| e.state.has_end()).count(), 1);
        // Equal consecutive states never appear (merged, AC 5).
        for w in ev.windows(2) {
            prop_assert!(w[0].state != w[1].state);
        }
        for e in ev {
            prop_assert!(allowed(&e.state));
            prop_assert!((e.state.buttons & NOTE_BUTTONS).count_ones() <= 1);
        }
        // Frame indices (after the 1-frame lead offset).
        let k = |t: u32| (0..200_000u64).find(|&k| f(k) == u64::from(t)).unwrap() as i64 - 1;
        // Presses: (frame on, frame off, button).
        let mut presses: Vec<(i64, i64, u16)> = Vec::new();
        let mut open: Option<(i64, u16)> = None;
        let mut prev_mods = (HAT_NEUTRAL, STICK_CENTER, STICK_CENTER);
        let mut mod_changes: Vec<i64> = Vec::new();
        for e in ev {
            let t = k(e.t_us);
            let b = e.state.buttons & NOTE_BUTTONS;
            let mods = (e.state.hat, e.state.lx, e.state.ly);
            if mods != prev_mods && !e.state.has_end() {
                mod_changes.push(t);
                prop_assert_eq!(b, 0, "a modifier change with a note button held");
            }
            prev_mods = mods;
            match (open, b) {
                (Some((t0, b0)), b1) if b1 != b0 => {
                    presses.push((t0, t, b0));
                    open = if b1 != 0 { Some((t, b1)) } else { None };
                }
                (None, b1) if b1 != 0 => open = Some((t, b1)),
                _ => {}
            }
        }
        for &(on, off, _) in &presses {
            prop_assert!(off - on >= 3, "min press");
            prop_assert!(off - on <= 360, "max sustain");
        }
        for w in presses.windows(2) {
            if w[0].2 == w[1].2 {
                prop_assert!(w[1].0 - w[0].1 >= 5, "min gap same button");
            } else {
                // Story 6.7 (DW-1): another button waits at least Go
                // released frames, so with Go ≥ 1 (the bundled 1) it is
                // never pressed in the frame one is released.
                prop_assert!(go == 0 || w[1].0 > w[0].1, "pressed in the release frame");
                prop_assert!(w[1].0 - w[0].1 >= go, "min gap other button");
            }
        }
        // Every played note is annotated, and only played notes.
        let mut annotated: Vec<usize> = ev.iter().filter_map(|e| e.note.map(|r| r.index)).collect();
        annotated.sort_unstable();
        annotated.dedup();
        prop_assert_eq!(annotated.len(), c.report.played);
        // Re-pressed = the notes with more than one press.
        let mut multi: Vec<usize> = Vec::new();
        for i in &annotated {
            if ev.iter().filter(|e| e.note.is_some_and(|r| r.index == *i)).count() > 1 {
                multi.push(*i);
            }
        }
        prop_assert_eq!(&multi, &c.report.repressed);
        // A too-short note was crowded: another candidate's onset lies
        // closer than P + max(G, L, Go) frames (it is never dropped for
        // nothing).
        // P = 3, G = 5, L = 1.
        let (press, gap, lead) = (3i64, 5i64, 1i64);
        let window = press + gap.max(lead).max(go);
        let onset = |i: usize| ((u128::from(fit.notes[i].start_us) * 60 + 500_000) / 1_000_000) as i64;
        for &t in &c.report.too_short {
            let crowded = fit.notes.iter().any(|o| o.index != t && (onset(o.index) - onset(t)).abs() < window);
            prop_assert!(crowded, "note {} dropped without a close neighbour", t);
        }
        // Every modifier change serves the next press, exactly L = 1 frame
        // later.
        for m in &mod_changes {
            let next = presses.iter().map(|p| p.0).find(|&on| on > *m);
            prop_assert_eq!(next, Some(m + 1), "lead");
        }
        let firsts: Vec<(usize, i64)> = {
            let mut v: Vec<(usize, i64)> = Vec::new();
            for e in ev {
                if let Some(r) = e.note && !v.iter().any(|x| x.0 == r.index) {
                    v.push((r.index, k(e.t_us)));
                }
            }
            v
        };
        for (i, t) in firsts {
            let n = &fit.notes[i];
            let onset = ((u128::from(n.start_us) * 60 + 500_000) / 1_000_000) as i64;
            prop_assert_eq!(t, onset, "onset never shifted");
        }
        prop_assert_eq!(c.report.played + c.report.too_short.len() + c.report.dropped + c.report.beyond_limit.len(), fit.notes.len());
    }
}

/// C.51 (Story 6.5): the song time 0 of a timeline is at
/// `round(modifier_lead_frames × 10^6 / frame_rate)` µs.
#[test]
fn c51_song_offset_us() {
    let p = oot();
    let lead = u64::from(p.timing.modifier_lead_frames);
    let fr = u64::from(p.frame_rate);
    assert_eq!(
        u64::from(ocb_core::pipeline::song_offset_us(&p)),
        (lead * 1_000_000 + fr / 2) / fr
    );
    let mut q = p.clone();
    q.frame_rate = 50;
    q.timing.modifier_lead_frames = 3;
    assert_eq!(ocb_core::pipeline::song_offset_us(&q), 60_000);
    q.frame_rate = 60;
    q.timing.modifier_lead_frames = 1;
    assert_eq!(ocb_core::pipeline::song_offset_us(&q), 16_667);
}

/// C.53 (Story 6.7, AC 4): the release gap between different buttons on
/// exact frames. No modifier change: released at `onset − Go`; with a
/// change: at `onset − max(Go, L)`, the modifier at `onset − L`. `Go = 0`
/// is the old shape (a press in the release frame).
#[test]
fn c53_gap_other_button_frames() {
    // A5 (A) then B5 (Y), same modifiers.
    let ay = frames(&[(81, 0, 50), (83, 20, 20)]);
    let ay_at = |go: u32, release: i64| {
        let mut v = vec![(0, BTN_A, HAT_NEUTRAL, STICK_CENTER)];
        if release < 20 {
            v.push((release, 0, HAT_NEUTRAL, STICK_CENTER));
        }
        v.push((20, BTN_Y, HAT_NEUTRAL, STICK_CENTER));
        v.push((40, 0, HAT_NEUTRAL, STICK_CENTER));
        assert_eq!(shape(&compile(&ay, &with_go(go)), 1), v, "Go = {go}");
    };
    ay_at(0, 20);
    ay_at(1, 19);
    ay_at(3, 17);
    // The bundled profile is Go = 1.
    assert_eq!(oot().timing.min_gap_other_button_frames, 1);
    assert_eq!(
        shape(&compile(&ay, &oot()), 1),
        shape(&compile(&ay, &with_go(1)), 1)
    );
    // A5 (A) then C#6 (X + D-down): a modifier change, L = 1.
    let ax = frames(&[(81, 0, 30), (85, 20, 10)]);
    let lead_only = vec![
        (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
        (19, 0, HAT_DOWN, STICK_CENTER),
        (20, BTN_X, HAT_DOWN, STICK_CENTER),
        (30, 0, HAT_NEUTRAL, STICK_CENTER),
    ];
    assert_eq!(shape(&compile(&ax, &with_go(0)), 1), lead_only);
    assert_eq!(shape(&compile(&ax, &with_go(1)), 1), lead_only);
    // Go = 3 > L: released 3 frames before, the D-pad still 1 before.
    assert_eq!(
        shape(&compile(&ax, &with_go(3)), 1),
        vec![
            (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (17, 0, HAT_NEUTRAL, STICK_CENTER),
            (19, 0, HAT_DOWN, STICK_CENTER),
            (20, BTN_X, HAT_DOWN, STICK_CENTER),
            (30, 0, HAT_NEUTRAL, STICK_CENTER),
        ]
    );
    // The same button keeps G = 5 whatever Go is.
    let aa = frames(&[(81, 0, 30), (81, 20, 10)]);
    for go in [0, 1, 7] {
        assert_eq!(shape(&compile(&aa, &with_go(go)), 1)[1].0, 15, "Go = {go}");
    }
    // The timing-aware fingering and the too-short rule use the same need:
    // A5 at frames 0 and 4 needs two A5 fingerings on different buttons
    // (need max(Go, L)); P + 1 = 4 fits at Go = 1, P + 2 = 5 does not at
    // Go = 2, so the earlier note is too short.
    let fast = frames(&[(81, 0, 4), (81, 4, 20)]);
    assert!(compile(&fast, &with_go(1)).report.too_short.is_empty());
    assert_eq!(compile(&fast, &with_go(2)).report.too_short, vec![0]);
}

/// (onset frame, release frame, button, onset µs) of each press.
fn presses(c: &Compiled) -> Vec<(i64, i64, u16, u32)> {
    let k = |t: u32| (0..400_000u64).find(|&k| f(k) == u64::from(t)).unwrap() as i64;
    let mut out = Vec::new();
    let mut open: Option<(i64, u16, u32)> = None;
    for e in &c.timeline.events {
        let b = e.state.buttons & NOTE_BUTTONS;
        match open {
            Some((t0, b0, us)) if b != b0 => {
                out.push((t0, k(e.t_us), b0, us));
                open = (b != 0).then_some((k(e.t_us), b, e.t_us));
            }
            None if b != 0 => open = Some((k(e.t_us), b, e.t_us)),
            _ => {}
        }
    }
    assert!(open.is_none());
    out
}

/// (from, to, released frames between, the second press's µs) of each
/// transition between two presses of different buttons.
fn other_button_transitions(c: &Compiled) -> Vec<(u16, u16, i64, u32)> {
    presses(c)
        .windows(2)
        .filter(|w| w[0].2 != w[1].2)
        .map(|w| (w[0].2, w[1].2, w[1].0 - w[0].1, w[1].3))
        .collect()
}

/// A fixture score compiled with the automatic shift (as the app does).
fn compile_score(file: &str, p: &Profile) -> (i8, Compiled) {
    let src = std::fs::read_to_string(file).unwrap();
    let parsed = text::parse(&src);
    assert_eq!(parsed.errors, vec![], "{file}");
    let fit = pipeline::fit(
        &pipeline::mono(&parsed.score.notes),
        &FitInput {
            score_transpose: parsed.score.transpose,
            manual: None,
        },
        p,
    );
    let shift = fit.auto_shift;
    (shift, pipeline::compile(&fit, p))
}

fn fixture(name: &str) -> String {
    fixtures().join(name).to_string_lossy().into_owned()
}

/// C.53 (AC 6): the DW-1 probe. At `Go = 0` its transitions are the DW-1
/// pattern (a note button pressed in another one's release frame); at the
/// bundled `Go = 1` each of them has exactly one all-released frame, and no
/// onset moves.
#[test]
fn c53_dw1_probe() {
    let file = fixture("dw1-probe.txt");
    let (shift0, old) = compile_score(&file, &with_go(0));
    let (shift1, new) = compile_score(&file, &oot());
    for (shift, c) in [(shift0, &old), (shift1, &new)] {
        assert_eq!(shift, 0);
        assert_eq!(c.report.played, 17);
        assert!(c.report.too_short.is_empty(), "{:?}", c.report);
        assert!(c.report.songs.is_empty(), "{:?}", c.report.songs);
    }
    // Part 1 at Go = 0: B5 is A + stick up, then G5 is R + stick up in
    // A's release frame (1.5167 s).
    let at = |c: &Compiled, t: u32| *c.timeline.events.iter().find(|e| e.t_us == t).unwrap();
    let ev = &old.timeline.events;
    let g5 = ev.iter().position(|e| e.t_us == 1_516_667).unwrap();
    assert_eq!(
        (ev[g5 - 1].state.buttons, ev[g5 - 1].state.ly),
        (BTN_A, 0x00)
    );
    assert_eq!((ev[g5].state.buttons, ev[g5].state.ly), (BTN_R, 0x00));
    assert_eq!(ev[g5].note.unwrap().pitch, 79);
    // Every direct swap at Go = 0, in order: part 1 (A → R + stick up,
    // A → Y), part 2 (A → Y, Y → A, A → Y, Y → R, R → A, A → R), and the
    // part-3 control's G5 → A5 (A + stick down → Y + stick down).
    let swaps: Vec<(u16, u16, u32)> = other_button_transitions(&old)
        .into_iter()
        .filter(|t| t.2 == 0)
        .map(|t| (t.0, t.1, t.3))
        .collect();
    assert_eq!(
        swaps,
        vec![
            (BTN_A, BTN_R, 1_516_667),
            (BTN_A, BTN_Y, 2_516_667),
            (BTN_A, BTN_Y, 5_516_667),
            (BTN_Y, BTN_A, 6_016_667),
            (BTN_A, BTN_Y, 6_516_667),
            (BTN_Y, BTN_R, 7_016_667),
            (BTN_R, BTN_A, 7_516_667),
            (BTN_A, BTN_R, 8_016_667),
            (BTN_A, BTN_Y, 14_016_667),
        ]
    );
    // Part 2's last A5 is Y + stick down after a 1-frame gap (a modifier
    // change), already at Go = 0.
    assert_eq!(
        (
            at(&old, 8_516_667).state.buttons,
            at(&old, 8_516_667).state.ly
        ),
        (BTN_Y, 0xFF)
    );
    // Go = 1: the same transitions, each with exactly one released frame;
    // no transition between different buttons has none.
    let gaps: Vec<(u16, u16, i64, u32)> = other_button_transitions(&new);
    for (a, b, t) in &swaps {
        let g = gaps.iter().find(|g| g.3 == *t).unwrap();
        assert_eq!((g.0, g.1, g.2), (*a, *b, 1), "at {t}");
    }
    assert!(gaps.iter().all(|g| g.2 >= 1), "{gaps:?}");
    // Onsets never move.
    let onsets = |c: &Compiled| -> Vec<u32> { presses(c).iter().map(|p| p.3).collect() };
    assert_eq!(onsets(&old), onsets(&new));
    assert_eq!(
        old.timeline.events.last().unwrap().t_us,
        new.timeline.events.last().unwrap().t_us
    );
}

/// C.53 (AC 6, A.1): the 1-minute reference piece: 99 notes, all 19
/// pitches, shift 0, no official song, nothing too short (at Go = 0 and at
/// the bundled Go = 1), against its committed timeline.
#[test]
fn c53_reference_1min_golden() {
    let file = fixture("reference-1min.txt");
    for p in [with_go(0), oot()] {
        let (shift, c) = compile_score(&file, &p);
        assert_eq!(shift, 0);
        assert_eq!(c.report.played, 99);
        assert!(c.report.too_short.is_empty(), "{:?}", c.report);
        assert!(c.report.songs.is_empty(), "{:?}", c.report.songs);
        assert_eq!(c.timeline.events.last().unwrap().t_us, 56_016_667);
    }
    let (_, c) = compile_score(&file, &oot());
    let mut seen: Vec<u8> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note.map(|r| r.pitch))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, (71..=89).collect::<Vec<u8>>(), "all 19 pitches");
    assert!(other_button_transitions(&c).iter().all(|g| g.2 >= 1));
    let csv = c.timeline.to_csv();
    let path = fixtures().join("reference-1min.timeline.csv");
    if std::env::var_os("OCB_WRITE_FIXTURES").is_some() {
        std::fs::write(&path, &csv).unwrap();
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        committed, csv,
        "the 1-minute reference timeline changed: review it, then OCB_WRITE_FIXTURES=1"
    );
}

/// C.53 (AC 4): `Go = 0` gives today's timeline byte for byte (the Story
/// 5.5 golden), and the golden has no direct swap, so `Go = 1` keeps it.
#[test]
fn c53_go_zero_is_the_old_timeline() {
    let committed = std::fs::read_to_string(fixtures().join("reference.timeline.csv"))
        .unwrap()
        .replace("\r\n", "\n");
    for go in [0, 1] {
        let (_, c) = compile_score(&fixture("reference.txt"), &with_go(go));
        assert_eq!(c.timeline.to_csv(), committed, "Go = {go}");
    }
}

/// C.53 (What must keep working): the four bundled examples play the same
/// number of notes at `Go = 1` as at `Go = 0`, and no onset moves.
#[test]
fn c53_bundled_examples_keep_their_notes() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples");
    for (name, notes) in [
        ("greensleeves.txt", 37),
        ("ode-to-joy.txt", 30),
        ("frere-jacques.txt", 32),
        ("twinkle-twinkle.txt", 42),
    ] {
        let file = dir.join(name).to_string_lossy().into_owned();
        let (_, old) = compile_score(&file, &with_go(0));
        let (_, new) = compile_score(&file, &oot());
        assert_eq!(old.report.played, notes, "{name}");
        assert_eq!(new.report.played, notes, "{name}");
        assert!(new.report.too_short.is_empty(), "{name}");
        let onsets = |c: &Compiled| -> Vec<u32> { presses(c).iter().map(|p| p.3).collect() };
        assert_eq!(onsets(&old), onsets(&new), "{name}");
        assert!(
            other_button_transitions(&new).iter().all(|g| g.2 >= 1),
            "{name}"
        );
    }
}
