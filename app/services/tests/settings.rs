//! C.42 (Story 5.12 AC 5, D1) and C.43 (Story 5.13 AC 3, D1): the app
//! settings file `ocb_services::settings`. Temp dirs only, never the real config dir; a
//! fresh dir per test (E4-A4). The save job is waited for with a bounded
//! poll, no sleep.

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

use crossbeam_channel::{bounded, unbounded};
use ocb_services::settings::{
    self, MAX_SETTINGS_BYTES, Outcome, SaveResult, Saved, Saver, SettingsFile, Store, UiSettings,
};

/// The temp files left in `dir` (none after any save, failed or not).
fn temp_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect()
}

fn saved(on: bool) -> SaveResult {
    Ok(Saved {
        values: UiSettings {
            song_rail: on,
            ..UiSettings::default()
        },
        moved_aside: None,
    })
}

/// Takes `n` results from `saver` (20 s bound, `yield_now`).
fn take(saver: &Saver, n: usize) -> Vec<SaveResult> {
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while got.len() < n && Instant::now() < deadline {
        match saver.try_take() {
            Some(r) => got.push(r),
            None => std::thread::yield_now(),
        }
    }
    got
}

/// A fresh temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ocb-settings-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn file(&self) -> PathBuf {
        self.0.join("settings.toml")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A missing file is the defaults (expanded), `loaded song_rail=false`.
#[test]
fn c42_missing_file_is_the_defaults() {
    let d = TempDir::new("missing");
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Missing);
    assert_eq!(l.file, SettingsFile::default());
    assert!(!l.file.values.song_rail);
    assert_eq!(
        l.log_line(),
        "loaded song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=false"
    );
    // Loading never creates the file.
    assert!(!d.file().exists());
}

/// `song_rail = true / false`, with comments, blanks and spaces around.
#[test]
fn c42_reads_song_rail() {
    let d = TempDir::new("read");
    for (text, want) in [
        ("song_rail = true\n", true),
        ("song_rail = false\n", false),
        ("# a comment\n\n  song_rail=true   # trailing\n", true),
        ("song_rail = false\r\n", false),
        ("countdown_s = 3\nsong_rail = true", true),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Loaded, "{text:?}");
        assert_eq!(l.file.values.song_rail, want, "{text:?}");
        assert_eq!(
            l.log_line(),
            format!(
                "loaded song_rail={want} countdown_s=3 preview_volume=80 skip_ready_confirm=false"
            )
        );
    }
}

/// A bad value, a bad line, a key given twice, an integer `song_rail`: the
/// file is ignored with a reason (expanded), its lines kept.
#[test]
fn c42_bad_files_are_ignored() {
    let d = TempDir::new("bad");
    for (text, reason) in [
        (
            "song_rail = maybe\n",
            "line 1: song_rail is not a boolean or an integer",
        ),
        ("song_rail = 1\n", "line 1: song_rail must be true or false"),
        ("# ok\nnot a setting\n", "line 2: not key = value"),
        ("song rail = true\n", "line 1: bad key"),
        (
            "song_rail = true\nsong_rail = false\n",
            "line 2: song_rail given twice",
        ),
        (
            "volume = \"loud\"\n",
            "line 1: volume is not a boolean or an integer",
        ),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Ignored(reason.to_owned()), "{text:?}");
        assert!(!l.file.values.song_rail, "{text:?}");
        assert_eq!(
            l.file.lines,
            text.lines().map(str::to_owned).collect::<Vec<_>>()
        );
        assert_eq!(l.log_line(), format!("ignored reason=\"{reason}\""));
    }
    // Not UTF-8.
    fs::write(d.file(), [0x73, 0xff, 0xfe]).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Ignored("not UTF-8".to_owned()));
    // A directory where the file should be: unreadable, ignored.
    fs::remove_file(d.file()).unwrap();
    fs::create_dir_all(d.file()).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Ignored("not a regular file".to_owned()));
    assert!(l.file.lines.is_empty());
    assert!(l.file.unreadable, "a save moves it aside first");
    // Loading an ignored file never rewrites it.
    assert!(d.file().is_dir());
}

/// A file over 64 KiB is refused, never read whole; 64 KiB exactly is read.
#[test]
fn c42_oversized_file_is_refused() {
    let d = TempDir::new("big");
    assert_eq!(MAX_SETTINGS_BYTES, 65_536);
    let line = "# padding\n";
    let mut text = String::from("song_rail = true\n");
    while text.len() + line.len() <= 65_536 {
        text.push_str(line);
    }
    text.push_str(&"#".repeat(65_536 - text.len()));
    assert_eq!(text.len(), 65_536);
    fs::write(d.file(), &text).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Loaded);
    assert!(l.file.values.song_rail);
    text.push('#');
    fs::write(d.file(), &text).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(
        l.outcome,
        Outcome::Ignored("larger than 65536 bytes".to_owned())
    );
    assert!(!l.file.values.song_rail);
    assert!(l.file.lines.is_empty());
}

/// A rewrite keeps the other lines and comments in order, replaces the
/// `song_rail` line in place (dropping a duplicate) or appends one.
#[test]
fn c42_rewrite_keeps_other_lines() {
    let f = settings::parse("# Bonooru\ncountdown_s = 3\n\nsong_rail = false # x\nvolume = 80\n")
        .unwrap();
    let g = f.with_song_rail(true);
    assert_eq!(
        g.text(),
        "# Bonooru\ncountdown_s = 3\n\nsong_rail = true # x\nvolume = 80\n"
    );
    assert_eq!(
        g.values,
        UiSettings {
            song_rail: true,
            ..UiSettings::default()
        }
    );
    // No line yet: appended.
    let f = settings::parse("# only a comment").unwrap();
    assert_eq!(
        f.with_song_rail(false).text(),
        "# only a comment\nsong_rail = false\n"
    );
    // An empty file.
    assert_eq!(
        SettingsFile::default().with_song_rail(true).text(),
        "song_rail = true\n"
    );
    // An ignored file's lines (review 2026-11-29, D1 amended): the bad
    // `song_rail` line is replaced, a duplicate dropped, a line that could
    // not be parsed is kept commented out, so the file loads again; the
    // other two keys are written from the values (review 2026-11-30).
    let (lines, _) =
        settings::parse("song_rail = maybe\nwhat is this\nsong_rail = true\n").unwrap_err();
    let f = SettingsFile {
        lines,
        values: UiSettings::default(),
        unreadable: false,
        ignored: true,
    };
    let g = f.with_song_rail(true);
    assert_eq!(
        g.text(),
        "song_rail = true\n# ignored: what is this\ncountdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
    );
    let back = settings::parse(&g.text()).unwrap();
    assert!(back.values.song_rail);
}

/// Review 2026-11-29 (D1 amended): a file ignored for a line that could not
/// be parsed loads again after one rewrite: each bad line is written back
/// as `# ignored: <line>`, a later duplicate of any key too; the BOM and
/// CRLF line ends are read (a rewrite writes LF, no BOM). Review
/// 2026-11-30: that rewrite writes every key (the session's values).
#[test]
fn c42_rewrite_of_an_ignored_file_loads() {
    let d = TempDir::new("reload");
    for (text, want) in [
        (
            "song_rail = maybe\nwhat\n",
            concat!(
                "song_rail = true\n# ignored: what\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "[ui]\nsong_rail = false\n",
            concat!(
                "# ignored: [ui]\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "\"song_rail\" = true\n",
            concat!(
                "# ignored: \"song_rail\" = true\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "x = 1_000\n",
            concat!(
                "# ignored: x = 1_000\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "x = 1.5\n",
            concat!(
                "# ignored: x = 1.5\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "name = \"a\"\n",
            concat!(
                "# ignored: name = \"a\"\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "volume = 80\nvolume = 90\n",
            concat!(
                "volume = 80\n# ignored: volume = 90\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "# mine\r\nvolume = 80\r\nvolume = 1\r\n",
            concat!(
                "# mine\nvolume = 80\n# ignored: volume = 1\nsong_rail = true\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
        (
            "\u{feff}song_rail = 7\r\nhuh\r\n",
            concat!(
                "song_rail = true\n# ignored: huh\n",
                "countdown_s = 3\npreview_volume = 80\nskip_ready_confirm = false\n"
            ),
        ),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert!(
            matches!(l.outcome, Outcome::Ignored(_)),
            "{text:?}: {:?}",
            l.outcome
        );
        settings::save_to(&d.file(), &l.file.with_song_rail(true)).unwrap();
        assert_eq!(fs::read_to_string(d.file()).unwrap(), want, "{text:?}");
        let again = settings::load_from(&d.file());
        assert_eq!(again.outcome, Outcome::Loaded, "{text:?}");
        assert!(again.file.values.song_rail, "{text:?}");
        assert_eq!(
            again.log_line(),
            "loaded song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"
        );
    }
}

/// Review 2026-11-29: a leading UTF-8 BOM is not part of the first key,
/// and CRLF files round-trip through a rewrite (written back with LF).
#[test]
fn c42_bom_and_crlf() {
    let d = TempDir::new("bom");
    fs::write(
        d.file(),
        "\u{feff}song_rail = true\r\n# note\r\nvolume = 80\r\n",
    )
    .unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Loaded);
    assert!(l.file.values.song_rail);
    assert_eq!(l.file.lines, ["song_rail = true", "# note", "volume = 80"]);
    let g = l.file.with_song_rail(false);
    settings::save_to(&d.file(), &g).unwrap();
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "song_rail = false\n# note\nvolume = 80\n"
    );
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Loaded);
    assert!(!l.file.values.song_rail);
    // A BOM alone, and a BOM before a comment.
    assert_eq!(
        settings::parse("\u{feff}").unwrap().lines,
        Vec::<String>::new()
    );
    assert_eq!(settings::parse("\u{feff}# c\n").unwrap().lines, ["# c"]);
}

/// Review 2026-11-29 (D1 and AC 5 amended): a file that cannot be read at
/// all (not UTF-8, too large) is moved aside to `settings.toml.bad` on the
/// first save (an older `.bad` replaced) and a fresh file written; the
/// next save writes over the fresh file and moves nothing. When the move
/// fails nothing is written.
#[test]
fn c42_unreadable_file_is_moved_aside() {
    let d = TempDir::new("aside");
    let bad = d.0.join("settings.toml.bad");
    assert_eq!(settings::bad_path(&d.file()), bad);
    fs::write(&bad, "an older one").unwrap();
    fs::write(d.file(), [0x73, 0xff, 0xfe, b'\n']).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Ignored("not UTF-8".to_owned()));
    assert!(l.file.unreadable);
    let g = l.file.with_song_rail(true);
    assert_eq!(
        settings::save_to(&d.file(), &g),
        Ok(Saved {
            values: UiSettings {
                song_rail: true,
                ..UiSettings::default()
            },
            moved_aside: Some("not UTF-8".to_owned()),
        })
    );
    assert_eq!(fs::read(&bad).unwrap(), [0x73, 0xff, 0xfe, b'\n']);
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = true\n");
    // The next save (the flag still set): the fresh file is readable, so
    // nothing moves and the `.bad` copy stays.
    assert_eq!(
        settings::save_to(&d.file(), &g.with_song_rail(false)),
        saved(false)
    );
    assert_eq!(fs::read(&bad).unwrap(), [0x73, 0xff, 0xfe, b'\n']);
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = false\n");
    // Too large: moved aside as well.
    let big = "#".repeat(70_000);
    fs::write(d.file(), &big).unwrap();
    let l = settings::load_from(&d.file());
    assert!(l.file.unreadable);
    let r = settings::save_to(&d.file(), &l.file.with_song_rail(true)).unwrap();
    assert_eq!(r.moved_aside.as_deref(), Some("larger than 65536 bytes"));
    assert_eq!(fs::read_to_string(&bad).unwrap(), big);
    // The move fails (a non-empty directory is in the way): not
    // overwritten, the reason returned, no temp file left.
    fs::remove_file(&bad).unwrap();
    fs::create_dir_all(bad.join("x")).unwrap();
    fs::write(d.file(), [0xff]).unwrap();
    let l = settings::load_from(&d.file());
    let err = settings::save_to(&d.file(), &l.file.with_song_rail(true)).unwrap_err();
    assert!(
        err.starts_with("cannot move the unreadable file aside"),
        "{err}"
    );
    assert_eq!(fs::read(d.file()).unwrap(), [0xff]);
    assert!(temp_files(&d.0).is_empty());
    // A readable file that only failed to parse is never moved aside.
    fs::write(d.file(), "what\n").unwrap();
    let l = settings::load_from(&d.file());
    assert!(!l.file.unreadable);
    let r = settings::save_to(&d.file(), &l.file.with_song_rail(true)).unwrap();
    assert_eq!(r.moved_aside, None);
}

/// Save then load: the same values and lines; the parent dir is created.
#[test]
fn c42_round_trip() {
    let d = TempDir::new("trip");
    let path = d.0.join("nested").join("settings.toml");
    let f = settings::parse("# keep me\nvolume = 80\n").unwrap();
    for on in [true, false, true] {
        let g = f.with_song_rail(on);
        settings::save_to(&path, &g).unwrap();
        let l = settings::load_from(&path);
        assert_eq!(l.outcome, Outcome::Loaded);
        assert_eq!(l.file, g);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("# keep me\nvolume = 80\nsong_rail = {on}\n")
        );
        assert!(temp_files(path.parent().unwrap()).is_empty());
    }
    // The store says the same.
    let store = Store::at(path.clone());
    assert_eq!(store.path(), Some(path.as_path()));
    assert!(store.load().file.values.song_rail);
    store.save(&f.with_song_rail(false)).unwrap();
    assert!(!store.load().file.values.song_rail);
    // No config dir: the defaults, a save fails.
    let none = Store::none();
    assert_eq!(none.load().outcome, Outcome::Missing);
    assert_eq!(
        none.save(&SettingsFile::default()),
        Err("no config directory".to_owned())
    );
}

/// The atomic write: the temp file has a name of this process and call
/// (`settings.toml.<pid>.<n>.tmp`, review 2026-11-29: two app instances
/// never share one); a failed rename leaves the old content and no temp
/// file; a stale temp file is left alone.
#[test]
fn c42_atomic_write() {
    let d = TempDir::new("atomic");
    assert_eq!(
        settings::temp_path(&d.file(), 7),
        d.0.join(format!("settings.toml.{}.7.tmp", std::process::id()))
    );
    // A directory with content where the file should be: the rename fails.
    fs::create_dir_all(d.file()).unwrap();
    fs::write(d.file().join("keep"), "x").unwrap();
    let err = settings::save_to(&d.file(), &SettingsFile::default().with_song_rail(true));
    assert!(err.is_err(), "{err:?}");
    assert!(temp_files(&d.0).is_empty(), "temp file left");
    assert_eq!(fs::read_to_string(d.file().join("keep")).unwrap(), "x");
    // A stale temp file from a crash (the old fixed name) stays as it was.
    fs::remove_dir_all(d.file()).unwrap();
    fs::write(d.file(), "song_rail = false\n").unwrap();
    let stale = d.0.join("settings.toml.tmp");
    fs::write(&stale, "garbage\n").unwrap();
    settings::save_to(&d.file(), &SettingsFile::default().with_song_rail(true)).unwrap();
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = true\n");
    assert_eq!(fs::read_to_string(&stale).unwrap(), "garbage\n");
    fs::remove_file(&stale).unwrap();
    // Two writers at once: every save succeeds, the file is one whole text,
    // no temp file is left.
    let a = SettingsFile::default().with_song_rail(true);
    let b = settings::parse("# writer b\n")
        .unwrap()
        .with_song_rail(false);
    let threads: Vec<_> = [a.clone(), b.clone()]
        .into_iter()
        .map(|f| {
            let path = d.file();
            std::thread::spawn(move || {
                (0..100)
                    .map(|_| settings::save_to(&path, &f))
                    .filter(Result::is_err)
                    .count()
            })
        })
        .collect();
    for t in threads {
        assert_eq!(t.join().unwrap(), 0, "a save failed");
    }
    let text = fs::read_to_string(d.file()).unwrap();
    assert!(text == a.text() || text == b.text(), "{text:?}");
    assert!(temp_files(&d.0).is_empty());
}

/// Review 2026-11-29: the temp file cannot be created (a read-only
/// directory): the reason is returned and the file is untouched.
#[cfg(unix)]
#[test]
fn c42_temp_file_cannot_be_created() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = TempDir::new("rodir");
    fs::write(d.file(), "song_rail = false\n").unwrap();
    fs::set_permissions(&d.0, fs::Permissions::from_mode(0o555)).unwrap();
    let r = settings::save_to(&d.file(), &SettingsFile::default().with_song_rail(true));
    fs::set_permissions(&d.0, fs::Permissions::from_mode(0o755)).unwrap();
    if fs::read_to_string(d.file()).unwrap() == "song_rail = true\n" {
        // Running as root: permissions do not apply; nothing to check.
        return;
    }
    assert!(r.is_err(), "{r:?}");
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = false\n");
    assert!(temp_files(&d.0).is_empty());
}

/// The log lines: words and quoted, cleaned reasons.
#[test]
fn c42_log_lines() {
    assert_eq!(
        settings::saved_line(UiSettings {
            song_rail: true,
            ..UiSettings::default()
        }),
        "saved song_rail=true countdown_s=3 preview_volume=80 skip_ready_confirm=false"
    );
    assert_eq!(
        settings::error_line("Permission denied (os error 13)"),
        "error reason=\"Permission denied (os error 13)\""
    );
    assert_eq!(
        settings::ignored_line("a\nb \"c\""),
        "ignored reason=\"a b \\\"c\\\"\""
    );
    assert_eq!(
        settings::moved_line("not UTF-8"),
        "moved to=settings.toml.bad reason=\"not UTF-8\""
    );
}

/// The save thread saves on its own thread and reports each result; a
/// failing store reports the reason.
#[test]
fn c42_save_job() {
    let d = TempDir::new("job");
    let mut saver = settings::spawn_saver(Store::at(d.file()), Box::new(|| {})).unwrap();
    assert!(saver.submit(SettingsFile::default().with_song_rail(true)));
    assert_eq!(take(&saver, 1), [saved(true)]);
    assert!(saver.submit(SettingsFile::default().with_song_rail(false)));
    assert_eq!(take(&saver, 1), [saved(false)]);
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = false\n");
    let mut bad = Saver::spawn(
        |_| Err("no config directory".to_owned()),
        vec![Duration::ZERO],
        Box::new(|| {}),
    )
    .unwrap();
    assert!(bad.submit(SettingsFile::default()));
    assert_eq!(take(&bad, 1), [Err("no config directory".to_owned())]);
    assert!(saver.shut_down(Duration::from_secs(20)));
    assert!(bad.shut_down(Duration::from_secs(20)));
    assert!(!saver.submit(SettingsFile::default()), "the thread is gone");
}

/// A saver whose first save waits for `gate`; the text of every file saved
/// is recorded (and written to `path`); `started` says the first save
/// began.
#[allow(clippy::type_complexity)]
fn gated(
    path: PathBuf,
) -> (
    Saver,
    Arc<Mutex<Vec<String>>>,
    crossbeam_channel::Sender<()>,
    crossbeam_channel::Receiver<()>,
) {
    let (gate_tx, gate_rx) = bounded::<()>(1);
    let (started_tx, started_rx) = unbounded::<()>();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::clone(&seen);
    let store = Store::at(path);
    let mut first = true;
    let saver = Saver::spawn(
        move |f: &SettingsFile| {
            if first {
                first = false;
                let _ = started_tx.send(());
                let _ = gate_rx.recv();
            }
            rec.lock().unwrap().push(f.text());
            store.save(f)
        },
        vec![],
        Box::new(|| {}),
    )
    .unwrap();
    (saver, seen, gate_tx, started_rx)
}

/// File `n`: a comment that tells it apart, then `song_rail`.
fn nth(n: u32, on: bool) -> SettingsFile {
    settings::parse(&format!("# {n}\n"))
        .unwrap()
        .with_song_rail(on)
}

/// Review 2026-11-29: only the newest pending save is kept (each carries
/// the whole file), and a shutdown still writes it: collapse, expand,
/// collapse, expand while the first write is slow, then quit: the file
/// holds the last one. A shutdown never waits longer than its limit.
#[test]
fn c42_newest_save_wins_and_shutdown_writes_it() {
    let d = TempDir::new("newest");
    let (mut saver, seen, gate, started) = gated(d.file());
    assert!(saver.submit(nth(1, true)));
    started.recv_timeout(Duration::from_secs(20)).unwrap();
    for (n, on) in [(2, false), (3, true), (4, false)] {
        assert!(saver.submit(nth(n, on)));
    }
    // The first write is stuck: a zero limit gives up at once, and no
    // more saves are taken.
    assert!(!saver.shut_down(Duration::ZERO));
    assert!(!saver.submit(nth(5, true)));
    gate.send(()).unwrap();
    assert!(saver.shut_down(Duration::from_secs(20)));
    assert_eq!(
        *seen.lock().unwrap(),
        ["# 1\nsong_rail = true\n", "# 4\nsong_rail = false\n"]
    );
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "# 4\nsong_rail = false\n"
    );
    assert_eq!(take(&saver, 2), [saved(true), saved(false)]);
}

/// Review 2026-11-29: a failed save is retried on the thread (bounded), and
/// only the last result is reported; one that keeps failing reports its
/// reason after the last retry.
#[test]
fn c42_failed_save_is_retried() {
    let attempts = Arc::new(Mutex::new(0u32));
    let n = Arc::clone(&attempts);
    let mut saver = Saver::spawn(
        move |f: &SettingsFile| {
            let mut k = n.lock().unwrap();
            *k += 1;
            if *k < 2 {
                Err("locked by another program".to_owned())
            } else {
                Ok(Saved {
                    values: f.values,
                    moved_aside: None,
                })
            }
        },
        vec![Duration::ZERO, Duration::ZERO],
        Box::new(|| {}),
    )
    .unwrap();
    assert!(saver.submit(SettingsFile::default().with_song_rail(true)));
    assert_eq!(take(&saver, 1), [saved(true)]);
    assert_eq!(*attempts.lock().unwrap(), 2);
    assert!(saver.shut_down(Duration::from_secs(20)));
    let attempts = Arc::new(Mutex::new(0u32));
    let n = Arc::clone(&attempts);
    let mut saver = Saver::spawn(
        move |_: &SettingsFile| {
            *n.lock().unwrap() += 1;
            Err("locked".to_owned())
        },
        vec![Duration::ZERO, Duration::ZERO],
        Box::new(|| {}),
    )
    .unwrap();
    assert!(saver.submit(SettingsFile::default()));
    assert_eq!(take(&saver, 1), [Err("locked".to_owned())]);
    assert_eq!(*attempts.lock().unwrap(), 3, "two retries");
    assert!(saver.shut_down(Duration::from_secs(20)));
    assert_eq!(settings::RETRY_DELAYS.len(), 2);
}

/// C.43 (Story 5.13 AC 3, D1): `countdown_s` and `preview_volume` load;
/// a missing key is its default; the bounds are accepted.
#[test]
fn c43_countdown_and_volume_load() {
    let d = TempDir::new("c43load");
    assert_eq!(
        UiSettings::default(),
        UiSettings {
            song_rail: false,
            countdown_s: 3,
            preview_volume: 80,
            skip_ready_confirm: false,
        }
    );
    for (text, countdown, volume) in [
        ("", 3, 80),
        ("song_rail = true\n", 3, 80),
        ("countdown_s = 0\n", 0, 80),
        ("countdown_s = 5\n", 5, 80),
        ("preview_volume = 0\n", 3, 0),
        ("preview_volume = 100\n", 3, 100),
        ("countdown_s = +4 # four\npreview_volume=70\n", 4, 70),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Loaded, "{text:?}");
        assert_eq!(l.file.values.countdown_s, countdown, "{text:?}");
        assert_eq!(l.file.values.preview_volume, volume, "{text:?}");
        assert_eq!(
            l.log_line(),
            format!(
                "loaded song_rail={} countdown_s={countdown} preview_volume={volume} skip_ready_confirm=false",
                l.file.values.song_rail
            )
        );
    }
}

/// C.43: a value out of range or of the wrong type makes the file ignored,
/// with the line number; the lines are kept.
#[test]
fn c43_out_of_range_values_are_refused() {
    let d = TempDir::new("c43bad");
    let countdown = "countdown_s must be an integer from 0 to 5";
    let volume = "preview_volume must be an integer from 0 to 100";
    for (text, reason) in [
        ("countdown_s = 6\n", format!("line 1: {countdown}")),
        ("countdown_s = -1\n", format!("line 1: {countdown}")),
        ("# c\ncountdown_s = true\n", format!("line 2: {countdown}")),
        ("countdown_s = 300\n", format!("line 1: {countdown}")),
        ("preview_volume = 101\n", format!("line 1: {volume}")),
        ("preview_volume = -1\n", format!("line 1: {volume}")),
        (
            "song_rail = true\npreview_volume = false\n",
            format!("line 2: {volume}"),
        ),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Ignored(reason.clone()), "{text:?}");
        assert_eq!(l.file.values, UiSettings::default(), "{text:?}");
        assert_eq!(
            l.file.lines,
            text.lines().map(str::to_owned).collect::<Vec<_>>()
        );
        assert_eq!(l.log_line(), format!("ignored reason=\"{reason}\""));
        // A rewrite comments the bad line out, so the file loads again.
        let g = l.file.with_countdown_s(2);
        settings::save_to(&d.file(), &g).unwrap();
        let again = settings::load_from(&d.file());
        assert_eq!(again.outcome, Outcome::Loaded, "{text:?}");
        assert_eq!(again.file.values.countdown_s, 2, "{text:?}");
    }
}

/// C.43: `with_countdown_s` / `with_preview_volume` replace the first line,
/// comment out later duplicates and bad lines, keep the other lines, append
/// when missing, and clamp to the range.
#[test]
fn c43_writers() {
    let f =
        settings::parse("# mine\npreview_volume = 50 # half\nsong_rail = true\nx = 1\n").unwrap();
    let g = f.with_preview_volume(70);
    assert_eq!(
        g.text(),
        "# mine\npreview_volume = 70 # half\nsong_rail = true\nx = 1\n"
    );
    assert_eq!(
        g.values,
        UiSettings {
            song_rail: true,
            countdown_s: 3,
            preview_volume: 70,
            skip_ready_confirm: false,
        }
    );
    let h = g.with_countdown_s(4);
    assert_eq!(
        h.text(),
        "# mine\npreview_volume = 70 # half\nsong_rail = true\nx = 1\ncountdown_s = 4\n"
    );
    assert_eq!(
        h.values,
        UiSettings {
            song_rail: true,
            countdown_s: 4,
            preview_volume: 70,
            skip_ready_confirm: false,
        }
    );
    // The rail keeps the other values.
    assert_eq!(
        h.with_song_rail(false).values,
        UiSettings {
            song_rail: false,
            countdown_s: 4,
            preview_volume: 70,
            skip_ready_confirm: false,
        }
    );
    // Clamped.
    assert_eq!(
        SettingsFile::default().with_countdown_s(9).text(),
        "countdown_s = 5\n"
    );
    assert_eq!(
        SettingsFile::default()
            .with_countdown_s(9)
            .values
            .countdown_s,
        5
    );
    assert_eq!(
        SettingsFile::default().with_preview_volume(250).text(),
        "preview_volume = 100\n"
    );
    // Lines with duplicates and bad lines, the `ignored` flag off (only the
    // key set is written): duplicates and bad lines commented out.
    let (lines, _) = settings::parse(
        "countdown_s = 9\nwhat\ncountdown_s = 1\npreview_volume = 10\npreview_volume = 20\n",
    )
    .unwrap_err();
    let f = SettingsFile {
        lines: lines.clone(),
        values: UiSettings::default(),
        unreadable: false,
        ignored: false,
    };
    let g = f.with_countdown_s(0);
    assert_eq!(
        g.text(),
        "countdown_s = 0\n# ignored: what\npreview_volume = 10\n# ignored: preview_volume = 20\n"
    );
    let back = settings::parse(&g.text()).unwrap();
    assert_eq!(back.values.countdown_s, 0);
    assert_eq!(back.values.preview_volume, 10);
    let g = f.with_preview_volume(30);
    assert_eq!(
        g.text(),
        "# ignored: countdown_s = 9\n# ignored: what\ncountdown_s = 1\npreview_volume = 30\n"
    );
    // The first valid `countdown_s` line is kept (the out-of-range one
    // before it is commented out).
    let back = settings::parse(&g.text()).unwrap();
    assert_eq!(back.values.countdown_s, 1);
    assert_eq!(back.values.preview_volume, 30);
    // The same lines as an ignored file (review 2026-11-30): every key
    // from the values, so the text holds what the session uses.
    let f = SettingsFile {
        lines,
        values: UiSettings::default(),
        unreadable: false,
        ignored: true,
    };
    let g = f.with_countdown_s(0);
    assert_eq!(
        g.text(),
        "countdown_s = 0\n# ignored: what\npreview_volume = 80\nsong_rail = false\nskip_ready_confirm = false\n"
    );
    assert!(!g.ignored);
    assert_eq!(settings::parse(&g.text()).unwrap().values, g.values);
}

/// C.43, review 2026-11-30 (R2, owner decision): a file ignored at load
/// (here a bad `countdown_s`) and rewritten on the first change gets the
/// session's values for every key, replacing the file's valid ones;
/// the bad line is commented out as before. The file and the session
/// agree, and the `saved` line matches what a relaunch loads.
#[test]
fn c43_rewrite_of_an_ignored_file_uses_the_session() {
    let d = TempDir::new("c43session");
    fs::write(
        d.file(),
        "# mine\npreview_volume = 10\ncountdown_s = 9\nsong_rail = true\nx = 1\n",
    )
    .unwrap();
    let l = settings::load_from(&d.file());
    assert!(matches!(l.outcome, Outcome::Ignored(_)), "{:?}", l.outcome);
    assert!(l.file.ignored);
    assert_eq!(l.file.values, UiSettings::default());
    let g = l.file.with_preview_volume(70);
    let saved = settings::save_to(&d.file(), &g).unwrap();
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "# mine\npreview_volume = 70\ncountdown_s = 3\nsong_rail = false\nx = 1\nskip_ready_confirm = false\n"
    );
    let again = settings::load_from(&d.file());
    assert_eq!(again.outcome, Outcome::Loaded);
    assert_eq!(again.file.values, g.values);
    assert_eq!(
        g.values,
        UiSettings {
            song_rail: false,
            countdown_s: 3,
            preview_volume: 70,
            skip_ready_confirm: false,
        }
    );
    assert_eq!(
        settings::saved_line(saved.values),
        "saved song_rail=false countdown_s=3 preview_volume=70 skip_ready_confirm=false"
    );
    assert_eq!(
        again.log_line(),
        "loaded song_rail=false countdown_s=3 preview_volume=70 skip_ready_confirm=false"
    );
    // A bad line the key rules reject (out of range): commented out, the
    // key written from the session.
    fs::write(d.file(), "preview_volume = 150 # loud\nsong_rail = true\n").unwrap();
    let l = settings::load_from(&d.file());
    assert!(l.file.ignored);
    let g = l.file.with_song_rail(true);
    settings::save_to(&d.file(), &g).unwrap();
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "preview_volume = 80 # loud\nsong_rail = true\ncountdown_s = 3\nskip_ready_confirm = false\n"
    );
    assert_eq!(settings::load_from(&d.file()).file.values, g.values);
    // Once rewritten, a later change writes its own key only.
    let h = settings::load_from(&d.file()).file.with_countdown_s(5);
    assert_eq!(
        h.text(),
        "preview_volume = 80 # loud\nsong_rail = true\ncountdown_s = 5\nskip_ready_confirm = false\n"
    );
}

/// C.43, review 2026-11-30 (R19): the replaced line keeps its trailing
/// comment (the gap before `#` kept, one space when there was none).
#[test]
fn c43_replaced_line_keeps_its_comment() {
    let f =
        settings::parse("song_rail = false   # rail\ncountdown_s = 2# two\npreview_volume = 50\n")
            .unwrap();
    let g = f
        .with_song_rail(true)
        .with_countdown_s(4)
        .with_preview_volume(60);
    assert_eq!(
        g.text(),
        "song_rail = true   # rail\ncountdown_s = 4 # two\npreview_volume = 60\n"
    );
    assert_eq!(settings::parse(&g.text()).unwrap().values, g.values);
}

/// C.43: a round trip of all three keys through the file, other lines kept;
/// the log lines carry the three fields.
#[test]
fn c43_round_trip_and_log_lines() {
    let d = TempDir::new("c43trip");
    let f = settings::parse("# keep me\nother = 1\n").unwrap();
    let g = f
        .with_song_rail(true)
        .with_countdown_s(0)
        .with_preview_volume(100);
    settings::save_to(&d.file(), &g).unwrap();
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "# keep me\nother = 1\nsong_rail = true\ncountdown_s = 0\npreview_volume = 100\n"
    );
    let l = settings::load_from(&d.file());
    assert_eq!(l.outcome, Outcome::Loaded);
    assert_eq!(l.file, g);
    assert_eq!(
        l.log_line(),
        "loaded song_rail=true countdown_s=0 preview_volume=100 skip_ready_confirm=false"
    );
    assert_eq!(
        settings::saved_line(g.values),
        "saved song_rail=true countdown_s=0 preview_volume=100 skip_ready_confirm=false"
    );
    let h = l.file.with_countdown_s(5).with_preview_volume(0);
    settings::save_to(&d.file(), &h).unwrap();
    let l = settings::load_from(&d.file());
    assert_eq!(
        l.file.values,
        UiSettings {
            song_rail: true,
            countdown_s: 5,
            preview_volume: 0,
            skip_ready_confirm: false,
        }
    );
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        "# keep me\nother = 1\nsong_rail = true\ncountdown_s = 5\npreview_volume = 0\n"
    );
}

/// C.48 (Story 6.3 AC 3, D6): `skip_ready_confirm` missing is false; `true`
/// and `false` parse; the other keys keep their values.
#[test]
fn c48_skip_ready_confirm_loads() {
    let d = TempDir::new("c48load");
    for (text, want) in [
        ("song_rail = true\n", false),
        ("skip_ready_confirm = true\n", true),
        ("skip_ready_confirm = false\n", false),
        (
            "# mine\nskip_ready_confirm = true # ticked\ncountdown_s = 2\n",
            true,
        ),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Loaded, "{text:?}");
        assert_eq!(l.file.values.skip_ready_confirm, want, "{text:?}");
        assert!(
            l.log_line()
                .ends_with(&format!(" skip_ready_confirm={want}"))
        );
    }
    let l = settings::load_from(&d.file());
    assert_eq!(l.file.values.countdown_s, 2);
    assert_eq!(
        l.log_line(),
        "loaded song_rail=false countdown_s=2 preview_volume=80 skip_ready_confirm=true"
    );
}

/// C.48: a value that is not a boolean makes the file ignored with its
/// reason and line number (the defaults apply, so the dialog is asked).
#[test]
fn c48_non_boolean_is_ignored() {
    let d = TempDir::new("c48bad");
    let rule = "skip_ready_confirm must be true or false";
    let shape = "skip_ready_confirm is not a boolean or an integer";
    for (text, reason) in [
        ("skip_ready_confirm = 1\n", format!("line 1: {rule}")),
        ("skip_ready_confirm = 0 # off\n", format!("line 1: {rule}")),
        ("# c\nskip_ready_confirm = -3\n", format!("line 2: {rule}")),
        (
            "skip_ready_confirm = \"true\"\n",
            format!("line 1: {shape}"),
        ),
        (
            "song_rail = true\nskip_ready_confirm = yes\n",
            format!("line 2: {shape}"),
        ),
    ] {
        fs::write(d.file(), text).unwrap();
        let l = settings::load_from(&d.file());
        assert_eq!(l.outcome, Outcome::Ignored(reason.clone()), "{text:?}");
        assert_eq!(l.file.values, UiSettings::default(), "{text:?}");
        assert_eq!(l.log_line(), format!("ignored reason=\"{reason}\""));
        // A rewrite comments the bad line out, so the file loads again.
        let g = l.file.with_skip_ready_confirm(true);
        settings::save_to(&d.file(), &g).unwrap();
        let again = settings::load_from(&d.file());
        assert_eq!(again.outcome, Outcome::Loaded, "{text:?}");
        assert!(again.file.values.skip_ready_confirm, "{text:?}");
    }
}

/// C.48: `with_skip_ready_confirm` replaces the line (keeping its comment)
/// or appends it, keeps the other lines and values; the result parses.
#[test]
fn c48_writer() {
    let f = settings::parse("# mine\ncountdown_s = 4\nx = 1\n").unwrap();
    let g = f.with_skip_ready_confirm(true);
    assert_eq!(
        g.text(),
        "# mine\ncountdown_s = 4\nx = 1\nskip_ready_confirm = true\n"
    );
    assert_eq!(
        g.values,
        UiSettings {
            song_rail: false,
            countdown_s: 4,
            preview_volume: 80,
            skip_ready_confirm: true,
        }
    );
    assert_eq!(settings::parse(&g.text()).unwrap().values, g.values);
    let h = settings::parse("skip_ready_confirm = true # ticked\nsong_rail = true\n")
        .unwrap()
        .with_skip_ready_confirm(false);
    assert_eq!(
        h.text(),
        "skip_ready_confirm = false # ticked\nsong_rail = true\n"
    );
    assert!(!h.values.skip_ready_confirm);
    assert!(h.values.song_rail);
    // The other writers keep it.
    let k = g.with_song_rail(true).with_countdown_s(1);
    assert!(k.values.skip_ready_confirm);
    assert_eq!(settings::parse(&k.text()).unwrap().values, k.values);
}

/// C.48: the log fields carry the fourth key; an ignored file rewritten by
/// `with_skip_ready_confirm` writes all four keys from the session, and a
/// relaunch loads what was saved.
#[test]
fn c48_log_fields_and_ignored_rewrite() {
    let d = TempDir::new("c48ign");
    assert_eq!(
        UiSettings {
            skip_ready_confirm: true,
            ..UiSettings::default()
        }
        .log_fields(),
        "song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=true"
    );
    fs::write(d.file(), "song_rail = true\nskip_ready_confirm = 2\n").unwrap();
    let l = settings::load_from(&d.file());
    assert!(l.file.ignored);
    let g = l.file.with_skip_ready_confirm(true);
    let saved = settings::save_to(&d.file(), &g).unwrap();
    assert_eq!(
        fs::read_to_string(d.file()).unwrap(),
        concat!(
            "song_rail = false\nskip_ready_confirm = true\n",
            "countdown_s = 3\npreview_volume = 80\n"
        )
    );
    assert_eq!(
        settings::saved_line(saved.values),
        "saved song_rail=false countdown_s=3 preview_volume=80 skip_ready_confirm=true"
    );
    let again = settings::load_from(&d.file());
    assert_eq!(again.outcome, Outcome::Loaded);
    assert_eq!(again.file.values, g.values);
}
