//! G.61 (Story 7.1 AC 2, D2): `ocb-dev export` writes the timeline the app
//! sends. For every bundled example and every test piece, at tempo 100 % /
//! Auto and at 80 % / +1, the app's compiled timeline (`song::example`,
//! `song::from_bytes`, `Song::with_settings`) and the export body are equal
//! byte for byte; the same for Play from cursor. No harness, no clock.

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

const SETTINGS: [Settings; 2] = [
    Settings {
        transpose: None,
        tempo_pct: 100,
    },
    Settings {
        transpose: Some(1),
        tempo_pct: 80,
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
    v
}

fn export(file: &str, text: &str, s: Settings, from_ms: Option<u64>) -> ocb_dev::export::Export {
    ocb_dev::export::export(
        file,
        text,
        "bundled",
        &profile(),
        BuildSettings {
            tempo_pct: s.tempo_pct,
            transpose: s.transpose,
        },
        from_ms,
    )
    .unwrap()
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
                e.csv
                    .lines()
                    .next()
                    .unwrap()
                    .contains(&format!(" shift={} ", app.fit.shift)),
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
            // A cursor in the middle of the song, on a whole millisecond.
            let cursor_us = app.duration_us() / 2 / 1000 * 1000;
            let from_us = song::play_start_us(&app, cursor_us);
            assert!(from_us > 0, "{file} {s:?}");
            let sliced = song::from_cursor(&app, from_us, &p).unwrap();
            let e = export(&file, &text, s, Some(cursor_us / 1000));
            assert_eq!(e.body, sliced.timeline.to_csv(), "{file} {s:?}");
        }
    }
}
