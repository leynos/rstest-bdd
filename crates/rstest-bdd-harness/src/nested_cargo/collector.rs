//! Concurrent, deadline-bounded collection of a child's two output pipes.
//!
//! One reader thread per pipe consumes a fixed 8 KiB scratch buffer. Reads
//! happen outside the shared lock; accepted bytes and terminal publication are
//! committed under one mutex, so both streams observe the same absolute
//! collection deadline and one stream cannot hide the other's timely EOF.
//! `ErrorKind::Interrupted` is retried. Bytes past the per-stream retention
//! limit are read and discarded, with the sticky excess flag maintained by the
//! pure kernel in [`super::pipe_capture`].
//!
//! Collection stops at each stream's terminal reason (timely EOF or read error)
//! or at the shared cutoff. Each reader observes a stop flag at its next
//! returning read. A reader blocked in `read` on an inherited pipe is never
//! joined on the collection path: it stays parked until the write end closes
//! or writes, then exits. The supervisor returns at the cutoff without waiting
//! for that reader.

use std::{
    io::{self, Read},
    sync::{
        Arc,
        Condvar,
        Mutex,
        MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use rstest_bdd_patterns::MutexExt;

use super::{
    capture::{CollectionTerminal, StreamCapture},
    pipe_capture::{Retention, Terminal},
};

/// Bytes read from a pipe per iteration.
const CHUNK: usize = 8 * 1024;

/// Which of a child's two standard streams a reader or collection addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamKind {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// One stream's shared collection state.
#[derive(Debug)]
struct StreamState {
    /// The pure retention decision for this stream.
    retention: Retention,
    /// The exact retained prefix accumulated so far.
    bytes: Vec<u8>,
    /// The terminal reason once collection has stopped.
    terminal: Option<Terminal>,
    /// The I/O error that stopped collection, when the terminal is a read error.
    read_error: Option<io::Error>,
    /// Signals the reader to return at its next read.
    stop: Arc<AtomicBool>,
}

impl StreamState {
    /// Create empty state for a stream with the given retention cap.
    fn new(limit: usize) -> Self {
        Self {
            retention: Retention::new(limit),
            bytes: Vec::new(),
            terminal: None,
            read_error: None,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// State shared between the collector and both reader threads.
#[derive(Debug)]
struct Shared {
    /// Shared state for standard output.
    stdout: Mutex<StreamState>,
    /// Shared state for standard error.
    stderr: Mutex<StreamState>,
    /// Notifies collectors when a stream changes or the cutoff is set.
    condvar: Condvar,
    /// The single absolute collection deadline once set.
    cutoff: Mutex<Option<Instant>>,
}

impl Shared {
    /// Create shared state for both streams with the given retention cap.
    fn new(limit: usize) -> Self {
        Self {
            stdout: Mutex::new(StreamState::new(limit)),
            stderr: Mutex::new(StreamState::new(limit)),
            condvar: Condvar::new(),
            cutoff: Mutex::new(None),
        }
    }

    /// Return the mutex for `kind`.
    fn state(&self, kind: StreamKind) -> &Mutex<StreamState> {
        match kind {
            StreamKind::Stdout => &self.stdout,
            StreamKind::Stderr => &self.stderr,
        }
    }

    /// Lock the state for `kind`, ignoring a poisoned mutex.
    fn lock(&self, kind: StreamKind) -> MutexGuard<'_, StreamState> {
        self.state(kind).lock_ignoring_poison()
    }

    /// Read the current absolute collection cutoff, if set.
    fn cutoff_instant(&self) -> Option<Instant> { *self.cutoff.lock_ignoring_poison() }

    /// Ask the reader for `kind` to return at its next read.
    fn stop(&self, kind: StreamKind) { self.lock(kind).stop.store(true, Ordering::Relaxed); }
}

/// The two reader controls of one child invocation.
#[derive(Debug)]
pub(super) struct Collector {
    /// State shared with both reader threads.
    shared: Arc<Shared>,
}

impl Drop for Collector {
    /// Signal both readers to stop when the collector is abandoned.
    fn drop(&mut self) {
        self.shared.stop(StreamKind::Stdout);
        self.shared.stop(StreamKind::Stderr);
    }
}

impl Collector {
    /// Start draining both pipes, retaining at most `limit` bytes per stream.
    ///
    /// Reads run on background threads. The caller sets the collection cutoff
    /// once with [`Self::set_cutoff`], then calls [`Self::collect`] for each
    /// stream; both collections use the same absolute deadline.
    pub(super) fn spawn(
        stdout: impl Read + Send + 'static,
        stderr: impl Read + Send + 'static,
        limit: usize,
    ) -> Self {
        let shared = Arc::new(Shared::new(limit));
        spawn_reader(Arc::clone(&shared), StreamKind::Stdout, stdout);
        spawn_reader(Arc::clone(&shared), StreamKind::Stderr, stderr);
        Self { shared }
    }

    /// Set (or replace) the single absolute collection deadline.
    ///
    /// The supervisor calls this once after observing the leader exit or the
    /// end of bounded termination. The deadline is shared by both streams.
    pub(super) fn set_cutoff(&self, deadline: Instant) {
        *self.shared.cutoff.lock_ignoring_poison() = Some(deadline);
        self.shared.condvar.notify_all();
    }

    /// Collect one stream at the current cutoff and freeze its snapshot.
    ///
    /// A terminal publication is stamped against the cutoff under the lock: a
    /// reader that finished after the deadline is recorded as
    /// [`Terminal::Deadline`], not as a timely EOF or read error. Once frozen,
    /// the retained bytes are moved out without copying and the reader is
    /// signalled to stop at its next returning read.
    pub(super) fn collect(&self, kind: StreamKind) -> StreamCapture {
        let cutoff = self.shared.cutoff_instant().unwrap_or_else(Instant::now);
        let mut state = self.shared.lock(kind);
        while state.terminal.is_none() {
            let now = Instant::now();
            if now >= cutoff {
                state.retention.finish_deadline();
                state.terminal = Some(Terminal::Deadline);
                break;
            }
            let wait = cutoff.saturating_duration_since(now);
            let (guard, _timeout) = self
                .shared
                .condvar
                .wait_timeout(state, wait)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state = guard;
        }
        let terminal = state.terminal.unwrap_or(Terminal::Deadline);
        state.stop.store(true, Ordering::Relaxed);
        let bytes = std::mem::take(&mut state.bytes);
        let discarded = state.retention.discarded_excess();
        let read_error = state.read_error.take();
        drop(state);
        self.shared.condvar.notify_all();
        let collection_terminal = match terminal {
            Terminal::Eof => CollectionTerminal::Eof,
            Terminal::ReadError => CollectionTerminal::ReadError(
                read_error.unwrap_or_else(|| io::Error::other("reader stopped with an I/O error")),
            ),
            Terminal::Deadline => CollectionTerminal::CollectionDeadline,
        };
        StreamCapture::new(bytes, discarded, collection_terminal)
    }
}

/// Start one background reader for `kind`.
fn spawn_reader(shared: Arc<Shared>, kind: StreamKind, mut pipe: impl Read + Send + 'static) {
    let stop = shared.lock(kind).stop.clone();
    let _ = thread::Builder::new()
        .name(match kind {
            StreamKind::Stdout => String::from("nested-cargo-stdout"),
            StreamKind::Stderr => String::from("nested-cargo-stderr"),
        })
        .spawn(move || {
            let mut buffer = [0_u8; CHUNK];
            loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                match pipe.read(&mut buffer) {
                    Ok(0) => return publish(&shared, kind, ReadEvent::Eof),
                    Ok(read) => {
                        let Some(chunk) = buffer.get(..read) else {
                            return publish(&shared, kind, ReadEvent::Eof);
                        };
                        publish(&shared, kind, ReadEvent::Bytes(chunk));
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => return publish(&shared, kind, ReadEvent::Error(error)),
                }
            }
        });
}

/// One reader observation awaiting commit under the lock.
enum ReadEvent<'a> {
    /// A read returned `&'a [u8]` bytes to commit.
    Bytes(&'a [u8]),
    /// The pipe reached end-of-file.
    Eof,
    /// The read failed with an I/O error.
    Error(io::Error),
}

/// Whether the observation arrived no later than the collection cutoff.
fn is_timely(cutoff: Option<Instant>, now: Instant) -> bool {
    cutoff.is_none_or(|deadline| now <= deadline)
}

/// Publish one read observation, stamping terminal events against the cutoff.
fn publish(shared: &Arc<Shared>, kind: StreamKind, event: ReadEvent<'_>) {
    let mut state = shared.lock(kind);
    if state.stop.load(Ordering::Relaxed) || state.terminal.is_some() {
        return;
    }
    let cutoff = shared.cutoff_instant();
    let now = Instant::now();
    match event {
        ReadEvent::Bytes(chunk) => {
            if cutoff.is_some_and(|deadline| now >= deadline) {
                return;
            }
            let accepted = state.retention.admit(chunk.len());
            if accepted > 0
                && let Some(prefix) = chunk.get(..accepted)
            {
                state.bytes.extend_from_slice(prefix);
            }
            shared.condvar.notify_all();
        }
        ReadEvent::Eof => {
            state.retention.finish_eof(is_timely(cutoff, now));
            state.terminal = Some(state.retention.terminal().unwrap_or(Terminal::Deadline));
            shared.condvar.notify_all();
        }
        ReadEvent::Error(error) => {
            publish_error(&mut state, error, is_timely(cutoff, now));
            shared.condvar.notify_all();
        }
    }
}

/// Record a read error as a read-error or deadline terminal, according to timeliness.
fn publish_error(state: &mut StreamState, error: io::Error, is_timely: bool) {
    if is_timely {
        state.retention.finish_read_error();
        state.terminal = Some(Terminal::ReadError);
        state.read_error = Some(error);
    } else {
        state.retention.finish_deadline();
        state.terminal = Some(Terminal::Deadline);
    }
}

#[cfg(test)]
#[path = "collector/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "collector/drop_tests.rs"]
mod drop_tests;
