//! G.61 (Story 7.1 AC 2, D2): `ocb-dev export` writes the timeline the app
//! sends. For every bundled example and every test piece, at 100 % / Auto,
//! 80 % / +1 and 87 % / Auto (a whole % only the BPM field gives), the app's
//! compiled timeline (`song::example`, `song::from_bytes`,
//! `Song::with_settings`) and the export body are equal byte for byte; the
//! same for Play from cursor in the middle of the song (a µs cursor), at or
//! before the first note, and after the last note. No harness, no clock.
//!
//! Scope: the app and the export call the same `ocb_core::pipeline` build,
//! so this test cannot see a change in that shared code (the core goldens
//! C.35, C.53, C.55, C.56 and the settings tests C.40 do). It guards the glue
//! that is not shared: the text loading (BOM, `song::from_bytes` against
//! `text::parse`), the mapping of the settings, the cursor handling at the
//! edges and the bundled profile the binary embeds. The app's own play
//! decisions (`app.rs`: a too-short refusal, the fallback to the start when
//! no note is left) are not the export's.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ocb_app::song::{self, EXAMPLES, Settings, Song};
use ocb_core::pipeline::BuildSettings;
use ocb_services::profiles;

fn profile() -> ocb_core::profile::Profile {
    profiles::bundled_only().profile
}

fn pieces() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/scores")
}

const SETTINGS: [Settings; 3] = [
    Settings {
        transpose: None,
        tempo_pct: 100,
    },
    Settings {
        transpose: Some(1),
        tempo_pct: 80,
    },
    Settings {
        transpose: None,
        tempo_pct: 87,
    },
];

/// The app's songs: the four examples and the test pieces, with their
/// source text.
fn songs() -> Vec<(String, String, Song)> {
    let p = profile();
    let mut v: Vec<(String, String, Song)> = EXAMPLES
        .iter()
        .map(|e| (e.file.to_owned(), e.text.to_owned(), song::example(e, &p)))
        .collect();
    for n in [
        "reference",
        "reference-1min",
        "metronome-120",
        "timing-5min",
    ] {
        let file = format!("{n}.txt");
        let text = std::fs::read_to_string(pieces().join(&file)).unwrap();
        let s = song::from_bytes(&file, text.as_bytes(), &p).unwrap();
        v.push((file, text, s));
    }
    // A song that starts with a rest, with Notepad's BOM: a cursor before
    // its first note is not 0.
    let text = "\u{feff}tempo 120\nr/2 D5/4 F5/4 A5/4 B5/4 D6/4 B5/4 A5/4 F5/4\n".to_owned();
    let s = song::from_bytes("rest-first.txt", text.as_bytes(), &p).unwrap();
    v.push(("rest-first.txt".to_owned(), text, s));
    v
}

fn try_export(
    file: &str,
    text: &str,
    s: Settings,
    from_us: Option<u64>,
) -> Result<ocb_dev::export::Export, String> {
    ocb_dev::export::export(
        file,
        text,
        "bundled",
        &profile(),
        BuildSettings {
            tempo_pct: s.tempo_pct,
            transpose: s.transpose,
        },
        from_us,
    )
}

fn export(file: &str, text: &str, s: Settings, from_us: Option<u64>) -> ocb_dev::export::Export {
    try_export(file, text, s, from_us).unwrap()
}

fn header(e: &ocb_dev::export::Export) -> &str {
    e.csv.lines().next().unwrap()
}

#[test]
fn g61_bundled_profile_is_the_apps() {
    // The binary embeds its own copy of the bundled profile; it must be the
    // one the app resolves.
    assert_eq!(ocb_dev::export::bundled_profile().unwrap(), profile());
}

#[test]
fn g61_export_equals_the_app_timeline() {
    let p = profile();
    for (file, text, base) in songs() {
        for s in SETTINGS {
            let app = base.with_settings(s, &p);
            let e = export(&file, &text, s, None);
            assert_eq!(e.body, app.compiled.timeline.to_csv(), "{file} {s:?}");
            assert!(
                header(&e).contains(&format!(" shift={} ", app.fit.shift)),
                "{file} {s:?}"
            );
            assert!(
                header(&e).contains(" cursor_us=0 start_us=0 "),
                "{file} {s:?}"
            );
        }
    }
}

#[test]
fn g61_export_from_cursor_equals_play_from_cursor() {
    let p = profile();
    for (file, text, base) in songs() {
        for s in SETTINGS {
            let app = base.with_settings(s, &p);
            // A cursor in the middle of the song, in µs as the app keeps it
            // (not on a whole millisecond).
            let cursor_us = app.duration_us() / 2 + 123;
            let from_us = song::play_start_us(&app, cursor_us);
            assert!(from_us > 0, "{file} {s:?}");
            let sliced = song::from_cursor(&app, from_us, &p).unwrap();
            let e = export(&file, &text, s, Some(cursor_us));
            assert_eq!(e.body, sliced.timeline.to_csv(), "{file} {s:?}");
            assert!(
                header(&e).contains(&format!(" cursor_us={cursor_us} start_us={from_us} ")),
                "{file} {s:?}"
            );
        }
    }
}

#[test]
fn g61_cursor_at_the_edges() {
    let p = profile();
    for (file, text, base) in songs() {
        let s = SETTINGS[0];
        let app = base.with_settings(s, &p);
        let first_us = app
            .fit
            .notes
            .iter()
            .filter(|n| n.pitch.is_some())
            .map(|n| n.start_us)
            .min()
            .unwrap();
        // At or before the first note: the app plays the whole song, and so
        // does the export (its header says where the body starts).
        if file == "rest-first.txt" {
            assert_eq!(first_us, 1_000_000);
        }
        for cursor_us in [0, first_us / 2, first_us] {
            assert_eq!(song::play_start_us(&app, cursor_us), 0, "{file}");
            let e = export(&file, &text, s, Some(cursor_us));
            assert_eq!(e.body, app.compiled.timeline.to_csv(), "{file} {cursor_us}");
            assert!(
                header(&e).contains(&format!(" cursor_us={cursor_us} start_us=0 ")),
                "{file} {cursor_us}"
            );
        }
        // After the last note: the app falls back to the start
        // (`play_start_us` is 0, nothing left to slice), the export refuses
        // (AC 3) so a bench run never measures a body it did not ask for.
        let past_us = app.duration_us() + 1;
        assert_eq!(song::play_start_us(&app, past_us), 0, "{file}");
        assert!(song::from_cursor(&app, past_us, &p).is_none(), "{file}");
        let err = try_export(&file, &text, s, Some(past_us)).unwrap_err();
        assert!(err.contains("after the last note"), "{file}: {err}");
    }
}
