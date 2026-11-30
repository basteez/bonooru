//! C.45 (Story 5.13 AC 5, AC 6, D2, D6): the user-copy writer of
//! `ocb_services::profiles`: the target (in use, create, blocked), the
//! atomic write, the profile thread (writes, reset, reload, open), "Open
//! profile file" (the file, else its folder) and the log lines. Temp dirs
//! only (a fresh one per test, removed on drop), never the real config dir;
//! the opener is always a fake (nothing is launched). Results are waited
//! for with a bounded poll, no sleep (E4-A4).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ocb_core::profile::{self, ProfileEvent, Source, TimingField};
use ocb_services::profiles::{
    self, BLOCKED_MESSAGE, BUNDLED, BUNDLED_FILE, Change, OpenTarget, Opened, Opener,
    ProfileOutcome, ProfileRequest, ProfileWorker, ProfileWrite, Target,
};

/// A fresh temp dir with a `profiles` dir path inside (not created), removed
/// on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ocb-c45-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn profiles(&self) -> PathBuf {
        self.0.join("profiles")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".tmp"))
                .collect()
        })
        .unwrap_or_default()
}

/// A fake opener: records each path; fails for the paths in `fail`.
fn fake_opener(fail: Vec<PathBuf>) -> (Opener, Arc<Mutex<Vec<PathBuf>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::clone(&calls);
    let open: Opener = Box::new(move |p: &Path| {
        rec.lock().unwrap().push(p.to_path_buf());
        if fail.iter().any(|f| f == p) {
            Err("no app for this file".to_owned())
        } else {
            Ok(())
        }
    });
    (open, calls)
}

/// Takes `n` results (20 s bound, `yield_now`).
fn take(w: &ProfileWorker, n: usize) -> Vec<ProfileOutcome> {
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while got.len() < n && Instant::now() < deadline {
        match w.try_take() {
            Some(r) => got.push(r),
            None => std::thread::yield_now(),
        }
    }
    assert_eq!(got.len(), n, "{got:?}");
    got
}

fn with(text: &str, field: TimingField, value: u32) -> String {
    profile::with_timing(text, field, value).unwrap()
}

fn write(source: Source, text: String, change: Change) -> ProfileWrite {
    ProfileWrite {
        source,
        text,
        change,
    }
}

/// The target: the user copy in use; else a new copy with the bundled
/// name; a file of that name not in use is never a target.
#[test]
fn c45_user_copy_target() {
    let d = TempDir::new("target");
    let dir = d.profiles();
    assert_eq!(BUNDLED_FILE, "oot-switch2-1.1.1.toml");
    let user = Source::User {
        file: "mine.toml".to_owned(),
    };
    assert_eq!(
        profiles::user_copy_target(&user, &dir),
        Target::InUse(dir.join("mine.toml"))
    );
    // No dir yet: create.
    assert_eq!(
        profiles::user_copy_target(&Source::Bundled, &dir),
        Target::Create(dir.join(BUNDLED_FILE))
    );
    // A refused file with the bundled name: blocked.
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(BUNDLED_FILE), "schema = 99\n").unwrap();
    let r = profiles::load_from(&dir);
    assert_eq!(r.source, Source::Bundled);
    assert_eq!(
        profiles::user_copy_target(&r.source, &dir),
        Target::Blocked(dir.join(BUNDLED_FILE))
    );
    // Another identity with the bundled name: blocked too.
    let other = BUNDLED.replacen("name = \"OoT Switch 2\"", "name = \"Other\"", 1);
    assert_ne!(other, BUNDLED);
    fs::write(dir.join(BUNDLED_FILE), &other).unwrap();
    let r = profiles::load_from(&dir);
    assert_eq!(r.source, Source::Bundled);
    assert_eq!(
        profiles::user_copy_target(&r.source, &dir),
        Target::Blocked(dir.join(BUNDLED_FILE))
    );
}

/// The atomic write: the dir created, the text written whole, a temp file
/// never left (also when the rename fails), the old file kept on failure.
#[test]
fn c45_write_user_copy() {
    let d = TempDir::new("write");
    let path = d.profiles().join(BUNDLED_FILE);
    let text = with(BUNDLED, TimingField::MinPressFrames, 4);
    profiles::write_user_copy(&path, &text).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert!(temp_files(&d.profiles()).is_empty());
    // The temp name is not a profile candidate.
    let tmp = ocb_services::settings::temp_path(&path, 3);
    assert!(!profiles::is_candidate(
        &tmp.file_name().unwrap().to_string_lossy()
    ));
    // The rename fails (a non-empty dir in the way): the temp file removed.
    let blocked = d.profiles().join("dir.toml");
    fs::create_dir_all(blocked.join("x")).unwrap();
    assert!(profiles::write_user_copy(&blocked, &text).is_err());
    assert!(temp_files(&d.profiles()).is_empty());
    assert!(blocked.join("x").is_dir());
    // The written copy is the one in use.
    let r = profiles::load_from(&d.profiles());
    assert_eq!(
        r.source,
        Source::User {
            file: BUNDLED_FILE.to_owned()
        }
    );
    assert_eq!(r.profile.timing.min_press_frames, 4);
    assert_eq!(r.text, text);
}

/// `open_target`: the copy in use, else the first refused file, else a new
/// copy of the bundled default; `open_in_system` opens the file, else its
/// folder (the reason kept), else reports both.
#[test]
fn c45_open_target_and_open_in_system() {
    let d = TempDir::new("open");
    let dir = d.profiles();
    let r = profiles::load_from(&dir);
    assert_eq!(
        profiles::open_target(&r, &dir),
        OpenTarget::CreateFromBundled(dir.join(BUNDLED_FILE))
    );
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("b-broken.toml"), "schema = = 1").unwrap();
    fs::write(dir.join("c-broken.toml"), "schema = 99").unwrap();
    let r = profiles::load_from(&dir);
    assert!(r.refusal_message().is_some());
    assert_eq!(
        profiles::open_target(&r, &dir),
        OpenTarget::File(dir.join("b-broken.toml"))
    );
    fs::write(dir.join("mine.toml"), BUNDLED).unwrap();
    let r = profiles::load_from(&dir);
    assert!(matches!(r.events[0], ProfileEvent::Refused { .. }));
    assert_eq!(
        profiles::open_target(&r, &dir),
        OpenTarget::File(dir.join("mine.toml"))
    );
    // The file opens.
    let file = dir.join("mine.toml");
    let (open, calls) = fake_opener(vec![]);
    assert_eq!(
        profiles::open_in_system(&file, &*open),
        Ok(Opened::File(file.clone()))
    );
    assert_eq!(*calls.lock().unwrap(), std::slice::from_ref(&file));
    // The file fails: the folder.
    let (open, calls) = fake_opener(vec![file.clone()]);
    assert_eq!(
        profiles::open_in_system(&file, &*open),
        Ok(Opened::Folder {
            path: dir.clone(),
            reason: "no app for this file".to_owned()
        })
    );
    assert_eq!(*calls.lock().unwrap(), [file.clone(), dir.clone()]);
    // Both fail.
    let (open, _) = fake_opener(vec![file.clone(), dir.clone()]);
    assert_eq!(
        profiles::open_in_system(&file, &*open),
        Err("no app for this file; the folder: no app for this file".to_owned())
    );
}

/// The thread: a field write creates the copy from the bundled text, then
/// writes the copy in use; the profile is re-read after each; a reload asked
/// after a write sees it; Reset writes the five bundled values; a write to
/// a file not in use is refused and leaves it as it was.
#[test]
fn c45_worker_writes_and_reloads() {
    let d = TempDir::new("worker");
    let dir = d.profiles();
    let (open, _) = fake_opener(vec![]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    let text = with(BUNDLED, TimingField::MinPressFrames, 4);
    assert!(w.write(write(
        Source::Bundled,
        text.clone(),
        Change::Field(TimingField::MinPressFrames, 4)
    )));
    assert!(w.request(ProfileRequest::Reload));
    let got = take(&w, 2);
    let ProfileOutcome::Saved {
        file,
        change,
        resolved,
    } = &got[0]
    else {
        panic!("{got:?}");
    };
    assert_eq!(file, BUNDLED_FILE);
    assert_eq!(*change, Change::Field(TimingField::MinPressFrames, 4));
    assert_eq!(
        resolved.source,
        Source::User {
            file: BUNDLED_FILE.to_owned()
        }
    );
    assert_eq!(resolved.profile.timing.min_press_frames, 4);
    let ProfileOutcome::Loaded(reloaded) = &got[1] else {
        panic!("{got:?}");
    };
    assert_eq!(reloaded.profile.timing.min_press_frames, 4);
    assert_eq!(fs::read_to_string(dir.join(BUNDLED_FILE)).unwrap(), text);
    // The copy in use, a second field.
    let user = resolved.source.clone();
    let text2 = with(&text, TimingField::MaxSustainMs, 5000);
    assert!(w.write(write(
        user.clone(),
        text2.clone(),
        Change::Field(TimingField::MaxSustainMs, 5000)
    )));
    let got = take(&w, 1);
    assert!(
        matches!(&got[0], ProfileOutcome::Saved { resolved, .. } if resolved.profile.timing.max_sustain_ms == 5000),
        "{got:?}"
    );
    // Reset: the five bundled values, other lines as they were.
    let bundled_timing = profiles::bundled_only().profile.timing;
    let reset = profile::reset_timing(&text2, &bundled_timing).unwrap();
    assert!(w.write(write(user, reset.clone(), Change::Reset)));
    let got = take(&w, 1);
    let ProfileOutcome::Saved { resolved, .. } = &got[0] else {
        panic!("{got:?}");
    };
    assert_eq!(resolved.profile.timing, bundled_timing);
    assert_eq!(fs::read_to_string(dir.join(BUNDLED_FILE)).unwrap(), reset);
    assert_eq!(reset, BUNDLED);
    // Blocked: a refused file with the bundled name is never overwritten.
    fs::write(dir.join(BUNDLED_FILE), "schema = 99\n").unwrap();
    assert!(w.write(write(
        Source::Bundled,
        text.clone(),
        Change::Field(TimingField::MinPressFrames, 4)
    )));
    let got = take(&w, 1);
    assert_eq!(
        got[0],
        ProfileOutcome::WriteFailed {
            change: Change::Field(TimingField::MinPressFrames, 4),
            reason: BLOCKED_MESSAGE.to_owned()
        }
    );
    assert_eq!(
        fs::read_to_string(dir.join(BUNDLED_FILE)).unwrap(),
        "schema = 99\n"
    );
    assert_eq!(
        BLOCKED_MESSAGE,
        "A profile file with this name exists but is not in use."
    );
    assert!(w.shut_down(Duration::from_secs(20)));
    assert!(!w.request(ProfileRequest::Reload), "the thread is gone");
}

/// The thread: a failed write is retried, then reported; the newest
/// pending write wins; the pending write is still done at shutdown.
#[test]
fn c45_worker_retry_and_shutdown() {
    let d = TempDir::new("retry");
    let dir = d.profiles();
    // A non-empty dir where the copy should be: every write fails.
    fs::create_dir_all(dir.join("mine.toml").join("x")).unwrap();
    let (open, _) = fake_opener(vec![]);
    let mut w =
        ProfileWorker::spawn(dir.clone(), open, vec![Duration::ZERO], Box::new(|| {})).unwrap();
    let user = Source::User {
        file: "mine.toml".to_owned(),
    };
    assert!(w.write(write(user.clone(), BUNDLED.to_owned(), Change::Reset)));
    let got = take(&w, 1);
    assert!(
        matches!(&got[0], ProfileOutcome::WriteFailed { change: Change::Reset, reason } if !reason.is_empty()),
        "{got:?}"
    );
    assert!(temp_files(&dir).is_empty());
    assert!(w.shut_down(Duration::from_secs(20)));
    // Shutdown with a pending write: written before the thread ends.
    fs::remove_dir_all(dir.join("mine.toml")).unwrap();
    let (open, _) = fake_opener(vec![]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    for v in [4, 5, 6] {
        assert!(w.write(write(
            user.clone(),
            with(BUNDLED, TimingField::MinPressFrames, v),
            Change::Field(TimingField::MinPressFrames, v)
        )));
    }
    assert!(w.shut_down(Duration::from_secs(20)));
    assert_eq!(
        fs::read_to_string(dir.join("mine.toml")).unwrap(),
        with(BUNDLED, TimingField::MinPressFrames, 6)
    );
}

/// "Open profile file" on the thread: with no copy, the copy is created
/// from the bundled text, then opened (the profile re-read); an existing
/// file is opened as it is; when the file cannot be opened, its folder is.
#[test]
fn c45_worker_open() {
    let d = TempDir::new("wopen");
    let dir = d.profiles();
    let copy = dir.join(BUNDLED_FILE);
    let (open, calls) = fake_opener(vec![]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    let r = profiles::load_from(&dir);
    assert!(w.request(ProfileRequest::Open(profiles::open_target(&r, &dir))));
    let got = take(&w, 1);
    let ProfileOutcome::Opened { opened, created } = &got[0] else {
        panic!("{got:?}");
    };
    assert_eq!(opened, &Ok(Opened::File(copy.clone())));
    let created = created.as_ref().unwrap();
    assert_eq!(
        created.source,
        Source::User {
            file: BUNDLED_FILE.to_owned()
        }
    );
    assert_eq!(fs::read_to_string(&copy).unwrap(), BUNDLED);
    assert_eq!(*calls.lock().unwrap(), std::slice::from_ref(&copy));
    // Again: the copy exists, nothing created.
    assert!(
        w.request(ProfileRequest::Open(OpenTarget::CreateFromBundled(
            copy.clone()
        )))
    );
    let got = take(&w, 1);
    assert_eq!(
        got[0],
        ProfileOutcome::Opened {
            opened: Ok(Opened::File(copy.clone())),
            created: None
        }
    );
    assert!(w.shut_down(Duration::from_secs(20)));
    // The file cannot be opened: the folder.
    let (open, calls) = fake_opener(vec![copy.clone()]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    assert!(w.request(ProfileRequest::Open(OpenTarget::File(copy.clone()))));
    let got = take(&w, 1);
    assert_eq!(
        got[0],
        ProfileOutcome::Opened {
            opened: Ok(Opened::Folder {
                path: dir.clone(),
                reason: "no app for this file".to_owned()
            }),
            created: None
        }
    );
    assert_eq!(*calls.lock().unwrap(), [copy, dir]);
    assert!(w.shut_down(Duration::from_secs(20)));
}

/// The `profile` log lines of Story 5.13.
#[test]
fn c45_log_lines() {
    assert_eq!(
        profiles::saved_line("mine.toml", Change::Field(TimingField::MinPressFrames, 4)),
        "saved file=\"mine.toml\" field=min_press_frames value=4"
    );
    assert_eq!(
        profiles::saved_line("a\"b.toml", Change::Reset),
        "saved file=\"a\\\"b.toml\" reset=defaults"
    );
    assert_eq!(
        profiles::error_line(BLOCKED_MESSAGE),
        "error reason=\"A profile file with this name exists but is not in use.\""
    );
    let d = TempDir::new("lines");
    let dir = d.profiles();
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(BUNDLED_FILE), BUNDLED).unwrap();
    let created = profiles::load_from(&dir);
    assert_eq!(
        profiles::open_lines(&Ok(Opened::File(dir.join(BUNDLED_FILE))), Some(&created)),
        [
            "created file=\"oot-switch2-1.1.1.toml\"",
            "opened file=\"oot-switch2-1.1.1.toml\""
        ]
    );
    assert_eq!(
        profiles::open_lines(
            &Ok(Opened::Folder {
                path: dir.clone(),
                reason: "no app".to_owned()
            }),
            None
        ),
        ["open error reason=\"no app\"", "opened folder=\"profiles\""]
    );
    assert_eq!(
        profiles::open_lines(&Err("nothing".to_owned()), None),
        ["open error reason=\"nothing\""]
    );
}
