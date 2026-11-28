//! Fingering (Story 5.5, FR-05): the minimum-cost sequence of fingerings
//! over a line of pitches (Viterbi / dynamic programming with the profile's
//! `[cost]` weights). A node costs `non_natural` when its fingering is not a
//! chart one; a transition costs `dpad_change`, `stick_change` (plus
//! `stick_through_centre` from up to down or back) and
//! `same_button_retrigger`. Ties go to the earliest fingering in profile
//! order. A transition that cannot be timed (the onsets are closer than
//! the minimum press plus the release gap it needs) is infinitely
//! expensive (review 2026-11-28), so a fast repeated note takes an
//! alternative fingering instead of being dropped as too short.

use crate::profile::{Fingering, Profile, StickDir};

fn node_cost(f: &Fingering, p: &Profile) -> f64 {
    if f.chart { 0.0 } else { p.cost.non_natural }
}

fn transition_cost(a: &Fingering, b: &Fingering, p: &Profile) -> f64 {
    let mut c = 0.0;
    if a.dpad != b.dpad {
        c += p.cost.dpad_change;
    }
    if a.stick != b.stick {
        c += p.cost.stick_change;
        let through = matches!(
            (a.stick, b.stick),
            (StickDir::Up, StickDir::Down) | (StickDir::Down, StickDir::Up)
        );
        if through {
            c += p.cost.stick_through_centre;
        }
    }
    if a.button == b.button {
        c += p.cost.same_button_retrigger;
    }
    c
}

/// What the path needs from the timing rules: each note's onset frame, the
/// minimum press and the release gap a transition needs.
pub(crate) struct Timing<'a> {
    pub onsets: &'a [i64],
    pub press: i64,
    pub need: &'a dyn Fn(&Fingering, &Fingering) -> i64,
}

/// The cheapest fingering for each pitch of `pitches`, or `None` if a pitch
/// has no fingering (impossible for a validated profile and a fitted line:
/// the profile covers every pitch of its range). With `timing`, a
/// transition whose onsets are closer than `press + need` costs infinity.
#[must_use]
pub(crate) fn path(
    pitches: &[u8],
    p: &Profile,
    timing: Option<&Timing<'_>>,
) -> Option<Vec<Fingering>> {
    let mut layers: Vec<Vec<Fingering>> = Vec::with_capacity(pitches.len());
    for &pitch in pitches {
        let options: Vec<Fingering> = p.fingerings_for(pitch).copied().collect();
        if options.is_empty() {
            return None;
        }
        layers.push(options);
    }
    // cost[j] and back[i][j]: the best total ending in option j of layer i.
    let mut cost: Vec<f64> = Vec::new();
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(layers.len());
    for (i, layer) in layers.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|k| layers.get(k));
        let mut next_cost = Vec::with_capacity(layer.len());
        let mut next_back = Vec::with_capacity(layer.len());
        for f in layer {
            let here = node_cost(f, p);
            match prev {
                None => {
                    next_cost.push(here);
                    next_back.push(0);
                }
                Some(prev_layer) => {
                    let gap = timing.and_then(|t| {
                        let a = t.onsets.get(i.checked_sub(1)?)?;
                        let b = t.onsets.get(i)?;
                        Some((b - a, t))
                    });
                    let mut best: Option<(f64, usize)> = None;
                    for (k, (g, c)) in prev_layer.iter().zip(&cost).enumerate() {
                        let fits = gap.is_none_or(|(d, t)| d >= t.press + (t.need)(g, f));
                        let step = if fits {
                            transition_cost(g, f, p)
                        } else {
                            f64::INFINITY
                        };
                        let total = c + step;
                        // Strictly better only: ties keep the earliest.
                        if best.is_none_or(|(b, _)| total < b) {
                            best = Some((total, k));
                        }
                    }
                    let (b, k) = best.unwrap_or((0.0, 0));
                    next_cost.push(b + here);
                    next_back.push(k);
                }
            }
        }
        cost = next_cost;
        back.push(next_back);
    }
    // The cheapest end, earliest on a tie, then walk back.
    let mut j = 0usize;
    let mut best = f64::INFINITY;
    for (k, c) in cost.iter().enumerate() {
        if *c < best {
            best = *c;
            j = k;
        }
    }
    let mut chosen = vec![None; layers.len()];
    for i in (0..layers.len()).rev() {
        let f = layers.get(i).and_then(|l| l.get(j)).copied();
        if let Some(slot) = chosen.get_mut(i) {
            *slot = f;
        }
        j = back.get(i).and_then(|b| b.get(j)).copied().unwrap_or(0);
    }
    chosen.into_iter().collect()
}
