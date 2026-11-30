---
baseline_commit: 4b25d4d
---

# Story 5.12: Song rail for small windows

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to collapse the song panel on a small laptop screen,
so that the note view keeps the space.

Source:
- `epics.md` › Story 5.12 (UX-DR19, UX-DR6; also UX-DR5 for the regions and tab order).
- `EXPERIENCE.md:27` (spine-only surface, no mock), `:54`, `:196` (song rail), `:282` (Tab order), `:308` (no hover-only information), `:315` (focus always visible), `:400–402` (responsive table).
- `DESIGN.md:190–193` (`song-rail-width: 48px`), `:227–231` (`panel-tab`), `:531–539` (`tooltip`, `focus-ring`), `:579–582` (`collapsible-header` chevron amber), `:587–591` (`song-rail`: background panel, icon text-muted, icon-active amber), `:658–659` (region widths), `:712` (song rail prose), `:730` (the compact gamepad as the model of a spec written without a mock).
- Architecture: AD-17 ("App settings live in a separate file", `ARCHITECTURE-SPINE.md:287–296`), the config-dir adapter (`:28`, `:393`), `app-stack-options.md:19` (`directories` 6.0.0).
- Code already in place: `ocb_services::profiles::settings_path()` → `<config dir>/settings.toml` ("its contents come with Stories 5.12 and 5.13", `services/src/profiles.rs:10–11, 41–46`); `theme::spacing::SONG_RAIL_WIDTH = 48` (`gui/src/ui/theme.rs:145`); `layout::is_compact` (`gui/src/ui/layout.rs:55`); the comment "the collapsed song rail is Story 5.12" (`layout.rs:73–74`).

**This story has a manual part:** an eye check and use of the rail on the Mac at a window narrower than 1280 pt, and a relaunch to see the state kept. Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **Where the rail exists (UX-DR6).** Only when the content is compact (`layout::is_compact(content)`, the one threshold, below 1280 pt with Story 4.9's half-point slack).
   - At 1280 pt and wider, the full song panel always shows and the tab has no chevron. The stored state is kept, not changed (D2).
   - It never collapses by itself: only the chevron (or an icon, to expand) changes it.
2. **The chevron (collapse).** When compact and expanded, the song panel's tab row gets a **collapse chevron** at its right end (inner right edge), vertically centred on the tab.
   - It is a 24×24 pt focusable button with a painted `TriangleLeft` (10 pt box) in `amber` (`collapsible-header.chevron`). Hover and pressed use the dark state tints on a transparent fill; the focus ring on dark.
   - AccessKit: Button "Collapse song panel". Clicking it (click, Enter with focus, AccessKit click) collapses the panel.
3. **The rail (UX-DR19).** Collapsed, the song region is `song-rail-width` (48 pt) wide; the note view takes the 212 pt it frees (regions recomputed, the status strip, gamepad and bottom bar unchanged).
   - **Look:** `song-rail` — `panel` fill (the region's own background), no tab. From the top (12 pt padding): the **expand chevron** (24×24, `TriangleRight` in `amber`, AccessKit "Expand song panel"), 12 pt gap, then four **icon buttons** stacked 8 pt apart, each 36×36 pt and centred in the 48 pt column: **Open**, **Track**, **Transpose**, **Tempo**.
   - **Icons** (painted, convex shapes only, 20 pt box, D4): Open = a folder; Track = three stacked lines (a list); Transpose = an up triangle over a down triangle; Tempo = a metronome (a trapezoid with a needle).
   - **Colours:** icon in `text-muted`; `amber` (`icon-active`) while hovered, pressed or focused; the button's background takes the dark state tint on hover/pressed. Each has the focus ring on dark (radius `rounded.md`).
   - **Tooltips** (`components.tooltip`), shown on hover **and** while the button has keyboard focus (no hover-only information, `EXPERIENCE.md:308`):
     - Open: the file name, or "No song loaded";
     - Track: "Track: " + the track label (`Song::track_label`), MIDI only;
     - Transpose: "Transpose: " + the value text ("−5 st", U+2212), plus " (auto)" when automatic;
     - Tempo: "Tempo: N % · M BPM".
   - **AccessKit:** Buttons named "Open", "Track", "Transpose", "Tempo", with the tooltip text as their description (words only).
   - **Disabled** (45 %, no click, not focusable; tooltip still on hover): Track, Transpose and Tempo with no song ("Load a song first."); Track for a text score ("A text score has one track."). Open is always enabled.
4. **Expanding with a control focused.** Clicking (or Enter on, or AccessKit-clicking) an icon expands the panel and focuses that control in the expanded panel on the next frame:
   - Open → the Open… pill (it does **not** open the file dialog);
   - Track → the track picker;
   - Transpose → the "Auto" stepper button;
   - Tempo → the BPM field.

   The expand chevron expands and focuses the collapse chevron, so the keyboard user stays at the same place. Collapsing with the focus inside the song panel moves the focus to the rail's expand chevron. No focus request while a dialog is open.
5. **Persisted (D1).** The collapsed state is stored in `<config dir>/settings.toml` as `song_rail = true|false`.
   - Read once at start (`App::new`), saved on every change on a background job thread (never on the UI thread), written atomically (a temp file in the same directory, then a rename).
   - A missing file means expanded. A file that can't be read or parsed is ignored (expanded) and logged, and is never overwritten until the owner changes the state. Other lines in the file are kept on a rewrite (Story 5.13 adds keys).
   - Log lines: `settings loaded song_rail=<b>` (or `settings ignored reason=<text>`), `settings saved song_rail=<b>`, `settings error reason=<text>`.
   - **Amended in review (2026-11-29):** when the owner changes the state, a file that could not be *read* (over 64 KiB, not UTF-8, no permission) is first renamed aside to `settings.toml.bad` (replacing an older one) and a fresh file is written, with a `settings moved to=settings.toml.bad reason="<text>"` line before `settings saved`; if the rename fails nothing is written and `settings error reason="cannot move the unreadable file aside: …"` is logged. A file that could not be *parsed* keeps its lines, each unparseable one commented out (D1). The reasons in the log lines are quoted and escaped (`reason="<text>"`), as in the `profile` lines.
6. **Tab order (UX-DR5).** The rail sits in the song region, so the order stays status → song → note view → gamepad → bottom bar: chevron, then Open, Track, Transpose, Tempo (disabled ones skipped). The expanded panel's order is unchanged apart from the collapse chevron, which comes **after** the tab text and **before** the file row's Open… pill. With a compact window the empty state gains one Tab stop (the chevron): update G.25's `TABS_TO_PANEL` and the Tab counts that depend on it on purpose, and say so.
7. **Nothing else changes.** Play/Listen, the preview, the gamepad, Esc/STOP, the Roll (it just gets wider) and the import banner behave as before in both states.
8. **Tests:**
   - **C.42** (`services/tests/settings.rs`, temp dirs only, never the real config dir): load from a missing file (defaults), `song_rail = true/false`, unknown lines and comments kept on save, a bad value or unreadable file → ignored with a reason, an oversized file refused, the atomic write (no partial file on a failed write; the temp file gone), round trip.
   - **G.38** (pure layout, `layout.rs` tests and G.1): `regions_with(content, song_collapsed)` at 1024×680 and 1279×800: song 48 wide, the note view 212 wider, the other regions unchanged, tiling and reading order intact; at 1280×800 and wider the flag changes nothing; G.1's existing assertions unchanged for `regions(content)`.
   - **G.39** (harness UI, 1024×680 and 1279×800, ppp 1–2): the collapse chevron's rect and node only when compact; the rail's rects (chevron, four 36 pt buttons 8 pt apart, centred), icon colours idle and focused, the tooltips on hover and on focus with the exact texts, the disabled states and their tooltips, AccessKit names and descriptions, the focus ring; the four new symbols in the symbol tests (G.11 convex, G.12 ink inside the box, names in words, the gallery).
   - **G.40** (in the app; `App::without_link` with a test settings store in a temp dir; wait for `settings` lines with a bounded poll): the chevron collapses and saves (`settings saved song_rail=true`), the expand chevron expands and saves `false`; each icon expands and focuses its control (AccessKit `focused`); collapsing with the focus in the panel moves it to the expand chevron; a fresh app on the same store starts collapsed; at ≥ 1280 the full panel shows with the stored flag kept; Tab order through the rail; Listen and Esc/STOP still work collapsed.
   - Each new or changed test has a red proof (E4-A3). The anti-flake rules apply (E4-A4).
9. **Manual (owner; H.42).** On the macOS release build: shrink the window below 1280 pt (about 1100), collapse with the chevron, hover and Tab through the icons (tooltips with the values), click Tempo (the panel expands with the BPM field focused), collapse again, quit and relaunch (still collapsed), widen past 1280 (the full panel, no chevron), narrow again (the rail is back). Eye check of the rail and icons against the DESIGN.md spec. No Linux step: nothing OS-specific beyond the config dir path, which C.42 covers with temp dirs and Story 5.1 already checked on each OS.
10. **Docs:** `docs/test-plan.md` (C.42, G.38, G.39, G.40, H.42; the G.25 count note); `DESIGN.md` (the rail and chevron geometry and the four icons as "specified here, no mock", like the compact gamepad, `:730`); `EXPERIENCE.md` (D2, the focus rules, the tooltips, the `[ASSUMPTION]` on persistence resolved); `app/README.md` (`ocb_services::settings`, the rail in `ui::song_panel`/`ui::song_rail`, the `settings` log lines).

## Dev Notes

### Decisions

- **D1 The settings file.** `ocb_services::settings` owns `<config dir>/settings.toml` (path from `profiles::settings_path()`).
  - **Format:** flat `key = value` lines, a strict subset of TOML (booleans and integers only; `#` comments; blank lines). Parsed and written by hand: no `toml`/`serde` outside the core's profile module, so `core/tests/profile.rs::c30_one_parser` stays as it is (the Story 5.1 deferred note — narrowing that scan — becomes unnecessary; record that in the story's completion notes). Story 5.13 adds keys with the same reader.
  - **Model:** `UiSettings { song_rail: bool }` (default false) plus the file's other lines, kept verbatim and in order on a rewrite (`SettingsFile { lines, values }`).
  - **API:** `settings::load_from(path) -> Loaded { settings, outcome: Loaded|Missing|Ignored(reason) }`, `settings::save_to(path, &file) -> Result<(), String>`, and `settings::load()` / a `Store` for the real path. A cap of 64 KiB (refuse bigger, like `profiles::read_candidate`).
  - **Atomic write:** write `settings.toml.tmp` in the same directory, `sync_all`, rename over `settings.toml`; on any error remove the temp file and return the reason. **Amended in review (2026-11-29):** the temp file has a name of its own per process and save (`settings.toml.<pid>.<n>.tmp`, created with `create_new`), so two app instances never write into one temp file; only the path the call created is removed.
  - **Threads:** read once in `App::new` (the precedent is `.profile(profiles::load())`, `app.rs:339`). Saves go through a small `Jobs<SaveRequest, Result<(), String>>` thread (`ocb_services::jobs::Jobs::spawn("bonooru-settings", …)`), drained in `App::logic`'s first pass (log line per result). G.13 forbids fs in `gui/src`, so all file code is in services. **Amended in review (2026-11-29):** the thread is a `settings::Saver` instead of a `Jobs` queue: one pending slot holding the newest file (each save carries the whole file, so an older pending one is replaced and a save is never refused for a full queue), a failed save retried after 100 ms and 500 ms on the thread, and the exit (`App::shut_down_settings`) still writes the pending file with a bounded wait (500 ms, like the audio exit).
  - **Ignored files are not overwritten** until the owner changes the state (then the rewrite keeps the lines it could read; a line it could not parse is kept verbatim too). **Amended in review (2026-11-29):** a line that could not be parsed (and a later duplicate of any key) is written back commented out as `# ignored: <original line>`, so the rewritten file loads on the next launch (kept verbatim it failed to parse again, and the state never survived a relaunch); a leading UTF-8 BOM is dropped and CRLF read as LF (a rewrite writes LF). A file that could not be read at all is moved aside to `settings.toml.bad` on the first save (AC 5).
- **D2 At 1280 pt and wider** the stored flag is kept but the full panel shows and there is no chevron (the rail exists only below 1280, UX-DR6). Narrowing again shows the rail if the flag is set. The app keeps one flag, not one per size.
- **D3 Regions.** Keep `layout::regions(content)` (expanded; ~20 test files call it) and add `layout::regions_with(content, song_collapsed: bool)`; `regions` calls it with `false`. The collapse applies only when `is_compact(content)`. `main_screen::show_with` and `hint_rect` take the flag (through `SongView`).
- **D4 The icons.** Four new `Symbol` variants in `ui/symbols.rs` — `Folder`, `Tracks`, `Transpose`, `Metronome` — with convex primitives only (G.11), names in words ("Open", "Track", "Transpose", "Tempo"), each in a 20 pt box:
  - Folder: a small tab rect (top-left) over a wider rounded body rect;
  - Tracks: three horizontal 2 pt bars, 4 pt apart, the middle one shorter;
  - Transpose: `TriangleUp` above, a down triangle below, 2 pt apart;
  - Metronome: a convex trapezoid body (narrow top) with a 1.5 pt needle line from the base towards the upper right.
  Update `Symbol::ALL`, the glyph/name tables and the tests that count symbols (`symbols.rs` `distinct_glyphs`, `tests/paint.rs`, `tests/a11y.rs`, the gallery) on purpose.
- **D5 Tooltip on focus.** egui shows tooltips on hover only. Show the same tooltip while the button `has_focus()` (e.g. `egui::Tooltip`/`show_tooltip_at` anchored under the button with `theme::tooltip_frame()`), so keyboard users get the value too. Hover keeps egui's delay.
- **D6 Focus targets need stable ids.** Give the Open… pill and the track picker explicit ids (`song_panel::open_pill_id()`, `song_panel::track_picker_id()`, like `bottom_bar::stop_id()`), and use the existing stable ids for the "Auto" stepper (`ui.scope_id().with(("stepper", "Auto"))` inside the "song-panel" scope — expose a helper so the app does not rebuild it by hand) and the BPM field (`id_salt("bpm-field")`). The app requests focus with `ctx.memory_mut(|m| m.request_focus(id))` in the frame after the expand (egui 0.37 keeps a recently requested focus even if the widget is drawn next frame, `memory/mod.rs:642–648`).
- **D7 Copy:** "Collapse song panel", "Expand song panel", "Open", "Track", "Transpose", "Tempo", "No song loaded" (existing `NO_SONG`), "Load a song first.", "A text score has one track.", "Track: …", "Transpose: … (auto)", "Tempo: N % · M BPM". In a `song_rail` copy section (or `song_panel`).

### Where things go

- **`app/services/src/settings.rs`** (new; `pub mod settings;`): the parser, writer, `UiSettings`, `Store`, the save job helper. Tests `app/services/tests/settings.rs` (C.42).
- **`app/gui/src/ui/layout.rs`:** `regions_with`; tests (G.38) next to G.1's.
- **`app/gui/src/ui/song_rail.rs`** (new): `show(ui, rect, &RailView) -> RailOutput { expand: Option<RailItem> }` with `RailItem { Chevron, Open, Track, Transpose, Tempo }`; the icon button widget can live in `widgets.rs` (`rail_button`).
- **`app/gui/src/ui/song_panel.rs`:** the collapse chevron in the tab row (when `view.compact`), `SongPanelOutput.collapse: bool`, the stable ids.
- **`app/gui/src/ui/symbols.rs`:** the four symbols.
- **`app/gui/src/ui/theme.rs`:** `components::song_rail` (fill, icon colours, padding 12, chevron size 24, gap 12, button 36, button gap 8, icon 20); G.3 checks the DESIGN.md-backed fields (`song-rail` background/icon/icon-active/width).
- **`app/gui/src/ui/main_screen.rs`:** `SongView.rail_collapsed`; draw the rail or the panel in the song region; `MainOutput.rail` / `song_panel.collapse`.
- **`app/gui/src/app.rs`:** `rail_collapsed`, the settings store and job, `focus_next: Option<Id>`, handling the outputs (first pass), the drain in `logic`, the `settings` log lines; builder `.settings_store(store)` for tests; `App::new` loads the real one.

### Existing code to reuse (read before writing)

- `profiles::config_dir()`, `settings_path()`, `read_candidate` (size cap, regular file) in `services/src/profiles.rs`.
- `jobs::Jobs::spawn` / `try_submit` / `try_take` (`services/src/jobs.rs`).
- `layout::is_compact`, `regions`; Story 4.9's compact gamepad (`ui/gamepad.rs` `Variant::for_content`, `compact_layout`) as the pattern of a size-dependent variant with a pure layout function and tooltips (`gamepad.rs:881–887`, `theme::tooltip_frame()`).
- `widgets::button_sense` (focus-safe disabled sense), `paint::paint_focus_ring`, `ButtonState`, `symbols::paint_symbol`.
- Test templates: `gui/tests/gamepad_focus.rs` (`panel(w, h, ppp, …)`, `tooltip_after_hover` with `tooltip_delay = 0.0`, `g24_one_compact_threshold`), `song_panel_ui.rs` (`Drawn` harness), `preview_app.rs` / `song_edit_app.rs` (the app rig with a `MemorySink` log and bounded polls), C.31 (profile adapter on temp dirs).

### What must keep working

- G.1's region assertions for `regions(content)`; the compact gamepad threshold (G.24).
- The song panel's expanded layout (G.28, G.33): the chevron only adds a button at the tab row's right end; nothing moves.
- Tab counts: the 1280×800 kittest rigs count as compact (their content is a hair under 1280; `main_screen.rs:150–152` uses 1320 for "full"), so the chevron appears there: G.25 `TABS_TO_PANEL` 10 → 11 and the Tab-count comments in `stop_app.rs`, `gamepad_app.rs`, `button_states.rs`, H.36 step 1c's note in the test plan.
- G.18/G.19 Button lists (the chevron is a new Button with no song when compact).
- `c30_one_parser` (no serde/toml outside the core profile module).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 where | G.38 (flag ignored at ≥ 1280); G.39 chevron only when compact; G.40 widen keeps the flag |
| 2 chevron | G.39 rect, node, colour; G.40 click collapses |
| 3 rail | G.39 rects, icons, tooltips (hover and focus), disabled, AccessKit; G.38 region widths |
| 4 expand + focus | G.40 each icon → focused control; chevron ↔ chevron focus |
| 5 persisted | C.42 file handling; G.40 save line and a fresh app starting collapsed |
| 6 tab order | G.40 Tab through the rail; G.25 updated count |
| 7 nothing else | G.40 Listen and STOP collapsed; the existing suites green |
| 9 manual | H.42 |

### Anti-flake (E4-A4)

Bounded polls (20 s, `yield_now`) for the `settings` log lines and the job result; no sleep. Tooltip tests set `tooltip_delay = 0.0`. Kittest with a high `max_steps`. A focus request lands one frame later: step at least twice before asserting focus. Temp dirs per test, removed on drop.

### E4-A5

No release or STOP logic changes. The settings job result is drained in `App::logic` (first pass), so a hidden window still logs it.

### E4-A6

No new dependency (hand-written `key = value`, `directories` and `crossbeam-channel` already in `ocb-services`).

### Previous story intelligence (5.10–5.11)

- The red-proof script must give a restored file a fresh mtime (5.11: cargo kept the mutated build).
- A test that uses a constant from the code under test cannot catch a change to that constant: use literals for the expected geometry (5.11 R17).
- New Buttons change G.18/G.19 lists; disabled Buttons still have nodes.
- `ui.scope_id()`, not the deprecated `ui.id()`.
- Tooltips in egui are hover-only; focus needs explicit code.
- AccessKit names are words; Buttons without a song still appear in node lists.

### Deferred, not in this story

- Settings beyond `song_rail` (Story 5.13: countdown, volume, profile fields).
- Per-song memory, Recent (Epic 10).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure), `ocb-services` (fs lives here), `ocb-audio`, `ocb-app`. Exact pins, no `[workspace.dependencies]`.
- G.13: no `.send(` `.recv()` `.join()` or fs in `gui/src`; tests never call `App::new(` and never touch the real config dir.
- G.11: filled paths only in `paint.rs` (symbols go through `paint::fill_convex`). G.1: fixed whole-point line heights. AccessKit names are words only. Clippy denies unwrap/expect/panic/indexing in library code.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.12; UX-DR5, UX-DR6, UX-DR19; AD-17]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:27, 54, 196, 282, 308, 315, 400–402; DESIGN.md:190–193, 227–231, 531–539, 579–591, 658–659, 712, 730]
- [Source: app/services/src/profiles.rs:6–46; app/gui/src/ui/layout.rs; ui/song_panel.rs; ui/symbols.rs; ui/theme.rs:133–197, 573–599; app/core/tests/profile.rs:507 (c30_one_parser); _bmad-output/implementation-artifacts/5-1-mapping-profile-module.md:249]

## Tasks / Subtasks

- [x] Task 1: C.42 `ocb_services::settings` — parse/write `key = value`, keep other lines, ignore bad files, atomic write, `Store`, save job (red first) (AC 5)
- [x] Task 2: G.38 `layout::regions_with` and the song region width; `main_screen` wiring (AC 1, 3)
- [x] Task 3: the four symbols, `components::song_rail`, G.3; the rail (`ui::song_rail`), the collapse chevron in the tab, tooltips on hover and focus, stable focus ids (AC 2, 3, 4); G.39
- [x] Task 4: App — load at start, the flag, the save job and its drain, focus requests, the outputs; G.40; G.25/G.18/G.19 counts on purpose (AC 4–7)
- [x] Task 5: docs (test plan C.42/G.38/G.39/G.40/H.42, DESIGN spec, EXPERIENCE, README), red proofs, green, push, CI
- [x] Task 6: manual check with the owner (macOS), recorded as H.42

### Review Findings (2026-11-29)

Review of `4b25d4d..9a05f51` with `gds-code-review`, run without the owner. Three layers ran in parallel: Blind Hunter, Edge Case Hunter and Acceptance Auditor. After removing duplicates there are 0 high, 5 medium and 10 low findings: 3 decisions, 10 patches, 2 deferrals and 4 dismissals. The owner delegated the three decisions; the patch items are action items.

**Checks that passed:** clippy; the `settings`, `song_rail_ui` and `song_rail_app` tests; G.13 (no `.send(`, `.recv()`, `.join()` or fs in `app/gui/src`), G.26 (key input only in `ui::keyboard`), G.11 (filled paths only through `paint::fill_convex`; the four new symbols convex, their ink inside the 20 pt box); no `unwrap`/indexing in library code; no `toml`/`serde` added; tests use temp dirs and never call `App::new(`.

**Dismissed (4):**
- **The focus request is lost if a dialog is open, not deferred.** AC 4 asks for no focus request while a dialog is open; dropping it is the specified behaviour.
- **`Id::unique` ids collide if the panel or rail is drawn twice.** Only one main screen exists; the gallery draws neither.
- **`focus_inside` misses a focused track-picker popup outside the panel rect.** The popup closes when the chevron is clicked, and the previous frame's `panel_focus_inside` covers the mouse path; no concrete failure.
- **CRLF, the final newline and the `song_rail` line's trailing comment are normalised on a rewrite.** D1 replaces the `song_rail` line and keeps the other lines' content; only line ends change (a CRLF test was still added).

- [x] [Review][Decision → owner (delegated): comment out unparseable lines, amend D1] **medium**: a rewritten "ignored" file stays ignored, so the rail state never survives a relaunch [services/src/settings.rs `with_song_rail`, `parse`, `load_from`]
  - **Problem:** D1 kept a line that could not be parsed verbatim, so the rewritten file failed `parse` again on every launch (a bad line, `[ui]`, a quoted key, `1_000`, `1.5`, a string, a duplicate key, a BOM).
- [x] [Review][Decision → owner (delegated): move it aside to `settings.toml.bad`, amend D1 and AC 5] **low**: a file ignored for a read error is replaced whole on the first toggle, with no warning [settings.rs `load_from`]
- [x] [Review][Decision → owner (delegated): keep, dismissed] **low**: the AccessKit description is the tooltip verbatim (`%`, `·`, `−`), not "words only" — "words only" covers the node names; the descriptions are the tooltip text by design (AC 3)
- [x] [Review][Patch] **medium**: a rail tooltip shown on focus suppresses every later hover tooltip in the main screen's layer (Listen, the compact gamepad) [gui/src/ui/widgets.rs `icon_button`]
- [x] [Review][Patch] **medium**: a UTF-8 BOM makes the file permanently ignored [settings.rs `parse`]
- [x] [Review][Patch] **medium**: saves still queued at exit are dropped, so the file can keep an older state than the app showed [app.rs `on_exit`, `Jobs::shut_down`]
- [x] [Review][Patch] **low**: a save refused because the queue is full, or failed on the thread, is never retried [app.rs `set_rail`, `settings_drain`]
- [x] [Review][Patch] **low**: two app instances share the fixed temp name `settings.toml.tmp` [settings.rs `save_to`]
- [x] [Review][Patch] **low**: the Track tooltip can read "Track: " with nothing after it [gui/src/ui/song_rail.rs `state`]
- [x] [Review][Patch] **low**: the disabled Tempo icon shows a darker patch where the needle crosses the body (opacity per shape) [widgets.rs `icon_button`]
- [x] [Review][Patch] **low**: undeclared deviations: the quoted `reason="…"` log values; the README's "stable ids the rail focuses" claim [settings.rs, app/README.md]
- [x] [Review][Patch] **medium**: weak or missing tests (these hid the first decision and the tooltip finding): no relaunch after a rewrite, no BOM / CRLF rewrite / duplicate-key rewrite, no shutdown with queued saves, no temp-file failure; the focus tooltips only for Open and Tempo at one size and ppp, "under the button" checked loosely, no hover-while-focused case; the 45 % state checked as "not muted"; no dialog-guard test; the Tab order never with an enabled Track
- [x] [Review][Patch] **low**: the exit joins the settings thread with no time limit [app.rs `on_exit`]
- [x] [Review][Patch] **low**: the README gallery line still says "the 12 symbols" (19 now) [app/README.md] (raised as a deferral; fixed, one word)
- [x] [Review][Defer] **low**: the atomic write's durability and semantics: no fsync of the parent directory after the rename (after a crash on ext4/XFS the old or an empty file may come back), a symlinked `settings.toml` is replaced by a regular file, the new file gets umask permissions — the same as the `profiles` writes; a cross-module fix for both, not specific to this story

#### Resolution (2026-11-29)

**Fixed:**

| Finding | Fix | Red proof |
|---|---|---|
| Rewritten ignored file stays ignored | `with_song_rail` comments out each line `check_line` rejects and a later duplicate of any key (`# ignored: <line>`); the result always parses. D1 amended. | R1, R2 |
| Unreadable file replaced whole | `SettingsFile.unreadable` (set when the read failed); `save_to` re-reads and, if still unreadable, renames it to `settings.toml.bad` (replacing an older one) before writing; a failed rename writes nothing and returns `cannot move the unreadable file aside: …`. The app logs `settings moved to=settings.toml.bad reason="…"` before `saved`. D1 and AC 5 amended. | R5, R6, R7, R13 |
| AccessKit descriptions with `%`, `·`, `−` | Kept (owner decision): descriptions, not names; the names are words. | — |
| Focus tooltip hides hover tooltips | While focused, `Popup::from_response(..).kind(PopupKind::Tooltip)` (as `status_strip::show_tooltip`), which does not take the layer's tooltip slot; `Tooltip::for_widget` on hover otherwise. | R14b, R15, R16 |
| BOM | `parse` drops a leading U+FEFF; CRLF was already read (`str::lines`), now tested through a rewrite. | R3, R4 |
| Queued saves dropped at exit; no retry | `settings::Saver` replaces the `Jobs` queue: one slot with the newest file (never refused while the thread lives), retries after 100 ms and 500 ms (a newer file or the shutdown ends the wait), the pending file written at shutdown. | R9, R10, R11 |
| Unbounded exit join | `Saver::shut_down(limit)` polls like the audio exit; `App::shut_down_settings` with `SETTINGS_EXIT_LIMIT` (500 ms) in `on_exit`. | R12 |
| Shared temp name | `temp_path(path, seq)` = `settings.toml.<pid>.<seq>.tmp`, opened with `create_new` (a stale name skipped), only that path removed. | R8 |
| Empty Track tooltip | `track_label()` empty or `None` → "Track: none". | R18 |
| Disabled icon overlap | Disabled icons painted in one solid colour (the idle colour blended 45 % over `panel`), no painter opacity. | R17 |
| Undeclared deviations, README | Recorded in the Completion Notes; README reworded (the controls request the focus themselves; the stable ids listed as they are), "19 symbols". | — |
| Weak tests | `c42_rewrite_of_an_ignored_file_loads`, `c42_bom_and_crlf`, `c42_unreadable_file_is_moved_aside`, `c42_temp_file_cannot_be_created`, `c42_newest_save_wins_and_shutdown_writes_it`, `c42_failed_save_is_retried`, two writers in `c42_atomic_write`; `g39_tooltips_on_focus` for all four icons at both sizes and ppp 1 and 2 with the frame 3–5 pt under the button; `g39_focus_tooltip_leaves_hover_tooltips`; `g39_disabled_states` checks the exact opaque colour from literals; `g39_track_tooltip_never_empty`; `g40_fresh_app_and_bad_file` relaunches after each rewrite and covers the move aside; `g40_exit_writes_the_newest_state`; `g40_no_focus_request_under_a_dialog`; `g40_tab_order_through_the_rail` with the MIDI file (Track a stop). | R1–R20 |

**Deferred:** no directory fsync after the rename, and a symlinked settings file replaced by a regular file (also umask permissions): the `profiles` writes behave the same; worth one fix for both modules (a durability helper), not this story's.

**R19 stayed green:** removing both app guards (the `!dialog` check at the expand and the filter at the draw) still leaves the focus alone, because egui 0.37 itself refuses focus to a widget under a modal layer (`Memory::top_modal_layer`); a click under the open dialog never reaches the rail at all. The guards stay as a defence; `g40_no_focus_request_under_a_dialog` pins the behaviour (no focus under the dialog and none after it closes).

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation applied to the source, the named test run, the source restored with a fresh mtime. Script `red5_12.py` (output `red5_12.out`) in the session scratchpad. All 29 red, each at the assertion the mutation targets (no compile error counted as red); none stayed green.

| # | Mutation | Red test |
|---|----------|----------|
| C1 | a missing file reported as loaded | `c42_missing_file_is_the_defaults` |
| C2 | the `song_rail` value ignored | `c42_reads_song_rail` |
| C3 | a key given twice accepted | `c42_bad_files_are_ignored` |
| C4 | the size cap changed (64 000 bytes) | `c42_oversized_file_is_refused` |
| C5 | a rewrite drops the other lines | `c42_rewrite_keeps_other_lines` |
| C6 | the parent dir not created | `c42_round_trip` |
| C7 | the temp file left after a failed write | `c42_atomic_write` |
| C8 | the `saved` line wording | `c42_log_lines` |
| C9 | the save job reports the defaults | `c42_save_job` |
| L1 | the rail as wide as the panel | `g38_collapsed_song_rail` |
| L2 | the rail from 1280 pt up | `g38_collapsed_song_rail` |
| U1 | the collapse chevron at full width | `g39_collapse_chevron_only_when_compact` |
| U2 | the button gap 6 pt | `g39_rail_rects` |
| U3 | a focused icon not amber | `g39_icon_colours_and_focus_ring` |
| U4 | " auto" instead of " (auto)" | `g39_tooltips_on_hover` |
| U5 | the tooltip on hover only | `g39_tooltips_on_focus` |
| U6 | the icons enabled with no song | `g39_disabled_states` |
| U7 | the collapse not reported | `g39_outputs_and_tab_order` |
| U8 | the BPM field not focused | `g39_focus_targets` |
| U9 | the rail icon token `text` | `g3_song_rail_tokens` |
| U10 | a duplicate glyph (Tempo = Track's) | `distinct_glyphs` |
| U11 | no collapse chevron (G.19's Button list) | `g19_accesskit` |
| A1 | a save loses the file's other lines | `g40_chevrons_collapse_expand_and_save` |
| A2 | no focus after an icon expand | `g40_icons_focus_their_controls` |
| A3 | the previous frame's panel focus ignored (a mouse collapse) | `g40_collapse_moves_the_focus` |
| A4 | the stored flag not applied at start | `g40_fresh_app_and_bad_file` |
| A5 | the rail from 1280 pt up | `g40_wide_window_keeps_the_flag` |
| A6 | disabled icons focusable | `g40_tab_order_through_the_rail` |
| A7 | Listen off while collapsed | `g40_listen_and_stop_collapsed` |

After the implementation: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` 762 passed on two runs, `cargo-deny check` ok (advisories, bans, licenses, sources), `--smoke-test` printed `OCB_SMOKE ok`.

Review fixes (2026-11-29), red proofs (`red5_12r.py`, output `red5_12r.out`):

| # | Mutation | Red test |
|---|----------|----------|
| R1 | an unparseable line kept verbatim on a rewrite | `c42_rewrite_of_an_ignored_file_loads`, `g40_fresh_app_and_bad_file` |
| R2 | a later duplicate key kept on a rewrite | `c42_rewrite_of_an_ignored_file_loads` |
| R3 | the BOM not stripped | `c42_bom_and_crlf` |
| R4 | lines split on LF only (CR kept) | `c42_bom_and_crlf` |
| R5 | an unreadable file not moved aside | `c42_unreadable_file_is_moved_aside`, `g40_fresh_app_and_bad_file` |
| R6 | moved aside on every save (no re-read) | `c42_unreadable_file_is_moved_aside` |
| R7 | written anyway when the move fails | `c42_unreadable_file_is_moved_aside` |
| R8 | one fixed temp name | `c42_atomic_write` |
| R9 | an older pending save kept instead of the newest | `c42_newest_save_wins_and_shutdown_writes_it` |
| R10 | the pending save dropped at shutdown | `c42_newest_save_wins_and_shutdown_writes_it` |
| R11 | no retry | `c42_failed_save_is_retried` |
| R12 | the exit does not wait for the settings thread | `g40_exit_writes_the_newest_state` |
| R13 | the `moved` line not logged | `g40_fresh_app_and_bad_file` |
| R14b | the focus tooltip through `Tooltip::show` (the old code) | `g39_focus_tooltip_leaves_hover_tooltips` |
| R15 | the tooltip on hover only | `g39_tooltips_on_focus` |
| R16 | the focus tooltip drawn over the button (gap −30) | `g39_tooltips_on_focus` |
| R17 | the disabled icon as stacked per-shape alpha | `g39_disabled_states` |
| R18 | an empty Track tooltip | `g39_track_tooltip_never_empty` |
| R19 | both dialog guards removed | stayed green (egui refuses focus under a modal; see the Resolution) |
| R20 | Track off for a MIDI song | `g40_tab_order_through_the_rail` |

After the review fixes: fmt, clippy clean, `cargo test --workspace` 772 passed on two runs, `cargo deny check` ok, smoke ok.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `ocb_services::settings` (new): `UiSettings { song_rail }`, `SettingsFile { lines, values }` (`with_song_rail` replaces the first `song_rail` line in place, drops a duplicate, keeps every other line verbatim, appends when there is none), `parse` (booleans and integers, `#` comments and trailing comments, keys `[A-Za-z0-9_-]`, a key given twice or an integer `song_rail` refused with `line N: …`), `load_from` → `Loaded { file, outcome: Loaded|Missing|Ignored(reason) }` (regular files of at most 64 KiB, UTF-8; an ignored file keeps the lines it read), `save_to` (parent dir created, `settings.toml.tmp`, `sync_all`, rename; the temp file removed on any error), `Store` (`real`, `at`, `none`), `spawn_saver` (the `bonooru-settings` `Jobs` thread), the `loaded` / `ignored` / `saved` / `error` lines. No `toml`/`serde`: `c30_one_parser` stays as it is, so the Story 5.1 deferred note (narrowing that scan) is no longer needed.
- `layout::regions_with(content, song_collapsed)` and `song_rail_shown` (collapsed and compact); `regions` calls it with `false`.
- Four symbols (`Folder`, `Tracks`, `Transpose`, `Metronome`; names "Open", "Track", "Transpose", "Tempo"; glyphs U+1F5C0, ☰, ⇅, ⏲ for tests only) in `Symbol::ALL` (19); `theme::components::song_rail` and `collapsible_header`; G.3 `g3_song_rail_tokens`.
- `widgets::icon_button` (transparent, the state tints on a transparent fill, icon idle/active colours, focus ring, focus-safe disabled sense, the tooltip on hover and while focused, the tooltip as the AccessKit description), `widgets::text_button_with_id`, `track_picker` now takes a stable id.
- `ui::song_rail` (new): `RailItem`, `RailView`, `RailOutput`, the pure `layout`, `state` (enabled + tooltip text), `expand_id`, `button_id`, `show`. `song_panel`: the collapse chevron after the tab text (compact only), `collapse_id`, `open_pill_id`, `track_picker_id`, `SongPanelOutput.collapse` / `focus_inside`. `main_screen`: `SongView.rail_collapsed` / `focus`, `MainOutput.rail`.
- `App`: `rail_collapsed`, `settings_file`, `settings_saver`, `focus_next`, `panel_focus_inside`; `.settings_store(store)` (load + `settings loaded|ignored` line + the save thread; `App::new` passes `Store::real()`, the test constructors have no store and no file access); `set_rail` (the save on the job thread, an error line when there is no job or the queue is full); `settings_drain` in `logic`'s first pass; the rail and chevron outputs in the first pass; `on_exit` lets a save in flight finish (`Jobs::shut_down`).
- G.19's Button list has the chevron (the `build_ui_state` harness is compact at 1280 too).
- **Deviation (D6, focus requests):** the control is focused by the widget itself (`Response::request_focus` when `SongView.focus` names it, passed in the frame after the expand), not by the app rebuilding ids. The "Auto" stepper's id depends on the region's scope id, so the app could not build it reliably; requesting from the widget needs no id plumbing and lands in the same frame the widget is drawn. The stable ids (`open_pill_id`, `track_picker_id`, `collapse_id`, `expand_id`, `button_id`) are still there (tests, and the Open… pill and picker now keep their ids). No focus request while a dialog is open (the app drops it).
- **Deviation (focus inside on a mouse collapse):** egui surrenders a focused widget's focus when the pointer clicks elsewhere, before the panel is drawn, so the panel's end-of-frame "focus inside" is false on a mouse click on the chevron. The app also remembers whether the focus was inside the panel at the end of the previous first pass (`panel_focus_inside`) and moves the focus to the expand chevron if either says so (red proof A3).
- **Deviation (Tab counts, AC 6 / "What must keep working"):** the eframe kittest rigs at 1280 × 800 are full width (their content rect is the whole window; only the `build_ui_state` harness adds the 8 pt margin), so the chevron is not there and G.25's `TABS_TO_PANEL` stays 10, as do the other Tab counts; G.40 asserts that the eframe rig at 1280 shows no chevron. The test plan's note says a compact window gains one Tab stop (eleven), 1280 and wider stays ten.
- **Deviation (log values, recorded in review):** the `settings ignored` and `settings error` lines quote and escape the reason (`reason="<text>"`, through `profiles::detail`), as the `profile` lines do, where AC 5 wrote `reason=<text>`; AC 5 amended.
- **Deviation (D6, no Auto id helper, recorded in review):** the "Auto id helper" D6 asked for was not added: with the controls requesting the focus themselves (the deviation above), nothing outside the panel needs the Auto or BPM ids. The README no longer claims stable ids for them.
- **Review 2026-11-29:** `settings::Saver` (newest-only slot, retries, bounded shutdown) replaces the `Jobs` queue (D1 amended); unparseable lines commented out and unreadable files moved aside on a rewrite (D1, AC 5 amended); unique temp names; the BOM; the focus tooltip as a plain tooltip popup; disabled icons in one solid colour; "Track: none".
- **Deviation (D3, `hint_rect`):** `main_screen::hint_rect` does not take the flag: the rail never moves the gamepad region, so the hint does not depend on it (documented on the function).
- A test-harness lesson: a kittest `step()` can run more than one frame, so the G.39 harness keeps the outputs (`expand`, `collapse`) until the test takes them, and records only the first pass's output (as the app reads it).
- Task 5's push and CI are left to the owner (instruction for this run: no commit, no push). Task 6 (H.42, the manual check on the Mac) passed on 2026-11-30 with the release build at `dfb7818`.

### File List

- `app/services/src/settings.rs` (new), `app/services/src/lib.rs`, `app/services/src/profiles.rs`, `app/services/tests/settings.rs` (new, C.42)
- `app/gui/src/ui/song_rail.rs` (new), `app/gui/src/ui/mod.rs`, `app/gui/src/ui/layout.rs` (G.38), `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/song_panel.rs`, `app/gui/src/ui/symbols.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`, `app/gui/src/ui/gallery.rs`, `app/gui/src/app.rs`
- `app/gui/tests/song_rail_ui.rs` (new, G.39), `app/gui/tests/song_rail_app.rs` (new, G.40), `app/gui/tests/design_tokens.rs`, `app/gui/tests/bottom_bar.rs`
- `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`
- `_bmad-output/implementation-artifacts/5-12-song-rail-for-small-windows.md`, `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-11-29: story created.
- 2026-11-29: implemented (Tasks 1–5: the settings file, the collapsed regions, the four symbols, the rail and the collapse chevron, the app wiring, C.42, G.38, G.39, G.40, docs); manual check H.42 pending (Task 6).
- 2026-11-29: code review handled (5 medium and the low items fixed, 1 deferred, 4 dismissed with reasons; the three decisions taken by the owner: unparseable lines commented out, unreadable files moved aside to `settings.toml.bad`, AccessKit descriptions kept; D1 and AC 5 amended).
- 2026-11-30: H.42 passed on macOS (release build at `dfb7818`); Task 6 done; story done.
