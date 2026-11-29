//! Loading songs off the UI thread (Story 5.7 D2, D4; AD-16).
//!
//! - **The loader**: one `ocb_services::jobs` thread reads a file (at most
//!   16 MiB, `jobs::read_song_file`), imports, fits and compiles it with
//!   the profile sent along, and returns the song or the reason. Examples
//!   and track changes go the same way, so results arrive in order.
//! - **The file picker**: [`FilePicker`] opens the native dialog (`rfd`),
//!   created on the UI thread with the window as parent and awaited on a
//!   short-lived thread; the chosen path comes back on a channel the UI
//!   polls with `try_recv`. Tests inject a fake picker.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};

use ocb_core::profile::Profile;
use ocb_services::jobs::{self, Jobs, ReadError};

use crate::song::{self, EXAMPLES, LoadError, Song};

/// What the loader is asked to do.
#[derive(Clone, Debug)]
pub enum Job {
    /// Read and load a file (from the dialog or a drop).
    Open(PathBuf),
    /// Load bundled example `i` of [`EXAMPLES`].
    Example(usize),
    /// Recompile `song` on MIDI row `row`.
    Track { song: Box<Song>, row: usize },
    /// Recompile `song` with new transpose and tempo (Story 5.10), on MIDI
    /// row `track` when a track change asked for another row meanwhile
    /// (review 2026-11-29: the edit must not bring the old row back).
    Settings {
        song: Box<Song>,
        settings: song::Settings,
        track: Option<usize>,
    },
}

/// A job and the profile to compile it with.
#[derive(Clone, Debug)]
pub struct Request {
    pub job: Job,
    pub profile: Profile,
    /// A file or example load's own generation; for a track change, the
    /// generation of the song it recompiles. A track change whose song was
    /// replaced meanwhile is stale (review 2026-11-28).
    pub generation: u64,
}

/// What the loader sends back.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// A file or an example loaded (by the load of `generation`).
    Opened { song: Box<Song>, generation: u64 },
    /// A track change recompiled (for the song of `generation`).
    Track { song: Box<Song>, generation: u64 },
    /// A settings change recompiled (for the song of `generation`).
    Settings { song: Box<Song>, generation: u64 },
    /// A file could not be opened (its name only).
    Failed { file: String, error: LoadError },
}

/// The loader thread.
pub type Loader = Jobs<Request, Outcome>;

/// Starts the loader thread; `waker` asks for a repaint after each result.
///
/// # Errors
///
/// When the OS cannot start a thread.
pub fn spawn(waker: Box<dyn Fn() + Send>) -> std::io::Result<Loader> {
    Jobs::spawn("song-loader", run, waker)
}

/// One job, start to end (the loader thread's work). A panic in the
/// import or the compile becomes a "can't be read" failure, so the loader
/// thread survives and the UI's count of jobs in flight stays right
/// (review 2026-11-28).
#[must_use]
pub fn run(req: Request) -> Outcome {
    let file = match &req.job {
        Job::Open(path) => jobs::file_name(path),
        Job::Example(i) => EXAMPLES
            .get(*i)
            .map_or_else(|| format!("example {i}"), |e| e.file.to_owned()),
        Job::Track { song, .. } | Job::Settings { song, .. } => song.file.clone(),
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_job(req))).unwrap_or(
        Outcome::Failed {
            file,
            error: LoadError::Unreadable,
        },
    )
}

fn run_job(req: Request) -> Outcome {
    let generation = req.generation;
    let profile = &req.profile;
    match req.job {
        Job::Open(path) => {
            let file = jobs::file_name(&path);
            let loaded = jobs::read_song_file(&path)
                .map_err(|e| match e {
                    ReadError::Missing => LoadError::Missing,
                    ReadError::TooLarge => LoadError::TooLarge,
                    ReadError::Unreadable(_) => LoadError::Unreadable,
                })
                .and_then(|bytes| song::from_bytes(&file, &bytes, profile));
            match loaded {
                Ok(s) => Outcome::Opened {
                    song: Box::new(s),
                    generation,
                },
                Err(error) => Outcome::Failed { file, error },
            }
        }
        Job::Example(i) => match EXAMPLES.get(i) {
            Some(e) => Outcome::Opened {
                song: Box::new(song::example(e, profile)),
                generation,
            },
            None => Outcome::Failed {
                file: format!("example {i}"),
                error: LoadError::NotSong,
            },
        },
        Job::Settings {
            song,
            settings,
            track,
        } => {
            let rebuilt = match track {
                Some(row) if song.track != Some(row) => {
                    let mut s = (*song).clone();
                    s.settings = settings;
                    s.with_track(row, profile)
                }
                _ => Some(song.with_settings(settings, profile)),
            };
            match rebuilt {
                Some(s) => Outcome::Settings {
                    song: Box::new(s),
                    generation,
                },
                None => Outcome::Failed {
                    file: song.file.clone(),
                    error: LoadError::NotSong,
                },
            }
        }
        Job::Track { song, row } => match song.with_track(row, profile) {
            Some(s) => Outcome::Track {
                song: Box::new(s),
                generation,
            },
            None => Outcome::Failed {
                file: song.file.clone(),
                error: LoadError::NotSong,
            },
        },
    }
}

/// The answer of one dialog: the chosen path, `None` when cancelled.
pub type Picked = Option<PathBuf>;

/// Opens a file dialog without blocking the UI thread.
pub trait FilePicker: std::fmt::Debug {
    /// Opens the dialog, parented to `parent`; the answer goes to `reply`
    /// (once), then `waker` runs. Called on the UI thread.
    fn open(
        &mut self,
        parent: &eframe::Frame,
        reply: SyncSender<Picked>,
        waker: Box<dyn Fn() + Send>,
    );
}

/// No dialog at all (test constructors; `App::new` installs the native
/// one): answers "cancelled" at once.
#[derive(Debug, Default)]
pub struct NoPicker;

impl FilePicker for NoPicker {
    fn open(&mut self, _: &eframe::Frame, reply: SyncSender<Picked>, waker: Box<dyn Fn() + Send>) {
        let _ = reply.try_send(None);
        waker();
    }
}

/// The native dialog (`rfd`, D2).
#[derive(Debug, Default)]
pub struct NativePicker;

impl FilePicker for NativePicker {
    fn open(
        &mut self,
        parent: &eframe::Frame,
        reply: SyncSender<Picked>,
        waker: Box<dyn Fn() + Send>,
    ) {
        let dialog = rfd::AsyncFileDialog::new()
            .set_title("Open a song")
            .add_filter("MIDI", &["mid", "midi"])
            .add_filter("Text score", &["txt"]);
        // macOS's open panel shows the union of the filters (no format
        // menu), and a `*` extension there would match nothing: all files
        // only where the dialog has a filter menu (portal, Windows).
        #[cfg(not(target_os = "macos"))]
        let dialog = dialog.add_filter("All files", &["*"]);
        // Created here, on the UI (main) thread, as macOS requires.
        let pick = dialog.set_parent(parent).pick_file();
        let answer = reply.clone();
        let spawned = std::thread::Builder::new()
            .name("file-dialog".to_owned())
            .spawn(move || {
                let path = pollster::block_on(pick).map(|h| h.path().to_path_buf());
                let _ = answer.try_send(path);
                waker();
            });
        if spawned.is_err() {
            let _ = reply.try_send(None);
        }
    }
}

/// The dialog in flight, as the UI sees it.
#[derive(Debug, Default)]
pub struct Dialog {
    rx: Option<Receiver<Picked>>,
}

impl Dialog {
    /// Whether a dialog is open (its answer not taken yet).
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.rx.is_some()
    }

    /// Opens `picker`'s dialog unless one is open; false if one was.
    pub fn open(
        &mut self,
        picker: &mut dyn FilePicker,
        parent: &eframe::Frame,
        waker: Box<dyn Fn() + Send>,
    ) -> bool {
        if self.is_open() {
            return false;
        }
        let (tx, rx) = sync_channel(1);
        self.rx = Some(rx);
        picker.open(parent, tx, waker);
        true
    }

    /// The dialog's answer, once: `Some(Some(path))` chosen, `Some(None)`
    /// cancelled (or the dialog's thread is gone), `None` still open or no
    /// dialog.
    pub fn take(&mut self) -> Option<Picked> {
        let rx = self.rx.as_ref()?;
        let answer = match rx.try_recv() {
            Ok(p) => p,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.rx = None;
        Some(answer)
    }
}
