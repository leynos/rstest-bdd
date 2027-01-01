//! Bounded-supervisor tests for the post-termination collection grace.
//!
//! These exercise [`super::collect_after_stop`] directly so the grace deadline
//! is tested without racing a real child's exit against its reader threads.

use std::{io::Write, time::Instant};

use super::{DRAIN_GRACE, collect_after_stop};
use crate::nested_cargo::{capture::CollectionTerminal, collector::Collector};

#[test]
fn post_termination_collection_waits_for_the_grace_deadline() {
    let (stdout_reader, mut stdout_writer) = std::io::pipe().expect("stdout pipe");
    let (stderr_reader, stderr_writer) = std::io::pipe().expect("stderr pipe");
    let collector = Collector::spawn(stdout_reader, stderr_reader, 64);
    stdout_writer
        .write_all(b"still open")
        .expect("write prefix");
    let started = Instant::now();
    let (stdout, stderr) = collect_after_stop(&collector);
    let elapsed = started.elapsed();
    assert!(
        elapsed >= DRAIN_GRACE,
        "collection must wait for the grace deadline while a writer holds the pipe open: \
         {elapsed:?}"
    );
    assert!(
        matches!(stdout.terminal(), CollectionTerminal::CollectionDeadline),
        "an open stdout writer ends at the collection deadline, got {:?}",
        stdout.terminal()
    );
    assert_eq!(
        stdout.bytes(),
        b"still open",
        "the stdout prefix written before the deadline is retained"
    );
    assert!(
        matches!(stderr.terminal(), CollectionTerminal::CollectionDeadline),
        "an open stderr writer ends at the collection deadline, got {:?}",
        stderr.terminal()
    );
    drop(stdout_writer);
    drop(stderr_writer);
}
