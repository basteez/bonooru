---
devlog: 6
title: "Bonooru Devlog #6: The song reaches the Switch (almost every note)"
date: 2026-12-18
epic: 6
covers: 052eb92..004a876   # Epic 6 (Stories 6.1–6.7), PRs #72–#79, retro #81
blog_pr: https://github.com/basteez/basteez.github.io/pull/33
blog_url: https://bstz.it/p/bonooru-devlog-6/
next_up: "Epic 7, Timing holds up: it starts with a bench spike (Story 7.0) that streams the same Greensleeves passage from start offsets a fraction of a frame apart, to find out why notes drop before any fix (issue #80)."
images: [screenshot of the Bonooru window with Greensleeves loaded and no bridge: both Play buttons disabled with the gating tooltip "Play needs all three lights on." (cover)]
---

I press Play in my app, a countdown runs, and Link plays the song on the ocarina. Almost all of it. Some notes never sound, and which ones depends on where the play starts. This devlog is about both halves: the play flow that works, and the bug I "fixed" before I could make it happen on purpose.

[Bonooru](https://github.com/basteez/bonooru) is my side project to play arbitrary melodies on the ocarina in *The Legend of Zelda: Ocarina of Time* on Switch 2. It does that by pretending to be a wired controller. The chain is a desktop app on the PC, a "bridge" RP2040 board on USB, a UART link, and a "controller" RP2040 board that the Switch 2 sees as a Pro Controller. [Devlog #0](https://bstz.it/p/bonooru-devlog-0/) explains the idea, [#1](https://bstz.it/p/bonooru-devlog-1/) measures the ocarina, [#2](https://bstz.it/p/bonooru-devlog-2/) is the controller firmware, [#3](https://bstz.it/p/bonooru-devlog-3/) the bridge and the first melody end to end, [#4](https://bstz.it/p/bonooru-devlog-4/) the desktop app, [#5](https://bstz.it/p/bonooru-devlog-5/) the song pipeline and the preview on the PC.

![The Bonooru window with Greensleeves loaded and no bridge plugged in: both Play buttons disabled, and a tooltip over Play from cursor that reads "Play needs all three lights on. Bridge: plug the bridge into your PC."; Listen is enabled](bonooru-play-gated-greensleeves.png)
*"Greensleeves" loaded with no bridge plugged in. Both Play buttons are off, and the tooltip names the first reason and its fix (Story 6.2). Listen still works: the preview stays on the PC. The phrase this post ends up being about is in the Roll, around 0:05–0:06.*

## Where we were

Devlog #5 ended with a song the app could read, fit, finger and play back on my Mac with a synthesised ocarina. Nothing went to the console. The teaser promised the rest: "Play from the cursor, a countdown, the gamepad lighting up as the Switch plays, and the reference piece with zero wrong notes."

That is Epic 6, "Play the song on the Switch", the second half of milestone M6. Seven stories (6.1 to 6.7), one PR each ([#73](https://github.com/basteez/bonooru/pull/73) to [#79](https://github.com/basteez/bonooru/pull/79)), plus [#72](https://github.com/basteez/bonooru/pull/72) for a tool I'll come back to and the retrospective ([#81](https://github.com/basteez/bonooru/pull/81)). From 30 November to 18 December.

I'll say the result up front. Six of the seven bench sessions passed. The seventh was a partial: the end card passed, the fix I'd built for a missing-notes bug didn't, and the epic's goal, the reference piece with zero wrong notes (A.1), was never run, because that bug still drops notes. M6 stays open. The bug is [issue #80](https://github.com/basteez/bonooru/issues/80), and Epic 7 starts with it.

The firmware didn't change in this epic, and neither did the link protocol. Everything below is the Rust app: the serial worker that owns the port, and the egui UI on top.

## The flow, end to end

Here is what happens between a click and the last note, as it stands after the epic. Each box is roughly one story.

```mermaid {caption="From the click to the last note, after Epic 6"}
flowchart TD
  click["Play from start / Play from cursor<br/>(button or shortcut)"] --> gate{"Gating (6.2)<br/>first blocking reason"}
  gate -- blocked --> tip["Button disabled,<br/>tooltip says why and how to fix it"]
  gate -- open --> confirm["Ready to play? (6.3)<br/>unless 'Don't ask again'"]
  confirm -- Cancel / Esc --> idle1["Nothing plays"]
  confirm -- Play --> cd["3·2·1 countdown (6.4)"]
  cd -- Esc --> idle1
  cd -- "a light goes off" --> banner1["Banner: couldn't start (6.6)"]
  cd --> stream["Streamer: prefill, START, feed (6.1)"]
  stream --> live["Playing: playhead + live gamepad (6.5)"]
  live -- "done" --> card["End card (6.7)"]
  live -- "Esc / STOP" --> idle2["Idle, cursor at the stop point"]
  live -- "watchdog, NAK, port lost" --> banner2["Banner: stopped at m:ss + Resume (6.6)"]
  banner1 -- Resume --> gate
  banner2 -- Resume --> gate
```

Resume isn't a separate path. It goes back through the same gate, the same confirm and the same countdown, from the point where the play stopped. From Story 6.3 on there is one entry point for every way a play can begin (`App::request_play`), so each later story only had to wrap it.

## 6.1: The streamer

The controller board has a queue of timed events. The link protocol (Devlog #3) is a framed serial protocol with ACKs and NAKs (positive and negative acknowledgements), and it gives the PC credits: each STATUS frame from the controller says how much room is left, and the PC may send at most that many `QUEUE_EVENT` frames. Then `START` with a lead time, and the controller plays its queue on its own clock.

So the streamer is simple on paper:

1. **Prefill** `min(events, credit)` events.
2. Send `START` with `lead_us` (the profile's `start_lead_ms`, 500 ms).
3. **Feed** the rest greedily whenever the session has room.
4. Never edit, drop or reorder an event.

```mermaid {caption="One play on the link: prefill, START, feed, done"}
sequenceDiagram
  participant App as App (UI)
  participant W as Serial worker
  participant C as Controller RP2040
  App->>W: Play { id, events, lead_us }
  Note over W: credit from the last STATUS
  W->>C: QUEUE_EVENT × min(events, credit)
  W->>C: START lead_us
  C-->>W: STATUS (mode PLAYING, credit)
  W->>C: QUEUE_EVENT … (as credit allows)
  C-->>W: EVENT PLAYBACK_DONE
  W->>C: STOP
  C-->>W: ACK
  W-->>App: snapshot: last_end { id, Done }
```

Here is the start, from [`app/services/src/stream.rs`](https://github.com/basteez/bonooru/blob/004a876/app/services/src/stream.rs#L211-L262). Every check maps to a refusal reason the app can show or log:

```rust
let credit = match session.credit() {
    Some(c) if c >= 1 => c,
    _ => return Err(Refusal::NoCredit),
};
let prefill = usize::try_from(credit)
    .unwrap_or(usize::MAX)
    .min(events.len());
// ...
while s.next < prefill {
    if s.queue_next(session).is_err() {
        let _ = session.stop();
        return Err(Refusal::BadEvent);
    }
}
if session.start(lead_us).is_err() {
    let _ = session.stop();
    return Err(Refusal::StartRefused);
}
```

And the feed, called on every pass of the worker's I/O loop ([`stream.rs#L280-L291`](https://github.com/basteez/bonooru/blob/004a876/app/services/src/stream.rs#L280-L291)):

```rust
pub fn feed(&mut self, session: &mut Session) -> Result<bool, CommandError> {
    if !session.is_playing() {
        return Ok(false);
    }
    let mut added = false;
    while self.next < self.events.len() && session.events_unsent() < STREAM_BACKLOG {
        self.queue_next(session)?;
        added = true;
    }
    Ok(added)
}
```

`STREAM_BACKLOG` is 64, the link's go-back-N window (at most 64 frames sent and not yet ACKed; a lost one is resent with everything after it). The session already holds unsent frames until there is credit, so the backlog only bounds memory. Story 6.1 didn't touch the link code in `ocb-core`: the session from Epic 3 already knew how to abandon a piece on a semantic NAK and send STOP.

The test (C.46) runs the worker against a fake controller in fake time, with a piece several times longer than the controller's queue, and checks that what the controller enqueued and what it applied are both exactly the timeline, in order, and that its queue never overflowed.

On the console (H.44, 30 November), "Ode to Joy" played start to end with no wrong note by ear. The log line says `prefill=67 credit=512`: the whole song fit in the first batch. Esc mid-song stopped the sound at once (`stop acked … after_us=1879`). At 70 % tempo the same song took about 36 s instead of 15.

The first review found a timing gap I hadn't thought of. Right after the controller says hello, and right after a STOP, the session has no credit yet: it waits for the next STATUS (one every 50 ms). A Play pressed in that window was refused `no_credit`. Now it waits up to 500 ms for the credit and the STOP's ACK, then gives up with the reason.

## Every async result names its request

The play state in the app is a small machine. The worker runs on its own thread and talks to the UI only through messages and a latest-only snapshot, so the app never sees "events", it sees states, and has to work out which play they belong to.

```mermaid {caption="The app's playback state (6.1, with Settling from 6.5)"}
stateDiagram-v2
  [*] --> Idle
  Idle --> Requested: Play command queued (id = n)
  Requested --> Playing: snapshot.active.id == n
  Requested --> Idle: snapshot.last_end.id == n (refused)
  Playing --> Stopping: Esc / STOP
  Playing --> Idle: last_end.id == n, session already Connected
  Playing --> Settling: last_end.id == n, session still Stopping
  Stopping --> Idle: last_end.id == n, STOP already ACKed
  Stopping --> Settling: last_end.id == n, STOP not ACKed yet
  Settling --> Idle: STOP ACKed, port gone, or 500 ms
```

The rule, from the Epic 5 retrospective (E5-A4), is that every asynchronous result carries the id of the request it answers. In Epic 5, stale or out-of-order async results were the most common thing reviews found. In Epic 6 every piece of the flow got one: the play id, the confirm's seq, the countdown's seq, the STATUS clock per play, the banner's seq, the end card's seq. The app compares ids, never counts events. That bug class did not come back once at the bench, and it's the reason a state machine this size could grow by one story at a time without falling over.

The other retro rule I kept applying: every state change that comes from the worker happens in `App::logic`, not in `App::ui`. egui calls `ui` only when the window is drawn; a hidden window still has to notice that the song ended. Tests check it with a source assertion: only `play_drain`, called from `logic`, may advance the playback state.

## 6.2: Play from cursor, and why Play is grey

Story 6.2 added the primary button, Play from cursor (amber, with a glow), and the shortcuts: Cmd+Enter from the cursor, Cmd+Shift+Enter from the start. Playing from the cursor means a new compile: the part of the song after the cursor is shifted to time 0 and compiled again, so the controller always gets a timeline that starts at its own zero.

The other half is gating. Play is disabled for a lot of reasons, and the tooltip names the first one, with the fix, in a fixed order: the bridge, then a firmware update, then the controller, then the Switch; then a song already playing, no song loaded, a song still recompiling, notes too short for the game at this tempo, errors in a text score. "Play needs all three lights on." comes with the first fix of the light that's off: "Switch: turn on Pro Controller Wired Communication, …".

At the bench (H.45), "Ode to Joy" never produces notes that are too short, not even at 150 % tempo. To see that tooltip I had to write a scratch score with six 70 ms notes.

## 6.3 and 6.4: Ready to play, then 3·2·1

Before every play, a three-line checklist: "The ocarina is out in free play.", "Don't touch the controller until the song ends.", "Don't dock the Switch." Enter plays, Esc cancels. A "Don't ask again" box skips it, and Settings can reset that.

Then the countdown: a veil over the note view, a big cream numeral with a soft amber halo, "Starting from 0:12 · hands off the controller" under it, and a synthesised wood-block tick each second. The length is a setting (0 to 5 s, 3 by default). It exists for a plain reason: I start the play on the Mac and then have to look at the TV.

The countdown is UI time, before the Play command is sent. It is separate from the 500 ms lead the controller waits after `START`. During the countdown STOP is already live, and if a light goes off (I pulled the controller's cable during the countdown at the bench) the countdown is cancelled and nothing is sent.

## 6.5: A playhead that follows the console

After H.44 my first note was: the red playhead doesn't move while the Switch plays. The app sent the song and then had no idea where the controller was.

It does know, though. The controller's STATUS frame carries its timeline clock (`now_us`) about every 50 ms. Story 6.5 takes the first STATUS that covers the `START` and says `PLAYING` as the play's clock, then the UI extrapolates between STATUS frames with its own frame time, so the playhead moves smoothly instead of in 50 ms steps. It is capped: if no STATUS arrives for 150 ms, the playhead stops, so the view never runs ahead of a controller that went quiet. From [`app/gui/src/live.rs`](https://github.com/basteez/bonooru/blob/004a876/app/gui/src/live.rs#L72-L88):

```rust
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
```

A review caught that a late STATUS could pull the extrapolated time backwards by its own delay, so the playhead now never moves back within a play.

The same timeline time drives the gamepad panel, which turns into a live view: a "Locked · live view" chip, the controls the Switch is receiving lit in amber, and a line like "Now: R + S↑ (G5)" (R with the stick up) that matches the fingering in the Roll's lane header. It's computed from the timeline the app sent, at the controller's clock. It shows what the console was told, not what the game heard. That distinction comes back later.

While a song plays, everything that could change it is locked: the song panel, drag and drop, Cmd+O, the Settings gear.

## 6.6: When the Switch falls asleep

The play can end badly in several ways: the Switch goes to sleep, the controller cable comes out, the bridge is unplugged from the Mac, Wired Communication gets turned off, or the controller refuses the song. Story 6.6 makes each one end the same way: STOP, a banner that says when and why, and Resume.

The detection lives in the worker. A play is cut if no STATUS has arrived for 500 ms, or if a STATUS says `link_ok` or `console_ready` is 0 and stays that way for 500 ms. From [`app/services/src/worker.rs`](https://github.com/basteez/bonooru/blob/004a876/app/services/src/worker.rs#L1435-L1458):

```rust
let last = self.status.map_or(started, |(_, rx)| rx.max(started));
let (cause, since) = if now.saturating_sub(last) >= PLAY_WATCHDOG_US {
    (Watchdog::NoStatus, last)
} else {
    match self.flags_bad_since {
        Some((cause, since)) if now.saturating_sub(since) >= PLAY_WATCHDOG_US => {
            (cause, since)
        }
        _ => return,
    }
};
```

The banner reads like "Playback stopped at 0:21 – the controller stopped answering. Check its cable and wake the Switch, then Resume." The cursor moves to the stop point. Resume stays disabled while a light is off, with that light's fix as its tooltip, and enables itself when the lights come back. It never plays by itself: the app doesn't restart a song without me.

The bench (H.49, 14 December) went through every case on "Greensleeves":

| Interruption | What the app logged | Banner | Resume |
|---|---|---|---|
| Controller USB-C pulled at ~0:10 | `play watchdog … cause=no_status after_us=500921` | stopped at 0:11, controller stopped answering | from 0:11, after one extra step (below) |
| Switch put to sleep mid-song | `play watchdog … cause=no_status` | stopped at 0:21, controller stopped answering | from 0:21 to the end |
| Bridge unplugged from the Mac | `play end … reason=port_lost` | stopped at 0:08, the bridge was unplugged | from 0:08 to the end |
| Wired Communication off during the countdown | `countdown cancelled … detail=switch_not_ready` | couldn't start, the Switch isn't ready | from the cursor |

All of it passed. The bench also found four things no test had:

- **F1**: in "Greensleeves", the same three notes near 0:06 never sounded. In every play. Nothing in the log, and the play ended `reason=done`. It went into the deferred-work list as DW-1.
- **F2**: the watchdog's STOP didn't write the `stop sent` log line a normal STOP writes. Fixed in the story.
- **F3**: after I re-plugged the controller, it had rebooted, but the app noticed only at the next Play. The first Resume failed with "Playback couldn't start – the controller restarted". The reason is subtle: the app cut the play, so the controller never aborted before it lost power, and the rule that detects a reboot from STATUS had nothing to compare against. The fresh boot then ACKed the STOP the app was still retransmitting.
- **F4**: after the controller is plugged in, the Switch shows its "press L+R … press A" controller assignment screen at the first Play. I got past it by pressing A on the app's own gamepad.

F3 and F4 are planned as stories in Epic 7. F1 is the rest of this post.

## 6.7: An end card, and a fix that wasn't

Story 6.7 had two jobs. The small one: when a song finishes, a card says "You played Ode to Joy!" with the duration, the note count and a verdict, "on time" if the play took within 150 ms of the expected length (three STATUS periods). Play again, Close, and it closes by itself after 6 s unless the pointer is on it. That part passed at the bench.

The big one was A.1, the epic's goal: a one-minute reference piece that uses all 19 ocarina pitches, played with zero wrong notes. And to get there, the three silent notes of F1 had to go.

### The hypothesis

This is what the compiler sends around 0:06 of "Greensleeves" (from issue #80):

```text
4.5000 s  X released, stick up            (modifier lead for the next note)
4.5167 s  A + stick up        B5 (83)
5.0167 s  R + stick up        G5 (79)     A released in the same event (direct swap, no released frame)
5.7500 s  R released, stick centred
5.7667 s  A                   A5 (81)     1-frame modifier lead before it
6.0167 s  Y                   B5 (83)     A released in the same event (direct swap)
6.5000 s  Y released, stick down
6.5167 s  X + stick down      C6
```

Two of the silent notes come right after a **direct swap**: one note button released and another pressed in the same event, with no all-released frame between them. "Greensleeves" has ten of those. "Ode to Joy", which has played with zero wrong notes at every bench since the firmware's built-in melody test in Epic 2, has none. The profile already had a minimum gap for the *same* button pressed twice, but nothing for *different* buttons. It looked obvious.

So 6.7 built the fix: a new profile key, `timing.min_gap_other_button_frames = 1`, that puts one released frame before every change to a different note button. That meant a new profile schema (3) with a migration from 2, compiler changes, a probe score that isolates the swaps, and a pile of tests. "Greensleeves" went from 72 to 82 events. Two reviews, all red proofs, CI green on three OSes.

### The bench

H.50, 17 December. I ran the probe on a build of `main` from *before* the fix, to see it fail first.

All 17 notes sounded. Swaps included.

The probe didn't reproduce the bug. Then, on the new build, notes still dropped from "Greensleeves". And which one dropped depended on where I started: from the cursor at 0:02.99, it was the **last** note of the song that stayed silent. The play ended `reason=done`, and the brand-new end card cheerfully said `notes=32 verdict=on_time`. To be fair to the data: I never played the same start position on both builds, so the change may come from the start, from the build, or both.

```mermaid {caption="How the DW-1 fix went, 14 to 17 December"}
flowchart LR
  f1["H.49: 3 notes silent<br/>near 0:06, every play"] --> hyp["Hypothesis:<br/>direct button swap"]
  hyp --> fix["Fix: 1 released frame<br/>between note buttons<br/>(schema 3, probe, tests)"]
  fix --> rev["2 reviews, red proofs,<br/>CI green"]
  rev --> bench["H.50: the probe plays<br/>all 17 notes on the OLD build"]
  bench --> drop["New build still drops notes,<br/>which one depends on the start"]
  drop --> revert["Fix removed,<br/>issue #80"]
```

I removed the fix: the key, the schema bump, the migration, the probe and every test tied to them. The diff of the compiler and the profile against `main` is empty again. What stayed is the end card, the one-minute reference piece and its golden timeline (99 notes, all 19 pitches). A.1 was not run.

### What I think is going on

I don't know yet, and that's the point. The leading idea is **phase**. The start time of a play decides where every event lands relative to the game's 60 Hz frames and to the Switch's HID polling (HID is the USB class for input devices; the console reads the controller's report every 8 ms). An event that lands badly could be read late or missed. That fits a bug that moves when the start moves. A second suspect is that the profile holds the modifier lead for just one frame, and Devlog #1 measured that a 1-frame press sounds only 16 to 18 times in 20, while 2 frames sound 20 out of 20. A third is R + stick up, the only R note in that phrase.

None of these is confirmed, and I'm not writing another fix until one is.

## A red-proof script

Back to [#72](https://github.com/basteez/bonooru/pull/72). A red proof shows that a test can fail: break the code it guards, run it, see it go red, restore the code. Devlog #5 told how several of mine stayed green when they should have failed, or went red for the wrong reason. So the first PR of the epic turned the procedure into a script, `tools/red-proof.sh`, with the Epic 5 lessons built in:

- a mutation is an exact text replacement that must match exactly once (a pattern copied from unformatted source is an error, not a silent no-op);
- the named tests must pass before the mutation;
- only an assertion failure counts as red: a compile error, a missing test, an `unwrap` panic or a hung binary does not;
- every touched file is restored byte for byte with a fresh mtime, so cargo never reuses the mutated build, even on Ctrl-C;
- every `.rs` file in the repo is checksummed before and after, so an edit during the run invalidates it.

Each story keeps its proof specs in its file, one `proof --id … --old … --new …` line per mutation. Story 6.1 alone ran 37 in the first round, three more rounds after its reviews and one after a CI fix. Proofs that can't go red (a race, an order nobody can observe) are declared with the reason and what checks the behaviour instead.

## What went wrong / what I learned

- **I fixed a bug I hadn't reproduced.** DW-1 entered Story 6.7 as acceptance criteria, so it had to be "closed" inside the story. The probe was built from the hypothesis, not from the failure, and everything downstream (review, red proofs, CI) verified the fix against the probe. They all did their job. They just answered a different question. New rule (E6-A1): a bug found at the bench becomes an issue with a recorded reproduction, a table of runs where it shows. A fix story's acceptance criterion is "the reproduction fails before the fix and passes after it, at the bench".
- **The bench is the only oracle for what the game hears.** Host tests prove the timeline is right and the controller applies it exactly. They can't prove the ocarina sounds. The live gamepad view has the same limit: it shows what was sent.
- **A rule that lives only in a brief isn't enforced.** A test rig in 6.7 waited in real time for a STATUS instead of moving the fake clock, the exact thing my anti-flake rule forbids, and macOS CI stalled. I fixed that rig; the planned fix for the rule (E6-A3) is a shared wait helper and a source check that forbids hand-written real-time waits, so the rule becomes a gate.
- **Long-running agents gave up halfway.** Twice a story coordinator agent handed back before dev or review were done, because it was waiting in the background. From Epic 7 my main session drives each phase itself, one foreground agent per phase (E6-A2).
- **Reviews keep rewriting the spec.** 6.6 changed about ten acceptance criteria or decisions in review, 6.7 removed three. The "AC changed" section in each PR makes it visible. It also means PR #79's title still names the fix it no longer contains.

## How it's made

I plan and build Bonooru with the [BMad Method](https://github.com/bmad-code-org/BMAD-METHOD) and AI agents (Claude). Each story gets a file with its acceptance criteria and every open decision; one agent implements it, fresh agents review it (two reviews per story in Epic 6, three for 6.1 and 6.5), another fixes the findings, and every review found real defects. What needs eyes and ears is mine: every bench row in this epic was me, the Switch and OoT, listening.

Epic 6 is 7 story PRs, the red-proof script and the retrospective: 60 commits plus 9 merges. The Rust test suite went from 829 to **1013 tests** (`cargo test --workspace`), green on Ubuntu, Windows and macOS at every merge. No new crate, and `Cargo.lock` didn't change in any of the seven stories. The bench results are in [`docs/test-plan.md`](https://github.com/basteez/bonooru/blob/004a876/docs/test-plan.md) (H.44 to H.50).

## Next up

Epic 7 is "Timing holds up": tools to export and measure a play's timeline, timing tests on every OS, a long soak. It now starts with a bench spike, Story 7.0, and no app code: the same passage of "Greensleeves" streamed from start offsets a fraction of a frame apart, a table of which notes drop at each offset, then the same with a 2-frame modifier lead. A cause first. The fix gets its own story after that, and the reference piece runs on the bench that closes #80.

The song reaches the Switch. Now I have to find out why, every now and then, Link doesn't play the note.

---

*This is an unofficial fan project for personal, offline fun. It is not affiliated with, endorsed or sponsored by Nintendo. The Legend of Zelda and Nintendo Switch are trademarks of Nintendo. No game code, assets or console modifications are involved.*
