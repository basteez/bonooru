//! C.35 (Story 5.5 AC 8): the reference piece compiled by
//! `ocb_core::pipeline::compile` (the committed golden snapshot) is a valid
//! `ocb-dev` timeline file, so the existing streamer can play it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use ocb_dev::timeline;

#[test]
fn c35_reference_snapshot_parses() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/tests/fixtures/scores/reference.timeline.csv");
    let text = std::fs::read_to_string(&path).unwrap();
    let t = timeline::parse(&text).unwrap();
    assert_eq!(t.lead_us, 500_000);
    // One press per note (37), each followed by a change, plus modifier
    // changes and END: well over 37 rows, all on the allow-list.
    assert!(t.events.len() > 37, "{} rows", t.events.len());
    assert_eq!(t.events.last().unwrap().1, timeline::neutral_end());
}
