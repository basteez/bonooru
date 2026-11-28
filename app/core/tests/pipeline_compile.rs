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
    // Onsets are rounded to the nearest frame: 24 999 µs is frame 1 (16 667),
    // 25 001 µs is frame 2 (33 333).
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
    let p = oot(); // P 3, G 5, L 1, S 360
    // Different buttons, same modifiers (A5 then B5 = Y): need 0, the
    // earlier note is cut at the next onset; never two buttons together.
    let c = compile(&frames(&[(81, 0, 50), (83, 20, 20)]), &p);
    assert_eq!(
        shape(&c, 1),
        vec![
            (0, BTN_A, HAT_NEUTRAL, STICK_CENTER),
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
    // L = 1.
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
    // Too short: a 2-frame note can not get P = 3 before a same-button
    // note 4 frames later (needs 5): it is not played; the report says so.
    let c = compile(&frames(&[(81, 0, 2), (81, 4, 20)]), &p);
    assert_eq!(c.report.too_short, vec![0]);
    assert_eq!(c.report.played, 1);
    assert_eq!(
        shape(&c, 1),
        vec![
            (4, BTN_A, HAT_NEUTRAL, STICK_CENTER),
            (24, 0, HAT_NEUTRAL, STICK_CENTER)
        ]
    );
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
    fn c35_properties(raw in prop::collection::vec((71u8..=89, 1u64..30, 1u64..500), 0..40)) {
        let p = oot();
        let mut on = 0u64;
        let mut notes = Vec::new();
        for (pitch, gap, len) in raw {
            on += gap;
            notes.push((pitch, on, len));
        }
        let fit = pipeline::fit(&pipeline::mono(&frames(&notes)), &FitInput { score_transpose: 0, manual: Some(0) }, &p);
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
            }
            prop_assert!(w[1].0 >= w[0].1, "one note button at a time");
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
        prop_assert_eq!(c.report.played + c.report.too_short.len() + c.report.dropped, fit.notes.len());
    }
}
