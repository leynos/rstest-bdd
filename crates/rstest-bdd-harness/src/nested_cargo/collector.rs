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
    retention: Retention,
    bytes: Vec<u8>,
    terminal: Option<Terminal>,
    read_error: Option<io::Error>,
    stop: Arc<AtomicBool>,
}

impl StreamState {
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
    stdout: Mutex<StreamState>,
    stderr: Mutex<StreamState>,
    condvar: Condvar,
    cutoff: Mutex<Option<Instant>>,
}

impl Shared {
    fn new(limit: usize) -> Self {
        Self {
            stdout: Mutex::new(StreamState::new(limit)),
            stderr: Mutex::new(StreamState::new(limit)),
            condvar: Condvar::new(),
            cutoff: Mutex::new(None),
        }
    }

    fn state(&self, kind: StreamKind) -> &Mutex<StreamState> {
        match kind {
            StreamKind::Stdout => &self.stdout,
            StreamKind::Stderr => &self.stderr,
        }
    }

    fn lock(&self, kind: StreamKind) -> MutexGuard<'_, StreamState> {
        self.state(kind).lock_ignoring_poison()
    }

    fn cutoff_instant(&self) -> Option<Instant> { *self.cutoff.lock_ignoring_poison() }

    fn stop(&self, kind: StreamKind) { self.lock(kind).stop.store(true, Ordering::Relaxed); }
}

/// The two reader controls of one child invocation.
#[derive(Debug)]
pub(super) struct Collector {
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
                .unwrap_or_else(|poison| poison.into_inner());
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
            Terminal::ReadError => match read_error {
                Some(error) => CollectionTerminal::ReadError(error),
                None => CollectionTerminal::ReadError(io::Error::other(
                    "reader stopped with an I/O error",
                )),
            },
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
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return publish(&shared, kind, ReadEvent::Error(error)),
                }
            }
        });
}

/// One reader observation awaiting commit under the lock.
enum ReadEvent<'a> {
    Bytes(&'a [u8]),
    Eof,
    Error(io::Error),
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
            if accepted > 0 {
                if let Some(prefix) = chunk.get(..accepted) {
                    state.bytes.extend_from_slice(prefix);
                }
            }
            shared.condvar.notify_all();
        }
        ReadEvent::Eof => {
            let timely = cutoff.is_none_or(|deadline| now <= deadline);
            state.retention.finish_eof(timely);
            state.terminal = Some(state.retention.terminal().unwrap_or(Terminal::Deadline));
            shared.condvar.notify_all();
        }
        ReadEvent::Error(error) => {
            let timely = cutoff.is_none_or(|deadline| now <= deadline);
            if timely {
                state.retention.finish_read_error();
                state.terminal = Some(Terminal::ReadError);
                state.read_error = Some(error);
            } else {
                state.retention.finish_deadline();
                state.terminal = Some(Terminal::Deadline);
            }
            shared.condvar.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    //! Collector edge cases over in-memory readers and pipes.

    use std::{
        io::{self, Read, Write},
        time::{Duration, Instant},
    };

    use super::{Collector, StreamKind};
    use crate::nested_cargo::capture::CollectionTerminal;

    struct InterruptThenBytes {
        interrupted: bool,
        bytes: &'static [u8],
        sent: bool,
    }

    impl Read for InterruptThenBytes {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            if self.sent {
                return Ok(0);
            }
            self.sent = true;
            buffer[..self.bytes.len()].copy_from_slice(self.bytes);
            Ok(self.bytes.len())
        }
    }

    #[test]
    fn exact_limit_with_eof_is_complete_and_over_limit_is_marked() {
        let (stdout_reader, mut stdout_writer) = std::io::pipe().expect("stdout pipe");
        let (stderr_reader, mut stderr_writer) = std::io::pipe().expect("stderr pipe");
        let collector = Collector::spawn(stdout_reader, stderr_reader, 4);
        stdout_writer
            .write_all(b"abcd")
            .expect("write exact stdout");
        stderr_writer
            .write_all(b"abcde")
            .expect("write over stderr");
        drop(stdout_writer);
        drop(stderr_writer);
        collector.set_cutoff(Instant::now() + Duration::from_secs(10));
        let stdout = collector.collect(StreamKind::Stdout);
        let stderr = collector.collect(StreamKind::Stderr);
        assert_eq!(stdout.complete_bytes(), Some(&b"abcd"[..]));
        assert_eq!(stderr.complete_bytes(), None);
        assert_eq!(stderr.bytes(), b"abcd");
        assert!(stderr.discarded_excess());
    }

    #[test]
    fn interrupted_read_is_retried_without_losing_bytes() {
        let (other_reader, other_writer) = std::io::pipe().expect("other pipe");
        let reader = InterruptThenBytes {
            interrupted: false,
            bytes: b"ok",
            sent: false,
        };
        let collector = Collector::spawn(reader, other_reader, 8);
        drop(other_writer);
        collector.set_cutoff(Instant::now() + Duration::from_secs(10));
        let stdout = collector.collect(StreamKind::Stdout);
        assert_eq!(stdout.complete_bytes(), Some(&b"ok"[..]));
    }

    #[test]
    fn read_error_is_reported_separately_from_deadline() {
        struct FailingReader;
        impl Read for FailingReader {
            fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("synthetic read failure"))
            }
        }
        let (other_reader, other_writer) = std::io::pipe().expect("other pipe");
        let collector = Collector::spawn(FailingReader, other_reader, 8);
        drop(other_writer);
        collector.set_cutoff(Instant::now() + Duration::from_secs(10));
        let stdout = collector.collect(StreamKind::Stdout);
        assert!(matches!(
            stdout.terminal(),
            CollectionTerminal::ReadError(error) if error.to_string().contains("synthetic")
        ));
        assert_eq!(stdout.complete_bytes(), None);
    }

    #[test]
    fn deadline_keeps_the_prefix_while_the_pipe_stays_open() {
        let (stdout_reader, mut stdout_writer) = std::io::pipe().expect("stdout pipe");
        let (stderr_reader, stderr_writer) = std::io::pipe().expect("stderr pipe");
        let collector = Collector::spawn(stdout_reader, stderr_reader, 8);
        stdout_writer.write_all(b"part").expect("write prefix");
        collector.set_cutoff(Instant::now() + Duration::from_millis(50));
        let stdout = collector.collect(StreamKind::Stdout);
        let stderr = collector.collect(StreamKind::Stderr);
        assert_eq!(stdout.bytes(), b"part");
        assert!(matches!(
            stdout.terminal(),
            CollectionTerminal::CollectionDeadline
        ));
        assert_eq!(stderr.complete_bytes(), None);
        drop(stdout_writer);
        drop(stderr_writer);
    }

    #[test]
    fn streams_are_independent_under_one_cutoff() {
        let (stdout_reader, mut stdout_writer) = std::io::pipe().expect("stdout pipe");
        let (stderr_reader, mut stderr_writer) = std::io::pipe().expect("stderr pipe");
        let collector = Collector::spawn(stdout_reader, stderr_reader, 8);
        stdout_writer.write_all(b"out").expect("write out");
        stderr_writer.write_all(b"err").expect("write err");
        drop(stdout_writer);
        drop(stderr_writer);
        collector.set_cutoff(Instant::now() + Duration::from_secs(10));
        let stdout = collector.collect(StreamKind::Stdout);
        let stderr = collector.collect(StreamKind::Stderr);
        assert_eq!(stdout.complete_bytes(), Some(&b"out"[..]));
        assert_eq!(stderr.complete_bytes(), Some(&b"err"[..]));
    }
}

#[cfg(test)]
#[path = "collector/drop_tests.rs"]
mod drop_tests;
