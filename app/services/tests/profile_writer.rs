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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ocb_core::profile::{self, ProfileEvent, Source, TimingField};
use ocb_services::profiles::{
    self, BLOCKED_MESSAGE, BUNDLED, BUNDLED_FILE, Change, OpenTarget, Opened, Opener,
    ProfileOutcome, ProfileRequest, ProfileWorker, ProfileWrite, Target, Writer,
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
    write_n(source, text, change, 0)
}

fn write_n(source: Source, text: String, change: Change, seq: u64) -> ProfileWrite {
    ProfileWrite {
        source,
        text,
        change,
        seq,
    }
}

/// Polls `cond` (20 s bound, `yield_now`).
fn until(what: &str, cond: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !cond() {
        assert!(t0.elapsed() < Duration::from_secs(20), "timed out: {what}");
        std::thread::yield_now();
    }
}

/// A fake writer (review 2026-11-30): records each text it is given and
/// fails the first `fails` calls; while `hold` is set it waits (the test
/// releases it), so a test can queue writes behind it. Writes for real
/// otherwise.
struct FakeWriter {
    texts: Arc<Mutex<Vec<String>>>,
    calls: Arc<AtomicUsize>,
    hold: Arc<AtomicBool>,
}

fn fake_writer(fails: usize) -> (Writer, FakeWriter) {
    let f = FakeWriter {
        texts: Arc::default(),
        calls: Arc::default(),
        hold: Arc::default(),
    };
    let (texts, calls, hold) = (
        Arc::clone(&f.texts),
        Arc::clone(&f.calls),
        Arc::clone(&f.hold),
    );
    let w: Writer = Box::new(move |path: &Path, text: &str| {
        let n = calls.fetch_add(1, Ordering::SeqCst);
        texts.lock().unwrap().push(text.to_owned());
        while hold.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        if n < fails {
            Err(format!("fail {n}"))
        } else {
            profiles::write_user_copy(path, text)
        }
    });
    (w, f)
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
        ..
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
            reason: BLOCKED_MESSAGE.to_owned(),
            seq: 0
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
/// Review 2026-11-30: the retries are counted (a writer that fails twice
/// then works is saved on the third call), the writes that ran are counted
/// (a write replaced while another runs never runs), and the outcome
/// carries its write's `seq`.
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
    assert!(w.write(write_n(user.clone(), BUNDLED.to_owned(), Change::Reset, 7)));
    let got = take(&w, 1);
    assert!(
        matches!(&got[0], ProfileOutcome::WriteFailed { change: Change::Reset, reason, seq: 7 } if !reason.is_empty()),
        "{got:?}"
    );
    assert!(temp_files(&dir).is_empty());
    assert!(w.shut_down(Duration::from_secs(20)));
    fs::remove_dir_all(dir.join("mine.toml")).unwrap();
    // Two failures, then it works: three calls, one `Saved`.
    let (open, _) = fake_opener(vec![]);
    let (writer, fake) = fake_writer(2);
    let mut w = ProfileWorker::spawn_with(
        dir.clone(),
        open,
        writer,
        vec![Duration::ZERO, Duration::ZERO],
        Box::new(|| {}),
    )
    .unwrap();
    let text4 = with(BUNDLED, TimingField::MinPressFrames, 4);
    assert!(w.write(write_n(
        user.clone(),
        text4.clone(),
        Change::Field(TimingField::MinPressFrames, 4),
        1
    )));
    let got = take(&w, 1);
    assert!(
        matches!(&got[0], ProfileOutcome::Saved { seq: 1, resolved, .. } if resolved.profile.timing.min_press_frames == 4),
        "{got:?}"
    );
    assert_eq!(fake.calls.load(Ordering::SeqCst), 3, "two retries");
    assert_eq!(fs::read_to_string(dir.join("mine.toml")).unwrap(), text4);
    assert!(w.shut_down(Duration::from_secs(20)));
    // Newest wins: while write 1 runs (held), 2 then 3 are handed in; 3
    // replaces 2, which never runs. Two writes, two `Saved`.
    let (open, _) = fake_opener(vec![]);
    let (writer, fake) = fake_writer(0);
    fake.hold.store(true, Ordering::SeqCst);
    let mut w =
        ProfileWorker::spawn_with(dir.clone(), open, writer, vec![], Box::new(|| {})).unwrap();
    for (seq, v) in [(1, 4), (2, 5), (3, 6)] {
        assert!(w.write(write_n(
            user.clone(),
            with(BUNDLED, TimingField::MinPressFrames, v),
            Change::Field(TimingField::MinPressFrames, v),
            seq
        )));
        if seq == 1 {
            until("write 1 running", || fake.calls.load(Ordering::SeqCst) == 1);
        }
    }
    fake.hold.store(false, Ordering::SeqCst);
    let got = take(&w, 2);
    let seqs: Vec<u64> = got
        .iter()
        .map(|o| match o {
            ProfileOutcome::Saved { seq, .. } => *seq,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(seqs, [1, 3]);
    assert_eq!(
        *fake.texts.lock().unwrap(),
        [
            with(BUNDLED, TimingField::MinPressFrames, 4),
            with(BUNDLED, TimingField::MinPressFrames, 6)
        ]
    );
    assert!(w.shut_down(Duration::from_secs(20)));
    assert!(w.try_take().is_none(), "no third outcome");
    // Shutdown with a pending write: written before the thread ends.
    let (open, _) = fake_opener(vec![]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    for v in [7, 8, 9] {
        assert!(w.write(write(
            user.clone(),
            with(BUNDLED, TimingField::MinPressFrames, v),
            Change::Field(TimingField::MinPressFrames, v)
        )));
    }
    assert!(w.shut_down(Duration::from_secs(20)));
    assert_eq!(
        fs::read_to_string(dir.join("mine.toml")).unwrap(),
        with(BUNDLED, TimingField::MinPressFrames, 9)
    );
}

/// Review 2026-11-30 (R3): a write that failed once is waiting for its
/// retry when a newer one comes: the older one is reported failed with its
/// own `seq` (the app keeps the newer edit), the newer one is written.
#[test]
fn c45_superseded_write_reports_its_seq() {
    let d = TempDir::new("supersede");
    let dir = d.profiles();
    let user = Source::User {
        file: "mine.toml".to_owned(),
    };
    let (open, _) = fake_opener(vec![]);
    let (writer, fake) = fake_writer(1);
    let mut w = ProfileWorker::spawn_with(
        dir.clone(),
        open,
        writer,
        vec![Duration::from_secs(3600)],
        Box::new(|| {}),
    )
    .unwrap();
    assert!(w.write(write_n(user.clone(), BUNDLED.to_owned(), Change::Reset, 1)));
    until("the first attempt", || {
        fake.calls.load(Ordering::SeqCst) == 1
    });
    let text = with(BUNDLED, TimingField::MinPressFrames, 5);
    assert!(w.write(write_n(
        user,
        text.clone(),
        Change::Field(TimingField::MinPressFrames, 5),
        2
    )));
    let got = take(&w, 2);
    assert!(
        matches!(&got[0], ProfileOutcome::WriteFailed { seq: 1, .. }),
        "{got:?}"
    );
    assert!(
        matches!(&got[1], ProfileOutcome::Saved { seq: 2, .. }),
        "{got:?}"
    );
    assert_eq!(fs::read_to_string(dir.join("mine.toml")).unwrap(), text);
    assert!(w.shut_down(Duration::from_secs(20)));
}

/// Review 2026-11-30 (R11): at shutdown a write that failed and waits for
/// its retry is still retried (within the exit limit), not given up.
#[test]
fn c45_shutdown_keeps_retrying() {
    let d = TempDir::new("exitretry");
    let dir = d.profiles();
    let user = Source::User {
        file: "mine.toml".to_owned(),
    };
    let (open, _) = fake_opener(vec![]);
    let (writer, fake) = fake_writer(1);
    let mut w = ProfileWorker::spawn_with(
        dir.clone(),
        open,
        writer,
        vec![Duration::from_millis(50)],
        Box::new(|| {}),
    )
    .unwrap();
    let text = with(BUNDLED, TimingField::MinPressFrames, 4);
    assert!(w.write(write_n(
        user,
        text.clone(),
        Change::Field(TimingField::MinPressFrames, 4),
        1
    )));
    until("the first attempt", || {
        fake.calls.load(Ordering::SeqCst) == 1
    });
    assert!(w.shut_down(Duration::from_secs(20)));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 2, "retried at shutdown");
    assert_eq!(fs::read_to_string(dir.join("mine.toml")).unwrap(), text);
    assert!(
        matches!(w.try_take(), Some(ProfileOutcome::Saved { seq: 1, .. })),
        "saved"
    );
}

/// Review 2026-11-30 (R8): results are never dropped, however many wait
/// for the UI (40 reloads, none taken until the thread did them all).
#[test]
fn c45_results_are_never_dropped() {
    let d = TempDir::new("results");
    let dir = d.profiles();
    let (open, _) = fake_opener(vec![]);
    let woken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&woken);
    let mut w = ProfileWorker::spawn(
        dir,
        open,
        vec![],
        Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    let mut asked = 0;
    let t0 = Instant::now();
    while asked < 40 {
        assert!(t0.elapsed() < Duration::from_secs(20), "asked {asked}");
        if w.request(ProfileRequest::Reload) {
            asked += 1;
        } else {
            std::thread::yield_now();
        }
    }
    until("40 results", || woken.load(Ordering::SeqCst) == 40);
    let got = take(&w, 40);
    assert!(got.iter().all(|o| matches!(o, ProfileOutcome::Loaded(_))));
    assert!(w.shut_down(Duration::from_secs(20)));
}

/// Review 2026-11-30 (R6): a user copy that is a symlink stays one: the
/// file it points to gets the edit, with its permissions kept.
#[cfg(unix)]
#[test]
fn c45_symlinked_copy_stays_a_link() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = TempDir::new("symlink");
    let dir = d.profiles();
    let elsewhere = d.0.join("dotfiles");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    let real = elsewhere.join("oot.toml");
    fs::write(&real, BUNDLED).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.join("oot.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let r = profiles::load_from(&dir);
    assert_eq!(
        r.source,
        Source::User {
            file: "oot.toml".to_owned()
        }
    );
    let text = with(BUNDLED, TimingField::MinPressFrames, 4);
    assert_eq!(
        profiles::user_copy_target(&r.source, &dir),
        Target::InUse(link.clone())
    );
    profiles::write_user_copy(&link, &text).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), text);
    assert_eq!(
        fs::metadata(&real).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(temp_files(&dir).is_empty());
    assert!(temp_files(&elsewhere).is_empty());
    // A plain file keeps its permissions too.
    let plain = dir.join("plain.toml");
    fs::write(&plain, BUNDLED).unwrap();
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o640)).unwrap();
    profiles::write_user_copy(&plain, &text).unwrap();
    assert_eq!(
        fs::metadata(&plain).unwrap().permissions().mode() & 0o777,
        0o640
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
    let ProfileOutcome::Opened {
        opened,
        created,
        blocked: false,
    } = &got[0]
    else {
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
    // Again (the app's view still the bundled one): the copy exists and is
    // in use, so it is opened; nothing created.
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
            created: None,
            blocked: false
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
            created: None,
            blocked: false
        }
    );
    assert_eq!(*calls.lock().unwrap(), [copy, dir]);
    assert!(w.shut_down(Duration::from_secs(20)));
}

/// Review 2026-11-30 (R1, owner decision): a file with the bundled name
/// that exists but is not in use (another identity, or refused) is not
/// opened: the `profiles` folder is, with `blocked` (the app shows the
/// inline message); the file is left as it was. When the folder cannot be
/// opened either, the error says both.
#[test]
fn c45_open_file_not_in_use_opens_the_folder() {
    let d = TempDir::new("openblocked");
    let dir = d.profiles();
    let copy = dir.join(BUNDLED_FILE);
    fs::create_dir_all(&dir).unwrap();
    let other = BUNDLED.replacen("name = \"OoT Switch 2\"", "name = \"Other\"", 1);
    fs::write(&copy, &other).unwrap();
    let r = profiles::load_from(&dir);
    assert_eq!(r.source, Source::Bundled);
    let target = profiles::open_target(&r, &dir);
    assert_eq!(target, OpenTarget::CreateFromBundled(copy.clone()));
    let (open, calls) = fake_opener(vec![]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    assert!(w.request(ProfileRequest::Open(target.clone())));
    let got = take(&w, 1);
    assert_eq!(
        got[0],
        ProfileOutcome::Opened {
            opened: Ok(Opened::Folder {
                path: dir.clone(),
                reason: BLOCKED_MESSAGE.to_owned()
            }),
            created: None,
            blocked: true
        }
    );
    assert_eq!(*calls.lock().unwrap(), std::slice::from_ref(&dir));
    assert_eq!(fs::read_to_string(&copy).unwrap(), other);
    assert!(w.shut_down(Duration::from_secs(20)));
    // A refused file with that name: the same.
    fs::write(&copy, "schema = 99\n").unwrap();
    let (open, _) = fake_opener(vec![dir.clone()]);
    let mut w = ProfileWorker::spawn(dir.clone(), open, vec![], Box::new(|| {})).unwrap();
    assert!(w.request(ProfileRequest::Open(target)));
    let got = take(&w, 1);
    assert_eq!(
        got[0],
        ProfileOutcome::Opened {
            opened: Err(format!(
                "{BLOCKED_MESSAGE}; the folder: no app for this file"
            )),
            created: None,
            blocked: true
        }
    );
    assert_eq!(fs::read_to_string(&copy).unwrap(), "schema = 99\n");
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

/// C.52 (Story 6.6 D9, E5-A4): `OpenFolder` opens the folder with the
/// opener and answers with the request's seq: ok, or the opener's error.
#[test]
fn c52_open_folder_answers_with_its_seq() {
    let d = TempDir::new("ofolder");
    let dir = d.profiles();
    let logs = d.0.join("logs");
    let bad = d.0.join("gone");
    let (open, calls) = fake_opener(vec![bad.clone()]);
    let mut w = ProfileWorker::spawn(dir, open, vec![], Box::new(|| {})).unwrap();
    assert!(w.request(ProfileRequest::OpenFolder {
        path: logs.clone(),
        seq: 4
    }));
    assert!(w.request(ProfileRequest::OpenFolder {
        path: bad.clone(),
        seq: 5
    }));
    let got = take(&w, 2);
    assert_eq!(
        got,
        vec![
            ProfileOutcome::FolderOpened {
                seq: 4,
                result: Ok(())
            },
            ProfileOutcome::FolderOpened {
                seq: 5,
                result: Err("no app for this file".to_owned())
            },
        ]
    );
    assert_eq!(*calls.lock().unwrap(), [logs, bad]);
    assert!(w.shut_down(Duration::from_secs(20)));
}
