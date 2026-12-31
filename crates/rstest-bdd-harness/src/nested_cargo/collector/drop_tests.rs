//! Abandonment regression tests for the pipe collector.
//!
//! Abandoning a collector closes the read ends rather than draining a
//! surviving writer forever.

use std::{
    io::Write,
    time::{Duration, Instant},
};

use super::{Collector, StreamKind};

#[test]
fn dropping_an_abandoned_collector_stops_reading_a_surviving_writer() {
    let (stdout_reader, mut stdout_writer) = std::io::pipe().expect("stdout pipe");
    let (stderr_reader, stderr_writer) = std::io::pipe().expect("stderr pipe");
    let collector = Collector::spawn(stdout_reader, stderr_reader, 4);
    stdout_writer
        .write_all(b"0123456789")
        .expect("write over cap");
    collector.set_cutoff(Instant::now() + Duration::from_millis(500));
    let retained = collector.collect(StreamKind::Stdout);
    assert_eq!(retained.bytes(), b"0123", "retained prefix is exact");
    drop(collector);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut closed = false;
    while Instant::now() < deadline {
        if stdout_writer.write_all(&[0_u8; 4096]).is_err() {
            closed = true;
            break;
        }
    }
    assert!(closed, "an abandoned collector must close its read ends");
    drop(stdout_writer);
    drop(stderr_writer);
}
