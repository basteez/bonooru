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
//! setting. Writes are atomic: a temp file in the same directory, `sync_all`,
//! then a rename over the file. Saves run on a background job thread
//! ([`spawn_saver`]), never on the UI thread.

use std::fs;
use std::io::{ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};

use crate::jobs::Jobs;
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
}

impl SettingsFile {
    /// This file with `song_rail` set: the first `song_rail` line is
    /// replaced (any later one is dropped), every other line is kept as it
    /// was; with no such line, one is appended.
    #[must_use]
    pub fn with_song_rail(&self, on: bool) -> Self {
        let new_line = format!("{SONG_RAIL} = {on}");
        let mut lines = Vec::with_capacity(self.lines.len() + 1);
        let mut placed = false;
        for line in &self.lines {
            if line_key(line) == Some(SONG_RAIL) {
                if !placed {
                    lines.push(new_line.clone());
                    placed = true;
                }
            } else {
                lines.push(line.clone());
            }
        }
        if !placed {
            lines.push(new_line);
        }
        Self {
            lines,
            values: UiSettings { song_rail: on },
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

/// Parses the text of a settings file: the lines (always all of them) and
/// the values, or the first problem (`line N: …`).
///
/// # Errors
///
/// A line that is not blank, a comment or `key = value` with a boolean or
/// integer value; a `song_rail` that is not a boolean; a key given twice.
pub fn parse(text: &str) -> Result<SettingsFile, (Vec<String>, String)> {
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut values = UiSettings::default();
    let mut seen: Vec<&str> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            return Err((lines.clone(), format!("line {n}: not key = value")));
        };
        let k = k.trim();
        if !is_key(k) {
            return Err((lines.clone(), format!("line {n}: bad key")));
        }
        let Some(value) = parse_value(v) else {
            return Err((
                lines.clone(),
                format!("line {n}: {k} is not a boolean or an integer"),
            ));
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
    Ok(SettingsFile { lines, values })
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
/// reason), its readable lines kept for a later rewrite.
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
                },
                outcome: Outcome::Ignored(reason),
            },
        },
        Err(reason) => Loaded {
            file: SettingsFile::default(),
            outcome: Outcome::Ignored(reason),
        },
    }
}

/// The temp file next to `path` (`settings.toml.tmp`).
#[must_use]
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| "settings.toml".into(), std::ffi::OsStr::to_os_string);
    name.push(".tmp");
    path.with_file_name(name)
}

/// Writes `file` to `path` atomically: the parent directory is created if
/// needed, the text goes to [`temp_path`], is synced, then renamed over
/// `path`. On any error the temp file is removed and `path` is untouched.
///
/// # Errors
///
/// The OS message of the step that failed.
pub fn save_to(path: &Path, file: &SettingsFile) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = temp_path(path);
    let write = || -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(file.text().as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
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
    pub fn save(&self, file: &SettingsFile) -> Result<(), String> {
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

/// The result of one save: the values written, or why it failed.
pub type SaveResult = Result<UiSettings, String>;

/// The save job thread (`bonooru-settings`): each submitted file is saved
/// to `store` in order; `waker` runs after each result (the UI's repaint).
///
/// # Errors
///
/// When the OS cannot start a thread.
pub fn spawn_saver(
    store: Store,
    waker: Box<dyn Fn() + Send>,
) -> std::io::Result<Jobs<SettingsFile, SaveResult>> {
    Jobs::spawn(
        "bonooru-settings",
        move |file: SettingsFile| store.save(&file).map(|()| file.values),
        waker,
    )
}
