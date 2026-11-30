//! Atomic file writes (Stories 5.12 and 5.13): the settings file and the
//! user's mapping-profile copy. The text goes to a new temp file of this
//! call next to the target (a name with the pid and a sequence number, so
//! two app instances never share one), is synced, then renamed over the
//! target. On any error the temp file is removed and the target is
//! untouched.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Temp files made by this process (with the pid, a name no other process
/// uses).
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The temp file number `seq` of this process next to `path`
/// (`<file name>.<pid>.<seq>.tmp`, e.g. `settings.toml.<pid>.<seq>.tmp`).
#[must_use]
pub fn temp_path(path: &Path, seq: u64) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| "settings.toml".into(), std::ffi::OsStr::to_os_string);
    name.push(format!(".{}.{seq}.tmp", std::process::id()));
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

/// Writes `bytes` to `path` atomically (the parent directory must exist).
///
/// # Errors
///
/// The OS message of the step that failed; the temp file is removed then.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let (tmp, mut f) = create_temp(path).map_err(|e| e.to_string())?;
    let write = || -> std::io::Result<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}
