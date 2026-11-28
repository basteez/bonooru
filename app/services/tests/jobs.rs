//! C.37 (Story 5.7 AC 2, 6, D4): the background job thread and the bounded
//! song-file read. Temp dirs only; waits are bounded polls (E4-A4).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ocb_services::jobs::{self, Jobs, MAX_SONG_BYTES, ReadError};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ocb-jobs-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn take<O>(j: &Jobs<u32, O>) -> O
where
    O: Send + 'static,
{
    let start = Instant::now();
    loop {
        if let Some(o) = j.try_take() {
            return o;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no result");
        std::thread::yield_now();
    }
}

#[test]
fn c37_jobs_run_in_order_and_wake() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = Arc::clone(&wakes);
    let j = Jobs::spawn(
        "test-jobs",
        |x: u32| x * 2,
        Box::new(move || {
            w.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    assert!(j.try_submit(1));
    assert!(j.try_submit(2));
    assert_eq!(take(&j), 2);
    assert_eq!(take(&j), 4);
    assert!(j.try_take().is_none());
    // The worker wakes after handing a result over: wait for the second
    // wake (bounded, no sleep; E4-A4).
    let start = Instant::now();
    while wakes.load(Ordering::SeqCst) < 2 {
        assert!(start.elapsed() < Duration::from_secs(10), "no second wake");
        std::thread::yield_now();
    }
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert!(j.shut_down());
}

#[test]
fn c37_jobs_queue_bound() {
    // A job that waits on a gate keeps the thread busy: the queue fills.
    let gate = Arc::new(AtomicUsize::new(0));
    let g = Arc::clone(&gate);
    let j = Jobs::spawn(
        "test-jobs-full",
        move |x: u32| {
            while g.load(Ordering::SeqCst) == 0 {
                std::thread::yield_now();
            }
            x
        },
        Box::new(|| {}),
    )
    .unwrap();
    let mut accepted = 0;
    for i in 0..(jobs::QUEUE as u32 + 4) {
        if j.try_submit(i) {
            accepted += 1;
        }
    }
    // One may be running already; the rest fill the queue; never blocks.
    assert!(
        (jobs::QUEUE..=jobs::QUEUE + 1).contains(&accepted),
        "{accepted}"
    );
    gate.store(1, Ordering::SeqCst);
    assert_eq!(take(&j), 0);
    assert!(j.shut_down());
}

#[test]
fn c37_read_song_file() {
    let d = temp_dir("read");
    let ok = d.join("song.mid");
    fs::write(&ok, b"MThd").unwrap();
    assert_eq!(jobs::read_song_file(&ok).unwrap(), b"MThd");
    assert_eq!(
        jobs::read_song_file(&d.join("gone.mid")),
        Err(ReadError::Missing)
    );
    assert!(matches!(
        jobs::read_song_file(&d),
        Err(ReadError::Unreadable(_))
    ));
    let big = d.join("big.mid");
    fs::write(
        &big,
        vec![0u8; usize::try_from(MAX_SONG_BYTES).unwrap() + 1],
    )
    .unwrap();
    assert_eq!(jobs::read_song_file(&big), Err(ReadError::TooLarge));
    assert_eq!(jobs::file_name(&ok), "song.mid");
    assert!(!jobs::file_name(&ok).contains('/'));
    fs::remove_dir_all(&d).unwrap();
}
