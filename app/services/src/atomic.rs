//! Atomic file writes (Stories 5.12 and 5.13): the settings file and the
//! user's mapping-profile copy. The text goes to a new temp file of this
//! call next to the target (a name with the pid and a sequence number, so
//! two app instances never share one), is synced, then renamed over the
//! target. On any error the temp file is removed and the target is
//! untouched. A symlink at the target is followed (its target is replaced,
//! the link stays) and the old file's permissions are kept (review
//! 2026-11-30).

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

/// Where a write of `path` goes: `path` itself, or the file a symlink at
/// `path` points to (review 2026-11-30: the rename replaces the file the
/// link names, so the link stays a link), with the permissions of the file
/// it replaces (none for a new file).
fn resolve(path: &Path) -> std::io::Result<(PathBuf, Option<fs::Permissions>)> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok((path.to_path_buf(), None)),
        Err(e) => Err(e),
        Ok(m) if m.file_type().is_symlink() => {
            let target = fs::canonicalize(path)?;
            let perms = fs::metadata(&target)?.permissions();
            Ok((target, Some(perms)))
        }
        Ok(m) => Ok((path.to_path_buf(), Some(m.permissions()))),
    }
}

/// Writes `bytes` to `path` atomically (the parent directory must exist).
/// A symlink at `path` is followed: its target is replaced, the link kept.
/// The new file gets the permissions of the one it replaces.
///
/// # Errors
///
/// The OS message of the step that failed; the temp file is removed then.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let (path, perms) = resolve(path).map_err(|e| e.to_string())?;
    let path = path.as_path();
    let (tmp, mut f) = create_temp(path).map_err(|e| e.to_string())?;
    let write = || -> std::io::Result<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if let Some(p) = perms {
            fs::set_permissions(&tmp, p)?;
        }
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}
