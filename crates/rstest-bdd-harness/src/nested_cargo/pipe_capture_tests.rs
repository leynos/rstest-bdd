//! Retention arithmetic, sticky discard, and completion predicates.

use proptest::prelude::*;

#[path = "collector/scripted_tests.rs"]
mod collector_scripted;

use super::{Retention, Terminal, is_complete};
#[test]
fn a_fresh_retention_is_empty_and_incomplete() {
    let retention = Retention::new(16);
    assert_eq!(retention.retained_len(), 0, "no bytes are retained yet");
    assert!(!retention.discarded_excess(), "nothing was discarded");
    assert!(retention.terminal().is_none(), "no terminal reason yet");
    assert!(
        !retention.is_complete(),
        "an unfinished stream is incomplete"
    );
}

#[test]
fn an_exact_cap_followed_by_eof_is_complete() {
    let mut retention = Retention::new(4);
    assert_eq!(
        retention.admit_read(4),
        4,
        "the exact cap is retained in full"
    );
    assert!(
        !retention.discarded_excess(),
        "filling the cap discards nothing"
    );
    retention.finish_eof(true);
    assert!(retention.is_complete(), "the stream ended at the cap");
    assert_eq!(
        retention.complete_bytes_len(),
        Some(4),
        "an exact-cap stream with a timely EOF is complete",
    );
}

#[test]
fn zero_cap_marks_every_byte_as_discarded() {
    let mut retention = Retention::new(0);
    assert_eq!(retention.admit_read(1), 0, "a zero cap retains nothing");
    assert!(
        retention.discarded_excess(),
        "the zero cap discards every byte"
    );
    retention.finish_eof(true);
    assert!(
        !retention.is_complete(),
        "discarded bytes keep a stream incomplete"
    );
}

#[test]
fn max_limit_keeps_everything() {
    let mut retention = Retention::new(usize::MAX);
    assert_eq!(
        retention.admit_read(usize::MAX),
        usize::MAX,
        "the maximum limit admits the maximum read"
    );
    assert!(
        !retention.discarded_excess(),
        "the maximum limit discards nothing"
    );
    retention.finish_eof(true);
    assert!(retention.is_complete(), "a maximum-limit EOF is complete");
    assert_eq!(
        retention.complete_bytes_len(),
        Some(usize::MAX),
        "the maximum retained length is complete"
    );
}

#[test]
fn one_byte_over_the_cap_is_incomplete() {
    let mut retention = Retention::new(4);
    assert_eq!(retention.admit_read(4), 4, "the first read fills the cap");
    assert_eq!(retention.admit_read(1), 0, "the fifth byte is discarded");
    assert!(retention.discarded_excess(), "the excess is recorded");
    retention.finish_eof(true);
    assert!(
        !retention.is_complete(),
        "a complete EOF does not repair discarded bytes",
    );
    assert_eq!(
        retention.complete_bytes_len(),
        None,
        "no complete byte slice is offered when excess was discarded",
    );
}

#[test]
fn a_retained_zero_capacity_stream_is_incomplete() {
    let mut retention = Retention::new(4);
    assert_eq!(
        retention.admit_read(0),
        0,
        "a zero-byte read retains nothing"
    );
    retention.finish_deadline();
    assert!(!retention.is_complete(), "a deadline is never complete");
}

#[test]
fn the_three_terminal_reasons_are_distinct() {
    for (terminal, complete) in [
        (Some(Terminal::Eof), true),
        (Some(Terminal::ReadError), false),
        (Some(Terminal::Deadline), false),
        (None, false),
    ] {
        assert_eq!(
            is_complete(terminal, false),
            complete,
            "terminal {terminal:?} must report complete={complete}",
        );
    }
    assert!(
        !is_complete(Some(Terminal::Eof), true),
        "a timely EOF with discarded excess is incomplete"
    );
}

#[test]
fn finishing_on_a_deadline_or_read_error_records_that_terminal() {
    let mut deadline = Retention::new(4);
    deadline.finish_deadline();
    assert_eq!(
        deadline.terminal(),
        Some(Terminal::Deadline),
        "a collection deadline is recorded as the terminal reason"
    );
    let mut errored = Retention::new(4);
    errored.finish_read_error();
    assert_eq!(
        errored.terminal(),
        Some(Terminal::ReadError),
        "a read error is recorded as the terminal reason"
    );
}

#[test]
fn a_late_eof_is_recorded_as_a_deadline() {
    let mut retention = Retention::new(4);
    retention.admit_read(2);
    retention.finish_eof(false);
    assert_eq!(
        retention.terminal(),
        Some(Terminal::Deadline),
        "a late EOF is recorded as a deadline"
    );
    assert!(!retention.is_complete(), "a late EOF is incomplete");
}

/// An independent reference model for a sequence of reads and one terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Eof,
    ReadError,
    Deadline,
}

fn reference(chunks: &[usize], limit: usize, end: End) -> (usize, bool, bool) {
    let mut retained = 0_usize;
    let mut discarded = false;
    for &length in chunks {
        let room = limit - retained;
        let accepted = length.min(room);
        retained += accepted;
        if length > accepted {
            discarded = true;
        }
    }
    let complete = end == End::Eof && !discarded;
    (retained, discarded, complete)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Every generated trace agrees with an independent reference model.
    #[test]
    fn retention_matches_the_reference_model(
        chunks in prop::collection::vec(0usize..64, 0..12),
        limit in prop::sample::select(vec![0usize, 1, 7, 32, usize::MAX]),
        end in prop::sample::select(vec![End::Eof, End::ReadError, End::Deadline]),
    ) {
        let mut retention = Retention::new(limit);
        let mut expected = 0_usize;
        let mut discarded = false;
        for (index, &length) in chunks.iter().enumerate() {
            let room = limit - expected;
            let accepted = length.min(room);
            expected += accepted;
            if length > accepted {
                discarded = true;
            }
            let admitted = retention.admit_read(length);
            prop_assert_eq!(
                admitted,
                accepted,
                "read {} of length {} with limit {} retained {} bytes",
                index,
                length,
                limit,
                admitted,
            );
            prop_assert_eq!(retention.retained_len(), expected);
            prop_assert_eq!(retention.discarded_excess(), discarded);
        }
        let expected_terminal = match end {
            End::Eof => {
                retention.finish_eof(true);
                Terminal::Eof
            }
            End::ReadError => {
                retention.finish_read_error();
                Terminal::ReadError
            }
            End::Deadline => {
                retention.finish_deadline();
                Terminal::Deadline
            }
        };
        let (retained, discarded, complete) = reference(&chunks, limit, end);
        prop_assert_eq!(retention.retained_len(), retained);
        prop_assert_eq!(retention.discarded_excess(), discarded);
        prop_assert_eq!(retention.terminal(), Some(expected_terminal));
        prop_assert_eq!(retention.is_complete(), complete);
    }
}
