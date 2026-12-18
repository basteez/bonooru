//! The play as it happens (Story 6.5; UX-DR38, UX-DR44; E5-A4): the play
//! the app sent ([`PlayRun`]), its timeline time interpolated from the
//! worker's STATUS stamp ([`timeline_now`]), the song position for the
//! playhead ([`song_us`]) and what the controller holds at that time for the
//! live gamepad view ([`state_at`], [`pitch_at`], [`lit_controls`],
//! [`stick_values`]). Pure: no egui (G.52 checks the source).

use std::sync::Arc;

use ocb_core::pipeline::TimedState;
use ocb_core::protocol::consts::{
    HAT_DOWN, HAT_DOWN_LEFT, HAT_DOWN_RIGHT, HAT_LEFT, HAT_RIGHT, HAT_UP, HAT_UP_LEFT,
    HAT_UP_RIGHT, STICK_CENTER,
};
use ocb_core::protocol::{NEUTRAL, State};
use ocb_services::stream::PlayClock;

use crate::gamepad::{Control, Dir, Effect};
use crate::play::PlayFrom;

/// How long the playhead runs on from the last STATUS (µs): three STATUS
/// periods, the LEDs' staleness limit. A silent controller freezes the
/// playhead here; it never runs ahead of what the console receives.
pub const LIVE_HOLD_US: u64 = 150_000;

/// The live view's caption under the tab (mock direction 3).
pub const LIVE_CAPTION: &str = "Lights up with what the Switch receives.";
/// The start of the "Now:" line.
pub const NOW_PREFIX: &str = "Now: ";
/// The "Now:" line when nothing is pressed.
pub const NOW_NOTHING: &str = "\u{2013}";
/// The chip while the gamepad is a live view (`chip-locked`).
pub const CHIP_LOCKED: &str = "Locked \u{b7} live view";
/// The gear's description while a song plays (draft).
pub const SETTINGS_OFF_PLAYING: &str = "Settings are off while a song plays.";

/// Every fixed string of the live view (the banned-words check).
pub const COPY: [&str; 5] = [
    LIVE_CAPTION,
    NOW_PREFIX,
    NOW_NOTHING,
    CHIP_LOCKED,
    SETTINGS_OFF_PLAYING,
];

/// The play the app sent, as the live view needs it (Story 6.5 D2): built
/// when its `WorkerCommand::Play` was queued, dropped at idle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayRun {
    /// The id of its `WorkerCommand::Play` (the snapshot names the same).
    pub id: u64,
    /// Which Play.
    pub from: PlayFrom,
    /// Song µs at timeline time [`PlayRun::offset_us`].
    pub from_us: u64,
    /// The timeline's song-time offset (`pipeline::song_offset_us`).
    pub offset_us: u64,
    /// The timeline sent, with its notes.
    pub events: Arc<[TimedState]>,
    /// The timeline time last shown (held while no stamp can be used).
    pub held_t: u64,
    /// The timeline's START lead, µs (Story 6.7 D2: the end card's played
    /// duration is the worker's elapsed time minus it).
    pub lead_us: u32,
}

/// The play's timeline time now: 0 with no stamp or during the lead (the
/// stamp's `now_us` is 0); else the stamp's `now_us` plus the time since it
/// arrived — `snapshot_now_us − rx_us` on the worker clock, then
/// `ui_since_snapshot_us` on the UI clock — capped at [`LIVE_HOLD_US`].
#[must_use]
pub fn timeline_now(
    clock: Option<PlayClock>,
    snapshot_now_us: u64,
    ui_since_snapshot_us: u64,
) -> u64 {
    let Some(c) = clock else {
        return 0;
    };
    if c.now_us == 0 {
        return 0;
    }
    let elapsed = snapshot_now_us
        .saturating_sub(c.rx_us)
        .saturating_add(ui_since_snapshot_us)
        .min(LIVE_HOLD_US);
    u64::from(c.now_us).saturating_add(elapsed)
}

/// The song position at timeline time `t`: `from_us + max(0, t − offset)`,
/// at most `end_us`.
#[must_use]
pub fn song_us(run: &PlayRun, t: u64, end_us: u64) -> u64 {
    run.from_us
        .saturating_add(t.saturating_sub(run.offset_us))
        .min(end_us)
}

/// The index of the last event at or before `t` (`None` before the first,
/// and for `t` = 0: nothing is applied before t0).
fn index_at(events: &[TimedState], t: u64) -> Option<usize> {
    if t == 0 {
        return None;
    }
    let n = events.partition_point(|e| u64::from(e.t_us) <= t);
    n.checked_sub(1)
}

/// What the controller holds at timeline time `t` (AD-15: the timeline is
/// the contract): the state of the last event at or before `t`; NEUTRAL
/// before the first, at 0 (the lead) and from the END event on.
#[must_use]
pub fn state_at(events: &[TimedState], t: u64) -> State {
    match index_at(events, t).and_then(|i| events.get(i)) {
        Some(e) if !e.state.has_end() => e.state,
        _ => NEUTRAL,
    }
}

/// The pitch being played at `t`: the note of the last pressing event at or
/// before `t`, while the state at `t` still holds a button (`None` between
/// notes and while only a modifier leads the next note).
#[must_use]
pub fn pitch_at(events: &[TimedState], t: u64) -> Option<u8> {
    if state_at(events, t).buttons == 0 {
        return None;
    }
    let i = index_at(events, t)?;
    events
        .get(..=i)?
        .iter()
        .rev()
        .find_map(|e| e.note)
        .map(|n| n.pitch)
}

/// The hat value's directions.
fn hat_dirs(hat: u8) -> &'static [Dir] {
    match hat {
        HAT_UP => &[Dir::Up],
        HAT_UP_RIGHT => &[Dir::Up, Dir::Right],
        HAT_RIGHT => &[Dir::Right],
        HAT_DOWN_RIGHT => &[Dir::Down, Dir::Right],
        HAT_DOWN => &[Dir::Down],
        HAT_DOWN_LEFT => &[Dir::Down, Dir::Left],
        HAT_LEFT => &[Dir::Left],
        HAT_UP_LEFT => &[Dir::Up, Dir::Left],
        _ => &[],
    }
}

/// Whether `state` presses `c`.
#[must_use]
pub fn presses(state: &State, c: Control) -> bool {
    match c.effect() {
        Effect::Button(b) => state.buttons & b != 0,
        Effect::Dpad(d) => hat_dirs(state.hat).contains(&d),
    }
}

/// The controls `state` presses, as bits of their index in
/// [`Control::ALL`] (the bit order of `ui::gamepad::control_bit`).
#[must_use]
pub fn lit_controls(state: &State) -> u32 {
    Control::ALL
        .iter()
        .enumerate()
        .filter(|(_, c)| presses(state, **c))
        .fold(0, |m, (i, _)| m | (1 << i))
}

/// The two sticks' values (left, right).
#[must_use]
pub fn stick_values(state: &State) -> [(u8, u8); 2] {
    [(state.lx, state.ly), (state.rx, state.ry)]
}

/// Whether a stick value is off centre (drawn lit).
#[must_use]
pub fn stick_lit(v: (u8, u8)) -> bool {
    v != (STICK_CENTER, STICK_CENTER)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use ocb_core::pipeline::NoteRef;
    use ocb_core::profile::{Button, Dpad, Fingering, StickDir};
    use ocb_core::protocol::consts::{BTN_A, BTN_X, BTN_Y, HAT_NEUTRAL, STATE_FLAG_END};

    fn note(pitch: u8) -> NoteRef {
        NoteRef {
            index: 0,
            pitch,
            fingering: Fingering {
                button: Button::Y,
                dpad: Dpad::Up,
                stick: StickDir::None,
                pitch,
                chart: true,
            },
        }
    }

    fn st(buttons: u16, hat: u8) -> State {
        State {
            buttons,
            hat,
            ..NEUTRAL
        }
    }

    /// A modifier lead at 100 ms, Y + D↑ (C5 = 72) at 116 667, release at
    /// 300 000 (D↑ kept), a sustain re-press at 350 000, END at 500 000.
    fn events() -> Vec<TimedState> {
        vec![
            TimedState {
                t_us: 100_000,
                state: st(0, HAT_UP),
                note: None,
            },
            TimedState {
                t_us: 116_667,
                state: st(BTN_Y, HAT_UP),
                note: Some(note(72)),
            },
            TimedState {
                t_us: 300_000,
                state: st(0, HAT_UP),
                note: None,
            },
            TimedState {
                t_us: 350_000,
                state: st(BTN_Y, HAT_UP),
                note: Some(note(72)),
            },
            TimedState {
                t_us: 500_000,
                state: State {
                    flags: STATE_FLAG_END,
                    ..NEUTRAL
                },
                note: None,
            },
        ]
    }

    #[test]
    fn g52_timeline_now() {
        assert_eq!(timeline_now(None, 1_000, 5), 0, "no stamp");
        let lead = PlayClock {
            now_us: 0,
            rx_us: 900,
        };
        assert_eq!(timeline_now(Some(lead), 1_000, 5_000), 0, "the lead");
        let c = PlayClock {
            now_us: 40_000,
            rx_us: 1_000,
        };
        assert_eq!(timeline_now(Some(c), 1_000, 0), 40_000);
        assert_eq!(timeline_now(Some(c), 11_000, 0), 50_000, "worker age");
        assert_eq!(timeline_now(Some(c), 11_000, 20_000), 70_000, "+ UI time");
        assert_eq!(
            timeline_now(Some(c), 11_000, 139_999),
            40_000 + 149_999,
            "under the cap"
        );
        assert_eq!(
            timeline_now(Some(c), 11_000, 10_000_000),
            40_000 + LIVE_HOLD_US,
            "capped"
        );
        assert_eq!(
            timeline_now(Some(c), 0, 0),
            40_000,
            "a snapshot older than the stamp adds nothing"
        );
    }

    #[test]
    fn g52_song_us() {
        let run = PlayRun {
            id: 1,
            from: PlayFrom::Cursor,
            from_us: 2_000_000,
            offset_us: 16_667,
            events: Arc::from(events()),
            held_t: 0,
            lead_us: 500_000,
        };
        assert_eq!(song_us(&run, 0, u64::MAX), 2_000_000);
        assert_eq!(
            song_us(&run, 10_000, u64::MAX),
            2_000_000,
            "before the offset"
        );
        assert_eq!(song_us(&run, 16_667, u64::MAX), 2_000_000);
        assert_eq!(song_us(&run, 116_667, u64::MAX), 2_100_000);
        assert_eq!(song_us(&run, 9_000_000, 3_000_000), 3_000_000, "clamped");
    }

    #[test]
    fn g52_state_and_pitch_at() {
        let e = events();
        assert_eq!(state_at(&e, 0), NEUTRAL, "the lead");
        assert_eq!(state_at(&e, 99_999), NEUTRAL, "before the first");
        assert_eq!(state_at(&e, 100_000), st(0, HAT_UP), "exactly at t");
        assert_eq!(pitch_at(&e, 100_000), None, "only the modifier leads");
        assert_eq!(state_at(&e, 116_666), st(0, HAT_UP));
        assert_eq!(state_at(&e, 116_667), st(BTN_Y, HAT_UP));
        assert_eq!(pitch_at(&e, 116_667), Some(72));
        assert_eq!(pitch_at(&e, 299_999), Some(72), "held");
        assert_eq!(pitch_at(&e, 300_000), None, "released");
        assert_eq!(pitch_at(&e, 360_000), Some(72), "a sustain re-press");
        assert_eq!(state_at(&e, 500_000), NEUTRAL, "END is neutral");
        assert_eq!(pitch_at(&e, 600_000), None);
        assert_eq!(state_at(&[], 1_000), NEUTRAL);
    }

    #[test]
    fn g52_lit_controls_and_sticks() {
        let bit = |c: Control| 1u32 << Control::ALL.iter().position(|k| *k == c).unwrap();
        assert_eq!(lit_controls(&NEUTRAL), 0);
        assert_eq!(
            lit_controls(&st(BTN_Y, HAT_UP)),
            bit(Control::Y) | bit(Control::DUp)
        );
        assert_eq!(
            lit_controls(&st(BTN_A | BTN_X, HAT_NEUTRAL)),
            bit(Control::A) | bit(Control::X)
        );
        for c in Control::ALL {
            if let Effect::Button(b) = c.effect() {
                assert_eq!(lit_controls(&st(b, HAT_NEUTRAL)), bit(c), "{c:?}");
            }
        }
        let arms = [
            (HAT_UP, vec![Control::DUp]),
            (HAT_UP_RIGHT, vec![Control::DUp, Control::DRight]),
            (HAT_RIGHT, vec![Control::DRight]),
            (HAT_DOWN_RIGHT, vec![Control::DDown, Control::DRight]),
            (HAT_DOWN, vec![Control::DDown]),
            (HAT_DOWN_LEFT, vec![Control::DDown, Control::DLeft]),
            (HAT_LEFT, vec![Control::DLeft]),
            (HAT_UP_LEFT, vec![Control::DUp, Control::DLeft]),
            (HAT_NEUTRAL, vec![]),
            (9, vec![]),
        ];
        for (hat, lit) in arms {
            let want = lit.iter().fold(0, |m, c| m | bit(*c));
            assert_eq!(lit_controls(&st(0, hat)), want, "hat {hat}");
        }
        let s = State {
            ly: 0x00,
            ..NEUTRAL
        };
        assert_eq!(stick_values(&s), [(0x80, 0x00), (0x80, 0x80)]);
        assert!(stick_lit(stick_values(&s)[0]));
        assert!(!stick_lit(stick_values(&s)[1]));
    }

    #[test]
    fn g52_live_rs_is_pure() {
        let src = include_str!("live.rs");
        let code: String = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [["use eg", "ui"].concat(), ["eg", "ui::"].concat()] {
            assert!(!code.contains(&needle), "live.rs must stay pure: {needle}");
        }
    }
}
