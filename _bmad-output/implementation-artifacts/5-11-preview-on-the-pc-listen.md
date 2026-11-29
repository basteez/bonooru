---
baseline_commit: 586910e
---

# Story 5.11: Preview on the PC (Listen)

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want to hear the song on my PC from the cursor,
so that I can check it before sending anything to the Switch (FR-12, FR-21).

Source:
- `epics.md` › Story 5.11 (UX-DR32, UX-DR33, UX-DR34, UX-DR61, UX-DR64; also UX-DR20, UX-DR21, UX-DR39, UX-DR47).
- Architecture: AD-16 ("The core renders it into a buffer, and the audio adapter plays it"; "The UI thread never blocks on I/O"), AD-18 audio output (`ARCHITECTURE-SPINE.md:306`), the hexagonal layering (`:28–36`), the `preview` core module (`:354`, `:391–396`, `:436` CAP-9), `app-stack-options.md:16` (rodio 0.23.0; "the audio thread's sample counter is the preview clock").
- `EXPERIENCE.md:99, 142, 152, 163, 172, 183, 184, 199, 237, 272, 278, 308, 361`.
- `DESIGN.md:274–277` (`transport-button`), `308–310` (playhead), `413–425` (`button-listen`, `fairy-orb-icon`), `426–430` (`button-disabled`), `447–454` (bottom bar, big button), `642–643` (digit cells, painted glyphs), `695` (button states), `714–716`, `732–734`, `784`.
- Mocks: `mockups/key-dialogs.html` / `key-editor-staff.html` bottom bar (`.bottom .big .secondary .listen`, CSS lines 107–119) with the orb SVG (`key-editor-staff.html:348`), and the transport (`.transport .tbtn .time .pv`, lines 93–96).
- Spike: `spikes/app-egui/SPIKE-REPORT.md:18, 46, 50, 83` (custom `rodio::Source`, atomic sample counter as the clock, 4 ms ramps, AirPods open failure on first try).

**This story has a manual part:** a listening check on the Mac (and a build-and-listen check on the Linux VM). Claude stops before it and guides the owner one action at a time.

## Acceptance Criteria

1. **Preview from the cursor (AC 1 of the epic; UX-DR32, AD-16).**
   - **Triggers:** with a song loaded, the header ▶, the Listen button and Space (outside a text field, no dialog, see AC 4) start the preview from the cursor (`App::cursor_us`).
   - **Rendering:** the core (`ocb_core::preview`) turns the compiled timeline into tones and synthesises an **original** ocarina-like timbre into sample buffers (D1, D2). The audio adapter (`rodio` 0.23.0, D3) plays them.
   - **Clock:** the playhead follows the audio clock, which is the count of frames the adapter's source has produced (D4). The Roll's playhead and the header time ("0:12 / 0:31") show the preview position while it plays, and the Roll view follows the playhead (it pages when the playhead leaves the visible span).
   - **Stop:** pressing Listen again, the header ■, Space again, or Esc / the STOP button stops it (D5). When it ends by itself or is stopped, the cursor follows the rules in D5.
   - **Nothing is sent to the Switch:** no worker command, no `pad` line, no link traffic comes from the preview.
   - **Edits during preview:** a new song, a track change or a settings result stops the preview (the timeline changed). A ruler click during preview restarts it from the new cursor.
2. **Header transport (UX-DR20).** The ▶ and ■ circles (26 pt, ink 1 pt outline, `transport-button`) become real buttons.
   - **▶** is enabled with a song while the preview is idle; **■** is enabled while the preview plays. Disabled ones keep today's 45 % look and are not focusable (so G.25's `TABS_TO_PANEL = 10` holds with no song).
   - Enabled ones get the parchment hover/pressed tints (`DESIGN.md:695`, applied to the outline circle) and the parchment focus ring (`focus-ring-on-parchment`).
   - AccessKit: Buttons named "Play preview" and "Stop preview" (words only).
3. **Listen button (UX-DR33, UX-DR64).** It sits in the bottom bar's reserved `listen` slot (`bottom_bar::BarLayout.listen`, slot 2, 190×60 at `16 + 2 × (190 + 14)`).
   - **Look:** `button-listen`: `well` fill, 1 pt `rim` border, `rounded.xl` (12), `text` foreground, 22 pt side padding, the 22 pt **fairy-orb icon**, 12 pt gap, then "Listen" (`button-lg`, 17 pt) over "on this PC" (`button-lg-sub`, 12.5 pt, 85 %). Hover / pressed: `#3e3224` / `#22180f` with rim `#ab854b` / `#826232`. The focus ring on dark.
   - **Fairy-orb icon (DESIGN.md:420–425, 734):** an amber glow behind a round cream core (`on-ember`, r 3.4 at (11, 12) in a 22 box; glow: amber circle r 5.5 at 75 % with `paint::paint_glow`), **one** pair of leaf wings angled up (ellipses rx 4.6 ry 2.5 at (6.6, 7.4) rotated −35° and at (15.4, 7.4) rotated +35°, `text` fill at 22 %, 1 pt `text` stroke at 85 %), and two amber sparkle dots (r 1 at (5.2, 17.2); r 0.7 at (2.8, 19.6) at 70 %). Convex shapes only (D8). Never two wing pairs, no blue/white, no face.
   - **Disabled** with no song: `button-disabled` (45 %, no glow; the orb loses its glow too), tooltip "Load a song to enable Listen.", not focusable.
   - **Enabled** tooltip: "Preview the song on this PC (Space). Nothing is sent to the Switch."
   - **Pressing it while playing stops the preview.** The label stays "Listen". While playing, its AccessKit node is toggled on.
   - AccessKit: Button "Listen" with the tooltip as its description. **No copy anywhere refers to the orb** (not in names, tooltips, logs, docs or test names: call it the "Listen icon" in code and docs).
4. **Space (UX-DR61).** `keys.listen` from `keyboard::frame_start` (already routed and consumed, Story 4.7) toggles the preview. Space is consumed at frame start and never activates a focused button (G.26 already pins the consumption; this story adds the action). A dialog open or Alt held blocks it (the keyboard module already gives no `listen` then). Typing a space in a text field (the BPM field) does nothing to the preview.
5. **Audio failure (UX-DR34, AD-18).** When the output can't be opened, or the stream fails while playing (e.g. a Bluetooth profile switch):
   - the preview stops (or never starts) and the note-view header shows **"Can't open the audio device."** with a **Retry** button, between the time readout and "Preview · PC only" (D7);
   - Retry tries to open the output again and, on success, starts the preview from the cursor;
   - while the error shows, the adapter re-opens the output by itself when the default output device changes (D6) and the message goes away (no auto-play);
   - there is **no silent fallback**: the app never shows a playing state without an open output.
6. **Threads and guards.** The UI thread never blocks on audio: opening the device, starting and stopping happen on the audio thread (D3). The GUI talks to it only through non-blocking calls (G.13 stays green). The headless CI smoke runs never open an audio device (the output opens lazily on the first play).
7. **Tests:**
   - **C.41** (core, `core/tests/preview.rs`): tones from a timeline (press → release at the next state change; a re-pressed note gives two tones; the modifier-lead offset is removed so tones are in song time; dropped and too-short notes give no tone); the synth starts from any `from_us` (tones before it are skipped, a tone in progress starts mid-way with a short fade-in); deterministic output; peak ≤ 1.0; the first and last samples of a tone are near 0 (no click); silence between tones; the total length is the last tone's end plus the release tail; the purity gate C.4 stays green.
   - **G.35** (harness, UI): the Listen button's rect in its slot, its look and the Listen icon's shapes (one wing pair: exactly two ellipse polygons, the core and glow circles, two sparkle dots), its disabled state with no song, the tooltips, its AccessKit node (name, description, toggled while playing); the header ▶ / ■ as Buttons named "Play preview" / "Stop preview" with their enabled states; the error line and Retry in the header; fixed line heights at ppp 1–2.
   - **G.36** (in the app with a **fake** audio backend; wait for log lines): each trigger (▶, Listen, Space) starts the preview from the cursor with a `preview play` line (amended in review: was `preview start`); Listen / ■ / Space / Esc stop it with a `preview end` line; the playhead and time follow the fake clock; the view pages with the playhead; an end of song sets the cursor per D5; a new song, a track change and a settings result stop it; an open failure shows the error line and Retry, Retry recovers; a device change clears the error; Space with the BPM field focused does nothing; no `pad` line and no worker command during preview.
   - **G.37** (in `ocb-audio`, fake output): the audio thread's state machine (lazy open, play, stop, end, open failure, stream error → failed, poll for a default-device change while failed → reopened, shut down within its limit).
   - Each new or changed test has a red proof (E4-A3). The anti-flake rules apply (E4-A4).
8. **Manual (owner; H.41).**
   - **macOS (release build):** load an example and listen with ▶, Listen and Space; the timbre sounds like a soft ocarina-like tone, original, with no clicks; the playhead stays with the sound by ear; stop with ■, Listen, Space and Esc; move the cursor and listen from there; change the transpose and tempo and listen again. Then the failure path: start the preview on Bluetooth headphones and switch the output (or unplug/replug wired headphones) and check the error line, Retry, and the reopen on a device change. Eye check of the Listen button and its icon against the mock.
   - **Linux (`bonooru-linux` UTM VM):** build with `libasound2-dev` installed and run: Listen plays through the VM's audio, or the error line shows if the VM has no audio device. No crash either way.
9. **Docs and CI:**
   - `.github/workflows/app.yml`: add `libasound2-dev` to the ubuntu app job's apt step and update its comment ("ALSA returns with Story 5.11"). The `probe-artifacts` job stays as is: audio must not enter `ocb-probe`'s graph (D3).
   - `docs/test-plan.md`: C.41, G.35, G.36, G.37, H.41; G.26's row notes that Space now toggles the preview.
   - `EXPERIENCE.md`: D5 (what stops the preview and where the cursor goes), D7 (the error line), the Listen toggle resolved.
   - `DESIGN.md`: one draft line for the header error line and Retry, and for the transport buttons' enabled states.
   - `app/README.md`: the `ocb-audio` crate, `ocb_core::preview`, the `ui::bottom_bar` Listen slot, the header transport, the `preview` log lines, and the Linux build dependency.

## Dev Notes

### Decisions

- **D1 Tones from the timeline (core).** `ocb_core::preview::tones(&Timeline, &Profile) -> Vec<Tone>` with `Tone { start_us: u64, end_us: u64, pitch: u8 }`. A tone starts at an event with `note: Some(n)` and ends at the next event whose `state.buttons` differ (or at the next press, whichever comes first). The timeline is what the Switch would get, so dropped and too-short notes are silent and re-presses are audible, which is the point of a dry run (FR-12). **Time base:** each event's `t_us` is `frame + modifier_lead_frames` ahead of song time (`pipeline/timing.rs:396`), so subtract `round(modifier_lead_frames × 1e6 / frame_rate)` (saturating) to land in the Roll's song time. `Timeline.lead_us` (the START lead) is not part of `t_us` and is ignored. **Amended in review (2026-11-29):** a tone ends at the first later event that releases **its own** button or presses another note (not at any change of `state.buttons`: a modifier set for the next note no longer cuts the tone one lead early); with no releasing event it ends at the timeline's last event.
- **D2 The synth (core, original timbre).** `ocb_core::preview::Synth::new(tones, from_us, sample_rate)` with `fill(&mut self, out: &mut [f32]) -> usize` (mono, returns the frames written, 0 at the end) and `position_frames()`. It is a pure, deterministic oscillator, chunk by chunk, so a long song never needs one huge buffer (a 35-minute timeline at 48 kHz would be 400 MB). The timbre is **original**: a sine fundamental plus a weak 2nd (≈ 0.12) and 3rd (≈ 0.05) harmonic, a 20 ms attack and a 40 ms release (raised-cosine), a gentle vibrato (5 Hz, ±0.25 %) that fades in after 150 ms, and a soft breath noise at about −30 dB from a fixed-seed integer LCG during the attack. Peak gain 0.5 before the volume. Equal temperament, A4 = 440 Hz. A tone that starts before `from_us` and is still sounding starts mid-way with a 4 ms fade-in. Floats are allowed in core (only the banned identifiers matter: no `io`, `os`, `thread`, `Instant` etc., even in doc comments — C.4). **Amended in review (2026-11-29):** the breath noise is a deterministic integer mixing hash of the tone and the frame (not a running LCG), so any start point gives the same samples. `Synth::finished()` says whether every sample was written; a malformed tone (end before start) is empty.
- **D3 The adapter is a new crate `ocb-audio` (`app/audio/`).** It holds the only `rodio` dependency, so ALSA stays out of `ocb-services` and of `ocb-probe` (whose CI `check-ldd.sh` allows only libudev and libc). `ocb-app` depends on it; nothing else does. **Amended in review (2026-11-29):** there is no `Command::Retry`: Retry is a play (it opens the output when needed). Every play carries an id that `Started`/`Stopped`/`Ended`/`Failed` echo. State events are never dropped (a backlog holds them while the UI's queue is full); notes are rate-limited (one a second, `(+N more)`). Outputs report stream errors through an `ErrorSink` whose fatal flag survives a full channel. A stop fades out over 10 ms. The clock has a generation, so a stopped or replaced source never moves it. The output closes after 30 s idle.
  - `rodio = { version = "=0.23.0", default-features = false, features = ["playback"] }` (no decoders, no symphonia/MPL, no rand), `crossbeam-channel = "=0.5.17"`, `ocb-core`.
  - **One audio thread** (`bonooru-audio`), started when the app starts, owns the `MixerDeviceSink` and the `Player`. Commands in (bounded): `Play { tones, from_us, volume }`, `Stop`, `Retry`, `Shutdown`. Events out (bounded): `Started { from_us }`, `Stopped { at_us }`, `Ended { at_us }`, `Failed { reason }`, `Reopened`. A waker calls `ctx.request_repaint()` on each event (same pattern as `Jobs::spawn`).
  - **Lazy open:** the output is opened on the first `Play` (or `Retry`) with `DeviceSinkBuilder::from_default_device()?.with_error_callback(..).open_stream()` and kept open afterwards. CI's headless smoke runs never press play, so they never touch ALSA.
  - **A backend trait** (`Output`/`Backend`) hides rodio so G.37 and G.36 run with a fake that can fail on open, fail mid-stream, change the default device id, and advance a fake clock. The rodio implementation is thin and covered by H.41.
  - `AudioHandle { try_play, try_stop, try_retry, try_take, position_us(), shut_down(limit) }`. Only non-blocking calls are exposed to the GUI (G.13).
- **D4 The clock.** The adapter wraps the synth in a `rodio::Source` (mono, the sink's sample rate) that adds each frame to an `Arc<AtomicU64>` (relaxed). `position_us = from_us + frames × 1_000_000 / rate` (u128, saturating). This is the clock of what was rendered, about 50 ms ahead of what is heard (rodio's fixed buffer; spike: 9–20 ms behind wall clock with no drift). No latency compensation in this story; H.41 checks it by ear. While the preview plays, the app calls `ctx.request_repaint_after(16 ms)` so the playhead moves at about 60 Hz (the spike measured 120 Hz at ~18 % of a core; 60 Hz is enough).
- **D5 Stop rules and the cursor.** **Amended in review (2026-11-29):** the controls show playing only after `Started` (▶ on only when idle, ■ on only while playing, Listen toggled only while playing). A press while a stop is on its way does nothing, so the next one continues from the stop point. A ruler click while playing is a stop (`reason=ruler`, the cursor stays at the click) followed by a start from the click. The end of the song leaves the cursor where it was (it never moves while playing). With the cursor at the end, a start plays from 0. Anything that takes the cursor while a stop is on its way (a ruler click, a song result) keeps the stop from moving it.
  - Stops: Listen while playing, ■, Space while playing, Esc / STOP (the existing `request_stop` path also stops the preview; "Esc stops at any time"), a new song (Opened), a track result, a settings result, an audio failure. A ruler click during preview stops and restarts from the new cursor.
  - **A user stop** (Listen, ■, Space, Esc/STOP) leaves the cursor at the stop point (like Play's interruption rule in Story 6.6), so the next Space continues from there. Log `song cursor us=<n> source=preview`.
  - **The end of the song** puts the cursor back where the preview started, so Space replays the same passage.
  - **An edit or a failure** leaves the cursor where it was before the preview (the old position may not exist in the new timeline; the Settings drain already rescales the cursor).
  - The header ▶ starts and ■ stops; ▶ is disabled while playing and ■ while idle (AC 2).
- **D6 Device changes.** On macOS and Windows a stream on the default device follows the system default by itself (cpal 0.18: CoreAudio sends `DeviceChanged` as information; WASAPI reroutes silently). A sample-rate change (Bluetooth A2DP → HFP) gives `StreamInvalidated`, and an unplugged device gives `DeviceNotAvailable`: the error callback forwards these to the audio thread, which drops the sink, sends `Failed` and enters the failed state. **While failed** the thread polls the default output device id about every 1 s (`cpal` via `rodio::cpal`: `default_host().default_output_device()` and its id) and, when it changes or appears, reopens and sends `Reopened` (the header line goes away, nothing plays). `DeviceChanged` and `Xrun` are only logged. On Linux (ALSA) there is no auto-reroute; the poll is the only recovery besides Retry. **Amended in review (2026-11-29):** after a **stream** failure any default device reopens on the next poll (a sample-rate change keeps the same device); after an **open** failure only a new one. A fatal error while idle is a note, not a failure (nothing was playing; the next play reopens). A watchdog fails a play whose clock stands still for 3 s (sleep and wake, a drop-out): "the audio output stopped".
- **D7 The header error line.** In the 40 pt note-view header, after the time readout: a 3 pt `ember` bar, then "Can't open the audio device." in 12.5 pt / 600 `ink` (ember text on parchment is only 3.98:1, too low for small text), then a **Retry** pill (ink 1 pt outline, `rounded.full`, 12.5 pt / 600 ink, padding 2/10) with the parchment focus ring. AccessKit: a Label with the message and a Button "Retry". "Preview · PC only" stays right-aligned; if the header is too narrow for both, "Preview · PC only" hides first. Draft in DESIGN.md.
- **D8 Painting the Listen icon.** egui has no rotated ellipse: build each wing as a convex polygon (24 points on the rotated ellipse) and fill it with `paint::fill_convex` (G.11), then stroke the same closed polyline with `paint::stroke` (1 pt floor). The core and sparkles are `circle_filled`; the glow is `paint::paint_glow` on the amber circle (it only supports circles and rounded rects). Add `Symbol::ListenOrb` only if it fits `symbols.rs`; otherwise a `paint::paint_listen_icon(painter, rect, enabled, ppp)` helper. Name it "Listen icon" (AC 3: no copy refers to the orb; the DESIGN token name `fairy-orb-icon` is fine in theme constants).
- **D9 Volume.** A constant `PREVIEW_VOLUME = 0.8` in `ocb-app` passed with each `Play`. Story 5.13 adds the setting.
- **D10 Log lines (kind `preview`).** `preview start from_us=<n> trigger=<listen|header|space|retry|ruler>`, `preview stop at_us=<n> reason=<listen|header|space|stop|song|track|settings|ended|error>`, `preview device open rate=<n>`, `preview device error reason=<text>`, `preview device reopened`. No orb wording. **Amended in review (2026-11-29):** the lines are `preview play from_us=<n> trigger=<…>` and `preview end at_us=<n> reason=<…|ruler|…>` (not start/stop: `stop` is a log kind of its own and `kind_texts` matched `preview stop` as a STOP line), plus `preview device note text=<text>` and `preview refused reason=queue_full`; a missing audio thread logs `preview device error reason=no audio thread` and shows the header line.

### Where things go

- **`app/core/src/preview.rs`** (new; `pub mod preview;` in `lib.rs`): `Tone`, `tones`, `Synth`. Tests `core/tests/preview.rs` (C.41).
- **`app/audio/`** (new crate `ocb-audio`, add to the workspace members): `lib.rs` (`AudioHandle`, `spawn(backend, waker)`, commands/events), `thread.rs` (the state machine), `rodio_backend.rs` (the real output, the counting `Source`, the error callback, the default-device poll), `fake.rs` behind a `fake` feature (also used by `ocb-app`'s dev-dependencies). Tests `audio/tests/audio_thread.rs` (G.37). Same lints as the workspace; no `unwrap/expect/panic/indexing` in library code.
- **`app/gui/src/app.rs`:** an `audio: Option<AudioHandle>` field and a `preview: Option<Preview { from_us, trigger }>` state. `App::build` spawns the audio thread with the system backend (lazy, opens nothing); a builder `.audio_backend(backend)` replaces it in tests. `App::logic` drains audio events every pass (so a hidden window still sees `Ended`/`Failed`, like `link.drain`; E4-A5 spirit). `request_stop` also stops the preview. `song_drain` stops it on Opened/Track/Settings. `on_exit` shuts the audio thread down within a limit. Accessors for tests: `preview_playing()`, `preview_position_us()`, `audio_error()`.
- **`app/gui/src/ui/note_view.rs`:** the transport becomes two buttons (`ui.interact` with ids, senses per AC 2), the time readout shows the preview position while playing, the error line and Retry (D7). `NoteViewView` gains `preview: PreviewView { playing, position_us, error: Option<&str> }`; `NoteViewOutput` gains `play`, `stop`, `retry`.
- **`app/gui/src/ui/roll.rs`:** `show` takes the playhead position separately from the cursor (the playhead is drawn at the preview position while playing, else at the cursor). Paging: when the playhead passes the right edge, `start_us = playhead − 10 % of the span`, clamped.
- **`app/gui/src/ui/bottom_bar.rs`:** `show(ui, bar, &BarView { listen_enabled, listen_playing })` draws the Listen button in `layout.listen`; `BottomBarOutput` gains `listen_clicked`.
- **`app/gui/src/ui/widgets.rs`:** a `big_button` helper for the secondary style (it can share the frame and text layout with `stop_button`, which must not change look: G.10 / G.20 pins), with the icon callback, the state tints, the focus ring, the tooltip and the AccessKit node.
- **`app/gui/src/ui/paint.rs`:** the Listen icon (D8).
- **`app/gui/src/ui/theme.rs`:** components `button_listen`, `fairy_orb_icon` (size 22 and the geometry), `header_error` (bar 3, padding), `retry_pill`; G.3 checks the DESIGN.md-backed fields.
- **`app/gui/src/ui/main_screen.rs`:** wire `SongView`/`MainOutput` for the new outputs.
- **`app/gui/src/stop.rs`** or a new `preview.rs` copy module: the copy strings ("Listen", "on this PC", the two tooltips, "Can't open the audio device.", "Retry", "Play preview", "Stop preview").
- **CI:** `.github/workflows/app.yml` ubuntu app job apt step: add `libasound2-dev`.

### Existing code to reuse (read before writing)

- `ocb_core::pipeline::{Timeline, TimedState, NoteRef}` (`pipeline/timing.rs:31–61`), `Profile.frame_rate` and the modifier lead (`profile.rs:226`; bundled `profiles/oot-switch2-1.1.1.toml:39, 85`).
- `ocb_services::jobs::Jobs::spawn` (`services/src/jobs.rs:35`) for the thread + bounded channels + waker pattern, and `worker.rs` `shutdown(limit)` (`:1382`) for a bounded shutdown.
- `keyboard::frame_start` → `FrameKeys.listen` (`ui/keyboard.rs:293–306`); `app.rs:1191` already notes "`listen` (Story 5.11) is routed here".
- `bottom_bar::layout` (`ui/bottom_bar.rs:31`) with the reserved `listen` slot; `widgets::stop_button` / `paint_stop` (`widgets.rs:267`) as the big-button model.
- `note_view::header` transport (`ui/note_view.rs:197–222`), `time_text` (`:76`), `paint::paint_digits`.
- Roll playhead painting (`ui/roll.rs:1344–1368`), `clamp_start`, `span_us`.
- `paint::{fill_convex, paint_glow, stroke, paint_focus_ring, ButtonState}`.
- Test rig: `gui/tests/song_edit_app.rs` `Rig` (`without_link` + `.led_log`, `MemorySink`, `until` with a 20 s bound and `yield_now`), `common::kind_texts`, `common::Scheduler` (catches a missing `request_repaint_after`).

### What must keep working

- Esc / STOP still sends STOP to the worker and releases the gamepad exactly as today (G.20, G.26); stopping the preview is an extra effect, not a replacement.
- Space stays consumed with a widget focused (G.26 rows); the gamepad never sees Space.
- With no song: G.25's tab counts, G.18/G.19 node lists (a disabled Listen Button node is new: update the lists on purpose and say so), the dimmed header transport look (H.38).
- The import banner at the bottom of the card, the Roll's ruler click, pan and zoom.
- The smoke runs (`--smoke-test`, `--gallery`) on headless Linux: no audio device is opened.
- `ocb-probe` builds and its ldd check passes without ALSA.

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 preview | C.41 tones and synth; G.36 triggers, `preview play/end` lines, playhead and time from the fake clock, paging, cursor rules, stops on edits, no `pad` line / worker command; H.41 by ear |
| 2 header transport | G.35 nodes and enabled states; G.36 ▶/■ clicks |
| 3 Listen | G.35 rect, look, icon shapes, disabled, tooltips, AccessKit; G.36 toggle; H.41 eye check |
| 4 Space | G.36 Space toggles, with BPM focused nothing; G.26 green (consumption) |
| 5 failure | G.37 state machine; G.36 error line, Retry, reopen; H.41 Bluetooth / unplug |
| 6 threads | G.13 green (no blocking call in `gui/src`); G.37 shutdown within limit; CI smoke green |
| 8 manual | H.41 |

### Anti-flake (E4-A4)

- G.36 and G.37 use the fake backend and a fake clock the test advances; never assert on real time. Wait for `preview …` log lines with a bounded 20 s poll (`h.step(); thread::yield_now()`), never sleep. High kittest `max_steps`.
- The audio thread and the logger both write: assert on the set of lines, not their order across threads.
- The kittest UI harness adds an 8 pt margin: use the `Drawn` pattern for rects.
- Do a dry run of each measurement before recording it.

### E4-A5

Stopping the preview on Esc/STOP goes through `request_stop` (the existing STOP path), and audio events are drained in `App::logic`, so a hidden window still ends or fails a preview. No pad release logic changes.

### E4-A6 (new dependencies, verified online 2026-11-29)

- `rodio 0.23.0` (2026-10-11, MSRV 1.87, MIT OR Apache-2.0). API since 0.22: `DeviceSinkBuilder` / `MixerDeviceSink` (was `OutputStream`), `Player` (was `Sink`), `SamplesBuffer::new(NonZero<u16>, NonZero<u32>, data)`, f32 samples; 0.23 only bumps cpal and unifies errors as `cpal::Error` (re-exported `rodio::CpalError`). `default-features = false, features = ["playback"]` drops all decoders, symphonia (MPL-2.0) and rand. `MixerDeviceSink` and `Player` are `Send + Sync`. `Player::append` and `try_seek` can block: call them only on the audio thread.
- `cpal 0.18.2` (2026-08-16, Apache-2.0), pulled by rodio. Linux uses ALSA (`alsa 0.11`, `alsa-sys 0.4`, MIT): build needs `libasound2-dev` and `pkg-config` on Ubuntu 24.04; the run-time library is `libasound.so.2`.
- Licences in the playback-only tree are all inside `deny.toml`'s allow list (MIT, Apache-2.0, Unicode-3.0 for unicode-ident; Zlib/BSD-2-Clause only as alternatives). Run `cargo deny check` to confirm; any new licence is an owner NFR-07 decision.
- Error surfacing: only through `DeviceSinkBuilder::with_error_callback(FnMut(cpal::Error) + Send + 'static)`, which runs on the audio callback thread: forward with `try_send`, never block there.
- Sources: crates.io and GitHub for rodio and cpal (CHANGELOG, UPGRADE, `src/stream.rs`, `src/player.rs`, `src/buffer.rs`, cpal `src/host/coreaudio`, `src/host/wasapi`), docs.rs rodio 0.23.0 / cpal 0.18.2. A scratch probe with these exact features passed `cargo check` with Rust 1.100 on macOS.

### Previous story intelligence (5.7–5.10)

- Controls that show a target state at once and results that follow later (5.10 D2) — the preview state should flip at once on the click (show "playing" only when `Started` arrives, so a failed open never shows a playing state: AC 5 "no silent fallback").
- `lost_focus()` is true on two frames; Esc clears focus; egui drops the focus of a widget that stops being focusable (5.10 review): a ■ that becomes disabled after the stop loses focus, which is fine.
- G.26 forbids key input outside `ui::keyboard`: use `FrameKeys.listen`, never `Key::Space`.
- Tests poll for log lines because the logger has its own thread; count only what the test caused.
- New Buttons change G.18/G.19 lists when they exist without a song (the disabled Listen does).
- `cargo fmt` reflows code: copy red-proof patterns from the formatted source.
- Deprecated `ui.id()`: use `ui.scope_id()`.

### Deferred, not in this story

- The volume setting (5.13); latency compensation of the playhead; a Staff view playhead (Epic 9); disabling during countdown/Play (Epic 6 adds the gate; keep a single `preview_allowed()` so Epic 6 can add to it); "previews the last valid parse" with an invalid text score (Epic 9 editor).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure), `ocb-services`, **`ocb-audio` (new)**, `ocb-app` (egui 0.37, kittest), `ocb-sim`, `tools/ocb-probe`. Each crate pins exact versions; there is no `[workspace.dependencies]`.
- Architecture names the module `preview` in core and an "audio" adapter; the separate crate matches the seed's `adapters/` and keeps ALSA out of the probe (variance: the seed lists adapters inside the app; recorded here).
- G.13 (`gui/tests/worker.rs`): no `.send(` `.recv()` `.join()` `fs` in `gui/src`; add the real audio constructor (e.g. `RodioBackend::system(`) to the `test_hits` list so tests never open a real device.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`.
- G.11: filled paths only in `paint.rs`. G.1: fixed whole-point line heights. AccessKit names are words only.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 5.11; FR-12, FR-21; UX-DR20, 21, 32, 33, 34, 39, 47, 61, 64]
- [Source: architecture/architecture-bonooru-2026-11-19/ARCHITECTURE-SPINE.md:28–36, 272–285 (AD-16), 304–306 (AD-18), 354, 391–396, 436; app-stack-options.md:12, 16, 23]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:99, 142, 152, 172, 183, 184, 237, 272, 278; DESIGN.md:274–277, 308–310, 413–430, 447–454, 642–643, 695, 714–716, 732–734, 784]
- [Source: mockups/key-editor-staff.html:348 (Listen + icon SVG), key-dialogs.html CSS 93–96, 107–119]
- [Source: spikes/app-egui/SPIKE-REPORT.md:18, 46, 50, 83]
- [Source: app/core/src/pipeline/timing.rs, app/services/src/jobs.rs, app/gui/src/app.rs, ui/note_view.rs, ui/bottom_bar.rs, ui/keyboard.rs, ui/roll.rs, ui/widgets.rs, ui/paint.rs, .github/workflows/app.yml]

## Tasks / Subtasks

- [x] Task 1: C.41 `ocb_core::preview` — tones from the timeline (lead offset), the synth (red first); C.4 green (AC 1, 7)
- [x] Task 2: `ocb-audio` crate — backend trait, audio thread state machine, rodio backend with the counting source, error callback and device poll, fake backend; G.37; CI apt `libasound2-dev`; `cargo deny` (AC 1, 5, 6)
- [x] Task 3: App wiring — audio handle, preview state, triggers (▶, Listen, Space, ruler restart), stops (D5), drain in `logic`, cursor rules, repaint while playing, `preview` log lines, shutdown (AC 1, 4, 5)
- [x] Task 4: UI — header transport buttons and time from the preview clock, the error line and Retry, the Roll playhead and paging, the Listen big button and icon, theme components and G.3 (AC 2, 3, 5); G.35
- [x] Task 5: G.36 in the app with the fake backend; G.13 `test_hits`; G.18/G.19 list updates (AC 1–6)
- [x] Task 6: docs (test plan C.41/G.35/G.36/G.37/H.41 and G.26 note, EXPERIENCE, DESIGN drafts, README), red proofs, green, push, CI
- [x] Task 7: manual check with the owner (macOS listening + failure path; Linux VM build and listen), recorded as H.41

### Review Findings (2026-11-29)

Review of `586910e..f7fc48a` (PR #66) with `gds-code-review`, run without the owner. Three layers ran in parallel: Blind Hunter, Edge Case Hunter and Acceptance Auditor. After removing duplicates there are 1 high, 7 medium and 17 low findings, 2 decisions and 1 dismissal. Where the workflow would have asked a question, the reviewer chose the answer: the full diff, the decisions as written below, the patch items as action items.

**Checks that passed:** clippy; the `ocb-audio` tests; G.13 (no blocking call in `app/gui/src`), G.26 (key input only in `ui::keyboard`), G.11 (filled paths only in `paint.rs`); no `unwrap`/`expect`/`panic`/indexing in library code; AccessKit names are words; fixed line heights; no copy names the icon's figure; the UI never blocks on audio.

**Dismissed (1):**
- **Space on a focused Listen or STOP fires both.** `keyboard::frame_route` consumes the Space event before any widget sees it, so a focused button never gets it.

- [x] [Review][Patch] **high**: state events can be lost behind notes [audio/src/lib.rs `emit`, `stream_errors`; rodio_backend.rs error callback]
  - **Problem:** every non-fatal stream error became a `Note` in the 16-slot event queue, which drops when full; an underrun storm while the UI drains late drops `Started`/`Stopped`/`Ended`/`Failed`, and the UI sticks. A `StreamInvalidated` can also be dropped in the full error channel.
- [x] [Review][Patch] **medium**: the controls show playing during `Starting`, before the output is open [main_screen.rs, note_view.rs]
- [x] [Review][Patch] **medium**: no watchdog: a stream that stops calling back leaves the UI playing forever
- [x] [Review][Patch] **medium**: a click on every stop and restart (`Player::stop()` with no fade-out) [rodio_backend.rs]
- [x] [Review][Patch] **medium**: refused commands and a missing audio thread fail silently [app.rs]
- [x] [Review][Patch] **medium**: a stop/start race: a press during `Stopping` restarts from the old cursor and loses the stop's end line and cursor rule; a late event can be taken for a newer play [app.rs]
- [x] [Review][Patch] **medium**: G.36 has no track-change stop test
- [x] [Review][Patch] **medium**: the idle output stays open forever, and a fatal error while idle raises the error line
- [x] [Review][Patch] **low**: a same-device stream failure (a sample-rate change) never reopens by itself [lib.rs `poll_device`]
- [x] [Review][Patch] **low**: Space is not re-checked against a dialog opened in the same frame [app.rs]
- [x] [Review][Patch] **low**: a stopped or replaced source keeps counting into the new play's clock [rodio_backend.rs]
- [x] [Review][Patch] **low**: a torn clock read (fixed with the generation; the UI reads only after `Started`)
- [x] [Review][Defer] **low**: the playhead runs ahead of the sound by the output latency — D4 accepts it; H.41 records it by ear
- [x] [Review][Patch] **low**: a replaced play leaves no end line, and a stale `Started` is taken for the newest request [app.rs]
- [x] [Review][Patch] **low**: Retry clickable while `Starting`; the error is cleared only by `Started` or `Reopened`
- [x] [Review][Patch] **low**: Retry can run past the header at the minimum window [note_view.rs]
- [x] [Review][Patch] **low**: the time and playhead jump back to the cursor while `Stopping` [app.rs]
- [x] [Review][Patch] **low**: a start at the end of the song plays nothing [app.rs]
- [x] [Review][Patch] **low**: an unchecked `u64` subtraction in the synth [core preview.rs]
- [x] [Review][Patch] **low**: a press with no releasing event is dropped [core preview.rs]
- [x] [Review][Patch] **low**: a G.37 assertion that can never fail; shutdown tested only while idle
- [x] [Review][Patch] **low**: G.36 paging does not check the 10 % lead
- [x] [Review][Dismiss] **low**: G.36 cannot see a worker command — the preview code never touches the link (read in the code), and G.36 checks that no `pad` and no `stop` line appear; a fake-link variant would add a worker for nothing
- [x] [Review][Patch] **low**: the fake reports the end one advance late at an exact boundary [fake.rs]
- [x] [Review][Patch] **low**: other small issues: `App::new` starts a throwaway audio thread; a reopen logs no rate; `shut_down` can time out with a full queue; the follow paging undoes manual scrolls and can move a ruler click; the README describes the end wrongly. Not changed: `tones()` per start (linear in practice, the release is the next event) and the cpal host per 1 s poll (only while failed).
- [x] [Review][Decision → reviewer: amend D10 and AC 7] **medium**: the log lines are `preview play`/`preview end`, not `preview start`/`preview stop` — keep the code (a `stop` kind already exists) and amend the spec, as 5.10 amended D2.
- [x] [Review][Decision → reviewer: amend D1, D2, D3, D6] **low**: the code differs from the spec text (the tone end rule, the noise generator, no `Command::Retry`, the reopen rule) — the code is the better rule in each case; the spec is amended.

#### Resolution (2026-11-29)

**Fixed:**

| Finding | Fix | Red proof |
|---|---|---|
| Lost state events | State events go through a backlog that is never dropped (sent in order as room frees up); notes are rate-limited to one a second (`(+N more)`) and only sent with room; outputs report through an `ErrorSink` whose fatal flag survives a full channel. | R1, R2, R3 |
| Playing shown while starting | `PreviewView` has `idle` and `playing`: ▶ only when idle, ■ and Listen's toggle only after `Started`. | R11 |
| No watchdog | A playing clock that stands still for 3 s fails the play ("the audio output stopped"). A hung open stays on the audio thread and never blocks the UI; Esc still stops and STOP still works. | R4 |
| Click on stop | A stop fades out over 10 ms in the counting source; the player is dropped once the fade ends. | R9 |
| Silent refusals | A missing audio thread shows the header line (`no audio thread`); a refused play logs `preview refused reason=queue_full`; a refused stop is retried every frame. | — (needs a full command queue; read in the code) |
| Stop/start race, stale events | Every play has an id that its events echo; events for another play are only logged. A press while a stop is on its way does nothing. A ruler click is a stop (`reason=ruler`) then a start. Anything that takes the cursor meanwhile keeps the stop from moving it. | R12, R14 |
| Track change untested | `g36_track_change_stops_the_preview`. | R15 |
| Idle output | The output closes after 30 s idle; a fatal error while idle is a note. | R5, R6 |
| Same-device failure | After a stream failure any default device reopens on the next poll. | R7 |
| Space and a new dialog | `keys.listen && !modals.is_open()`. | — (one frame; read in the code) |
| Old source counting | The clock has a generation; a source counts only for its own. | R8 |
| Retry while starting, stale error | Retry acts only when idle; `Opened` clears the error. | — |
| Retry past the header | In a narrow header the message gives way (Retry keeps it as a tooltip). The longest timeline is 2^31 µs (about 35:47), so the readout never reaches hours. | R16 |
| Time jumps back while stopping | The playhead stays on the clock until the end line. | — (one frame) |
| Start at the end | A start with the cursor at the end plays from 0. | — |
| Synth subtraction, no releasing event | Saturating subtractions; a malformed tone is empty; a press without a releasing event ends at the last event. | — (not reachable from a compiled timeline) |
| Weak tests | The never-failing G.37 assertion replaced; shutdown while playing; the paging test checks the 10 % lead on a minute-long score; G.37 checks the exact end, the stopped clock, the backlog with 25 events and the UI not draining. | R1, R17 |
| Fake end boundary | `Synth::finished()`; the fake uses it. | — |
| Small issues | The backend is passed to `App::build` (no throwaway thread); a reopen sends `Opened` then `Reopened`; `shut_down` drops the command sender; the follow paging runs after the ruler click and not in a frame where the user scrolled, zoomed or dragged; README reworded. | — |

**Decisions kept as the reviewer chose:** D10 and AC 7 amended for `preview play`/`preview end`; D1, D2, D3, D5, D6 amended for the rules the code follows.

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs (E4-A3): each mutation applied to the source, the named test run, the source restored with a fresh mtime. Scripts: `red5_11.py` (P), `red5_11b.py` (A), `red5_11c.py` (B) in the session scratchpad.

| # | Mutation | Red test |
|---|----------|----------|
| P1 | the modifier lead not removed | `c41_tones_in_song_time` |
| P2 | no fade-in from a mid-tone start | `c41_synth_from_any_point` |
| P3 | the release tail not counted in the length | `c41_synth_shape` |
| P4 | a tone ignores its release (ends only at the next press) | `c41_repressed_note_is_two_tones` |
| A1 | the output reopened on every play | `g37_stop_reports_the_position` |
| A2 | a fatal stream error ignored | `g37_stream_errors` |
| A3 | reopen on the same device (not on a new one) | `g37_open_failure_then_device_change` |
| A4 | the end never reported | `g37_lazy_open_play_and_end` |
| A5 | a stop reports the start, not the position | `g37_stop_reports_the_position` |
| B1 | Space ignored | `g36_header_and_space`, `g36_device_change_clears_the_error` |
| B2 | a user stop leaves the cursor | `g36_listen_plays_and_stops` |
| B4 | Esc / STOP does not stop the preview | `g36_esc_stops_the_preview` |
| B5 | a settings result does not stop it | `g36_edits_stop_the_preview` |
| B6 | a failure hides the error | `g36_failure_and_retry` |
| B7 | a reopen keeps the error | `g36_device_change_clears_the_error` |
| B8 | the view does not follow the playhead | `g36_view_follows_the_playhead` |
| B9 | two wing pairs | `g35_listen_look` |
| B10 | the glow when disabled | `g35_listen_states` |
| B11 | ▶ enabled while playing | `g35_header_transport` |
| B12 | one tooltip for both states | `g35_listen_states` |
| B13 | the time shows the cursor while playing | `g35_listen_states` |
| B14 | G.13 lets `RodioBackend` into the tests | `g13_scanners_self_test` |
| B15 | the end not reported | `g36_end_and_ruler_restart` |

B3 (the end puts the cursor back) stayed green: the cursor never moves while the preview plays (a ruler click restarts it), so the end already leaves it at the start point. The redundant reset was removed instead; G.36 still checks the cursor after the end.

A lesson for the red-proof scripts: restoring a file with its old mtime made cargo keep the mutated build for the next green run. The scripts now touch the restored file.

After the implementation: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` 727 passed on two runs, `cargo deny check` ok, `--smoke-test` ok (no audio device opened).

Review fixes (2026-11-29), red proofs (`red5_11r.py`):

| # | Mutation | Red test |
|---|----------|----------|
| R1 | a full event queue drops state events | `g37_backlog_keeps_every_state_event` |
| R2 | notes not rate-limited | `g37_state_events_survive_a_flood` |
| R3 | the fatal flag ignored (a fatal error behind a full channel) | `g37_state_events_survive_a_flood` |
| R4 | no watchdog | `g37_watchdog` |
| R5 | a fatal error while idle fails | `g37_idle_output` |
| R6 | the idle output never closes | `g37_idle_output` |
| R7 | a stream failure waits for a new device | `g37_stream_errors` |
| R8 | the clock counts any generation | `g37_counts_for_its_generation_only` |
| R9 | no fade-out | `g37_stop_fades_out` |
| R11 | ■ on while starting | `g35_header_transport` |
| R12 | a start while a stop is on its way | `g36_space_during_a_stop` (with the fake holding the stop) |
| R14 | no restart after a ruler stop | `g36_end_and_ruler_restart` |
| R15 | a track change keeps playing | `g36_track_change_stops_the_preview` |
| R16 | Retry runs past the header | `g35_retry_fits_a_narrow_header` |
| R17 | the wrong follow lead | `g36_view_follows_the_playhead` |

R1, R12 and R17 first stayed green: no test filled the event queue (notes were already limited), the stop's end line came within a frame, and the example was short enough for the end clamp to hide the lead (and the test used the constant itself). Added the backlog test, `FakeControl::hold_stops`, a minute-long score and the literal 10 %.

After the review fixes: fmt, clippy clean, `cargo test --workspace` 736 passed on three runs, `cargo deny check` ok, smoke ok.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- `ocb_core::preview`: `tones` (one per press, ended by its button's release or the next press, the modifier lead removed) and `Synth` (stateless per sample, so any start point and determinism come free). C.4 needed π spelled out (no `std` float module) and no word `env`.
- `ocb-audio` (new crate): the backend trait, the audio thread (lazy open, play, stop, end, failure, the 1 s default-device poll while failed), the rodio 0.23 backend (counting `Source` as the clock, the error callback forwarding with `try_send`), the fake backend behind `fake`. `Sender` is re-exported for the app's `NoAudio`.
- `App`: `audio`, `preview` (`Idle` / `Starting` / `Playing` / `Stopping`), `audio_error`. Test constructors get `NoAudio` (every open fails); `App::new` gets `RodioBackend::system()`; `.audio_backend()` swaps it. The audio drain runs in `logic` (first pass). `request_stop` stops the preview; Opened / Track / Settings results stop it. Repaint every 16 ms while not idle.
- Log lines are `preview play …` / `preview end …`, not "start"/"stop": `stop` is a log kind of its own and `common::kind_texts` matched `preview stop` as a STOP line.
- UI: `widgets::listen_button`, `widgets::transport_button`, `TextButtonLook::retry_pill`, `paint::paint_listen_icon` / `ellipse_points`, `roll::show_with_playhead` (paging with `FOLLOW_LEAD` 10 %), the header error line. Theme: `button_listen`, `listen_icon`, `header_error`, `retry_pill`.
- G.18 / G.19 lists updated on purpose: Listen, Play preview and Stop preview exist (disabled) with no song; the Listen slot is no longer empty.
- G.13 bans `RodioBackend` in `gui/tests`.

### File List

- `app/Cargo.toml`, `app/Cargo.lock`
- `app/core/src/preview.rs` (new), `app/core/src/lib.rs`, `app/core/src/pipeline/mod.rs`, `app/core/src/pipeline/timing.rs`, `app/core/tests/preview.rs` (new, C.41)
- `app/audio/Cargo.toml`, `app/audio/src/lib.rs`, `app/audio/src/rodio_backend.rs`, `app/audio/src/fake.rs`, `app/audio/tests/audio_thread.rs` (all new, G.37)
- `app/gui/Cargo.toml`, `app/gui/src/lib.rs`, `app/gui/src/preview.rs` (new), `app/gui/src/app.rs`, `app/gui/src/ui/bottom_bar.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/note_view.rs`, `app/gui/src/ui/paint.rs`, `app/gui/src/ui/roll.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`
- `app/gui/tests/listen_ui.rs` (new, G.35), `app/gui/tests/preview_app.rs` (new, G.36), `app/gui/tests/design_tokens.rs`, `app/gui/tests/bottom_bar.rs`, `app/gui/tests/firmware_app.rs`, `app/gui/tests/worker.rs`
- `.github/workflows/app.yml`, `docs/test-plan.md`, `app/README.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`, `DESIGN.md`
- `_bmad-output/implementation-artifacts/5-11-preview-on-the-pc-listen.md`, `sprint-status.yaml`

## Change Log

- 2026-11-29: story created.
- 2026-11-29: implemented (Tasks 1–6); manual check H.41 pending (Task 7).
- 2026-11-29: code review handled (1 high and 7 medium fixed, the low items fixed, deferred or dismissed with reasons; D1, D2, D3, D5, D6, D10 and AC 7 amended).
- 2026-11-29: H.41 passed on macOS and the Linux VM, the Bluetooth/unplug step deferred to the next bench session; story done.
