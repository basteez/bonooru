---
baseline_commit: d6873f5
---

# Story 5.9: Fit proposal and official-song group in the Roll

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want out-of-range notes and official-song sequences visible in the Roll,
so that I see exactly what the app changed or warns about.

Source: `epics.md` › Story 5.9 (UX-DR23, UX-DR24, UX-DR31; OQ-14); `DESIGN.md:720` (dimmed out-of-range zone), `DESIGN.md:722` (official-song group), `DESIGN.md:625, 629` (the out-of-range grey and ember rules), `DESIGN.md:663–665` (internals, vertical fit); the tokens `out-of-range-zone`, `ghost-note`, `fold-target`, `official-song-group`, `official-song-label`, `out-of-range-zone-height`, `out-of-range-zone-collapsed`, `note-label`. Mocks:
- `mockups/directions-oot-2026-11-20.html` direction 3 (the ghost fold and the "Triggers Song of Storms" group);
- `mockups/key-editor-staff.html` (the ghost G5 folding to G4, and the empty zone collapsed).

Both mocks use the old chart names, one octave below the sounding pitch the app uses. Behaviour is in `EXPERIENCE.md:169, 176, 486` (OQ-14 is item 13 there).

**This story has an owner decision (OQ-14) and a manual part.** The manual part is an eye check on the Mac with a test score that has out-of-range notes and an official song. Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **Out-of-range zones (UX-DR23, DESIGN.md:720).**
   - **Placement:** one zone above the F6 lane and one below the B4 lane, part of the scrolling lane area. Each zone spans the header column and the lanes.
   - **Look:**
     - Fill `out-of-range-zone`.
     - A 1 pt dashed `parchment-grid` divider on the side that touches the lanes.
     - The label "above F6" or "below B4" in the header column, `lane-fingering` style (10.5 pt) in `out-of-range-ink`, 8 pt in and vertically centred. The label is shown only when the zone is open.
   - **Height:** 30 pt (`out-of-range-zone-height`) when it holds at least one ghost, else 6 pt (`out-of-range-zone-collapsed`).
   - **Labels follow the profile:** the zone names come from `range.high` and `range.low`, so a different profile renames them.
2. **Ghost notes, fold targets, leaders and labels (UX-DR23).** Every fit note whose shifted pitch lies outside the range is drawn as follows.
   - **Ghost** (`ghost-note`), in its zone at the note's time:
     - fill `out-of-range-note`, 1 pt dashed `out-of-range-ink` outline (dash 2/2), `rounded.sm`;
     - 16 pt high, placed 7 pt below the top zone's top. In the bottom zone, 7 pt above the zone's bottom;
     - inset 1 pt at each end, like a bar.
   - **Fold target** (`fold-target`), for `FitStatus::Folded { target }`:
     - a dashed outline (dash 3/2) with no fill in the target lane, at the same x and width as the ghost;
     - the same vertical inset as a bar (3 pt).
     - A folded note is drawn **only** as ghost plus target, not as a solid bar.
   - **Leader**: a dashed line (dash 2/3, `out-of-range-ink` at 70 %) from the ghost's centre-bottom (top zone) or centre-top (bottom zone) to the target's nearest edge, on the ghost's centre x.
   - **Label**: 5 pt right of the ghost, vertically centred on it, in 11 pt / 600 `out-of-range-ink` (D3):
     - folded: "G6 · out of range — proposed: fold to G5";
     - dropped (no target): "G6 · out of range — dropped". This cannot happen with the bundled 18-semitone range, but it can with a profile of under 12.
     - A label that would start before the previous label in the same zone ends plus 12 pt is skipped (D4), so close ghosts never overprint.
   - **Names:** the ghost's name is its shifted pitch, the target's its target pitch, both from `roll::name_text` with ♯ painted. A shifted pitch outside 0–127 shows as "out of range" with no note name (D5).
3. **Lane fit with zones (DESIGN.md:663–665).**
   - The lane height is `clamp(floor((area − top zone − bottom zone) / 19), 18, 21)`.
   - Zones and lanes scroll together when they overflow: the scroll range becomes `zones + 19 × lane − area`.
   - The ruler stays pinned.
4. **Official-song group (UX-DR24, DESIGN.md:722).** Every `SongHit` in `compiled.report.songs` is drawn:
   - **Group rect:**
     - the union of its notes' bars, inflated 5 pt left and right and 7 pt up and down (D6);
     - fill `ember-wash`, a 1.6 pt dashed `ember` outline (dash 5/3), `rounded.lg` (8 pt).
   - **Note fill:** the notes in the group fill `ember` and keep the bar's ink border.
   - **Label tab** (`official-song-label`):
     - "Triggers <title>" in `note-label` (11.5 pt / 700), `on-ember` text on an `ember` fill, `rounded.sm`;
     - 18 pt high, padding 7 pt, sitting 1 pt above the group's top-left;
     - placed under the group's bottom-left when above would cross the top of the lane area (D7).
   - **Details:**
     - A hit's indexes can repeat (Story 5.6: a long note's re-press). Each note counts once.
     - A hit note that was folded is part of the group at its target lane; its fold target fills ember.
   - **Drawing order:** the groups go under the bars and over the lanes and grid. The tabs go over the bars.
5. **The summary (AC 7 of 5.8, extended).** The Canvas name appends the counts that are not zero, in plain words: ", N out of range" (folded plus dropped) and ", N official-song sequences" (or "sequence"). Example: "Roll view, 42 notes, B4 to F6, 2 out of range, 1 official-song sequence".
   - "N notes" counts every played note: in-range bars plus fold targets.
   - The range covers the played pitches.
6. **Fit proposal semantics (UX-DR31, OQ-14).** The owner's decision (asked at create-story, recorded in `EXPERIENCE.md` item 13 and in this story's Dev Notes D1):
   - **If "Play accepts the proposal only":** no buttons. EXPERIENCE.md:169 drops the "[ASSUMPTION]" and the "may live next to the fit summary" clause. Per-note "Reset to proposal" stays with the Epic 9 context menu.
   - **If buttons:** "Accept all" and "Reset to proposal" sit next to the fit summary (Story 5.10's place in the song panel) and are added there.
7. **Performance.** Ghosts are culled by the same binary-search window as bars, with their own sorted list and longest note. Groups are few, so they are drawn whole and clipped. G.31b's 2,000-note frame time stays near 5.8's (no gate in CI; measured once, D8).
8. **Unchanged.**
   - Story 5.8's header, gestures, cursor, Canvas node (not focusable) and Tab order.
   - Bars of in-range, non-hit notes keep the `note` fill.
   - The empty state, banner and drop outline behave as before.
   - The fixed line heights hold at ppp 1–2 (G.1).
9. **Tests:**
   - **C.39** (pure, in `ui::roll`):
     - ghosts and zones from a fit (which zone, folded vs dropped, the label text, shifted outside 0–127);
     - zone heights open and collapsed;
     - the lane height with zones and the scroll range;
     - group membership (repeats counted once, folded members);
     - the group rect padding;
     - the label-skip rule;
     - the tab placement rule;
     - the extended summary.
   - **G.32** (harness): a song built from a text score with notes out of range and an official song.
     - zones (30 pt open, 6 pt collapsed, labels, divider);
     - ghost, target, leader and label rects and styles;
     - no solid bar for a folded note;
     - group rect, ember fills and tab text;
     - clipping;
     - the summary node;
     - fixed heights for the zone label, the ghost label and the tab.
   - **G.31b** gains a ghost-heavy case in `g31b_counted_draws` (ghosts culled by count).
   - Each new or changed test has a red proof (E4-A3), and the anti-flake rules apply (E4-A4).
10. **Manual (owner; H.39).** macOS release build, with a test score Claude writes to the scratchpad: out-of-range notes above and below, plus Zelda's Lullaby.
    - Eye check of the zones, ghosts, fold targets, leaders, labels, the ember group and its tab against the mocks.
    - Pan and zoom still work.
    - Then an example with no out-of-range notes: both zones collapse to thin strips.

    No Linux step: nothing OS-specific changes.
11. **Docs:**
    - `docs/test-plan.md` gets C.39, G.32 and H.39.
    - `EXPERIENCE.md` records OQ-14 resolved (item 13 and line 169), plus D3–D7 where they change what is seen.
    - `DESIGN.md` gets one draft line for the measured sizes (ghost 16 pt and inset, label offset, leader end, group padding, tab size and placement).
    - The `app/README.md` `ui::roll` line mentions the zones and groups.

## Dev Notes

### Decisions

- **D1 OQ-14 (owner, 2026-11-29): Play accepts the proposal; no "Accept all" or "Reset to proposal" buttons.** Until Epic 9 no note can be edited, so buttons would have nothing to accept or reset. Per-note "Reset to proposal" arrives with the Epic 9 context menu (EXPERIENCE.md:176). Task 6 is docs only: EXPERIENCE.md item 13 is resolved, and line 169 drops its two "[ASSUMPTION]" marks and the buttons clause.
- **D2 What a folded note is drawn as.** DESIGN.md:720 draws the proposal as ghost plus fold target. Story 5.8 drew folded notes as solid bars at their target. From here on a folded note is ghost + dashed target + leader + label, and only in-range notes are solid bars. The timeline still plays the target (the proposal is the default, UX-DR31).
- **D3 Ghost label style.** DESIGN.md:720 says "11 px semibold `out-of-range-ink`". The mock uses `.lbl2` at 11 px / 600. A new `TypeStyle` `GHOST_LABEL` (11/600) has no DESIGN.md typography token, like 5.8's `SEGMENT`.
- **D4 Label crowding.** One label per ghost, as in the mock. In a zone a label is skipped when it would overlap the previous drawn label plus a 12 pt gap; the ghost and its target are still drawn. The skipped labels' facts are still in the summary count.
- **D5 Names off the MIDI scale.** `FitNote.shifted` is an `i16` and may leave 0–127 (written plus transpose plus shift). Such a ghost's label reads "out of range — dropped" with no note name. `roll::name_text` takes a `u8`, so it is never called with a clamped value that would lie.
- **D6 Group padding.** Measured from direction 3: the group rect is the notes' union plus 5 pt left, 4 pt right and 7 pt up and down. 5/5/7/7 is used for symmetry.
- **D7 Tab placement.** The mock puts the tab above the group (1 pt gap, 18 pt high). A group whose top is in the F6 lane would push the tab over the top zone or the ruler, so then it goes 1 pt under the group's bottom-left.
- **D8 Performance check.** Ghosts double the per-frame bar work at worst. The G.31b release measurement is run once with a ghost-heavy synthetic (half the notes out of range) and recorded. CI asserts counts only.

### Where things go

- `app/gui/src/ui/roll.rs`:
  - `RollSong` gains `ghosts: Ghosts` (sorted by start; zone, shifted, target lane, the label text), `groups: Vec<Group>` (title, member bar indexes, the union in time and lanes) and the open/closed state of each zone.
  - `Bar` gains `kind: Solid | Target` and `ember: bool`.
  - `layout` takes the two zone heights, and `lane_height` takes the area minus the zones.
  - Painting order: zones → lanes → grid → groups (wash + outline) → bars and targets → ghosts → leaders → labels → tabs → headers (plus the zone labels in the header column) → ruler → playhead.
- `app/gui/src/ui/theme.rs`: components `out_of_range_zone`, `ghost_note` (height 16, top 7, dash 2/2, label gap 5, label skip gap 12), `fold_target` (dash 3/2), `leader` (dash 2/3, opacity 0.7), `official_song_group` (stroke 1.6, dash 5/3, pad 5/7, radius LG) and `official_song_label` (height 18, padding 7, gap 1); `TypeStyle` `GHOST_LABEL` 11/600. G.3 checks the DESIGN.md-backed fields.
- Dashed rects and lines: reuse `paint::paint_dashed_rect` (5.7's drop zone) and add `paint::dashed_line` only if no such helper exists yet (check `paint.rs` first).
- Tests: `app/gui/tests/roll_model.rs` (C.39 cases added), `app/gui/tests/roll_fit_ui.rs` (G.32, new), `roll_perf.rs` (G.31b ghost case).

### Existing code to reuse (read before writing)

- `ocb_core::pipeline::{Fit, FitNote, FitStatus}`: `FitNote.shifted: i16`, `pitch: Option<u8>`, `status: InRange | Folded { target } | Dropped`, and `index` (the fit-line index, which `SongHit.notes` refers to).
- `CompileReport.songs: Vec<SongHit { title, notes: Vec<usize> }>`.
- 5.8's `roll.rs`: `bars`, `visible`, `layout`, `paint_roll`, `name_text`/`name_pieces`, `paint_pieces`, `summary`, `RollSong::new`. Extend these and do not fork them. The C.38 tests must stay green (update the summary cases deliberately).
- `paint::paint_dashed_rect`, `paint::stroke`, `paint::fill_convex` (G.11: no raw filled paths outside `paint.rs`).
- Song fixtures: build text scores in tests (syntax in `app/examples/*.txt`: `tempo N`, then `C4/4 D4/8 …`). For an official song, use the profile's `[[songs]]` pitches, e.g. Zelda's Lullaby `[83, 86, 81, 83, 86, 81]` = B5 D6 A5 B5 D6 A5. Write them as sounding pitches with `transpose` 0, and keep the whole line in range so the auto shift is 0.
- For out-of-range notes: the auto shift maximises the notes in range, so a line wider than 18 semitones always leaves some out. For example, a run from G4 to C7, or two far-apart clusters, gives folded notes above and below.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 zones | G.32: zone rects 30/6 pt, fill, label text and position, divider dash; C.39 heights |
| 2 ghosts | G.32: ghost/target/leader/label rects and styles for a known fit; no `note`-filled rect at a folded note; C.39 label texts, skip rule, off-scale names |
| 3 fit | C.39 lane height with zones and the scroll range; G.32 at a short window |
| 4 group | G.32: group rect = union + padding, dashed ember outline, ember fills only on members, tab text and place; C.39 membership with repeats and folds, tab placement |
| 5 summary | C.39 strings; G.32 the Canvas name |
| 6 OQ-14 | the owner's answer recorded in EXPERIENCE.md and D1; if buttons, a G-test for them |
| 7 perf | G.31b ghost case (counts); the release measurement in the Debug Log and H.39 |
| 8 unchanged | C.38, G.30, G.31, G.28, G.29 green |
| 10 manual | H.39 with the owner |

### Anti-flake (E4-A4)

The G.32 harness tests are pure UI, with no threads. G.31 and G.29 keep their bounded log waits. No wall-clock assertion is made.

### E4-A5 and E4-A6

- No release or STOP logic is involved.
- No new dependency.

### Previous story intelligence (5.8)

- The kittest UI harness adds an 8 pt margin. Take the content rect from `ui.max_rect()` inside the closure (the `Drawn` pattern in `roll_ui.rs`), not from `ctx.content_rect()`.
- egui maps `WidgetInfo.selected` to AccessKit `toggled`.
- `Sense::CLICK | Sense::DRAG` keeps the canvas unfocusable.
- AccessKit names: plain words, no ♯ (`symbols::has_glyph`). The ghost and target names inside the summary use `spoken_name`.
- `cargo fmt` reflows code, so red-proof patterns must be copied from the formatted source.
- The Roll's length is the later of the timeline's end and the last bar's (review 2026-11-29). Ghosts' ends count too.
- At the minimum window the 19 lanes fit at 21 pt. With two open zones (+60 pt) they may now shrink to 20 or 19 pt, which G.32 checks.

### Deferred, not in this story

- Selecting ghosts, the context menu and "Reset to proposal" per note (Epic 9).
- Transpose and the fit summary text (5.10).
- The official-song warning row in the song panel (5.10).
- The beat grid on non-integer tempos (`TempoMark.bpm` is a whole number in core).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure), `ocb-services`, `ocb-app` (egui 0.37, kittest).
- Clippy denies unwrap/expect/panic/indexing in library code.
- G.13 scan; tests never call `App::new(`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the `bmad-*`/`gds-*` skills. Song screenshots never go on GitHub.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.9; UX-DR23, UX-DR24, UX-DR31; OQ-14]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md:200–201, 317–340, 625, 629, 663–665, 681, 720–724]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:169, 176, 486]
- [Source: mockups/directions-oot-2026-11-20.html direction 3; mockups/key-editor-staff.html]
- [Source: app/core/src/pipeline/fit.rs, timing.rs; app/gui/src/ui/roll.rs (Story 5.8)]

## Tasks / Subtasks

- [x] Task 1: C.39 pure model: ghosts, zones, groups, labels, summary (red first; C.38 kept green)
- [x] Task 2: theme components, `GHOST_LABEL`, G.3 extended
- [x] Task 3: zones and lane fit with zones, ghosts, targets, leaders, labels (G.32)
- [x] Task 4: official-song groups, ember fills, tabs (G.32)
- [x] Task 5: the extended summary; the G.31b ghost case and the release measurement
- [x] Task 6: OQ-14 per D1 (docs only, or the two buttons with their tests)
- [x] Task 7: docs (test plan C.39/G.32/H.39, EXPERIENCE, DESIGN draft line, README), red proofs, green, push, CI
- [ ] Task 8: manual check with the owner (macOS), recorded as H.39

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation was applied alone and the named test run (all red, `rc=101`), then the source was restored (`red59.py` in the session scratchpad). In the first pass, F8, F9b and F12/F12b stayed green; the mutations or tests were strengthened and the reruns were red.

| # | Mutation | Red test |
|---|----------|----------|
| F1 | ghost label words | `c39_ghost_labels` |
| F2 | off-scale ghost named | `c39_ghost_labels` |
| F3 | zones swapped | `c39_ghosts_and_zones` |
| F4 | target lane from the bottom | `c39_ghosts_and_zones` |
| F5 | folded note drawn solid | `c39_ghosts_and_zones` |
| F5b | folded note drawn solid | `g32_ghosts_targets_leaders_labels` |
| F6 | zones ignored in the lane fit | `c39_lane_fit_with_zones` |
| F7 | group members not ember | `c39_groups` |
| F8 | group members doubled | `c39_groups` |
| F9 | group padding 4 | `c39_group_rect_tab_and_labels` |
| F9b | group padding 4 | `g32_group` |
| F10 | tab never below | `c39_group_rect_tab_and_labels` |
| F11 | label gap 0 | `c39_group_rect_tab_and_labels` |
| F12 | out-of-range count hidden | `c39_summary` |
| F12b | out-of-range count hidden | `g32_summary_node` |
| F13 | zone heights swapped | `g32_zones` |
| F14 | zone label always | `g32_zones` |
| F15 | ghost inset 9 | `g32_ghosts_targets_leaders_labels` |
| F16 | ghost height 15 | `g32_ghosts_targets_leaders_labels` |
| F17 | no leader | `g32_ghosts_targets_leaders_labels` |
| F18 | group notes not ember | `g32_group` |
| F19 | no wash | `g32_group` |
| F20 | tab text | `g32_group` |
| F21 | ghost label line height 13 | `g32_fixed_heights_fit` |
| F22 | group border 1.5 | `g3_fit_tokens` |
| F23 | ghosts counted twice | `g31b_ghosts_counted` |
| H4 | lane fills swapped (5.8 test after the layout change) | `g30_lanes_and_headers` |
| H11 | vertical scroll ignored (5.8 test after the layout change) | `g30_vertical_fit` |

Green: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` 664 passed on two runs, `cargo deny check` ok.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `ui::roll` gains the ghosts (`Ghosts`, sorted, culled by the same window as bars), the zones (`Zones`: 30/6 pt), the groups (`Group`, members marked `ember`), `BarKind::Target` for folded notes (D2), `ghost_label`, `group_rect`, `tab_rect`, `keep_label` and `summary_full`. `RollSong` builds them once per song. `Layout` gets the zone heights and `lane_top`, and 5.8's tests now use `lay.lane_top` (their red proofs H4 and H11 were rerun).
- Draw order: zones, lanes, grid, group washes and outlines, bars and targets, ghosts with leaders and labels, tabs, headers (and zone labels), ruler, playhead.
- D8 performance: with a ghost-heavy synthetic (every third of 2,000 notes is C8), the first version measured p95 3.4 ms because hundreds of dashed outlines and leaders became tens of thousands of segments. Outlines narrower than 6 pt are now drawn plain, and leaders within 3 pt of the previous one are skipped. Release, owner's Mac, three runs each: ghost case p50 0.60–0.63 ms, p95 1.19 ms, max 1.31–1.35 ms; 5.8's case p50 0.27–0.28 ms, p95 0.56–0.61 ms. Both are under the spike's 1.5 ms.
- The test score keeps the auto shift at 0 by including the range's ends (B4, F6). Without them the auto shift picked −7 and moved Zelda's Lullaby out of recognition.
- OQ-14 (D1): docs only. EXPERIENCE.md item 13 is resolved, and line 169 is rewritten without the assumptions.

### File List

- `app/gui/src/ui/roll.rs`, `app/gui/src/ui/theme.rs`
- `app/gui/tests/roll_model.rs` (C.39), `roll_fit_ui.rs` (new, G.32), `roll_perf.rs`, `design_tokens.rs`, `roll_ui.rs`, `roll_app.rs`
- `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`, `DESIGN.md`
- `_bmad-output/implementation-artifacts/5-9-fit-proposal-and-official-song-group-in-the-roll.md`, `sprint-status.yaml`

## Change Log

- 2026-11-29: story created; OQ-14 resolved by the owner: Play accepts the proposal, no buttons.
- 2026-11-29: implemented (Tasks 1–7); manual check H.39 pending (Task 8).
