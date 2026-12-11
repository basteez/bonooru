//! The mapping-profile adapter (Story 5.1, AD-17): the I/O around
//! `ocb_core::profile`. It embeds the bundled default, finds the OS config
//! dir, reads the user copies and names the settings file. Parsing and
//! validation stay in the core; this module never looks inside a profile.
//!
//! Locations (`directories::ProjectDirs::from("", "", "Bonooru")`, D4):
//! config dir macOS `~/Library/Application Support/Bonooru`, Windows
//! `%APPDATA%\Bonooru\config`, Linux `$XDG_CONFIG_HOME/bonooru` (default
//! `~/.config/bonooru`); user copies in `<config dir>/profiles/*.toml`; app
//! settings in `<config dir>/settings.toml` (a separate file, AD-17; read
//! and written by `ocb_services::settings`, Stories 5.12 and 5.13).
//!
//! Story 5.13 (the Settings modal, D2, D6): the user copy is written here
//! (the text itself is built by `ocb_core::profile::with_timing`), on the
//! `bonooru-profiles` thread ([`ProfileWorker`]): the newest write wins and
//! runs before any reload or open asked after it; "Open profile file" opens
//! the copy in the system's default app (`opener`), the `profiles` folder
//! when that fails.

use std::collections::VecDeque;
use std::fs;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, unbounded};
use ocb_core::profile::{self, ProfileEvent, Resolved, Source, TimingField, UserFile};

use crate::atomic;

/// The bundled default for OoT 1.1.1 on Switch 2 (Story 1.5), read-only.
pub const BUNDLED: &str = include_str!("../../profiles/oot-switch2-1.1.1.toml");

/// The bundled default's file name: the name of a user copy the Settings
/// modal creates (Story 5.13 D2).
pub const BUNDLED_FILE: &str = "oot-switch2-1.1.1.toml";

/// The inline error when the user copy would replace a file that is not
/// the one in use (Story 5.13 D2).
pub const BLOCKED_MESSAGE: &str = "A profile file with this name exists but is not in use.";

/// Longest `detail` in a log line.
const DETAIL_MAX: usize = 160;

/// The OS config dir of the app, `None` without a home directory.
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    Some(
        directories::ProjectDirs::from("", "", "Bonooru")?
            .config_dir()
            .to_path_buf(),
    )
}

/// Where user profile copies live: `<config dir>/profiles`.
#[must_use]
pub fn user_profiles_dir() -> Option<PathBuf> {
    Some(config_dir()?.join("profiles"))
}

/// The app settings file: `<config dir>/settings.toml`, apart from the
/// profiles (AD-17), owned by `ocb_services::settings` (Story 5.12).
#[must_use]
pub fn settings_path() -> Option<PathBuf> {
    Some(config_dir()?.join("settings.toml"))
}

/// The bundled default alone (tests, and a platform with no config dir).
///
/// # Panics
///
/// If the bundled text is invalid: a build bug that C.30 and C.31 rule out
/// (they parse this exact text), so a shipped build never panics here.
#[must_use]
pub fn bundled_only() -> Resolved {
    resolve(&[])
}

fn resolve(user: &[UserFile]) -> Resolved {
    match profile::resolve(BUNDLED, user) {
        Ok(r) => r,
        // Only the bundled text itself can fail `resolve`: a build bug.
        Err(e) => unreachable_bundled(&e),
    }
}

#[allow(clippy::panic)]
fn unreachable_bundled(e: &profile::ProfileError) -> ! {
    panic!("the bundled mapping profile is invalid: {e}")
}

/// Largest user profile read (the bundled one is about 10 KiB): a bigger
/// file is refused, never read whole (review 2026-11-28).
pub const MAX_PROFILE_BYTES: u64 = 1024 * 1024;

/// Whether a directory entry is a user profile candidate: a `.toml`
/// extension in any case, and not a dot-file (`._x.toml` from macOS,
/// `.#x.toml` editor locks).
#[must_use]
pub fn is_candidate(name: &str) -> bool {
    !name.starts_with('.')
        && Path::new(name)
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("toml"))
}

/// Reads one candidate: a regular file (symlinks followed) of at most
/// [`MAX_PROFILE_BYTES`], else an error message. Never blocks on a FIFO
/// or a device: the type is checked before the file is opened.
fn read_candidate(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > MAX_PROFILE_BYTES {
        return Err(format!("larger than {MAX_PROFILE_BYTES} bytes"));
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_PROFILE_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!("larger than {MAX_PROFILE_BYTES} bytes"));
    }
    Ok(text)
}

/// Loads the profile with the user copies in `dir` (candidates by
/// [`is_candidate`], by name). Only a missing dir means no user copy; a
/// dir or an entry that cannot be read is a refused candidate (`read`),
/// so a permission problem is visible in the log.
#[must_use]
pub fn load_from(dir: &Path) -> Resolved {
    let mut user = Vec::new();
    let dir_name = dir.file_name().map_or_else(
        || "profiles".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => user.push(UserFile {
            name: dir_name,
            text: Err(e.to_string()),
        }),
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        user.push(UserFile {
                            name: dir_name.clone(),
                            text: Err(e.to_string()),
                        });
                        continue;
                    }
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                if !is_candidate(&name) {
                    continue;
                }
                let text = read_candidate(&entry.path());
                user.push(UserFile { name, text });
            }
        }
    }
    resolve(&user)
}

/// Loads the profile from the real config dir (bundled only when the
/// platform has none).
#[must_use]
pub fn load() -> Resolved {
    match user_profiles_dir() {
        Some(d) => load_from(&d),
        None => bundled_only(),
    }
}

/// A one-line, quotable text: every control character (newlines, tabs,
/// ESC, NUL …) and the Unicode line and paragraph separators as spaces,
/// quotes and backslashes escaped, at most 160 characters. Used for
/// `detail`, file names and the profile name.
#[must_use]
pub fn detail(text: &str) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in text.chars() {
        let piece = match c {
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => " ".to_owned(),
            '"' => "\\\"".to_owned(),
            '\\' => "\\\\".to_owned(),
            c => c.to_string(),
        };
        let len = piece.chars().count();
        if n + len > DETAIL_MAX {
            break;
        }
        n += len;
        out.push_str(&piece);
    }
    out
}

/// The `profile` log lines (without the kind tag): the refused and ignored
/// files in name order, then one `loaded` line. File names only, quoted
/// and cleaned like `detail` (a name cannot forge a line).
#[must_use]
pub fn log_lines(r: &Resolved) -> Vec<String> {
    let mut lines: Vec<String> = r
        .events
        .iter()
        .map(|e| match e {
            ProfileEvent::Refused { file, error } => format!(
                "refused file=\"{}\" reason={} detail=\"{}\"",
                detail(file),
                error.reason(),
                detail(&error.to_string())
            ),
            ProfileEvent::Ignored { file, reason } => {
                format!(
                    "ignored file=\"{}\" reason={}",
                    detail(file),
                    reason.as_str()
                )
            }
        })
        .collect();
    let (source, file) = match &r.source {
        Source::Bundled => ("bundled", "-".to_owned()),
        Source::User { file } => ("user", format!("\"{}\"", detail(file))),
    };
    let p = &r.profile;
    lines.push(format!(
        "loaded name=\"{}\" game_version=\"{}\" schema={} source={source} file={file}",
        detail(&p.name),
        detail(&p.game_version),
        p.schema
    ));
    lines
}

/// Where an edit of the profile in use goes (Story 5.13 D2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The user copy in use.
    InUse(PathBuf),
    /// No user copy: a new `<dir>/`[`BUNDLED_FILE`].
    Create(PathBuf),
    /// A file with the bundled name exists but is not the one in use
    /// (refused, or another identity): never overwritten.
    Blocked(PathBuf),
}

/// The file an edit of the profile from `source` writes, in `dir`.
#[must_use]
pub fn user_copy_target(source: &Source, dir: &Path) -> Target {
    match source {
        Source::User { file } => Target::InUse(dir.join(file)),
        Source::Bundled => {
            let path = dir.join(BUNDLED_FILE);
            if fs::symlink_metadata(&path).is_ok() {
                Target::Blocked(path)
            } else {
                Target::Create(path)
            }
        }
    }
}

/// Writes a user copy atomically (the `profiles` dir created if needed; a
/// temp file of this call, synced, renamed; the temp file removed on any
/// error).
///
/// # Errors
///
/// The OS message of the step that failed.
pub fn write_user_copy(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    atomic::write(path, text.as_bytes())
}

/// What "Open profile file" opens (Story 5.13 AC 5, AC 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenTarget {
    /// An existing file: the user copy in use, or the refused one.
    File(PathBuf),
    /// No user copy: `<dir>/`[`BUNDLED_FILE`], created from the bundled
    /// text first when it does not exist.
    CreateFromBundled(PathBuf),
}

/// The file "Open profile file" opens for `resolved`, in `dir`: the user
/// copy in use, else the first refused file, else a new copy of the
/// bundled default.
#[must_use]
pub fn open_target(resolved: &Resolved, dir: &Path) -> OpenTarget {
    if let Source::User { file } = &resolved.source {
        return OpenTarget::File(dir.join(file));
    }
    let refused = resolved.events.iter().find_map(|e| match e {
        ProfileEvent::Refused { file, .. } => Some(file),
        ProfileEvent::Ignored { .. } => None,
    });
    match refused {
        Some(file) => OpenTarget::File(dir.join(file)),
        None => OpenTarget::CreateFromBundled(dir.join(BUNDLED_FILE)),
    }
}

/// Opens a path in the system's default app (tests inject a fake).
pub type Opener = Box<dyn Fn(&Path) -> Result<(), String> + Send>;

/// The real opener: `opener::open` (never called by tests).
pub fn system_opener() -> Opener {
    Box::new(|path: &Path| opener::open(path).map_err(|e| e.to_string()))
}

/// What [`open_in_system`] opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// The file itself.
    File(PathBuf),
    /// The file could not be opened (the reason); its folder was.
    Folder { path: PathBuf, reason: String },
}

/// Opens `path` with `open`; when that fails, its parent folder.
///
/// # Errors
///
/// Both failed: the file's reason and the folder's.
pub fn open_in_system(
    path: &Path,
    open: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<Opened, String> {
    let reason = match open(path) {
        Ok(()) => return Ok(Opened::File(path.to_path_buf())),
        Err(reason) => reason,
    };
    let folder = path.parent().unwrap_or(path).to_path_buf();
    match open(&folder) {
        Ok(()) => Ok(Opened::Folder {
            path: folder,
            reason,
        }),
        Err(also) => Err(format!("{reason}; the folder: {also}")),
    }
}

/// What a profile write changes: one field, or the five back to the
/// bundled values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Field(TimingField, u32),
    Reset,
}

/// A write of the user copy: the new text (built by the core from the text
/// in use) for the profile from `source`. `seq` comes back in the outcome,
/// so the app knows whether it is the newest write it asked for (review
/// 2026-11-30).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileWrite {
    pub source: Source,
    pub text: String,
    pub change: Change,
    pub seq: u64,
}

/// A request to the profile thread besides a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileRequest {
    /// Re-read the user copies (the Settings modal opened, D2b).
    Reload,
    /// "Open profile file".
    Open(OpenTarget),
    /// Open a folder with the system opener (Story 6.6 D9: the banner's
    /// "Details" opens the log folder until the Log view of Epic 8); `seq`
    /// names the banner that asked and comes back in the outcome (E5-A4).
    OpenFolder { path: PathBuf, seq: u64 },
}

/// A result of the profile thread.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileOutcome {
    /// The profile re-read.
    Loaded(Resolved),
    /// The write `seq` succeeded; the profile re-read after it.
    Saved {
        file: String,
        change: Change,
        resolved: Resolved,
        seq: u64,
    },
    /// The write `seq` failed (after its retries, or cut short by a newer
    /// write) or was refused ([`BLOCKED_MESSAGE`]).
    WriteFailed {
        change: Change,
        reason: String,
        seq: u64,
    },
    /// "Open profile file": what opened, the reason the file did not, and
    /// the profile re-read when the copy was created first. `blocked`: a
    /// file with the bundled name exists but is not in use, so the
    /// `profiles` folder was opened instead (review 2026-11-30).
    Opened {
        opened: Result<Opened, String>,
        created: Option<Resolved>,
        blocked: bool,
    },
    /// The [`ProfileRequest::OpenFolder`] with this `seq`: opened, or the
    /// opener's error.
    FolderOpened {
        seq: u64,
        result: Result<(), String>,
    },
}

/// The file name of `path` (for the log; never the whole path).
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Writes a user copy's text to a path (the real one: [`write_user_copy`];
/// tests inject a fake that fails, counts or holds).
pub type Writer = Box<dyn FnMut(&Path, &str) -> Result<(), String> + Send>;

/// Runs one write in `dir`.
fn run_write(dir: &Path, w: &ProfileWrite, write: &mut Writer) -> Result<String, String> {
    let path = match user_copy_target(&w.source, dir) {
        Target::InUse(p) | Target::Create(p) => p,
        Target::Blocked(_) => return Err(BLOCKED_MESSAGE.to_owned()),
    };
    write(&path, &w.text)?;
    Ok(file_name(&path))
}

/// Runs one request in `dir`.
fn run_request(
    dir: &Path,
    r: &ProfileRequest,
    open: &dyn Fn(&Path) -> Result<(), String>,
    write: &mut Writer,
) -> ProfileOutcome {
    match r {
        ProfileRequest::Reload => ProfileOutcome::Loaded(load_from(dir)),
        ProfileRequest::OpenFolder { path, seq } => ProfileOutcome::FolderOpened {
            seq: *seq,
            result: open(path),
        },
        ProfileRequest::Open(OpenTarget::File(path)) => ProfileOutcome::Opened {
            opened: open_in_system(path, open),
            created: None,
            blocked: false,
        },
        ProfileRequest::Open(OpenTarget::CreateFromBundled(path)) => {
            if fs::symlink_metadata(path).is_ok() {
                // The bundled name exists. In use after all (the app's view
                // was older): open it. Else it is not in use (refused, or
                // another identity): the folder, with the inline message
                // (review 2026-11-30, owner decision).
                let in_use = Source::User {
                    file: file_name(path),
                };
                if load_from(dir).source == in_use {
                    return ProfileOutcome::Opened {
                        opened: open_in_system(path, open),
                        created: None,
                        blocked: false,
                    };
                }
                let folder = path.parent().unwrap_or(path);
                return ProfileOutcome::Opened {
                    opened: match open(folder) {
                        Ok(()) => Ok(Opened::Folder {
                            path: folder.to_path_buf(),
                            reason: BLOCKED_MESSAGE.to_owned(),
                        }),
                        Err(e) => Err(format!("{BLOCKED_MESSAGE}; the folder: {e}")),
                    },
                    created: None,
                    blocked: true,
                };
            }
            if let Err(reason) = write(path, BUNDLED) {
                return ProfileOutcome::Opened {
                    opened: Err(format!("cannot create the copy: {reason}")),
                    created: None,
                    blocked: false,
                };
            }
            ProfileOutcome::Opened {
                created: Some(load_from(dir)),
                opened: open_in_system(path, open),
                blocked: false,
            }
        }
    }
}

/// The waits before each retry of a failed write (as the settings file).
pub const WRITE_RETRY_DELAYS: [Duration; 2] = crate::settings::RETRY_DELAYS;

/// Reloads and opens waiting for the thread; more are refused. (Results
/// are never dropped: their channel is unbounded, and at most one result
/// comes per request or write accepted; review 2026-11-30.)
pub const RESULTS: usize = 16;

#[derive(Default)]
struct Slot {
    /// The newest write not done yet (each carries the whole text).
    write: Option<ProfileWrite>,
    /// Reloads and opens, in order; each runs after the write pending when
    /// it was asked.
    requests: VecDeque<ProfileRequest>,
    closed: bool,
}

type Shared = Arc<(Mutex<Slot>, Condvar)>;

fn lock(shared: &Shared) -> MutexGuard<'_, Slot> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The profile thread (`bonooru-profiles`, Story 5.13 D2): writes the user
/// copy (the newest pending write wins, a failed one is retried; a newer
/// write cuts the retries short), re-reads the copies and opens the file. A
/// pending write always runs before the reloads and opens asked after it.
/// At shutdown the pending write is still done, with its retries (within
/// the caller's exit limit); reloads and opens left are dropped.
pub struct ProfileWorker {
    shared: Shared,
    results: Receiver<ProfileOutcome>,
    join: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for ProfileWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileWorker").finish_non_exhaustive()
    }
}

impl ProfileWorker {
    /// Starts the thread for the user copies in `dir`; `open` opens a path
    /// in the system's default app; `waker` runs after each result.
    ///
    /// # Errors
    ///
    /// When the OS cannot start a thread.
    pub fn spawn(
        dir: PathBuf,
        open: Opener,
        retry_delays: Vec<Duration>,
        waker: Box<dyn Fn() + Send>,
    ) -> std::io::Result<Self> {
        let write: Writer = Box::new(|path: &Path, text: &str| write_user_copy(path, text));
        Self::spawn_with(dir, open, write, retry_delays, waker)
    }

    /// [`Self::spawn`] with the file writes done by `write` (tests).
    ///
    /// # Errors
    ///
    /// When the OS cannot start a thread.
    pub fn spawn_with(
        dir: PathBuf,
        open: Opener,
        mut write: Writer,
        retry_delays: Vec<Duration>,
        waker: Box<dyn Fn() + Send>,
    ) -> std::io::Result<Self> {
        let shared: Shared = Arc::default();
        let (out_tx, out_rx) = unbounded::<ProfileOutcome>();
        let thread_shared = Arc::clone(&shared);
        let join = std::thread::Builder::new()
            .name("bonooru-profiles".to_owned())
            .spawn(move || {
                let cv = &thread_shared.1;
                loop {
                    let (pending, request) = {
                        let mut slot = lock(&thread_shared);
                        while slot.write.is_none() && slot.requests.is_empty() && !slot.closed {
                            slot = cv.wait(slot).unwrap_or_else(PoisonError::into_inner);
                        }
                        if let Some(w) = slot.write.take() {
                            (Some(w), None)
                        } else if slot.closed {
                            break;
                        } else {
                            (None, slot.requests.pop_front())
                        }
                    };
                    let out = if let Some(w) = pending {
                        let mut result = run_write(&dir, &w, &mut write);
                        for delay in &retry_delays {
                            // Done, or refused for good (not retried).
                            if result
                                .as_ref()
                                .map_or_else(|r| r == BLOCKED_MESSAGE, |_| true)
                            {
                                break;
                            }
                            // Only a newer write ends the wait early: at
                            // shutdown the retries go on (review
                            // 2026-11-30), within the exit limit.
                            let slot = lock(&thread_shared);
                            let (slot, _) = cv
                                .wait_timeout_while(slot, *delay, |s| s.write.is_none())
                                .unwrap_or_else(PoisonError::into_inner);
                            if slot.write.is_some() {
                                break;
                            }
                            drop(slot);
                            result = run_write(&dir, &w, &mut write);
                        }
                        match result {
                            Ok(file) => ProfileOutcome::Saved {
                                file,
                                change: w.change,
                                resolved: load_from(&dir),
                                seq: w.seq,
                            },
                            Err(reason) => ProfileOutcome::WriteFailed {
                                change: w.change,
                                reason,
                                seq: w.seq,
                            },
                        }
                    } else if let Some(r) = request {
                        run_request(&dir, &r, &open, &mut write)
                    } else {
                        continue;
                    };
                    // Unbounded: never dropped (the UI drains every frame).
                    let _ = out_tx.send(out);
                    waker();
                }
            })?;
        Ok(Self {
            shared,
            results: out_rx,
            join: Some(join),
        })
    }

    fn alive(&self) -> bool {
        self.join.as_ref().is_some_and(|j| !j.is_finished())
    }

    /// Whether the thread still runs (false after a panic in it, or after
    /// [`Self::shut_down`]): the app then stops waiting for results.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.alive()
    }

    /// Hands a write to the thread, replacing a pending one not done yet.
    /// Never waits; false when the thread is gone.
    pub fn write(&self, w: ProfileWrite) -> bool {
        if !self.alive() {
            return false;
        }
        let mut slot = lock(&self.shared);
        if slot.closed {
            return false;
        }
        slot.write = Some(w);
        drop(slot);
        self.shared.1.notify_all();
        true
    }

    /// Queues a reload or an open (after any pending write). False when
    /// the thread is gone or [`RESULTS`] requests are waiting.
    pub fn request(&self, r: ProfileRequest) -> bool {
        if !self.alive() {
            return false;
        }
        let mut slot = lock(&self.shared);
        if slot.closed || slot.requests.len() >= RESULTS {
            return false;
        }
        slot.requests.push_back(r);
        drop(slot);
        self.shared.1.notify_all();
        true
    }

    /// The next result, if one is ready.
    pub fn try_take(&self) -> Option<ProfileOutcome> {
        self.results.try_recv().ok()
    }

    /// Ends the thread: the pending write (if any) is still done. Waits at
    /// most `limit`; false when the thread did not end in time.
    pub fn shut_down(&mut self, limit: Duration) -> bool {
        {
            let mut slot = lock(&self.shared);
            slot.closed = true;
            slot.requests.clear();
        }
        self.shared.1.notify_all();
        let Some(join) = self.join.take() else {
            return true;
        };
        let start = Instant::now();
        while !join.is_finished() {
            if start.elapsed() >= limit {
                self.join = Some(join);
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        join.join().is_ok()
    }
}

impl Drop for ProfileWorker {
    fn drop(&mut self) {
        let mut slot = lock(&self.shared);
        slot.closed = true;
        slot.requests.clear();
        drop(slot);
        self.shared.1.notify_all();
    }
}

/// The profile thread for `dir` with the [`WRITE_RETRY_DELAYS`].
///
/// # Errors
///
/// When the OS cannot start a thread.
pub fn spawn_worker(
    dir: PathBuf,
    open: Opener,
    waker: Box<dyn Fn() + Send>,
) -> std::io::Result<ProfileWorker> {
    ProfileWorker::spawn(dir, open, WRITE_RETRY_DELAYS.to_vec(), waker)
}

/// `saved file="<f>" field=<key> value=<n>`, or `saved file="<f>"
/// reset=defaults`.
#[must_use]
pub fn saved_line(file: &str, change: Change) -> String {
    match change {
        Change::Field(field, value) => format!(
            "saved file=\"{}\" field={} value={value}",
            detail(file),
            field.key()
        ),
        Change::Reset => format!("saved file=\"{}\" reset=defaults", detail(file)),
    }
}

/// `error reason="<text>"`.
#[must_use]
pub fn error_line(reason: &str) -> String {
    format!("error reason=\"{}\"", detail(reason))
}

/// The `profile` log lines of an open: `created file="<f>"` when the copy
/// was made first, then `opened file="<f>"`, or `open error
/// reason="<text>"` and `opened folder="<d>"`, or the `open error` alone.
#[must_use]
pub fn open_lines(opened: &Result<Opened, String>, created: Option<&Resolved>) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(Resolved {
        source: Source::User { file },
        ..
    }) = created
    {
        lines.push(format!("created file=\"{}\"", detail(file)));
    }
    match opened {
        Ok(Opened::File(path)) => {
            lines.push(format!("opened file=\"{}\"", detail(&file_name(path))));
        }
        Ok(Opened::Folder { path, reason }) => {
            lines.push(format!("open error reason=\"{}\"", detail(reason)));
            lines.push(format!("opened folder=\"{}\"", detail(&file_name(path))));
        }
        Err(reason) => lines.push(format!("open error reason=\"{}\"", detail(reason))),
    }
    lines
}
