//! Background jobs (Story 5.7, AD-16): one thread runs the app's jobs
//! (reading a song file, importing and compiling it) so the UI thread never
//! waits on I/O or long work. The UI submits with `try_submit` and takes
//! results with `try_take`, both non-blocking; the thread wakes the UI
//! (repaint) after each result. The work itself is a closure from the app.
//!
//! Also here: [`read_song_file`], the one place that reads a song from
//! disk (bounded, file name only in errors).

use std::fs;
use std::io::{ErrorKind, Read as _};
use std::path::Path;
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};

/// Jobs waiting; more are refused (`try_submit` returns false).
pub const QUEUE: usize = 16;

/// A background job thread: jobs `J` in, results `O` out.
#[derive(Debug)]
pub struct Jobs<J, O> {
    tx: Option<Sender<J>>,
    rx: Receiver<O>,
    join: Option<JoinHandle<()>>,
}

impl<J: Send + 'static, O: Send + 'static> Jobs<J, O> {
    /// Starts the thread running `work` on each job, in order; `waker` is
    /// called after each result (the UI's repaint request).
    ///
    /// # Errors
    ///
    /// When the OS cannot start a thread.
    pub fn spawn(
        name: &str,
        mut work: impl FnMut(J) -> O + Send + 'static,
        waker: Box<dyn Fn() + Send>,
    ) -> std::io::Result<Self> {
        let (job_tx, job_rx) = bounded::<J>(QUEUE);
        let (out_tx, out_rx) = bounded::<O>(QUEUE);
        let join = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // Ends when the UI drops its sender.
                for job in job_rx {
                    let out = work(job);
                    if out_tx.send(out).is_err() {
                        break;
                    }
                    waker();
                }
            })?;
        Ok(Self {
            tx: Some(job_tx),
            rx: out_rx,
            join: Some(join),
        })
    }

    /// Queues a job; false when the queue is full or the thread is gone.
    pub fn try_submit(&self, job: J) -> bool {
        match self.tx.as_ref().map(|t| t.try_send(job)) {
            Some(Ok(())) => true,
            Some(Err(TrySendError::Full(_) | TrySendError::Disconnected(_))) | None => false,
        }
    }

    /// The next result, if one is ready.
    pub fn try_take(&self) -> Option<O> {
        self.rx.try_recv().ok()
    }

    /// Ends the thread and joins it: the job sender goes (the loop ends
    /// after the job running now, if any) and so does the result receiver
    /// (a thread blocked on a full result queue stops too). Results not
    /// taken are dropped. Blocks until the thread ends: tests and shutdown
    /// only, never the UI thread.
    pub fn shut_down(mut self) -> bool {
        self.tx = None;
        drop(std::mem::replace(&mut self.rx, bounded::<O>(0).1));
        self.join.take().is_some_and(|j| j.join().is_ok())
    }
}

/// The largest song file read (Story 5.3: MIDI import refuses more anyway).
pub const MAX_SONG_BYTES: u64 = 16 * 1024 * 1024;

/// Why a song file could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// Not found (moved or deleted).
    Missing,
    /// Over [`MAX_SONG_BYTES`].
    TooLarge,
    /// Not a regular file, or the OS refused (the OS message).
    Unreadable(String),
}

/// Reads a song file: a regular file of at most [`MAX_SONG_BYTES`].
pub fn read_song_file(path: &Path) -> Result<Vec<u8>, ReadError> {
    let meta = fs::metadata(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => ReadError::Missing,
        _ => ReadError::Unreadable(e.to_string()),
    })?;
    if !meta.is_file() {
        return Err(ReadError::Unreadable("not a regular file".to_owned()));
    }
    if meta.len() > MAX_SONG_BYTES {
        return Err(ReadError::TooLarge);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_SONG_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => ReadError::Missing,
            _ => ReadError::Unreadable(e.to_string()),
        })?;
    if bytes.len() as u64 > MAX_SONG_BYTES {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

/// A path's file name for display and logs (never the full path).
#[must_use]
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned())
}
