//! Collector edge cases over in-memory readers and pipes.

use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Collector, ReadEvent, Shared, StreamKind, is_timely, publish};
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
        let Some(destination) = buffer.get_mut(..self.bytes.len()) else {
            return Ok(0);
        };
        destination.copy_from_slice(self.bytes);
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
    assert_eq!(
        stdout.complete_bytes(),
        Some(&b"abcd"[..]),
        "an exact-limit stdout at EOF is complete"
    );
    assert_eq!(
        stderr.complete_bytes(),
        None,
        "an over-limit stderr is incomplete"
    );
    assert_eq!(stderr.bytes(), b"abcd", "the exact prefix is retained");
    assert!(
        stderr.discarded_excess(),
        "the over-limit stderr records discarded excess"
    );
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
    assert_eq!(
        stdout.complete_bytes(),
        Some(&b"ok"[..]),
        "an interrupted read is retried without losing bytes"
    );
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
    assert!(
        matches!(
            stdout.terminal(),
            CollectionTerminal::ReadError(error) if error.to_string().contains("synthetic")
        ),
        "a read error is reported as a read error terminal"
    );
    assert_eq!(
        stdout.complete_bytes(),
        None,
        "a read error makes the stream incomplete"
    );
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
    assert_eq!(stdout.bytes(), b"part", "the deadline keeps the prefix");
    assert!(
        matches!(stdout.terminal(), CollectionTerminal::CollectionDeadline),
        "the open pipe ends at the collection deadline"
    );
    assert_eq!(
        stderr.complete_bytes(),
        None,
        "the open stderr is incomplete at the deadline"
    );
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
    assert_eq!(
        stdout.complete_bytes(),
        Some(&b"out"[..]),
        "stdout is complete"
    );
    assert_eq!(
        stderr.complete_bytes(),
        Some(&b"err"[..]),
        "stderr is complete"
    );
}

#[test]
fn an_observation_at_or_before_the_cutoff_is_timely() {
    let now = Instant::now();
    assert!(
        is_timely(None, now),
        "an observation before any cutoff is set is timely"
    );
    assert!(
        is_timely(Some(now), now),
        "an observation exactly at the cutoff is timely"
    );
    assert!(
        !is_timely(Some(now), now + Duration::from_nanos(1)),
        "an observation after the cutoff is late"
    );
}

#[test]
fn a_publish_after_a_terminal_does_not_append_bytes() {
    let shared = Arc::new(Shared::new(16));
    publish(&shared, StreamKind::Stdout, ReadEvent::Bytes(b"kept"));
    publish(&shared, StreamKind::Stdout, ReadEvent::Eof);
    publish(&shared, StreamKind::Stdout, ReadEvent::Bytes(b"late"));
    let state = shared.lock(StreamKind::Stdout);
    assert_eq!(
        state.bytes,
        b"kept",
        "only the bytes published before the terminal are retained: {:?}",
        String::from_utf8_lossy(&state.bytes)
    );
}

#[test]
fn readers_drain_with_an_eight_kib_scratch_buffer() {
    struct RecordingReader {
        observed: Arc<AtomicUsize>,
    }
    impl Read for RecordingReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.observed.store(buffer.len(), Ordering::SeqCst);
            Ok(0)
        }
    }
    let observed = Arc::new(AtomicUsize::new(0));
    let (other_reader, other_writer) = std::io::pipe().expect("other pipe");
    let reader = RecordingReader {
        observed: Arc::clone(&observed),
    };
    let collector = Collector::spawn(reader, other_reader, 16);
    drop(other_writer);
    collector.set_cutoff(Instant::now() + Duration::from_secs(10));
    let _ = collector.collect(StreamKind::Stdout);
    assert_eq!(
        observed.load(Ordering::SeqCst),
        8 * 1024,
        "the documented scratch buffer is 8 KiB, not the observed size"
    );
}
