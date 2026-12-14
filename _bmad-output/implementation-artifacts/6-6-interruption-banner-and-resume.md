---
baseline_commit: 282c6bc
---

# Story 6.6: Interruption banner and Resume

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the owner,
I want a clear message when playback stops early and a way to resume from that point,
so that a sleeping Switch or a loose wire doesn't mean starting over.

Source:
- `epics.md` › Epic 6, Story 6.6 (UX-DR45). Later stories own: the end card on `PLAYBACK_DONE` and A.1 (6.7), the Log view that "Details" will open at the entry (8.8).
- Story 6.5 (merged, `6-5-playing-state-and-live-gamepad-view.md`): `PlayRun` with `held_t` (the play's timeline time, monotonic), `live::song_us`, `Playback::Settling` and `SETTLE_LIMIT`, every end logging `play settled` then `play idle`, the playhead freezing 150 ms after the last STATUS. Its D8: "the playhead after idle: the cursor (6.6 moves the cursor to the stop point)".
- Story 6.2 / 6.3 / 6.4: Resume reuses `play::first_refusal` and `play::button` (6.2 D7), comes in through `App::request_play` (6.3 D1: "6.4's countdown and 6.6's Resume slot in through `request_play`"), so it gets the readiness confirm and the countdown; 6.4 AC 6 logs the countdown's cancel cause ("the banner that shows the cause is Story 6.6").
- Story 6.1 AC 4: a semantic NAK on QUEUE_EVENT/START abandons the piece and STOP is sent (the session does it, AD-6); "the user-facing banner is Story 6.6".
- Story 5.7: the import-failure banner already exists (`ui::note_view::banner`, `theme::components::banner_dialogue`, `TextButtonLook::banner_ghost`, `App.banner: Option<String>`, Dismiss only). This story generalises it; the import banner keeps its look and copy.
- Deferred items assigned to 6.6 by earlier stories (each decided below, "Deferred items"):
  - 6.1 review 1 L14 (re-deferred by 6.5): a hung controller with the port open keeps the play active until STOP.
  - 6.1 review 1 L15: a stalled worker keeps the app non-idle until it ends.
  - 6.1 AC 4: the banner for a semantic NAK.
  - 6.4 AC 6 / Deferred: the banner with the countdown's cancel cause.
  - 6.5 D8: the cursor moves to the stop point.
- UX: `EXPERIENCE.md:136` (Voice: tab "Playback stopped", "Playback stopped at 1:12 – the Switch went to sleep. Wake it, take the ocarina out, then Resume." [Resume from 1:12] [Dismiss] Details), `:82` (the readiness confirm also for Resume), `:194` (countdown: a link or console drop cancels it and "the interruption banner explains why"), `:195` (Interruption banner component: over the note view, cause + fix + time, cursor stays at the stop point, Resume = Play from cursor through confirm + countdown and disabled per Play gating, Dismiss, Details, persists until acted on), `:200` (Details opens the log view, Epic 8), `:243` (link or console drop during countdown), `:245–250` (State patterns: Underrun, LATE, Link lost, USB suspend, Bridge unplugged, Semantic NAK "Playback couldn't start" + Details [ASSUMPTION]), `:351–355` (journey: Switch sleeps at 1:12, Resume from 1:12 → confirm → countdown; Resume stays disabled with the Switch LED's fix as tooltip until the LED is ok), `:433`, `:435` (EVENTs and port loss during Play → banner, app sends STOP); `DESIGN.md:54–55` (`banner-fill`, `banner-border`), `:91` (`banner-text`), `:460–470` (`banner-dialogue`, `banner-name-tab`), `:677` (overlay order), `:736` (Interruption banner prose: name tab, actions centred, primary = parchment fill with ink text, secondary ghost cream-50 %, ▾ chevron centred on the bottom edge, "Details" text link at the right end of the action row); mock `mockups/key-dialogs.html` (`.banner`, `.who`, `.b-actions` gap 10, `.bb` 32 px / padding 0 16 / radius 6 / 14 px 700, `.bb.p` parchment + ink, `.bb.g` 1 px `#f3e3bd80`, `.details` absolute right, 13 px, muted, underline offset 3; the USB-suspend sample at line 558).
- Protocol: `docs/link-protocol.md:123–126` (EVENT codes `LINK_LOST` 0x02, `LATE` 0x03, `UNDERRUN` 0x04, `USB_SUSPENDED` 0x05), `:229` (abort latch: only STOP or HELLO clears it), `:232–233` (underrun, LATE), `:258–261` (abort causes → EVENT), `:293` (`console_ready` drops on suspend/unmount/bus reset and after 100 ms without an IN poll; only the first three abort), `:352` (app timeout and DTR edge abort with no EVENT), `:357` (after LINK_LOST or an `abort_count` rise: abandon and STOP); `EXPERIENCE.md:425` (in sleep the console cuts USB power: the controller turns off, STATUS stops, after wake "controller rebooted").
- Architecture: AD-6 (semantic NAK → abandon + STOP), AD-16 (UI ↔ worker by messages only, never blocking), AD-19 (STATUS every 50 ms; the mode comes from STATUS).
- Retro rules in force: E4-A4 (anti-flake: fake clocks advanced while waiting, never real-time waits), E4-A5 (release/STOP/Resume logic in `App::logic`), E5-A2 (new-crate check; none expected), E5-A3 (red proofs with `tools/red-proof.sh`; one that cannot go red is declared), E5-A4 (every async result names its request: the play end, the watchdog's end, the countdown, the banner, Resume, the Details open), E5-A5 ("AC changed" in the PR), E5-A6 (bookkeeping).

**This story has a manual part (H.49):** the owner checks the banner on a real link loss (controller USB-C unplugged mid-play, the Switch put to sleep mid-play, the bridge unplugged) and Resume with the Switch and OoT. Claude stops before it and returns the checklist.

## Acceptance Criteria

1. **The abort names its EVENT (core, D1).** `ocb_core::link::AbandonReason::ControllerAborted` carries the cause: `ControllerAborted { event: Option<EventCode> }`, `Some(code)` when the session acted on an EVENT (`UNDERRUN`, `LATE`, `USB_SUSPENDED`, or an unknown latching code), `None` when it acted on an `abort_count` rise in a STATUS with no EVENT (app timeout, DTR edge, core stall, a lost EVENT). `LinkLost`, `ControllerRebooted`, `Nak(_)`, `NotPlaying` are unchanged. The session's behaviour (abandon + STOP, AD-6) is unchanged.
2. **The play watchdog (worker, 6.1 L14, D2).** While a play streams and the session is `Connected`, the worker ends it with STOP when, for `PLAY_WATCHDOG_US` (500 ms, worker clock): no STATUS arrived (counted from the later of the play's start and the last STATUS), or every STATUS said `console_ready` 0, or every STATUS said `link_ok` 0. It sends STOP (`Session::stop`, timed like a command for the `stop acked … after_us` line), ends the play with the new `PlayEndReason::Watchdog(Watchdog::{NoStatus, NotReady, NoLink})` (log `reason=watchdog detail=no_status|not_ready|no_link`), and writes one line `play watchdog id=<n> cause=<…> after_us=<n> port=<p>`. A gap shorter than the limit changes nothing. The worker's pass checks it every step (the loop already runs every ~1 ms with a port), so the end comes within one pass of the limit.
3. **The app ends a play on a stalled worker (6.1 L15, D3).** In `play_drain`, while the playback is `Requested`, `Playing` or `Stopping` and `worker_health()` is `Stalled` (no snapshot for `WORKER_STALL_AFTER`, 3 s; the worker publishes at least once per 1 s scan, more often while playing), the app sends a best-effort STOP (`request_stop`-like, new `StopSource::Stall`, logged `stop requested source=stall …`), ends the play locally with `play idle id=<n> reason=worker_stalled detail=-`, and (when it was `Requested` or `Playing`) shows the banner with the cause `worker`. A later snapshot naming that id changes nothing (the playback is idle; ids decide). An `Ended` worker keeps 6.1's `worker_gone` path and also shows the banner (cause `worker`) when the play was `Requested` or `Playing`.
4. **Which ends show the banner (D4).** When a play returns to idle (`play_idle` with the worker's end, after 6.5's settle) its end reason picks a cause (`interruption::cause_of_end`): `Abandoned(ControllerAborted{Some(UNDERRUN)})` → underrun; `…Some(LATE)` → late; `…Some(USB_SUSPENDED)` → usb_suspended; `…None` or another code → controller_stopped; `Abandoned(LinkLost)` → link_lost; `Abandoned(ControllerRebooted)` → controller_restarted; `Abandoned(Nak(NotReady))` → switch_not_ready; `Abandoned(Nak(NoLink))` → link_lost; any other `Abandoned(Nak(_))`, `Abandoned(NotPlaying)`, `Failed(_)` → refused; `PortLost` → bridge_unplugged; `Watchdog(NoStatus)` → controller_silent; `Watchdog(NotReady)` → switch_not_ready; `Watchdog(NoLink)` → link_lost; `Refused(NoLink)` → link_lost, `Refused(NotReady)` → switch_not_ready, `Refused(NoPort)` → bridge_unplugged, `Refused(Incompatible)` → firmware, any other `Refused(_)` → refused. **No banner** for `Done` (6.7's end card), `Stopped` (the user's STOP), `Closed` (shutdown, probe window). A countdown cancelled by `countdown_drain` with `Refused::Blocked` gets the cause of its gate block (`interruption::cause_of_block`): `Worker` → worker, `NoBridge` → bridge_unplugged, `BridgeNotReady` → bridge_not_ready, `FirmwareUpdate` → firmware, `ControllerLink` → link_lost, `SwitchNotReady` → switch_not_ready; a cancel for any other reason (`stop`, `dialog`, `updating`, `no_song`, `too_short`, `invalid_score`, …) shows none. The app never sends a Play by itself after any of these (only a user's Resume or Play does).
5. **STOP clears the latch (UX-DR45).** For every banner cause that left the controller latched, STOP is on its way before the banner shows: the session's own STOP on an abandon (AD-6; unchanged), the watchdog's STOP (AC 2), the stall STOP (AC 3). A port loss needs none (the port is gone); a cancelled countdown sent no START. Tests assert the STOP frame (or the `stop` line) per cause.
6. **The banner's copy (UX-DR45, D5).** Tab "Playback stopped" and text "Playback stopped at <m:ss> – <cause>. <fix>" when the play reached its song (a stamp with `now_us` > 0, i.e. `held_t` > 0); tab "Playback couldn’t start" and text "Playback couldn’t start – <cause>. <fix>" for a cancelled countdown and an end with `held_t` = 0 (a semantic NAK before the song was reached included). **Changed by review 1 (L1, verdict b):** the cause `refused` after the song was reached is "Playback stopped at <m:ss> – the controller refused the song. <fix>", like every other cause (the Resume label points mid-song too); the owner may revisit at H.49. `<m:ss>` is the stop point (AC 7) with `song::clock`. Cause / fix (draft copy where `EXPERIENCE.md` has none; the owner may rewrite it at H.49):

   | cause | cause text | fix |
   |---|---|---|
   | underrun | notes didn't arrive in time | Close heavy apps, then Resume. |
   | late | the timing slipped | Resume to try again. |
   | link_lost | the two boards lost contact | Check the wires, then Resume. |
   | usb_suspended | the Switch went to sleep | Wake it, take the ocarina out, then Resume. |
   | bridge_unplugged | the bridge was unplugged | Plug it back in, then Resume. |
   | bridge_not_ready | the bridge isn't answering | Check its USB cable, then Resume. |
   | controller_silent | the controller stopped answering | Check its cable and wake the Switch, then Resume. |
   | switch_not_ready | the Switch isn't ready | Wake it, take the ocarina out, then Resume. |
   | controller_stopped | the controller stopped the song | Resume to try again. |
   | controller_restarted | the controller restarted | Wake the Switch if it's asleep, take the ocarina out, then Resume. |
   | refused | the controller refused the song | Resume to try again; Details shows the log. |
   | firmware | the controller needs a firmware update | Update the firmware, then Resume. |
   | worker | the app stopped hearing from the bridge | Restart the app, then Resume. |

   Typographic apostrophes (’) in the painted copy, as `BANNER_TAB`; all strings in the banned-words check (`leds::BANNED_WORDS`).
7. **The cursor goes to the stop point (6.5 D8, D6).** When a play ends with a banner cause, and also when the user's STOP ends it (`Stopped`), the shared cursor is set (`song cursor us=<n> source=play`, only when it changes) to the resume point `song::resume_point(song, run.from_us, stop_us)`: `stop_us = live::song_us(run, run.held_t, end)`; the start of the last played note (a pitch, not dropped by the fit) whose start is in `[from_us, stop_us]`, else `from_us` (so Resume replays the note that was cut and never goes before where the play began). With `held_t` = 0 (nothing reached the song) the resume point is `from_us`. A cancelled countdown with a banner sets the cursor to its `from_us`. `Done`, `Closed` and a play with no song loaded leave the cursor. `held_t` is refreshed in `play_drain` before the end is applied (`live_t` is idempotent), so the stop point is right with the window hidden (E4-A5). The banner's `<m:ss>` is the resume point.
8. **The banner (UX-DR45, D7).** Over the bottom of the note-view card, `banner-dialogue` as today (fill, 1 pt border, `rounded.md`, insets 24/18, padding 20/20/18, `banner-text` centred, the name tab 13 pt above the top edge, 16 pt in, the ▾ on the bottom edge). The action row, centred, 10 pt gap: **"Resume from <m:ss>"** in the new primary look (`.bb.p`: `parchment` fill, `ink` text, 32 pt high, padding 0/16, `rounded.md`, `BUTTON_MD`), then **Dismiss** (`banner_ghost`, unchanged); **"Details"** a text link at the action row's right end inside the padding (`SMALL` 13 pt, `text-muted`, underlined 1 pt 3 pt under the baseline, `Role::Link`, focusable, the focus ring, amber text while hovered or focused). The Resume label's time is Play from cursor's sub-line (the same `play::button` result), so it shows where Resume will really start. Resume is enabled exactly when Play from cursor is (`first_refusal` with the same facts) and, when disabled, is drawn at 45 % (`button-disabled`), takes no click, is not focusable and shows Play from cursor's disabled tooltip on hover (e.g. "Play needs all three lights on.\nSwitch: turn on Pro Controller Wired Communication, wake the Switch, check the cable."); enabled, its tooltip is Play from cursor's. The import banner keeps its own content (tab "Couldn’t open", Dismiss only, no Resume, no Details). AccessKit: the tab and the text `Label` nodes, "Resume from 1:12" and "Dismiss" `Button` nodes (Resume `disabled` when off, its tooltip as description), "Details" a `Link` node. The banner still takes the clicks over its area.
9. **The banner's actions and life (D8; E5-A4).** One banner at a time, kept in `App.banner: Option<Banner>` with a sequence number; a new banner (play or import) replaces the one up (`banner closed seq=<old> by=replaced`). Lines (kind `banner`): `shown seq=<n> kind=<play|import> tab=<stopped|not_started|import> cause=<cause|-> play_id=<n|-> countdown_seq=<n|-> at_us=<n|->`; `closed seq=<n> by=<dismiss|resume|play|song|replaced>`; `resume seq=<n>`; `details seq=<n> result=<requested|opened|error> reason=<…>`. **Resume** (click, Enter with focus, AccessKit click) on the banner with seq `n` acts only if `n` is the banner up: it is a Play from cursor with the new trigger `PlayTrigger::Resume` (log value `resume`) through the same checks as a Play click (`stop` frame → `play refused reason=stop … trigger=resume`; dialog open → `reason=dialog`) and `request_play` (refusal line, `confirm shown … trigger=resume` or `confirm skipped`, then the countdown and `play requested … trigger=resume`). The banner closes (`by=resume`) when `request_play` did not refuse; a refused Resume leaves it up. **Any** Play that starts (the countdown starts, or `play requested … command=queued` with `countdown_s` 0) closes a banner still up (`by=play`), so a confirm cancelled after Resume leaves the banner closed. A new song (file, example, drop) closes a play banner (`by=song`); track, transpose and tempo edits keep it. **Dismiss** closes it (`by=dismiss`). Esc is STOP as always and never closes it. **Details** asks the profile thread to open the log folder (`ocb_services::log::log_dir()`, macOS `~/Library/Logs/Bonooru`) with the system opener (D9): `details seq=<n> result=requested`, then on the outcome naming that seq `result=opened` or `result=error reason="…"`; no profile thread or no log dir → `result=error` at once. The banner stays up after Details. It persists across frames, STOP, LED changes and the link coming back; nothing restarts a song by itself.
10. **Ids (E5-A4).** The banner names the play (`play_id`, the `PlayEnd.id` that equals the app's `PlayRun.id`) or the countdown (`countdown_seq`) it explains; the watchdog's end carries the streaming play's id; Resume acts only on the banner seq it was drawn with; the Details outcome carries the banner seq and an outcome for an older seq is logged with its own seq and changes nothing else.
11. **Tests:**
    - **C.52** (core + worker): `app/sim/tests/` (`recovery.rs`/`regress.rs` updated to the new variant) and a new `app/sim/tests/abort_cause.rs`: an injected `EVENT UNDERRUN`, `LATE`, `USB_SUSPENDED` during a piece → `PieceAbandoned { ControllerAborted { event: Some(code) } }` and the STOP frame; `force_abort(None)` → `event: None`; `LINK_LOST` stays `LinkLost`. `app/services/tests/play.rs` on `SimRig` (fake clock): a muted controller mid-play → after exactly `PLAY_WATCHDOG_US` (not 1 ms before) the play ends `Watchdog(NoStatus)`, a STOP frame is written, one `play watchdog … cause=no_status` line; a mute from the START with no STATUS after it counts from the start; `console_ready` false for 500 ms → `NotReady`, for 450 ms then true → no end; `link_ok` false (no abort rise) for 500 ms → `NoLink`; no watchdog in `Stopping` or without a play; the end's id is the play's; `ProfileRequest::OpenFolder { path, seq }` → `ProfileOutcome::FolderOpened { seq, result }` with a fake opener (ok and error).
    - **G.55** (pure model `app/gui/src/interruption.rs`, lib unit tests): `cause_of_end` for every `PlayEndReason` arm of AC 4 (table test, including `None` for `Done`, `Stopped`, `Closed`); `cause_of_block` for every `Block`; `tab_of` (stopped vs not_started rules of AC 6); `text` for every cause in both forms, exact strings; `song::resume_point` (note in progress, between notes, before the first note after `from_us`, `held_t` 0, dropped and unpitched notes skipped, clamp to `from_us`); every string through the banned-words check; `interruption.rs` has no `egui` (source check).
    - **G.56** (`app/gui/tests/banner_ui.rs`, the `Drawn` harness on `ui::note_view::show` with a play banner): the tab text; the text centred and wrapped; Resume's rect, fill `parchment`, text `ink`, 32 pt high; Dismiss's ghost border unchanged; the 10 pt gap and both centred as a group; Details at the row's right end, 13 pt, `text-muted`, an underline segment under it, a `Link` node; Resume disabled → 45 % opacity, no click, not in the Tab ring, the tooltip text on hover; enabled → click reported once with the banner seq; Dismiss and Details reported; the import banner still Dismiss-only (G.28 unchanged); `design_tokens.rs` (G.3): the new `banner_dialogue` tokens (primary fill/foreground, action gap, Details size/colour/underline offset).
    - **G.57** (`app/gui/tests/interrupt_app.rs`, the app on a fake worker with an `ocb-sim` controller as G.54, fake UI clock, temp settings `countdown_s = 0`, `skip_ready_confirm = true` unless a case needs the confirm/countdown, a fake opener and a temp log dir): mid-play `inject_event(UNDERRUN)` → STOP frame, `play idle … reason=abandoned detail=ControllerAborted { event: Some(Underrun) }`, the banner up with tab "Playback stopped" and the exact text with the stop time, the cursor at the resume point (`cursor_us()` and the `song cursor … source=play` line); the same for `LATE`, `USB_SUSPENDED`, `LINK_LOST`, `force_abort(None)`, a reboot hook; the port leaving the listing mid-play → bridge_unplugged; a muted controller mid-play → `play watchdog` then the banner `controller_silent` (after the 500 ms watchdog and 6.5's settle on the fake clocks); a semantic NAK on START (`inject_nak`) → "Playback couldn’t start – the controller refused the song. …"; a countdown (`countdown_s = 3`) cancelled by `set_console_ready(false)` → `countdown cancelled … reason=blocked detail=switch_not_ready` and the couldn't-start banner, cursor at its `from_us`; Esc mid-play → no banner, cursor at the stop point; a `Done` play → no banner, cursor unchanged; Resume enabled → `banner resume`, `confirm shown … trigger=resume` (confirm on) or `play requested … from=cursor from_us=<resume point> trigger=resume`, `banner closed … by=resume`; Resume while the Switch LED is not ok → disabled, its tooltip equals Play from cursor's, a click does nothing; Dismiss → closed `by=dismiss`; Details → the fake opener got the log dir and `details … result=opened`; the banner persists 100 frames with the link back and no `play requested` line (no auto-restart); a worker held without stepping for 3 s of UI clock mid-play → `stop requested source=stall`, `play idle … reason=worker_stalled`, banner `worker`; the E4-A5 source check (banner creation and the cursor rule only in `play_drain`/`countdown_drain`, reached from `logic`).
    - Changed rows: G.28/G.29 (`song_ui.rs`, `song_app.rs`: the banner's new type and lines), G.44/G.46 (`play_app.rs`) and G.54 (`live_app.rs`) where a STOP now moves the cursor or an abandon now shows a banner, G.51 (`countdown_app.rs`) where a blocked cancel now shows the banner, C-rows that match `ControllerAborted` (`sim/tests/recovery.rs`, `regress.rs`), G.17 if `PlayTrigger` gains a variant in a table.
    - Every new or changed test has a red proof with `tools/red-proof.sh` (table in the Debug Log); one that cannot go red is declared with its reason and the alternative (E5-A3). Anti-flake rules apply (E4-A4).
12. **Manual (owner; H.49, Switch + OoT).** See Dev Notes › H.49.
13. **Docs:** `docs/test-plan.md` rows C.52, G.55, G.56, G.57, H.49 (result cell empty) and the changed rows' notes; `docs/link-protocol.md` "What the app must do" gains the app's play watchdog (500 ms without STATUS or with `console_ready`/`link_ok` 0 → STOP) as an app-side rule (no wire change); `app/README.md` (the banner, its causes, Resume, Details, the `banner`/`play watchdog`/`stall` lines, the cursor rule); `EXPERIENCE.md` rows 136, 194, 195, 243, 245–250, 433, 435 (what Story 6.6 implements: the copy table of AC 6 as draft, "Details opens the log folder until the Log view (Epic 8)", the cursor rule, the watchdog); `DESIGN.md:736` (the primary action and Details link values).

## Dev Notes

### Decisions

- **D1 Abort cause (core).** `AbandonReason::ControllerAborted { event: Option<EventCode> }`. `Session::on_event`: the `_ =>` arm passes `Some(code)`; `on_status` (the rise branch without LINK_LOST/PLAYBACK_DONE) passes `None` (a STATUS `last_event` may be stale: never used as the cause). The log detail is `{reason:?}` as today (`ControllerAborted { event: Some(Underrun) }`). Update the doc comment. Update `sim/tests/recovery.rs:132`, `regress.rs:145, 183, 238`.
- **D2 Watchdog (worker).** `pub const PLAY_WATCHDOG_US: u64 = 500_000;` in `worker.rs` (next to `PLAY_WAIT_US`; 10 STATUS periods, the same bound as `PLAY_WAIT_US` and `SETTLE_LIMIT`; far above the measured STATUS gaps and the 150 ms LED staleness, so a healthy play never trips it; short enough that the banner shows within about 1 s of the loss, settle included). `ocb_services::stream`: `pub enum Watchdog { NoStatus, NotReady, NoLink }` (`as_str`), `PlayEndReason::Watchdog(Watchdog)` (`as_str` "watchdog", `detail` the cause). Worker state: `play_started_us: Option<u64>` (set when `handle_play` starts a stream), `flags_bad_since: Option<(Watchdog, u64)>` (set by the first STATUS of a streaming play with `!console_ready` (NotReady) or `!link_ok` (NoLink; `link_ok` first), cleared by a STATUS with both set or when the play ends). New `fn watch_play(&mut self, now)` called in `step()` right after `io_pass()` (before the pending Play): with `self.stream` Some and the session `Connected`: `last = max(play_started_us, status rx)`; `now − last ≥ PLAY_WATCHDOG_US` → NoStatus; else `flags_bad_since` older than the limit → that cause; on a cause: `session.stop()`, `stop_cmd_us.get_or_insert(now)`, line `play watchdog id=<n> cause=<…> after_us=<now − since> port=<p>`, `end_play(PlayEndReason::Watchdog(cause))`. Nothing in `Stopping` (the session already gave the piece up). L14's hung controller with the port open and the Switch's sleep (power cut, STATUS stops) both end here.
- **D3 Stalled worker (app, L15).** In `play_drain`, after the `Ended` check: `if self.worker_health() == WorkerHealth::Stalled && matches!(self.playback, Requested | Playing | Stopping)`: `let show = !matches!(Stopping)`; `request_stop(StopSource::Stall)` unless already `Stopping` (it never waits; a full queue keeps `play_stop_retry`); then `play_idle_with(None, cause_if(show, Cause::Worker))` and the line `play idle id=<n> reason=worker_stalled detail=-` (`play::stalled_line`). `Settling` keeps its own 500 ms limit. Bound: the existing `WORKER_STALL_AFTER` (3 s): no new timeout. The gate then blocks Play (`Block::Worker`), so Resume is disabled until the worker publishes again. `play_worker_gone` (an `Ended` worker) shows the banner too when it was `Requested`/`Playing`.
- **D4 Model (`app/gui/src/interruption.rs`, new, pure, no egui).** `pub enum Cause { Underrun, Late, LinkLost, UsbSuspended, BridgeUnplugged, BridgeNotReady, ControllerSilent, SwitchNotReady, ControllerStopped, ControllerRestarted, Refused, Firmware, Worker }` (`as_str` = the log values of AC 4), `pub enum Tab { Stopped, NotStarted, Import }`, `pub fn cause_of_end(r: &PlayEndReason) -> Option<Cause>`, `pub fn cause_of_block(b: Block) -> Option<Cause>`, `pub fn tab_of(cause, started: bool) -> Tab` (NotStarted when `!started`; review 1 L1 dropped "or `Refused`"), `pub fn cause_text(c) -> &'static str`, `pub fn fix_text(c) -> &'static str`, `pub fn text(cause, tab, at_us) -> String`, constants `TAB_STOPPED = "Playback stopped"`, `TAB_NOT_STARTED = "Playback couldn\u{2019}t start"`, `RESUME_PREFIX = "Resume from "`, `DETAILS = "Details"`, `pub const COPY: [&str; N]` for the banned-words test. `pub struct Banner { pub seq: u64, pub kind: BannerKind }`, `pub enum BannerKind { Import { text: String }, Play { tab: Tab, cause: Cause, text: String, play_id: Option<u64>, countdown_seq: Option<u64>, at_us: u64 } }`, the `shown`/`closed`/`resume`/`details` line builders. `song::resume_point(song, from_us, stop_us) -> u64` (AC 7) lives in `song.rs` next to `play_start_us`.
- **D5 Copy.** AC 6's table; the State-pattern strings of `EXPERIENCE.md:245–249` verbatim for underrun, late, link_lost, usb_suspended, bridge_unplugged; the others are drafts recorded in `EXPERIENCE.md` (the owner may rewrite them at H.49). "Resume" in the fix means the banner's button; the button exists in every play banner (also "couldn't start": Resume = Play from cursor from where it began). En dash with spaces as in the mock.
- **D6 Cursor.** `App::play_idle(end)` becomes `play_idle_with(end, banner_cause)`; before dropping the run: `started = run.held_t > 0`; `stop_us = live::song_us(run, run.held_t, self.song_end_us())`; for a banner cause or `Stopped`: `let at = song::resume_point(song, run.from_us, if started { stop_us } else { run.from_us })`; `set_cursor(at, "play")` when `at != self.cursor_us`; then the banner (D8) with `at_us = at`. `play_drain` calls `self.live_t()` before `self.playback.observe(..)` (it only moves `held_t` while `Playing`; idempotent) so a hidden window still gets the right stop point. `set_cursor` with source `play` calls `cursor_taken()` as every non-preview source.
- **D7 Banner view (`ui::note_view`).** `NoteViewView.banner: Option<BannerView<'a>>` replaces `Option<&str>`: `pub struct BannerView<'a> { pub seq: u64, pub tab: &'a str, pub text: &'a str, pub resume: Option<ResumeView<'a>>, pub details: bool }`, `ResumeView { label: &'a str, enabled: bool, tooltip: &'a str }`; `NoteViewOutput` gains `resume: Option<u64>`, `details: Option<u64>` and `dismiss` becomes `Option<u64>` (the seq drawn). `banner()`: the tab text from the view; the action row = Resume (when Some) + Dismiss centred as a group with `bd::ACTION_GAP` (10); Details right-aligned at `rect.right() − bd::PADDING_X`, vertically centred on the row. Resume with `widgets::text_button_enabled` + `TextButtonLook::banner_primary()` (new: `BUTTON_MD`, `PRIMARY_FOREGROUND = INK`, `PRIMARY_FILL = PARCHMENT`, no border, `ACTION_HEIGHT`, `ACTION_PADDING_X`, `ACTION_RADIUS`, `on_parchment` false) and the tooltip as hover text and AccessKit description (also when disabled: a disabled button senses hover only (`widgets::button_sense`), so `on_hover_text` and the AccessKit description work as on the big Play buttons, `widgets.rs:954–957`). Details: new `widgets::text_link(ui, rect, id, label) -> Response` (galley `SMALL`, `bd::DETAILS_COLOR` = `TEXT_MUTED`, amber while hovered/focused, a 1 pt line `bd::DETAILS_UNDERLINE_OFFSET` (3) under the baseline, `Role::Link`, focus ring, `Sense::click()` + focusable). Tokens in `theme::components::banner_dialogue`: `PRIMARY_FILL`, `PRIMARY_FOREGROUND`, `ACTION_GAP = 10.0`, `DETAILS_SIZE = 13.0`, `DETAILS_COLOR`, `DETAILS_UNDERLINE_OFFSET = 3.0`. `main_screen::SongView.banner` follows the type; the app builds the view each frame (Resume's enabled/tooltip/label from the frame's `play_cursor` button: `format!("{RESUME_PREFIX}{}", play_cursor.sub)`).
- **D8 App wiring.** `App.banner: Option<Banner>`, `banner_seq: u64`; `fn show_banner(kind)` (closes the old one `by=replaced`, logs `shown`, requests a repaint); `fn close_banner(by)`. Import failures (`song_drain`) go through `show_banner(Import)`; `App::banner()` keeps returning the text (`Option<&str>`) for G.29 and gains `banner_view()` (test hook: seq, tab, text, cause). Play banners only from `play_idle_with` (`play_drain`, `play_worker_gone`) and `countdown_drain` (blocked cancel: `countdown_cancel` gains an optional cause; the banner is shown there, the cursor set to `c.from_us`). In `ui()` first pass, after `request_stop`/pad handling: `out.note_view.dismiss == Some(seq)` of the banner up → close `by=dismiss`; `resume == Some(seq)` → `banner resume seq` line, then the same branch as a Play click with `(PlayFrom::Cursor, PlayTrigger::Resume)` (stop frame → refused `stop`; dialog → refused `dialog`; else `request_play`), close `by=resume` when `request_play` did not refuse (make it return `bool`). `begin_play` (countdown start) and `play_at` (queued) close any banner `by=play`. `open_path`/`Job::Example`/a drop that loads close a play banner `by=song` (in `song_drain` when the new song lands, so a failed load's import banner replaces it instead). `PlayTrigger::Resume` added (`as_str` "resume"); `confirm`/`countdown` lines already print the trigger.
- **D9 Details.** No new crate: the profile thread already owns the system opener (`opener` 0.8.5, `profiles::system_opener`; tests inject a fake through `App::profile_dir(dir, opener)`). New `ProfileRequest::OpenFolder { path: PathBuf, seq: u64 }` → `run_request` calls `open(&path)` → `ProfileOutcome::FolderOpened { seq, result: Result<(), String> }`; `profile_drain` logs `banner details seq=<n> result=opened|error reason="…"` (never the path: it holds the home directory). `App.log_dir: Option<PathBuf>` (real: `ocb_services::log::log_dir()` in `App::new`; tests: builder `App::log_dir(PathBuf)`). The folder, not the file: the OS file manager shows `bonooru.log` and its rotations (`LOG_FILE`, `KEEP`). Epic 8's Log view replaces this.
- **D10 Edge cases.** A play banner while the Settings modal or a dialog is open: shown under it (the note view is under modals). A banner up when a Play shortcut (Cmd/Ctrl+Enter) runs: that Play closes it (`by=play`) like Resume would. The countdown overlay never shows with a banner (the countdown's start closes it). The banner up during a new play cannot appear (play banners come at idle; drops are locked during play). A second interruption before the first banner was acted on replaces it. Resume when the song is gone (impossible: a song change closes the banner). `Refused(Busy)`/`Refused(Stopping)` etc. are races the gate makes rare; they show `refused` "couldn't start" (a draft; nothing better is known).

### Deferred items (from earlier stories)

| Item | Decision |
|---|---|
| 6.1 L14 (re-deferred by 6.5): a hung controller with the port open keeps the play active until STOP | Done here: the worker's play watchdog (AC 2, D2): 500 ms without STATUS, or with `console_ready`/`link_ok` 0, → STOP + end `watchdog`; the banner names the cause (AC 4, 6). 6.5's 150 ms playhead freeze stays. |
| 6.1 L15: a stalled worker keeps the app non-idle until it ends | Done here, app side (AC 3, D3): `WorkerHealth::Stalled` (3 s, the existing `WORKER_STALL_AFTER`) while `Requested`/`Playing`/`Stopping` → best-effort STOP (`source=stall`), local idle `reason=worker_stalled`, banner `worker`. No new timeout. |
| 6.1 AC 4: the banner for a semantic NAK | Done: "Playback couldn’t start – the controller refused the song. …" with Details (AC 4, 6). `Nak(NotReady)`/`Nak(NoLink)` get their own causes. |
| 6.4 AC 6 / Deferred: the banner with the countdown's cancel cause | Done for `blocked` cancels (a link, console, bridge, firmware or worker block; `EXPERIENCE.md:243`): the couldn't-start banner with the block's cause (AC 4). Cancels the user caused (`stop`, `dialog`, `updating`, …) stay log-only. |
| 6.5 D8: "6.6 moves the cursor to the stop point" | Done (AC 7, D6): every interrupted play and every user STOP leaves the cursor at the resume point (the cut note's start, never before `from_us`); `Done` leaves it (6.7). |
| 6.1 L8 / 6.5 `Settling` | Kept as is: the banner shows when the play is idle (after the settle), so Resume is never enabled while the session still waits for its STOP's ACK. |

### Where things go

- `app/core/src/link/events.rs`, `app/core/src/link/mod.rs` (D1); tests `app/sim/tests/abort_cause.rs` (new), `recovery.rs`, `regress.rs` (C.52).
- `app/services/src/stream.rs` (`Watchdog`, `PlayEndReason::Watchdog`), `app/services/src/worker.rs` (D2), `app/services/src/profiles.rs` (D9); tests `app/services/tests/play.rs`, the profiles tests (C.52).
- `app/gui/src/interruption.rs` (new; `lib.rs`), `app/gui/src/song.rs` (`resume_point`), `app/gui/src/play.rs` (`PlayTrigger::Resume`, `stalled_line`), `app/gui/src/stop.rs` (`StopSource::Stall`), `app/gui/src/app.rs` (D3, D6, D8, D9), `app/gui/src/ui/note_view.rs` (D7), `app/gui/src/ui/main_screen.rs` (`SongView.banner`), `app/gui/src/ui/widgets.rs` (`banner_primary`, `text_link`), `app/gui/src/ui/theme.rs` (tokens).
- Tests: `gui/tests/banner_ui.rs` (G.56, new), `gui/tests/interrupt_app.rs` (G.57, new), `gui/tests/design_tokens.rs` (G.3), the lib tests of `interruption.rs` and `song.rs` (G.55), changed rows of AC 11.

### Existing code to reuse (read before writing)

- `app.rs`: `play_drain` (the settle branch and the `observe` branch; every end logs `play settled` then `play idle`), `play_idle`, `play_worker_gone`, `live_t`, `request_stop`, `send_stop`, `play_stop_retry`, `countdown_drain`/`countdown_cancel`, `request_play` (make it report whether it refused), `begin_play`, `play_at`, `play_buttons` (Resume's label/enabled/tooltip come from its `play_cursor`), `set_cursor`/`cursor_taken`, `song_drain` (where `self.banner` is set today, line ~1214) and the `out.note_view.dismiss` handling (~2864), `open_profile`/`profile_drain` (the request/outcome pattern for D9), `worker_health()`, `Link::health`.
- `play.rs` (`Playback`, `idle_line`, `worker_gone_line`, `PlayTrigger`, `first_refusal`, `button`), `live.rs` (`song_us`), `song.rs` (`play_start_us`, `clock`, `banner_text`, fit notes `FitStatus`), `gating::Block`, `leds::BANNED_WORDS`.
- `ui/note_view.rs` `banner`, `banner_rect`, `BANNER_TAB`, `DISMISS`; `widgets::text_button_enabled`, `TextButtonLook::banner_ghost`, `paint::layout`, `paint::paint_focus_ring`, `widgets::text_node_colored`; the big Play buttons' disabled tooltip (`widgets.rs:957`).
- `ocb_services::stream::{PlayEnd, PlayEndReason}`, worker `end_play`, `handle_stop` (how a command STOP is timed), `step()` order, `on_link_event` (`ControllerEvent`, `PieceAbandoned`); `ocb_services::log::log_dir`; `profiles::{ProfileRequest, ProfileOutcome, run_request, system_opener}`.
- Sim: `FakeController::{inject_event, inject_nak, force_abort, reboot, set_console_ready, set_link_ok}`, `FakePort::{mute_at, unmute_at, present, hook, silent_unplug}`, `SimRig`; the `live_app.rs`/`countdown_app.rs` rigs (`pump`, `advance_ui`, `ONE_AT_A_TIME`, `published` counter).

### What must keep working

- 6.1–6.5 end to end (G.44, G.46, G.48, G.51, G.54): Esc = STOP always; the settle and its lines; the live view and playhead; the countdown's own cancels.
- The import-failure banner (G.28, G.29): look, copy, Dismiss, the click-eating area.
- The session's abandon/STOP behaviour and every C-row of the link session (only the variant's shape changes); the worker's `play end`/`stop` lines; `PLAY_WAIT_US`.
- The profile thread's writes, reloads and "Open profile file" (G.41/G.42 and the profiles tests).
- G.13 (no blocking in `gui/src`: the opener runs on the profile thread), the `ocb-core` purity gate (C.4), G.25 Tab ring (the banner's buttons join the ring only while a banner is up).

### AC → measurement

| AC | Measured by |
|----|-------------|
| 1 abort cause | C.52 sim tests; G.57 `idle` detail |
| 2 watchdog | C.52 `SimRig` (exact limit, each cause, no trip under it); G.57 mute; H.49 unplug and sleep |
| 3 stalled worker | G.57 held worker; code review of the `Stalled` branch |
| 4 which ends | G.55 table tests; G.57 per cause and the no-banner cases |
| 5 STOP | C.52 STOP frames; G.57 `stop` lines; H.49 log |
| 6 copy | G.55 exact strings; G.57 banner text; H.49 owner read |
| 7 cursor | G.55 `resume_point`; G.57 `cursor_us()` and lines; H.49 Resume replays the cut note |
| 8 look | G.56; H.49 eye check vs `key-dialogs.html` |
| 9 actions | G.56 outputs; G.57 lines (resume, dismiss, details, persists, no auto-restart) |
| 10 ids | G.57 seq checks (an outdated seq ignored); C.52 watchdog id |

### H.49 (manual, Switch + OoT; environment in `docs/test-plan.md` › Test environment)

macOS, `app/target/release/bonooru` at the PR head, both boards plugged, controller in the Switch's top USB-C port, Wired Communication On, OoT running with the ocarina out in free play; owner's settings `countdown_s = 4`, `skip_ready_confirm = false`; the agent reads `~/Library/Logs/Bonooru/bonooru.log` (this run's lines after its `start` line). Steps (the dev agent writes the row; all with a bundled example long enough, e.g. "Greensleeves"):
1. Play from start; at about 0:10 unplug the controller's USB-C from the Switch. Within about 1 s: `play watchdog … cause=no_status` (or the EVENT the firmware sent: record which), STOP lines, the banner with tab "Playback stopped", the stop time, cause and fix; the cursor at the stop point; Resume disabled with the Controller/Switch LED's fix as tooltip. Plug it back: the LEDs turn green, Resume enables by itself, nothing plays by itself (wait 10 s). Click Resume → confirm → countdown → the song resumes at the note that was cut.
2. Play; mid-song press the Switch's power button (sleep). The banner names the cause the app saw (`usb_suspended`, `controller_silent` or `controller_restarted`: record which; the owner judges the copy). Wake the Switch, take the ocarina out, Resume.
3. Play; mid-song unplug the bridge from the Mac → "the bridge was unplugged. Plug it back in, then Resume." Plug it back, Resume.
4. Dismiss closes the banner; on another banner, Details opens Finder at `~/Library/Logs/Bonooru` and the banner stays.
5. Play from cursor; during the countdown turn Wired Communication off → "Playback couldn’t start – the Switch isn't ready. …"; turn it on, Resume.
6. Esc mid-play: no banner; the cursor is at the stop point; Play from cursor starts there.
7. Eye check of the banner vs `mockups/key-dialogs.html` (Resume parchment, Dismiss ghost, Details at the right).
8. (Review 1 D-1) Owner decision: `Failed(_)` and the local refusals `Busy`, `Stopping`, `NoCredit` show "the controller refused the song"; keep or rewrite that copy.

### Anti-flake (E4-A4)

- App tests: the worker clock and the UI clock are fake; waits move the fake clocks (`pump`, `advance_ui`) and are bounded; never a real-time wait for a fake-clock event. The 500 ms watchdog, the 500 ms settle and the 3 s stall are reached by advancing the fake clocks, then asserted; ordering between the worker's end and the app's frame is made deterministic as in 6.5 review 1 (mute before the action, check the published-snapshot counter, not a sleep).
- Worker tests: `SimRig` on the fake clock; the watchdog limit tested at `limit − 1 µs` (no end) and `limit` (end).
- The stalled-worker case: the rig's worker thread is held (not stepped / a backend hook blocking a scan) while only the UI clock advances; no real-time sleep is needed to reach 3 s.

### E4-A5

Banner creation, the cursor rule, the stall end and the countdown's blocked cancel run in `play_drain`/`countdown_drain` (first pass of `logic`), so a hidden window still stops, moves the cursor and arms the banner. Resume, Dismiss and Details are user input read in `ui()` first pass (like the Play click); Resume then goes through `request_play`/`begin_play`, whose countdown advances in `logic`. The watchdog runs in the worker. A source assertion in G.57 (the banner is shown only from functions called by `logic`).

### Deferred out of this story (H.49 triage, 2026-12-14)

| Item | Decision |
|---|---|
| H.49 F1: in "Greensleeves" near 0:06 the same three notes (G, A, B: one long, two short) never sound on the Switch, in every play, with nothing logged | Deferred to Story 6.7 (its AC 2 asks for 0 wrong notes on the reference piece). Not a 6.6 change: the compiled timeline is valid and the controller plays it without an EVENT. Compiler output (fit +12): 4.5167 s A+stick↑ (B5, 83); 5.0167 s R+stick↑ (G5, 79) pressed in the same event that releases A (a direct button swap, no gap); 5.75 s R released and the stick centred, 5.7667 s A (A5, 81); 6.0167 s Y (B5, 83) in the same event that releases A. Hypotheses, to check on the bench with `ocb-dev` and these exact events: (a) OoT ignores a note button pressed in the same frame another is released (no release gap between different buttons; the profile has `min_gap_same_button` only); (b) R as a note button behaves differently from the other buttons when pressed with the stick held (R+stick↑ is the only R note); (c) the 1-frame modifier lead before A at 5.7667 s (stick centred 16.7 ms before) is under OoT's 2-frame (U7) minimum. DW-1. |
| H.49 F3: a controller re-plugged after the watchdog reboots, but the app sees it only at the next Play (`nak PieceAbandoned reason=ControllerRebooted` → "couldn’t start – the controller restarted"); the LEDs are green and Resume is enabled meanwhile | Deferred to the Epic 6 retrospective (an action or a small story before or with 6.7). Hypothesis: the reboot rules cannot fire. `NAK VERSION` comes only for a session command, and the STATUS rule (`abort_count` 0 and `last_event` NONE after one that was not both, `docs/link-protocol.md:401`) cannot see it, because the play was cut by the app's watchdog: the controller had no abort before it lost power. The retransmitted STOP, a sync point, is then ACKed by the fresh boot (`stop acked … after_us=92550601`). After Switch sleep the controller did abort (USB suspend), so the STATUS rule fired. Candidate fix: after a `no_status` watchdog the worker re-HELLOs when STATUS comes back (HELLO has STOP semantics, harmless while idle); or a boot id in STATUS (protocol and firmware change). DW-2. |
| H.49 F4 (owner request): the Switch shows its controller assignment screen ("press L+R … press A") at the first Play after the boards are plugged and after a controller re-plug (not after a bridge re-plug); workaround: A on the app's gamepad | Deferred as a story proposal for the Epic 6 retrospective: an automatic way past the assignment screen (e.g. after a controller (re)enumeration, the readiness confirm offers or sends the A press, subject to `console_ready`). Not trivially in scope: it changes what the app sends on its own, against "the app never restarts by itself". DW-3. |
| Review 1 D-1: `Failed`/`Busy`/`Stopping`/`NoCredit` show "the controller refused the song" | Closed at H.49: the owner keeps the copy. |

### E5-A2 (new dependencies)

No new crate expected: std, `egui`, the workspace crates, and `opener` =0.8.5 already in `ocb-services` (Story 5.13) for Details. Expected `Cargo.lock` diff: none. If the dev adds a crate anyway, record `https://crates.io/crates/<name>/<exact version>/dependencies` and the number of new `Cargo.lock` entries here.

### Previous story intelligence (6.5)

- The settle: every end logs one `play settled` before `play idle` (H.48 triage); keep that order and put the banner after `play idle`.
- Deterministic ordering in app tests: mute the controller before Esc/the event and unmute when the state is seen; wait on the worker's published-snapshot counter, never a fixed sleep (review 3 M1).
- `held_t` is monotonic within a play and frozen 150 ms after the last STATUS: the stop point can lag the real stop by up to 150 ms; `resume_point` snaps to the note start, so this never matters.
- `SongView` derives `Default`: a new bool must default to the harmless value (6.5 used `gear_locked`).
- Kittest queries: assert on `query_by_role_and_label(..).is_some()` rather than unwrapping (a panic is not an assertion for the red-proof script).
- New copy goes through `leds::BANNED_WORDS`; `ui.scope_id()` not `ui.id()`; `cargo fmt` reflows code (take red-proof patterns from formatted source).

### Git intelligence (last commits)

`282c6bc` merged 6.5 (PR #77): `live.rs`, `Playback::Settling`, `PlayClock`, the live gamepad view, the locks; `34fe64e` H.48 triage (every end logs `play settled`). No dependency change in Epic 6.

### Latest tech information

No library change: egui/eframe/kittest 0.37, `opener` 0.8.5 (default features off: `opener::open` only, no `reveal`), toolchain 1.100.0. A disabled app button senses hover only (`widgets::button_sense`), so `on_hover_text` still shows its tooltip (the big Play buttons do this).

### Project Structure Notes

- Workspace `app/`: `ocb-core` (link session; purity gate), `ocb-services` (stream, worker, profiles, log), `ocb-app` (`gui/`), `ocb-sim` (test-only). Exact pins, no `[workspace.dependencies]`.
- Clippy denies unwrap/expect/panic/indexing in library code; tests never call `App::new(`; G.13: no blocking calls in `gui/src`.
- Repo content in English. Never commit `_bmad/`, `.claude/` or the skills.

### References

- [Source: _bmad-output/planning-artifacts/epics.md#Story 6.6; UX-DR45]
- [Source: ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md:82, 136, 194, 195, 200, 243, 245–250, 351–355, 425, 433, 435]
- [Source: ux-designs/ux-bonooru-2026-11-20/DESIGN.md:54–55, 91, 460–470, 677, 736; mockups/key-dialogs.html (`.banner`, `.b-actions`, `.bb.p`, `.bb.g`, `.details`, line 558)]
- [Source: docs/link-protocol.md:123–126, 229, 232–233, 258–261, 293, 352, 357]
- [Source: _bmad-output/implementation-artifacts/6-5-playing-state-and-live-gamepad-view.md (D3, D7, D8, Deferred); 6-4 (AC 6, Deferred); 6-3 (D1); 6-2 (D7); 6-1 (AC 4, reviews L8, L14, L15)]
- [Source: app/core/src/link/{events,mod}.rs; app/services/src/{stream,worker,profiles,log}.rs; app/gui/src/{app,play,live,song,stop,gating}.rs; app/gui/src/ui/{note_view,main_screen,widgets,theme}.rs]

## Tasks / Subtasks

- [x] Task 1: Core abort cause (AC 1): `ControllerAborted { event }`, sim tests updated, `abort_cause.rs` (C.52)
- [x] Task 2: Worker watchdog (AC 2, 5, 10): `Watchdog`, `PlayEndReason::Watchdog`, `watch_play`, `play watchdog` line (C.52)
- [x] Task 3: Details request (AC 9): `ProfileRequest::OpenFolder`, `ProfileOutcome::FolderOpened` (C.52)
- [x] Task 4: Model (AC 4, 6, 7): `interruption.rs`, `song::resume_point`, `PlayTrigger::Resume`, `StopSource::Stall` (G.55)
- [x] Task 5: Banner view (AC 8): `BannerView`, Resume/Dismiss/Details, `banner_primary`, `text_link`, tokens (G.56, G.3)
- [x] Task 6: App (AC 3, 4, 5, 7, 9, 10): `Banner` state and lines, `play_idle_with`, cursor rule, stall end, countdown banner, Resume/Dismiss/Details wiring, song change closes (G.57; changed rows)
- [x] Task 7: Docs (test-plan C.52, G.55–G.57, H.49 and notes; link-protocol app rule; README; EXPERIENCE; DESIGN); red proofs with `tools/red-proof.sh`; all green (fmt, clippy, tests)

## Dev Agent Record

### Agent Model Used

Claude Opus 5.5 (claude-opus-5-5), gds-dev-story, run without the owner (decisions per the D-notes).

### Debug Log References

- `cargo test -p ocb-services --test play` does not build alone (the `sim` module needs the feature the workspace enables): services tests run with `--workspace` or without `-p` (also in the red-proof specs).
- The full workspace run first failed only in `g46_shortcuts_play_from_cursor_and_from_start`: a STOP now moves the cursor (AC 7); the test now checks the cursor at play 2's stop point and sets it back with a ruler click (changed row G.46).
- G.57 found a bug: in `play_drain` `Playback::observe` sets the state idle before the end is applied, so `play_idle_with` read `playback.id()` = `None` and the banner logged `play_id=-`. `play_idle_with` now takes the play id from its caller (red proof A4).
- G.57 reboot case: `FakeController::reboot()` alone is not seen by a streaming app in the rig (no NAK until the next frame); modelled as G.14 does, `reboot()` + `inject_raw_nak(NAK_VERSION, 0, 0)`.
- Red proofs (E5-A3) with `tools/red-proof.sh --spec` (specs below), every row as expected except the two declared/fixed ones noted after the table:

| Proof | Test | Mutation | Result |
|---|---|---|---|
| K1 | `c52_underrun_names_its_event` | `ControllerAborted { event: Some(code) }` → `event: None` in `on_event` | RED (abort_cause.rs:50) |
| K2 | `c52_an_abort_without_event_names_none` | the STATUS rise gives `event: Some(Late)` | RED (abort_cause.rs:50) |
| W1 | `c52_watchdog_no_status_mid_play` | limit `>= PLAY_WATCHDOG_US` → `> PLAY_WATCHDOG_US + 1000` | RED ("not ended at the limit") |
| W2 | `c52_watchdog_counts_from_the_start` | `rx.max(started)` → `rx` | RED ("ended before the limit") |
| W3 | `c52_watchdog_no_link` | `NoLink` → `NotReady` | RED |
| W4 | `c52_watchdog_not_ready` | the first bad STATUS's time not kept (`(cause, now)`) | RED |
| W5 | `c52_watchdog_no_status_mid_play` | no `session.stop()` | RED ("no STOP after the watchdog") |
| W6 | `c52_no_watchdog_without_a_play` | `watch_play` runs without a stream or start | RED |
| P1 | `c52_open_folder_answers_with_its_seq` | `seq: *seq + 1` | RED |
| L1 | `g55_tab_of` | `refused` no longer forces not_started | RED |
| L2 | `g55_cause_of_end_table` | LATE → `Underrun` | RED |
| L3 | `g55_cause_of_block_table` | `SwitchNotReady` → `LinkLost` | RED |
| L4 | `g55_text_exact` | en dash → hyphen | RED |
| L5 | `g55_copy_banned_words` | "refused the song online" | RED |
| L6 | `g55_lines` | `result=` → `r=` in `details_line` | RED |
| L7 | `g55_resume_point` | `t <= stop_us` → `t < stop_us` | RED |
| L8 | `g55_resume_point` | dropped notes not skipped | RED |
| U1 | `g56_layout_and_looks` | group width + 4 (not centred) | RED |
| U2 | `g56_layout_and_looks` | gap + 2 | RED |
| U3 | `g56_disabled_resume` | Resume always enabled | RED |
| U4 | `g56_enabled_actions` | Resume reports seq + 1 | RED |
| U5 | `g56_enabled_actions` | Details reports 0 | RED |
| U6 | `g56_layout_and_looks` | underline 6 above the baseline | RED |
| U7 | `g56_layout_and_looks` | Details a `Button` node | RED |
| U8 | `g56_layout_and_looks` | primary fill = banner fill | RED |
| U9 | `g56_disabled_resume` | no tooltip | RED |
| U10 | `g56_import_banner_dismiss_only` | Details always drawn | RED |
| U11 | `g3_banner_action_tokens` | `DETAILS_SIZE` 14 | RED |
| A1 | `g57_controller_interruptions_show_their_banner` | USB_SUSPENDED → `Late` | RED |
| A2 | `g57_esc_moves_the_cursor_without_banner` | no `set_cursor(at, "play")` | RED |
| A3 | `g57_done_play_no_banner` | the cursor rule also for `Done` | RED |
| A4 | `g57_controller_interruptions_show_their_banner` | `play_idle_with(self.playback.id(), …)` (the bug above) | RED |
| A5 | `g57_blocked_countdown_banner` | no banner on a blocked cancel | RED (bounded pump assert) |
| A6 | `g57_resume_plays_from_the_resume_point` | Resume does not close `by=resume` | RED |
| A7 | `g57_resume_plays_from_the_resume_point` | Resume plays from the start | RED |
| A8 | `g57_resume_gated_persists_and_dismiss` | Dismiss closes `by=replaced` | RED |
| A9 | `g57_details_opens_the_log_folder` | another path asked | RED |
| A10 | `g57_stalled_worker_ends_the_play` | stall STOP logged as `esc` | RED |
| A11 | `g57_muted_controller_watchdog_banner` | no_status → `Worker` | RED |
| A12 | `g57_port_lost_shows_bridge_unplugged` | PortLost → `LinkLost` | RED |
| A13 | `g57_semantic_nak_couldnt_start` | refused copy changed | RED |
| A14 | `g57_play_and_song_close_the_banner` | a new song closes `by=dismiss` | RED |
| A15 | `g57_banner_lives_in_logic` | a third `BannerKind::play(` (in `close_banner`) | RED |
| A16 | `g57_resume_through_the_confirm` | Resume closes only with the confirm skipped | RED |
| A18 | `g57_details_opens_the_log_folder` | the outcome logged with seq + 1 | RED (bounded pump assert) |
| A19 | `g57_banner_lives_in_logic` | `pub fn egui() {}` in `interruption.rs` | RED (first try with `egui_marker` stayed GREEN: one word, not `egui`; the mutation was wrong, not the test) |
| G46 | `g46_shortcuts_play_from_cursor_and_from_start` | no `set_cursor(at, "play")` | RED |

- **Declared (E5-A3): A17**, the seq filter on Resume (`out.note_view.resume.filter(|s| self.play_banner(*s))`) removed stays GREEN: the banner is drawn and its click read in the same frame, so through the UI a Resume always names the banner up; a stale seq needs a banner replaced between draw and read, which a frame cannot produce. ~~Alternative: code review, and the same filter shape for Details and Dismiss is exercised (A8, A9, A18)~~ (wrong: those proofs touch no filter; corrected by review 1 L7, see "Declared (E5-A3), review 1" below).
- The sim C.52 tests for LATE, USB_SUSPENDED, the injected UNDERRUN and LINK_LOST share K1/K2's helper (`check`); K1 shows the helper goes red.
- The proof specs as run (`tools/red-proof.sh --spec`): spec66a (K1–P1), spec66b (L1–U11; its first L5 used a word not in the banned list and stayed GREEN, its first L8 pattern was not unique), spec66c (L5, L8 again), spec66d (A1–G46), spec66e (A19 again):

```bash
L=app/core/src/link/mod.rs
W=app/services/src/worker.rs
P=app/services/src/profiles.rs
proof --id K1 -p ocb-sim --test-target abort_cause --test c52_underrun_names_its_event --exact --file $L --old '_ => self.abandon(AbandonReason::ControllerAborted { event: Some(code) }),' --new '_ => self.abandon(AbandonReason::ControllerAborted { event: None }),'
proof --id K2 -p ocb-sim --test-target abort_cause --test c52_an_abort_without_event_names_none --exact --file $L --old 'self.abandon(AbandonReason::ControllerAborted { event: None });' --new 'self.abandon(AbandonReason::ControllerAborted { event: Some(EventCode::Late) });'
proof --id W1 --test-target play --test c52_watchdog_no_status_mid_play --exact --file $W --old 'if now.saturating_sub(last) >= PLAY_WATCHDOG_US {' --new 'if now.saturating_sub(last) > PLAY_WATCHDOG_US + 1000 {'
proof --id W2 --test-target play --test c52_watchdog_counts_from_the_start --exact --file $W --old 'let last = self.status.map_or(started, |(_, rx)| rx.max(started));' --new 'let last = self.status.map_or(started, |(_, rx)| rx);'
proof --id W3 --test-target play --test c52_watchdog_no_link --exact --file $W --old 'Some(Watchdog::NoLink)' --new 'Some(Watchdog::NotReady)'
proof --id W4 --test-target play --test c52_watchdog_not_ready --exact --file $W --old '(cause, self.flags_bad_since.map_or(now, |(_, t)| t))' --new '(cause, now)'
proof --id W5 --test-target play --test c52_watchdog_no_status_mid_play --exact --file $W --old $'        // `stop()` cannot fail in `Connected`.\n        let _ = c.session.stop();' --new '        // no STOP'
proof --id W6 --test-target play --test c52_no_watchdog_without_a_play --exact --file $W --old $'let Some(id) = self.stream.as_ref().map(Streamer::id) else {\n            return;\n        };' --new 'let id = self.stream.as_ref().map_or(0, Streamer::id);' --file $W --old $'let Some(started) = self.play_started_us else {\n            return;\n        };' --new 'let started = self.play_started_us.unwrap_or(0);'
proof --id P1 --test-target profile_writer --test c52_open_folder_answers_with_its_seq --exact --file $P --old '            seq: *seq,' --new '            seq: *seq + 1,'
I=app/gui/src/interruption.rs
S=app/gui/src/song.rs
N=app/gui/src/ui/note_view.rs
WG=app/gui/src/ui/widgets.rs
T=app/gui/src/ui/theme.rs
A=app/gui/src/app.rs
proof --id L1 -p ocb-app --lib --test g55_tab_of --file $I --old 'if !started || cause == Cause::Refused {' --new 'if !started {'
proof --id L2 -p ocb-app --lib --test g55_cause_of_end_table --file $I --old 'Some(EventCode::Late) => Cause::Late,' --new 'Some(EventCode::Late) => Cause::Underrun,'
proof --id L3 -p ocb-app --lib --test g55_cause_of_block_table --file $I --old 'Block::SwitchNotReady => Cause::SwitchNotReady,' --new 'Block::SwitchNotReady => Cause::LinkLost,'
proof --id L4 -p ocb-app --lib --test g55_text_exact --file $I --old '"Playback stopped at {} \u{2013} {c}. {f}",' --new '"Playback stopped at {} - {c}. {f}",'
proof --id L5 -p ocb-app --lib --test g55_copy_banned_words --file $I --old 'Cause::Refused => "the controller refused the song",' --new 'Cause::Refused => "the controller refused the song (error)",'
proof --id L6 -p ocb-app --lib --test g55_lines --file $I --old 'Ok(r) => format!("details seq={seq} result={r}"),' --new 'Ok(r) => format!("details seq={seq} r={r}"),'
proof --id L7 -p ocb-app --lib --test g55_resume_point --file $S --old '.filter(|&t| t >= from_us && t <= stop_us)' --new '.filter(|&t| t >= from_us && t < stop_us)'
proof --id L8 -p ocb-app --lib --test g55_resume_point --file $S --old '.filter(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)' --new '.filter(|n| n.pitch.is_some())'
proof --id U1 -p ocb-app --test-target banner_ui --test g56_layout_and_looks --file $N --old 'let group_w = resume_size.map_or(0.0, |s| s.x + bd::ACTION_GAP) + dismiss_size.x;' --new 'let group_w = resume_size.map_or(0.0, |s| s.x + bd::ACTION_GAP + 4.0) + dismiss_size.x;'
proof --id U2 -p ocb-app --test-target banner_ui --test g56_layout_and_looks --file $N --old 'x = rr.right() + bd::ACTION_GAP;' --new 'x = rr.right() + bd::ACTION_GAP + 2.0;'
proof --id U3 -p ocb-app --test-target banner_ui --test g56_disabled_resume --file $N --old 'resume_id(), r.enabled);' --new 'resume_id(), true);'
proof --id U4 -p ocb-app --test-target banner_ui --test g56_enabled_actions --file $N --old 'out.resume = Some(view.seq);' --new 'out.resume = Some(view.seq + 1);'
proof --id U5 -p ocb-app --test-target banner_ui --test g56_enabled_actions --file $N --old 'out.details = Some(view.seq);' --new 'out.details = Some(0);'
proof --id U6 -p ocb-app --test-target banner_ui --test g56_layout_and_looks --file $WG --old 'let y = pos.y + baseline + bd::DETAILS_UNDERLINE_OFFSET;' --new 'let y = pos.y + baseline - 6.0;'
proof --id U7 -p ocb-app --test-target banner_ui --test g56_layout_and_looks --file $WG --old 'resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));' --new 'resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));'
proof --id U8 -p ocb-app --test-target banner_ui --test g56_layout_and_looks --file $WG --old 'fill: Some(b::PRIMARY_FILL),' --new 'fill: Some(b::FILL),'
proof --id U9 -p ocb-app --test-target banner_ui --test g56_disabled_resume --file $N --old 'let resp = resp.on_hover_text(r.tooltip);' --new 'let resp = resp;'
proof --id U10 -p ocb-app --test-target banner_ui --test g56_import_banner_dismiss_only --file $N --old 'if view.details {' --new 'if true {'
proof --id U11 -p ocb-app --test-target design_tokens --test g3_banner_action_tokens --file $T --old 'pub const DETAILS_SIZE: f32 = 13.0;' --new 'pub const DETAILS_SIZE: f32 = 14.0;'
I=app/gui/src/interruption.rs
S=app/gui/src/song.rs
proof --id L5 -p ocb-app --lib --test g55_copy_banned_words --file $I --old 'Cause::Refused => "the controller refused the song",' --new 'Cause::Refused => "the controller refused the song online",'
proof --id L8 -p ocb-app --lib --test g55_resume_point --file $S --old $'    notes\n        .iter()\n        .filter(|n| n.pitch.is_some() && n.status != FitStatus::Dropped)' --new $'    notes\n        .iter()\n        .filter(|n| n.pitch.is_some())'
I=app/gui/src/interruption.rs
A=app/gui/src/app.rs
G="-p ocb-app --test-target interrupt_app --exact"
proof --id A1 $G --test g57_controller_interruptions_show_their_banner --file $I --old 'Some(EventCode::UsbSuspended) => Cause::UsbSuspended,' --new 'Some(EventCode::UsbSuspended) => Cause::Late,'
proof --id A2 $G --test g57_esc_moves_the_cursor_without_banner --file $A --old 'self.set_cursor(at, "play");' --new 'let _ = at;'
proof --id A3 $G --test g57_done_play_no_banner --file $A --old '.filter(|_| cause.is_some() || stopped)' --new '.filter(|_| cause.is_some() || stopped || true)'
proof --id A4 $G --test g57_controller_interruptions_show_their_banner --file $A --old 'self.play_idle_with(Some(id), Some(play::idle_line(&end)), cause, stopped);' --new 'self.play_idle_with(self.playback.id(), Some(play::idle_line(&end)), cause, stopped);'
proof --id A5 $G --test g57_blocked_countdown_banner --file $A --old 'self.show_banner(BannerKind::play(cause, false, c.from_us, None, Some(c.seq)));' --new 'let _ = cause;'
proof --id A6 $G --test g57_resume_plays_from_the_resume_point --file $A --old $'        if trigger == PlayTrigger::Resume {\n            self.close_banner(CloseBy::Resume);\n        }' --new ''
proof --id A7 $G --test g57_resume_plays_from_the_resume_point --file $A --old '.map(|_| (PlayFrom::Cursor, PlayTrigger::Resume))' --new '.map(|_| (PlayFrom::Start, PlayTrigger::Resume))'
proof --id A8 $G --test g57_resume_gated_persists_and_dismiss --file $A --old 'self.close_banner(CloseBy::Dismiss);' --new 'self.close_banner(CloseBy::Replaced);'
proof --id A9 $G --test g57_details_opens_the_log_folder --file $A --old 'path: dir.clone(),' --new 'path: dir.join("x"),'
proof --id A10 $G --test g57_stalled_worker_ends_the_play --file $A --old 'stop::requested_line(StopSource::Stall, self.any_dialog_open(), result),' --new 'stop::requested_line(StopSource::Esc, self.any_dialog_open(), result),'
proof --id A11 $G --test g57_muted_controller_watchdog_banner --file $I --old 'Watchdog::NoStatus => Cause::ControllerSilent,' --new 'Watchdog::NoStatus => Cause::Worker,'
proof --id A12 $G --test g57_port_lost_shows_bridge_unplugged --file $I --old 'PlayEndReason::PortLost => Cause::BridgeUnplugged,' --new 'PlayEndReason::PortLost => Cause::LinkLost,'
proof --id A13 $G --test g57_semantic_nak_couldnt_start --file $I --old 'Cause::Refused => "the controller refused the song",' --new 'Cause::Refused => "the song was refused",'
proof --id A14 $G --test g57_play_and_song_close_the_banner --file $A --old 'self.close_banner(CloseBy::Song);' --new 'self.close_banner(CloseBy::Dismiss);'
proof --id A15 $G --test g57_banner_lives_in_logic --file $A --old $'    fn close_banner(&mut self, by: CloseBy) {\n' --new $'    fn close_banner(&mut self, by: CloseBy) {\n        let _ = || BannerKind::play(Cause::Worker, true, 0, None, None);\n'
proof --id A16 $G --test g57_resume_through_the_confirm --file $A --old 'if trigger == PlayTrigger::Resume {' --new 'if trigger == PlayTrigger::Resume && self.settings_file.values.skip_ready_confirm {'
proof --id A17 $G --test g57_resume_gated_persists_and_dismiss --file $A --old 'let resume = out.note_view.resume.filter(|s| self.play_banner(*s));' --new 'let resume = out.note_view.resume;'
proof --id A18 $G --test g57_details_opens_the_log_folder --file $A --old 'Ok(()) => interruption::details_line(seq, Ok("opened")),' --new 'Ok(()) => interruption::details_line(seq + 1, Ok("opened")),'
proof --id A19 $G --test g57_banner_lives_in_logic --file $I --old 'pub fn cause_of_end(' --new $'pub fn egui_marker() {}\npub fn cause_of_end('
proof --id G46 -p ocb-app --test-target play_app --exact --test g46_shortcuts_play_from_cursor_and_from_start --file $A --old 'self.set_cursor(at, "play");' --new 'let _ = at;'
I=app/gui/src/interruption.rs
proof --id A19 -p ocb-app --test-target interrupt_app --exact --test g57_banner_lives_in_logic --file $I --old 'pub fn cause_of_end(' --new $'pub fn egui() {}\npub fn cause_of_end('
```

- **Review 1 red proofs** (`tools/red-proof.sh --spec spec66r1`, toolchain 1.100.0): 22 of 22 as expected, `.rs` checksums matched.

| Proof | Test | Mutation | Result |
|---|---|---|---|
| R1 (M1) | `g57_resume_refused_too_short_keeps_the_banner` | no slice check for Resume in `request_play` (`if false && …`) | RED (`closed seq=1 by=resume` logged) |
| R2 (M2) | `g57_worker_gone_while_settling_keeps_the_end` | `play_worker_gone` ignores the held settle end | RED (no `controller_silent` banner) |
| R3 (M4) | `g57_blocked_countdown_moves_the_cursor_to_its_start` | no `set_cursor(c.from_us, "play")` | RED ("the cursor at from_us") |
| R4 (M3) | `g57_muted_controller_watchdog_banner` | watchdog limit − 100 ms | RED (`after_us` 400000) |
| R5 (L8) | `g57_muted_controller_watchdog_banner` | the watchdog sends no STOP | RED ("a STOP frame after the mute") |
| R6 (L1) | `g55_tab_of` | `refused` forces not_started again | RED |
| R7 (L2) | `c52_watchdog_cause_change_starts_over` | the first bad time kept across a cause change | RED |
| R8 (L4) | `c52_play_then_stop_in_one_batch_never_starts` | a Play before a STOP in the batch starts | RED (START sent) |
| R9 (L5) | `g57_tempo_edit_rescales_the_banner` | the banner not rescaled on a tempo edit | RED |
| R10 (L5) | `g55_banner_at` | `BannerKind::at` keeps the old text time | RED |
| R11 (L7) | `g55_acts_on_its_seq` | `acts_on` without the seq compare | RED ("an older seq") |
| R12 (L7) | `g55_acts_on_its_seq` | `acts_on` without the play-only check | RED ("no Resume on an import") |
| R13 (L9) | `g57_details_error_never_logs_the_path` | the opener's error text logged | RED (bounded pump assert) |
| R14 (L10) | `g57_banner_lives_in_logic` | `Tab::label` uses `crate::ui::note_view::BANNER_TAB` again | RED |
| R15 (L12) | `g56_details_hot_and_resume_enter` | Details hot only when hovered | RED ("amber while focused") |
| R16 (L12) | `g56_details_hot_and_resume_enter` | Details hot only when focused | RED ("amber while hovered") |
| R17 (L12) | `g56_details_hot_and_resume_enter` | no focus ring on Details | RED |
| R18 (L12) | `g56_details_hot_and_resume_enter` | Resume reports only a pointer click | RED ("Enter on the focused Resume") |
| R19 (L8) | `g57_semantic_nak_couldnt_start` | the session's abandon sends no STOP (`do_stop`) | RED (bounded pump assert) |
| R20 (L8) | `g57_controller_interruptions_show_their_banner` | no HELLO after a reboot (`self.open` removed) | RED (bounded pump assert, "the HELLO") |
| R21 (L8) | `c52_watchdog_not_ready` | the watchdog sends no STOP | RED |
| R22 (M2, G.54) | `g54_settle_lives_in_logic` | `play_worker_gone` without its `settled` line | RED |

- **Declared (E5-A3), review 1:**
  - **A17 corrected (L7).** The earlier declaration said "the same filter shape for Details and Dismiss is exercised (A8, A9, A18)": wrong, none of those touch a filter. Now: the decision is one pure function, `interruption::acts_on(banner, seq, play_only)`, unit-tested and red-proven (R11, R12). Removing the call-site filters in `ui()` (Resume `.filter(|s| self.play_banner(*s))`, Details the same, Dismiss `interruption::acts_on(…, false)`) stays GREEN, all three for one reason: the banner is drawn and its click read in the same frame, so through the UI an action always names the banner up; a stale seq needs a banner replaced between draw and read, which a frame cannot produce. Alternative: R11/R12 on the predicate, and code review of the three one-line call sites.
  - **L3** (`live_t()` first in `play_drain`): kittest always runs `ui()`, which calls `live_t()` every frame, so a hidden window (the only case the move changes) cannot be emulated; same alternative as G.44/G.54/G.57's E4-A5 source checks: code review.
  - **L6** (dialog cancel with a banner block): the real case is the firmware-update dialog opened by a snapshot during a countdown in the same frame as the block; the sim rig cannot change the controller's protocol version mid-session, and opening a dialog by hand while the gate blocks loses the race to the blocked cancel (which already shows the banner). Alternative: code review; the banner itself on a blocked cancel is A5/R3.
  - **L11** (`watchdog … detail=stop_failed`): `Session::stop` cannot fail in `Connected` (the watchdog's own guard), so the line cannot be produced; the STOP itself is W5/R5/R21.
- Review 1 test notes: a mid-song semantic NAK cannot be produced in the G.57 rig (every example is prefilled whole into the controller's queue, so no QUEUE_EVENT follows START); L1 is proven at G.55 (R6, and the exact "stopped at 2:31 … refused" text). The M1 score (`A#5/16 G#5/16 D5/16 C5/16 D#5/16 C#6/4` at tempo 120) was found by a throwaway search: its slices from about half the cursors drop a note (frame rounding) while the whole song plays every note; the test clicks the ruler until such a cursor (bounded).
- The review-1 proof spec as run (spec66r1):

```bash
A=app/gui/src/app.rs
I=app/gui/src/interruption.rs
W=app/services/src/worker.rs
WG=app/gui/src/ui/widgets.rs
N=app/gui/src/ui/note_view.rs
L=app/core/src/link/mod.rs
G="-p ocb-app --test-target interrupt_app --exact"
proof --id R1 $G --test g57_resume_refused_too_short_keeps_the_banner --file $A --old 'if self.slice_too_short(self.play_cursor_start_us()) {' --new 'if false && self.slice_too_short(self.play_cursor_start_us()) {'
proof --id R2 $G --test g57_worker_gone_while_settling_keeps_the_end --file $A --old 'if let Some((end, since)) = self.settle {' --new 'if let Some((end, since)) = self.settle.filter(|_| false) {'
proof --id R3 $G --test g57_blocked_countdown_moves_the_cursor_to_its_start --file $A --old 'self.set_cursor(c.from_us, "play");' --new 'let _ = c.from_us;'
proof --id R4 $G --test g57_muted_controller_watchdog_banner --file $W --old 'if now.saturating_sub(last) >= PLAY_WATCHDOG_US {' --new 'if now.saturating_sub(last) >= PLAY_WATCHDOG_US - 100_000 {'
proof --id R5 $G --test g57_muted_controller_watchdog_banner --file $W --old 'let stop_failed = c.session.stop().is_err();' --new 'let stop_failed = false;'
proof --id R6 -p ocb-app --lib --test g55_tab_of --file $I --old $'    if started {\n        Tab::Stopped' --new $'    if started && _cause != Cause::Refused {\n        Tab::Stopped'
proof --id R7 --test-target play --exact --test c52_watchdog_cause_change_starts_over --file $W --old 'Some((was, t)) if was == cause => (cause, t),' --new 'Some((_, t)) => (cause, t),'
proof --id R8 --test-target play --exact --test c52_play_then_stop_in_one_batch_never_starts --file $W --old 'if last_stop.is_some_and(|s| s > i) =>' --new 'if last_stop.is_some_and(|s| s > i) && false =>'
proof --id R9 $G --test g57_tempo_edit_rescales_the_banner --file $A --old 'b.kind.at(at)' --new '{ let _ = at; b.kind }'
proof --id R10 -p ocb-app --lib --test g55_banner_at --file $I --old '                text: text(cause, tab, at_us),' --new '                text: text(cause, tab, 0),'
proof --id R11 -p ocb-app --lib --test g55_acts_on_its_seq --file $I --old 'up.is_some_and(|b| b.seq == seq && (!play_only || b.kind.is_play()))' --new 'up.is_some_and(|b| !play_only || b.kind.is_play())'
proof --id R12 -p ocb-app --lib --test g55_acts_on_its_seq --file $I --old 'up.is_some_and(|b| b.seq == seq && (!play_only || b.kind.is_play()))' --new 'up.is_some_and(|b| b.seq == seq)'
proof --id R13 $G --test g57_details_error_never_logs_the_path --file $A --old $'                        Err(_) => {\n                            interruption::details_line(seq, Err(interruption::DETAILS_OPEN_FAILED))\n                        }' --new '                        Err(e) => interruption::details_line(seq, Err(e)),'
proof --id R14 $G --test g57_banner_lives_in_logic --file $I --old 'Self::Import => TAB_IMPORT,' --new 'Self::Import => crate::ui::note_view::BANNER_TAB,'
proof --id R15 -p ocb-app --test-target banner_ui --exact --test g56_details_hot_and_resume_enter --file $WG --old 'let hot = resp.hovered() || resp.has_focus();' --new 'let hot = resp.hovered();'
proof --id R16 -p ocb-app --test-target banner_ui --exact --test g56_details_hot_and_resume_enter --file $WG --old 'let hot = resp.hovered() || resp.has_focus();' --new 'let hot = resp.has_focus();'
proof --id R17 -p ocb-app --test-target banner_ui --exact --test g56_details_hot_and_resume_enter --file $WG --old $'    paint::paint_focus_ring(ui, &resp, 2.0, false);\n    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));' --new '    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));'
proof --id R18 -p ocb-app --test-target banner_ui --exact --test g56_details_hot_and_resume_enter --file $N --old 'if resp.clicked() && r.enabled {' --new 'if resp.clicked_by(egui::PointerButton::Primary) && r.enabled {'
proof --id R19 $G --test g57_semantic_nak_couldnt_start --file $L --old $'            self.push_event(LinkEvent::PieceAbandoned { reason });\n        }\n        self.do_stop();' --new $'            self.push_event(LinkEvent::PieceAbandoned { reason });\n        }'
proof --id R20 $G --test g57_controller_interruptions_show_their_banner --file $L --old $'                reason: AbandonReason::ControllerRebooted,\n            });\n        }\n        self.open(now_us);' --new $'                reason: AbandonReason::ControllerRebooted,\n            });\n        }'
proof --id R21 --test-target play --exact --test c52_watchdog_not_ready --file $W --old 'let stop_failed = c.session.stop().is_err();' --new 'let stop_failed = false;'
proof --id R22 -p ocb-app --test-target live_app --exact --test g54_settle_lives_in_logic --file $A --old 'play::settled_line(id, micros(waited), SettledBy::Port)' --new 'format!("{id} {waited:?} {:?}", SettledBy::Port)'
```

- **Review 2 red proofs** (`tools/red-proof.sh --spec spec66r2`, toolchain 1.100.0): 6 of 6 as expected, `.rs` checksums matched.

| Proof | Test | Mutation | Result |
|---|---|---|---|
| R23 (N1) | `g57_worker_gone_while_stop_settles_no_banner` | the settling end applied with `stopped = false` | RED (cursor not at the stop point) |
| R24 (N1) | `g57_worker_gone_while_stop_settles_no_banner` | the settling end applied with a `worker` cause | RED (a banner is up) |
| R25 (N2) | `g57_blocked_countdown_keeps_a_mid_song_cursor` | the blocked cancel always sets the cursor to 0 | RED ("the cursor at from_us") |
| R26 (N2) | `g57_blocked_countdown_keeps_a_mid_song_cursor` | the blocked cancel sets the cursor without the `from_us != cursor` guard | RED (a second `source=play` line) |
| R27 (N4) | `g57_worker_gone_while_settling_keeps_the_end` | `SettledBy::Port` again in `play_worker_gone` | RED (no `by=worker`) |
| R28 (N4) | `g57_worker_gone_while_stop_settles_no_banner` | `SettledBy::Port` again in `play_worker_gone` | RED (no `by=worker`) |

- **Declared (E5-A3), review 2:**
  - **N1, the `Done` variant**: a `Done` end cannot be settling in the rig (nor in practice): the worker handles a STOP before its I/O pass and ends the stream `stopped`, so no later `PLAYBACK_DONE` ends that play. The `Stopped` variant is tested (R23, R24); a `Done` takes the same branch with `cause_of_end(Done) = None` and `stopped = false` (G.55 covers `cause_of_end`).
  - **N2, `set_cursor(c.from_us)` vs `set_cursor(0)`**: the song panel is locked while a countdown runs (`busy`), so a `from_us` > 0 is always the cursor and the guarded `set_cursor` runs only for `from_us` 0, where both mutations agree (an equivalent mutant on every reachable state). The mid-song test pins the cursor and the banner at `from_us` and no reset (R25, R26); the `from_us` 0 move is R3.
  - **N3** (`reason=dialog detail=<block>`): the same path as L6 (a dialog and a banner block in one `countdown_drain`), which the rig cannot produce (L6's reason). Alternative: code review of the one-line change.
  - **N5, N6, N7**: no behaviour change (an unused parameter dropped, the rig's temp dir, a `debug_assert!`); covered by the existing G.55/G.57/C.52 tests.
- The review-2 proof spec as run (spec66r2):

```bash
A=app/gui/src/app.rs
G="-p ocb-app --test-target interrupt_app --exact"
proof --id R23 $G --test g57_worker_gone_while_stop_settles_no_banner --file $A --old $'cause, stopped);\n            return;' --new $'cause, false);\n            return;'
proof --id R24 $G --test g57_worker_gone_while_stop_settles_no_banner --file $A --old $'cause, stopped);\n            return;' --new $'Some(Cause::Worker), stopped);\n            return;'
proof --id R25 $G --test g57_blocked_countdown_keeps_a_mid_song_cursor --file $A --old $'if c.from_us != self.cursor_us && self.song.is_some() {\n                    self.set_cursor(c.from_us, "play");' --new $'if self.song.is_some() {\n                    self.set_cursor(0, "play");'
proof --id R26 $G --test g57_blocked_countdown_keeps_a_mid_song_cursor --file $A --old 'if c.from_us != self.cursor_us && self.song.is_some() {' --new 'if self.song.is_some() {'
proof --id R27 $G --test g57_worker_gone_while_settling_keeps_the_end --file $A --old 'play::settled_line(id, micros(waited), SettledBy::Worker),' --new 'play::settled_line(id, micros(waited), SettledBy::Port),'
proof --id R28 $G --test g57_worker_gone_while_stop_settles_no_banner --file $A --old 'play::settled_line(id, micros(waited), SettledBy::Worker),' --new 'play::settled_line(id, micros(waited), SettledBy::Port),'
```

### Completion Notes List

- Ultimate context engine analysis completed - comprehensive developer guide created
- Task 1 (AC 1): `AbandonReason::ControllerAborted { event: Option<EventCode> }`; the EVENT arm names its code, the STATUS rise `None`; `LINK_LOST` stays `LinkLost`. New `sim/tests/abort_cause.rs`; `recovery.rs`/`regress.rs` updated. `FakeController::set_link_flag` added (the STATUS bit alone, no abort) for the `no_link` watchdog test.
- Task 2 (AC 2, 5, 10): `stream::Watchdog { NoStatus, NotReady, NoLink }`, `PlayEndReason::Watchdog`; `Worker::watch_play` after the I/O pass: connected, a play streaming, 500 ms (`PLAY_WATCHDOG_US`) since the later of the last STATUS and the play's start, or the first bad flag STATUS (`link_ok` first) kept until a good one; STOP through the session, `play watchdog id=… cause=… after_us=… port=…`, the play's id in its end.
- Task 3 (AC 9): `ProfileRequest::OpenFolder { path, seq }` → `ProfileOutcome::FolderOpened { seq, result }` with the injected opener (test in `profile_writer.rs`).
- Task 4 (AC 4, 6, 7): `interruption.rs` (pure): causes, tabs, copy, `Banner`/`BannerKind`, the `banner` lines; `song::resume_point`; `PlayTrigger::Resume`, `StopSource::Stall`, `play::stalled_line`.
- Task 5 (AC 8): `BannerView`/`ResumeView` in `note_view`, `TextButtonLook::banner_primary`, `widgets::text_link`, `BANNER_LINK`, the new `banner_dialogue` tokens in `theme` and `DESIGN.md` (G.3).
- Task 6 (AC 3, 4, 5, 7, 9, 10): `App.banner` + seq, `show_banner`/`close_banner`; `play_idle_with` (cursor rule + banner) from `play_drain` and `play_worker_gone`; the stall branch (best-effort STOP, `worker_stalled`); `countdown_drain`'s blocked cancel banner; Resume/Dismiss/Details on the banner seq; a new song closes it; a Play that starts closes it; Details through the profile thread with `App::log_dir` (real `log::log_dir()`, a temp dir in tests).
- Task 7: docs (test-plan C.52, G.55–G.57, H.49 with an empty result cell and the Story 6.6 note on changed rows; link-protocol "Rules the app applies to a play (Story 6.6)"; README; EXPERIENCE rows; DESIGN banner fields); red proofs above; fmt, clippy `-D warnings`, `cargo test --locked --workspace`, red-proof self-test, `cargo deny check licenses bans`, the accesskit check: all green.
- E5-A2: no new crate, `Cargo.lock` unchanged (`git diff app/Cargo.lock` empty).
- H.49 (manual, Switch + OoT) not run: row written in `docs/test-plan.md` with an empty result for the owner.

#### Review 1 (2026-12-11)

Review: 0 high, 4 medium, 12 low, 1 deferred (`review1.md`). Fixed:
- **M1** `request_play` runs `begin_play`'s slice check for a Resume before closing the banner: a Resume refused `too_short` leaves the banner up (G.57 `g57_resume_refused_too_short_keeps_the_banner`, R1).
- **M2** `play_worker_gone` during `Settling` applies the held end: `play settled … by=port`, its `play idle` line, its banner and its cursor rule (a settling `Done` leaves the cursor); `Stopping` stays the user's STOP (G.57 `g57_worker_gone_while_settling_keeps_the_end`, R2; G.54 source check updated, R22).
- **M3** G.57 muted watchdog: only `after_us >= PLAY_WATCHDOG_US` (C.52 pins the exact limit) (R4).
- **M4** G.57 `g57_blocked_countdown_moves_the_cursor_to_its_start`: Play from cursor (the cursor past the last note, `from_us` 0), a `link_ok` 0 block → the cursor moves to `from_us` with its line (R3).
- **L1** `tab_of` ignores the cause: a refusal after the song was reached is "Playback stopped at m:ss – the controller refused the song. …"; AC 6 changed (verdict b) (G.55, R6).
- **L2** the watchdog's flag timer is per cause (C.52 `c52_watchdog_cause_change_starts_over`, R7).
- **L3** `live_t()` refreshed first in `play_drain`, before the worker-gone and stall ends (declared).
- **L4** the worker never starts a Play with a STOP after it in the same command batch: it ends `Stopped` (`detail=unstarted`), no START (C.52 `c52_play_then_stop_in_one_batch_never_starts`, R8).
- **L5** a tempo edit rescales the banner's time and text with the cursor (`BannerKind::at`) (G.55 `g55_banner_at` R10, G.57 `g57_tempo_edit_rescales_the_banner` R9).
- **L6** a countdown cancelled for a dialog still shows the banner when the gate has a banner block at that moment (declared).
- **L7** the seq filters are one pure predicate `interruption::acts_on` (G.55 `g55_acts_on_its_seq`, R11, R12); the A17 declaration corrected and extended to all three call sites.
- **L8** STOP per cause asserted: semantic NAK on START (R19), reboot → the session's HELLO (R20), `c52_watchdog_not_ready` one STOP (R21), the muted case's STOP frame time-filtered after the mute (R5); one app-level banner for a non-Switch block (`controller_link` → `link_lost`, M4's test).
- **L9** Details' error line has the fixed reason `"open failed"` (`interruption::DETAILS_OPEN_FAILED`), never the opener's text (G.57 `g57_details_error_never_logs_the_path`, R13).
- **L10** the import tab constant lives in `interruption.rs` (`TAB_IMPORT`; `note_view::BANNER_TAB` re-exports it); G.57's source check also forbids `crate::ui` there (R14).
- **L11** the watchdog logs `play watchdog id=<n> detail=stop_failed port=<p>` if `Session::stop` ever fails (declared: unreachable in `Connected`).
- **L12** G.56 `g56_details_hot_and_resume_enter`: Details amber while hovered and focused, the focus ring, Enter on the focused Resume (R15–R18).

Deferred:
- **D-1** (owner, H.49 step 8): `Failed(_)` and the local refusals `Busy`, `Stopping`, `NoCredit` map to `refused` ("the controller refused the song"), which blames the controller for app or worker states. The spec's own choice (AC 4, D10 "a draft; nothing better is known"); the owner decides the copy at H.49.

Checks: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, the red-proof self-test, `cargo deny --locked check licenses bans`, `gui/ci/check-accesskit.sh`: all green. No new crate, `Cargo.lock` unchanged.

#### Review 2 (2026-12-11)

Review: 0 high, 0 medium, 4 low, 3 nit (`review2.md`). Fixed:
- **N1** G.57 `g57_worker_gone_while_stop_settles_no_banner`: the worker ends while the user's STOP settles: `settled … by=worker`, `idle id=1 reason=stopped detail=-`, no banner, the cursor at the stop point (R23, R24); the `Done` variant declared (unreachable).
- **N2** G.57 `g57_blocked_countdown_keeps_a_mid_song_cursor`: a mid-song `from_us`: banner and cursor at `from_us`, no reset line (R25, R26); `set_cursor(0)` declared an equivalent mutant (the panel is locked during a countdown).
- **N3** a countdown cancelled for a dialog names the gate's block in `detail=` (`reason=dialog detail=<block|->`); README updated (declared, L6's path).
- **N4** `SettledBy::Worker` (`by=worker`): a worker that ends while a play settles logs `play settled … by=worker`, not `by=port`; README and G.57 updated (R27, R28).
- **N5** `interruption::tab_of(started)`: the unused cause parameter dropped.
- **N6** G.57 `open_text` writes into the rig's temp dir (removed with the rig).
- **N7** `stop_unstarted` has `debug_assert!(self.stream.is_none())`.

Checks: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, the red-proof self-test, `cargo deny --locked check licenses bans`, `gui/ci/check-accesskit.sh`: all green. No new crate, `Cargo.lock` unchanged. Status stays review until H.49 (manual, owner).

#### H.49 triage (2026-12-14)

- H.49 PASS on macOS (release build at `8e0cac9`); result in `docs/test-plan.md`. Owner decisions: D-1 keeps "the controller refused the song"; the sleep copy (`controller_silent`) and the draft copy seen at the bench (`controller_restarted`/`not_started`, `bridge_unplugged`, `switch_not_ready`) are accepted.
- F2 fixed: the watchdog's STOP now writes `stop sent port=<p>` (before its `play watchdog` line), like a STOP command. The STOP frame itself was already written (C.52 asserts it). The late `stop acked … after_us=92550601` is expected: the unplugged controller had no power, and the session's STOP was ACKed by the re-plugged one. C.52 `c52_watchdog_no_status_mid_play` asserts the line; red proof R29 (spec below). README updated.
- F1, F3, F4 deferred (Dev Notes › "Deferred out of this story"; `deferred-work.md` DW-1..DW-3).

```bash
W=app/services/src/worker.rs
proof --id R29 --test-target play --exact --test c52_watchdog_no_status_mid_play --file $W --old $'self.log.log("stop", format!("sent port={port}"));\n        }\n        self.stop_cmd_us.get_or_insert(now);' --new $'}\n        self.stop_cmd_us.get_or_insert(now);'
```

| Proof | Test | Mutation | Result |
|---|---|---|---|
| R29 | `c52_watchdog_no_status_mid_play` | drop the watchdog's `stop sent` line | RED (assertion: the line before `play watchdog` is not `stop sent`) |

#### AC changed / reinterpreted

- AC 7 / AC 3 (review 1 verdict a: **accept**): a user STOP (Esc or STOP) also moves the cursor to the resume point. After M2, a worker that ends while a `Done` settles applies the `Done` (the cursor stays).
- AC 6 (review 1 verdict b: **partially accepted**, L1 fix): "couldn't start" for every end before the first note is kept; the semantic NAK mid-song is no longer "couldn't start": it is "Playback stopped at m:ss – the controller refused the song. …" when the song was reached (`tab_of` ignores the cause). Owner decision at H.49.
- AC 9 (review 1 verdict c: **accept**): the import banner (5.7) also closes when a Play starts (`by=play`).
- AC 2 (review 1 verdict d: **accept**): the watchdog also trips on `console_ready` 0 for 500 ms; the 500 ms is per cause since L2.
- AC 9 / D8 (review 1 verdict e: **accept after the M1 fix**): the banner closes `by=resume` inside `App::request_play` (after its refusal check, when the trigger is `Resume`) instead of in `ui()`. Review 1 M1: `request_play` now also runs `begin_play`'s slice check (`too_short`) for a Resume before closing, so a refused Resume (gate or slice) leaves the banner up. A confirm cancelled after Resume still leaves it closed (AC 9).
- AC 3 (review 1 verdict f: **accept**): a stall while `Stopping` (the user already stopped) ends the play with no new STOP and no banner, but still applies the cursor rule (the user's STOP moves the cursor, AC 7).
- AC 11 G.55: the banned-words check runs over `COPY` (tab labels, "Resume from ", "Details", Dismiss) plus every cause/fix/text per cause, not over a single flat array.
- AC 11 C.52: the `OpenFolder` test lives in `services/tests/profile_writer.rs` (where the profile thread's fake opener is), not a new file.
- AC 11 C.52 "no watchdog in `Stopping`": covered as "none after a user's STOP" (the stream is taken at the STOP, so `watch_play` has no play).
- AC 9 / D9 (review 1 verdict g: **accept**, L9 hardening): Details goes through the profile thread (`ProfileRequest::OpenFolder`); on error the line has the fixed reason `reason="open failed"` (`interruption::DETAILS_OPEN_FAILED`), never the opener's text (it may hold the path in any form).
- AC 4 (review 1 L6): a countdown cancelled because a dialog opened (`reason=dialog`) also shows the couldn't-start banner when the gate has a banner block at that moment (e.g. the firmware-update dialog opened by a snapshot with `Block::FirmwareUpdate`).
- Story 6.1 worker (review 1 L4): a Play with a STOP after it in the same command batch never starts: it ends `Stopped` (`play end … reason=stopped detail=unstarted queued=0`), no START is sent, the STOP goes out.

### File List

- `app/core/src/link/events.rs`, `app/core/src/link/mod.rs`
- `app/sim/src/controller.rs`, `app/sim/tests/abort_cause.rs` (new), `app/sim/tests/recovery.rs`, `app/sim/tests/regress.rs`
- `app/services/src/stream.rs`, `app/services/src/worker.rs`, `app/services/src/profiles.rs`, `app/services/tests/play.rs`, `app/services/tests/profile_writer.rs`
- `app/gui/src/interruption.rs` (new), `app/gui/src/lib.rs`, `app/gui/src/app.rs`, `app/gui/src/play.rs`, `app/gui/src/song.rs`, `app/gui/src/stop.rs`, `app/gui/src/ui/main_screen.rs`, `app/gui/src/ui/note_view.rs`, `app/gui/src/ui/theme.rs`, `app/gui/src/ui/widgets.rs`
- `app/gui/tests/banner_ui.rs` (new), `app/gui/tests/interrupt_app.rs` (new), `app/gui/tests/design_tokens.rs`, `app/gui/tests/play_app.rs`, `app/gui/tests/live_app.rs` (review 1)
- Review 2: `app/gui/src/app.rs`, `app/gui/src/play.rs`, `app/gui/src/interruption.rs`, `app/services/src/worker.rs`, `app/gui/tests/interrupt_app.rs`, `app/README.md`, `docs/test-plan.md`
- `app/README.md`, `docs/test-plan.md`, `docs/link-protocol.md`
- `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/DESIGN.md`, `_bmad-output/planning-artifacts/ux-designs/ux-bonooru-2026-11-20/EXPERIENCE.md`
- `_bmad-output/implementation-artifacts/6-6-interruption-banner-and-resume.md`, `_bmad-output/implementation-artifacts/sprint-status.yaml`

## Change Log

- 2026-12-11: Story 6.6 created (ready-for-dev).
- 2026-12-11: Story 6.6 implemented (abort cause, worker play watchdog, interruption banner with Resume/Dismiss/Details, cursor to the stop point, stalled-worker end); tests C.52, G.55–G.57; docs; status review. H.49 left to the owner.
- 2026-12-11: Review 1 fixes: M1–M4, L1–L12 (L1 changes AC 6: a refusal mid-song is "Playback stopped at m:ss"); D-1 deferred to the owner at H.49; 22 new red proofs (R1–R22), A17 declaration corrected; status stays review.
- 2026-12-11: Review 2 fixes: N1–N7 (`SettledBy::Worker`, the dialog cancel names its block, two new G.57 tests, nits); 6 new red proofs (R23–R28), N1 `Done`/N2/N3 declarations; status stays review (H.49 pending).
- 2026-12-14: H.49 PASS (macOS). Triage: F2 fixed (`stop sent` for the watchdog's STOP, R29); F1 deferred to Story 6.7, F3 and F4 to the Epic 6 retrospective (DW-1..DW-3); D-1 closed (copy kept). Status done.
