# Deferred work

### DW-1: Greensleeves near 0:06 - three notes never sound on the Switch

origin: H.49 bench of 6-6-interruption-banner-and-resume.md (finding F1), 2026-12-14
location: app/core/src/pipeline/timing.rs (compiled events at 5.0167 s, 5.7667 s and 6.0167 s of app/examples/greensleeves.txt)
severity: high
reason: Not a 6.6 change. Story 6.7 must play the reference piece with 0 wrong notes. Hypotheses (after H.50): a phase effect between the play start and the game's frames or the HID poll, the 1-frame states under the U7 2-frame minimum, or R+stick-up reached by a swap; the direct-swap hypothesis is not confirmed. Details in #80. Target: not Epic 6.
status: open, out of Epic 6: GitHub issue #80 (https://github.com/basteez/bonooru/issues/80). Story 6.7 tried a release gap between different note buttons; H.50 (2026-12-17) showed it does not fix DW-1 (the pre-fix build plays the swap probe fine; which note drops depends on the start position), so it was removed from PR #79. A.1 stays not run, blocked by #80. Epic 6 retrospective (2026-12-18): Epic 7 Story 7.0 reproduces it at the bench first (no fix in the spike); the fix is a separate story; A.1 runs on the bench that closes #80.

### DW-2: A controller reboot after a no_status watchdog is seen only at the next Play

origin: H.49 bench of 6-6-interruption-banner-and-resume.md (finding F3), 2026-12-14
location: app/services/src/worker.rs (watch_play) and app/core/src/link/mod.rs (reboot detection)
severity: medium
reason: NAK VERSION comes only for a session command, and the STATUS reboot rule cannot fire when the app's watchdog cut the play (no abort before power loss); the fresh boot ACKs the retransmitted STOP. Candidate fix: re-HELLO when STATUS returns after a no_status watchdog. Target: Epic 6 retrospective (action, or a small story before or with 6.7).
status: open, planned: Epic 7 Story 7.5 (HELLO again when STATUS returns after a no_status watchdog; app only), decided at the Epic 6 retrospective 2026-12-18

### DW-3: Automatic way past the Switch controller assignment screen

origin: H.49 bench of 6-6-interruption-banner-and-resume.md (finding F4, owner request), 2026-12-14
location: n/a
severity: medium
reason: The Switch asks "press L+R ... press A" at the first Play after the boards are plugged and after a controller re-plug (not after a bridge re-plug); today the owner presses A on the app's gamepad. Making the app press it changes what the app sends on its own, so it needs its own story. Target: story proposal for the Epic 6 retrospective.
status: open, planned: Epic 7 Story 7.6 (bench step for the sequence first, then the app sends it once per fresh controller; after 7.5), decided at the Epic 6 retrospective 2026-12-18
