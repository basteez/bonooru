//! The app settings file (Story 5.12 D1, AD-17): `<config dir>/settings.toml`,
//! apart from the mapping profiles. Flat `key = value` lines, a strict subset
//! of TOML (booleans and integers only, `#` comments, blank lines), read and
//! written by hand: no `toml`/`serde` outside the core's profile module
//! (`core/tests/profile.rs::c30_one_parser`).
//!
//! Story 5.12 stores `song_rail` (the collapsed song panel); Story 5.13 adds
//! keys with the same reader. The file's other lines are kept verbatim and
//! in order on a rewrite. A file that cannot be read or parsed is ignored
//! (the defaults apply) and never overwritten until the owner changes a
//! setting. Then (review 2026-11-29) a line that could not be parsed is
//! written back commented out (`# ignored: <line>`), so the file loads on
//! the next launch, and a file that could not be read at all is first moved
//! aside to `settings.toml.bad`. Writes are atomic: a temp file with a name
//! of its own in the same directory, `sync_all`, then a rename over the
//! file. Saves run on a background thread ([`Saver`]), never on the UI
//! thread; only the newest pending save is kept.

use std::fs;
use std::io::{ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, bounded};

use crate::profiles;

/// The largest settings file read; a bigger one is refused, never read whole.
pub const MAX_SETTINGS_BYTES: u64 = 64 * 1024;

/// The key of the collapsed song panel (Story 5.12).
pub const SONG_RAIL: &str = "song_rail";

/// The settings the UI uses. Missing keys take these defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiSettings {
    /// The song panel is collapsed to the rail (below 1280 pt only).
    pub song_rail: bool,
}

/// The file as read: its lines (kept verbatim on a rewrite) and the values
/// the app understood.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsFile {
    pub lines: Vec<String>,
    pub values: UiSettings,
    /// The file on disk could not be read (too large, not UTF-8, no
    /// permission): a save first moves it aside to [`bad_path`].
    pub unreadable: bool,
}

/// The prefix of a line that could not be parsed, written back commented
/// out on a rewrite.
pub const IGNORED_PREFIX: &str = "# ignored: ";

impl SettingsFile {
    /// This file with `song_rail` set: the first `song_rail` line is
    /// replaced (any later one is dropped), a line that could not be parsed
    /// (or a key given twice) is commented out (`# ignored: <line>`), every
    /// other line is kept as it was; with no `song_rail` line, one is
    /// appended. The result always parses.
    #[must_use]
    pub fn with_song_rail(&self, on: bool) -> Self {
        let new_line = format!("{SONG_RAIL} = {on}");
        let mut lines = Vec::with_capacity(self.lines.len() + 1);
        let mut placed = false;
        let mut seen: Vec<&str> = Vec::new();
        for line in &self.lines {
            if line_key(line) == Some(SONG_RAIL) {
                if !placed {
                    lines.push(new_line.clone());
                    placed = true;
                }
                continue;
            }
            match check_line(line) {
                Ok(None) => lines.push(line.clone()),
                Ok(Some((k, _))) if !seen.contains(&k) => {
                    seen.push(k);
                    lines.push(line.clone());
                }
                Ok(Some(_)) | Err(_) => lines.push(format!("{IGNORED_PREFIX}{line}")),
            }
        }
        if !placed {
            lines.push(new_line);
        }
        Self {
            lines,
            values: UiSettings { song_rail: on },
            unreadable: self.unreadable,
        }
    }

    /// The file's text: every line followed by a newline.
    #[must_use]
    pub fn text(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.push_str(l);
            s.push('\n');
        }
        s
    }
}

/// How the file was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Read and understood.
    Loaded,
    /// No file (or no config dir): the defaults.
    Missing,
    /// Unreadable or not understood: the defaults, and why.
    Ignored(String),
}

/// What [`load_from`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub file: SettingsFile,
    pub outcome: Outcome,
}

impl Loaded {
    /// The `settings` log line (without the kind tag): `loaded
    /// song_rail=<b>` or `ignored reason="<text>"`.
    #[must_use]
    pub fn log_line(&self) -> String {
        match &self.outcome {
            Outcome::Loaded | Outcome::Missing => {
                format!("loaded song_rail={}", self.file.values.song_rail)
            }
            Outcome::Ignored(reason) => ignored_line(reason),
        }
    }
}

/// `ignored reason="<text>"`.
#[must_use]
pub fn ignored_line(reason: &str) -> String {
    format!("ignored reason=\"{}\"", profiles::detail(reason))
}

/// `saved song_rail=<b>`.
#[must_use]
pub fn saved_line(values: UiSettings) -> String {
    format!("saved song_rail={}", values.song_rail)
}

/// `error reason="<text>"`.
#[must_use]
pub fn error_line(reason: &str) -> String {
    format!("error reason=\"{}\"", profiles::detail(reason))
}

/// `moved to=settings.toml.bad reason="<text>"`: the unreadable file was
/// moved aside before the save.
#[must_use]
pub fn moved_line(reason: &str) -> String {
    format!(
        "moved to=settings.toml.bad reason=\"{}\"",
        profiles::detail(reason)
    )
}

/// The key of a `key = value` line, if it has the shape of one.
fn line_key(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let (k, _) = t.split_once('=')?;
    let k = k.trim();
    is_key(k).then_some(k)
}

fn is_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A value: a boolean or an integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Bool(bool),
    Int(i64),
}

fn parse_value(raw: &str) -> Option<Value> {
    // A trailing comment after the value.
    let v = raw.split_once('#').map_or(raw, |(v, _)| v).trim();
    match v {
        "true" => Some(Value::Bool(true)),
        "false" => Some(Value::Bool(false)),
        _ => {
            let digits = v.strip_prefix(['+', '-']).unwrap_or(v);
            if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            v.parse().ok().map(Value::Int)
        }
    }
}

/// One line: blank or a comment (`None`), a `key = value` entry, or what
/// is wrong with it.
fn check_line(line: &str) -> Result<Option<(&str, Value)>, String> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let Some((k, v)) = t.split_once('=') else {
        return Err("not key = value".to_owned());
    };
    let k = k.trim();
    if !is_key(k) {
        return Err("bad key".to_owned());
    }
    let Some(value) = parse_value(v) else {
        return Err(format!("{k} is not a boolean or an integer"));
    };
    Ok(Some((k, value)))
}

/// Parses the text of a settings file: the lines (always all of them) and
/// the values, or the first problem (`line N: …`). A leading UTF-8 BOM is
/// dropped; CRLF line ends are read as LF (a rewrite writes LF).
///
/// # Errors
///
/// A line that is not blank, a comment or `key = value` with a boolean or
/// integer value; a `song_rail` that is not a boolean; a key given twice.
pub fn parse(text: &str) -> Result<SettingsFile, (Vec<String>, String)> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut values = UiSettings::default();
    let mut seen: Vec<&str> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        let (k, value) = match check_line(line) {
            Ok(None) => continue,
            Ok(Some(entry)) => entry,
            Err(problem) => return Err((lines.clone(), format!("line {n}: {problem}"))),
        };
        if seen.contains(&k) {
            return Err((lines.clone(), format!("line {n}: {k} given twice")));
        }
        seen.push(k);
        if k == SONG_RAIL {
            match value {
                Value::Bool(b) => values.song_rail = b,
                Value::Int(_) => {
                    return Err((
                        lines.clone(),
                        format!("line {n}: {SONG_RAIL} must be true or false"),
                    ));
                }
            }
        }
        // Other keys: kept for Story 5.13, verbatim.
    }
    Ok(SettingsFile {
        lines,
        values,
        unreadable: false,
    })
}

/// Reads `path`: a regular file of at most [`MAX_SETTINGS_BYTES`] in UTF-8.
fn read(path: &Path) -> Result<Option<String>, String> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > MAX_SETTINGS_BYTES {
        return Err(format!("larger than {MAX_SETTINGS_BYTES} bytes"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_SETTINGS_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(format!("larger than {MAX_SETTINGS_BYTES} bytes"));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "not UTF-8".to_owned())
}

/// Loads the settings at `path`. A missing file is the defaults; a file
/// that cannot be read or parsed is ignored (the defaults, with the
/// reason), its readable lines kept for a later rewrite; a file that could
/// not be read is marked `unreadable` (a save moves it aside first).
#[must_use]
pub fn load_from(path: &Path) -> Loaded {
    match read(path) {
        Ok(None) => Loaded {
            file: SettingsFile::default(),
            outcome: Outcome::Missing,
        },
        Ok(Some(text)) => match parse(&text) {
            Ok(file) => Loaded {
                file,
                outcome: Outcome::Loaded,
            },
            Err((lines, reason)) => Loaded {
                file: SettingsFile {
                    lines,
                    values: UiSettings::default(),
                    unreadable: false,
                },
                outcome: Outcome::Ignored(reason),
            },
        },
        Err(reason) => Loaded {
            file: SettingsFile {
                unreadable: true,
                ..SettingsFile::default()
            },
            outcome: Outcome::Ignored(reason),
        },
    }
}

/// Temp files made by this process (with the pid, a name no other process
/// uses).
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The temp file number `seq` of this process next to `path`
/// (`settings.toml.<pid>.<seq>.tmp`).
#[must_use]
pub fn temp_path(path: &Path, seq: u64) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| "settings.toml".into(), std::ffi::OsStr::to_os_string);
    name.push(format!(".{}.{seq}.tmp", std::process::id()));
    path.with_file_name(name)
}

/// Where an unreadable file is moved aside (`settings.toml.bad`).
#[must_use]
pub fn bad_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| "settings.toml".into(), std::ffi::OsStr::to_os_string);
    name.push(".bad");
    path.with_file_name(name)
}

/// A new temp file next to `path`, created by this call (never one that
/// exists already).
fn create_temp(path: &Path) -> std::io::Result<(PathBuf, fs::File)> {
    let mut last = None;
    for _ in 0..8 {
        let tmp = temp_path(path, TEMP_SEQ.fetch_add(1, Ordering::Relaxed));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => return Ok((tmp, f)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::from(ErrorKind::AlreadyExists)))
}

/// What a save did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The values written.
    pub values: UiSettings,
    /// The unreadable file was moved aside first, and why it was unreadable.
    pub moved_aside: Option<String>,
}

/// Writes `file` to `path` atomically: the parent directory is created if
/// needed, the text goes to a new temp file of this call ([`temp_path`]),
/// is synced, then renamed over `path`. On any error the temp file is
/// removed and `path` is untouched. For a file marked `unreadable` that
/// still cannot be read, the file is first moved aside to [`bad_path`]
/// (replacing an older one); if that fails, nothing is written.
///
/// # Errors
///
/// The OS message of the step that failed.
pub fn save_to(path: &Path, file: &SettingsFile) -> Result<Saved, String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut moved_aside = None;
    if file.unreadable
        && let Err(reason) = read(path)
    {
        fs::rename(path, bad_path(path))
            .map_err(|e| format!("cannot move the unreadable file aside: {e}"))?;
        moved_aside = Some(reason);
    }
    let (tmp, mut f) = create_temp(path).map_err(|e| e.to_string())?;
    let write = || -> std::io::Result<()> {
        f.write_all(file.text().as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(Saved {
        values: file.values,
        moved_aside,
    })
}

/// Where the settings live: the real `<config dir>/settings.toml`, a test's
/// path, or nowhere (no config dir).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    path: Option<PathBuf>,
}

impl Store {
    /// The real file (`profiles::settings_path()`).
    #[must_use]
    pub fn real() -> Self {
        Self {
            path: profiles::settings_path(),
        }
    }

    /// A file at `path` (tests: a temp dir).
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// No file: loads the defaults, every save fails.
    #[must_use]
    pub fn none() -> Self {
        Self { path: None }
    }

    /// The path, if any.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Loads the settings (the defaults with no path).
    #[must_use]
    pub fn load(&self) -> Loaded {
        match &self.path {
            Some(p) => load_from(p),
            None => Loaded {
                file: SettingsFile::default(),
                outcome: Outcome::Missing,
            },
        }
    }

    /// Saves `file`.
    ///
    /// # Errors
    ///
    /// No config dir, or the write failed.
    pub fn save(&self, file: &SettingsFile) -> Result<Saved, String> {
        match &self.path {
            Some(p) => save_to(p, file),
            None => Err("no config directory".to_owned()),
        }
    }
}

/// Loads the real settings file.
#[must_use]
pub fn load() -> Loaded {
    Store::real().load()
}

/// The result of one save: what was written, or why it failed.
pub type SaveResult = Result<Saved, String>;

/// Results waiting for the UI; more are dropped (the file is what counts).
pub const RESULTS: usize = 16;

/// The waits before each retry of a failed save (on the saver thread; a
/// newer save or the shutdown ends them early).
pub const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(100), Duration::from_millis(500)];

#[derive(Default)]
struct Slot {
    /// The newest file not saved yet (each save carries the whole file, so
    /// an older pending one is replaced).
    pending: Option<SettingsFile>,
    closed: bool,
}

type Shared = Arc<(Mutex<Slot>, Condvar)>;

fn lock(shared: &Shared) -> MutexGuard<'_, Slot> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The settings save thread (`bonooru-settings`): one pending file at a
/// time, the newest; a failed save is retried after each of the retry
/// delays (the UI logs the last result); at shutdown the pending file is
/// still written.
#[derive(Debug)]
pub struct Saver {
    shared: Shared,
    results: Receiver<SaveResult>,
    join: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Slot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slot")
            .field("pending", &self.pending.is_some())
            .field("closed", &self.closed)
            .finish()
    }
}

impl Saver {
    /// Starts the thread running `save` on the newest submitted file;
    /// `retry_delays` are the waits before each retry of a failed save;
    /// `waker` runs after each result (the UI's repaint).
    ///
    /// # Errors
    ///
    /// When the OS cannot start a thread.
    pub fn spawn(
        mut save: impl FnMut(&SettingsFile) -> SaveResult + Send + 'static,
        retry_delays: Vec<Duration>,
        waker: Box<dyn Fn() + Send>,
    ) -> std::io::Result<Self> {
        let shared: Shared = Arc::default();
        let (out_tx, out_rx) = bounded::<SaveResult>(RESULTS);
        let thread_shared = Arc::clone(&shared);
        let join = std::thread::Builder::new()
            .name("bonooru-settings".to_owned())
            .spawn(move || {
                let cv = &thread_shared.1;
                loop {
                    let file = {
                        let mut slot = lock(&thread_shared);
                        while slot.pending.is_none() && !slot.closed {
                            slot = cv.wait(slot).unwrap_or_else(PoisonError::into_inner);
                        }
                        match slot.pending.take() {
                            Some(f) => f,
                            None => break,
                        }
                    };
                    let mut result = save(&file);
                    for delay in &retry_delays {
                        if result.is_ok() {
                            break;
                        }
                        let slot = lock(&thread_shared);
                        let (slot, _) = cv
                            .wait_timeout_while(slot, *delay, |s| s.pending.is_none() && !s.closed)
                            .unwrap_or_else(PoisonError::into_inner);
                        if slot.pending.is_some() || slot.closed {
                            // A newer file replaces this one; at shutdown
                            // no more waiting.
                            break;
                        }
                        drop(slot);
                        result = save(&file);
                    }
                    let _ = out_tx.try_send(result);
                    waker();
                }
            })?;
        Ok(Self {
            shared,
            results: out_rx,
            join: Some(join),
        })
    }

    /// Hands `file` to the thread, replacing a pending one not saved yet.
    /// Never waits on a save; false when the thread is gone.
    pub fn submit(&self, file: SettingsFile) -> bool {
        if !self.join.as_ref().is_some_and(|j| !j.is_finished()) {
            return false;
        }
        let mut slot = lock(&self.shared);
        if slot.closed {
            return false;
        }
        slot.pending = Some(file);
        drop(slot);
        self.shared.1.notify_all();
        true
    }

    /// The next result, if one is ready.
    pub fn try_take(&self) -> Option<SaveResult> {
        self.results.try_recv().ok()
    }

    /// Ends the thread: the pending file (if any) is still saved, then the
    /// thread stops. Waits at most `limit`; false when the thread did not
    /// end in time (it is left to finish on its own).
    pub fn shut_down(&mut self, limit: Duration) -> bool {
        lock(&self.shared).closed = true;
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

impl Drop for Saver {
    fn drop(&mut self) {
        // The thread saves what is pending, then ends by itself.
        lock(&self.shared).closed = true;
        self.shared.1.notify_all();
    }
}

/// The save thread for `store` with the [`RETRY_DELAYS`]; `waker` runs
/// after each result (the UI's repaint).
///
/// # Errors
///
/// When the OS cannot start a thread.
pub fn spawn_saver(store: Store, waker: Box<dyn Fn() + Send>) -> std::io::Result<Saver> {
    Saver::spawn(move |file| store.save(file), RETRY_DELAYS.to_vec(), waker)
}
