//! Story 7.0 Part A: the committed DW-1 timelines are what the generator
//! writes, `ocb-dev` accepts them, and they stream what the app streams
//! (the issue #80 excerpt, 72 events). No hardware.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use ocb_core::protocol::State;
use ocb_core::protocol::consts::{BTN_A, BTN_R, BTN_X, BTN_Y, HAT_NEUTRAL, HAT_UP};
use ocb_dev::timeline;

fn gen_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn committed(name: &str) -> String {
    std::fs::read_to_string(gen_dir().join("../timelines").join(name))
        .unwrap_or_else(|e| panic!("read {name}: {e}"))
}

fn csv_names() -> Vec<String> {
    let mut v = Vec::new();
    for mlf in [1, 2] {
        for d in dw1_gen::OFFSETS_US {
            v.push(format!("greensleeves-mlf{mlf}-plus{:02}ms.csv", d / 1000));
        }
    }
    v.push("greensleeves-mlf1-cursor2990.csv".to_owned());
    v
}

/// 2.1: every committed file equals the generator's fresh output, and the
/// folder holds nothing else.
#[test]
fn dw1_committed_files_match_the_generator() {
    let source = dw1_gen::source_commit(&gen_dir().join("../../.."));
    let fresh = dw1_gen::outputs(&source);
    for (name, contents) in &fresh {
        assert_eq!(
            &committed(name),
            contents,
            "{name} differs from the generator: regenerate with `{}`",
            dw1_gen::GEN_COMMAND
        );
    }
    let mut on_disk: Vec<String> = std::fs::read_dir(gen_dir().join("../timelines"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort();
    let mut expected: Vec<String> = fresh.into_iter().map(|(n, _)| n).collect();
    expected.sort();
    assert_eq!(
        on_disk, expected,
        "timelines/ holds exactly the generated files"
    );
}

/// 2.2: every committed CSV parses with `ocb-dev` (allow-list, END last,
/// below 2^31) and its lead is 500 000 + δ; the rows are byte-identical to
/// `Timeline::to_csv()`.
#[test]
fn dw1_committed_csvs_parse_with_ocb_dev() {
    for name in csv_names() {
        let text = committed(&name);
        let t = timeline::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let delta = if name.contains("cursor") {
            0
        } else {
            let ms: u32 = name
                .split("-plus")
                .nth(1)
                .and_then(|s| s.strip_suffix("ms.csv"))
                .unwrap()
                .parse()
                .unwrap();
            ms * 1000
        };
        assert!(dw1_gen::OFFSETS_US.contains(&delta), "{name}");
        assert_eq!(t.lead_us, 500_000 + delta, "{name}: lead");
        assert_eq!(
            t.events.last().unwrap().1,
            timeline::neutral_end(),
            "{name}"
        );

        let compiled = if name.contains("cursor") {
            dw1_gen::compile_cursor(dw1_gen::CURSOR_FROM_US, 1).unwrap()
        } else if name.contains("mlf2") {
            dw1_gen::compile_full(2)
        } else {
            dw1_gen::compile_full(1)
        };
        let csv = compiled.timeline.to_csv();
        let rows = csv.split_once('\n').unwrap().1;
        assert!(
            text.ends_with(rows),
            "{name}: rows are not byte-identical to to_csv()"
        );
        assert_eq!(t.events, compiled.timeline.wire(), "{name}: events");
    }
}

const STICK_UP: u8 = 0x00;
const STICK_DOWN: u8 = 0xFF;
const CENTRE: u8 = 0x80;

fn state_at(events: &[(u32, State)], t_us: u32) -> State {
    events
        .iter()
        .find(|(t, _)| *t == t_us)
        .unwrap_or_else(|| panic!("no event at t_us {t_us}"))
        .1
}

/// 2.3: the `mlf1` timeline contains the issue #80 excerpt. The issue's
/// times are timeline `t_us` (µs from START, the profile's start lead not
/// included): START-relative they are 0.5 s later (5.0 to 7.0 s, the
/// "0:06" of the issue). Decoded from the bytes.
#[test]
fn dw1_mlf1_contains_the_issue_80_excerpt() {
    let t = timeline::parse(&committed("greensleeves-mlf1-plus00ms.csv")).unwrap();
    let ev = &t.events;
    // (t_us, buttons, hat, ly): what the issue lists, every row with lx centred.
    let expected: [(u32, u16, u8, u8); 8] = [
        (4_500_000, 0, HAT_NEUTRAL, STICK_UP), // X released, stick up
        (4_516_667, BTN_A, HAT_NEUTRAL, STICK_UP), // A + stick up: B5
        (5_016_667, BTN_R, HAT_NEUTRAL, STICK_UP), // R + stick up: G5, A released (swap)
        (5_750_000, 0, HAT_NEUTRAL, CENTRE),   // R released, stick centred
        (5_766_667, BTN_A, HAT_NEUTRAL, CENTRE), // A: A5
        (6_016_667, BTN_Y, HAT_NEUTRAL, CENTRE), // Y: B5, A released (swap)
        (6_500_000, 0, HAT_NEUTRAL, STICK_DOWN), // Y released, stick down
        (6_516_667, BTN_X, HAT_NEUTRAL, STICK_DOWN), // X + stick down: C6
    ];
    for (t_us, buttons, hat, ly) in expected {
        let s = state_at(ev, t_us);
        assert_eq!(
            (s.buttons, s.hat, s.lx, s.ly, s.rx, s.ry, s.flags),
            (buttons, hat, CENTRE, ly, CENTRE, CENTRE, 0),
            "event at t_us {t_us}"
        );
    }
    // The eight are consecutive: nothing else happens in between.
    let i = ev.iter().position(|(t, _)| *t == 4_500_000).unwrap();
    let times: Vec<u32> = ev[i..i + 8].iter().map(|(t, _)| *t).collect();
    assert_eq!(
        times,
        expected.iter().map(|e| e.0).collect::<Vec<_>>(),
        "the excerpt rows are consecutive"
    );
    // The same inputs 12 s later for the first six rows (16.5 to 18.0 s:
    // B5 G5 A5 B5 with both swaps). Not the last two: the issue says "the
    // same inputs", but the second phrase reaches C6 as Y + D-pad up (Y
    // released at 18.4333 s, D-pad up at 18.5000 s), not X + stick down.
    for &(t_us, buttons, hat, ly) in expected.iter().take(6) {
        let s = state_at(ev, t_us + 12_000_000);
        assert_eq!(
            (s.buttons, s.hat, s.ly),
            (buttons, hat, ly),
            "repeat at t_us {}",
            t_us + 12_000_000
        );
    }
    let c6 = state_at(ev, 18_516_667);
    assert_eq!(
        (c6.buttons, c6.hat, c6.ly),
        (BTN_Y, HAT_UP, CENTRE),
        "P2 C6"
    );
}

/// 2.4: the `mlf1` timeline has 72 events (the pre-fix count of H.50).
#[test]
fn dw1_mlf1_has_72_events() {
    let t = timeline::parse(&committed("greensleeves-mlf1-plus00ms.csv")).unwrap();
    assert_eq!(t.events.len(), 72);
}

/// 2.5: `mlf2` against `mlf1`. The song offset grows by one frame (the
/// lead offset is `modifier_lead_frames` frames), so in raw `t_us` every
/// press and release of `mlf2` is one frame later. In song time (`t_us`
/// minus `song_offset_us`) the presses are at the same times and only the
/// modifier-change rows move, one frame earlier. Same events, same states.
#[test]
fn dw1_mlf2_moves_only_the_modifier_lead_rows() {
    let c1 = dw1_gen::compile_full(1);
    let c2 = dw1_gen::compile_full(2);
    let off1 = ocb_core::pipeline::song_offset_us(&dw1_gen::profile(1));
    let off2 = ocb_core::pipeline::song_offset_us(&dw1_gen::profile(2));
    assert_eq!((off1, off2), (16_667, 33_333));
    let e1 = &c1.timeline.events;
    let e2 = &c2.timeline.events;
    assert_eq!(e1.len(), e2.len(), "same number of events");
    let mut moved = 0;
    let mut prev = ocb_core::protocol::NEUTRAL;
    for (a, b) in e1.iter().zip(e2) {
        assert_eq!(a.state, b.state, "same states in the same order");
        assert_eq!(a.note, b.note, "same presses");
        let s1 = i64::from(a.t_us) - i64::from(off1);
        let s2 = i64::from(b.t_us) - i64::from(off2);
        let modifier_change = a.state.hat != prev.hat || a.state.ly != prev.ly;
        let is_end = a.state.has_end();
        if modifier_change && !is_end {
            assert!(
                (s1 - s2 - 16_667).abs() <= 1,
                "modifier row at mlf1 t_us {} must move one frame earlier in song time",
                a.t_us
            );
            moved += 1;
        } else {
            assert!(
                (s1 - s2).abs() <= 1,
                "row at mlf1 t_us {} must keep its song time",
                a.t_us
            );
        }
        if a.note.is_some() {
            assert!(!modifier_change, "a press never changes a modifier");
        }
        prev = a.state;
    }
    assert!(moved > 0, "some modifier rows move");
}
