//! Property tests comparing the concurrent collector with an independent
//! reference model over scripted stdout and stderr traces.
//!
//! Each stream is driven through a scripted `Read` implementation that emits
//! bytes, `Interrupted` reads, a read error, end-of-file, or stays pending
//! until the collection deadline. The reference model folds over the script
//! independently and shares no code with the retention kernel.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use proptest::prelude::*;

#[path = "scripted_support.rs"]
mod support;
use support::{Release, ReleaseGuard, Script, ScriptedReader};

use crate::nested_cargo::{
    capture::{CollectionTerminal, StreamCapture},
    collector::{Collector, StreamKind},
};

/// How long a pending stream waits before the collector stamps its deadline.
const PENDING_CUTOFF: Duration = Duration::from_millis(10);

/// The end event a generated script finishes with.
#[derive(Clone, Copy, Debug)]
enum EndKind {
    Eof,
    Error,
    Pending,
}

impl EndKind {
    fn script(self) -> Script {
        match self {
            Self::Eof => Script::Eof,
            Self::Error => Script::Error,
            Self::Pending => Script::Pending,
        }
    }
}

/// What the reference model expects for one stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpectedTerminal {
    Eof,
    ReadError,
    Deadline,
}

struct Expected {
    bytes: Vec<u8>,
    discarded: bool,
    terminal: ExpectedTerminal,
    complete: bool,
}

/// Independently fold a script into the expected stream capture.
fn reference(script: &[Script], limit: usize) -> Expected {
    let mut bytes = Vec::new();
    let mut discarded = false;
    let mut terminal = ExpectedTerminal::Deadline;
    for event in script {
        match event {
            Script::Interrupted => {}
            Script::Bytes(chunk) => {
                let room = limit.saturating_sub(bytes.len());
                let accepted = chunk.len().min(room);
                if let Some(prefix) = chunk.get(..accepted) {
                    bytes.extend_from_slice(prefix);
                }
                if chunk.len() > accepted {
                    discarded = true;
                }
            }
            Script::Eof => {
                terminal = ExpectedTerminal::Eof;
                break;
            }
            Script::Error => {
                terminal = ExpectedTerminal::ReadError;
                break;
            }
            Script::Pending => {
                terminal = ExpectedTerminal::Deadline;
                break;
            }
        }
    }
    let complete = terminal == ExpectedTerminal::Eof && !discarded;
    Expected {
        bytes,
        discarded,
        terminal,
        complete,
    }
}

fn wait_until_reached(label: &str, reached: &AtomicBool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !reached.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < deadline,
            "{label} reader did not reach its scripted end"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Spawn the collector against two scripts and collect both streams.
fn run_pair(
    stdout_script: &[Script],
    stderr_script: &[Script],
    limit: usize,
) -> (StreamCapture, StreamCapture) {
    let stdout_reached = Arc::new(AtomicBool::new(false));
    let stderr_reached = Arc::new(AtomicBool::new(false));
    let stdout_release = Release::new();
    let stderr_release = Release::new();
    let stdout_reader = ScriptedReader::new(
        stdout_script.to_owned(),
        Arc::clone(&stdout_reached),
        Arc::clone(&stdout_release),
    );
    let stderr_reader = ScriptedReader::new(
        stderr_script.to_owned(),
        Arc::clone(&stderr_reached),
        Arc::clone(&stderr_release),
    );
    let collector = Collector::spawn(stdout_reader, stderr_reader, limit);
    let _guards = (ReleaseGuard(stdout_release), ReleaseGuard(stderr_release));
    wait_until_reached("stdout", &stdout_reached);
    wait_until_reached("stderr", &stderr_reached);
    let stdout_pending = matches!(stdout_script.last(), Some(Script::Pending));
    let stderr_pending = matches!(stderr_script.last(), Some(Script::Pending));
    let long_cutoff = Instant::now() + Duration::from_secs(10);
    let short_cutoff = Instant::now() + PENDING_CUTOFF;
    let (stdout, stderr) = match (stdout_pending, stderr_pending) {
        (false, false) => {
            collector.set_cutoff(long_cutoff);
            (
                collector.collect(StreamKind::Stdout),
                collector.collect(StreamKind::Stderr),
            )
        }
        (true, true) => {
            collector.set_cutoff(short_cutoff);
            (
                collector.collect(StreamKind::Stdout),
                collector.collect(StreamKind::Stderr),
            )
        }
        (false, true) => {
            collector.set_cutoff(long_cutoff);
            let stdout = collector.collect(StreamKind::Stdout);
            collector.set_cutoff(Instant::now() + PENDING_CUTOFF);
            let stderr = collector.collect(StreamKind::Stderr);
            (stdout, stderr)
        }
        (true, false) => {
            collector.set_cutoff(long_cutoff);
            let stderr = collector.collect(StreamKind::Stderr);
            collector.set_cutoff(Instant::now() + PENDING_CUTOFF);
            let stdout = collector.collect(StreamKind::Stdout);
            (stdout, stderr)
        }
    };
    drop(collector);
    (stdout, stderr)
}

fn assert_matches(label: &str, capture: &StreamCapture, expected: &Expected) {
    assert_eq!(
        capture.bytes(),
        expected.bytes.as_slice(),
        "{label}: retained prefix must match the reference model"
    );
    assert_eq!(
        capture.discarded_excess(),
        expected.discarded,
        "{label}: sticky discard flag must match the reference model"
    );
    match expected.terminal {
        ExpectedTerminal::Eof => assert!(
            matches!(capture.terminal(), CollectionTerminal::Eof),
            "{label}: expected Eof, got {:?}",
            capture.terminal()
        ),
        ExpectedTerminal::ReadError => assert!(
            matches!(capture.terminal(), CollectionTerminal::ReadError(_)),
            "{label}: expected ReadError, got {:?}",
            capture.terminal()
        ),
        ExpectedTerminal::Deadline => assert!(
            matches!(capture.terminal(), CollectionTerminal::CollectionDeadline),
            "{label}: expected CollectionDeadline, got {:?}",
            capture.terminal()
        ),
    }
    assert_eq!(
        capture.complete_bytes().is_some(),
        expected.complete,
        "{label}: completeness must match the reference model"
    );
    if expected.complete {
        assert_eq!(
            capture.complete_bytes(),
            Some(expected.bytes.as_slice()),
            "{label}: complete bytes must be the exact retained prefix"
        );
    } else {
        assert!(
            capture.complete_bytes().is_none(),
            "{label}: incomplete capture must not expose complete bytes"
        );
    }
}

/// Build a script from chunked byte events, optional interrupts, and an end.
fn build_script(chunks: Vec<Vec<u8>>, interrupts: &[bool], end: EndKind) -> Vec<Script> {
    let chunk_count = chunks.len();
    let mut events = Vec::new();
    for (index, chunk) in chunks.into_iter().enumerate() {
        if interrupts.get(index).copied().unwrap_or(false) {
            events.push(Script::Interrupted);
        }
        if !chunk.is_empty() {
            events.push(Script::Bytes(chunk));
        }
    }
    if interrupts.get(chunk_count).copied().unwrap_or(false) {
        events.push(Script::Interrupted);
    }
    events.push(end.script());
    events
}

fn end_kind() -> impl Strategy<Value = EndKind> {
    prop::sample::select(vec![EndKind::Eof, EndKind::Error, EndKind::Pending])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Independent stdout and stderr traces, including zero and max limits,
    /// excess, interrupted reads, early termination, and grace expiry.
    #[test]
    fn collector_matches_reference_for_independent_streams(
        stdout_chunks in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..=32), 0..=8),
        stderr_chunks in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..=32), 0..=8),
        stdout_interrupts in prop::collection::vec(any::<bool>(), 0..=9),
        stderr_interrupts in prop::collection::vec(any::<bool>(), 0..=9),
        stdout_end in end_kind(),
        stderr_end in end_kind(),
        limit in prop::sample::select(vec![0usize, 1, 7, 32, usize::MAX]),
    ) {
        let stdout_script = build_script(stdout_chunks.clone(), &stdout_interrupts, stdout_end);
        let stderr_script = build_script(stderr_chunks.clone(), &stderr_interrupts, stderr_end);
        let (stdout, stderr) = run_pair(&stdout_script, &stderr_script, limit);
        assert_matches("stdout", &stdout, &reference(&stdout_script, limit));
        assert_matches("stderr", &stderr, &reference(&stderr_script, limit));
    }

    /// Exact-limit and one-byte-over streams for each supported small limit.
    #[test]
    fn collector_matches_reference_at_exact_and_over_limit(
        limit in prop::sample::select(vec![0usize, 1, 7, 32]),
        stdout_over in any::<bool>(),
        stderr_over in any::<bool>(),
        stdout_splits in prop::collection::vec(1usize..=8, 0..=5),
        stderr_splits in prop::collection::vec(1usize..=8, 0..=5),
        stdout_pattern in prop::collection::vec(any::<u8>(), 1..=8),
        stderr_pattern in prop::collection::vec(any::<u8>(), 1..=8),
        stdout_end in end_kind(),
        stderr_end in end_kind(),
    ) {
        let stdout_total = if stdout_over { limit.saturating_add(1) } else { limit };
        let stderr_total = if stderr_over { limit.saturating_add(1) } else { limit };
        let stdout_script = exact_script(stdout_total, &stdout_splits, &stdout_pattern, stdout_end);
        let stderr_script = exact_script(stderr_total, &stderr_splits, &stderr_pattern, stderr_end);
        let (stdout, stderr) = run_pair(&stdout_script, &stderr_script, limit);
        assert_matches("stdout", &stdout, &reference(&stdout_script, limit));
        assert_matches("stderr", &stderr, &reference(&stderr_script, limit));
    }
}

fn exact_script(total: usize, splits: &[usize], pattern: &[u8], end: EndKind) -> Vec<Script> {
    let mut events = Vec::new();
    let mut remaining = total;
    let mut index = 0;
    let cycle = pattern.len().max(1);
    while remaining > 0 {
        let take = splits.get(index).copied().unwrap_or(1).min(remaining);
        let byte = pattern
            .get(index.wrapping_rem(cycle))
            .copied()
            .unwrap_or(b'x');
        events.push(Script::Bytes(vec![byte; take]));
        remaining -= take;
        index += 1;
    }
    events.push(end.script());
    events
}
