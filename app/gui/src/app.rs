//! The `eframe::App`.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Context, ThemePreference};
use ocb_audio::{AudioHandle, Backend, Event as AudioEvent, RodioBackend};
use ocb_core::profile::{self as core_profile, Profile, Resolved, Source, Timing};
use ocb_core::protocol::Info;
use ocb_services::log::{LogHandle, Logger};
use ocb_services::port::SerialBackend;
use ocb_services::profiles::{
    self, Change, Opener, ProfileOutcome, ProfileRequest, ProfileWorker, ProfileWrite,
};
use ocb_services::settings::{self, Saver, SettingsFile, Store};
use ocb_services::worker::{
    self, LinkSnapshot, TimedEvent, TryRecvError, TrySendError, WorkerCommand, WorkerHandle,
};
use raw_window_handle::HasWindowHandle as _;

use crate::countdown::{self, Countdown, Phase as CountdownPhase};
use crate::endcard::{self, EndCard};
use crate::gamepad::{self, KeysOff, KeysOn, Pad, PadKey, Release, Target};
use crate::gating::{self, FirmwareWatch, Gate, GateTracker};
use crate::interruption::{self, Banner, BannerKind, Cause, CloseBy};
use crate::leds::{self, LedTracker, Leds};
use crate::live::{self, PlayRun};
use crate::loader::{
    self, Dialog, FilePicker, Job, Loader, NativePicker, NoPicker, Outcome, Request,
};
use crate::play::{self, PlayButton, PlayFrom, PlayTrigger, Playback, Refused, SettledBy};
use crate::preview::{self, Preview, StopReason, Trigger};
use crate::smoke::{self, Report, Smoke};
use crate::song::{self, Song};
use crate::song::{Settings, SongEdit};
use crate::stop::{self, CommandResult, StopSource};
use crate::ui::bottom_bar::PlayButtonView;
use crate::ui::end_card::EndCardView;
use crate::ui::gamepad::{LiveView, PadInput, Variant, panel_id, view_of};
use crate::ui::keyboard::{self, FrameKeys, Shortcut};
use crate::ui::main_screen::SongView;
use crate::ui::modal::{ModalOutcome, Modals};
use crate::ui::note_view::{BannerView, ResumeView};
use crate::ui::roll::{RollSong, RollView};
use crate::ui::settings_modal::{ProfileView, SettingsModal, SettingsOutput, SettingsView};
use crate::ui::song_rail::RailItem;
use crate::ui::{confirm, firmware, gallery, main_screen, status_strip, theme};

/// Which screen the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The main screen (default).
    Main,
    /// The token gallery (`--gallery`), kept out of normal navigation.
    Gallery,
}

/// Events kept for the screens (Story 4.5 draws them, 4.6 reads versions).
pub const EVENTS_KEPT: usize = 64;
/// How long `on_exit` waits for the worker thread (Story 4.4 AC 2).
pub const WORKER_EXIT_LIMIT: Duration = Duration::from_millis(500);
/// How long `on_exit` waits for the audio thread (Story 5.11).
pub const AUDIO_EXIT_LIMIT: Duration = Duration::from_millis(500);

/// How long the exit waits for the settings thread to write the newest
/// pending save (Story 5.12 review: a stuck filesystem never hangs quitting).
pub const SETTINGS_EXIT_LIMIT: Duration = Duration::from_millis(500);
/// How long the exit waits for the profile thread to write the newest
/// pending edit (Story 5.13).
pub const PROFILE_EXIT_LIMIT: Duration = Duration::from_millis(500);
/// The repaint interval while the preview plays (about 60 Hz, D4).
pub const PREVIEW_FRAME: Duration = Duration::from_millis(16);

/// The audio backend of the test constructors: every open fails, so a test
/// that never injects a backend never touches a device (the real one is
/// `App::new`'s; tests inject the fake with [`App::audio_backend`]).
#[derive(Debug)]
struct NoAudio;

impl Backend for NoAudio {
    fn open(
        &mut self,
        _errors: ocb_audio::ErrorSink,
    ) -> Result<Box<dyn ocb_audio::Output>, String> {
        Err("no audio backend".to_owned())
    }

    fn default_device(&mut self) -> Option<String> {
        None
    }
}

/// The UI's monotonic clock: the time since the app started (Story 4.5:
/// the LEDs judge how long ago the UI received a snapshot). Tests pass a
/// clock they move by hand ([`App::ui_clock`]).
pub type UiClock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// A real [`UiClock`]: an `Instant` taken now.
#[must_use]
pub fn real_ui_clock() -> UiClock {
    let t0 = Instant::now();
    Arc::new(move || t0.elapsed())
}

/// A [`UiClock`] with a `Debug` (the closure has none).
#[derive(Clone)]
struct Clock(UiClock);

impl Clock {
    fn now(&self) -> Duration {
        (self.0)()
    }
}

impl std::fmt::Debug for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Clock").field(&self.now()).finish()
    }
}

/// The worker's waker: every published snapshot (and the worker's end)
/// asks egui for a repaint, so even an idle window drains a new snapshot
/// within one frame (Story 4.5 D2: the time a snapshot waits in the
/// channel is not in the LED ages, so it must stay that short).
pub fn repaint_waker(ctx: &Context) -> Box<dyn Fn() + Send> {
    let ctx = ctx.clone();
    Box::new(move || ctx.request_repaint())
}

fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

/// The serial worker as the UI sees it (AD-16): channels only. The UI
/// never waits on them: one `try_recv` drain per frame.
#[derive(Debug)]
pub struct Link {
    handle: WorkerHandle,
    /// The real log thread, when this app started it.
    logger: Option<Logger>,
    snapshot: Option<Arc<LinkSnapshot>>,
    events: VecDeque<TimedEvent>,
    /// When the last snapshot arrived (or the link was built), on the UI
    /// clock.
    last_snapshot_at: Duration,
    ended: bool,
}

/// The worker publishes at least once per scan (1 s); no snapshot for
/// this long means it is stuck.
pub const WORKER_STALL_AFTER: Duration = Duration::from_secs(3);

/// Whether the serial worker is alive, as the UI can tell without waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerHealth {
    /// Snapshots arrive.
    Running,
    /// No snapshot for [`WORKER_STALL_AFTER`]: the last one is stale.
    Stalled,
    /// The worker thread ended (a panic, or after shutdown).
    Ended,
    /// The worker thread could not be started.
    NotStarted,
}

impl Link {
    fn new(handle: WorkerHandle, logger: Option<Logger>, now: Duration) -> Self {
        Self {
            handle,
            logger,
            snapshot: None,
            events: VecDeque::with_capacity(EVENTS_KEPT),
            last_snapshot_at: now,
            ended: false,
        }
    }

    /// Takes what the worker sent since the last frame, without waiting.
    fn drain(&mut self, now: Duration) {
        while let Ok(e) = self.handle.events.try_recv() {
            if self.events.len() == EVENTS_KEPT {
                self.events.pop_front();
            }
            self.events.push_back(e);
        }
        loop {
            match self.handle.snapshots.try_recv() {
                Ok(s) => {
                    self.snapshot = Some(s);
                    self.last_snapshot_at = now;
                }
                // The worker's sender went with its thread (a panic ends
                // it too): the last snapshot is no longer news.
                Err(TryRecvError::Disconnected) => {
                    self.ended = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
    }

    fn health(&self, now: Duration) -> WorkerHealth {
        if self.ended || self.handle.is_finished() {
            WorkerHealth::Ended
        } else if now.saturating_sub(self.last_snapshot_at) >= WORKER_STALL_AFTER {
            WorkerHealth::Stalled
        } else {
            WorkerHealth::Running
        }
    }

    /// Ends the worker (bounded wait), then the log thread (bounded too):
    /// what is queued is written even when the worker did not end in time.
    fn shut_down(&mut self) -> bool {
        let ended = self.handle.shutdown(WORKER_EXIT_LIMIT);
        if let Some(l) = self.logger.take() {
            let _ = l.stop();
        }
        ended
    }
}

/// A readiness confirm on screen (Story 6.3 D2): the Play it asks for and
/// the sequence number its dialog id is derived from (E5-A4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingConfirm {
    seq: u64,
    from: PlayFrom,
    trigger: PlayTrigger,
}

/// The app.
#[derive(Debug)]
pub struct App {
    mode: Mode,
    smoke: Option<Smoke>,
    /// The one dialog host every screen shares (Story 4.3, UX-DR7).
    modals: Modals,
    /// The serial worker (`None` only if its thread could not start).
    link: Option<Link>,
    /// The UI clock (real, or a test's).
    clock: Clock,
    /// Logs every LED change to `bonooru.log` (Story 4.5 AC 12).
    led_tracker: LedTracker,
    /// Requests the firmware dialog once per mismatching connection
    /// (Story 4.6).
    firmware: FirmwareWatch,
    /// The mismatch whose dialog was requested but is not logged as shown
    /// yet: `dialog shown` is written in the frame the dialog opens (now, or
    /// after a dialog it was queued behind).
    firmware_pending: Option<(Info, u64)>,
    /// Logs every gate change (Story 4.6 AC 9).
    gate_tracker: GateTracker,
    /// The app's own log lines (`dialog`), same handle as the trackers'.
    log: LogHandle,
    /// The delay last passed to `request_repaint_after` for the LEDs'
    /// next timed change (test hook, [`App::last_repaint_after`]).
    last_repaint_after: Option<Duration>,
    /// The virtual gamepad's model (Story 4.8).
    pad: Pad,
    /// The window had focus in the previous first pass (blur edge).
    focused: bool,
    /// The delay last passed to `request_repaint_after` for the pad (test
    /// hook, [`App::last_pad_wake`]); asked again in every pass.
    last_pad_wake: Option<Duration>,
    /// This frame's background part saw a blur: the frame's press is spent.
    blur_frame: bool,
    /// A STOP for an input the pad held did not reach the worker's queue
    /// (full): retried every frame until it does.
    pad_stop_retry: bool,
    /// The gamepad panel had keyboard focus at the end of the previous
    /// first pass (Story 4.9 AC 1, 5: keys need it at both ends).
    panel_focused: bool,
    /// A primary press that reached the panel is still down (its release
    /// re-requests the panel's focus, D11).
    panel_pointer_down: bool,
    /// The previous first pass had a Tab or arrow press while the panel
    /// had focus (the lock fallback also covers a focus move egui applies
    /// one frame later: Shift+Tab, arrows; D12).
    lock_event_last_frame: bool,
    /// The previous first pass had a Tab press (a Shift+Tab gain lands one
    /// frame later: still `source=tab`).
    tab_last_frame: bool,
    /// The window lost focus while the panel had it: its focus is
    /// surrendered at the next chance with a context (D4).
    panel_surrender_pending: bool,
    /// The mapping profile in use and where it came from (Story 5.1,
    /// AD-17): loaded once at start.
    profile: Resolved,
    /// The loaded song (Story 5.7), `None` in the empty state.
    song: Option<Song>,
    /// The one banner up (Story 5.7 AC 6: an import failure; Story 6.6: a
    /// play that stopped early or could not start), named by its seq.
    banner: Option<Banner>,
    /// The last banner seq.
    banner_seq: u64,
    /// The log folder the banner's Details opens (Story 6.6 D9; `None` in
    /// the test constructors unless a test gives one, and on a platform
    /// with no home directory).
    log_dir: Option<std::path::PathBuf>,
    /// The song loader thread (`None` only if it could not start).
    loader: Option<Loader>,
    /// Jobs submitted and not answered yet.
    pending: usize,
    /// Bumped by every file or example load: a track change queued for an
    /// earlier song is dropped when it comes back.
    generation: u64,
    /// The generation of the loaded song.
    song_generation: u64,
    /// The Roll's data for the loaded song, computed once per song (Story
    /// 5.8).
    roll_song: Option<RollSong>,
    /// The Roll's pan, zoom and scroll (Story 5.8 D6).
    roll_view: RollView,
    /// The shared cursor, song µs (Story 5.8 AC 4): preview and Play from
    /// cursor read it.
    cursor_us: u64,
    /// The transpose and tempo last asked for (Story 5.10); the loaded
    /// song carries the last ones compiled.
    target_settings: Settings,
    /// The MIDI row last asked for: a settings job is built on it, so an
    /// edit during a track change keeps the new row (review 2026-11-29).
    target_track: Option<usize>,
    /// The BPM field's text while it is being edited (D6).
    bpm_draft: Option<crate::ui::song_panel::BpmDraft>,
    /// The file dialog in flight.
    dialog: Dialog,
    /// Opens the file dialog: the native one in `App::new`, none in the
    /// test constructors unless a test injects one.
    picker: Box<dyn FilePicker>,
    /// For the loader's and the dialog's wakers.
    ctx: Context,
    /// The audio thread (`None` only if it could not start; Story 5.11).
    audio: Option<AudioHandle>,
    /// The PC preview's state.
    preview: Preview,
    /// The audio failure shown in the note-view header (UX-DR34).
    audio_error: Option<String>,
    /// The last play id given to the audio thread.
    play_id: u64,
    /// A stop the audio queue refused, retried every frame.
    stop_retry: Option<(StopReason, bool)>,
    /// The owner collapsed the song panel to the rail (Story 5.12); shown
    /// only below 1280 pt, kept as it is from 1280 pt up (D2).
    rail_collapsed: bool,
    /// The settings file as read (its other lines are kept on a rewrite).
    settings_file: SettingsFile,
    /// The settings save job (`None` in the test constructors unless a
    /// test gives a store, and if its thread could not start).
    settings_saver: Option<Saver>,
    /// The control to focus in the next frame (Story 5.12 AC 4).
    focus_next: Option<RailItem>,
    /// The keyboard focus was inside the song panel at the end of the
    /// previous first pass (a click on the collapse chevron takes it from
    /// a focused control before the panel is drawn).
    panel_focus_inside: bool,
    /// The Settings modal (Story 5.13).
    settings_modal: SettingsModal,
    /// The user profile copies' dir and the thread that writes, re-reads
    /// and opens them (`None` in the test constructors unless a test gives
    /// a dir, and if the thread could not start).
    profiles_dir: Option<std::path::PathBuf>,
    profile_worker: Option<ProfileWorker>,
    /// The bundled default's timing (Reset to defaults).
    bundled_timing: Timing,
    /// The newest edit handed to the profile thread and not written yet:
    /// its text and values (the next edit builds on it, the modal shows it).
    profile_pending: Option<(String, Timing)>,
    /// A write or open that creates the user copy is on its way: the fields
    /// wait for it (a second write would find the new file "not in use").
    profile_busy: bool,
    /// The profile was re-read since the modal opened (D2b).
    profile_ready: bool,
    /// The inline error of the last write (D2: the file is not in use).
    profile_error: Option<String>,
    /// What the Advanced section shows (rebuilt when the profile changes).
    profile_view: ProfileView,
    /// Frames left to put the focus back on the gear after the modal
    /// closed (egui refuses focus while the modal is the top layer).
    focus_gear: u8,
    /// The `seq` of the newest profile write handed to the profile thread:
    /// only its outcome ends `profile_pending` (review 2026-11-30).
    profile_seq: u64,
    /// Bumped each time the profile in use changes (review 2026-11-30).
    profile_gen: u64,
    /// The `profile_gen` the loaded song was compiled with.
    song_profile_gen: u64,
    /// Each loader request in flight, in order: the `profile_gen` it
    /// compiles with, and the song generation it recompiles (`None` for a
    /// file or example load, which brings a new song).
    song_jobs: VecDeque<(u64, Option<u64>)>,
    /// A volume change the audio queue refused, sent again next frame.
    volume_retry: bool,
    /// The play the app asked the worker for (Story 6.1).
    playback: Playback,
    /// The last play id given to the worker.
    play_seq: u64,
    /// A STOP for a play that the worker's full queue refused: resent from
    /// `logic` every frame until it is queued (D13), with its source.
    play_stop_retry: Option<StopSource>,
    /// The readiness confirm on screen, if any (Story 6.3).
    confirm: Option<PendingConfirm>,
    /// The last confirm sequence number.
    confirm_seq: u64,
    /// The countdown on its way, if any (Story 6.4).
    countdown: Option<Countdown>,
    /// The last countdown sequence number.
    countdown_seq: u64,
    /// When the countdown's next numeral is due, asked again on every pass
    /// (a discarded first pass loses its repaint request, D9).
    countdown_wake: Option<Duration>,
    /// The play the app sent, for the live playhead and gamepad view (Story
    /// 6.5): built when its Play was queued, dropped at idle.
    play_run: Option<PlayRun>,
    /// While [`Playback::Settling`]: the worker's end (logged at idle) and
    /// when the settle began (UI clock).
    settle: Option<(ocb_services::stream::PlayEnd, Duration)>,
    /// The end-of-song card up, if any (Story 6.7), named by its seq.
    end_card: Option<EndCard>,
    /// The last end card seq.
    endcard_seq: u64,
    /// The pointer was over the card in the last `ui()` pass (written by
    /// `ui()`, read and cleared by `App::logic`: with no `ui()` pass, as
    /// with the window hidden, the card counts as not hovered).
    endcard_hovered: bool,
    /// The delay last passed to `request_repaint_after` for the card's
    /// timeout (test hook, [`App::end_card_wake`]).
    endcard_wake: Option<Duration>,
}

impl App {
    /// Builds the app, applies [`crate::setup`] to the context and starts
    /// the serial worker on the real backend with the real log (Story 4.4).
    /// Tests use [`App::with_link`] instead.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, mode: Mode) -> Self {
        let logger = Logger::start();
        // Taken before the logger moves into the link: the LED, gate and
        // dialog lines share the worker's log and its `+ms` stamps.
        let app_log = logger.handle();
        let clock = Clock(real_ui_clock());
        let link = worker::spawn(
            SerialBackend::new(),
            logger.handle(),
            repaint_waker(&cc.egui_ctx),
        )
        .ok()
        .map(|h| Link::new(h, Some(logger), clock.now()));
        // The mapping profile: the bundled default or the user copy from the
        // OS config dir (Story 5.1); a bad user file never stops the app.
        Self::build(
            cc,
            mode,
            link,
            clock,
            app_log,
            Box::new(RodioBackend::system()),
        )
        .real_profiles()
        .settings_store(Store::real())
        .file_picker(Box::new(NativePicker))
        .real_log_dir()
    }

    /// The real log folder for Details (`App::new`).
    #[must_use]
    fn real_log_dir(self) -> Self {
        match ocb_services::log::log_dir() {
            Some(dir) => self.log_dir(dir),
            None => self,
        }
    }

    /// The folder the banner's Details opens (Story 6.6 D9; tests: a temp
    /// dir, with a fake opener on the profile thread).
    #[must_use]
    pub fn log_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.log_dir = Some(dir);
        self
    }

    /// Builds the app on a worker the caller started (tests: a fake
    /// backend and log).
    #[must_use]
    pub fn with_link(cc: &eframe::CreationContext<'_>, mode: Mode, handle: WorkerHandle) -> Self {
        let clock = Clock(real_ui_clock());
        let link = Link::new(handle, None, clock.now());
        Self::build(
            cc,
            mode,
            Some(link),
            clock,
            LogHandle::disabled(),
            Box::new(NoAudio),
        )
    }

    /// Builds the app with no serial worker: the state of a worker thread
    /// that could not be started (`WorkerHealth::NotStarted`). Tests only
    /// need it (G.20: STOP without a worker is harmless).
    #[must_use]
    pub fn without_link(cc: &eframe::CreationContext<'_>, mode: Mode) -> Self {
        Self::build(
            cc,
            mode,
            None,
            Clock(real_ui_clock()),
            LogHandle::disabled(),
            Box::new(NoAudio),
        )
    }

    fn build(
        cc: &eframe::CreationContext<'_>,
        mode: Mode,
        link: Option<Link>,
        clock: Clock,
        log: LogHandle,
        audio: Box<dyn Backend>,
    ) -> Self {
        crate::setup(&cc.egui_ctx);
        Self {
            mode,
            smoke: None,
            modals: Modals::default(),
            link,
            clock,
            led_tracker: LedTracker::new(log.clone()),
            firmware: FirmwareWatch::default(),
            firmware_pending: None,
            gate_tracker: GateTracker::new(log.clone()),
            log,
            last_repaint_after: None,
            pad: Pad::new(),
            focused: true,
            last_pad_wake: None,
            blur_frame: false,
            pad_stop_retry: false,
            panel_focused: false,
            panel_pointer_down: false,
            lock_event_last_frame: false,
            tab_last_frame: false,
            panel_surrender_pending: false,
            // Tests: the bundled default, no file access, no line.
            profile: profiles::bundled_only(),
            song: None,
            banner: None,
            banner_seq: 0,
            log_dir: None,
            loader: loader::spawn(repaint_waker(&cc.egui_ctx)).ok(),
            pending: 0,
            generation: 0,
            song_generation: 0,
            roll_song: None,
            roll_view: RollView::default(),
            cursor_us: 0,
            target_settings: Settings::default(),
            target_track: None,
            bpm_draft: None,
            dialog: Dialog::default(),
            picker: Box::new(NoPicker),
            ctx: cc.egui_ctx.clone(),
            audio: ocb_audio::spawn(audio, repaint_waker(&cc.egui_ctx)).ok(),
            preview: Preview::Idle,
            audio_error: None,
            play_id: 0,
            stop_retry: None,
            // Tests: expanded, no file access, no line.
            rail_collapsed: false,
            settings_file: SettingsFile::default(),
            settings_saver: None,
            focus_next: None,
            panel_focus_inside: false,
            settings_modal: SettingsModal::default(),
            profiles_dir: None,
            profile_worker: None,
            bundled_timing: profiles::bundled_only().profile.timing,
            profile_pending: None,
            profile_busy: false,
            profile_ready: true,
            profile_error: None,
            profile_view: profile_view_of(
                &profiles::bundled_only(),
                None,
                profiles::bundled_only().profile.timing,
            ),
            focus_gear: 0,
            profile_seq: 0,
            profile_gen: 0,
            song_profile_gen: 0,
            song_jobs: VecDeque::new(),
            volume_retry: false,
            playback: Playback::Idle,
            play_seq: 0,
            play_stop_retry: None,
            confirm: None,
            confirm_seq: 0,
            countdown: None,
            countdown_seq: 0,
            countdown_wake: None,
            play_run: None,
            settle: None,
            end_card: None,
            endcard_seq: 0,
            endcard_hovered: false,
            endcard_wake: None,
        }
    }

    /// This app on the user profile copies in `dir` (Story 5.13 D2): the
    /// profile loaded from there now (its `profile` lines), and the thread
    /// that writes the user copy, re-reads it when Settings opens and opens
    /// it with `open` (`App::new`: the real config dir and the system's
    /// opener; tests: a temp dir and a fake). Call after [`App::led_log`]
    /// in tests.
    #[must_use]
    pub fn profile_dir(self, dir: std::path::PathBuf, open: Opener) -> Self {
        let worker = profiles::spawn_worker(dir.clone(), open, repaint_waker(&self.ctx)).ok();
        self.profiles_in(dir, worker)
    }

    /// [`App::profile_dir`] with a profile thread a test built
    /// (`ProfileWorker::spawn_with`: a fake writer and opener).
    #[must_use]
    pub fn profile_dir_with(self, dir: std::path::PathBuf, worker: ProfileWorker) -> Self {
        self.profiles_in(dir, Some(worker))
    }

    fn profiles_in(mut self, dir: std::path::PathBuf, worker: Option<ProfileWorker>) -> Self {
        self = self.profile(profiles::load_from(&dir));
        self.profile_worker = worker;
        self.profiles_dir = Some(dir);
        self
    }

    /// The real profile files (`App::new`): the OS config dir's
    /// `profiles` dir with the system's opener, or the bundled default
    /// alone on a platform with no config dir.
    #[must_use]
    fn real_profiles(self) -> Self {
        match profiles::user_profiles_dir() {
            Some(dir) => self.profile_dir(dir, profiles::system_opener()),
            None => self.profile(profiles::bundled_only()),
        }
    }

    /// Whether a dialog is open: a `Modals` dialog or the Settings modal
    /// (Story 5.13 D3). It gates Space/Listen, dropped files, focus moves
    /// and the `stop requested … dialog=` field.
    #[must_use]
    pub fn any_dialog_open(&self) -> bool {
        self.modals.is_open() || self.settings_modal.is_open()
    }

    /// Whether the Settings modal is open.
    #[must_use]
    pub fn settings_open(&self) -> bool {
        self.settings_modal.is_open()
    }

    /// The countdown (seconds) and the preview volume (percent) in use.
    #[must_use]
    pub fn ui_settings(&self) -> settings::UiSettings {
        self.settings_file.values
    }

    /// Opens the Settings modal (the gear): Advanced collapsed, the profile
    /// re-read on the profile thread (D2b; the fields wait for it).
    fn open_settings(&mut self) {
        if self.modals.is_open() {
            return;
        }
        self.settings_modal.open();
        self.profile_error = None;
        self.profile_ready = !self
            .profile_worker
            .as_ref()
            .is_some_and(|w| w.request(ProfileRequest::Reload));
        self.refresh_profile_view();
        self.ctx.request_repaint();
    }

    /// Rebuilds what Advanced shows: the newest pending edit, else the
    /// profile in use.
    fn refresh_profile_view(&mut self) {
        let mut v = profile_view_of(
            &self.profile,
            self.profile_pending.as_ref(),
            self.bundled_timing,
        );
        v.ready = self.profile_ready && !self.profile_busy;
        v.error = self.profile_error.clone();
        self.profile_view = v;
    }

    /// Adopts a profile re-read from the files: its lines are logged by the
    /// caller; a loaded song is recompiled when the profile changed (the
    /// timeline depends on the timing values).
    fn adopt_profile(&mut self, resolved: Resolved) {
        let changed = resolved.profile != self.profile.profile;
        self.profile = resolved;
        if changed {
            self.profile_gen = self.profile_gen.wrapping_add(1);
            self.recompile_if_stale();
        }
    }

    /// Recompiles the loaded song when it was compiled with an older
    /// profile and no job in flight brings it up to date (review
    /// 2026-11-30): a song load still on its way compiles with the profile
    /// it was asked with, and a recompile the full loader queue refused is
    /// asked again after the next result.
    fn recompile_if_stale(&mut self) {
        let Some(s) = self.song.as_ref() else {
            return;
        };
        if self.song_profile_gen == self.profile_gen {
            return;
        }
        let (pg, song_gen) = (self.profile_gen, self.song_generation);
        let covered = self
            .song_jobs
            .iter()
            .any(|(g, song)| *g == pg && song.is_none_or(|sg| sg == song_gen));
        if !covered {
            let job = Job::Settings {
                song: Box::new(s.clone()),
                settings: self.target_settings,
                track: self.target_track,
            };
            let _ = self.submit(job);
        }
    }

    /// Hands a new profile text to the profile thread (an edit or Reset).
    fn write_profile(&mut self, text: String, change: Change) {
        let creates = self.profile.source == Source::Bundled;
        let timing = match core_profile::parse(&text) {
            Ok(p) => p.timing,
            Err(e) => {
                self.log
                    .log("profile", profiles::error_line(&e.to_string()));
                return;
            }
        };
        let Some(worker) = self.profile_worker.as_ref() else {
            let reason = if self.profiles_dir.is_some() {
                "profile thread not started"
            } else {
                "no config directory"
            };
            self.log.log("profile", profiles::error_line(reason));
            return;
        };
        let seq = self.profile_seq.wrapping_add(1);
        let write = ProfileWrite {
            source: self.profile.source.clone(),
            text: text.clone(),
            change,
            seq,
        };
        if worker.write(write) {
            self.profile_seq = seq;
            self.profile_pending = Some((text, timing));
            self.profile_busy |= creates;
            self.profile_error = None;
        } else {
            self.log
                .log("profile", profiles::error_line("profile thread gone"));
        }
        self.refresh_profile_view();
    }

    /// The text the next edit builds on: the newest pending one, else the
    /// profile in use.
    fn profile_base(&self) -> &str {
        self.profile_pending
            .as_ref()
            .map_or(self.profile.text.as_str(), |(t, _)| t.as_str())
    }

    /// What the Settings modal asked for this frame (first pass).
    fn settings_output(&mut self, out: &SettingsOutput) {
        if let Some(n) = out.countdown {
            self.settings_file = self.settings_file.with_countdown_s(n);
            self.save_settings();
        }
        if out.reset_confirm && self.settings_file.values.skip_ready_confirm {
            // "Reset “Don’t ask again”" (Story 6.3 D7): the next Play asks.
            self.settings_file = self.settings_file.with_skip_ready_confirm(false);
            self.save_settings();
        }
        if let Some(n) = out.volume {
            self.settings_file = self.settings_file.with_preview_volume(n);
            self.save_settings();
            // Live (D4): the playing preview too; the next play brings it.
            self.send_volume();
        }
        if let Some((field, value)) = out.timing {
            match core_profile::with_timing(self.profile_base(), field, value) {
                Ok(text) => self.write_profile(text, Change::Field(field, value)),
                Err(e) => self
                    .log
                    .log("profile", profiles::error_line(&e.to_string())),
            }
        }
        if out.reset {
            match core_profile::reset_timing(self.profile_base(), &self.bundled_timing) {
                Ok(text) => self.write_profile(text, Change::Reset),
                Err(e) => self
                    .log
                    .log("profile", profiles::error_line(&e.to_string())),
            }
        }
        if out.open_profile {
            self.open_profile();
        }
        if out.close {
            // The focus goes back to the gear (once the modal is gone).
            self.focus_gear = 4;
            self.ctx.request_repaint();
        }
    }

    /// "Open profile file": the target on the profile thread; with no
    /// config dir or no thread, an `open error` line (review 2026-11-30).
    fn open_profile(&mut self) {
        let Some(dir) = self.profiles_dir.as_ref() else {
            let lines = profiles::open_lines(&Err("no config directory".to_owned()), None);
            for line in lines {
                self.log.log("profile", line);
            }
            return;
        };
        let target = profiles::open_target(&self.profile, dir);
        let creates = matches!(target, profiles::OpenTarget::CreateFromBundled(_));
        let reason = match self.profile_worker.as_ref() {
            None => "profile thread not started",
            Some(w) if w.request(ProfileRequest::Open(target)) => {
                self.profile_busy |= creates;
                self.profile_error = None;
                self.refresh_profile_view();
                return;
            }
            Some(w) if w.is_alive() => "profile thread busy",
            Some(_) => "profile thread gone",
        };
        for line in profiles::open_lines(&Err(reason.to_owned()), None) {
            self.log.log("profile", line);
        }
    }

    /// Sends the volume in use to a playing preview (D4); a full audio
    /// queue keeps it for the next frame (review 2026-11-30).
    fn send_volume(&mut self) {
        self.volume_retry = self
            .audio
            .as_ref()
            .is_some_and(|a| !a.try_set_volume(self.preview_volume()));
    }

    /// The firmware dialog opened (now, or after the dialog or the Settings
    /// modal it waited behind): `dialog shown` is logged and this pass
    /// discarded, so it is drawn in this very frame (Story 4.6).
    fn firmware_shows(&mut self, ctx: &Context) {
        if let Some((info, at)) = self.firmware_pending
            && !self.settings_modal.is_open()
            && self.modals.open_id() == Some(firmware::dialog_id())
        {
            self.firmware_pending = None;
            // egui draws a new area invisibly in its first pass (the
            // sizing pass): discarding this pass makes egui run the frame
            // again at once, and that second pass draws the dialog
            // visibly, so it shows in this very frame. The snapshot is
            // drained in the first pass only (`logic`), so this pass can
            // still be discarded.
            ctx.request_discard("firmware dialog opens");
            self.log.log("dialog", gating::dialog_shown_line(&info, at));
        }
    }

    /// The profile thread's results since the last frame (first pass of
    /// `logic`, so a hidden window still logs them).
    fn profile_drain(&mut self) {
        let mut changed = false;
        while let Some(out) = self
            .profile_worker
            .as_ref()
            .and_then(ProfileWorker::try_take)
        {
            changed = true;
            match out {
                ProfileOutcome::Loaded(resolved) => {
                    for line in profiles::log_lines(&resolved) {
                        self.log.log("profile", line);
                    }
                    self.adopt_profile(resolved);
                    self.profile_ready = true;
                }
                ProfileOutcome::Saved {
                    file,
                    change,
                    resolved,
                    seq,
                } => {
                    self.log.log("profile", profiles::saved_line(&file, change));
                    // The newest write landed: the file is the truth now,
                    // whatever its text (an outside edit, another copy;
                    // review 2026-11-30). An older one: a newer edit is
                    // still on its way and stays shown.
                    if seq == self.profile_seq {
                        self.profile_pending = None;
                        self.profile_busy = false;
                    }
                    self.adopt_profile(resolved);
                }
                ProfileOutcome::WriteFailed { reason, seq, .. } => {
                    self.log.log("profile", profiles::error_line(&reason));
                    // An older write cut short by a newer one is not the
                    // end of the edits (review 2026-11-30).
                    if seq == self.profile_seq {
                        self.profile_pending = None;
                        self.profile_busy = false;
                        if reason == profiles::BLOCKED_MESSAGE {
                            self.profile_error = Some(reason);
                        }
                    }
                }
                ProfileOutcome::Opened {
                    opened,
                    created,
                    blocked,
                } => {
                    for line in profiles::open_lines(&opened, created.as_ref()) {
                        self.log.log("profile", line);
                    }
                    self.profile_busy = false;
                    if blocked {
                        self.profile_error = Some(profiles::BLOCKED_MESSAGE.to_owned());
                    }
                    if let Some(resolved) = created {
                        self.adopt_profile(resolved);
                    }
                }
                // The banner's Details (Story 6.6 D9): logged with the seq
                // it names (an older banner's too); never the path: the
                // opener's error text may hold it in any form, so a fixed
                // reason (review 1 L9).
                ProfileOutcome::FolderOpened { seq, result } => {
                    let line = match &result {
                        Ok(()) => interruption::details_line(seq, Ok("opened")),
                        Err(_) => {
                            interruption::details_line(seq, Err(interruption::DETAILS_OPEN_FAILED))
                        }
                    };
                    self.log.log("banner", line);
                }
            }
        }
        // The thread died (a panic): no result will come, so nothing waits
        // for one any more (review 2026-11-30).
        if self.profile_worker.as_ref().is_some_and(|w| !w.is_alive())
            && (!self.profile_ready || self.profile_busy || self.profile_pending.is_some())
        {
            self.log
                .log("profile", profiles::error_line("profile thread gone"));
            self.profile_ready = true;
            self.profile_busy = false;
            self.profile_pending = None;
            changed = true;
        }
        if changed {
            self.refresh_profile_view();
        }
    }

    /// Ends the profile thread (the exit): the newest pending write is
    /// done, waiting at most [`PROFILE_EXIT_LIMIT`].
    pub fn shut_down_profiles(&mut self) -> bool {
        self.profile_worker
            .take()
            .is_none_or(|mut w| w.shut_down(PROFILE_EXIT_LIMIT))
    }

    /// The preview volume as the audio thread takes it (0.0–1.0).
    fn preview_volume(&self) -> f32 {
        f32::from(self.settings_file.values.preview_volume) / 100.0
    }

    /// This app on the settings at `store` (Story 5.12 AC 5): read once
    /// now (a `settings loaded` or `settings ignored` line), saved on every
    /// change by a background job thread. `App::new` passes the real file;
    /// tests a temp dir. Call after [`App::led_log`] in tests.
    #[must_use]
    pub fn settings_store(mut self, store: Store) -> Self {
        let loaded = store.load();
        self.log.log("settings", loaded.log_line());
        self.rail_collapsed = loaded.file.values.song_rail;
        self.settings_file = loaded.file;
        self.settings_saver = settings::spawn_saver(store, repaint_waker(&self.ctx)).ok();
        self
    }

    /// Whether the owner collapsed the song panel (Story 5.12; the rail
    /// shows only below 1280 pt).
    #[must_use]
    pub fn rail_collapsed(&self) -> bool {
        self.rail_collapsed
    }

    /// Collapses or expands the song panel and saves the state on the
    /// settings thread (never on the UI thread; a newer state replaces one
    /// not saved yet). Nothing for no change.
    fn set_rail(&mut self, collapsed: bool) {
        if collapsed == self.rail_collapsed {
            return;
        }
        self.rail_collapsed = collapsed;
        self.settings_file = self.settings_file.with_song_rail(collapsed);
        self.save_settings();
    }

    /// Hands the settings file to the save thread (never written on the UI
    /// thread; a newer file replaces one not saved yet).
    fn save_settings(&mut self) {
        let queued = self
            .settings_saver
            .as_ref()
            .is_some_and(|j| j.submit(self.settings_file.clone()));
        if !queued {
            let reason = if self.settings_saver.is_some() {
                "settings thread gone"
            } else {
                "no settings job"
            };
            self.log.log("settings", settings::error_line(reason));
        }
    }

    /// The settings thread's results since the last frame (first pass of
    /// `logic`, so a hidden window still logs them).
    fn settings_drain(&mut self) {
        while let Some(r) = self.settings_saver.as_ref().and_then(Saver::try_take) {
            match r {
                Ok(saved) => {
                    if let Some(reason) = &saved.moved_aside {
                        self.log.log("settings", settings::moved_line(reason));
                    }
                    self.log.log("settings", settings::saved_line(saved.values));
                }
                Err(reason) => self.log.log("settings", settings::error_line(&reason)),
            }
        }
    }

    /// Ends the settings thread (the exit): the newest pending save is
    /// written, waiting at most [`SETTINGS_EXIT_LIMIT`]. False when the
    /// thread did not end in time.
    pub fn shut_down_settings(&mut self) -> bool {
        self.settings_saver
            .take()
            .is_none_or(|mut j| j.shut_down(SETTINGS_EXIT_LIMIT))
    }

    /// This app playing the preview through `backend` (tests: the fake;
    /// `App::new`: the system output). The output opens on the first play.
    #[must_use]
    pub fn audio_backend(mut self, backend: Box<dyn Backend>) -> Self {
        if let Some(mut old) = self.audio.take() {
            let _ = old.shut_down(AUDIO_EXIT_LIMIT);
        }
        self.audio = ocb_audio::spawn(backend, repaint_waker(&self.ctx)).ok();
        self
    }

    /// This app opening files with `picker` (tests: a fake dialog).
    #[must_use]
    pub fn file_picker(mut self, picker: Box<dyn FilePicker>) -> Self {
        self.picker = picker;
        self
    }

    /// The loaded song, if any (Story 5.7).
    #[must_use]
    pub fn song(&self) -> Option<&Song> {
        self.song.as_ref()
    }

    /// The banner's text, if one is up.
    #[must_use]
    pub fn banner(&self) -> Option<&str> {
        self.banner.as_ref().map(|b| b.kind.text())
    }

    /// The banner up, if any (Story 6.6; test hook, read only): its seq,
    /// tab, text and cause.
    #[must_use]
    pub fn banner_view(&self) -> Option<&Banner> {
        self.banner.as_ref()
    }

    /// The end card up, if any (Story 6.7; test hook, read only): its seq,
    /// song, detail, time left and hover state.
    #[must_use]
    pub fn end_card_view(&self) -> Option<&EndCard> {
        self.end_card.as_ref()
    }

    /// The delay last asked for the end card's timeout (Story 6.7; test
    /// hook): the time it has left, asked again on every `logic` pass.
    #[must_use]
    pub fn end_card_wake(&self) -> Option<Duration> {
        self.endcard_wake
    }

    /// Closes the end card up, if any, with its `endcard closed` line.
    fn close_end_card(&mut self, by: endcard::CloseBy) {
        if let Some(c) = self.end_card.take() {
            self.log.log("endcard", endcard::closed_line(c.seq, by));
        }
        self.endcard_wake = None;
    }

    /// Shows the end card for the run that just ended `Done` (Story 6.7
    /// D2, D3): the played time is the worker's `elapsed_us` minus the
    /// timeline's START lead, the expected one the run's END `t_us`.
    fn show_end_card(&mut self, run: &PlayRun, elapsed_us: Option<u64>) {
        let actual = elapsed_us.map(|e| e.saturating_sub(u64::from(run.lead_us)));
        let expected = run.events.last().map_or(0, |e| u64::from(e.t_us));
        let notes = endcard::notes_played(&run.events);
        let song = self
            .song
            .as_ref()
            .map_or_else(String::new, |s| s.display_name().to_owned());
        self.endcard_seq += 1;
        let card = EndCard::new(
            self.endcard_seq,
            run.id,
            song,
            endcard::detail(actual, expected, notes),
            run.from,
            micros(self.clock.now()),
        );
        self.log.log(
            "endcard",
            endcard::shown_line(&card, actual, expected, notes),
        );
        self.end_card = Some(card);
        self.endcard_hovered = false;
        self.ctx.request_repaint();
    }

    /// The card's timer (Story 6.7 D3, E4-A5; first pass of `logic`, so a
    /// hidden window still closes it): the time since the last pass counts
    /// unless the last `ui()` pass saw the pointer over it; expired, it
    /// closes `by=timeout`; else the next repaint is asked for when it
    /// would expire (no busy repaint).
    fn endcard_drain(&mut self, ctx: &Context) {
        let hovered = std::mem::take(&mut self.endcard_hovered);
        let now = micros(self.clock.now());
        let Some(card) = self.end_card.as_mut() else {
            self.endcard_wake = None;
            return;
        };
        if card.tick(now, hovered) {
            self.close_end_card(endcard::CloseBy::Timeout);
            return;
        }
        // While hovered, a short wake (review 1 L10): the hover is only
        // known from `ui()`, so a window hidden with the pointer over the
        // card bills at most `HOVER_WAKE_US` of the gap as hovered.
        let left = Duration::from_micros(card.wake_us());
        self.endcard_wake = Some(left);
        ctx.request_repaint_after(left);
    }

    /// Play again (Story 6.7 D3, E5-A4): the finished run's Play through
    /// [`App::request_play`] with `trigger=again`; accepted and started (a
    /// confirm, a countdown or a play under way), the card closes
    /// `by=again`; refused, it stays.
    fn endcard_again(&mut self, seq: u64) {
        let Some(card) = self.end_card.take() else {
            return;
        };
        // Only the card drawn (E5-A4; the caller already filtered on it).
        if !card.acts_on(seq) {
            self.end_card = Some(card);
            return;
        }
        let from = card.again;
        // Accepted means started (Story 6.7 review 1 M1): `request_play`
        // returns true when it handed the Play to `begin_play`, which can
        // still refuse (or the worker can refuse the send) with nothing
        // started; the card then stays.
        if self.request_play(from, PlayTrigger::Again) && self.play_started() {
            self.log.log(
                "endcard",
                endcard::closed_line(card.seq, endcard::CloseBy::Again),
            );
            self.endcard_wake = None;
        } else {
            self.end_card = Some(card);
        }
    }

    /// Whether a Play sequence is under way: the readiness confirm open, a
    /// countdown running or a play not idle.
    fn play_started(&self) -> bool {
        self.confirm.is_some() || self.countdown.is_some() || self.playback != Playback::Idle
    }

    /// Shows a new banner (Story 6.6 D8): the one up, if any, closes
    /// `by=replaced`; one `banner shown` line. An end card up closes
    /// `by=banner` first (Story 6.7).
    fn show_banner(&mut self, kind: BannerKind) {
        self.close_end_card(endcard::CloseBy::Banner);
        self.close_banner(CloseBy::Replaced);
        self.banner_seq += 1;
        let b = Banner {
            seq: self.banner_seq,
            kind,
        };
        self.log.log("banner", interruption::shown_line(&b));
        self.banner = Some(b);
        self.ctx.request_repaint();
    }

    /// Closes the banner up, if any, with its `banner closed` line.
    fn close_banner(&mut self, by: CloseBy) {
        if let Some(b) = self.banner.take() {
            self.log.log("banner", interruption::closed_line(b.seq, by));
        }
    }

    /// The play banner up with `seq`, if that is the one up.
    fn play_banner(&self, seq: u64) -> bool {
        interruption::acts_on(self.banner.as_ref(), seq, true)
    }

    /// Details (Story 6.6 D9): asks the profile thread to open the log
    /// folder; the outcome names the banner's seq (`profile_drain`).
    fn banner_details(&mut self, seq: u64) {
        let asked = match (self.profile_worker.as_ref(), self.log_dir.as_ref()) {
            (None, _) => Err("no profile thread"),
            (_, None) => Err("no log folder"),
            (Some(w), Some(dir)) => {
                if w.request(ProfileRequest::OpenFolder {
                    path: dir.clone(),
                    seq,
                }) {
                    Ok("requested")
                } else {
                    Err("profile thread busy")
                }
            }
        };
        self.log
            .log("banner", interruption::details_line(seq, asked));
    }

    /// Whether a load (file, example or track change) is in flight.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.pending > 0
    }

    /// Whether the file dialog is open.
    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// Queues a loader job with the profile in use (never waits). A full
    /// queue drops the job with a `song busy` line and returns false.
    fn submit(&mut self, job: Job) -> bool {
        let generation = if matches!(job, Job::Track { .. } | Job::Settings { .. }) {
            self.song_generation
        } else {
            self.generation = self.generation.wrapping_add(1);
            self.generation
        };
        let song = matches!(job, Job::Track { .. } | Job::Settings { .. }).then_some(generation);
        let request = Request {
            job,
            profile: self.profile.profile.clone(),
            generation,
        };
        match self.loader.as_ref() {
            Some(l) if l.try_submit(request) => {
                self.pending += 1;
                self.song_jobs.push_back((self.profile_gen, song));
                true
            }
            Some(_) => {
                self.log.log("song", "busy reason=queue_full".to_owned());
                false
            }
            None => {
                self.log.log("song", "busy reason=no_loader".to_owned());
                false
            }
        }
    }

    /// Loads the file at `path` on the loader thread (a drop, the dialog's
    /// answer; public for tests).
    pub fn open_path(&mut self, path: std::path::PathBuf) {
        let _ = self.submit(Job::Open(path));
    }

    /// Recompiles the loaded MIDI song on row `row` on the loader thread
    /// (the Track picker; public for tests). Nothing for the row already
    /// asked for or with no song.
    pub fn choose_track(&mut self, row: usize) {
        if let Some(s) = self.song.as_ref()
            && self.target_track != Some(row)
        {
            // The row is built with the settings last asked for (Story
            // 5.10: a track change keeps them).
            let mut song = s.clone();
            song.settings = self.target_settings;
            if self.submit(Job::Track {
                song: Box::new(song),
                row,
            }) {
                self.target_track = Some(row);
            }
        }
    }

    /// Applies one settings edit (Story 5.10 AC 4): the only path that
    /// changes transpose or tempo, so Epic 9's undo can record and invert
    /// it. Writes `song edit …` (the edit as applied: `from` the settings
    /// last asked for, `to` clamped) and recompiles on the loader thread;
    /// an edit that changes nothing is not one, and neither is one the
    /// loader's full queue dropped (review 2026-11-29).
    pub fn apply_edit(&mut self, edit: SongEdit) {
        let Some(s) = self.song.as_ref() else {
            return;
        };
        let Some((edit, next)) = edit.normalize(self.target_settings) else {
            return;
        };
        let job = Job::Settings {
            song: Box::new(s.clone()),
            settings: next,
            track: self.target_track,
        };
        if self.submit(job) {
            self.log.log("song", edit.line());
            self.target_settings = next;
        }
    }

    /// The settings last asked for (shown by the panel; Story 5.10).
    #[must_use]
    pub fn target_settings(&self) -> Settings {
        self.target_settings
    }

    /// The loader's results and the dialog's answer since the last frame
    /// (first pass only): each result writes its `song` line.
    fn song_drain(&mut self) {
        let mut any = false;
        while let Some(out) = self.loader.as_ref().and_then(Loader::try_take) {
            self.pending = self.pending.saturating_sub(1);
            any = true;
            // The loader answers in order: this is the oldest job's.
            let job_profile = self
                .song_jobs
                .pop_front()
                .map_or(self.profile_gen, |(g, _)| g);
            match out {
                Outcome::Opened { song, generation } => {
                    self.song_profile_gen = job_profile;
                    self.preview_stop(StopReason::Song);
                    self.cursor_taken();
                    self.log.log("song", song.opened_line());
                    let song_track = song.track;
                    self.roll_song = Some(RollSong::new(&song, &self.profile.profile));
                    self.song = Some(*song);
                    self.song_generation = generation;
                    // A new song: the banner and the end card about the
                    // old one close.
                    self.close_banner(CloseBy::Song);
                    self.close_end_card(endcard::CloseBy::Song);
                    // A new song: the view, the cursor and the settings
                    // start over (Story 5.10: Auto, 100 %).
                    self.roll_view = RollView::default();
                    self.cursor_us = 0;
                    self.target_settings = Settings::default();
                    self.target_track = song_track;
                    self.bpm_draft = None;
                }
                Outcome::Settings { song, generation } if generation == self.song_generation => {
                    self.song_profile_gen = job_profile;
                    self.preview_stop(StopReason::Settings);
                    self.cursor_taken();
                    self.log.log("song", song.settings_line());
                    let roll = RollSong::new(&song, &self.profile.profile);
                    // A tempo change keeps the cursor and the Roll's left
                    // edge on the same musical point (review 2026-11-29).
                    let old = self
                        .song
                        .as_ref()
                        .map_or(song::TEMPO_DEFAULT, |s| s.settings.tempo_pct);
                    let new = song.settings.tempo_pct;
                    if old != new {
                        self.cursor_us = song::rescale_us(self.cursor_us, old, new);
                        self.roll_view.start_us =
                            song::rescale_us(self.roll_view.start_us, old, new);
                        // The banner's time follows the cursor (Story 6.6
                        // review 1 L5): "stopped at" and "Resume from" agree.
                        if let Some(b) = self.banner.take() {
                            let kind = match &b.kind {
                                BannerKind::Play { at_us, .. } => {
                                    let at =
                                        song::rescale_us(*at_us, old, new).min(roll.duration_us);
                                    b.kind.at(at)
                                }
                                BannerKind::Import { .. } => b.kind,
                            };
                            self.banner = Some(Banner { seq: b.seq, kind });
                        }
                    }
                    self.cursor_us = self.cursor_us.min(roll.duration_us);
                    self.roll_song = Some(roll);
                    self.song = Some(*song);
                }
                Outcome::Settings { song, .. } => {
                    self.log
                        .log("song", format!("{} stale=1", song.settings_line()));
                }
                Outcome::Track { song, generation } if generation == self.song_generation => {
                    self.song_profile_gen = job_profile;
                    self.preview_stop(StopReason::Track);
                    self.cursor_taken();
                    self.log.log("song", song.track_line());
                    let roll = RollSong::new(&song, &self.profile.profile);
                    // A track change keeps the zoom; the start and the
                    // cursor are clamped by the Roll and here.
                    self.cursor_us = self.cursor_us.min(roll.duration_us);
                    self.roll_song = Some(roll);
                    self.song = Some(*song);
                }
                // The song was replaced while its track change ran.
                Outcome::Track { song, .. } => {
                    self.log
                        .log("song", format!("{} stale=1", song.track_line()));
                }
                Outcome::Failed { file, error } => {
                    self.log.log("song", song::error_line(&file, &error));
                    self.show_banner(BannerKind::Import {
                        text: song::banner_text(&file, &error),
                    });
                }
            }
        }
        if any {
            self.recompile_if_stale();
        }
        if let Some(Some(path)) = self.dialog.take() {
            self.open_path(path);
        }
    }

    /// Whether a preview can start now: a song is loaded, nothing plays
    /// on the Switch and no countdown runs (Story 6.1 D12, 6.4 D3).
    #[must_use]
    pub fn preview_allowed(&self) -> bool {
        self.song.is_some() && !self.busy()
    }

    /// A countdown runs or a play is not idle (Story 6.4 D3): STOP is live,
    /// the gamepad and the song panel are locked, Play and the preview are
    /// off.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.playback.active() || self.countdown.is_some()
    }

    /// The countdown on its way as (seq, numeral now), if any (Story 6.4;
    /// test hook, read only).
    #[must_use]
    pub fn countdown(&self) -> Option<(u64, u8)> {
        let c = self.countdown?;
        match c.phase(self.clock.now()) {
            CountdownPhase::Count { numeral, .. } => Some((c.seq, numeral)),
            CountdownPhase::Done => Some((c.seq, 0)),
        }
    }

    // ------------------------------------------------------------ play

    /// The app's playback state (Story 6.1; test hook, read only).
    #[must_use]
    pub fn playback(&self) -> Playback {
        self.playback
    }

    /// The loaded song is what the settings and the profile ask for: no
    /// load or recompile on its way (D8).
    fn song_current(&self) -> bool {
        self.song.as_ref().is_some_and(|s| {
            self.pending == 0
                && self.song_profile_gen == self.profile_gen
                && s.settings == self.target_settings
        })
    }

    /// Why Play cannot start now with `gate` (first match), `None` when it
    /// can (D8; the order of AC 2).
    fn play_refusal(&self, gate: &Gate) -> Option<Refused> {
        self.play_refusal_with(gate, self.busy())
    }

    /// [`App::play_refusal`] with `active` standing for "a play or a
    /// countdown is on its way" (the countdown's own drop check passes
    /// false, Story 6.4 D2).
    fn play_refusal_with(&self, gate: &Gate, active: bool) -> Option<Refused> {
        play::first_refusal(play::Facts {
            gate: gate.play,
            song: self.song.is_some(),
            // A typed BPM not yet committed is a recompile on its way
            // (review 2026-11-30: a shortcut in the focused field).
            current: self.song_current() && !self.bpm_draft_pending(),
            too_short: self.song.as_ref().map_or(0, Song::too_short_count),
            score_errors: self.song.as_ref().map_or(0, |s| s.score_errors),
            active,
            pad: self.pad.is_active(),
            // A STOP still to be resent would stop the new play (review
            // 2026-11-30: `WorkerCommand::Stop` carries no id).
            stop_pending: self.pad_stop_retry || self.play_stop_retry.is_some(),
        })
    }

    /// The BPM field holds a value other than the song's BPM (an edit not
    /// yet committed, Story 5.10 D6).
    fn bpm_draft_pending(&self) -> bool {
        match (self.bpm_draft, self.song.as_ref()) {
            (Some(d), Some(s)) => d.value.map(u32::from) != Some(s.bpm()),
            _ => false,
        }
    }

    /// Where Play from cursor starts now (Story 6.2 D3).
    fn play_cursor_start_us(&self) -> u64 {
        self.song
            .as_ref()
            .map_or(0, |s| song::play_start_us(s, self.cursor_us))
    }

    /// What Play from cursor and Play from start show with `gate` and
    /// `leds` (Story 6.2 D6, D7): the same state and disabled tooltip.
    fn play_buttons(&self, gate: &Gate, leds: &Leds) -> (PlayButton, PlayButton) {
        let refusal = self.play_refusal(gate);
        let too_short = self.song.as_ref().map_or(0, Song::too_short_count);
        let start_us = self.play_cursor_start_us();
        let b = |from| play::button(from, refusal, gate.play, leds, start_us, too_short);
        (b(PlayFrom::Cursor), b(PlayFrom::Start))
    }

    /// A Play request that passed the `stop` and `dialog` checks (Story 6.3
    /// D1): refused with its line when a guard blocks it; else played at
    /// once when "Don't ask again" is set (`confirm skipped`); else the
    /// readiness confirm opens (`confirm shown`) and nothing is sent until
    /// it is answered Play. 6.4's countdown and 6.6's Resume come in here:
    /// a Resume that is not refused closes its banner (`by=resume`).
    /// Returns false when refused.
    fn request_play(&mut self, from: PlayFrom, trigger: PlayTrigger) -> bool {
        let gate = self.gate();
        if let Some(r) = self.play_refusal(&gate) {
            self.log.log("play", play::refused_line(r, from, trigger));
            return false;
        }
        if matches!(trigger, PlayTrigger::Resume | PlayTrigger::Again) {
            // `begin_play`'s own check, before the banner or the end card
            // closes (Story 6.6 review 1 M1, Story 6.7 review 1 M1): a
            // Resume or a Play again refused for a slice that would drop a
            // note leaves the banner or the card up.
            let from_us = match from {
                PlayFrom::Cursor => self.play_cursor_start_us(),
                PlayFrom::Start => 0,
            };
            if self.slice_too_short(from_us) {
                self.log
                    .log("play", play::refused_line(Refused::TooShort, from, trigger));
                return false;
            }
        }
        if trigger == PlayTrigger::Resume {
            self.close_banner(CloseBy::Resume);
        }
        if self.settings_file.values.skip_ready_confirm {
            self.log
                .log("confirm", confirm::skipped_line(from, trigger));
            self.begin_play(from, trigger);
            return true;
        }
        self.confirm_seq += 1;
        let seq = self.confirm_seq;
        self.confirm = Some(PendingConfirm { seq, from, trigger });
        self.modals.request(confirm::readiness_dialog(seq));
        // A new area is drawn invisibly in egui's first pass (the sizing
        // pass): discarding this pass shows the dialog in this very frame,
        // as the firmware dialog (review 2026-12-01). The rerun pass gets no
        // input, and every first-pass-only action (the `confirm shown` line,
        // pad input, STOP) is not repeated there.
        self.ctx.request_discard("readiness confirm opens");
        self.log
            .log("confirm", confirm::shown_line(seq, from, trigger));
        true
    }

    /// The pending confirm's answer, if its dialog closed (Story 6.3 D3;
    /// only the pending request's id is read, E5-A4). Play: "Don't ask
    /// again" ticked is stored, then the Play runs through [`App::play`]
    /// (which re-checks the guards), unless STOP was asked for in this
    /// frame. Cancel and Esc play nothing and store nothing.
    fn confirm_answer(&mut self, stop_frame: bool) {
        let Some(p) = self.confirm else {
            return;
        };
        let Some((outcome, checked)) = self.modals.take_outcome_checked(confirm::dialog_id(p.seq))
        else {
            return;
        };
        self.confirm = None;
        // The checkbox counts only with a Play answer that is not refused
        // for a STOP of the same frame (D3, review 2026-12-01): `dont_ask`
        // is what is stored.
        let play = outcome == ModalOutcome::Primary && !stop_frame;
        let dont_ask = checked && play;
        self.log
            .log("confirm", confirm::answered_line(p.seq, outcome, dont_ask));
        if outcome != ModalOutcome::Primary {
            return;
        }
        if !play {
            self.log
                .log("play", play::refused_line(Refused::Stop, p.from, p.trigger));
            return;
        }
        if dont_ask {
            self.settings_file = self.settings_file.with_skip_ready_confirm(true);
            self.save_settings();
        }
        self.begin_play(p.from, p.trigger);
    }

    /// A confirmed Play (Story 6.4 D1): re-checks the guards (refused with
    /// its line); with `countdown_s = 0` plays at once (`countdown
    /// skipped`); else stops a preview and starts the countdown (`countdown
    /// start`). Nothing is sent to the worker until it runs out
    /// ([`App::countdown_drain`]).
    fn begin_play(&mut self, from: PlayFrom, trigger: PlayTrigger) {
        let gate = self.gate();
        if let Some(r) = self.play_refusal(&gate) {
            self.log.log("play", play::refused_line(r, from, trigger));
            return;
        }
        let from_us = match from {
            PlayFrom::Cursor => self.play_cursor_start_us(),
            PlayFrom::Start => 0,
        };
        // A slice from the cursor that would drop a note is refused now,
        // not after the countdown (review 2026-12-02).
        if self.slice_too_short(from_us) {
            self.log
                .log("play", play::refused_line(Refused::TooShort, from, trigger));
            return;
        }
        let seconds = self.settings_file.values.countdown_s;
        if seconds == 0 {
            self.log
                .log("countdown", countdown::skipped_line(from, trigger));
            self.play(from, trigger);
            return;
        }
        // The countdown starts the Play sequence: the preview stops now,
        // not under the ticks (AC 3).
        self.preview_stop(StopReason::Play);
        // A user stop of the preview (Listen, Space, ■) already on its way
        // must not move the cursor the countdown shows and plays from
        // (review 2026-12-02; the `Play` stop just asked keeps it anyway).
        if from == PlayFrom::Cursor {
            self.cursor_taken();
        }
        // A Play that starts closes a banner still up (Story 6.6 AC 9), and
        // the end card (Story 6.7).
        self.close_banner(CloseBy::Play);
        self.close_end_card(endcard::CloseBy::Play);
        self.countdown_seq += 1;
        let mut c = Countdown {
            seq: self.countdown_seq,
            from,
            trigger,
            seconds,
            from_us,
            started: self.clock.now(),
            ticked: None,
        };
        self.log.log("countdown", countdown::start_line(&c));
        // The first numeral ticks at once (review 2026-12-02: not a frame
        // later); the next ones in `countdown_drain`.
        let sound = self.countdown_tick();
        c.ticked = Some(seconds);
        self.log
            .log("countdown", countdown::tick_line(c.seq, seconds, sound));
        self.countdown = Some(c);
        self.ctx.request_repaint();
    }

    /// Play from cursor at `from_us` would compile a slice that drops a
    /// note (Story 6.2 review 2026-11-30): refused like the song's own
    /// too-short notes.
    fn slice_too_short(&self, from_us: u64) -> bool {
        from_us > 0
            && self.song.as_ref().is_some_and(|song| {
                song::from_cursor(song, from_us, &self.profile.profile)
                    .is_some_and(|c| !c.report.too_short.is_empty())
            })
    }

    /// The countdown's advance (Story 6.4 D2; first pass of `logic`, so a
    /// hidden window still ticks, cancels and starts on time, E4-A5): a
    /// dialog or a Play guard that turned blocking cancels it (the cause
    /// logged); a new numeral ticks; at the end the countdown is taken and
    /// the Play goes through [`App::play`]. Only the pending countdown (by
    /// seq) is ever advanced (E5-A4).
    fn countdown_drain(&mut self, ctx: &Context) {
        self.countdown_wake = None;
        let Some(c) = self.countdown else {
            return;
        };
        // The live gate without the countdown's own `playing` block (the
        // playback is idle while a countdown runs).
        let gate = self.gate_with(self.playback.active());
        let refusal = self.play_refusal_with(&gate, self.playback.active());
        let block = match (refusal, gate.play) {
            (Some(Refused::Blocked), Some(b)) => Some(b),
            _ => None,
        };
        let dialog = self.any_dialog_open() || self.dialog.is_open();
        if dialog || refusal.is_some() {
            match refusal.filter(|_| !dialog) {
                Some(r) => self.countdown_cancel(r.as_str(), block.map_or("-", |b| b.as_str())),
                // The block a dialog hid is still named (review 2 N3).
                None => self.countdown_cancel("dialog", block.map_or("-", |b| b.as_str())),
            }
            // Story 6.6 AC 4, 7: a link, console, bridge, firmware or worker
            // block shows the couldn't-start banner, the cursor at the
            // countdown's start; the user's own cancels stay log-only. A
            // dialog that opened by itself with such a block (the firmware
            // update dialog) shows it too (review 1 L6).
            if let Some(cause) = block.and_then(interruption::cause_of_block) {
                if c.from_us != self.cursor_us && self.song.is_some() {
                    self.set_cursor(c.from_us, "play");
                }
                self.show_banner(BannerKind::play(cause, false, c.from_us, None, Some(c.seq)));
            }
            return;
        }
        match c.phase(self.clock.now()) {
            CountdownPhase::Done => {
                self.countdown = None;
                self.log.log("countdown", countdown::done_line(c.seq));
                // From where the overlay said (review 2026-12-02).
                self.play_at(c.from, c.trigger, Some(c.from_us));
            }
            CountdownPhase::Count { numeral, next_in } => {
                if c.ticked != Some(numeral) {
                    let sound = self.countdown_tick();
                    self.countdown = Some(Countdown {
                        ticked: Some(numeral),
                        ..c
                    });
                    self.log
                        .log("countdown", countdown::tick_line(c.seq, numeral, sound));
                }
                self.countdown_wake = Some(next_in);
                ctx.request_repaint_after(next_in);
            }
        }
    }

    /// One wood-block tick through the audio thread at the preview volume
    /// (Story 6.4 D5), under a new id of the preview's counter (its events
    /// never match the preview's id). Never blocks; what became of it.
    fn countdown_tick(&mut self) -> &'static str {
        let volume = self.preview_volume();
        let Some(audio) = self.audio.as_ref() else {
            return "no_audio";
        };
        // A preview stop the audio queue refused is still to be resent: a
        // tick now would replace the preview without its stop (review
        // 2026-12-02).
        if self.stop_retry.is_some() {
            return "queue_full";
        }
        self.play_id += 1;
        if audio.try_tick(self.play_id, volume) {
            "queued"
        } else {
            "queue_full"
        }
    }

    /// Ends the pending countdown with its `cancelled` line; nothing was
    /// sent to the worker (Story 6.4 AC 5, 6).
    fn countdown_cancel(&mut self, reason: &str, detail: &str) {
        if let Some(c) = self.countdown.take() {
            self.log.log(
                "countdown",
                countdown::cancelled_line(c.seq, reason, detail),
            );
        }
    }

    /// Play from cursor or from start (Story 6.1 AC 1–3, 6.2 D1): re-checks
    /// the guards, builds the events (from the cursor: compiled from that
    /// offset, D3), stops a preview, then sends `WorkerCommand::Play` with
    /// the wire events and lead (an immutable copy, D9 of 6.1) under a new
    /// id; one `play requested` or `play refused` line.
    fn play(&mut self, from: PlayFrom, trigger: PlayTrigger) {
        self.play_at(from, trigger, None);
    }

    /// [`App::play`]; Play from cursor starts at `cursor_from` when given
    /// (the countdown's shown start, Story 6.4), else at the cursor now.
    fn play_at(&mut self, from: PlayFrom, trigger: PlayTrigger, cursor_from: Option<u64>) {
        let gate = self.gate();
        if let Some(r) = self.play_refusal(&gate) {
            self.log.log("play", play::refused_line(r, from, trigger));
            return;
        }
        let from_us = match from {
            PlayFrom::Cursor => cursor_from.unwrap_or_else(|| self.play_cursor_start_us()),
            PlayFrom::Start => 0,
        };
        let Some(song) = self.song.as_ref() else {
            return;
        };
        let sliced = (from_us > 0)
            .then(|| song::from_cursor(song, from_us, &self.profile.profile))
            .flatten();
        // `None` (nothing left to play after the cursor; `play_start_us`
        // rules it out): from the start.
        let from_us = if sliced.is_some() { from_us } else { 0 };
        // The recompile rounds onsets to frames from the new time 0, so a
        // gap can lose a frame; a note it would drop is never sent silently
        // (review 2026-11-30): refused like the song's own too-short notes.
        if self.slice_too_short(from_us) {
            self.log
                .log("play", play::refused_line(Refused::TooShort, from, trigger));
            return;
        }
        let timeline = sliced
            .as_ref()
            .map_or(&song.compiled.timeline, |c| &c.timeline);
        let events: Arc<[(u32, ocb_core::protocol::State)]> = timeline.wire().into();
        let lead_us = timeline.lead_us;
        // The live view's copy (Story 6.5 D3), with the notes.
        let timed: Arc<[ocb_core::pipeline::TimedState]> = timeline.events.clone().into();
        let offset_us = u64::from(ocb_core::pipeline::song_offset_us(&self.profile.profile));
        self.play_seq += 1;
        let id = self.play_seq;
        let n = events.len();
        let now = self.clock.now();
        let result = match self.link.as_ref() {
            None => CommandResult::NoWorker,
            Some(l) if l.health(now) == WorkerHealth::Ended => CommandResult::WorkerGone,
            Some(l) => match l.handle.commands.try_send(WorkerCommand::Play {
                id,
                events,
                lead_us,
            }) {
                Ok(()) => CommandResult::Queued,
                Err(TrySendError::Full(_)) => CommandResult::QueueFull,
                Err(TrySendError::Disconnected(_)) => CommandResult::WorkerGone,
            },
        };
        self.log.log(
            "play",
            play::requested_line(id, from, from_us, trigger, n, lead_us, result.as_str()),
        );
        if result == CommandResult::Queued {
            // A Play that starts closes a banner still up (Story 6.6 AC 9),
            // and the end card (Story 6.7).
            self.close_banner(CloseBy::Play);
            self.close_end_card(endcard::CloseBy::Play);
            // Only a Play on its way stops the preview (review 2026-11-30).
            self.preview_stop(StopReason::Play);
            // A preview stop already on its way must not move the cursor
            // after a play started from it (review 2026-11-30).
            if from == PlayFrom::Cursor {
                self.cursor_taken();
            }
            self.playback = Playback::Requested { id };
            self.play_run = Some(PlayRun {
                id,
                from,
                from_us,
                offset_us,
                events: timed,
                held_t: 0,
                lead_us,
            });
        }
    }

    /// The worker's news about the play (first pass of `logic`, so a hidden
    /// window still returns to idle; E4-A5): the state follows the
    /// snapshot by id; a gone worker ends it; a refused STOP is resent.
    fn play_drain(&mut self) {
        if let Some(source) = self.play_stop_retry {
            match self.send_stop() {
                CommandResult::QueueFull => {}
                result => {
                    self.play_stop_retry = None;
                    self.log.log(
                        "stop",
                        stop::requested_line(source, self.any_dialog_open(), result),
                    );
                    if result != CommandResult::Queued {
                        self.play_worker_gone();
                    }
                }
            }
        }
        let Some(id) = self.playback.id() else {
            return;
        };
        // The stop point is the time shown last (Story 6.6 AC 7): refreshed
        // first, so every end below (also a gone or stalled worker, review
        // 1 L3) gets it right with the window hidden (idempotent).
        let _ = self.live_t();
        if self.worker_health() == WorkerHealth::Ended {
            self.play_worker_gone();
            return;
        }
        // Story 6.6 AC 3 (6.1 L15): a worker that stopped publishing must
        // not keep the app busy. A best-effort STOP, then the play ends
        // here; the banner says why (not for a play the user stopped).
        // `Settling` keeps its own limit.
        if self.worker_health() == WorkerHealth::Stalled
            && matches!(
                self.playback,
                Playback::Requested { .. } | Playback::Playing { .. } | Playback::Stopping { .. }
            )
        {
            let show = !matches!(self.playback, Playback::Stopping { .. });
            if show {
                let result = self.send_stop();
                self.log.log(
                    "stop",
                    stop::requested_line(StopSource::Stall, self.any_dialog_open(), result),
                );
                // A full queue: resent from here once the worker reads
                // again (a STOP still to be resent keeps Play off).
                self.play_stop_retry =
                    (result == CommandResult::QueueFull).then_some(StopSource::Stall);
            }
            self.play_idle_with(
                Some(id),
                Some(play::stalled_line(id)),
                show.then_some(Cause::Worker),
                true,
                None,
            );
            return;
        }
        let snapshot = self.link_snapshot().map(|s| (s.play, s.phase));
        let now = self.clock.now();
        // Story 6.5 D7: the play settles until the session's STOP is ACKed
        // (or the port went, or the limit passed), then it is idle. Before
        // the snapshot check, so the limit holds without one (review
        // 2026-12-03). Every end of a play logs one `play settled` line
        // (H.48 triage): an end first seen after the ACK settled at once.
        let (end, waited, by) = if let Playback::Settling { .. } = self.playback {
            let Some((end, since)) = self.settle else {
                self.play_idle_with(None, None, None, false, None);
                return;
            };
            let waited = now.saturating_sub(since);
            let by = match snapshot.map(|(_, p)| p) {
                Some(ocb_core::link::Phase::Stopping) if waited < play::SETTLE_LIMIT => return,
                Some(ocb_core::link::Phase::Stopping) => SettledBy::Timeout,
                Some(ocb_core::link::Phase::Connected) => SettledBy::Ack,
                _ => SettledBy::Port,
            };
            (end, waited, by)
        } else {
            let Some((view, phase)) = snapshot else {
                return;
            };
            let (next, end) = self.playback.observe(&view);
            self.playback = next;
            let Some(end) = end else {
                return;
            };
            debug_assert_eq!(end.id, id);
            self.play_stop_retry = None;
            match phase {
                ocb_core::link::Phase::Stopping => {
                    self.playback = Playback::Settling { id };
                    self.settle = Some((end, now));
                    return;
                }
                ocb_core::link::Phase::Connected => (end, Duration::ZERO, SettledBy::Ack),
                _ => (end, Duration::ZERO, SettledBy::Port),
            }
        };
        self.log
            .log("play", play::settled_line(id, micros(waited), by));
        let cause = interruption::cause_of_end(&end.reason);
        let stopped = end.reason == ocb_services::stream::PlayEndReason::Stopped;
        self.play_idle_with(
            Some(id),
            Some(play::idle_line(&end)),
            cause,
            stopped,
            Some(&end),
        );
    }

    /// The play is over for the app (Story 6.5, 6.6 D6): its `idle` line
    /// (`line`), the live run dropped; for a banner `cause` or a user's
    /// STOP (`stopped`) the cursor moves to the resume point
    /// (`song::resume_point`); then the banner for `cause`, naming the
    /// play `id` (the caller's: `observe` may have set the state idle).
    fn play_idle_with(
        &mut self,
        id: Option<u64>,
        line: Option<String>,
        cause: Option<Cause>,
        stopped: bool,
        end: Option<&ocb_services::stream::PlayEnd>,
    ) {
        let run = self.play_run.take();
        self.playback = Playback::Idle;
        self.settle = None;
        if let Some(line) = line {
            self.log.log("play", line);
        }
        // Story 6.7: a `Done` naming the app's run shows the end card,
        // after `play idle` (E5-A4: a stale id shows none).
        if let (Some(end), Some(run)) = (end, run.as_ref())
            && endcard::shows_card(
                end.reason == ocb_services::stream::PlayEndReason::Done,
                end.id,
                run.id,
                id,
            )
        {
            self.show_end_card(run, end.elapsed_us);
        }
        let end_us = self.song_end_us();
        let point = run
            .as_ref()
            .filter(|_| cause.is_some() || stopped)
            .and_then(|run| {
                let song = self.song.as_ref()?;
                let started = run.held_t > 0;
                let stop_us = if started {
                    live::song_us(run, run.held_t, end_us)
                } else {
                    run.from_us
                };
                Some((song::resume_point(song, run.from_us, stop_us), started))
            });
        if let Some((at, _)) = point
            && at != self.cursor_us
        {
            self.set_cursor(at, "play");
        }
        if let Some(cause) = cause {
            let (at, started) = point.unwrap_or((self.cursor_us, false));
            self.show_banner(BannerKind::play(cause, started, at, id, None));
        }
    }

    /// The play's timeline time for this frame (Story 6.5 D3; E5-A4): only
    /// the stamp of the snapshot's active play with the run's id moves it,
    /// and only while playing; otherwise the last time shown is held.
    fn live_t(&mut self) -> Option<u64> {
        let now = self.clock.now();
        let (snap, since) = self
            .link
            .as_ref()
            .and_then(|l| {
                l.snapshot
                    .as_ref()
                    .map(|s| (Arc::clone(s), l.last_snapshot_at))
            })
            .unzip();
        let playing = matches!(self.playback, Playback::Playing { .. });
        let run = self.play_run.as_mut()?;
        if playing
            && let (Some(snap), Some(since)) = (snap, since)
            && let Some(a) = snap.play.active.filter(|a| a.id == run.id)
            && a.clock.is_some()
        {
            // Never backwards within a play (review 2026-12-03): a STATUS
            // that arrived late would resync the extrapolated time back.
            let t = live::timeline_now(a.clock, snap.now_us, micros(now.saturating_sub(since)));
            run.held_t = run.held_t.max(t);
        }
        Some(run.held_t)
    }

    /// The play as (id, timeline µs, song µs, the timeline's state at that
    /// time), while a play is not idle (Story 6.5; test hook, read only:
    /// the time last computed by a frame; the panel itself is neutral once
    /// STOP is asked for).
    #[must_use]
    pub fn play_view(&self) -> Option<(u64, u64, u64, ocb_core::protocol::State)> {
        let run = self.play_run.as_ref()?;
        let t = run.held_t;
        Some((
            run.id,
            t,
            live::song_us(run, t, self.song_end_us()),
            live::state_at(&run.events, t),
        ))
    }

    /// The worker cannot answer: the play is over for the app; the banner
    /// says why unless the user had stopped it (Story 6.6 AC 3). A play
    /// settling already has its real end (review 1 M2): that end is
    /// applied (its `settled` and `idle` lines, its banner, its cursor
    /// rule: a `Done` leaves the cursor).
    fn play_worker_gone(&mut self) {
        let Some(id) = self.playback.id() else {
            return;
        };
        self.play_stop_retry = None;
        if let Some((end, since)) = self.settle {
            let waited = self.clock.now().saturating_sub(since);
            self.log.log(
                "play",
                play::settled_line(id, micros(waited), SettledBy::Worker),
            );
            let cause = interruption::cause_of_end(&end.reason);
            let stopped = end.reason == ocb_services::stream::PlayEndReason::Stopped;
            self.play_idle_with(
                Some(id),
                Some(play::idle_line(&end)),
                cause,
                stopped,
                Some(&end),
            );
            return;
        }
        // `Stopping`: the user's STOP; else the worker is the cause.
        let show = matches!(
            self.playback,
            Playback::Requested { .. } | Playback::Playing { .. }
        );
        self.play_idle_with(
            Some(id),
            Some(play::worker_gone_line(id)),
            show.then_some(Cause::Worker),
            true,
            None,
        );
    }

    /// The preview's state (Story 5.11).
    #[must_use]
    pub fn preview(&self) -> Preview {
        self.preview
    }

    /// The audio failure shown in the header, if any.
    #[must_use]
    pub fn audio_error(&self) -> Option<&str> {
        self.audio_error.as_deref()
    }

    /// The playhead while the preview plays (and while a stop is on its
    /// way, so the time does not jump back): the audio clock, within the
    /// song; `None` otherwise.
    #[must_use]
    pub fn preview_position_us(&self) -> Option<u64> {
        let shown = match self.preview {
            Preview::Playing { .. } => true,
            Preview::Stopping { was_playing, .. } => was_playing,
            Preview::Idle | Preview::Starting { .. } => false,
        };
        if !shown {
            return None;
        }
        let at = self.audio.as_ref().map_or(0, AudioHandle::position_us);
        let end = self.roll_song.as_ref().map_or(u64::MAX, |r| r.duration_us);
        Some(at.min(end))
    }

    /// The song's length on the Roll.
    fn song_end_us(&self) -> u64 {
        self.roll_song.as_ref().map_or(u64::MAX, |r| r.duration_us)
    }

    /// Starts the preview from the cursor (AC 1) when it is idle; from the
    /// start when the cursor is at the end (review 2026-11-29).
    fn preview_start(&mut self, trigger: Trigger) {
        if !self.preview_allowed() || self.preview != Preview::Idle {
            return;
        }
        let Some(song) = self.song.as_ref() else {
            return;
        };
        let tones = ocb_core::preview::tones(&song.compiled.timeline, &self.profile.profile);
        let from_us = if self.cursor_us >= self.song_end_us() {
            0
        } else {
            self.cursor_us
        };
        let Some(audio) = self.audio.as_ref() else {
            // No audio thread: said, never silent (AC 5).
            let reason = "no audio thread";
            self.log
                .log("preview", format!("device error reason={reason}"));
            self.audio_error = Some(reason.to_owned());
            return;
        };
        self.play_id += 1;
        let id = self.play_id;
        if audio.try_play(id, tones, from_us, self.preview_volume()) {
            self.preview = Preview::Starting {
                id,
                from_us,
                trigger,
            };
        } else {
            self.log.log("preview", "refused reason=queue_full");
        }
    }

    /// Stops a starting or playing preview; the `preview end` line and the
    /// cursor rule follow when the thread reports the position (D5). A
    /// refused stop is retried every frame.
    fn preview_stop(&mut self, reason: StopReason) {
        self.preview_stop_then(reason, false);
    }

    fn preview_stop_then(&mut self, reason: StopReason, restart: bool) {
        let (id, was_playing) = match self.preview {
            Preview::Starting { id, .. } => (id, false),
            Preview::Playing { id, .. } => (id, true),
            Preview::Idle | Preview::Stopping { .. } => return,
        };
        if self.audio.as_ref().is_some_and(AudioHandle::try_stop) {
            self.preview = Preview::Stopping {
                id,
                reason,
                keep_cursor: !reason.by_user(),
                restart,
                was_playing,
            };
            self.stop_retry = None;
        } else {
            self.stop_retry = Some((reason, restart));
        }
    }

    /// Listen and Space: stop while starting or playing, start when idle;
    /// nothing while a stop is on its way (the next press then continues
    /// from the stop point, D5).
    fn preview_toggle(&mut self, trigger: Trigger, reason: StopReason) {
        if self.preview.active() {
            self.preview_stop(reason);
        } else {
            self.preview_start(trigger);
        }
    }

    /// Something else took the cursor (a ruler click, a new song, a track
    /// or settings result): a stop on its way leaves the cursor alone.
    fn cursor_taken(&mut self) {
        if let Preview::Stopping { keep_cursor, .. } = &mut self.preview {
            *keep_cursor = true;
        }
    }

    /// The end of a play `id` the app asked to stop: the end line, the
    /// cursor rule, then the restart if one was asked for.
    fn stop_done(&mut self, at_us: u64) {
        let Preview::Stopping {
            reason,
            keep_cursor,
            restart,
            ..
        } = self.preview
        else {
            return;
        };
        self.log
            .log("preview", preview::stop_line(at_us, reason.name()));
        self.preview = Preview::Idle;
        if !keep_cursor {
            let end = self.song_end_us();
            self.set_cursor(at_us.min(end), "preview");
        }
        if restart {
            self.preview_start(Trigger::Ruler);
        }
    }

    /// The id of the play the state is about.
    fn preview_id(&self) -> Option<u64> {
        match self.preview {
            Preview::Idle => None,
            Preview::Starting { id, .. }
            | Preview::Playing { id, .. }
            | Preview::Stopping { id, .. } => Some(id),
        }
    }

    /// The audio thread's news since the last frame (first pass of
    /// `logic`, so a hidden window still ends or fails a preview). Events
    /// for an older play than the current one are only logged.
    fn audio_drain(&mut self) {
        if let Some((reason, restart)) = self.stop_retry.take() {
            self.preview_stop_then(reason, restart);
        }
        if self.volume_retry {
            self.send_volume();
        }
        while let Some(e) = self.audio.as_ref().and_then(AudioHandle::try_take) {
            let current = self.preview_id();
            match e {
                AudioEvent::Opened { rate } => {
                    self.log.log("preview", format!("device open rate={rate}"));
                    self.audio_error = None;
                }
                AudioEvent::Started { id, from_us } => {
                    if let Preview::Starting {
                        id: want, trigger, ..
                    } = self.preview
                        && want == id
                    {
                        self.preview = Preview::Playing {
                            id,
                            from_us,
                            trigger,
                        };
                        self.audio_error = None;
                        self.log
                            .log("preview", preview::start_line(from_us, trigger));
                    }
                }
                AudioEvent::Stopped { id, at_us } if current == Some(id) => self.stop_done(at_us),
                AudioEvent::Ended { id, at_us } if current == Some(id) => match self.preview {
                    // The cursor never moves while the preview plays, so the
                    // end leaves it at the start point and Space replays
                    // the passage (D5).
                    Preview::Playing { .. } => {
                        self.log.log("preview", preview::stop_line(at_us, "ended"));
                        self.preview = Preview::Idle;
                    }
                    Preview::Stopping { .. } => self.stop_done(at_us),
                    Preview::Idle | Preview::Starting { .. } => {}
                },
                AudioEvent::Stopped { .. } | AudioEvent::Ended { .. } => {}
                AudioEvent::Failed { reason, play } => {
                    self.log
                        .log("preview", format!("device error reason={reason}"));
                    if let Some((id, at)) = play
                        && current == Some(id)
                    {
                        self.log.log("preview", preview::stop_line(at, "error"));
                        self.preview = Preview::Idle;
                    }
                    self.audio_error = Some(reason);
                }
                AudioEvent::Reopened => {
                    self.log.log("preview", "device reopened");
                    self.audio_error = None;
                }
                AudioEvent::Note { text } => {
                    self.log.log("preview", format!("device note text={text}"));
                }
            }
        }
    }

    /// The shared cursor (Story 5.8 AC 4), song µs.
    #[must_use]
    pub fn cursor_us(&self) -> u64 {
        self.cursor_us
    }

    /// The Roll's view (Story 5.8 D6).
    #[must_use]
    pub fn roll_view(&self) -> RollView {
        self.roll_view
    }

    /// Sets the shared cursor and writes `song cursor us=<n> source=<s>`.
    fn set_cursor(&mut self, us: u64, source: &str) {
        if source != "preview" {
            self.cursor_taken();
        }
        self.cursor_us = us;
        self.log
            .log("song", format!("cursor us={us} source={source}"));
    }

    /// Opens the file dialog (Open…, the pill, Cmd/Ctrl+O), unless one is
    /// open or a modal dialog is up.
    fn open_dialog(&mut self, frame: &eframe::Frame) {
        if self.any_dialog_open() {
            return;
        }
        let waker = repaint_waker(&self.ctx);
        let _ = self.dialog.open(self.picker.as_mut(), frame, waker);
    }

    /// This app on a given profile resolution (Story 5.1 AC 10): writes its
    /// `profile` lines (refused and ignored files, then `loaded`) to the
    /// app's log. Call after [`App::led_log`] in tests.
    #[must_use]
    pub fn profile(mut self, resolved: Resolved) -> Self {
        for line in profiles::log_lines(&resolved) {
            self.log.log("profile", line);
        }
        self.profile = resolved;
        self.refresh_profile_view();
        self
    }

    /// The mapping profile in use (validated, AD-17).
    #[must_use]
    pub fn mapping_profile(&self) -> &Profile {
        &self.profile.profile
    }

    /// Where the profile in use came from.
    #[must_use]
    pub fn profile_source(&self) -> &Source {
        &self.profile.source
    }

    /// This app on another UI clock (tests: a clock moved by hand). The
    /// link's "last snapshot" time restarts at the new clock's now.
    #[must_use]
    pub fn ui_clock(mut self, clock: UiClock) -> Self {
        self.clock = Clock(clock);
        let now = self.clock.now();
        if let Some(l) = self.link.as_mut() {
            l.last_snapshot_at = now;
        }
        self
    }

    /// This app writing its own log lines to `log` (tests: a memory sink):
    /// the `led` lines (Story 4.5), the `gate` and `dialog` lines (Story
    /// 4.6). The name is Story 4.5's; it now covers all three.
    #[must_use]
    pub fn led_log(mut self, log: LogHandle) -> Self {
        self.led_tracker = LedTracker::new(log.clone());
        self.gate_tracker = GateTracker::new(log.clone());
        self.log = log;
        self
    }

    /// What blocks the gamepad and Play now (Story 4.6, 4.8): the worker,
    /// the three LEDs and a required firmware update.
    #[must_use]
    pub fn gate(&self) -> Gate {
        self.gate_with(self.busy())
    }

    /// The gate with `busy` standing for "a play or a countdown is on its
    /// way" (Story 6.4 D3).
    fn gate_with(&self, busy: bool) -> Gate {
        let mut g = gating::evaluate(self.link_snapshot().map(AsRef::as_ref), &self.leds());
        // Story 6.1 D10: a play blocks both, after every link reason (Story
        // 6.4: a countdown too).
        if busy {
            g.gamepad.get_or_insert(gating::Block::Playing);
            g.play.get_or_insert(gating::Block::Playing);
        }
        g
    }

    /// The three LEDs now (Story 4.5): the latest snapshot, the UI clock's
    /// time since it arrived and the worker's health.
    #[must_use]
    pub fn leds(&self) -> Leds {
        let now = self.clock.now();
        let snapshot = self.link.as_ref().and_then(|l| l.snapshot.as_deref());
        let since = self
            .link
            .as_ref()
            .filter(|l| l.snapshot.is_some())
            .map_or(0, |l| micros(now.saturating_sub(l.last_snapshot_at)));
        leds::evaluate(snapshot, since, self.worker_health())
    }

    /// When the next frame must run with no news from the worker: the LEDs'
    /// next timed change, or the moment a silent worker counts as stalled
    /// ([`WORKER_STALL_AFTER`] after the last snapshot, while it runs), the
    /// earlier of the two (Story 4.5 AC 6, 8).
    fn repaint_after(&self, leds: &Leds) -> Option<Duration> {
        let led = leds.next_change_in_us.map(Duration::from_micros);
        let stall = self
            .link
            .as_ref()
            .filter(|_| self.worker_health() == WorkerHealth::Running)
            .map(|l| {
                let since = self.clock.now().saturating_sub(l.last_snapshot_at);
                // Stalled is `>=`: the frame at the deadline sees it.
                WORKER_STALL_AFTER
                    .saturating_sub(since)
                    .max(Duration::from_micros(1))
            });
        match (led, stall) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// The delay the last main-screen frame passed to
    /// `Context::request_repaint_after`: the LEDs' next timed change or the
    /// worker's stall deadline, whichever is first (`None`: neither).
    #[must_use]
    pub fn last_repaint_after(&self) -> Option<Duration> {
        self.last_repaint_after
    }

    /// Same as [`App::new`], in smoke mode.
    #[must_use]
    pub fn with_smoke(cc: &eframe::CreationContext<'_>, mode: Mode, smoke: Smoke) -> Self {
        Self::new(cc, mode).smoke_mode(smoke)
    }

    /// This app in smoke mode.
    #[must_use]
    pub fn smoke_mode(mut self, smoke: Smoke) -> Self {
        self.smoke = Some(smoke);
        self
    }

    /// The latest worker snapshot received.
    #[must_use]
    pub fn link_snapshot(&self) -> Option<&Arc<LinkSnapshot>> {
        self.link.as_ref().and_then(|l| l.snapshot.as_ref())
    }

    /// Whether the worker is alive (Story 4.5 shows a dead or stuck worker
    /// instead of a frozen "connected").
    #[must_use]
    pub fn worker_health(&self) -> WorkerHealth {
        let now = self.clock.now();
        self.link
            .as_ref()
            .map_or(WorkerHealth::NotStarted, |l| l.health(now))
    }

    /// The last [`EVENTS_KEPT`] worker events, oldest first.
    #[must_use]
    pub fn link_events(&self) -> Option<&VecDeque<TimedEvent>> {
        self.link.as_ref().map(|l| &l.events)
    }

    /// Ends the worker with a bounded wait (what `on_exit` does). Returns
    /// whether the thread ended.
    pub fn shut_down_link(&mut self) -> bool {
        self.link.as_mut().is_none_or(Link::shut_down)
    }

    /// Requests STOP (Story 4.7, AD-16): `WorkerCommand::Stop` with
    /// `try_send`, never waiting, and one `stop requested` line saying what
    /// became of it (also returned). Harmless without a worker. Epic 6's countdown and Play
    /// reuse it.
    pub fn request_stop(&mut self, source: StopSource) -> CommandResult {
        // "Esc stops at any time": the preview too (Story 5.11 D5), and a
        // countdown never reaches its START (Story 6.4 AC 5).
        self.countdown_cancel("stop", source.as_str());
        self.preview_stop(StopReason::Stop);
        let result = self.send_stop();
        self.log.log(
            "stop",
            stop::requested_line(source, self.any_dialog_open(), result),
        );
        // A play waits for the worker's end of its id (Story 6.1 D13).
        if let Playback::Requested { id } | Playback::Playing { id } = self.playback {
            self.playback = Playback::Stopping { id };
        }
        if self.playback.active() {
            match result {
                CommandResult::Queued => {}
                CommandResult::QueueFull => self.play_stop_retry = Some(source),
                CommandResult::NoWorker | CommandResult::WorkerGone => self.play_worker_gone(),
            }
        }
        result
    }

    /// `WorkerCommand::Stop` with `try_send`, no line.
    fn send_stop(&self) -> CommandResult {
        let now = self.clock.now();
        match self.link.as_ref() {
            None => CommandResult::NoWorker,
            Some(l) if l.health(now) == WorkerHealth::Ended => CommandResult::WorkerGone,
            Some(l) => match l.handle.commands.try_send(WorkerCommand::Stop) {
                Ok(()) => CommandResult::Queued,
                Err(TrySendError::Full(_)) => CommandResult::QueueFull,
                Err(TrySendError::Disconnected(_)) => CommandResult::WorkerGone,
            },
        }
    }

    /// The delay the last main-screen first pass passed to
    /// `request_repaint_after` for the pad (a tap's release, a resend), if
    /// any (test hook).
    #[must_use]
    pub fn last_pad_wake(&self) -> Option<Duration> {
        self.last_pad_wake
    }

    /// The virtual gamepad's model (test hook, read only).
    #[must_use]
    pub fn pad(&self) -> &Pad {
        &self.pad
    }

    /// Whether the gamepad panel had keyboard focus at the end of the last
    /// first pass (Story 4.9; test hook, read only).
    #[must_use]
    pub fn panel_focused(&self) -> bool {
        self.panel_focused
    }

    /// The UI clock in µs (the pad's time base).
    fn now_us(&self) -> u64 {
        micros(self.clock.now())
    }

    /// The gamepad's input part of a main-screen frame, first pass only
    /// (Story 4.8 AC 4–9, 16, 17; Story 4.9 AC 1, 2, 5–9), after STOP was
    /// requested for the frame (so a `stop requested` line precedes every
    /// `pad` line of the frame; `stop` is what became of that STOP): the
    /// STOP release, the panel's focus (gain, keep, lock fallback, loss),
    /// the gate, the pointer, the keys, the focus lock filter and the
    /// layout switch. A press in a STOP or blur frame is spent, not applied.
    fn pad_input(
        &mut self,
        ctx: &Context,
        input: &PadInput,
        stop: Option<CommandResult>,
        gate: &Gate,
    ) {
        let now = self.now_us();
        let stopped = stop.is_some();
        let blur_frame = std::mem::take(&mut self.blur_frame);
        self.apply_panel_surrender(ctx);
        // STOP this frame (rule 8b, AC 16): STOP releases; the frame's press
        // is ignored and spent. A STOP the worker did not take (its queue
        // full) is retried until it is: the queued states may still hold an
        // input (review 2026-11-27).
        if let Some(result) = stop {
            if self.pad.is_active() && result == CommandResult::QueueFull {
                self.pad_stop_retry = true;
            }
            self.pad.release_all(Release::Stop);
        }
        if (stopped || blur_frame) && input.press.is_some() {
            self.pad.spend_press();
        }
        let ignore_new = stopped || blur_frame;
        self.panel_focus(ctx, input, stopped, ignore_new);
        // The pointer is up: a hold ends (also when the release happened
        // where the pad did not see it).
        let pointer_up = |pad: &mut Pad| {
            if input.released || !input.primary_down {
                pad.pointer_up(now);
            }
        };
        match gate.gamepad {
            Some(block) => {
                // Rule 8c: the gate turned blocked while the controller may
                // apply an input (a key hold counts): STOP (NEUTRAL could be
                // refused).
                if self.pad.is_active() && !stopped {
                    self.pad.release_all(Release::Gate);
                    if self.request_stop(StopSource::Gamepad) == CommandResult::QueueFull {
                        self.pad_stop_retry = true;
                    }
                }
                if !ignore_new {
                    let ignored = input.press.or(input.tap.map(Target::Control));
                    if let Some(t) = ignored {
                        self.pad.ignored(t, block.as_str());
                    }
                }
                pointer_up(&mut self.pad);
            }
            None => {
                // The gate is open: press, drag, taps, release.
                let full = theme::components::gamepad_stick::FULL_DEFLECTION;
                if !ignore_new {
                    match input.press {
                        Some(Target::Control(c)) => self.pad.press(c, now),
                        Some(Target::Stick(s)) => self.pad.stick_start(s, input.press_offset, full),
                        None => {}
                    }
                    if let Some(c) = input.tap {
                        self.pad.tap(c, now);
                    }
                }
                if let Some(o) = input.drag_offset {
                    self.pad.stick_drag(o, full);
                }
                pointer_up(&mut self.pad);
            }
        }
        // The keys (Story 4.9 AC 4–8): only with the panel focused at the
        // end of the previous first pass and now (D6), never in a STOP or
        // blur frame. OS repeats press nothing; Cmd/Ctrl presses are left
        // in the input; a gated press writes `pad ignored … key=`.
        // Review 2026-11-28: the mapped keys are consumed in every frame
        // the panel has focus (the focus-gain frame and a Shift/Alt+Esc
        // STOP frame too) and applied only under that condition; a key-up
        // is always honoured (idempotent with `logic`'s, `pad_background_keys`).
        let focused_now = ctx.memory(|m| m.has_focus(panel_id()));
        if focused_now {
            let apply = self.panel_focused && !ignore_new;
            for e in keyboard::pad_keys(ctx) {
                if !e.pressed {
                    self.pad.key_up(e.key, now);
                } else if !apply || e.repeat || e.command {
                } else if let Some(block) = gate.gamepad {
                    self.pad.ignored_key(e.key, block.as_str());
                } else {
                    self.pad.key_down(e.key, now);
                }
            }
        }
        // The lock (AC 2, D11): set last, after any `request_focus` of the
        // frame (which resets the filter); egui accepts it from the panel's
        // second frame of focus.
        if focused_now {
            keyboard::lock_focus(ctx, panel_id());
        }
        // The compact grid has no sticks: a drag ends at the switch (AC 9).
        if input.variant == Variant::Compact && self.pad.dragging().is_some() {
            self.pad.end_drag_for_layout();
        }
        self.panel_focused = focused_now;
    }

    /// The panel's keyboard focus for the frame (Story 4.9 AC 1, 2): keeps
    /// it through a press or release on the panel (egui surrenders a
    /// focused widget that is not hovered at a click, and the controls lie
    /// above the panel: D11), gives it on a press that reached the panel,
    /// pulls it back when a Tab or arrow took it in the panel's first
    /// frame of focus (D12), and writes `keys=on`/`keys=off`; a loss
    /// releases what the pad holds (`focus_lost`, rule a′) unless STOP
    /// already did.
    fn panel_focus(&mut self, ctx: &Context, input: &PadInput, stopped: bool, ignore_new: bool) {
        let pid = panel_id();
        let was = self.panel_focused;
        let keyboard::FocusKeys {
            esc_plain,
            lock: lock_event,
            tab: tab_event,
            accesskit_focus,
        } = keyboard::focus_scan(ctx);
        let any_press = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_click());
        let dialog = self.any_dialog_open();
        // A press of any button that reached the panel gives it focus (only
        // the primary button presses a control); the release of such a
        // press keeps the focus it has (D11), it never gives it (review
        // 2026-11-28: a right or middle click inside the panel keeps it).
        let released = input.any_released || !input.any_down;
        let pressed_on_panel = input.panel_press && !ignore_new;
        let on_panel = pressed_on_panel || (was && self.panel_pointer_down && released);
        if pressed_on_panel && input.any_down {
            self.panel_pointer_down = true;
        } else if released {
            self.panel_pointer_down = false;
        }
        let mut focused = ctx.memory(|m| m.has_focus(pid));
        // An open dialog takes the keys (review 2026-11-28): also one whose
        // primary button is disabled (it never takes focus) and one opened
        // in this frame (`Modals::show` runs after the pad).
        if dialog && focused {
            ctx.memory_mut(|m| m.surrender_focus(pid));
            focused = false;
        }
        if !dialog && !ignore_new {
            if on_panel {
                ctx.memory_mut(|m| m.request_focus(pid));
                focused = true;
            } else if was
                && !focused
                && !esc_plain
                && !any_press
                && !accesskit_focus
                && (lock_event || self.lock_event_last_frame)
            {
                // The lock's first-frame fallback (AC 2): no line.
                ctx.memory_mut(|m| m.request_focus(pid));
                focused = true;
            }
        }
        if was && !focused {
            let reason = if stopped && esc_plain {
                KeysOff::Esc
            } else if dialog {
                KeysOff::Dialog
            } else {
                KeysOff::Elsewhere
            };
            self.pad.keys_off(reason);
            if !stopped {
                self.pad.release_all(Release::FocusLost);
            }
        } else if !was && focused {
            let source = if pressed_on_panel {
                KeysOn::Click
            } else if tab_event || self.tab_last_frame {
                KeysOn::Tab
            } else {
                KeysOn::Other
            };
            self.pad.keys_on(source);
            // The next frame sets the lock filter without waiting for input.
            ctx.request_repaint();
        }
        self.lock_event_last_frame = focused && lock_event && !accesskit_focus;
        self.tab_last_frame = tab_event;
    }

    /// Surrenders the panel's focus after a window blur (D4).
    fn apply_panel_surrender(&mut self, ctx: &Context) {
        if std::mem::take(&mut self.panel_surrender_pending) {
            ctx.memory_mut(|m| m.surrender_focus(panel_id()));
        }
    }

    /// The gamepad's part that runs in every frame, also when eframe runs
    /// `logic` only (a minimized or occluded window gets no `ui` call):
    /// blur (a `WindowFocused(false)` event, the focus flag falling, or the
    /// window not visible) releases everything (rule 8a); then the
    /// controller mode (rule 8d), the tap timer, a pending STOP retry and
    /// the one `SetState` (its `pad` lines written first, AC 17). Returns
    /// when the pad needs the next frame with no input. Public so a test
    /// can drive a frame in which `ui` does not run.
    pub fn pad_background(
        &mut self,
        focused: bool,
        visible: bool,
        blur_event: bool,
    ) -> Option<Duration> {
        self.pad_background_keys(focused, visible, blur_event, &[])
    }

    /// [`App::pad_background`] with the frame's key releases (review
    /// 2026-11-28): eframe may run `logic` only and drop the window's events
    /// for `ui` (a redraw overdue, a hidden window), so a key-up read there
    /// ends its hold here; idempotent with `ui`'s path (a key not held, or
    /// already waiting for its tap minimum, is ignored).
    pub fn pad_background_keys(
        &mut self,
        focused: bool,
        visible: bool,
        blur_event: bool,
        key_ups: &[PadKey],
    ) -> Option<Duration> {
        let now = self.now_us();
        for k in key_ups {
            self.pad.key_up(*k, now);
        }
        let active = focused && visible && !blur_event;
        if blur_event || (self.focused && !active) {
            self.pad.release_all(Release::WindowBlur);
            self.blur_frame = true;
            // The panel's focus goes with the window's (Story 4.9 D4): the
            // keys stay off until the panel is clicked again.
            if self.panel_focused {
                self.pad.keys_off(KeysOff::WindowBlur);
                self.panel_focused = false;
                self.panel_surrender_pending = true;
            }
            self.panel_pointer_down = false;
        }
        self.focused = active;
        self.pad_flush()
    }

    /// Rule 8d, the tap timer, the STOP retry and the send (idempotent: a
    /// second call in a frame sends nothing new).
    fn pad_flush(&mut self) -> Option<Duration> {
        let now = self.now_us();
        let status = self
            .link_snapshot()
            .and_then(|s| s.status.map(|(v, rx)| (v.mode, rx)));
        self.pad
            .observe_mode(status.map(|s| s.0), status.map(|s| s.1));
        self.pad.tick(now);
        if self.pad_stop_retry {
            match self.send_stop() {
                CommandResult::QueueFull => {}
                result => {
                    self.pad_stop_retry = false;
                    self.log.log(
                        "stop",
                        stop::requested_line(StopSource::Gamepad, self.any_dialog_open(), result),
                    );
                }
            }
        }
        let send = self.pad.take_send();
        for line in self.pad.take_lines() {
            self.log.log("pad", line);
        }
        if let Some(state) = send {
            let result = match self.link.as_ref() {
                None => Err(CommandResult::NoWorker),
                Some(l) if l.health(self.clock.now()) == WorkerHealth::Ended => {
                    Err(CommandResult::WorkerGone)
                }
                Some(l) => match l.handle.commands.try_send(WorkerCommand::SetState(state)) {
                    Ok(()) => Ok(()),
                    Err(TrySendError::Full(_)) => Err(CommandResult::QueueFull),
                    Err(TrySendError::Disconnected(_)) => Err(CommandResult::WorkerGone),
                },
            };
            self.pad.sent(result.map_err(CommandResult::as_str));
            for line in self.pad.take_lines() {
                self.log.log("pad", line);
            }
        }
        let retry = self
            .pad_stop_retry
            .then(|| now.saturating_add(gamepad::RESEND_AFTER_US));
        let wake = match (self.pad.next_wake_us(now), retry) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        wake.map(|t| Duration::from_micros(t.saturating_sub(now).max(1)))
    }

    /// The dialog host, for screens and tests to request dialogs.
    pub fn modals_mut(&mut self) -> &mut Modals {
        &mut self.modals
    }

    /// The dialog host.
    #[must_use]
    pub fn modals(&self) -> &Modals {
        &self.modals
    }

    /// The smoke state, if this is a smoke run.
    #[must_use]
    pub fn smoke(&self) -> Option<&Smoke> {
        self.smoke.as_ref()
    }

    fn smoke_frame(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let scans = self
            .link
            .as_ref()
            .and_then(|l| l.snapshot.as_ref())
            .map(|s| s.scans);
        let Some(smoke) = self.smoke.as_mut() else {
            return;
        };
        // Completed frames, not passes: an egui discard (e.g. a new Grid)
        // runs a second pass in the same frame (review finding 6).
        let completed = ctx.cumulative_frame_nr();
        // The first worker snapshot is waited for too (bounded by the
        // watchdog), so the line proves the worker runs (`worker=`).
        if smoke.due(completed, scans) {
            // Everything measured from the live window, nothing from the
            // configuration except the minimum the verdict compares with.
            let inner = ctx
                .input(|i| i.viewport().inner_rect)
                .map(|r| (r.width(), r.height()));
            let handle = frame.window_handle().ok().map(|h| h.as_raw());
            let line = smoke.finish(Report {
                frames: completed,
                ppp: ctx.pixels_per_point(),
                inner,
                min: (crate::MIN_INNER_SIZE[0], crate::MIN_INNER_SIZE[1]),
                dark: ctx.theme() == egui::Theme::Dark,
                backend: smoke::backend_name(handle),
                worker: scans.unwrap_or(0),
            });
            println!("{line}");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if smoke.report().is_none() {
            ctx.request_repaint();
        }
    }
}

/// What Advanced shows for `resolved`, or for the pending edit `pending`
/// (its text and values) when there is one.
fn profile_view_of(
    resolved: &Resolved,
    pending: Option<&(String, Timing)>,
    bundled: Timing,
) -> ProfileView {
    let p = &resolved.profile;
    let (text, timing) = pending.map_or((resolved.text.as_str(), p.timing), |(t, timing)| {
        (t.as_str(), *timing)
    });
    ProfileView::new(
        text,
        timing,
        p.frame_rate,
        bundled,
        matches!(resolved.source, Source::User { .. }),
        resolved.refusal_message(),
    )
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Dark only, whatever the OS (or a test harness) says (AC 2).
        if ctx.options(|o| o.theme_preference) != ThemePreference::Dark {
            ctx.set_theme(ThemePreference::Dark);
        }
        // The worker's news since the last frame; never waits (AD-16).
        // eframe runs `logic` on every pass of a frame; only the first pass
        // drains, so a new snapshot (and the firmware dialog it may request,
        // Story 4.6) always lands in a pass that can still be discarded.
        let now = self.clock.now();
        if ctx.current_pass_index() == 0
            && let Some(link) = self.link.as_mut()
        {
            link.drain(now);
        }
        // The preview's news (Story 5.11) and the settings saves (Story
        // 5.12), also with the window hidden.
        if ctx.current_pass_index() == 0 {
            self.audio_drain();
            self.settings_drain();
            self.profile_drain();
            // The play follows the snapshot just drained (Story 6.1, E4-A5).
            self.play_drain();
            // The countdown ticks, cancels or starts the Play (Story 6.4).
            self.countdown_drain(ctx);
            // The end card's timer (Story 6.7, E4-A5).
            self.endcard_drain(ctx);
        }
        // The gamepad's blur, tap timer and send also run when the window is
        // hidden: eframe then calls `logic` only and drops the window's
        // events (review 2026-11-27). Idempotent within a frame.
        if self.mode == Mode::Main {
            let (focused, visible, blur_event, key_ups) = ctx.input(|i| {
                (
                    i.raw.focused,
                    i.raw.viewport().visible() != Some(false),
                    i.raw
                        .events
                        .iter()
                        .any(|e| matches!(e, egui::Event::WindowFocused(false))),
                    keyboard::key_ups(&i.raw.events),
                )
            });
            if let Some(d) = self.pad_background_keys(focused, visible, blur_event, &key_ups) {
                self.last_pad_wake = Some(d);
                ctx.request_repaint_after(d);
            }
            self.apply_panel_surrender(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // Esc = STOP, always (Story 4.7, UX-DR41/61): read here, first thing,
        // in every mode, without consuming it; the open dialog, if any, then
        // consumes the same Esc in `Modals::show` and closes as `Dismissed`
        // (contract on `ui::modal::Modals`). Space is consumed here so it
        // never clicks a focused button. Input reaches the first pass only.
        let first_pass = ui.ctx().current_pass_index() == 0;
        // `listen` (Story 5.11) and `shortcuts` (5.7, Epic 6, Epic 9) are
        // routed here and acted on by the stories that add those features.
        let keys = if first_pass {
            keyboard::frame_start(ui.ctx(), self.any_dialog_open())
        } else {
            FrameKeys::default()
        };
        // At most one STOP per frame; the first source wins in the log.
        let mut stop = keys.stop.then_some(StopSource::Esc);
        let mut stop_done = false;
        match self.mode {
            Mode::Main => {
                let leds = self.leds();
                self.led_tracker.observe(&leds);
                let gate = self.gate();
                self.gate_tracker.observe(&gate);
                // Once per mismatching connection, requested before
                // `Modals::show` below: drawn in the frame the snapshot was
                // drained (Story 4.6 AC 2, 3).
                let snap = self.link.as_ref().and_then(|l| l.snapshot.as_deref());
                if let Some(new) = self.firmware.take_new(snap) {
                    let id = firmware::dialog_id();
                    // Already on screen (a replug while it is open, owner
                    // decision 4): nothing new to show or log.
                    if self.modals.open_id() != Some(id) {
                        self.modals.request(firmware::required_update_dialog());
                        // Opened now, or queued behind another dialog: logged
                        // when it opens (below).
                        self.firmware_pending = Some(new);
                    }
                }
                // Not while Settings is open: the dialog waits behind it
                // (Story 5.13 D3) and is logged when it shows.
                self.firmware_shows(ui.ctx());
                let mut view = view_of(
                    &self.pad,
                    gate.gamepad_enabled(),
                    gate.gamepad.map(|b| b.gamepad_hint()),
                );
                // Story 6.5: the live view while busy (NEUTRAL during the
                // countdown), the play's playhead while a play is not idle.
                let t = self.live_t();
                let play_head_us = self.play_view().map(|(_, _, us, _)| us);
                if self.busy() {
                    // Only while the play runs (review 2026-12-03): after
                    // STOP the controller is neutral, the playhead holds.
                    let running = matches!(
                        self.playback,
                        Playback::Requested { .. } | Playback::Playing { .. }
                    );
                    let (state, pitch) = match (t.filter(|_| running), self.play_run.as_ref()) {
                        (Some(t), Some(run)) => (
                            live::state_at(&run.events, t),
                            live::pitch_at(&run.events, t),
                        ),
                        _ => (ocb_core::protocol::NEUTRAL, None),
                    };
                    view.live = Some(LiveView { state, pitch });
                }
                let playing = self.playback.active();
                // Story 5.7: the loader's results, a hovering or dropped file.
                let (hovering, dropped) = ui.ctx().input(|i| {
                    (
                        !i.raw.hovered_files.is_empty(),
                        i.raw.dropped_files.first().map(|f| f.path().to_path_buf()),
                    )
                });
                // Story 6.5 D6: no drop highlight while a play is not idle.
                let hovering = hovering && !playing;
                if first_pass {
                    self.song_drain();
                }
                let custom = matches!(self.profile.source, Source::User { .. });
                // A focus asked for in the previous frame (Story 5.12 AC
                // 4), never while a dialog is open.
                let focus = if first_pass {
                    self.focus_next.take().filter(|_| !self.any_dialog_open())
                } else {
                    None
                };
                let (play_cursor, play_start) = self.play_buttons(&gate, &leds);
                // Story 6.4: STOP live and the locks while a countdown runs
                // or a play is not idle; the overlay while counting.
                let busy = self.busy();
                let countdown_view = self
                    .countdown
                    .and_then(|c| match c.phase(self.clock.now()) {
                        CountdownPhase::Count { numeral, .. } => {
                            Some(crate::ui::countdown::CountdownView {
                                numeral,
                                from_us: c.from_us,
                            })
                        }
                        CountdownPhase::Done => None,
                    });
                // The banner (Story 6.6 D7): Resume is Play from cursor
                // (its time, state and tooltip).
                let resume_label = format!("{}{}", interruption::RESUME_PREFIX, play_cursor.sub);
                let banner_view = self.banner.as_ref().map(|b| match &b.kind {
                    BannerKind::Import { text } => BannerView::import(b.seq, text),
                    BannerKind::Play { tab, text, .. } => BannerView {
                        seq: b.seq,
                        tab: tab.label(),
                        text,
                        resume: Some(ResumeView {
                            label: &resume_label,
                            enabled: play_cursor.enabled,
                            tooltip: &play_cursor.tooltip,
                        }),
                        details: true,
                    },
                });
                // The end card (Story 6.7): drawn with its seq.
                let end_card_view = self.end_card.as_ref().map(|c| EndCardView {
                    seq: c.seq,
                    song: &c.song,
                    detail: &c.detail,
                });
                let song_view = SongView {
                    song: self.song.as_ref(),
                    banner: banner_view,
                    end_card: end_card_view,
                    hovering,
                    custom_profile: custom,
                    roll: self.roll_song.as_ref(),
                    view: self.roll_view,
                    cursor_us: self.cursor_us,
                    settings: self.target_settings,
                    bpm_draft: self.bpm_draft,
                    preview: crate::ui::main_screen::PreviewView {
                        allowed: self.preview_allowed(),
                        idle: self.preview == Preview::Idle,
                        playing: self.preview.playing(),
                        playhead_us: self.preview_position_us(),
                        error: self.audio_error.as_deref(),
                    },
                    play_cursor: PlayButtonView {
                        enabled: play_cursor.enabled,
                        tooltip: &play_cursor.tooltip,
                        sub: &play_cursor.sub,
                    },
                    play_start: PlayButtonView {
                        enabled: play_start.enabled,
                        tooltip: &play_start.tooltip,
                        sub: &play_start.sub,
                    },
                    rail_collapsed: self.rail_collapsed,
                    focus,
                    locked: busy,
                    stop_live: busy,
                    countdown: countdown_view,
                    play_head_us,
                    gear_locked: playing,
                };
                let out = main_screen::show_with(ui, &leds, &gate, &view, &song_view);
                // Read by `App::logic` (Story 6.7: the timer pauses).
                self.endcard_hovered = out.note_view.endcard_hovered;
                if first_pass {
                    if let Some(path) = dropped.filter(|_| !self.any_dialog_open()) {
                        if playing {
                            self.log.log("play", play::locked_line("drop"));
                        } else {
                            self.open_path(path);
                        }
                    }
                    let mut shortcut_open = keys.shortcuts.contains(&Shortcut::Open);
                    if shortcut_open && playing {
                        self.log.log("play", play::locked_line("open"));
                        shortcut_open = false;
                    }
                    // Story 6.4 D8: while busy the song panel's edits, track
                    // and Open… and the note view's actions are ignored
                    // (the panel is drawn disabled, the veil covers the
                    // note view); scrolling and the collapse still work.
                    let panel_open = out.song_panel.open && !busy;
                    let note_open = out.note_view.open && !busy;
                    if panel_open || note_open || shortcut_open {
                        self.open_dialog(frame);
                    }
                    if let Some(i) = out.note_view.example.filter(|_| !busy) {
                        let _ = self.submit(Job::Example(i));
                    }
                    if let Some(row) = out.song_panel.track.filter(|_| !busy) {
                        self.choose_track(row);
                    }
                    // The song rail (Story 5.12 AC 2, 4): collapse with the
                    // focus inside the panel moves it to the expand chevron;
                    // an expand focuses the control asked for.
                    let dialog = self.any_dialog_open();
                    let focus_inside = out.song_panel.focus_inside || self.panel_focus_inside;
                    self.panel_focus_inside = out.song_panel.focus_inside;
                    if out.song_panel.collapse {
                        self.set_rail(true);
                        self.panel_focus_inside = false;
                        if focus_inside && !dialog {
                            self.focus_next = Some(RailItem::Chevron);
                        }
                    }
                    if let Some(item) = out.rail.expand {
                        self.set_rail(false);
                        if !dialog {
                            self.focus_next = Some(item);
                        }
                    }
                    if self.focus_next.is_some() {
                        // The focus lands in the next frame: draw it now.
                        ui.ctx().request_repaint();
                    }
                    self.bpm_draft = out.song_panel.bpm_draft;
                    if let Some(edit) = out.song_panel.edit.filter(|_| !busy) {
                        self.apply_edit(edit);
                    }
                    // The banner's actions name the banner they were drawn
                    // with (E5-A4): an older seq does nothing.
                    if let Some(seq) = out.note_view.dismiss
                        && interruption::acts_on(self.banner.as_ref(), seq, false)
                    {
                        self.close_banner(CloseBy::Dismiss);
                    }
                    if let Some(seq) = out.note_view.details.filter(|s| self.play_banner(*s)) {
                        self.banner_details(seq);
                    }
                    // The end card's Close names the card it was drawn
                    // with (Story 6.7, E5-A4).
                    if out
                        .note_view
                        .endcard_close
                        .is_some_and(|s| endcard::acts_on(self.end_card.as_ref(), s))
                    {
                        self.close_end_card(endcard::CloseBy::Close);
                    }
                    if let Some(roll) = out.note_view.roll {
                        self.roll_view = roll.view;
                        if let Some(t) = roll.cursor.filter(|_| !busy) {
                            // A ruler click while previewing restarts there
                            // (the stop first, so the end line is written).
                            let restart = self.preview.active();
                            self.set_cursor(t, "ruler");
                            if restart {
                                self.preview_stop_then(StopReason::Ruler, true);
                            }
                        }
                    }
                    // The preview's triggers (AC 1–5): Space, Listen, the
                    // header ▶ / ■ and Retry.
                    // A dialog opened in this frame blocks it too (the
                    // keyboard contract: re-check the dialog host).
                    if keys.listen && !self.any_dialog_open() {
                        self.preview_toggle(Trigger::Space, StopReason::Space);
                    }
                    if out.listen_clicked {
                        self.preview_toggle(Trigger::Listen, StopReason::Listen);
                    }
                    if out.note_view.play && !busy && !self.preview.active() {
                        self.preview_start(Trigger::Header);
                    }
                    if out.note_view.stop && !busy {
                        self.preview_stop(StopReason::Header);
                    }
                    if out.note_view.retry && !busy {
                        self.preview_start(Trigger::Retry);
                    }
                    // The gear (Story 5.13 AC 1).
                    if out.status.open_settings && !playing {
                        self.open_settings();
                    }
                    // The focus back on the gear after Settings closed.
                    if self.focus_gear > 0 && !self.any_dialog_open() {
                        let gear = status_strip::gear_id();
                        if ui.ctx().memory(|m| m.has_focus(gear)) {
                            self.focus_gear = 0;
                        } else {
                            self.focus_gear -= 1;
                            ui.ctx().memory_mut(|m| m.request_focus(gear));
                            ui.ctx().request_repaint();
                        }
                    }
                }
                if out.stop_clicked && stop.is_none() {
                    stop = Some(StopSource::Button);
                }
                // STOP before any pad line of the frame (Story 4.8 AC 8b,
                // 16); the gamepad reads input in the first pass only.
                if first_pass {
                    // Esc closes the end card (Story 6.7) and still sends
                    // its STOP; an Esc that belongs to an open dialog (the
                    // app's or the native file picker: the Play dispatch's
                    // condition, review 1 L7) does not close it.
                    if stop == Some(StopSource::Esc)
                        && !self.any_dialog_open()
                        && !self.dialog.is_open()
                    {
                        self.close_end_card(endcard::CloseBy::Esc);
                    }
                    let result = stop.take().map(|source| self.request_stop(source));
                    stop_done = result.is_some();
                    let ctx = ui.ctx().clone();
                    self.pad_input(&ctx, &out.pad, result, &gate);
                    self.last_pad_wake = self.pad_flush();
                    // Play (Story 6.1, 6.2), after the pad's input and send
                    // (review 2026-11-30): a click that took the focus from
                    // the panel has released its hold by now. Never in a
                    // STOP frame. At most one Play per frame: a click first,
                    // else the first Play shortcut (D2).
                    let click = if out.play_cursor_clicked {
                        Some(PlayFrom::Cursor)
                    } else if out.play_start_clicked {
                        Some(PlayFrom::Start)
                    } else {
                        None
                    };
                    let shortcut = keys.shortcuts.iter().find_map(|s| match s {
                        Shortcut::PlayFromCursor => Some(PlayFrom::Cursor),
                        Shortcut::PlayFromStart => Some(PlayFrom::Start),
                        _ => None,
                    });
                    // Story 6.6: the banner's Resume is a Play from cursor
                    // through the same checks, on the banner drawn.
                    let resume = out.note_view.resume.filter(|s| self.play_banner(*s));
                    if let Some(seq) = resume {
                        self.log.log("banner", interruption::resume_line(seq));
                    }
                    // Story 6.7: the end card's Play again is the finished
                    // run's Play, on the card drawn (E5-A4).
                    let again = out
                        .note_view
                        .endcard_again
                        .filter(|s| endcard::acts_on(self.end_card.as_ref(), *s))
                        .and_then(|s| self.end_card.as_ref().map(|c| (s, c.again)));
                    let request = resume
                        .map(|_| (PlayFrom::Cursor, PlayTrigger::Resume))
                        .or(again.map(|(_, f)| (f, PlayTrigger::Again)))
                        .or(click.map(|f| (f, PlayTrigger::Button)))
                        .or(shortcut.map(|f| (f, PlayTrigger::Shortcut)));
                    if let Some((from, trigger)) = request {
                        // The `endcard again` line before any refusal or
                        // play line (Story 6.7 review 1 L6), like Resume's.
                        if let (PlayTrigger::Again, Some((seq, f))) = (trigger, again) {
                            self.log.log("endcard", endcard::again_line(seq, f));
                        }
                        // (`out.stop_clicked` made `stop` Some, so
                        // `stop_done` covers it; kept as a guard.)
                        if stop_done || out.stop_clicked {
                            self.log
                                .log("play", play::refused_line(Refused::Stop, from, trigger));
                        } else if self.any_dialog_open() || self.dialog.is_open() {
                            self.log
                                .log("play", play::refused_line(Refused::Dialog, from, trigger));
                        } else if let (PlayTrigger::Again, Some((seq, _))) = (trigger, again) {
                            self.endcard_again(seq);
                        } else {
                            let _ = self.request_play(from, trigger);
                        }
                    }
                }
                // A staleness or grace boundary, or a silent worker turning
                // stalled, changes an LED with no new snapshot: draw that
                // frame on time (AC 6, 7, 8). The pad's tap release too.
                self.last_repaint_after = self.repaint_after(&leds);
                if let Some(d) = self.last_repaint_after {
                    ui.ctx().request_repaint_after(d);
                }
                // Every pass: a discarded first pass loses its request.
                if let Some(d) = self.last_pad_wake {
                    ui.ctx().request_repaint_after(d);
                }
                // The countdown's next numeral, likewise (Story 6.4 D9).
                if let Some(d) = self.countdown_wake.filter(|_| self.countdown.is_some()) {
                    ui.ctx().request_repaint_after(d);
                }
                // The end card's timeout as `logic` computed it (Story 6.7),
                // likewise.
                if let Some(d) = self.endcard_wake.filter(|_| self.end_card.is_some()) {
                    ui.ctx().request_repaint_after(d);
                }
                // The playhead moves while the preview starts or plays, and
                // while a play is not idle (Story 6.5).
                if self.preview != Preview::Idle || playing {
                    ui.ctx().request_repaint_after(PREVIEW_FRAME);
                }
            }
            Mode::Gallery => gallery::show(ui, &mut self.modals),
        }
        // Before `Modals::show`: `dialog=open` means a dialog was open or
        // requested in this frame. It usually takes the same Esc and closes,
        // but not always: the firmware dialog ignores the Esc of its opening
        // frame (Story 4.6) and `Modals` ignores Esc with Cmd/Ctrl. STOP is
        // requested in every case.
        // STOP was asked for in this frame (a confirm answered Play in the
        // same frame does not play, Story 6.3 D3).
        let stop_frame = first_pass && (stop_done || stop.is_some());
        if let Some(source) = stop
            && first_pass
            && !stop_done
        {
            self.request_stop(source);
        }
        let ctx = ui.ctx().clone();
        // The Settings modal (Story 5.13), over the main screen; while it is
        // open the `Modals` dialogs wait (D3). Esc closes it after STOP read
        // it above.
        if self.mode == Mode::Main && self.settings_modal.is_open() {
            let view = SettingsView {
                countdown_s: self.settings_file.values.countdown_s,
                preview_volume: self.settings_file.values.preview_volume,
                skip_ready_confirm: self.settings_file.values.skip_ready_confirm,
                profile: &self.profile_view,
            };
            let out = self.settings_modal.show(&ctx, &view);
            if first_pass {
                self.settings_output(&out);
                // A firmware dialog that waited behind Settings shows in
                // the frame Settings closes (review 2026-11-30).
                if out.close {
                    self.firmware_shows(&ctx);
                }
            }
        }
        // Dialogs last: over every screen, one at a time. Each outcome stays
        // in `Modals` until the requesting screen reads it with
        // `take_outcome(id)`: the main screen reads the firmware dialog's,
        // the gallery's samples (its update sample is the same dialog) never
        // read theirs.
        let closed = if self.settings_modal.is_open() {
            None
        } else {
            self.modals.show(&ctx)
        };
        // The readiness confirm's answer (Story 6.3), input of the first pass.
        if self.mode == Mode::Main && first_pass {
            self.confirm_answer(stop_frame);
            // A firmware dialog that waited behind another dialog (the
            // readiness confirm, Story 6.3) shows and is logged in the frame
            // that dialog closes (review 2026-12-01; as after Settings): it
            // is drawn once now (its sizing pass) and this pass discarded.
            // This second `Modals::show` reads the frame's input again; it
            // cannot answer the new dialog: the closing dialog consumed an
            // Esc, a held Enter/Esc keeps it unarmed, its OK takes the
            // focus only after the click check, and its widgets were not in
            // the last pass's hit-test rects. (A press and release of Esc
            // inside one frame after a mouse close could still dismiss it,
            // as on the direct firmware path; accepted.)
            if closed.is_some()
                && self.firmware_pending.is_some()
                && self.modals.open_id() == Some(firmware::dialog_id())
            {
                self.firmware_shows(&ctx);
                let _ = self.modals.show(&ctx);
            }
        }
        // The firmware dialog's answer: logged only; closing it never lifts
        // the gate (only a new connection with a matching INFO does).
        if self.mode == Mode::Main
            && let Some(outcome) = self.modals.take_outcome(firmware::dialog_id())
        {
            let outcome = match outcome {
                ModalOutcome::Primary => Some("primary"),
                ModalOutcome::Dismissed => Some("dismissed"),
                // The firmware dialog has no secondary button (Epic 4: OK
                // only); `dialog closed` knows only primary and dismissed.
                ModalOutcome::Secondary => {
                    debug_assert!(false, "the firmware dialog has no secondary button");
                    None
                }
            };
            if let Some(outcome) = outcome {
                self.log.log("dialog", gating::dialog_closed_line(outcome));
            }
        }
        self.smoke_frame(&ctx, frame);
    }

    fn on_exit(&mut self) {
        // Shutdown, then a bounded join: the port closes (DTR falls) and
        // the exit never hangs on the worker (Story 4.4 AC 2).
        let _ = self.shut_down_link();
        if let Some(a) = self.audio.as_mut() {
            let _ = a.shut_down(AUDIO_EXIT_LIMIT);
        }
        // The newest pending save is written, with a bounded wait.
        let _ = self.shut_down_settings();
        let _ = self.shut_down_profiles();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // No default grey flash before the first frame.
        theme::FRAME.to_normalized_gamma_f32()
    }
}
