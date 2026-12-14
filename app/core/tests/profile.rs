//! C.30 (Story 5.1): the mapping profile module `ocb_core::profile`. The
//! bundled default parses and keeps its measured values; every validation
//! rule refuses its bad value and names the field; schema and migration;
//! the user-copy resolution (override, refusal, ignore, duplicate); the
//! AD-15 timing floor; the one-parser source scan; a fuzz case. C.44
//! (Story 5.13): the `[timing]` line edit (`with_timing`, `reset_timing`). Pure: text
//! in, values out (the bundled file is read here with `std::fs`, tests are
//! not purity-scanned). No clock, no thread.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use ocb_core::profile::{
    self, Button, Dpad, IgnoreReason, Migration, ProfileError, ProfileEvent, Source, StickDir,
    Timing, TimingField, UserFile,
};
use proptest::prelude::*;

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// The bundled file with LF line breaks: a Windows checkout may give CRLF
/// (git `core.autocrlf`), and the edits below match `\n`-separated text.
/// CRLF parsing itself is covered by `c30_crlf`.
fn bundled() -> String {
    std::fs::read_to_string(app_dir().join("profiles/oot-switch2-1.1.1.toml"))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The bundled text with one `from` → `to` replacement (must match once).
fn edit(from: &str, to: &str) -> String {
    let b = bundled();
    assert_eq!(b.matches(from).count(), 1, "`{from}` not unique");
    b.replacen(from, to, 1)
}

fn invalid_field(text: &str) -> String {
    match profile::parse(text) {
        Err(ProfileError::Invalid { field, .. }) => field,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

fn user(name: &str, text: &str) -> UserFile {
    UserFile {
        name: name.to_owned(),
        text: Ok(text.to_owned()),
    }
}

/// AC 3: the bundled default parses, with its measured values (literals
/// here, never the module's own constants).
#[test]
fn c30_bundled_values() {
    let p = profile::parse(&bundled()).unwrap();
    assert_eq!(p.schema, 3);
    assert_eq!(p.name, "OoT Switch 2");
    assert_eq!(p.game_version, "1.1.1");
    assert_eq!(p.frame_rate, 60);
    assert_eq!(
        [Button::L, Button::R, Button::A, Button::Y, Button::X].map(|b| p.buttons.pitch(b)),
        [74, 77, 81, 83, 86]
    );
    assert_eq!((p.modifiers.dpad_up, p.modifiers.dpad_down), (1, -1));
    assert_eq!((p.modifiers.stick_up, p.modifiers.stick_down), (2, -2));
    assert_eq!(
        (
            p.modifiers.stick_up_ly,
            p.modifiers.stick_down_ly,
            p.modifiers.stick_lx
        ),
        (0x00, 0xFF, 0x80)
    );
    assert_eq!((p.range.low, p.range.high), (71, 89));
    let t = p.timing;
    assert_eq!(
        (
            t.min_press_frames,
            t.min_gap_same_button_frames,
            t.min_gap_other_button_frames,
            t.modifier_lead_frames,
            t.max_sustain_ms,
            t.start_lead_ms
        ),
        (3, 5, 1, 1, 6000, 500)
    );
    let c = p.cost;
    assert_eq!(
        (
            c.dpad_change,
            c.stick_change,
            c.stick_through_centre,
            c.same_button_retrigger,
            c.non_natural
        ),
        (1.0, 2.0, 1.0, 1.0, 0.1)
    );
    assert_eq!(p.fingerings.len(), 45);
    assert_eq!(p.fingerings.iter().filter(|f| f.chart).count(), 19);
    for pitch in 71..=89 {
        assert!(p.fingerings_for(pitch).count() >= 1, "pitch {pitch}");
        assert_eq!(
            p.fingerings_for(pitch).filter(|f| f.chart).count(),
            1,
            "one chart fingering for {pitch}"
        );
    }
    let first = p.fingerings[0];
    assert_eq!(
        (
            first.button,
            first.dpad,
            first.stick,
            first.pitch,
            first.chart
        ),
        (Button::L, Dpad::Down, StickDir::Down, 71, true)
    );
    // Durations in µs (AD-15): frame 1_000_000 / 60 rounded down.
    assert_eq!(p.frame_us(), 16_666);
    assert_eq!(p.min_press_us(), 49_998);
    assert_eq!(p.min_gap_same_button_us(), 83_330);
    assert_eq!(p.min_gap_other_button_us(), 16_666);
    assert_eq!(p.modifier_lead_us(), 16_666);
    assert_eq!(p.max_sustain_us(), 6_000_000);
    assert_eq!(p.start_lead_us(), 500_000);
}

/// AC 8: each rule refuses its bad value and names the field.
#[test]
fn c30_validation_rules() {
    let cases: &[(&str, &str, &str)] = &[
        ("frame_rate = 60", "frame_rate = 0", "profile.frame_rate"),
        ("frame_rate = 60", "frame_rate = 241", "profile.frame_rate"),
        ("name = \"OoT Switch 2\"", "name = \"\"", "profile.name"),
        (
            "game_version = \"1.1.1\"",
            "game_version = \" \"",
            "profile.game_version",
        ),
        (
            "game_version = \"1.1.1\"",
            "game_version = \"1.1.1 \"",
            "profile.game_version",
        ),
        (
            "name = \"OoT Switch 2\"",
            "name = \" OoT Switch 2\"",
            "profile.name",
        ),
        ("L = 74", "L = 128", "buttons.L"),
        ("X = 86", "X = -1", "buttons.X"),
        ("dpad_up = 1 ", "dpad_up = 13 ", "modifiers.dpad_up"),
        (
            "stick_down = -2",
            "stick_down = -13",
            "modifiers.stick_down",
        ),
        ("stick_lx = 0x80", "stick_lx = 256", "modifiers.stick_lx"),
        ("low = 71", "low = 89", "range.low"),
        ("high = 89", "high = 128", "range.high"),
        (
            "min_press_frames = 3",
            "min_press_frames = 0",
            "timing.min_press_frames",
        ),
        (
            "min_press_frames = 3",
            "min_press_frames = 1",
            "timing.min_press_frames",
        ),
        (
            "min_gap_same_button_frames = 5",
            "min_gap_same_button_frames = 1",
            "timing.min_gap_same_button_frames",
        ),
        (
            "modifier_lead_frames = 1",
            "modifier_lead_frames = -1",
            "timing.modifier_lead_frames",
        ),
        (
            "min_gap_other_button_frames = 1",
            "min_gap_other_button_frames = -1",
            "timing.min_gap_other_button_frames",
        ),
        (
            "min_gap_other_button_frames = 1",
            "min_gap_other_button_frames = 601",
            "timing.min_gap_other_button_frames",
        ),
        (
            "max_sustain_ms = 6000",
            "max_sustain_ms = 40",
            "timing.max_sustain_ms",
        ),
        // Story 5.5 review: room for two presses and a gap, 2 × 3 + 5 = 11
        // frames; 183 ms is 10 frames at 60 Hz.
        (
            "max_sustain_ms = 6000",
            "max_sustain_ms = 183",
            "timing.max_sustain_ms",
        ),
        (
            "start_lead_ms = 500",
            "start_lead_ms = -1",
            "timing.start_lead_ms",
        ),
        ("dpad_change = 1", "dpad_change = -1", "cost.dpad_change"),
        ("non_natural = 0.1", "non_natural = nan", "cost.non_natural"),
        ("non_natural = 0.1", "non_natural = inf", "cost.non_natural"),
    ];
    for (from, to, field) in cases {
        assert_eq!(invalid_field(&edit(from, to)), *field, "{to}");
    }
    // A fingering outside the range.
    let out = edit(
        "# F6, measured 1428.2 Hz (chart)\nbutton = \"X\"\ndpad = \"up\"\nstick = \"up\"\npitch = 89",
        "# F6, measured 1428.2 Hz (chart)\nbutton = \"X\"\ndpad = \"up\"\nstick = \"up\"\npitch = 90",
    );
    assert_eq!(invalid_field(&out), "fingerings[44].pitch");
    // A duplicate (button, dpad, stick): the F6 row turned into the first
    // row's combination (L, down, down) with F6's pitch is out of place
    // and duplicates row 0.
    let dup = edit(
        "button = \"X\"\ndpad = \"up\"\nstick = \"up\"\npitch = 89",
        "button = \"L\"\ndpad = \"down\"\nstick = \"down\"\npitch = 71",
    );
    assert_eq!(invalid_field(&dup), "fingerings[44]");
    // A pitch of the range with no fingering: drop the only F6 row.
    let b = bundled();
    let at = b.rfind("[[fingerings]]").unwrap();
    let songs = b.find("\n# Official songs").unwrap();
    let uncovered = format!("{}{}", &b[..at], &b[songs..]);
    assert_eq!(invalid_field(&uncovered), "fingerings");
    // Every error names its value and rule in its text.
    let e = profile::parse(&edit("min_press_frames = 3", "min_press_frames = 1")).unwrap_err();
    let text = e.to_string();
    assert!(text.contains("timing.min_press_frames"), "{text}");
    assert!(text.contains("= 1"), "{text}");
    assert!(text.contains("33332"), "{text}");
    assert_eq!(e.reason(), "invalid");
}

/// AC 8, D5: unknown and missing keys and wrong types are refused.
#[test]
fn c30_shape() {
    for (from, to) in [
        ("min_press_frames = 3", "min_pres_frames = 3"),
        (
            "pitch = 71\nchart = true",
            "pitch = 71\nchart = true\nextra = 1",
        ),
        ("start_lead_ms = 500", ""),
        ("frame_rate = 60", "frame_rate = \"60\""),
        ("button = \"L\"", "button = \"ZL\""),
        ("dpad = \"down\"", "dpad = \"left\""),
    ] {
        // The first occurrence (some keys repeat in every fingering).
        let text = bundled().replacen(from, to, 1);
        let e = profile::parse(&text).unwrap_err();
        assert_eq!(e.reason(), "invalid", "{to}: {e:?}");
        assert!(
            matches!(e, ProfileError::Invalid { line: Some(_), .. }),
            "{to}: {e:?}"
        );
    }
    // An extra key in every table, and at the top, keeping every required
    // key: refused (D5, `deny_unknown_fields` on each shape).
    let b = bundled();
    let mut spots: Vec<usize> = [
        "[profile]",
        "[buttons]",
        "[modifiers]",
        "[range]",
        "[timing]",
        "[cost]",
        "[[fingerings]]",
    ]
    .iter()
    .map(|h| {
        let at = b.find(&format!("\n{h}")).unwrap() + 1;
        at + b[at..].find('\n').unwrap() + 1
    })
    .collect();
    spots.push(b.find("schema = 3").unwrap());
    for at in spots {
        let text = format!("{}zz_extra = 1\n{}", &b[..at], &b[at..]);
        let e = profile::parse(&text).unwrap_err();
        assert_eq!(e.reason(), "invalid", "extra key at {at}: {e:?}");
        assert!(e.to_string().contains("zz_extra"), "{e}");
    }
    // Not TOML at all.
    let e = profile::parse("schema = = 1").unwrap_err();
    assert_eq!(e.reason(), "parse");
    assert!(
        matches!(e, ProfileError::Parse { line: Some(1), .. }),
        "{e:?}"
    );
    let e = profile::parse("\n\n[profile\n").unwrap_err();
    assert!(
        matches!(e, ProfileError::Parse { line: Some(3), .. }),
        "{e:?}"
    );
}

/// AC 6: schema check and the migration chain.
#[test]
fn c30_schema_and_migration() {
    assert_eq!(profile::SCHEMA, 3);
    // Newer, older without a path, negative: refused with the value.
    for (to, found) in [
        ("schema = 4", Some(4)),
        ("schema = 1", Some(1)),
        ("schema = 0", Some(0)),
        ("schema = -1", Some(-1)),
    ] {
        let e = profile::parse(&edit("schema = 3", to)).unwrap_err();
        assert_eq!(e, ProfileError::Schema { found }, "{to}");
        assert_eq!(e.reason(), "schema");
    }
    for to in ["schema = \"3\"", "schema = 3.0", ""] {
        let e = profile::parse(&edit("schema = 3", to)).unwrap_err();
        assert_eq!(e, ProfileError::Schema { found: None }, "{to:?}");
    }
    // A test-only step 1 → 2: this "schema 1" had no `start_lead_ms`.
    fn add_start_lead(t: &mut toml::Table) -> Result<(), ProfileError> {
        let timing = t
            .get_mut("timing")
            .and_then(toml::Value::as_table_mut)
            .ok_or(ProfileError::Schema { found: Some(1) })?;
        timing.insert("start_lead_ms".to_owned(), toml::Value::Integer(250));
        Ok(())
    }
    // Then the real 2 → 3 (Story 6.7): the steps run in order.
    let steps = [
        Migration {
            from: 1,
            apply: add_start_lead,
        },
        profile::MIGRATIONS[0],
    ];
    let old =
        schema_2()
            .replacen("schema = 2", "schema = 1", 1)
            .replacen("start_lead_ms = 500", "", 1);
    let p = profile::parse_with(&old, &steps).unwrap();
    assert_eq!(p.schema, 3);
    assert_eq!(p.timing.start_lead_ms, 250);
    assert_eq!(p.timing.min_gap_other_button_frames, 1);
    // Without the step the same file is refused; schema 4 is never guessed.
    assert_eq!(
        profile::parse(&old).unwrap_err(),
        ProfileError::Schema { found: Some(1) }
    );
    assert_eq!(
        profile::parse_with(&edit("schema = 3", "schema = 4"), &steps).unwrap_err(),
        ProfileError::Schema { found: Some(4) }
    );
    // The real chain: one step, from 2 (schema 2 added a required table,
    // Story 5.6, that no step from 1 could fill without inventing data).
    let froms: Vec<u32> = profile::MIGRATIONS.iter().map(|m| m.from).collect();
    assert_eq!(froms, [2]);
}

/// A schema-2 text (the bundled one as it was before Story 6.7: no
/// `min_gap_other_button_frames` line, `schema = 2`), like the owner's user
/// copy.
fn schema_2() -> String {
    // The key's line whatever its value, so the migration test below
    // fails if the bundled value and the migration's ever disagree.
    let text: String = bundled()
        .lines()
        .filter(|l| !l.starts_with("min_gap_other_button_frames ="))
        .map(|l| format!("{l}\n"))
        .collect();
    let text = text.replacen("schema = 3", "schema = 2", 1);
    assert!(!text.contains("min_gap_other_button_frames ="));
    text
}

/// C.53 (Story 6.7, AC 5): the migration 2 → 3 inserts
/// `min_gap_other_button_frames = 1`; a schema-2 table that already has the
/// key is refused naming it; a schema-3 text without the key is refused;
/// 0 and `MAX_FRAMES` are accepted, one more is not; a schema-2 user copy
/// resolves (schema 3, source user) and Settings can still edit it.
#[test]
fn c53_schema_3_migration() {
    let old = schema_2();
    let p = profile::parse(&old).unwrap();
    assert_eq!(p.schema, 3);
    assert_eq!(p.timing.min_gap_other_button_frames, 1);
    // Every value as in the bundled file, the inserted one included (the
    // migration inserts the bundled value; review 1 L4).
    let want = profile::parse(&bundled()).unwrap();
    assert_eq!(p, want);
    // A schema-2 table with the key: unknown at schema 2.
    let with_key = old.replacen(
        "min_gap_same_button_frames = 5\n",
        "min_gap_same_button_frames = 5\nmin_gap_other_button_frames = 0\n",
        1,
    );
    assert_eq!(
        profile::parse(&with_key).err(),
        Some(ProfileError::Invalid {
            field: "timing.min_gap_other_button_frames".to_owned(),
            value: "0".to_owned(),
            rule: "unknown at schema 2".to_owned(),
            line: None,
        })
    );
    // A schema-2 text without a [timing] table at all: refused, not
    // panicking.
    let no_timing = old.replacen("[timing]\n", "[timing_x]\n", 1);
    assert_eq!(profile::parse(&no_timing).unwrap_err().reason(), "invalid");
    // Schema 3 without the key: a missing key, with its name.
    let missing = old.replacen("schema = 2", "schema = 3", 1);
    let e = profile::parse(&missing).unwrap_err();
    assert_eq!(e.reason(), "invalid");
    assert!(e.to_string().contains("min_gap_other_button_frames"), "{e}");
    // The range: 0 (the A/B value, no AD-15 floor) to MAX_FRAMES = 600.
    for (v, ok) in [(0, true), (600, true), (601, false)] {
        let text = edit(
            "min_gap_other_button_frames = 1\n",
            &format!("min_gap_other_button_frames = {v}\n"),
        );
        assert_eq!(profile::parse(&text).is_ok(), ok, "{v}");
        if ok {
            let p = profile::parse(&text).unwrap();
            assert_eq!(p.timing.min_gap_other_button_frames, v);
            assert!(p.check_report_period(24_000).is_ok());
        }
    }
    // The owner's schema-2 user copy resolves through the migration.
    let mine = old.replacen("max_sustain_ms = 6000", "max_sustain_ms = 5000", 1);
    let r = profile::resolve(&bundled(), &[user("oot-switch2-1.1.1.toml", &mine)]).unwrap();
    assert_eq!(
        r.source,
        Source::User {
            file: "oot-switch2-1.1.1.toml".to_owned()
        }
    );
    assert_eq!(r.profile.schema, 3);
    assert_eq!(r.profile.timing.min_gap_other_button_frames, 1);
    assert!(r.events.is_empty(), "{:?}", r.events);
    // Settings (Story 5.13) still edits it: the five lines exist; the text
    // stays at schema 2 and keeps loading.
    let edited = profile::with_timing(&r.text, TimingField::MinPressFrames, 4).unwrap();
    assert_eq!(diff_lines(&r.text, &edited).len(), 1);
    assert!(edited.contains("schema = 2"));
    assert_eq!(profile::parse(&edited).unwrap().timing.min_press_frames, 4);
    let bundled_timing = profile::parse(&bundled()).unwrap().timing;
    let reset = profile::reset_timing(&edited, &bundled_timing).unwrap();
    assert_eq!(profile::parse(&reset).unwrap().timing, bundled_timing);
    // Reset leaves the new key as it is on a schema-3 copy (not a
    // Settings field).
    let zero = edit(
        "min_gap_other_button_frames = 1\n",
        "min_gap_other_button_frames = 0\n",
    );
    let reset = profile::reset_timing(&zero, &bundled_timing).unwrap();
    assert_eq!(reset, zero);
    assert_eq!(
        profile::parse(&reset)
            .unwrap()
            .timing
            .min_gap_other_button_frames,
        0
    );
}

/// AC 7: the AD-15 floor, at load (frame time) and with a report period.
#[test]
fn c30_timing_floor() {
    // 2 frames at 60 Hz pass, 1 frame does not (above in c30_validation_rules).
    let two = edit("min_press_frames = 3", "min_press_frames = 2");
    let p = profile::parse(&two).unwrap();
    assert_eq!(p.min_press_us(), 33_332);
    // Unknown (0) or a fast report period: the frame time decides.
    assert!(p.check_report_period(0).is_ok());
    assert!(p.check_report_period(8_000).is_ok());
    assert!(p.check_report_period(16_666).is_ok());
    // 20 ms report period: floor 40 000 µs > 33 332.
    let e = p.check_report_period(20_000).unwrap_err();
    assert!(
        matches!(&e, ProfileError::Invalid { field, .. } if field == "timing.min_press_frames"),
        "{e:?}"
    );
    // The gap is checked too: min press 3 frames (49 998) fine at 24 ms
    // (floor 48 000), the gap 2 frames (33 332) not.
    let gap = edit(
        "min_gap_same_button_frames = 5",
        "min_gap_same_button_frames = 2",
    );
    let p = profile::parse(&gap).unwrap();
    let e = p.check_report_period(24_000).unwrap_err();
    assert!(
        matches!(&e, ProfileError::Invalid { field, .. } if field == "timing.min_gap_same_button_frames"),
        "{e:?}"
    );
    // The bundled default holds at 24 ms (min press 49 998 ≥ 48 000).
    assert!(
        profile::parse(&bundled())
            .unwrap()
            .check_report_period(24_000)
            .is_ok()
    );
}

/// AC 4, 5, D8: user copies.
#[test]
fn c30_resolve() {
    let b = bundled();
    // No user file: bundled.
    let r = profile::resolve(&b, &[]).unwrap();
    assert_eq!(r.source, Source::Bundled);
    assert!(r.events.is_empty());
    // A valid matching copy overrides.
    let mine = b.replacen("max_sustain_ms = 6000", "max_sustain_ms = 5000", 1);
    let r = profile::resolve(&b, &[user("mine.toml", &mine)]).unwrap();
    assert_eq!(
        r.source,
        Source::User {
            file: "mine.toml".to_owned()
        }
    );
    assert_eq!(r.profile.timing.max_sustain_ms, 5000);
    // Refused: unreadable, unparseable, schema, invalid. Bundled in use, one
    // event each, in file-name order.
    let files = [
        user(
            "d-invalid.toml",
            &b.replacen("min_press_frames = 3", "min_press_frames = 1", 1),
        ),
        user("b-parse.toml", "schema = = 1"),
        user("c-schema.toml", &b.replacen("schema = 3", "schema = 9", 1)),
        UserFile {
            name: "a-io.toml".to_owned(),
            text: Err("permission denied".to_owned()),
        },
    ];
    let r = profile::resolve(&b, &files).unwrap();
    assert_eq!(r.source, Source::Bundled);
    assert_eq!(r.profile.timing.min_press_frames, 3);
    let refused: Vec<(&str, &str)> = r
        .events
        .iter()
        .map(|e| match e {
            ProfileEvent::Refused { file, error } => (file.as_str(), error.reason()),
            ProfileEvent::Ignored { .. } => panic!("{e:?}"),
        })
        .collect();
    assert_eq!(
        refused,
        [
            ("a-io.toml", "read"),
            ("b-parse.toml", "parse"),
            ("c-schema.toml", "schema"),
            ("d-invalid.toml", "invalid")
        ]
    );
    assert_eq!(
        profile::USER_REFUSED_MESSAGE,
        "This mapping profile can't be read by this version. Defaults are in use."
    );
    assert_eq!(
        r.refusal_message(),
        Some("This mapping profile can't be read by this version. Defaults are in use.")
    );
    // A broken file next to the valid user copy in use: refused, but
    // "Defaults are in use" would be false, so no message.
    let r = profile::resolve(&b, &[user("a.toml", "schema = = 1"), user("b.toml", &mine)]).unwrap();
    assert_eq!(
        r.source,
        Source::User {
            file: "b.toml".to_owned()
        }
    );
    assert!(matches!(&r.events[..], [ProfileEvent::Refused { .. }]));
    assert_eq!(r.refusal_message(), None);
    // No refusal: no message.
    assert_eq!(profile::resolve(&b, &[]).unwrap().refusal_message(), None);
    // Another identity: ignored, not refused.
    let other = b.replacen("game_version = \"1.1.1\"", "game_version = \"1.0.0\"", 1);
    let named = b.replacen("name = \"OoT Switch 2\"", "name = \"Mine\"", 1);
    let r = profile::resolve(&b, &[user("o.toml", &other), user("n.toml", &named)]).unwrap();
    assert_eq!(r.source, Source::Bundled);
    assert_eq!(
        r.events,
        vec![
            ProfileEvent::Ignored {
                file: "n.toml".to_owned(),
                reason: IgnoreReason::OtherIdentity
            },
            ProfileEvent::Ignored {
                file: "o.toml".to_owned(),
                reason: IgnoreReason::OtherIdentity
            },
        ]
    );
    // Two valid matches: the first by name wins, the other is a duplicate.
    let five = b.replacen("max_sustain_ms = 6000", "max_sustain_ms = 5500", 1);
    let r = profile::resolve(&b, &[user("z.toml", &five), user("a.toml", &mine)]).unwrap();
    assert_eq!(
        r.source,
        Source::User {
            file: "a.toml".to_owned()
        }
    );
    assert_eq!(r.profile.timing.max_sustain_ms, 5000);
    assert_eq!(
        r.events,
        vec![ProfileEvent::Ignored {
            file: "z.toml".to_owned(),
            reason: IgnoreReason::Duplicate
        }]
    );
    // An invalid bundled text is the only error.
    assert!(profile::resolve("schema = 1", &[user("mine.toml", &mine)]).is_err());
}

/// AC 1: only `core/src/profile*` deserialises TOML.
#[test]
fn c30_one_parser() {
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
    let hit = |code: &str| {
        ["toml::", "use toml", "Deserialize", "serde::"]
            .iter()
            .any(|t| code.contains(t))
    };
    assert!(hit("let t: toml::Table = toml::from_str(s)?;"));
    assert!(hit("#[derive(serde::Deserialize)]"));
    assert!(!hit("let profile = profile::parse(text);"));
    let mut files = Vec::new();
    for krate in ["core/src", "services/src", "gui/src", "sim/src", "tools"] {
        rs(&app_dir().join(krate), &mut files);
    }
    assert!(files.len() > 20);
    let mut offenders = Vec::new();
    for f in &files {
        let rel = f
            .strip_prefix(app_dir())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "core/src/profile.rs" {
            continue;
        }
        let code = std::fs::read_to_string(f).unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.split("//").next().unwrap_or("");
            if hit(line) {
                offenders.push(format!("{rel}:{}", n + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "TOML/serde outside core/src/profile: {offenders:?}"
    );
}

/// The bundled text with CRLF line breaks parses to the same profile.
#[test]
fn c30_crlf() {
    let lf = bundled();
    let crlf = lf.replace('\n', "\r\n");
    assert_eq!(profile::parse(&crlf).unwrap(), profile::parse(&lf).unwrap());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// AC 11: arbitrary text never panics.
    #[test]
    fn c30_fuzz_arbitrary(text in ".{0,400}") {
        let _ = profile::parse(&text);
    }

    /// AC 11: byte edits of the bundled text never panic.
    #[test]
    fn c30_fuzz_edits(edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8)) {
        let mut bytes = bundled().into_bytes();
        for (i, b) in edits {
            let at = i.index(bytes.len());
            bytes[at] = b;
        }
        let text = String::from_utf8_lossy(&bytes);
        let _ = profile::parse(&text);
    }
}

/// The bundled line of each timing field (`key = value`, unique).
fn bundled_line(field: TimingField) -> String {
    let b = profile::parse(&bundled()).unwrap();
    format!("{} = {}", field.key(), field.get(&b.timing))
}

/// The lines of `a` and `b` that differ (same line count required).
fn diff_lines(a: &str, b: &str) -> Vec<(usize, String, String)> {
    let la: Vec<&str> = a.split_inclusive('\n').collect();
    let lb: Vec<&str> = b.split_inclusive('\n').collect();
    assert_eq!(la.len(), lb.len(), "line count changed");
    la.iter()
        .zip(&lb)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, (x, y))| (i + 1, (*x).to_owned(), (*y).to_owned()))
        .collect()
}

/// C.44: the five fields, their keys, units and steps; `get` reads the
/// matching value.
#[test]
fn c44_timing_fields() {
    let keys: Vec<&str> = TimingField::ALL.iter().map(|f| f.key()).collect();
    assert_eq!(
        keys,
        [
            "min_press_frames",
            "min_gap_same_button_frames",
            "modifier_lead_frames",
            "max_sustain_ms",
            "start_lead_ms"
        ]
    );
    let t = Timing {
        min_press_frames: 1,
        min_gap_same_button_frames: 2,
        min_gap_other_button_frames: 9,
        modifier_lead_frames: 3,
        max_sustain_ms: 4,
        start_lead_ms: 5,
    };
    let got: Vec<u32> = TimingField::ALL.iter().map(|f| f.get(&t)).collect();
    assert_eq!(got, [1, 2, 3, 4, 5]);
    let frames: Vec<bool> = TimingField::ALL.iter().map(|f| f.in_frames()).collect();
    assert_eq!(frames, [true, true, true, false, false]);
    let steps: Vec<u32> = TimingField::ALL.iter().map(|f| f.step()).collect();
    assert_eq!(steps, [1, 1, 1, 100, 50]);
    assert_eq!(TimingField::MaxSustainMs.next(6000, true), Some(6100));
    assert_eq!(TimingField::StartLeadMs.next(500, false), Some(450));
    assert_eq!(TimingField::StartLeadMs.next(0, false), None);
    assert_eq!(TimingField::ModifierLeadFrames.next(0, false), None);
    assert_eq!(TimingField::MinPressFrames.next(u32::MAX, true), None);
}

/// C.44: `with_timing` on the bundled text changes only that key's line
/// (the value token; comments and every other byte the same) and the
/// result parses to the new value.
#[test]
fn c44_with_timing_edits_one_line() {
    let b = bundled();
    for (field, value) in [
        (TimingField::MinPressFrames, 4),
        (TimingField::MinGapSameButtonFrames, 6),
        (TimingField::ModifierLeadFrames, 0),
        (TimingField::MaxSustainMs, 5900),
        (TimingField::StartLeadMs, 550),
    ] {
        let new = profile::with_timing(&b, field, value).unwrap();
        let d = diff_lines(&b, &new);
        assert_eq!(d.len(), 1, "{field:?}: {d:?}");
        let (_, old_line, new_line) = &d[0];
        assert_eq!(old_line, &format!("{}\n", bundled_line(field)));
        assert_eq!(new_line, &format!("{} = {value}\n", field.key()));
        let p = profile::parse(&new).unwrap();
        assert_eq!(field.get(&p.timing), value);
        // The other four fields keep their values.
        let old = profile::parse(&b).unwrap();
        for other in TimingField::ALL.into_iter().filter(|f| *f != field) {
            assert_eq!(other.get(&p.timing), other.get(&old.timing));
        }
    }
    // The same value: the same text.
    assert_eq!(
        profile::with_timing(&b, TimingField::MinPressFrames, 3).unwrap(),
        b
    );
}

/// C.44: a trailing comment and the indentation stay; CRLF files stay CRLF;
/// a key of the same name in another table is not touched.
#[test]
fn c44_with_timing_keeps_comments_and_crlf() {
    let text = edit(
        "min_press_frames = 3\n",
        "  min_press_frames   =  3   # three frames\n",
    );
    let new = profile::with_timing(&text, TimingField::MinPressFrames, 7).unwrap();
    let d = diff_lines(&text, &new);
    assert_eq!(
        d,
        [(
            d[0].0,
            "  min_press_frames   =  3   # three frames\n".to_owned(),
            "  min_press_frames   =  7   # three frames\n".to_owned()
        )]
    );
    // No space before the comment.
    let text = edit("start_lead_ms = 500\n", "start_lead_ms=500#lead\n");
    let new = profile::with_timing(&text, TimingField::StartLeadMs, 450).unwrap();
    assert_eq!(diff_lines(&text, &new)[0].2, "start_lead_ms=450#lead\n");
    // CRLF in, CRLF out (every line end kept).
    let crlf = bundled().replace('\n', "\r\n");
    let new = profile::with_timing(&crlf, TimingField::MaxSustainMs, 5000).unwrap();
    assert_eq!(new.matches("\r\n").count(), crlf.matches("\r\n").count());
    assert_eq!(new.matches('\n').count(), crlf.matches('\n').count());
    assert!(new.contains("\r\nmax_sustain_ms = 5000\r\n"));
    assert_eq!(profile::parse(&new).unwrap().timing.max_sustain_ms, 5000);
    // A header with spaces and a comment still names the table.
    let text = edit("[timing]\n", "[ timing ]  # mine\n");
    let new = profile::with_timing(&text, TimingField::ModifierLeadFrames, 2).unwrap();
    assert_eq!(profile::parse(&new).unwrap().timing.modifier_lead_frames, 2);
}

/// C.44: refused when the value breaks a rule (each bound, the AD-15 floor
/// at load, the max sustain room) or when the key has no line in `[timing]`;
/// the text is never returned then.
#[test]
fn c44_with_timing_refuses_invalid_values() {
    let b = bundled();
    for (field, value, named) in [
        (TimingField::MinPressFrames, 1, "timing.min_press_frames"),
        (TimingField::MinPressFrames, 178, "timing.max_sustain_ms"),
        (TimingField::MinPressFrames, 601, "timing.min_press_frames"),
        (
            TimingField::MinGapSameButtonFrames,
            1,
            "timing.min_gap_same_button_frames",
        ),
        (
            TimingField::MinGapSameButtonFrames,
            355,
            "timing.max_sustain_ms",
        ),
        (
            TimingField::ModifierLeadFrames,
            601,
            "timing.modifier_lead_frames",
        ),
        (TimingField::MaxSustainMs, 183, "timing.max_sustain_ms"),
        (TimingField::MaxSustainMs, 0, "timing.max_sustain_ms"),
        (TimingField::MaxSustainMs, 600_001, "timing.max_sustain_ms"),
        (TimingField::StartLeadMs, 600_001, "timing.start_lead_ms"),
    ] {
        let err = profile::with_timing(&b, field, value).unwrap_err();
        match err {
            ProfileError::Invalid { field: f, .. } => assert_eq!(f, named, "{field:?} {value}"),
            other => panic!("{field:?} {value}: {other:?}"),
        }
    }
    // The key is absent from `[timing]` (moved to another table).
    let text = edit("modifier_lead_frames = 1\n", "");
    let text = text.replacen("[cost]\n", "[cost]\nmodifier_lead_frames = 1\n", 1);
    let err = profile::with_timing(&text, TimingField::ModifierLeadFrames, 2).unwrap_err();
    assert_eq!(
        err,
        ProfileError::Invalid {
            field: "timing.modifier_lead_frames".to_owned(),
            value: "2".to_owned(),
            rule: "no such line in the [timing] table".to_owned(),
            line: None,
        }
    );
    // A text that does not parse at all.
    assert!(profile::with_timing("min_press_frames = 3", TimingField::MinPressFrames, 4).is_err());
}

/// C.44: the stepper check (`with_timing(..).is_ok()`, D5) agrees with
/// `parse` on a hand edit at each bound and one step past it.
#[test]
fn c44_valid_steps_agree_with_parse() {
    let b = bundled();
    for (field, values) in [
        (TimingField::MinPressFrames, &[1, 2, 177, 178, 600][..]),
        (TimingField::MinGapSameButtonFrames, &[1, 2, 354, 355][..]),
        (TimingField::ModifierLeadFrames, &[0, 600, 601][..]),
        (TimingField::MaxSustainMs, &[183, 184, 600_000, 600_001][..]),
        (TimingField::StartLeadMs, &[0, 600_000, 600_001][..]),
    ] {
        for v in values {
            let by_hand = edit(
                &format!("{}\n", bundled_line(field)),
                &format!("{} = {v}\n", field.key()),
            );
            assert_eq!(
                profile::with_timing(&b, field, *v).is_ok(),
                profile::parse(&by_hand).is_ok(),
                "{field:?} = {v}"
            );
        }
    }
    // The bounds themselves, as the modal sees them at 60 fps.
    let ok = |f, v| profile::with_timing(&b, f, v).is_ok();
    assert!(ok(TimingField::MinPressFrames, 2));
    assert!(!ok(TimingField::MinPressFrames, 1));
    assert!(ok(TimingField::MinPressFrames, 177));
    assert!(!ok(TimingField::MinPressFrames, 178));
    assert!(ok(TimingField::ModifierLeadFrames, 0));
    assert!(ok(TimingField::MaxSustainMs, 184));
    assert!(!ok(TimingField::MaxSustainMs, 183));
}

/// C.44: `reset_timing` writes the five values (other lines the same), even
/// when the steps in between would be invalid one by one; refused when the
/// result is invalid.
#[test]
fn c44_reset_timing() {
    let b = bundled();
    let bundled_timing = profile::parse(&b).unwrap().timing;
    // A user copy with min press 2, min gap 2 and max sustain 100 ms (6
    // frames = 2 x 2 + 2): resetting min press first (3) would break the
    // room rule while max sustain is still 100 ms, so only the whole edit
    // is checked.
    let user = edit("min_press_frames = 3\n", "min_press_frames = 2 # short\n")
        .replacen(
            "min_gap_same_button_frames = 5\n",
            "min_gap_same_button_frames = 2\n",
            1,
        )
        .replacen("max_sustain_ms = 6000\n", "max_sustain_ms = 100\n", 1)
        .replacen("start_lead_ms = 500\n", "start_lead_ms = 0\n", 1);
    assert!(profile::parse(&user).is_ok());
    assert!(
        profile::with_timing(&user, TimingField::MinPressFrames, 3).is_err(),
        "the first step alone is invalid"
    );
    let reset = profile::reset_timing(&user, &bundled_timing).unwrap();
    assert_eq!(profile::parse(&reset).unwrap().timing, bundled_timing);
    let d = diff_lines(&user, &reset);
    assert_eq!(d.len(), 4, "{d:?}");
    assert!(reset.contains("min_press_frames = 3 # short\n"));
    // Reset of the bundled text: unchanged.
    assert_eq!(profile::reset_timing(&b, &bundled_timing).unwrap(), b);
    // An invalid target is refused.
    let bad = Timing {
        min_press_frames: 1,
        ..bundled_timing
    };
    assert!(profile::reset_timing(&user, &bad).is_err());
}

/// C.44 (D2): the resolved profile carries the text it was parsed from.
#[test]
fn c44_resolved_text() {
    let b = bundled();
    let r = profile::resolve(&b, &[]).unwrap();
    assert_eq!(r.text, b);
    let mine = edit("min_press_frames = 3\n", "min_press_frames = 4\n");
    let r = profile::resolve(&b, &[user("mine.toml", &mine)]).unwrap();
    assert_eq!(
        r.source,
        Source::User {
            file: "mine.toml".to_owned()
        }
    );
    assert_eq!(r.text, mine);
}
