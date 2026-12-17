//! C.36 (Story 5.6): official-song detection. The bundled song data, the
//! `[[songs]]` validation, detection on the played line (consecutive exact
//! pitches, any tempo or fingering, every occurrence), no effect on the
//! timeline, and no song title in the app's code. Pure; literals expected.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use ocb_core::pipeline::{self, Compiled, FitInput};
use ocb_core::profile::{self, Profile, ProfileError};
use ocb_core::score::Note;

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn bundled() -> String {
    std::fs::read_to_string(app_dir().join("profiles/oot-switch2-1.1.1.toml"))
        .unwrap()
        .replace("\r\n", "\n")
}

fn oot() -> Profile {
    profile::parse(&bundled()).unwrap()
}

/// Sounding pitches as quarter notes at `us` µs each, in range (shift 0).
fn line(pitches: &[u8], us: u64) -> Vec<Note> {
    pitches
        .iter()
        .enumerate()
        .map(|(i, &pitch)| Note {
            pitch,
            start_us: i as u64 * us,
            duration_us: us,
        })
        .collect()
}

fn compile(notes: &[Note], p: &Profile) -> Compiled {
    let fit = pipeline::fit(
        &pipeline::mono(notes),
        &FitInput {
            score_transpose: 0,
            manual: Some(0),
        },
        p,
    );
    pipeline::compile(&fit, p)
}

fn hits(c: &Compiled) -> Vec<(String, Vec<usize>)> {
    c.report
        .songs
        .iter()
        .map(|h| (h.title.clone(), h.notes.clone()))
        .collect()
}

const SONGS: [(&str, &[u8]); 12] = [
    ("Zelda's Lullaby", &[83, 86, 81, 83, 86, 81]),
    ("Epona's Song", &[86, 83, 81, 86, 83, 81]),
    ("Saria's Song", &[77, 81, 83, 77, 81, 83]),
    ("Sun's Song", &[81, 77, 86, 81, 77, 86]),
    ("Song of Time", &[81, 74, 77, 81, 74, 77]),
    ("Song of Storms", &[74, 77, 86, 74, 77, 86]),
    ("Minuet of Forest", &[74, 86, 83, 81, 83, 81]),
    ("Bolero of Fire", &[77, 74, 77, 74, 81, 77, 81, 77]),
    ("Serenade of Water", &[74, 77, 81, 81, 83]),
    ("Requiem of Spirit", &[74, 77, 74, 81, 77, 74]),
    ("Nocturne of Shadow", &[83, 81, 81, 74, 83, 81, 77]),
    ("Prelude of Light", &[86, 81, 86, 81, 83, 86]),
];

/// AC 1: the bundled data.
#[test]
fn c36_bundled_songs() {
    let p = oot();
    assert_eq!(p.schema, 2);
    let got: Vec<(&str, &[u8])> = p
        .songs
        .iter()
        .map(|s| (s.title.as_str(), s.pitches.as_slice()))
        .collect();
    assert_eq!(got, SONGS.to_vec());
}

fn invalid(text: &str) -> String {
    match profile::parse(text) {
        Err(ProfileError::Invalid { field, rule, .. }) => {
            if field.is_empty() {
                rule
            } else {
                field
            }
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
}

/// AC 1: validation of `[[songs]]`.
#[test]
fn c36_validation() {
    let b = bundled();
    assert_eq!(
        invalid(&b.replacen("title = \"Epona's Song\"", "title = \"\"", 1)),
        "songs[1].title"
    );
    assert_eq!(
        invalid(&b.replacen("title = \"Epona's Song\"", "title = \"Zelda's Lullaby\"", 1)),
        "songs[1].title"
    );
    assert_eq!(
        invalid(&b.replacen("pitches = [74, 77, 81, 81, 83]", "pitches = [74]", 1)),
        "songs[8].pitches"
    );
    let seventeen = format!("pitches = [{}]", ["74"; 17].join(", "));
    assert_eq!(
        invalid(&b.replacen("pitches = [74, 77, 81, 81, 83]", &seventeen, 1)),
        "songs[8].pitches"
    );
    assert_eq!(
        invalid(&b.replacen(
            "pitches = [74, 77, 81, 81, 83]",
            "pitches = [74, 77, 81, 81, 90]",
            1
        )),
        "songs[8].pitches[4]"
    );
    // A missing table is a shape error.
    let cut = &b[..b.find("\n[[songs]]").unwrap()];
    assert!(invalid(cut).contains("songs"), "{}", invalid(cut));
    // An empty list is refused (it would turn the warning off silently).
    let empty = format!(
        "songs = []\n{}",
        &b[..b.find("\n# Official songs").unwrap()]
    );
    assert_eq!(invalid(&empty), "songs");
    // Sixteen pitches are fine.
    let sixteen = format!("pitches = [{}]", ["74"; 16].join(", "));
    assert!(profile::parse(&b.replacen("pitches = [74, 77, 81, 81, 83]", &sixteen, 1)).is_ok());
}

/// AC 3: detection.
#[test]
fn c36_detection() {
    let p = oot();
    // Each song alone, at a slow and a fast tempo.
    for (title, pitches) in SONGS {
        for us in [300_000u64, 2_000_000] {
            let c = compile(&line(pitches, us), &p);
            assert_eq!(
                hits(&c),
                vec![(title.to_owned(), (0..pitches.len()).collect::<Vec<_>>())],
                "{title} at {us} µs"
            );
        }
    }
    // Inside a longer melody, twice.
    let mut m = vec![72u8, 72];
    m.extend_from_slice(SONGS[4].1); // Song of Time at 2..8
    m.push(79);
    m.extend_from_slice(SONGS[4].1); // again at 9..15
    let c = compile(&line(&m, 400_000), &p);
    assert_eq!(
        hits(&c),
        vec![
            ("Song of Time".to_owned(), (2..8).collect::<Vec<_>>()),
            ("Song of Time".to_owned(), (9..15).collect::<Vec<_>>()),
        ]
    );
    // Overlapping occurrences: Saria's song with its first three notes
    // repeated → matches at 0 and 3.
    let saria = [77u8, 81, 83, 77, 81, 83, 77, 81, 83];
    let c = compile(&line(&saria, 400_000), &p);
    assert_eq!(
        hits(&c).iter().map(|h| h.1[0]).collect::<Vec<_>>(),
        vec![0, 3]
    );
    // A near miss: one pitch off.
    let mut miss = SONGS[0].1.to_vec();
    miss[5] = 80;
    assert!(hits(&compile(&line(&miss, 400_000), &p)).is_empty());
    // Exact pitch, not pitch class: Saria's song with its B5 played an
    // octave lower (71, still in range) is not the song.
    let octave_off = [77u8, 81, 71, 77, 81, 83];
    assert!(hits(&compile(&line(&octave_off, 400_000), &p)).is_empty());
    // An octave lower is not the song as written (out of range here);
    // with the fit's manual +12 the shifted pitches are the song: found.
    let low: Vec<u8> = SONGS[0].1.iter().map(|p| p - 12).collect();
    let fit = pipeline::fit(
        &pipeline::mono(&line(&low, 400_000)),
        &FitInput {
            score_transpose: 0,
            manual: Some(12),
        },
        &p,
    );
    let c = pipeline::compile(&fit, &p);
    assert_eq!(
        hits(&c),
        vec![("Zelda's Lullaby".to_owned(), (0..6).collect::<Vec<_>>())],
        "found after the fit's shift"
    );
    // A shift by an octave plus a semitone is not.
    let fit = pipeline::fit(
        &pipeline::mono(&line(&low, 400_000)),
        &FitInput {
            score_transpose: 0,
            manual: Some(13),
        },
        &p,
    );
    assert!(pipeline::compile(&fit, &p).report.songs.is_empty());
    // A foreign too-short note between song notes is not played, so the
    // song's notes are consecutive in what the game hears: a hit.
    let mut split = line(SONGS[3].1, 400_000);
    split.insert(
        3,
        Note {
            pitch: 72,
            start_us: 3 * 400_000 - 20_000,
            duration_us: 20_000,
        },
    );
    let c = compile(&split, &p);
    assert_eq!(c.report.too_short, vec![3]);
    assert_eq!(
        hits(&c),
        vec![("Sun's Song".to_owned(), vec![0, 1, 2, 4, 5, 6])]
    );
    // One of the song's own notes too short (Sun's Song, its 4th note 20
    // ms before the 5th): the game never hears it, so no hit.
    let mut own = line(SONGS[3].1, 400_000);
    own[3].duration_us = 20_000;
    own[3].start_us = 4 * 400_000 - 20_000;
    let c = compile(&own, &p);
    assert_eq!(c.report.too_short, vec![3]);
    assert!(hits(&c).is_empty(), "{:?}", hits(&c));
    // An alternative fingering still matches (Spike 1.8): Serenade of Water
    // with its two A5s 4 frames apart; the second A5 plays as Y + stick
    // down, and the song is found.
    let frame = |k: u64| (k * 1_000_000 + 30) / 60;
    let ser: Vec<Note> = [(74u8, 0u64), (77, 30), (81, 60), (81, 64), (83, 90)]
        .iter()
        .map(|&(pitch, k)| Note {
            pitch,
            start_us: frame(k),
            duration_us: frame(k + 4) - frame(k),
        })
        .collect();
    let c = compile(&ser, &p);
    let fs: Vec<_> = c
        .timeline
        .events
        .iter()
        .filter_map(|e| e.note)
        .map(|r| r.fingering.button)
        .collect();
    assert_ne!(fs[2], fs[3], "the two A5s on different buttons");
    assert_eq!(
        hits(&c),
        vec![("Serenade of Water".to_owned(), vec![0, 1, 2, 3, 4])]
    );
    // A sustain re-press is a note the game hears (review 2026-11-28): L R
    // A (held 7 s, re-pressed) Y is Serenade of Water (L R A A Y)…
    let held = [
        Note {
            pitch: 74,
            start_us: 0,
            duration_us: 500_000,
        },
        Note {
            pitch: 77,
            start_us: 500_000,
            duration_us: 500_000,
        },
        Note {
            pitch: 81,
            start_us: 1_000_000,
            duration_us: 7_000_000,
        },
        Note {
            pitch: 83,
            start_us: 8_000_000,
            duration_us: 500_000,
        },
    ];
    let c = compile(&held, &p);
    assert_eq!(c.report.repressed, vec![2]);
    assert_eq!(
        hits(&c),
        vec![("Serenade of Water".to_owned(), vec![0, 1, 2, 2, 3])]
    );
    // …and Zelda's Lullaby with its X held 7 s is not the song any more.
    let mut lull = line(SONGS[0].1, 500_000);
    lull[1].duration_us = 7_000_000;
    for n in lull.iter_mut().skip(2) {
        n.start_us += 6_500_000;
    }
    assert!(hits(&compile(&lull, &p)).is_empty());
    // A played foreign note between them breaks it.
    let mut broken = SONGS[3].1.to_vec();
    broken.insert(3, 72);
    assert!(hits(&compile(&line(&broken, 400_000), &p)).is_empty());
}

/// AC 4: detection never changes the timeline (no alternative fingering).
#[test]
fn c36_timeline_unchanged() {
    let with = oot();
    let b = bundled();
    let without_text = format!(
        "{}\n[[songs]]\ntitle = \"None\"\npitches = [71, 71]\n",
        &b[..b.find("\n# Official songs").unwrap()]
    );
    let without = profile::parse(&without_text).unwrap();
    for (_, pitches) in SONGS {
        let a = compile(&line(pitches, 300_000), &with);
        let z = compile(&line(pitches, 300_000), &without);
        assert_eq!(a.timeline, z.timeline);
        assert_eq!(a.report.songs.len(), 1);
        assert!(z.report.songs.is_empty());
    }
}

/// AC 5 (UX-DR63): no song title appears in the app's code.
#[test]
fn c36_no_titles_in_code() {
    fn rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
                rs(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    for k in ["core/src", "services/src", "gui/src", "sim/src", "tools"] {
        rs(&app_dir().join(k), &mut files);
    }
    assert!(files.len() > 20);
    let mut offenders = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        for (title, _) in SONGS {
            if text.contains(title) {
                offenders.push(format!("{}: {title}", f.display()));
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:?}");
}
