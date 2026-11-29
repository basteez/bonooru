//! C.42 (Story 5.12 AC 5, D1): the app settings file
//! `ocb_services::settings`. Temp dirs only, never the real config dir; a
//! fresh dir per test (E4-A4). The save job is waited for with a bounded
//! poll, no sleep.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ocb_services::settings::{self, MAX_SETTINGS_BYTES, Outcome, SettingsFile, Store, UiSettings};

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
    assert_eq!(l.log_line(), "loaded song_rail=false");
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
        assert_eq!(l.log_line(), format!("loaded song_rail={want}"));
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
    assert_eq!(l.file, SettingsFile::default());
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
        "# Bonooru\ncountdown_s = 3\n\nsong_rail = true\nvolume = 80\n"
    );
    assert_eq!(g.values, UiSettings { song_rail: true });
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
    // An ignored file's lines: the bad `song_rail` line is replaced, a
    // line that could not be parsed is kept verbatim, a duplicate dropped.
    let (lines, _) =
        settings::parse("song_rail = maybe\nwhat is this\nsong_rail = true\n").unwrap_err();
    let f = SettingsFile {
        lines,
        values: UiSettings::default(),
    };
    assert_eq!(
        f.with_song_rail(true).text(),
        "song_rail = true\nwhat is this\n"
    );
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
        assert!(!settings::temp_path(&path).exists());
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

/// The atomic write: the temp file is `settings.toml.tmp` next to the file;
/// a failed rename leaves the old content and no temp file.
#[test]
fn c42_atomic_write() {
    let d = TempDir::new("atomic");
    assert_eq!(
        settings::temp_path(&d.file()),
        d.0.join("settings.toml.tmp")
    );
    // A directory with content where the file should be: the rename fails.
    fs::create_dir_all(d.file()).unwrap();
    fs::write(d.file().join("keep"), "x").unwrap();
    let err = settings::save_to(&d.file(), &SettingsFile::default().with_song_rail(true));
    assert!(err.is_err(), "{err:?}");
    assert!(!settings::temp_path(&d.file()).exists(), "temp file left");
    assert_eq!(fs::read_to_string(d.file().join("keep")).unwrap(), "x");
    // A stale temp file from a crash is overwritten, then renamed away.
    fs::remove_dir_all(d.file()).unwrap();
    fs::write(d.file(), "song_rail = false\n").unwrap();
    fs::write(
        settings::temp_path(&d.file()),
        "garbage that is longer than the new text\n",
    )
    .unwrap();
    settings::save_to(&d.file(), &SettingsFile::default().with_song_rail(true)).unwrap();
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = true\n");
    assert!(!settings::temp_path(&d.file()).exists());
}

/// The log lines: words and quoted, cleaned reasons.
#[test]
fn c42_log_lines() {
    assert_eq!(
        settings::saved_line(UiSettings { song_rail: true }),
        "saved song_rail=true"
    );
    assert_eq!(
        settings::error_line("Permission denied (os error 13)"),
        "error reason=\"Permission denied (os error 13)\""
    );
    assert_eq!(
        settings::ignored_line("a\nb \"c\""),
        "ignored reason=\"a b \\\"c\\\"\""
    );
}

/// The save job saves in order on its own thread and reports each result.
#[test]
fn c42_save_job() {
    let d = TempDir::new("job");
    let jobs = settings::spawn_saver(Store::at(d.file()), Box::new(|| {})).unwrap();
    assert!(jobs.try_submit(SettingsFile::default().with_song_rail(true)));
    assert!(jobs.try_submit(SettingsFile::default().with_song_rail(false)));
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while got.len() < 2 && Instant::now() < deadline {
        match jobs.try_take() {
            Some(r) => got.push(r),
            None => std::thread::yield_now(),
        }
    }
    assert_eq!(
        got,
        [
            Ok(UiSettings { song_rail: true }),
            Ok(UiSettings { song_rail: false })
        ]
    );
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "song_rail = false\n");
    // A failing save reports the reason.
    let bad = settings::spawn_saver(Store::none(), Box::new(|| {})).unwrap();
    assert!(bad.try_submit(SettingsFile::default()));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut r = None;
    while r.is_none() && Instant::now() < deadline {
        r = bad.try_take();
        if r.is_none() {
            std::thread::yield_now();
        }
    }
    assert_eq!(r, Some(Err("no config directory".to_owned())));
    assert!(jobs.shut_down());
    assert!(bad.shut_down());
}
