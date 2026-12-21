//! C.54 (Story 7.1 AC 1, 3, 7): `ocb-dev export`. Every bundled example
//! and test piece exports and the file is a valid `ocb-dev` timeline; the
//! test pieces' goldens equal the export body; the header, the summary,
//! the options and every error case (exit 2). Pure: no port, no clock.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use ocb_core::pipeline::BuildSettings;
use ocb_dev::export::{self, Options};
use ocb_dev::timeline;

fn app_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scores() -> PathBuf {
    app_dir().join("core/tests/fixtures/scores")
}

/// Every score `export` must handle: the bundled examples and the test
/// pieces.
fn all_scores() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        "ode-to-joy",
        "greensleeves",
        "frere-jacques",
        "twinkle-twinkle",
    ]
    .iter()
    .map(|n| app_dir().join(format!("examples/{n}.txt")))
    .collect();
    for n in [
        "reference",
        "reference-1min",
        "metronome-120",
        "timing-5min",
    ] {
        v.push(scores().join(format!("{n}.txt")));
    }
    v
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ocb-dev"))
        .args(args)
        .output()
        .unwrap()
}

fn export_file(path: &Path, settings: BuildSettings, from_us: Option<u64>) -> export::Export {
    let src = std::fs::read_to_string(path).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    export::export(
        &name,
        &src,
        "bundled:oot-switch2-1.1.1.toml",
        &export::bundled_profile().unwrap(),
        settings,
        from_us,
    )
    .unwrap()
}

/// The text after the header line.
fn body(csv: &str) -> &str {
    let (first, rest) = csv.split_once('\n').unwrap();
    assert!(first.starts_with("# ocb-dev export: "), "{first}");
    rest
}

#[test]
fn c54_every_score_exports_and_plays() {
    let settings = [
        BuildSettings::default(),
        BuildSettings {
            tempo_pct: 80,
            transpose: Some(1),
        },
    ];
    for path in all_scores() {
        for s in settings {
            let e = export_file(&path, s, None);
            assert_eq!(body(&e.csv), e.body);
            let tl = timeline::parse(&e.csv)
                .unwrap_or_else(|err| panic!("{}: {s:?}: {err}", path.display()));
            assert_eq!(tl.lead_us, 500_000);
            assert_eq!(
                *tl.events.last().map(|e| &e.1).unwrap(),
                timeline::neutral_end()
            );
        }
    }
}

#[test]
fn c54_test_piece_goldens_equal_the_export() {
    for n in [
        "reference",
        "reference-1min",
        "metronome-120",
        "timing-5min",
    ] {
        let e = export_file(
            &scores().join(format!("{n}.txt")),
            BuildSettings::default(),
            None,
        );
        let golden = std::fs::read_to_string(scores().join(format!("{n}.timeline.csv")))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(e.body, golden, "{n}");
    }
}

#[test]
fn c54_header_and_summary() {
    let out = run(&[
        "export",
        scores().join("metronome-120.txt").to_str().unwrap(),
        "--tempo",
        "90",
        "--transpose",
        "-2",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let csv = String::from_utf8(out.stdout).unwrap();
    let first = csv.lines().next().unwrap();
    assert!(
        first.starts_with(
            "# ocb-dev export: score=metronome-120.txt profile=bundled:oot-switch2-1.1.1.toml tempo=90 transpose=-2 shift=-2 cursor_us=0 start_us=0 version="
        ),
        "{first}"
    );
    // The header is a comment the streamer skips, never the lead key.
    assert!(!first.contains("start_lead_us:"));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("ocb-dev export metronome-120.txt: played=360 too_short=0 repressed=0 dropped=0 beyond_limit=0 official_songs=0 duration=1:"),
        "{err}"
    );
    // Ode to Joy at Auto: the fit's +12.
    let out = run(&[
        "export",
        app_dir().join("examples/ode-to-joy.txt").to_str().unwrap(),
    ]);
    let csv = String::from_utf8(out.stdout).unwrap();
    assert!(
        csv.lines()
            .next()
            .unwrap()
            .contains(" transpose=auto shift=12 ")
    );
}

#[test]
fn c54_output_file_and_profile_option() {
    let dir = std::env::temp_dir().join(format!("ocb-dev-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out_path = dir.join("out.csv");
    let profile = app_dir().join("profiles/oot-switch2-1.1.1.toml");
    let out = run(&[
        "export",
        scores().join("reference.txt").to_str().unwrap(),
        "--profile",
        profile.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert!(out.stdout.is_empty());
    let written = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        written
            .lines()
            .next()
            .unwrap()
            .contains(" profile=oot-switch2-1.1.1.toml ")
    );
    let golden = std::fs::read_to_string(scores().join("reference.timeline.csv"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(body(&written), golden);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn c54_from_cursor() {
    let path = scores().join("metronome-120.txt");
    let whole = export_file(&path, BuildSettings::default(), None);
    // At or before the first note: the song's own timeline (as the app).
    assert_eq!(
        export_file(&path, BuildSettings::default(), Some(0)).body,
        whole.body
    );
    // From 30 s: the sixteenths only (240 notes), recompiled from time 0.
    let e = export_file(&path, BuildSettings::default(), Some(30_000_000));
    assert!(e.summary.contains(" played=240 "), "{}", e.summary);
    assert!(
        e.csv
            .lines()
            .next()
            .unwrap()
            .contains(" cursor_us=30000000 start_us=30000000 ")
    );
    // --from-ms and --from-us give the same file.
    let ms = run(&["export", path.to_str().unwrap(), "--from-ms", "30000"]);
    let us = run(&["export", path.to_str().unwrap(), "--from-us", "30000000"]);
    assert_eq!(ms.status.code(), Some(0));
    assert_eq!(ms.stdout, us.stdout);
    let tl = timeline::parse(&e.csv).unwrap();
    assert!(tl.events.last().unwrap().0 < 31_000_000);
    // After the last note: exit 2.
    let out = run(&["export", path.to_str().unwrap(), "--from-ms", "61000"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("after the last note"), "{err}");
}

#[test]
fn c54_options_parse() {
    let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        export::parse_args(&args(&["a.txt"])).unwrap(),
        Options {
            score: PathBuf::from("a.txt"),
            profile: None,
            settings: BuildSettings::default(),
            from_us: None,
            out: None,
        }
    );
    let o = export::parse_args(&args(&[
        "--tempo",
        "150",
        "a.txt",
        "--transpose",
        "auto",
        "--from-ms",
        "5",
    ]))
    .unwrap();
    assert_eq!(o.settings.tempo_pct, 150);
    assert_eq!(o.settings.transpose, None);
    assert_eq!(o.from_us, Some(5000));
    let o = export::parse_args(&args(&["a.txt", "--from-us", "10020048"])).unwrap();
    assert_eq!(o.from_us, Some(10_020_048));
    for c in [
        &["a.txt", "--from-ms", "1", "--from-us", "1"][..],
        &["a.txt", "--from-us", "1", "--from-us", "2"],
        &["a.txt", "--from-us", "1.5"],
    ] {
        assert!(export::parse_args(&args(c)).is_err(), "{c:?}");
    }
    // Any whole % in range, as the app's BPM field gives (`song::pct_for`).
    for t in ["50", "51", "55", "81", "87", "100", "145", "150"] {
        assert!(
            export::parse_args(&args(&["a.txt", "--tempo", t])).is_ok(),
            "{t}"
        );
    }
    for t in ["45", "49", "151", "155", "x", "-5", "87.5"] {
        assert!(
            export::parse_args(&args(&["a.txt", "--tempo", t])).is_err(),
            "{t}"
        );
    }
    for t in ["-24", "0", "24", "auto"] {
        assert!(
            export::parse_args(&args(&["a.txt", "--transpose", t])).is_ok(),
            "{t}"
        );
    }
    for t in ["-25", "25", "1.5", "Auto"] {
        assert!(
            export::parse_args(&args(&["a.txt", "--transpose", t])).is_err(),
            "{t}"
        );
    }
}

#[test]
fn c54_errors_exit_2() {
    let dir = std::env::temp_dir().join(format!("ocb-dev-export-err-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.txt");
    std::fs::write(&bad, "tempo 120\nC5/4 H4/4\n").unwrap();
    let empty = dir.join("empty.txt");
    std::fs::write(&empty, "# nothing\n").unwrap();
    let met = scores().join("metronome-120.txt");
    let met = met.to_str().unwrap();
    let missing = dir.join("missing.txt");
    let no_profile = dir.join("none.toml");
    let cases: Vec<Vec<&str>> = vec![
        vec!["export"],
        vec!["export", missing.to_str().unwrap()],
        vec!["export", bad.to_str().unwrap()],
        vec!["export", empty.to_str().unwrap()],
        vec!["export", met, "--bogus"],
        vec!["export", met, "--tempo", "200"],
        vec!["export", met, "--tempo"],
        vec!["export", met, "--transpose", "30"],
        vec!["export", met, "--from-ms", "999999"],
        vec!["export", met, "--from-us", "60100000"],
        vec!["export", met, "--from-ms", "1", "--from-us", "1"],
        vec!["export", met, "--profile", no_profile.to_str().unwrap()],
        vec!["export", met, met],
    ];
    for c in cases {
        let out = run(&c);
        assert_eq!(out.status.code(), Some(2), "{c:?}");
        assert!(out.stdout.is_empty(), "{c:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err.lines().count(), 1, "{c:?}: {err}");
        assert!(err.starts_with("ocb-dev export: "), "{c:?}: {err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn c54_port_mode_unchanged() {
    // No arguments, one argument, or a flag: the usage, exit 2, as before.
    for c in [vec![], vec!["/dev/cu.usbmodem1"], vec!["-x", "soak"]] {
        let out = run(&c);
        assert_eq!(out.status.code(), Some(2), "{c:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.starts_with("usage: ocb-dev <port>"), "{err}");
    }
}

#[test]
fn c54_too_short_warns() {
    // Review #1 F5: a timeline the app would refuse is still written (exit
    // 0), with a warning line after the summary.
    let src = "tempo 400\nD5/16 F5/16 A5/16 B5/16 D6/4\n";
    let e = export::export(
        "short.txt",
        src,
        "bundled",
        &export::bundled_profile().unwrap(),
        BuildSettings::default(),
        None,
    )
    .unwrap();
    let lines: Vec<&str> = e.summary.lines().collect();
    assert_eq!(lines.len(), 2, "{}", e.summary);
    assert!(!lines[0].contains(" too_short=0 "), "{}", e.summary);
    assert!(
        lines[1].ends_with("too short, the app would refuse this play"),
        "{}",
        e.summary
    );
    // The metronome has none: one summary line only.
    let met = export_file(
        &scores().join("metronome-120.txt"),
        BuildSettings::default(),
        None,
    );
    assert_eq!(met.summary.lines().count(), 1, "{}", met.summary);
}

/// The bundled profile narrowed to 74..=80 with one test song (R2-11).
/// The text is normalised to LF first: the Windows runner checks the
/// profile out with CRLF (core.autocrlf), where the `\npitch = N\n` match
/// failed, every fingering block was dropped and the parse refused the
/// profile ("missing field `fingerings`", review #3 CI finding).
fn narrow_profile(text: &str) -> String {
    let narrow: String = text
        .replace("\r\n", "\n")
        .replace("low = 71 ", "low = 74 ")
        .replace("high = 89 ", "high = 80 ")
        .split("\n[[")
        .enumerate()
        .filter(|(_, block)| {
            !block.starts_with("songs]]")
                && (!block.starts_with("fingerings]]")
                    || (74..=80).any(|m| block.contains(&format!("\npitch = {m}\n"))))
        })
        .map(|(i, block)| {
            if i == 0 {
                block.to_owned()
            } else {
                format!("\n[[{block}")
            }
        })
        .collect();
    format!("{narrow}\n[[songs]]\ntitle = \"Test\"\npitches = [74, 77, 74]\n")
}

#[test]
fn c54_narrow_profile_is_line_ending_proof() {
    // The guard for the Windows-only failure, run on every OS: the same
    // narrowing from a CRLF copy of the profile parses and keeps the
    // fingerings in range.
    let lf = narrow_profile(export::BUNDLED_PROFILE);
    let crlf = narrow_profile(
        &export::BUNDLED_PROFILE
            .replace("\r\n", "\n")
            .replace('\n', "\r\n"),
    );
    assert_eq!(lf, crlf);
    ocb_core::profile::parse(&crlf).unwrap();
}

#[test]
fn c54_nothing_played_is_an_error() {
    // Review #2 R2-11: a score whose notes the fit drops entirely would
    // export an empty timeline; it is refused as "no notes" is (exit 2).
    // A profile whose range is under an octave cannot fold C5 into it.
    let narrow = narrow_profile(export::BUNDLED_PROFILE);
    let profile = ocb_core::profile::parse(&narrow).unwrap();
    let src = "tempo 120\nC5/4 C5/4\n";
    let e = export::export(
        "low.txt",
        src,
        "narrow",
        &profile,
        BuildSettings {
            tempo_pct: 100,
            transpose: Some(0),
        },
        None,
    );
    let err = e.unwrap_err();
    assert!(err.starts_with("low.txt: no note to play"), "{err}");
}

#[test]
fn c54_help_only_as_an_option() {
    // Review #2 R2-10: `--help` as the value of an option is that value
    // (refused here), not a help request; as an option it prints the usage.
    let met = scores().join("metronome-120.txt");
    let met = met.to_str().unwrap();
    let out = run(&["export", met, "-o", "--help"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(!Path::new("--help").exists());
    for c in [vec!["export", "--help"], vec!["export", met, "-h"]] {
        let out = run(&c);
        assert_eq!(out.status.code(), Some(0), "{c:?}");
        assert!(
            String::from_utf8(out.stdout)
                .unwrap()
                .starts_with("usage: ocb-dev export")
        );
    }
}

#[test]
fn c54_closed_stdout_is_an_error() {
    // Review #3 L14: a write error on stdout (a closed pipe) is reported
    // for exit 2; `print!` panicked with exit 101.
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let err = export::write_stdout(&mut Closed, "t_us,state\n").unwrap_err();
    assert!(err.starts_with("stdout: "), "{err}");
    let mut buf = Vec::new();
    export::write_stdout(&mut buf, "abc").unwrap();
    assert_eq!(buf, b"abc");
}
