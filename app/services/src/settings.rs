//! The app settings file (Story 5.12 D1, AD-17): `<config dir>/settings.toml`,
//! apart from the mapping profiles. Flat `key = value` lines, a strict subset
//! of TOML (booleans and integers only, `#` comments, blank lines), read and
//! written by hand: no `toml`/`serde` outside the core's profile module
//! (`core/tests/profile.rs::c30_one_parser`).
//!
//! Story 5.12 stores `song_rail` (the collapsed song panel); Story 5.13 adds
//! `countdown_s` and `preview_volume` (the Settings modal) with the same
//! reader and writer; Story 6.3 adds `skip_ready_confirm` ("Don't ask
//! again" on the readiness confirm). The file's other lines are kept verbatim and
//! in order on a rewrite. A file that cannot be read or parsed is ignored
//! (the defaults apply) and never overwritten until the owner changes a
//! setting. Then (review 2026-11-29) a line that could not be parsed is
//! written back commented out (`# ignored: <line>`), so the file loads on
//! the next launch, and a file that could not be read at all is first moved
//! aside to `settings.toml.bad`. That first rewrite of a file ignored for a
//! line writes every key with the session's values (review
//! 2026-11-30), so the file holds what the app used. Writes are atomic: a temp file with a name
//! of its own in the same directory, `sync_all`, then a rename over the
//! file. Saves run on a background thread ([`Saver`]), never on the UI
//! thread; only the newest pending save is kept.

use std::fs;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, bounded};

use crate::{atomic, profiles};

/// The largest settings file read; a bigger one is refused, never read whole.
pub const MAX_SETTINGS_BYTES: u64 = 64 * 1024;

/// The key of the collapsed song panel (Story 5.12).
pub const SONG_RAIL: &str = "song_rail";

/// The key of the countdown before a song starts on the Switch, in seconds
/// (Story 5.13).
pub const COUNTDOWN_S: &str = "countdown_s";

/// The key of the Listen preview volume, in percent (Story 5.13).
pub const PREVIEW_VOLUME: &str = "preview_volume";

/// The key of "Don't ask again" on the readiness confirm (Story 6.3):
/// `true` skips the "Ready to play?" dialog.
pub const SKIP_READY_CONFIRM: &str = "skip_ready_confirm";

/// The longest countdown, in seconds (0 is no countdown).
pub const COUNTDOWN_MAX: u8 = 5;

/// The countdown when the key is missing: 3 · 2 · 1.
pub const COUNTDOWN_DEFAULT: u8 = 3;

/// The loudest preview, in percent.
pub const VOLUME_MAX: u8 = 100;

/// The preview volume when the key is missing, in percent.
pub const VOLUME_DEFAULT: u8 = 80;

/// The settings the UI uses. Missing keys take these defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiSettings {
    /// The song panel is collapsed to the rail (below 1280 pt only).
    pub song_rail: bool,
    /// The countdown before a song starts on the Switch, 0 to
    /// [`COUNTDOWN_MAX`] seconds (stored now, read by Play in Epic 6).
    pub countdown_s: u8,
    /// The Listen preview volume, 0 to [`VOLUME_MAX`] percent.
    pub preview_volume: u8,
    /// "Don't ask again" was ticked on the readiness confirm (Story 6.3):
    /// Play skips the dialog.
    pub skip_ready_confirm: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            song_rail: false,
            countdown_s: COUNTDOWN_DEFAULT,
            preview_volume: VOLUME_DEFAULT,
            skip_ready_confirm: false,
        }
    }
}

impl UiSettings {
    /// The values as log fields: `song_rail=<b> countdown_s=<n>
    /// preview_volume=<n> skip_ready_confirm=<b>`.
    #[must_use]
    pub fn log_fields(&self) -> String {
        format!(
            "{SONG_RAIL}={} {COUNTDOWN_S}={} {PREVIEW_VOLUME}={} {SKIP_READY_CONFIRM}={}",
            self.song_rail, self.countdown_s, self.preview_volume, self.skip_ready_confirm
        )
    }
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
    /// The file was read but not understood (a line could not be parsed),
    /// so `values` are the defaults, not its lines' values: the first
    /// rewrite writes every key from `values` (review 2026-11-30), so
    /// the file and the session agree.
    pub ignored: bool,
}

/// The prefix of a line that could not be parsed, written back commented
/// out on a rewrite.
pub const IGNORED_PREFIX: &str = "# ignored: ";

impl SettingsFile {
    /// This file with `song_rail` set (see [`Self::with_value`]).
    #[must_use]
    pub fn with_song_rail(&self, on: bool) -> Self {
        self.with_value(
            SONG_RAIL,
            UiSettings {
                song_rail: on,
                ..self.values
            },
        )
    }

    /// This file with `countdown_s` set (clamped to [`COUNTDOWN_MAX`]; see
    /// [`Self::with_value`]).
    #[must_use]
    pub fn with_countdown_s(&self, seconds: u8) -> Self {
        let n = seconds.min(COUNTDOWN_MAX);
        self.with_value(
            COUNTDOWN_S,
            UiSettings {
                countdown_s: n,
                ..self.values
            },
        )
    }

    /// This file with `preview_volume` set (clamped to [`VOLUME_MAX`]; see
    /// [`Self::with_value`]).
    #[must_use]
    pub fn with_preview_volume(&self, percent: u8) -> Self {
        let n = percent.min(VOLUME_MAX);
        self.with_value(
            PREVIEW_VOLUME,
            UiSettings {
                preview_volume: n,
                ..self.values
            },
        )
    }

    /// This file with `skip_ready_confirm` set (see [`Self::with_value`]).
    #[must_use]
    pub fn with_skip_ready_confirm(&self, skip: bool) -> Self {
        self.with_value(
            SKIP_READY_CONFIRM,
            UiSettings {
                skip_ready_confirm: skip,
                ..self.values
            },
        )
    }

    /// This file with `key` set to its value in `values`: the first `key`
    /// line is replaced (its trailing `# comment` kept; any later `key`
    /// line is dropped), a line that could not be parsed (or a key given
    /// twice) is commented out (`# ignored: <line>`), every other line is
    /// kept as it was; with no `key` line, one is appended. When the file
    /// was [`Self::ignored`] at load, every key is written that way
    /// from `values` (the session's values; review 2026-11-30). The result
    /// always parses; `values` are the values it holds.
    fn with_value(&self, key: &str, values: UiSettings) -> Self {
        let all = [
            (SONG_RAIL, values.song_rail.to_string()),
            (COUNTDOWN_S, values.countdown_s.to_string()),
            (PREVIEW_VOLUME, values.preview_volume.to_string()),
            (SKIP_READY_CONFIRM, values.skip_ready_confirm.to_string()),
        ];
        let set: Vec<&(&str, String)> = all
            .iter()
            .filter(|(k, _)| self.ignored || *k == key)
            .collect();
        let mut lines = Vec::with_capacity(self.lines.len() + set.len());
        let mut placed: Vec<&str> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for line in &self.lines {
            if let Some(k) = line_key(line)
                && let Some((k, v)) = set.iter().find(|(s, _)| *s == k)
            {
                if !placed.contains(k) {
                    lines.push(replaced_line(line, k, v));
                    placed.push(k);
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
        for (k, v) in set {
            if !placed.contains(k) {
                lines.push(format!("{k} = {v}"));
            }
        }
        Self {
            lines,
            values,
            unreadable: self.unreadable,
            ignored: false,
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
    /// <log fields>` ([`UiSettings::log_fields`]) or `ignored
    /// reason="<text>"`.
    #[must_use]
    pub fn log_line(&self) -> String {
        match &self.outcome {
            Outcome::Loaded | Outcome::Missing => {
                format!("loaded {}", self.file.values.log_fields())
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

/// `saved <log fields>` ([`UiSettings::log_fields`]).
#[must_use]
pub fn saved_line(values: UiSettings) -> String {
    format!("saved {}", values.log_fields())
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

/// `key = value` in place of `line` (a `key` line), with the line's
/// trailing `# comment` kept (review 2026-11-30, as the profile editor).
fn replaced_line(line: &str, key: &str, value: &str) -> String {
    let comment = line.split_once('=').and_then(|(_, rest)| {
        let (before, comment) = rest.split_at(rest.find('#')?);
        let gap = before.strip_prefix(before.trim_end()).unwrap_or_default();
        let gap = if gap.is_empty() { " " } else { gap };
        Some(format!("{gap}{comment}"))
    });
    format!("{key} = {value}{}", comment.unwrap_or_default())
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
    check_known(k, value)?;
    Ok(Some((k, value)))
}

/// The rule of a key the app reads (other keys take any value).
fn check_known(k: &str, value: Value) -> Result<(), String> {
    match k {
        SONG_RAIL | SKIP_READY_CONFIRM if !matches!(value, Value::Bool(_)) => {
            Err(format!("{k} must be true or false"))
        }
        COUNTDOWN_S if int_in(value, COUNTDOWN_MAX).is_none() => Err(format!(
            "{COUNTDOWN_S} must be an integer from 0 to {COUNTDOWN_MAX}"
        )),
        PREVIEW_VOLUME if int_in(value, VOLUME_MAX).is_none() => Err(format!(
            "{PREVIEW_VOLUME} must be an integer from 0 to {VOLUME_MAX}"
        )),
        _ => Ok(()),
    }
}

/// Parses the text of a settings file: the lines (always all of them) and
/// the values, or the first problem (`line N: …`). A leading UTF-8 BOM is
/// dropped; CRLF line ends are read as LF (a rewrite writes LF).
///
/// # Errors
///
/// A line that is not blank, a comment or `key = value` with a boolean or
/// integer value; a `song_rail` or `skip_ready_confirm` that is not a
/// boolean; a `countdown_s` or
/// `preview_volume` that is not an integer in its range; a key given twice.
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
        // Checked by `check_line`; other keys are kept verbatim.
        match (k, value) {
            (SONG_RAIL, Value::Bool(b)) => values.song_rail = b,
            (SKIP_READY_CONFIRM, Value::Bool(b)) => values.skip_ready_confirm = b,
            (COUNTDOWN_S, v) => values.countdown_s = int_in(v, COUNTDOWN_MAX).unwrap_or_default(),
            (PREVIEW_VOLUME, v) => {
                values.preview_volume = int_in(v, VOLUME_MAX).unwrap_or_default();
            }
            _ => {}
        }
    }
    Ok(SettingsFile {
        lines,
        values,
        unreadable: false,
        ignored: false,
    })
}

/// An integer value from 0 to `max`.
fn int_in(value: Value, max: u8) -> Option<u8> {
    match value {
        Value::Int(i) => u8::try_from(i).ok().filter(|v| *v <= max),
        Value::Bool(_) => None,
    }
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
                    ignored: true,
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

pub use crate::atomic::temp_path;

/// Where an unreadable file is moved aside (`settings.toml.bad`).
#[must_use]
pub fn bad_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| "settings.toml".into(), std::ffi::OsStr::to_os_string);
    name.push(".bad");
    path.with_file_name(name)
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
    atomic::write(path, file.text().as_bytes())?;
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
