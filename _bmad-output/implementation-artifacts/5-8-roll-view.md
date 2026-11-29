---
baseline_commit: d1ab6fc
---

# Story 5.8: Roll view

Status: review

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to see the song as a piano roll on the 19 ocarina lanes with fingerings,
so that I understand what will be pressed before playing (FR-12, FR-21).

Source: `epics.md` › Story 5.8 (UX-DR20, UX-DR21); `DESIGN.md:714` (note-view card), `DESIGN.md:716` (Roll view), `DESIGN.md:683` (corner brackets), `DESIGN.md:642–643` (digit cells, painted symbols), `DESIGN.md:663–665` (internals, vertical fit); the tokens `note-view-header`, `segmented-toggle`, `transport-button`, `lane`, `lane-header`, `note-bar`, `playhead`, `ruler-height`, `lane-height`, `lane-height-min`, `lane-header-width`, `note-bar-height`; `mockups/key-dialogs.html` (Hybrid roll SVG, header CSS `.ch .seg .tbtn .time .pv`, lines 89–103); `mockups/key-empty-state.html` (the same header with no song); `EXPERIENCE.md:171–172, 302, 323`. Spike: `spikes/app-egui/src/ui/piano.rs` and `SPIKE-REPORT.md` row 2. **This story has a manual part**, an eye check and the pan/zoom gestures on the Mac and in the Linux VM. Claude stops before it and guides the owner one action at a time. The frame-time measurement is run by Claude on the owner's Mac and needs no owner action.

## Acceptance Criteria

1. **The note-view card with a song (UX-DR20).** The card keeps its parchment, `rounded.xl`, `card-inset` frame and the four corner brackets (already drawn by `main_screen`, Story 4.3). Its header is 40 pt, `parchment-header` with a 1 pt `parchment-grid` rule, padding 0 30 pt and a 14 pt gap between groups (mock `.ch`). Left to right:
   - **Roll / Staff toggle** (`segmented-toggle`): two segments "Roll" and "Staff", 13 pt / 600, padding 3/14 pt, 1 pt ink border, `rounded.xl` outer ends only.
     - "Roll" is active: ink fill with parchment text.
     - "Staff" is disabled at `button-disabled` opacity (45 %) until Epic 9.
     - AccessKit: "Roll" is a Button node with `selected = true`; "Staff" is a Button node with `enabled = false`. Neither is focusable in this story (D3).
   - **Preview transport**: ▶ and ■ in 26 pt ink-outline circles with painted glyphs, 6 pt apart. They stay dimmed at 45 % and painted only: Story 5.11 makes them buttons.
   - **Time**: "<cursor> / <duration>" (m:ss) in fixed-width digit cells (`paint_digits`), 4 pt after the transport, `body-strong`, ink. The cursor is the shared cursor of AC 4; the duration is `Song::duration_us`.
   - **"Preview · PC only"**: right-aligned at 12 pt, ink at 75 % opacity.
   - Undo / Redo are not drawn (Epic 9, Story 9.x; UX-DR29).
   - The same header (toggle, dimmed transport, "0:00 / 0:00", "Preview · PC only") is shown in the empty state, as in `key-empty-state.html`.
2. **The Roll (UX-DR21).** Below the header the body is the Roll, replacing Story 5.7's interim title view:
   - **Ruler**: 22 pt tall, pinned at the top.
     - A **corner** over the lane headers, 96 pt × 22 pt on `parchment-header`, with "note · input" (`lane-fingering` 10.5 pt, `ink-soft`, 10 pt in).
     - The rest is `parchment-ruler`. Ticks are `ink-ruler`: every beat a short tick (4 pt, 60 % opacity, at the ruler's bottom); every 2 s a long tick (8 pt, full) with a "m:ss" label (`ruler` style, `ink-ruler`, 3 pt right of the tick, top 3 pt). Beats come from the score's tempo map (`Score::tempos`, a quarter note per beat).
     - Thinning (D5): beat ticks are drawn only when at least 6 pt apart, else every 2nd, 4th, … beat. Labels step 2 s, 4 s, 8 s, … until they are at least 40 pt apart.
   - **Lanes**: 19, one per profile pitch from `range.high` (F6, top) to `range.low` (B4, bottom), sounding pitch.
     - Natural lanes are `parchment`; accidental lanes are `parchment-lane-alt`.
     - A 1 pt `parchment-rule` separator sits between lanes.
     - Vertical grid lines at every drawn beat: 1 pt `parchment-grid` at 55 %, from under the ruler to the bottom of the lanes.
   - **Lane headers**: 96 pt wide, `parchment-header` for naturals and `parchment-header-alt` for accidentals.
     - The note name sits 8 pt in (`lane-name` 12 pt / 700, ink), e.g. "D♯5" with the ♯ painted (`Symbol::Sharp`).
     - The fingering is right-aligned 6 pt from the header's right edge (`lane-fingering` 10.5 pt, `ink-soft`), e.g. "X+D↑", "L+D↓+S↓". The arrows are painted: ↑ is `Symbol::ArrowUp`; ↓ is a new `Symbol::ArrowDown` (↑ mirrored).
     - The fingering comes from the compiled timeline (D2).
   - **Note bars** (`note-bar`): one per fit note with `pitch: Some(p)` and `range.low ≤ p ≤ range.high`, in lane `p`, with no text.
     - Fill `note`, 1 pt ink border, `rounded.sm` (4 pt).
     - x from `start_us` to `start_us + duration_us`, inset 1 pt each side, at least 3 pt wide. Height `note-bar-height` (15 pt) centred in a 21 pt lane (D4 for shorter lanes).
     - Dropped notes are not drawn; ghost notes and fold targets are Story 5.9.
   - **Playhead** at the cursor: a 2 pt `ember` line through the lanes, and a convex pentagon handle 12 pt wide on the ruler (point down).
   - Clipping: bars, grid and playhead stay inside the lane area right of the headers. Headers and lanes never draw over the ruler or the header.
3. **Pan and zoom (UX-DR21, EXPERIENCE.md:172, 302).** The gestures act only while the pointer is over the Roll (ruler, headers or lanes):
   - **Scroll wheel or trackpad**: vertical delta pans vertically (only when the lanes overflow, AC 5), horizontal delta pans in time. Shift+wheel is horizontal (egui's `horizontal_scroll_modifier`, read from `smooth_scroll_delta`).
   - **Middle-drag** pans both axes.
   - **Cmd/Ctrl+wheel** (and trackpad pinch) zooms in time around the pointer's x: the time under the pointer stays under the pointer. The zoom is read from egui's `zoom_delta` (`zoom_modifier` = COMMAND).
     - Zoom range 4–800 pt/s; the default is 50 pt/s (the mock's 2 s = 100 pt).
   - The view's start time is clamped to `[0, max(0, duration − visible span)]`.
   - Scrolling over the Roll does not scroll anything else, and scrolling elsewhere does not move the Roll.
   - A new song (Opened) resets the view to t = 0, the default zoom and the top lane. A track change keeps the zoom and clamps the view.
4. **The shared cursor (UX-DR21).** A primary click on the ruler (right of the corner) sets the cursor to the time under the pointer, clamped to `[0, duration]`.
   - The cursor lives in `App` (`cursor_us`, song time), is 0 after a new song, and is clamped on a track change. Preview (5.11) and Play from cursor (Epic 6) will read it.
   - Each set writes `song cursor us=<n> source=ruler` (once per click).
   - The header time and the playhead show the cursor.
   - Clicks on the lanes do nothing in this story (selection is Epic 9).
   - The playhead does not follow anything yet (preview 5.11, Play Epic 6).
5. **Vertical fit (DESIGN.md:665).** The lane height is `clamp(floor(lane area / 19), lane-height-min, lane-height)`, so 21 pt when there is room and down to 18 pt.
   - With 21 pt lanes and room to spare, the lanes stay at the top and parchment fills the rest.
   - Below 18 pt the lanes stay at 18 pt and the lane area scrolls vertically. The headers scroll with the lanes, and the ruler stays pinned.
   - The vertical scroll is clamped to `[0, 19 × lane − area]`.
6. **Performance (spike).** With about 2,000 notes on screen while panning and zooming:
   - The Roll draws only the visible notes: a binary search on start time, with the window widened by the longest note.
   - The frame CPU time (UI pass plus tessellation) stays near the spike's numbers: p95 ≈ 1.5 ms in a release build on the owner's Mac. It is measured by an `#[ignore]` release test (AC 9); CI asserts no wall-clock bound (E4-A4).
7. **AccessKit (Story 4.2: basic).** The Roll is exactly one node, `Role::Canvas`, with a summary name, e.g. "Roll view, 42 notes, B4 to F6".
   - The count is the number of note bars. The range is the lowest to the highest drawn pitch, with "♯" for accidentals.
   - With no drawable notes the name is "Roll view, 0 notes".
   - There is no node per note, lane or tick. The canvas is not focusable (keyboard editing is Epic 9), so the Tab order of Stories 4.9/5.7 is unchanged.
8. **Unchanged.**
   - The empty state, the drop outline over the card while a file hovers, the banner (it still blocks clicks under it, including on the ruler), the song panel and the gamepad behave as in Story 5.7.
   - The fixed whole-point line heights keep every painted rect independent of pixel density (G.1).
9. **Tests:**
   - **C.38**, pure view math in `ocb_app::ui::roll`:
     - lane height and vertical fit;
     - x ↔ time and the zoom anchor;
     - the view clamps;
     - the visible-range search against a linear scan (proptest);
     - beat and label ticks with thinning and tempo changes;
     - the lane fingering choice;
     - the fingering and note-name text;
     - the a11y summary.
   - **G.30**, the Roll in the harness:
     - header geometry and copy;
     - lane order, colours and header text;
     - bar rects for a known song;
     - ruler ticks and labels;
     - the playhead;
     - the clipping;
     - vertical fit at 1024×680 and at a short window;
     - the single Canvas node and its name;
     - the Tab order unchanged;
     - fixed heights at ppp 1–2.
   - **G.31**, gestures in the app (`App::without_link`, an example loaded):
     - wheel pans, Shift+wheel pans in time, Cmd/Ctrl+wheel zooms around the pointer, middle-drag pans;
     - a ruler click sets the cursor and writes the line once; a lane click does not;
     - a new song resets the view and the cursor; a track change keeps the zoom;
     - scroll outside the Roll does nothing.
   - **G.31b**, the frame-time measurement: `#[ignore]`, `cargo test --release -p ocb-app --test roll_perf -- --ignored --nocapture`. A synthetic 2,000-note song with ~2,000 on screen; 600 frames of pan and zoom; it prints p50/p95/max of `step` plus `tessellate`. The counted-draws check is not ignored.
   - Each new or changed test has a red proof (E4-A3), and the anti-flake rules apply (E4-A4).
10. **Manual (owner, at the end; H.38):**
    - **macOS**, release build: load an example and a MIDI file.
      - Eye check of the header, lanes, headers with fingerings, ruler and bars against the mock.
      - Trackpad two-finger pan, Shift+wheel, Cmd+scroll zoom around the pointer, pinch, middle-drag with a mouse if one is at hand.
      - A ruler click moves the playhead and the time.
      - Shrink the window until the lanes scroll; the ruler stays pinned.
    - **Linux VM**: Ctrl+wheel zooms, wheel pans, and a ruler click sets the cursor.
11. **Docs:**
    - `docs/test-plan.md` gets C.38, G.30, G.31 (with G.31b) and H.38.
    - `EXPERIENCE.md` records the D-decisions that change behaviour: D2, D3, D4, D5 and the zoom range.
    - `DESIGN.md` gets one draft line for the ruler tick sizes and the bar height on short lanes.
    - The `app/README.md` `ui` line gets `roll` and the `song cursor` line.

## Dev Notes

### Decisions

- **D1 The view's time base is song time** (the fit notes' `start_us`, 0 = the score's start). It is not the timeline's `t_us`, which adds `lead_us` and the timing rules. The cursor is song time too. Epic 6's "Play from cursor" compiles from that offset (EXPERIENCE.md:186).
- **D2 The lane fingering.** EXPERIENCE says "fingering once per lane header (depends only on pitch)". Story 5.5's Viterbi can pick an alternative fingering for some presses of a pitch (fast repeats, review 2026-11-28). The lane shows:
  - the fingering used by most presses of that pitch in `compiled.timeline` (`TimedState.note: Some(NoteRef)`), ties going to the earliest in profile order;
  - for a pitch the song never presses, the profile's chart fingering (`fingerings_for(p).find(|f| f.chart)`), else the first one.

  This keeps the header honest about what will be pressed. The text is the button letter, then `+D↑` / `+D↓` for the D-pad, then `+S↑` / `+S↓` for the stick (mock order: "X+D↑+S↑").
- **D3 Toggle and canvas not focusable.**
  - Staff is disabled and Roll is already active, so the toggle does nothing until Epic 9.
  - Keeping it and the canvas out of the Tab order keeps Story 4.9/5.7's `TABS_TO_PANEL` and the G.18/G.20 lists unchanged.
  - The nodes still carry the right roles, names and states.
  - Epic 9 makes them focusable together with keyboard editing.
- **D4 Bar height on short lanes.** The 3 pt margin above and below a bar is kept: the bar is `lane − 6`, so 15 pt at 21 and 12 pt at 18. DESIGN.md gives only the 15 pt token. Recorded as a draft line.
- **D5 Ruler thinning.** The beat ticks follow the tempo map, but at low zoom they would merge into a band. The minimum spacing is 6 pt for ticks and 40 pt for labels, doubling the step: labels at 2 s, 4 s, 8 s, … and beats at every 2nd, 4th, … beat. The label spacing keeps "m:ss" at 10.5 pt readable.
- **D6 View state.** A `RollView { px_per_s, start_us, scroll_y }` field of `App`, changed only by the Roll's input handling, and reset or clamped by `song_drain` on Opened or Track.
  - It holds no release or STOP logic (E4-A5 does not apply).
  - The zoom is held in pt/s; times stay `u64` µs, and only the screen mapping uses `f64`.
- **D7 Undo / Redo not drawn.** UX-DR20 lists them, but the Story 5.8 AC does not. The history arrives in Epic 9, which draws them (`history-button`) where the mock has them. Recorded in the story only.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 header | G.30: rects of toggle, transport, time and label vs the mock offsets (30 pt padding, 14 pt gaps, 26 pt circles); the AccessKit Roll selected and Staff disabled; time text "0:00 / m:ss"; G.28 still passes (empty-state header) |
| 2 roll | G.30: 19 lanes top F6 → bottom B4, fills per accidental, header text and fingering for the bundled profile (a table test against D2); bars of `app/examples/ode-to-joy.txt` (or a fixture) at expected rects; ruler long ticks and labels at 2 s; playhead rect; shapes clipped (every bar's bounding rect inside the lane area) |
| 3 pan/zoom | G.31: injected `MouseWheel` events with and without Shift/Cmd at a pointer pos; assert `RollView` and that the time under the pointer is unchanged after zoom (±1 µs·pt); middle-drag via `PointerButton` events; wheel outside the card leaves `RollView` unchanged |
| 4 cursor | G.31: ruler click → `cursor_us`, header time, playhead x, exactly one `song cursor` line (wait for the line, E4-A4); lane click → no line, no change |
| 5 fit | C.38 lane height table; G.30 at a short window: lanes 18 pt, scroll moves headers and lanes, ruler rect fixed |
| 6 perf | C.38 proptest: visible range == linear scan; G.31b counted draws ≤ visible + 0 and the printed p50/p95/max, recorded in the Debug Log and in H.38's note |
| 7 a11y | G.30: exactly one `Role::Canvas` node, name per C.38; Tab count unchanged (G.25 `TABS_TO_PANEL` with a song loaded too) |
| 8 unchanged | G.28, G.29, G.20, G.25 stay green; G.30 ppp sweep |
| 10 manual | H.38 with the owner |

### Where things go

- `app/gui/src/ui/roll.rs` (new): `RollView`, the pure helpers (C.38), and `show(ui, rect, song, profile, view, cursor) -> RollOutput { cursor: Option<u64>, drawn: usize }`. Keep painting in small functions per layer (ruler, lanes, headers, bars, playhead).
- `app/gui/src/ui/note_view.rs`: the header gains the toggle and "Preview · PC only"; `interim` is replaced by `roll::show`; `NoteViewView` gets the profile, `&mut RollView` (or the view by value with the output carrying the new view) and the cursor; `time_text(song, cursor)`.
- `app/gui/src/ui/theme.rs`: new `components` modules:
  - `segmented_toggle`, with the mock values;
  - `ruler`: tick sizes and opacities, label offsets, the corner label;
  - `lane`, `lane_header` (insets 8 / 6), `note_bar` and `playhead` (width 2, handle 12).

  New TypeStyle `SEGMENT` 13/600 and `PREVIEW_LABEL` 12/400, if not already present. G.3 (`design_tokens.rs`) checks them against DESIGN.md.
- `app/gui/src/ui/symbols.rs`: `ArrowDown`.
- `app/gui/src/app.rs`: `cursor_us`, `roll: RollView`; reset in `song_drain`; pass them to `show_with`; apply `RollOutput.cursor` with the log line.
- Tests: `app/gui/tests/roll_ui.rs` (G.30), `roll_app.rs` (G.31), `roll_perf.rs` (G.31b), C.38 unit tests in `roll.rs` or `tests/roll_model.rs`.

### Existing code to reuse (read before writing)

- `paint::paint_digits`, `digits_size`, `paint_corner_brackets`, `paint::stroke` (stroke floor), `paint::layout_line`, `widgets::text_node_colored`, `symbols::paint_symbol`.
- `note_view::header` already draws the dimmed transport and the digit-cell time: extend it, don't duplicate it.
- The spike's `draw_roll` shows the input pattern: `smooth_scroll_delta`, `zoom_delta`, the anchor math, the binary-search window. Do not copy its colours or layout; the spike has no lane headers, a different pitch range and egui visuals.
- `Song::duration_us`; `song::clock` for m:ss; `Song.fit.notes` (sorted by start; check that `fit` keeps start order, and if not, sort an index once per song, not per frame).
- `Profile.range`, `fingerings_for`, the `Fingering` fields.

### Performance notes

- Precompute per song, once (on Opened or Track), not per frame:
  - the drawable bars `(start_us, end_us, lane)` sorted by start;
  - the longest duration;
  - the lane fingerings;
  - the a11y summary.

  Keep them in a cache keyed by the song generation (`App.song_generation`), or computed in `song_drain`.
- Per frame:
  - two `partition_point` calls;
  - one `rect` shape per visible bar (fill and stroke in one `RectShape`);
  - the ticks for the visible span only;
  - no `format!` per bar.
- With the spike's numbers (p95 1.5 ms at ~2,000 notes) there is headroom. Measure before optimizing.

### Anti-flake (E4-A4)

- G.31 reads the `song cursor` line with a bounded poll of frames (no sleep, a 20 s bound like G.29's `until`).
- Gestures are injected events, so no timing is involved.
- The example load in G.31 goes through the loader thread: wait for the `song opened` line before gesturing. Set a high kittest `max_steps`.
- G.31b is ignored in CI and asserts no time; its counted-draw check uses no clock.

### E4-A5

No release or STOP logic. The Roll's input never touches the pad, the gate or STOP. Esc stays STOP, and G.20/G.25 must stay green.

### E4-A6

No new crate in the lock. `proptest = "=1.12.0"` is a dev-dependency of `ocb-core` only (checked 2026-11-29). Add it as a dev-dependency of `ocb-app` at the same pinned version, for C.38's visible-range property. It is already in `Cargo.lock` and already passes `cargo deny` (MIT OR Apache-2.0). Run `cargo deny check` after.

### Previous story intelligence (5.7)

- Fixed whole-point line heights for every text the layout places (G.28 `g28_fixed_heights_fit` pattern). Add the lane name, the lane fingering, the ruler label, the segment and the preview label to it.
- `Sense::CLICK` (not `click()`) for a non-focusable click target. The ruler click target must not be focusable (D3).
- New button nodes broke G.18/G.19/G.20/G.25 lists in 5.7. Here the toggle nodes are non-focusable Buttons: check `bottom_bar.rs` g19 (counts Buttons) and `firmware_app.rs` g18 (the button list) and update them deliberately if they count all Button nodes.
- CI flakes fixed at the end of 5.7 (G.20 order, the H.36 dry run count). Keep assertions order-free where two threads write lines.
- Song screenshots never go on GitHub. Eye checks are done live with the owner.

### Deferred, not in this story

- Ghost notes, fold targets, out-of-range zones, the official-song group (5.9).
- Transpose and tempo (5.10).
- The preview and playhead follow (5.11).
- The song rail (5.12).
- Selection, editing, marquee, resize cursor, Staff, Undo/Redo (Epic 9).
- Persistence of zoom and scroll (Epic 10).
- SongHit index repeats (5.9/5.10).
- An empty `# title:` shows a blank name (core parser; noted in 5.7).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure; purity gate C.4), `ocb-services` (I/O, threads), `ocb-app` (egui 0.37, kittest).
- Clippy denies unwrap/expect/panic/indexing in library code. Use `get`, `partition_point` and saturating math.
- G.13 scan of `app/gui/src`: no `fs`, `File`, `OpenOptions`, `serialport`, `recv_timeout`, `.recv()`, `.join()` or `.send(`. The Roll needs none of these.
- Tests never call `App::new(`; use `App::without_link`.
- Repo content in English. Do not commit `_bmad/`, `.claude/` or the `bmad-*`/`gds-*` skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.8]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md:196–206, 269–312, 486–488, 642–643, 663–665, 683, 714–716]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:171–172, 186, 302, 323]
- [Source: _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/mockups/key-dialogs.html:89–103 and the Hybrid roll SVG]
- [Source: spikes/app-egui/src/ui/piano.rs; spikes/app-egui/SPIKE-REPORT.md row 2]
- [Source: _bmad-output/planning-artifacts/architecture/architecture-bonooru-2026-11-19/app-stack-options.md:11]
- [Source: app/core/src/pipeline/timing.rs (NoteRef, Timeline), fit.rs (FitNote), profile.rs (Range, Fingering)]

## Tasks / Subtasks

- [x] Task 1: `ui::roll` pure helpers with C.38, red first (lane height, x ↔ t, zoom anchor, clamps, visible range plus proptest, ticks and thinning, lane fingering, text, a11y summary)
- [x] Task 2: theme components, `SEGMENT`/`PREVIEW_LABEL` styles, `Symbol::ArrowDown`, G.3 extended
- [x] Task 3: the header (toggle, "Preview · PC only", cursor time) in both states; G.28 kept green
- [x] Task 4: the Roll drawing (ruler, lanes, headers, bars, playhead, clipping, vertical fit, a11y node), G.30
- [x] Task 5: `App` cursor and `RollView`, gestures, the ruler click and log line, resets, G.31
- [x] Task 6: per-song cache and the G.31b measurement (dry run in debug first, then release on the Mac; numbers in the Debug Log)
- [x] Task 7: docs (test plan C.38/G.30/G.31/H.38, EXPERIENCE, DESIGN draft line, README), red proofs, green, push, CI
- [ ] Task 8: manual check with the owner (macOS, then the Linux VM), recorded as H.38

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation was applied alone, the named test was run (all red, `rc=101`), then the source was restored. Script `red58.py` in the session scratchpad.

| # | Mutation | Red test |
|---|----------|----------|
| L1 | lane height capped at 22 | `c38_lane_height` |
| L2 | scroll overflow off by one | `c38_scroll_clamp` |
| L3 | start not clamped to duration − span | `c38_mapping_and_clamps` |
| L4 | zoom anchor computed with the old zoom | `c38_zoom_anchor` |
| L5 | visible window not widened by the longest note | `c38_visible_examples`, `c38_visible_matches_linear_scan` |
| L6 | tick gap 3 pt | `c38_beat_ticks` |
| L7 | beat grid not restarted at a tempo mark | `c38_beat_ticks` |
| L8 | label gap 20 pt | `c38_label_ticks` |
| L9 | fingering tie goes to the later one | `c38_lane_fingerings_from_timeline` |
| L10 | fallback picks a non-chart fingering | `c38_lane_fingerings_chart` |
| L11 | D-pad text "+P" | `c38_texts` |
| L12 | summary with "♯" | `c38_summary` |
| L13 | lanes counted from the bottom | `c38_bars_of_an_example` |
| T1 | note-bar radius `xs` | `g3_roll_tokens` |
| S1 | ↓ glyph equal to ↑ | `ui::symbols::tests::distinct_glyphs` |
| H1 | segment padding 4 pt | `g30_header` |
| H2 | "Preview · PC only" not inset | `g30_header` |
| H3 | Staff enabled | `g30_header` |
| H4 | lane fills swapped | `g30_lanes_and_headers` |
| H6 | bar inset 2 pt | `g30_bars` |
| H7 | no culling | `g30_bars` |
| H7b | no culling | `g31b_counted_draws` |
| H8 | bars not clipped to the lanes | `g30_bars` |
| H9 | ruler label 6 pt right of its tick | `g30_ruler_and_playhead` |
| H10 | playhead 2 pt off the cursor | `g30_ruler_and_playhead` |
| H11 | vertical scroll ignored | `g30_vertical_fit` |
| H12 | canvas focusable (`click_and_drag`) | `g30_canvas_node` |
| H13 | lane-name line height 14 | `g30_fixed_heights_fit` |
| A1 | horizontal pan ignored | `g31_wheel_pans` |
| A2 | zoom anchored at the left edge | `g31_zoom_about_pointer` |
| A3 | secondary drag in place of middle | `g31_middle_drag` |
| A4 | a lane click sets the cursor | `g31_ruler_click_sets_cursor` |
| A5 | cursor line `source=click` | `g31_ruler_click_sets_cursor` |
| A6 | view kept on a new song | `g31_new_song_resets` |
| A7 | a track change resets the zoom | `g31_track_change_keeps_zoom` |
| A8 | cursor not clamped on a track change | `g31_track_change_keeps_zoom` |
| A9 | scroll applied anywhere | `g31_wheel_pans` |
| G1 | summary count +1 | `g29_example_chip` |
| B1 | a renamed segment | `g18_modal_on_mismatch` |
| B2 | a renamed segment | `g19_accesskit` |

Green: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` 649 passed on two runs, `cargo deny check` ok.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `ui::roll` holds the pure view math (C.38) and the drawing. `RollSong` caches, per song, the bars sorted by start, the longest note, the lane fingerings (D2), the AccessKit summary, the tempo map and the length; `App::song_drain` builds it on Opened and on a track change, never per frame.
- The header in both states: the Roll / Staff toggle (Roll toggled on, Staff disabled; Sense::hover, so not focusable, D3), the dimmed transport, the cursor time in digit cells and "Preview · PC only". Story 5.7's interim title view is gone.
- AC 7 deviation: the Canvas summary names accidentals in plain words ("D sharp 5"), not with "♯". Story 4.2's rule that a node name holds no symbol character (`symbols::has_glyph`, checked by a11y tests) wins. The visible headers still paint ♯.
- egui maps `WidgetInfo.selected` to AccessKit `toggled`, so G.30 checks Roll as `Toggled::True`.
- Pan and zoom read `smooth_scroll_delta` and `zoom_delta`, but only while the Roll is hovered. The view is applied in the first pass only, like the other inputs.
- New `Symbol::ArrowDown` (↑ mirrored); the symbols unit test now counts 15 glyphs.
- The toggle's nodes are Buttons, so G.18's button list and G.19's known-button list gained Roll and Staff (red proofs B1, B2). G.29's chip test now checks the Canvas name in place of the interim title (G1).
- `proptest =1.12.0` is now a dev-dependency of `ocb-app`: the version `ocb-core` already pins, so no new crate enters the lock.
- G.31b frame time (release, owner's Mac, 600 frames, up to 2,000 notes drawn, UI pass plus tessellation), three runs: p50 0.24/0.24/0.23 ms, p95 0.50/0.48/0.48 ms, max 0.81/0.83/0.82 ms. That is under the spike's 1.5 ms p95. The debug dry run gave p95 8.99 ms.
- Not covered by an automated Tab-count test with a song loaded: G.30 asserts that neither the toggle nor the canvas supports `Action::Focus`, which is what keeps the Tab order unchanged.

### File List

- `app/gui/src/ui/roll.rs` (new), `app/gui/src/ui/mod.rs`, `app/gui/src/ui/note_view.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/symbols.rs`, `app/gui/src/app.rs`, `app/gui/Cargo.toml`, `app/Cargo.lock` (if changed)
- `app/gui/tests/roll_model.rs` (new), `roll_ui.rs` (new), `roll_app.rs` (new), `roll_perf.rs` (new), `design_tokens.rs`, `song_ui.rs`, `song_app.rs`, `bottom_bar.rs`, `firmware_app.rs`
- `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`, `DESIGN.md`
- `_bmad-output/implementation-artifacts/5-8-roll-view.md`, `sprint-status.yaml`

## Change Log

- 2026-11-29: story created.
- 2026-11-29: implemented (Tasks 1–7): the Roll, the header toggle, the shared cursor, pan and zoom, C.38, G.30, G.31, G.31b; manual check H.38 pending (Task 8).
