---
baseline_commit: 052eb92
---

# Story 6.1: Play from start streams the song to the Switch

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a Play from start button that sends the compiled song to the controller,
so that the song I loaded actually plays on the ocarina (FR-07).

Source:
- `epics.md` › Epic 6, Story 6.1 (FR-07; UX-DR39; AD-6, AD-15). Later stories own: full Play gating and its tooltip order (6.2), the readiness confirm (6.3), the countdown (6.4), STOP live, the locks and the live gamepad view (6.5), the interruption banner and Resume (6.6), the end card and A.1 (6.7).
- Architecture: `ARCHITECTURE-SPINE.md` AD-6 (credits, semantic NAK → abandon + STOP, `:118–130`), AD-8 (modes, END, abort latch, `:153–176`), AD-15 (the streamer prefills, sends START, then sends greedily; never edits, drops or reorders; tempo = recompile, `:254–270`), AD-16 (one serial worker owns the port and session; UI ↔ worker by messages only, `:272–285`), AD-19 (mode from STATUS, `:312–329`).
- UX: `DESIGN.md:401–418` (`button-play-secondary`, `button-listen`), `:426–430` (`button-disabled`), `:443–454` (bottom bar, big button), `:643` (⏮ painted), `:732` (bottom bar prose); `EXPERIENCE.md:57, 138, 139, 187, 225`.
- Retro rules in force: E4-A5 (release/STOP logic in `App::logic`), E5-A2 (new-crate check), E5-A3 (red proof that cannot go red), E5-A4 (every async result carries the id of its request), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.44):** the owner plays an example on the Switch with OoT through the app and stops one run with Esc. Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **The streamer (AD-15, AD-6).** A streamer in the services layer, run by the serial worker on top of the `ocb-core` link `Session`:
   - On a `WorkerCommand::Play { id, events, lead_us }` it **prefills** `min(events, credit)` `QUEUE_EVENT`s (credit = `Session::credit()` from the last STATUS), then sends **`START` with `lead_us`** = the timeline's `lead_us` (= the profile's `start_lead_ms × 1000`), then queues the remaining events **greedily** whenever the session's unsent backlog has room; the session sends them as credit allows (AD-6: at most `min(credit, 64 − unacked)`).
   - It **never edits, drops or reorders** an event: the fake controller's `enqueued` and `applied` lists equal `Timeline::wire()` exactly, and its queue never overflows (no `NAK FULL`).
   - Every Play gets exactly **one terminal answer carrying its id** (E5-A4): done, stopped, abandoned (with the session's `AbandonReason`), port lost/closed, or refused (with a reason). While it runs, the snapshot shows it as active with its id.
2. **Play from start in the bottom bar (UX-DR39).** In the reserved `play_start` slot (slot 1, 190×60 at `16 + 1 × (190 + 14)`): `button-play-secondary` (`well` fill, 1 pt `rim` border, `rounded.xl`, `text` foreground), the painted **⏮** (`Symbol::ToStart`, 16 pt) at 22 pt from the left, 12 pt gap, "Play from start" (`button-lg`) over **"0:00"** (`button-lg-sub` at 85 %).
   - **Enabled** when a song is loaded and current (no load or recompile in flight, D8) and the gate is open (all three LEDs ok and no required firmware update, today's `Gate::play`), and nothing is playing; otherwise **disabled** (`button-disabled`, 45 %, not focusable). Full gating rules and their tooltip order are Story 6.2.
   - Tooltips (draft copy, D7): enabled "Play the song on the Switch from the start."; disabled, first match: a link/firmware block → "Play needs all three lights on." / "Play needs a firmware update."; no song → "Load a song to enable Play."; updating → "Wait for the song to update."; playing → "A song is playing.".
   - AccessKit: one `Role::Button` "Play from start" with the tooltip as its description.
3. **STOP or Esc during playback.** STOP is sent, every input is released (the controller publishes NEUTRAL and clears its queue, AD-8) and the app returns to idle: the Play button is enabled again and the gamepad gate reopens. The app's playback state reaches idle only on the worker's terminal answer for that play id (or at once when the STOP command cannot reach a live worker).
4. **Semantic NAK on `QUEUE_EVENT` or `START`.** The piece is abandoned and STOP is sent (the session already does this, AD-6); the worker ends the play with reason `abandoned` and the NAK reason, logs it, and the app returns to idle and logs it (the user-facing banner is Story 6.6).
5. **Tempo (AD-15).** Changing the tempo recompiles the timeline (Story 5.10's path, unchanged); Play sends the recompiled timeline. No frame carries a tempo; the firmware has no notion of tempo. An edit made while a piece plays never touches the piece in flight (the worker streams the immutable copy taken at Play, D9).
6. **Playing blocks the gamepad and the preview.** While a play is requested, playing or stopping, the gamepad gate is blocked with reason `playing` (link reasons outrank it) and the preview cannot start; Play from start stops a running preview (`preview end … reason=play`) once the Play command is queued (amended in review 2026-11-30, D12). A gamepad state refused as `busy` during an active play is dropped without turning into a STOP (D11).
7. **Threads and E4-A5.** The UI never blocks: Play and Stop are `try_send` commands. The playback state is advanced from the snapshot in `App::logic` (first pass), so a hidden window still returns to idle; a STOP the worker's full queue refused is retried from `App::logic`.
8. **Tests:**
   - **C.46** (`app/services/tests/play.rs`, `SimRig` + fake controller): AC 1 (prefill count at START, `starts == [lead_us]`, `enqueued == applied == wire()` for a piece several times longer than `queue_cap`, `max_fill ≤ queue_cap`, no transport or FULL NAK, end `done`, STOP after PLAYBACK_DONE), AC 3 (Stop mid-piece: end `stopped`, controller `stops` +1, published NEUTRAL, no QUEUE_EVENT after the STOP), AC 4 (injected semantic NAK on QUEUE_EVENT and on START: end `abandoned` with the reason, STOP sent, `play end` line), each refusal reason, port loss mid-piece, a second Play while one runs (refused `busy`, the first unaffected), a SetState during play (no STOP, the piece finishes), every terminal answer naming its id.
   - **G.43** (`app/gui/tests/play_button_ui.rs`, `Drawn` harness): AC 2 (rect in slot 1, look, ⏮ shape, label/sub, enabled/disabled look, not focusable when disabled, each tooltip, AccessKit node); `design_tokens.rs` gains the `button-play-secondary` row (G.3).
   - **G.44** (`app/gui/tests/play_app.rs`, the app on a fake worker thread with an `ocb-sim` controller): AC 2–7 end to end (button enabled only with song + LEDs ok; click → controller gets `wire()` and `START lead_us`; `play requested` / `play idle reason=done` lines; Esc mid-piece → `stop requested`, `play idle reason=stopped`, button enabled again; injected NAK → `play idle reason=abandoned`; tempo change → the recompiled timeline is what the controller gets; the gate line shows `play_reason=playing` while playing; the preview stops on Play; idle reached with `logic` only). **Amended in review (2026-11-30):** "idle reached with `logic` only" is checked by a source assertion (a declared E5-A3 alternative: kittest always runs `ui`, a hidden window cannot be emulated): every snapshot-driven transition and the STOP retry are in `play_drain`, called once from `logic`, and only `play_drain` calls `Playback::observe`; user input (a click, Esc) still starts or stops a play from `ui`. The STOP retry on a full worker queue (D13) has no automated test: reaching it needs a Play accepted through the open gate and then a full command queue, which the fake worker cannot produce together; it mirrors the pad's tested `pad_stop_retry` path.
   - Changed rows: G.18/G.19 node lists (a disabled "Play from start" Button exists without a song), G.17 (`Block::Playing` and its hint), G.25 tab counts if a test has a song and LEDs ok.
   - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
9. **Manual (owner; H.44, Switch + OoT).** See Dev Notes › H.44.
10. **Docs:** `docs/test-plan.md` rows C.46, G.43, G.44, H.44 and the changed G.17/G.18/G.19 notes; `app/README.md` (the streamer, `WorkerCommand::Play`, `LinkSnapshot.play`, the `play` log lines, the Play from start slot); `EXPERIENCE.md` draft tooltip lines for Play from start (D7) marked draft.

## Dev Notes

### Decisions

- **D1 Command.** `WorkerCommand::Play { id: u64, events: Arc<[(u32, State)]>, lead_us: u32 }` (the enum keeps `PartialEq, Eq, Clone`). `events` is `Timeline::wire()` of the song at the click; `lead_us` is `Timeline::lead_us`. `id` is the app's play counter (starts at 1, bumped per request).
- **D2 Streamer (new `app/services/src/stream.rs`, used by `worker.rs`).** A small struct per active play: `id`, `events`, `next` (index of the next event to queue), `total`, `prefill`. The worker runs it in `io_pass`, after `handle_rx`/`handle_timeout` and before `poll_transmit`:
  - **Start (in `handle_play`, at command time):** refuse unless there is a port, the session is `Connected`, the last STATUS has `link_ok` and `console_ready`, no play is active and `!session.is_playing()`, `events` is non-empty, and `session.credit()` is `Some(c)` with `c ≥ 1`. Then queue `min(total, c)` events, call `session.start(lead_us)`. A local `CommandError` from `queue_event`/`start` (should not happen: the pipeline validates the timeline) → `session.stop()` and refuse with `bad_event`/`start_refused`.
  - **Feed (each pass while active):** only while `session.is_playing()`; `while session.events_unsent() < STREAM_BACKLOG && next < total { queue_event }` with `STREAM_BACKLOG = 64` (the go-back-N window; the session holds unsent frames until credit exists, so this only bounds memory). A local error mid-feed → `session.stop()`, end `abandoned detail=local:<err>`.
  - Refusal reasons: `no_port`, `opening`, `incompatible`, `stopping`, `no_link`, `not_ready`, `busy`, `empty`, `no_credit`, `bad_event`, `start_refused`.
  - **Amended in review (2026-11-30):** `stopping` (a STOP waits for its ACK, e.g. right after a done or a STOP) and `no_credit` (no STATUS since INFO or since the STOP) no longer refuse at once: the Play waits (one `play waiting id=<n> reason=<r> port=<p>` line) and is retried every worker pass until it starts or `PLAY_WAIT_US` (500 ms) runs out, then it is refused with that reason; a STOP, a port loss or a close while it waits ends it (`stopped`/`port_lost`/`closed`, `queued=0`). A second Play while one waits is refused `busy`. A `Closed` session maps to `no_port` (was `opening`). A STOP the streamer sends itself (`bad_event`, `start_refused`, a mid-feed local error) sets the STOP timing like a command's.
- **D3 Snapshot (E5-A4).** `LinkSnapshot.play: PlayView { active: Option<ActivePlay { id, queued, total }>, last_end: Option<PlayEnd { id, reason: PlayEndReason }> }`. `PlayEndReason`: `Done`, `Stopped`, `Abandoned(AbandonReason)`, `PortLost`, `Closed`, `Refused(&'static str)` (or a small enum with `as_str`). `last_end` lives on the worker (not on the connection) and survives a port loss. The snapshot is latest-only, so the app never misses an end: it compares ids, never counts events. `ActivePlay` changes mark the snapshot dirty (frame writes already do during streaming).
- **D4 Mapping session events to the play.** The session's piece and the worker's active play are 1:1 (a piece is only started by `handle_play`; `Session::open` resets it). In `on_link_event`: `PlaybackDone` → end `Done`; `PieceAbandoned { reason }` → end `Abandoned(reason)` (covers semantic NAK, controller abort, link lost, not playing, controller rebooted). `handle_stop` with an active play → end `Stopped`. `take_conn` with an active play → `PortLost` (from `lose`) / `Closed` (from `close`). No stale EVENT of an earlier piece can reach a later one: after a STOP the session ignores EVENTs until the STOP's ACK, and the controller's TX order puts an EVENT before the ACK that follows it (AD-19 priority) — record this reasoning in the code comment.
- **D5 Worker log lines (kind `play`).** `start id=<n> port=<p> events=<n> prefill=<k> credit=<c> lead_us=<n>`; `refused id=<n> reason=<r> port=<p|->`; `end id=<n> reason=<done|stopped|abandoned|port_lost|closed> detail=<AbandonReason Debug|-> queued=<k> total=<n>`.
- **D6 App playback state (new `app/gui/src/play.rs`, pure, no egui — add it to the G.19-style "no egui" source check if one covers such modules).** `Playback::{Idle, Requested { id }, Playing { id }, Stopping { id }}`. Transitions from the snapshot's `PlayView` in `App::logic` (first pass, after `link.drain`): `Requested{id}` → `Playing{id}` when `active.id == id`; any non-idle state → `Idle` when `last_end.id == id`; any non-idle state → `Idle` when the worker health is `Ended` (reason `worker_gone`). App log lines (kind `play`): `requested id=<n> from_us=0 events=<n> lead_us=<n> command=<queued|no_worker|worker_gone|queue_full>`, `refused reason=<no_song|blocked|busy|pad|updating>`, `idle id=<n> reason=<done|stopped|abandoned|port_lost|closed|refused|worker_gone> detail=<…|->`. A failed `try_send` of Play leaves the state `Idle` (only the `requested … command=…` line).
- **D7 Copy (draft, in `play.rs` with a `COPY` array for the banned-words check):** `PLAY_START_LABEL = "Play from start"`, `PLAY_START_SUB = "0:00"`, `PLAY_START_TOOLTIP = "Play the song on the Switch from the start."`, `PLAY_OFF_LINKS = "Play needs all three lights on."`, `PLAY_OFF_FIRMWARE = "Play needs a firmware update."`, `PLAY_OFF_NO_SONG = "Load a song to enable Play."` (EXPERIENCE.md:138, 225), `PLAY_OFF_UPDATING = "Wait for the song to update."`, `PLAY_OFF_PLAYING = "A song is playing."`, `HINT_PLAYING = "The gamepad is off while a song plays."` (in `gating.rs` with the other hints). 6.2 adds the fix lines and the full order.
- **D8 When Play is allowed (app guard, also drives `enabled`).** `song.is_some()`, the song is current (`song_profile_gen == profile_gen`, no loader job in flight — `pending == 0` — and `song.settings == target_settings`), `gate.play_enabled()` (the gate as computed this frame, with `Block::Playing` when not idle), `!pad.is_active()` (rule 8c would otherwise STOP the new piece in the next frame). **Amended in review (2026-11-30):** a gamepad hold does not disable the button (its tooltip stays the enabled one): the click takes the focus from the panel, which releases the hold first; the click is still refused (`play refused reason=pad`) if the hold remains. **Second review (2026-11-30):** the click is acted on after the frame's gamepad input and send (`pad_input` + `pad_flush`), so the focus-loss release is sent first and the Play is accepted in that frame (G.44 `g44_play_click_releases_a_gamepad_hold_first`); a click in a STOP frame logs `play refused reason=stop`; Play is also refused (`busy`, "A song is playing.") while a STOP the worker's full queue refused is still to be resent (`WorkerCommand::Stop` has no id and would stop the new play). The reasons are decided by the pure `play::first_refusal` in the order of AC 2 (link/firmware › no song › updating › playing › pad) and shown by `play::start_view`. The click (and any later shortcut) goes through one `App::play_from_start()` that re-checks and logs `play refused …` when a guard fails.
- **D9 Immutable piece.** The `Arc<[(u32, State)]>` is built at the click; recompiles, track changes, new songs and profile changes during a play change `App::song` only. UI locks during Play are Story 6.5.
- **D10 Gate.** `Block::Playing` (rank 6, `as_str` `playing`, gamepad hint D7). `App::gate()` adds it with `get_or_insert` to both `gamepad` and `play` when `playback != Idle`, so link reasons win. `Block::samples()` grows to 7 (G.17 checks the order and the strings).
- **D11 SetState during a play.** In `handle_set_state`, a refusal with reason `busy` while a play is active is logged `pad dropped reason=busy port=<p>` and **not** turned into a STOP (START put the real-time state to NEUTRAL; the timeline owns the report). The other refusal paths keep their STOP (Story 4.8 review rule). **Amended in review (2026-11-30):** during a play (or while a Play waits, second review) no gamepad refusal (`busy`, `no_link`, `not_ready`, …) becomes a STOP: a STOP there would end the session's piece without an end for the play (it would stay active).
- **D12 Preview.** `preview_allowed()` also needs `playback == Idle`. Play from start stops an active preview with a new `StopReason::Play` (`name` `"play"`, not `by_user`: the cursor stays). **Amended in review (2026-11-30):** only when the Play command was queued (a refused `try_send` leaves the preview playing).
- **D14 Shutdown during a play (added in the second review, 2026-11-30).** A PLAYING controller does not abort on the DTR edge or the app timeout (those abort DIRECT only, `docs/link-protocol.md`), so on Shutdown with a running play the worker sends STOP and flushes it before the port closes; the play ends `closed`. A Play in the same command batch as the Shutdown ends `closed` under its id (written after the close's own end, so it is the end the last snapshot keeps). **Third review (2026-11-30):** best effort within a bounded flush (at most 25 port flushes of a few ms each, so quitting never hangs): `stop sent port=<p>` only when every byte went out, else `stop dropped reason=queue_full|write_stalled port=<p>`; a STOP the session already queued itself (phase `Stopping`) is flushed too.
- **D13 STOP.** `request_stop` keeps its behaviour and, when `playback` is `Requested`/`Playing`, moves it to `Stopping { id }`. `Queued` → wait for the end; `QueueFull` → `play_stop_retry = Some(source)`, resent from `App::logic` each frame until queued (one `stop requested` line when it goes); `NoWorker`/`WorkerGone` → `Idle` at once (`play idle … reason=worker_gone`).

### Where things go

- `app/services/src/stream.rs` (new) + `lib.rs` `pub mod stream;`; `app/services/src/worker.rs`: `WorkerCommand::Play`, `handle_play`, feed in `io_pass`, end mapping, `PlayView` in `LinkSnapshot`, D11 in `handle_set_state`.
- `app/sim/src/controller.rs`: `ControllerLog.start_fill: Vec<usize>` (queue length when each START was accepted) for C.46's prefill check. Test-only crate.
- `app/gui/src/play.rs` (new) + `lib.rs`; `app/gui/src/app.rs`: `playback`, `play_seq`, `play_stop_retry` fields, `play_from_start()`, `play_drain()` in `logic`, `gate()` with `Block::Playing`, `request_stop` (D13), `preview_allowed()` (D12), accessors for tests (`playback()`).
- `app/gui/src/gating.rs`: `Block::Playing`, `HINT_PLAYING`, `STRINGS`.
- `app/gui/src/preview.rs`: `StopReason::Play`.
- `app/gui/src/ui/bottom_bar.rs`: `BarView { play_start: PlayStartView { enabled, tooltip } , … }`, draw in `layout.play_start`, `BottomBarOutput.play_start_clicked`, `play_start_id()`; module doc updated (slot 1 is no longer empty; slot 0 stays reserved for 6.2).
- `app/gui/src/ui/widgets.rs`: `play_start_button` (may share a private secondary-big-button helper with `listen_button`; Listen's look and nodes must not change — G.35).
- `app/gui/src/ui/theme.rs`: `components::button_play_secondary`; `app/gui/src/ui/main_screen.rs`: pass the view, forward `play_start_clicked`.
- Tests: `app/services/tests/play.rs`, `app/gui/tests/play_button_ui.rs`, `app/gui/tests/play_app.rs`, edits to the G.17/G.18/G.19/G.25/G.3 tests as needed.

### Existing code to reuse (read before writing)

- `ocb_core::link::Session` (`core/src/link/mod.rs`): `queue_event` (local order/state checks), `start` (needs link_ok, refuses when started), `stop`, `credit`, `events_unsent`, `is_playing`, `PieceAbandoned`/`PlaybackDone` events, `abandon` on semantic NAK (`on_nak`, `:452–463`) and on `NotPlaying` (`:410–418`). Nothing in core needs to change.
- The streaming pattern of `ocb-dev` (`tools/ocb-dev/src/runner/mod.rs:674–760`: `feed`/`play`): prefill to `queue_cap`, `start`, then feed to a backlog.
- `worker.rs`: `handle_stop`/`handle_set_state` refusal style and log format, `io_pass`, `on_link_event`, `take_conn`, `snapshot`, `dirty`.
- `ocb_core::pipeline::Timeline::{wire, lead_us}` (`core/src/pipeline/timing.rs:51–63`).
- `widgets::listen_button` (`ui/widgets.rs:719–785`), `button_sense`, `ButtonState`, `paint::paint_focus_ring`, `paint_symbol` with `Symbol::ToStart`.
- Tests: `services/tests/worker.rs` (`rig`, `logged_rig`, `with_ctrl`, `step_to`), `gui/tests/stop_app.rs` (`rig_with`, `common::fake_worker_logged`, `common::line_matches`, `Pat`), `gui/tests/listen_ui.rs` (G.35, the `Drawn` pattern), `gui/tests/gamepad_app.rs` (fake controller `direct` list), `gui/tests/song_edit_app.rs` (tempo edits, waiting for the recompile).

### What must keep working

- STOP/Esc exactly as today (G.20, G.26): one `stop requested` line per frame; the pad's release on STOP; harmless without a worker.
- The gamepad (G.21–G.24): DIRECT, PING, the release rules; `pad dropped … action=stop` for refusals other than `busy`-during-play.
- Listen and the preview (G.35–G.37); Space toggles only when the preview is allowed.
- G.25 tab counts with no song (the disabled Play button is not focusable); G.18/G.19 lists change on purpose (say so in the Debug Log).
- `ocb-probe`'s graph and the purity gates (C.4: core untouched).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 streamer | C.46 prefill (`start_fill`), `starts`, `enqueued == applied == wire()`, `max_fill`, no FULL/transport NAK, terminal answers with ids |
| 2 button | G.43 rect/look/icon/tooltips/AccessKit; G.44 enabled only with song + LEDs ok |
| 3 STOP | C.46 stop mid-piece; G.44 Esc → idle, button re-enabled; H.44 step |
| 4 NAK | C.46 injected NAK on QE and START; G.44 `play idle reason=abandoned` |
| 5 tempo | G.44 tempo change → controller gets the recompiled `wire()`; edit during play leaves the piece unchanged |
| 6 gamepad/preview | G.44 gate line `play_reason=playing`/`gamepad_reason=playing`, preview stopped with `reason=play`; C.46 SetState during play |
| 7 threads | G.13 green; G.44 idle via `logic` only; STOP retry |
| 9 manual | H.44 |

### H.44 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru`, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT running with the ocarina out in free play; the agent reads `~/Library/Logs/Bonooru/bonooru.log` (this run's lines after its `start` line). Steps: (1) three LEDs ok, load the example "Ode to Joy"; Play from start is enabled. (2) Press Play from start: the song plays on the ocarina from the start to the end, with no wrong or missing note by ear; the log has `play requested`, worker `play start`, `play end … reason=done`, app `play idle … reason=done`. (3) Play again and press Esc mid-song: the sound stops at once, Link lowers nothing stuck (no held note), `play idle … reason=stopped`. (4) Change the tempo (e.g. 70 %), Play from start: it plays slower. (5) Eye check: the button's look against the mock (`mockups/key-editor-staff.html` bottom bar), disabled with no song.

### Anti-flake (E4-A4)

- Worker tests step a fake clock (`SimRig`); no wall-clock bounds. App tests: bounded polls (≤ 20 s) on log lines and snapshot fields, `yield_now`, high `max_steps`; take time references before the action; the worker and the app write to the same log: assert on sets of lines, not cross-thread order.
- The fake controller plays in fake time: advance the clock until `PLAYBACK_DONE` rather than assuming a duration.

### E4-A5

The playback state moves in `App::logic` (D6), the STOP retry too (D13). Esc is read in `ui` as today (input only reaches the first pass); the STOP it requests is the existing path.

### E5-A2 (new dependencies)

No new crate in this story: `Arc` is std; `ocb-sim` is already a dev-dependency. Expected `Cargo.lock` diff: none. The dev agent records the actual diff here.

### Previous story intelligence (5.11–5.13)

- Async results need an id (5.11 play id, 5.13 `seq`/`profile_gen`): here the play id goes in the command and comes back in the snapshot.
- A button that turns disabled while focused stays focusable until the focus moves (`button_sense`); disabled buttons are not focusable — G.25 counts.
- egui fake-clicks a focused button on Enter; Space is consumed at frame start (G.26).
- `cargo fmt` reflows code: take red-proof patterns from the formatted source; the script refuses a pattern that does not match exactly once.
- New Buttons that exist with no song change the G.18/G.19 lists.
- Deprecated `ui.id()`: use `ui.scope_id()`.

### Deferred, not in this story

Song edits during a play (H.44 2026-11-30: a tempo change 70 % → 100 % during play id=3 recompiled the song while the piece in flight played on unchanged and ended `done`) are intended in 6.1 (D9: the piece is an immutable copy); locking the song panel during a play is Story 6.5 (UX-DR44). Play from cursor and full gating with fix lines (6.2), the confirm (6.3), the countdown (6.4), STOP live/locks/live view/playhead from STATUS (6.5), the banner and Resume (6.6), the end card and A.1 (6.7), Cmd/Ctrl+Shift+Enter (6.2).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (pure; untouched), `ocb-services` (worker + new `stream`), `ocb-audio`, `ocb-app`, `ocb-sim` (test-only), `tools/*`. Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.1; FR-07; UX-DR39]
- [Source: architecture/architecture-bonooru-2026-11-19/ARCHITECTURE-SPINE.md AD-6, AD-8, AD-15, AD-16, AD-19]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:401–454, 643, 732; EXPERIENCE.md:57, 138, 139, 187, 225]
- [Source: _bmad-output/implementation-artifacts/epic-5-retro-2026-11-30.md §3–6; sprint-status.yaml action items]
- [Source: app/core/src/link/mod.rs, app/services/src/worker.rs, app/tools/ocb-dev/src/runner/mod.rs, app/gui/src/app.rs, gating.rs, stop.rs, preview.rs, ui/bottom_bar.rs, ui/widgets.rs, app/sim/src/controller.rs]

## Tasks / Subtasks

- [x] Task 1: Streamer and worker (AC 1, 3, 4, 6): `stream.rs`, `WorkerCommand::Play`, `handle_play`, feed, end mapping, `PlayView` in the snapshot, D11, `play` log lines; sim `start_fill`; C.46
- [x] Task 2: App playback (AC 3–7): `play.rs` state and copy, `play_from_start`, `play_drain` in `logic`, `request_stop` D13, gate `Block::Playing`, preview D12
- [x] Task 3: UI (AC 2): Play from start button, theme, bottom bar wiring; G.43; G.3 row
- [x] Task 4: G.44 and the changed rows (G.17, G.18/G.19, G.25)
- [x] Task 5: Docs (test-plan C.46/G.43/G.44/H.44 and notes, README, EXPERIENCE draft), red proofs with `tools/red-proof.sh`, all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5)

### Debug Log References

Red proofs with `tools/red-proof.sh` (spec of 37 proofs; 36 of 37 as expected on the first run, `.rs` checksums matched). U4 was GREEN on the first run: the disabled-look check (`no well fill`) compared against the unfaded `well`, but the painter fades every colour to 45 %, so the mutation went unseen. The test now requires the faded `panel-raised` fill and rejects `well` faded or not; U4 rerun alone: RED. Line numbers of later G.43 rows moved by that edit (no other change). No proof had to be declared un-reddable (E5-A3); G.44's E4-A5 check is a source assertion by design (kittest always runs `ui`, a hidden window cannot be emulated) and its red proof P8 is real.

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| C1 | red | RED | ok | failed: c46_streams_a_long_piece_in_order; assertion `left == right` failed: prefill = credit (at services/tests/play.rs:219:9) |
| C2 | red | RED | ok | failed: c46_streams_a_long_piece_in_order; assertion `left == right` failed (at services/tests/play.rs:220:9) |
| C3 | red | RED | ok | failed: c46_streams_a_long_piece_in_order; assertion `left == right` failed (at services/tests/play.rs:208:5) |
| C4 | red | RED | ok | failed: c46_streams_a_long_piece_in_order; assertion `left == right` failed: enqueued exactly the timeline (at services/tests/play.rs:221:9) |
| C5 | red | RED | ok | failed: c46_short_piece_prefilled_whole; assertion `left == right` failed (at services/tests/play.rs:251:9) |
| C6 | red | RED | ok | failed: c46_stop_mid_piece; play 3 did not end within 1000000 µs (at services/tests/play.rs:129:13) |
| C7 | red | RED | ok | failed: c46_semantic_nak_on_queue_event; play 4 did not end within 2000000 µs (at services/tests/play.rs:129:13) |
| C8 | red | RED | ok | failed: c46_semantic_nak_on_start; play 5 did not end within 2000000 µs (at services/tests/play.rs:129:13) |
| C9 | red | RED | ok | failed: c46_refusals; assertion `left == right` failed (at services/tests/play.rs:373:5) |
| C10 | red | RED | ok | failed: c46_refusals; play 7 did not end within 100000 µs (at services/tests/play.rs:129:13) |
| C11 | red | RED | ok | failed: c46_refusals; assertion `left == right` failed (at services/tests/play.rs:367:5) |
| C12 | red | RED | ok | failed: c46_second_play_refused_busy; assertion `left == right` failed (at services/tests/play.rs:439:5) |
| C13 | red | RED | ok | failed: c46_port_lost_mid_piece; play 8 did not end within 3000000 µs (at services/tests/play.rs:129:13) |
| C14 | red | RED | ok | failed: c46_set_state_during_play_is_no_stop; assertion `left == right` failed: a gamepad state stopped the piece (at services/tests/play.rs:473:16) |
| U1 | red | RED | ok | failed: g43_play_start_look; the painted ⏮ (at gui/tests/play_button_ui.rs:154:5) |
| U2 | red | RED | ok | failed: g43_play_start_look; assertion `left == right` failed (at gui/tests/play_button_ui.rs:106:5) |
| U3 | red | RED | ok | failed: g43_play_start_look; assertion failed: flat.iter().filter(frame).any(\|f\| (at gui/tests/play_button_ui.rs:121:5) |
| U4 | red | RED | ok | failed: g43_play_start_disabled; assertion failed: flat.iter().any(\|f\| (at gui/tests/play_button_ui.rs:187:9) — rerun after strengthening the test (see note) |
| U5 | red | RED | ok | failed: g43_play_start_disabled; assertion failed: h.state().out.play_start_clicked (at gui/tests/play_button_ui.rs:196:5) |
| U6 | red | RED | ok | failed: g43_fixed_heights_fit; 1: the label overflows the slot (at gui/tests/play_button_ui.rs:224:9) |
| U7 | red | RED | ok | failed: g43_copy_and_purity; assertion `left == right` failed: A song is playing online. (at gui/tests/play_button_ui.rs:232:9) |
| U8 | red | RED | ok | failed: g43_copy_and_purity; ["egui"] (at gui/tests/play_button_ui.rs:246:5) |
| P1 | red | RED | ok | failed: g44_play_from_start_streams_the_song; assertion `left == right` failed (at gui/tests/play_app.rs:230:9) |
| P2 | red | RED | ok | failed: g44_play_from_start_streams_the_song; ["gamepad=off gamepad_reason=controller_link play=off play_reason=controller_link controller_proto=- app_proto=-", "gamepad=on gamepad_reason=none play=on play_reason=none controller_proto=- app_proto |
| P3 | red | RED | ok | failed: g44_play_from_start_streams_the_song; the end of the song not reached: (at gui/tests/play_app.rs:139:13) |
| P4 | red | RED | ok | failed: g44_esc_stops_and_returns_to_idle; idle after Esc not reached: (at gui/tests/play_app.rs:139:13) |
| P5 | red | RED | ok | failed: g44_semantic_nak_abandons; idle after the NAK not reached: (at gui/tests/play_app.rs:139:13) |
| P6 | red | RED | ok | failed: g44_tempo_recompiles_and_the_piece_is_immutable; assertion `left == right` failed (at gui/tests/play_app.rs:365:9) |
| P7 | red | RED | ok | failed: g44_preview_stops_on_play; preview end not reached: (at gui/tests/play_app.rs:139:13) |
| P8 | red | RED | ok | failed: g44_play_state_moves_in_logic; assertion `left == right` failed: only there (at gui/tests/play_app.rs:414:5) |
| G17a | red | RED | ok | failed: g17_table; assertion `left == right` failed (at gui/tests/gating.rs:316:9) |
| G17b | red | RED | ok | failed: g17_no_online_wording; assertion `left == right` failed: The gamepad is off while a song plays online. (at gui/tests/gating.rs:493:9) |
| G17c | red | RED | ok | failed: g17_gate_log_lines; Playing (at gui/tests/gating.rs:437:9) |
| G18 | red | RED | ok | failed: g18_modal_on_mismatch; assertion `left == right` failed (at gui/tests/firmware_app.rs:274:5) |
| G19a | red | RED | ok | failed: g19_accesskit; assertion `left == right` failed: STOP is the only button besides the gamepad's (at gui/tests/bottom_bar.rs:498:9) |
| G19b | red | RED | ok | failed: g19_drawn_geometry; 1024x680 ppp 1: Rect(RectShape { rect: [[24.0 598.0] - [214.0 658.0]], corner_radius: CornerRadius { nw: 12, ne: 12, sw: 12, se: 12 }, fill: #0F_0C_09_73, stroke: Stroke { width: 0.0, color: #00_00_00 |
| G3 | red | RED | ok | failed: g3_listen_tokens; assertion `left == right` failed (at gui/tests/design_tokens.rs:1549:9) |

Review fixes (2026-11-30), second run (13 of 13 as expected, `.rs` checksums matched):

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| C15 | red | RED | ok | failed: c46_refusals; assertion `left == right` failed (at services/tests/play.rs:423:5) |
| C16 | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; assertion `left == right` failed (at services/tests/play.rs:456:5) |
| C17 | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; play 9 did not end within 2000000 µs (at services/tests/play.rs:130:13) |
| C18 | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; play 10 did not end within 100000 µs (at services/tests/play.rs:130:13) |
| C19 | red | RED | ok | failed: c46_shutdown_mid_piece_is_closed; play 12 did not end within 100000 µs (at services/tests/play.rs:130:13) |
| C20 | red | RED | ok | failed: c46_pad_refusal_during_play_is_never_a_stop; assertion `left == right` failed: a gamepad refusal stopped the piece (at services/tests/play.rs:535:16) |
| C21 | red | RED | ok | failed: c46_semantic_nak_on_start; ["start id=5 port=/dev/cu.usbmodem101 events=10 prefill=10 credit=16 lead_us=50000", "end id=5 reason=abandoned detail=- queued=10 total=10"] (at services/tests/play.rs:338:5) |
| U9 | red | RED | ok | failed: g43_play_start_reasons_and_tooltips; assertion `left == right` failed: Facts { gate: Some(Playing), song: true, current: false, active: true, pad: false } (at gui/tests/play_button_ui.rs:359:9) |
| U10 | red | RED | ok | failed: g43_play_start_reasons_and_tooltips; assertion `left == right` failed: Facts { gate: None, song: true, current: true, active: false, pad: true } (at gui/tests/play_button_ui.rs:360:9) |
| U4b | red | RED | ok | failed: g43_play_start_disabled; assertion failed: flat.iter().any(\|f\| (at gui/tests/play_button_ui.rs:187:9) |
| P7b | red | RED | ok | failed: g44_preview_stops_on_play; preview end not reached: (at gui/tests/play_app.rs:139:13) |
| P8b | red | RED | ok | failed: g44_snapshot_transitions_live_in_logic; assertion `left == right` failed: only there (at gui/tests/play_app.rs:416:5) |
| P9 | red | RED | ok | failed: g44_snapshot_transitions_live_in_logic; assertion `left == right` failed (at gui/tests/play_app.rs:419:5) |

The proof specs (`tools/red-proof.sh --spec`), first run then the review run:

```bash
S=app/services/src/stream.rs
W=app/services/src/worker.rs
A=app/gui/src/app.rs
proof --id C1 --test-target play --test c46_streams_a_long_piece_in_order --exact --file $S --old 'let prefill = usize::try_from(credit)' --new 'let prefill = usize::try_from(credit - 1)'
proof --id C2 --test-target play --test c46_streams_a_long_piece_in_order --exact --file $S --old 'if session.start(lead_us).is_err() {' --new 'if session.start(0).is_err() {'
proof --id C3 --test-target play --test c46_streams_a_long_piece_in_order --exact --file $S --old 'while self.next < self.events.len() && session.events_unsent() < STREAM_BACKLOG {' --new 'while false && session.events_unsent() < STREAM_BACKLOG {'
proof --id C4 --test-target play --test c46_streams_a_long_piece_in_order --exact --file $S --old '        self.next += 1;' --new '        self.next += 1 + usize::from(self.next == 20);'
proof --id C5 --test-target play --test c46_short_piece_prefilled_whole --exact --file $S --old '            .min(events.len());' --new '            .min(events.len() - 1);'
proof --id C6 --test-target play --test c46_stop_mid_piece --exact --file $W --old $'self.log.log("stop", format!("sent port={port}"));\n                self.end_play(PlayEndReason::Stopped);' --new 'self.log.log("stop", format!("sent port={port}"));'
proof --id C7 --test-target play --test c46_semantic_nak_on_queue_event --exact --file $W --old 'self.end_play(PlayEndReason::Abandoned(*reason));' --new ''
proof --id C8 --test-target play --test c46_semantic_nak_on_start --exact --file $W --old 'self.end_play(PlayEndReason::Abandoned(*reason));' --new ''
proof --id C9 --test-target play --test c46_refusals --exact --file $S --old 'Some(s) if !s.console_ready => return Err(Refusal::NotReady),' --new 'Some(s) if !s.console_ready && false => return Err(Refusal::NotReady),'
proof --id C10 --test-target play --test c46_refusals --exact --file $S --old '_ => return Err(Refusal::NoCredit),' --new '_ => 16,'
proof --id C11 --test-target play --test c46_refusals --exact --file $S --old 'if events.is_empty() {' --new 'if false {'
proof --id C12 --test-target play --test c46_second_play_refused_busy --exact --file $W --old 'match (self.stream.is_some(), self.conn.as_mut()) {' --new 'match (false, self.conn.as_mut()) {' --file $S --old $'if session.is_playing() {\n            return Err(Refusal::Busy);' --new $'if false {\n            return Err(Refusal::Busy);'
proof --id C13 --test-target play --test c46_port_lost_mid_piece --exact --file $W --old 'self.end_play(PlayEndReason::PortLost);' --new ''
proof --id C14 --test-target play --test c46_set_state_during_play_is_no_stop --exact --file $W --old 'let playing = self.stream.is_some() && reason == "busy";' --new 'let playing = false;'
proof --id U1 --test-target play_button_ui --test g43_play_start_look --exact --file app/gui/src/ui/widgets.rs --old 'Symbol::ToStart, fg, ppp' --new 'Symbol::Play, fg, ppp'
proof --id U2 --test-target play_button_ui --test g43_play_start_look --exact --file app/gui/src/ui/widgets.rs --old 'let tip = tooltip.to_owned();' --new 'let tip = String::new();'
proof --id U3 --test-target play_button_ui --test g43_play_start_look --exact --file app/gui/src/ui/theme.rs --old $'pub mod button_play_secondary {\n        pub const FILL: egui::Color32 = super::super::WELL;' --new $'pub mod button_play_secondary {\n        pub const FILL: egui::Color32 = super::super::RIM;'
proof --id U4 --test-target play_button_ui --test g43_play_start_disabled --exact --file app/gui/src/ui/widgets.rs --old $'painter.set_opacity(bp::DISABLED_OPACITY);\n            (theme::PANEL_RAISED, theme::RULE_STRONG)' --new $'painter.set_opacity(bp::DISABLED_OPACITY);\n            (bp::FILL, bp::BORDER_COLOR)'
proof --id U5 --test-target play_button_ui --test g43_play_start_disabled --exact --file app/gui/src/ui/bottom_bar.rs --old 'play_start_clicked: view.play_start.enabled && play.clicked(),' --new 'play_start_clicked: false && play.clicked(),'
proof --id U6 --test-target play_button_ui --test g43_fixed_heights_fit --exact --file app/gui/src/play.rs --old 'pub const PLAY_START_LABEL: &str = "Play from start";' --new 'pub const PLAY_START_LABEL: &str = "Play the whole song from the very start";'
proof --id U7 --test-target play_button_ui --test g43_copy_and_purity --exact --file app/gui/src/play.rs --old 'pub const PLAY_OFF_PLAYING: &str = "A song is playing.";' --new 'pub const PLAY_OFF_PLAYING: &str = "A song is playing online.";'
proof --id U8 --test-target play_button_ui --test g43_copy_and_purity --exact --file app/gui/src/play.rs --old 'use ocb_services::stream::{PlayEnd, PlayView};' --new $'use ocb_services::stream::{PlayEnd, PlayView};\nconst _: &str = stringify!(egui);'
proof --id P1 --test-target play_app --test g44_play_from_start_streams_the_song --exact --file $A --old 'let lead_us = song.compiled.timeline.lead_us;' --new 'let lead_us = song.compiled.timeline.lead_us + 1;'
proof --id P2 --test-target play_app --test g44_play_from_start_streams_the_song --exact --file $A --old 'g.gamepad.get_or_insert(gating::Block::Playing);' --new ''
proof --id P3 --test-target play_app --test g44_play_from_start_streams_the_song --exact --file app/gui/src/play.rs --old 'view.last_end.filter(|e| e.id == id)' --new 'view.last_end.filter(|e| e.id != id)'
proof --id P4 --test-target play_app --test g44_esc_stops_and_returns_to_idle --exact --file $W --old $'self.log.log("stop", format!("sent port={port}"));\n                self.end_play(PlayEndReason::Stopped);' --new 'self.log.log("stop", format!("sent port={port}"));'
proof --id P5 --test-target play_app --test g44_semantic_nak_abandons --exact --file $W --old 'self.end_play(PlayEndReason::Abandoned(*reason));' --new ''
proof --id P6 --test-target play_app --test g44_tempo_recompiles_and_the_piece_is_immutable --exact --file $A --old 'song.compiled.timeline.wire().into();' --new 'song.compiled.timeline.wire()[1..].to_vec().into();'
proof --id P7 --test-target play_app --test g44_preview_stops_on_play --exact --file $A --old 'self.preview_stop(StopReason::Play);' --new ''
proof --id P8 --test-target play_app --test g44_play_state_moves_in_logic --exact --file $A --old 'let keys = if first_pass {' --new $'self.play_drain();\n        let keys = if first_pass {'
proof --id G17a --test-target gating --test g17_table --exact --file app/gui/src/gating.rs --old 'Self::Playing => HINT_PLAYING,' --new 'Self::Playing => HINT_SWITCH_NOT_READY,'
proof --id G17b --test-target gating --test g17_no_online_wording --exact --file app/gui/src/gating.rs --old 'pub const HINT_PLAYING: &str = "The gamepad is off while a song plays.";' --new 'pub const HINT_PLAYING: &str = "The gamepad is off while a song plays online.";'
proof --id G17c --test-target gating --test g17_gate_log_lines --exact --file app/gui/src/gating.rs --old 'Self::Playing => "playing",' --new 'Self::Playing => "play",'
proof --id G18 --test-target firmware_app --test g18_modal_on_mismatch --exact --file app/gui/src/ui/widgets.rs --old 'WidgetInfo::labeled(Role::Button, enabled, PLAY_START_LABEL)' --new 'WidgetInfo::labeled(Role::Button, enabled, "Play")'
proof --id G19a --test-target bottom_bar --test g19_accesskit --exact --file app/gui/src/ui/widgets.rs --old 'WidgetInfo::labeled(Role::Button, enabled, PLAY_START_LABEL)' --new 'WidgetInfo::labeled(Role::Button, enabled, "Play")'
proof --id G19b --test-target bottom_bar --test g19_drawn_geometry --exact --file app/gui/src/ui/bottom_bar.rs --old $'        l.play_start,\n        view.play_start.enabled,' --new $'        l.play_cursor,\n        view.play_start.enabled,'
proof --id G3 --test-target design_tokens --test g3_listen_tokens --exact --file app/gui/src/ui/theme.rs --old $'pub mod button_play_secondary {\n        pub const FILL: egui::Color32 = super::super::WELL;' --new $'pub mod button_play_secondary {\n        pub const FILL: egui::Color32 = super::super::RIM;'
```

```bash
S=app/services/src/stream.rs
W=app/services/src/worker.rs
A=app/gui/src/app.rs
proof --id C15 --test-target play --test c46_refusals --exact --file $S --old 'Phase::Incompatible => return Err(Refusal::Incompatible),' --new 'Phase::Incompatible => return Err(Refusal::Opening),'
proof --id C16 --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $W --old 'if waiting_until.is_none_or(|t| now < t) =>' --new 'if false =>'
proof --id C17 --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $W --old 'now.saturating_add(PLAY_WAIT_US)' --new 'now.saturating_add(PLAY_WAIT_US * 10)'
proof --id C18 --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $W --old 'PlayEndReason::Stopped | PlayEndReason::PortLost | PlayEndReason::Closed' --new 'PlayEndReason::PortLost | PlayEndReason::Closed'
proof --id C19 --test-target play --test c46_shutdown_mid_piece_is_closed --exact --file $W --old 'self.end_play(PlayEndReason::Closed);' --new ''
proof --id C20 --test-target play --test c46_pad_refusal_during_play_is_never_a_stop --exact --file $W --old 'let playing = self.stream.is_some();' --new 'let playing = false;'
proof --id C21 --test-target play --test c46_semantic_nak_on_start --exact --file $S --old 'Self::Abandoned(r) => format!("{r:?}"),' --new 'Self::Abandoned(_) => "-".to_owned(),'
proof --id U9 --test-target play_button_ui --test g43_play_start_reasons_and_tooltips --exact --file app/gui/src/play.rs --old '} else if !f.current {' --new '} else if !f.current && !f.active {'
proof --id U10 --test-target play_button_ui --test g43_play_start_reasons_and_tooltips --exact --file app/gui/src/play.rs --old 'None | Some(Refused::Pad) => (true, PLAY_START_TOOLTIP),' --new $'None => (true, PLAY_START_TOOLTIP),\n        Some(Refused::Pad) => (true, PLAY_OFF_UPDATING),'
proof --id U4b --test-target play_button_ui --test g43_play_start_disabled --exact --file app/gui/src/ui/widgets.rs --old $'painter.set_opacity(bp::DISABLED_OPACITY);\n            (theme::PANEL_RAISED, theme::RULE_STRONG)' --new $'painter.set_opacity(bp::DISABLED_OPACITY);\n            (bp::FILL, bp::BORDER_COLOR)'
proof --id P7b --test-target play_app --test g44_preview_stops_on_play --exact --file $A --old 'self.preview_stop(StopReason::Play);' --new ''
proof --id P8b --test-target play_app --test g44_snapshot_transitions_live_in_logic --exact --file $A --old 'let keys = if first_pass {' --new $'self.play_drain();\n        let keys = if first_pass {'
proof --id P9 --test-target play_app --test g44_snapshot_transitions_live_in_logic --exact --file $A --old 'let (next, end) = self.playback.observe(&view);' --new 'let (next, end) = Playback::observe(self.playback, &view);'
```

Second review fixes (2026-11-30), third run (9 of 9 as expected, `.rs` checksums matched). C10, C12 and C14 of the first run were stale after the review fixes (anchors gone, the no_credit case moved); C10b, C12b and C14b replace them on the final code:

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| C10b | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; ["start id=7 port=/dev/cu.usbmodem101 events=6 prefill=6 credit=16 lead_us=50000", "end id=7 reason=done detail=- queued=6 total=6"] (at services/tests/play.rs:460:5) |
| C12b | red | RED | ok | failed: c46_second_play_refused_busy; play 11 did not end within 100000 µs (at services/tests/play.rs:131:13) |
| C14b | red | RED | ok | failed: c46_set_state_during_play_is_no_stop; assertion `left == right` failed: a gamepad state stopped the piece (at services/tests/play.rs:647:16) |
| C20b | red | RED | ok | failed: c46_pad_refusal_during_play_is_never_a_stop; assertion `left == right` failed: a gamepad refusal stopped the piece (at services/tests/play.rs:592:16) |
| C22 | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; play 16 did not end within 100000 µs (at services/tests/play.rs:131:13) |
| C23 | red | RED | ok | failed: c46_shutdown_mid_piece_is_closed; no STOP before the close (at services/tests/play.rs:559:5) |
| C24 | red | RED | ok | failed: c46_shutdown_mid_piece_is_closed; play 14 did not end within 100000 µs (at services/tests/play.rs:131:13) |
| U11 | red | RED | ok | failed: g43_play_start_reasons_and_tooltips; assertion `left == right` failed: Facts { gate: None, song: true, current: true, active: false, pad: true, stop_pending: true } (at gui/tests/play_button_ui.rs:370:9) |
| P10 | red | RED | ok | failed: g44_play_click_releases_a_gamepad_hold_first; ["refused reason=pad"] (at gui/tests/play_app.rs:475:5) |

```bash
S=app/services/src/stream.rs
W=app/services/src/worker.rs
A=app/gui/src/app.rs
proof --id C10b --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $S --old '_ => return Err(Refusal::NoCredit),' --new '_ => 16,'
proof --id C12b --test-target play --test c46_second_play_refused_busy --exact --file $W --old 'let busy = self.stream.is_some() || self.pending_play.is_some();' --new 'let busy = false;' --file $S --old $'if session.is_playing() {\n            return Err(Refusal::Busy);' --new $'if false {\n            return Err(Refusal::Busy);'
proof --id C14b --test-target play --test c46_set_state_during_play_is_no_stop --exact --file $W --old 'let playing = self.stream.is_some() || self.pending_play.is_some();' --new 'let playing = false;'
proof --id C20b --test-target play --test c46_pad_refusal_during_play_is_never_a_stop --exact --file $W --old 'let playing = self.stream.is_some() || self.pending_play.is_some();' --new 'let playing = false;'
proof --id C22 --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $W --old 'let busy = self.stream.is_some() || self.pending_play.is_some();' --new 'let busy = self.stream.is_some();'
proof --id C23 --test-target play --test c46_shutdown_mid_piece_is_closed --exact --file $W --old '            self.stop_before_close();' --new ''
proof --id C24 --test-target play --test c46_shutdown_mid_piece_is_closed --exact --file $W --old 'self.refuse_closed(*id);' --new 'let _ = id;'
proof --id U11 --test-target play_button_ui --test g43_play_start_reasons_and_tooltips --exact --file app/gui/src/play.rs --old '|| f.stop_pending {' --new '{'
proof --id P10 --test-target play_app --test g44_play_click_releases_a_gamepad_hold_first --exact --file $A --old $'                    if out.play_start_clicked {\n                        if stop_done || out.stop_clicked {\n                            self.log.log("play", play::refused_line(Refused::Stop));\n                        } else {\n                            self.play_from_start();\n                        }\n                    }\n' --new '' --file $A --old '                    if out.note_view.play && !self.preview.active() {' --new $'                    if out.play_start_clicked && stop.is_none() && !out.stop_clicked {\n                        self.play_from_start();\n                    }\n                    if out.note_view.play && !self.preview.active() {'
```

Third review fixes (2026-11-30), fourth run (3 of 3 as expected, `.rs` checksums matched):

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| C25 | red | RED | ok | failed: c46_shutdown_mid_piece_is_closed; ["dropped reason=x port=/dev/cu.usbmodem101"] (at services/tests/play.rs:564:5) |
| C26 | red | RED | ok | failed: c46_shutdown_mid_piece_is_closed; play 14 did not end within 100000 µs (at services/tests/play.rs:131:13) |
| C27 | red | RED | ok | failed: c46_play_waits_for_credit_and_stop_ack; assertion `left == right` failed (at services/tests/play.rs:513:5) |

```bash
W=app/services/src/worker.rs
proof --id C25 --test-target play --test c46_shutdown_mid_piece_is_closed --exact --file $W --old 'format!("sent port={}", c.name)' --new 'format!("dropped reason=x port={}", c.name)'
proof --id C26 --test-target play --test c46_shutdown_mid_piece_is_closed --exact --file $W --old $'            self.stop_before_close();\n            self.close(now);\n' --new $'            self.stop_before_close();\n            for cmd in &commands {\n                if let WorkerCommand::Play { id, .. } = cmd {\n                    self.refuse_closed(*id);\n                }\n            }\n            self.close(now);\n' --file $W --old $'            // last one written (the snapshot keeps one end).\n            for cmd in &commands {\n                if let WorkerCommand::Play { id, .. } = cmd {\n                    self.refuse_closed(*id);\n                }\n            }\n' --new $'            // last one written (the snapshot keeps one end).\n'
proof --id C27 --test-target play --test c46_play_waits_for_credit_and_stop_ack --exact --file $W --old 'self.refuse_play(id, r, &port);' --new 'self.refuse_play(id, if r == Refusal::NoCredit { Refusal::Stopping } else { r }, &port);'
```

CI fix (2026-11-30): G.44 failed on CI (Windows: the source check did not normalise CRLF; macOS: the slow-tempo piece outran the 20 s wait bound). The source read now normalises CRLF, the fake controller's report period is 60 ms with 25 ms fake ticks, the tempo change is to 80 % and the wait bound is 90 s for stuck waits only (E4-A4). G.44 proofs rerun on that code (5 of 5 as expected, same mutations as P1, P4, P6, P8b, P9):

| Proof | Expected | Result | As expected | Detail |
|---|---|---|---|---|
| P8b-ci | red | RED | ok | failed: g44_snapshot_transitions_live_in_logic; assertion `left == right` failed: only there (at gui/tests/play_app.rs:420:5) |
| P9-ci | red | RED | ok | failed: g44_snapshot_transitions_live_in_logic; assertion `left == right` failed (at gui/tests/play_app.rs:423:5) |
| P1-ci | red | RED | ok | failed: g44_play_from_start_streams_the_song; assertion `left == right` failed (at gui/tests/play_app.rs:232:9) |
| P4-ci | red | RED | ok | failed: g44_esc_stops_and_returns_to_idle; idle after Esc not reached: (at gui/tests/play_app.rs:141:13) |
| P6-ci | red | RED | ok | failed: g44_tempo_recompiles_and_the_piece_is_immutable; assertion `left == right` failed (at gui/tests/play_app.rs:367:9) |

Declared untested (E5-A3), third review: the waiting-Play half of D11 (`|| self.pending_play.is_some()`): a gamepad refusal while a Play waits turns into a STOP only in `Connected` with the STATUS flags dropped after the Play passed its own STATUS checks and before the next STATUS gives the credit (a window under 50 ms the fake controller cannot open deterministically; in `Stopping` no refusal ever becomes a STOP); the waiting Play marking the snapshot dirty only on a change (a publish-rate property with no observable result besides wake-ups). Earlier: the `play refused reason=stop` line (a Play click and a STOP in the same frame: a log line only, the Play is never sent); `Closed` → `no_port` in `Streamer::start` (the worker always opens the session with the port, so a `Closed` session with a port is unreachable); the `bad_event` and `start_refused` refusals and the mid-feed `local:` end need a timeline the session refuses locally, which the pipeline never produces (it validates order, `t_us < 2^31`, states and END); the STOP retry on a full worker queue (see AC 8 amendment).

Gates: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace` (853 passed, 0 failed) on macOS.

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- Streamer (`ocb_services::stream`) + worker: `WorkerCommand::Play { id, events, lead_us }`, prefill = `min(events, credit)`, `START lead_us`, greedy feed to a 64-event session backlog; `LinkSnapshot.play` (`active`, `last_end`) carries the play id (E5-A4); every end path (`done`, `stopped`, `abandoned`, `port_lost`, `closed`, `refused:*`) writes one `play end|refused` line. `core` untouched.
- Finding while testing: right after INFO (or right after a STOP ACK) the session has no credit base until the next STATUS (≤ 50 ms), and right after a done or a STOP the session waits for the STOP's ACK. Fixed in review: such a Play waits up to 500 ms instead of being refused (D2 amendment, C.46 `c46_play_waits_for_credit_and_stop_ack`).
- D11: a gamepad state refused `busy` during a play is dropped without a STOP.
- App: `play.rs` (`Playback` moved by snapshot id in `App::logic`, E4-A5), `play_from_start`, STOP → `Stopping` with a retry from `logic` when the worker's queue is full (D13), `Block::Playing` in the gate (D10), preview gated and stopped with `reason=play` (D12).
- D8 amended in review: an active gamepad hold does not disable the button (it is still refused in `play_from_start` with `play refused reason=pad`).
- Code review (fresh subagent, gds-code-review, 2026-11-30): 0 high, 4 medium, 11 low. Fixed: M1 (a pad refusal during a play could STOP the session and leave the play active: D11 widened, C.46 test), M2 (pad tooltip; reasons moved to pure `play::first_refusal`/`start_view` with a G.43 table test), M3 (Play right after done/STOP: the worker waits, D2), M4 (G.44 logic check reworded and tightened), L5 (`incompatible` and `closed` tested, the rest declared), L6, L8, L9 (preview stops only when the Play is queued), L10 (AC 2 order), L11 (D8 text), L12 (STOP timing for streamer STOPs), L13 (`Closed` → `no_port`), and the red-proof specs are now in the Debug Log. Deferred: L7 (STOP retry test, declared), L14 (a hung controller with the port open keeps the play active until STOP; Story 6.5/6.6), L15 (a stalled worker keeps the app non-idle until it ends; Story 6.6).
- Second code review (fresh subagent, 2026-11-30): 0 high, 3 medium, 8 low. Fixed: M1 + L1 (the Play click is acted on after the pad's input and send), M2 (STOP before close on Shutdown mid-play, D14), M3 (stale red proofs rerun on the final code; tests for the waiting Play refused `no_credit` and a second Play while one waits; `Closed` → `no_port` declared), L2 (Play refused while a STOP retry is pending), L3 (a Play in a Shutdown batch ends `closed`), L4 (a waiting Play marks the snapshot dirty only on a change), L5 (no pad STOP while a Play waits), L6 (AC 6 reworded), L7 (`play refused reason=stop`). Deferred: L8 (the play ends when STOP is sent, not ACKed, so the gate reopens while the session is still Stopping; a Play then waits up to 500 ms; the gamepad's first press may be dropped `stopping` as in Story 4.8; revisit with 6.5's locks).
- UI: `widgets::play_start_button` (`button-play-secondary`, painted ⏮, "0:00"), theme `components::button_play_secondary`, bottom-bar slot 1; the Play from cursor slot stays empty.
- E5-A2: no new crate; `Cargo.lock` diff: none.
- Manual H.44 (Switch + OoT) pending: the checklist is in Dev Notes › H.44 and in `docs/test-plan.md`.

### File List

- app/services/src/stream.rs (new)
- app/services/src/lib.rs
- app/services/src/worker.rs
- app/services/tests/play.rs (new)
- app/sim/src/controller.rs
- app/gui/src/play.rs (new)
- app/gui/src/lib.rs
- app/gui/src/app.rs
- app/gui/src/gating.rs
- app/gui/src/preview.rs
- app/gui/src/ui/bottom_bar.rs
- app/gui/src/ui/main_screen.rs
- app/gui/src/ui/theme.rs
- app/gui/src/ui/widgets.rs
- app/gui/tests/play_button_ui.rs (new)
- app/gui/tests/play_app.rs (new)
- app/gui/tests/bottom_bar.rs
- app/gui/tests/common/mod.rs
- app/gui/tests/design_tokens.rs
- app/gui/tests/firmware_app.rs
- app/gui/tests/gating.rs
- app/gui/tests/leds.rs
- app/README.md
- docs/test-plan.md
- _bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md
- _bmad-output/implementation-artifacts/6-1-play-from-start-streams-the-song-to-the-switch.md
- _bmad-output/implementation-artifacts/sprint-status.yaml

## Change Log

- 2026-11-30: Story 6.1 implemented (streamer, Play from start, STOP/NAK/tempo paths, C.46, G.43, G.44, H.44 row); status review.
- 2026-11-30: Code review fixes (D2, D8, D11, D12, AC 8 amended; see Completion Notes).
- 2026-11-30: Second review fixes (D14 added; D8, D11, AC 6 amended).
- 2026-11-30: H.44 PASS on the Switch (owner); status done.
- 2026-11-30: CI fix for G.44 (CRLF-safe source check, faster fake ticks, 90 s stuck-wait bound).
- 2026-11-30: Third review (fix commit only): 0 high, 2 medium, 5 low; fixed the shutdown STOP log and flush (D14 amended), the shutdown batch end order, the `Stopping` flush, two comments; red proofs C25–C27 added; the rest declared (E5-A3).
